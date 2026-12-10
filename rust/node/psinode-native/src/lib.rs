//! The native side of psinode: the Rust port of `libraries/psibase/native`.
//!
//! One module for each C++ file, with the C++ names:
//!
//! | Module | C++ |
//! |---|---|
//! | [`db`] | `db.hpp`, `usePsitri.cpp`: the database layer |
//! | [`db_mode`] | `DbMode` and the per-database rules of `kvOpen` and `kvPut` |
//! | [`bucket_set`] | `BucketSet.{hpp,cpp}`: a service's database handles |
//! | [`native_functions`] | `NativeFunctions.{hpp,cpp}`: the host functions |
//! | [`execution_context`] | `ExecutionContext.hpp`, `ExecutionContextWasmtime.cpp`: one service in one transaction |
//! | [`action_context`] | `ActionContext.hpp` |
//! | [`transaction_context`] | `TransactionContext.{hpp,cpp}` |
//! | [`block_context`] | `BlockContext.{hpp,cpp}` |
//! | [`system_context`] | `SystemContext.{hpp,cpp}` |
//! | [`vm_engine`] | `VmEngine.{hpp,cpp}`: `setCode`, the module cache |
//! | [`prover`], [`verify_prover`] | `Prover.hpp`, `VerifyProver.{hpp,cpp}` |
//! | [`header_validation`] | common `headerValidation.hpp` |
//! | [`fork_db`] | the validation side of `ForkDb.hpp`: header state, signatures, `execute_block` |
//! | [`error`] | the exception types the C++ tells apart |
//! | [`socket`] | `Socket.{hpp,cpp}`: sockets as native objects |
//! | [`log_socket`] | `LogSocket.{hpp,cpp}`: socket 1, the node's log |
//! | [`mount`] | `Mount.{hpp,cpp}`: the host files `readFile` reads (`psinode/MOUNTS.md`) |
//! | [`watchdog`] | `Watchdog.{hpp,cpp}`: time limits |
//! | [`published`] | not in the C++: a value one thread publishes and many read without a lock (the head) |
//! | [`usage`] | usage metering: identities, counters, retention (`usage.hpp`, `usage.cpp`) |
//! | [`usage_meter`] | `UsageMeter.{hpp,cpp}`: the node's usage meter, a connection's identity, and who may write a `SocketIdentityRow` or a `RunOriginRow` |
//! | [`run_queue`] | `RunQueue.{hpp,cpp}`, `BlockContext::callRun` / `callTimer` / `execAsync*` |
//!
//! The storage adapter under [`db`] is the crate `psinode-storage`; the wasm
//! engine under [`execution_context`] is `psizam::engine`. `NOTES.md` has the
//! transaction and block flow, every native function with its C++ source,
//! and what is not ported.

pub mod action_context;
pub mod block_compressor;
pub mod block_context;
pub mod block_store_stats;
pub mod bucket_set;
pub mod budget;
pub mod db;
pub mod db_mode;
pub mod error;
pub mod event_indexer;
pub mod index_gas;
pub mod index_threads;
pub mod execution_context;
pub mod file_store;
pub mod fork_db;
pub mod header_validation;
pub mod health;
pub mod log_socket;
pub mod mount;
pub mod native_functions;
pub mod prover;
pub mod published;
pub mod run_queue;
pub mod section_stats;
pub mod socket;
pub mod state_delta;
pub mod state_delta_merge;
pub mod state_delta_merger;
pub mod state_delta_set;
pub mod state_deltas;
pub mod system_context;
pub mod transaction_context;
pub mod ui_event_stream;
pub mod ui_events;
pub mod usage;
pub mod usage_meter;
pub mod verify_prover;
pub mod vm_engine;
pub mod watchdog;

pub use error::{Error, Result};
