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
//! * the store's top root (engine root 0): key `00` is the head revision,
//!   key `01 ‖ blockId` the revision of that block; each is a *root list* of
//!   the six chain databases (`DbId` 0..=5), in `DbId` order;
//! * the store's local root (engine root 1): key `02` is the root list of the
//!   two persistent node-local databases (`subjective`, `nativeSubjective`);
//! * `session` and `nativeSession` are trees of the same store that no root
//!   refers to: they are gone when the process is;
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
//!   `subjectiveSnapshotMutex` are not ported. `topMutex` is a mutex here
//!   too, taken only by the writer when it publishes;
//! * a [`SharedDatabase`] is **one thread's handle** of that state (it is
//!   not `Send`): it carries the thread's storage session, its readers of
//!   the two published values with the thread's own copies, and the
//!   callbacks, which are closures of the node thread. The thread that
//!   opened the store has the writer. Another thread gets its handle from a
//!   [`SharedDatabaseRef`] (`Send + Sync + Clone`):
//!   `shared.share()` there, `.attach()` on the new thread. Such a handle
//!   reads everything and writes nothing: `set_head`, a write of a
//!   node-local row and the publication of a section fail in the storage
//!   session, before anything is changed;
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

use psibase::{snapshot_key, status_key, Checksum256, DbId, StatusRow};
use psinode_storage as storage;
use crate::socket::{SocketAutoCloseSet, SocketChange, Sockets};
use psinode_storage::{accounting, Delta, Mark, SharedRoot};
use crate::published::{Published, Reader};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const REVISION_HEAD_PREFIX: u8 = 0;
const REVISION_BY_ID_PREFIX: u8 = 1;
const SUBJECTIVE_PREFIX: u8 = 2;

/// `revisionHeadKey`: where the head revision is in the top root.
pub const REVISION_HEAD_KEY: [u8; 1] = [REVISION_HEAD_PREFIX];
/// `subjectiveKey`: where the persistent node-local databases are in the
/// local root.
pub const SUBJECTIVE_KEY: [u8; 1] = [SUBJECTIVE_PREFIX];

// It is not consensus, so it's somewhat safe to change it.
const MAX_SUBJECTIVE_TRANSACTION_DEPTH: usize = 8;

/// `numChainDatabases`.
pub const NUM_CHAIN_DATABASES: usize = DbId::NUM_CHAIN_DATABASES as usize;
/// `numIndependentDatabases`.
pub const NUM_INDEPENDENT_DATABASES: usize =
    (DbId::END_INDEPENDENT - DbId::BEGIN_INDEPENDENT) as usize;
const NUM_PERSISTENT_DATABASES: usize = (DbId::END_PERSISTENT - DbId::BEGIN_INDEPENDENT) as usize;

/// `revisionById`: where the revision of a block is in the top root.
pub fn revision_by_id(block_id: &Checksum256) -> [u8; 33] {
    let mut result = [0u8; 33];
    result[0] = REVISION_BY_ID_PREFIX;
    result[1..].copy_from_slice(block_id);
    result
}

fn is_independent(db: DbId) -> bool {
    (db as u32) >= DbId::BEGIN_INDEPENDENT && (db as u32) < DbId::END_INDEPENDENT
}
fn independent_index(db: DbId) -> usize {
    debug_assert!(is_independent(db));
    (db as u32 - DbId::BEGIN_INDEPENDENT) as usize
}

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

/// Service code epochs (gofractally/psibase#2402; C++ `newCodeEpoch` in
/// `usePsitri.cpp`).
///
/// Opening a service reads its code row and checks that the code record the
/// row names exists: rows of the tables `CODE_TABLE` and
/// `CODE_BY_HASH_TABLE`, in `native` for the chain's services and in
/// `nativeSubjective` for the node's own. They change only when code is
/// set, and were read for every service in every execution context. An
/// epoch names one content of those two tables of one database, so that
/// what an open found can be remembered (`execution_context.rs`) for as long
/// as the epoch a context reads at is the same:
///
/// > two reads at the same epoch, which is not 0, see the same rows of the
/// > two tables.
///
/// An epoch is a number taken from this counter, never used twice in the
/// process. It is taken when a state is made whose two tables are not known
/// to equal those of a state that has one: a revision read from the store,
/// a revision written by a session that wrote a key of the two tables, the
/// node-local databases when they are opened and each time a key of the two
/// tables in `nativeSubjective` is published. A state made from another
/// without such a write keeps the other's epoch. 0 is "not known": nothing
/// is remembered at 0.
///
/// The counter is touched when an epoch is taken (opening the store, a
/// block or a publication that sets code), never to read one.
///
/// What the argument rests on, and what a change here must keep:
///
/// - a [`Revision`] is immutable once it is shared ([`ConstRevisionPtr`]),
///   and so are the trees its roots name: an edit makes new roots;
/// - a `Revision` with trees can only be made in this file (its fields are
///   private; outside it there is only `Revision::default()`, which is
///   empty and has epoch 0). The places are `clone_revision`, `unshared`,
///   `load_revision`, `empty_revision` and `get_prev_auth_services`; the
///   last two leave the epoch 0, `load_revision` takes a new one,
///   `unshared` copies it with the same trees, and `clone_revision` copies
///   it and is followed, in `write_revision` and `modified_revision`, by
///   `state_code_epoch`, which keeps it only for a session that wrote no
///   key of the two tables;
/// - a chain database changes only through `kv_put_raw` and
///   `kv_remove_raw`, the roll back of a nested session, and `adopt_root`;
///   the published node-local roots only through `kv_write_subjective` and
///   `publish_subjective`, which publish the roots and their epoch as one
///   value ([`PublishedSubjective`]): a reader has the epoch of the roots
///   it has.
///
/// Whoever adds another way to make a `Revision` or to change one of these
/// databases has to give it an epoch by the same rule.
static LAST_CODE_EPOCH: AtomicU64 = AtomicU64::new(0);
fn new_code_epoch() -> u64 {
    LAST_CODE_EPOCH.fetch_add(1, Ordering::Relaxed) + 1
}
/// Whether a key of a native database is of the two tables an epoch covers.
/// A key too short to name its table is taken to be.
fn is_code_key(key: &[u8]) -> bool {
    match key {
        [high, low, ..] => {
            let table = u16::from_be_bytes([*high, *low]);
            table == psibase::CODE_TABLE || table == psibase::CODE_BY_HASH_TABLE
        }
        _ => true,
    }
}

