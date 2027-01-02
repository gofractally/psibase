//! The database layer: C++ `libraries/psibase/native/include/psibase/db.hpp`
//! and `src/usePsitri.cpp`, in the order of the latter.
//!
//! | C++ | here |
//! |---|---|
//! | `Revision`, `ConstRevisionPtr` | [`Revision`], [`ConstRevisionPtr`] |
//! | `SharedDatabase` | [`SharedDatabase`] |
//! | `Database`, `Database::Session`, `Database::KVResult` | [`Database`], [`Session`], [`KvResult`] |
//! | `DatabaseCallbacks` | [`DatabaseCallbacks`] |
//! | `Writer`, `WriterPtr`, `DbPtr`, `IndependentRevision` | [`Writer`], [`WriterPtr`], [`DbPtr`], [`IndependentRevision`] |
//!
//! # What is where (usePsitri.cpp:16-33, psitriStorage.cpp:46-59)
//!
//! * the store's top root (engine root 0) is the fork database
//!   (`psinode_storage::layout`, identity v2): key `00` is the id of the head
//!   block, key `01 ‖ blockId ‖ part` a tree of that block, linked whole:
//!   part `00` its light tree, `01` its objective state, `10` its event
//!   index (`writeOnly`). All three are written for every block;
//! * the objective tree holds `service`, `native`, `blockLog` and
//!   `blockProof`: a key is the `DbId` byte, then the database's key;
//! * the light tree: `00 ‖ native key` the auth services of the newest
//!   consensus, `01 ‖ native key` those of the outgoing producers while
//!   there is a next consensus (what the database `prevAuthServices` was:
//!   reads and writes of `DbId` 5 are of these rows), `02` the consensus
//!   record, `03` the block's header;
//! * the store's local root (engine root 1) is one tree of the two
//!   persistent node-local databases: a key is the `DbId` byte (`40`
//!   `subjective`, `41` `nativeSubjective`), then the key. The node's
//!   record databases (`60` `blockConfirm`, `61` `producerChange`, `62`
//!   `firstBlock`; `LIGHT-RECORDS.md`) are in the same tree under their
//!   bytes: written by native code only
//!   ([`SharedDatabase::kv_write_subjective`]), and read, inside a section
//!   or not, as they are published;
//! * engine root 3 is the head cache: the head's objective tree, set after
//!   the head moves and at open;
//! * `session` and `nativeSession` are not in the store: they are two roots
//!   of an ordered map in process memory (`psinode_storage::memory`, behind
//!   psitri's `adb` traits), gone when the process is. See "The memory
//!   databases" below;
//! * `temporary` is a tree of one [`Database`], dropped by
//!   [`Database::clear_temporary`].
//!
//! # Threads
//!
//! What is shared crosses threads, and reading it takes no lock:
//!
//! * a [`Revision`] is immutable and `Send + Sync` ([`ConstRevisionPtr`] is
//!   an `Arc`);
//! * the state of the store that every thread sees (`SharedDatabaseImpl`) is
//!   `Send + Sync`: the **head** and the published **node-local databases**
//!   are each a [`Published`](crate::published::Published) value: the node
//!   thread publishes, any thread reads with one load of a line nobody
//!   writes between publications. The C++ `headMutex` and
//!   `subjectiveSnapshotMutex` are not ported, nor is `topMutex`: the fork
//!   database is read from the engine and changed inside its root's
//!   transaction;
//! * a [`SharedDatabase`] is **one thread's handle** of that state (it is
//!   not `Send`): it carries the thread's storage session, its readers of
//!   the two published values with the thread's own copies, and the
//!   callbacks, which are closures of the node thread. The thread that
//!   opened the store has the writer. Another thread gets its handle from a
//!   [`SharedDatabaseRef`] (`Send + Sync + Clone`):
//!   `shared.share()` there, `.attach()` on the new thread. Such a handle
//!   has the thread's own storage session for everything it reads and
//!   writes;
//! * a [`Database`] and everything above it (the contexts) stay on one
//!   thread, as in the C++ (a `TransactionContext` never migrates).
//!
//! The write lock of the node-local databases is kept, because holding it
//! across service code and refusing a direct write inside a section are
//! behaviour. Only the writer's thread can take it (a handle of another
//! thread cannot publish), so it never waits: a second `lock` is the C++
//! error. How a thread that is not the writer runs a section is in
//! `NOTES.md`, "The node-local databases on a thread that is not the
//! writer".
//!
//! # The memory databases
//!
//! `session` and `nativeSession` are read and written like this:
//!
//! * outside a section a read is one operation on what is published, under
//!   the map's read guard;
//! * a section that can publish (it has a write session and is not on empty
//!   databases) becomes, at its **first access** of either database, read or
//!   write, the one writer of both (`adb`'s transaction on each root, always
//!   in the order `session`, `nativeSession`), and stays it to its commit or
//!   abort. So "look a row up, then consume it" happens once whatever other
//!   threads do, and no section is ever run again for it: the second section
//!   waits and then finds the row gone. Its changes are kept aside and read
//!   through; a nested section is a mark in them; the commit applies them
//!   under the map's write guard, the abort drops them;
//! * a section that also changed a persistent database applies its memory
//!   changes while it is still the writer of the store's node-local root,
//!   and takes them back if the store refuses the commit;
//! * native code that writes a row directly does it in a transaction of the
//!   one batch; native code that reads a row
//!   ([`SharedDatabase::kv_get_subjective`]) reads what is published, also
//!   on a thread that has a section open and has written in it (as the
//!   C++ `SharedDatabase::kvGetSubjective` reads the published roots).
//!
//! A section holds what it took (the memory databases, the store's
//! node-local root) from its first access to its commit or abort and no
//! longer, on every thread. A thread that may still give a run up and
//! start it again elsewhere (a service thread under its inline budget) is
//! asked before the first thing of the run that leaves the thread
//! ([`SharedDatabase::commit_run`]: a section that publishes, a direct
//! write, an operation on a socket of another thread); from then on the
//! run is finished where it is.
//!
//! The order of the locks: the memory databases first, then the store's
//! node-local root, which a section takes at its first access of a
//! persistent node-local database (`persistent_begin`) and a section that
//! touches none never takes.
//!
//! # Sockets
//!
//! A change of a socket's flags made inside a section is kept with the
//! section (`SocketChange`) and applied when the section is published
//! ([`Database::commit_subjective_sockets`], [`Database::socket_set_flags`]).
//! If a change can no longer be applied (the socket began to close
//! meanwhile) nothing is published, the commit returns `false`, and the
//! service runs its section again on what is published.
//! [`Database::commit_subjective`], without a socket set, is for callers
//! that have none; it fails if the section changed a socket.
//!
//! [`Database::socket_enable_p2p`] hands a WebSocket to the peer manager
//! the same way: at once outside a section, with the section's publication
//! inside one, through the `socketP2P` callback. `socketOpen` is the other
//! callback of the node's HTTP side: an outgoing connection.

use crate::published::{Published, Reader};
use crate::socket::{SocketAutoCloseSet, SocketChange, Sockets};
use psibase::{snapshot_key, status_key, Checksum256, DbId, StatusRow};
use psinode_storage as storage;
use psinode_storage::layout::{self, BlockPart, LightPart};
use psinode_storage::memory::{self, Changes, Map, MemTransaction, Overlay, Seek};
use psinode_storage::{accounting, Delta, Mark, SharedRoot, Walked};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use storage::memory::adb::{
    KvDatabase as _, KvTransaction as _, KvWriteSession as _, KvWriter as _,
};

/// The trees of a [`Revision`]: the parts of a block's entry in the fork
/// database.
const OBJECTIVE_TREE: usize = 0;
const EVENT_TREE: usize = 1;
const LIGHT_TREE: usize = 2;
/// The `events` databases of index threads 1 and up (`events0` is
/// `EVENT_TREE`): one tree each, part `10 + n` of the block's entry.
const fn events_tree(thread: u32) -> usize {
    if thread == 0 {
        EVENT_TREE
    } else {
        LIGHT_TREE + thread as usize
    }
}
/// `DbId::MerkleTree`
const STATE_TREE: usize = LIGHT_TREE + DbId::NUM_INDEX_THREADS as usize;
const NUM_TREES: usize = STATE_TREE + 1;

/// Where the rows of a chain database are in a revision: the tree, and the
/// byte its keys begin with there (none: the tree is the database).
#[derive(Clone, Copy)]
struct Place {
    tree: usize,
    prefix: Option<u8>,
}
/// `native_prefix`: [`Revision::native_prefix`].
fn chain_place(native_prefix: u8, db: DbId) -> Place {
    match db {
        DbId::Native => Place {
            tree: OBJECTIVE_TREE,
            prefix: Some(native_prefix),
        },
        DbId::WriteOnly | DbId::Events1 | DbId::Events2 | DbId::Events3 => Place {
            tree: events_tree(db.events_thread().expect("an events database")),
            prefix: None,
        },
        DbId::MerkleTree => Place {
            tree: STATE_TREE,
            prefix: None,
        },
        // No database of its own any more: the outgoing auth services in
        // the block's light tree.
        DbId::PrevAuthServices => Place {
            tree: LIGHT_TREE,
            prefix: Some(LightPart::AuthPrevious as u8),
        },
        // service, blockLog, blockProof, merkleRows
        _ => Place {
            tree: OBJECTIVE_TREE,
            prefix: Some(db as u32 as u8),
        },
    }
}
/// The tree of a chain database.
fn chain_tree(db: DbId) -> usize {
    chain_place(0, db).tree
}

/// `prefix ‖ key`, for one storage call. Without an allocation for a key
/// of ordinary length.
fn with_placed<R>(prefix: Option<u8>, key: &[u8], f: impl FnOnce(&[u8]) -> R) -> R {
    let Some(prefix) = prefix else {
        return f(key);
    };
    const INLINE: usize = 256;
    if key.len() < INLINE {
        let mut buffer = [0u8; INLINE];
        buffer[0] = prefix;
        buffer[1..=key.len()].copy_from_slice(key);
        f(&buffer[..=key.len()])
    } else {
        let mut buffer = Vec::with_capacity(1 + key.len());
        buffer.push(prefix);
        buffer.extend_from_slice(key);
        f(&buffer)
    }
}
fn placed(prefix: u8, key: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(1 + key.len());
    result.push(prefix);
    result.extend_from_slice(key);
    result
}
/// A row found under a prefix, as the database's own.
fn unplaced(prefix: Option<u8>, row: Option<KvResult>) -> Option<KvResult> {
    match (prefix, row) {
        (Some(_), Some(mut row)) => {
            row.key.remove(0);
            Some(row)
        }
        (_, row) => row,
    }
}

// It is not consensus, so it's somewhat safe to change it.
const MAX_SUBJECTIVE_TRANSACTION_DEPTH: usize = 8;

/// `numChainDatabases`.
pub const NUM_CHAIN_DATABASES: usize = DbId::NUM_CHAIN_DATABASES as usize;
/// `numIndependentDatabases`.
pub const NUM_INDEPENDENT_DATABASES: usize =
    (DbId::END_INDEPENDENT - DbId::BEGIN_INDEPENDENT) as usize;
const NUM_PERSISTENT_DATABASES: usize = (DbId::END_PERSISTENT - DbId::BEGIN_INDEPENDENT) as usize;
/// `session` and `nativeSession`: the node-local databases kept in memory.
const NUM_MEMORY_DATABASES: usize = NUM_INDEPENDENT_DATABASES - NUM_PERSISTENT_DATABASES;

fn is_independent(db: DbId) -> bool {
    (db as u32) >= DbId::BEGIN_INDEPENDENT && (db as u32) < DbId::END_INDEPENDENT
}
/// `subjective` and `nativeSubjective`: trees of the store.
fn is_persistent(db: DbId) -> bool {
    (db as u32) >= DbId::BEGIN_INDEPENDENT && (db as u32) < DbId::END_PERSISTENT
}
/// The byte the keys of a persistent node-local database begin with in the
/// node-local tree: its `DbId`.
fn persistent_prefix(db: DbId) -> u8 {
    debug_assert!(is_persistent(db) || is_node_record(db));
    db as u32 as u8
}
/// The node's record databases (`blockConfirm`, `producerChange`,
/// `firstBlock`): trees of the store beside the persistent node-local
/// databases, which no [`Database`] writes and no section holds.
fn is_node_record(db: DbId) -> bool {
    db.is_node_record()
}
/// What native code may write directly ([`SharedDatabase::kv_write_subjective`]).
const NODE_RECORD_WRITE: &str = "the node's records are not written through a database session";
/// `session` and `nativeSession`: roots of the memory engine.
fn is_memory(db: DbId) -> bool {
    (db as u32) >= DbId::END_PERSISTENT && (db as u32) < DbId::END_INDEPENDENT
}
fn memory_index(db: DbId) -> usize {
    debug_assert!(is_memory(db));
    (db as u32 - DbId::END_PERSISTENT) as usize
}
/// An empty memory database (a section on empty databases reads this).
static EMPTY_MAP: Map = Map::new();
fn memory_error(e: memory::Error) -> Error {
    match e {
        memory::Error::WriterIsThisThread => Error::Message(WRITTEN_INSIDE_A_SECTION.to_string()),
        e => Error::Message(e.to_string()),
    }
}
/// A thread's transactions on the memory databases: one per root, always
/// begun together and in this order.
type MemoryTransactions = [MemTransaction; NUM_MEMORY_DATABASES];
/// Where each of them was ([`MemTransaction::mark`]).
type MemoryMarks = [memory::Mark; NUM_MEMORY_DATABASES];

/// What this layer fails with: a `check` or `std::runtime_error` of
/// `usePsitri.cpp` with its text, or the storage adapter's error.
#[derive(Debug)]
pub enum Error {
    Message(String),
    Storage(storage::Error),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Message(text) => f.write_str(text),
            Error::Storage(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for Error {}
impl From<storage::Error> for Error {
    fn from(e: storage::Error) -> Error {
        Error::Storage(e)
    }
}
impl From<accounting::Cancelled> for Error {
    fn from(e: accounting::Cancelled) -> Error {
        Error::Storage(e.into())
    }
}
pub type Result<T> = std::result::Result<T, Error>;

fn check(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(Error::Message(message.to_string()))
    }
}
fn fail<T>(message: &str) -> Result<T> {
    Err(Error::Message(message.to_string()))
}

pub type Writer = storage::WriteSession;
/// C++ `std::shared_ptr<Writer>`: a writer is a handle, copies are the same
/// writer.
pub type WriterPtr = storage::WriteSession;
pub type DbPtr = SharedRoot;
/// C++ `IndependentRevision`, without `session` and `nativeSession`: the
/// one tree of the two persistent node-local databases (the store's
/// node-local root itself), each under its byte ([`persistent_prefix`]).
pub type IndependentRevision = DbPtr;

/// C++ `Revision`: the state of the chain at one block, as the three trees
/// of the block's entry in the fork database: the objective state, the
/// event index and the light tree.
pub struct Revision {
    trees: [SharedRoot; NUM_TREES],
    /// The block this is the state of, once it is known (a revision that a
    /// block's session ended with, or one read from the fork database).
    block_id: Option<Checksum256>,
    /// The byte the `native` database has in the objective tree. Not
    /// `DbId::Native` only in a view of a set of auth services
    /// ([`light_view`]): the tree is then a block's light tree and holds
    /// nothing else a reader of this revision may ask for.
    native_prefix: u8,
}
impl Default for Revision {
    fn default() -> Revision {
        Revision {
            trees: Default::default(),
            block_id: None,
            native_prefix: DbId::Native as u32 as u8,
        }
    }
}
pub type ConstRevisionPtr = Arc<Revision>;

impl Revision {
    fn clone_revision(&self) -> Revision {
        Revision {
            trees: self.trees.clone(),
            block_id: self.block_id,
            native_prefix: self.native_prefix,
        }
    }
    /// The same trees behind handles of this thread's own
    /// (`SharedRoot::unshared`): copying and dropping them writes no line
    /// another thread writes.
    fn unshared(&self) -> Revision {
        Revision {
            trees: std::array::from_fn(|i| self.trees[i].unshared()),
            block_id: self.block_id,
            native_prefix: self.native_prefix,
        }
    }
    /// This state behind handles of the calling thread's own: for a
    /// thread that was handed the revision by another (an index thread).
    pub fn for_thread(&self) -> ConstRevisionPtr {
        Arc::new(self.unshared())
    }
    /// The tree that holds one chain database: the objective tree
    /// (`service`, `native`, `blockLog`, `blockProof`, each under its
    /// byte), the event index (`writeOnly`) or the light tree
    /// (`prevAuthServices`).
    pub fn root(&self, db: DbId) -> &SharedRoot {
        &self.trees[chain_tree(db)]
    }
    /// The block this is the state of, if it is known.
    pub fn block_id(&self) -> Option<&Checksum256> {
        self.block_id.as_ref()
    }
    /// This state as the state of the block `block_id`: for a revision that
    /// did not come from a block's session or from the fork database (a
    /// test's executor makes such). The same trees.
    pub fn for_block(self: &Arc<Self>, block_id: &Checksum256) -> ConstRevisionPtr {
        if self.block_id.as_ref() == Some(block_id) {
            return self.clone();
        }
        let mut revision = self.clone_revision();
        revision.block_id = Some(*block_id);
        Arc::new(revision)
    }
}

/// One set of auth services of a light tree as a revision: its rows read as
/// the `native` database.
fn light_view(light: &SharedRoot, part: LightPart) -> Revision {
    let mut result = Revision::default();
    result.trees[OBJECTIVE_TREE] = light.clone();
    result.native_prefix = part as u8;
    result
}
/// The rows of a set of auth services of `revision`'s light tree, as a
/// revision whose `native` database they are. `None` when there are none.
fn light_auth(
    session: &storage::ReadSession,
    revision: &Revision,
    part: LightPart,
) -> Result<Option<ConstRevisionPtr>> {
    let tree = &revision.trees[LIGHT_TREE];
    if session.is_empty(tree, &[part as u8], &[part as u8 + 1])? {
        return Ok(None);
    }
    Ok(Some(Arc::new(light_view(tree, part))))
}

/// The state of a block from its entry in the fork database. `None` when the
/// block has no entry.
fn load_revision(
    s: &storage::ReadSession,
    top_root: &SharedRoot,
    block_id: &Checksum256,
) -> Result<Option<Revision>> {
    load_revision_parts(s, top_root, block_id, |part| {
        layout::block_part_key(block_id, part)
    })
}

// The replay copy beside the head and a normal block entry differ only
// in how their parts are keyed. Replay needs every index, even when the
// only work in the block is removing expired rows.
fn load_revision_parts<const N: usize>(
    s: &storage::ReadSession,
    top_root: &SharedRoot,
    block_id: &Checksum256,
    key: impl Fn(BlockPart) -> [u8; N],
) -> Result<Option<Revision>> {
    let Some(objective) = s.get_tree(top_root, &key(BlockPart::Objective))? else {
        return Ok(None);
    };
    let mut revision = Revision::default();
    revision.trees[OBJECTIVE_TREE] = objective;
    // (a reader treats a part that is not there as an empty tree)
    revision.trees[LIGHT_TREE] = s
        .get_tree(top_root, &key(BlockPart::Light))?
        .unwrap_or_default();
    for thread in 0..DbId::NUM_INDEX_THREADS {
        revision.trees[events_tree(thread)] = s
            .get_tree(top_root, &key(BlockPart::EventIndex(thread as u8)))?
            .unwrap_or_default();
    }
    revision.trees[STATE_TREE] = s
        .get_tree(top_root, &key(BlockPart::StateTree))?
        .unwrap_or_default();
    revision.block_id = Some(*block_id);
    Ok(Some(revision))
}
/// Links the trees of `r` as the entry of `block_id` in `top_root`.
fn link_entry(
    session: &Writer,
    top_root: &mut SharedRoot,
    block_id: &Checksum256,
    r: &Revision,
) -> Result<()> {
    link_revision_parts(session, top_root, r, |part| {
        layout::block_part_key(block_id, part)
    })
}

fn link_revision_parts<const N: usize>(
    session: &Writer,
    top_root: &mut SharedRoot,
    r: &Revision,
    key: impl Fn(BlockPart) -> [u8; N],
) -> Result<()> {
    session.upsert_tree(top_root, &key(BlockPart::Light), &r.trees[LIGHT_TREE])?;
    session.upsert_tree(
        top_root,
        &key(BlockPart::Objective),
        &r.trees[OBJECTIVE_TREE],
    )?;
    session.upsert_tree(
        top_root,
        &key(BlockPart::EventIndex(0)),
        &r.trees[EVENT_TREE],
    )?;
    // The `events` databases of index threads 1 and up: a part is written
    // only once its thread has stored something, so the entry of a block
    // on a chain without index requests is what it was (a reader takes a
    // part that is not there as an empty tree).
    //
    // An entry that is written again (a state given to a block the store
    // already has an entry of: a snapshot loaded over the block, a
    // tester's `commitState`) is the state it is written with now: a part
    // the entry has for a thread that now has stored nothing is removed,
    // or its old rows would be read under the block's id.
    // (The state tree the same.)
    let threads = (1..DbId::NUM_INDEX_THREADS)
        .map(|thread| (events_tree(thread), BlockPart::EventIndex(thread as u8)));
    for (tree, part) in threads.chain([(STATE_TREE, BlockPart::StateTree)]) {
        let tree = &r.trees[tree];
        let key = key(part);
        if !tree.is_null() {
            session.upsert_tree(top_root, &key, tree)?;
        } else if session.get_tree(&*top_root, &key)?.is_some() {
            session.remove(top_root, &key)?;
        }
    }
    Ok(())
}

/// The value of `BlockPart::DeltaRef`: the id, then the size.
fn delta_ref_bytes(delta: &psibase::StateDeltaRef) -> [u8; 40] {
    let mut bytes = [0u8; 40];
    bytes[..32].copy_from_slice(&delta.id[..]);
    bytes[32..].copy_from_slice(&delta.size.to_le_bytes());
    bytes
}

fn load_delta_reference(
    s: &storage::ReadSession,
    top: &SharedRoot,
    key: &[u8],
) -> Result<Option<psibase::StateDeltaRef>> {
    let Some(bytes) = s.get(top, key)? else {
        return Ok(None);
    };
    let (Ok(id), Ok(size)) = (
        <[u8; 32]>::try_from(&bytes[..bytes.len().min(32)]),
        <[u8; 8]>::try_from(bytes.get(32..).unwrap_or(&[])),
    ) else {
        return fail("the reference of a block's state delta in the fork database is not 40 bytes");
    };
    Ok(Some(psibase::StateDeltaRef {
        id: id.into(),
        size: u64::from_le_bytes(size),
    }))
}

/// Checks a `HostConfigRow`'s JSON before it is stored; the error is the
/// reason it is refused.
pub type ValidateHostConfig = Box<dyn Fn(&[u8]) -> std::result::Result<(), String>>;

/// The same check as every thread that can execute a service's write of
/// the row is given it (each thread's database handle has callbacks of its
/// own: the check must be in all of them, or a write on another thread
/// would be stored unchecked).
pub type SharedValidateHostConfig =
    std::sync::Arc<dyn Fn(&[u8]) -> std::result::Result<(), String> + Send + Sync>;

/// Certain rows may trigger callbacks when they are written.
#[derive(Default)]
pub struct DatabaseCallbacks {
    pub next_transaction: Option<Box<dyn Fn()>>,
    pub run_queue: Option<Box<dyn Fn()>>,
    pub validate_host_config: Option<ValidateHostConfig>,
    pub host_config: Option<Box<dyn Fn()>>,
    pub shutdown: Option<Box<dyn Fn()>>,
    /// Rust only (the C++ node has no outlet): the `MarkedOutletRow` was
    /// written or removed, the row that turns the hand-off of marked UI
    /// events to x-notify on and off (`ui_events.rs`, "The outbox").
    pub marked_outlet: Option<Box<dyn Fn()>>,
    /// C++ `socketOpen`: opens an outgoing connection for the packed
    /// arguments of the native function (`HttpRequest`, `Option<TLSInfo>`,
    /// `Option<SocketEndpoint>`) and gives its socket to `add`, once,
    /// before it returns (the answer is then `None`); or, on a thread that
    /// does not keep outgoing connections, has the thread that does open
    /// it and answers the socket's number (`add` is not called).
    pub socket_open: Option<SocketOpen>,
    /// C++ `socketP2P`: a socket that became a peer connection.
    pub socket_p2p: Option<Box<crate::socket::SocketP2P>>,
}

/// See [`DatabaseCallbacks::socket_open`].
pub type SocketOpen = Box<
    dyn Fn(
        &[u8],
        &mut dyn FnMut(&Rc<dyn crate::socket::Socket>) -> crate::error::Result<()>,
    ) -> crate::error::Result<Option<i32>>,
>;

/// `DatabaseCallbacks::Flags`.
pub type CallbackFlags = u32;

impl DatabaseCallbacks {
    pub const NEXT_TRANSACTION_FLAG: CallbackFlags = 1;
    pub const RUN_QUEUE_FLAG: CallbackFlags = 2;
    pub const HOST_CONFIG_FLAG: CallbackFlags = 4;
    pub const SHUTDOWN_FLAG: CallbackFlags = 8;
    pub const MARKED_OUTLET_FLAG: CallbackFlags = 16;

