//! `psitriStorage.cpp`, in the order of that file.

use crate::accounting;
use crate::memory::Seek;
use crate::walked::Walked;
use psitri::big as engine;
/// Whether the engine of this build counts `StoreHealth::io.user_read_bytes`
/// (its feature `user-read-bytes`, on unless a build turns it off). Where it
/// does not, the figure is 0 and says nothing of what was read: show "not
/// counted", not 0.
pub use psitri::big::USER_READ_BYTES_COUNTED;
pub use psitri::big::{HealthLimitKind, HealthReader, PriorShutdown, SegmentHealth, StoreHealth};
use psitri::prelude::*;
use psitri::{EmptyCursor, MergedCursor, PooledDeltaStore};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// `identity`: the value that marks a store as this adapter's.
pub const IDENTITY: &[u8] = b"psibase.psitri.big.manifest.v2\n";
/// `identityKey`: where the identity is in engine root 0.
pub const IDENTITY_KEY: &[u8] = b"\xffpsibase-storage-format";
/// `formatFile`: the sidecar file that holds the identity.
pub const FORMAT_FILE: &str = "psibase-storage-format";
/// `initFile`: present from before the engine creates its first file until
/// the identity sidecar is durable. While it exists without a valid sidecar,
/// everything in the directory is this adapter's own unfinished
/// initialization.
pub const INIT_FILE: &str = "psibase-storage-initializing";
/// `countKey`: the length of a root list.
pub const COUNT_KEY: &[u8] = b"count";
/// Engine root 0 is the flushed manifest (the "top root").
pub const TOP_ROOT_INDEX: u32 = 0;
/// Engine root 1 is node-local state that is published without flushing.
pub const LOCAL_ROOT_INDEX: u32 = 1;
/// Engine root 2 is rebuildable data ([`CacheRoot`]): nothing under roots 0
/// and 1 refers to it.
pub const CACHE_ROOT_INDEX: u32 = 2;
/// Engine root 3, the head cache: the objective tree of the head block
/// ([`WriteSession::set_head_cache`]). A copy; the fork database holds it.
pub const HEAD_CACHE_ROOT_INDEX: u32 = 3;
/// The most roots a root list holds.
pub const MAX_ROOT_LIST: usize = 4096;

/// What the C++ throws out of this boundary, kept apart by kind.
#[derive(Debug)]
pub enum Error {
    /// A `std::runtime_error` of the adapter, with the C++ text.
    Runtime(String),
    /// The engine's error.
    Engine(psitri::Error),
    /// A file of the adapter's own (the sidecars, the directory).
    Io(String, std::io::Error),
    /// The caller's budget is used up (`accounting::Cancelled`).
    Cancelled(accounting::Cancelled),
}

impl Error {
    fn runtime(text: impl Into<String>) -> Error {
        Error::Runtime(text.into())
    }
    /// C++ `catch (const psitri::storage_full&)`: the write had no room. It
    /// changed nothing.
    pub fn is_storage_full(&self) -> bool {
        matches!(self, Error::Engine(e) if psitri::is_storage_full(e))
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Runtime(text) => f.write_str(text),
            Error::Engine(e) => write!(f, "{e}"),
            Error::Io(what, e) => write!(f, "{what}: {e}"),
            Error::Cancelled(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for Error {}
impl From<psitri::Error> for Error {
    fn from(e: psitri::Error) -> Error {
        Error::Engine(e)
    }
}
impl From<accounting::Cancelled> for Error {
    fn from(e: accounting::Cancelled) -> Error {
        Error::Cancelled(e)
    }
}
pub type Result<T> = std::result::Result<T, Error>;

/// What a publication of the top root waits for. Durability is opt-in: the
/// default survives a process crash (the C++ engine recovers on the next
/// open) but not a power loss or kernel crash, and never waits on the disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Durability {
    /// never flush
    #[default]
    None,
    /// fsync each top-root publication
    Flush,
    /// also flush the drive cache (F_FULLFSYNC where it differs)
    Full,
}

/// C++ `database_config`.
#[derive(Clone, Copy, Debug)]
pub struct DatabaseConfig {
    /// Validated legacy tester ABI sizing hints. They do not reserve memory,
    /// configure independent psitri tiers, or control an aggregate cache
    /// budget.
    pub hot_bytes: u64,
    pub warm_bytes: u64,
    pub cool_bytes: u64,
    pub cold_bytes: u64,
    pub sync: Durability,
    /// The most the store's file may grow to; 0: no limit of the operator's.
    pub max_bytes: u64,
    /// What the store leaves free on its filesystem.
    pub min_free_bytes: u64,
    /// Not in the C++. The C++ sets the engine's `checksum_on_commit`
    /// whenever `sync` is not `None`; the Rust engine refuses a store opened
    /// with it (it writes no checksums). `false` (the default) passes the
    /// flag as the C++ does, so `Flush` and `Full` fail to open; `true` opens
    /// them without commit checksums: every publication is still flushed, but
    /// a C++ power-loss rebuild has no checksum to tell a whole flush from a
    /// partial one.
    pub allow_sync_without_checksums: bool,
    /// Not in the C++. `false` (the default, and what a node runs with):
    /// the local root is published without a flush whatever `sync` says.
    /// `true`: each publication of the local root is flushed as `sync`
    /// says before the call returns, so that a node-local row is on the
    /// disk before what is written after it. For an offline tool whose
    /// writes must become durable in the order they are made
    /// (`psinode-rs-truncate-block-log`); a publication made without a
    /// flush is not made durable by a later flushed one.
    pub sync_local: bool,
}

impl DatabaseConfig {
    /// The four sizing hints set to `bytes`, everything else as the C++
    /// member initializers.
    pub fn with_sizes(bytes: u64) -> DatabaseConfig {
        DatabaseConfig {
            hot_bytes: bytes,
            warm_bytes: bytes,
            cool_bytes: bytes,
            cold_bytes: bytes,
            sync: Durability::None,
            max_bytes: 0,
            min_free_bytes: 1 << 30,
            allow_sync_without_checksums: false,
            sync_local: false,
        }
    }
}

/// A write the store had no room for (gofractally/psibase#2322). The write
/// changed nothing and the caller gets the engine's error; this is what the
/// node is told so that it can stop.
///
/// The numbers are the engine's (`psitri::big::StorageFull`, the fields of
/// the C++ `psitri::storage_full`). A refusal of which the engine knows
/// only the text (a file of control blocks that cannot grow: its numbers
/// are 0, "not known") is filled from the configuration and `usage()`.
/// `what` is the engine's text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FullInfo {
    /// false: max_bytes was reached
    pub disk_bound: bool,
    pub limit_bytes: u64,
    pub size_bytes: u64,
    pub disk_free_bytes: u64,
    pub min_free_bytes: u64,
    /// Not in the C++: the engine's description of the refusal.
    pub what: String,
}

/// C++ `SerializedNativeAccess::invoke`'s `catch (const psitri::storage_full& e)`
/// (`psitriStorage.cpp:139-150`): what the node is told about a refused
/// write. `size_now`: the store's size as `usage()` reports it, for a
/// refusal that does not carry one.
fn full_info(error: &psitri::Error, config: &DatabaseConfig, size_now: u64) -> FullInfo {
    let what = error.to_string();
    match error.storage_full() {
        Some(full) if full.limit_bytes != 0 || full.size_bytes != 0 => FullInfo {
            disk_bound: full.which == psitri::big::StorageBound::DiskSpace,
            limit_bytes: full.limit_bytes,
            size_bytes: full.size_bytes,
            disk_free_bytes: full.disk_free_bytes,
            min_free_bytes: full.disk_margin_bytes,
            what,
        },
        full => FullInfo {
            disk_bound: full.is_some_and(|full| full.which == psitri::big::StorageBound::DiskSpace),
            limit_bytes: config.max_bytes,
            size_bytes: size_now,
            disk_free_bytes: full.map_or(0, |full| full.disk_free_bytes),
            min_free_bytes: config.min_free_bytes,
            what,
        },
    }
}

/// The engine's maintenance check on the store of a stopped node
/// (`psitri::big::RecoveryMode::FullVerify`, C++ `psitri-tool --verify`'s
/// `full_verify`): the control blocks are rebuilt from the segments, every
/// object a root reaches must be there, and every reachable object that
/// carries a checksum is checked against it. An error is the engine's
/// (`sal::recovery_error`); nothing was freed then. `state`: the store's
/// own directory (`<database>/state`). Not on any path of a running node.
pub fn verify_store(state: &Path) -> Result<()> {
    if !state.join(FORMAT_FILE).exists() {
        return Err(Error::runtime(format!(
            "{}: no psibase store",
            state.display()
        )));
    }
    if needs_recovery(state) {
        return Err(Error::runtime(format!(
            "{}: the store was not shut down cleanly; it is recovered when a node opens it",
            state.display()
        )));
    }
    let mut cfg = engine::Config::default();
    cfg.set_sync_mode(psitri::SyncMode::None);
    cfg.enable_read_cache = 0;
    cfg.max_pinned_cache_size_mb = 0;
    let db = engine::Database::open_with(
        state,
        psitri::OpenMode::OpenExisting,
        &cfg,
        engine::OpenOptions {
            recovery: engine::RecoveryMode::FullVerify,
            compactor: false,
        },
    )?;
    if db.recovery_performed() != engine::RecoveryMode::FullVerify {
        return Err(Error::runtime(
            "the engine did not run its full verification",
        ));
    }
    db.close()?;
    Ok(())
}

/// C++ `usage_info`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UsageInfo {
    pub size_bytes: u64,
    pub limit_bytes: u64,
    pub disk_bound: bool,
    /// False: the filesystem does not reserve blocks, so a full disk can
    /// still end the process instead of refusing a write.
    pub blocks_reserved: bool,
}

/// The store's sizes for the node's health page
/// (gofractally/psibase#2396, `GET /native/admin/health/info`), in bytes,
/// as the engine reports them in its health figures. C++ `store_sizes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreSizes {
    /// The size of a segment (`StoreHealth::segment_bytes`).
    pub segment_size: u64,
    /// Freed space from which the compactor takes a segment that is not
    /// pinned (`StoreHealth::compact_unpinned_threshold_bytes`).
    pub compact_threshold: u64,
    /// The same for a pinned segment
    /// (`StoreHealth::compact_pinned_threshold_bytes`).
    pub compact_threshold_pinned: u64,
}

/// The address space of the store's segment file at this open, in bytes
/// (`StoreHealth`: `address_space_asked_bytes`,
/// `address_space_granted_bytes`, `max_database_size_bytes`). C++
/// `address_space_info`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AddressSpaceInfo {
    /// What the store asked of the system.
    pub asked: u64,
    /// What the system gave: the file cannot grow past it.
    pub granted: u64,
    /// The limit configured (`database-max-size`), 32 TiB if none.
    pub configured: u64,
}

