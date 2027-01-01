//! Joining by state deltas (`doc/consensus/state-deltas.md`, section 5):
//! a database with no state, or one that stopped part way through this,
//! is brought to one block below a peer's head by taking every block's
//! delta from the peer and applying it in native code. No service runs.
//! The node then starts on that database and runs blocks from there.
//!
//! Offered as the binary `psinoder-delta-sync` (`src/bin/`). The deltas
//! come over the node's stream ([`delta_sync_stream`], `delta_stream.rs`);
//! [`delta_sync`] asks for each with a request of its own
//! (`/native/admin/rs/state-delta/`, `http.rs`) and is kept to measure
//! the stream against.
//!
//! What is checked: the headers link to each other by hash, up to the
//! trusted head if one is given; each delta is the one the next header
//! names; the state after each delta is the state of the block that
//! header builds on (`state_deltas::apply_block_delta`). What is not: the
//! producers' signatures on the headers (light validation). Without a
//! trusted head the chain is the peer's word.

use psibase::{BlockHeader, BlockNum, Checksum256, StatusRow};
use psinode_native::db::{Database, SharedDatabase};
use psinode_native::state_deltas;
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// What a sync did.
#[derive(Debug, Clone, Default)]
pub struct Synced {
    /// The head before, if there was one, and after.
    pub from: Option<BlockNum>,
    pub head: Option<(BlockNum, Checksum256)>,
    pub deltas: u64,
    pub delta_bytes: u64,
    /// Records applied, by kind: put, remove, part.
    pub records: [u64; 3],
    pub fetching: Duration,
    pub applying: Duration,
    /// Joined from a delta set: its checkpoint, its id, its deltas and
    /// their bytes, the records applied from them (put, remove, part) and
    /// the time applying them took (the id of every chunk checked is in
    /// `fetching`).
    pub set: Option<JoinedSet>,
}

#[derive(Debug, Clone, Default)]
pub struct JoinedSet {
    pub checkpoint: BlockNum,
    pub id: Checksum256,
    pub deltas: usize,
    pub bytes: u64,
    pub records: [u64; 3],
    pub checking: Duration,
    pub applying: Duration,
}

/// Fetches what follows [`crate::http::STATE_DELTA_TARGET`]. `None`: the
/// peer does not have it.
pub type Fetch<'a> = &'a mut dyn FnMut(&str) -> Result<Option<Vec<u8>>, String>;

pub fn delta_sync(
    database: &Path,
    fetch: Fetch<'_>,
    trusted_head: Option<Checksum256>,
    notes: &mut Vec<String>,
) -> Result<Synced, String> {
    std::fs::create_dir_all(database).map_err(|e| format!("{}: {e}", database.display()))?;
    let config = DatabaseConfig::with_sizes(32 * 1024 * 1024);
    let shared = SharedDatabase::open_to_join(database, &config, OpenMode::Resize)
        .map_err(|e| format!("{}: {e}", database.display()))?;
    // (a system context to name the store; nothing is ever executed in it)
    let wasm_cache = WasmCache::new(1, None).map_err(|e| e.to_string())?;
    let system_context = Rc::new(SystemContext::new(shared.clone(), wasm_cache));
    let writer = shared.create_writer();
    let store = state_deltas::directory_of(&shared.directory());

    let local_head = {
        let db = Database::new(shared.clone(), shared.get_head());
        let _reading = db.start_read().map_err(|e| e.to_string())?;
        db.kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key())
            .map_err(|e| e.to_string())?
            .and_then(|status| status.head)
    };
    let mut result = Synced {
        from: local_head.as_ref().map(|head| head.header.blockNum),
        ..Default::default()
    };
    let first = result.from.map_or(2, |n| n + 1);

    // The headers: of block first + 1 and on, each linked to the one before.
    let started = Instant::now();
    let mut headers: Vec<BlockHeader> = Vec::new();
    let mut found_trusted = false;
    loop {
        let number = first + headers.len() as u32;
        let Some(bytes) = fetch(&format!("{number}/next-header"))? else {
            break;
        };
        // P: the id of the bytes the peer gave
        let header_id = psibase::packed_header_block_id(&bytes)
            .map_err(|e| format!("the header of block {}: {e}", number + 1))?;
        let header: BlockHeader = psibase::exact_pssz(&bytes)
            .map_err(|e| format!("the header of block {}: {e}", number + 1))?;
        if header.blockNum != number + 1 {
            return Err(format!(
                "asked for the header of block {}, given that of block {}",
                number + 1,
                header.blockNum
            ));
        }
        if let Some(before) = headers.last() {
            if psibase::block_id(before) != header.previous {
                return Err(format!(
                    "the header of block {} does not build on the header of block {}",
                    header.blockNum, number
                ));
            }
        } else if let Some(head) = &local_head {
            if head.blockId != header.previous {
                return Err(format!(
                    "the peer's block {} does not build on this database's head",
                    header.blockNum
                ));
            }
        }
        let is_trusted = trusted_head.is_some_and(|id| id == header_id);
        headers.push(header);
        if is_trusted {
            found_trusted = true;
            break;
        }
    }
    match trusted_head {
        Some(id) if !found_trusted => {
            return Err(format!("the peer's chain does not reach the trusted block {}", psio::hex::to_hex(&id)));
        }
        Some(_) => {}
        None => notes.push(
            "no trusted head was given: the headers are linked to each other and taken on the peer's word".to_string(),
        ),
    }
    result.fetching += started.elapsed();

    let mut head = None;
    if !headers.is_empty() {
        state_deltas::mark_join(database, trusted_head.as_ref())
            .map_err(|e| format!("{}: {e}", state_deltas::join_mark(database).display()))?;
    }
    for (i, next) in headers.iter().enumerate() {
        let number = first + i as u32;
        let started = Instant::now();
        let Some(bytes) = fetch(&number.to_string())? else {
            return Err(format!(
                "the peer has the header of block {} and not the state delta of block {number}",
                number + 1
            ));
        };
        result.fetching += started.elapsed();
        let started = Instant::now();
        let joined =
            state_deltas::apply_block_delta(&system_context, &writer, &bytes, next, Some(&store))
                .map_err(|e| format!("block {number}: {e}"))?;
        result.applying += started.elapsed();
        result.deltas += 1;
        result.delta_bytes += bytes.len() as u64;
        for (sum, n) in result.records.iter_mut().zip(joined.applied.records) {
            *sum += n;
        }
        head = Some(joined.head);
    }
    if let Some(head) = &head {
        state_deltas::finish_join(&system_context, &writer, head).map_err(|e| e.to_string())?;
    }
    result.head = head
        .or(local_head)
        .map(|head| (head.header.blockNum, head.blockId));
    state_deltas::unmark_join(database)
        .map_err(|e| format!("{}: {e}", state_deltas::join_mark(database).display()))?;
    Ok(result)
}