    pub fn run(&self, flags: &mut CallbackFlags) {
        for (flag, callback) in [
            (Self::NEXT_TRANSACTION_FLAG, &self.next_transaction),
            (Self::RUN_QUEUE_FLAG, &self.run_queue),
            (Self::HOST_CONFIG_FLAG, &self.host_config),
            (Self::SHUTDOWN_FLAG, &self.shutdown),
            (Self::MARKED_OUTLET_FLAG, &self.marked_outlet),
        ] {
            if *flags & flag != 0 {
                if let Some(callback) = callback {
                    callback();
                }
            }
        }
        *flags = 0;
    }
}

// The write lock of the node-local (subjective) databases
// (gofractally/psibase#2276) is the engine's: whoever changes them is, for as
// long as it works on them, the one writer of the store's node-local root
// (`storage::WriteSession::begin_local`: the engine's transaction on that
// root, from the thread's own write session). A section of a service holds it
// from its first write to its commit or abort, native code for the one row it
// puts or removes. Reading never takes it. There is no lock of the node's own
// around these databases.
//
// A section runs service code while it is the root's writer, and native code
// reached from that service code that tried to write the databases directly
// would wait for itself for ever. The engine refuses that at once, and it is
// reported as this error.
const WRITTEN_INSIDE_A_SECTION: &str =
    "the node-local database was written directly inside a section that is writing it";

/// What every thread shares of a store. `Send + Sync`.
struct SharedDatabaseImpl {
    trie: storage::Database,
    // (C++ `topMutex` has no counterpart: the fork database is engine root
    // 0, changed in that root's transaction and read from the engine.)
    /// C++ `head` under `headMutex`.
    head: Arc<Published<ConstRevisionPtr>>,
    /// C++ `subjective` under `subjectiveSnapshotMutex`: the persistent
    /// node-local databases.
    subjective: Arc<Published<IndependentRevision>>,
    /// `session` and `nativeSession` (root 0 and 1).
    memory: memory::MemDatabase,
}

/// One thread's copy of a published value: taken again only when a newer
/// one was published.
struct Cached<T> {
    reader: Reader<T>,
    mine: Option<T>,
}

impl<T> Cached<T> {
    fn new(cell: &Arc<Published<T>>) -> Result<Cached<T>> {
        match Reader::new(cell) {
            Some(reader) => Ok(Cached { reader, mine: None }),
            None => fail("too many threads read this database"),
        }
    }
    /// The newest value, as this thread's copy of it.
    #[inline]
    fn get(&mut self, copy: impl FnOnce(&T) -> T) -> &T {
        if self.mine.is_none() || self.reader.changed() {
            // This thread's copy of the value before goes first, while the
            // reader's slot still protects that value: the publisher, not
            // this thread, drops the last reference to what it holds.
            self.mine = None;
            let (value, _) = self.reader.load();
            self.mine = Some(copy(value));
        }
        self.mine.as_ref().expect("set above")
    }
}

/// Not in the C++: what one thread did with the node-local databases
/// through its handle (for the measurements of plan T32).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SubjectiveStats {
    /// Outermost sections opened (`checkoutSubjective` at depth 0).
    pub sections: u64,
    /// Of those, the ones that took the write lock.
    pub locked_sections: u64,
    /// Sections that published something.
    pub published_sections: u64,
    /// Direct writes of native rows outside a section (batches).
    pub direct_writes: u64,
    /// How often this thread took a newer head or newer node-local
    /// databases (not how often it looked).
    pub publications: u64,
}

/// What one thread keeps of a store: see the module documentation.
struct Local {
    callbacks: RefCell<Option<Rc<DatabaseCallbacks>>>,
    head: RefCell<Cached<ConstRevisionPtr>>,
    subjective: RefCell<Cached<IndependentRevision>>,
    /// The thread's storage session: the store's writer on the thread that
    /// opened it, a session that only reads on any other.
    session: storage::WriteSession,
    writer: bool,
    stats: Cell<SubjectiveStats>,
    /// This thread's hold on the node-local root, while it has one (a
    /// section that has written, a direct write in progress).
    local_tx: RefCell<Option<storage::LocalTransaction>>,
    /// Whether a section or a direct write of this thread is using that
    /// hold now (a second one would wait for its own thread).
    local_tx_in_use: Cell<bool>,
    /// Sections of this thread that are open and could write. Native code
    /// that writes a row directly while one is open is refused (the
    /// section may become the writer, and would then wait for its own
    /// thread; and the section would not see the row).
    open_sections: Cell<u32>,
    /// Whether the run in hand ([`SharedDatabase::begin_run`]) has done
    /// something that is visible outside its thread
    /// ([`SharedDatabase::commit_run`]): from then on it cannot be given up
    /// and started again.
    run_effects: Cell<bool>,
    /// Asked before the first such thing of a run: `false` if the run was
    /// already stopped at its limit (then the thing is not done).
    run_guard: RefCell<Option<Rc<dyn Fn() -> bool>>>,
    /// On a thread that is not the writer: the rows of `nativeSession` that
    /// are this thread's own (the rows of the sockets of the requests it is
    /// serving). Read merged over what is published, on this thread only.
    thread_rows: RefCell<Changes>,
    /// The keys of rows that were this thread's own and are published now
    /// (the sockets that outlived their run): written to `nativeSession`
    /// like any row from then on.
    published_rows: RefCell<std::collections::BTreeSet<Vec<u8>>>,
    /// This thread's session of the memory databases, and its reader.
    memory: memory::MemWriteSession,
    memory_reader: memory::MemReadSession,
    /// This thread's transactions on the memory databases, while it is
    /// their writer (a section that touched one of them, a direct write in
    /// progress).
    memory_tx: RefCell<Option<MemoryTransactions>>,
    /// When it became their writer.
    memory_hold_started: Cell<Option<std::time::Instant>>,
    /// [`SharedDatabase::set_socket_owner`]: this thread's socket set is
    /// the one whose sockets outlive a run and are named by other threads,
    /// so their rows are written to `nativeSession` and it takes peer
    /// connections.
    socket_owner: Cell<bool>,
    /// Measurements of this thread's sections (`section_stats.rs`).
    sections: Arc<crate::section_stats::ThreadSections>,
    /// When this thread became the writer of the node-local root, while
    /// it is.
    hold_started: Cell<Option<std::time::Instant>>,
    /// Of the hold in progress: the service whose section began it (0:
    /// native code), and the time of it that went to loading a module, to
    /// waiting for the memory databases and to the store's commit.
    hold_detail: Cell<crate::section_stats::HoldDetail>,
    /// The service whose `checkoutSubjective` is being served (0: native
    /// code): the owner of the section if it is an outermost one.
    section_service: Cell<u64>,
}

/// How making trees of changes to the chain's state fails on a thread that
/// is not the store's writer (only the thread that executes blocks writes
/// revisions; nothing a request or a posted run may do needs one).
pub const NO_TREES_HERE: &str =
    "making trees of changes to the chain's state: only the thread that executes blocks does that";

/// How [`SharedDatabase::commit_run`] fails: the run was stopped at its
/// limit before it did anything that left its thread.
pub const RUN_STOPPED: &str =
    "the run was stopped at its limit before its first change outside its thread";

impl Local {
    fn new(
        imp: &SharedDatabaseImpl,
        session: storage::WriteSession,
        writer: bool,
    ) -> Result<Local> {
        Ok(Local {
            callbacks: RefCell::new(None),
            head: RefCell::new(Cached::new(&imp.head)?),
            subjective: RefCell::new(Cached::new(&imp.subjective)?),
            session,
            writer,
            stats: Cell::new(SubjectiveStats::default()),
            local_tx: RefCell::new(None),
            local_tx_in_use: Cell::new(false),
            open_sections: Cell::new(0),
            run_effects: Cell::new(false),
            run_guard: RefCell::new(None),
            thread_rows: RefCell::new(Changes::new()),
            published_rows: RefCell::new(Default::default()),
            memory: imp.memory.start_write_session().map_err(memory_error)?,
            memory_reader: imp.memory.start_read_session().map_err(memory_error)?,
            memory_tx: RefCell::new(None),
            memory_hold_started: Cell::new(None),
            socket_owner: Cell::new(false),
            sections: crate::section_stats::ThreadSections::register(),
            hold_started: Cell::new(None),
            hold_detail: Cell::new(Default::default()),
            section_service: Cell::new(0),
        })
    }
    /// This thread is no longer the writer of the node-local root.
    fn hold_ended(&self) {
        if let Some(started) = self.hold_started.take() {
            self.sections
                .held(started.elapsed(), self.hold_detail.take());
        }
    }
    /// A part of the hold in progress, if there is one.
    fn hold_part(&self, f: impl FnOnce(&mut crate::section_stats::HoldDetail)) {
        if self.hold_started.get().is_some() {
            let mut detail = self.hold_detail.get();
            f(&mut detail);
            self.hold_detail.set(detail);
        }
    }
    fn count(&self, f: impl FnOnce(&mut SubjectiveStats)) {
        let mut stats = self.stats.get();
        f(&mut stats);
        self.stats.set(stats);
    }
}

impl SharedDatabaseImpl {
    fn open(
        dir: &Path,
        config: &storage::DatabaseConfig,
        target_mode: storage::OpenMode,
    ) -> Result<Self> {
        // The largest object is 16 MiB
        // Each file must be at least double this
        const MIN_SIZE: u64 = 32 * 1024 * 1024;
        if config.hot_bytes < MIN_SIZE
            || config.warm_bytes < MIN_SIZE
            || config.cool_bytes < MIN_SIZE
            || config.cold_bytes < MIN_SIZE
        {
            return fail("Requested database size is too small");
        }
        let mut native_directory = dir.to_path_buf();
        if target_mode != storage::OpenMode::Temporary {
            // The node directory also owns configuration, logs and secrets.
            // Keep the strictly identified native store in its own namespace.
            // Never silently start a fresh chain over a prior storage layout.
            for marker in ["db", "psibase-storage-format", "roots", "segs"] {
                if dir.join(marker).exists() {
                    return fail(
                        "Database uses a previous storage layout; use a fresh chain directory",
                    );
                }
            }
            native_directory.push("state");
        }
        let trie = storage::Database::open(&native_directory, config, target_mode)?;
        let s = trie.start_write_session();
        let top_root = s.get_top_root()?;
        // The head is the entry of the block the head's key names. A store
        // with no head has no such key.
        let head = match s.get(&top_root, &layout::HEAD_KEY)? {
            Some(id) => {
                let Ok(id) = Checksum256::try_from(&id[..]) else {
                    return fail("the head of the fork database is not a block id");
                };
                match load_revision(&s, &top_root, &id)? {
                    Some(head) => head,
                    None => return fail("the head block has no entry in the fork database"),
                }
            }
            None => Revision::default(),
        };
        // The head cache: a copy, set again at every open.
        if !trie.read_only() {
            s.set_head_cache(&head.trees[OBJECTIVE_TREE])?;
        }

        // Persistent subjective state is the store's local root: it is
        // published without flushing and without touching the fork
        // database.
        let subjective: IndependentRevision = s.get_local_root();
        Ok(SharedDatabaseImpl {
            trie,
            head: Arc::new(Published::new(Arc::new(head))),
            subjective: Arc::new(Published::new(subjective)),
            memory: memory::MemDatabase::new(NUM_MEMORY_DATABASES as u32),
        })
    }

    fn owns(&self, session: &Writer) -> Result<()> {
        check(
            self.trie.owns(session),
            "writer belongs to another database view",
        )
    }

    /// Moves the head to the block `r` is the state of: its entry and the
    /// head's key in one publication of the fork database, at the store's
    /// sync level. (The entry is written here whether or not it was stored
    /// before: the head never names a block without one.)
    ///
    /// `before` (state deltas): the state the block was produced on and
    /// its delta reference, kept until the head moves again; `None`
    /// removes what was kept.
    ///
    /// `delta` (state deltas): what names the delta of the block, written
    /// as a part of its entry in the same publication; `None` leaves what
    /// the entry has.
    fn set_head(
        &self,
        session: &Writer,
        r: ConstRevisionPtr,
        before: Option<(&Revision, Option<psibase::StateDeltaRef>)>,
        delta: Option<&psibase::StateDeltaRef>,
    ) -> Result<()> {
        self.owns(session)?;
        let Some(block_id) = r.block_id else {
            return fail("setHead needs the revision of a block");
        };
        // One transaction of the fork database on this thread's session,
        // edited from the tree that is committed when it opens.
        session.edit_top_root(true, |top| {
            link_entry(session, top, &block_id, &r)?;
            if let Some(delta) = delta {
                session.upsert(
                    top,
                    &layout::block_part_key(&block_id, BlockPart::DeltaRef),
                    &delta_ref_bytes(delta),
                )?;
            }
            match before {
                Some((before, previous)) => {
                    link_revision_parts(session, top, before, layout::before_head_part_key)?;
                    let key = layout::before_head_part_key(BlockPart::DeltaRef);
                    if let Some(previous) = previous {
                        session.upsert(top, &key, &delta_ref_bytes(&previous))?;
                    } else {
                        session.remove(top, &key)?;
                    }
                }
                None => {
                    if session.get_into(
                        &*top,
                        &layout::before_head_part_key(BlockPart::Objective),
                        None,
                        None,
                    )? {
                        session.remove_range(
                            top,
                            &layout::BEFORE_HEAD_BEGIN,
                            &layout::BEFORE_HEAD_END,
                        )?;
                    }
                }
            }
            Ok::<(), Error>(session.upsert(top, &layout::HEAD_KEY, &block_id[..])?)
        })?;
        session.set_head_cache(&r.trees[OBJECTIVE_TREE])?;
        self.head.publish(r);
        Ok(())
    }

    /// Appends a block to the fork database: its entry is the trees of its
    /// state, each linked whole. Committed without a flush; the head has
    /// not moved.
    fn write_revision(&self, session: &Writer, block_id: &Checksum256, r: &Revision) -> Result<()> {
        self.owns(session)?;
        session.edit_top_root(false, |top| link_entry(session, top, block_id, r))
    }

