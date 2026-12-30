//! The WASI preview 1 subset the C++ `psitestc` gives a test module
//! (`programs/psitest/main.cpp:994-1473`), over the same C library calls:
//! `fopen` / `fread` / `fwrite` / `fseek` on a table of `FILE*`, `stat`,
//! `clock_gettime`, `system`.
//!
//! File descriptors 0, 1 and 2 are the process's C streams; 3 is the one
//! preopened directory, `/`, which is the host's root; a file the module
//! opens gets the next index of the table. Nothing is sandboxed: a test
//! module is the developer's own program.
//!
//! Each function returns a WASI errno. A pointer or span outside the
//! module's memory is not an errno: it ends the run ("test module passed a
//! host function memory it does not have"), as in the C++.

use crate::state::{
    check_pointer, check_span, fail, memory_and_state, memory_at, memory_size, put_u32, put_u64,
    slice, slice_mut, Fail, HostResult, State,
};
use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use wasmtime::{Caller, Linker};

const ERRNO_SUCCESS: u32 = 0;
const ERRNO_BADF: u32 = 8;
const ERRNO_FAULT: u32 = 21;
const ERRNO_INVAL: u32 = 28;
const ERRNO_IO: u32 = 29;
const ERRNO_NOENT: u32 = 44;
const ERRNO_NOSYS: u32 = 52;
const ERRNO_OVERFLOW: u32 = 61;

const FILETYPE_UNKNOWN: u8 = 0;
const FILETYPE_BLOCK_DEVICE: u8 = 1;
const FILETYPE_CHARACTER_DEVICE: u8 = 2;
const FILETYPE_DIRECTORY: u8 = 3;
const FILETYPE_REGULAR_FILE: u8 = 4;
const FILETYPE_SYMBOLIC_LINK: u8 = 7;

const RIGHTS_FD_READ: u64 = 2;
const RIGHTS_FD_WRITE: u64 = 64;

const OFLAGS_CREAT: u32 = 1;
const OFLAGS_DIRECTORY: u32 = 2;
const OFLAGS_EXCL: u32 = 4;
const OFLAGS_TRUNC: u32 = 8;

const FDFLAGS_APPEND: u32 = 1;
const FDFLAGS_NONBLOCK: u32 = 4;

const LOOKUPFLAGS_SYMLINK_FOLLOW: u32 = 1;

/// `polyfill_root_dir_fd`
const ROOT_DIR_FD: u32 = 3;

extern "C" {
    #[cfg_attr(target_os = "macos", link_name = "__stdinp")]
    static mut stdin: *mut libc::FILE;
    #[cfg_attr(target_os = "macos", link_name = "__stdoutp")]
    static mut stdout: *mut libc::FILE;
    #[cfg_attr(target_os = "macos", link_name = "__stderrp")]
    static mut stderr: *mut libc::FILE;
}

fn c_stdin() -> *mut libc::FILE {
    // SAFETY: the C library's stream pointers are set before `main`.
    unsafe { stdin }
}
fn c_stdout() -> *mut libc::FILE {
    // SAFETY: as above.
    unsafe { stdout }
}
fn c_stderr() -> *mut libc::FILE {
    // SAFETY: as above.
    unsafe { stderr }
}

/// What the tool itself says (`std::cerr <<`): through the C stream, so
/// that it is ordered with what the test module writes to fd 2.
pub fn write_stderr(bytes: &[u8]) {
    // SAFETY: a valid stream and a valid buffer.
    unsafe {
        libc::fwrite(bytes.as_ptr().cast(), 1, bytes.len(), c_stderr());
        libc::fflush(c_stderr());
    }
}

/// `std::cout <<`: buffered with what the test module writes to fd 1.
pub fn write_stdout(bytes: &[u8]) {
    // SAFETY: a valid stream and a valid buffer.
    unsafe {
        libc::fwrite(bytes.as_ptr().cast(), 1, bytes.len(), c_stdout());
    }
}

pub fn flush_all() {
    // SAFETY: flushing every open output stream.
    unsafe {
        libc::fflush(std::ptr::null_mut());
    }
}

/// C++ `file`: a `FILE*` and whether closing the entry closes it.
pub struct File {
    f: *mut libc::FILE,
    owns: bool,
}

