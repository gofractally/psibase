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
//! # One thread
//!
//! The handles of the Rust psitri port are reference-counted and not `Send`,
//! so nothing here is either: a [`Database`] and everything made from it
//! belong to the thread that opened it. The C++ serializes its one writer
//! behind a gate, gives each reading thread an engine reader, and runs the
//! cache root's writes on a thread of their own; here there is nothing to
//! serialize. See `NOTES.md` for what that leaves out and what has to change
//! when psitri's handles can cross threads.

pub mod accounting;
mod psitri_storage;

pub use psitri_storage::{
    needs_recovery, prefix_end, CacheRoot, Database, DatabaseConfig, Delta, Durability, Error, FullInfo, Mark,
    OpenMode, OwnedWriter, ReadSession, Result, SharedRoot, UsageInfo, WriteSession,
    CACHE_ROOT_INDEX, COUNT_KEY, FORMAT_FILE, IDENTITY, IDENTITY_KEY, INIT_FILE, LOCAL_ROOT_INDEX,
    MAX_ROOT_LIST, OWNED_ROOT_INDEX, TOP_ROOT_INDEX,
};
