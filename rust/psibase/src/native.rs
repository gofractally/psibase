//! Wrapped native functions for services to use
//!
//! Native functions give services the ability to print debugging messages,
//! abort transactions on errors, access databases and event logs, and
//! synchronously call other services. There aren't many native functions
//! since services implement most psibase functionality.
//!
//! These functions wrap the [Raw Native Functions](crate::native_raw).

use crate::{native_raw, DbId, HttpRequest, MicroSeconds, SocketEndpoint, TLSInfo};
use anyhow::anyhow;
use psio::key::KeyPack;
use psio::pssz::{PsszPack, PsszResult, PsszUnpack};
use psio::Pssz;

/// Write message to console
///
/// Message should be UTF8. Console output exists only in a service built
/// with the `debug-console` feature (a debug chain admits such a service,
/// a release chain refuses it); without the feature this does nothing and
/// the service does not import `writeConsole`.
pub fn write_console_bytes(message: &[u8]) {
    #[cfg(any(feature = "debug-console", not(target_family = "wasm")))]
    unsafe {
        if let Some(first) = message.first() {
            native_raw::writeConsole(first, message.len() as u32);
        }
    }
    #[cfg(not(any(feature = "debug-console", not(target_family = "wasm"))))]
    let _ = message;
}

/// Write message to console
pub fn write_console(message: &str) {
    write_console_bytes(message.as_bytes());
}

/// Abort with these bytes: the service's error, as its caller is given it.
pub fn abort_message_bytes(message: &[u8]) -> ! {
    unsafe {
        if let Some(first) = message.first() {
            native_raw::abortMessage(first, message.len() as u32)
        } else {
            native_raw::abortMessage(std::ptr::null(), 0)
        }
    }
}

/// Abort with message
pub fn abort_message(message: &str) -> ! {
    abort_message_bytes(message.as_bytes());
}

/// The export the node calls to have this module make room: once for the
/// arguments of an action before `called`, and once for the answer of a
/// host call made in the alloc form. `size` is exact and never 0. The
/// bytes become a `Vec<u8>` of this module ([take]), which frees them.
#[cfg(target_family = "wasm")]
#[no_mangle]
pub extern "C" fn psibase_alloc(size: u32) -> *mut u8 {
    // A layout of bytes: what `Vec<u8>` frees with
    let layout = std::alloc::Layout::array::<u8>(size as usize).unwrap();
    unsafe { std::alloc::alloc(layout) }
}

/// The bytes the node placed through [psibase_alloc]: `size` in the high
/// half of `answer` and the pointer in the low half.
///
/// # Safety
/// `answer` is what a host call in the alloc form returned, not negative,
/// and has not been taken before.
pub unsafe fn take(answer: i64) -> Vec<u8> {
    let size = (answer >> 32) as usize;
    if size == 0 {
        return Vec::new();
    }
    Vec::from_raw_parts(answer as u32 as usize as *mut u8, size, size)
}

/// What a host call wrote into `dest`: its full size `answer`, of which
/// at most `dest.len()` bytes were written.
fn written(answer: i64, dest: &[u8]) -> usize {
    (answer as usize).min(dest.len())
}

/// A destination of the caller's own: `dest`, which must not be empty
/// (a size of 0 asks for the alloc form).
fn own(dest: &mut [u8]) -> (*mut u8, i32) {
    assert!(!dest.is_empty() && dest.len() <= i32::MAX as usize);
    (dest.as_mut_ptr(), dest.len() as i32)
}

/// What a service does, by default, when a service it called aborts.
/// `false`: it aborts with no bytes of its own, so nothing of what
/// happened below is passed up by a service that did not choose to.
/// `true`: it aborts with the callee's bytes, unchanged.
pub const PASS_ABORT_ON: bool = cfg!(feature = "pass-abort-on");

/// The run mode `verify` (`flags` 3: the node runs the code an id names,
/// doc/consensus/claims-build.md, 3.5) is asked through
/// [crate::checker_accepts] and through nothing else of this library:
/// what such code answered is taken for a yes only where it is exactly
/// the one byte 01, and no reader of a returned value here is held to
/// that. So [call] and [call_into], and with them every typed call of a
/// service's action, abort where they are handed the value.
fn not_run_mode_verify(flags: u64) {
    if flags == crate::verifier::RUN_MODE_VERIFY {
        abort_message("the run mode verify is asked through checker_accepts");
    }
}

