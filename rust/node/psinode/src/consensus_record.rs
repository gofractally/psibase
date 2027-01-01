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
//! directory of the other.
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
//! it fails. It writes only when something changed since the last write:
//! the messages of one decision cost one update.
//!
//! **The file** is small, memory-mapped and updated in place, in one of two
//! slots, so that a process that is killed at any instruction leaves the
//! record from before the update or the new one ([`ConsensusRecordStore`]).
//! That is the case this record is for. It is forced to the disk only where
//! the database is (`database-sync` `flush` or `full`, [`RecordSync`]); at
//! the default it does not survive a loss of power, as the database does
//! not. After a loss of power without a sync the file can hold a record
//! that is older than what the producer last signed, and it looks valid:
//! the producer then starts from a promise it has since gone beyond.
//! Nothing detects that.
//!
//! In so many words: **the record does not cover a loss of power unless
//! sync is turned on.** With `database-sync` `none` the power loss can roll
//! back the record and the database independently, each to some earlier
//! state of its own. A BFT leader that had produced and prepared block B
//! can come back with neither B nor the record of its prepare, find the
//! view still its own, lead again and prepare another block B' at that
//! height: two prepares of one producer in one view. What is covered at the
//! default is the process being killed (and the machine staying up), which
//! is the common case.
//!
//! One more gap, with any sync level, is described where a block is
//! produced (`producer.rs` `on_block_timer`): a store that begins to fail
//! is discovered after the block exists.
//!
//! **A full disk.** Every byte of the file is written when it is made (it
//! is not left as a hole). On a file system that allocates what is written
//! and then writes in place, the blocks are the file's from then on: a full
//! disk is an error of the update that makes the file, which is reported
//! and after which nothing is signed, and not a fault (SIGBUS) at the first
//! write into a mapped page later. No more than that is promised. On a
//! copy-on-write file system (a write to a mapped page takes a new block:
//! always on btrfs or ZFS, on APFS for a block that a snapshot or a clone
//! still holds) and on one that compresses (a run of zeros takes almost
//! nothing), writing zeros reserves nothing, and a write into the mapped
//! file on a full disk can still end the process with SIGBUS. That kills
//! the node before the message that the write was for is sent, so nothing
//! is signed without its record; the slot being written is left with a
//! checksum that does not match and the file reads back as before the
//! update. It is an outage, not a double signature. Keep the node directory
//! off a disk that fills up.
//!
//! **A missing record cannot be told from a first start**, except by the
//! process that boots the chain. See [`RecordState`] for what a producer
//! name without a record does (it signs nothing for 5 to 10 minutes from
//! the moment the process took the name).
//!
//! **Leading is signing**: a node for which [`Node::save_consensus_record`]
//! is false does not become leader, does not count votes for itself, and
//! does not produce a block (`producer.rs` `on_block_timer`, `cft.rs`
//! `request_vote` and `check_votes`, `bft.rs` `set_producer_view_group`).

use crate::node::{other, Node};
use psibase::{AccountNumber, BlockNum, Checksum256, TermNum};
use psinode_native::fork_db::{BlockOrder, ForkResult};
use psinode_net::ProducerConfirm;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The name of the file in the database directory.
pub const FILE_NAME: &str = "consensus-record";

const MAGIC: &[u8; 8] = b"psibcons";
const VERSION: u32 = 3;

