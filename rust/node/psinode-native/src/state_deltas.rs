//! Making, keeping and applying state deltas (`state_delta.rs` is the
//! bytes; `doc/consensus/state-deltas.md` the definition).
//!
//! # Making a block's delta
//!
//! | Thread | Does |
//! |---|---|
//! | The thread that executes the block | Appends every write to a covered database to the block's write log (`db::WriteLog`), hands over what a transaction wrote when it is applied, and the rest when the block's revision is made. It reads no value before and waits for nothing |
//! | The delta thread ([`StateDeltas`] has one) | Takes the records as they are handed over. For each key it sees for the first time it reads the value before the block, from the state of the block before, with a session of its own. When the block is closed it writes the records in key order, cuts and hashes them, publishes the id and the size, and writes the file |
//!
//! No tree is shared between the two: the delta thread has an ordered map
//! of its own (a `BTreeMap`, not the libart++ variant of the design; the
//! bytes are the same).
//!
//! The id and size of block N's delta are asked for when block N + 1 is
//! started ([`StateDeltas::reference`]): by the producer for its header,
//! by every other node to check the header it was given. That call waits
//! if the delta thread has not finished.
//!
//! # Keeping
//!
//! One file a delta, `state-deltas/<block id in hex>.delta` in the
//! database's directory, outside the database: the canonical bytes as
//! they are (this version compresses nothing). A delta of a block that a
//! fork replaced is not removed in this version, and nothing is pruned.
//!
//! A node whose head has no file (it was stopped before the delta thread
//! wrote it, or its state came from a snapshot) cannot name the delta of
//! its head: it neither produces nor accepts the next block. See
//! "Limits" in the definition.

use crate::db::{ConstRevisionPtr, Database, SharedDatabaseRef};
use crate::error::{check, Error, Result};
use crate::state_delta::{self, Change, Reader, Record};
use psibase::{Checksum256, DbId, StateDeltaRef};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// The directory of the delta files of the database in `database`.
pub fn directory_of(database: &Path) -> PathBuf {
    database.join("state-deltas")
}

fn file_of(directory: &Path, block_id: &Checksum256) -> PathBuf {
    directory.join(format!("{}.delta", psio::hex::to_hex(block_id)))
}

/// The canonical bytes of the delta of block `block_id`, from its file.
/// `None`: this node has no such file.
pub fn read_stored(directory: &Path, block_id: &Checksum256) -> Result<Option<Vec<u8>>> {
    match std::fs::read(file_of(directory, block_id)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::msg(format!("state delta of block {}: {e}", psio::hex::to_hex(block_id)))),
    }
}

fn write_stored(directory: &Path, block_id: &Checksum256, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(directory)?;
    let path = file_of(directory, block_id);
    let partial = path.with_extension("partial");
    std::fs::write(&partial, bytes)?;
    std::fs::rename(&partial, &path)
}

/// What the delta thread made of one block.
#[derive(Debug, Clone)]
pub struct Made {
    pub reference: StateDeltaRef,
    /// Records by kind: put, remove, part.
    pub records: [u64; 3],
    /// The writes the block made to covered databases (a row written
    /// twice counts twice), and the bytes of their keys and values.
    pub writes: u64,
    pub written_bytes: u64,
    /// The delta thread's time on this block.
    pub thread_time: Duration,
}

struct Slot {
    made: Mutex<Option<std::result::Result<(Made, Option<Arc<Vec<u8>>>), String>>>,
    ready: Condvar,
}

struct Job {
    base: ConstRevisionPtr,
    records: Receiver<Vec<u8>>,
    /// The block's id, when its revision is made. Dropped without one: the
    /// block was given up and its delta is dropped with it.
    closed: Receiver<Checksum256>,
    slot: Arc<Slot>,
}

/// The delta of a block that is being executed. [`PendingDelta::close`]
/// says the block is complete; dropped without it, the delta is dropped.
pub struct PendingDelta {
    closed: Sender<Checksum256>,
    slot: Arc<Slot>,
    owner: Rc<Shared>,
}

impl PendingDelta {
    /// The block's revision is made and `block_id` is its id.
    pub fn close(self, block_id: &Checksum256) {
        let _ = self.closed.send(*block_id);
        self.owner.pending.borrow_mut().insert(*block_id, self.slot);
        self.owner.blocks.set(self.owner.blocks.get() + 1);
    }
}