    /// State deltas: writes what names the delta of `block_id` to the
    /// block's entry, if the fork database has that entry (a block whose
    /// state is not stored has none, and nothing is written). Committed
    /// without a flush, as [`Self::write_revision`].
    fn set_delta_reference(
        &self,
        session: &Writer,
        block_id: &Checksum256,
        delta: &psibase::StateDeltaRef,
    ) -> Result<bool> {
        self.owns(session)?;
        if !session.get_into(
            &session.get_top_root()?,
            &layout::block_part_key(block_id, BlockPart::Objective),
            None,
            None,
        )? {
            return Ok(false);
        }
        session.edit_top_root(false, |top| {
            Ok::<(), Error>(session.upsert(
                top,
                &layout::block_part_key(block_id, BlockPart::DeltaRef),
                &delta_ref_bytes(delta),
            )?)
        })?;
        Ok(true)
    }

    /// What names the delta of `block_id`, from the block's entry.
    fn get_delta_reference(
        &self,
        session: &Writer,
        block_id: &Checksum256,
    ) -> Result<Option<psibase::StateDeltaRef>> {
        self.owns(session)?;
        load_delta_reference(
            session,
            &session.get_top_root()?,
            &layout::block_part_key(block_id, BlockPart::DeltaRef),
        )
    }

    /// Publishes the node-local databases and gives up the node-local
    /// root: `held` is the caller's hold on it, `previous` what is published
    /// now (nobody else can have published since the hold began). The
    /// persistent ones are committed to the root in the engine's
    /// transaction, when one of them changed. `memory`: the caller's
    /// transactions on the memory databases, committed with it: applied
    /// while the root is still held, and taken back if the store refuses
    /// the commit. Independent of the top root.
    fn publish_subjective(
        &self,
        session: &Writer,
        held: storage::LocalTransaction,
        previous: &IndependentRevision,
        proposed: IndependentRevision,
        memory: Option<MemoryTransactions>,
    ) -> Result<()> {
        if proposed.ptr_eq(previous) {
            // Nothing for the store: the root is given up as it was.
            if let Some(memory) = memory {
                for tx in memory {
                    tx.commit().map_err(memory_error)?;
                }
            }
            drop(held);
            return Ok(());
        }
        // The node-local root is the tree itself.
        let local = proposed.clone();
        // Published before the root is given up: the next writer starts
        // from this. If the store then refuses the commit, what was
        // published before is published again.
        let applied = memory.map(|memory| memory.map(MemTransaction::commit_held));
        self.subjective.publish(proposed);
        if let Err(e) = session.commit_local(held, local) {
            self.subjective.publish(previous.clone());
            if let Some(applied) = applied {
                for tx in applied {
                    tx.revert();
                }
            }
            return Err(e.into());
        }
        Ok(())
    }
}

/// C++ `SharedDatabase`: the store of one node: the head, the revisions by
/// block id, the published node-local databases, the callbacks. A handle:
/// copies are the same database.
///
/// One thread's handle (module documentation, "Threads"): copies stay on the
/// thread; another thread attaches through a [`SharedDatabaseRef`].
#[derive(Clone)]
pub struct SharedDatabase {
    imp: Arc<SharedDatabaseImpl>,
    local: Rc<Local>,
}

/// What crosses threads of a [`SharedDatabase`]: `Send + Sync + Clone`.
/// [`SharedDatabaseRef::attach`] makes the handle of the thread that calls
/// it.
#[derive(Clone)]
pub struct SharedDatabaseRef {
    imp: Arc<SharedDatabaseImpl>,
}

impl SharedDatabaseRef {
    /// The calling thread's handle: a storage session with a reader of its
    /// own, and this thread's readers of the head and of the node-local
    /// databases. It reads; every write through it is refused. Make one per
    /// thread and keep it (it takes a session of the store and a reader slot
    /// of each published value).
    pub fn attach(&self) -> Result<SharedDatabase> {
        let session = self.imp.trie.start_thread_session()?;
        Ok(SharedDatabase {
            local: Rc::new(Local::new(&self.imp, session, false)?),
            imp: self.imp.clone(),
        })
    }
    /// The version of the published head: it changes when a head is
    /// published (one load; any thread).
    pub fn head_version(&self) -> u64 {
        self.imp.head.version()
    }
}

const _: fn() = || {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<SharedDatabaseRef>();
    send_sync::<Revision>();
    send_sync::<ConstRevisionPtr>();
};

/// One row of a batch for [`SharedDatabase::kv_write_subjective`].
pub struct SubjectiveWrite {
    pub key: Vec<u8>,
    /// `None`: remove
    pub value: Option<Vec<u8>>,
}

impl SharedDatabase {
    /// C++ `SharedDatabase(dir, config, mode)`. The store is in `dir/state`
    /// (in a new directory under `dir` for [`storage::OpenMode::Temporary`]).
    /// Opens the database at `dir`. One that holds a join by deltas that
    /// did not finish is refused
    /// ([`crate::state_deltas::JOIN_UNFINISHED`]): only the join opens
    /// it ([`SharedDatabase::open_to_join`]).
    pub fn open(
        dir: &Path,
        config: &storage::DatabaseConfig,
        mode: storage::OpenMode,
    ) -> Result<Self> {
        if crate::state_deltas::join_is_unfinished(dir) {
            return Err(Error::Message(
                crate::state_deltas::JOIN_UNFINISHED.to_string(),
            ));
        }
        Self::open_to_join(dir, config, mode)
    }

    /// [`SharedDatabase::open`] for a join by deltas, which begins or
    /// continues on a database that holds an unfinished one.
    pub fn open_to_join(
        dir: &Path,
        config: &storage::DatabaseConfig,
        mode: storage::OpenMode,
    ) -> Result<Self> {
        let imp = Arc::new(SharedDatabaseImpl::open(dir, config, mode)?);
        let session = imp.trie.start_write_session();
        Ok(SharedDatabase {
            local: Rc::new(Local::new(&imp, session, true)?),
            imp,
        })
    }

    /// What another thread makes its own handle from.
    pub fn share(&self) -> SharedDatabaseRef {
        SharedDatabaseRef {
            imp: self.imp.clone(),
        }
    }
    /// Whether this is the handle of the thread that writes the store.
    pub fn is_writer(&self) -> bool {
        self.local.writer
    }
    /// A run begins on this thread (a request, a row of the run queue):
    /// nothing of it is outside the thread yet.
    pub fn begin_run(&self) {
        self.local.run_effects.set(false);
    }
    /// Whether the run in hand has done something that is visible outside
    /// its thread: a section that published, a direct write, an operation
    /// on a socket of another thread, a connection it opened.
    pub fn run_has_effects(&self) -> bool {
        self.local.run_effects.get()
    }
    /// For a thread that may give a run up and start it again elsewhere
    /// while nothing of it has left the thread (a service thread, whose
    /// runs have a short budget): `guard` is asked before the first thing
    /// of a run that does leave it. It makes the run one that is finished
    /// where it is (the thread's limit for it becomes the request's own)
    /// and answers `true`, or answers `false` because the run was already
    /// stopped; then the thing is not done and fails with [`RUN_STOPPED`].
    pub fn set_run_guard(&self, guard: Option<Rc<dyn Fn() -> bool>>) {
        *self.local.run_guard.borrow_mut() = guard;
    }
    /// The run in hand is about to do something that is visible outside
    /// its thread. Called before every such thing; the first call of a run
    /// asks the thread's guard, if it has one.
    pub fn commit_run(&self) -> Result<()> {
        if self.local.run_effects.get() {
            return Ok(());
        }
        let guard = self.local.run_guard.borrow().clone();
        if let Some(guard) = guard {
            if !guard() {
                return fail(RUN_STOPPED);
            }
        }
        self.local.run_effects.set(true);
        Ok(())
    }
    /// Whether a section of this thread that can publish is open.
    pub fn in_section(&self) -> bool {
        self.local.open_sections.get() != 0
    }
    /// This thread's socket set holds the node's long-lived sockets (the
    /// requests whose reply is deferred, WebSockets, outgoing requests,
    /// peer connections): the rows of its sockets are written to
    /// `nativeSession` like any row, and a WebSocket of it may become a
    /// peer connection. The thread that owns the store is that thread
    /// unless another says so here (the node binary: the thread that
    /// serves HTTP, so that the thread that executes blocks runs nothing
    /// for a request; gofractally/psibase#2277).
    pub fn set_socket_owner(&self) {
        self.local.socket_owner.set(true);
    }
    fn keeps_socket_rows(&self) -> bool {
        !self.local.writer && !self.local.socket_owner.get()
    }
    /// The service whose `checkoutSubjective` follows (for the count of
    /// sections by service, `section_stats.rs`). Native code says nothing.
    pub fn note_section_service(&self, service: u64) {
        self.local.section_service.set(service);
    }
    /// This thread loaded or compiled a module for `time` (for the
    /// measurements of the holds of the node-local root: nothing slow is
    /// to run while a thread is the root's writer).
    pub fn note_module_load(&self, time: std::time::Duration) {
        self.local.hold_part(|d| {
            d.module_ns += time.as_nanos() as u64;
            d.module_loads += 1;
        });
    }
    /// This thread made an instance of a module in `time`.
    pub fn note_instantiation(&self, time: std::time::Duration) {
        self.local.hold_part(|d| {
            d.instantiate_ns += time.as_nanos() as u64;
            d.instantiations += 1;
        });
    }
    /// Drops one of this thread's own rows (the row of the socket of a run
    /// that was given up before anything of it left the thread).
    pub fn drop_thread_row(&self, key: &[u8]) {
        self.local.thread_rows.borrow_mut().remove(key);
    }
    /// One of this thread's own rows (the row of a socket that outlives the
    /// run that made it) is written to `nativeSession`, where every thread
    /// reads it, and is written there from now on.
    pub fn publish_thread_row(&self, writer: &Writer, key: &[u8]) -> Result<()> {
        let row = self.local.thread_rows.borrow_mut().remove(key);
        let Some(Some(value)) = row else {
            return Ok(());
        };
        self.local.published_rows.borrow_mut().insert(key.to_vec());
        self.kv_put_subjective(writer, DbId::NativeSession, key, &value)
    }

    // ---- the memory databases (`session`, `nativeSession`) ----

    /// This thread becomes the writer of the memory databases (it waits
    /// while another thread is), unless it is already.
    fn memory_begin(&self) -> Result<()> {
        if self.local.memory_tx.borrow().is_some() {
            return Ok(());
        }
        let asked = std::time::Instant::now();
        let first = self
            .local
            .memory
            .start_transaction(0)
            .map_err(memory_error)?;
        let second = self
            .local
            .memory
            .start_transaction(1)
            .map_err(memory_error)?;
        let now = std::time::Instant::now();
        self.local
            .hold_part(|d| d.memory_wait_ns += (now - asked).as_nanos() as u64);
        self.local.sections.memory_waited(now - asked);
        self.local.memory_hold_started.set(Some(now));
        *self.local.memory_tx.borrow_mut() = Some([first, second]);
        Ok(())
    }
    fn memory_hold_ended(&self) {
        if let Some(started) = self.local.memory_hold_started.take() {
            self.local.sections.memory_held(started.elapsed());
        }
    }
    /// Takes this thread's transactions on the memory databases: the
    /// caller commits or drops them.
    fn memory_take(&self) -> Option<MemoryTransactions> {
        self.local.memory_tx.borrow_mut().take()
    }
    /// Ends this thread's transactions on the memory databases, if it has
    /// any. `publish`: their changes are published; otherwise dropped.
    /// Whether anything was published.
    fn memory_end(&self, publish: bool) -> Result<bool> {
        let Some(memory) = self.memory_take() else {
            return Ok(false);
        };
        let mut published = false;
        if publish {
            published = memory.iter().any(|tx| !tx.is_clean());
            let started = std::time::Instant::now();
            for tx in memory {
                tx.commit().map_err(memory_error)?;
            }
            if published {
                self.local.sections.memory_applied(started.elapsed());
            }
        }
        self.memory_hold_ended();
        Ok(published)
    }
    /// Where this thread's transactions on the memory databases are, if it
    /// has any.
    fn memory_marks(&self) -> Option<MemoryMarks> {
        self.local
            .memory_tx
            .borrow()
            .as_ref()
            .map(|txs| std::array::from_fn(|i| txs[i].mark()))
    }
    /// The changes of this thread's transactions as they were at `marks`
    /// (`None`: before the transactions began).
    fn memory_rollback(&self, marks: Option<MemoryMarks>) {
        if let Some(txs) = &mut *self.local.memory_tx.borrow_mut() {
            let marks = marks.unwrap_or_default();
            for (tx, mark) in txs.iter_mut().zip(marks) {
                tx.rollback(mark);
            }
        }
    }
    /// A section of this thread is abandoned: `base` is where the thread's
    /// transactions were when it opened. They are dropped if the section
    /// began them.
    fn memory_abandon(&self, base: Option<MemoryMarks>) {
        match base {
            Some(_) => self.memory_rollback(base),
            None => {
                drop(self.memory_take());
                self.memory_hold_ended();
            }
        }
    }
    /// One read of a memory database as this thread sees it: what is
    /// published, through the changes of the thread's transaction if it has
    /// one, and, for `nativeSession`, the thread's own rows.
    fn memory_view<R>(&self, db: DbId, f: impl FnOnce(&Map, &[&Changes]) -> R) -> R {
        let index = memory_index(db);
        let rows = self.local.thread_rows.borrow();
        let rows = (db == DbId::NativeSession && !rows.is_empty()).then_some(&*rows);
        match &*self.local.memory_tx.borrow() {
            Some(txs) => txs[index].view(|base, changes| match rows {
                Some(rows) => f(base, &[rows, changes]),
                None => f(base, &[changes]),
            }),
            None => self
                .local
                .memory_reader
                .view(index as u32, |base| match rows {
                    Some(rows) => f(base, &[rows]),
                    None => f(base, &[]),
                })
                .expect("the root exists"),
        }
    }
    /// One read of a memory database as native code sees it: what is
    /// published (and, for `nativeSession`, the thread's own rows), never
    /// the changes of a section this thread has open.
    fn memory_published<R>(&self, db: DbId, f: impl FnOnce(&Map, &[&Changes]) -> R) -> R {
        let rows = self.local.thread_rows.borrow();
        let rows = (db == DbId::NativeSession && !rows.is_empty()).then_some(&*rows);
        self.local
            .memory_reader
            .view(memory_index(db) as u32, |base| match rows {
                Some(rows) => f(base, &[rows]),
                None => f(base, &[]),
            })
            .expect("the root exists")
    }
    /// One write to this thread's transaction on a memory database (begun
    /// here if need be). `None`: remove.
    fn memory_write(&self, db: DbId, key: &[u8], value: Option<&[u8]>) -> Result<()> {
        self.memory_begin()?;
        let mut txs = self.local.memory_tx.borrow_mut();
        let tx = &mut txs.as_mut().expect("begun above")[memory_index(db)];
        match value {
            Some(value) => tx.upsert(key, value).map_err(memory_error)?,
            None => {
                tx.remove(key).map_err(memory_error)?;
            }
        }
        Ok(())
    }
    /// What this thread did with the node-local databases so far.
    pub fn subjective_stats(&self) -> SubjectiveStats {
        self.local.stats.get()
    }
    /// The version of the published head (one load of a line that only a
    /// publication writes).
    pub fn head_version(&self) -> u64 {
        self.imp.head.version()
    }
    /// Stops holding the head and the node-local databases this thread last
    /// read, so that the publisher can release them: for a thread that is
    /// going to be idle. The next read takes the newest again.
    pub fn release_published(&self) {
        let mut head = self.local.head.borrow_mut();
        head.mine = None;
        head.reader.release();
        let mut subjective = self.local.subjective.borrow_mut();
        subjective.mine = None;
        subjective.reader.release();
    }

    /// C++ `SharedDatabaseImpl::getSubjective(db)`: one of the published
    /// node-local databases, as this thread's copy: the one tree of both
    /// ([`persistent_prefix`]).
    fn get_native_subjective(&self) -> SharedRoot {
        self.with_subjective(|subjective| subjective.clone())
    }
    fn with_subjective<R>(&self, f: impl FnOnce(&IndependentRevision) -> R) -> R {
        let writer = self.local.writer;
        let mut cached = self.local.subjective.borrow_mut();
        let before = cached.reader.seen();
        let value = cached.get(|published| {
            if writer {
                published.clone()
            } else {
                published.unshared()
            }
        });
        let result = f(value);
        if cached.reader.seen() != before {
            self.local.count(|s| s.publications += 1);
        }
        result
    }

    /// Returns a fork of the database.
    /// Warning: this should only be used for temporary databases as the
    /// storage is shared.
    pub fn clone_database(&self) -> SharedDatabase {
        let other = &self.imp;
        // (`session` and `nativeSession` are the clone's own, and empty)
        let subjective = self.get_subjective();
        // (the clone starts from the fork database as it is committed)
        let trie = other
            .trie
            .clone_view()
            .expect("the fork database is read for the clone");
        let session = trie.start_write_session();
        let imp = Arc::new(SharedDatabaseImpl {
            trie,
            head: Arc::new(Published::new(self.get_head())),
            subjective: Arc::new(Published::new(subjective)),
            memory: memory::MemDatabase::new(NUM_MEMORY_DATABASES as u32),
        });
        SharedDatabase {
            // (the C++ copy constructor leaves the callbacks null)
            local: Rc::new(Local::new(&imp, session, true).expect("a new value has no readers")),
            imp,
        }
    }

    /// The root of this database that is no part of the chain: rebuildable
    /// data, kept out of every revision, fork and snapshot.
    pub fn cache_root(&self) -> storage::CacheRoot {
        self.imp.trie.get_cache_root()
    }

