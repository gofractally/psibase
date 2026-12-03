//! C++ `libraries/net/include/psibase/ConsensusRecord.hpp` and the parts of
//! `blocknet.hpp` that use it: what a producer must remember across a
//! restart so that it never signs two consensus messages that contradict
//! each other.
//!
//! None of this is chain state. It is what this node, as this producer, has
//! promised to the others; it is not in the state checksum or in a
//! snapshot, and a fork switch or a loaded snapshot does not change it. It
//! is a file beside the database, `consensus-record` in the database
//! directory, in the same format as the C++ node's: either node continues a
//! directory of the other. (The database has no synchronous commit unless
//! it is configured to, so the record cannot be a row of it.)
//!
//! CFT (`cft.rs`), the two facts RAFT keeps on stable storage:
//! * `term`: the node has voted, asked for votes or confirmed a block in
//!   this term. It takes no part in an earlier one.
//! * `voted_for`: the candidate it voted for in `term` (itself when it
//!   asked for votes). It votes for no other candidate in `term`.
//!
//! BFT (`bft.rs`):
//! * `term`: the view the node has announced with a view change. It
//!   prepares and commits blocks of this view only.
//! * `best_confirm`: the best block it has prepared or committed. It signs
//!   nothing for a block that forks from it in the same or an earlier view
//!   (`is_forbidden_fork`), and does not produce one.
//! * `best_prepared`: the best block it has seen prepared by a quorum. A
//!   producer that commits a block has seen it prepared, and the next view
//!   is only safe if its view change says so.
//! * `prepares`, `next_prepares`: the prepares of `best_prepared`, which a
//!   view change must carry to be accepted from the leader of a view. Kept
//!   so that a restarted producer can still lead; they constrain nothing.
//!
//! **Before anything is signed** ([`Node::save_consensus_record`]): every
//! place that signs a consensus message calls it first and sends nothing if
//! it fails. It writes, and syncs, only when something changed since the
//! last write: the messages of one decision cost one sync.
//!
//! **Durable** means: written to a temporary file, synced (`sync_all`,
//! which is `F_FULLFSYNC` on macOS), renamed over the old file, and the
//! directory synced.
//!
//! **A missing record cannot be told from a first start**, except on an
//! empty chain. See [`Node::load_consensus_record`] for what a producer
//! without a record does on a chain that exists (it signs nothing for 30
//! seconds), and why that is a decision left open.

use crate::node::{other, Node};
use psibase::{AccountNumber, BlockNum, Checksum256, TermNum};
use psinode_native::fork_db::{BlockOrder, ForkResult};
use psinode_net::ProducerConfirm;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The name of the file in the database directory.
pub const FILE_NAME: &str = "consensus-record";

const MAGIC: &[u8; 8] = b"psibcons";
const VERSION: u32 = 2;