/// The warning for a store that is capped below its configured size
/// (gofractally/psibase#2400): the system refused the address space asked
/// for (granted < asked) and what it gave is less than the configured limit
/// (granted < configured). `None` otherwise: each half alone is not it (the
/// store asks for four times its limit; with no limit it asks for the
/// filesystem's capacity). The node says it once at open and starts all the
/// same. C++ `capped_store_warning`, the same text.
pub fn capped_store_warning(a: &AddressSpaceInfo) -> Option<String> {
    if !(a.granted < a.asked && a.granted < a.configured) {
        return None;
    }
    Some(format!(
        "The database is capped below its configured size: the system granted {granted} MiB of \
         address space where {asked} MiB were asked for, and database-max-size is {configured} MiB. \
         It cannot grow past {granted} MiB while this node runs",
        granted = a.granted >> 20,
        asked = a.asked >> 20,
        configured = a.configured >> 20,
    ))
}

/// Whether the store at `path` (the engine's directory, `<database>/state`
/// for a node) exists and was not closed by its last writer: the next
/// read-write open recovers it. Not in the C++ interface (the C++ node
/// recovers without saying so); the Rust node uses it to log the recovery.
pub fn needs_recovery(path: &Path) -> bool {
    path.join(FORMAT_FILE).exists() && !engine::Database::closed_cleanly(path)
}

/// Waits until no writer holds the store at `path` (the engine's directory)
/// or `timeout` has passed; true when none does. For a node that is started
/// right after its last process was killed: the operating system can give a
/// dead process's file locks up an instant after the process is reaped
/// (Linux closes an exiting task's files from a work queue), and an open
/// made in that instant is refused as locked although nobody holds the
/// store. A store that does not exist is not held. The engine's
/// `Database::wait_unlocked`.
pub fn wait_unlocked(path: &Path, timeout: std::time::Duration) -> bool {
    engine::Database::wait_unlocked(path, timeout)
}

/// C++ `open_mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenMode {
    Create,
    CreateNew,
    ReadWrite,
    ReadOnly,
    Temporary,
    Trunc,
    Resize,
}

/// `indexKey`: where entry `index` of a root list is.
fn index_key(index: u32) -> [u8; 4] {
    index.to_be_bytes()
}

/// `prefixEnd`: the least key greater than every key that starts with
/// `prefix`; empty when there is none.
pub fn prefix_end(prefix: &[u8]) -> Vec<u8> {
    let mut result = prefix.to_vec();
    while result.last() == Some(&255) {
        result.pop();
    }
    if let Some(last) = result.last_mut() {
        *last += 1;
    }
    result
}

// ---- the open store ---------------------------------------------------------

static NEXT_STATE_ID: AtomicU64 = AtomicU64::new(1);

type OnFull = Arc<dyn Fn(&FullInfo) + Send + Sync>;

/// A lock of this adapter's own, never held across a call into the engine
/// or into the caller: a thread that panicked while it held one left
/// nothing half done.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// C++ `State`. One engine, its one writer and the writer thread's reader.
///
/// `Send + Sync`: it is shared (`Arc`) by every root, view and session of the
/// store, on whatever thread they are. The C++ has here the writer's gate
/// (`SerializedNativeAccess`), a reader per thread and a pool of 32
/// (`ReaderPool`, `threadReader`), and the cache root's writer thread
/// (`CacheWriter`). Here:
///
/// * **a writer per thread**: `writer` is the session of the thread that
///   opened the store (the node thread). Every other thread writes through
///   an engine write session of its own ([`Database::start_thread_session`],
///   [`State::writer_here`]). Nothing in this adapter takes a lock around a
///   write: a root is changed inside the engine's transaction on that root,
///   and the engine gives a root one writer at a time;
/// * **a reader per thread**: `reader` is the opening thread's. Every other
///   thread reads through an engine read session of its own, which its
///   [`ReadSession`] owns: a read on one thread never waits for a read on
///   another, and no lock of this adapter is on the read path.
struct State {
    // Declared in the order they have to go: sessions before the engine.
    writer: Option<engine::WriteSession>,
    reader: Option<engine::ReadSession>,
    engine: Option<engine::Database>,
    #[allow(dead_code)]
    id: u64,
    /// The thread that opened the store: `writer` and `reader` are its.
    opener: std::thread::ThreadId,
    path: PathBuf,
    readonly: bool,
    temporary: AtomicBool,
    config: DatabaseConfig,
    /// Taken only when a write was refused for lack of room.
    on_full: Mutex<Option<OnFull>>,
}

impl Drop for State {
    fn drop(&mut self) {
        // Whoever could use the store holds this State, and no one does any
        // longer: every root made from it is gone.
        self.reader = None;
        self.writer = None;
        self.engine = None;
        if self.temporary.load(Ordering::Relaxed) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

impl State {
    fn writable(&self) -> Result<()> {
        if self.readonly {
            return Err(Error::runtime("database is read-only"));
        }
        Ok(())
    }
    fn writer(&self) -> Result<&engine::WriteSession> {
        self.writable()?;
        self.writer
            .as_ref()
            .ok_or_else(|| Error::runtime("database is closed"))
    }
    /// A write session for the calling thread: the store's on the thread that
    /// opened the store, a new engine session on any other, so that no two
    /// threads ever write through one engine session.
    fn writer_here(&self) -> Result<engine::WriteSession> {
        if std::thread::current().id() == self.opener {
            return Ok(self.writer()?.clone());
        }
        self.writable()?;
        Ok(self.engine()?.start_write_session()?)
    }
    /// A read session for the calling thread, as [`State::writer_here`].
    fn reader_here(&self) -> Result<engine::ReadSession> {
        if std::thread::current().id() == self.opener {
            return Ok(self.reader()?.clone());
        }
        Ok(self.engine()?.start_read_session()?)
    }
    fn reader(&self) -> Result<&engine::ReadSession> {
        self.reader
            .as_ref()
            .ok_or_else(|| Error::runtime("database is closed"))
    }
    fn engine(&self) -> Result<&engine::Database> {
        self.engine
            .as_ref()
            .ok_or_else(|| Error::runtime("database is closed"))
    }

    /// C++ `SerializedNativeAccess::invoke`: every mutating native operation
    /// comes through here. There is no gate to take; what is left is the
    /// caller's budget, checked before and after, and telling the node when
    /// the store is full.
    fn invoke<T>(&self, function: impl FnOnce() -> Result<T>) -> Result<T> {
        accounting::check()?;
        match function() {
            Ok(result) => {
                accounting::check()?;
                Ok(result)
            }
            Err(e) => {
                if let Error::Engine(inner) = &e {
                    if psitri::is_storage_full(inner) {
                        // Whoever called gets the error; the node is told
                        // too, because most callers treat it as one failed
                        // request.
                        let on_full = locked(&self.on_full).clone();
                        if let Some(on_full) = on_full {
                            let usage = self.engine.as_ref().and_then(|db| db.usage().ok());
                            on_full(&full_info(
                                inner,
                                &self.config,
                                usage.map_or(0, |u| u.size_bytes),
                            ));
                        }
                    }
                }
                Err(e)
            }
        }
    }
}

/// C++ `storage::root`: an immutable tree plus a reference that keeps it (and
/// the store) alive.
struct Root {
    state: Arc<State>,
    tree: engine::SharedTree,
}

/// C++ `shared_root` (`std::shared_ptr<const root>`): a tree of a store, or
/// null. A null root reads as an empty tree. Copies share the tree.
#[derive(Clone, Default)]
pub struct SharedRoot(Option<Arc<Root>>);

impl SharedRoot {
    /// The null root.
    pub fn null() -> SharedRoot {
        SharedRoot(None)
    }
    pub fn is_null(&self) -> bool {
        self.0.is_none()
    }
    /// C++ `reset()`.
    pub fn reset(&mut self) {
        self.0 = None;
    }
    /// The same tree behind a handle of its own. Copies of a root share one
    /// reference count, which every copy and drop writes; a thread that
    /// reads a root that other threads hold too takes this once and then
    /// copies its own handle as often as it likes without touching a cache
    /// line anyone else writes. ([`SharedRoot::ptr_eq`] is false between
    /// the two.)
    pub fn unshared(&self) -> SharedRoot {
        SharedRoot(self.0.as_ref().map(|root| {
            Arc::new(Root {
                state: root.state.clone(),
                tree: root.tree.clone(),
            })
        }))
    }
    /// Whether both are the same tree object (C++ `shared_ptr` equality), or
    /// both null.
    pub fn ptr_eq(&self, other: &SharedRoot) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}
impl std::fmt::Debug for SharedRoot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            None => f.write_str("SharedRoot(null)"),
            Some(root) => write!(f, "SharedRoot({:?})", root.tree),
        }
    }
}

/// C++ `retain`.
fn retain(state: &Arc<State>, tree: engine::SharedTree) -> SharedRoot {
    SharedRoot(Some(Arc::new(Root {
        state: state.clone(),
        tree,
    })))
}

fn foreign() -> Error {
    Error::runtime("foreign storage root")
}

/// C++ `native`: writer side, continue from a root. The shared reference
/// makes every edit copy-on-write, so readers of the root never see a change.
fn native(state: &Arc<State>, r: &SharedRoot) -> Result<engine::Tree> {
    native_of(state, state.writer()?, r)
}

/// [`native`] through the engine session of the thread that edits.
fn native_of(
    state: &Arc<State>,
    writer: &engine::WriteSession,
    r: &SharedRoot,
) -> Result<engine::Tree> {
    match &r.0 {
        None => Ok(writer.create_temporary_tree()?),
        Some(root) => {
            if !Arc::ptr_eq(&root.state, state) {
                return Err(foreign());
            }
            Ok(writer.adopt(&root.tree))
        }
    }
}

/// C++ `publishable`.
fn publishable(state: &Arc<State>, tree: engine::Tree) -> Result<SharedRoot> {
    Ok(retain(state, tree.share()))
}

/// C++ `database_view`: one logical view of a store: what it last published
/// (or, for a clone, what it would have).
struct DatabaseView {
    state: Arc<State>,
    // The fork database of a clone (a view that publishes nothing); null
    // and unused on a view that publishes, whose fork database is engine
    // root 0 and is read from there.
    top: Mutex<SharedRoot>,
    // Written by whoever commits the node-local root, read when the next
    // publication is prepared: never on a read of the state.
    local: Mutex<SharedRoot>,
    publish: bool,
    /// A view that publishes nothing (a clone) has no root of the engine
    /// to be the writer of: this stands for the local root's one writer
    /// there. A clone belongs to the thread that made it.
    local_writer: AtomicBool,
}