    /// The head: the revision last published with [`SharedDatabase::set_head`].
    ///
    /// On any thread: one load to see whether a newer head was published
    /// and, only then, taking it. What is returned is this thread's own
    /// handle of the revision: copying and dropping it, and reading through
    /// it, write no memory another thread writes. (On the writer's thread it
    /// is the very `Arc` that was published.)
    pub fn get_head(&self) -> ConstRevisionPtr {
        let writer = self.local.writer;
        let mut cached = self.local.head.borrow_mut();
        let before = cached.reader.seen();
        let head = cached
            .get(|published| {
                if writer {
                    published.clone()
                } else {
                    Arc::new(published.unshared())
                }
            })
            .clone();
        if cached.reader.seen() != before {
            self.local.count(|s| s.publications += 1);
        }
        head
    }
    pub fn empty_revision(&self) -> ConstRevisionPtr {
        Arc::new(Revision::default())
    }
    /// The storage session of this thread: the store's writer on the thread
    /// that opened it; on any other, a session that reads and refuses to
    /// write.
    pub fn create_writer(&self) -> WriterPtr {
        self.local.session.clone()
    }
    /// A writer of this thread's own trees (`storage::OwnedWriter`), through
    /// the engine session of this thread's handle: no new session is made
    /// for it. See [`Database::set_owned_writer`].
    pub fn create_owned_writer(&self) -> Result<Rc<storage::OwnedWriter>> {
        Ok(Rc::new(self.local.session.owned_writer()?))
    }
    pub fn set_head(&self, writer: &Writer, revision: ConstRevisionPtr) -> Result<()> {
        self.imp.set_head(writer, revision, None, None)
    }
    /// State deltas: [`Self::set_head`], and what names the delta of the
    /// block is written to its entry in the same publication.
    pub fn set_head_with_delta(
        &self,
        writer: &Writer,
        revision: ConstRevisionPtr,
        delta: &psibase::StateDeltaRef,
    ) -> Result<()> {
        self.imp.set_head(writer, revision, None, Some(delta))
    }
    /// State deltas: what names the delta of `block_id` is written to the
    /// block's entry, if it has one (`false`: it has none). Not flushed:
    /// it is durable with the next publication that is.
    pub fn set_delta_reference(
        &self,
        writer: &Writer,
        block_id: &Checksum256,
        delta: &psibase::StateDeltaRef,
    ) -> Result<bool> {
        self.imp.set_delta_reference(writer, block_id, delta)
    }
    /// State deltas: what names the delta of `block_id`, from the block's
    /// entry in the fork database.
    pub fn get_delta_reference(
        &self,
        writer: &Writer,
        block_id: &Checksum256,
    ) -> Result<Option<psibase::StateDeltaRef>> {
        self.imp.get_delta_reference(writer, block_id)
    }
    /// State deltas: [`Self::set_head`] for a block this node produced on
    /// the state `before`. Keep the parent's state and the delta reference
    /// established at block start together, even if its entry is pruned.
    pub fn set_head_produced(
        &self,
        writer: &Writer,
        revision: ConstRevisionPtr,
        before: &Revision,
        previous: Option<psibase::StateDeltaRef>,
    ) -> Result<()> {
        self.imp
            .set_head(writer, revision, Some((before, previous)), None)
    }
    /// The state the head was produced on, if the head is a block this
    /// node produced. `block_id`: the block it is the state of, which the
    /// head's header names (the caller checks the state against it).
    pub fn get_before_head(
        &self,
        writer: &Writer,
        block_id: &Checksum256,
    ) -> Result<Option<(ConstRevisionPtr, Option<psibase::StateDeltaRef>)>> {
        self.imp.owns(writer)?;
        let top = writer.get_top_root()?;
        let Some(revision) =
            load_revision_parts(writer, &top, block_id, layout::before_head_part_key)?
        else {
            return Ok(None);
        };
        let previous = load_delta_reference(
            writer,
            &top,
            &layout::before_head_part_key(BlockPart::DeltaRef),
        )?;
        Ok(Some((Arc::new(revision), previous)))
    }
    /// Stores `revision` under `block_id`, as the session that made it
    /// would have (`Session::write_revision`): for a revision that was
    /// finished without being stored (`OwnedSession::finish_revision`).
    pub fn write_revision(
        &self,
        writer: &Writer,
        block_id: &Checksum256,
        revision: &Revision,
    ) -> Result<()> {
        self.imp.write_revision(writer, block_id, revision)
    }
    /// The revision stored for `block_id`, if there is one.
    pub fn get_revision(
        &self,
        writer: &Writer,
        block_id: &Checksum256,
    ) -> Result<Option<ConstRevisionPtr>> {
        self.imp.owns(writer)?;
        Ok(load_revision(writer, &writer.get_top_root()?, block_id)?.map(Arc::new))
    }

    /// Rust only (`psinode::truncate_block_log`): the block ids a revision
    /// is stored for, in key order (so by height).
    pub fn stored_revision_ids(&self, writer: &Writer) -> Result<Vec<Checksum256>> {
        self.imp.owns(writer)?;
        let top_root = writer.get_top_root()?;
        // An entry of the fork database is a block id and a part; a block
        // whose state is stored has the objective part.
        let mut key = layout::BLOCKS_BEGIN.to_vec();
        let (mut found, mut ids) = (Vec::new(), Vec::new());
        while writer.get_greater_equal(&top_root, &key, 0, Some(&mut found), None, None)? {
            if found.len() != 2 + layout::ID_LEN || found[0] != layout::BLOCK_TAG {
                break;
            }
            let id: Checksum256 = found[1..=layout::ID_LEN].try_into().expect("checked");
            if writer.get_into(
                &top_root,
                &layout::block_part_key(&id, layout::BlockPart::Objective),
                None,
                None,
            )? {
                ids.push(id);
            }
            key = storage::prefix_end(&layout::block_prefix(&id));
        }
        Ok(ids)
    }

    /// Rust only, for the test that holds the fork database's keys to
    /// `doc/consensus/vectors/state-delta-reference.json`: every key of
    /// the fork database's root in key order, each with its value if the
    /// value is bytes (`None`: a tree is linked there).
    #[doc(hidden)]
    pub fn fork_database_keys(&self, writer: &Writer) -> Result<Vec<(Vec<u8>, Option<Vec<u8>>)>> {
        self.imp.owns(writer)?;
        let top_root = writer.get_top_root()?;
        let (mut key, mut found, mut out) = (Vec::new(), Vec::new(), Vec::new());
        while writer.get_greater_equal(&top_root, &key, 0, Some(&mut found), None, None)? {
            let value = match writer.get_tree(&top_root, &found) {
                Ok(Some(_)) => None,
                _ => writer.get(&top_root, &found)?,
            };
            out.push((found.clone(), value));
            key.clone_from(&found);
            key.push(0);
        }
        Ok(out)
    }

    /// Relies on block ids sorting by height (their first four bytes are the
    /// block number, big-endian).
    pub fn remove_revisions(&self, writer: &Writer, irreversible: &Checksum256) -> Result<()> {
        self.remove_revisions_keeping(writer, irreversible, &|_| false)
    }

    /// Rust only: [`Self::remove_revisions`], but a revision above
    /// `irreversible` that `keep` names stays though the revision it builds
    /// on is not stored. That rule finds the forks that died; after a
    /// catch-up (`fork_db`), a block of the one chain also builds on a block
    /// whose state was never stored, and the caller knows which those are.
    pub fn remove_revisions_keeping(
        &self,
        writer: &Writer,
        irreversible: &Checksum256,
        keep: &dyn Fn(&Checksum256) -> bool,
    ) -> Result<()> {
        let imp = &self.imp;
        imp.owns(writer)?;
        let local = self.get_native_subjective();
        // (pruning is not the head's publication: no flush)
        writer.edit_top_root(false, |proposed| {
            // The head's entry stays whatever the rules below say: the head's
            // key names it.
            let head = writer.get(&*proposed, &layout::HEAD_KEY)?;
            let is_head = |id: &Checksum256| head.as_deref() == Some(&id[..]);
            let entry_key =
                |key: &[u8]| key.len() == 2 + layout::ID_LEN && key[0] == layout::BLOCK_TAG;
            let remove_entry = |proposed: &mut SharedRoot, id: &Checksum256| {
                let prefix = layout::block_prefix(id);
                writer.remove_range(proposed, &prefix, &storage::prefix_end(&prefix))
            };
            let mut key = layout::BLOCKS_BEGIN.to_vec();
            let mut found = Vec::new();
            let mut has_irreversible = false;

            // Remove everything with a blockNum <= irreversible's, except
            // irreversible and saved snapshots.
            while writer.get_greater_equal(&*proposed, &key, 0, Some(&mut found), None, None)? {
                key.clone_from(&found);
                if !entry_key(&key) || key[1..5] > irreversible[..4] {
                    break;
                }
                let id: Checksum256 = key[1..=layout::ID_LEN].try_into().expect("checked");
                if id == *irreversible {
                    has_irreversible = true;
                } else if !is_head(&id) {
                    let snapshot = placed(
                        persistent_prefix(DbId::NativeSubjective),
                        &psio::to_key(&snapshot_key(&id)),
                    );
                    if !writer.get_into(&local, &snapshot, None, None)? {
                        remove_entry(proposed, &id)?;
                    }
                }
                // The next block
                key = storage::prefix_end(&layout::block_prefix(&id));
            }

            if has_irreversible {
                // Remove everything with a blockNum > irreversible's which builds
                // on a block no longer present.
                let sk = placed(DbId::Native as u32 as u8, &psio::to_key(&status_key()));
                while writer.get_greater_equal(&*proposed, &key, 0, Some(&mut found), None, None)? {
                    key.clone_from(&found);
                    if !entry_key(&key) {
                        break;
                    }
                    let id: Checksum256 = key[1..=layout::ID_LEN].try_into().expect("checked");
                    let Some(objective) = writer.get_tree(
                        &*proposed,
                        &layout::block_part_key(&id, BlockPart::Objective),
                    )?
                    else {
                        return fail("a block of the fork database has no objective state");
                    };
                    let Some(status_bytes) = writer.get(&objective, &sk)? else {
                        // (Rust only.) An empty state is the state of no chain's
                        // block: a fork database whose blocks are not executed
                        // (`ForkDb::new_for_test`) has such heads, and since the
                        // head is an entry they are stored. There is no block
                        // before it to look for: it goes, unless it is the head.
                        if writer.is_empty(&objective, &[], &[])? {
                            if !keep(&id) && !is_head(&id) {
                                remove_entry(proposed, &id)?;
                            }
                            key = storage::prefix_end(&layout::block_prefix(&id));
                            continue;
                        }
                        return fail("Status row missing in fork");
                    };
                    // (C++: psio::trusted; a row that does not decode is an error here)
                    let status: StatusRow = psio::from_pssz(&status_bytes)
                        .map_err(|e| Error::Message(format!("Status row in fork: {e}")))?;
                    let Some(head) = &status.head else {
                        return fail("Status row is missing head information in fork");
                    };
                    if !keep(&id)
                        && !is_head(&id)
                        && !writer.get_into(
                            &*proposed,
                            &layout::block_part_key(&head.header.previous, BlockPart::Objective),
                            None,
                            None,
                        )?
                    {
                        remove_entry(proposed, &id)?;
                    }
                    key = storage::prefix_end(&layout::block_prefix(&id));
                }
            }

            Ok(())
        })
    }

    /// One row of a node-local database, written by native code outside any
    /// section: the write lock is taken for the one row.
    pub fn kv_put_subjective(
        &self,
        writer: &Writer,
        db: DbId,
        key: &[u8],
        value: &[u8],
    ) -> Result<()> {
        self.kv_write_subjective(
            writer,
            db,
            &[SubjectiveWrite {
                key: key.to_vec(),
                value: Some(value.to_vec()),
            }],
        )
    }
    pub fn kv_remove_subjective(&self, writer: &Writer, db: DbId, key: &[u8]) -> Result<()> {
        self.kv_write_subjective(
            writer,
            db,
            &[SubjectiveWrite {
                key: key.to_vec(),
                value: None,
            }],
        )
    }
    /// One row of a node-local database as native code reads it: what is
    /// published, whether or not a section of this thread is open and
    /// whatever that section has written (C++
    /// `SharedDatabase::kvGetSubjective`, `usePsitri.cpp`: it reads the
    /// published roots; a section's changes are in the `Database` that
    /// opened it and nowhere else until its commit).
    pub fn kv_get_subjective(
        &self,
        reader: &Writer,
        db: DbId,
        key: &[u8],
    ) -> Result<Option<Vec<u8>>> {
        self.imp.owns(reader)?;
        if is_memory(db) {
            accounting::check()?;
            return Ok(self.memory_published(db, |base, layers| {
                memory::get(base, layers, key).map(<[u8]>::to_vec)
            }));
        }
        let root = self.get_native_subjective();
        Ok(reader.get(&root, &placed(persistent_prefix(db), key))?)
    }
    /// The first row of a persistent node-local database or of one of the
    /// node's record databases whose key is `>= key`, from the current
    /// published state.
    pub fn kv_greater_equal_subjective(
        &self,
        reader: &Writer,
        db: DbId,
        key: &[u8],
    ) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
        self.imp.owns(reader)?;
        check(
            is_persistent(db) || is_node_record(db),
            "not a database of the store",
        )?;
        let root = self.get_native_subjective();
        let prefix = persistent_prefix(db);
        let (mut found, mut value) = (Vec::new(), Vec::new());
        if reader.get_greater_equal(
            &root,
            &placed(prefix, key),
            0,
            Some(&mut found),
            Some(&mut value),
            None,
        )? && found.first() == Some(&prefix)
        {
            found.remove(0);
            return Ok(Some((found, value)));
        }
        Ok(None)
    }
    /// Several puts and removes of native rows published together: the write
    /// lock of the node-local databases is taken once for the whole batch.
    /// Like the other direct writes it must not be called inside a section.
    pub fn kv_write_subjective(
        &self,
        writer: &Writer,
        db: DbId,
        writes: &[SubjectiveWrite],
    ) -> Result<()> {
        let imp = &self.imp;
        imp.owns(writer)?;
        check(
            is_independent(db) || is_node_record(db),
            "not a node-local database",
        )?;
        if writes.is_empty() {
            return Ok(());
        }
        let socket_prefix = psio::to_key(&psibase::socket_prefix());
        if self.keeps_socket_rows()
            && db == DbId::NativeSession
            && writes.iter().all(|w| w.key.starts_with(&socket_prefix))
            && !writes
                .iter()
                .any(|w| self.local.published_rows.borrow().contains(&w.key))
        {
            // A thread that is not the node thread: the rows of its own
            // sockets stay in the thread (nobody else can name them).
            let mut rows = self.local.thread_rows.borrow_mut();
            for w in writes {
                match &w.value {
                    Some(value) => {
                        rows.insert(w.key.clone(), Some(value.clone()));
                    }
                    None => {
                        rows.remove(&w.key);
                    }
                }
            }
            return Ok(());
        }
        writer.require_writable()?;
        if self.local.open_sections.get() != 0 {
            return fail(WRITTEN_INSIDE_A_SECTION);
        }
        // Visible to every thread from here.
        self.commit_run()?;
        if db == DbId::NativeSession {
            // A row that was published and is removed is no row of this
            // thread any more.
            let mut published = self.local.published_rows.borrow_mut();
            if !published.is_empty() {
                for w in writes.iter().filter(|w| w.value.is_none()) {
                    published.remove(&w.key);
                }
            }
        }
        if is_memory(db) {
            // The one batch is a transaction of the memory databases.
            accounting::check()?;
            self.local.count(|s| s.direct_writes += 1);
            let written = writes
                .iter()
                .try_for_each(|w| self.memory_write(db, &w.key, w.value.as_deref()));
            return match written {
                Ok(()) => self.memory_end(true).map(|_| ()),
                Err(e) => {
                    let _ = self.memory_end(false);
                    Err(e)
                }
            };
        }
        self.lock_subjective(writer)?;
        self.local.count(|s| s.direct_writes += 1);
        let result = (|| {
            let mut proposed = self.get_subjective();
            let root = &mut proposed;
            for w in writes {
                let key = placed(persistent_prefix(db), &w.key);
                match &w.value {
                    Some(value) => writer.upsert(root, &key, value)?,
                    None => writer.remove(root, &key)?,
                }
            }
            self.publish_locked(writer, proposed)
        })();
        self.unlock_subjective();
        result
    }
    /// Every row whose key starts with `prefix`, in key order, from the
    /// current published state.
    pub fn kv_scan_subjective(
        &self,
        reader: &Writer,
        db: DbId,
        prefix: &[u8],
        mut f: impl FnMut(&[u8], &[u8]),
    ) -> Result<()> {
        self.imp.owns(reader)?;
        if is_memory(db) {
            // One row for each operation: `f` may read the database.
            let mut key = prefix.to_vec();
            loop {
                accounting::check()?;
                let row = self.memory_published(db, |base, layers| {
                    memory::seek(base, layers, &key, Seek::Lower(0))
                        .map(|(k, v)| (k.to_vec(), v.to_vec()))
                });
                let Some((found, value)) = row else { break };
                if !found.starts_with(prefix) {
                    break;
                }
                f(&found, &value);
                key = found;
                key.push(0);
            }
            return Ok(());
        }
        let root = self.get_native_subjective();
        let prefix = &placed(persistent_prefix(db), prefix)[..];
        let mut key = prefix.to_vec();
        let (mut found, mut value) = (Vec::new(), Vec::new());
        while reader.get_greater_equal(&root, &key, 0, Some(&mut found), Some(&mut value), None)? {
            if !found.starts_with(prefix) {
                break;
            }
            f(&found[1..], &value);
            // The next key in order
            key.clone_from(&found);
            key.push(0);
        }
        Ok(())
    }

    /// The published node-local databases, as this thread's copy.
    pub fn get_subjective(&self) -> IndependentRevision {
        self.with_subjective(|subjective| subjective.clone())
    }
    /// This thread becomes the writer of the node-local databases, for a
    /// section ([`Database::checkout_subjective`] ... `commit_subjective`)
    /// or a direct write: it waits while another thread is (the engine's
    /// transaction on the node-local root, through `writer`, this thread's
    /// own session).
    pub fn lock_subjective(&self, writer: &Writer) -> Result<()> {
        self.imp.owns(writer)?;
        if self.local.local_tx.borrow().is_some() {
            // (a section or a direct write of this thread has it)
            return fail(WRITTEN_INSIDE_A_SECTION);
        }
        let asked = std::time::Instant::now();
        match writer.begin_local()? {
            Some(held) => {
                let now = std::time::Instant::now();
                self.local.sections.waited(now - asked);
                self.local.hold_started.set(Some(now));
                self.local
                    .hold_detail
                    .set(crate::section_stats::HoldDetail {
                        service: self.local.section_service.get(),
                        ..Default::default()
                    });
                *self.local.local_tx.borrow_mut() = Some(held);
                self.local.local_tx_in_use.set(true);
                Ok(())
            }
            None => fail(WRITTEN_INSIDE_A_SECTION),
        }
    }
    /// Gives the node-local root up without publishing (nothing, if this
    /// thread does not hold it).
    pub fn unlock_subjective(&self) {
        self.local.local_tx_in_use.set(false);
        let held = self.local.local_tx.borrow_mut().take();
        drop(held);
        self.local.hold_ended();
    }
    /// While this thread is the writer: publication of `updated`, built on
    /// what was published last. The root is given up.
    fn publish_locked(&self, writer: &Writer, updated: IndependentRevision) -> Result<()> {
        self.local.local_tx_in_use.set(false);
        let Some(held) = self.local.local_tx.borrow_mut().take() else {
            return fail("the node-local databases are published by their writer");
        };
        let previous = self.get_subjective();
        let memory = self.memory_take();
        let began = std::time::Instant::now();
        let published = self
            .imp
            .publish_subjective(writer, held, &previous, updated, memory);
        self.local
            .hold_part(|d| d.commit_ns += began.elapsed().as_nanos() as u64);
        self.memory_hold_ended();
        self.local.hold_ended();
        published
    }
    /// While this thread is the writer: publication of what a section
    /// built on what was published last. The root is given up.
    pub fn publish_subjective(&self, writer: &Writer, updated: IndependentRevision) -> Result<()> {
        self.imp.owns(writer)?;
        self.publish_locked(writer, updated)?;
        self.local.count(|s| s.published_sections += 1);
        Ok(())
    }

    pub fn is_slow(&self) -> Option<bool> {
        self.imp.trie.is_slow()
    }
    pub fn storage_usage(&self) -> storage::UsageInfo {
        self.imp.trie.usage()
    }
    /// Called each time a write finds the store full.
    pub fn on_storage_full(&self, f: impl Fn(&storage::FullInfo) + Send + Sync + 'static) {
        self.imp.trie.on_full(f)
    }
    pub fn directory(&self) -> PathBuf {
        self.imp.trie.directory().to_path_buf()
    }
    /// The store's passive health reader (gofractally/psibase#2396): for
    /// the node's sampler thread. Node-local; reads nothing of the chain.
    pub fn health_reader(&self) -> Option<storage::HealthReader> {
        self.imp.trie.health_reader()
    }
    /// The store's segment size and compactor thresholds
    /// (gofractally/psibase#2396, `GET /native/admin/health/info`).
    pub fn store_sizes(&self) -> Option<storage::StoreSizes> {
        self.imp.trie.store_sizes()
    }
    /// What the store asked for and was given at this open
    /// (`storage::Database::address_space`). C++ `storageAddressSpace`.
    pub fn storage_address_space(&self) -> Option<storage::AddressSpaceInfo> {
        self.imp.trie.address_space()
    }
    /// The sync level the store was opened with (`database-sync`).
    pub fn sync(&self) -> storage::Durability {
        self.imp.trie.sync()
    }

    pub fn set_callbacks(&self, callbacks: Option<Rc<DatabaseCallbacks>>) {
        *self.local.callbacks.borrow_mut() = callbacks;
    }
    pub fn get_callbacks(&self) -> Option<Rc<DatabaseCallbacks>> {
        self.local.callbacks.borrow().clone()
    }
}

