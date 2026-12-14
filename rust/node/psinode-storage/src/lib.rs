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
//! * **a write session per thread.** The thread that opens the store has
//!   [`Database::start_write_session`]; every other thread has an engine
//!   write session of its own ([`Database::start_thread_session`]). Any of
//!   them edits trees, writes the node-local root and changes the fork
//!   database (the top root), each root inside the engine's transaction on
//!   it ([`WriteSession::edit_top_root`]). The C++ gate around one shared
//!   writer (`SerializedNativeAccess`) is not here;
//! * **the node-local root has one writer at a time, and the engine says
//!   who** ([`WriteSession::begin_local`]: the engine's transaction on that
//!   root; gofractally/psibase#2276). There is no lock of this crate around
//!   it;
//! * **no lock of this crate on a read.** Each session reads through an
//!   engine session of its thread's own. The top root is read from the
//!   engine (`get_top_root`); the published node-local root of a view
//!   (`get_local_root`) is behind a mutex taken when one is published;
//! * a root is immutable and may be read, copied and dropped on any thread.
//!   A copy shares one reference count with the root it was copied from;
//!   [`SharedRoot::unshared`] gives a thread a handle whose count is its own.
//!
//! The cache root's writer thread and the pool of readers of the C++ are
//! not ported. See `NOTES.md`.

pub mod accounting;
pub mod layout;
pub mod memory;
mod psitri_storage;
mod walked;

pub use psitri_storage::{
    capped_store_warning, local_root_of, needs_recovery, prefix_end, verify_store, wait_unlocked,
    AddressSpaceInfo, CacheRoot, Database, DatabaseConfig, Delta, Durability, Error, FullInfo,
    HealthLimitKind, HealthReader, LocalTransaction, Mark, OpenMode, OwnedWriter, PriorShutdown,
    ReadSession, Result, SegmentHealth, SharedRoot, StoreHealth, StoreSizes, UsageInfo,
    WriteSession, CACHE_ROOT_INDEX, COUNT_KEY, FORMAT_FILE, HEAD_CACHE_ROOT_INDEX, IDENTITY,
    IDENTITY_KEY, INIT_FILE, LOCAL_ROOT_INDEX, MAX_ROOT_LIST, TOP_ROOT_INDEX,
    USER_READ_BYTES_COUNTED,
};
pub use walked::Walked;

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