/// Calls a service. `Ok` is its return value; `Err` the bytes it aborted
/// with. After an `Err` the transaction cannot succeed: all the caller can
/// still do is say what it tells its own caller (abort with bytes of its
/// own, pass these on, or return).
pub fn call(
    sender: crate::AccountNumber,
    service: crate::AccountNumber,
    method: crate::MethodNumber,
    args: &[u8],
    flags: u64,
) -> Result<Vec<u8>, Vec<u8>> {
    not_run_mode_verify(flags);
    let answer = unsafe {
        native_raw::call(
            sender.value,
            service.value,
            method.value,
            args.as_ptr(),
            args.len() as u32,
            flags,
            std::ptr::null_mut(),
            0,
        )
    };
    // The alloc form: a value's size is in the high half. An abort is
    // negative: `-size - 1` there, the pointer below.
    if answer >= 0 {
        Ok(unsafe { take(answer) })
    } else {
        let size = (-((answer >> 32) + 1)) as u64;
        Err(unsafe { take(((size << 32) | (answer as u32 as u64)) as i64) })
    }
}

/// [call] into the caller's own buffer: `Ok(size)` the return value's full
/// size, `Err(size)` the full size of the bytes the callee aborted with;
/// the first `min(size, dest.len())` bytes are in `dest`. What did not fit
/// is [get_result_into]'s.
pub fn call_into(
    sender: crate::AccountNumber,
    service: crate::AccountNumber,
    method: crate::MethodNumber,
    args: &[u8],
    flags: u64,
    dest: &mut [u8],
) -> Result<usize, usize> {
    not_run_mode_verify(flags);
    let (ptr, size) = own(dest);
    let answer = unsafe {
        native_raw::call(
            sender.value,
            service.value,
            method.value,
            args.as_ptr(),
            args.len() as u32,
            flags,
            ptr,
            size,
        )
    };
    if answer >= 0 {
        Ok(answer as usize)
    } else {
        Err((-(answer + 1)) as usize)
    }
}

// THE RE-ENTRY GUARD of a service's dispatch (the service macro, unless the
// service is declared `recursive`): an action is not entered while another
// action of the same instance runs, "Cannot reenter service", as the C++
// dispatch has it. An action that means to be called back lifts it with
// [recurse].
static mut DISPATCHING: bool = false;

#[doc(hidden)]
pub fn dispatch_enter() {
    unsafe {
        if DISPATCHING {
            abort_message_bytes(b"Cannot reenter service");
        }
        DISPATCHING = true;
    }
}

#[doc(hidden)]
pub fn dispatch_leave() {
    unsafe { DISPATCHING = false }
}

/// While this lives the service may be re-entered: what the running action
/// calls may call an action of this service. The C++ `recurse()`.
pub struct Recurse(());

/// Lets the service be re-entered until the value returned is dropped:
/// `let _reentry = psibase::recurse();`
pub fn recurse() -> Recurse {
    unsafe { DISPATCHING = false }
    Recurse(())
}

impl Drop for Recurse {
    fn drop(&mut self) {
        unsafe { DISPATCHING = true }
    }
}

/// [call], for a caller that goes on only if the callee returned: on an
/// abort this service aborts too, by [PASS_ABORT_ON] with the callee's
/// bytes or with none. Every call the SDK makes for a service goes through
/// here.
pub fn call_or_abort(
    sender: crate::AccountNumber,
    service: crate::AccountNumber,
    method: crate::MethodNumber,
    args: &[u8],
    flags: u64,
) -> Vec<u8> {
    match call(sender, service, method, args, flags) {
        Ok(value) => value,
        Err(error) if PASS_ABORT_ON => abort_message_bytes(&error),
        Err(_) => abort_message_bytes(&[]),
    }
}

/// The remainder of the last answer of this action that did not fit its
/// destination (a return value, handles, a file): from `offset`, into
/// `dest`. Returns the answer's full size. Database reads have none.
pub fn get_result_into(dest: &mut [u8], offset: u32) -> usize {
    let (ptr, size) = own(dest);
    unsafe { native_raw::getResult(ptr, size, offset) as usize }
}

/// The action this instance is running: what the node entered `called`
/// with. Innermost last (a service may be called while it is calling).
struct Running {
    sender: u64,
    service: u64,
    method: u64,
    args: Vec<u8>,
}