/// Sums over the blocks whose delta was asked for.
#[derive(Debug, Clone, Default)]
pub struct Totals {
    pub blocks: u64,
    pub delta_bytes: u64,
    pub records: [u64; 3],
    pub writes: u64,
    pub written_bytes: u64,
    pub thread_time: Duration,
    /// How long the executing thread waited in [`StateDeltas::reference`].
    pub waited: Duration,
}

struct Shared {
    directory: Option<PathBuf>,
    /// Closed blocks whose delta the thread may still be making or writing.
    pending: RefCell<HashMap<Checksum256, Arc<Slot>>>,
    /// Deltas this handle has named, newest last.
    known: RefCell<(HashMap<Checksum256, StateDeltaRef>, VecDeque<Checksum256>)>,
    /// Without a directory: the bytes, kept here.
    memory: RefCell<HashMap<Checksum256, Arc<Vec<u8>>>>,
    blocks: std::cell::Cell<u64>,
    totals: RefCell<Totals>,
}

/// A node's state deltas: the delta thread and the files. It belongs to
/// the thread that executes blocks (`SystemContext::state_deltas`). A
/// context without one makes and checks no delta: a tool that replays
/// blocks made by a node that has no state deltas (the C++ node), a
/// tester's chain.
pub struct StateDeltas {
    shared: Rc<Shared>,
    jobs: Option<Sender<Job>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

const KNOWN: usize = 1024;

impl StateDeltas {
    /// `directory`: where the files are ([`directory_of`]). `None`: the
    /// deltas are kept in memory (tests).
    pub fn new(database: SharedDatabaseRef, directory: Option<PathBuf>) -> Result<StateDeltas> {
        let (jobs, queue) = channel::<Job>();
        let thread_directory = directory.clone();
        let thread = std::thread::Builder::new()
            .name("state-delta".to_string())
            .spawn(move || delta_thread(database, thread_directory, queue))
            .map_err(|e| Error::msg(format!("state delta thread: {e}")))?;
        Ok(StateDeltas {
            shared: Rc::new(Shared {
                directory,
                pending: RefCell::default(),
                known: RefCell::default(),
                memory: RefCell::default(),
                blocks: std::cell::Cell::new(0),
                totals: RefCell::default(),
            }),
            jobs: Some(jobs),
            thread: Some(thread),
        })
    }

    /// The delta of the block `database`'s open write session executes, on
    /// top of the state `base`, is made: from here every write of the
    /// session to a covered database goes to the delta thread.
    pub fn begin(&self, database: &Database, base: ConstRevisionPtr) -> Result<PendingDelta> {
        let (records, receive_records) = channel();
        let (closed, receive_closed) = channel();
        let slot = Arc::new(Slot { made: Mutex::new(None), ready: Condvar::new() });
        // Blocks whose delta was named and whose file is written need no
        // slot any more.
        {
            let known = self.shared.known.borrow();
            self.shared.pending.borrow_mut().retain(|block_id, slot| {
                let stored = matches!(&*slot.made.lock().unwrap_or_else(|e| e.into_inner()), Some(Ok((_, None))));
                !(stored && known.0.contains_key(block_id))
            });
        }
        database.set_write_log(records)?;
        self.jobs
            .as_ref()
            .expect("there until dropped")
            .send(Job { base, records: receive_records, closed: receive_closed, slot: slot.clone() })
            .map_err(|_| Error::msg("the state delta thread has stopped"))?;
        Ok(PendingDelta { closed, slot, owner: self.shared.clone() })
    }

    fn remember(&self, block_id: &Checksum256, reference: StateDeltaRef) {
        let mut known = self.shared.known.borrow_mut();
        if known.0.insert(*block_id, reference).is_none() {
            known.1.push_back(*block_id);
            if known.1.len() > KNOWN {
                let oldest = known.1.pop_front().expect("not empty");
                known.0.remove(&oldest);
            }
        }
    }