/// What the operator is told when the file cannot be read back. The same
/// text as the C++ node's (`ConsensusRecordStore::unreadable`).
pub fn unreadable(file: &Path, why: &str) -> String {
    format!(
        "The consensus record {} cannot be read ({why}). It holds what this node's producers \
         have voted for and signed, and without it this node cannot know what it must not sign \
         again, so it does not start. If you have an intact copy of the file that is at least \
         as new as the last time this node ran as a producer, put it back. Otherwise move the \
         file away and start the node: it then signs nothing for its first 30 seconds on this \
         chain and keeps a new record. That is safe only if nothing this producer signed in \
         the current term (CFT) or view (BFT) is still undecided; if you cannot tell, keep the \
         node stopped until the chain has moved to a later term or view (an election or a view \
         change has happened without it) and then move the file away.",
        file.display()
    )
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConsensusRecord {
    pub producer: AccountNumber,
    pub term: TermNum,
    pub voted_for: AccountNumber,
    pub best_confirm: BlockOrder,
    pub best_prepared: BlockOrder,
    pub prepares: Vec<ProducerConfirm>,
    pub next_prepares: Option<Vec<ProducerConfirm>>,
}

fn invalid(text: &str) -> String {
    format!("consensus record: {text}")
}

/// The bytes of the file. Layout, all integers little-endian:
///
/// ```text
/// "psibcons"                 8 bytes
/// version = 2                u32
/// size of the payload        u32
/// payload:
///   chain id                 32 bytes (zero: no chain yet)
///   number of records        u32
///   for each record:
///     producer               u64
///     term                   u32
///     votedFor               u64
///     bestConfirm            u32 term, u32 blockNum, 32 bytes id
///     bestPrepared           u32 term, u32 blockNum, 32 bytes id
///     prepares               u32 count, then for each:
///                              u64 producer, u32 size, signature
///     has nextPrepares       u8 (0 or 1)
///     nextPrepares           as prepares, if present
/// sha256(payload)            32 bytes
/// ```
///
/// The file is that of one chain, named by its id (the id of its first
/// block, `StatusRow::chainId`). A node directory that is used for another
/// chain must not take over the record: the terms and blocks in it mean
/// nothing there, and a BFT producer would sit in the old chain's view. A
/// file can be written before the node has a chain (a producer that starts
/// on an empty database); it then carries the zero id, and is given the
/// chain's id as soon as there is one.
pub fn encode(chain: &Checksum256, records: &[ConsensusRecord]) -> Vec<u8> {
    fn put_block(out: &mut Vec<u8>, block: &BlockOrder) {
        out.extend_from_slice(&block.0.to_le_bytes());
        out.extend_from_slice(&block.1.to_le_bytes());
        out.extend_from_slice(&block.2);
    }
    fn put_confirms(out: &mut Vec<u8>, confirms: &[ProducerConfirm]) {
        out.extend_from_slice(&(confirms.len() as u32).to_le_bytes());
        for confirm in confirms {
            out.extend_from_slice(&confirm.producer.value.to_le_bytes());
            out.extend_from_slice(&(confirm.signature.len() as u32).to_le_bytes());
            out.extend_from_slice(&confirm.signature);
        }
    }
    let mut payload = chain.to_vec();
    payload.extend_from_slice(&(records.len() as u32).to_le_bytes());
    for record in records {
        payload.extend_from_slice(&record.producer.value.to_le_bytes());
        payload.extend_from_slice(&record.term.to_le_bytes());
        payload.extend_from_slice(&record.voted_for.value.to_le_bytes());
        put_block(&mut payload, &record.best_confirm);
        put_block(&mut payload, &record.best_prepared);
        put_confirms(&mut payload, &record.prepares);
        payload.push(u8::from(record.next_prepares.is_some()));
        if let Some(next) = &record.next_prepares {
            put_confirms(&mut payload, next);
        }
    }
    let mut result = MAGIC.to_vec();
    result.extend_from_slice(&VERSION.to_le_bytes());
    result.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    result.extend_from_slice(&payload);
    result.extend_from_slice(&psibase::sha256(&payload));
    result
}

struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.data.len() < n {
            return Err(invalid("truncated"));
        }
        let (head, tail) = self.data.split_at(n);
        self.data = tail;
        Ok(head)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("4 bytes")))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().expect("8 bytes")))
    }
    fn block(&mut self) -> Result<BlockOrder, String> {
        let term: TermNum = self.u32()?;
        let num: BlockNum = self.u32()?;
        let id: Checksum256 = self.take(32)?.try_into().expect("32 bytes");
        Ok((term, num, id))
    }
    fn confirms(&mut self) -> Result<Vec<ProducerConfirm>, String> {
        let count = self.u32()?;
        let mut result = Vec::new();
        for _ in 0..count {
            let producer = AccountNumber::new(self.u64()?);
            let size = self.u32()? as usize;
            result.push(ProducerConfirm {
                producer,
                signature: self.take(size)?.to_vec(),
            });
        }
        Ok(result)
    }
}