thread_local! {
    static RUNNING: std::cell::RefCell<Vec<Running>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Leaves the action [enter_action] entered, when dropped.
pub struct RunningAction(());

impl Drop for RunningAction {
    fn drop(&mut self) {
        RUNNING.with(|running| running.borrow_mut().pop());
    }
}

/// The start of the `called` export: the three words, and the arguments
/// the node placed through [psibase_alloc] (a null pointer when there are
/// none). The action is the current one until the guard is dropped.
///
/// # Safety
/// The arguments are those the node entered `called` with, taken once.
pub unsafe fn enter_action(
    sender: u64,
    service: u64,
    method: u64,
    args: *mut u8,
    args_len: u32,
) -> RunningAction {
    let args = if args_len == 0 {
        Vec::new()
    } else {
        Vec::from_raw_parts(args, args_len as usize, args_len as usize)
    };
    RUNNING.with(|running| {
        running.borrow_mut().push(Running {
            sender,
            service,
            method,
            args,
        })
    });
    RunningAction(())
}

/// Passes the currently-executing action to `f`: sender, service, method
/// and the packed arguments. No copy is made.
///
/// If the service, while handling action A, calls itself with action B,
/// then within B this is B, and after B returns it is A again.
pub fn with_current_action<R>(
    f: impl FnOnce(crate::AccountNumber, crate::AccountNumber, crate::MethodNumber, &[u8]) -> R,
) -> R {
    // The borrow ends before `f` runs: `f` may call this service again
    let (sender, service, method, args) = RUNNING.with(|running| {
        let running = running.borrow();
        let current = running.last().expect("no action is running");
        (
            current.sender,
            current.service,
            current.method,
            current.args.as_ptr_range(),
        )
    });
    // The arguments stay where they are until the action's guard drops,
    // which is after everything the action runs
    let args = unsafe {
        std::slice::from_raw_parts(args.start, args.end.offset_from(args.start) as usize)
    };
    f(
        crate::AccountNumber::new(sender),
        crate::AccountNumber::new(service),
        crate::MethodNumber::new(method),
        args,
    )
}

/// Get the currently-executing action.
///
/// This version copies the arguments; consider [with_current_action].
pub fn get_current_action() -> crate::Action {
    with_current_action(|sender, service, method, args| crate::Action {
        sender,
        service,
        method,
        rawData: args.to_vec().into(),
    })
}

/// Set the currently-executing action's return value
pub fn set_retval<T: PsszPack<Pssz>>(val: &T) {
    let bytes = psio::to_pssz(val);
    unsafe { native_raw::setRetval(bytes.as_ptr(), bytes.len() as u32) };
}

/// Set the return value of the currently-executing action, the method `M`
/// of a service: the result as the method declares it (its
/// `#[psio(returns(...))]` applied). This is the fast write: a value
/// outside that declaration is written as it is, and the caller, which
/// validates what it receives (`Method::result_from_pssz`), refuses it.
/// Only a value the layout cannot hold has no encoding and aborts the
/// action. Used by what `#[psibase::service]` generates.
pub fn set_method_retval<M: psio::interface::Method>(val: &M::Result) {
    let bytes = M::result_to_pssz(val).unwrap_or_else(|e| {
        abort_message(&format!("the result of {} has no encoding: {e}", M::NAME))
    });
    unsafe { native_raw::setRetval(bytes.as_ptr(), bytes.len() as u32) };
}

#[derive(Debug)]
pub struct KvHandle(native_raw::KvHandle);

pub use native_raw::KvMode;

// The tester needs a different implementation from services
#[link(wasm_import_module = "env")]
extern "C" {
    pub fn psibase_proxy_kv_open(
        db: DbId,
        prefix: *const u8,
        prefix_len: u32,
        mode: KvMode,
    ) -> native_raw::KvHandle;
}

impl KvHandle {
    pub fn new(db: DbId, prefix: &[u8], mode: KvMode) -> KvHandle {
        KvHandle(unsafe { psibase_proxy_kv_open(db, prefix.as_ptr(), prefix.len() as u32, mode) })
    }
    /// Open a handle via native `kvOpen`, bypassing `db` / `x-db` service checks.
    pub fn open_direct(db: DbId, prefix: &[u8], mode: KvMode) -> KvHandle {
        unsafe {
            KvHandle::from_raw(native_raw::kvOpen(
                db,
                prefix.as_ptr(),
                prefix.len() as u32,
                mode,
            ))
        }
    }
    pub unsafe fn from_raw(handle: native_raw::KvHandle) -> KvHandle {
        KvHandle(handle)
    }
    pub fn subtree(&self, prefix: &[u8], mode: KvMode) -> KvHandle {
        KvHandle(unsafe {
            native_raw::kvOpenAt(self.0, prefix.as_ptr(), prefix.len() as u32, mode)
        })
    }
    pub unsafe fn import_raw(index: u32) -> native_raw::KvHandle {
        let packed = take(native_raw::importHandles(std::ptr::null_mut(), 0));
        let handles = psio::from_pssz::<Vec<u32>>(&packed).unwrap();
        native_raw::KvHandle(handles[index as usize])
    }
    pub fn import(index: u32) -> KvHandle {
        KvHandle(unsafe { Self::import_raw(index) })
    }
}

impl Drop for KvHandle {
    fn drop(&mut self) {
        unsafe { native_raw::kvClose(self.0) }
    }
}

/// What was there before a [kv_put_bytes]: the old value's size, `None`
/// if there was no row. On a database the service may write but not read
/// the node cannot say, and this is [PutWas::Unknown].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PutWas {
    Row(usize),
    NoRow,
    Unknown,
}

