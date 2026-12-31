//! Offline replay (plan milestone M0, task T13): the blocks of a chain a C++
//! `psinode` produced are executed here, from an empty store, exactly as
//! `ForkDb::execute_block` executes a received block, and everything the
//! C++ left behind is compared:
//!
//! * the id of each block (computed from the header this node completes)
//!   with the id the C++ gave it;
//! * the `KvMerkle` roots of `service` and `native` after a block with the
//!   `StateChecksum` the C++ producers signed for it (a peer recording holds
//!   one for nearly every block);
//! * every row of the databases of a snapshot file or a state dump with the
//!   rows of this node at the same block;
//! * the trace of each transaction with the trace the C++ node returned
//!   (see [`traces`]).
//!
//! A difference is reported with the block and the first differing key or
//! trace field, and both values. Nothing is special-cased.

pub mod traces;

use psibase::{
    BlockNum, Checksum256, DbId, SignedBlock, StateChecksum, StatusRow, TransactionTrace,
};
use psinode_difftest::{capture, snapshot_file::SnapshotFile};
use psinode_native::block_context::BlockContext;
use psinode_native::block_context::EmittedEvent;
use psinode_native::block_context::StatedGas;
use psinode_native::db::{ConstRevisionPtr, Database, SharedDatabase, WriterPtr};
use psinode_native::fork_db::{build_state_checksum, execute_block, BlockHeaderState};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_net::{decode_frame, decode_native, Frame, Message};
use psinode_storage::{DatabaseConfig, OpenMode};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub type Rows = BTreeMap<Vec<u8>, Vec<u8>>;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A value for a report: short ones whole, long ones by size and hash.
pub fn show(value: &[u8]) -> String {
    if value.len() <= 160 {
        hex(value)
    } else {
        format!(
            "{} bytes, sha256 {}, starts {}",
            value.len(),
            hex(&psibase::sha256(value)[..]),
            hex(&value[..48])
        )
    }
}

/// The databases of a C++ node at one block: a snapshot file (`service` and
/// `native` at its checkpoint, the block log and proofs up to it) or state
/// dumps (whatever databases were dumped, at the node's head).
pub struct ExpectedState {
    pub name: String,
    /// The block the state is of.
    pub head: Checksum256,
    pub databases: BTreeMap<u32, Rows>,
    /// The checksum the C++ producers signed (a snapshot file's footer).
    pub checksum: Option<StateChecksum>,
}

/// Everything read from the fixtures of one chain.
#[derive(Default)]
pub struct Chain {
    /// The blocks by number, each with the file it was first read from.
    pub blocks: BTreeMap<BlockNum, SignedBlock>,
    /// Signed state checksums by block id.
    pub checksums: BTreeMap<Checksum256, StateChecksum>,
    pub expected: Vec<ExpectedState>,
    pub notes: Vec<String>,
}

fn head_of(native: &Rows) -> Option<Checksum256> {
    native
        .get(&psio::to_key(&psibase::status_key()))
        .and_then(|bytes| psio::from_pssz::<StatusRow>(bytes).ok())
        .and_then(|status| status.head)
        .map(|head| head.blockId)
}

impl Chain {
    fn add_block(&mut self, block: SignedBlock, from: &str) -> Result<(), String> {
        let num = block.block.header.blockNum;
        match self.blocks.get(&num) {
            Some(existing) => {
                if psibase::block_id(&existing.block.header)
                    != psibase::block_id(&block.block.header)
                {
                    return Err(format!(
                        "{from}: block {num} is not the block {num} of the other files (a fork?)"
                    ));
                }
                // The same block may carry different proofs of
                // irreversibility; the first is kept.
            }
            None => {
                self.blocks.insert(num, block);
            }
        }
        Ok(())
    }

    /// A snapshot file: blocks (when it was made with `--blocks`), the state
    /// at its checkpoint and the signed checksum.
    pub fn add_snapshot(&mut self, path: &Path) -> Result<(), String> {
        let name = path.display().to_string();
        let file = SnapshotFile::read(path).map_err(|e| format!("{name}: {e:#}"))?;
        let mut databases: BTreeMap<u32, Rows> = BTreeMap::new();
        for row in &file.rows {
            if row.db != psibase::snapshot::SNAPSHOT_FOOTER_ID {
                databases
                    .entry(row.db)
                    .or_default()
                    .insert(row.key.clone(), row.value.clone());
            }
        }
        let mut whole = 0;
        let mut headers_only = 0;
        if let Some(log) = databases.get(&(DbId::BlockLog as u32)) {
            let proofs = databases.get(&(DbId::BlockProof as u32));
            for (key, value) in log {
                let block: psibase::Block =
                    psio::from_pssz(value).map_err(|e| format!("{name}: block row: {e}"))?;
                // A snapshot without --blocks keeps headers only.
                if !psibase::body_matches_header(&block) {
                    headers_only += 1;
                    continue;
                }
                let signature = proofs
                    .and_then(|p| p.get(key))
                    .and_then(|bytes| psio::from_pssz::<Vec<u8>>(bytes).ok())
                    .unwrap_or_default();
                self.add_block(
                    SignedBlock {
                        block,
                        signature,
                        auxConsensusData: None,
                    },
                    &name,
                )?;
                whole += 1;
            }
        }
        let checksum = file.footer().ok().and_then(|footer| footer.hash);
        let head = databases.get(&(DbId::Native as u32)).and_then(head_of);
        self.notes.push(format!(
            "{name}: {whole} blocks, {headers_only} headers without transactions, {} rows of state",
            databases
                .iter()
                .filter(|(db, _)| **db == 0 || **db == 2 || (17..=19).contains(*db))
                .map(|(_, rows)| rows.len())
                .sum::<usize>()
        ));
        if let Some(head) = head {
            if headers_only != 0 {
                // The rows of a block log that holds headers are not what a
                // node that executed the blocks has.
                databases.remove(&(DbId::BlockLog as u32));
                databases.remove(&(DbId::BlockProof as u32));
            }
            // Block data rows are node-local.
            databases.remove(&(DbId::NativeSubjective as u32));
            if let Some(checksum) = &checksum {
                self.checksums
                    .entry(head)
                    .or_insert_with(|| checksum.clone());
            }
            self.expected.push(ExpectedState {
                name,
                head,
                databases,
                checksum,
            });
        }
        Ok(())
    }