/// C++ `readValue`: the value under the cursor, or the roots of the root list
/// stored there.
fn read_value(
    state: &Arc<State>,
    cursor: &mut engine::Cursor,
    value: Option<&mut Vec<u8>>,
    roots: Option<&mut Vec<SharedRoot>>,
) -> Result<()> {
    let mut value = value;
    let mut roots = roots;
    if let Some(value) = value.as_deref_mut() {
        value.clear();
    }
    if let Some(roots) = roots.as_deref_mut() {
        roots.clear();
    }
    if cursor.is_subtree()? {
        let Some(roots) = roots else {
            return Ok(());
        };
        let mut list = cursor
            .subtree_cursor()?
            .ok_or_else(|| Error::runtime("invalid root-list header"))?;
        let encoded = list.get(COUNT_KEY)?;
        let count = match encoded.as_deref() {
            Some(&[a, b, c, d]) => u32::from_be_bytes([a, b, c, d]),
            _ => return Err(Error::runtime("invalid root-list header")),
        };
        if count as usize > MAX_ROOT_LIST {
            return Err(Error::runtime("invalid root-list length"));
        }
        roots.resize(count as usize, SharedRoot::null());
        for i in 0..count {
            accounting::check()?;
            let key = index_key(i);
            if !list.lower_bound(&key)? || list.key() != key {
                continue;
            }
            match list.subtree()? {
                Some(tree) => roots[i as usize] = retain(state, tree.share()),
                None => return Err(Error::runtime("invalid owned root-list entry")),
            }
        }
    } else if let Some(value) = value {
        if !cursor.get_value(|v| value.extend_from_slice(v))? {
            return Err(Error::runtime("invalid byte value"));
        }
    }
    Ok(())
}

/// The three seeks of the node ([`Seek`]), on any cursor: each is the search
/// of a range of keys from one of its ends, and so one search for a tree
/// alone and for a tree under changes. The cursor's place after a search that
/// found nothing is not defined.
fn position<C: MergeableCursor>(
    c: &mut C,
    key: &[u8],
    kind: Seek,
) -> std::result::Result<bool, C::Error> {
    let Some((lower, upper)) = kind.range(key) else {
        return Ok(false);
    };
    if kind.from_the_top() {
        c.last(lower, &upper)
    } else {
        c.first(lower, &upper)
    }
}

/// C++ `seek` (on a tree).
fn seek(
    reader: &ReadSession,
    source: &SharedRoot,
    key: &[u8],
    kind: Seek,
    out_key: Option<&mut Vec<u8>>,
    value: Option<&mut Vec<u8>>,
    roots: Option<&mut Vec<SharedRoot>>,
) -> Result<bool> {
    let Some(root) = &source.0 else {
        return Ok(false);
    };
    reader.reading(|session| {
        let mut c = session.borrow_cursor(&root.tree)?;
        if !position(&mut c, key, kind)? {
            return Ok(false);
        }
        if let Some(out_key) = out_key {
            out_key.clear();
            out_key.extend_from_slice(c.key());
        }
        read_value(&root.state, &mut c, value, roots)?;
        Ok(true)
    })
}

const _: () = assert!(Walked::LONGEST == psitri::MAX_KEY_SIZE + 1);

/// C++ `CountedCursor`: the tree's cursor as the merged cursor is given it,
/// counting how often the merged cursor turns to it. A search that steps
/// over removals turns to the tree for each of them: for its key, to
/// compare, and with a step when the row there is the removed one. The count
/// is a measure of how far a search went, for what is worth remembering
/// ([`Walked`]), and of nothing else.
struct CountedCursor<'a, C> {
    c: C,
    turns: &'a Cell<u32>,
}

impl<C> CountedCursor<'_, C> {
    fn turn(&self) {
        self.turns.set(self.turns.get().saturating_add(1));
    }
}

impl<C: MergeableCursor> KvCursor for CountedCursor<'_, C> {
    type Error = C::Error;
    fn seek_begin(&mut self) -> std::result::Result<bool, C::Error> {
        self.c.seek_begin()
    }
    fn lower_bound(&mut self, key: &[u8]) -> std::result::Result<bool, C::Error> {
        self.c.lower_bound(key)
    }
    fn next(&mut self) -> std::result::Result<bool, C::Error> {
        self.turn();
        self.c.next()
    }
    fn is_end(&self) -> bool {
        self.c.is_end()
    }
    fn key(&self) -> &[u8] {
        self.turn();
        self.c.key()
    }
    fn value(&mut self) -> std::result::Result<Option<Vec<u8>>, C::Error> {
        self.c.value()
    }
}

impl<C: MergeableCursor> MergeableCursor for CountedCursor<'_, C> {
    fn first(&mut self, lower: &[u8], upper: &[u8]) -> std::result::Result<bool, C::Error> {
        self.c.first(lower, upper)
    }
    fn last(&mut self, lower: &[u8], upper: &[u8]) -> std::result::Result<bool, C::Error> {
        self.c.last(lower, upper)
    }
    fn seek_last(&mut self) -> std::result::Result<bool, C::Error> {
        self.c.seek_last()
    }
    fn upper_bound(&mut self, key: &[u8]) -> std::result::Result<bool, C::Error> {
        self.c.upper_bound(key)
    }
    fn prev(&mut self) -> std::result::Result<bool, C::Error> {
        self.turn();
        self.c.prev()
    }
    fn is_rend(&self) -> bool {
        self.c.is_rend()
    }
    fn is_subtree(&mut self) -> std::result::Result<bool, C::Error> {
        self.c.is_subtree()
    }
    fn get_value(&mut self, callback: impl FnOnce(&[u8])) -> std::result::Result<bool, C::Error> {
        self.c.get_value(callback)
    }
    fn get_with(
        &mut self,
        key: &[u8],
        callback: impl FnOnce(&[u8]),
    ) -> std::result::Result<bool, C::Error> {
        self.c.get_with(key, callback)
    }
}

/// C++ `seekMerged`: the same seeks on a tree seen through changes, with
/// what earlier ones remembered. The search itself is [`position`]'s: the
/// range of keys the seek may find, from one of its ends. The merged cursor
/// looks at nothing outside the range, so the removals of whatever lies
/// before and after it (another table's rows, another service's) cost the
/// search nothing.
///
/// `memory`: what earlier searches of this tree through these changes found
/// empty ([`Walked`]). A search that starts in such a stretch starts where
/// the stretch ends, and one that went far or started from a stretch leaves
/// what it went through: the part of its range it found empty, and nothing
/// outside the range.
///
/// A search went far when the merged cursor turned to the tree often
/// (`turns`), or stepped over many removals of the changes
/// (`MergedCursor::skipped`): [`Walked::remember_after`] of either. The
/// second is what the first does not see: removals of rows the tree never
/// had (put and removed in the same block), which the search steps over in
/// the changes alone when the tree has no row left in its range to compare
/// them with.
fn seek_merged<Base>(
    mut c: MergedCursor<Base>,
    key: &[u8],
    kind: Seek,
    out_key: Option<&mut Vec<u8>>,
    value: Option<&mut Vec<u8>>,
    mut memory: Option<&mut Walked>,
    turns: Option<&Cell<u32>>,
) -> Result<bool>
where
    Base: MergeableCursor,
    Error: From<Base::Error>,
{
    let Some((lower, upper)) = kind.range(key) else {
        return Ok(false);
    };
    let upper = &upper[..];
    let remembered = memory.as_deref().is_some_and(|memory| !memory.empty());
    // (`skipped`: read right after the search, before the cursor is asked
    // for anything else)
    let far = |memory: &mut Walked, skipped: u32| {
        memory.stepped(skipped);
        skipped >= memory.remember_after
            || turns.is_some_and(|turns| turns.get() >= memory.remember_after)
    };
    let found = if !kind.from_the_top() {
        let mut start = Vec::new();
        let (mut moved, mut nothing) = (false, false);
        if let (true, Some(memory)) = (remembered, memory.as_deref_mut()) {
            start.extend_from_slice(lower);
            (moved, nothing) = memory.forward(&mut start);
        }
        if nothing {
            return Ok(false);
        }
        // (from the end of a stretch that reaches the upper bound: nothing,
        // without a search)
        let found = c.first(if moved { &start } else { lower }, upper)?;
        let skipped = c.skipped();
        if let Some(memory) = memory.as_deref_mut() {
            if far(memory, skipped) || moved {
                memory.forward_found(lower, upper, found.then(|| c.key()));
            }
        }
        found
    } else {
        // Where a stretch the upper bound is in says to go on below
        let bounded = !upper.is_empty();
        let mut below = Vec::new();
        let (mut moved, mut below_bounded) = (false, bounded);
        if let (true, Some(memory)) = (remembered, memory.as_deref_mut()) {
            below.extend_from_slice(upper);
            moved = memory.backward(&mut below, &mut below_bounded);
        }
        let (found, skipped) = if moved && below.as_slice() <= lower {
            // A stretch that begins at or before the lower bound: nothing,
            // without a search. (And an empty `below` is "no key", which the
            // cursor would take for "no bound".)
            (false, 0)
        } else {
            let found = c.last(lower, if moved { &below } else { upper })?;
            (found, c.skipped())
        };
        if let Some(memory) = memory.as_deref_mut() {
            if far(memory, skipped) || moved {
                memory.backward_found(bounded.then_some(upper), lower, found.then(|| c.key()));
            }
        }
        found
    };
    if !found {
        return Ok(false);
    }
    if c.is_subtree()? {
        return Err(Error::runtime("root-list read through pending changes"));
    }
    if let Some(out_key) = out_key {
        out_key.clear();
        out_key.extend_from_slice(c.key());
    }
    if let Some(value) = value {
        value.clear();
        c.get_value(|v| value.extend_from_slice(v))?;
    }
    Ok(true)
}

impl From<std::convert::Infallible> for Error {
    fn from(e: std::convert::Infallible) -> Error {
        match e {}
    }
}

// ---- changes kept aside -----------------------------------------------------

/// C++ `delta::mark`: a point the changes can be rolled back to. Marks nest.
///
/// In the C++ it is two integers (`root`, `size`); the Rust delta store's
/// mark owns what it marks. `Mark::default()` is the mark of no changes, as
/// the C++ default (`{0xffffffff, 0}`) is.
#[derive(Clone, Default, Debug)]
pub struct Mark(psitri::Mark);

impl Mark {
    /// How many keys had a change at the mark.
    pub fn size(&self) -> u32 {
        self.0.size()
    }
}

/// C++ `storage::delta`: changes to one tree, kept aside in key order until
/// they are applied. Reading a tree "through" a delta shows the tree with the
/// changes made. Nothing here touches the store: writing, marking and rolling
/// back cost no copy of the tree, so a caller that throws its changes away
/// never becomes a writer at all.
#[derive(Default)]
pub struct Delta {
    store: Option<PooledDeltaStore>,
}