/// How [`Join`] groups what it applies: the deltas received are applied,
/// and the state published, when this many wait or their bytes reach this
/// (and at the end of the stream).
#[derive(Debug, Clone, Copy)]
pub struct Batch {
    pub deltas: usize,
    pub bytes: usize,
}

impl Default for Batch {
    fn default() -> Batch {
        Batch {
            deltas: 64,
            bytes: 8 << 20,
        }
    }
}

trait Link: std::io::Read + std::io::Write {}
impl<T: std::io::Read + std::io::Write> Link for T {}

/// What a [`Join`] is to do.
#[derive(Debug, Clone, Copy, Default)]
pub struct JoinOptions {
    /// A database with no state asks for a delta set
    /// (`doc/consensus/state-deltas.md`, section 12).
    pub from_set: bool,
    /// The join stops at the block before this one, and fails if the
    /// stream's headers do not lead to it. A set is asked for from before
    /// it.
    pub trusted_head: Option<Checksum256>,
    pub batch: Batch,
    /// The only delta set that is taken: the one of this checkpoint with
    /// this id, which a header of an irreversible block names
    /// (`crate::delta_proof`). Then `trusted_head` is that block.
    pub attested: Option<(BlockNum, Checksum256)>,
    /// A set is asked for from before this block, where that is lower
    /// than what the trusted head asks: the set at this checkpoint was
    /// refused (`state_deltas::SET_WITHIN_CHANGE`).
    pub set_before: Option<BlockNum>,
}

/// What a [`Join`] has just done, for whoever watches it.
#[derive(Debug, Clone, Copy)]
pub enum Progress {
    /// The set's block is here and is the one its id names.
    Set {
        checkpoint: BlockNum,
        id: Checksum256,
        deltas: usize,
    },
    /// A chunk of the set's delta `entry` was checked and written (`of`
    /// deltas in the set; `bytes` of the set so far).
    Chunk { entry: usize, of: usize, bytes: u64 },
    /// Every delta of the set is here and checked; nothing is applied yet.
    SetWhole { checkpoint: BlockNum },
    /// The set is applied: the head is its checkpoint.
    SetApplied { checkpoint: BlockNum },
    /// A group of block deltas is applied: the head, and the block deltas
    /// applied so far.
    Group { head: BlockNum, deltas: u64 },
}

/// A set being taken: its schedule, the entry and the chunks of it so
/// far, the file being written.
struct Taking {
    schedule: psinode_native::state_delta_set::Schedule,
    directory: Vec<u8>,
    entry: usize,
    chunks: Vec<(psibase::files_format::Digest, u32)>,
    file: Option<(std::fs::File, std::path::PathBuf)>,
}