impl File {
    fn close(&mut self) {
        if self.owns && !self.f.is_null() {
            // SAFETY: a stream this entry opened and has not closed.
            unsafe { libc::fclose(self.f) };
        }
        self.f = std::ptr::null_mut();
        self.owns = false;
    }
}

impl Drop for File {
    fn drop(&mut self) {
        self.close();
    }
}

/// The table as `run` sets it up: the three C streams, and the slot of the
/// root directory.
pub fn initial_files() -> Vec<File> {
    vec![
        File {
            f: c_stdin(),
            owns: false,
        },
        File {
            f: c_stdout(),
            owns: false,
        },
        File {
            f: c_stderr(),
            owns: false,
        },
        File {
            f: std::ptr::null_mut(),
            owns: false,
        },
    ]
}

/// `get_file`
fn file_of(state: &State, fd: u32) -> Option<*mut libc::FILE> {
    if (fd as i32) < 0 {
        return None;
    }
    state
        .files
        .get(fd as usize)
        .map(|f| f.f)
        .filter(|f| !f.is_null())
}

fn to_nsec(sec: i64, nsec: i64) -> u64 {
    (sec as u64)
        .wrapping_mul(1_000_000_000)
        .wrapping_add(nsec as u64)
}

/// `wasi_filestat_t` (64 bytes), as `from_stat` fills it.
#[derive(Default)]
struct FileStat {
    dev: u64,
    ino: u64,
    filetype: u8,
    nlink: u64,
    size: u64,
    atim: u64,
    mtim: u64,
    ctim: u64,
}

impl FileStat {
    fn from_stat(stat: &libc::stat) -> FileStat {
        let filetype = match stat.st_mode & libc::S_IFMT {
            libc::S_IFREG => FILETYPE_REGULAR_FILE,
            libc::S_IFDIR => FILETYPE_DIRECTORY,
            libc::S_IFCHR => FILETYPE_CHARACTER_DEVICE,
            libc::S_IFBLK => FILETYPE_BLOCK_DEVICE,
            libc::S_IFLNK => FILETYPE_SYMBOLIC_LINK,
            _ => FILETYPE_UNKNOWN,
        };
        FileStat {
            dev: stat.st_dev as u64,
            ino: stat.st_ino,
            filetype,
            nlink: stat.st_nlink as u64,
            size: stat.st_size as u64,
            atim: to_nsec(stat.st_atime, stat.st_atime_nsec),
            mtim: to_nsec(stat.st_mtime, stat.st_mtime_nsec),
            ctim: to_nsec(stat.st_ctime, stat.st_ctime_nsec),
        }
    }

    fn write(&self, memory: &mut [u8], at: u32) {
        let at = at as usize;
        let out = &mut memory[at..at + 64];
        out.fill(0);
        out[0..8].copy_from_slice(&self.dev.to_le_bytes());
        out[8..16].copy_from_slice(&self.ino.to_le_bytes());
        out[16] = self.filetype;
        out[24..32].copy_from_slice(&self.nlink.to_le_bytes());
        out[32..40].copy_from_slice(&self.size.to_le_bytes());
        out[40..48].copy_from_slice(&self.atim.to_le_bytes());
        out[48..56].copy_from_slice(&self.mtim.to_le_bytes());
        out[56..64].copy_from_slice(&self.ctim.to_le_bytes());
    }
}

/// `wasi_fdstat_t` (24 bytes): the members are assigned one by one, so the
/// padding keeps what the module had there.
fn write_fdstat(memory: &mut [u8], at: u32, filetype: u8, flags: u16, base: u64, inheriting: u64) {
    let at = at as usize;
    memory[at] = filetype;
    memory[at + 2..at + 4].copy_from_slice(&flags.to_le_bytes());
    memory[at + 8..at + 16].copy_from_slice(&base.to_le_bytes());
    memory[at + 16..at + 24].copy_from_slice(&inheriting.to_le_bytes());
}

/// The path of the host for a path under the preopened root.
fn host_path(path: &[u8]) -> Option<CString> {
    let mut full = Vec::with_capacity(path.len() + 1);
    full.push(b'/');
    full.extend_from_slice(path);
    // (A C++ std::string with a NUL in it ends there for fopen and stat.)
    if let Some(end) = full.iter().position(|b| *b == 0) {
        full.truncate(end);
    }
    CString::new(full).ok()
}