#[derive(Clone, Default)]
struct SubjectiveRevision {
    socket_change_pos: usize,
    db: IndependentRevision,
    temporary_db: DbPtr,
    /// On a thread that is not the writer: where `temp_pending` was when
    /// this level was opened.
    temp_mark: Mark,
    /// Where the changes to the memory databases were when this level was
    /// opened (`None`: nothing had touched them yet).
    memory_marks: Option<MemoryMarks>,
}

/// A nested session is a mark in each set of changes plus the trees as they
/// were, so abandoning it is a rollback to the mark.
#[derive(Default)]
struct Frame {
    roots: [SharedRoot; NUM_TREES],
    marks: [Mark; NUM_TREES],
    /// Where `walked` stood: what was remembered since goes with the nested
    /// session's changes if it is abandoned.
    walked: [u64; NUM_TREES],
    /// Where the write log was ([`WriteLog`])
    log_mark: usize,
    /// How many accounts were noted for the state tree
    /// (`DatabaseImpl::deployment_candidates`): those noted since go with
    /// the nested session's changes if it is abandoned.
    candidates: usize,
    /// The same of `merkle_written` and `merkle_events`
    merkle: [usize; 2],
}

/// The write log of a block (`state_deltas.rs`, design:
/// `doc/src/psibase/snapshots.md`, "A block's delta"): every write to a
/// covered database, a record a write, in the order written. It is what
/// the delta thread makes the block's state delta from; that thread reads
/// the value before each row itself.
///
/// What this thread does for it: a write appends its record (one copy of
/// the key and the value); a nested session that is abandoned (a
/// transaction that fails) moves the position back to where it began;
/// when the outermost nested session is committed (a transaction is
/// applied) and when the block's revision is made, the records since the
/// last time are handed to the delta thread: they are behind the mark and
/// are never changed.
///
/// Not as designed: the log is a sequence of buffers, one handed over at
/// each mark through a channel, not one region with a mark that is moved
/// by an atomic store. The records and their order are the same.
pub struct WriteLog {
    sender: std::sync::mpsc::Sender<Vec<u8>>,
    segment: Vec<u8>,
    /// The size of the largest segment handed over: the next one's room.
    room: usize,
}

/// A record of the write log: the database's number in one byte, `1` for a
/// put or `0` for a removal, the key's length in four bytes, the key, and
/// for a put the value's length in four bytes and the value.
pub fn read_write_log(mut segment: &[u8], mut f: impl FnMut(u8, &[u8], Option<&[u8]>)) {
    fn take<'a>(segment: &mut &'a [u8], n: usize) -> &'a [u8] {
        let (head, rest) = segment.split_at(n);
        *segment = rest;
        head
    }
    while !segment.is_empty() {
        let head = take(&mut segment, 6);
        let (database, put) = (head[0], head[1] == 1);
        let key = take(
            &mut segment,
            u32::from_le_bytes(head[2..6].try_into().expect("four bytes")) as usize,
        );
        let value = put.then(|| {
            let len =
                u32::from_le_bytes(take(&mut segment, 4).try_into().expect("four bytes")) as usize;
            take(&mut segment, len)
        });
        f(database, key, value);
    }
}

impl WriteLog {
    #[inline]
    fn append(&mut self, db: DbId, key: &[u8], value: Option<&[u8]>) {
        let out = &mut self.segment;
        out.reserve(10 + key.len() + value.map_or(0, <[u8]>::len));
        out.push(db as u32 as u8);
        out.push(value.is_some() as u8);
        out.extend_from_slice(&(key.len() as u32).to_le_bytes());
        out.extend_from_slice(key);
        if let Some(value) = value {
            out.extend_from_slice(&(value.len() as u32).to_le_bytes());
            out.extend_from_slice(value);
        }
    }
    /// The mark moves to the end: what was written is handed over.
    fn publish(&mut self) {
        if self.segment.is_empty() {
            return;
        }
        self.room = self.room.max(self.segment.len());
        let segment = std::mem::replace(&mut self.segment, Vec::with_capacity(self.room));
        // (A delta thread that is gone: the block's delta is never made,
        // and whoever waits for it is told so.)
        let _ = self.sender.send(segment);
    }
}

struct DatabaseImpl {
    shared: SharedDatabase,
    base_revision: ConstRevisionPtr,
    write_session: Option<storage::WriteSession>,
    read_session: Option<storage::ReadSession>,
    read_only_revision: Option<ConstRevisionPtr>,

    // The open write session. Writes to the chain databases are not made to
    // the trees: they are kept aside, one set of changes per tree (a key
    // there begins with its database's byte, as in the tree), and reads see
    // them merged over the tree. They become trees only when a
    // revision is asked for (the end of a block, normally), in one ordered
    // edit per database. A session that is abandoned, which is every
    // speculative execution, never writes to the store at all.
    //
    // `work` holds the trees the changes sit on.
    writing: bool,
    work: Revision,
    pending: [Delta; NUM_TREES],
    // What the ordered searches through a tree's changes found empty, so
    // that the next one does not step over the same removals again
    // (`storage::Walked`, which says what keeps it true). Here: a put tells
    // it of the row first (`kv_put_raw`); a nested session that is abandoned
    // takes back what was remembered since it began (`abort`); the end of
    // the write session (`end_write`), a tree replaced (`adopt_root`,
    // `adopt_events`), the light tree's changes edited without a put of a
    // database (`set_light_auth`) and the light tree edited in place
    // (`write_light`) clear it. A removal and a fold need nothing.
    //
    // In a cell: a search reads the database and remembers.
    walked: [RefCell<Walked>; NUM_TREES],
    // The changes of one tree are folded into it early once they hold this
    // much (`FOLD_BYTES`; lowered by tests).
    fold_bytes: u64,
    frames: Vec<Frame>,
    // The block's write log, if its state delta is made
    // (`Database::set_write_log`). It goes when the session ends.
    write_log: Option<WriteLog>,
    // The accounts whose code row or row of code entries this write
    // session put or removed (`deployments::candidate`), in the order of
    // the writes; an account is here once for each. They are what the end
    // of a block makes leaves of the state tree for
    // (`Database::take_deployment_candidates`), so they follow the changes
    // themselves: a nested session that is abandoned (a transaction that
    // fails) takes away what was noted since it began (`abort`), one that
    // is committed leaves its own to the session around it, and the end of
    // the write session clears them (`end_write`).
    deployment_candidates: Vec<u64>,
    // The paths of `DbId::MerkleRows` this session wrote, and the leaves of
    // the merkle events it took, each in the order made. They follow the
    // changes as the candidates do.
    merkle_written: Vec<psibase_provable::Hash>,
    merkle_events: Vec<psibase_provable::Hash>,

    temporary_db: DbPtr,
    // The most bytes of changes one chain database may hold in this
    // session before a write fails (`Database::set_change_limit`): a
    // speculative run's bound, the same on every thread.
    change_limit: Option<u64>,
    // On a thread that is not the writer (`detached`) nothing can be written
    // to the store, not even a tree no root refers to. There `temporary`
    // is these changes over an empty tree, with a mark per section level
    // (`SubjectiveRevision::temp_mark`).
    detached: bool,
    temp_pending: Delta,
    // The section is the writer of the store's node-local root (from its
    // first access of a persistent node-local database).
    subjective_locked: bool,
    // The section is counted in the thread's open sections.
    subjective_counted: bool,
    // Something was written, so there is something to publish.
    subjective_dirty: bool,
    // The service that opened the outermost section (0: native code), and
    // whether the section is counted (`section_stats.rs`).
    section_owner: u64,
    section_counted: bool,
    // checkoutEmptySubjective: a section on empty databases that is never
    // published (a speculative run). It takes no lock.
    subjective_isolated: bool,
    // The open section may be the thread's writer of the memory databases
    // (it becomes it at its first access of one), and where the thread's
    // transactions on them were when it opened.
    memory_section: bool,
    memory_base: Option<MemoryMarks>,
    // The memory databases of a section on empty databases: changes over
    // nothing, never published.
    isolated_memory: [Overlay; NUM_MEMORY_DATABASES],
    subjective_revisions: Vec<SubjectiveRevision>,
    subjective_limit: usize,
    socket_changes: Vec<SocketChange>,
    callback_flags: CallbackFlags,

    // A database whose changes stay aside until the revision is written
    // (Database::defer_fold): its tree is replaced by one another thread
    // built, and these changes go on top of that.
    // (per tree, as everything below)
    deferred: [bool; NUM_TREES],
    // Databases whose trees are edited by a writer of this thread's own
    // (Database::set_owned_writer)
    owned: [Option<Rc<storage::OwnedWriter>>; NUM_TREES],
}

/// The changes of one database are folded into its tree early once they hold
/// this much.
const FOLD_BYTES: u64 = 256 << 20;

/// The most bytes of changes to one chain database a speculative run may
/// hold (`Database::set_change_limit`): what the early fold bounded on the
/// node thread before speculative runs had a limit of their own. Far more
/// than a transaction that fits a block writes.
pub const SPECULATIVE_CHANGE_LIMIT: u64 = FOLD_BYTES;

/// How a write fails that goes over [`Database::set_change_limit`].
pub const CHANGE_LIMIT_EXCEEDED: &str =
    "the run changed more of the chain's state than a speculative run may hold";

/// Chain databases keep their changes aside; node-local ones are edited as
/// trees.
fn kept_aside(db: DbId) -> bool {
    !is_independent(db) && db != DbId::Temporary && !is_node_record(db)
}

impl DatabaseImpl {
    fn subjective_write(&mut self) -> Result<()> {
        check(
            !self.subjective_revisions.is_empty(),
            "subjectiveCheckout is required to write the subjective database",
        )?;
        // (What the section becomes the writer of is decided by the database
        // it touches: `persistent_begin`, `memory_read`.)
        self.subjective_dirty = true;
        Ok(())
    }
    /// The open section touches a persistent node-local database
    /// (`subjective`, `nativeSubjective`), to read or to write: if it can
    /// publish, it becomes the one writer of the store's node-local root
    /// now (the engine's transaction, from this thread's own session; it
    /// waits while another thread is the writer) and stays it to its commit
    /// or abort. What it reads from here on is what was published when it
    /// became the writer, and its own writes: nobody else can publish, so
    /// nothing it reads goes stale and no section is ever run again.
    ///
    /// **The rule by which a section takes no writer of the root: it never
    /// touches a persistent node-local database.** A section that reads or
    /// writes only `session`, `nativeSession`, `temporary` and sockets
    /// never comes here. (Whether a section that touches one will only
    /// read it is not known to the node: a service's own tables are opened
    /// for reading and writing.)
    ///
    /// The order of the locks is the memory databases, then the root: a
    /// section may touch a memory database before a persistent one, so
    /// every section that takes the root is the writer of the memory
    /// databases first.
    fn persistent_begin(&mut self) -> Result<()> {
        if self.subjective_locked
            || self.subjective_isolated
            || self.subjective_revisions.is_empty()
        {
            return Ok(());
        }
        // (Without a write session nothing can be published: the section
        // reads what was published when it opened.)
        let Some(session) = self.write_session.clone() else {
            return Ok(());
        };
        // (Nor in a database opened read-only, which has no writer for
        // the node-local root to wait for: `psibase create-snapshot`
        // reads the directory of a stopped node this way.)
        if session.require_writable().is_err() {
            return Ok(());
        }
        self.shared.memory_begin()?;
        self.shared.lock_subjective(&session)?;
        self.subjective_locked = true;
        self.shared.local.count(|s| s.locked_sections += 1);
        let owner = self.section_owner;
        self.shared.local.hold_part(|d| d.service = owner);
        self.shared.local.sections.took_root(owner);
        // No level of the section has touched a persistent database yet:
        // all of them start from what is published now.
        let db = self.shared.get_subjective();
        for level in &mut self.subjective_revisions {
            level.db = db.clone();
        }
        Ok(())
    }
    fn release_subjective(&mut self) {
        // (a section that was committed has said so: `memory_section` is
        // false by now)
        if std::mem::take(&mut self.memory_section) {
            self.shared.memory_abandon(self.memory_base.take());
        }
        self.memory_base = None;
        for overlay in &mut self.isolated_memory {
            overlay.clear();
        }
        if self.subjective_locked {
            self.shared.unlock_subjective();
        }
        if std::mem::take(&mut self.subjective_counted) {
            let open = &self.shared.local.open_sections;
            open.set(open.get().saturating_sub(1));
        }
        self.subjective_locked = false;
        self.subjective_dirty = false;
        self.subjective_isolated = false;
    }

    /// C++ `db(revision, db)` for a read: the tree `db` is read from.
    /// Borrowed wherever it can be: a copy of a root is a write to its
    /// reference count.
    fn db_root<'a>(&'a self, revision: &'a Revision, db: DbId) -> Cow<'a, SharedRoot> {
        if is_node_record(db) {
            // Never a section's: nothing but native code writes them, and
            // not inside a section.
            Cow::Owned(self.shared.get_native_subjective())
        } else if is_independent(db) {
            match self.subjective_revisions.last() {
                // Not in a section: what is published now. (A write is
                // refused before it gets here, see subjective_write.)
                None => Cow::Owned(self.shared.get_native_subjective()),
                Some(top) => Cow::Borrowed(&top.db),
            }
        } else if db == DbId::Temporary {
            match self.subjective_revisions.last() {
                Some(top) => Cow::Borrowed(&top.temporary_db),
                None => Cow::Borrowed(&self.temporary_db),
            }
        } else {
            let place = chain_place(revision.native_prefix, db);
            if place.tree == OBJECTIVE_TREE
                && db != DbId::Native
                && revision.native_prefix != DbId::Native as u32 as u8
            {
                // A view of a set of auth services (`light_view`): it has
                // the `native` database and no other. (Its tree is a light
                // tree, whose other rows are not rows of `service`.)
                return Cow::Owned(SharedRoot::null());
            }
            Cow::Borrowed(&revision.trees[place.tree])
        }
    }
    /// The byte the keys of `db` begin with in the tree [`Self::db_root`]
    /// gives (none: the tree is the database).
    fn db_prefix(revision: &Revision, db: DbId) -> Option<u8> {
        if is_persistent(db) || is_node_record(db) {
            Some(persistent_prefix(db))
        } else if kept_aside(db) {
            chain_place(revision.native_prefix, db).prefix
        } else {
            None
        }
    }
    /// C++ `db(revision, db)` for a write to a tree that is edited in place
    /// (node-local and temporary).
    fn db_root_mut(&mut self, db: DbId) -> &mut SharedRoot {
        if is_independent(db) {
            let top = self
                .subjective_revisions
                .last_mut()
                .expect("subjective_write checked");
            &mut top.db
        } else {
            debug_assert!(db == DbId::Temporary);
            match self.subjective_revisions.last_mut() {
                Some(top) => &mut top.temporary_db,
                None => &mut self.temporary_db,
            }
        }
    }

    /// One read of a memory database as the open section, or this thread
    /// outside one, sees it. A section that can publish becomes the writer
    /// of the memory databases here, at its first access of one (module
    /// documentation, "The memory databases").
    fn memory_read<R>(&self, db: DbId, f: impl FnOnce(&Map, &[&Changes]) -> R) -> Result<R> {
        // No store work, but a point where an exhausted budget stops the
        // caller, as a read of a tree is.
        accounting::check()?;
        if self.subjective_isolated {
            let changes = self.isolated_memory[memory_index(db)].changes();
            let rows = self.shared.local.thread_rows.borrow();
            return Ok(if db == DbId::NativeSession && !rows.is_empty() {
                f(&EMPTY_MAP, &[&rows, changes])
            } else {
                f(&EMPTY_MAP, &[changes])
            });
        }
        if self.memory_section {
            self.shared.memory_begin()?;
        }
        Ok(self.shared.memory_view(db, f))
    }
    fn memory_seek(&self, db: DbId, key: &[u8], kind: Seek) -> Result<Option<KvResult>> {
        self.memory_read(db, |base, layers| {
            memory::seek(base, layers, key, kind).map(|(k, v)| KvResult {
                key: k.to_vec(),
                value: v.to_vec(),
            })
        })
    }
    /// One write of the open section to a memory database. `None`: remove.
    fn memory_write(&mut self, db: DbId, key: &[u8], value: Option<&[u8]>) -> Result<()> {
        accounting::check()?;
        if self.subjective_isolated {
            let overlay = &mut self.isolated_memory[memory_index(db)];
            match value {
                Some(value) => overlay.upsert(key, value),
                None => {
                    overlay.remove(&EMPTY_MAP, key);
                }
            }
            return Ok(());
        }
        self.shared.memory_write(db, key, value)
    }
    /// Where the changes to the memory databases are now.
    fn memory_marks(&self) -> Option<MemoryMarks> {
        if self.subjective_isolated {
            Some(std::array::from_fn(|i| self.isolated_memory[i].mark()))
        } else {
            self.shared.memory_marks()
        }
    }
    /// The changes of the open section to the memory databases as they
    /// were at `marks` (a level abandoned).
    fn memory_rollback(&mut self, marks: Option<MemoryMarks>) {
        if self.subjective_isolated {
            for (overlay, mark) in self
                .isolated_memory
                .iter_mut()
                .zip(marks.unwrap_or_default())
            {
                overlay.rollback(mark);
            }
        } else if self.memory_section {
            self.shared.memory_rollback(marks);
        }
    }

    fn pending_for(&self, db: DbId) -> Option<&Delta> {
        if self.detached && db == DbId::Temporary {
            return (!self.temp_pending.empty()).then_some(&self.temp_pending);
        }
        if !self.writing || !kept_aside(db) {
            return None;
        }
        let changes = &self.pending[chain_tree(db)];
        (!changes.empty()).then_some(changes)
    }