fn put(db: &KvHandle, key: &[u8], value: &[u8], flags: u32) -> PutWas {
    let was = unsafe {
        native_raw::kvPut(
            db.0,
            key.as_ptr(),
            key.len() as u32,
            value.as_ptr(),
            value.len() as u32,
            flags,
        )
    };
    match was {
        -1 => PutWas::NoRow,
        -2 => PutWas::Unknown,
        size => PutWas::Row(size as usize),
    }
}

/// Set a key-value pair
///
/// If key already exists, then replace the existing value. Says what was
/// there, so a caller that needs to know reads nothing first.
pub fn kv_put_bytes(db: &KvHandle, key: &[u8], value: &[u8]) -> PutWas {
    put(db, key, value, 0)
}

/// Set a key-value pair only if the key has no row. Returns whether it
/// was written.
pub fn kv_put_new_bytes(db: &KvHandle, key: &[u8], value: &[u8]) -> bool {
    put(db, key, value, native_raw::PUT_INSERT_ONLY) == PutWas::NoRow
}

/// Replace a key's value only if the key has a row. Returns whether it
/// was written.
pub fn kv_put_existing_bytes(db: &KvHandle, key: &[u8], value: &[u8]) -> bool {
    matches!(
        put(db, key, value, native_raw::PUT_UPDATE_ONLY),
        PutWas::Row(_)
    )
}

/// Set a key-value pair
///
/// If key already exists, then replace the existing value.
pub fn kv_put<K: KeyPack, V: PsszPack<Pssz>>(db: &KvHandle, key: &K, value: &V) -> PutWas {
    kv_put_bytes(db, &psio::to_key(key), &psio::to_pssz(value))
}

/// Remove a key-value pair if it exists
pub fn kv_remove_bytes(db: &KvHandle, key: &[u8]) {
    unsafe { native_raw::kvRemove(db.0, key.as_ptr(), key.len() as u32) }
}

/// Remove a key-value pair if it exists
pub fn kv_remove<K: KeyPack>(db: &KvHandle, key: &K) {
    kv_remove_bytes(db, &psio::to_key(key))
}

/// Remove the rows of `[lower, upper)` (`flags` as [kv_scan]'s), at most
/// `max_rows` of them and at most 1,024 a call. Returns how many were
/// removed and whether the range has more.
pub fn kv_remove_range(
    db: &KvHandle,
    lower: &[u8],
    upper: &[u8],
    flags: u32,
    max_rows: u32,
) -> (u32, bool) {
    let answer = unsafe {
        native_raw::kvRemoveRange(
            db.0,
            lower.as_ptr(),
            lower.len() as u32,
            upper.as_ptr(),
            upper.len() as u32,
            flags,
            max_rows,
        )
    };
    (answer as u32, answer >> 32 != 0)
}

/// Get a key-value pair, if any
pub fn kv_get_bytes(db: &KvHandle, key: &[u8]) -> Option<Vec<u8>> {
    let answer = unsafe {
        native_raw::kvGet(
            db.0,
            key.as_ptr(),
            key.len() as u32,
            std::ptr::null_mut(),
            0,
            0,
        )
    };
    (answer >= 0).then(|| unsafe { take(answer) })
}