    /// State dumps of one stopped node (the row format of a snapshot file,
    /// no footer). The files are of one node at one block: the one that
    /// holds `native` says which.
    pub fn add_state_dumps(&mut self, paths: &[PathBuf]) -> Result<(), String> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut databases: BTreeMap<u32, Rows> = BTreeMap::new();
        for path in paths {
            let file =
                SnapshotFile::read(path).map_err(|e| format!("{}: {e:#}", path.display()))?;
            for row in &file.rows {
                databases
                    .entry(row.db)
                    .or_default()
                    .insert(row.key.clone(), row.value.clone());
            }
            // A dump of an empty database has no rows; its name says which.
            if let Some(db) = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.split(".db").nth(1))
                .and_then(|n| n.split('.').next())
                .and_then(|n| n.parse::<u32>().ok())
            {
                databases.entry(db).or_default();
            }
        }
        let name = paths
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(" ");
        let Some(head) = databases.get(&(DbId::Native as u32)).and_then(head_of) else {
            return Err(format!("{name}: no status row, so no block to compare at"));
        };
        // Node-local databases are not compared.
        // (The history index, `events0`, is node-local too: what is in
        // it depends on the node's settings.)
        databases.retain(|db, _| {
            DbId::from_u32(*db)
                .is_some_and(|db| db.is_chain_database() && db.events_thread() != Some(0))
        });
        self.notes.push(format!(
            "{name}: databases {:?} at block {}",
            databases.keys().collect::<Vec<_>>(),
            psibase::get_block_num(&head)
        ));
        self.expected.push(ExpectedState {
            name,
            head,
            databases,
            checksum: None,
        });
        Ok(())
    }

    /// A recording of a peer connection: the blocks and the signed state
    /// checksums it carried.
    pub fn add_recording(&mut self, path: &Path) -> Result<(), String> {
        let name = path.display().to_string();
        let records = capture::read(path).map_err(|e| format!("{name}: {e:#}"))?;
        let (mut blocks, mut checksums) = (0, 0);
        for record in &records {
            if !record.is_frame() {
                continue;
            }
            let Ok(Frame::Native(message)) = decode_frame(&record.payload) else {
                continue;
            };
            let message = match message {
                Message::RoutingEnvelope(envelope) => match decode_native(&envelope.data) {
                    Ok(Some(inner)) => inner,
                    _ => continue,
                },
                other => other,
            };
            match message {
                Message::Block(m) => {
                    let block: SignedBlock = psio::from_pssz(m.block.bytes())
                        .map_err(|e| format!("{name}: block message: {e}"))?;
                    self.add_block(block, &name)?;
                    blocks += 1;
                }
                // The same block, sent in parts (block-sections.md,
                // section 12): what two nodes that both ask for parts
                // send each other in place of a BlockMessage.
                Message::BlockParts(m) => {
                    let block = SignedBlock {
                        block: psibase::from_stored(&m.block)
                            .map_err(|e| format!("{name}: block parts message: {e}"))?,
                        signature: m.signature,
                        auxConsensusData: m.auxConsensusData,
                    };
                    self.add_block(block, &name)?;
                    blocks += 1;
                }
                Message::StateChecksum(m) => {
                    if let Some(known) = self.checksums.get(&m.blockId) {
                        if *known != m.state {
                            return Err(format!(
                                "{name}: two signed state checksums for block {}",
                                hex(&m.blockId[..])
                            ));
                        }
                    }
                    self.checksums.insert(m.blockId, m.state);
                    checksums += 1;
                }
                _ => {}
            }
        }
        self.notes.push(format!(
            "{name}: {blocks} block messages, {checksums} state checksum messages"
        ));
        Ok(())
    }

    /// Reads a file by its name: `*.snapshot`, `*.p2pcap`, `*.statedump`
    /// (each possibly `.gz`).
    pub fn add_files(&mut self, paths: &[PathBuf]) -> Result<(), String> {
        let mut dumps = Vec::new();
        for path in paths {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .trim_end_matches(".gz")
                .to_string();
            if name.ends_with(".snapshot") {
                self.add_snapshot(path)?;
            } else if name.ends_with(".p2pcap") {
                self.add_recording(path)?;
            } else if name.ends_with(".statedump") {
                dumps.push(path.clone());
            } else {
                return Err(format!(
                    "{}: not a snapshot, recording or state dump",
                    path.display()
                ));
            }
        }
        self.add_state_dumps(&dumps)
    }
}

/// A difference between this node and the C++ node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Divergence {
    pub block: BlockNum,
    pub what: String,
}

impl std::fmt::Display for Divergence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "block {}: {}", self.block, self.what)
    }
}

/// One executed transaction.
pub struct ReplayedTransaction {
    pub block: BlockNum,
    pub index: usize,
    pub id: Checksum256,
    pub trace: TransactionTrace,
}