impl Delta {
    pub fn new() -> Delta {
        Delta::default()
    }
    fn store_mut(&mut self) -> &mut PooledDeltaStore {
        self.store.get_or_insert_with(PooledDeltaStore::new)
    }
    pub fn put(&mut self, key: &[u8], value: &[u8]) -> Result<()> {
        self.store_mut()
            .put(key, value)
            .map_err(|e| Error::runtime(e.to_string()))
    }
    pub fn erase(&mut self, key: &[u8]) {
        self.store_mut().erase(key);
    }
    pub fn empty(&self) -> bool {
        self.store.as_ref().is_none_or(|s| s.empty())
    }
    /// Bytes held. Rolling back does not lower it; `clear()` does.
    pub fn bytes(&self) -> u64 {
        self.store.as_ref().map_or(0, |s| s.bytes())
    }
    /// A point the changes can be rolled back to. Marks nest.
    pub fn save(&self) -> Mark {
        match &self.store {
            None => Mark::default(),
            Some(store) => Mark(store.save()),
        }
    }
    pub fn restore(&mut self, mark: &Mark) {
        if let Some(store) = &mut self.store {
            store.restore(&mark.0);
        }
    }
    pub fn clear(&mut self) {
        if let Some(store) = &mut self.store {
            store.clear();
        }
    }
    /// The changes as they are, or as they were at `at`.
    fn view(&self, at: Option<&Mark>) -> Option<psitri::View> {
        let store = self.store.as_ref()?;
        Some(match at {
            Some(mark) => store.at(&mark.0),
            None => store.freeze(),
        })
    }
}

// ---- sessions ---------------------------------------------------------------

/// C++ `read_session`. It reads through one engine read session: the
/// store's own on the thread that opened the store, one of its own on any
/// other thread ([`Database::start_thread_session`]). `Send`, and meant for
/// one thread: two threads that used one would take turns inside the engine.
#[derive(Clone)]
pub struct ReadSession {
    view: Arc<DatabaseView>,
    reader: SessionReader,
}

/// What a session reads through. A thread that is not the store's opener
/// has one engine session for everything it does (one of the store's 64
/// slots per thread): it is a write session, which reads as well.
#[derive(Clone)]
enum SessionReader {
    Read(engine::ReadSession),
    Write(engine::WriteSession),
}

impl SessionReader {
    fn borrow_cursor(
        &self,
        tree: &engine::SharedTree,
    ) -> std::result::Result<engine::Cursor, psitri::Error> {
        match self {
            SessionReader::Read(session) => session.borrow_cursor(tree),
            SessionReader::Write(session) => session.adopt(tree).snapshot_cursor(),
        }
    }
}

impl ReadSession {
    /// C++ `reading`: a read on the caller's thread through its reader.
    fn reading<T>(&self, function: impl FnOnce(&SessionReader) -> Result<T>) -> Result<T> {
        accounting::check()?;
        let result = function(&self.reader)?;
        accounting::check()?;
        Ok(result)
    }

    /// The fork database as it is committed now (engine root 0), read
    /// through this session; on a clone, what the clone holds.
    pub fn get_top_root(&self) -> Result<SharedRoot> {
        if !self.view.publish {
            return Ok(locked(&self.view.top).clone());
        }
        self.reading(|session| {
            let tree = match session {
                SessionReader::Read(session) => session.get_root(TOP_ROOT_INDEX)?,
                SessionReader::Write(session) => session.get_root(TOP_ROOT_INDEX)?,
            };
            publishable(&self.view.state, tree)
        })
    }

    fn own(&self, source: &SharedRoot) -> Result<()> {
        match &source.0 {
            Some(root) if !Arc::ptr_eq(&root.state, &self.view.state) => Err(foreign()),
            _ => Ok(()),
        }
    }

    /// C++ `get(root, key, value*, roots*)`: whether `key` is there. `value`
    /// receives a byte value, `roots` the roots of a root list.
    pub fn get_into(
        &self,
        source: &SharedRoot,
        key: &[u8],
        value: Option<&mut Vec<u8>>,
        roots: Option<&mut Vec<SharedRoot>>,
    ) -> Result<bool> {
        let Some(root) = &source.0 else {
            return Ok(false);
        };
        self.own(source)?;
        self.reading(|session| {
            let mut c = session.borrow_cursor(&root.tree)?;
            let (mut value, mut roots) = (value, roots);
            // A caller with a buffer for the bytes, which is nearly every
            // read: the store's point read, which keeps no cursor position,
            // copied once into the buffer (gofractally/psibase#2402). What
            // the caller is given is what `read_value` gives.
            if let Some(value) = value.as_deref_mut() {
                match c.get_point_into(key, value) {
                    Ok(engine::PointRead::NotFound) => return Ok(false),
                    Ok(engine::PointRead::Found) => {
                        if let Some(roots) = roots.as_deref_mut() {
                            roots.clear();
                        }
                        return Ok(true);
                    }
                    Ok(engine::PointRead::Subtree) => {}
                    // Not bytes and not a tree (nothing the node writes):
                    // answered below, as it always was.
                    Err(psitri::Error::InvalidType { .. }) => {}
                    Err(e) => return Err(e.into()),
                }
            }
            // A root list, and a caller that asks only whether the key is
            // there (or only for roots): the cursor, which does not read the
            // value. The point read would. Unchanged.
            if !c.lower_bound(key)? || c.key() != key {
                return Ok(false);
            }
            read_value(&root.state, &mut c, value, roots)?;
            Ok(true)
        })
    }
    /// C++ `get_tree(root, key)`: the tree linked whole under `key`
    /// ([`WriteSession::upsert_tree`]). `None`: the key is not there. An
    /// empty tree is given as the null root.
    pub fn get_tree(&self, source: &SharedRoot, key: &[u8]) -> Result<Option<SharedRoot>> {
        let Some(root) = &source.0 else {
            return Ok(None);
        };
        self.own(source)?;
        self.reading(|session| {
            let mut c = session.borrow_cursor(&root.tree)?;
            if !c.lower_bound(key)? || c.key() != key {
                return Ok(None);
            }
            match c.subtree_shared()? {
                // (an empty tree is the null root, which holds nothing of
                // the store: as a tree that was never written)
                Some(tree) if tree.is_empty() => Ok(Some(SharedRoot::null())),
                Some(tree) => Ok(Some(retain(&root.state, tree))),
                None => Err(Error::runtime("not a tree")),
            }
        })
    }
    /// The head cache (engine root 3) as it is committed now.
    pub fn get_head_cache(&self) -> Result<SharedRoot> {
        let state = &self.view.state;
        self.reading(|session| {
            Ok(match session {
                SessionReader::Read(session) => {
                    retain(state, session.get_root(HEAD_CACHE_ROOT_INDEX)?.share())
                }
                SessionReader::Write(session) => {
                    retain(state, session.get_root(HEAD_CACHE_ROOT_INDEX)?.share())
                }
            })
        })
    }
    /// C++ `get(root, key)`.
    pub fn get(&self, source: &SharedRoot, key: &[u8]) -> Result<Option<Vec<u8>>> {
        let mut result = Vec::new();
        Ok(self
            .get_into(source, key, Some(&mut result), None)?
            .then_some(result))
    }
    /// The first key `>= key` that agrees with `key` on its first
    /// `match_size` bytes (0: the first key `>= key`): the first key from
    /// `key` up to the end of that prefix ([`Seek::range`]). Nothing after
    /// the prefix is looked at.
    pub fn get_greater_equal(
        &self,
        r: &SharedRoot,
        key: &[u8],
        match_size: usize,
        out_key: Option<&mut Vec<u8>>,
        value: Option<&mut Vec<u8>>,
        roots: Option<&mut Vec<SharedRoot>>,
    ) -> Result<bool> {
        self.own(r)?;
        seek(self, r, key, Seek::Lower(match_size), out_key, value, roots)
    }
    /// The last key `< key` that agrees with `key` on its first `match_size`
    /// bytes (0: the last key `< key`): the last key from that prefix up to
    /// `key`. Nothing before the prefix is looked at.
    pub fn get_less_than(
        &self,
        r: &SharedRoot,
        key: &[u8],
        match_size: usize,
        out_key: Option<&mut Vec<u8>>,
        value: Option<&mut Vec<u8>>,
        roots: Option<&mut Vec<SharedRoot>>,
    ) -> Result<bool> {
        self.own(r)?;
        seek(self, r, key, Seek::Less(match_size), out_key, value, roots)
    }
    /// The last key that starts with `key`: the last key from `key` up to
    /// the end of the prefix `key`.
    pub fn get_max(
        &self,
        r: &SharedRoot,
        key: &[u8],
        out_key: Option<&mut Vec<u8>>,
        value: Option<&mut Vec<u8>>,
        roots: Option<&mut Vec<SharedRoot>>,
    ) -> Result<bool> {
        self.own(r)?;
        seek(self, r, key, Seek::Max, out_key, value, roots)
    }

    // The same reads through changes kept aside. A null root is an empty tree.

    /// C++ `get(root, delta, key, value*)`.
    pub fn get_through(
        &self,
        source: &SharedRoot,
        changes: &Delta,
        key: &[u8],
        value: Option<&mut Vec<u8>>,
    ) -> Result<bool> {
        if let Some(store) = &changes.store {
            if let Some(entry) = store.find(key) {
                // Answered without touching the store; still a storage call
                // the caller's budget has to be able to stop.
                accounting::check()?;
                if entry.removed {
                    return Ok(false);
                }
                if let Some(value) = value {
                    value.clear();
                    value.extend_from_slice(entry.value());
                }
                return Ok(true);
            }
        }
        self.get_into(source, key, value, None)
    }
    fn seek_through(
        &self,
        source: &SharedRoot,
        changes: &Delta,
        key: &[u8],
        kind: Seek,
        out_key: Option<&mut Vec<u8>>,
        value: Option<&mut Vec<u8>>,
        memory: Option<&mut Walked>,
    ) -> Result<bool> {
        self.own(source)?;
        // With no changes the tree is searched as it is: there is nothing to
        // step over, and nothing is remembered or looked up.
        let store = match &changes.store {
            Some(store) if !store.empty() => store,
            _ => return seek(self, source, key, kind, out_key, value, None),
        };
        match &source.0 {
            None => {
                accounting::check()?;
                seek_merged(
                    MergedCursor::new(store.freeze(), EmptyCursor),
                    key,
                    kind,
                    out_key,
                    value,
                    memory,
                    None,
                )
            }
            Some(root) => self.reading(|session| {
                let turns = Cell::new(0);
                seek_merged(
                    MergedCursor::new(
                        store.freeze(),
                        CountedCursor {
                            c: session.borrow_cursor(&root.tree)?,
                            turns: &turns,
                        },
                    ),
                    key,
                    kind,
                    out_key,
                    value,
                    memory,
                    Some(&turns),
                )
            }),
        }
    }
    /// The ordered reads through changes may be given what earlier ones have
    /// found empty in this tree as these changes stand (`memory`,
    /// [`Walked`]), and add to it.
    pub fn get_greater_equal_through(
        &self,
        r: &SharedRoot,
        d: &Delta,
        key: &[u8],
        match_size: usize,
        out_key: Option<&mut Vec<u8>>,
        value: Option<&mut Vec<u8>>,
        memory: Option<&mut Walked>,
    ) -> Result<bool> {
        self.seek_through(r, d, key, Seek::Lower(match_size), out_key, value, memory)
    }
    pub fn get_less_than_through(
        &self,
        r: &SharedRoot,
        d: &Delta,
        key: &[u8],
        match_size: usize,
        out_key: Option<&mut Vec<u8>>,
        value: Option<&mut Vec<u8>>,
        memory: Option<&mut Walked>,
    ) -> Result<bool> {
        self.seek_through(r, d, key, Seek::Less(match_size), out_key, value, memory)
    }
    pub fn get_max_through(
        &self,
        r: &SharedRoot,
        d: &Delta,
        key: &[u8],
        out_key: Option<&mut Vec<u8>>,
        value: Option<&mut Vec<u8>>,
        memory: Option<&mut Walked>,
    ) -> Result<bool> {
        self.seek_through(r, d, key, Seek::Max, out_key, value, memory)
    }
    /// Whether no key is in `[lower, upper)`; an empty `upper` is no bound.
    pub fn is_empty(&self, r: &SharedRoot, lower: &[u8], upper: &[u8]) -> Result<bool> {
        let Some(root) = &r.0 else {
            return Ok(true);
        };
        self.own(r)?;
        self.reading(|session| {
            let mut c = session.borrow_cursor(&root.tree)?;
            Ok(!c.lower_bound(lower)? || (!upper.is_empty() && c.key() >= upper))
        })
    }
}

