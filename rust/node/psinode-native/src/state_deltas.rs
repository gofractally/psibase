//! Making, keeping and applying state deltas (`state_delta.rs` is the
//! bytes; `doc/consensus/state-deltas.md` the definition).
//!
//! # Making a block's delta
//!
//! | Thread | Does |
//! |---|---|
//! | The thread that executes the block | Appends every write to a covered database to the block's write log (`db::WriteLog`), hands over what a transaction wrote when it is applied, and the rest when the block's revision is made. It reads no value before and waits for nothing |
//! | The delta thread ([`StateDeltas`] has one) | Takes the records as they are handed over. For each key it sees for the first time it reads the value before the block, from the state of the block before, with a session of its own. When the block is closed it writes the records in key order, cuts and hashes them, writes the file, and then publishes the id and the size |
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
//! # What names a delta, through a restart
//!
//! What names a block's delta is kept in the store, in the block's entry
//! in the fork database (`layout::BlockPart::DeltaRef`), apart from the
//! bytes in the file: a node holds the next header to it, and names it
//! in the block it produces, whatever became of the file
//! (`fork_db::delta_reference`; the definition, section 6).
//!
//! | The block is | Its reference is written | Its file |
//! |---|---|---|
//! | A block this node executed as it was given it | In the publication that makes it the head; the node waits for the delta thread there ([`StateDeltas::stored`], [`StateDeltas::made`]) | Before that publication |
//! | A block this node produced | When the next block starts. Closing a block waits for nothing: until then the state the block was produced on is kept beside the head in the same publication (`SharedDatabase::set_head_produced`), and a node that starts with a head that has no reference, or no file, runs the head block again on that state (`ForkDb::new`) | May not be written when the head is published |
//! | The last block of a delta the node applied | In the publication of the state ([`apply_block_deltas`]) | Before that publication |
//! | The head of a snapshot | In the publication of the snapshot's state, from the snapshot's signed checksum | None |
//!
//! A clean stop waits for the thread ([`StateDeltas::finish`], and the
//! handle's drop).

use crate::db::{ConstRevisionPtr, Database, SharedDatabaseRef};
use crate::error::{check, Error, Result};
use crate::state_delta::{self, Change, Reader, Record};
use psibase::{Checksum256, DbId, StateDeltaRef};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// The directory of the delta files of the database in `database`.
pub fn directory_of(database: &Path) -> PathBuf {
    database.join("state-deltas")
}

/// What a set whose checkpoint is within a change of consensus is refused
/// with: a set does not carry the auth services of the outgoing
/// producers as they were when the change began, which the light tree of
/// such a block holds. Nothing of the set is applied; a joiner takes the
/// newest set before it (`psinode::delta_join`).
pub const SET_WITHIN_CHANGE: &str =
    "delta set: the checkpoint is within a change of consensus: such a set cannot be joined from, an older one can";

/// What a database that holds a join by deltas that did not finish is
/// refused with by everything that opens it but the join
/// ([`join_mark`]).
pub const JOIN_UNFINISHED: &str =
    "this database holds a join by deltas that did not finish: start with --delta-sync-from to continue it";

/// The mark of a join by deltas that has not finished: the file
/// `<database>/join-unfinished`, at the root of the database's directory
/// wherever a node keeps its deltas. It is there, and synced, before
/// the first delta of a join is applied, and is removed when the join has
/// ended at the block it was for ([`mark_join`], [`unmark_join`]). While
/// it is there the state is not one a node starts on: what was applied is
/// the word of the node it came from until the headers after it have led
/// to the block the operator trusts. A file and not a row: it is there
/// before the first transaction of the store and gone after the last,
/// and it is no state of the chain.
pub fn join_mark(database: &Path) -> PathBuf {
    database.join("join-unfinished")
}

/// Whether `database` holds a join that did not finish.
pub fn join_is_unfinished(database: &Path) -> bool {
    join_mark(database).exists()
}

/// [`JOIN_UNFINISHED`] if `database` holds a join that did not finish.
pub fn refuse_unfinished_join(database: &Path) -> Result<()> {
    check(!join_is_unfinished(database), JOIN_UNFINISHED)
}

