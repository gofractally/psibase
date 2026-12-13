use std::ptr::{null, null_mut};
use wasi::{
    Ciovec, Exitcode, Fd, Fdflags, Fdstat, Filedelta, Filesize, Lookupflags, Oflags, Prestat,
    Rights, Size, ERRNO_BADF, ERRNO_INVAL, FDFLAGS_APPEND, FILETYPE_CHARACTER_DEVICE,
    PREOPENTYPE_DIR, RIGHTS_FD_READ, RIGHTS_FD_WRITE,
};

type Errno = u16;

const POLYFILL_ROOT_DIR_FD: u32 = 3;

#[link(wasm_import_module = "env")]
extern "C" {
    pub fn abortMessage(message: *const u8, len: usize) -> !;
    pub fn clockTimeGet(id: u32, time: *mut u64) -> i32;
}

#[no_mangle]
pub unsafe extern "C" fn proc_exit(_rval: Exitcode) -> ! {
    abortMessage(null(), 0)
}

#[no_mangle]
pub unsafe extern "C" fn environ_sizes_get(ptr0: *mut Size, ptr1: *mut Size) -> Errno {
    *ptr0 = 0;
    *ptr1 = 0;
    0
}

#[no_mangle]
pub unsafe extern "C" fn environ_get(_environ: *mut *mut u8, _environ_buf: *mut u8) -> Errno {
    0
}

#[no_mangle]
pub unsafe extern "C" fn clock_time_get(id: u32, _precision: u64, time: *mut u64) -> Errno {
    clockTimeGet(id, time) as Errno
}

// Unfortunately it looks like we have to lie instead of returning an error
// to not break some Rust libraries
#[no_mangle]
pub unsafe extern "C" fn random_get(mut buf: *mut u8, mut buf_len: Size) -> Errno {
    while buf_len > 0 {
        *buf = 0;
        buf = buf.offset(1);
        buf_len -= 1;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn fd_prestat_get(fd: Fd, buf: *mut Prestat) -> Errno {
    if fd == POLYFILL_ROOT_DIR_FD {
        (*buf).tag = PREOPENTYPE_DIR.raw();
        (*buf).u.dir.pr_name_len = 1; // strlen("/")
        return 0;
    }
    ERRNO_BADF.raw()
}

#[no_mangle]
pub unsafe extern "C" fn fd_prestat_dir_name(fd: Fd, path: *mut u8, path_len: Size) -> Errno {
    if fd == POLYFILL_ROOT_DIR_FD {
        if path_len > 0 {
            *path = b'/';
        }
        return 0;
    }
    ERRNO_BADF.raw()
}

#[no_mangle]
pub unsafe extern "C" fn fd_fdstat_get(_fd: Fd, stat: *mut Fdstat) -> Errno {
    *stat = Fdstat {
        fs_filetype: FILETYPE_CHARACTER_DEVICE,
        fs_flags: FDFLAGS_APPEND,
        fs_rights_base: RIGHTS_FD_READ | RIGHTS_FD_WRITE,
        fs_rights_inheriting: 0,
    };
    0
}

#[no_mangle]
pub unsafe extern "C" fn path_unlink_file(_arg0: i32, _arg1: i32, _arg2: i32) -> Errno {
    ERRNO_INVAL.raw()
}

#[no_mangle]
pub unsafe extern "C" fn path_open(
    _fd: Fd,
    _dirflags: Lookupflags,
    _path: *const u8,
    _path_len: Size,
    _oflags: Oflags,
    _fs_rights_base: Rights,
    _fs_rights_inherting: Rights,
    _fdflags: Fdflags,
    _opened_fd: *mut Fd,
) -> Errno {
    ERRNO_INVAL.raw()
}

#[no_mangle]
pub unsafe extern "C" fn fd_seek(
    _fd: Fd,
    _offset: Filedelta,
    _whence: u8,
    _newoffset: *mut Filesize,
) -> Errno {
    ERRNO_INVAL.raw()
}

// What a service writes to stdout or stderr is discarded: a service does
// not import `writeConsole` because some library it links can print (a
// production chain refuses a module with that import; host-api.md,
// section 6). A service that wants console output on a debug chain calls
// `psibase::write_console`, with the SDK's `debug-console` feature.
#[no_mangle]
pub unsafe extern "C" fn fd_write(
    fd: Fd,
    mut iovs: *const Ciovec,
    mut iovs_len: Size,
    nwritten: *mut Size,
) -> Errno {
    if nwritten != null_mut() {
        *nwritten = 0;
    }
    if fd != 0 && fd != 1 {
        return ERRNO_BADF.raw();
    }
    while iovs_len > 0 {
        if nwritten != null_mut() {
            *nwritten += (*iovs).buf_len;
        }
        iovs = iovs.offset(1);
        iovs_len -= 1;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn fd_close(_fd: Fd) -> Errno {
    ERRNO_BADF.raw()
}

#[link(wasm_import_module = "polyfill")]
extern "C" {
    pub fn psibase_proxy_kv_open_impl(db: u32, prefix: *const u8, prefix_len: u32, mode: u8)
        -> u32;
}

#[no_mangle]
pub unsafe extern "C" fn psibase_proxy_kv_open(
    db: u32,
    prefix: *const u8,
    prefix_len: u32,
    mode: u8,
) -> u32 {
    psibase_proxy_kv_open_impl(db, prefix, prefix_len, mode)
}