/// Anything that is not exactly a record file is an error.
pub fn decode(data: &[u8]) -> Result<(Checksum256, Vec<ConsensusRecord>), String> {
    if data.len() < MAGIC.len() || &data[..MAGIC.len()] != MAGIC {
        return Err(invalid("not a consensus record file"));
    }
    let mut header = Reader {
        data: &data[MAGIC.len()..],
    };
    let version = header.u32()?;
    if version != VERSION {
        return Err(invalid(&format!("version {version}, this node reads version {VERSION}")));
    }
    let size = header.u32()? as usize;
    if header.data.len() != size + 32 {
        return Err(invalid("wrong size"));
    }
    let payload = header.take(size)?;
    if psibase::sha256(payload)[..] != *header.data {
        return Err(invalid("checksum does not match"));
    }
    let mut input = Reader { data: payload };
    let chain: Checksum256 = input.take(32)?.try_into().expect("32 bytes");
    let mut result = Vec::new();
    let count = input.u32()?;
    for _ in 0..count {
        let producer = AccountNumber::new(input.u64()?);
        let term = input.u32()?;
        let voted_for = AccountNumber::new(input.u64()?);
        let best_confirm = input.block()?;
        let best_prepared = input.block()?;
        let prepares = input.confirms()?;
        let next_prepares = match input.u8()? {
            0 => None,
            1 => Some(input.confirms()?),
            _ => return Err(invalid("invalid")),
        };
        result.push(ConsensusRecord {
            producer,
            term,
            voted_for,
            best_confirm,
            best_prepared,
            prepares,
            next_prepares,
        });
    }
    if !input.data.is_empty() {
        return Err(invalid("invalid"));
    }
    Ok((chain, result))
}

/// C++ `ConsensusRecordStore`: the file, with one record for each producer
/// name this node has run as. A node that is given another name finds that
/// name's record or none; the old name's record stays for when the name
/// comes back.
#[derive(Debug)]
pub struct ConsensusRecordStore {
    file: PathBuf,
    chain: Checksum256,
    records: Vec<ConsensusRecord>,
    writes: u64,
}

impl ConsensusRecordStore {
    /// Reads the file if there is one. A file that cannot be read back
    /// exactly is an error, not an empty record: the node cannot know what
    /// it promised.
    pub fn open(file: &Path) -> Result<ConsensusRecordStore, String> {
        let (chain, records) = match std::fs::read(file) {
            Ok(data) => decode(&data).map_err(|e| unreadable(file, &e))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Checksum256::default(), Vec::new()),
            Err(_) => return Err(unreadable(file, "the file cannot be opened")),
        };
        Ok(ConsensusRecordStore {
            file: file.to_path_buf(),
            chain,
            records,
            writes: 0,
        })
    }

    /// The chain the records are of; zero if they were written before the
    /// node had a chain.
    pub fn chain_id(&self) -> &Checksum256 {
        &self.chain
    }

    /// Gives the file the id of the chain. Fails if that could not be made
    /// durable.
    pub fn set_chain(&mut self, chain: &Checksum256) -> Result<(), String> {
        self.write(&encode(chain, &self.records))?;
        self.chain = *chain;
        self.writes += 1;
        Ok(())
    }

    /// The file is of another chain: it is renamed, not removed (the
    /// operator may have pointed the node at the wrong database), and this
    /// store starts empty for `chain`. Returns the new name.
    pub fn set_aside(&mut self, chain: &Checksum256) -> Result<PathBuf, String> {
        let mut aside = self.file.clone().into_os_string();
        aside.push(format!(".chain-{}", psio::hex::to_hex(&self.chain[..8]).to_uppercase()));
        let aside = PathBuf::from(aside);
        std::fs::rename(&self.file, &aside).map_err(|e| format!("cannot rename {}: {e}", self.file.display()))?;
        self.sync_directory()?;
        self.records.clear();
        self.chain = *chain;
        Ok(aside)
    }

    pub fn path(&self) -> &Path {
        &self.file
    }

    pub fn records(&self) -> &[ConsensusRecord] {
        &self.records
    }

    pub fn find(&self, producer: AccountNumber) -> Option<&ConsensusRecord> {
        self.records.iter().find(|r| r.producer == producer)
    }

    /// The number of times the file has been written by this object.
    pub fn writes(&self) -> u64 {
        self.writes
    }

    /// Makes `record` the record of its producer, durably. Fails if it
    /// could not be made durable; the records in memory are then unchanged.
    pub fn store(&mut self, record: &ConsensusRecord) -> Result<(), String> {
        let mut next = self.records.clone();
        match next.iter_mut().find(|r| r.producer == record.producer) {
            Some(existing) => *existing = record.clone(),
            None => next.push(record.clone()),
        }
        self.write(&encode(&self.chain, &next))?;
        self.records = next;
        self.writes += 1;
        Ok(())
    }

    fn write(&self, data: &[u8]) -> Result<(), String> {
        let mut tmp = self.file.clone().into_os_string();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        let failed = |what: &str, path: &Path, e: std::io::Error| format!("cannot {what} {}: {e}", path.display());
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp).map_err(|e| failed("create", &tmp, e))?;
        file.write_all(data).map_err(|e| failed("write", &tmp, e))?;
        // `sync_all` waits for the data to be on the medium (on macOS it is
        // F_FULLFSYNC, not fsync): a power loss is exactly what this record
        // has to survive.
        file.sync_all().map_err(|e| failed("sync", &tmp, e))?;
        drop(file);
        std::fs::rename(&tmp, &self.file).map_err(|e| failed("replace", &self.file, e))?;
        self.sync_directory()
    }

    /// A rename is only durable when the directory is.
    fn sync_directory(&self) -> Result<(), String> {
        let dir = match self.file.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        };
        std::fs::File::open(dir)
            .and_then(|dir| dir.sync_all())
            .map_err(|e| format!("cannot sync {}: {e}", dir.display()))
    }
}