/// Get a row's value into the caller's own buffer, from `offset`. Returns
/// the value's FULL size, `None` for no row; `min(size - offset,
/// dest.len())` bytes were written.
pub fn kv_get_into(db: &KvHandle, key: &[u8], dest: &mut [u8], offset: u32) -> Option<usize> {
    let (ptr, size) = own(dest);
    let answer =
        unsafe { native_raw::kvGet(db.0, key.as_ptr(), key.len() as u32, ptr, size, offset) };
    (answer >= 0).then_some(answer as usize)
}

/// Get a key-value pair, if any
pub fn kv_get<V: PsszPack<Pssz> + PsszUnpack<Pssz>, K: KeyPack>(
    db: &KvHandle,
    key: &K,
) -> PsszResult<Option<V>> {
    if let Some(v) = kv_get_bytes(db, &psio::to_key(key)) {
        Ok(Some(psio::from_pssz::<V>(&v)?))
    } else {
        Ok(None)
    }
}

/// The rows of `[lower, upper)`, relative to the handle's prefix, as are
/// the keys returned: up to `max_rows` of them (at most 64 a call).
///
/// `flags`: [native_raw::SCAN_REVERSE], [native_raw::SCAN_LOWER_EXCLUDED],
/// [native_raw::SCAN_UPPER_INCLUDED]. An empty `upper` is the end of the
/// handle's keys. Each value is its first `min(size, max_value)` bytes
/// (`value_sizes` has the true sizes); `max_value` 0 is keys only.
///
/// To go on when `more` is set: forward, `lower` = the last key with
/// `SCAN_LOWER_EXCLUDED`; in reverse, `upper` = the last key without
/// `SCAN_UPPER_INCLUDED`.
pub fn kv_scan(
    db: &KvHandle,
    lower: &[u8],
    upper: &[u8],
    flags: u32,
    max_rows: u32,
    max_value: u32,
) -> crate::ScanResult {
    let answer = unsafe {
        native_raw::kvScan(
            db.0,
            lower.as_ptr(),
            lower.len() as u32,
            upper.as_ptr(),
            upper.len() as u32,
            flags,
            std::ptr::null_mut(),
            0,
            max_rows,
            max_value,
        )
    };
    let packed = unsafe { take(answer) };
    // The node's own packing
    psio::from_pssz(&packed).unwrap_or_else(|_| abort_message("kvScan: not a ScanResult"))
}

/// [kv_scan] into the caller's own buffer, which must hold at least
/// [crate::SCAN_RESULT_FIXED] bytes: the packed [crate::ScanResult] is the
/// first bytes of `dest`, as many as are returned. Whole rows only; when a
/// row did not fit, `more` is set and `need` says what would hold it.
pub fn kv_scan_into(
    db: &KvHandle,
    lower: &[u8],
    upper: &[u8],
    flags: u32,
    dest: &mut [u8],
    max_rows: u32,
    max_value: u32,
) -> usize {
    let (ptr, size) = own(dest);
    let answer = unsafe {
        native_raw::kvScan(
            db.0,
            lower.as_ptr(),
            lower.len() as u32,
            upper.as_ptr(),
            upper.len() as u32,
            flags,
            ptr,
            size,
            max_rows,
            max_value,
        )
    };
    written(answer, dest)
}

/// A row a search found: its key (without the handle's prefix) and its value.
pub type KvRow = (Vec<u8>, Vec<u8>);

/// The one row of a scan that asked for one.
fn one_row(db: &KvHandle, lower: &[u8], upper: &[u8], flags: u32) -> Option<KvRow> {
    let mut found = kv_scan(db, lower, upper, flags, 1, u32::MAX);
    Some((found.keys.0.pop()?.0, found.values.0.pop()?.0))
}

/// The first key after every key that starts with `prefix`: the end of
/// the range of those keys. Empty (no bound) when there is no such key.
pub fn prefix_end(prefix: &[u8]) -> Vec<u8> {
    let mut end = prefix.to_vec();
    while let Some(last) = end.last_mut() {
        if *last < 0xff {
            *last += 1;
            return end;
        }
        end.pop();
    }
    end
}

/// The first row of `[lower, upper)`, key and value together. An empty
/// `upper` is no bound: the range runs to the end of the handle's keys.
pub fn kv_first(db: &KvHandle, lower: &[u8], upper: &[u8]) -> Option<KvRow> {
    if !upper.is_empty() && lower >= upper {
        return None;
    }
    one_row(db, lower, upper, 0)
}