/// What the operator is told when the file cannot be read back. The same
/// text as the C++ node's (`ConsensusRecordStore::unreadable`).
pub fn unreadable(file: &Path, why: &str) -> String {
    format!(
        "The consensus record {} cannot be read ({why}). It holds what this node's producers \
         have voted for and signed, and without it this node cannot know what it must not sign \
         again, so it does not start. If you have an intact copy of the file that is at least \
         as new as the last time this node ran as a producer, put it back. Otherwise move the \
         file away and start the node: its producer then signs nothing for a time between 5 \
         and 10 minutes (unless consensus-record-wait-min and consensus-record-wait-max say \
         otherwise), drawn at random, counted from the start, and then keeps a new record. \
         The wait is there so that whatever this producer signed before has been decided or \
         has timed out. Only if you know that nothing it signed in the current term (CFT) or \
         view (BFT) is still undecided, you can end the wait by starting the node with \
         --skip-consensus-record-wait.",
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

/// What a second process is told (C++ `ConsensusRecordStore::inUse`).
pub fn in_use(file: &Path) -> String {
    format!(
        "The consensus record {0} is in use by another process (its lock {0}.lock is held). Two \
         nodes must not sign as the same producers from one record: this one does not start \
         with it. Stop the other node, or give this one a database directory of its own.",
        file.display()
    )
}

fn invalid(text: &str) -> String {
    format!("consensus record: {text}")
}

/// When the record is forced to the disk (C++ `ConsensusRecordSync`): what
/// the database's sync level says (`database-sync`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecordSync {
    /// never: the page cache keeps what a killed process wrote
    #[default]
    None,
    /// msync and fsync before the caller may send
    Flush,
    /// also the drive's cache (F_FULLFSYNC where it differs)
    Full,
}

/// The size of the header: 65536 bytes, so that a slot starts on a page
/// boundary whatever the size of a page.
pub const HEADER_SIZE: usize = 65536;
pub const SLOT_SIZE: usize = 65536;
pub const SLOT_COUNT: usize = 2;
/// checksum, sequence number, size
pub const SLOT_HEADER: usize = 32 + 8 + 4;
pub const MAX_PAYLOAD: usize = SLOT_SIZE - SLOT_HEADER;
pub const FILE_SIZE: usize = HEADER_SIZE + SLOT_COUNT * SLOT_SIZE;

/// The header of a file: it never changes once it is written.
pub fn header() -> Vec<u8> {
    let mut result = MAGIC.to_vec();
    result.extend_from_slice(&VERSION.to_le_bytes());
    result.extend_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
    result.extend_from_slice(&(SLOT_SIZE as u32).to_le_bytes());
    result.extend_from_slice(&(SLOT_COUNT as u32).to_le_bytes());
    result.resize(HEADER_SIZE, 0);
    result
}

/// The payload of a slot. The file, all integers little-endian:
///
/// ```text
/// header, 65536 bytes:
///   "psibcons"               8 bytes
///   version = 3              u32
///   size of the header       u32 (65536)
///   size of a slot           u32 (65536)
///   number of slots          u32 (2)
///   zero                     to the end of the header
/// slot, 65536 bytes, twice:
///   sha256 of what follows   32 bytes: of the sequence number, the size
///                            and the payload
///   sequence number          u64
///   size of the payload      u32
///   payload:
///     chain id               32 bytes (zero: no chain yet)
///     number of records      u32
///     for each record:
///       producer             u64
///       term                 u32
///       votedFor             u64
///       bestConfirm          u32 term, u32 blockNum, 32 bytes id
///       bestPrepared         u32 term, u32 blockNum, 32 bytes id
///       prepares             u32 count, then for each:
///                              u64 producer, u32 size, signature
///       has nextPrepares     u8 (0 or 1)
///       nextPrepares         as prepares, if present
/// ```
///
/// The state is the payload of the slot whose checksum is right and whose
/// sequence number is the higher. An update writes the other slot (the
/// payload, the size, the sequence number, and the checksum last) and never
/// touches the current one: a process that is killed at any point of an
/// update leaves the state from before the update, or the new one.
///
/// The records are those of one chain, named by its id (the id of its first
/// block, `StatusRow::chainId`). A node directory that is used for another
/// chain must not take over the record: the terms and blocks in it mean
/// nothing there, and a BFT producer would sit in the old chain's view.
/// Nothing is written before the node has a chain: a record is of a chain.
/// (A file from an earlier build of this format can carry the zero id, "no
/// chain yet", written by a producer that started on an empty database.
/// What it says, that nothing was signed on the chain to come, is what
/// cannot be known of a chain that is then learned from peers: such records
/// are not taken over, see [`ConsensusRecordStore::for_chain`].) (The chain
/// id is in the payload and not in the header because a header updated in
/// place could be found half written.)
///
/// Only one process uses a file: the store holds an exclusive advisory lock
/// (`flock`) on `<file>.lock` for as long as it lives, and a second store
/// on the same file fails to open. (The lock is a file of its own because
/// the record file is replaced when it is set aside, and need not exist
/// yet.) It is the same lock as the C++ node's, so the two exclude each
/// other on one directory.
///
/// The file's blocks are reserved when it is made (every byte of it is
/// written, not left as a hole), so that a full disk is an error of the
/// update that makes the file, which is reported and after which nothing is
/// signed, and not a fault (SIGBUS) at the first write into a mapped page
/// later. What that cannot cover: a file system that does not keep written
/// blocks in place (copy-on-write with snapshots, compression).
///
/// A payload must fit a slot: 65,492 bytes. If the records do not fit, the
/// prepares are left out (they constrain nothing); if they still do not
/// fit, the update fails and nothing is signed.
pub fn encode(chain: &Checksum256, records: &[ConsensusRecord]) -> Vec<u8> {
    fn put_block(out: &mut Vec<u8>, block: &BlockOrder) {
        out.extend_from_slice(&block.0.to_le_bytes());
        out.extend_from_slice(&block.1.to_le_bytes());
        out.extend_from_slice(&block.2[..]);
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
    payload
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
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(
            self.take(8)?.try_into().expect("8 bytes"),
        ))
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

/// A payload that is not exactly a payload is an error.
pub fn decode(payload: &[u8]) -> Result<(Checksum256, Vec<ConsensusRecord>), String> {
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

/// C++ `ConsensusRecordStore::writeSlot`: writes a slot the way an update
/// does: the payload, the size, the sequence number, and the checksum
/// last. `limit` stops it after that many bytes, as a process that is
/// killed is stopped (for the test that no such stop leaves a state that
/// was never stored).
///
/// # Safety
/// `slot` points to `SLOT_SIZE` writable bytes; `payload.len() <= MAX_PAYLOAD`.
pub unsafe fn write_slot(slot: *mut u8, sequence: u64, payload: &[u8], limit: usize) {
    let mut head = sequence.to_le_bytes().to_vec();
    head.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    let mut hashed = head.clone();
    hashed.extend_from_slice(payload);
    let hash = psibase::sha256(&hashed);
    let mut limit = limit;
    let mut copy = |to: usize, from: &[u8]| {
        let n = from.len().min(limit);
        // SAFETY: the caller's promise; every range is within the slot.
        unsafe { std::ptr::copy_nonoverlapping(from.as_ptr(), slot.add(to), n) };
        limit -= n;
    };
    copy(SLOT_HEADER, payload);
    copy(40, &head[8..12]);
    copy(32, &head[0..8]);
    copy(0, &hash[..]);
}

/// The number of bytes an update with this payload writes.
pub fn update_size(payload_size: usize) -> usize {
    payload_size + SLOT_HEADER
}

/// What a file holds (C++ `ConsensusRecordStore::Image`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Image {
    pub chain: Checksum256,
    pub records: Vec<ConsensusRecord>,
    /// The slot that holds the state and its sequence number; no slot (and
    /// sequence 0) in a file that was never written.
    pub slot: Option<usize>,
    pub sequence: u64,
}

/// Reads a file's bytes. An error if they are not a record file, or if both
/// slots were written and neither has a right checksum. (No state and a
/// slot that was never written: the file is new, or its very first update
/// was cut short. Before that update there was no record, and that is the
/// state.)
pub fn read(data: &[u8]) -> Result<Image, String> {
    if data.len() != FILE_SIZE {
        return Err(invalid(&format!(
            "the file has {} bytes, not {FILE_SIZE}",
            data.len()
        )));
    }
    if &data[..MAGIC.len()] != MAGIC {
        return Err(invalid("not a consensus record file"));
    }
    let mut head = Reader {
        data: &data[MAGIC.len()..],
    };
    let version = head.u32()?;
    if version != VERSION {
        return Err(invalid(&format!(
            "version {version}, this node reads version {VERSION}"
        )));
    }
    if head.u32()? as usize != HEADER_SIZE
        || head.u32()? as usize != SLOT_SIZE
        || head.u32()? as usize != SLOT_COUNT
    {
        return Err(invalid("unexpected layout"));
    }
    let mut result = Image::default();
    let mut damaged = 0;
    let mut best: Option<&[u8]> = None;
    for i in 0..SLOT_COUNT {
        let slot = &data[HEADER_SIZE + i * SLOT_SIZE..][..SLOT_SIZE];
        let sequence = u64::from_le_bytes(slot[32..40].try_into().expect("8 bytes"));
        let size = u32::from_le_bytes(slot[40..44].try_into().expect("4 bytes")) as usize;
        let valid =
            size <= MAX_PAYLOAD && psibase::sha256(&slot[32..SLOT_HEADER + size])[..] == slot[..32];
        if !valid {
            // (a slot that was never written is all zero)
            if slot[..SLOT_HEADER].iter().any(|b| *b != 0) {
                damaged += 1;
            }
            continue;
        }
        if best.is_none() || sequence > result.sequence {
            best = Some(&slot[SLOT_HEADER..SLOT_HEADER + size]);
            result.slot = Some(i);
            result.sequence = sequence;
        }
    }
    match best {
        Some(payload) => {
            let (chain, records) = decode(payload)?;
            result.chain = chain;
            result.records = records;
        }
        None if damaged == SLOT_COUNT => return Err(invalid("no slot has a matching checksum")),
        None => {}
    }
    Ok(result)
}

/// The three calls of the C library that `std` does not have. (No crate:
/// the node takes no dependency for them.)
mod sys {
    use std::ffi::c_void;
    use std::os::raw::c_int;
    extern "C" {
        pub fn mmap(
            addr: *mut c_void,
            len: usize,
            prot: c_int,
            flags: c_int,
            fd: c_int,
            offset: i64,
        ) -> *mut c_void;
        pub fn munmap(addr: *mut c_void, len: usize) -> c_int;
        pub fn msync(addr: *mut c_void, len: usize, flags: c_int) -> c_int;
        pub fn fsync(fd: c_int) -> c_int;
    }
    pub const PROT_READ: c_int = 1;
    pub const PROT_WRITE: c_int = 2;
    pub const MAP_SHARED: c_int = 1;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub const MS_SYNC: c_int = 0x10;
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    pub const MS_SYNC: c_int = 4;
}

/// C++ `ConsensusRecordStore`: the file, with one record for each producer
/// name this node has run as. A node that is given another name finds that
/// name's record or none; the old name's record stays for when the name
/// comes back.
#[derive(Debug)]
pub struct ConsensusRecordStore {
    file: PathBuf,
    sync: RecordSync,
    image: Image,
    /// The mapped file (`FILE_SIZE` bytes, shared), once there is one.
    map: *mut u8,
    handle: Option<std::fs::File>,
    /// Whether this store takes the lock of the file, and the lock.
    locked: bool,
    lock: Option<std::fs::File>,
    writes: u64,
}

impl Drop for ConsensusRecordStore {
    fn drop(&mut self) {
        self.unmap();
    }
}

impl ConsensusRecordStore {
    /// Maps the file if there is one. A file that cannot be read back is an
    /// error, not an empty record: the node cannot know what it promised.
    ///
    /// The store takes the lock of the file. If the directory of the file
    /// does not exist yet the lock is taken with the first update.
    pub fn open(file: &Path) -> Result<ConsensusRecordStore, String> {
        Self::open_with(file, true)
    }

    /// A look at a file that takes no lock (a test, a tool), never for a
    /// node.
    pub fn peek(file: &Path) -> Result<ConsensusRecordStore, String> {
        Self::open_with(file, false)
    }

    fn open_with(file: &Path, locked: bool) -> Result<ConsensusRecordStore, String> {
        let mut store = ConsensusRecordStore {
            file: file.to_path_buf(),
            sync: RecordSync::None,
            image: Image::default(),
            map: std::ptr::null_mut(),
            handle: None,
            locked,
            lock: None,
            writes: 0,
        };
        if locked
            && file
                .parent()
                .is_none_or(|dir| dir.as_os_str().is_empty() || dir.is_dir())
        {
            store.lock()?;
        }
        if file.exists() {
            let image = store.map().and_then(|()| {
                // SAFETY: `map` succeeded: FILE_SIZE mapped bytes.
                read(unsafe { std::slice::from_raw_parts(store.map, FILE_SIZE) })
            });
            match image {
                Ok(image) => store.image = image,
                Err(e) => {
                    store.unmap();
                    return Err(unreadable(file, &e));
                }
            }
        }
        Ok(store)
    }

    /// When updates are forced to the disk (the database's sync level).
    pub fn set_sync(&mut self, sync: RecordSync) {
        self.sync = sync;
    }

    pub fn path(&self) -> &Path {
        &self.file
    }

    pub fn records(&self) -> &[ConsensusRecord] {
        &self.image.records
    }

    /// The chain the records are of; zero if they were written before the
    /// node had a chain.
    pub fn chain_id(&self) -> &Checksum256 {
        &self.image.chain
    }

    pub fn find(&self, producer: AccountNumber) -> Option<&ConsensusRecord> {
        self.image.records.iter().find(|r| r.producer == producer)
    }

    /// The number of times the file has been updated by this object.
    pub fn writes(&self) -> u64 {
        self.writes
    }

    /// Makes `record` the record of its producer. Fails if it could not be
    /// written; the state is then unchanged.
    pub fn store(&mut self, record: &ConsensusRecord) -> Result<(), String> {
        let mut next = self.image.records.clone();
        match next.iter_mut().find(|r| r.producer == record.producer) {
            Some(existing) => *existing = record.clone(),
            None => next.push(record.clone()),
        }
        let chain = self.image.chain;
        self.update(&chain, next)
    }

    /// C++ `forChain`: the node has a chain and the file names none (there
    /// is no file, or it is from before any chain): from now on the store
    /// is that chain's. Records from before any chain are not taken over.
    /// Nothing is written until a record is stored. Returns the number of
    /// records that were dropped.
    pub fn for_chain(&mut self, chain: &Checksum256) -> usize {
        let dropped = self.image.records.len();
        self.image.records.clear();
        self.image.chain = *chain;
        dropped
    }

    /// Makes the file now if there is none, with all its blocks (an update
    /// does this itself).
    pub fn reserve(&mut self) -> Result<(), String> {
        if self.locked {
            self.lock()?;
        }
        if self.map.is_null() {
            self.create()?;
        }
        Ok(())
    }

    /// The exclusive lock of the file, held until the store goes.
    fn lock(&mut self) -> Result<(), String> {
        if self.lock.is_some() {
            return Ok(());
        }
        let mut name = self.file.clone().into_os_string();
        name.push(".lock");
        let name = PathBuf::from(name);
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options
            .open(&name)
            .map_err(|e| format!("cannot open {}: {e}", name.display()))?;
        // (flock, LOCK_EX | LOCK_NB: what the C++ node takes)
        match file.try_lock() {
            Ok(()) => {
                self.lock = Some(file);
                Ok(())
            }
            Err(std::fs::TryLockError::WouldBlock) => Err(in_use(&self.file)),
            Err(std::fs::TryLockError::Error(e)) => {
                Err(format!("cannot lock {}: {e}", name.display()))
            }
        }
    }

    /// The file is of another chain: it is renamed, not removed (the
    /// operator may have pointed the node at the wrong database), and this
    /// store starts empty for `chain`. Returns the new name:
    /// `<file>.chain-<the first 8 bytes of the other chain's id>`, with
    /// `.1`, `.2`, ... appended if that name is taken: an earlier file of
    /// that chain is not overwritten. (No other process makes names here
    /// meanwhile: this one holds the lock.)
    pub fn set_aside(&mut self, chain: &Checksum256) -> Result<PathBuf, String> {
        let mut base = self.file.clone().into_os_string();
        base.push(format!(
            ".chain-{}",
            psio::hex::to_hex(&self.image.chain[..8]).to_uppercase()
        ));
        let mut aside = PathBuf::from(&base);
        let mut n = 1;
        while aside.symlink_metadata().is_ok() {
            let mut name = base.clone();
            name.push(format!(".{n}"));
            aside = PathBuf::from(name);
            n += 1;
        }
        if self.locked {
            self.lock()?;
        }
        self.unmap();
        std::fs::rename(&self.file, &aside)
            .map_err(|e| format!("cannot rename {}: {e}", self.file.display()))?;
        if self.sync != RecordSync::None {
            self.sync_directory()?;
        }
        self.image = Image {
            chain: *chain,
            ..Image::default()
        };
        Ok(aside)
    }

    /// The update: into the slot that does not hold the state.
    fn update(
        &mut self,
        chain: &Checksum256,
        mut records: Vec<ConsensusRecord>,
    ) -> Result<(), String> {
        let mut payload = encode(chain, &records);
        if payload.len() > MAX_PAYLOAD {
            // The prepares constrain nothing
            for record in &mut records {
                record.prepares.clear();
                if let Some(next) = &mut record.next_prepares {
                    next.clear();
                }
            }
            payload = encode(chain, &records);
            if payload.len() > MAX_PAYLOAD {
                return Err(format!(
                    "the consensus record does not fit its file: {} bytes, at most {MAX_PAYLOAD}",
                    payload.len()
                ));
            }
        }
        if self.locked {
            self.lock()?;
        }
        if self.map.is_null() {
            self.create()?;
        }
        let target = self.image.slot.map_or(0, |slot| (slot + 1) % SLOT_COUNT);
        let sequence = self.image.sequence + 1;
        // SAFETY: the file is mapped (FILE_SIZE bytes) and the slot is
        // within it; the payload fits a slot.
        let slot = unsafe { self.map.add(HEADER_SIZE + target * SLOT_SIZE) };
        unsafe { write_slot(slot, sequence, &payload, usize::MAX) };
        if self.sync != RecordSync::None {
            // (the whole slot: it starts and ends on a page boundary)
            // SAFETY: a mapped range.
            if unsafe { sys::msync(slot.cast(), SLOT_SIZE, sys::MS_SYNC) } != 0 {
                return Err(format!(
                    "cannot sync {}: {}",
                    self.file.display(),
                    std::io::Error::last_os_error()
                ));
            }
            let handle = self.handle.as_ref().expect("a mapped file is open");
            Self::sync_file(self.sync, handle)
                .map_err(|e| format!("cannot sync {}: {e}", self.file.display()))?;
        }
        self.image = Image {
            chain: *chain,
            records,
            slot: Some(target),
            sequence,
        };
        self.writes += 1;
        Ok(())
    }

    /// fsync returns once the data has been handed to the drive. On macOS
    /// the drive may still hold it in its cache, and only F_FULLFSYNC
    /// (`sync_all`) waits for it to be on the medium.
    fn sync_file(sync: RecordSync, file: &std::fs::File) -> std::io::Result<()> {
        match sync {
            RecordSync::None => Ok(()),
            RecordSync::Full => file.sync_all(),
            RecordSync::Flush => {
                use std::os::fd::AsRawFd;
                loop {
                    // SAFETY: an open descriptor.
                    if unsafe { sys::fsync(file.as_raw_fd()) } == 0 {
                        return Ok(());
                    }
                    let e = std::io::Error::last_os_error();
                    if e.kind() != std::io::ErrorKind::Interrupted {
                        return Err(e);
                    }
                }
            }
        }
    }

    /// A new file appears whole: made under another name, with its header
    /// and all its blocks, and renamed.
    fn create(&mut self) -> Result<(), String> {
        let mut tmp = self.file.clone().into_os_string();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        let failed = |what: &str, path: &Path, e: std::io::Error| {
            format!("cannot {what} {}: {e}", path.display())
        };
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).create(true).truncate(true);
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp).map_err(|e| failed("create", &tmp, e))?;
        // Every byte is written, where `set_len` alone would leave holes.
        // On a file system that allocates what is written and writes in
        // place, the blocks are the file's from here on, and a disk that
        // has no room for them says so now. On a copy-on-write or
        // compressing file system this reserves nothing (the module docs,
        // "A full disk").
        let mut data = header();
        data.resize(FILE_SIZE, 0);
        let written = file
            .write_all(&data)
            .map_err(|e| failed("write", &tmp, e))
            .and_then(|()| Self::sync_file(self.sync, &file).map_err(|e| failed("sync", &tmp, e)));
        drop(file);
        let made = written.and_then(|()| {
            std::fs::rename(&tmp, &self.file).map_err(|e| failed("replace", &self.file, e))
        });
        if let Err(e) = made {
            // (what there is of it holds blocks that a full disk needs)
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        if self.sync != RecordSync::None {
            self.sync_directory()?;
        }
        self.map()
    }

    fn map(&mut self) -> Result<(), String> {
        use std::os::fd::AsRawFd;
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.file)
            .map_err(|e| format!("the file cannot be opened: {e}"))?;
        let size = file
            .metadata()
            .map_err(|e| format!("the file cannot be opened: {e}"))?
            .len();
        if size != FILE_SIZE as u64 {
            return Err(invalid(&format!(
                "the file has {size} bytes, not {FILE_SIZE}"
            )));
        }
        // SAFETY: a new shared mapping of an open file of that size.
        let map = unsafe {
            sys::mmap(
                std::ptr::null_mut(),
                FILE_SIZE,
                sys::PROT_READ | sys::PROT_WRITE,
                sys::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if map as isize == -1 {
            return Err(format!(
                "the file cannot be mapped: {}",
                std::io::Error::last_os_error()
            ));
        }
        self.map = map.cast();
        self.handle = Some(file);
        Ok(())
    }

    fn unmap(&mut self) {
        if !self.map.is_null() {
            // SAFETY: the mapping made by `map`.
            unsafe { sys::munmap(self.map.cast(), FILE_SIZE) };
        }
        self.map = std::ptr::null_mut();
        self.handle = None;
    }

    /// A rename is only durable when the directory is.
    fn sync_directory(&self) -> Result<(), String> {
        let dir = match self.file.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        };
        std::fs::File::open(dir)
            .and_then(|dir| Self::sync_file(self.sync, &dir))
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
    /// C++ `_record_now`: the steady clock the wait is measured on (a
    /// field so that a test can choose it). `Instant` does not follow the
    /// system time: a step of the wall clock does not end the wait.
    pub now: fn() -> std::time::Instant,
    /// C++ `_name_taken`: when this process took the producer name.
    pub name_taken: std::time::Instant,
    /// C++ `_name_from_start`: whether it is the name the node was started
    /// with.
    pub name_from_start: bool,
    /// C++ `_record_wait`: the wait of the name, once drawn: one draw for
    /// each name taken, uniformly between [`MISSING_RECORD_WAIT_MIN`] and
    /// [`MISSING_RECORD_WAIT_MAX`].
    pub wait: Option<std::time::Duration>,
    /// C++ `_abstain_until`: set while this producer has no record and
    /// waits; until then it signs nothing.
    pub abstain_until: Option<std::time::Instant>,
    /// Whether what follows the wait is still to be done
    /// ([`Node::on_record_wait_over`]). (C++: the handler of
    /// `_record_timer`.)
    pub wait_over_pending: bool,
    pub wait_min: std::time::Duration,
    pub wait_max: std::time::Duration,
    /// (a field so that a test can choose the draw)
    pub draw_wait: fn(std::time::Duration, std::time::Duration) -> std::time::Duration,
    /// `--skip-consensus-record-wait` ([`set_skip_wait`]): the operator
    /// asserts that the producer the node was started as has signed nothing
    /// that is still undecided, and its wait is not made. A name the node
    /// is given while it runs waits, or brings its record.
    pub skip_wait: bool,
    /// C++ `_booting_chain`: set by `push_boot` when it hands the chain it
    /// has just made to the record: the one case without a wait. It stays
    /// set until the record of the name that booted the chain has been
    /// applied (or the node is given another name): if the file could not
    /// be matched to the new chain at that moment (`resolve_record_chain`),
    /// the next attempt is still that of the node that made the chain, see
    /// `push_boot`.
    pub booting_chain: bool,
    /// **The wait is visible** (C++ `blocknet.hpp`, the same words). A
    /// producer that waits looks hung: it is up, it syncs, and it signs
    /// nothing for minutes. So the operator is told, three ways:
    /// * When the wait starts: the warning in the log (how long, until
    ///   when, why, and the option that ends it), and the same text once
    ///   on standard error, written directly and not through the logger
    ///   (`notice`). A logger configuration that has no console sink, or
    ///   one that passes errors only, must not hide the one message whose
    ///   absence looks like a hang.
    /// * About once a minute while it waits: a short line in the log with
    ///   the seconds left ([`Node::record_on_deadline`], which the loop's
    ///   timer runs: nothing of this is on the path of a signature).
    /// * When it ends: one line ([`Node::save_consensus_record`]).
    ///
    /// The node's status says so too ([`Node::record_waiting`]; the
    /// "consensus-record-wait" condition of `/native/admin/status`). All
    /// of it stops when the node no longer waits: the wait ended, the node
    /// was given another name, or it is shutting down.
    pub notice: fn(&str),
    /// C++ `_record_reminded`: when the wait was last mentioned.
    pub reminded: std::time::Instant,
    /// C++ `_record_failed`: whether the last attempt to write the record
    /// failed. Nothing is signed then (`save_consensus_record` tries again
    /// each time).
    pub failed: bool,
    /// C++ `_record_error_at`, `_record_errors_held`: a store that keeps
    /// failing is reported once, and then once a minute: every message
    /// that asks for a signature tries again, and a line for each would
    /// bury the log.
    pub error_at: Option<std::time::Instant>,
    pub errors_held: usize,
    /// **What a producer without a record may still be told** (C++
    /// `blocknet.hpp` `_recall_open`; `bft.rs`, "What this producer signed
    /// before, as its peers hold it", has the rule and its limits).
    ///
    /// This producer was found without a record on a chain it did not
    /// boot, its operator did not vouch for it, and it has not signed
    /// since. Only then does the node take anything from its own earlier
    /// messages. A producer that read its record back never does (the
    /// record holds what it signed), nor one that has signed in this life
    /// (its record holds it from then on). The flag is dropped by the save
    /// that lets the producer sign for the first time, once that save has
    /// stored the record ([`Node::save_consensus_record`]).
    ///
    /// The record on disk cannot say "written while the question was
    /// open": a record that is found means "this producer has signed under
    /// it", and the next start takes nothing back and holds nothing. So no
    /// record is stored while the question is open: a name that is no
    /// producer of the chain when its wait ends has waited (in this
    /// process the wait is over) and has no record yet. Its record starts
    /// with the first save it makes as a producer, which is the save that
    /// closes the question. A process that is restarted before that finds
    /// no record and waits again from the start, with the question open
    /// again: the conservative side. (An earlier version stored the record
    /// when the wait ended, producer or not, so that a later start would
    /// not wait again. A node restarted between that and becoming a
    /// producer then found a record, and signed at once as a producer: no
    /// question, no time for the answers. A name that is never a producer
    /// now waits at every start, and signs nothing either way.)
    ///
    /// What "as a producer" does not look at is the key: a name that is a
    /// producer at this node's head under an older key than the one the
    /// node holds (it is syncing through a key change) is a producer here,
    /// its save stores the record and closes the question, and nothing is
    /// taken when the head reaches the current key (before that,
    /// `is_own_key` in `bft.rs` refuses the answers, which claim the
    /// current key). That errs toward taking less. Telling the two apart
    /// needs "does this node hold the key of this claim" from the prover,
    /// which nothing here asks today.
    pub recall_open: bool,
    /// C++ `_recall_asked`, `_recall_answer_time`: the first signature
    /// also waits until the peers have had that long to send back what
    /// they hold, counted from the last time this node asked them for it
    /// because it had become a producer of a BFT set it was not a producer
    /// of before ([`Node::recall_holds`], `set_producers`). That is a
    /// bound, not a condition on the peers: nothing they do or leave
    /// undone makes it longer.
    pub recall_asked: Option<std::time::Instant>,
    pub recall_answer_time: std::time::Duration,
    /// C++ `_recall_sync_time`: if a view change of its own that came back
    /// in that time names a block this node does not have yet, and the
    /// node's head is still below that block's height, the node is still
    /// syncing toward what it had seen prepared: the first signature waits
    /// for the block, at most this much longer. Also a bound: a block that
    /// never comes (the view change was of another chain) costs this time
    /// once, and no more.
    pub recall_sync_time: std::time::Duration,
    /// C++ `_recall_spent`, `recall_hold_limit`: the bound on all of it.
    /// The time can start again (the node becomes a producer of another
    /// set: a change of producers or keys, or a switch to a fork with
    /// other sets), and each start could hold for the whole of the two
    /// times above. All holds since the question was opened, together,
    /// last no longer than `recall_answer_time + recall_sync_time` (the
    /// most a single one can take); after that the producer signs. A hold
    /// that is replaced or dropped is counted from when it was asked until
    /// then, as if it had held all that time: that can count too much (a
    /// hold that had ended already), never too little.
    pub recall_spent: std::time::Duration,
}

impl RecordState {
    /// C++ `recall_hold_limit`.
    pub fn recall_hold_limit(&self) -> std::time::Duration {
        self.recall_answer_time + self.recall_sync_time
    }

    /// C++ `recall_hold_end`: when the current hold is over whatever else
    /// is true.
    pub fn recall_hold_end(&self) -> Option<std::time::Instant> {
        Some(self.recall_asked? + self.recall_hold_limit().saturating_sub(self.recall_spent))
    }

    /// C++ `recall_hold_over`: the hold that was running, if any, is over:
    /// another starts, or the name is no producer of a BFT set any more.
    /// Its time is counted.
    pub(crate) fn recall_hold_over(&mut self) {
        if let Some(asked) = self.recall_asked.take() {
            let held = (self.now)().saturating_duration_since(asked);
            self.recall_spent += held.min(self.recall_hold_limit());
        }
    }

    /// C++ `recall_reset`: the question is closed (or put anew).
    fn recall_reset(&mut self, open: bool) {
        self.recall_open = open;
        self.recall_asked = None;
        self.recall_spent = std::time::Duration::ZERO;
    }
}

/// How much longer the first signature waits for a block that the
/// producer's own view change named (C++ `record_recall_sync_time`).
pub const RECALL_SYNC_TIME: std::time::Duration = std::time::Duration::from_secs(300);

/// How long the first signature of a BFT producer without a record waits
/// for what its peers hold of it (C++ `record_recall_answer_time`).
pub const RECALL_ANSWER_TIME: std::time::Duration = std::time::Duration::from_secs(10);

/// How often a producer that waits says so again.
pub const RECORD_REMINDER_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);

/// C++ `_record_notice`: one line on standard error, not through the logger.
fn notice_on_stderr(text: &str) {
    write_notice(2, text);
}

/// C++ `write_record_notice`. The write is made on the node's thread and
/// must never hold it: standard error can be a pipe that nobody reads. So
/// it is written only as far as it can be without blocking (`poll` with no
/// timeout before each piece, and no piece larger than `PIPE_BUF`, which a
/// pipe that `poll` calls writable takes whole); what does not fit is
/// dropped, and the log has the message in any case. The descriptor is not
/// made non-blocking: that flag belongs to the open file, which other
/// writers and other processes share.
pub fn write_notice(fd: std::ffi::c_int, text: &str) {
    let line = format!("psinode: {text}\n");
    let bytes = line.as_bytes();
    let mut done = 0;
    while done < bytes.len() {
        let mut pfd = notice_sys::PollFd {
            fd,
            events: notice_sys::POLLOUT,
            revents: 0,
        };
        // SAFETY: one valid pollfd; a zero timeout does not block.
        let ready = unsafe { notice_sys::poll(&mut pfd, 1, 0) };
        if ready < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        // (not writable now, or closed: the rest is dropped)
        let bad = notice_sys::POLLERR | notice_sys::POLLHUP | notice_sys::POLLNVAL;
        if ready <= 0 || pfd.revents & (notice_sys::POLLOUT | bad) != notice_sys::POLLOUT {
            break;
        }
        let piece = (bytes.len() - done).min(notice_sys::PIPE_BUF);
        // SAFETY: `piece` bytes of `bytes` from `done` are initialized.
        let n = unsafe { notice_sys::write(fd, bytes[done..].as_ptr().cast(), piece) };
        if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        if n <= 0 {
            break;
        }
        done += n as usize;
    }
}

mod notice_sys {
    use std::ffi::{c_int, c_short, c_void};
    #[repr(C)]
    pub struct PollFd {
        pub fd: c_int,
        pub events: c_short,
        pub revents: c_short,
    }
    pub const POLLOUT: c_short = 0x4;
    pub const POLLERR: c_short = 0x8;
    pub const POLLHUP: c_short = 0x10;
    pub const POLLNVAL: c_short = 0x20;
    /// The least `PIPE_BUF` of the systems the node runs on (macOS: 512;
    /// Linux: 4096).
    pub const PIPE_BUF: usize = 512;
    extern "C" {
        // (`nfds_t` is `unsigned int` on macOS and `unsigned long` on
        // Linux; one descriptor is passed, in a register either way)
        pub fn poll(fds: *mut PollFd, nfds: std::ffi::c_ulong, timeout: c_int) -> c_int;
        pub fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    }
}

/// How often a store that keeps failing is reported.
pub const RECORD_ERROR_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);