/// The node's hold on the file. (A member of `CftState`, which is where the
/// C++ has `voted_for`; the C++ members are `blocknet::_consensus_record`
/// and `_saved_record`.)
#[derive(Debug)]
pub struct RecordState {
    /// The file, once a node with a producer name has loaded its producers.
    pub store: Option<ConsensusRecordStore>,
    /// The record of the producer as it is in the file.
    pub saved: Option<ConsensusRecord>,
    /// The producer name whose record was looked for last.
    pub loaded_for: AccountNumber,
    /// C++ `_record_applied`: whether the file has been matched to this
    /// node's chain and the record of the producer read back. It cannot be
    /// while the node has no chain.
    pub applied: bool,
    /// The prepares of `best_prepared` as they were last recorded or read
    /// back (C++ `_recorded_proof`): after a restart `confirmations` is
    /// empty, and a view change of the leader is only accepted with them.
    pub proof_id: Checksum256,
    pub proof_prepares: Vec<ProducerConfirm>,
    pub proof_next_prepares: Option<Vec<ProducerConfirm>>,
    /// C++ `_restored_prepared`: `best_prepared` as it was read back.
    pub restored_prepared: Checksum256,
    /// C++ `_abstain_until`: set when this producer has no record although
    /// the chain exists; until then it signs nothing
    /// ([`Node::load_consensus_record`]).
    pub abstain_until: Option<std::time::Instant>,
    /// C++ `_missing_record_wait`: longer than the election timeout (cft, 3
    /// to 6 s) and the view timeout (bft, 10 s) as they start out.
    pub missing_record_wait: std::time::Duration,
}

impl Default for RecordState {
    fn default() -> RecordState {
        RecordState {
            store: None,
            saved: None,
            loaded_for: AccountNumber::default(),
            applied: false,
            proof_id: Checksum256::default(),
            proof_prepares: Vec::new(),
            proof_next_prepares: None,
            restored_prepared: Checksum256::default(),
            abstain_until: None,
            missing_record_wait: std::time::Duration::from_secs(30),
        }
    }
}

/// A test-only crash point (the live test of what a killed producer does
/// after a restart, `live/sync_live.py`): with the environment variable
/// `PSINODE_RS_CRASH_AFTER=<what>:<n>[:<ms>]` the process is killed with
/// SIGKILL (no destructor, no flush) `ms` milliseconds (default 150) after
/// it has signed and queued the `n`th message of kind `what` (`vote`,
/// `prepare`, `commit`, `view-change`). The delay is what lets the message
/// leave: the link writes it on another thread once the handler returns. A
/// kill from outside is no more exact than that, and whatever the node
/// signs in those milliseconds it has recorded like the rest.
///
/// Compiled only into debug builds; a release build has no trace of it.
#[cfg(debug_assertions)]
pub(crate) fn crash_point(what: &str) {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::OnceLock;
    static SPEC: OnceLock<Option<(String, u64, u64)>> = OnceLock::new();
    static SEEN: AtomicU64 = AtomicU64::new(0);
    let spec = SPEC.get_or_init(|| {
        let value = std::env::var("PSINODE_RS_CRASH_AFTER").ok()?;
        let mut parts = value.split(':');
        let what = parts.next()?.to_string();
        let n = parts.next()?.parse().ok()?;
        let ms = match parts.next() {
            Some(ms) => ms.parse().ok()?,
            None => 150,
        };
        Some((what, n, ms))
    });
    if let Some((wanted, n, ms)) = spec {
        if wanted == what && SEEN.fetch_add(1, Ordering::Relaxed) + 1 == *n {
            log::error!(target: "consensus", "Crash point: SIGKILL in {ms} ms, after {what} {n}");
            let ms = *ms;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(ms));
                // What `kill -9` does: no handler runs, nothing is flushed.
                // (If `kill` cannot be started, `abort`: SIGABRT, which
                // runs no destructor and flushes nothing either.)
                let _ = std::process::Command::new("kill")
                    .args(["-9", &std::process::id().to_string()])
                    .status();
                std::process::abort();
            });
        }
    }
}