    /// What the searches through [`Self::pending_for`]`(db)` have found
    /// empty. (None for `temporary` on a thread that is not the writer:
    /// those changes are no tree's of the session.)
    fn walked_for(&self, db: DbId) -> Option<std::cell::RefMut<'_, Walked>> {
        kept_aside(db).then(|| self.walked[chain_tree(db)].borrow_mut())
    }

    fn write_session(&self) -> Result<&storage::WriteSession> {
        match &self.write_session {
            Some(session) => Ok(session),
            None => fail("writeSession is missing"),
        }
    }

    // Make the trees current: apply every database's changes to its tree and
    // drop them. Each open nested session's saved trees are brought up to its
    // own mark first, so rolling back to it still gives what it saw.
    //
    // The order of the steps is what makes this safe to interrupt. apply()
    // replaces a root only once its whole edit has succeeded, and it can
    // fail part-way (the caller's budget is checked for every key). Each
    // frame's tree is brought up to its mark and the mark reset together,
    // and the session's own tree is brought up before the changes are
    // cleared; whichever step an error leaves from, every frame's tree
    // plus its mark, and the session's tree plus the changes, still describe
    // the same contents as before. Do not reorder.
    //
    // Cost: one edit per database for the session and one more per open
    // nested session. Meant for once per block (or per snapshot batch), not
    // once per transaction.
    fn fold(&mut self, all: bool) -> Result<()> {
        if self.detached
            && self
                .pending
                .iter()
                .zip(&self.owned)
                .any(|(changes, owned)| !changes.empty() && owned.is_none())
        {
            // Trees are made by the writer: the thread that executes
            // blocks. (An index thread makes the tree of its own `events`
            // database, with a writer of its own.)
            return fail(NO_TREES_HERE);
        }
        for i in 0..NUM_TREES {
            if self.deferred[i] && !all {
                continue;
            }
            self.fold_tree(i)?;
        }
        Ok(())
    }
    /// [`Self::fold`] for one tree.
    fn fold_tree(&mut self, i: usize) -> Result<()> {
        if self.pending[i].empty() {
            return Ok(());
        }
        if self.detached && self.owned[i].is_none() {
            return fail(NO_TREES_HERE);
        }
        let session = self.write_session()?.clone();
        if let Some(owned) = &self.owned[i] {
            check(
                self.frames.is_empty(),
                "an owned writer has no nested sessions",
            )?;
            owned.apply(&mut self.work.trees[i], &self.pending[i])?;
            self.pending[i].clear();
            return Ok(());
        }
        for frame in &mut self.frames {
            session.apply(&mut frame.roots[i], &self.pending[i], Some(&frame.marks[i]))?;
            frame.marks[i] = Mark::default();
        }
        session.apply(&mut self.work.trees[i], &self.pending[i], None)?;
        self.pending[i].clear();
        Ok(())
    }
    fn end_write(&mut self) {
        self.write_log = None;
        self.writing = false;
        self.deferred = Default::default();
        self.frames.clear();
        self.deployment_candidates.clear();
        self.merkle_written.clear();
        self.merkle_events.clear();
        for changes in &mut self.pending {
            changes.clear();
        }
        for stretches in &mut self.walked {
            stretches.get_mut().clear();
        }
        self.work = Revision::default();
    }

    /// C++ `read(f)`: the revision and the session a read uses.
    fn reading(&self) -> Result<(&storage::ReadSession, &Revision)> {
        let revision = match &self.read_only_revision {
            Some(revision) => &**revision,
            None => {
                check(self.writing, "no database sessions active")?;
                &self.work
            }
        };
        if let Some(session) = &self.read_session {
            Ok((session, revision))
        } else if let Some(session) = &self.write_session {
            Ok((session, revision))
        } else {
            fail("no database sessions active")
        }
    }
    /// C++ `write(f)`.
    fn writing(&self) -> Result<storage::WriteSession> {
        match &self.write_session {
            Some(session) if self.writing => Ok(session.clone()),
            _ => fail("no database write sessions active"),
        }
    }

    fn start_read(&mut self) -> Result<()> {
        check(
            !self.writing && self.read_only_revision.is_none(),
            "startRead: database session already active",
        )?;
        if self.read_session.is_none() && self.write_session.is_none() {
            // The calling thread's own reader: this is reached off the
            // thread that opened the store too (an HTTP thread asking whether
            // the chain needs its genesis, the socket table being made).
            self.read_session = Some(self.shared.imp.trie.start_read_session_here()?);
        }
        self.read_only_revision = Some(self.base_revision.clone());
        Ok(())
    }

    fn start_write(&mut self, writer: WriterPtr) -> Result<()> {
        check(
            self.read_only_revision.is_none(),
            "startWrite: can't mix read and write revisions",
        )?;
        self.shared.imp.owns(&writer)?;
        self.write_session = Some(writer);
        self.read_session = None;
        if !self.writing {
            self.work = self.base_revision.clone_revision();
            // (the state of no block yet)
            self.work.block_id = None;
            self.writing = true;
        } else {
            let mut frame = Frame::default();
            for i in 0..NUM_TREES {
                frame.roots[i] = self.work.trees[i].clone();
                frame.marks[i] = self.pending[i].save();
                frame.walked[i] = self.walked[i].get_mut().now();
            }
            frame.log_mark = self.write_log.as_ref().map_or(0, |log| log.segment.len());
            frame.candidates = self.deployment_candidates.len();
            frame.merkle = [self.merkle_written.len(), self.merkle_events.len()];
            self.frames.push(frame);
        }
        Ok(())
    }

    fn commit(&mut self) -> Result<()> {
        if self.read_only_revision.is_some() {
            self.read_only_revision = None;
        } else if self.writing && self.frames.is_empty() {
            return fail("final commit needs writeRevision()");
        } else if self.writing {
            self.frames.pop(); // the nested session's changes stay
            if self.frames.is_empty() {
                // A transaction was applied: its writes are behind the
                // write log's mark.
                if let Some(log) = &mut self.write_log {
                    log.publish();
                }
            }
        } else {
            return fail("mismatched commit");
        }
        Ok(())
    }

    fn write_revision(&mut self, block_id: &Checksum256) -> Result<ConstRevisionPtr> {
        let rev = self.final_revision(block_id)?;
        self.shared
            .imp
            .write_revision(self.write_session()?, block_id, &rev)?;
        self.base_revision = rev;
        self.end_write();
        Ok(self.base_revision.clone())
    }
    /// Rust only: `write_revision` without storing the revision under its
    /// block id (catch-up, `fork_db`: the block is already irreversible and
    /// the state moves on; `SharedDatabase::write_revision` stores it later
    /// if it is to be kept, and `SharedDatabase::set_head` stores it with
    /// the head's move, in one publication).
    fn finish_revision(&mut self, block_id: &Checksum256) -> Result<ConstRevisionPtr> {
        self.base_revision = self.final_revision(block_id)?;
        self.end_write();
        Ok(self.base_revision.clone())
    }
    /// The state of the session as the state of the block `block_id`: the
    /// changes folded into the trees and the light tree written.
    fn final_revision(&mut self, block_id: &Checksum256) -> Result<ConstRevisionPtr> {
        check(self.write_session.is_some(), "writeSession is missing")?;
        check(self.writing && self.frames.is_empty(), "not final commit")?;
        // The block is closed: the last of its write log is handed over.
        if let Some(mut log) = self.write_log.take() {
            log.publish();
        }
        self.fold(true)?;
        self.write_light()?;
        let mut rev = self.work.clone_revision();
        rev.block_id = Some(*block_id);
        Ok(Arc::new(rev))
    }

    // ── the block's light tree ─────────────────────────────────────────

    /// The rows of a set of auth services (`part`) of the session's light
    /// tree become the `native` rows of `from`: every one of them, so
    /// `from` holds auth services only (a view of a light tree, or a
    /// revision made by `copy_services`). `None` empties the set.
    ///
    /// Kept aside like every change to a chain database, so a thread that
    /// is not the writer can do it (nothing is written to the store).
    fn set_light_auth(&mut self, part: LightPart, from: Option<&Revision>) -> Result<()> {
        let session = self.writing()?;
        if !self.detached {
            session.require_writable()?;
        }
        let part = part as u8;
        if let Some(from) = from {
            if from.native_prefix == part
                && from.trees[OBJECTIVE_TREE].ptr_eq(&self.work.trees[LIGHT_TREE])
                && self.pending[LIGHT_TREE].empty()
            {
                return Ok(()); // itself
            }
        }
        let rows_of =
            |tree: &SharedRoot, pending: Option<&Delta>, prefix: u8| -> Result<Vec<KvResult>> {
                let mut rows = Vec::new();
                let mut key = vec![prefix];
                let (mut k, mut v) = (Vec::new(), Vec::new());
                loop {
                    let found = match pending {
                        Some(pending) => session.get_greater_equal_through(
                            tree,
                            pending,
                            &key,
                            0,
                            Some(&mut k),
                            Some(&mut v),
                            None,
                        )?,
                        None => session.get_greater_equal(
                            tree,
                            &key,
                            0,
                            Some(&mut k),
                            Some(&mut v),
                            None,
                        )?,
                    };
                    if !found || k.first() != Some(&prefix) {
                        return Ok(rows);
                    }
                    rows.push(KvResult {
                        key: k.clone(),
                        value: v.clone(),
                    });
                    // The next key in order
                    key.clone_from(&k);
                    key.push(0);
                }
            };
        let old = rows_of(
            &self.work.trees[LIGHT_TREE],
            Some(&self.pending[LIGHT_TREE]),
            part,
        )?;
        let new = match from {
            Some(from) => rows_of(&from.trees[OBJECTIVE_TREE], None, from.native_prefix)?,
            None => Vec::new(),
        };
        // The light tree's changes are edited here, not through a put of a
        // database: what its searches remembered goes. (The C++ edits the
        // tree in place there, `light()`, and clears the same.)
        self.walked[LIGHT_TREE].get_mut().clear();
        let changes = &mut self.pending[LIGHT_TREE];
        for row in &old {
            changes.erase(&row.key);
        }
        for mut row in new {
            row.key[0] = part;
            changes.put(&row.key, &row.value)?;
        }
        Ok(())
    }

    /// The rows of the light tree that are a function of the block's own
    /// state, written when the block's state is final: the consensus record
    /// (`02`) and the header (`03`) as the status row holds them, and the
    /// auth services of the newest consensus (`00`: the next one while two
    /// are in force), read from this state as a node reads them when it
    /// loads the block. The auth services are copied again only when the
    /// consensus record differs from the one the light tree holds. A state
    /// with no status row (no chain yet) has an empty light tree.
    ///
    /// \pre the changes are folded
    fn write_light(&mut self) -> Result<()> {
        // The light tree is edited in place below (C++ `light()`)
        self.walked[LIGHT_TREE].get_mut().clear();
        let session = self.write_session()?.clone();
        let status_key = placed(self.work.native_prefix, &psio::to_key(&status_key()));
        let Some(status_bytes) = session.get(&self.work.trees[OBJECTIVE_TREE], &status_key)? else {
            return Ok(());
        };
        let status: StatusRow = psio::from_pssz(&status_bytes)
            .map_err(|e| Error::Message(format!("Status row: {e}")))?;
        let consensus_key = LightPart::Consensus.prefix();
        let consensus = psio::to_pssz(&status.consensus);
        let stored = session.get(&self.work.trees[LIGHT_TREE], &consensus_key)?;
        if stored.as_deref() != Some(&consensus[..]) {
            let newest = match &status.consensus.next {
                Some(next) => &next.consensus,
                None => &status.consensus.current,
            };
            let rows = {
                let source =
                    Database::new(self.shared.clone(), Arc::new(self.work.clone_revision()));
                let _reading = source.start_read()?;
                let copy = Database::new(self.shared.clone(), self.shared.empty_revision());
                let _writing = copy.start_write(session.clone())?;
                crate::header_validation::copy_services(
                    &copy,
                    &source,
                    &newest.services,
                    &newest.wasmConfig,
                )
                .map_err(|e| match e {
                    // THE NODE'S OWN FAILURE STAYS THE NODE'S: a state
                    // that holds limits no block could have written
                    // (`copy_services`), or the store failing under the
                    // copy. Told as a refusal of what was asked, it
                    // would be taken for the failure of the block whose
                    // state this is, and the block called invalid. (A
                    // store that is FULL under the copy is still told
                    // so: gofractally/psibase#3380.)
                    crate::error::Error::Storage(text) => {
                        Error::Storage(storage::Error::Runtime(text))
                    }
                    other => Error::Message(other.to_string()),
                })?;
                copy.get_modified_revision()?
            };
            self.set_light_auth(LightPart::AuthCurrent, Some(&rows))?;
            self.fold_tree(LIGHT_TREE)?;
            session.upsert(&mut self.work.trees[LIGHT_TREE], &consensus_key, &consensus)?;
        }
        if let Some(head) = &status.head {
            session.upsert(
                &mut self.work.trees[LIGHT_TREE],
                &LightPart::Header.prefix(),
                &psio::to_pssz(&head.header),
            )?;
        }
        Ok(())
    }

    fn abort(&mut self) {
        if self.read_only_revision.is_some() {
            self.read_only_revision = None;
        } else if self.writing && self.frames.is_empty() {
            self.end_write();
        } else if self.writing {
            let frame = self.frames.pop().expect("not empty");
            // A transaction that fails: the write log's position moves
            // back to where it began. Its records were never handed over.
            if let Some(log) = &mut self.write_log {
                log.segment.truncate(frame.log_mark);
            }
            // And the accounts it gave the end of the block to look at
            // are not looked at: their rows are as they were.
            self.deployment_candidates.truncate(frame.candidates);
            self.merkle_written.truncate(frame.merkle[0]);
            self.merkle_events.truncate(frame.merkle[1]);
            for (i, (root, mark)) in frame.roots.into_iter().zip(frame.marks).enumerate() {
                self.work.trees[i] = root;
                self.pending[i].restore(&mark);
                // Rows removed since the nested session began are back
                self.walked[i].get_mut().rollback(frame.walked[i]);
            }
        }
    }

    /// The state of the open write session as trees.
    fn modified_revision(&mut self) -> Result<ConstRevisionPtr> {
        if !self.writing {
            return Ok(self.base_revision.clone());
        }
        self.fold(false)?;
        let mut result = self.work.clone_revision();
        // What is kept aside until the end is in the trees handed out all the
        // same: applied to a copy, and kept.
        for i in 0..NUM_TREES {
            if self.deferred[i] && !self.pending[i].empty() {
                self.write_session()?
                    .apply(&mut result.trees[i], &self.pending[i], None)?;
            }
        }
        Ok(Arc::new(result))
    }

    fn checkout_empty_subjective(&mut self) -> Result<()> {
        check(
            self.subjective_revisions.is_empty(),
            "Checking out specific subjective content is only possible at the top level",
        )?;
        self.subjective_revisions
            .resize(2, SubjectiveRevision::default());
        self.subjective_isolated = true;
        for overlay in &mut self.isolated_memory {
            overlay.clear();
        }
        self.callback_flags = 0;
        Ok(())
    }

    fn checkout_subjective(&mut self) -> Result<()> {
        check(
            self.subjective_revisions.len() <= MAX_SUBJECTIVE_TRANSACTION_DEPTH,
            "checkoutSubjective nesting exceeded limit",
        )?;
        if self.subjective_revisions.is_empty() {
            // Opening a section takes nothing. It becomes a writer by what
            // it touches (the owner's model, gofractally/psibase#2276 and
            // #2277: the writer is the lock, a second writer waits, nothing
            // is run again): of the memory databases at its first access of
            // `session` or `nativeSession` (`memory_read`), of the store's
            // node-local root at its first access of `subjective` or
            // `nativeSubjective` (`persistent_begin`). Without a write
            // session nothing can be published and nothing is taken.
            //
            // One section of a thread at a time can become a writer: a
            // second one (of another `Database` of the thread) would wait
            // for its own thread, and is refused here, when it opens.
            if self.write_session.is_some() && self.shared.local.open_sections.get() != 0 {
                return fail(WRITTEN_INSIDE_A_SECTION);
            }
            self.shared.local.count(|s| s.sections += 1);
            self.section_owner = self.shared.local.section_service.get();
            self.section_counted = true;
            self.shared.local.sections.opened(self.section_owner);
            let db = self.shared.get_subjective();
            if self.write_session.is_some() {
                self.subjective_counted = true;
                let open = &self.shared.local.open_sections;
                open.set(open.get() + 1);
            }
            self.memory_section = self.write_session.is_some();
            self.memory_base = self.shared.memory_marks();
            self.subjective_revisions.push(SubjectiveRevision {
                socket_change_pos: 0,
                db,
                temporary_db: self.temporary_db.clone(),
                temp_mark: self.temp_pending.save(),
                memory_marks: self.memory_base,
            });
            self.callback_flags = 0;
        }
        let mut top = self.subjective_revisions.last().expect("not empty").clone();
        top.socket_change_pos = self.socket_changes.len();
        top.memory_marks = self.memory_marks();
        if self.detached {
            top.temp_mark = self.temp_pending.save();
        }
        self.subjective_revisions.push(top);
        self.shared.local.section_service.set(0);
        self.shared
            .local
            .sections
            .opened_at_depth(self.subjective_revisions.len() - 1);
        Ok(())
    }

    /// The outermost section has ended (`section_stats.rs`).
    fn section_ended(&mut self, how: crate::section_stats::Ended) {
        if std::mem::take(&mut self.section_counted) {
            self.shared.local.sections.ended(self.section_owner, how);
        }
    }

    fn commit_subjective(
        &mut self,
        sockets: Option<(&Sockets, &SocketAutoCloseSet)>,
    ) -> Result<bool> {
        check(
            self.subjective_revisions.len() > self.subjective_limit,
            "commitSubjective requires checkoutSubjective",
        )?;
        if self.subjective_revisions.len() > 2 {
            let top = self.subjective_revisions.pop().expect("not empty");
            let below = self.subjective_revisions.last_mut().expect("not empty");
            below.db = top.db;
            below.temporary_db = top.temporary_db;
            return Ok(true);
        }
        debug_assert!(self.subjective_revisions.len() == 2);
        let mut flags = 0;
        if self.write_session.is_some()
            && !self.subjective_isolated
            && (self.subjective_dirty
                || self
                    .socket_changes
                    .iter()
                    .any(|change| change.socket.is_stand_in()))
        {
            // What the section wrote, and what it did to sockets of other
            // threads, leaves this thread now. (A run that was stopped at
            // its limit already does not get here: the section stays open
            // and goes with the run.)
            self.shared.commit_run()?;
        }
        // Whether the section changed a memory database (before its
        // transactions are committed).
        let memory_changed = !self.subjective_isolated
            && self.shared.memory_marks().is_some_and(|now| {
                now != self.subjective_revisions[0]
                    .memory_marks
                    .unwrap_or_default()
            });
        if let (Some(session), false) = (&self.write_session, self.subjective_isolated) {
            if self.subjective_locked && self.subjective_dirty {
                let updated = self
                    .subjective_revisions
                    .last()
                    .expect("not empty")
                    .db
                    .clone();
                // C++ `SharedDatabase::publishSubjective`: the socket
                // changes first; if they cannot be applied nothing is
                // published.
                let changes = std::mem::take(&mut self.socket_changes);
                if !changes.is_empty() {
                    let Some((sockets, closing)) = sockets else {
                        return fail(
                            "a section changed a socket and was committed without a socket set",
                        );
                    };
                    self.shared.imp.owns(session)?;
                    let callbacks = self.shared.get_callbacks();
                    let connect = callbacks.as_ref().and_then(|c| c.socket_p2p.as_deref());
                    if !sockets.apply_changes(changes, closing, connect) {
                        // The socket changes could not be applied (a socket
                        // went away meanwhile). Nothing was published; the
                        // caller runs the section again on what is
                        // published, which is what it started from: this
                        // thread is still the writer.
                        if self.detached {
                            let mark = self.subjective_revisions[0].temp_mark.clone();
                            self.temp_pending.restore(&mark);
                        }
                        let base = self.subjective_revisions[0].clone();
                        self.memory_rollback(base.memory_marks);
                        self.subjective_revisions[1].db = base.db;
                        self.subjective_revisions[1].temporary_db = base.temporary_db;
                        self.subjective_revisions[0].socket_change_pos = 0;
                        self.subjective_revisions[1].socket_change_pos = 0;
                        return Ok(false);
                    }
                }
                self.shared.publish_subjective(session, updated)?;
            } else if !self.socket_changes.is_empty() {
                // Nothing was written to a node-local database, so nothing
                // is published and the section never became the writer.
                // The sockets are this thread's own (a socket set belongs
                // to one thread), so their flags are changed here.
                let changes = std::mem::take(&mut self.socket_changes);
                let Some((sockets, closing)) = sockets else {
                    return fail(
                        "a section changed a socket and was committed without a socket set",
                    );
                };
                let callbacks = self.shared.get_callbacks();
                let connect = callbacks.as_ref().and_then(|c| c.socket_p2p.as_deref());
                if !sockets.apply_changes(changes, closing, connect) {
                    if self.detached {
                        let mark = self.subjective_revisions[0].temp_mark.clone();
                        self.temp_pending.restore(&mark);
                    }
                    let base = self.subjective_revisions[0].clone();
                    self.memory_rollback(base.memory_marks);
                    self.subjective_revisions[1].db = base.db;
                    self.subjective_revisions[1].temporary_db = base.temporary_db;
                    self.subjective_revisions[0].socket_change_pos = 0;
                    self.subjective_revisions[1].socket_change_pos = 0;
                    return Ok(false);
                }
            }
            // The section is committed: its changes to the memory
            // databases are published and it stops being their writer,
            // unless that was done with the store's root just now.
            self.memory_section = false;
            if self.subjective_dirty && !self.subjective_locked {
                // (changed only memory databases)
                self.shared.local.count(|s| s.published_sections += 1);
            }
            self.shared.memory_end(true)?;
            self.temporary_db = self
                .subjective_revisions
                .last()
                .expect("not empty")
                .temporary_db
                .clone();
            flags = self.callback_flags;
        }
        {
            use crate::section_stats::Ended;
            let changed = || {
                let (base, top) = (
                    &self.subjective_revisions[0].db,
                    &self.subjective_revisions[1].db,
                );
                !top.ptr_eq(base)
            };
            let how = if self.subjective_isolated || !self.subjective_dirty {
                Ended::NoWrite
            } else {
                let memory = memory_changed;
                if changed() {
                    Ended::Persistent { memory }
                } else if memory {
                    Ended::Memory
                } else {
                    Ended::NoWrite
                }
            };
            self.section_ended(how);
        }
        self.subjective_revisions.clear();
        self.socket_changes.clear();
        self.release_subjective();
        // After the lock is released: a callback takes locks of its own (the
        // run queue's), and a thread that holds one of those may be starting
        // a section.
        if flags != 0 {
            if let Some(callbacks) = self.shared.get_callbacks() {
                callbacks.run(&mut flags);
            }
        }
        Ok(true)
    }
    fn abort_subjective(&mut self) -> Result<()> {
        check(
            self.subjective_revisions.len() > self.subjective_limit,
            "abortSubjective requires checkoutSubjective",
        )?;
        if self.subjective_revisions.len() > 2 {
            let top = self.subjective_revisions.pop().expect("not empty");
            debug_assert!(top.socket_change_pos <= self.socket_changes.len());
            self.socket_changes.truncate(top.socket_change_pos);
            self.memory_rollback(top.memory_marks);
            if self.detached {
                self.temp_pending.restore(&top.temp_mark);
            }
        } else {
            debug_assert!(self.subjective_revisions.len() == 2);
            if self.detached {
                let mark = self.subjective_revisions[0].temp_mark.clone();
                self.temp_pending.restore(&mark);
            }
            self.subjective_revisions.clear();
            self.socket_changes.clear();
            self.release_subjective();
            self.section_ended(crate::section_stats::Ended::Aborted);
        }
        Ok(())
    }
    fn socket_set_flags(
        &mut self,
        socket: i32,
        mask: u32,
        value: u32,
        sockets: &Sockets,
        closing: &SocketAutoCloseSet,
    ) -> Result<i32> {
        let diff = if self.subjective_revisions.is_empty() {
            // At once: if the socket is another thread's, the change
            // leaves this thread here.
            if sockets.is_foreign(socket) {
                self.shared.commit_run()?;
            }
            None
        } else {
            Some(&mut self.socket_changes)
        };
        Ok(sockets.set_flags(socket, mask, value, closing, diff))
    }
    fn socket_enable_p2p(&mut self, socket: i32, sockets: &Sockets) -> Result<i32> {
        if sockets.is_foreign(socket) {
            // A WebSocket is handed to the peer manager by the thread that
            // has it: the services that do it (x-peers, when it accepts a
            // peer or when its own connection to one is answered) run
            // there. Nothing is given to another thread.
            return fail("socketEnableP2P of a socket of another thread");
        }
        let callbacks = self.shared.get_callbacks();
        let Some(connect) = callbacks.as_ref().and_then(|c| c.socket_p2p.as_deref()) else {
            return fail("P2P not supported");
        };
        let diff = if self.subjective_revisions.is_empty() {
            None
        } else {
            Some(&mut self.socket_changes)
        };
        Ok(sockets.enable_p2p(socket, diff, connect))
    }
    fn save_subjective(&mut self) -> usize {
        std::mem::replace(&mut self.subjective_limit, self.subjective_revisions.len())
    }
    fn restore_subjective(&mut self, depth: usize) -> Result<()> {
        check(depth <= self.subjective_limit, "Wrong subjective depth")?;
        if self.subjective_limit == 0 {
            if let (true, Some(base)) = (self.detached, self.subjective_revisions.first()) {
                let mark = base.temp_mark.clone();
                self.temp_pending.restore(&mark);
            }
            self.subjective_revisions.clear();
            self.socket_changes.clear();
            self.release_subjective();
            self.section_ended(crate::section_stats::Ended::Aborted);
        } else if self.subjective_limit < self.subjective_revisions.len() {
            if self.detached {
                let mark = self.subjective_revisions[self.subjective_limit]
                    .temp_mark
                    .clone();
                self.temp_pending.restore(&mark);
            }
            let pos = self.subjective_revisions[self.subjective_limit].socket_change_pos;
            self.socket_changes.truncate(pos);
            let marks = self.subjective_revisions[self.subjective_limit].memory_marks;
            self.memory_rollback(marks);
            self.subjective_revisions.truncate(self.subjective_limit);
        }
        self.subjective_limit = depth;
        Ok(())
    }
    fn clear_temporary(&mut self) -> Result<()> {
        check(
            self.subjective_revisions.is_empty(),
            "Cannot clear subjective db while a subjective transaction is pending",
        )?;
        self.temporary_db.reset();
        self.temp_pending.clear();
        Ok(())
    }
}