pub type Writer = storage::WriteSession;
/// C++ `std::shared_ptr<Writer>`: a writer is a handle, copies are the same
/// writer.
pub type WriterPtr = storage::WriteSession;
pub type DbPtr = SharedRoot;
pub type IndependentRevision = [DbPtr; NUM_INDEPENDENT_DATABASES];

/// C++ `Revision`: the six trees of the chain databases at one block.
#[derive(Default)]
pub struct Revision {
    roots: [SharedRoot; NUM_CHAIN_DATABASES],
    /// The epoch of the code tables of `roots[native]` (see
    /// [`new_code_epoch`]).
    code_epoch: u64,
}
pub type ConstRevisionPtr = Arc<Revision>;

impl Revision {
    fn clone_revision(&self) -> Revision {
        Revision {
            roots: self.roots.clone(),
            code_epoch: self.code_epoch,
        }
    }
    /// The same trees behind handles of this thread's own
    /// (`SharedRoot::unshared`): copying and dropping them writes no line
    /// another thread writes.
    fn unshared(&self) -> Revision {
        Revision {
            roots: std::array::from_fn(|i| self.roots[i].unshared()),
            code_epoch: self.code_epoch,
        }
    }
    /// The tree of one chain database.
    pub fn root(&self, db: DbId) -> &SharedRoot {
        &self.roots[db as usize]
    }
}

fn load_revision(
    s: &storage::ReadSession,
    top_root: &SharedRoot,
    key: &[u8],
    null_if_not_found: bool,
) -> Result<Option<Revision>> {
    let mut revision = Revision::default();
    let mut roots = Vec::new();
    if s.get_into(top_root, key, None, Some(&mut roots))? {
        check(
            roots.len() == NUM_CHAIN_DATABASES,
            "wrong number of roots in database",
        )?;
        for (slot, root) in revision.roots.iter_mut().zip(roots) {
            *slot = root;
        }
    } else if null_if_not_found {
        return Ok(None);
    }
    // Read from the store: nothing says which revision in memory it equals.
    revision.code_epoch = new_code_epoch();
    Ok(Some(revision))
}

/// Checks a `HostConfigRow`'s JSON before it is stored; the error is the
/// reason it is refused.
pub type ValidateHostConfig = Box<dyn Fn(&[u8]) -> std::result::Result<(), String>>;

/// Certain rows may trigger callbacks when they are written.
#[derive(Default)]
pub struct DatabaseCallbacks {
    pub next_transaction: Option<Box<dyn Fn()>>,
    pub run_queue: Option<Box<dyn Fn()>>,
    pub validate_host_config: Option<ValidateHostConfig>,
    pub host_config: Option<Box<dyn Fn()>>,
    pub shutdown: Option<Box<dyn Fn()>>,
    /// C++ `socketOpen`: opens an outgoing connection for the packed
    /// arguments of the native function (`HttpRequest`, `Option<TLSInfo>`,
    /// `Option<SocketEndpoint>`) and gives its socket to `add`, once,
    /// before it returns.
    pub socket_open: Option<SocketOpen>,
    /// C++ `socketP2P`: a socket that became a peer connection.
    pub socket_p2p: Option<Box<crate::socket::SocketP2P>>,
}

/// See [`DatabaseCallbacks::socket_open`].
pub type SocketOpen = Box<
    dyn Fn(
        &[u8],
        &mut dyn FnMut(&Rc<dyn crate::socket::Socket>) -> crate::error::Result<()>,
    ) -> crate::error::Result<()>,
>;

/// `DatabaseCallbacks::Flags`.
pub type CallbackFlags = u32;

impl DatabaseCallbacks {
    pub const NEXT_TRANSACTION_FLAG: CallbackFlags = 1;
    pub const RUN_QUEUE_FLAG: CallbackFlags = 2;
    pub const HOST_CONFIG_FLAG: CallbackFlags = 4;
    pub const SHUTDOWN_FLAG: CallbackFlags = 8;