#[cfg(not(debug_assertions))]
#[inline(always)]
pub(crate) fn crash_point(_what: &str) {}

impl Node {
    /// C++ `load_consensus_record` and `match_consensus_record`, called
    /// where the C++ calls them: when the node has learnt its chain
    /// (`load_producers`, after the term was set from the head block and
    /// before `set_producers`, which can already send a view change), when
    /// its producer name changes, and whenever the producers are set (the
    /// chain may have got its first block just now). Here all of them are
    /// the start of `set_producers`.
    ///
    /// Without a chain (an empty database) the file cannot be matched to
    /// one yet:
    /// * No file, or a file from before any chain: this producer has
    ///   signed nothing on the chain to come. A record that says so is
    ///   written at once, so that every later start finds one.
    /// * A file of some chain: whether it is the chain this node is about
    ///   to get (its database was removed to sync again: the record must
    ///   hold) or another is not known. Nothing is signed until it is.
    pub(crate) fn load_consensus_record(&mut self) -> ForkResult<()> {
        if self.self_ == AccountNumber::default() {
            return Ok(());
        }
        if self.cft.record.loaded_for == self.self_ {
            self.match_consensus_record();
            return Ok(());
        }
        if self.cft.record.store.is_none() {
            let file = self.chain.database_directory().join(FILE_NAME);
            // A producer that does not know what it signed must not sign.
            self.cft.record.store = Some(ConsensusRecordStore::open(&file).map_err(other)?);
        }
        self.cft.record.loaded_for = self.self_;
        self.cft.record.saved = None;
        self.cft.record.abstain_until = None;
        self.cft.record.applied = false;
        let chain = self.chain.chain_id().map_err(|e| other(e.to_string()))?;
        let file_chain = *self.cft.record.store.as_ref().expect("opened").chain_id();
        if chain != Checksum256::default() {
            if self.resolve_record_chain(&chain) {
                self.apply_consensus_record();
            }
        } else if file_chain == Checksum256::default() {
            let found = self
                .cft
                .record
                .store
                .as_ref()
                .and_then(|store| store.find(self.self_))
                .cloned();
            match found {
                Some(record) => self.restore_record_of_self(record),
                None => {
                    log::info!(target: "consensus", "New consensus record for {}", self.self_);
                    self.save_consensus_record();
                }
            }
        } else {
            log::info!(
                target: "consensus",
                "The consensus record is of chain {} and this node has no chain yet: it is used if that is the chain it gets",
                crate::node::hex(&file_chain)
            );
        }
        Ok(())
    }

    /// C++ `resolve_record_chain`: matches the record file to the chain
    /// this node has, which it can do once the node has a block of it (its
    /// own boot block, a block from a peer, the state of a snapshot).
    /// * A file written before there was a chain is this chain's.
    /// * A file of another chain is not used. It is renamed, not removed,
    ///   and said so: the node directory was used for another chain
    ///   before, or the node was pointed at the wrong database.
    ///
    /// Returns false if the file could not be brought in line (nothing is
    /// signed then).
    fn resolve_record_chain(&mut self, id: &Checksum256) -> bool {
        let Some(store) = &mut self.cft.record.store else {
            return false;
        };
        let other_chain = *store.chain_id();
        let result = if other_chain == Checksum256::default() {
            store.set_chain(id)
        } else if other_chain != *id {
            store.set_aside(id).map(|aside| {
                log::warn!(
                    target: "consensus",
                    "The consensus record is of another chain ({}; this chain is {}). It is not used, and was renamed to {}",
                    crate::node::hex(&other_chain),
                    crate::node::hex(id),
                    aside.display()
                );
            })
        } else {
            Ok(())
        };
        match result {
            Ok(()) => true,
            Err(e) => {
                log::error!(target: "consensus", "Cannot match the consensus record to the chain, nothing is signed: {e}");
                false
            }
        }
    }