/// The host environment as `NAME=value` strings, in the order of `environ`.
fn environment() -> Vec<Vec<u8>> {
    std::env::vars_os()
        .map(|(name, value)| {
            let mut entry = name.as_bytes().to_vec();
            entry.push(b'=');
            entry.extend_from_slice(value.as_bytes());
            entry
        })
        .collect()
}

/// `wasi_args_get` and `wasi_environ_get`: a table of pointers at `table`
/// and the NUL-terminated strings at `buf`.
fn put_strings(memory: &mut [u8], mut table: u32, mut buf: u32, strings: &[Vec<u8>]) -> u32 {
    let end = memory.len();
    if table as usize > end || buf as usize > end {
        return ERRNO_FAULT;
    }
    for s in strings {
        let size = s.len() + 1;
        if end - (buf as usize) < size || end - (table as usize) < 4 {
            return ERRNO_FAULT;
        }
        put_u32(memory, table, buf);
        let at = buf as usize;
        memory[at..at + s.len()].copy_from_slice(s);
        memory[at + s.len()] = 0;
        table = table.wrapping_add(4);
        buf = buf.wrapping_add(size as u32);
    }
    ERRNO_SUCCESS
}

fn clock(id: libc::clockid_t) -> Option<libc::timespec> {
    let mut stamp = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: a valid out pointer.
    if unsafe { libc::clock_gettime(id, &mut stamp) } != 0 {
        return None;
    }
    Some(stamp)
}