/// Joining by state deltas, a message of the stream at a time
/// (`crate::delta_stream`): the joiner's side, with no connection in it.
/// [`delta_sync_stream`] and the node (`crate::delta_join`) feed it the
/// messages of a peer; the tests feed it messages of their own.
///
/// Each delta is checked and applied as [`delta_sync`] does, in groups
/// ([`Batch`]): a group is applied whole, with the move of the head, or
/// not at all. A join that is stopped at any point is taken up by a new
/// `Join` on the same database: it asks for what follows the database's
/// head, so no delta is applied twice.
///
/// From a set ([`JoinOptions::from_set`], a database with no state): the
/// base and the merged deltas after it are checked chunk by chunk and
/// file by file against the set and kept; they are applied only when the
/// delta of the set's last block has come too, in one transaction of the
/// store with what names that delta (`state_deltas::apply_set_with_head_delta`).
/// A join stopped before that has no state and begins again; one stopped
/// after it has a head whose delta it can name. The set id is the
/// peer's word: nothing attests it yet.
///
/// With a trusted head the join stops at the block before it. The headers
/// are not all there before the first delta is applied: a stream whose
/// block of that number is another block is refused when that header
/// comes, and what was applied before it is the peer's word (the error
/// says so). The caller that can should ask the peer for that header
/// first (`crate::delta_join`).
pub struct Join {
    /// The database's directory, and whether this join has put its mark
    /// there (`state_deltas::join_mark`).
    database: std::path::PathBuf,
    marked: bool,
    /// The checkpoint of the set this join was given and refused because
    /// it is within a change of consensus: nothing was applied.
    pub within_change: Option<BlockNum>,
    system_context: Rc<SystemContext>,
    writer: psinode_native::db::WriterPtr,
    store: std::path::PathBuf,
    merged: std::path::PathBuf,
    options: JoinOptions,
    local_head: Option<psibase::BlockInfo>,
    result: Synced,
    /// The block whose delta comes next.
    expected: BlockNum,
    /// The id of the last header received: the next one builds on it.
    last_header: Option<Checksum256>,
    waiting: Vec<(Vec<u8>, BlockHeader)>,
    waiting_bytes: usize,
    head: Option<psibase::BlockInfo>,
    found_trusted: bool,
    /// What the peer said when it ended the stream with an error.
    failed: Option<String>,
    taking: Option<Taking>,
    /// A set whose deltas are all here and checked, and which waits for
    /// the delta of its last block.
    whole: Option<Taking>,
    since: Instant,
}