    /// Waits for the delta thread to have made the delta of `block_id`, if
    /// it is still at it, and for the file if `stored`.
    fn settle(&self, block_id: &Checksum256, stored: bool) -> Result<()> {
        let Some(slot) = self.shared.pending.borrow().get(block_id).cloned() else {
            return Ok(());
        };
        let started = Instant::now();
        let mut made = slot.made.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            match &*made {
                Some(Ok((_, Some(_)))) if stored && self.shared.directory.is_some() => {}
                Some(_) => break,
                None => {}
            }
            made = slot.ready.wait(made).unwrap_or_else(|e| e.into_inner());
        }
        let result = made.clone().expect("checked");
        drop(made);
        let mut totals = self.shared.totals.borrow_mut();
        totals.waited += started.elapsed();
        let (made, bytes) = result.map_err(|e| Error::msg(format!("state delta of block {}: {e}", psio::hex::to_hex(block_id))))?;
        if self.shared.known.borrow().0.get(block_id).is_none() {
            totals.blocks += 1;
            totals.delta_bytes += made.reference.size;
            for (sum, n) in totals.records.iter_mut().zip(made.records) {
                *sum += n;
            }
            totals.writes += made.writes;
            totals.written_bytes += made.written_bytes;
            totals.thread_time += made.thread_time;
            log::debug!(
                target: "state-delta",
                "block {}: delta {} bytes ({} put, {} remove, {} part) of {} writes, {} bytes; {:?}",
                psibase::get_block_num(block_id),
                made.reference.size,
                made.records[0],
                made.records[1],
                made.records[2],
                made.writes,
                made.written_bytes,
                made.thread_time
            );
        }
        drop(totals);
        self.remember(block_id, made.reference);
        match bytes {
            // Still being written (or kept in memory for good).
            Some(bytes) => {
                if self.shared.directory.is_none() {
                    self.shared.memory.borrow_mut().insert(*block_id, bytes);
                    self.shared.pending.borrow_mut().remove(block_id);
                }
            }
            None => {
                self.shared.pending.borrow_mut().remove(block_id);
            }
        }
        Ok(())
    }

    /// What names the delta of the block `block_id`: for the header of the
    /// block after it. Waits for the delta thread if it has not finished
    /// that block. An error if this node has no delta of that block.
    pub fn reference(&self, block_id: &Checksum256) -> Result<StateDeltaRef> {
        self.settle(block_id, false)?;
        if let Some(reference) = self.shared.known.borrow().0.get(block_id) {
            return Ok(*reference);
        }
        let Some(bytes) = self.bytes(block_id)? else {
            return Err(Error::msg(format!(
                "this node does not have the state delta of block {}",
                psio::hex::to_hex(block_id)
            )));
        };
        let reference = state_delta::reference(&bytes);
        self.remember(block_id, reference);
        Ok(reference)
    }

    /// The canonical bytes of the delta of `block_id`, if this node has it.
    pub fn bytes(&self, block_id: &Checksum256) -> Result<Option<Vec<u8>>> {
        self.settle(block_id, true)?;
        match &self.shared.directory {
            Some(directory) => read_stored(directory, block_id),
            None => Ok(self.shared.memory.borrow().get(block_id).map(|bytes| bytes.to_vec())),
        }
    }

    pub fn totals(&self) -> Totals {
        self.shared.totals.borrow().clone()
    }
}

impl Drop for StateDeltas {
    /// The thread finishes the blocks it has (their files are written)
    /// and ends.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Row {
    before: Option<Vec<u8>>,
    after: Option<Vec<u8>>,
}

fn delta_thread(database: SharedDatabaseRef, directory: Option<PathBuf>, queue: Receiver<Job>) {
    let shared = match database.attach() {
        Ok(shared) => shared,
        Err(e) => {
            let error = format!("no session for the state delta thread: {e}");
            for job in queue {
                publish(&job.slot, Err(error.clone()));
            }
            return;
        }
    };
    for job in queue {
        let slot = job.slot.clone();
        match make(&shared, job) {
            Ok(Some((made, bytes, block_id))) => {
                let bytes = Arc::new(bytes);
                publish(&slot, Ok((made.clone(), Some(bytes.clone()))));
                if let Some(directory) = &directory {
                    match write_stored(directory, &block_id, &bytes) {
                        Ok(()) => publish(&slot, Ok((made, None))),
                        Err(e) => publish(&slot, Err(format!("{}: {e}", directory.display()))),
                    }
                }
            }
            // The block was given up.
            Ok(None) => {}
            Err(e) => publish(&slot, Err(e.to_string())),
        }
    }
}

fn publish(slot: &Slot, result: std::result::Result<(Made, Option<Arc<Vec<u8>>>), String>) {
    *slot.made.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
    slot.ready.notify_all();
}