/// [kv_first], with the size of the row's value in place of the value: for
/// a walk that counts rows and copies none of them.
pub fn kv_first_size(db: &KvHandle, lower: &[u8], upper: &[u8]) -> Option<(Vec<u8>, u32)> {
    if !upper.is_empty() && lower >= upper {
        return None;
    }
    // One row, and none of its value: the scan says the value's size
    let mut found = kv_scan(db, lower, upper, 0, 1, 0);
    Some((found.keys.0.pop()?.0, found.value_sizes.0.pop()?))
}

/// The last row of `[lower, upper)`, key and value together. An empty
/// `upper` is no bound: the range runs to the end of the handle's keys.
pub fn kv_last(db: &KvHandle, lower: &[u8], upper: &[u8]) -> Option<KvRow> {
    if !upper.is_empty() && lower >= upper {
        return None;
    }
    one_row(db, lower, upper, native_raw::SCAN_REVERSE)
}

/// The first row at or after `key` whose key starts with the first
/// `match_key_size` bytes of `key`: its key and its value.
pub fn kv_greater_equal_bytes(db: &KvHandle, key: &[u8], match_key_size: u32) -> Option<KvRow> {
    let prefix = key.get(..match_key_size as usize)?;
    kv_first(db, key, &prefix_end(prefix))
}

/// [kv_greater_equal_bytes], the value unpacked.
pub fn kv_greater_equal<K: KeyPack, V: PsszPack<Pssz> + PsszUnpack<Pssz>>(
    db: &KvHandle,
    key: &K,
    match_key_size: u32,
) -> Option<V> {
    let (_, value) = kv_greater_equal_bytes(db, &psio::to_key(key), match_key_size)?;
    Some(psio::from_pssz::<V>(&value[..]).unwrap())
}

/// The last row before `key` whose key starts with the first
/// `match_key_size` bytes of `key`: its key and its value.
pub fn kv_less_than_bytes(db: &KvHandle, key: &[u8], match_key_size: u32) -> Option<KvRow> {
    let prefix = key.get(..match_key_size as usize)?;
    if key.is_empty() {
        // Nothing is before the empty key (and an empty upper is no bound)
        return None;
    }
    kv_last(db, prefix, key)
}

/// [kv_less_than_bytes], the value unpacked.
pub fn kv_less_than<K: KeyPack, V: PsszPack<Pssz> + PsszUnpack<Pssz>>(
    db: &KvHandle,
    key: &K,
    match_key_size: u32,
) -> Option<V> {
    let (_, value) = kv_less_than_bytes(db, &psio::to_key(key), match_key_size)?;
    Some(psio::from_pssz::<V>(&value[..]).unwrap())
}

/// The last row whose key starts with `key`: its key and its value.
pub fn kv_max_bytes(db: &KvHandle, key: &[u8]) -> Option<KvRow> {
    kv_last(db, key, &prefix_end(key))
}

/// [kv_max_bytes], the value unpacked.
pub fn kv_max<K: KeyPack, V: PsszPack<Pssz> + PsszUnpack<Pssz>>(
    db: &KvHandle,
    key: &K,
) -> Option<V> {
    let (_, value) = kv_max_bytes(db, &psio::to_key(key))?;
    Some(psio::from_pssz::<V>(&value[..]).unwrap())
}

/// What the writes of the current execution have added to and removed from
/// the billed databases so far. Privileged services only (the transaction
/// service reads it before and after a transaction's actions).
pub fn kv_get_storage_usage() -> crate::StorageUsage {
    let mut packed = [0u8; 32];
    unsafe { native_raw::kvGetStorageUsage(packed.as_mut_ptr(), packed.len() as i32) };
    psio::from_pssz(&packed).unwrap() // 32 bytes, always
}

/// Commits to `value` under `key` (`None`: takes the key out), so that a
/// proof against the next block's header shows it, or that the key has
/// none. Only the hashes are kept: the service stores key and value itself,
/// if its queries are to prove them. The key is the calling service's own.
pub fn merkle_set(key: &[u8], value: Option<&[u8]>) {
    let (data, len) = value.map_or((std::ptr::null(), u32::MAX), |value| {
        (value.as_ptr(), value.len() as u32)
    });
    unsafe { native_raw::merkleSet(key.as_ptr(), key.len() as u32, data, len) }
}