/// **A producer name without a record: the wait** (C++ `blocknet.hpp`, at
/// `_record_now`). The rule, one for every case: a node that has a producer
/// name and no record for that name on its chain signs nothing until a time
/// drawn at random between five and ten minutes has passed since this
/// process took the name; then it starts the record.
///
/// * "Took the name": the start of the node for the name it was started
///   with, `set_producer_id` for a name it is given later. A process that
///   has run for hours and is then given the name of a producer whose
///   machine has just died (and its record with it) waits from that moment:
///   that producer's last messages can be seconds old.
/// * The wait does not look at the producer sets. It runs whether or not
///   the name is a producer at this node's head, which can be an old head
///   (a restored backup, a sync from genesis) that says nothing about what
///   the name is now. A node that syncs for ten minutes and is then made a
///   producer has waited by then: it starts its record and signs at once
///   (in a BFT set: once its peers have had [`RECALL_ANSWER_TIME`] to send
///   back what they hold of it). That is so within one process. The record
///   is not stored before the name is a producer
///   ([`RecordState::recall_open`] says why), so a node that is restarted
///   before that waits again.
/// * It does not look at whether the node is caught up either, on purpose:
///   a producer that is still syncing when the wait ends starts its record
///   then, and signs when it reaches the head. That is right because the
///   time has passed either way.
/// * No wait in one case only: this process itself booted the chain
///   (`push_boot` produced the first block on an empty database). Nothing
///   can have been signed on that chain before. A chain that is learned,
///   from a peer's blocks, from a snapshot or from a database that already
///   has it, never gets that: an empty directory is what a lost disk or a
///   newly provisioned machine under an old producer name looks like.
/// * The time is measured on a steady clock ([`RecordState::now`]): a step
///   of the system time must not end the wait. A steady clock may stand
///   still while the machine is suspended; that only makes the wait longer,
///   which is the safe side.
/// * The operator can end the wait ([`RecordState::skip_wait`]), for the
///   name the node was started with only.
///
/// What the wait is for: whatever this producer signed before the record
/// was lost has, after that time, been counted in a decision or been
/// abandoned by a later term or view; and the operator has the time to
/// look. Its limit: more than a third of the producers of a BFT set, or a
/// majority of a CFT set, restarted together without records. While they
/// all wait, the view (the term) does not advance, so what they signed
/// before is as undecided at the end of the wait as it was at the start.
/// The wait does not make that safe.
///
/// (An earlier rule gave a name that was not a producer at the local head
/// its record at once, and a node without a chain too. Both judged from
/// what the node had locally, which is what is missing or stale exactly
/// when the record was lost.)
pub const MISSING_RECORD_WAIT_MIN: std::time::Duration = std::time::Duration::from_secs(300);
pub const MISSING_RECORD_WAIT_MAX: std::time::Duration = std::time::Duration::from_secs(600);

