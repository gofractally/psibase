//! What the tester's host functions keep between calls (C++ `state`), how
//! one fails, and the test module's memory as one reads and writes it.

use crate::chain::{HttpSocket, Shared, TestChain};
use std::borrow::Cow;
use std::rc::Rc;

pub struct TesterState {
    pub(crate) timing: bool,
    pub(crate) sockets: Vec<Option<Rc<HttpSocket>>>,
    pub(crate) chains: Vec<Option<Box<TestChain>>>,
    /// `removeOnFailure`: the paths asked for, each with the names that
    /// were in it then (None: there was nothing at the path).
    pub(crate) remove_on_failure: Vec<(std::path::PathBuf, Option<Vec<std::ffi::OsString>>)>,
    pub(crate) shared: Rc<Shared>,
    pub(crate) result_key: Vec<u8>,
    pub(crate) result_value: Vec<u8>,
    pub(crate) write_stdout: fn(&[u8]),
    pub(crate) write_stderr: fn(&[u8]),
}

impl TesterState {
    /// No chain yet. `timing` is `--timing`; `write_stdout` and
    /// `write_stderr` are given what the C++ writes with `std::cout <<` and
    /// `std::cerr <<`.
    pub fn new(
        shared: Rc<Shared>,
        timing: bool,
        write_stdout: fn(&[u8]),
        write_stderr: fn(&[u8]),
    ) -> Self {
        TesterState {
            timing,
            sockets: Vec::new(),
            chains: Vec::new(),
            remove_on_failure: Vec::new(),
            shared,
            result_key: Vec::new(),
            result_value: Vec::new(),
            write_stdout,
            write_stderr,
        }
    }

    /// Closes the sockets, then the chains.
    pub fn close(&mut self) {
        self.sockets.clear();
        self.chains.clear();
    }

    /// What `removeOnFailure` promises, for a program that did not end
    /// with success, once the chains are closed. A path that was not there
    /// is removed with all in it; from one that was, every entry that was
    /// not in it.
    pub fn remove_what_was_made(&self) {
        remove_what_was_made(&self.remove_on_failure)
    }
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

pub type HostResult<T> = Result<T, Fail>;

/// `throw std::runtime_error(text)`, `psibase::check`, `abortMessage` of
/// the native side: all arrive in `main` as a `std::exception`.
pub(crate) fn std_fail<T>(text: impl Into<String>) -> HostResult<T> {
    Err(Fail::Std(text.into()))
}

pub(crate) fn native<T, E: std::fmt::Display>(result: Result<T, E>) -> HostResult<T> {
    result.map_err(|e| Fail::Std(e.to_string()))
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

/// Checks a span against a memory of `size` bytes.
pub fn check_span(size: usize, ptr: u32, len: u32) -> HostResult<Span> {
    if len != 0 && (ptr as usize > size || len as usize > size - ptr as usize) {
        return Err(Fail::Memory(SPAN));
    }
    Ok(Span { ptr, len })
}

/// Checks a pointer to `bytes` bytes (`argument_proxy<T*>`).
pub fn check_pointer(size: usize, ptr: u32, bytes: usize) -> HostResult<u32> {
    if ptr as usize > size || bytes > size - ptr as usize {
        return Err(Fail::Memory(POINTER));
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
        return Err(Fail::Memory(POINTER));
    }
    Ok(ptr as usize)
}

/// The test module's linear memory, as a host function of the chains
/// reads and writes it.
///
/// SAFETY OF AN IMPLEMENTATION: `read` and `write` are asked only for at
/// least one byte, in a range that was checked against `size`. An empty
/// span is accepted wherever it points, so it never reaches them.
pub trait Memory {
    fn size(&self) -> usize;
    fn read(&self, span: Span) -> Cow<'_, [u8]>;
    fn write(&mut self, at: u32, bytes: &[u8]);

    fn bytes(&self, span: Span) -> Cow<'_, [u8]> {
        if span.len == 0 {
            Cow::Borrowed(&[])
        } else {
            self.read(span)
        }
    }
    fn put(&mut self, at: u32, bytes: &[u8]) {
        if !bytes.is_empty() {
            self.write(at, bytes)
        }
    }
}

impl Memory for [u8] {
    fn size(&self) -> usize {
        self.len()
    }
    fn read(&self, span: Span) -> Cow<'_, [u8]> {
        Cow::Borrowed(&self[span.ptr as usize..span.ptr as usize + span.len as usize])
    }
    fn write(&mut self, at: u32, bytes: &[u8]) {
        self[at as usize..at as usize + bytes.len()].copy_from_slice(bytes);
    }
}

/// The names in a directory (none when it cannot be read).
pub(crate) fn entries_of(directory: &std::path::Path) -> Vec<std::ffi::OsString> {
    std::fs::read_dir(directory)
        .map(|entries| entries.flatten().map(|entry| entry.file_name()).collect())
        .unwrap_or_default()
}

fn remove_what_was_made(asked: &[(std::path::PathBuf, Option<Vec<std::ffi::OsString>>)]) {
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