/// C++ `write_session`. Also what existing callers read through; on a
/// read-only database every mutating method refuses before touching storage.
#[derive(Clone)]
pub struct WriteSession {
    read: ReadSession,
    /// A session of a thread that is not the store's opener
    /// ([`Database::start_thread_session`]): it edits trees and the local
    /// root through an engine write session of its own, and does not
    /// publish the top root (the chain is the opener's).
    detached: bool,
    /// The thread's own engine write session, on a thread that is not the
    /// opener's (whose is the store's, `State::writer`).
    own: Option<engine::WriteSession>,
}

impl std::ops::Deref for WriteSession {
    type Target = ReadSession;
    fn deref(&self) -> &ReadSession {
        &self.read
    }
}

/// One ordered edit of `source` with the changes of `pending`.
fn apply_view(
    session: &engine::WriteSession,
    base: engine::Tree,
    pending: &psitri::View,
) -> Result<engine::Tree> {
    let mut edit = session.start_write_transaction(base)?;
    let mut it = pending.begin();
    while !it.is_end() {
        accounting::check()?;
        let entry = it.value();
        if entry.removed {
            edit.remove(it.key())?;
        } else {
            edit.upsert(it.key(), entry.value())?;
        }
        it.advance();
    }
    Ok(edit.get_tree()?)
}

impl WriteSession {
    fn state(&self) -> &Arc<State> {
        &self.read.view.state
    }
    /// Whether this session may edit trees and the local root.
    fn writable(&self) -> Result<()> {
        self.read.view.state.writable()
    }
    /// Not in the C++: whether this is the session of a thread that did not
    /// open the store (it writes the node-local root, not the chain's).
    pub fn is_detached(&self) -> bool {
        self.detached
    }
    /// The engine session this one writes through: the thread's own.
    fn engine(&self) -> Result<&engine::WriteSession> {
        match &self.own {
            Some(own) => {
                self.read.view.state.writable()?;
                Ok(own)
            }
            None => self.read.view.state.writer(),
        }
    }
    /// An [`OwnedWriter`] that writes through this session's engine session:
    /// the thread's own, which lives as long as the thread's handle. (An
    /// engine session of its own for every writer would end with the
    /// writer, and the engine seals the segment a session was allocating
    /// in when the session ends: a writer made for every block gave up a
    /// whole segment a block.)
    pub fn owned_writer(&self) -> Result<OwnedWriter> {
        self.writable()?;
        Ok(OwnedWriter {
            state: self.read.view.state.clone(),
            session: self.engine()?.clone(),
            apart: self.own.is_some(),
        })
    }
    /// One edit of `source`: continue from it, change it, make the result a
    /// root.
    fn edit(
        &self,
        source: &SharedRoot,
        change: impl FnOnce(&mut engine::WriteTransaction) -> Result<()>,
    ) -> Result<SharedRoot> {
        let state = self.state();
        self.writable()?;
        let writer = self.engine()?;
        state.invoke(|| {
            let mut edit = writer.start_write_transaction(native_of(state, writer, source)?)?;
            change(&mut edit)?;
            publishable(state, edit.get_tree()?)
        })
    }

    /// The fork database as it is committed now (engine root 0); on a view
    /// that publishes nothing (a clone), what the clone holds. Read from the
    /// engine through this session each time: nothing of it is kept in the
    /// process, so a commit of any thread is seen by the next call.
    pub fn get_top_root(&self) -> Result<SharedRoot> {
        self.read.get_top_root()
    }
    /// One change of the fork database (engine root 0), as the root's
    /// transaction on this thread's own session: the transaction is opened
    /// first (it **waits** while a transaction of another thread is the
    /// root's writer), `change` is given the tree that is committed at
    /// that moment and edits it, and the result is committed. Nothing can
    /// be committed in between, so two threads that each add an entry both
    /// end with their entry there; there is no copy of the root in the
    /// process that could be stale.
    ///
    /// `flush`: the commit takes the store's sync mode (`database-sync`):
    /// the commit that moves the head. Otherwise it is not flushed, in a
    /// store of any sync mode.
    ///
    /// An error of `change` ends the transaction with nothing committed.
    /// The thread that holds this transaction must not start another of
    /// the same root (the engine refuses at once).
    pub fn edit_top_root<T, E: From<Error>>(
        &self,
        flush: bool,
        change: impl FnOnce(&mut SharedRoot) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        let state = self.state();
        self.writable()?;
        if !self.read.view.publish {
            let mut root = locked(&self.read.view.top).clone();
            let result = change(&mut root)?;
            self.read.own(&root)?;
            *locked(&self.read.view.top) =
                self.edit(&root, |edit| Ok(edit.upsert(IDENTITY_KEY, IDENTITY)?))?;
            return Ok(result);
        }
        let writer = self.engine()?;
        let mut tx = state.invoke(|| Ok(writer.start_transaction(TOP_ROOT_INDEX)?))?;
        // (the committed tree: this thread is the root's writer, nobody
        // can replace it before the commit below)
        let mut root = state.invoke(|| publishable(state, writer.get_root(TOP_ROOT_INDEX)?))?;
        let result = change(&mut root)?;
        self.read.own(&root)?;
        // (C++: accounting::Publication from here to the end)
        state.invoke(|| {
            let mut edit = writer.start_write_transaction(native_of(state, writer, &root)?)?;
            edit.upsert(IDENTITY_KEY, IDENTITY)?;
            tx.primary().set_root(edit.get_tree()?)?;
            if flush {
                Ok(tx.commit()?)
            } else {
                Ok(tx.commit_synced(psitri::SyncMode::None)?)
            }
        })?;
        Ok(result)
    }
    /// Replaces the fork database with `source`, flushed as the database's
    /// durability says, and stamps it with the identity. For a store that
    /// one thread writes (the tests of this adapter, a tool): a tree that
    /// was built from an earlier [`WriteSession::get_top_root`] replaces
    /// whatever was committed since. The node uses
    /// [`WriteSession::edit_top_root`].
    pub fn set_top_root(&self, source: SharedRoot) -> Result<()> {
        self.edit_top_root(true, |root| {
            *root = source;
            Ok::<(), Error>(())
        })
    }
    /// [`WriteSession::set_top_root`] committed without a flush, in a store
    /// of any sync mode.
    pub fn set_top_root_unflushed(&self, source: SharedRoot) -> Result<()> {
        self.edit_top_root(false, |root| {
            *root = source;
            Ok::<(), Error>(())
        })
    }
    /// Sets the head cache (engine root 3) to `tree`: the objective state of
    /// the head block, for a reader that wants it in one lookup. A copy of
    /// what the fork database holds, committed without a flush. Nothing on
    /// a view that publishes nothing (a clone).
    pub fn set_head_cache(&self, tree: &SharedRoot) -> Result<()> {
        let state = self.state();
        self.writable()?;
        self.read.own(tree)?;
        if !self.read.view.publish {
            return Ok(());
        }
        let writer = self.engine()?;
        state.invoke(|| {
            publish_unflushed(
                writer,
                HEAD_CACHE_ROOT_INDEX,
                &native_of(state, writer, tree)?,
            )
        })
    }
    /// A second published root for node-local state. Publishing it never
    /// touches the top root. It is published in the engine's transaction
    /// on that root and in no other way ([`WriteSession::begin_local`],
    /// [`WriteSession::commit_local`]).
    pub fn get_local_root(&self) -> SharedRoot {
        locked(&self.read.view.local).clone()
    }