impl Join {
    /// Opens (or creates) the database at `database`. It must not be open
    /// anywhere else.
    pub fn open(
        database: &Path,
        config: &DatabaseConfig,
        options: JoinOptions,
    ) -> Result<Join, String> {
        std::fs::create_dir_all(database).map_err(|e| format!("{}: {e}", database.display()))?;
        let shared = SharedDatabase::open_to_join(database, config, OpenMode::Resize)
            .map_err(|e| format!("{}: {e}", database.display()))?;
        // (a system context to name the store; nothing is ever executed in it)
        let wasm_cache = WasmCache::new(1, None).map_err(|e| e.to_string())?;
        let system_context = Rc::new(SystemContext::new(shared.clone(), wasm_cache));
        let writer = shared.create_writer();
        let store = state_deltas::directory_of(&shared.directory());
        let database = database.to_path_buf();
        let local_head = {
            let db = Database::new(shared.clone(), shared.get_head());
            let _reading = db.start_read().map_err(|e| e.to_string())?;
            db.kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key())
                .map_err(|e| e.to_string())?
                .and_then(|status| status.head)
        };
        let from = local_head.as_ref().map(|head| head.header.blockNum);
        Ok(Join {
            database,
            marked: false,
            within_change: None,
            system_context,
            writer,
            merged: psinode_native::state_delta_merger::merged_directory(&store),
            store,
            options,
            result: Synced {
                from,
                ..Default::default()
            },
            expected: from.map_or(2, |n| n + 1),
            local_head,
            last_header: None,
            waiting: Vec::new(),
            waiting_bytes: 0,
            head: None,
            found_trusted: false,
            failed: None,
            taking: None,
            whole: None,
            since: Instant::now(),
        })
    }

    /// The mark of an unfinished join is put, and synced, before the
    /// first thing of this join is applied.
    fn mark(&mut self) -> Result<(), String> {
        if !self.marked {
            state_deltas::mark_join(&self.database, self.options.trusted_head.as_ref()).map_err(
                |e| format!("{}: {e}", state_deltas::join_mark(&self.database).display()),
            )?;
            self.marked = true;
        }
        Ok(())
    }

    /// Whether the database held an unfinished join, or holds this one.
    pub fn is_marked(&self) -> bool {
        state_deltas::join_is_unfinished(&self.database)
    }

    /// The join has ended at the block it was for: the mark is removed.
    pub fn unmark(&mut self) -> Result<(), String> {
        self.marked = false;
        state_deltas::unmark_join(&self.database)
            .map_err(|e| format!("{}: {e}", state_deltas::join_mark(&self.database).display()))
    }

    /// The head of the database as it is now.
    pub fn head(&self) -> Option<(BlockNum, Checksum256)> {
        self.head
            .as_ref()
            .or(self.local_head.as_ref())
            .map(|head| (head.header.blockNum, head.blockId))
    }

    /// The block of the database's block log with this number, if it has it.
    pub fn block_id_of(&self, number: BlockNum) -> Result<Option<Checksum256>, String> {
        let shared = &self.system_context.shared_database;
        let db = Database::new(shared.clone(), shared.get_head());
        let _reading = db.start_read().map_err(|e| e.to_string())?;
        Ok(db
            .get_block_header(number)
            .map_err(|e| e.to_string())?
            .map(|header| psibase::block_id(&header)))
    }

    fn trusted_num(&self) -> Option<BlockNum> {
        self.options
            .trusted_head
            .map(|id| psibase::get_block_num(&id))
    }

    /// What this join asks the peer for: the one text message of the
    /// stream.
    pub fn request(&self) -> crate::delta_stream::Request {
        match &self.local_head {
            Some(head) => crate::delta_stream::Request {
                after: head.header.blockNum,
                id: Some(head.blockId),
                set: false,
                before: None,
            },
            None => crate::delta_stream::Request {
                after: 1,
                id: None,
                set: self.options.from_set,
                before: match self.options.attested {
                    // (the newest set before the block after the checkpoint)
                    Some((through, _)) => Some(through + 1),
                    None => match (self.trusted_num(), self.options.set_before) {
                        (Some(trusted), Some(before)) => Some(trusted.min(before)),
                        (trusted, before) => trusted.or(before),
                    },
                }
                .filter(|_| self.options.from_set),
            },
        }
    }

    fn apply(&mut self, progress: &mut dyn FnMut(Progress)) -> Result<(), String> {
        if self.waiting.is_empty() {
            return Ok(());
        }
        self.mark()?;
        let started = Instant::now();
        let group: Vec<(&[u8], &BlockHeader)> = self
            .waiting
            .iter()
            .map(|(bytes, header)| (&bytes[..], header))
            .collect();
        let first = group[0].1.blockNum - 1;
        let joined = state_deltas::apply_block_deltas(
            &self.system_context,
            &self.writer,
            &group,
            Some(&self.store),
        )
        .map_err(|e| format!("blocks {first} to {}: {e}", first + group.len() as u32 - 1))?;
        self.result.applying += started.elapsed();
        self.result.deltas += group.len() as u64;
        for (sum, n) in self.result.records.iter_mut().zip(joined.applied.records) {
            *sum += n;
        }
        // (where the block log begins: written with every group, so that a
        // join stopped after any of them leaves a database a node can
        // start on)
        state_deltas::finish_join(&self.system_context, &self.writer, &joined.head)
            .map_err(|e| e.to_string())?;
        progress(Progress::Group {
            head: joined.head.header.blockNum,
            deltas: self.result.deltas,
        });
        self.head = Some(joined.head);
        self.waiting.clear();
        self.waiting_bytes = 0;
        Ok(())
    }

    /// The header that came with a delta is of the chain as far as this
    /// join can tell: it builds on the header before, and if it is of the
    /// trusted block's number it is the trusted block. `true`: it is the
    /// trusted block.
    /// `id`: the header's id, of the bytes it came as (P).
    fn link(&mut self, header: &BlockHeader, id: Checksum256) -> Result<bool, String> {
        let block = header.blockNum.wrapping_sub(1);
        if self.last_header.is_some_and(|id| id != header.previous) {
            return Err(format!(
                "the header of block {} does not build on the header of block {block}",
                header.blockNum
            ));
        }
        if let Some(trusted) = self.options.trusted_head {
            let number = psibase::get_block_num(&trusted);
            if header.blockNum == number && id != trusted {
                return Err(format!(
                    "block {number} of the peer's chain is {}, not the trusted block {}: nothing more of it is applied{}",
                    psio::hex::to_hex(&id),
                    psio::hex::to_hex(&trusted),
                    self.unvouched()
                ));
            }
            if header.blockNum > number {
                return Err(format!(
                    "the stream is past the trusted block {} without having given it{}",
                    psio::hex::to_hex(&trusted),
                    self.unvouched()
                ));
            }
        }
        self.last_header = Some(id);
        Ok(self.options.trusted_head == Some(id))
    }

    /// What an error that ends a join says of the state this join applied
    /// before it.
    fn unvouched(&self) -> String {
        match (self.head.as_ref(), self.result.from) {
            (Some(head), from) if from != Some(head.header.blockNum) => {
                format!(
                    " (the state this join applied, to block {}, is the peer's word)",
                    head.header.blockNum
                )
            }
            _ => String::new(),
        }
    }

    /// One binary message of the stream. `true`: the join needs no more
    /// (it is at the block before the trusted head, or the stream ended).
    /// An error ends the join: what was applied before it stays, each
    /// group whole.
    pub fn frame(
        &mut self,
        frame: &[u8],
        progress: &mut dyn FnMut(Progress),
    ) -> Result<bool, String> {
        use crate::delta_stream::{
            read_delta_frame, FRAME_CHUNK, FRAME_DELTA, FRAME_END, FRAME_ERROR, FRAME_SET,
        };
        use psinode_native::state_delta_merger::{sets_directory, state_file};
        use psinode_native::state_delta_set::{
            file_of, keep_schedule, made_of, set_directory, set_id, Mapped, Schedule,
        };
        use std::io::Write;
        match frame.first() {
            Some(&FRAME_SET) => {
                if self.local_head.is_some()
                    || self.taking.is_some()
                    || self.whole.is_some()
                    || self.head.is_some()
                    || self.result.deltas != 0
                    || !self.waiting.is_empty()
                    || !self.options.from_set
                    || frame.len() < 41
                {
                    return Err("a delta set where none comes".to_string());
                }
                let checkpoint = u32::from_le_bytes(frame[1..5].try_into().expect("4"));
                let id: Checksum256 = frame[5..37].try_into().expect("32");
                let block_len = u32::from_le_bytes(frame[37..41].try_into().expect("4")) as usize;
                if frame.len() < 41 + block_len {
                    return Err("a delta set that is cut short".to_string());
                }
                let block = &frame[41..41 + block_len];
                if let Some((through, attested)) =
                    self.options.attested.filter(|a| *a != (checkpoint, id))
                {
                    return Err(format!(
                        "the delta set is the one at block {checkpoint}, {}, not the attested one at block {through}, {}: nothing of it is applied",
                        psio::hex::to_hex(&id).to_lowercase(),
                        psio::hex::to_hex(&attested).to_lowercase()
                    ));
                }
                // A set was asked for from before a block (the one at that
                // block was refused): one that is not below it is not
                // what was asked for, whatever the node is. Without this
                // a node that does not heed `before` would be given the
                // refused set again, for ever.
                if let Some(before) = self
                    .options
                    .set_before
                    .filter(|before| checkpoint >= *before)
                {
                    return Err(format!(
                        "the delta set is at block {checkpoint}, which is not below block {before}, where a set was asked for from before: nothing of it is applied"
                    ));
                }
                if set_id(block) != id {
                    return Err("the delta set's block is not the one its id names".to_string());
                }
                let text = std::str::from_utf8(&frame[41 + block_len..])
                    .map_err(|_| "the delta set's state is not text".to_string())?;
                let schedule = Schedule::from_text(text, |_| None)?;
                // Every delta's id, size and place are now known from the
                // block the id names.
                if schedule.checkpoint != Some(checkpoint)
                    || schedule.entries.is_empty()
                    || set_directory(&schedule.entries) != block
                {
                    return Err("the delta set's state is not of the set".to_string());
                }
                // The headers after the set must lead to the trusted block.
                if let Some(number) = self.trusted_num().filter(|number| checkpoint >= *number) {
                    return Err(format!(
                        "the delta set is at block {checkpoint}, which is not below the trusted block {number}: nothing of it is applied"
                    ));
                }
                std::fs::create_dir_all(&self.merged)
                    .map_err(|e| format!("{}: {e}", self.merged.display()))?;
                self.result.set = Some(JoinedSet {
                    checkpoint,
                    id,
                    deltas: schedule.entries.len(),
                    ..Default::default()
                });
                progress(Progress::Set {
                    checkpoint,
                    id,
                    deltas: schedule.entries.len(),
                });
                self.taking = Some(Taking {
                    schedule,
                    directory: block.to_vec(),
                    entry: 0,
                    chunks: Vec::new(),
                    file: None,
                });
                Ok(false)
            }
            Some(&FRAME_CHUNK) => {
                let Some(taken) = self.taking.as_mut().filter(|_| frame.len() >= 9) else {
                    return Err("a piece of a delta set where none comes".to_string());
                };
                let entry = &taken.schedule.entries[taken.entry];
                let index = u32::from_le_bytes(frame[1..5].try_into().expect("4")) as usize;
                let chunk = u32::from_le_bytes(frame[5..9].try_into().expect("4")) as usize;
                let bytes = &frame[9..];
                let had: u64 = taken.chunks.iter().map(|c| c.1 as u64).sum();
                let left = entry.made.reference.size - had;
                if index != taken.entry
                    || chunk != taken.chunks.len()
                    || bytes.len() as u64 != left.min(psinode_native::state_delta::CHUNK as u64)
                {
                    return Err(format!(
                        "not the next piece of the delta of blocks {} to {}",
                        entry.first, entry.last
                    ));
                }
                let checking = Instant::now();
                taken
                    .chunks
                    .push((psibase::sha256(bytes).into(), bytes.len() as u32));
                let set = self.result.set.as_mut().expect("with the set");
                set.checking += checking.elapsed();
                set.bytes += bytes.len() as u64;
                if taken.file.is_none() {
                    let path = self.merged.join(format!("{}.partial", entry.name()));
                    let file = std::fs::File::create(&path)
                        .map_err(|e| format!("{}: {e}", path.display()))?;
                    taken.file = Some((file, path));
                }
                let (file, path) = taken.file.as_mut().expect("made");
                file.write_all(bytes)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                if had + bytes.len() as u64 == entry.made.reference.size {
                    // The file is whole: its tree must be the one the set links.
                    if made_of(&taken.chunks) != entry.made {
                        let (_, path) = taken.file.take().expect("made");
                        let _ = std::fs::remove_file(&path);
                        return Err(format!(
                            "the delta of blocks {} to {} is not the one the set names: nothing of the set is applied",
                            entry.first, entry.last
                        ));
                    }
                    let (file, path) = taken.file.take().expect("made");
                    drop(file);
                    let to = file_of(&self.merged, &entry.made.reference.id);
                    std::fs::rename(&path, &to).map_err(|e| format!("{}: {e}", to.display()))?;
                    taken.chunks.clear();
                    taken.entry += 1;
                }
                progress(Progress::Chunk {
                    entry: index,
                    of: taken.schedule.entries.len(),
                    bytes: set.bytes,
                });
                if taken.entry == taken.schedule.entries.len() {
                    // Every delta of the set is here and checked. They are
                    // applied when the delta of the set's last block has
                    // come: the head must be one this node can name the
                    // delta of.
                    let checkpoint = set.checkpoint;
                    self.whole = self.taking.take();
                    self.expected = checkpoint;
                    self.result.fetching += self.since.elapsed();
                    self.since = Instant::now();
                    progress(Progress::SetWhole { checkpoint });
                }
                Ok(false)
            }
            Some(&FRAME_DELTA) if self.taking.is_some() => {
                Err("a block's delta before the delta set is whole".to_string())
            }
            Some(&FRAME_DELTA) if self.whole.is_some() => {
                // The delta of the checkpoint's own block: the set's state
                // has it already. It is kept, with what names it, in the
                // publication that makes the set's state the head.
                let delta = read_delta_frame(frame)?;
                let expected = self.expected;
                if delta.block_num != expected || delta.next_header.blockNum != expected + 1 {
                    return Err(format!(
                        "block {expected}: not the delta of the delta set's last block"
                    ));
                }
                let found = self.link(&delta.next_header, delta.next_id)?;
                let taken = self.whole.take().expect("checked");
                self.result.fetching += self.since.elapsed();
                let started = Instant::now();
                let mut maps = Vec::new();
                for entry in &taken.schedule.entries {
                    let path = file_of(&self.merged, &entry.made.reference.id);
                    maps.push(Mapped::open(&path).map_err(|e| format!("{}: {e}", path.display()))?);
                }
                let slices: Vec<&[u8]> = maps.iter().map(|m| m.as_ref()).collect();
                self.mark()?;
                // The node that starts on this database goes on merging
                // from here: the schedule is its own before the state is
                // (a join stopped between the two has no state and takes
                // a set again, which replaces this).
                let sets = sets_directory(&self.store);
                std::fs::create_dir_all(&sets).map_err(|e| format!("{}: {e}", sets.display()))?;
                let set_file = sets.join(format!("{expected:08x}.set"));
                std::fs::write(&set_file, &taken.directory)
                    .map_err(|e| format!("{}: {e}", set_file.display()))?;
                keep_schedule(&sets, &taken.schedule)?;
                let state = state_file(&self.store);
                let partial = state.with_extension("partial");
                std::fs::write(&partial, taken.schedule.to_text())
                    .and_then(|()| std::fs::rename(&partial, &state))
                    .map_err(|e| format!("{}: {e}", state.display()))?;
                let joined = state_deltas::apply_set_with_head_delta(
                    &self.system_context,
                    &self.writer,
                    &slices,
                    expected,
                    &state_deltas::HeadDelta {
                        bytes: delta.delta,
                        next_header: &delta.next_header,
                        store: Some(&self.store),
                    },
                )
                .map_err(|e| {
                    let e = e.to_string();
                    if e.contains(state_deltas::SET_WITHIN_CHANGE) {
                        self.within_change = Some(expected);
                    }
                    // Nothing of the set is applied: the database is as
                    // it was, and has no join in it. What the set wrote
                    // before it was applied goes too, whatever it was
                    // refused for: its directory block, its schedule, the
                    // merge state and the files of its deltas. A node
                    // that started on this database would otherwise give
                    // the refused set to a joiner that asks.
                    if self.local_head.is_none() {
                        let _ = std::fs::remove_file(&set_file);
                        let _ = std::fs::remove_file(
                            psinode_native::state_delta_set::schedule_file(&sets, expected),
                        );
                        let _ = std::fs::remove_file(&state);
                        for entry in &taken.schedule.entries {
                            let _ = std::fs::remove_file(file_of(
                                &self.merged,
                                &entry.made.reference.id,
                            ));
                        }
                        let _ = self.unmark();
                    }
                    format!("the delta set at block {expected}: {e}")
                })?;
                state_deltas::finish_join(&self.system_context, &self.writer, &joined.head)
                    .map_err(|e| e.to_string())?;
                let set = self.result.set.as_mut().expect("with the set");
                set.records = joined.applied.records;
                set.applying = started.elapsed();
                self.head = Some(joined.head);
                self.expected += 1;
                self.found_trusted = found;
                self.since = Instant::now();
                progress(Progress::SetApplied {
                    checkpoint: expected,
                });
                Ok(found)
            }
            Some(&FRAME_DELTA) => {
                if self.options.attested.is_some()
                    && self.local_head.is_none()
                    && self.head.is_none()
                {
                    return Err("the node gave no delta set where the attested one comes: nothing is applied".to_string());
                }
                let delta = read_delta_frame(frame)?;
                let expected = self.expected;
                if delta.block_num != expected {
                    return Err(format!(
                        "the stream gave block {} where block {expected} comes",
                        delta.block_num
                    ));
                }
                if delta.next_header.blockNum != expected + 1
                    || delta.next_header.previousDelta != Some(delta.reference)
                {
                    return Err(format!(
                        "block {expected}: the message's header does not name the message's delta"
                    ));
                }
                let found = self.link(&delta.next_header, delta.next_id)?;
                self.result.delta_bytes += delta.delta.len() as u64;
                self.waiting_bytes += delta.delta.len();
                self.waiting.push((delta.delta.to_vec(), delta.next_header));
                self.expected += 1;
                self.found_trusted = found;
                self.result.fetching += self.since.elapsed();
                if found
                    || self.waiting.len() >= self.options.batch.deltas
                    || self.waiting_bytes >= self.options.batch.bytes
                {
                    self.apply(progress)?;
                }
                self.since = Instant::now();
                Ok(found)
            }
            Some(&FRAME_END) => {
                self.result.fetching += self.since.elapsed();
                self.apply(progress)?;
                Ok(true)
            }
            Some(&FRAME_ERROR) => {
                self.failed = Some(String::from_utf8_lossy(&frame[1..]).into_owned());
                self.result.fetching += self.since.elapsed();
                self.apply(progress)?;
                Ok(true)
            }
            _ => Err("not a message of the state delta stream".to_string()),
        }
    }

    /// After the last message ([`Self::frame`] gave `true`): what the join
    /// did, or why it is not where it was to end.
    /// The join is over. `Ok`: it ended as it should (with a trusted head:
    /// at the block before it, every header after what was applied
    /// having led to it), and the mark of an unfinished join is removed.
    pub fn finish(mut self, notes: &mut Vec<String>) -> Result<Synced, String> {
        let database = self.database.clone();
        let synced = self.finish_checked(notes)?;
        // (for tests: the join has ended at its block and its mark is
        // still there)
        pause_for("unmark");
        state_deltas::unmark_join(&database)
            .map_err(|e| format!("{}: {e}", state_deltas::join_mark(&database).display()))?;
        Ok(synced)
    }

    fn finish_checked(&mut self, notes: &mut Vec<String>) -> Result<Synced, String> {
        if self.taking.is_some() {
            return Err(self
                .failed
                .take()
                .unwrap_or_else(|| "the stream ended before the delta set was whole".to_string()));
        }
        if self.whole.is_some() {
            return Err(self.failed.take().unwrap_or_else(|| {
                "the stream ended before the delta of the delta set's last block: nothing of the set is applied".to_string()
            }));
        }
        self.result.head = self.head();
        if let Some(e) = self.failed.take() {
            return Err(e);
        }
        // A join that was at the block before the trusted one when it
        // began (one that is run again after it ended) has nothing to
        // take: the stream gives the header of the trusted block only with
        // the delta of the block before it.
        let was_there = self
            .trusted_num()
            .is_some_and(|number| self.result.from.is_some_and(|from| from + 1 >= number));
        if was_there && self.result.deltas == 0 {
            notes.push(format!(
                "the database was at block {} already, at or past the block before the trusted block: nothing was taken",
                self.result.from.unwrap_or(0)
            ));
            return Ok(self.result.clone());
        }
        match self.options.trusted_head {
            Some(id) if !self.found_trusted && self.result.head.is_none_or(|(_, head)| head != id) => Err(format!(
                "the stream did not reach the trusted block {}: the state applied (to block {}) is the peer's word",
                psio::hex::to_hex(&id),
                self.result.head.map_or(0, |(n, _)| n)
            )),
            Some(_) => Ok(self.result.clone()),
            None => {
                notes.push("no trusted head was given: the headers are linked to each other and taken on the peer's word".to_string());
                Ok(self.result.clone())
            }
        }
    }
}