#[derive(Default)]
pub struct Report {
    pub blocks_replayed: u32,
    pub last_block: BlockNum,
    pub transactions: u64,
    pub proofs_verified: u64,
    pub block_signatures_verified: u64,
    pub block_signatures_unsigned: u64,
    pub checksums_equal: u32,
    pub states_compared: u32,
    pub rows_compared: u64,
    pub rows_by_database: BTreeMap<u32, u64>,
    /// The first difference, if there is one; the replay stops there.
    pub divergence: Option<Divergence>,
    /// Differences in databases the plan lets differ (`writeOnly`): counted,
    /// the first of each state kept, the replay goes on.
    pub tolerated: Vec<Divergence>,
    pub traces: Vec<ReplayedTransaction>,
    pub events: Vec<(BlockNum, EmittedEvent)>,
    pub trace_report: TraceReport,
}

/// The outcome of comparing traces with those recorded from the C++ node.
#[derive(Default)]
pub struct TraceReport {
    /// Transactions the C++ node was asked to run.
    pub recorded: u64,
    /// Of those, in a block: the trace here is of the block's execution.
    pub applied: u64,
    pub applied_equal: u64,
    /// Of those, not in any block and answered with a trace: run here on
    /// the state the C++ node had, as a producer runs a transaction.
    pub failed: u64,
    pub failed_equal: u64,
    /// Of those, refused with only a text (the speculative run of
    /// `r-transact`): the text is compared with the error here.
    pub refused: u64,
    pub refused_equal: u64,
    /// Of the equal ones that were not applied: those the C++ node ran on a
    /// head later than the one it had when the transaction was pushed (see
    /// [`replay`]).
    pub later_head: u64,
    /// The same ones, each by its place in the recorded list
    /// (`Options::recorded`; two recorded transactions can have one id).
    pub equal_later: Vec<usize>,
    /// Those that were not applied and are equal on none of the heads
    /// offered, each by its place in the recorded list. `differences` has
    /// a line for each.
    pub equal_on_none: Vec<usize>,
    /// Not compared, each with the reason.
    pub skipped: Vec<String>,
    pub actions_compared: u64,
    pub subjective_calls: u64,
    /// Every difference: the transaction, the first field that differs,
    /// both values.
    pub differences: Vec<String>,
}

pub struct Options {
    /// Where the store is made (a new directory).
    pub database: PathBuf,
    /// Stop after this block.
    pub until: Option<BlockNum>,
    /// A directory for compiled modules, kept between runs.
    pub artifacts: Option<PathBuf>,
    pub keep_traces: bool,
    pub keep_events: bool,
    /// Called after each block with its number and state.
    pub progress: bool,
    /// Transactions pushed to the C++ node and its answers
    /// ([`traces::read_recorded`]).
    pub recorded: Vec<traces::Recorded>,
}

/// Every row of `db` at `revision`. A row of the block log is given as a
/// snapshot file has it (the packed block), not in the stored form.
pub fn read_database(
    shared: &SharedDatabase,
    revision: &ConstRevisionPtr,
    db: DbId,
) -> Result<Rows, String> {
    let database = Database::new(shared.clone(), revision.clone());
    let _session = database.start_read().map_err(|e| e.to_string())?;
    let mut rows = Rows::new();
    let mut key = Vec::new();
    while let Some(kv) = database
        .kv_greater_equal_raw(db, &key, 0)
        .map_err(|e| e.to_string())?
    {
        key = kv.key.clone();
        key.push(0);
        let value = if db == DbId::BlockLog {
            let block = psibase::from_stored(&kv.value)
                .map_err(|e| format!("block log row {:02x?}: {e}", kv.key))?;
            psio::to_pssz(&block)
        } else {
            kv.value
        };
        rows.insert(kv.key, value);
    }
    Ok(rows)
}

/// The first difference between two databases, in key order.
pub fn first_difference(db: u32, expected: &Rows, actual: &Rows) -> Option<String> {
    let mut e = expected.iter().peekable();
    let mut a = actual.iter().peekable();
    loop {
        match (e.peek(), a.peek()) {
            (None, None) => return None,
            (Some((key, value)), None) => {
                return Some(format!(
                    "database {db}: key {} is missing here; C++ value: {}",
                    hex(key),
                    show(value)
                ))
            }
            (None, Some((key, value))) => {
                return Some(format!(
                    "database {db}: key {} exists only here; value: {}",
                    hex(key),
                    show(value)
                ))
            }
            (Some((ek, ev)), Some((ak, av))) => {
                if ek < ak {
                    return Some(format!(
                        "database {db}: key {} is missing here; C++ value: {}",
                        hex(ek),
                        show(ev)
                    ));
                }
                if ak < ek {
                    return Some(format!(
                        "database {db}: key {} exists only here; value: {}",
                        hex(ak),
                        show(av)
                    ));
                }
                if ev != av {
                    let at = ev.iter().zip(av.iter()).position(|(x, y)| x != y);
                    return Some(format!(
                        "database {db}: key {} differs (first at byte {}): C++ {} / here {}",
                        hex(ek),
                        at.map_or_else(|| ev.len().min(av.len()).to_string(), |n| n.to_string()),
                        show(ev),
                        show(av)
                    ));
                }
                e.next();
                a.next();
            }
        }
    }
}