/// The option that ends the wait. Command line only, so that it holds for
/// the start it was given on and cannot be left in a config file to skip
/// the wait after a record that is lost later.
pub const SKIP_WAIT_OPTION: &str = "--skip-consensus-record-wait";

static SKIP_WAIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What `main` does with `--skip-consensus-record-wait`, before the node
/// is made. (A process-wide switch: it is the operator's word about this
/// start of this process.)
pub fn set_skip_wait(skip: bool) {
    SKIP_WAIT.store(skip, std::sync::atomic::Ordering::Relaxed);
}

/// The bounds of the wait as the node is configured
/// (`consensus-record-wait-min`, `consensus-record-wait-max`: config file
/// or command line, read when the node starts). The defaults are
/// [`MISSING_RECORD_WAIT_MIN`] and [`MISSING_RECORD_WAIT_MAX`].
static WAIT_MIN_SECONDS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(MISSING_RECORD_WAIT_MIN.as_secs());
static WAIT_MAX_SECONDS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(MISSING_RECORD_WAIT_MAX.as_secs());

pub const WAIT_MIN_OPTION: &str = "consensus-record-wait-min";
pub const WAIT_MAX_OPTION: &str = "consensus-record-wait-max";

/// What `main` does with `consensus-record-wait-min` and
/// `consensus-record-wait-max`, before the node is made. (That the maximum
/// is not below the minimum is checked where the options are read.)
pub fn set_wait_bounds(min_seconds: u64, max_seconds: u64) {
    WAIT_MIN_SECONDS.store(min_seconds, std::sync::atomic::Ordering::Relaxed);
    WAIT_MAX_SECONDS.store(max_seconds, std::sync::atomic::Ordering::Relaxed);
}