/// One block: the records behind the mark as they come, the value before
/// each row once, and at the close the canonical bytes and what names
/// them.
fn make(shared: &crate::db::SharedDatabase, job: Job) -> Result<Option<(Made, Vec<u8>, Checksum256)>> {
    let before = Database::new(shared.clone(), job.base);
    let _reading = before.start_read()?;
    let mut rows: BTreeMap<(u32, Vec<u8>), Row> = BTreeMap::new();
    let mut time = Duration::ZERO;
    let (mut writes, mut written_bytes) = (0u64, 0u64);
    let mut failed: Option<Error> = None;
    // (ends when the session has ended: the log's sender is gone)
    while let Ok(segment) = job.records.recv() {
        let started = Instant::now();
        crate::db::read_write_log(&segment, |database, key, value| {
            writes += 1;
            written_bytes += (key.len() + value.map_or(0, <[u8]>::len)) as u64;
            let database = database as u32;
            // A row written again: its last record stands.
            if let Some(row) = rows.get_mut(&(database, key.to_vec())) {
                row.after = value.map(<[u8]>::to_vec);
                return;
            }
            let db = DbId::from_u32(database).expect("a database the log's writer knows");
            match before.kv_get_raw(db, key) {
                Ok(value_before) => {
                    rows.insert((database, key.to_vec()), Row { before: value_before, after: value.map(<[u8]>::to_vec) });
                }
                Err(e) => failed = Some(e.into()),
            }
        });
        time += started.elapsed();
    }
    let Ok(block_id) = job.closed.recv() else {
        return Ok(None);
    };
    if let Some(e) = failed {
        return Err(e);
    }
    let started = Instant::now();
    let block_num = psibase::get_block_num(&block_id);
    let mut writer = state_delta::Writer::new(block_num, block_num);
    for ((database, key), row) in &rows {
        writer.change(*database, &Change { key, before: row.before.as_deref(), after: row.after.as_deref() });
    }
    let records = writer.counts;
    let bytes = writer.finish();
    let reference = state_delta::reference(&bytes);
    time += started.elapsed();
    Ok(Some((Made { reference, records, writes, written_bytes, thread_time: time }, bytes, block_id)))
}

/// What applying a delta did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Applied {
    pub first_block: u32,
    pub last_block: u32,
    /// Records by kind: put, remove, part.
    pub records: [u64; 3],
}

/// Applies a delta to the open write session of `database`, in native
/// code: a put record writes the row, a remove record removes it if it is
/// there, a part record reads the row, changes it and writes it. Nothing
/// is kept unless the caller makes a revision of the session; a delta that
/// is refused part way leaves a session the caller must abandon.
pub fn apply(database: &Database, bytes: &[u8]) -> Result<Applied> {
    let malformed = |e: state_delta::Malformed| Error::msg(e.to_string());
    let mut reader = Reader::new(bytes).map_err(malformed)?;
    let mut applied = Applied { first_block: reader.first_block, last_block: reader.last_block, records: [0; 3] };
    let covered = |database: u32| {
        DbId::from_u32(database)
            .filter(|db| state_delta::is_covered(*db))
            .ok_or_else(|| Error::msg(format!("state delta: database {database} is not a covered database")))
    };
    while let Some(record) = reader.next().map_err(malformed)? {
        match record {
            Record::Put { database: db, key, value } => {
                database.kv_put_raw(covered(db)?, key, value)?;
                applied.records[0] += 1;
            }
            Record::Remove { database: db, key } => {
                database.kv_remove_raw(covered(db)?, key)?;
                applied.records[1] += 1;
            }
            Record::Part { database: db, key, len, runs } => {
                let db = covered(db)?;
                let Some(before) = database.kv_get_raw(db, key)? else {
                    return Err(Error::msg("state delta: a part record of a row that is not there"));
                };
                check(before.len() == len, "state delta: a part record of a row whose value has another length")?;
                let after = state_delta::apply_part(&before, len, runs).map_err(malformed)?;
                database.kv_put_raw(db, key, &after)?;
                applied.records[2] += 1;
            }
        }
    }
    Ok(applied)
}

// ---- joining ---------------------------------------------------------------

/// The state of a node that joins by deltas after one more delta.
#[derive(Debug, Clone)]
pub struct Joined {
    /// The block the state is now the state of.
    pub head: psibase::BlockInfo,
    pub applied: Applied,
}