/// Puts the mark ([`join_mark`]) and syncs it. One line, for the
/// operator: the trusted head in upper-case hex, or `-`. It is not read
/// back.
pub fn mark_join(database: &Path, trusted_head: Option<&Checksum256>) -> std::io::Result<()> {
    use std::io::Write;
    let mark = join_mark(database);
    std::fs::create_dir_all(database)?;
    let mut file = std::fs::File::create(&mark)?;
    let line = trusted_head.map_or_else(|| "-".to_string(), |id| psio::hex::to_hex(id));
    file.write_all(format!("{line}\n").as_bytes())?;
    file.sync_all()?;
    std::fs::File::open(database)?.sync_all()
}

/// Removes the mark ([`join_mark`]); nothing if there is none.
pub fn unmark_join(database: &Path) -> std::io::Result<()> {
    let mark = join_mark(database);
    match std::fs::remove_file(&mark) {
        Ok(()) => std::fs::File::open(database)?.sync_all(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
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
        Err(e) => Err(Error::msg(format!(
            "state delta of block {}: {e}",
            psio::hex::to_hex(block_id)
        ))),
    }
}

/// Keeps the delta of block `block_id`: written under another name and
/// renamed when it is whole.
pub fn write_stored(directory: &Path, block_id: &Checksum256, bytes: &[u8]) -> std::io::Result<()> {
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
    /// Set when this is dropped: the thread gives up a block that is not
    /// complete by then (see `Drop`).
    stopping: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

const KNOWN: usize = 1024;

impl StateDeltas {
    /// `directory`: where the files are ([`directory_of`]). `None`: the
    /// deltas are kept in memory (tests).
    pub fn new(database: SharedDatabaseRef, directory: Option<PathBuf>) -> Result<StateDeltas> {
        let (jobs, queue) = channel::<Job>();
        let thread_directory = directory.clone();
        let stopping = Arc::new(AtomicBool::new(false));
        let thread_stopping = stopping.clone();
        let thread = std::thread::Builder::new()
            .name("state-delta".to_string())
            .spawn(move || delta_thread(database, thread_directory, queue, thread_stopping))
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
            stopping,
            thread: Some(thread),
        })
    }

    /// The delta of the block `database`'s open write session executes, on
    /// top of the state `base`, is made: from here every write of the
    /// session to a covered database goes to the delta thread.
    pub fn begin(&self, database: &Database, base: ConstRevisionPtr) -> Result<PendingDelta> {
        let (records, receive_records) = channel();
        let (closed, receive_closed) = channel();
        let slot = Arc::new(Slot {
            made: Mutex::new(None),
            ready: Condvar::new(),
        });
        // Blocks whose delta was named and whose file is written need no
        // slot any more.
        {
            let known = self.shared.known.borrow();
            self.shared.pending.borrow_mut().retain(|block_id, slot| {
                let stored = matches!(
                    &*slot.made.lock().unwrap_or_else(|e| e.into_inner()),
                    Some(Ok((_, None)))
                );
                !(stored && known.0.contains_key(block_id))
            });
        }
        database.set_write_log(records)?;
        self.jobs
            .as_ref()
            .expect("there until dropped")
            .send(Job {
                base,
                records: receive_records,
                closed: receive_closed,
                slot: slot.clone(),
            })
            .map_err(|_| Error::msg("the state delta thread has stopped"))?;
        Ok(PendingDelta {
            closed,
            slot,
            owner: self.shared.clone(),
        })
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
        let (made, bytes) = result.map_err(|e| {
            Error::msg(format!(
                "state delta of block {}: {e}",
                psio::hex::to_hex(block_id)
            ))
        })?;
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
                target: "psinode",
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

    /// What the delta thread made of the block `block_id`, if this
    /// process ran the block: what names its delta. Waits for the delta
    /// thread if it has not finished that block. `None`: the block was
    /// not run by this process (or too long ago). What a node holds a
    /// header to is the reference in the block's entry
    /// (`fork_db::delta_reference`), which is written from this.
    pub fn made(&self, block_id: &Checksum256) -> Result<Option<StateDeltaRef>> {
        self.settle(block_id, false)?;
        Ok(self.shared.known.borrow().0.get(block_id).copied())
    }

    /// What names the bytes this node has of the delta of `block_id`:
    /// [`Self::made`], else the id and size of the bytes in its file.
    /// An error if the node has neither.
    pub fn reference(&self, block_id: &Checksum256) -> Result<StateDeltaRef> {
        if let Some(reference) = self.made(block_id)? {
            return Ok(reference);
        }
        let Some(bytes) = self.bytes(block_id)? else {
            return Err(Error::msg(format!(
                "this node does not have the state delta of block {}",
                psio::hex::to_hex(block_id)
            )));
        };
        Ok(state_delta::reference(&bytes))
    }

    /// The canonical bytes of the delta of `block_id`, if this node has it.
    pub fn bytes(&self, block_id: &Checksum256) -> Result<Option<Vec<u8>>> {
        self.settle(block_id, true)?;
        match &self.shared.directory {
            Some(directory) => read_stored(directory, block_id),
            None => Ok(self
                .shared
                .memory
                .borrow()
                .get(block_id)
                .map(|bytes| bytes.to_vec())),
        }
    }

    /// Waits until the delta of `block_id` is in its file, if the delta
    /// thread is still at it: before a head that is not this node's own
    /// production is published.
    pub fn stored(&self, block_id: &Checksum256) -> Result<()> {
        self.settle(block_id, true)
    }

    /// Whether this node has the delta of `block_id` (waits like
    /// [`Self::stored`]).
    pub fn has(&self, block_id: &Checksum256) -> Result<bool> {
        self.settle(block_id, true)?;
        if self.shared.known.borrow().0.contains_key(block_id) {
            return Ok(true);
        }
        Ok(match &self.shared.directory {
            Some(directory) => file_of(directory, block_id).exists(),
            None => self.shared.memory.borrow().contains_key(block_id),
        })
    }

    /// Waits for every closed block's delta: a clean stop.
    pub fn finish(&self) -> Result<()> {
        let ids: Vec<Checksum256> = self.shared.pending.borrow().keys().copied().collect();
        for id in ids {
            self.settle(&id, true)?;
        }
        Ok(())
    }

    pub fn totals(&self) -> Totals {
        self.shared.totals.borrow().clone()
    }
}

impl Drop for StateDeltas {
    /// The thread finishes the blocks it has (their files are written)
    /// and ends. A block that is not complete is given up: its session or
    /// its `PendingDelta` may be dropped only after this (a block context
    /// that is open when the node thread panics is), and the thread would
    /// wait for it for ever while this waits for the thread.
    fn drop(&mut self) {
        self.jobs = None;
        self.stopping.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Row {
    before: Option<Vec<u8>>,
    after: Option<Vec<u8>>,
}

/// The next message of a block's channel. `None`: the sender is gone, or
/// the `StateDeltas` is being dropped and nothing has come since.
fn next_of<T>(channel: &Receiver<T>, stopping: &AtomicBool) -> Option<T> {
    loop {
        match channel.recv_timeout(Duration::from_millis(50)) {
            Ok(message) => return Some(message),
            Err(RecvTimeoutError::Disconnected) => return None,
            Err(RecvTimeoutError::Timeout) if stopping.load(Ordering::SeqCst) => return None,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn delta_thread(
    database: SharedDatabaseRef,
    directory: Option<PathBuf>,
    queue: Receiver<Job>,
    stopping: Arc<AtomicBool>,
) {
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
    // For the tests of a stop that is not clean: the thread is this late
    // with every block's file.
    let late = std::env::var("PSINODE_RS_TEST_STATE_DELTA_LATE_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map(Duration::from_millis);
    for job in queue {
        let slot = job.slot.clone();
        let made = make(&shared, job, &stopping);
        if let (Some(late), Ok(Some(_))) = (late, &made) {
            std::thread::sleep(late);
        }
        match made {
            Ok(Some((made, bytes, block_id))) => {
                // The file first: a delta that a header names, or that a
                // published head waits for, is in its file.
                match &directory {
                    Some(directory) => match write_stored(directory, &block_id, &bytes) {
                        Ok(()) => publish(&slot, Ok((made, None))),
                        Err(e) => publish(&slot, Err(format!("{}: {e}", directory.display()))),
                    },
                    None => publish(&slot, Ok((made, Some(Arc::new(bytes))))),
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
fn make(
    shared: &crate::db::SharedDatabase,
    job: Job,
    stopping: &AtomicBool,
) -> Result<Option<(Made, Vec<u8>, Checksum256)>> {
    let before = Database::new(shared.clone(), job.base);
    let _reading = before.start_read()?;
    let mut rows: BTreeMap<(u32, Vec<u8>), Row> = BTreeMap::new();
    let mut time = Duration::ZERO;
    let (mut writes, mut written_bytes) = (0u64, 0u64);
    let mut failed: Option<Error> = None;
    // (ends when the session has ended: the log's sender is gone)
    while let Some(segment) = next_of(&job.records, stopping) {
        let started = Instant::now();
        crate::db::read_write_log(&segment, |database, key, value| {
            writes += 1;
            written_bytes += (key.len() + value.map_or(0, <[u8]>::len)) as u64;
            // The rows are kept, and so written, by the database's number
            // in the delta (`state_delta::number_of`): native before service.
            let db = DbId::from_u32(database as u32).expect("a database the log's writer knows");
            let database =
                state_delta::number_of(db).expect("the log holds writes to covered databases only");
            // A row written again: its last record stands.
            if let Some(row) = rows.get_mut(&(database, key.to_vec())) {
                row.after = value.map(<[u8]>::to_vec);
                return;
            }
            match before.kv_get_raw(db, key) {
                Ok(value_before) => {
                    rows.insert(
                        (database, key.to_vec()),
                        Row {
                            before: value_before,
                            after: value.map(<[u8]>::to_vec),
                        },
                    );
                }
                Err(e) => failed = Some(e.into()),
            }
        });
        time += started.elapsed();
    }
    let Some(block_id) = next_of(&job.closed, stopping) else {
        return Ok(None);
    };
    if let Some(e) = failed {
        return Err(e);
    }
    let started = Instant::now();
    let block_num = psibase::get_block_num(&block_id);
    let mut writer = state_delta::Writer::new(block_num, block_num);
    for ((database, key), row) in &rows {
        writer.change(
            *database,
            &Change {
                key,
                before: row.before.as_deref(),
                after: row.after.as_deref(),
            },
        );
    }
    let records = writer.counts;
    let bytes = writer.finish();
    let reference = state_delta::reference(&bytes);
    time += started.elapsed();
    Ok(Some((
        Made {
            reference,
            records,
            writes,
            written_bytes,
            thread_time: time,
        },
        bytes,
        block_id,
    )))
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
    let mut applied = Applied {
        first_block: reader.first_block,
        last_block: reader.last_block,
        records: [0; 3],
    };
    // The reader has refused every number the form does not define. Of
    // those it defines this node applies all but `events0` (2), which
    // here is the history index, each node's own.
    let covered = |database: u32| {
        state_delta::database_of(database).filter(|db| state_delta::is_covered(*db)).ok_or_else(|| {
            Error::msg(format!(
                "state delta: database {database} (events{}) is in the delta and is no part of the chain's state",
                database.saturating_sub(state_delta::EVENTS0)
            ))
        })
    };
    while let Some(record) = reader.next().map_err(malformed)? {
        match record {
            Record::Put {
                database: db,
                key,
                value,
            } => {
                let db = covered(db)?;
                if db == DbId::Native {
                    crate::native_functions::verify_native_row_of_delta(key, Some(value))?;
                }
                database.kv_put_raw(db, key, value)?;
                applied.records[0] += 1;
            }
            Record::Remove { database: db, key } => {
                let db = covered(db)?;
                if db == DbId::Native {
                    crate::native_functions::verify_native_row_of_delta(key, None)?;
                }
                database.kv_remove_raw(db, key)?;
                applied.records[1] += 1;
            }
            Record::Part {
                database: db,
                key,
                len,
                runs,
            } => {
                let db = covered(db)?;
                let Some(before) = database.kv_get_raw(db, key)? else {
                    return Err(Error::msg(
                        "state delta: a part record of a row that is not there",
                    ));
                };
                check(
                    before.len() == len,
                    "state delta: a part record of a row whose value has another length",
                )?;
                let after = state_delta::apply_part(&before, len, runs).map_err(malformed)?;
                if db == DbId::Native {
                    crate::native_functions::verify_native_row_of_delta(key, Some(&after))?;
                }
                database.kv_put_raw(db, key, &after)?;
                applied.records[2] += 1;
            }
        }
    }
    Ok(applied)
}

// ---- joining ---------------------------------------------------------------

/// The state of a node that joins by deltas after more deltas.
#[derive(Debug, Clone)]
pub struct Joined {
    /// The block the state is now the state of.
    pub head: psibase::BlockInfo,
    pub applied: Applied,
    /// Where the time went (a measurement): the id of the bytes (hashing);
    /// the records applied; the delta's file kept; the revision (the
    /// changes folded into the trees, the light tree); the publication
    /// (the head moved, the block before dropped).
    pub times: [Duration; 5],
}

/// Whether the head the status row names has the id of its header: of
/// the header's bytes as they lie in the row that was applied (P of
/// doc/consensus/header-v2.md), not of a header read from them and packed
/// again. `false` as well where those bytes are not exactly a header's.
fn head_id_is_of_its_header(database: &Database) -> Result<bool> {
    let Some(row) = database.kv_get_raw(
        psibase::StatusRow::DB,
        &psio::to_key(&psibase::status_key()),
    )?
    else {
        return Ok(false);
    };
    Ok(match psibase::packed_status_head(&row) {
        Ok(Some((header, id))) => {
            psibase::packed_header_block_id(header).is_ok_and(|of_bytes| of_bytes == id)
        }
        _ => false,
    })
}

/// One step of joining by deltas: [`apply_block_deltas`] of one delta.
pub fn apply_block_delta(
    system_context: &crate::system_context::SystemContext,
    writer: &crate::db::WriterPtr,
    bytes: &[u8],
    next_header: &psibase::BlockHeader,
    store: Option<&Path>,
) -> Result<Joined> {
    apply_block_deltas(system_context, writer, &[(bytes, next_header)], store)
}

/// Joining by deltas: the state of the store's head becomes the state of
/// a later block, by applying the deltas of the blocks between in native
/// code. No service runs.
///
/// `deltas` are those of the blocks after the store's head, in order,
/// each with the header of the block after its own; the caller has
/// checked that the headers belong to the chain (their hashes are linked
/// from a block the caller trusts). Checked here for each, before
/// anything of it is kept:
///
/// 1. the delta's bytes are the ones the header's `previousDelta` names
///    (the id of their IPFS file and their length);
/// 2. the delta is of one block, the one after the block before it (the
///    first block of a chain if the store has none);
/// 3. the state after it says its head is that block, with the id the
///    header has as `previous`, and that id is the id of the header the
///    state holds;
/// 4. that block builds on the block the state was the state of before
///    (the store's head, or the delta before it).
///
/// All of them are applied in one transaction of the store with the move
/// of the head (but a delta that changes the consensus begins and ends a
/// transaction of its own: the light tree of its block is made from the
/// block before). The state a transaction leaves records its last block
/// (the status row is a row of every delta): a node that stops part way
/// has applied a delta whole or not at all, and never applies one twice.
///
/// `store`: where this node keeps its deltas ([`directory_of`]). Each
/// delta is kept there, so the node can name the last one when it runs
/// the next block, and serve them all.
///
/// An error: the deltas of the transactions that were published stay
/// applied (the store's head says which); nothing else is kept.
pub fn apply_block_deltas(
    system_context: &crate::system_context::SystemContext,
    writer: &crate::db::WriterPtr,
    deltas: &[(&[u8], &psibase::BlockHeader)],
    store: Option<&Path>,
) -> Result<Joined> {
    use psibase::{status_key, StatusRow};
    let shared = &system_context.shared_database;
    let mut times = [Duration::ZERO; 5];
    let mut since = Instant::now();
    let mut lap = |i: usize| {
        let now = Instant::now();
        times[i] += now - since;
        since = now;
    };
    let mut total = Applied::default();
    let mut result_head = None;
    let mut next = 0;
    while next < deltas.len() {
        // One transaction of the store
        let database = Rc::new(Database::new(shared.clone(), shared.get_head()));
        let session = database.start_write_owned(writer.clone())?;
        let mut status: Option<StatusRow> = database.kv_get(StatusRow::DB, &status_key())?;
        let mut head: Option<psibase::BlockInfo> = None;
        let mut head_delta: Option<StateDeltaRef> = None;
        while next < deltas.len() {
            let (bytes, next_header) = deltas[next];
            let reference = state_delta::reference(bytes);
            lap(0);
            check(
                next_header.previousDelta == Some(reference),
                "state delta: these are not the bytes the header of the next block names",
            )?;
            let block_num = match status.as_ref().and_then(|status| status.head.as_ref()) {
                Some(head) => head.header.blockNum + 1,
                None => 2,
            };
            check(
                next_header.blockNum == block_num + 1,
                "state delta: the header is not of the block after the delta's",
            )?;
            let one = database.start_write(writer.clone())?;
            let applied = apply(&database, bytes)?;
            check(
                applied.first_block == block_num && applied.last_block == block_num,
                "state delta: not the delta of the block after this node's head",
            )?;
            let after: Option<StatusRow> = database.kv_get(StatusRow::DB, &status_key())?;
            let Some(new_head) = after.as_ref().and_then(|status| status.head.clone()) else {
                return Err(Error::msg("state delta: the state has no head block"));
            };
            check(
                new_head.header.blockNum == block_num,
                "state delta: the state is not the state of the delta's block",
            )?;
            // The block must build on the one whose state this is: a delta
            // of another fork's block of the same number is named by that
            // fork's header as well as this one is by its own.
            if let Some(before) = status.as_ref().and_then(|status| status.head.as_ref()) {
                check(
                    new_head.header.previous == before.blockId,
                    "state delta: the delta's block does not build on this node's head",
                )?;
            }
            check(
                new_head.blockId == next_header.previous,
                "state delta: the state is not the state of the block the next header builds on",
            )?;
            check(
                head_id_is_of_its_header(&database)?,
                "state delta: the state's head has another id than its header",
            )?;
            // The head the delta makes and the header that names the
            // delta each have the root of the deployment tree, and the
            // state's root row names the head's. (The root row is what is
            // compared: the rows of the tree came in the delta, each held
            // to its form, and are not walked.)
            let root = crate::header_validation::deployment_root(&new_head.header)?;
            crate::header_validation::deployment_root(next_header)?;
            crate::deployments::check_root(&database, root)?;
            let after = after.expect("checked");
            let changed = status
                .as_ref()
                .is_none_or(|before| before.consensus != after.consensus);
            if changed && head.is_some() {
                // It begins a transaction of its own: taken back here
                // (the nested session is abandoned) and applied again.
                drop(one);
                break;
            }
            one.commit()?;
            // The block's light tree, as executing the block leaves it
            // (`BlockContext::start`, `write_revision`): the auth services
            // of the outgoing producers are there while a consensus change
            // is under way, from the block that begins it.
            let had_next = status
                .as_ref()
                .is_some_and(|status| status.consensus.next.is_some());
            if after.consensus.next.is_none() {
                database.set_prev_auth_services(None)?;
            } else if !had_next
                && !after.consensus.current.services.is_empty()
                && database.get_prev_auth_services()?.is_none()
            {
                let base = database.get_base_auth_services()?;
                database.set_prev_auth_services(base.as_ref())?;
            }
            lap(1);
            if let Some(directory) = store {
                write_stored(directory, &new_head.blockId, bytes)
                    .map_err(|e| Error::msg(format!("{}: {e}", directory.display())))?;
            }
            lap(2);
            total.first_block = if total.last_block == 0 {
                applied.first_block
            } else {
                total.first_block
            };
            total.last_block = applied.last_block;
            for (sum, n) in total.records.iter_mut().zip(applied.records) {
                *sum += n;
            }
            status = Some(after);
            head = Some(new_head);
            head_delta = Some(reference);
            next += 1;
            if changed {
                break;
            }
        }
        let head = head.expect("a transaction has a delta");
        let revision = session.finish_revision(&head.blockId)?;
        lap(3);
        // One publication: the block's entry and the head. What names
        // the delta of the new head is a part of its entry: the node
        // holds the header of the next block to it.
        shared.set_head_with_delta(writer, revision, &head_delta.expect("with the head"))?;
        // The state of the block before is not kept.
        shared.remove_revisions(writer, &head.blockId)?;
        lap(4);
        result_head = Some(head);
    }
    let Some(head) = result_head else {
        return Err(Error::msg("state delta: no delta to apply"));
    };
    Ok(Joined {
        head,
        applied: total,
        times,
    })
}

/// Joining from a delta set (`doc/consensus/state-deltas.md`, section
/// 12): a store with no state becomes the state of the set's checkpoint
/// by applying the base, then each merged delta after it, in native
/// code. No service runs.
///
/// `deltas`: the canonical bytes of the set's deltas in the order of
/// their ranges; the caller has checked each against the link of the set
/// that names it. Checked here: the store has no state; the first delta
/// begins at the chain's first block (it is the base, or at a chain's
/// first checkpoints the level-L delta that will be: a remove in it
/// removes nothing, and a part in it refuses the set, since no row is
/// there); each begins after the one before; the last ends at
/// `checkpoint`; the state after them says its head is that block, and
/// the head's id is the id of its header.
///
/// All of it is one transaction of the store with the move of the head:
/// a node that stops part way has no state and begins again. (The design
/// applies the base in steps that record the last key written. Not
/// built.)
pub fn apply_set(
    system_context: &crate::system_context::SystemContext,
    writer: &crate::db::WriterPtr,
    deltas: &[&[u8]],
    checkpoint: u32,
) -> Result<Joined> {
    apply_set_naming(system_context, writer, deltas, checkpoint, None)
}

/// The delta of a set's last block, which the set's state does not hold
/// (`doc/consensus/state-deltas.md`, section 6): its canonical bytes, the
/// header of the block after it, and where this node keeps its deltas.
pub struct HeadDelta<'a> {
    pub bytes: &'a [u8],
    pub next_header: &'a psibase::BlockHeader,
    pub store: Option<&'a Path>,
}

/// [`apply_set`], and in the same publication what names the delta of the
/// checkpoint's own block is written to the head's entry: a node that
/// stops at any point has either no state or a head whose delta it can
/// name. Checked before anything is kept: the bytes are a delta of the
/// checkpoint's block alone and the ones the next header names; that
/// header is of the block after the checkpoint and builds on the head the
/// set's state names. The bytes are kept in `store` and not applied (the
/// set's state has them).
pub fn apply_set_with_head_delta(
    system_context: &crate::system_context::SystemContext,
    writer: &crate::db::WriterPtr,
    deltas: &[&[u8]],
    checkpoint: u32,
    head_delta: &HeadDelta<'_>,
) -> Result<Joined> {
    apply_set_naming(system_context, writer, deltas, checkpoint, Some(head_delta))
}

fn apply_set_naming(
    system_context: &crate::system_context::SystemContext,
    writer: &crate::db::WriterPtr,
    deltas: &[&[u8]],
    checkpoint: u32,
    head_delta: Option<&HeadDelta<'_>>,
) -> Result<Joined> {
    use psibase::{status_key, StatusRow};
    let shared = &system_context.shared_database;
    let mut times = [Duration::ZERO; 5];
    let started = Instant::now();
    let database = Rc::new(Database::new(shared.clone(), shared.get_head()));
    let session = database.start_write_owned(writer.clone())?;
    let status: Option<StatusRow> = database.kv_get(StatusRow::DB, &status_key())?;
    check(
        status.is_none(),
        "delta set: this store has a state already",
    )?;
    check(!deltas.is_empty(), "delta set: no delta")?;
    let mut total = Applied {
        first_block: 2,
        ..Default::default()
    };
    let mut next = 2u32;
    for bytes in deltas {
        let applied = apply(&database, bytes)?;
        check(
            applied.first_block == next,
            "delta set: a delta does not begin after the one before it",
        )?;
        next = applied
            .last_block
            .checked_add(1)
            .ok_or_else(|| Error::msg("delta set: a range that ends at the last block number"))?;
        total.last_block = applied.last_block;
        for (sum, n) in total.records.iter_mut().zip(applied.records) {
            *sum += n;
        }
    }
    check(
        total.last_block == checkpoint,
        "delta set: the deltas do not end at the checkpoint",
    )?;
    let after: Option<StatusRow> = database.kv_get(StatusRow::DB, &status_key())?;
    let Some(head) = after.as_ref().and_then(|status| status.head.clone()) else {
        return Err(Error::msg("delta set: the state has no head block"));
    };
    check(
        head.header.blockNum == checkpoint,
        "delta set: the state is not the state of the checkpoint",
    )?;
    check(
        head_id_is_of_its_header(&database)?,
        "delta set: the state's head has another id than its header",
    )?;
    // As for one delta: the head has the root of the deployment tree and
    // the state's root row names it.
    crate::deployments::check_root(
        &database,
        crate::header_validation::deployment_root(&head.header)?,
    )?;
    // The light tree of a block within a change of consensus holds the
    // auth services of the outgoing producers as they were when the
    // change began: a set does not carry them.
    check(
        after.expect("checked").consensus.next.is_none(),
        SET_WITHIN_CHANGE,
    )?;
    database.set_prev_auth_services(None)?;
    let named = match head_delta {
        Some(head_delta) => {
            let reference = state_delta::reference(head_delta.bytes);
            let range = Reader::new(head_delta.bytes).map_err(|e| Error::msg(e.to_string()))?;
            check(
                range.first_block == checkpoint && range.last_block == checkpoint,
                "delta set: not the delta of the checkpoint's own block",
            )?;
            check(
                head_delta.next_header.previousDelta == Some(reference),
                "delta set: the delta of the checkpoint's block is not the one the header of the next block names",
            )?;
            check(
                head_delta.next_header.blockNum == checkpoint.wrapping_add(1)
                    && head_delta.next_header.previous == head.blockId,
                "delta set: the state is not the state of the block the next header builds on",
            )?;
            crate::header_validation::deployment_root(head_delta.next_header)?;
            if let Some(directory) = head_delta.store {
                write_stored(directory, &head.blockId, head_delta.bytes)
                    .map_err(|e| Error::msg(format!("{}: {e}", directory.display())))?;
            }
            Some(reference)
        }
        None => None,
    };
    times[1] = started.elapsed();
    let at = Instant::now();
    let revision = session.finish_revision(&head.blockId)?;
    times[3] = at.elapsed();
    let at = Instant::now();
    match &named {
        Some(reference) => shared.set_head_with_delta(writer, revision, reference)?,
        None => shared.set_head(writer, revision)?,
    }
    shared.remove_revisions(writer, &head.blockId)?;
    times[4] = at.elapsed();
    Ok(Joined {
        head,
        applied: total,
        times,
    })
}

/// The last step of joining by deltas: the node's own rows that say where
/// its block log begins (it holds no block at or below `head`; the blocks
/// from the one after it come from peers and are run).
pub fn finish_join(
    system_context: &crate::system_context::SystemContext,
    writer: &crate::db::WriterPtr,
    head: &psibase::BlockInfo,
) -> Result<()> {
    let row = psibase::LogTruncateRow {
        start: head.header.blockNum,
    };
    system_context.shared_database.kv_write_subjective(
        writer,
        psibase::LogTruncateRow::DB,
        &[crate::db::SubjectiveWrite {
            key: psio::to_key(&row.key()),
            value: Some(psio::to_pssz(&row)),
        }],
    )?;
    Ok(())
}