/// How two databases differ, by the service that owns each row (the first
/// eight bytes of a key, by convention).
pub fn summarize(expected: &Rows, actual: &Rows) -> String {
    let owner = |key: &[u8]| match key.get(..8) {
        Some(prefix) => {
            psibase::AccountNumber::new(u64::from_be_bytes(prefix.try_into().expect("8 bytes")))
                .to_string()
        }
        None => hex(key),
    };
    let mut equal = 0u64;
    let mut different: BTreeMap<String, u64> = BTreeMap::new();
    let mut only_cpp: BTreeMap<String, u64> = BTreeMap::new();
    let mut only_here: BTreeMap<String, u64> = BTreeMap::new();
    for (key, value) in expected {
        match actual.get(key) {
            Some(here) if here == value => equal += 1,
            Some(_) => *different.entry(owner(key)).or_default() += 1,
            None => *only_cpp.entry(owner(key)).or_default() += 1,
        }
    }
    for key in actual.keys() {
        if !expected.contains_key(key) {
            *only_here.entry(owner(key)).or_default() += 1;
        }
    }
    let mut text = format!(
        "rows equal: {equal}; different by owner: {different:?}; only in C++ by owner: {only_cpp:?}; only here by owner: {only_here:?}"
    );
    // The rows themselves, where there are few.
    for (key, value) in expected {
        if !actual.contains_key(key) && only_cpp.get(&owner(key)).is_some_and(|n| *n <= 4) {
            text.push_str(&format!(
                "\n    only in C++: {} = {}",
                hex(key),
                show(value)
            ));
        }
    }
    for (key, value) in actual {
        if !expected.contains_key(key) && only_here.get(&owner(key)).is_some_and(|n| *n <= 20) {
            text.push_str(&format!("\n    only here: {} = {}", hex(key), show(value)));
        }
    }
    text
}

struct Node {
    system_context: Rc<SystemContext>,
    shared: SharedDatabase,
    writer: WriterPtr,
}

fn open(options: &Options) -> Result<Node, String> {
    let config = DatabaseConfig::with_sizes(1 << 30);
    let shared = SharedDatabase::open(&options.database, &config, OpenMode::CreateNew)
        .map_err(|e| format!("{}: {e}", options.database.display()))?;
    let artifacts = options
        .artifacts
        .as_ref()
        .map(psizam::engine::ArtifactCache::in_directory);
    let wasm_cache = WasmCache::new(128, artifacts).map_err(|e| e.to_string())?;
    let mut system_context = SystemContext::new(shared.clone(), wasm_cache);
    system_context.keep_events = options.keep_events;
    // The index requests of the blocks are run here as every node runs
    // them (psinode-native/INDEX-THREADS.md), on this thread
    // (`Spawn::Inline`, what a node does with PSINODE_INDEX_THREADS=inline):
    // the record of failed events of each block is checked, and the
    // `events` databases of threads 1 to 3 are there for the checksum and
    // for the comparison of rows.
    {
        use psinode_native::index_threads::{IndexThreads, Spawn};
        let shared = shared.clone();
        let artifacts = options.artifacts.clone();
        *system_context.index_threads.borrow_mut() = Some(Rc::new(IndexThreads::new(
            Spawn::Inline(Box::new(move |metered| {
                let artifacts = artifacts
                    .as_ref()
                    .map(psizam::engine::ArtifactCache::in_directory);
                let cache = if metered {
                    WasmCache::metered(128, artifacts)?
                } else {
                    WasmCache::new(128, artifacts)?
                };
                Ok(SystemContext::new(shared.clone(), cache))
            })),
        )));
    }
    let writer = shared.create_writer();
    Ok(Node {
        system_context: Rc::new(system_context),
        shared,
        writer,
    })
}

/// A node that applies blocks one at a time: the store, and the state of the
/// last block applied.
pub struct Replayer {
    node: Node,
    /// The state of the block the next one must follow.
    pub prev: BlockHeaderState,
}

impl Replayer {
    /// An empty store in `options.database`, at the state before the first
    /// block of a chain (as `ForkDb`'s constructor leaves a new node).
    pub fn new(options: &Options) -> Result<Replayer, String> {
        let node = open(options)?;
        let mut prev = BlockHeaderState::initial();
        prev.revision = Some(node.shared.get_head());
        prev.load_auth_state(&node.system_context, &node.writer)
            .map_err(|e| e.to_string())?;
        Ok(Replayer { node, prev })
    }

    /// Executes `block` on top of the last block applied, as
    /// `ForkDb::execute_block`. The node does not move: [`Replayer::accept`]
    /// makes the block its head.
    pub fn execute(
        &self,
        block: &SignedBlock,
    ) -> Result<psinode_native::fork_db::ExecutedBlock, psinode_native::fork_db::BlockFailure> {
        execute_block(
            &self.node.system_context,
            &self.node.writer,
            &self.prev,
            block,
        )
    }

    /// The node's system context: what executes the blocks (for a caller
    /// that gives the node sockets, a watchdog and local services before
    /// it applies blocks, or serves from the state afterwards).
    pub fn system_context(&self) -> &Rc<SystemContext> {
        &self.node.system_context
    }

    /// The writer the blocks are applied with.
    pub fn writer(&self) -> &WriterPtr {
        &self.node.writer
    }

    /// Makes an executed block the head.
    pub fn accept(&mut self, state: BlockHeaderState) -> Result<(), String> {
        let revision = state.revision.clone().ok_or("the block was not executed")?;
        self.node
            .shared
            .set_head(&self.node.writer, revision)
            .map_err(|e| e.to_string())?;
        self.prev = state;
        Ok(())
    }

    /// The signed-checksum roots of the state of the last block applied.
    pub fn state_checksum(&self) -> Result<StateChecksum, String> {
        let revision = self.prev.revision.clone().ok_or("no state")?;
        build_state_checksum(&self.node.system_context, &revision).map_err(|e| e.to_string())
    }
}