    /// C++ `match_consensus_record`: the record once the node has its
    /// chain, if it had none when the record was looked for. Returns false
    /// if the record cannot be used yet.
    fn match_consensus_record(&mut self) -> bool {
        if self.cft.record.applied || self.cft.record.store.is_none() || self.self_ == AccountNumber::default() {
            return true;
        }
        let Ok(chain) = self.chain.chain_id() else {
            return false;
        };
        if chain != Checksum256::default() {
            if !self.resolve_record_chain(&chain) {
                return false;
            }
            self.apply_consensus_record();
            return true;
        }
        // No chain yet. A record from before any chain can be added to; a
        // record of some chain cannot be used until it is known whether
        // this node gets that chain.
        self.cft
            .record
            .store
            .as_ref()
            .is_some_and(|store| *store.chain_id() == Checksum256::default())
    }

    /// C++ `is_producer_of_chain`: whether this node's producer name is a
    /// producer, or about to be one, as of the head block or as of the last
    /// irreversible block.
    fn is_producer_of_chain(&self) -> bool {
        let me = self.self_;
        let is_in = |state: &psinode_native::fork_db::BlockHeaderState| {
            state.producers.is_producer(me) || state.next_producers.as_ref().is_some_and(|next| next.is_producer(me))
        };
        is_in(self.chain.get_head_state())
            || self
                .chain
                .get_block_id(self.chain.commit_index())
                .ok()
                .and_then(|id| self.chain.get_state(&id))
                .is_some_and(is_in)
    }

    /// C++ `apply_consensus_record`: the record of this producer on this
    /// chain, now that the file is known to be this chain's.
    ///
    /// A producer name without a record on a chain that exists:
    ///
    /// * The name is not a producer of the chain, neither at the head nor
    ///   at the last irreversible block (a node that synced, or loaded a
    ///   snapshot, and may be made a producer later). Whatever it signed
    ///   when it was a producer before, if it ever was, it signed as a
    ///   member of a producer set that the chain has irreversibly left; as
    ///   a member of a set to come it has signed nothing. It gets its
    ///   record at once.
    /// * The name is a producer: this is a node that ran before records
    ///   were kept, or a node whose record was lost (a restored backup, a
    ///   deleted file, a record of another chain). They cannot be told
    ///   apart, and the second may have signed things it no longer knows.
    ///   Nothing makes that safe; what is done is to sign nothing for
    ///   `missing_record_wait`, so that a vote or a prepare it gave just
    ///   before it stopped has been counted or has timed out before it
    ///   signs again. Whether such a producer should rather stay silent
    ///   until its operator says so is a decision for the operator of the
    ///   network.
    fn apply_consensus_record(&mut self) {
        self.cft.record.applied = true;
        let found = self
            .cft
            .record
            .store
            .as_ref()
            .and_then(|store| store.find(self.self_))
            .cloned();
        match found {
            Some(record) => self.restore_record_of_self(record),
            None if !self.is_producer_of_chain() => {
                log::info!(target: "consensus", "New consensus record for {}: it is not a producer now", self.self_);
                self.save_consensus_record();
            }
            None => {
                let wait = self.cft.record.missing_record_wait;
                self.cft.record.abstain_until = Some(std::time::Instant::now() + wait);
                log::warn!(
                    target: "consensus",
                    "No consensus record for {} on an existing chain: what it signed before, if anything, is not known. It signs nothing for {} s",
                    self.self_,
                    wait.as_secs()
                );
            }
        }
    }

    fn restore_record_of_self(&mut self, record: ConsensusRecord) {
        if record.term > self.current_term {
            self.current_term = record.term;
            self.chain.set_term(record.term);
        }
        // cft: the vote belongs to the term it was cast in. In a later term
        // (the chain has moved on) this producer has not voted.
        if record.term == self.current_term && record.voted_for != AccountNumber::default() {
            self.cft.voted_for = record.voted_for;
        }
        // bft
        if record.best_confirm > self.bft.best_confirm {
            self.bft.best_confirm = record.best_confirm;
        }
        if record.best_prepared > self.bft.best_prepared {
            self.bft.best_prepared = record.best_prepared;
            self.cft.record.restored_prepared = record.best_prepared.2;
            self.cft.record.proof_id = record.best_prepared.2;
            self.cft.record.proof_prepares = record.prepares.clone();
            self.cft.record.proof_next_prepares = record.next_prepares.clone();
        }
        log::info!(
            target: "consensus",
            "Restored consensus record of {}: term={} voted for={} confirmed={} prepared={}",
            self.self_,
            record.term,
            record.voted_for,
            crate::node::hex(&record.best_confirm.2),
            crate::node::hex(&record.best_prepared.2)
        );
        self.cft.record.saved = Some(record);
    }