    /// Becomes the one writer of the node-local root
    /// (gofractally/psibase#2276): the engine's transaction on that root,
    /// from this thread's own session. **Waits** while a transaction of
    /// another thread is the root's writer; that wait is the only lock the
    /// node-local databases have. `Ok(None)`: the root's writer is a
    /// transaction this thread itself holds.
    ///
    /// Which root holds a node-local database is [`local_root_of`].
    pub fn begin_local(&self) -> Result<Option<LocalTransaction>> {
        let state = self.state();
        self.writable()?;
        let view = self.read.view.clone();
        if !view.publish {
            // A clone publishes nothing and is its thread's own.
            if view.local_writer.swap(true, Ordering::Acquire) {
                return Ok(None);
            }
            return Ok(Some(LocalTransaction {
                view,
                tx: None,
                ended: false,
            }));
        }
        let writer = self.engine()?;
        let tx = match state.invoke(|| Ok(writer.start_transaction(local_root_of(0))))? {
            Ok(tx) => tx,
            // "The root's writer is a transaction the calling thread
            // started": the engine refuses at once.
            Err(psitri::Error::InvalidArgument(_)) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        Ok(Some(LocalTransaction {
            view,
            tx: Some(tx),
            ended: false,
        }))
    }
    /// Publishes `source` as the node-local root and ends the transaction
    /// (the root has no writer afterwards). The commit is not flushed, in
    /// a store of any sync mode.
    pub fn commit_local(&self, mut local: LocalTransaction, source: SharedRoot) -> Result<()> {
        let state = self.state();
        if !Arc::ptr_eq(&local.view, &self.read.view) {
            return Err(foreign());
        }
        self.read.own(&source)?;
        if let Some(mut tx) = local.tx.take() {
            let writer = self.engine()?;
            state.invoke(|| {
                tx.primary().set_root(native_of(state, writer, &source)?)?;
                // The one place a node-local section is committed, and not
                // flushed, whatever `database-sync` says: the owner's rule
                // (2026-12-06) is that only the commit of a block takes the
                // configured level; every other commit is `none`. The one
                // exception is a store opened with `sync_local` (an offline
                // tool that writes node-local rows and no block: see the
                // field). A commit made with `none` is not made durable by
                // a later flushing commit, so at `flush` / `full` node-local
                // rows can be older than the chain after a power loss, and a
                // store whose node-local record is ahead of its data is
                // refused (gofractally/psibase#2432: known, deferred).
                let sync = match state.config.sync {
                    _ if !state.config.sync_local || state.temporary.load(Ordering::Relaxed) => {
                        psitri::SyncMode::None
                    }
                    Durability::None => psitri::SyncMode::None,
                    Durability::Flush => psitri::SyncMode::Fsync,
                    Durability::Full => psitri::SyncMode::Full,
                };
                Ok(tx.commit_synced(sync)?)
            })?;
        }
        *locked(&self.read.view.local) = source;
        local.end();
        Ok(())
    }
    /// C++ `upsert(root&, key, value)`.
    pub fn upsert(&self, source: &mut SharedRoot, key: &[u8], value: &[u8]) -> Result<()> {
        *source = self.edit(source, |edit| Ok(edit.upsert(key, value)?))?;
        Ok(())
    }
    /// C++ `upsert_tree(root&, key, tree)`: links `tree` whole as the value
    /// of `key` (a null root: an empty tree).
    pub fn upsert_tree(
        &self,
        source: &mut SharedRoot,
        key: &[u8],
        tree: &SharedRoot,
    ) -> Result<()> {
        let state = self.state();
        self.writable()?;
        self.read.own(tree)?;
        let writer = self.engine()?;
        *source = state.invoke(|| {
            let tree = native_of(state, writer, tree)?;
            let mut edit = writer.start_write_transaction(native_of(state, writer, source)?)?;
            edit.upsert_subtree(key, &tree)?;
            publishable(state, edit.get_tree()?)
        })?;
        Ok(())
    }
    /// C++ `remove_range(root&, lower, upper)`: removes every key in
    /// `[lower, upper)`.
    pub fn remove_range(&self, source: &mut SharedRoot, lower: &[u8], upper: &[u8]) -> Result<()> {
        self.writable()?;
        if source.is_null() {
            return Ok(());
        }
        *source = self.edit(source, |edit| {
            edit.remove_range_counted(lower, upper)?;
            Ok(())
        })?;
        Ok(())
    }
    /// C++ `upsert(root&, key, roots)`: stores a root list under `key`.
    pub fn upsert_roots(
        &self,
        source: &mut SharedRoot,
        key: &[u8],
        roots: &[SharedRoot],
    ) -> Result<()> {
        if roots.len() > MAX_ROOT_LIST {
            return Err(Error::runtime("root-list too large"));
        }
        let state = self.state();
        self.writable()?;
        let writer = self.engine()?;
        *source = state.invoke(|| {
            let mut list = writer.start_write_transaction(writer.create_temporary_tree()?)?;
            list.upsert(COUNT_KEY, &index_key(roots.len() as u32))?;
            for (i, root) in roots.iter().enumerate() {
                accounting::check()?;
                if !root.is_null() {
                    list.upsert_subtree(&index_key(i as u32), &native_of(state, writer, root)?)?;
                }
            }
            let list = list.get_tree()?;
            let mut edit = writer.start_write_transaction(native_of(state, writer, source)?)?;
            edit.upsert_subtree(key, &list)?;
            publishable(state, edit.get_tree()?)
        })?;
        Ok(())
    }
    pub fn remove(&self, source: &mut SharedRoot, key: &[u8]) -> Result<()> {
        self.writable()?;
        if source.is_null() {
            return Ok(());
        }
        *source = self.edit(source, |edit| {
            edit.remove(key)?;
            Ok(())
        })?;
        Ok(())
    }
    /// Apply changes kept aside to a tree, in key order, as one edit. With a
    /// mark: the changes as they were at that mark. The delta keeps them.
    pub fn apply(&self, source: &mut SharedRoot, changes: &Delta, at: Option<&Mark>) -> Result<()> {
        let Some(pending) = changes.view(at) else {
            return Ok(());
        };
        if pending.is_empty() {
            return Ok(());
        }
        let state = self.state();
        self.writable()?;
        self.read.own(source)?;
        // One edit for all of it: each node on the way to a changed key is
        // copied once, however many of the keys below it changed.
        let writer = self.engine()?;
        *source = state.invoke(|| {
            let tree = apply_view(writer, native_of(state, writer, source)?, &pending)?;
            publishable(state, tree)
        })?;
        Ok(())
    }
    /// Fails on a read-only database.
    pub fn require_writable(&self) -> Result<()> {
        self.writable()
    }
}

/// Which engine root holds a node-local database. All of them are under
/// one root today ([`LOCAL_ROOT_INDEX`]), so that a section that changes
/// several of them is one transaction; the choice is made here and nowhere
/// else.
pub const fn local_root_of(_database: u32) -> u32 {
    LOCAL_ROOT_INDEX
}

/// A thread's hold on the node-local root as its one writer
/// ([`WriteSession::begin_local`]). Ended by [`WriteSession::commit_local`];
/// dropped, the root is as it was. Stays on its thread (the engine's
/// transaction does).
pub struct LocalTransaction {
    view: Arc<DatabaseView>,
    tx: Option<engine::Transaction>,
    ended: bool,
}

impl LocalTransaction {
    fn end(&mut self) {
        if !self.ended {
            self.ended = true;
            // (dropping the engine's transaction aborts it)
            self.tx = None;
            if !self.view.publish {
                self.view.local_writer.store(false, Ordering::Release);
            }
        }
    }
    /// The node-local root as committed: what this transaction started
    /// from (nobody else can have published since).
    pub fn root(&self) -> SharedRoot {
        locked(&self.view.local).clone()
    }
}

impl Drop for LocalTransaction {
    fn drop(&mut self) {
        self.end();
    }
}

/// C++ `owned_writer`: a writer of trees that belong to one thread
/// (gofractally/psibase#2311: the history index of a block, built while
/// another thread executes the block). What it builds is a detached tree: no
/// root of the engine refers to it until the block's entry in the fork
/// database links it (it held engine root 3 before the v2 layout; that root
/// is the head cache now).
///
/// It has the engine write session of the thread that made it (the store's
/// on the thread that opened the store, one of its own on any other), so its
/// edits never go through another thread's session. Make it on the thread
/// that uses it.
pub struct OwnedWriter {
    state: Arc<State>,
    session: engine::WriteSession,
    /// The session is not the one that commits the store's roots (it is
    /// the session of a thread that did not open the store): what it writes
    /// is synced here, since no commit of its own ever does.
    apart: bool,
}

/// Publishes `tree` as root `root` in the engine's transaction on that root,
/// committed without a flush (C++ `publishUnflushed`). Every root but the
/// chain's is published this way: nothing writes a root except through a
/// transaction, and only the commit of a block is flushed as
/// `database-sync` says. The transaction is that root's writer for as long
/// as it lives: a session that has one open on the same root is refused
/// here.
fn publish_unflushed(session: &engine::WriteSession, root: u32, tree: &engine::Tree) -> Result<()> {
    let mut tx = session.start_transaction(root)?;
    tx.primary().set_root(tree.clone())?;
    Ok(tx.commit_synced(psitri::SyncMode::None)?)
}

impl OwnedWriter {
    /// As [`WriteSession::apply`]: the changes, in key order, as one edit of
    /// `source`, which becomes the new tree. The delta keeps them.
    pub fn apply(&self, source: &mut SharedRoot, changes: &Delta) -> Result<()> {
        let Some(pending) = changes.view(None) else {
            return Ok(());
        };
        if pending.is_empty() {
            return Ok(());
        }
        let state = &self.state;
        state.writable()?;
        if let Some(root) = &source.0 {
            if !Arc::ptr_eq(&root.state, state) {
                return Err(foreign());
            }
        }
        let session = &self.session;
        let tree = apply_view(session, native_of(state, session, source)?, &pending)?;
        // A detached tree: no root of the engine refers to it until the
        // block's entry in the fork database links it.
        *source = retain(state, session.share(tree));
        if self.apart {
            // The commit that links the tree is another session's, and a
            // commit vouches only for what its own session wrote: this
            // session's writes are synced now, as the store's sync mode
            // says (`engine::WriteSession::sync`).
            let sync = match state.config.sync {
                _ if state.temporary.load(Ordering::Relaxed) => psitri::SyncMode::None,
                Durability::None => psitri::SyncMode::None,
                Durability::Flush => psitri::SyncMode::Fsync,
                Durability::Full => psitri::SyncMode::Full,
            };
            session.sync(sync)?;
        }
        Ok(())
    }
}

// ---- the sidecar files ------------------------------------------------------

fn io(what: &str) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |e| Error::Io(what.to_string(), e)
}

fn read_identity_file(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path.join(FORMAT_FILE))
        .map_err(|_| Error::runtime("psitri database identity missing"))
}

fn sync_directory(path: &Path) -> Result<()> {
    let dir = std::fs::File::open(path).map_err(io("cannot open database directory"))?;
    dir.sync_all()
        .map_err(io("cannot persist database directory"))
}

fn write_identity_file(path: &Path) -> Result<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path.join(FORMAT_FILE))
        .map_err(io("cannot create database identity"))?;
    file.write_all(IDENTITY)
        .and_then(|_| file.sync_all())
        .map_err(io("cannot persist database identity"))?;
    drop(file);
    sync_directory(path)
}

fn write_initializing_file(path: &Path) -> Result<()> {
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path.join(INIT_FILE))
        .map_err(io("cannot begin database initialization"))?;
    file.sync_all()
        .map_err(io("cannot begin database initialization"))?;
    drop(file);
    sync_directory(path)
}

fn remove_contents(path: &Path) {
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && !p.is_symlink() {
                let _ = std::fs::remove_dir_all(&p);
            } else {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

fn is_empty_dir(path: &Path) -> bool {
    std::fs::read_dir(path)
        .map(|mut d| d.next().is_none())
        .unwrap_or(false)
}

/// `mkdtemp(path/"psibase-temporary-XXXXXX")`: a new, empty, private
/// directory that nothing else has.
fn make_temporary_directory(parent: &Path) -> Result<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64)
        ^ ((std::process::id() as u64) << 32);
    let letters = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    for _ in 0..1000 {
        let mut name = String::from("psibase-temporary-");
        for _ in 0..6 {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            name.push(letters[((seed >> 33) % letters.len() as u64) as usize] as char);
        }
        let candidate = parent.join(name);
        match std::fs::DirBuilder::new().mode(0o700).create(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(Error::Io(
                    "create temporary psibase database directory".into(),
                    e,
                ))
            }
        }
    }
    Err(Error::runtime(
        "create temporary psibase database directory",
    ))
}