/// Appends a merkle event of `emitter` to the block's and returns its place
/// among them. `emitter`: the calling service; any account where the caller
/// is the service that `IndexConfigRow::eventRootService` names.
pub fn merkle_event(emitter: crate::AccountNumber, key: &[u8], value: &[u8]) -> u32 {
    unsafe {
        native_raw::merkleEvent(
            emitter.value,
            key.as_ptr(),
            key.len() as u32,
            value.as_ptr(),
            value.len() as u32,
        )
    }
}

/// How many times this transaction called [merkle_set] so far: the
/// work on the state tree, which storage does not show.
pub fn merkle_count() -> u32 {
    unsafe { native_raw::merkleCount() }
}

/// For a query: the proof that `key` of the calling service has `value`
/// (`None`: has none), and the event root that goes with it, both for
/// `provable::state_holds` with the `merkleRoot` of the status row's head.
/// Aborts if that header's root does not hold it. What the last block
/// wrote is proven by the next block's header.
pub fn merkle_prove(
    key: &[u8],
    value: Option<&[u8]>,
) -> (crate::provable::Hash, crate::provable::Proof) {
    let (data, len) = value.map_or((std::ptr::null(), u32::MAX), |value| {
        (value.as_ptr(), value.len() as u32)
    });
    let answer = unsafe {
        take(native_raw::merkleProve(
            key.as_ptr(),
            key.len() as u32,
            data,
            len,
            std::ptr::null_mut(),
            0,
        ))
    };
    let (events, proof) = answer.split_first_chunk().unwrap();
    (*events, crate::provable::Proof::from_bytes(proof).unwrap())
}

/// Sets the CPU timer to expire after the current transaction/query/callback
/// context has run for a given time. When the timer
/// expires, the current context will be terminated. Setting the timeout
/// replaces any previous timeout.
pub fn set_max_cpu_time<T: Into<MicroSeconds>>(time: T) {
    let time: MicroSeconds = time.into();
    let time = (time.ticks() * 1000) as u64;
    unsafe { native_raw::setMaxCpuTime(time) }
}

pub use scopeguard;

pub fn checkout_subjective() {
    unsafe { native_raw::checkoutSubjective() }
}

pub fn commit_subjective() -> bool {
    unsafe { native_raw::commitSubjective() }
}

pub fn abort_subjective() {
    unsafe { native_raw::abortSubjective() }
}

/// The `subjective_tx` macro creates a scope in which
/// the subjective database can be written. It takes the write
/// lock of the node-local databases when it starts and holds it
/// until it ends, so it should be short.
///
/// A read needs no scope: outside one it is a read of what was
/// committed last, and takes no lock. Reads outside a scope are
/// each of the latest state, not of one moment; rows that have
/// to agree with each other are read inside a scope.
///
/// The statement will be executed one or more times until
/// it is successfully committed. It is never run again because
/// of another writer, but it is when a change to a socket that
/// it made cannot be applied, so it must give the same result
/// when it is repeated.
///
/// Unstructured control flow that exits the statement, (e.g. break,
/// return, panic), will discard any changes made to the
/// subjective database.
#[macro_export]
macro_rules! subjective_tx {
    {$($stmt:tt)*} => {
        $crate::native::checkout_subjective();
        #[allow(unreachable_code)]
        let r = loop {
            let mut guard = $crate::native::scopeguard::guard((), |_|{
                $crate::native::abort_subjective();
            });
            let result = { $($stmt)* };
            $crate::native::scopeguard::ScopeGuard::into_inner(guard);
            if $crate::native::commit_subjective() {
                break result;
            }
        };
        r
    }
}

/// Runs a statement once inside a subjective checkout and tries to commit it.
///
/// Returns `Some(result)` when the commit succeeds. When the commit fails,
/// the checkout is aborted and this returns `None`.
///
/// Unstructured control flow that exits the statement, (e.g. break,
/// return, panic), will discard any changes made to the
/// subjective database.
#[macro_export]
macro_rules! try_subjective_tx {
    {$($stmt:tt)*} => {{
        $crate::native::checkout_subjective();
        let guard = $crate::native::scopeguard::guard((), |_|{
            $crate::native::abort_subjective();
        });
        let result = { $($stmt)* };
        if $crate::native::commit_subjective() {
            $crate::native::scopeguard::ScopeGuard::into_inner(guard);
            Some(result)
        } else {
            None
        }
    }};
}