    /// C++ `save_consensus_record`: makes what this producer is about to
    /// sign durable. Every place that signs a consensus message calls this
    /// first and sends nothing if it returns false. It writes (and syncs)
    /// only when something has changed since the last write, so the
    /// messages of one decision cost one sync, and a repeated message none.
    pub(crate) fn save_consensus_record(&mut self) -> bool {
        if self.self_ == AccountNumber::default() || self.cft.record.store.is_none() {
            return true;
        }
        if !self.match_consensus_record() {
            return false;
        }
        if let Some(until) = self.cft.record.abstain_until {
            if std::time::Instant::now() < until {
                return false;
            }
            self.cft.record.abstain_until = None;
            log::info!(target: "consensus", "Starting a consensus record for {}", self.self_);
        }
        let mut record = ConsensusRecord {
            producer: self.self_,
            term: self.current_term,
            voted_for: self.cft.voted_for,
            best_confirm: self.bft.best_confirm,
            best_prepared: self.bft.best_prepared,
            prepares: Vec::new(),
            next_prepares: None,
        };
        self.fill_prepared_proof(&mut record);
        if let Some(saved) = &self.cft.record.saved {
            // Nothing recorded is ever taken back
            record.term = record.term.max(saved.term);
            if *saved == record {
                return true;
            }
        }
        let result = match &mut self.cft.record.store {
            Some(store) => store.store(&record),
            None => Ok(()),
        };
        match result {
            Ok(()) => {
                self.cft.record.saved = Some(record);
                true
            }
            Err(e) => {
                log::error!(target: "consensus", "Cannot record consensus state, nothing is signed: {e}");
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(name: &str) -> AccountNumber {
        name.parse().unwrap()
    }

    /// The bytes of the file: the same record and the same bytes as the C++
    /// test "consensus record format" (`libraries/net/test/
    /// test_consensus_record.cpp`).
    #[test]
    fn format() {
        let cft = ConsensusRecord {
            producer: account("alice"),
            term: 7,
            voted_for: account("bob"),
            ..Default::default()
        };
        let bft = ConsensusRecord {
            producer: account("bob"),
            term: 0x01020304,
            voted_for: AccountNumber::default(),
            best_confirm: (9, 0x11121314, [0xab; 32]),
            best_prepared: (8, 0x21222324, [0xcd; 32]),
            prepares: vec![
                ProducerConfirm {
                    producer: account("alice"),
                    signature: vec![1, 2, 3],
                },
                ProducerConfirm {
                    producer: account("bob"),
                    signature: vec![],
                },
            ],
            next_prepares: Some(vec![ProducerConfirm {
                producer: account("carol"),
                signature: vec![0xff],
            }]),
        };
        let records = vec![cft, bft];
        let chain = [0xee; 32];
        let bytes = encode(&chain, &records);
        assert_eq!(decode(&bytes).unwrap(), (chain, records));
        let expected = concat!(
            "70736962636F6E73", // "psibcons"
            "02000000",         // version
            "22010000",         // size of the payload
            "EEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEE", // chain id
            "02000000",         // two records
            "00B82A1B83AEDF04", // alice: term 7, voted for bob, nothing else
            "07000000",
            "0029A41B0B345E05",
            "00000000000000000000000000000000000000000000000000000000000000000000000000000000", // bestConfirm
            "00000000000000000000000000000000000000000000000000000000000000000000000000000000", // bestPrepared
            "00000000",         // no prepares
            "00",               // no nextPrepares
            "0029A41B0B345E05", // bob: term 0x01020304, no vote
            "04030201",
            "0000000000000000",
            "0900000014131211ABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABAB", // bestConfirm
            "0800000024232221CDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCD", // bestPrepared
            "02000000",         // two prepares
            "00B82A1B83AEDF0403000000010203",
            "0029A41B0B345E0500000000",
            "01",               // nextPrepares
            "01000000",
            "0023359CC3B7A80501000000FF",
            // sha256 of the payload
            "AF7D7C84059087E6367DD3719208E14E5DCCCB20AF4AA461A95D68B0525285A3",
        );
        assert_eq!(psio::hex::to_hex(&bytes).to_uppercase(), expected);

        // Anything that is not exactly a record file is refused
        for i in 0..bytes.len() {
            let mut changed = bytes.clone();
            changed[i] ^= 1;
            assert!(decode(&changed).is_err(), "byte {i}");
        }
        for n in 0..bytes.len() {
            assert!(decode(&bytes[..n]).is_err(), "{n} bytes");
        }
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(decode(&longer).is_err());
    }

    #[test]
    fn store() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE_NAME);
        let mut alice = ConsensusRecord {
            producer: account("alice"),
            term: 3,
            ..Default::default()
        };
        let bob = ConsensusRecord {
            producer: account("bob"),
            term: 4,
            voted_for: account("alice"),
            ..Default::default()
        };
        {
            let mut store = ConsensusRecordStore::open(&file).unwrap();
            assert!(store.records().is_empty());
            store.store(&alice).unwrap();
            store.store(&bob).unwrap();
            alice.term = 5;
            store.store(&alice).unwrap();
            assert_eq!(store.writes(), 3);
            assert!(!dir.path().join("consensus-record.tmp").exists());
        }
        {
            let store = ConsensusRecordStore::open(&file).unwrap();
            assert_eq!(store.find(alice.producer), Some(&alice));
            assert_eq!(store.find(bob.producer), Some(&bob));
            assert_eq!(store.find(account("carol")), None);
        }
        // The chain the file is of
        {
            let mut store = ConsensusRecordStore::open(&file).unwrap();
            assert_eq!(*store.chain_id(), [0u8; 32]);
            store.set_chain(&[0x5a; 32]).unwrap();
            let again = ConsensusRecordStore::open(&file).unwrap();
            assert_eq!(*again.chain_id(), [0x5a; 32]);
            assert_eq!(again.find(bob.producer), Some(&bob));
            // A file of another chain is renamed, not removed
            let aside = store.set_aside(&[0x77; 32]).unwrap();
            assert_eq!(aside, dir.path().join("consensus-record.chain-5A5A5A5A5A5A5A5A"));
            assert!(!file.exists());
            let old = ConsensusRecordStore::open(&aside).unwrap();
            assert_eq!(*old.chain_id(), [0x5a; 32]);
            assert_eq!(old.find(bob.producer), Some(&bob));
            assert!(store.records().is_empty());
            store.store(&bob).unwrap();
            assert_eq!(*ConsensusRecordStore::open(&file).unwrap().chain_id(), [0x77; 32]);
        }
        // A file that cannot be read back is not an empty record, and the
        // operator is told what can be done about it and at what risk (the
        // same words as the C++ node's)
        let mut version1 = b"psibcons\x01\0\0\0\x04\0\0\0\0\0\0\0".to_vec();
        version1.extend_from_slice(&[b'x'; 32]);
        for content in [b"psibcons".to_vec(), b"something else".to_vec(), version1] {
            std::fs::write(&file, content).unwrap();
            let message = ConsensusRecordStore::open(&file).unwrap_err();
            assert!(
                message.starts_with(&format!("The consensus record {} cannot be read (", file.display())),
                "{message}"
            );
            assert!(
                message.ends_with(
                    "). It holds what this node's producers have voted for and signed, and without it \
                     this node cannot know what it must not sign again, so it does not start. If you \
                     have an intact copy of the file that is at least as new as the last time this node \
                     ran as a producer, put it back. Otherwise move the file away and start the node: it \
                     then signs nothing for its first 30 seconds on this chain and keeps a new record. \
                     That is safe only if nothing this producer signed in the current term (CFT) or view \
                     (BFT) is still undecided; if you cannot tell, keep the node stopped until the chain \
                     has moved to a later term or view (an election or a view change has happened \
                     without it) and then move the file away."
                ),
                "{message}"
            );
        }
        std::fs::remove_file(&file).unwrap();
        // A record that cannot be written is reported
        let mut nowhere = ConsensusRecordStore::open(&dir.path().join("missing").join(FILE_NAME)).unwrap();
        assert!(nowhere.store(&alice).is_err());
        assert_eq!(nowhere.find(alice.producer), None);
    }
}