/// C++ `Database::KVResult`. The C++ returns spans into the database's own
/// buffers, valid until its next call; here the result owns its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KvResult {
    pub key: Vec<u8>,
    pub value: Vec<u8>,
}

/// C++ `Database`: one execution context's view of the store: a base
/// revision, at most one read session or one stack of nested write sessions
/// on it, sections on the node-local databases, and the `temporary`
/// database.
pub struct Database {
    imp: RefCell<DatabaseImpl>,
    /// For a test: the next put fails as the store would on an I/O error.
    #[doc(hidden)]
    pub fail_next_put: std::cell::Cell<bool>,
}

/// C++ `Database::Session`: an open session. Dropped without
/// [`Session::commit`] or [`Session::write_revision`], it is aborted.
#[must_use = "a session that is dropped is aborted"]
pub struct Session<'a> {
    db: Option<&'a Database>,
}

impl Session<'_> {
    /// Ends a read session, or keeps a nested write session's changes in the
    /// session around it. The outermost write session ends with
    /// [`Session::write_revision`] instead; a commit of it is refused and,
    /// as in the C++ (where the `Session` object then still owns the
    /// session and aborts it when it goes), the session is aborted.
    pub fn commit(mut self) -> Result<()> {
        if let Some(db) = self.db {
            db.imp.borrow_mut().commit()?;
        }
        self.db = None;
        Ok(())
    }
    /// Ends the outermost write session: its state becomes the revision of
    /// `block_id`, stored in the top root, and the database's base revision.
    /// If that fails the session is aborted.
    pub fn write_revision(mut self, block_id: &Checksum256) -> Result<ConstRevisionPtr> {
        let Some(db) = self.db else {
            return fail("Session ended; can not create revision");
        };
        let result = db.imp.borrow_mut().write_revision(block_id)?;
        self.db = None;
        Ok(result)
    }
}
impl Drop for Session<'_> {
    fn drop(&mut self) {
        if let Some(db) = self.db.take() {
            db.imp.borrow_mut().abort();
        }
    }
}

/// A [`Session`] that keeps its database alive instead of borrowing it: for
/// an owner that holds both in one object, as the C++ `BlockContext` holds
/// `db` and `session` (execution task). Same rules as [`Session`].
#[must_use = "a session that is dropped is aborted"]
pub struct OwnedSession {
    db: Option<Rc<Database>>,
}

impl OwnedSession {
    pub fn commit(mut self) -> Result<()> {
        if let Some(db) = self.db.take() {
            let result = db.imp.borrow_mut().commit();
            if result.is_err() {
                // As `Session::commit`: the session is still open and is
                // aborted when the object goes.
                self.db = Some(db);
            }
            return result;
        }
        Ok(())
    }
    pub fn write_revision(mut self, block_id: &Checksum256) -> Result<ConstRevisionPtr> {
        let Some(db) = self.db.clone() else {
            return fail("Session ended; can not create revision");
        };
        let result = db.imp.borrow_mut().write_revision(block_id)?;
        self.db = None;
        Ok(result)
    }
    /// See `DatabaseImpl::finish_revision`.
    pub fn finish_revision(mut self, block_id: &Checksum256) -> Result<ConstRevisionPtr> {
        let Some(db) = self.db.clone() else {
            return fail("Session ended; can not create revision");
        };
        let result = db.imp.borrow_mut().finish_revision(block_id)?;
        self.db = None;
        Ok(result)
    }
}
impl Drop for OwnedSession {
    fn drop(&mut self) {
        if let Some(db) = self.db.take() {
            db.imp.borrow_mut().abort();
        }
    }
}

impl Database {
    pub fn new(shared: SharedDatabase, revision: ConstRevisionPtr) -> Database {
        Database {
            imp: RefCell::new(DatabaseImpl {
                detached: !shared.is_writer(),
                change_limit: None,
                temp_pending: Delta::new(),
                shared,
                base_revision: revision,
                write_session: None,
                read_session: None,
                read_only_revision: None,
                writing: false,
                work: Revision::default(),
                pending: Default::default(),
                walked: Default::default(),
                fold_bytes: FOLD_BYTES,
                frames: Vec::new(),
                write_log: None,
                deployment_candidates: Vec::new(),
                merkle_written: Vec::new(),
                merkle_events: Vec::new(),
                temporary_db: SharedRoot::null(),
                subjective_locked: false,
                subjective_counted: false,
                subjective_dirty: false,
                section_owner: 0,
                section_counted: false,
                subjective_isolated: false,
                memory_section: false,
                memory_base: None,
                isolated_memory: Default::default(),
                subjective_revisions: Vec::new(),
                subjective_limit: 0,
                socket_changes: Vec::new(),
                callback_flags: 0,
                deferred: Default::default(),
                owned: Default::default(),
            }),
            fail_next_put: std::cell::Cell::new(false),
        }
    }

    pub fn set_revision(&self, revision: ConstRevisionPtr) -> Result<()> {
        let mut imp = self.imp.borrow_mut();
        check(
            !imp.writing && imp.read_only_revision.is_none(),
            "setRevision: database session is active",
        )?;
        imp.base_revision = revision;
        Ok(())
    }
    pub fn get_base_revision(&self) -> ConstRevisionPtr {
        self.imp.borrow().base_revision.clone()
    }

    /// From here to the end of the open write session every write to a
    /// covered database (`state_delta::is_covered`) is also a record of a
    /// write log, handed to `sender` at every mark ([`WriteLog`]). Needs
    /// the top-level write session, before anything is written. The
    /// sender is dropped when the session ends, however it ends.
    pub fn set_write_log(&self, sender: std::sync::mpsc::Sender<Vec<u8>>) -> Result<()> {
        let mut imp = self.imp.borrow_mut();
        check(
            imp.writing && imp.frames.is_empty(),
            "the write log needs the top-level write session",
        )?;
        check(
            imp.pending[OBJECTIVE_TREE].empty(),
            "the write log comes before the first write",
        )?;
        imp.write_log = Some(WriteLog {
            sender,
            segment: Vec::new(),
            room: 0,
        });
        Ok(())
    }

    /// Ends the write log of the open session here: what was written
    /// since the last mark is handed over and the sender is dropped. (An
    /// index thread, whose session ends without a block's revision.)
    pub fn take_write_log(&self) {
        if let Some(mut log) = self.imp.borrow_mut().write_log.take() {
            log.publish();
        }
    }
    /// Records another thread made of its own writes for this block (an
    /// index thread's, `index_threads.rs`) join this session's write log,
    /// at its end. Nothing if the session has no log.
    pub fn append_write_log(&self, records: &[u8]) {
        if let Some(log) = &mut self.imp.borrow_mut().write_log {
            log.segment.extend_from_slice(records);
        }
    }