/// Runs a transaction that is in no block on top of the state of a block,
/// as the producer of the next block runs one it was given: the proofs are
/// verified against the state at the start of the block, the block is
/// started and its `startBlock` transaction run, then the transaction is
/// executed with undo and without commit. Nothing is kept.
///
/// A transaction whose proofs are refused was refused at the node's own
/// door, before it was queued: its trace is the one trace of that check,
/// as the node forms it (`psinode_native::run_queue::check_trace`).
///
/// `next`: the header of the block the C++ chain made next, for its time,
/// producer and term (the transaction's expiration is judged against the
/// block's time).
fn speculate(
    node: &Node,
    state: &BlockHeaderState,
    next: Option<&psibase::BlockHeader>,
    trx: &psibase::SignedTransaction,
) -> Result<TransactionTrace, String> {
    let revision = state.revision.clone().ok_or("no state")?;
    let shared = Rc::new(trx.clone());
    // (the tool's own: bytes that are no transaction are not compared)
    psio::from_pssz::<psibase::Transaction>(trx.transaction.bytes())
        .map_err(|e| format!("the transaction does not decode: {e}"))?;
    let time = next.map(|header| header.time);
    // All its proofs, under its budget, as a node checks them (also where
    // it has no claim). Nothing of the check is asked here first: the
    // count of its proofs against its claims is the check's own, in its
    // order.
    let checked = {
        let verify_bc = BlockContext::new_read_only(&node.system_context, revision.clone())
            .map_err(|e| e.to_string())?;
        verify_bc
            .start(time, Default::default(), 0, 0)
            .map_err(|e| e.to_string())?;
        let (traces, result) = verify_bc.verify_proofs(
            trx.transaction.bytes(),
            &trx.proofs,
            None,
            None,
            &[],
            StatedGas::Held,
        );
        match result {
            Ok(checked) => checked,
            // Refused at the node's own door, before it was queued: the
            // node answered with the one trace of its check, and that
            // trace is made by the node's function, not here a second
            // time. (A check that refused before any run has one empty
            // action in it, not none.)
            refused => return Ok(psinode_native::run_queue::check_trace(traces, &refused)),
        }
    };
    let bc = BlockContext::new(&node.system_context, revision, node.writer.clone(), true)
        .map_err(|e| e.to_string())?;
    let (producer, term, commit) = match next {
        Some(header) => (header.producer, header.term, header.commitNum),
        None => (
            state.info.header.producer,
            state.info.header.term,
            state.info.header.commitNum,
        ),
    };
    bc.start(time, producer, term, commit)
        .map_err(|e| e.to_string())?;
    bc.call_start_block()
        .map_err(|e| format!("startBlock: {e}"))?;
    let (trace, _) = bc.exec(&shared, Some(checked), true, false);
    Ok(trace)
}

/// Runs an action as `BlockContext::callRun` runs a posted speculative run
/// (`RunQueue.cpp:235-241`, `BlockContext.cpp:510-584`): a producing block
/// context on the head state, started with no arguments; the action in a
/// transaction context of mode `transaction`, in a nested session, with an
/// empty section on the node-local databases that is abandoned. This is how
/// a C++ node first runs a transaction it is given (`transact::execTrx`,
/// posted by `r-transact`), and where the trace of a transaction that fails
/// comes from.
fn speculative_run(
    node: &Node,
    state: &BlockHeaderState,
    action: psibase::Action,
) -> Result<TransactionTrace, String> {
    use psinode_native::db_mode::DbMode;
    use psinode_native::transaction_context::TransactionContext;
    let revision = state.revision.clone().ok_or("no state")?;
    let bc = BlockContext::new(&node.system_context, revision, node.writer.clone(), true)
        .map_err(|e| e.to_string())?;
    bc.start(None, Default::default(), 0, 0)
        .map_err(|e| e.to_string())?;
    // A posted run names its mode. The two a node posts for a transaction:
    // the check of a claim (mode `verify`) and the transaction itself
    // (`transact::execTrx`, mode `speculative`, which `callRun` runs as
    // `transaction`).
    let verify = claims_run(&action);
    let tc = TransactionContext::new(
        &bc,
        Rc::new(psibase::SignedTransaction::default()),
        if verify {
            DbMode::verify()
        } else {
            DbMode::transaction()
        },
    );
    let result = (|| -> psinode_native::Result<()> {
        let _session = bc.db.start_write(node.writer.clone())?;
        if verify {
            // Counted, as a node's pre-check of a claim is
            // (`run_queue::run_action`)
            tc.count_pre_check()?;
            let result = tc.exec_non_trx_action(0, action);
            return match result {
                Err(psinode_native::Error::Timeout) => result,
                _ if tc.claim_run().is_none() => {
                    Err(psinode_native::transaction_context::run_over())
                }
                other => other,
            };
        }
        // (a trial run has no check of the transaction's proofs in hand)
        *tc.proofs.borrow_mut() = psinode_native::transaction_context::ProofsOf::NotJudged;
        bc.db.checkout_empty_subjective()?;
        let result = tc.exec_non_trx_action(0, action);
        bc.db.abort_subjective()?;
        result
    })();
    // As the node hands a posted run's trace on (one empty action where
    // the run made none): its function, not a second form here.
    Ok(psinode_native::run_queue::finish_trace(&tc, &result))
}

/// Whether a recorded run is the check of a claim. It is known by THE FORM
/// of its action, which names code by its hash: `service` 0 and `sender` 0
/// (doc/consensus/claims-build.md, H.5). Not by a method's name: a run of
/// `verifyPop` is one too.
fn claims_run(action: &psibase::Action) -> bool {
    action.service == psibase::AccountNumber::default()
        && action.sender == psibase::AccountNumber::default()
}