/// What the node says at its start when the configured maximum is below
/// the default minimum (C++ `psinodec`, the same words): a wait that short,
/// or none (0), lets a producer that lost its record sign before what it
/// signed earlier is decided, at every start, which is what the override
/// is kept out of the config file to prevent.
pub fn short_wait_warning(max_seconds: u64) -> Option<String> {
    let (min, max) = (
        MISSING_RECORD_WAIT_MIN.as_secs(),
        MISSING_RECORD_WAIT_MAX.as_secs(),
    );
    (max_seconds < min).then(|| {
        format!(
            "{WAIT_MAX_OPTION} is {max_seconds} s, below the default minimum of {min} s: a producer of this node that has lost its consensus record may then sign before what it signed earlier is decided. The default wait ({min} to {max} s) is there to prevent that"
        )
    })
}

fn draw_wait(min: std::time::Duration, max: std::time::Duration) -> std::time::Duration {
    let lo = min.as_millis() as u64;
    let hi = (max.as_millis() as u64).max(lo);
    std::time::Duration::from_millis(crate::clock::random_range(lo, hi))
}

/// `2026-12-02T19:40:32Z` of seconds since 1970.
fn utc_text(seconds: u64) -> String {
    let (days, rest) = (seconds / 86400, seconds % 86400);
    // (days to a date: the proleptic Gregorian calendar, eras of 400 years)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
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
            now: crate::clock::now,
            name_taken: crate::clock::now(),
            name_from_start: true,
            wait: None,
            abstain_until: None,
            wait_over_pending: false,
            wait_min: std::time::Duration::from_secs(
                WAIT_MIN_SECONDS.load(std::sync::atomic::Ordering::Relaxed),
            ),
            wait_max: std::time::Duration::from_secs(
                WAIT_MAX_SECONDS.load(std::sync::atomic::Ordering::Relaxed),
            ),
            draw_wait,
            skip_wait: SKIP_WAIT.load(std::sync::atomic::Ordering::Relaxed),
            booting_chain: false,
            notice: notice_on_stderr,
            reminded: crate::clock::now(),
            failed: false,
            error_at: None,
            errors_held: 0,
            recall_open: false,
            recall_asked: None,
            recall_answer_time: RECALL_ANSWER_TIME,
            recall_sync_time: RECALL_SYNC_TIME,
            recall_spent: std::time::Duration::ZERO,
        }
    }
}

impl RecordState {
    /// C++ `record_error_due` and `record_errors_held`: whether a failure
    /// of the record is to be reported now (the first one, and then one a
    /// minute, on the clock of the wait), and if so what the report says
    /// about the failures since the last one.
    fn error_due(&mut self) -> Option<String> {
        let now = (self.now)();
        if self
            .error_at
            .is_some_and(|at| now.duration_since(at) < RECORD_ERROR_INTERVAL)
        {
            self.errors_held += 1;
            return None;
        }
        self.error_at = Some(now);
        let held = std::mem::take(&mut self.errors_held);
        Some(if held == 0 {
            String::new()
        } else {
            format!(" (failed {held} more time(s) since this was last reported)")
        })
    }

    /// C++ `record_works`.
    fn works(&mut self) {
        if self.failed {
            let held = if self.errors_held == 0 {
                String::new()
            } else {
                format!(" ({} failure(s) were not reported)", self.errors_held)
            };
            log::info!(target: "consensus", "The consensus record can be written again{held}");
        }
        self.failed = false;
        self.errors_held = 0;
        self.error_at = None;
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
/// Compiled into debug builds, and into a release build only with the
/// feature `crash-points`, which the CI's test build of the node has; a
/// release build without it has no trace of this.
#[cfg(any(debug_assertions, feature = "crash-points"))]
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

#[cfg(not(any(debug_assertions, feature = "crash-points")))]
#[inline(always)]
pub(crate) fn crash_point(_what: &str) {}

impl Node {
    /// C++ `set_producer_id`, the part of the record: the wait of a name
    /// without a record counts from here. Before `load_producers` this is
    /// the name the node is started with.
    pub(crate) fn take_producer_name(&mut self) {
        let record = &mut self.cft.record;
        record.name_taken = (record.now)();
        record.name_from_start = self.active_producers[0].is_none();
        record.wait = None;
        // (another name did not boot the chain)
        record.booting_chain = false;
    }

    /// C++ `record_waiting`: whether this producer waits to start its
    /// record (the "consensus-record-wait" condition of the node's status).
    pub fn record_waiting(&self) -> bool {
        self.cft.record.abstain_until.is_some()
            && self.state != crate::blocknet::ProducerState::Shutdown
    }

    /// C++ `may_sign_now`: whether this producer may sign now, without
    /// trying to write anything: not while it waits to start its record,
    /// and not after a write of the record that failed (until one works
    /// again). For what is signed outside the consensus messages and
    /// changes nothing in the record (the state checksum of a snapshot);
    /// everything else asks [`Node::save_consensus_record`], which also
    /// writes.
    pub fn may_sign_now(&self) -> bool {
        let record = &self.cft.record;
        if record.store.is_none() || self.self_ == AccountNumber::default() {
            return true;
        }
        // (`recall_open`: a producer that has not been let through
        // `save_consensus_record` yet)
        record.applied
            && record.abstain_until.is_none()
            && !record.failed
            && !(record.recall_open && self.is_producer(self.self_))
    }

    /// C++ `bft::recall_holds`: whether the first signature of this
    /// producer still waits for its peers' answers (`bft.rs`, "What this
    /// producer signed before", WHEN). Only for a producer of a BFT set.
    /// (If it was never asked, it is asked now: nothing leaves a producer
    /// waiting for an answer to a question it did not put.)
    pub fn recall_holds(&mut self, now: std::time::Instant) -> bool {
        if !self.recall_member() {
            return false;
        }
        if self.cft.record.recall_asked.is_none() {
            self.cft.record.recall_asked = Some(now);
            self.multicast(&psinode_net::Message::RequestView(
                psinode_net::RequestViewMessage {},
            ));
        }
        self.recall_hold_until(now).is_some()
    }

    /// Until when the answers hold the first signature, as far as that is
    /// known now; `None` if they do not. (While the node waits for a block
    /// that its own view change named, it looks again a few times a
    /// second.)
    fn recall_hold_until(&self, now: std::time::Instant) -> Option<std::time::Instant> {
        let record = &self.cft.record;
        // (the bound on all of it together: `RecordState::recall_spent`)
        let bound = record.recall_hold_end()?;
        if now >= bound {
            return None;
        }
        let answered = record.recall_asked? + record.recall_answer_time;
        if now < answered {
            return Some(answered.min(bound));
        }
        // (still syncing toward a block its own view change named)
        let end = (answered + record.recall_sync_time).min(bound);
        if now < end {
            let head = self.chain.get_head().blockNum;
            if self
                .bft
                .recall_pending
                .keys()
                .any(|id| psibase::get_block_num(id) > head)
            {
                return Some(end.min(now + std::time::Duration::from_millis(250)));
            }
        }
        None
    }

    /// Whether this node's name is a producer of a set that keeps views
    /// (a BFT set).
    fn recall_member(&self) -> bool {
        (0..2).any(|group| {
            !self.bft.producer_views[group].is_empty()
                && self.active_producers[group]
                    .as_ref()
                    .is_some_and(|p| p.is_producer(self.self_))
        })
    }

    /// C++ `recall_asked`: the peers have just been asked for what they
    /// hold, by a node that has become a producer of a set
    /// (`set_producers`): the time for their answers counts from here.
    pub(crate) fn recall_was_asked(&mut self) {
        let record = &mut self.cft.record;
        if record.recall_open {
            record.recall_hold_over();
            record.recall_asked = Some((record.now)());
            record.wait_over_pending = true;
        }
    }

    /// C++ `record_held`: whether this producer's first signature is still
    /// held back: by the wait, or by the answers of its peers.
    pub fn record_held(&mut self) -> bool {
        let now = (self.cft.record.now)();
        if self
            .cft
            .record
            .abstain_until
            .is_some_and(|until| now < until)
        {
            return true;
        }
        self.cft.record.recall_open && self.recall_holds(now)
    }

    /// C++ `state_checksum_signer`: the producer that state checksums are
    /// signed as: none while this one may not sign.
    ///
    /// The signature of a state checksum is not a consensus promise and
    /// the record holds nothing about it: it says "the state of this
    /// irreversible block has this hash", which is computed, not chosen. A
    /// producer that forgot everything signs the same hash again. Two
    /// different hashes for one block from one honest producer take a
    /// database that computed a wrong state in one of its lives (a disk
    /// that was failing before it was lost is such a case) or a chain that
    /// already has two irreversible blocks at one height. A snapshot is
    /// accepted on the signatures of f+1 producers
    /// (`verify_snapshot_signatures`), so one such signature beside f
    /// Byzantine ones verifies a false state for a node that loads it.
    /// That is conceivable, so the rule is kept whole: a producer that may
    /// not sign now (it waits to start its record, or cannot write it)
    /// does not sign this either. The checksum is still computed and kept,
    /// and the others' signatures are still collected; only this node's is
    /// missing for the snapshots that fall into the wait.
    ///
    /// (The chain signs inside `commit`, `ForkDb::on_commit`, as whoever
    /// [`ForkDb::set_me`] names; the node tells it whenever the answer can
    /// have changed, [`Node::sync_state_signer`].)
    pub fn state_checksum_signer(&self) -> AccountNumber {
        if self.may_sign_now() {
            self.self_
        } else {
            AccountNumber::default()
        }
    }

    pub(crate) fn sync_state_signer(&mut self) {
        let signer = self.state_checksum_signer();
        self.chain.set_me(signer);
    }

    /// C++ `load_consensus_record` and `match_consensus_record`, called
    /// where the C++ calls them: when the node has learnt its chain
    /// (`load_producers`, after the term was set from the head block and
    /// before `set_producers`, which can already send a view change), when
    /// its producer name changes, and whenever the producers are set (the
    /// chain may have got its first block just now). Here all of them are
    /// the start of `set_producers`.
    ///
    /// Without a chain (an empty database) the file cannot be matched to
    /// one yet, nothing is signed, and nothing is written.
    pub(crate) fn load_consensus_record(&mut self) -> ForkResult<()> {
        let result = self.load_consensus_record_of_self();
        self.sync_state_signer();
        result
    }

    fn load_consensus_record_of_self(&mut self) -> ForkResult<()> {
        if self.self_ == AccountNumber::default() {
            return Ok(());
        }
        if self.cft.record.loaded_for == self.self_ {
            self.match_consensus_record();
            return Ok(());
        }
        if self.cft.record.store.is_none() {
            let file = self.chain.database_directory().join(FILE_NAME);
            // A producer that does not know what it signed must not sign;
            // nor one whose record another process has.
            let mut store = ConsensusRecordStore::open(&file).map_err(other)?;
            // It is forced to the disk where the database is, and only there
            store.set_sync(match self.chain.database_sync() {
                psinode_storage::Durability::None => RecordSync::None,
                psinode_storage::Durability::Flush => RecordSync::Flush,
                psinode_storage::Durability::Full => RecordSync::Full,
            });
            self.cft.record.store = Some(store);
        }
        self.cft.record.loaded_for = self.self_;
        self.cft.record.saved = None;
        self.cft.record.abstain_until = None;
        self.cft.record.recall_reset(false);
        self.cft.record.wait_over_pending = false;
        self.cft.record.applied = false;
        let file_chain = *self.cft.record.store.as_ref().expect("opened").chain_id();
        if !self.match_consensus_record() && file_chain != Checksum256::default() {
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
    /// * No file, or a file that names no chain: the store is this chain's
    ///   from now on. Records in a file that names no chain are not taken
    ///   over ([`ConsensusRecordStore::for_chain`]).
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
            let dropped = store.for_chain(id);
            if dropped != 0 {
                log::warn!(
                    target: "consensus",
                    "The consensus record file names no chain: its {dropped} record(s) were written before this node had a chain and say nothing about this one. They are not used"
                );
            }
            Ok(())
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
                self.cft.record.failed = true;
                if let Some(held) = self.cft.record.error_due() {
                    log::error!(target: "consensus", "Cannot match the consensus record to the chain, nothing is signed: {e}{held}");
                }
                false
            }
        }
    }

    /// C++ `match_consensus_record`: the record once the node has its
    /// chain, if it had none when the record was looked for. Returns false
    /// if the record cannot be used yet: while the node has no chain.
    /// (Whether a file of some chain is of the chain this node is about to
    /// get is not known then; and a node without a chain has nothing to
    /// sign.)
    pub(crate) fn match_consensus_record(&mut self) -> bool {
        if self.cft.record.applied
            || self.cft.record.store.is_none()
            || self.self_ == AccountNumber::default()
        {
            return true;
        }
        let Ok(chain) = self.chain.chain_id() else {
            return false;
        };
        if chain == Checksum256::default() {
            return false;
        }
        if !self.resolve_record_chain(&chain) {
            return false;
        }
        self.apply_consensus_record();
        true
    }

    /// C++ `apply_consensus_record`: the record of this producer on this
    /// chain, now that the file is known to be this chain's: read back if
    /// there is one; otherwise the rule at [`MISSING_RECORD_WAIT_MIN`].
    fn apply_consensus_record(&mut self) {
        self.cft.record.applied = true;
        let at_start = self.cft.record.skip_wait && self.cft.record.name_from_start;
        // (the word of push_boot is used once, here)
        let booted = std::mem::take(&mut self.cft.record.booting_chain);
        let found = self
            .cft
            .record
            .store
            .as_ref()
            .and_then(|store| store.find(self.self_))
            .cloned();
        match found {
            Some(record) => {
                self.restore_record_of_self(record);
                if at_start {
                    log::warn!(
                        target: "consensus",
                        "{SKIP_WAIT_OPTION} was given, but {} has a consensus record: there is no wait to skip, and the record holds",
                        self.self_
                    );
                }
            }
            None if booted => {
                log::info!(
                    target: "consensus",
                    "New consensus record for {}: this node has booted the chain, nothing was signed on it before",
                    self.self_
                );
                self.save_consensus_record();
            }
            None if at_start => {
                log::warn!(
                    target: "consensus",
                    "No consensus record for {} on this chain. {SKIP_WAIT_OPTION} was given: it signs without waiting, on its operator's word that it has signed nothing that is still undecided",
                    self.self_
                );
                self.save_consensus_record();
            }
            None => {
                if self.cft.record.skip_wait {
                    log::warn!(
                        target: "consensus",
                        "{SKIP_WAIT_OPTION} is about the producer this node was started as. It does not end the wait of {}, a name it was given later",
                        self.self_
                    );
                }
                let record = &mut self.cft.record;
                let wait = *record
                    .wait
                    .get_or_insert_with(|| (record.draw_wait)(record.wait_min, record.wait_max));
                let until = record.name_taken + wait;
                let now = (record.now)();
                // (what it signed before is not known: see `recall_open`)
                record.recall_reset(true);
                if now >= until {
                    log::info!(
                        target: "consensus",
                        "No consensus record for {} on this chain. This node has had the name for {} s, longer than the wait of a producer without a record ({} s): the wait is over, and its record starts as soon as it is a producer of the chain",
                        self.self_,
                        now.duration_since(record.name_taken).as_secs(),
                        wait.as_secs()
                    );
                    // (a producer of a BFT set is still held until its
                    // peers have had the time to answer: `recall_holds`)
                    if !self.save_consensus_record() {
                        self.cft.record.wait_over_pending = true;
                    }
                } else {
                    record.abstain_until = Some(until);
                    record.wait_over_pending = true;
                    let left = until - now;
                    let end = crate::clock::system_now() + left;
                    let end = end
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_secs());
                    let text = format!(
                        "No consensus record for {} on this chain: what it signed before, if anything, is not known. It signs nothing for another {} s, until about {} ({} s after it took the name), and then starts a record. If this producer has signed nothing that is still undecided and the node was started with this name, restart it with {SKIP_WAIT_OPTION} to end the wait. (The wait is drawn between {} and {} s: {WAIT_MIN_OPTION}, {WAIT_MAX_OPTION})",
                        self.self_,
                        left.as_secs(),
                        utc_text(end),
                        wait.as_secs(),
                        record.wait_min.as_secs(),
                        record.wait_max.as_secs()
                    );
                    log::warn!(target: "consensus", "{text}");
                    // (see `RecordState::notice`)
                    (record.notice)(&text);
                    record.reminded = now;
                }
            }
        }
    }