/// One step of joining by deltas: the state of the store's head becomes
/// the state of the block after it, by applying that block's delta in
/// native code. No service runs.
///
/// `next_header` is the header of the block after the delta's block; the
/// caller has checked that it belongs to the chain (its hash is linked
/// from a block the caller trusts). Checked here, before anything is
/// kept:
///
/// 1. the delta's bytes are the ones `next_header.previousDelta` names
///    (the id of their IPFS file and their length);
/// 2. the delta is of one block, the one after the store's head (the
///    first block of a chain if the store has none);
/// 3. the state after it says its head is that block, with the id
///    `next_header.previous`, and that id is the id of the header the
///    state holds.
///
/// The delta is applied in one transaction of the store with the move of
/// the head, and the state it makes records its block (the status row is
/// a row of the delta): a node that stops part way has applied a delta
/// whole or not at all, and never applies one twice.
pub fn apply_block_delta(
    system_context: &crate::system_context::SystemContext,
    writer: &crate::db::WriterPtr,
    bytes: &[u8],
    next_header: &psibase::BlockHeader,
    // Where this node keeps its deltas ([`directory_of`]): the delta is
    // kept there, so the node can name it when it runs the next block and
    // serve it to others.
    store: Option<&Path>,
) -> Result<Joined> {
    use psibase::{status_key, StatusRow};
    let shared = &system_context.shared_database;
    let reference = state_delta::reference(bytes);
    check(
        next_header.previousDelta == Some(reference),
        "state delta: these are not the bytes the header of the next block names",
    )?;
    let database = Rc::new(Database::new(shared.clone(), shared.get_head()));
    let session = database.start_write_owned(writer.clone())?;
    let before: Option<StatusRow> = database.kv_get(StatusRow::DB, &status_key())?;
    let block_num = match before.as_ref().and_then(|status| status.head.as_ref()) {
        Some(head) => head.header.blockNum + 1,
        None => 2,
    };
    check(next_header.blockNum == block_num + 1, "state delta: the header is not of the block after the delta's")?;
    let had_next = before.as_ref().is_some_and(|status| status.consensus.next.is_some());
    let applied = apply(&database, bytes)?;
    check(
        applied.first_block == block_num && applied.last_block == block_num,
        "state delta: not the delta of the block after this node's head",
    )?;
    let after: Option<StatusRow> = database.kv_get(StatusRow::DB, &status_key())?;
    let Some(head) = after.as_ref().and_then(|status| status.head.clone()) else {
        return Err(Error::msg("state delta: the state has no head block"));
    };
    check(head.header.blockNum == block_num, "state delta: the state is not the state of the delta's block")?;
    check(
        head.blockId == next_header.previous,
        "state delta: the state is not the state of the block the next header builds on",
    )?;
    check(psibase::block_id(&head.header) == head.blockId, "state delta: the state's head has another id than its header")?;
    // The block's light tree, as executing the block leaves it
    // (`BlockContext::start`, `write_revision`): the auth services of the
    // outgoing producers are there while a consensus change is under way,
    // from the block that begins it.
    let status = after.expect("checked");
    if status.consensus.next.is_none() {
        database.set_prev_auth_services(None)?;
    } else if !had_next
        && !status.consensus.current.services.is_empty()
        && database.get_prev_auth_services()?.is_none()
    {
        let base = database.get_base_auth_services()?;
        database.set_prev_auth_services(base.as_ref())?;
    }
    if let Some(directory) = store {
        write_stored(directory, &head.blockId, bytes)
            .map_err(|e| Error::msg(format!("{}: {e}", directory.display())))?;
    }
    let revision = session.finish_revision(&head.blockId)?;
    // One publication: the block's entry and the head.
    shared.set_head(writer, revision)?;
    // The state of the block before is not kept.
    shared.remove_revisions(writer, &head.blockId)?;
    Ok(Joined { head, applied })
}

/// The last step of joining by deltas: the node's own rows that say where
/// its block log begins (it holds no block at or below `head`; the blocks
/// from the one after it come from peers and are run).
pub fn finish_join(
    system_context: &crate::system_context::SystemContext,
    writer: &crate::db::WriterPtr,
    head: &psibase::BlockInfo,
) -> Result<()> {
    let row = psibase::LogTruncateRow { start: head.header.blockNum };
    system_context.shared_database.kv_write_subjective(
        writer,
        psibase::LogTruncateRow::DB,
        &[crate::db::SubjectiveWrite { key: psio::to_key(&row.key()), value: Some(psio::to_pssz(&row)) }],
    )?;
    Ok(())
}
