//! The native storage boundary of psinode: C++ `psibase::storage`
//! (`libraries/psibase/native/include/psibase/storage.hpp`) and its
//! implementation on `psitri::big_engine`
//! (`libraries/psibase/native/src/psitriStorage.cpp`).
//!
//! Payloads are opaque bytes. No engine type escapes this crate.
//!
//! | C++ (`psibase::storage`) | here |
//! |---|---|
//! | `database`, `database_config`, `open_mode`, `durability` | [`Database`], [`DatabaseConfig`], [`OpenMode`], [`Durability`] |
//! | `read_session`, `write_session` | [`ReadSession`], [`WriteSession`] (dereferences to `ReadSession`) |
//! | `shared_root` | [`SharedRoot`] |
//! | `delta`, `delta::mark` | [`Delta`], [`Mark`] |
//! | `owned_writer` | [`OwnedWriter`] |
//! | `cache_root` | [`CacheRoot`] |
//! | `full_info`, `usage_info` | [`FullInfo`], [`UsageInfo`] |
//!
//! # Threads
//!
//! The shared types cross threads: [`Database`], [`SharedRoot`] and
//! [`CacheRoot`] are `Send + Sync` (reference-counted with `Arc`), and a
//! session is `Send`. What they keep of the C++ arrangement, and what they do
//! not:
//!
//! * **one writer.** The thread that opens the store writes it, through
//!   [`Database::start_write_session`]. The C++ gate around the writer
//!   (`SerializedNativeAccess`) is not here: no second thread is given the
//!   writer. A session made for another thread
//!   ([`Database::start_thread_session`]) refuses every write;
//! * **a reader per thread, and no lock of this crate on a read.** Each
//!   session reads through an engine read session; a thread session has one
//!   of its own. The published roots of a view (`get_top_root`,
//!   `get_local_root`) are behind a mutex that only the writer takes, when
//!   it publishes;
//! * a root is immutable and may be read, copied and dropped on any thread.
//!   A copy shares one reference count with the root it was copied from;
//!   [`SharedRoot::unshared`] gives a thread a handle whose count is its own.
//!
//! The cache root's writer thread and the pool of readers of the C++ are
//! not ported. See `NOTES.md`.

pub mod accounting;
mod psitri_storage;

pub use psitri_storage::{
    capped_store_warning, needs_recovery, prefix_end, verify_store, AddressSpaceInfo, CacheRoot, Database, DatabaseConfig, Delta, Durability, Error, FullInfo,
    HealthLimitKind, HealthReader, Mark, PriorShutdown, SegmentHealth, StoreHealth,
    OpenMode, OwnedWriter, ReadSession, Result, SharedRoot, StoreSizes, UsageInfo, WriteSession,
    CACHE_ROOT_INDEX, COUNT_KEY, FORMAT_FILE, IDENTITY, IDENTITY_KEY, INIT_FILE, LOCAL_ROOT_INDEX,
    MAX_ROOT_LIST, OWNED_ROOT_INDEX, TOP_ROOT_INDEX,
};

// What crosses threads, checked by the compiler.
const _: fn() = || {
    fn send_sync<T: Send + Sync>() {}
    fn send<T: Send>() {}
    send_sync::<Database>();
    send_sync::<SharedRoot>();
    send_sync::<CacheRoot>();
    send_sync::<HealthReader>();
    send::<ReadSession>();
    send::<WriteSession>();
    send::<OwnedWriter>();
};