    /// When the node wants [`Node::record_on_deadline`] called (C++
    /// `wait_for_record`): when the wait is over, or at once if something
    /// that wanted to sign has already found it over.
    pub(crate) fn record_next_deadline(&self) -> Option<std::time::Instant> {
        let record = &self.cft.record;
        if !record.wait_over_pending || self.state == crate::blocknet::ProducerState::Shutdown {
            return None;
        }
        let now = (record.now)();
        // (the wait is over and only the peers' answers are awaited: when
        // their time is over; if they were not asked yet, at once, which
        // asks them)
        let answers = if record.recall_open && self.recall_member() {
            Some(if record.recall_asked.is_some() {
                self.recall_hold_until(now).unwrap_or(now)
            } else {
                now
            })
        } else {
            None
        };
        Some(match record.abstain_until.filter(|until| now < *until) {
            // (in the time of `Instant::now`, which the loop sleeps by; the
            // clock of the record is that one unless a test chose another)
            // The end of the wait, or the next reminder if that is sooner
            Some(until) => {
                let next = until.min(record.reminded + RECORD_REMINDER_INTERVAL);
                crate::clock::now() + next.saturating_duration_since(now)
            }
            None => match answers {
                Some(at) => crate::clock::now() + at.saturating_duration_since(now),
                None => crate::clock::now(),
            },
        })
    }

    pub(crate) fn record_on_deadline(&mut self) -> ForkResult<()> {
        let record = &mut self.cft.record;
        if !record.wait_over_pending {
            return Ok(());
        }
        if self.state == crate::blocknet::ProducerState::Shutdown {
            return Ok(());
        }
        let now = (record.now)();
        if let Some(until) = record.abstain_until.filter(|until| now < *until) {
            // About once a minute: it still waits, and for how long
            if now.saturating_duration_since(record.reminded) >= RECORD_REMINDER_INTERVAL {
                record.reminded = now;
                log::warn!(
                    target: "consensus",
                    "Still waiting to start the consensus record of {}: it signs nothing for another {} s. Restarting the node with {SKIP_WAIT_OPTION} ends the wait (only if this producer has signed nothing that is still undecided)",
                    self.self_,
                    (until - now).as_secs()
                );
            }
            return Ok(());
        }
        // (the answers of its peers: `recall_holds`)
        if self.record_held() {
            return Ok(());
        }
        self.cft.record.wait_over_pending = false;
        self.on_record_wait_over()
    }

    /// C++ `on_record_wait_over` (blocknet and bft): the wait is over. A
    /// producer's record is started now (that of a name that is no
    /// producer starts when it is one: [`RecordState::recall_open`]), and
    /// it takes part as one that had been away: a BFT producer announces
    /// the view it is in (if the view is ready and it is the leader,
    /// receiving its own view change is what makes it lead); a CFT
    /// producer waits for its election timer like any follower. (A
    /// producer of a BFT set whose peers have not had their time to answer
    /// yet is not through: the save refuses, and the deadline comes back
    /// here. `recall_open`)
    pub fn on_record_wait_over(&mut self) -> ForkResult<()> {
        self.save_consensus_record();
        let bft = self.active_producers[0]
            .as_ref()
            .is_some_and(|p| p.algorithm == psinode_native::fork_db::ConsensusAlgorithm::Bft);
        if bft
            && self.is_producer(self.self_)
            && (self.state == crate::blocknet::ProducerState::Follower
                || self.state == crate::blocknet::ProducerState::Leader)
        {
            self.sync_current_term()?;
        }
        Ok(())
    }

