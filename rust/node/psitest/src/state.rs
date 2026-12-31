//! What the store of the test module holds (C++ `state` and `callbacks`),
//! and how a host function fails.

use crate::wasi::File;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use wasmtime::{Caller, Memory, StoreLimits};

pub use psitest_chain::state::{
    put_u32, put_u64, remove_what_was_made, slice, slice_mut, Fail, Span, TesterState,
};

pub struct State {
    /// The module's linear memory, once it is instantiated.
    pub memory: Option<Memory>,
    pub limits: StoreLimits,
    /// Raised by `--timeout` before the engine's epoch is moved on.
    pub interrupt: Arc<AtomicBool>,
    pub args: Vec<String>,
    pub files: Vec<File>,
    /// What the host functions of the chains keep (`psitest-chain`).
    pub tester: TesterState,
}

pub type HostResult<T> = Result<T, wasmtime::Error>;

pub fn fail<T>(fail: Fail) -> HostResult<T> {
    Err(wasmtime::Error::new(fail))
}

/// What a host function of the chains failed with, as this engine is told.
pub fn raise<T>(result: Result<T, Fail>) -> HostResult<T> {
    result.map_err(wasmtime::Error::new)
}

/// The test module's linear memory and the state, at once.
pub fn memory_and_state<'a>(caller: &'a mut Caller<'_, State>) -> (&'a mut [u8], &'a mut State) {
    let memory = match caller.data().memory {
        Some(memory) => Some(memory),
        // During the module's start function the store has none cached yet.
        None => caller.psizam_memory0().map(|(memory, _)| memory),
    };
    match memory {
        Some(memory) => memory.data_and_store_mut(caller),
        None => (&mut [], caller.data_mut()),
    }
}

pub fn memory_size(caller: &mut Caller<'_, State>) -> usize {
    memory_and_state(caller).0.len()
}

/// Checks a span against a memory of `size` bytes.
pub fn check_span(size: usize, ptr: u32, len: u32) -> HostResult<Span> {
    raise(psitest_chain::state::check_span(size, ptr, len))
}

/// Checks a pointer to `bytes` bytes (`argument_proxy<T*>`).
pub fn check_pointer(size: usize, ptr: u32, bytes: usize) -> HostResult<u32> {
    raise(psitest_chain::state::check_pointer(size, ptr, bytes))
}

/// `callbacks::memoryAt`: `size` bytes at `ptr`, for what a function reads
/// out of memory itself (the iovec array and what it points to).
pub fn memory_at(memory_len: usize, ptr: u32, size: u64) -> HostResult<usize> {
    raise(psitest_chain::state::memory_at(memory_len, ptr, size))
}