    pub fn run(&self, flags: &mut CallbackFlags) {
        for (flag, callback) in [
            (Self::NEXT_TRANSACTION_FLAG, &self.next_transaction),
            (Self::RUN_QUEUE_FLAG, &self.run_queue),
            (Self::HOST_CONFIG_FLAG, &self.host_config),
            (Self::SHUTDOWN_FLAG, &self.shutdown),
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

/// The write lock of the node-local (subjective) databases
/// (gofractally/psibase#2276). Whoever may change them holds it for as long
/// as it works on them: a section of a service from its start to its commit
/// or abort, native code for the one row it puts or removes. Reading never
/// takes it.
///
/// A section runs service code while it holds the lock, and native code
/// reached from that service code that tried to write the databases directly
/// would wait for itself for ever. That is refused with an error instead. On
/// one thread every second `lock` is that case.
#[derive(Default)]
struct WriteLock {
    held: AtomicBool,
}
impl WriteLock {
    fn lock(&self) -> Result<()> {
        if self.held.swap(true, Ordering::Acquire) {
            return fail(
                "the node-local database was written directly inside a section that is writing it",
            );
        }
        Ok(())
    }
    fn unlock(&self) {
        self.held.store(false, Ordering::Release);
    }
}

/// What every thread shares of a store. `Send + Sync`.
struct SharedDatabaseImpl {
    trie: storage::Database,
    /// C++ `topMutex`. The writer's: taken when it publishes a head or a
    /// revision and when it looks a revision up, never by a query.
    top_root: Mutex<SharedRoot>,
    /// C++ `head` under `headMutex`.
    head: Arc<Published<ConstRevisionPtr>>,
    subjective_mutex: WriteLock,
    /// C++ `subjective` and `subjectiveCodeEpoch` under
    /// `subjectiveSnapshotMutex`.
    subjective: Arc<Published<PublishedSubjective>>,
}

/// The published node-local databases and the epoch of the code tables of
/// their `nativeSubjective` (see [`new_code_epoch`]): one value, so whoever
/// takes the roots has the epoch of those roots.
#[derive(Clone, Default)]
struct PublishedSubjective {
    roots: IndependentRevision,
    code_epoch: u64,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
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
    subjective: RefCell<Cached<PublishedSubjective>>,
    /// The thread's storage session: the store's writer on the thread that
    /// opened it, a session that only reads on any other.
    session: storage::WriteSession,
    writer: bool,
    stats: Cell<SubjectiveStats>,
    /// On a thread that is not the writer: what this thread ran needs the
    /// node thread (it wrote a node-local row, named a socket of another
    /// thread, opened a connection). See [`SharedDatabase::needs_node`].
    needs_node: Cell<bool>,
    /// On a thread that is not the writer: the rows of `nativeSession` that
    /// are this thread's own (the rows of the sockets of the requests it is
    /// serving). Read merged over what is published, on this thread only.
    thread_rows: RefCell<Delta>,
    thread_row_count: Cell<usize>,
}

/// The text of the failure of something only the node thread can do.
pub const NEEDS_NODE_THREAD: &str = "needs the node thread";

impl Local {
    fn new(imp: &SharedDatabaseImpl, session: storage::WriteSession, writer: bool) -> Result<Local> {
        Ok(Local {
            callbacks: RefCell::new(None),
            head: RefCell::new(Cached::new(&imp.head)?),
            subjective: RefCell::new(Cached::new(&imp.subjective)?),
            session,
            writer,
            stats: Cell::new(SubjectiveStats::default()),
            needs_node: Cell::new(false),
            thread_rows: RefCell::new(Delta::new()),
            thread_row_count: Cell::new(0),
        })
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
        let top_root = s.get_top_root();
        let head = load_revision(&s, &top_root, &REVISION_HEAD_KEY, false)?.expect("not null");

        // Persistent subjective state lives under the store's local root: it
        // is published without flushing and without touching the consensus
        // manifest. (A store written before the local root existed kept it in
        // the top root.)
        let mut subjective = IndependentRevision::default();
        let mut roots = Vec::new();
        if s.get_into(&s.get_local_root(), &SUBJECTIVE_KEY, None, Some(&mut roots))?
            || s.get_into(&top_root, &SUBJECTIVE_KEY, None, Some(&mut roots))?
        {
            check(
                roots.len() == NUM_PERSISTENT_DATABASES,
                "Wrong number of subjective databases",
            )?;
            for (slot, root) in subjective.iter_mut().zip(roots) {
                *slot = root;
            }
        }
        Ok(SharedDatabaseImpl {
            trie,
            top_root: Mutex::new(top_root),
            head: Arc::new(Published::new(Arc::new(head))),
            subjective_mutex: WriteLock::default(),
            subjective: Arc::new(Published::new(PublishedSubjective {
                roots: subjective,
                code_epoch: new_code_epoch(),
            })),
        })
    }

    fn get_top_root(&self) -> SharedRoot {
        locked(&self.top_root).clone()
    }
    fn owns(&self, session: &Writer) -> Result<()> {
        check(
            self.trie.owns(session),
            "writer belongs to another database view",
        )
    }

    fn set_head(&self, session: &Writer, r: ConstRevisionPtr) -> Result<()> {
        self.owns(session)?;
        let mut proposed = self.get_top_root();
        session.upsert_roots(&mut proposed, &REVISION_HEAD_KEY, &r.roots)?;
        // (C++: accounting::Publication from here)
        session.set_top_root(proposed.clone())?;
        *locked(&self.top_root) = proposed;
        self.head.publish(r);
        Ok(())
    }

    fn write_revision(&self, session: &Writer, block_id: &Checksum256, r: &Revision) -> Result<()> {
        self.owns(session)?;
        let mut proposed = self.get_top_root();
        session.upsert_roots(&mut proposed, &revision_by_id(block_id), &r.roots)?;
        session.set_top_root(proposed.clone())?;
        *locked(&self.top_root) = proposed;
        Ok(())
    }

    /// Publish the persistent subjective databases. Caller holds
    /// `subjective_mutex`. Independent of the top root: block publication and
    /// subjective commits only meet at the engine's single-writer step, never
    /// across a flush.
    fn publish_subjective(&self, session: &Writer, proposed: &IndependentRevision) -> Result<()> {
        let mut local = session.get_local_root();
        session.upsert_roots(
            &mut local,
            &SUBJECTIVE_KEY,
            &proposed[..NUM_PERSISTENT_DATABASES],
        )?;
        session.set_local_root(local)?;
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
    pub fn open(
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
    /// On a thread that is not the writer: whether something this thread
    /// ran since [`SharedDatabase::clear_needs_node`] could only be done by
    /// the node thread. Whatever ran failed at that point (with
    /// [`NEEDS_NODE_THREAD`]) and nothing of it left the thread; the caller
    /// gives the whole request to the node thread.
    pub fn needs_node(&self) -> bool {
        self.local.needs_node.get()
    }
    pub fn clear_needs_node(&self) {
        self.local.needs_node.set(false);
    }
    /// Says that what is running needs the node thread, and gives the
    /// error to fail it with.
    pub fn set_needs_node(&self) -> Error {
        self.local.needs_node.set(true);
        Error::Message(NEEDS_NODE_THREAD.to_string())
    }
    /// Drops this thread's own rows (after a request that was abandoned).
    pub fn clear_thread_rows(&self) {
        self.local.thread_rows.borrow_mut().clear();
        self.local.thread_row_count.set(0);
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
    /// node-local databases, as this thread's copy.
    fn get_native_subjective(&self, db: DbId) -> SharedRoot {
        self.with_subjective(|subjective| subjective.roots[independent_index(db)].clone())
    }
    /// The epoch of the code tables of the published `nativeSubjective`.
    fn subjective_code_epoch(&self) -> u64 {
        self.with_subjective(|subjective| subjective.code_epoch)
    }
    fn with_subjective<R>(&self, f: impl FnOnce(&PublishedSubjective) -> R) -> R {
        let writer = self.local.writer;
        let mut cached = self.local.subjective.borrow_mut();
        let before = cached.reader.seen();
        let value = cached.get(|published| {
            if writer {
                published.clone()
            } else {
                PublishedSubjective {
                    roots: std::array::from_fn(|i| published.roots[i].unshared()),
                    code_epoch: published.code_epoch,
                }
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
        let mut subjective = self.get_subjective();
        for session_root in &mut subjective[NUM_PERSISTENT_DATABASES..] {
            session_root.reset();
        }
        let trie = other.trie.clone_view();
        let session = trie.start_write_session();
        let imp = Arc::new(SharedDatabaseImpl {
            trie,
            top_root: Mutex::new(other.get_top_root()),
            head: Arc::new(Published::new(self.get_head())),
            subjective_mutex: WriteLock::default(),
            // (An epoch of its own: this database is published separately
            // from now on.)
            subjective: Arc::new(Published::new(PublishedSubjective {
                roots: subjective,
                code_epoch: new_code_epoch(),
            })),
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
    /// A writer with an engine session of its own, for the thread that calls
    /// this (`storage::OwnedWriter`). See [`Database::set_owned_writer`].
    pub fn create_owned_writer(&self) -> Result<Rc<storage::OwnedWriter>> {
        Ok(Rc::new(self.imp.trie.start_owned_writer()?))
    }
    pub fn set_head(&self, writer: &Writer, revision: ConstRevisionPtr) -> Result<()> {
        self.imp.set_head(writer, revision)
    }
    /// The revision stored for `block_id`, if there is one.
    pub fn get_revision(
        &self,
        writer: &Writer,
        block_id: &Checksum256,
    ) -> Result<Option<ConstRevisionPtr>> {
        self.imp.owns(writer)?;
        Ok(load_revision(
            writer,
            &self.imp.get_top_root(),
            &revision_by_id(block_id),
            true,
        )?
        .map(Arc::new))
    }

    /// Relies on block ids sorting by height (their first four bytes are the
    /// block number, big-endian).
    pub fn remove_revisions(&self, writer: &Writer, irreversible: &Checksum256) -> Result<()> {
        let imp = &self.imp;
        imp.owns(writer)?;
        let native_subjective = self.get_native_subjective(DbId::NativeSubjective);
        let mut proposed = imp.get_top_root();
        let mut key = vec![REVISION_BY_ID_PREFIX];
        let mut found = Vec::new();
        let mut has_irreversible = false;

        // Remove everything with a blockNum <= irreversible's, except
        // irreversible and saved snapshots.
        while writer.get_greater_equal(&proposed, &key, Some(&mut found), None, None)? {
            key.clone_from(&found);
            if key.len() != 1 + irreversible.len()
                || key[0] != REVISION_BY_ID_PREFIX
                || key[1..5] > irreversible[..4]
            {
                break;
            }
            let id: Checksum256 = key[1..].try_into().expect("checked");
            if id == *irreversible {
                has_irreversible = true;
            } else {
                let snapshot = psio::to_key(&snapshot_key(&id));
                if !writer.get_into(&native_subjective, &snapshot, None, None)? {
                    writer.remove(&mut proposed, &key)?;
                }
            }
            key.push(0);
        }

        if has_irreversible {
            // Remove everything with a blockNum > irreversible's which builds
            // on a block no longer present.
            let mut roots = Vec::new();
            let mut status_bytes = Vec::new();
            let sk = psio::to_key(&status_key());
            while writer.get_greater_equal(
                &proposed,
                &key,
                Some(&mut found),
                None,
                Some(&mut roots),
            )? {
                key.clone_from(&found);
                if key.len() != 1 + irreversible.len() || key[0] != REVISION_BY_ID_PREFIX {
                    break;
                }
                check(
                    roots.len() == NUM_CHAIN_DATABASES,
                    "wrong number of roots in fork",
                )?;
                if !writer.get_into(
                    &roots[StatusRow::DB as usize],
                    &sk,
                    Some(&mut status_bytes),
                    None,
                )? {
                    return fail("Status row missing in fork");
                }
                // (C++: psio::trusted; a row that does not decode is an error here)
                let status: StatusRow = psio::from_pssz(&status_bytes)
                    .map_err(|e| Error::Message(format!("Status row in fork: {e}")))?;
                let Some(head) = &status.head else {
                    return fail("Status row is missing head information in fork");
                };
                if !writer.get_into(
                    &proposed,
                    &revision_by_id(&head.header.previous),
                    None,
                    None,
                )? {
                    writer.remove(&mut proposed, &key)?;
                }
                key.push(0);
            }
        }

        writer.set_top_root(proposed.clone())?;
        *locked(&imp.top_root) = proposed;
        Ok(())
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
    pub fn kv_get_subjective(
        &self,
        reader: &Writer,
        db: DbId,
        key: &[u8],
    ) -> Result<Option<Vec<u8>>> {
        self.imp.owns(reader)?;
        let root = self.get_native_subjective(db);
        if !self.local.writer && db == DbId::NativeSession {
            let rows = self.local.thread_rows.borrow();
            if !rows.empty() {
                let mut value = Vec::new();
                return Ok(reader
                    .get_through(&root, &rows, key, Some(&mut value))?
                    .then_some(value));
            }
        }
        Ok(reader.get(&root, key)?)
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
        check(is_independent(db), "not a node-local database")?;
        if writes.is_empty() {
            return Ok(());
        }
        if !self.local.writer {
            // A thread that is not the writer: the rows of its own sockets
            // stay in the thread; anything else is the node thread's.
            let socket_prefix = psio::to_key(&psibase::socket_prefix());
            if db != DbId::NativeSession || writes.iter().any(|w| !w.key.starts_with(&socket_prefix)) {
                return Err(self.set_needs_node());
            }
            let mut rows = self.local.thread_rows.borrow_mut();
            let mut count = self.local.thread_row_count.get();
            for w in writes {
                match &w.value {
                    Some(value) => {
                        rows.put(&w.key, value)?;
                        count += 1;
                    }
                    None => {
                        rows.erase(&w.key);
                        count = count.saturating_sub(1);
                    }
                }
            }
            if count == 0 {
                rows.clear();
            }
            self.local.thread_row_count.set(count);
            return Ok(());
        }
        writer.require_writable()?;
        imp.subjective_mutex.lock()?;
        self.local.count(|s| s.direct_writes += 1);
        let result = (|| {
            let (mut proposed, mut code_epoch) = self.get_subjective_with_epoch();
            let root = &mut proposed[independent_index(db)];
            for w in writes {
                if db == DbId::NativeSubjective && is_code_key(&w.key) {
                    code_epoch = new_code_epoch();
                }
                match &w.value {
                    Some(value) => writer.upsert(root, &w.key, value)?,
                    None => writer.remove(root, &w.key)?,
                }
            }
            imp.publish_subjective(writer, &proposed)?;
            imp.subjective.publish(PublishedSubjective {
                roots: proposed,
                code_epoch,
            });
            Ok(())
        })();
        imp.subjective_mutex.unlock();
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
        let root = self.get_native_subjective(db);
        let mut key = prefix.to_vec();
        let (mut found, mut value) = (Vec::new(), Vec::new());
        while reader.get_greater_equal(&root, &key, Some(&mut found), Some(&mut value), None)? {
            if !found.starts_with(prefix) {
                break;
            }
            f(&found, &value);
            // The next key in order
            key.clone_from(&found);
            key.push(0);
        }
        Ok(())
    }

    /// The published node-local databases, as this thread's copy.
    pub fn get_subjective(&self) -> IndependentRevision {
        self.with_subjective(|subjective| subjective.roots.clone())
    }
    /// The same with the epoch of the code tables of their
    /// `nativeSubjective`, taken together.
    fn get_subjective_with_epoch(&self) -> (IndependentRevision, u64) {
        self.with_subjective(|subjective| (subjective.roots.clone(), subjective.code_epoch))
    }
    /// The write lock of the node-local databases, for a section
    /// ([`Database::checkout_subjective`] ... `commit_subjective`).
    pub fn lock_subjective(&self) -> Result<()> {
        self.imp.subjective_mutex.lock()
    }
    pub fn unlock_subjective(&self) {
        self.imp.subjective_mutex.unlock()
    }
    /// With the lock held: publication of what a section built. The caller
    /// built `updated` on what was published last, so publishing is replacing
    /// the roots. `code_changed`: the section wrote a key of the code tables
    /// of `nativeSubjective`.
    pub fn publish_subjective(
        &self,
        writer: &Writer,
        updated: IndependentRevision,
        code_changed: bool,
    ) -> Result<()> {
        self.imp.owns(writer)?;
        self.imp.publish_subjective(writer, &updated)?;
        // (The caller holds the write lock: what is published now is what
        // it started on, and this thread's copy of it is current.)
        let code_epoch = if code_changed {
            new_code_epoch()
        } else {
            self.subjective_code_epoch()
        };
        self.imp.subjective.publish(PublishedSubjective {
            roots: updated,
            code_epoch,
        });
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
}

/// A nested session is a mark in each set of changes plus the trees as they
/// were, so abandoning it is a rollback to the mark.
#[derive(Default)]
struct Frame {
    roots: [SharedRoot; NUM_CHAIN_DATABASES],
    marks: [Mark; NUM_CHAIN_DATABASES],
}

struct DatabaseImpl {
    shared: SharedDatabase,
    base_revision: ConstRevisionPtr,
    write_session: Option<storage::WriteSession>,
    read_session: Option<storage::ReadSession>,
    read_only_revision: Option<ConstRevisionPtr>,

    // The open write session. Writes to the chain databases are not made to
    // the trees: they are kept aside, one set of changes per database, and
    // reads see them merged over the tree. They become trees only when a
    // revision is asked for (the end of a block, normally), in one ordered
    // edit per database. A session that is abandoned, which is every
    // speculative execution, never writes to the store at all.
    //
    // `work` holds the trees the changes sit on.
    writing: bool,
    work: Revision,
    pending: [Delta; NUM_CHAIN_DATABASES],
    frames: Vec<Frame>,

    temporary_db: DbPtr,
    // On a thread that is not the writer (`detached`) nothing can be written
    // to the store, not even a tree no root refers to. There `temporary`
    // is these changes over an empty tree, with a mark per section level
    // (`SubjectiveRevision::temp_mark`), and a write of a node-local row
    // fails with NEEDS_NODE_THREAD.
    detached: bool,
    temp_pending: Delta,
    // A section's hold on the write lock of the node-local databases.
    subjective_locked: bool,
    // Something was written, so there is something to publish.
    subjective_dirty: bool,
    // checkoutEmptySubjective: a section on empty databases that is never
    // published (a speculative run). It takes no lock.
    subjective_isolated: bool,
    // Service code epochs (see `new_code_epoch`), as this database reads.
    //
    // The chain's: the open session has written a key of the code tables of
    // `native` (or replaced its tree), so what it reads there is no longer
    // what its base revision holds. It stays set until the top-level
    // session ends, whatever a nested session that is rolled back takes
    // away again: the rows are then read from the store, as they always
    // were.
    native_code_changed: bool,
    // The node's: the epoch of the published databases the open section was
    // started on (0 for a section on empty databases), and whether the
    // section has written a key of the code tables of `nativeSubjective`;
    // that too stays set until the section's last level ends.
    section_code_epoch: u64,
    section_code_changed: bool,
    subjective_revisions: Vec<SubjectiveRevision>,
    subjective_limit: usize,
    socket_changes: Vec<SocketChange>,
    callback_flags: CallbackFlags,

    // A database whose changes stay aside until the revision is written
    // (Database::defer_fold): its tree is replaced by one another thread
    // built, and these changes go on top of that.
    deferred: [bool; NUM_CHAIN_DATABASES],
    // Databases whose trees are edited by a writer of this thread's own
    // (Database::set_owned_writer)
    owned: [Option<Rc<storage::OwnedWriter>>; NUM_CHAIN_DATABASES],
}

/// The changes of one database are folded into its tree early once they hold
/// this much.
const FOLD_BYTES: u64 = 256 << 20;

/// Chain databases keep their changes aside; node-local ones are edited as
/// trees.
fn kept_aside(db: DbId) -> bool {
    !is_independent(db) && db != DbId::Temporary
}

impl DatabaseImpl {
    fn subjective_write(&mut self) -> Result<()> {
        check(
            !self.subjective_revisions.is_empty(),
            "subjectiveCheckout is required to write the subjective database",
        )?;
        self.subjective_dirty = true;
        Ok(())
    }
    /// The epoch a read of the code tables of `db` (native or
    /// nativeSubjective) is made at now; 0 if it has none, or if no session
    /// is open (a read then fails, and must go on failing).
    fn code_epoch(&self, db: DbId) -> u64 {
        if self.reading().is_err() {
            return 0;
        }
        match db {
            DbId::Native => match &self.read_only_revision {
                Some(revision) => revision.code_epoch,
                None if self.native_code_changed => 0,
                None => self.base_revision.code_epoch,
            },
            DbId::NativeSubjective => {
                if self.subjective_revisions.is_empty() {
                    self.shared.subjective_code_epoch()
                } else if self.section_code_changed {
                    0
                } else {
                    self.section_code_epoch
                }
            }
            _ => 0,
        }
    }
    /// The epoch of the code tables of the open write session's state, for
    /// a revision made of it: the base revision's if the session wrote no
    /// key of them and the base has one, a new one otherwise.
    fn state_code_epoch(&self) -> u64 {
        if !self.native_code_changed && self.base_revision.code_epoch != 0 {
            self.base_revision.code_epoch
        } else {
            new_code_epoch()
        }
    }
    fn release_subjective(&mut self) {
        if self.subjective_locked {
            self.shared.unlock_subjective();
        }
        self.subjective_locked = false;
        self.subjective_dirty = false;
        self.subjective_isolated = false;
    }

    /// C++ `db(revision, db)` for a read: the tree `db` is read from.
    /// Borrowed wherever it can be: a copy of a root is a write to its
    /// reference count.
    fn db_root<'a>(&'a self, revision: &'a Revision, db: DbId) -> Cow<'a, SharedRoot> {
        if is_independent(db) {
            match self.subjective_revisions.last() {
                // Not in a section: what is published now. (A write is
                // refused before it gets here, see subjective_write.)
                None => Cow::Owned(self.shared.get_native_subjective(db)),
                Some(top) => Cow::Borrowed(&top.db[independent_index(db)]),
            }
        } else if db == DbId::Temporary {
            match self.subjective_revisions.last() {
                Some(top) => Cow::Borrowed(&top.temporary_db),
                None => Cow::Borrowed(&self.temporary_db),
            }
        } else {
            Cow::Borrowed(&revision.roots[db as usize])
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
            &mut top.db[independent_index(db)]
        } else {
            debug_assert!(db == DbId::Temporary);
            match self.subjective_revisions.last_mut() {
                Some(top) => &mut top.temporary_db,
                None => &mut self.temporary_db,
            }
        }
    }

    /// This thread's own rows of `db`, if it has any (a thread that is not
    /// the writer; `nativeSession`).
    fn thread_rows(&self, db: DbId) -> Option<std::cell::Ref<'_, Delta>> {
        if !self.detached || db != DbId::NativeSession {
            return None;
        }
        let rows = self.shared.local.thread_rows.borrow();
        (!rows.empty()).then_some(rows)
    }

    fn pending_for(&self, db: DbId) -> Option<&Delta> {
        if self.detached && db == DbId::Temporary {
            return (!self.temp_pending.empty()).then_some(&self.temp_pending);
        }
        if !self.writing || !kept_aside(db) {
            return None;
        }
        let changes = &self.pending[db as usize];
        (!changes.empty()).then_some(changes)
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
        if self.detached && self.pending.iter().any(|changes| !changes.empty()) {
            // Trees are made by the writer: the node thread's.
            return Err(self.shared.set_needs_node());
        }
        let session = self.write_session()?.clone();
        for i in 0..NUM_CHAIN_DATABASES {
            if self.pending[i].empty() || (self.deferred[i] && !all) {
                continue;
            }
            if let Some(owned) = &self.owned[i] {
                check(
                    self.frames.is_empty(),
                    "an owned writer has no nested sessions",
                )?;
                owned.apply(&mut self.work.roots[i], &self.pending[i])?;
                self.pending[i].clear();
                continue;
            }
            for frame in &mut self.frames {
                session.apply(&mut frame.roots[i], &self.pending[i], Some(&frame.marks[i]))?;
                frame.marks[i] = Mark::default();
            }
            session.apply(&mut self.work.roots[i], &self.pending[i], None)?;
            self.pending[i].clear();
        }
        Ok(())
    }
    fn end_write(&mut self) {
        self.writing = false;
        self.native_code_changed = false;
        self.deferred = Default::default();
        self.frames.clear();
        for changes in &mut self.pending {
            changes.clear();
        }
        for root in &mut self.work.roots {
            root.reset();
        }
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
            self.read_session = Some(self.shared.imp.trie.start_read_session());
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
            self.work.roots = self.base_revision.roots.clone();
            self.writing = true;
            self.native_code_changed = false;
        } else {
            let mut frame = Frame::default();
            for i in 0..NUM_CHAIN_DATABASES {
                frame.roots[i] = self.work.roots[i].clone();
                frame.marks[i] = self.pending[i].save();
            }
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
        } else {
            return fail("mismatched commit");
        }
        Ok(())
    }

    fn write_revision(&mut self, block_id: &Checksum256) -> Result<ConstRevisionPtr> {
        check(self.write_session.is_some(), "writeSession is missing")?;
        check(self.writing && self.frames.is_empty(), "not final commit")?;
        self.fold(true)?;
        let mut rev = self.work.clone_revision();
        rev.code_epoch = self.state_code_epoch();
        let rev = Arc::new(rev);
        self.shared
            .imp
            .write_revision(self.write_session()?, block_id, &rev)?;
        self.base_revision = rev;
        self.end_write();
        Ok(self.base_revision.clone())
    }

    fn abort(&mut self) {
        if self.read_only_revision.is_some() {
            self.read_only_revision = None;
        } else if self.writing && self.frames.is_empty() {
            self.end_write();
        } else if self.writing {
            let frame = self.frames.pop().expect("not empty");
            for (i, (root, mark)) in frame.roots.into_iter().zip(frame.marks).enumerate() {
                self.work.roots[i] = root;
                self.pending[i].restore(&mark);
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
        result.code_epoch = self.state_code_epoch();
        // What is kept aside until the end is in the trees handed out all the
        // same: applied to a copy, and kept.
        for i in 0..NUM_CHAIN_DATABASES {
            if self.deferred[i] && !self.pending[i].empty() {
                self.write_session()?
                    .apply(&mut result.roots[i], &self.pending[i], None)?;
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
        self.section_code_epoch = 0;
        self.section_code_changed = false;
        self.callback_flags = 0;
        Ok(())
    }

    fn checkout_subjective(&mut self) -> Result<()> {
        check(
            self.subjective_revisions.len() <= MAX_SUBJECTIVE_TRANSACTION_DEPTH,
            "checkoutSubjective nesting exceeded limit",
        )?;
        if self.subjective_revisions.is_empty() {
            // Without a write session nothing can be published.
            self.shared.local.count(|s| s.sections += 1);
            // A session of a thread that is not the store's writer cannot
            // publish either, and must not hold the writer's lock.
            if self.write_session.as_ref().is_some_and(|s| !s.is_detached()) {
                self.shared.lock_subjective()?;
                self.subjective_locked = true;
                self.shared.local.count(|s| s.locked_sections += 1);
            }
            // The roots and their epoch, taken together
            let (roots, epoch) = self.shared.get_subjective_with_epoch();
            self.subjective_revisions.push(SubjectiveRevision {
                socket_change_pos: 0,
                db: roots,
                temporary_db: self.temporary_db.clone(),
                temp_mark: self.temp_pending.save(),
            });
            self.section_code_epoch = epoch;
            self.section_code_changed = false;
            self.callback_flags = 0;
        }
        let mut top = self.subjective_revisions.last().expect("not empty").clone();
        top.socket_change_pos = self.socket_changes.len();
        if self.detached {
            top.temp_mark = self.temp_pending.save();
        }
        self.subjective_revisions.push(top);
        Ok(())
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
        if let (Some(session), false) = (&self.write_session, self.subjective_isolated) {
            if self.subjective_locked && (self.subjective_dirty || !self.socket_changes.is_empty())
            {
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
                        return fail("a section changed a socket and was committed without a socket set");
                    };
                    self.shared.imp.owns(session)?;
                    let callbacks = self.shared.get_callbacks();
                    let connect = callbacks.as_ref().and_then(|c| c.socket_p2p.as_deref());
                    if !sockets.apply_changes(changes, closing, connect) {
                        // The socket changes could not be applied (a socket
                        // went away meanwhile). Nothing was published; the
                        // caller runs the section again on what is
                        // published, which is what it started from: the
                        // lock is still held.
                        let base = self.subjective_revisions[0].clone();
                        self.subjective_revisions[1].db = base.db;
                        self.subjective_revisions[1].temporary_db = base.temporary_db;
                        self.subjective_revisions[0].socket_change_pos = 0;
                        self.subjective_revisions[1].socket_change_pos = 0;
                        return Ok(false);
                    }
                }
                self.shared
                    .publish_subjective(session, updated, self.section_code_changed)?;
            } else if self.detached && !self.socket_changes.is_empty() {
                // A thread that is not the writer publishes nothing. The
                // sockets it can name are its own (its socket set has no
                // other), so their flags are changed here, as the
                // publication would have.
                let changes = std::mem::take(&mut self.socket_changes);
                let Some((sockets, closing)) = sockets else {
                    return fail("a section changed a socket and was committed without a socket set");
                };
                let callbacks = self.shared.get_callbacks();
                let connect = callbacks.as_ref().and_then(|c| c.socket_p2p.as_deref());
                if !sockets.apply_changes(changes, closing, connect) {
                    let mark = self.subjective_revisions[0].temp_mark.clone();
                    self.temp_pending.restore(&mark);
                    self.subjective_revisions[0].socket_change_pos = 0;
                    self.subjective_revisions[1].socket_change_pos = 0;
                    return Ok(false);
                }
            }
            self.temporary_db = self
                .subjective_revisions
                .last()
                .expect("not empty")
                .temporary_db
                .clone();
            flags = self.callback_flags;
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
    ) -> i32 {
        let diff = if self.subjective_revisions.is_empty() {
            None
        } else {
            Some(&mut self.socket_changes)
        };
        sockets.set_flags(socket, mask, value, closing, diff)
    }
    fn socket_enable_p2p(&mut self, socket: i32, sockets: &Sockets) -> Result<i32> {
        if self.detached {
            // A peer connection is the node thread's.
            return Err(self.shared.set_needs_node());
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
        } else if self.subjective_limit < self.subjective_revisions.len() {
            if self.detached {
                let mark = self.subjective_revisions[self.subjective_limit].temp_mark.clone();
                self.temp_pending.restore(&mark);
            }
            let pos = self.subjective_revisions[self.subjective_limit].socket_change_pos;
            self.socket_changes.truncate(pos);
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
                temp_pending: Delta::new(),
                shared,
                base_revision: revision,
                write_session: None,
                read_session: None,
                read_only_revision: None,
                writing: false,
                work: Revision::default(),
                pending: Default::default(),
                frames: Vec::new(),
                temporary_db: SharedRoot::null(),
                subjective_locked: false,
                subjective_dirty: false,
                subjective_isolated: false,
                native_code_changed: false,
                section_code_epoch: 0,
                section_code_changed: false,
                subjective_revisions: Vec::new(),
                subjective_limit: 0,
                socket_changes: Vec::new(),
                callback_flags: 0,
                deferred: Default::default(),
                owned: Default::default(),
            }),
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

    /// The trees of `db` are edited with this writer from now on (the
    /// indexer's Database: the chain's writer is not used for them).
    pub fn set_owned_writer(&self, db: DbId, writer: Option<Rc<storage::OwnedWriter>>) {
        self.imp.borrow_mut().owned[db as usize] = writer;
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
            imp.pending[db as usize].empty(),
            "deferFold comes before the first write",
        )?;
        imp.deferred[db as usize] = true;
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
        check(imp.deferred[db as usize], "adoptRoot needs deferFold")?;
        if db == DbId::Native {
            imp.native_code_changed = true;
        }
        imp.work.roots[db as usize] = from.roots[db as usize].clone();
        Ok(())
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

    /// The `native` tree kept in `prevAuthServices`, as a revision whose
    /// `native` is that tree; `None` when it is empty.
    pub fn get_prev_auth_services(&self) -> Result<Option<ConstRevisionPtr>> {
        let imp = self.imp.borrow();
        let (session, revision) = imp.reading()?;
        let index = DbId::PrevAuthServices as usize;
        let root = &revision.roots[index];
        // Only ever replaced whole (set_prev_auth_services); a write kept
        // aside for it would not be seen here.
        check(
            imp.pending[index].empty(),
            "prevAuthServices has pending changes",
        )?;
        if !session.is_empty(root, &[], &[])? {
            let mut result = Revision::default();
            result.roots[DbId::Native as usize] = root.clone();
            Ok(Some(Arc::new(result)))
        } else {
            Ok(None)
        }
    }
    pub fn set_prev_auth_services(&self, revision: Option<&ConstRevisionPtr>) -> Result<()> {
        let mut imp = self.imp.borrow_mut();
        imp.writing()?;
        let index = DbId::PrevAuthServices as usize;
        check(
            imp.pending[index].empty(),
            "prevAuthServices has pending changes",
        )?;
        imp.work.roots[index] = match revision {
            Some(revision) => revision.roots[DbId::Native as usize].clone(),
            None => SharedRoot::null(),
        };
        Ok(())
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
        self.imp.borrow_mut().commit_subjective(Some((sockets, closing)))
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
    ) -> i32 {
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
        let mut imp = self.imp.borrow_mut();
        let session = imp.writing()?;
        if is_independent(db) {
            imp.subjective_write()?;
            if db == DbId::NativeSubjective && is_code_key(key) {
                imp.section_code_changed = true;
            }
        }
        if db == DbId::Native && is_code_key(key) {
            imp.native_code_changed = true;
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
            let changes = &mut imp.pending[db as usize];
            changes.put(key, value)?;
            if changes.bytes() > FOLD_BYTES {
                imp.fold(false)?;
            }
        } else if imp.detached {
            if db == DbId::Temporary {
                imp.temp_pending.put(key, value)?;
            } else {
                return Err(imp.shared.set_needs_node());
            }
        } else {
            session.upsert(imp.db_root_mut(db), key, value)?;
        }
        Ok(())
    }

    pub fn kv_remove_raw(&self, db: DbId, key: &[u8]) -> Result<()> {
        let mut imp = self.imp.borrow_mut();
        let session = imp.writing()?;
        if is_independent(db) {
            imp.subjective_write()?;
            if db == DbId::NativeSubjective && is_code_key(key) {
                imp.section_code_changed = true;
            }
        }
        if db == DbId::Native && is_code_key(key) {
            imp.native_code_changed = true;
        }
        if kept_aside(db) {
            if !imp.detached {
                session.require_writable()?;
            }
            accounting::check()?;
            imp.pending[db as usize].erase(key);
        } else if imp.detached {
            if db == DbId::Temporary {
                imp.temp_pending.erase(key);
            } else {
                return Err(imp.shared.set_needs_node());
            }
        } else {
            session.remove(imp.db_root_mut(db), key)?;
        }
        Ok(())
    }

    pub fn kv_get_raw(&self, db: DbId, key: &[u8]) -> Result<Option<Vec<u8>>> {
        let imp = self.imp.borrow();
        let (session, revision) = imp.reading()?;
        let root = imp.db_root(revision, db);
        let thread_rows = imp.thread_rows(db);
        let mut value = Vec::new();
        let found = match imp.pending_for(db).or(thread_rows.as_deref()) {
            Some(pending) => session.get_through(&root, pending, key, Some(&mut value))?,
            None => session.get_into(&root, key, Some(&mut value), None)?,
        };
        Ok(found.then_some(value))
    }

    /// Whether the key exists. Without copying the value.
    pub fn kv_contains(&self, db: DbId, key: &[u8]) -> Result<bool> {
        let imp = self.imp.borrow();
        let (session, revision) = imp.reading()?;
        let root = imp.db_root(revision, db);
        let thread_rows = imp.thread_rows(db);
        Ok(match imp.pending_for(db).or(thread_rows.as_deref()) {
            Some(pending) => session.get_through(&root, pending, key, None)?,
            None => session.get_into(&root, key, None, None)?,
        })
    }

    /// The first row whose key is `>= key`, if that key is at least
    /// `match_key_size` long and agrees with `key` on that many bytes.
    pub fn kv_greater_equal_raw(
        &self,
        db: DbId,
        key: &[u8],
        match_key_size: usize,
    ) -> Result<Option<KvResult>> {
        let imp = self.imp.borrow();
        let (session, revision) = imp.reading()?;
        let root = imp.db_root(revision, db);
        let thread_rows = imp.thread_rows(db);
        let (mut k, mut v) = (Vec::new(), Vec::new());
        let found = match imp.pending_for(db).or(thread_rows.as_deref()) {
            Some(pending) => session.get_greater_equal_through(
                &root,
                pending,
                key,
                Some(&mut k),
                Some(&mut v),
            )?,
            None => session.get_greater_equal(&root, key, Some(&mut k), Some(&mut v), None)?,
        };
        Ok(matched(found, k, v, key, match_key_size))
    }

    /// The last row whose key is `< key`, under the same condition.
    pub fn kv_less_than_raw(
        &self,
        db: DbId,
        key: &[u8],
        match_key_size: usize,
    ) -> Result<Option<KvResult>> {
        let imp = self.imp.borrow();
        let (session, revision) = imp.reading()?;
        let root = imp.db_root(revision, db);
        let thread_rows = imp.thread_rows(db);
        let (mut k, mut v) = (Vec::new(), Vec::new());
        let found = match imp.pending_for(db).or(thread_rows.as_deref()) {
            Some(pending) => {
                session.get_less_than_through(&root, pending, key, Some(&mut k), Some(&mut v))?
            }
            None => session.get_less_than(&root, key, Some(&mut k), Some(&mut v), None)?,
        };
        Ok(matched(found, k, v, key, match_key_size))
    }

    /// The last row whose key starts with `key`.
    pub fn kv_max_raw(&self, db: DbId, key: &[u8]) -> Result<Option<KvResult>> {
        let imp = self.imp.borrow();
        let (session, revision) = imp.reading()?;
        let root = imp.db_root(revision, db);
        let thread_rows = imp.thread_rows(db);
        let (mut k, mut v) = (Vec::new(), Vec::new());
        let found = match imp.pending_for(db).or(thread_rows.as_deref()) {
            Some(pending) => {
                session.get_max_through(&root, pending, key, Some(&mut k), Some(&mut v))?
            }
            None => session.get_max(&root, key, Some(&mut k), Some(&mut v), None)?,
        };
        Ok(found.then_some(KvResult { key: k, value: v }))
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

    pub fn set_callback_flags(&self, flags: CallbackFlags) {
        self.imp.borrow_mut().callback_flags |= flags;
    }

    /// The epoch at which this database reads the service code tables
    /// (`CODE_TABLE`, `CODE_BY_HASH_TABLE`) of `db`, which is `Native` or
    /// `NativeSubjective`, now; 0 if it has none (gofractally/psibase#2402;
    /// C++ `Database::codeEpoch`).
    ///
    /// Two reads of those tables at the same epoch, which is not 0, see the
    /// same rows, whichever database object, session, thread, block or fork
    /// they are made from. So what an open of a service found may be used
    /// again while the epoch read here is the one it was found at
    /// (`execution_context.rs`).
    ///
    /// The epoch of `Native` is the base revision's until the open session
    /// writes a key of the two tables, and 0 from then until the top-level
    /// session ends (also when a nested session that made the write is
    /// rolled back). A revision keeps its base's epoch exactly when the
    /// session that made it wrote no such key; otherwise it has one of its
    /// own. The epoch of `NativeSubjective` is that of what is published,
    /// replaced by every publication that includes a write of a key of the
    /// two tables; inside a section it is that of what the section started
    /// on until the section writes such a key, then 0, and 0 in a section
    /// on empty databases.
    ///
    /// The rule depends on two things that a change must keep: a revision
    /// is immutable once it is shared, and a `Revision` with trees can be
    /// made only in this file, where every place that makes one gives it
    /// its epoch (the list is at `new_code_epoch`).
    pub fn code_epoch(&self, db: DbId) -> u64 {
        self.imp.borrow().code_epoch(db)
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
    if !found
        || k.len() < match_key_size
        || key.len() < match_key_size
        || k[..match_key_size] != key[..match_key_size]
    {
        return None;
    }
    Some(KvResult { key: k, value: v })
}