fn absolute(path: &Path) -> PathBuf {
    // std::filesystem::absolute(..).lexically_normal()
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut result = PathBuf::new();
    for part in joined.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                result.pop();
            }
            other => result.push(other),
        }
    }
    result
}

// ---- the database -----------------------------------------------------------

/// C++ `storage::database`: an open store, or a clone's view of one.
pub struct Database {
    view: Arc<DatabaseView>,
}

impl Database {
    /// C++ `database(path, config, mode)`.
    pub fn open(requested: &Path, config: &DatabaseConfig, mode: OpenMode) -> Result<Database> {
        // The maintained C++ engine reads these benchmark environment
        // overrides. The Rust engine does not; they are refused all the same,
        // so that a configuration one node refuses the other refuses too.
        for name in [
            "HEART_PAGE_BYTES",
            "HEART_PINNED_MB",
            "HEART_READ_CACHE",
            "HEART_READ_CACHE_SEC",
        ] {
            if std::env::var_os(name).is_some() {
                return Err(Error::runtime(format!(
                    "Unsupported psitri engine environment override {name}; psibase uses explicit \
                     storage configuration"
                )));
            }
        }
        let temporary = mode == OpenMode::Temporary;
        let mut path = absolute(&if temporary && requested.as_os_str().is_empty() {
            std::env::temp_dir()
        } else {
            requested.to_path_buf()
        });
        if temporary {
            std::fs::create_dir_all(&path)
                .map_err(io("create temporary psibase database directory"))?;
            // A new, empty, private directory. Never adopt or remove a
            // pre-existing store.
            path = make_temporary_directory(&path)?;
        }
        let result = Self::open_at(&path, config, mode);
        if result.is_err() && temporary {
            let _ = std::fs::remove_dir_all(&path);
        }
        result
    }