/// `"wasi_snapshot_preview1"` and `env.testerExecute`.
pub fn link(linker: &mut Linker<State>) -> Result<(), wasmtime::Error> {
    const WASI: &str = "wasi_snapshot_preview1";

    linker.func_wrap(WASI, "proc_exit", |code: i32| -> HostResult<()> {
        fail(Fail::Exit(code))
    })?;

    linker.func_wrap(WASI, "sched_yield", || -> HostResult<i32> { Ok(0) })?;

    linker.func_wrap(
        WASI,
        "random_get",
        |mut caller: Caller<'_, State>, ptr: u32, len: u32| -> HostResult<u32> {
            let span = check_span(memory_size(&mut caller), ptr, len)?;
            let (memory, _) = memory_and_state(&mut caller);
            let buf = slice_mut(memory, span);
            // (std::random_device: the system's generator.)
            for chunk in buf.chunks_mut(256) {
                // SAFETY: a valid buffer of at most 256 bytes.
                unsafe { libc::getentropy(chunk.as_mut_ptr().cast(), chunk.len()) };
            }
            Ok(0)
        },
    )?;

    linker.func_wrap(
        WASI,
        "args_sizes_get",
        |mut caller: Caller<'_, State>, argc: u32, argv_buf_size: u32| -> HostResult<i32> {
            let size = memory_size(&mut caller);
            check_pointer(size, argc, 4)?;
            check_pointer(size, argv_buf_size, 4)?;
            let (memory, state) = memory_and_state(&mut caller);
            let mut total = 0u32;
            for a in &state.args {
                total = total.wrapping_add(a.len() as u32 + 1);
            }
            put_u32(memory, argc, state.args.len() as u32);
            put_u32(memory, argv_buf_size, total);
            Ok(0)
        },
    )?;

    linker.func_wrap(
        WASI,
        "args_get",
        |mut caller: Caller<'_, State>, argv: u32, argv_buf: u32| -> HostResult<u32> {
            let (memory, state) = memory_and_state(&mut caller);
            let args: Vec<Vec<u8>> = state.args.iter().map(|a| a.as_bytes().to_vec()).collect();
            Ok(put_strings(memory, argv, argv_buf, &args))
        },
    )?;

    linker.func_wrap(
        WASI,
        "environ_sizes_get",
        |mut caller: Caller<'_, State>, environc: u32, bufsize: u32| -> HostResult<u32> {
            let size = memory_size(&mut caller);
            check_pointer(size, environc, 4)?;
            check_pointer(size, bufsize, 4)?;
            let environment = environment();
            let total: usize = environment.iter().map(|e| e.len() + 1).sum();
            if total > 0xffff_ffff || environment.len() > 0xffff_ffff {
                return Ok(ERRNO_OVERFLOW);
            }
            let (memory, _) = memory_and_state(&mut caller);
            put_u32(memory, environc, environment.len() as u32);
            put_u32(memory, bufsize, total as u32);
            Ok(0)
        },
    )?;

    linker.func_wrap(
        WASI,
        "environ_get",
        |mut caller: Caller<'_, State>, env: u32, buf: u32| -> HostResult<u32> {
            let (memory, _) = memory_and_state(&mut caller);
            Ok(put_strings(memory, env, buf, &environment()))
        },
    )?;

    linker.func_wrap(
        WASI,
        "clock_time_get",
        |mut caller: Caller<'_, State>, id: u32, _precision: u64, time: u32| -> HostResult<u32> {
            check_pointer(memory_size(&mut caller), time, 8)?;
            let result = match id {
                // CLOCK_REALTIME
                0 => std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0),
                // CLOCK_MONOTONIC (std::chrono::steady_clock)
                1 => psinode_native::transaction_context::monotonic_nanos(),
                // Standard WASI PROCESS_CPUTIME_ID and THREAD_CPUTIME_ID.
                // Host clock IDs differ between platforms; the WASI IDs are
                // not passed to clock_gettime.
                2 | 3 => {
                    let clock_id = if id == 2 {
                        libc::CLOCK_PROCESS_CPUTIME_ID
                    } else {
                        libc::CLOCK_THREAD_CPUTIME_ID
                    };
                    let Some(stamp) = clock(clock_id) else {
                        return Ok(ERRNO_INVAL);
                    };
                    const NANOS_PER_SECOND: u64 = 1_000_000_000;
                    if stamp.tv_sec < 0
                        || stamp.tv_nsec < 0
                        || stamp.tv_nsec as u64 >= NANOS_PER_SECOND
                    {
                        return Ok(ERRNO_INVAL);
                    }
                    let seconds = stamp.tv_sec as u64;
                    let nanos = stamp.tv_nsec as u64;
                    if seconds > (u64::MAX - nanos) / NANOS_PER_SECOND {
                        return Ok(ERRNO_OVERFLOW);
                    }
                    seconds * NANOS_PER_SECOND + nanos
                }
                _ => return Ok(ERRNO_INVAL),
            };
            let (memory, _) = memory_and_state(&mut caller);
            put_u64(memory, time, result);
            Ok(0)
        },
    )?;

    linker.func_wrap(
        WASI,
        "fd_fdstat_get",
        |mut caller: Caller<'_, State>, fd: u32, stat: u32| -> HostResult<u32> {
            check_pointer(memory_size(&mut caller), stat, 24)?;
            let (memory, state) = memory_and_state(&mut caller);
            if fd == 0 {
                write_fdstat(
                    memory,
                    stat,
                    FILETYPE_CHARACTER_DEVICE,
                    0,
                    RIGHTS_FD_READ,
                    0,
                );
                return Ok(0);
            }
            if fd == 1 || fd == 2 {
                write_fdstat(
                    memory,
                    stat,
                    FILETYPE_CHARACTER_DEVICE,
                    FDFLAGS_APPEND as u16,
                    RIGHTS_FD_WRITE,
                    0,
                );
                return Ok(0);
            }
            if fd == ROOT_DIR_FD {
                write_fdstat(
                    memory,
                    stat,
                    FILETYPE_DIRECTORY,
                    0,
                    0,
                    RIGHTS_FD_READ | RIGHTS_FD_WRITE,
                );
                return Ok(0);
            }
            if file_of(state, fd).is_some() {
                write_fdstat(
                    memory,
                    stat,
                    FILETYPE_REGULAR_FILE,
                    0,
                    RIGHTS_FD_READ | RIGHTS_FD_WRITE,
                    0,
                );
                return Ok(0);
            }
            Ok(ERRNO_BADF)
        },
    )?;

    // (C++: "TODO: Implement")
    linker.func_wrap(
        WASI,
        "fd_fdstat_set_flags",
        |_fd: u32, _flags: u32| -> HostResult<u32> { Ok(0) },
    )?;

    linker.func_wrap(
        WASI,
        "fd_readdir",
        |mut caller: Caller<'_, State>,
         _fd: u32,
         buf: u32,
         buf_len: u32,
         _cookie: u64,
         retptr0: u32|
         -> HostResult<u32> {
            let size = memory_size(&mut caller);
            check_span(size, buf, buf_len)?;
            check_pointer(size, retptr0, 4)?;
            fail(Fail::Std("WASI fd_readdir not implemented".into()))
        },
    )?;

    linker.func_wrap(
        WASI,
        "fd_seek",
        |mut caller: Caller<'_, State>,
         fd: u32,
         offset: i64,
         whence: u32,
         newoffset: u32|
         -> HostResult<u32> {
            check_pointer(memory_size(&mut caller), newoffset, 8)?;
            let (memory, state) = memory_and_state(&mut caller);
            let Some(file) = file_of(state, fd) else {
                return Ok(ERRNO_BADF);
            };
            let posix_whence = match whence {
                0 => libc::SEEK_SET,
                1 => libc::SEEK_CUR,
                2 => libc::SEEK_END,
                _ => return Ok(ERRNO_INVAL),
            };
            // SAFETY: an open stream of the table.
            let position = unsafe {
                if libc::fseek(file, offset as libc::c_long, posix_whence) != 0 {
                    return Ok(ERRNO_IO);
                }
                libc::ftell(file)
            };
            if position < 0 {
                return Ok(ERRNO_IO);
            }
            put_u64(memory, newoffset, position as u64);
            Ok(0)
        },
    )?;

    linker.func_wrap(
        WASI,
        "fd_tell",
        |mut caller: Caller<'_, State>, fd: u32, newoffset: u32| -> HostResult<u32> {
            check_pointer(memory_size(&mut caller), newoffset, 8)?;
            let (memory, state) = memory_and_state(&mut caller);
            let Some(file) = file_of(state, fd) else {
                return Ok(ERRNO_BADF);
            };
            // SAFETY: an open stream of the table.
            let position = unsafe { libc::ftell(file) };
            if position < 0 {
                return Ok(ERRNO_IO);
            }
            put_u64(memory, newoffset, position as u64);
            Ok(ERRNO_SUCCESS)
        },
    )?;

    linker.func_wrap(
        WASI,
        "fd_filestat_get",
        |mut caller: Caller<'_, State>, fd: u32, stat_ptr: u32| -> HostResult<u32> {
            check_pointer(memory_size(&mut caller), stat_ptr, 64)?;
            let (memory, state) = memory_and_state(&mut caller);
            let mut result = FileStat::default();
            if fd <= 2 {
                result.filetype = FILETYPE_CHARACTER_DEVICE;
            } else if fd == ROOT_DIR_FD {
                result.filetype = FILETYPE_DIRECTORY;
            } else if let Some(file) = file_of(state, fd) {
                // SAFETY: an open stream of the table; `stat` is written by
                // fstat before it is read.
                let stat = unsafe {
                    let mut stat: libc::stat = std::mem::zeroed();
                    if libc::fstat(libc::fileno(file), &mut stat) < 0 {
                        return Ok(ERRNO_BADF);
                    }
                    stat
                };
                result = FileStat::from_stat(&stat);
            } else {
                return Ok(ERRNO_BADF);
            }
            result.write(memory, stat_ptr);
            Ok(0)
        },
    )?;

    linker.func_wrap(
        WASI,
        "fd_prestat_dir_name",
        |mut caller: Caller<'_, State>, fd: u32, path: u32, path_len: u32| -> HostResult<u32> {
            let span = check_span(memory_size(&mut caller), path, path_len)?;
            if fd != ROOT_DIR_FD {
                return Ok(ERRNO_BADF);
            }
            let (memory, _) = memory_and_state(&mut caller);
            if let Some(first) = slice_mut(memory, span).first_mut() {
                *first = b'/';
            }
            Ok(0)
        },
    )?;

    linker.func_wrap(
        WASI,
        "fd_prestat_get",
        |mut caller: Caller<'_, State>, fd: u32, buf: u32| -> HostResult<u32> {
            check_pointer(memory_size(&mut caller), buf, 8)?;
            if fd != ROOT_DIR_FD {
                return Ok(ERRNO_BADF);
            }
            let (memory, _) = memory_and_state(&mut caller);
            // tag = wasi_preopentype_dir, u.dir.pr_name_len = strlen("/")
            memory[buf as usize] = 0;
            put_u32(memory, buf + 4, 1);
            Ok(0)
        },
    )?;

    linker.func_wrap(
        WASI,
        "path_filestat_get",
        |mut caller: Caller<'_, State>,
         fd: u32,
         flags: u32,
         path: u32,
         path_len: u32,
         stat_ptr: u32|
         -> HostResult<u32> {
            let size = memory_size(&mut caller);
            let path = check_span(size, path, path_len)?;
            check_pointer(size, stat_ptr, 64)?;
            if fd != ROOT_DIR_FD {
                return Ok(ERRNO_BADF);
            }
            let (memory, _) = memory_and_state(&mut caller);
            let Some(c_path) = host_path(slice(memory, path)) else {
                return Ok(ERRNO_NOENT);
            };
            // SAFETY: a NUL-terminated path; `stat` is written before read.
            let stat = unsafe {
                let mut stat: libc::stat = std::mem::zeroed();
                let result = if flags & LOOKUPFLAGS_SYMLINK_FOLLOW != 0 {
                    libc::stat(c_path.as_ptr(), &mut stat)
                } else {
                    libc::lstat(c_path.as_ptr(), &mut stat)
                };
                if result < 0 {
                    return Ok(ERRNO_NOENT);
                }
                stat
            };
            FileStat::from_stat(&stat).write(memory, stat_ptr);
            Ok(0)
        },
    )?;

    // Removing a file or a directory is NOT SUPPORTED: both refuse and touch
    // nothing. They are here only so that a test module loads: Catch2 links
    // std::remove into every test module since v3.11.0 (its session's exit
    // guard file, which no test of ours asks for), and wasi's remove()
    // imports these two.
    for name in ["path_unlink_file", "path_remove_directory"] {
        linker.func_wrap(
            WASI,
            name,
            |mut caller: Caller<'_, State>,
             _fd: u32,
             path: u32,
             path_len: u32|
             -> HostResult<u32> {
                let size = memory_size(&mut caller);
                check_span(size, path, path_len)?;
                Ok(ERRNO_NOSYS)
            },
        )?;
    }

    linker.func_wrap(
        WASI,
        "path_open",
        |mut caller: Caller<'_, State>,
         fd: u32,
         _dirflags: u32,
         path: u32,
         path_len: u32,
         oflags: u32,
         fs_rights_base: u64,
         _fs_rights_inheriting: u64,
         fdflags: u32,
         opened_fd: u32|
         -> HostResult<u32> {
            let size = memory_size(&mut caller);
            let path = check_span(size, path, path_len)?;
            check_pointer(size, opened_fd, 4)?;
            if fd != ROOT_DIR_FD {
                return Ok(ERRNO_BADF);
            }
            if oflags & OFLAGS_DIRECTORY != 0 {
                return Ok(ERRNO_INVAL);
            }
            if fdflags & FDFLAGS_NONBLOCK != 0 {
                return Ok(ERRNO_INVAL);
            }
            let read = fs_rights_base & RIGHTS_FD_READ != 0;
            let write = fs_rights_base & RIGHTS_FD_WRITE != 0;
            let create = oflags & OFLAGS_CREAT != 0;
            let excl = oflags & OFLAGS_EXCL != 0;
            let trunc = oflags & OFLAGS_TRUNC != 0;
            let append = fdflags & FDFLAGS_APPEND != 0;

            // (C++: "TODO: move away from fopen to allow more flexible
            // options")
            let mode: Option<&'static [u8]> = if read && !create && !excl && !trunc && !append {
                Some(if write { b"r+\0" } else { b"r\0" })
            } else if write && create && trunc {
                Some(match (read, excl) {
                    (true, true) => b"w+x\0",
                    (true, false) => b"w+\0",
                    (false, true) => b"wx\0",
                    (false, false) => b"w\0",
                })
            } else if write && create && append {
                Some(match (read, excl) {
                    (true, true) => b"a+x\0",
                    (true, false) => b"a+\0",
                    (false, true) => b"ax\0",
                    (false, false) => b"a\0",
                })
            } else {
                None
            };
            let Some(mode) = mode else {
                return Ok(ERRNO_INVAL);
            };
            let (memory, state) = memory_and_state(&mut caller);
            let Some(c_path) = host_path(slice(memory, path)) else {
                return Ok(ERRNO_NOENT);
            };
            // SAFETY: NUL-terminated path and mode.
            let f = unsafe { libc::fopen(c_path.as_ptr(), mode.as_ptr().cast()) };
            if f.is_null() {
                return Ok(ERRNO_NOENT);
            }
            state.files.push(File { f, owns: true });
            put_u32(memory, opened_fd, (state.files.len() - 1) as u32);
            Ok(0)
        },
    )?;

    linker.func_wrap(
        WASI,
        "fd_close",
        |mut caller: Caller<'_, State>, fd: u32| -> HostResult<u32> {
            let state = caller.data_mut();
            if file_of(state, fd).is_none() {
                return Ok(ERRNO_BADF);
            }
            state.files[fd as usize].close();
            Ok(0)
        },
    )?;

    linker.func_wrap(
        WASI,
        "fd_write",
        |mut caller: Caller<'_, State>,
         fd: u32,
         iovs: u32,
         iovs_len: u32,
         nwritten: u32|
         -> HostResult<u32> {
            check_pointer(memory_size(&mut caller), nwritten, 4)?;
            let (memory, state) = memory_and_state(&mut caller);
            let Some(file) = file_of(state, fd) else {
                return Ok(ERRNO_BADF);
            };
            let mut written = 0u32;
            put_u32(memory, nwritten, written);
            for i in 0..iovs_len {
                let (buf, buf_len) = iovec(memory, iovs, i)?;
                let at = memory_at(memory.len(), buf, u64::from(buf_len))?;
                // SAFETY: `at..at+buf_len` is inside the memory; an open
                // stream of the table.
                if buf_len != 0
                    && unsafe {
                        libc::fwrite(memory[at..].as_ptr().cast(), buf_len as usize, 1, file)
                    } != 1
                {
                    return Ok(ERRNO_IO);
                }
                written = written.wrapping_add(buf_len);
                put_u32(memory, nwritten, written);
            }
            // SAFETY: an open stream.
            if (fd == 1 || fd == 2) && unsafe { libc::fflush(file) } != 0 {
                return Ok(ERRNO_IO);
            }
            Ok(0)
        },
    )?;

    linker.func_wrap(
        WASI,
        "fd_read",
        |mut caller: Caller<'_, State>,
         fd: u32,
         iovs: u32,
         iovs_len: u32,
         nread: u32|
         -> HostResult<u32> {
            check_pointer(memory_size(&mut caller), nread, 4)?;
            let (memory, state) = memory_and_state(&mut caller);
            let Some(file) = file_of(state, fd) else {
                return Ok(ERRNO_BADF);
            };
            let mut total = 0u32;
            put_u32(memory, nread, total);
            for i in 0..iovs_len {
                let (buf, buf_len) = iovec(memory, iovs, i)?;
                let at = memory_at(memory.len(), buf, u64::from(buf_len))?;
                // SAFETY: `at..at+buf_len` is inside the memory; an open
                // stream of the table.
                let (bytes_read, error) = unsafe {
                    let n =
                        libc::fread(memory[at..].as_mut_ptr().cast(), 1, buf_len as usize, file);
                    (n, libc::ferror(file) != 0)
                };
                total = total.wrapping_add(bytes_read as u32);
                put_u32(memory, nread, total);
                if bytes_read < buf_len as usize && error {
                    return Ok(ERRNO_IO);
                }
                if bytes_read < buf_len as usize {
                    return Ok(0);
                }
            }
            Ok(0)
        },
    )?;

    linker.func_wrap(
        "env",
        "testerExecute",
        |mut caller: Caller<'_, State>, command: u32, command_len: u32| -> HostResult<i32> {
            let span = check_span(memory_size(&mut caller), command, command_len)?;
            let (memory, _) = memory_and_state(&mut caller);
            let mut text = slice(memory, span).to_vec();
            if let Some(end) = text.iter().position(|b| *b == 0) {
                text.truncate(end);
            }
            let command = CString::new(text).expect("no NUL left");
            // SAFETY: a NUL-terminated command.
            Ok(unsafe { libc::system(command.as_ptr()) })
        },
    )?;

    Ok(())
}

/// `callbacks::iovec`: entry `index` of an array of (pointer, length), read
/// without assuming the guest aligned it.
fn iovec(memory: &[u8], iovs: u32, index: u32) -> HostResult<(u32, u32)> {
    let at = u64::from(iovs) + u64::from(index) * 8;
    if at > 0xffff_ffff {
        return fail(Fail::Memory("host pointer is outside linear memory"));
    }
    let at = memory_at(memory.len(), at as u32, 8)?;
    let word = |o: usize| u32::from_le_bytes(memory[at + o..at + o + 4].try_into().expect("4"));
    Ok((word(0), word(4)))
}