/// For tests, `PSINODE_RS_TEST_DELTA_JOIN_PAUSE=STAGE:MS`: the join
/// sleeps `MS` milliseconds each time it is at `STAGE`, after it has
/// logged `Delta join: at STAGE` (the stages: `crate::delta_join`).
pub fn pause_for(stage: &str) {
    let Ok(text) = std::env::var("PSINODE_RS_TEST_DELTA_JOIN_PAUSE") else {
        return;
    };
    let Some((at, ms)) = text.split_once(':') else {
        return;
    };
    if at == stage {
        log::info!(target: "psinode", "Delta join: at {stage}");
        std::thread::sleep(Duration::from_millis(ms.parse().unwrap_or(0)));
    }
}

/// Feeds `join` the stream of the node at `address` (`host:port` of its
/// HTTP listener, or the path of its unix socket; `crate::delta_stream`):
/// one WebSocket, every message as it comes, until the join needs no
/// more. `read_timeout`: how long a message is waited for.
pub fn run_stream(
    join: &mut Join,
    address: &str,
    host: &str,
    read_timeout: Option<Duration>,
    progress: &mut dyn FnMut(Progress),
) -> Result<(), String> {
    use crate::delta_stream::STATE_DELTA_STREAM_TARGET;
    use psinode_http::tungstenite::{self, protocol::WebSocketConfig, Message};
    let error = |e: std::io::Error| format!("{address}: {e}");
    let link: Box<dyn Link> = if address.contains('/') {
        let link = std::os::unix::net::UnixStream::connect(address).map_err(error)?;
        link.set_read_timeout(read_timeout).map_err(error)?;
        Box::new(link)
    } else {
        let link = std::net::TcpStream::connect(address).map_err(error)?;
        let _ = link.set_nodelay(true);
        link.set_read_timeout(read_timeout).map_err(error)?;
        Box::new(link)
    };
    // (a delta is one message; the largest is as large as the largest block's writes)
    let limits = WebSocketConfig::default()
        .max_message_size(Some(1 << 30))
        .max_frame_size(Some(1 << 30));
    let (mut socket, _) = tungstenite::client::client_with_config(
        format!("ws://{host}{STATE_DELTA_STREAM_TARGET}"),
        link,
        Some(limits),
    )
    .map_err(|e| format!("{address}: {e}"))?;
    socket
        .send(Message::Text(join.request().to_text().into()))
        .map_err(|e| format!("{address}: {e}"))?;
    loop {
        let message = socket
            .read()
            .map_err(|e| format!("{address}: the stream ended before its end: {e}"))?;
        let Message::Binary(frame) = message else {
            if let Message::Close(reason) = &message {
                return Err(format!(
                    "{address}: the node closed the stream{}",
                    reason
                        .as_ref()
                        .map(|r| format!(": {}", r.reason))
                        .unwrap_or_default()
                ));
            }
            continue;
        };
        if join
            .frame(&frame, progress)
            .map_err(|e| format!("{address}: {e}"))?
        {
            break;
        }
    }
    let _ = socket.close(None);
    Ok(())
}