    /// The trees of `db` are edited with this writer from now on (the
    /// indexer's Database: the chain's writer is not used for them).
    pub fn set_owned_writer(&self, db: DbId, writer: Option<Rc<storage::OwnedWriter>>) {
        self.imp.borrow_mut().owned[chain_tree(db)] = writer;
    }
    /// This session's changes to `db` stay aside until the revision is
    /// written, and are applied on top of a tree adopted with
    /// [`Database::adopt_root`]. Needs the top-level write session, before
    /// anything is written.
    pub fn defer_fold(&self, db: DbId) -> Result<()> {
        let mut imp = self.imp.borrow_mut();
        check(
            imp.writing && imp.frames.is_empty(),
            "deferFold needs the top-level write session",
        )?;
        check(
            imp.pending[chain_tree(db)].empty(),
            "deferFold comes before the first write",
        )?;
        imp.deferred[chain_tree(db)] = true;
        Ok(())
    }
    /// The tree of `db` in `from` replaces this session's
    /// (gofractally/psibase#2311: the history index of a block, built in a
    /// Database of its own on the same base revision).
    pub fn adopt_root(&self, db: DbId, from: &ConstRevisionPtr) -> Result<()> {
        let mut imp = self.imp.borrow_mut();
        check(
            imp.writing && imp.frames.is_empty(),
            "adoptRoot needs the top-level write session",
        )?;
        let tree = chain_tree(db);
        check(imp.deferred[tree], "adoptRoot needs deferFold")?;
        imp.work.trees[tree] = from.trees[tree].clone();
        // another tree under the same changes
        imp.walked[tree].get_mut().clear();
        Ok(())
    }
    /// The tree an index thread built for its `events` database (thread 1
    /// and up) becomes this session's: the join at the close of a block.
    /// The chain thread writes nothing to such a database, so there is
    /// nothing to put on top.
    pub fn adopt_events(&self, thread: u32, from: &ConstRevisionPtr) -> Result<()> {
        let mut imp = self.imp.borrow_mut();
        check(
            imp.writing && imp.frames.is_empty(),
            "adoptEvents needs the top-level write session",
        )?;
        check(
            (1..DbId::NUM_INDEX_THREADS).contains(&thread),
            "no such events database",
        )?;
        let tree = events_tree(thread);
        check(
            imp.pending[tree].empty(),
            "an events database has one writer",
        )?;
        imp.work.trees[tree] = from.trees[tree].clone();
        imp.walked[tree].get_mut().clear();
        Ok(())
    }
    /// For tests of the ordered searches through changes kept aside: how far
    /// a search has to go to be remembered, and how many stretches are kept
    /// for a tree (`storage::Walked::remember_after`, `capacity`). With
    /// `(0, n)` every search is.
    #[doc(hidden)]
    pub fn testing_remembered(&self, after: u32, capacity: u32) {
        for stretches in &mut self.imp.borrow_mut().walked {
            let stretches = stretches.get_mut();
            stretches.remember_after = after;
            stretches.capacity = capacity;
        }
    }
    /// For tests: how many stretches are remembered for the tree of `db`
    /// now.
    #[doc(hidden)]
    pub fn testing_remembered_count(&self, db: DbId) -> usize {
        self.imp.borrow().walked[chain_tree(db)].borrow().size()
    }
    /// For tests: the changes of a tree are folded into it early once they
    /// hold this many bytes (256 MiB as the node has it).
    #[doc(hidden)]
    pub fn testing_fold_bytes(&self, bytes: u64) {
        self.imp.borrow_mut().fold_bytes = bytes;
    }
    /// The state of the open write session as trees (the base revision when
    /// none is open).
    pub fn get_modified_revision(&self) -> Result<ConstRevisionPtr> {
        self.imp.borrow_mut().modified_revision()
    }
    pub fn start_read(&self) -> Result<Session<'_>> {
        self.imp.borrow_mut().start_read()?;
        Ok(Session { db: Some(self) })
    }
    /// The first makes the session; each further one nests in the one before
    /// it.
    pub fn start_write(&self, writer: WriterPtr) -> Result<Session<'_>> {
        self.imp.borrow_mut().start_write(writer)?;
        Ok(Session { db: Some(self) })
    }

    /// [`Database::start_read`] with a session that owns a handle of the
    /// database.
    pub fn start_read_owned(self: &Rc<Self>) -> Result<OwnedSession> {
        self.imp.borrow_mut().start_read()?;
        Ok(OwnedSession {
            db: Some(self.clone()),
        })
    }
    /// [`Database::start_write`] with a session that owns a handle of the
    /// database.
    pub fn start_write_owned(self: &Rc<Self>, writer: WriterPtr) -> Result<OwnedSession> {
        self.imp.borrow_mut().start_write(writer)?;
        Ok(OwnedSession {
            db: Some(self.clone()),
        })
    }

    /// The auth services of the outgoing producers (the block's light tree,
    /// `01`), as a revision whose `native` database holds them and nothing
    /// else. `None` when there are none.
    pub fn get_prev_auth_services(&self) -> Result<Option<ConstRevisionPtr>> {
        let mut imp = self.imp.borrow_mut();
        // What is handed out is a tree: changes kept aside for the light
        // tree are folded into it first (the writer's thread).
        if imp.writing && imp.read_only_revision.is_none() {
            imp.fold_tree(LIGHT_TREE)?;
        }
        let (session, revision) = imp.reading()?;
        light_auth(session, revision, LightPart::AuthPrevious)
    }
    /// The auth services of the newest consensus of the block this database
    /// was opened on (its light tree, `00`), likewise.
    pub fn get_base_auth_services(&self) -> Result<Option<ConstRevisionPtr>> {
        let imp = self.imp.borrow();
        let (session, _) = imp.reading()?;
        light_auth(session, &imp.base_revision, LightPart::AuthCurrent)
    }
    /// Replaces the auth services of the outgoing producers by the `native`
    /// rows of `revision`, which holds auth services only (what
    /// [`Database::get_prev_auth_services`] and
    /// [`Database::get_base_auth_services`] give, or a revision made by
    /// `copy_services`). `None` empties them.
    pub fn set_prev_auth_services(&self, revision: Option<&ConstRevisionPtr>) -> Result<()> {
        self.imp
            .borrow_mut()
            .set_light_auth(LightPart::AuthPrevious, revision.map(|r| &**r))
    }

    // Manage access to subjective database

    pub fn checkout_empty_subjective(&self) -> Result<()> {
        self.imp.borrow_mut().checkout_empty_subjective()
    }
    /// A section on the node-local databases: the way to write them. It
    /// holds their write lock from here to its commit or abort. Reading
    /// needs no section: outside one, a read is of what was published last.
    pub fn checkout_subjective(&self) -> Result<()> {
        self.imp.borrow_mut().checkout_subjective()
    }
    pub fn commit_subjective(&self) -> Result<bool> {
        self.imp.borrow_mut().commit_subjective(None)
    }
    /// C++ `commitSubjective(sockets, closing)`. `false`: a socket change
    /// of the section could not be applied; nothing was published and the
    /// section is open again on what is published.
    ///
    /// `Socket::on_lock` and `Socket::on_close` can be called from here;
    /// they must not use this database.
    pub fn commit_subjective_sockets(
        &self,
        sockets: &Sockets,
        closing: &SocketAutoCloseSet,
    ) -> Result<bool> {
        self.imp
            .borrow_mut()
            .commit_subjective(Some((sockets, closing)))
    }
    /// C++ `Database::socketSetFlags`: at once outside a section, with the
    /// section's publication inside one.
    pub fn socket_set_flags(
        &self,
        socket: i32,
        mask: u32,
        value: u32,
        sockets: &Sockets,
        closing: &SocketAutoCloseSet,
    ) -> Result<i32> {
        self.imp
            .borrow_mut()
            .socket_set_flags(socket, mask, value, sockets, closing)
    }
    /// C++ `Database::socketEnableP2P`: the socket is handed to the peer
    /// manager, at once outside a section, with the section's publication
    /// inside one. The value is a WASI error number, 0 for none.
    pub fn socket_enable_p2p(&self, socket: i32, sockets: &Sockets) -> Result<i32> {
        self.imp.borrow_mut().socket_enable_p2p(socket, sockets)
    }
    pub fn abort_subjective(&self) -> Result<()> {
        self.imp.borrow_mut().abort_subjective()
    }
    /// Used to ensure that checkout and commit are run in the same action
    pub fn save_subjective(&self) -> usize {
        self.imp.borrow_mut().save_subjective()
    }
    pub fn restore_subjective(&self, depth: usize) -> Result<()> {
        self.imp.borrow_mut().restore_subjective(depth)
    }

    pub fn clear_temporary(&self) -> Result<()> {
        self.imp.borrow_mut().clear_temporary()
    }

    pub fn kv_put_raw(&self, db: DbId, key: &[u8], value: &[u8]) -> Result<()> {
        if is_node_record(db) {
            return fail(NODE_RECORD_WRITE);
        }
        if self.fail_next_put.replace(false) {
            return Err(Error::Storage(storage::Error::Io(
                "the store failed (as a test asked)".into(),
                std::io::Error::other("input/output error"),
            )));
        }
        let mut imp = self.imp.borrow_mut();
        let session = imp.writing()?;
        if is_independent(db) {
            imp.subjective_write()?;
        }
        if is_persistent(db) {
            imp.persistent_begin()?;
        }
        if is_memory(db) {
            return imp.memory_write(db, key, Some(value));
        }
        if kept_aside(db) {
            // On a thread that is not the writer the changes stay aside
            // like anywhere else and are dropped with the session (a query
            // that writes the chain's state writes to nothing); only making
            // trees of them is refused (`fold`).
            if !imp.detached {
                session.require_writable()?;
            }
            // No store work happens here, but every storage call is a point
            // where an exhausted budget stops the caller.
            accounting::check()?;
            let limit = imp.change_limit;
            let place = chain_place(imp.work.native_prefix, db);
            // Before the put, so that no stretch says the key is not there
            // however the put ends
            let stretches = imp.walked[place.tree].get_mut();
            if !stretches.empty() {
                with_placed(place.prefix, key, |key| stretches.put(key));
            }
            let changes = &mut imp.pending[place.tree];
            with_placed(place.prefix, key, |key| changes.put(key, value))?;
            let bytes = changes.bytes();
            // The change is made: if it is of a code row or of a row of
            // code entries, the end of the block looks at its account.
            if let Some(account) = crate::deployments::candidate(db, key) {
                imp.deployment_candidates.push(account);
            }
            if db == DbId::MerkleRows {
                match key.try_into() {
                    Ok(path) => imp.merkle_written.push(path),
                    Err(_) => return fail("a merkle row's key is not a path"),
                }
            }
            // Logged before the limit is judged: the change is made by now,
            // and the log holds every change made. (A session that is
            // abandoned for the limit cuts its records with its changes.)
            if crate::state_delta::is_covered(db) {
                if let Some(log) = &mut imp.write_log {
                    log.append(db, key, Some(value));
                }
            }
            if limit.is_some_and(|limit| bytes > limit) {
                return fail(CHANGE_LIMIT_EXCEEDED);
            }
            // (Folding early only bounds memory. A thread that is not the
            // writer makes no trees and drops its changes with the
            // session, so there they stay aside whatever their size: a
            // run on such a thread never fails for having written much.)
            if bytes > imp.fold_bytes && !imp.detached && imp.owned[place.tree].is_none() {
                imp.fold(false)?;
            }
        } else if imp.detached && db == DbId::Temporary {
            imp.temp_pending.put(key, value)?;
        } else {
            let prefix = is_persistent(db).then(|| persistent_prefix(db));
            let root = imp.db_root_mut(db);
            with_placed(prefix, key, |key| session.upsert(root, key, value))?;
        }
        Ok(())
    }

    pub fn kv_remove_raw(&self, db: DbId, key: &[u8]) -> Result<()> {
        if is_node_record(db) {
            return fail(NODE_RECORD_WRITE);
        }
        let mut imp = self.imp.borrow_mut();
        let session = imp.writing()?;
        if is_independent(db) {
            imp.subjective_write()?;
        }
        if is_persistent(db) {
            imp.persistent_begin()?;
        }
        if is_memory(db) {
            return imp.memory_write(db, key, None);
        }
        if kept_aside(db) {
            if !imp.detached {
                session.require_writable()?;
            }
            accounting::check()?;
            let place = chain_place(imp.work.native_prefix, db);
            let changes = &mut imp.pending[place.tree];
            with_placed(place.prefix, key, |key| changes.erase(key));
            if let Some(account) = crate::deployments::candidate(db, key) {
                imp.deployment_candidates.push(account);
            }
            if db == DbId::MerkleRows {
                match key.try_into() {
                    Ok(path) => imp.merkle_written.push(path),
                    Err(_) => return fail("a merkle row's key is not a path"),
                }
            }
            if crate::state_delta::is_covered(db) {
                if let Some(log) = &mut imp.write_log {
                    log.append(db, key, None);
                }
            }
        } else if imp.detached && db == DbId::Temporary {
            imp.temp_pending.erase(key);
        } else {
            let prefix = is_persistent(db).then(|| persistent_prefix(db));
            let root = imp.db_root_mut(db);
            with_placed(prefix, key, |key| session.remove(root, key))?;
        }
        Ok(())
    }

    /// The accounts whose code row or row of code entries the open write
    /// session put or removed, each once, and none of a nested session
    /// that was abandoned: what the end of a block makes leaves of the
    /// state tree for (`deployments::finish`). They are taken: asked
    /// again, the answer is what was written since.
    pub(crate) fn take_deployment_candidates(&self) -> std::collections::BTreeSet<u64> {
        let mut imp = self.imp.borrow_mut();
        debug_assert!(imp.frames.is_empty(), "a transaction is still open");
        std::mem::take(&mut imp.deployment_candidates)
            .into_iter()
            .collect()
    }

    /// The paths of `DbId::MerkleRows` the open write session wrote, in
    /// the order written. They are taken.
    pub(crate) fn take_merkle_written(&self) -> Vec<psibase_provable::Hash> {
        std::mem::take(&mut self.imp.borrow_mut().merkle_written)
    }
    /// Appends a leaf to the events of the block the write session is of.
    /// Returns its place.
    pub(crate) fn push_merkle_event(&self, leaf: psibase_provable::Hash) -> u32 {
        let events = &mut self.imp.borrow_mut().merkle_events;
        events.push(leaf);
        (events.len() - 1) as u32
    }
    /// How many entries and how many events the session has made.
    pub(crate) fn merkle_counts(&self) -> [usize; 2] {
        let imp = self.imp.borrow();
        [imp.merkle_written.len(), imp.merkle_events.len()]
    }
    pub(crate) fn take_merkle_events(&self) -> Vec<psibase_provable::Hash> {
        std::mem::take(&mut self.imp.borrow_mut().merkle_events)
    }

    pub fn kv_get_raw(&self, db: DbId, key: &[u8]) -> Result<Option<Vec<u8>>> {
        if is_persistent(db) {
            self.imp.borrow_mut().persistent_begin()?;
        }
        let imp = self.imp.borrow();
        let (session, revision) = imp.reading()?;
        if is_memory(db) {
            return imp.memory_read(db, |base, layers| {
                memory::get(base, layers, key).map(<[u8]>::to_vec)
            });
        }
        let root = imp.db_root(revision, db);
        let mut value = Vec::new();
        let found = with_placed(DatabaseImpl::db_prefix(revision, db), key, |key| match imp
            .pending_for(db)
        {
            Some(pending) => session.get_through(&root, pending, key, Some(&mut value)),
            None => session.get_into(&root, key, Some(&mut value), None),
        })?;
        Ok(found.then_some(value))
    }

    /// Whether the key exists. Without copying the value.
    pub fn kv_contains(&self, db: DbId, key: &[u8]) -> Result<bool> {
        if is_persistent(db) {
            self.imp.borrow_mut().persistent_begin()?;
        }
        let imp = self.imp.borrow();
        let (session, revision) = imp.reading()?;
        if is_memory(db) {
            return imp.memory_read(db, |base, layers| memory::get(base, layers, key).is_some());
        }
        let root = imp.db_root(revision, db);
        Ok(with_placed(
            DatabaseImpl::db_prefix(revision, db),
            key,
            |key| match imp.pending_for(db) {
                Some(pending) => session.get_through(&root, pending, key, None),
                None => session.get_into(&root, key, None, None),
            },
        )?)
    }

    /// The first row whose key is `>= key`, if that key is at least
    /// `match_key_size` long and agrees with `key` on that many bytes.
    pub fn kv_greater_equal_raw(
        &self,
        db: DbId,
        key: &[u8],
        match_key_size: usize,
    ) -> Result<Option<KvResult>> {
        if is_persistent(db) {
            self.imp.borrow_mut().persistent_begin()?;
        }
        let imp = self.imp.borrow();
        let (session, revision) = imp.reading()?;
        if is_memory(db) {
            let found = imp.memory_seek(db, key, Seek::Lower(match_key_size))?;
            return Ok(found.and_then(|r| matched(true, r.key, r.value, key, match_key_size)));
        }
        let root = imp.db_root(revision, db);
        let prefix = DatabaseImpl::db_prefix(revision, db);
        let (mut k, mut v) = (Vec::new(), Vec::new());
        // (under a prefix the row must be the database's: its byte is one
        // more that has to agree)
        let match_size = match_key_size + usize::from(prefix.is_some());
        with_placed(prefix, key, |key| {
            let found = match imp.pending_for(db) {
                Some(pending) => session.get_greater_equal_through(
                    &root,
                    pending,
                    key,
                    match_size,
                    Some(&mut k),
                    Some(&mut v),
                    imp.walked_for(db).as_deref_mut(),
                )?,
                None => session.get_greater_equal(
                    &root,
                    key,
                    match_size,
                    Some(&mut k),
                    Some(&mut v),
                    None,
                )?,
            };
            Ok(unplaced(prefix, matched(found, k, v, key, match_size)))
        })
    }

    /// The key of the first row whose key is `>= key`, under the condition
    /// of [`kv_greater_equal_raw`](Self::kv_greater_equal_raw). The value
    /// is not copied.
    pub fn kv_greater_equal_key(
        &self,
        db: DbId,
        key: &[u8],
        match_key_size: usize,
    ) -> Result<Option<Vec<u8>>> {
        if is_persistent(db) {
            self.imp.borrow_mut().persistent_begin()?;
        }
        let imp = self.imp.borrow();
        let (session, revision) = imp.reading()?;
        if is_memory(db) {
            let found = imp.memory_seek(db, key, Seek::Lower(match_key_size))?;
            return Ok(found
                .and_then(|r| matched(true, r.key, Vec::new(), key, match_key_size))
                .map(|row| row.key));
        }
        let root = imp.db_root(revision, db);
        let prefix = DatabaseImpl::db_prefix(revision, db);
        let mut k = Vec::new();
        let match_size = match_key_size + usize::from(prefix.is_some());
        with_placed(prefix, key, |key| {
            let found = match imp.pending_for(db) {
                Some(pending) => session.get_greater_equal_through(
                    &root,
                    pending,
                    key,
                    match_size,
                    Some(&mut k),
                    None,
                    imp.walked_for(db).as_deref_mut(),
                )?,
                None => {
                    session.get_greater_equal(&root, key, match_size, Some(&mut k), None, None)?
                }
            };
            let row = unplaced(prefix, matched(found, k, Vec::new(), key, match_size));
            Ok(row.map(|row| row.key))
        })
    }

    /// The last row whose key is `< key`, under the same condition.
    pub fn kv_less_than_raw(
        &self,
        db: DbId,
        key: &[u8],
        match_key_size: usize,
    ) -> Result<Option<KvResult>> {
        if is_persistent(db) {
            self.imp.borrow_mut().persistent_begin()?;
        }
        let imp = self.imp.borrow();
        let (session, revision) = imp.reading()?;
        if is_memory(db) {
            let found = imp.memory_seek(db, key, Seek::Less(match_key_size))?;
            return Ok(found.and_then(|r| matched(true, r.key, r.value, key, match_key_size)));
        }
        let root = imp.db_root(revision, db);
        let prefix = DatabaseImpl::db_prefix(revision, db);
        let (mut k, mut v) = (Vec::new(), Vec::new());
        let match_size = match_key_size + usize::from(prefix.is_some());
        with_placed(prefix, key, |key| {
            let found = match imp.pending_for(db) {
                Some(pending) => session.get_less_than_through(
                    &root,
                    pending,
                    key,
                    match_size,
                    Some(&mut k),
                    Some(&mut v),
                    imp.walked_for(db).as_deref_mut(),
                )?,
                None => session.get_less_than(
                    &root,
                    key,
                    match_size,
                    Some(&mut k),
                    Some(&mut v),
                    None,
                )?,
            };
            Ok(unplaced(prefix, matched(found, k, v, key, match_size)))
        })
    }

    /// The last row whose key starts with `key`.
    pub fn kv_max_raw(&self, db: DbId, key: &[u8]) -> Result<Option<KvResult>> {
        if is_persistent(db) {
            self.imp.borrow_mut().persistent_begin()?;
        }
        let imp = self.imp.borrow();
        let (session, revision) = imp.reading()?;
        if is_memory(db) {
            return imp.memory_seek(db, key, Seek::Max);
        }
        let root = imp.db_root(revision, db);
        let prefix = DatabaseImpl::db_prefix(revision, db);
        let (mut k, mut v) = (Vec::new(), Vec::new());
        with_placed(prefix, key, |key| {
            let found = match imp.pending_for(db) {
                Some(pending) => session.get_max_through(
                    &root,
                    pending,
                    key,
                    Some(&mut k),
                    Some(&mut v),
                    imp.walked_for(db).as_deref_mut(),
                )?,
                None => session.get_max(&root, key, Some(&mut k), Some(&mut v), None)?,
            };
            Ok(unplaced(
                prefix,
                found.then_some(KvResult { key: k, value: v }),
            ))
        })
    }

    /// C++ `kvPut(db, key, value)`: the key in key encoding, the value in
    /// PSSZ.
    pub fn kv_put<K, V>(&self, db: DbId, key: &K, value: &V) -> Result<()>
    where
        K: psio::key::KeyPack + ?Sized,
        V: psio::pssz::PsszPack<psio::pssz::Pssz> + ?Sized,
    {
        self.kv_put_raw(db, &psio::to_key(key), &psio::to_pssz(value))
    }
    pub fn kv_remove<K: psio::key::KeyPack + ?Sized>(&self, db: DbId, key: &K) -> Result<()> {
        self.kv_remove_raw(db, &psio::to_key(key))
    }
    /// Writes a block to the block log, in the form blocks are stored in
    /// (`psibase::to_stored`; doc/consensus/block-sections.md, section 11).
    /// Every write of a block to the log is this one.
    /// P: the row of a block that was received, made of the bytes it came
    /// as (`psibase::stored_from_packed`).
    pub fn put_block_row(&self, num: psibase::BlockNum, row: &[u8]) -> Result<()> {
        self.kv_put_raw(DbId::BlockLog, &psio::to_key(&num), row)
    }
    pub fn put_block(&self, block: &psibase::Block) -> Result<()> {
        self.kv_put_raw(
            DbId::BlockLog,
            &psio::to_key(&block.header.blockNum),
            &psibase::to_stored(block),
        )
    }
    /// A block of the block log (`psibase::from_stored`). A row that is
    /// not a stored block is an error.
    pub fn get_block(&self, num: psibase::BlockNum) -> Result<Option<psibase::Block>> {
        match self.kv_get_raw(DbId::BlockLog, &psio::to_key(&num))? {
            None => Ok(None),
            Some(row) => psibase::from_stored(&row)
                .map(Some)
                .map_err(|e| Error::Message(format!("block {num}: {e}"))),
        }
    }
    /// The header of a block of the block log. Nothing of the block is
    /// decompressed.
    pub fn get_block_header(&self, num: psibase::BlockNum) -> Result<Option<psibase::BlockHeader>> {
        match self.kv_get_raw(DbId::BlockLog, &psio::to_key(&num))? {
            None => Ok(None),
            Some(row) => psibase::stored_header(&row)
                .map(Some)
                .map_err(|e| Error::Message(format!("block {num}: {e}"))),
        }
    }
    /// The id of a block of the block log, from its header's bytes as they
    /// lie in the row (P of doc/consensus/header-v2.md).
    pub fn stored_block_id(&self, num: psibase::BlockNum) -> Result<Option<psibase::Checksum256>> {
        match self.kv_get_raw(DbId::BlockLog, &psio::to_key(&num))? {
            None => Ok(None),
            Some(row) => psibase::stored_block_id(&row)
                .map(Some)
                .map_err(|e| Error::Message(format!("block {num}: {e}"))),
        }
    }
    /// C++ `kvGet<V>(db, key)`. The C++ decodes the row as trusted bytes;
    /// here a row that is not a `V` is an error.
    pub fn kv_get<V, K>(&self, db: DbId, key: &K) -> Result<Option<V>>
    where
        K: psio::key::KeyPack + ?Sized,
        V: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>,
    {
        match self.kv_get_raw(db, &psio::to_key(key))? {
            None => Ok(None),
            Some(bytes) => psio::from_pssz(&bytes)
                .map(Some)
                .map_err(|e| Error::Message(format!("row does not decode: {e}"))),
        }
    }
    pub fn kv_get_or_default<V, K>(&self, db: DbId, key: &K) -> Result<V>
    where
        K: psio::key::KeyPack + ?Sized,
        V: psio::pssz::PsszPack<psio::pssz::Pssz>
            + psio::pssz::PsszUnpack<psio::pssz::Pssz>
            + Default,
    {
        Ok(self.kv_get(db, key)?.unwrap_or_default())
    }

    /// From now on a write that leaves one tree of the chain's state (the
    /// objective databases together; the event index) with more than
    /// `limit` bytes of changes kept aside in this session fails
    /// ([`CHANGE_LIMIT_EXCEEDED`]). `None`: no limit (a block). What a
    /// speculative run is given ([`SPECULATIVE_CHANGE_LIMIT`]): its changes
    /// are never written, so nothing else bounds what it holds in memory
    /// but its time limit; the bound and the failure are the same on the
    /// node thread and on a worker.
    pub fn set_change_limit(&self, limit: Option<u64>) {
        self.imp.borrow_mut().change_limit = limit;
    }

    pub fn set_callback_flags(&self, flags: CallbackFlags) {
        self.imp.borrow_mut().callback_flags |= flags;
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        self.imp.get_mut().release_subjective();
    }
}

fn matched(
    found: bool,
    k: Vec<u8>,
    v: Vec<u8>,
    key: &[u8],
    match_key_size: usize,
) -> Option<KvResult> {
    // (the caller has checked `match_key_size <= key.len()`: C++ kvGreaterEqual,
    // "matchKeySize is larger than key"; a larger one matches nothing here)
    //
    // The search was given `match_key_size` and looked at no key that does
    // not agree with `key` on that many bytes (`psinode_storage::memory::
    // Seek::range`): a row it found passes this test, which is kept as the
    // statement of what the caller is promised.
    let agrees = k.len() >= match_key_size
        && key.len() >= match_key_size
        && k[..match_key_size] == key[..match_key_size];
    debug_assert!(!found || agrees, "a search found a row outside its range");
    if !found || !agrees {
        return None;
    }
    Some(KvResult { key: k, value: v })
}
