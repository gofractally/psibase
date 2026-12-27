//! The wasm engine of a psibase node: services compiled and run on the
//! pinned wasmtime fork, configured as the C++ node configures it.
//!
//! This is the Rust counterpart of `libraries/psibase/native/src/
//! ExecutionContextWasmtime.cpp`, `WasmtimeHost.hpp` and the Rust shim psizam
//! ships (`psizam/wasmtime/shim`), without the chain: it is generic over the
//! object a store holds and knows nothing about accounts, databases or
//! transactions. `NOTES.md` lists every engine option with its C++ source,
//! the calling convention, the limits, and what was compared with the C++.
//!
//! What a node does with it, in order:
//!
//! 1. [`host_imports`] for its implementation of [`Host`] (the 42 host
//!    functions), and [`Runtimes::new`]: six engines, for each code version
//!    (0: strict floats; 1: performance floats; 2: version 1 with tail
//!    calls) one with and one without an instance pool.
//! 2. For a service's code: [`ModuleCache::get`], or [`ModuleCache::obtain`],
//!    which admits it (`psizam::admission`), compiles it with the stack cost
//!    admission computed for each function, and keeps the artifact.
//! 3. [`ModuleCache::instantiate`] with the chain's limits, then
//!    [`Instance::init`] with the transaction's remaining stack.
//! 4. [`Instance::run`] around [`Instance::enter`] for each action; a host
//!    function that calls another service gives it the caller's remaining
//!    stack minus [`STACK_USAGE_FOR_CALL`].
//! 5. [`Interrupter::fire`] from the watchdog's thread; [`classify`] to
//!    decide what a failure was.

pub mod cache;
pub mod config;
mod error;
mod host;
mod native_stack;
pub mod ranges;
mod runtime;
pub mod stack_meter;
/// For this crate's own tests and its example (the feature `testing`); no
/// build of the node has it.
#[cfg(feature = "testing")]
pub mod testing;

pub use cache::{
    artifact_key, artifact_key_under, ArtifactCache, ArtifactStore, CacheStats, CodeKey, Compiled,
    ModuleCache, ObtainError, Runtimes,
};
pub use config::claim_draws;
pub use config::{
    build_identity, engine_config, every_operator_cost, Costs, EngineHandle, EngineOptions,
    DEFAULT_POOL_INSTANCES, ENTRY_NATIVE_BYTES_PER_BUDGET, ENTRY_NATIVE_STACK_BYTES,
    FRAME_NATIVE_BYTES_PER_BUDGET, MAX_STACK_BYTES_CEILING, NATIVE_BYTES_PER_BUDGET,
    SERVICE_NATIVE_STACK_BYTES, STACK_USAGE_FOR_CALL, TAIL_CALL_NATIVE_BYTES_PER_BUDGET,
    WASMTIME_REVISION,
};
pub use error::{classify, CallError, HostError, HostMemoryError, TrapKind, STACK_OVERFLOW};
pub use host::{host_imports, Host, HostArg, HostResult, HostRet, Import};
pub use native_stack::{in_wasm_call, run_on_native_stack};
pub use runtime::{
    CompileCancel, CompileError, EntryPoint, Frame, Grows, GuestMemory, HostContext, Instance,
    InstanceLimits, Interrupter, Module, Ptr, Runtime, Span, StoreData, Value,
};

pub use crate::admission::{admits_tail_calls, FloatProfile, Scope, VmOptions};