/// Starts a new HTTP request and returns the socket
pub fn socket_open(
    req: HttpRequest,
    tls: Option<TLSInfo>,
    endpoint: Option<SocketEndpoint>,
) -> Result<i32, anyhow::Error> {
    let packed = psio::to_pssz(&(req, tls, endpoint));
    let sock = unsafe { native_raw::socketOpen(packed.as_ptr(), packed.len()) };
    if sock >= 0 {
        Ok(sock)
    } else {
        Err(anyhow!("socket_open: {}", -sock))
    }
}

/// Send a message to a socket
pub fn socket_send(fd: i32, data: &[u8], flags: u32) -> Result<(), anyhow::Error> {
    let err = unsafe { native_raw::socketSend(fd, data.as_ptr(), data.len(), flags) };
    if err == 0 {
        Ok(())
    } else {
        Err(anyhow!("socket_send: {}", err))
    }
}

/// Change flags on a socket. The mask determines which flags are set.
///
/// If this function is called within a subjectiveCheckout, it will only take
/// effect if the top-level commit succeeds. If another context changes the
/// flags, subjectiveCommit may fail.
pub fn socket_set_flags(fd: i32, mask: u32, value: u32) -> Result<(), anyhow::Error> {
    let err = unsafe { native_raw::socketSetFlags(fd, mask, value) };
    if err == 0 {
        Ok(())
    } else {
        Err(anyhow!("socket_set_flags: {}", err))
    }
}

/// A number that no other call returns, for the life of the chain, at no
/// cost in storage: an id for a record, and an order of events.
///
/// The high 32 bits are the time of the block in whole seconds since
/// 1970 ([`sequence_seconds`]), so the number is a time stamp too. The
/// low 32 bits grow with every call made in the block by any service, so
/// a later call in a transaction returns a larger number than an earlier
/// one, and the numbers of one service are not consecutive. Store and
/// compare the number; give the low half no other meaning.
///
/// In a transaction (and in an index request, whose numbers differ from
/// every transaction's). A query or any other read-only run that calls it
/// fails. A trial run of a transaction sees another number than the block
/// will. The call fails the transaction after 2^24 calls in one block.
pub fn get_sequence() -> u64 {
    unsafe { native_raw::getSequence() }
}

/// The time, in whole seconds since 1970, of the block a number of
/// [`get_sequence`] was made in.
pub fn sequence_seconds(sequence: u64) -> u32 {
    (sequence >> 32) as u32
}

impl KvHandle {
    /// [KvHandle::open_direct] with the mode as the number a caller gave,
    /// for a service that opens for others (`db`) and passes the mode on:
    /// a number that is no mode reaches the node as it is, and the node
    /// refuses it in its own words. The handle closes when it is dropped,
    /// as every `KvHandle` does.
    pub fn open_direct_mode_number(db: DbId, prefix: &[u8], mode: u8) -> KvHandle {
        KvHandle(unsafe {
            native_raw::kvOpenModeNumber(db, prefix.as_ptr(), prefix.len() as u32, mode)
        })
    }
}

/// Export handles (`exportHandles`) for the service that called the running
/// one to import when the action returns, or for the service it calls
/// next: the other side names a handle by its place in `handles`. What is
/// exported is a copy of each. The handles given here stay the running
/// service's own, and close when they are dropped.
pub fn export_handles(handles: &[&KvHandle]) {
    let numbers: Vec<u32> = handles.iter().map(|handle| handle.0 .0).collect();
    let packed = psio::to_pssz(&numbers);
    unsafe { native_raw::exportHandles(packed.as_ptr(), packed.len() as u32) }
}

/// The accounts the current execution has called so far in its own run
/// mode, the lowest number first: the service that asks, the service a
/// transaction's actions were handed to, and every service that any of
/// them called with no flag. Not a service that was only called in
/// another run mode (RPC, callback), and not code that was asked by its
/// hash. At most 64 names.
///
/// Privileged services only: any other caller fails with
/// `getCalledServices requires privileges`. The answer is the node's own
/// count (doc/consensus/service-count.md), so it is the same on every
/// node that runs the transaction.
pub fn get_called_services() -> Vec<crate::AccountNumber> {
    // (64 names is the most an execution holds: the ceiling of the
    // chain's limit and of the node's bound)
    let mut names = [0u8; 512];
    let size =
        unsafe { native_raw::getCalledServices(names.as_mut_ptr(), names.len() as i32) } as usize;
    names[..size.min(names.len())]
        .chunks_exact(8)
        .map(|name| crate::AccountNumber::new(u64::from_le_bytes(name.try_into().unwrap())))
        .collect()
}