    fn open_at(path: &Path, config: &DatabaseConfig, mode: OpenMode) -> Result<Database> {
        let readonly = mode == OpenMode::ReadOnly;
        let temporary = mode == OpenMode::Temporary;
        let directory_exists = path.exists();
        if path.join(INIT_FILE).exists() {
            let complete = path.join(FORMAT_FILE).exists() && read_identity_file(path)? == IDENTITY;
            if complete {
                // Only removing the marker was left to do.
                if !readonly {
                    let _ = std::fs::remove_file(path.join(INIT_FILE));
                }
            } else if matches!(mode, OpenMode::ReadOnly | OpenMode::ReadWrite) {
                return Err(Error::runtime(
                    "database does not exist: its initialization was interrupted",
                ));
            } else {
                // An earlier initialization of this directory stopped before
                // the identity was durable. Nothing was ever published from
                // it.
                remove_contents(path);
            }
        }
        let nonempty = directory_exists && !is_empty_dir(path);
        let existing = path.join(FORMAT_FILE).exists();
        if existing && read_identity_file(path)? != IDENTITY {
            return Err(Error::runtime("unsupported psibase storage format"));
        }
        if nonempty && !existing {
            return Err(Error::runtime(
                "unidentified database directory; use a fresh psitri database",
            ));
        }
        if matches!(mode, OpenMode::ReadOnly | OpenMode::ReadWrite) && !existing {
            return Err(Error::runtime("database does not exist"));
        }
        if mode == OpenMode::CreateNew && nonempty {
            return Err(Error::runtime("database already exists"));
        }
        if mode == OpenMode::Trunc && existing {
            std::fs::remove_dir_all(path).map_err(io("cannot remove the database"))?;
        }
        let fresh = !existing || mode == OpenMode::Trunc;
        // A store whose last writer never closed it (killed, crashed,
        // fail-stopped) is recovered by the C++ engine on the next read-write
        // open. Recovery writes, so a read-only open cannot do it and must
        // not read through what was left behind. (So does the Rust engine,
        // from psitri e52df935 on.)
        let unclean = !fresh && !engine::Database::closed_cleanly(path);
        if unclean && readonly {
            return Err(Error::runtime(
                "database was not shut down cleanly; open it read-write once to recover it",
            ));
        }
        let created_directory = fresh && !path.exists();
        let opened = (|| -> Result<Database> {
            if fresh && !temporary {
                std::fs::create_dir_all(path)
                    .map_err(io("cannot create the database directory"))?;
                write_initializing_file(path)?;
            }
            let mut cfg = engine::Config::default();
            // A temporary store is deleted when it closes; nothing in it can
            // outlive the process, so it never pays for a flush.
            let sync = if temporary {
                Durability::None
            } else {
                config.sync
            };
            cfg.set_sync_mode(match sync {
                Durability::None => psitri::SyncMode::None,
                Durability::Flush => psitri::SyncMode::Fsync,
                Durability::Full => psitri::SyncMode::Full,
            });
            // A flushed commit is only as good as the proof that all of it
            // reached the disk: checksum what each durable commit covers so a
            // power-loss rebuild can tell a complete flush from a partial
            // one. (Refused by the Rust engine: see
            // `allow_sync_without_checksums`.)
            cfg.checksum_on_commit =
                (sync != Durability::None && !config.allow_sync_without_checksums) as u8;
            cfg.enable_read_cache = 0;
            cfg.max_pinned_cache_size_mb = 0;
            // The store's bounds (gofractally/psibase#2322): a write that
            // needs room beyond them is refused.
            if config.max_bytes != 0 {
                cfg.max_database_size = config.max_bytes as i64;
            }
            cfg.min_free_disk_space = config.min_free_bytes as i64;
            let mut checked = false;
            if !fresh && !unclean && !readonly {
                checked = true;
                // Validate the native manifest in genuine read-only mode
                // before acquiring a writable engine/session. Never repair
                // another store.
                let check = engine::Database::open(path, psitri::OpenMode::ReadOnly, &cfg)?;
                let reader = check.start_read_session()?;
                if reader
                    .create_cursor(TOP_ROOT_INDEX)?
                    .get(IDENTITY_KEY)?
                    .as_deref()
                    != Some(IDENTITY)
                {
                    return Err(Error::runtime("psibase manifest identity mismatch"));
                }
            }
            // The check above held the store's files locked a moment ago.
            // A child process that another thread is starting at that
            // moment inherits copies of those descriptors, and with them
            // the locks, until its exec closes them: the open that follows
            // then finds the store locked by nobody that exists. So after
            // the check, and only then, a locked store is waited for, for a
            // bounded time (3 s); a store that another process really holds
            // is still refused.
            let mut tries = 0;
            let db = loop {
                match engine::Database::open(
                    path,
                    if readonly {
                        psitri::OpenMode::ReadOnly
                    } else if fresh {
                        psitri::OpenMode::CreateOnly
                    } else {
                        psitri::OpenMode::OpenExisting
                    },
                    &cfg,
                ) {
                    Err(psitri::Error::Locked { .. }) if checked && tries < 300 => {
                        tries += 1;
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    other => break other?,
                }
            };
            let reader = db.start_read_session()?;
            let writer = if readonly {
                None
            } else {
                Some(db.start_write_session()?)
            };
            let state = Arc::new(State {
                writer,
                reader: Some(reader),
                engine: Some(db),
                id: NEXT_STATE_ID.fetch_add(1, Ordering::Relaxed),
                opener: std::thread::current().id(),
                path: path.to_path_buf(),
                readonly,
                // Set once the store is known to be whole: until then the
                // caller removes the directory.
                temporary: AtomicBool::new(false),
                config: *config,
                on_full: Mutex::new(None),
            });
            let (top, local);
            if readonly {
                let reader = state.reader()?;
                if reader
                    .create_cursor(TOP_ROOT_INDEX)?
                    .get(IDENTITY_KEY)?
                    .as_deref()
                    != Some(IDENTITY)
                {
                    return Err(Error::runtime("psibase manifest identity mismatch"));
                }
                top = retain(&state, reader.get_root(TOP_ROOT_INDEX)?.share());
                local = retain(&state, reader.get_root(LOCAL_ROOT_INDEX)?.share());
            } else {
                let writer = state.writer()?;
                if fresh {
                    let mut tx = writer.start_transaction(TOP_ROOT_INDEX)?;
                    tx.upsert(IDENTITY_KEY, IDENTITY)?;
                    tx.commit()?;
                }
                top = publishable(&state, writer.get_root(TOP_ROOT_INDEX)?)?;
                local = publishable(&state, writer.get_root(LOCAL_ROOT_INDEX)?)?;
            }
            if fresh {
                write_identity_file(path)?;
                if !temporary {
                    std::fs::remove_file(path.join(INIT_FILE))
                        .map_err(io("cannot finish database initialization"))?;
                }
            }
            Ok(Database {
                view: Arc::new(DatabaseView {
                    state,
                    // (a view that publishes reads the fork database
                    // from the engine: `ReadSession::get_top_root`)
                    top: Mutex::new(SharedRoot::null()),
                    local: Mutex::new(local),
                    publish: true,
                    local_writer: AtomicBool::new(false),
                }),
            })
        })();
        match opened {
            Ok(db) => {
                // From here on the store is whole and its directory is the
                // State's to remove.
                db.view.state.temporary.store(temporary, Ordering::Relaxed);
                Ok(db)
            }
            Err(e) => {
                if fresh && !temporary {
                    // The engine is closed (everything made above is
                    // dropped). Take back everything this call created, so
                    // the same path can be initialized again. An existing
                    // store is never touched: `fresh` means the directory was
                    // absent or empty.
                    remove_contents(path);
                    if created_directory {
                        let _ = std::fs::remove_dir(path);
                    }
                }
                Err(e)
            }
        }
    }

    /// C++ `clone()`: a view that starts from what this one has published
    /// and publishes nothing itself. The storage is shared.
    pub fn clone_view(&self) -> Result<Database> {
        let top = self.start_read_session().get_top_root()?;
        Ok(Database {
            view: Arc::new(DatabaseView {
                state: self.view.state.clone(),
                top: Mutex::new(top),
                local: Mutex::new(locked(&self.view.local).clone()),
                publish: false,
                local_writer: AtomicBool::new(false),
            }),
        })
    }
    /// The store's own reader: the writer thread's.
    fn own_reader(&self) -> engine::ReadSession {
        self.view
            .state
            .reader
            .clone()
            .expect("the store's reader lives as long as its state")
    }
    /// A compatibility proxy is also used for reads by existing psibase
    /// callers. On a read-only database every mutating method rejects the
    /// operation before touching storage.
    ///
    /// This is the session of the thread that opened the store: it reads
    /// through the store's own reader and writes through its one writer. A
    /// thread that only reads takes [`Database::start_thread_session`].
    pub fn start_write_session(&self) -> WriteSession {
        WriteSession {
            read: ReadSession {
                view: self.view.clone(),
                reader: SessionReader::Read(self.own_reader()),
            },
            detached: false,
            own: None,
        }
    }
    /// C++ `start_owned_writer()`. See [`OwnedWriter`].
    pub fn start_owned_writer(&self) -> Result<OwnedWriter> {
        self.view.state.writable()?;
        Ok(OwnedWriter {
            state: self.view.state.clone(),
            session: self.view.state.writer_here()?,
            // (a session of its own off the opening thread: its end syncs)
            apart: false,
        })
    }
    /// The read session of the thread that opened the store (it shares the
    /// store's reader).
    pub fn start_read_session(&self) -> ReadSession {
        ReadSession {
            view: self.view.clone(),
            reader: SessionReader::Read(self.own_reader()),
        }
    }
    /// A read session for the calling thread: the store's reader on the
    /// thread that opened the store, an engine read session of its own on any
    /// other, so that no two threads ever read through one engine session.
    /// The second kind takes one of the store's session slots for as long as
    /// it lives: it is for the rare read made outside a thread session, not
    /// for a read per request.
    pub fn start_read_session_here(&self) -> Result<ReadSession> {
        let state = &self.view.state;
        if std::thread::current().id() == state.opener {
            return Ok(self.start_read_session());
        }
        Ok(ReadSession {
            view: self.view.clone(),
            reader: SessionReader::Read(state.engine()?.start_read_session()?),
        })
    }
    /// Not in the C++ (which keeps a reader per thread behind `threadReader`
    /// and gives every thread the one writer behind a gate): the session of
    /// a thread that did not open the store. It has an engine session of its
    /// own (one of the store's 64 session slots), a write session when the
    /// store is writable, so nothing it reads or writes goes through another
    /// thread's session. Make one per thread and keep it, do not make one per
    /// request.
    pub fn start_thread_session(&self) -> Result<WriteSession> {
        let state = &self.view.state;
        let (reader, own) = if state.readonly {
            (
                SessionReader::Read(state.engine()?.start_read_session()?),
                None,
            )
        } else {
            let own = state.engine()?.start_write_session()?;
            (SessionReader::Write(own.clone()), Some(own))
        };
        Ok(WriteSession {
            read: ReadSession {
                view: self.view.clone(),
                reader,
            },
            detached: true,
            own,
        })
    }
    /// Unknown: the engine has no pressure signal.
    pub fn is_slow(&self) -> Option<bool> {
        None
    }
    /// C++ `usage()`. The Rust engine reports the size and the configured
    /// bound; which bound is in force and whether the filesystem reserves
    /// blocks it does not say (`disk_bound` false, `blocks_reserved` true). A
    /// read-only database reports zeros.
    pub fn usage(&self) -> UsageInfo {
        let usage = self
            .view
            .state
            .engine
            .as_ref()
            .and_then(|db| db.usage().ok());
        UsageInfo {
            size_bytes: usage.map_or(0, |u| u.size_bytes),
            limit_bytes: usage.map_or(0, |u| u.configured_bytes),
            disk_bound: false,
            blocks_reserved: true,
        }
    }
    /// Not in the C++ adapter: how many commits of this process waited for
    /// the device since the store was opened (the engine's count). 0 for a
    /// store that is closed. Only the publication of the top root is ever
    /// one of them.
    pub fn commit_flushes(&self) -> u64 {
        self.view
            .state
            .engine
            .as_ref()
            .and_then(|db| db.commit_flushes().ok())
            .unwrap_or(0)
    }
    /// Not in the C++ adapter: the store's passive health reader
    /// (gofractally/psibase#2396), for a thread that samples the store's
    /// figures without being a session. It takes no lock a writer takes
    /// and does not keep the store open: once the store is closed its
    /// samples are `None`. `None` here: the store is closed already.
    pub fn health_reader(&self) -> Option<HealthReader> {
        self.view
            .state
            .engine
            .as_ref()
            .and_then(|db| db.health_reader().ok())
    }
    /// The segment size and the compactor's thresholds in force, from the
    /// store's health figures (what the compactor's next pass goes by; psitri
    /// 4d2d8ae3). `None`: the store is closed.
    pub fn store_sizes(&self) -> Option<StoreSizes> {
        let h = self.view.state.engine.as_ref()?.health().ok()?;
        Some(StoreSizes {
            segment_size: h.segment_bytes,
            compact_threshold: h.compact_unpinned_threshold_bytes,
            compact_threshold_pinned: h.compact_pinned_threshold_bytes,
        })
    }
    /// Not in the C++ adapter, and not a setting of the node: the engine's
    /// run-time setting of the compactor's thresholds on the open store,
    /// for an experiment on a node of one's own (psibrowser's recordings of
    /// the segments, gofractally/psitri#63). MiB of freed space at which
    /// the compactor takes a segment that is not pinned, and one that is;
    /// the segment size (32) leaves it only the wholly freed ones, more is
    /// refused. In force at the compactor's next pass and in
    /// [`store_sizes`](Self::store_sizes) at once; the next open of the
    /// store sets the node's own again.
    pub fn set_compact_thresholds(&self, unpinned_mb: u32, pinned_mb: u32) -> Result<()> {
        let db = self.open_engine()?;
        Ok(db.set_compact_thresholds(unpinned_mb, pinned_mb)?)
    }
    /// The same kind of setting: the engine's read cache on (reads are
    /// sampled, and what they find hot is promoted into segments the store
    /// keeps pinned) with a pinned cache of `pinned_cache_mb` MiB, or off.
    /// The node opens its store with the cache off and no pinned cache,
    /// and the next open does so again.
    pub fn set_read_cache(&self, enabled: bool, pinned_cache_mb: u64) -> Result<()> {
        let db = self.open_engine()?;
        let mut settings = db.read_cache_settings()?;
        settings.enabled = enabled;
        settings.pinned_cache_mb = pinned_cache_mb;
        Ok(db.set_read_cache_settings(settings)?)
    }
    /// Whether the engine's read cache is on, and its pinned cache's size
    /// in MiB, as they are now. `None`: the store is closed.
    pub fn read_cache(&self) -> Option<(bool, u64)> {
        let settings = self
            .view
            .state
            .engine
            .as_ref()?
            .read_cache_settings()
            .ok()?;
        Some((settings.enabled, settings.pinned_cache_mb))
    }
    fn open_engine(&self) -> Result<&engine::Database> {
        self.view
            .state
            .engine
            .as_ref()
            .ok_or_else(|| Error::runtime("database is closed"))
    }
    /// What the store asked for and was given at this open (its health
    /// figures); [`capped_store_warning`] makes the node's warning. `None`:
    /// the store is closed.
    pub fn address_space(&self) -> Option<AddressSpaceInfo> {
        let h = self.view.state.engine.as_ref()?.health().ok()?;
        Some(AddressSpaceInfo {
            asked: h.address_space_asked_bytes,
            granted: h.address_space_granted_bytes,
            configured: h.max_database_size_bytes,
        })
    }
    /// Called each time a write is refused for lack of room. Set once, before
    /// the database is shared.
    pub fn on_full(&self, f: impl Fn(&FullInfo) + Send + Sync + 'static) {
        *locked(&self.view.state.on_full) = Some(Arc::new(f));
    }
    pub fn directory(&self) -> &Path {
        &self.view.state.path
    }
    /// The sync level the store was opened with (`database-sync`).
    pub fn sync(&self) -> Durability {
        self.view.state.config.sync
    }
    pub fn read_only(&self) -> bool {
        self.view.state.readonly
    }
    /// Whether `writer` was made by this view (not by a clone or another
    /// database).
    pub fn owns(&self, writer: &WriteSession) -> bool {
        Arc::ptr_eq(&writer.read.view, &self.view)
    }
    /// The root beside the chain's two. Every handle is the same root.
    pub fn get_cache_root(&self) -> CacheRoot {
        CacheRoot {
            state: self.view.state.clone(),
        }
    }
    /// Not in the C++ (where the engine closes with the last
    /// `shared_ptr`): whether the store's engine reports itself whole. For
    /// tests.
    pub fn engine_is_open(&self) -> bool {
        self.view.state.engine().is_ok()
    }
}

/// C++ `cache_root`: a flat key/value tree on an engine root of its own
/// (root 2), for data that can be rebuilt: the node's compiled service
/// modules.
///
/// It is no part of the chain. Nothing under the top root or the local root
/// refers to this root, so it is in no revision, fork, state hash or
/// snapshot; publishing, reverting or pruning a revision does not touch it,
/// and a clone of the database sees the same one.
///
/// In the C++ this root is written by a thread of its own, which owns the
/// root's engine session; `put`, `erase` and `clear` hand the change to it
/// and return when it is published. Here the change is made by the calling
/// thread on its own engine session, inside the root's transaction (two
/// threads that write at once take turns, neither loses its change), and is
/// published before the call returns. Like the local root it is published
/// without a flush.
#[derive(Clone)]
pub struct CacheRoot {
    state: Arc<State>,
}

impl CacheRoot {
    /// False for a read-only database: reads work, writes do nothing.
    pub fn writable(&self) -> bool {
        !self.state.readonly
    }
    pub fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        // Unlike `reading`, not charged to, or cancelled with, the request
        // that happens to need a module.
        Ok(self
            .state
            .reader_here()?
            .create_cursor(CACHE_ROOT_INDEX)?
            .get(key)?)
    }
    fn edit(
        &self,
        change: impl FnOnce(&engine::WriteSession) -> Result<engine::Tree>,
    ) -> Result<()> {
        if self.state.readonly {
            return Ok(());
        }
        // The calling thread's session, and the root's transaction first:
        // the change is made to the root as it is once this thread is the
        // root's writer, never to a copy another thread has since replaced.
        let writer = self.state.writer_here()?;
        let mut tx = writer.start_transaction(CACHE_ROOT_INDEX)?;
        let tree = change(&writer)?;
        tx.primary().set_root(tree)?;
        Ok(tx.commit_synced(psitri::SyncMode::None)?)
    }
    pub fn put(&self, key: &[u8], value: &[u8]) -> Result<()> {
        self.edit(|writer| {
            let mut edit = writer.start_write_transaction(writer.get_root(CACHE_ROOT_INDEX)?)?;
            edit.upsert(key, value)?;
            Ok(edit.get_tree()?)
        })
    }
    pub fn erase(&self, key: &[u8]) -> Result<()> {
        self.edit(|writer| {
            let mut edit = writer.start_write_transaction(writer.get_root(CACHE_ROOT_INDEX)?)?;
            edit.remove(key)?;
            Ok(edit.get_tree()?)
        })
    }
    pub fn clear(&self) -> Result<()> {
        self.edit(|writer| Ok(writer.create_temporary_tree()?))
    }
    /// Every key with the size of its value, in key order.
    pub fn sizes(&self) -> Result<Vec<(Vec<u8>, u64)>> {
        let mut result = Vec::new();
        let mut cursor = self.state.reader_here()?.create_cursor(CACHE_ROOT_INDEX)?;
        let mut found = cursor.seek_begin()?;
        while found {
            if let Some(size) = cursor.value_size()? {
                result.push((cursor.key().to_vec(), size));
            }
            found = cursor.next()?;
        }
        Ok(result)
    }
}