/// The root action of a recorded trace, if it is not `processTransaction`.
fn recorded_run(trace: &serde_json::Value) -> Option<psibase::Action> {
    let action = &trace["actionTraces"][0]["action"];
    let text = |name: &str| action[name].as_str();
    if text("method")?.is_empty() {
        return None;
    }
    let raw = text("rawData")?;
    Some(psibase::Action {
        sender: text("sender")?.parse().ok()?,
        service: text("service")?.parse().ok()?,
        method: text("method")?.parse().ok()?,
        rawData: (0..raw.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(raw.get(i..i + 2)?, 16).ok())
            .collect::<Option<Vec<u8>>>()?,
    })
}

fn describe(trx: &psio::pssz::Nested<psibase::Transaction>) -> String {
    let id = psibase::packed_transaction_id(trx);
    match psio::from_pssz::<psibase::Transaction>(trx.bytes()) {
        Ok(t) => format!(
            "{} [{}]",
            &hex(&id[..])[..16],
            t.actions
                .iter()
                .map(|a| format!("{}::{} by {}", a.service, a.method, a.sender))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Err(_) => hex(&id[..])[..16].to_string(),
    }
}

/// A recorded transaction that is in no block, until it is compared.
struct Pending<'a> {
    /// Its place in the recorded list (`Options::recorded`).
    index: usize,
    recorded: &'a traces::Recorded,
    trx: psibase::SignedTransaction,
    /// The head the capture read before it pushed.
    first: BlockNum,
    /// The last head the run can have been on.
    last: BlockNum,
    /// What differed on `first`.
    difference: Option<String>,
}

/// A transaction that was not applied and is equal on none of the heads the
/// C++ node had while it held it: counted, and reported with what differed
/// on the first (the head it was pushed at).
fn unequal(tr: &mut TraceReport, pending: &Pending<'_>, last_tried: BlockNum) {
    match pending.recorded.trace {
        Some(_) => tr.failed += 1,
        None => tr.refused += 1,
    }
    let mut difference = pending.difference.clone().unwrap_or_default();
    if last_tried > pending.first {
        difference.push_str(&format!(
            " (the C++ node's head went from {} to {} before it answered; run here on each of them up to {last_tried}, equal on none)",
            pending.first, pending.last
        ));
    }
    tr.differences.push(difference);
    tr.equal_on_none.push(pending.index);
}