/// [`delta_sync`] over the stream of the node at `address`
/// ([`run_stream`], [`Join`]).
///
/// `from_set`: a database with no state asks for the node's delta set.
/// `progress`: called after each group of block deltas with the head and
/// the block deltas applied so far.
#[allow(clippy::too_many_arguments)]
pub fn delta_sync_stream(
    database: &Path,
    address: &str,
    host: &str,
    from_set: bool,
    trusted_head: Option<Checksum256>,
    batch: Batch,
    notes: &mut Vec<String>,
    progress: &mut dyn FnMut(BlockNum, u64),
) -> Result<Synced, String> {
    let config = DatabaseConfig::with_sizes(32 * 1024 * 1024);
    let mut join = Join::open(
        database,
        &config,
        JoinOptions {
            from_set,
            trusted_head,
            batch,
            attested: None,
            set_before: None,
        },
    )?;
    run_stream(&mut join, address, host, None, &mut |event| {
        if let Progress::Group { head, deltas } = event {
            progress(head, deltas);
        }
    })?;
    // (a tool: it takes what the node has. The mark of this join goes
    // when the stream ended as it should)
    let marked = state_deltas::join_is_unfinished(database);
    let synced = join.finish(notes).map_err(|e| format!("{address}: {e}"))?;
    if marked {
        state_deltas::unmark_join(database)
            .map_err(|e| format!("{}: {e}", state_deltas::join_mark(database).display()))?;
    }
    Ok(synced)
}