    /// C++ `stand_down`: a leader that may not sign
    /// ([`Node::save_consensus_record`]) stops leading: the block it has
    /// open is abandoned, and it follows. Its term or view goes on without
    /// it by the ordinary timeouts.
    pub(crate) fn stand_down(&mut self) -> ForkResult<()> {
        if self.state == crate::blocknet::ProducerState::Leader {
            self.stop_leader(
                "Stopping block production: this producer may not sign now (it waits to start its consensus record, or the record cannot be written)",
            );
            self.drop_deferred_transactions();
            self.state = crate::blocknet::ProducerState::Follower;
            self.switch_fork()?;
        }
        Ok(())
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
    ///
    /// It is also the answer to "may this producer sign now": false while
    /// it waits because it has no record, and when the record could not be
    /// written. Leading is signing: a node for which this is false does
    /// not become leader, does not count votes for itself, and does not
    /// produce a block.
    pub(crate) fn save_consensus_record(&mut self) -> bool {
        let result = self.save_consensus_record_of_self();
        self.sync_state_signer();
        result
    }

    fn save_consensus_record_of_self(&mut self) -> bool {
        if self.self_ == AccountNumber::default() || self.cft.record.store.is_none() {
            return true;
        }
        if !self.match_consensus_record() {
            return false;
        }
        // (the wait, and for a producer of a BFT set the time its peers
        // have to send back what it signed: `recall_open`)
        if self.record_held() {
            return false;
        }
        let member = self.is_producer(self.self_);
        if self.cft.record.abstain_until.take().is_some() {
            if member || !self.cft.record.recall_open {
                log::warn!(
                    target: "consensus",
                    "The wait is over: starting a consensus record for {0}, which signs as {0} from now on",
                    self.self_
                );
            } else {
                log::warn!(
                    target: "consensus",
                    "The wait of {} is over. It is no producer of the chain as this node has it: its consensus record starts when it is one. (If the node is restarted before that, it waits again.)",
                    self.self_
                );
            }
        }
        // A name that is no producer signs nothing, and while what it
        // signed before is an open question nothing is stored for it: a
        // record that is found says that the question is closed
        // (`RecordState::recall_open`).
        if self.cft.record.recall_open && !member {
            return true;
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
                // (After a failure this is reached when the file could
                // not be matched to the chain and now could, and the
                // record read back is the state: nothing to write.)
                self.cft.record.works();
                self.cft.record.recall_reset(false);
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
                self.cft.record.works();
                // From here this producer signs, and its record has what
                // it signs: it takes nothing from its earlier messages any
                // more. (Only now that the record is stored: after a write
                // that failed nothing is signed, and the question is as
                // open as it was.)
                self.cft.record.recall_reset(false);
                true
            }
            Err(e) => {
                self.cft.record.failed = true;
                if let Some(held) = self.cft.record.error_due() {
                    log::error!(target: "consensus", "Cannot record consensus state, nothing is signed: {e}{held}");
                }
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

    fn hex(bytes: &[u8]) -> String {
        psio::hex::to_hex(bytes).to_uppercase()
    }

    #[test]
    fn the_time_a_wait_ends_is_written_as_utc() {
        assert_eq!(utc_text(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_text(951_782_399), "2000-02-28T23:59:59Z");
        assert_eq!(utc_text(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc_text(1_796_240_432), "2026-12-02T19:40:32Z");
    }

    /// `consensus-record-wait-min`, `consensus-record-wait-max`: what
    /// `main` sets is what a node waits by; and what the node says when
    /// the maximum is below the default minimum.
    #[test]
    fn the_bounds_of_the_wait_are_the_configured_ones() {
        let state = RecordState::default();
        assert_eq!(
            (state.wait_min.as_secs(), state.wait_max.as_secs()),
            (300, 600)
        );
        set_wait_bounds(7, 9);
        let state = RecordState::default();
        assert_eq!((state.wait_min.as_secs(), state.wait_max.as_secs()), (7, 9));
        for _ in 0..50 {
            let wait = (state.draw_wait)(state.wait_min, state.wait_max);
            assert!(wait >= state.wait_min && wait <= state.wait_max, "{wait:?}");
        }
        set_wait_bounds(0, 0);
        let state = RecordState::default();
        assert_eq!(
            (state.draw_wait)(state.wait_min, state.wait_max),
            std::time::Duration::ZERO
        );
        set_wait_bounds(
            MISSING_RECORD_WAIT_MIN.as_secs(),
            MISSING_RECORD_WAIT_MAX.as_secs(),
        );

        assert_eq!(short_wait_warning(600), None);
        assert_eq!(short_wait_warning(300), None);
        assert_eq!(
            short_wait_warning(299).as_deref(),
            Some("consensus-record-wait-max is 299 s, below the default minimum of 300 s: a producer of this node that has lost its consensus record may then sign before what it signed earlier is decided. The default wait (300 to 600 s) is there to prevent that")
        );
        assert!(short_wait_warning(0).is_some());
    }

    #[test]
    fn the_wait_is_drawn_between_its_bounds() {
        let draws: Vec<_> = (0..50)
            .map(|_| draw_wait(MISSING_RECORD_WAIT_MIN, MISSING_RECORD_WAIT_MAX))
            .collect();
        assert!(draws
            .iter()
            .all(|d| (MISSING_RECORD_WAIT_MIN..=MISSING_RECORD_WAIT_MAX).contains(d)));
        assert!(draws.iter().any(|d| *d != draws[0]));
        assert_eq!(MISSING_RECORD_WAIT_MIN.as_secs(), 300);
        assert_eq!(MISSING_RECORD_WAIT_MAX.as_secs(), 600);
    }

    /// The bytes of the file: the same records and the same bytes as the
    /// C++ test "consensus record format" (`libraries/net/test/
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
            best_confirm: (9, 0x11121314, [0xab; 32].into()),
            best_prepared: (8, 0x21222324, [0xcd; 32].into()),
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
        let chain = Checksum256([0xee; 32]);
        let mut payload = encode(&chain, &records);
        assert_eq!(decode(&payload).unwrap(), (chain, records.clone()));
        let expected = concat!(
            "EEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEE", // chain id
            "02000000",                                                         // two records
            "00000000008F1709", // alice: term 7, voted for bob, nothing else
            "07000000",
            "0000000000C05D5C",
            "00000000000000000000000000000000000000000000000000000000000000000000000000000000", // bestConfirm
            "00000000000000000000000000000000000000000000000000000000000000000000000000000000", // bestPrepared
            "00000000",         // no prepares
            "00",               // no nextPrepares
            "0000000000C05D5C", // bob: term 0x01020304, no vote
            "04030201",
            "0000000000000000",
            "0900000014131211ABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABAB", // bestConfirm
            "0800000024232221CDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCD", // bestPrepared
            "02000000", // two prepares
            "00000000008F170903000000010203",
            "0000000000C05D5C00000000",
            "01", // nextPrepares
            "01000000",
            "0000000000ECF84A01000000FF",
        );
        assert_eq!(hex(&payload), expected);

        // A slot: the checksum, the sequence number, the size, the payload
        let mut slot = vec![0u8; SLOT_SIZE];
        unsafe { write_slot(slot.as_mut_ptr(), 0x0102030405, &payload, usize::MAX) };
        assert_eq!(
            hex(&slot[..44]),
            concat!(
                "64B637F476B71CCC4DF0AF8CA68471C6DB9C17FC27379A346908469030B0C8C2", // sha256 of the rest
                "0504030201000000", // sequence number
                "22010000",         // size of the payload
            )
        );
        assert_eq!(&slot[44..44 + payload.len()], &payload[..]);
        assert!(slot[44 + payload.len()..].iter().all(|b| *b == 0));

        // The header, and a whole file
        let head = header();
        assert_eq!(head.len(), 65536);
        assert_eq!(
            hex(&head[..24]),
            concat!(
                "70736962636F6E73", // "psibcons"
                "03000000",         // version
                "00000100",         // size of the header
                "00000100",         // size of a slot
                "02000000",         // number of slots
            )
        );
        assert!(head[24..].iter().all(|b| *b == 0));
        let mut image = head;
        image.resize(FILE_SIZE, 0);
        assert_eq!(read(&image).unwrap(), Image::default());
        image[65536 + 65536..].copy_from_slice(&slot);
        assert_eq!(
            read(&image).unwrap(),
            Image {
                chain,
                records,
                slot: Some(1),
                sequence: 0x0102030405
            }
        );

        // A payload that is not exactly a payload is refused
        for n in 0..payload.len() {
            assert!(decode(&payload[..n]).is_err(), "{n} bytes");
        }
        payload.push(0);
        assert!(decode(&payload).is_err());
    }

    /// An update is whole or absent: a process that is killed after any
    /// number of bytes of it leaves the state from before the update, and
    /// the complete update leaves the new one.
    #[test]
    fn an_update_stopped_at_any_byte_leaves_the_previous_record() {
        let chain = Checksum256([0x42; 32]);
        let make = |term: u32, prepares: usize| {
            vec![ConsensusRecord {
                producer: account("alice"),
                term,
                voted_for: account("bob"),
                best_confirm: (term, 100 + term, [term as u8; 32].into()),
                best_prepared: (term, 100 + term, [term as u8; 32].into()),
                prepares: (0..prepares)
                    .map(|i| ProducerConfirm {
                        producer: AccountNumber::new(i as u64 + 1),
                        signature: vec![term as u8; 64],
                    })
                    .collect(),
                next_prepares: None,
            }]
        };
        let mut image = header();
        image.resize(FILE_SIZE, 0);
        let write = |image: &mut Vec<u8>,
                     slot: usize,
                     sequence: u64,
                     payload: &[u8],
                     limit: usize| unsafe {
            write_slot(
                image.as_mut_ptr().add(HEADER_SIZE + slot * SLOT_SIZE),
                sequence,
                payload,
                limit,
            )
        };
        // The state before: two updates, so that both slots hold something
        // (the slot that the next update writes holds an older record, of
        // another size)
        let before = make(2, 3);
        write(&mut image, 0, 1, &encode(&chain, &make(1, 5)), usize::MAX);
        write(&mut image, 1, 2, &encode(&chain, &before), usize::MAX);
        assert_eq!(read(&image).unwrap().records, before);

        for prepares in [0, 3, 4, 9] {
            let after = make(3, prepares);
            let payload = encode(&chain, &after);
            let total = update_size(payload.len());
            for stop in 0..=total {
                let mut copy = image.clone();
                write(&mut copy, 0, 3, &payload, stop);
                let state = read(&copy).unwrap();
                if stop < total {
                    assert!(
                        state.records == before && state.sequence == 2 && state.slot == Some(1),
                        "stopped after {stop} of {total} bytes: not the state before"
                    );
                } else {
                    assert_eq!(
                        (state.records, state.sequence, state.slot),
                        (after.clone(), 3, Some(0))
                    );
                }
            }
        }
        // The same on a file that was written once (the other slot is empty)
        image[HEADER_SIZE..HEADER_SIZE + SLOT_SIZE].fill(0);
        let payload = encode(&chain, &make(3, 3));
        let total = update_size(payload.len());
        for stop in 0..total {
            let mut copy = image.clone();
            write(&mut copy, 0, 3, &payload, stop);
            let state = read(&copy).unwrap();
            assert!(
                state.records == before && state.sequence == 2,
                "stopped after {stop} bytes"
            );
        }
        // and the very first update of a file: nothing, or the record
        image[HEADER_SIZE + SLOT_SIZE..].fill(0);
        for stop in 0..total {
            let mut copy = image.clone();
            write(&mut copy, 0, 1, &payload, stop);
            assert_eq!(
                read(&copy).unwrap(),
                Image::default(),
                "stopped after {stop} bytes"
            );
        }
    }

    /// What an update costs without a sync (the default). Not run with the
    /// others: `cargo test -p psinode --lib cost_of_an_update -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn cost_of_an_update() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = ConsensusRecordStore::open(&dir.path().join(FILE_NAME)).unwrap();
        for prepares in [3usize, 15, 67] {
            let mut record = ConsensusRecord {
                producer: account("alice"),
                term: 1,
                prepares: vec![
                    ProducerConfirm {
                        producer: account("bob"),
                        signature: vec![b'x'; 64]
                    };
                    prepares
                ],
                ..Default::default()
            };
            store.store(&record).unwrap();
            let count = 100_000u32;
            let start = std::time::Instant::now();
            for i in 0..count {
                record.best_confirm.1 = i;
                store.store(&record).unwrap();
            }
            println!(
                "{prepares} prepares ({} bytes): {:.2} microseconds for each update",
                encode(&[0; 32].into(), std::slice::from_ref(&record)).len(),
                start.elapsed().as_secs_f64() * 1e6 / f64::from(count)
            );
        }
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
            // The file has all its blocks when it is made, before anything
            // is written into a slot: none of it is a hole that a full disk
            // could fail to fill later, under a mapped page. (Where a file
            // that is only sized keeps its holes, as on Linux, this is what
            // tells the two apart. APFS reports all the blocks for such a
            // file once it has been closed, so there this passes either
            // way.)
            store.reserve().unwrap();
            {
                use std::os::unix::fs::MetadataExt;
                let meta = std::fs::metadata(&file).unwrap();
                assert_eq!(meta.len(), FILE_SIZE as u64);
                assert!(
                    meta.blocks() * 512 >= FILE_SIZE as u64,
                    "{} blocks",
                    meta.blocks()
                );
            }
            assert_eq!(store.writes(), 0);
            assert!(ConsensusRecordStore::peek(&file)
                .unwrap()
                .records()
                .is_empty());
            store.store(&alice).unwrap();
            store.store(&bob).unwrap();
            alice.term = 5;
            store.store(&alice).unwrap();
            assert_eq!(store.writes(), 3);
            assert!(!dir.path().join("consensus-record.tmp").exists());
            // The file has its size from the first update on
            assert_eq!(std::fs::metadata(&file).unwrap().len(), FILE_SIZE as u64);
            // Another view of the same file sees every update at once: what
            // the page cache holds is what a process that starts next reads
            alice.term = 6;
            store.store(&alice).unwrap();
            assert_eq!(
                ConsensusRecordStore::peek(&file)
                    .unwrap()
                    .find(alice.producer)
                    .unwrap()
                    .term,
                6
            );
            // One process has the file. A second store on it does not
            // open, and says why (the node then does not start as a
            // producer)
            let refused = ConsensusRecordStore::open(&file).unwrap_err();
            assert_eq!(refused, in_use(&file));
            assert!(
                refused.contains("is in use by another process"),
                "{refused}"
            );
        }
        // (the lock goes with the store, as with the process)
        assert!(ConsensusRecordStore::open(&file).is_ok());
        // A file that cannot be made is an error of the update, and no file
        // is left half made: here the directory takes no file
        {
            use std::os::unix::fs::PermissionsExt;
            let sub = dir.path().join("readonly");
            std::fs::create_dir(&sub).unwrap();
            let mut store = ConsensusRecordStore::open(&sub.join(FILE_NAME)).unwrap();
            std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o500)).unwrap();
            assert!(store.store(&alice).is_err());
            assert_eq!(store.find(alice.producer), None);
            std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o700)).unwrap();
            assert!(!sub.join(FILE_NAME).exists());
            store.store(&alice).unwrap();
            assert!(ConsensusRecordStore::peek(&sub.join(FILE_NAME))
                .unwrap()
                .find(alice.producer)
                .is_some());
        }
        {
            let store = ConsensusRecordStore::open(&file).unwrap();
            assert_eq!(store.find(alice.producer), Some(&alice));
            assert_eq!(store.find(bob.producer), Some(&bob));
            assert_eq!(store.find(account("carol")), None);
        }
        // The chain the file is of
        {
            let peek = |file: &Path| ConsensusRecordStore::peek(file).unwrap();
            let (chain, other) = (Checksum256([0x5a; 32]), Checksum256([0x77; 32]));
            let mut store = ConsensusRecordStore::open(&file).unwrap();
            assert_eq!(*store.chain_id(), [0u8; 32]);
            // Records from before any chain (a file of an earlier build)
            // are not those of the chain the node then gets
            assert_eq!(store.for_chain(&chain), 2);
            assert!(store.records().is_empty());
            assert_eq!(*store.chain_id(), chain);
            store.store(&bob).unwrap();
            let again = peek(&file);
            assert_eq!(*again.chain_id(), chain);
            assert_eq!(again.find(bob.producer), Some(&bob));
            assert_eq!(again.find(alice.producer), None);
            // A file of another chain is renamed, not removed
            let aside = store.set_aside(&other).unwrap();
            assert_eq!(
                aside,
                dir.path().join("consensus-record.chain-5A5A5A5A5A5A5A5A")
            );
            assert!(!file.exists());
            let old = peek(&aside);
            assert_eq!(*old.chain_id(), chain);
            assert_eq!(old.find(bob.producer), Some(&bob));
            assert!(store.records().is_empty());
            store.store(&bob).unwrap();
            assert_eq!(*peek(&file).chain_id(), other);
            // and never over a file that was set aside before: the
            // directory goes back and forth between two chains
            let aside2 = store.set_aside(&chain).unwrap();
            assert_eq!(
                aside2,
                dir.path().join("consensus-record.chain-7777777777777777")
            );
            store.store(&alice).unwrap();
            let aside3 = store.set_aside(&other).unwrap();
            assert_eq!(
                aside3,
                dir.path().join("consensus-record.chain-5A5A5A5A5A5A5A5A.1")
            );
            store.store(&alice).unwrap();
            let aside4 = store.set_aside(&chain).unwrap();
            assert_eq!(
                aside4,
                dir.path().join("consensus-record.chain-7777777777777777.1")
            );
            store.store(&alice).unwrap();
            let aside5 = store.set_aside(&other).unwrap();
            assert_eq!(
                aside5,
                dir.path().join("consensus-record.chain-5A5A5A5A5A5A5A5A.2")
            );
            // each is what it was when it was set aside
            assert_eq!(peek(&aside).find(bob.producer), Some(&bob));
            assert_eq!(peek(&aside).find(alice.producer), None);
            assert_eq!(peek(&aside2).find(bob.producer), Some(&bob));
            assert_eq!(peek(&aside3).find(alice.producer), Some(&alice));
            assert_eq!(peek(&aside3).find(bob.producer), None);
            assert_eq!(*peek(&aside3).chain_id(), chain);
            assert_eq!(*peek(&aside4).chain_id(), other);
            store.store(&bob).unwrap();
            assert_eq!(*peek(&file).chain_id(), other);
            // (two updates: both slots are written)
            store.store(&alice).unwrap();
        }
        // A file that cannot be read back is not an empty record, and the
        // operator is told what can be done about it and at what risk (the
        // same words as the C++ node's)
        let good = std::fs::read(&file).unwrap();
        let with_byte = |pos: usize, value: u8| {
            let mut result = good.clone();
            result[pos] = value;
            result
        };
        let mut version2 = b"psibcons\x02\0\0\0\x04\0\0\0\0\0\0\0".to_vec();
        version2.extend_from_slice(&[b'x'; 32]);
        let mut both_slots = with_byte(65536 + 50, b'x');
        both_slots[65536 + 65536 + 50] = b'x';
        for content in [
            b"psibcons".to_vec(),
            b"something else".to_vec(),
            version2,
            // another version, another layout
            with_byte(8, 4),
            with_byte(16, 1),
            // cut short
            good[..good.len() - 1].to_vec(),
            both_slots,
        ] {
            std::fs::write(&file, content).unwrap();
            let message = ConsensusRecordStore::open(&file).unwrap_err();
            assert!(
                message.starts_with(&format!(
                    "The consensus record {} cannot be read (",
                    file.display()
                )),
                "{message}"
            );
            assert!(
                message.ends_with(
                    "). It holds what this node's producers have voted for and signed, and without it \
                     this node cannot know what it must not sign again, so it does not start. If you \
                     have an intact copy of the file that is at least as new as the last time this node \
                     ran as a producer, put it back. Otherwise move the file away and start the node: its \
                     producer then signs nothing for a time between 5 and 10 minutes (unless \
                     consensus-record-wait-min and consensus-record-wait-max say otherwise), drawn at random, \
                     counted from the start, and then keeps a new record. The wait is there so that \
                     whatever this producer signed before has been decided or has timed out. Only if you \
                     know that nothing it signed in the current term (CFT) or view (BFT) is still \
                     undecided, you can end the wait by starting the node with \
                     --skip-consensus-record-wait."
                ),
                "{message}"
            );
        }
        // One damaged slot is what a kill during an update leaves: the
        // other slot is the state
        std::fs::write(&file, with_byte(65536 + 65536 + 50, b'x')).unwrap();
        assert!(ConsensusRecordStore::open(&file).is_ok());
        // With a sync level every update goes to the disk before it returns
        for sync in [RecordSync::Flush, RecordSync::Full] {
            std::fs::remove_file(&file).unwrap();
            let mut store = ConsensusRecordStore::open(&file).unwrap();
            store.set_sync(sync);
            store.store(&alice).unwrap();
            store.store(&bob).unwrap();
            assert_eq!(
                ConsensusRecordStore::peek(&file)
                    .unwrap()
                    .find(bob.producer),
                Some(&bob)
            );
        }
        // Records that do not fit a slot: the prepares are left out; what
        // constrains the producer is kept
        {
            std::fs::remove_file(&file).unwrap();
            let mut store = ConsensusRecordStore::open(&file).unwrap();
            let mut big = bob.clone();
            big.best_confirm.0 = 9;
            big.prepares = vec![
                ProducerConfirm {
                    producer: account("alice"),
                    signature: vec![b'x'; 300]
                };
                300
            ];
            store.store(&big).unwrap();
            let again = ConsensusRecordStore::peek(&file).unwrap();
            let found = again.find(bob.producer).unwrap();
            assert_eq!(found.best_confirm.0, 9);
            assert_eq!(found.voted_for, bob.voted_for);
            assert!(found.prepares.is_empty());
        }
        std::fs::remove_file(&file).unwrap();
        // A record that cannot be written is reported
        let mut nowhere =
            ConsensusRecordStore::open(&dir.path().join("missing").join(FILE_NAME)).unwrap();
        assert!(nowhere.store(&alice).is_err());
        assert_eq!(nowhere.find(alice.producer), None);
    }
}