/// Executes the blocks of `chain` from block 2, comparing as it goes.
pub fn replay(chain: &Chain, options: &Options) -> Result<Report, String> {
    let mut replayer = Replayer::new(options)?;
    let mut report = Report::default();

    // The recorded transactions. One that is in a block is found by its id
    // (the answer that says it was applied, if it was pushed more than
    // once). The others are kept one by one, by the head the C++ node had:
    // two of them may be the same transaction with different proofs, which
    // have one id.
    let in_blocks: std::collections::BTreeSet<Checksum256> = chain
        .blocks
        .values()
        .flat_map(|b| {
            b.block
                .transactions
                .iter()
                .map(psibase::packed_transaction_id)
        })
        .collect();
    //
    // **Which head a transaction that was not applied ran on.** The capture
    // reads the node's head, pushes, and reads the head again when it has
    // the answer (`head`, `headAfter`). The node does not run the
    // transaction when it is pushed: `transact+1` posts the run
    // (`RTransact.cpp` `scheduleSpeculative`) and a thread of the run queue
    // executes it on the head the node has when that thread takes it
    // (`RunQueue.cpp`, `WasmThreadPool::Impl::run`: `getHead()`, then
    // `callRun`), as `run_queue::RunQueue::run_one` does here. A block that
    // becomes the head between the capture's first read and that moment is
    // the state the run sees. So the run is on one of the heads from `head`
    // to `headAfter`, and that is what is compared: the trace made here on
    // `head` and, only if it differs, on each later head up to `headAfter`.
    // Equal on one of them is equal (counted in `later_head` and listed in
    // `equal_later` when it is not the first); equal on none is reported
    // with the difference at `head` and listed in `equal_on_none`.
    //
    // **What makes a failed trace depend on the head.** No call puts the
    // block into the trace: the price of the network once asked `transact`
    // for the block, and billing now reads the block's time from the status
    // row and calls no service for it. What depends on the head is the
    // block the transaction NAMES, by an index: the low 7 bits of the
    // number of the head it was made for (`psibase::named_block`). On the
    // head before that one the index names the block 128 earlier, and a
    // chain of fewer than 130 blocks has none: `transact` refuses with
    // "the transaction names a block this chain does not hold". From head
    // 130 on the index names an older block there instead, and WHICH block
    // it is, by its id, is only in what the keys signed. So the failed
    // trace of an unsigned transaction made for head 130 or later is the
    // same on the head before, and so is that of a transaction that fails
    // before the named block is looked at (a claim that names code the
    // chain does not hold).
    let mut applied_by_id: BTreeMap<Checksum256, &traces::Recorded> = BTreeMap::new();
    let mut not_applied: BTreeMap<BlockNum, Vec<Pending>> = BTreeMap::new();
    for (index, recorded) in options.recorded.iter().enumerate() {
        let trx = match psio::from_pssz::<psibase::SignedTransaction>(&recorded.packed) {
            Ok(trx) => trx,
            Err(e) => {
                report
                    .trace_report
                    .skipped
                    .push(format!("a recorded transaction does not decode: {e}"));
                continue;
            }
        };
        let id = psibase::transaction_id(&trx);
        if in_blocks.contains(&id) {
            let applied = recorded
                .trace
                .as_ref()
                .is_some_and(|t| t["error"].is_null());
            if applied || !applied_by_id.contains_key(&id) {
                applied_by_id.insert(id, recorded);
            }
            // An earlier attempt that failed (the node's head was a block
            // behind) is superseded by the one that was applied.
            continue;
        }
        report.trace_report.recorded += 1;
        match recorded.head.or(recorded.head_after) {
            Some(head) => not_applied.entry(head).or_default().push(Pending {
                index,
                recorded,
                trx,
                first: head,
                last: recorded.head_after.unwrap_or(head).max(head),
                difference: None,
            }),
            None => report
                .trace_report
                .skipped
                .push(format!("{}: the capture has no head for it", hex(&id[..]))),
        }
    }
    report.trace_report.recorded += applied_by_id.len() as u64;

    let mut num: BlockNum = 2;
    while let Some(block) = chain.blocks.get(&num) {
        if options.until.is_some_and(|until| num > until) {
            break;
        }
        let expected_id = psibase::block_id(&block.block.header);
        let started = std::time::Instant::now();
        let executed = match replayer.execute(block) {
            Ok(executed) => executed,
            Err(failure) => {
                let mut what = format!("the block was not accepted: {}", failure.error);
                if let Some(trace) = failure.traces.last() {
                    if trace.error.is_some() {
                        what.push_str(&format!(
                            "\n  transaction {} of {} failed; its trace:\n{}",
                            failure.traces.len() - 1,
                            block.block.transactions.len(),
                            traces::render(trace)
                        ));
                    }
                }
                report.divergence = Some(Divergence { block: num, what });
                break;
            }
        };
        let revision = executed.state.revision.clone().expect("executed");
        replayer.accept(executed.state.clone())?;
        let node = &replayer.node;
        let prev = &replayer.prev;
        report.blocks_replayed += 1;
        report.last_block = num;
        report.transactions += executed.traces.len() as u64;
        report.proofs_verified += executed.proof_traces.len() as u64;
        if block.signature.is_empty() {
            report.block_signatures_unsigned += 1;
        } else {
            report.block_signatures_verified += 1;
        }
        for (trace, trx) in executed.traces.iter().zip(&block.block.transactions) {
            let id = psibase::packed_transaction_id(trx);
            let Some(recorded) = applied_by_id.get(&id) else {
                continue;
            };
            let tr = &mut report.trace_report;
            tr.applied += 1;
            match &recorded.trace {
                Some(cpp) => match traces::compare(cpp, trace) {
                    Ok(compared) => {
                        tr.applied_equal += 1;
                        tr.actions_compared += compared.actions;
                        tr.subjective_calls += compared.subjective_calls;
                    }
                    Err(difference) => tr.differences.push(format!(
                        "block {num}, transaction {}: {difference}",
                        describe(trx)
                    )),
                },
                None => tr.skipped.push(format!(
                    "block {num}, transaction {}: the C++ node answered without a trace: {}",
                    describe(trx),
                    recorded.text.clone().unwrap_or_default()
                )),
            }
        }
        if options.keep_traces {
            for (index, (trace, trx)) in executed
                .traces
                .into_iter()
                .zip(&block.block.transactions)
                .enumerate()
            {
                report.traces.push(ReplayedTransaction {
                    block: num,
                    index,
                    id: psibase::packed_transaction_id(trx),
                    trace,
                });
            }
        }
        for event in executed.events {
            report.events.push((num, event));
        }

        // (a) The id: execute_block has required the id computed here to be
        // the id of the header as received; the next block must also name it.
        if let Some(next) = chain.blocks.get(&(num + 1)) {
            if next.block.header.previous != expected_id {
                report.divergence = Some(Divergence {
                    block: num,
                    what: format!(
                        "block {} names {} as its previous; this block is {}",
                        num + 1,
                        hex(&next.block.header.previous[..]),
                        hex(&expected_id[..])
                    ),
                });
                break;
            }
        }

        // (b) The state root the C++ producers signed for this block.
        let mut checksum_differs = None;
        if let Some(expected) = chain.checksums.get(&expected_id) {
            // (The roots are compared: this tool runs blocks without
            // state deltas and cannot name the delta of a block.)
            let actual = build_state_checksum(&node.system_context, &revision)
                .map_err(|e| e.to_string())?
                .with_head_delta(expected.headDelta);
            if actual == *expected {
                report.checksums_equal += 1;
            } else {
                let events = |checksum: &StateChecksum| match &checksum.eventsRoots {
                    None => "none".to_string(),
                    Some(roots) => {
                        format!(
                            "{} {} {}",
                            hex(&roots.events1[..]),
                            hex(&roots.events2[..]),
                            hex(&roots.events3[..])
                        )
                    }
                };
                checksum_differs = Some(format!(
                    "state checksum differs: service C++ {} / here {}; native C++ {} / here {}; \
                     events 1 to 3 C++ {} / here {}",
                    hex(&expected.serviceRoot[..]),
                    hex(&actual.serviceRoot[..]),
                    hex(&expected.nativeRoot[..]),
                    hex(&actual.nativeRoot[..]),
                    events(expected),
                    events(&actual)
                ));
            }
        }

        // (c) Every row, where the C++ state at this block is known.
        let mut row_difference = None;
        for expected in chain.expected.iter().filter(|e| e.head == expected_id) {
            report.states_compared += 1;
            for (db, rows) in &expected.databases {
                let Some(db_id) = DbId::from_u32(*db) else {
                    continue;
                };
                let actual = read_database(&node.shared, &revision, db_id)?;
                match first_difference(*db, rows, &actual) {
                    None => {
                        report.rows_compared += rows.len() as u64;
                        *report.rows_by_database.entry(*db).or_default() += rows.len() as u64;
                    }
                    Some(difference) => {
                        let what = format!(
                            "{} ({} rows in C++, {} here): {difference}",
                            expected.name,
                            rows.len(),
                            actual.len()
                        );
                        if db_id == DbId::WriteOnly {
                            let what = format!("{what}\n  {}", summarize(rows, &actual));
                            report.tolerated.push(Divergence { block: num, what });
                        } else if row_difference.is_none() {
                            row_difference = Some(what);
                        }
                    }
                }
            }
        }
        if checksum_differs.is_some() || row_difference.is_some() {
            let mut what = Vec::new();
            what.extend(checksum_differs);
            what.extend(row_difference);
            report.divergence = Some(Divergence {
                block: num,
                what: what.join("\n  "),
            });
            break;
        }
        if options.progress {
            eprintln!(
                "block {num}: {} transactions, {} ms{}",
                block.block.transactions.len(),
                started.elapsed().as_millis(),
                if chain.checksums.contains_key(&expected_id) {
                    ", state checksum equal"
                } else {
                    ""
                }
            );
        }
        // The transactions the C++ node was given at this head (or at an
        // earlier one, and may have run at this one) and did not put in a
        // block.
        for mut pending in not_applied.remove(&num).unwrap_or_default() {
            let (recorded, trx) = (pending.recorded, &pending.trx);
            let next = chain.blocks.get(&(num + 1)).map(|b| &b.block.header);
            let tr = &mut report.trace_report;
            // A trace whose root is an action (`transact::execTrx`) is of
            // the speculative run the C++ node gave the transaction.
            let run = recorded.trace.as_ref().and_then(recorded_run);
            let here = match run {
                Some(action) => speculative_run(node, prev, action),
                None => speculate(node, prev, next, trx),
            };
            let here = match here {
                Ok(trace) => trace,
                Err(e) => {
                    tr.skipped.push(format!(
                        "after block {num}, {}: {e}",
                        describe(&trx.transaction)
                    ));
                    continue;
                }
            };
            let difference = match &recorded.trace {
                Some(cpp) => match traces::compare(cpp, &here) {
                    Ok(compared) => {
                        tr.failed += 1;
                        tr.failed_equal += 1;
                        tr.actions_compared += compared.actions;
                        tr.subjective_calls += compared.subjective_calls;
                        None
                    }
                    Err(difference) => Some(format!(
                        "after block {num}, transaction {} (not applied): {difference}",
                        describe(&trx.transaction)
                    )),
                },
                None => {
                    // What the node answered: the refusal as JSON, whose
                    // `text` has the words (doc/consensus/host-api.md,
                    // section 16), or the words alone.
                    let cpp = recorded.text.clone().unwrap_or_default();
                    let cpp = serde_json::from_str::<serde_json::Value>(&cpp)
                        .ok()
                        .and_then(|refusal| refusal["text"].as_str().map(str::to_string))
                        .unwrap_or(cpp);
                    let error = here.error_text().unwrap_or_default();
                    if cpp == error {
                        tr.refused += 1;
                        tr.refused_equal += 1;
                        None
                    } else {
                        Some(format!(
                            "after block {num}, transaction {} (refused): C++ answered {cpp:?}; the error here is {error:?}",
                            describe(&trx.transaction)
                        ))
                    }
                }
            };
            match difference {
                None => {
                    if num != pending.first {
                        tr.later_head += 1;
                        tr.equal_later.push(pending.index);
                    }
                }
                Some(difference) => {
                    pending.difference.get_or_insert(difference);
                    if num < pending.last {
                        // The node had a later head before it answered:
                        // the run may have been on that one.
                        not_applied.entry(num + 1).or_default().push(pending);
                    } else {
                        unequal(tr, &pending, num);
                    }
                }
            }
        }
        num += 1;
    }
    for (head, left) in not_applied {
        for pending in &left {
            if pending.difference.is_some() {
                // Compared on the heads that were replayed, equal on none.
                unequal(&mut report.trace_report, pending, head - 1);
            } else {
                report.trace_report.skipped.push(format!(
                    "{}: given to the C++ node at block {head}, which was not replayed",
                    describe(&pending.trx.transaction)
                ));
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recorded trace with this root action, as a capture's JSON has it.
    fn recorded(sender: &str, service: &str, method: &str, data: &[u8]) -> serde_json::Value {
        serde_json::json!({"actionTraces": [{"action": {
            "sender": sender,
            "service": service,
            "method": method,
            "rawData": hex(data),
        }}]})
    }

    /// Test 9a of H.8 (doc/consensus/claims-build.md, H.5), the door of
    /// this tool. A RECORDED RUN IS TAKEN FOR A CLAIM'S BY ITS FORM: its
    /// action names code by its hash, with no service and no sender. So a
    /// recorded run of `verifyPop` is one, as a run of `verifySys` is, and
    /// is run again in the mode `verify`. A run of a service is not,
    /// whatever its method is called, nor is one with a sender: each is
    /// run again as a transaction's is.
    #[test]
    fn a_recorded_run_is_a_claims_by_its_form() {
        let code = [0x5c; 32];
        let mut data = code.to_vec();
        data.extend_from_slice(b"the arguments");
        for method in ["verifySys", "verifyPop"] {
            let run = recorded_run(&recorded("", "", method, &data)).expect("a recorded run");
            assert_eq!(
                run,
                psibase::action_by_hash(&code.into(), method.parse().unwrap(), b"the arguments")
            );
            assert!(claims_run(&run), "{method}, of code named by its hash");
        }
        for (sender, service) in [("", "transact"), ("alice", "verify-sig"), ("alice", "")] {
            let run = recorded_run(&recorded(sender, service, "verifySys", &data))
                .expect("a recorded run");
            assert!(
                !claims_run(&run),
                "the method of a claim's entry, of {service:?} by {sender:?}"
            );
        }
    }
}