/// One `GET` of `target` from the HTTP listener at `address` (`host:port`,
/// or the path of a unix socket), with `Connection: close`. `None` for
/// 404.
pub fn http_get(address: &str, host: &str, target: &str) -> Result<Option<Vec<u8>>, String> {
    use std::io::{Read, Write};
    let error = |e: std::io::Error| format!("{address}: {e}");
    let request = format!("GET {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    let mut stream: Box<dyn Read> = if address.contains('/') {
        let mut stream = std::os::unix::net::UnixStream::connect(address).map_err(error)?;
        stream.write_all(request.as_bytes()).map_err(error)?;
        Box::new(stream)
    } else {
        let mut stream = std::net::TcpStream::connect(address).map_err(error)?;
        stream.write_all(request.as_bytes()).map_err(error)?;
        Box::new(stream)
    };
    let mut response = Vec::new();
    stream.read_to_end(&mut response).map_err(error)?;
    let Some(end) = response.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Err(format!("{address}: not an HTTP response"));
    };
    let head = String::from_utf8_lossy(&response[..end]).to_ascii_lowercase();
    let status = head.split_whitespace().nth(1).unwrap_or("");
    if head.contains("transfer-encoding: chunked") {
        return Err(format!("{address}{target}: a chunked response"));
    }
    match status {
        "200" => {
            let body = response.split_off(end + 4);
            if let Some(length) = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
            {
                if length.trim().parse::<usize>().ok() != Some(body.len()) {
                    return Err(format!("{address}{target}: the response was cut short"));
                }
            }
            Ok(Some(body))
        }
        "404" => Ok(None),
        other => Err(format!("{address}{target}: HTTP status {other}")),
    }
}
