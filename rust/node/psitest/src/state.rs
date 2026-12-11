//! What the store of the test module holds (C++ `state` and `callbacks`),
//! and how a host function fails.

use crate::chain::{HttpSocket, Shared, TestChain};
use crate::wasi::File;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use wasmtime::{Caller, Memory, StoreLimits};

pub struct State {
    /// The module's linear memory, once it is instantiated.
    pub memory: Option<Memory>,
    pub limits: StoreLimits,
    /// Raised by `--timeout` before the engine's epoch is moved on.
    pub interrupt: Arc<AtomicBool>,
    pub args: Vec<String>,
    /// `--timing`
    pub timing: bool,
    pub files: Vec<File>,
    pub sockets: Vec<Option<Rc<HttpSocket>>>,
    pub chains: Vec<Option<Box<TestChain>>>,
    /// `removeOnFailure`: the paths asked for, each with the names that
    /// were in it then (None: there was nothing at the path).
    pub remove_on_failure: Vec<(std::path::PathBuf, Option<Vec<std::ffi::OsString>>)>,
    pub shared: Rc<Shared>,
    pub result_key: Vec<u8>,
    pub result_value: Vec<u8>,
}

/// What a host function fails with: the C++ exception types `main` tells
/// apart.
#[derive(Debug)]
pub enum Fail {
    /// `exit_exception`: `proc_exit`.
    Exit(i32),
    /// `assert_exception`: the test module called `abortMessage`.
    Assert(Vec<u8>),
    /// `wt::host_memory_error`: a pointer or span outside linear memory.
    Memory(&'static str),
    /// Any other `std::exception`.
    Std(String),
}

impl std::fmt::Display for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fail::Exit(_) => f.write_str("exit"),
            Fail::Assert(m) => f.write_str(&String::from_utf8_lossy(m)),
            Fail::Memory(m) => f.write_str(m),
            Fail::Std(m) => f.write_str(m),
        }
    }
}
impl std::error::Error for Fail {}

pub type HostResult<T> = Result<T, wasmtime::Error>;

pub fn fail<T>(fail: Fail) -> HostResult<T> {
    Err(wasmtime::Error::new(fail))
}

/// `throw std::runtime_error(text)`, `psibase::check`, `abortMessage` of
/// the native side: all arrive in `main` as a `std::exception`.
pub fn std_fail<T>(text: impl Into<String>) -> HostResult<T> {
    fail(Fail::Std(text.into()))
}

pub fn native<T, E: std::fmt::Display>(result: Result<T, E>) -> HostResult<T> {
    result.map_err(|e| wasmtime::Error::new(Fail::Std(e.to_string())))
}

const SPAN: &str = "host span is outside linear memory";
const POINTER: &str = "host pointer is outside linear memory";

/// A span argument, checked as the C++ wrapper checks one before the
/// function runs (`value_traits<std::span<T>>::load`): an empty span is
/// accepted wherever it points.
#[derive(Clone, Copy)]
pub struct Span {
    pub ptr: u32,
    pub len: u32,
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
    if len != 0 && (ptr as usize > size || len as usize > size - ptr as usize) {
        return fail(Fail::Memory(SPAN));
    }
    Ok(Span { ptr, len })
}

/// Checks a pointer to `bytes` bytes (`argument_proxy<T*>`).
pub fn check_pointer(size: usize, ptr: u32, bytes: usize) -> HostResult<u32> {
    if ptr as usize > size || bytes > size - ptr as usize {
        return fail(Fail::Memory(POINTER));
    }
    Ok(ptr)
}

pub fn slice(memory: &[u8], span: Span) -> &[u8] {
    if span.len == 0 {
        &[]
    } else {
        &memory[span.ptr as usize..span.ptr as usize + span.len as usize]
    }
}

pub fn slice_mut(memory: &mut [u8], span: Span) -> &mut [u8] {
    if span.len == 0 {
        &mut []
    } else {
        &mut memory[span.ptr as usize..span.ptr as usize + span.len as usize]
    }
}

pub fn put_u32(memory: &mut [u8], at: u32, value: u32) {
    memory[at as usize..at as usize + 4].copy_from_slice(&value.to_le_bytes());
}

pub fn put_u64(memory: &mut [u8], at: u32, value: u64) {
    memory[at as usize..at as usize + 8].copy_from_slice(&value.to_le_bytes());
}

/// `callbacks::memoryAt`: `size` bytes at `ptr`, for what a function reads
/// out of memory itself (the iovec array and what it points to).
pub fn memory_at(memory_len: usize, ptr: u32, size: u64) -> HostResult<usize> {
    if ptr as usize > memory_len || size > (memory_len - ptr as usize) as u64 {
        return fail(Fail::Memory(POINTER));
    }
    Ok(ptr as usize)
}

/// The names in a directory (none when it cannot be read).
pub fn entries_of(directory: &std::path::Path) -> Vec<std::ffi::OsString> {
    std::fs::read_dir(directory)
        .map(|entries| entries.flatten().map(|entry| entry.file_name()).collect())
        .unwrap_or_default()
}

/// What `removeOnFailure` promises, for a program that did not end with
/// success; the chains are closed. A path that was not there is removed
/// with all in it; from one that was, every entry that was not in it.
pub fn remove_what_was_made(asked: &[(std::path::PathBuf, Option<Vec<std::ffi::OsString>>)]) {
    let remove = |path: &std::path::Path| {
        let _ = match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(path),
            Ok(_) => std::fs::remove_file(path),
            Err(_) => Ok(()),
        };
    };
    for (path, found) in asked {
        match found {
            None => remove(path),
            Some(found) => {
                for name in entries_of(path) {
                    if !found.contains(&name) {
                        remove(&path.join(&name));
                    }
                }
            }
        }
    }
}
