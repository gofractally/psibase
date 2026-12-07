//! Wrapped native functions for services to use
//!
//! Native functions give services the ability to print debugging messages,
//! abort transactions on errors, access databases and event logs, and
//! synchronously call other services. There aren't many native functions
//! since services implement most psibase functionality.
//!
//! These functions wrap the [Raw Native Functions](crate::native_raw).

use crate::{native_raw, DbId, HttpRequest, MicroSeconds, SocketEndpoint, TLSInfo};
use psio::key::KeyPack;
use psio::pssz::{PsszPack, PsszResult, PsszUnpack};
use psio::Pssz;
use anyhow::anyhow;

/// Write message to console
///
/// Message should be UTF8.
pub fn write_console_bytes(message: &[u8]) {
    unsafe {
        if let Some(first) = message.first() {
            native_raw::writeConsole(first, message.len() as u32);
        }
    }
}

/// Write message to console
pub fn write_console(message: &str) {
    write_console_bytes(message.as_bytes());
}

/// Abort with message
///
/// Message should be UTF8.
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

/// Calls a service and returns the size of its result, for
/// [get_result_bytes].
///
/// Where the node gives an abort to the caller, `native_raw::call` returns
/// `-size(error) - 1` for a call that aborted (gofractally/psibase#2311):
/// the transaction is failed, and all the caller can still do is abort with
/// an error of its own. This does that, with no error: nothing of what
/// happened below is passed up by a service that did not choose to. Every
/// call in the SDK goes through here.
pub fn call_or_abort(action: &[u8], flags: u64) -> u32 {
    let size = unsafe { native_raw::call(action.as_ptr(), action.len() as u32, flags) };
    if (size as i32) < 0 {
        abort_message_bytes(&[]);
    }
    size
}

/// What an execution has written so far, in billed bytes
/// (gofractally/psibase#2437): the node's counters, as
/// [kv_get_storage_usage] reads them. All four start at zero with the
/// execution and only grow. A row is billed as [crate::ConfigRow::storage_cost].
///
/// * objective (the service and native databases together): a new row adds
///   its cost to `objectiveAdded`; a replaced row adds the difference of the
///   two costs to `objectiveAdded` or to `objectiveRemoved`; a removed row
///   adds its cost to `objectiveRemoved`.
/// * write-only: every put adds its whole cost to `writeOnlyAdded` (bytes
///   written, not a net); a remove adds nothing.
///
/// On the wire: 32 bytes, the four numbers in this order, little-endian.
#[derive(
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[allow(non_snake_case)]
pub struct StorageUsage {
    pub objectiveAdded: u64,
    pub objectiveRemoved: u64,
    pub writeOnlyAdded: u64,
    pub writeOnlyRemoved: u64,
}

impl StorageUsage {
    pub const SIZE: usize = 32;

    /// What was written since `earlier`, an earlier reading of the same
    /// execution.
    pub fn since(&self, earlier: &StorageUsage) -> StorageUsage {
        StorageUsage {
            objectiveAdded: self.objectiveAdded - earlier.objectiveAdded,
            objectiveRemoved: self.objectiveRemoved - earlier.objectiveRemoved,
            writeOnlyAdded: self.writeOnlyAdded - earlier.writeOnlyAdded,
            writeOnlyRemoved: self.writeOnlyRemoved - earlier.writeOnlyRemoved,
        }
    }

    /// The net change of objective state: added less removed.
    pub fn objective_net(&self) -> i128 {
        self.objectiveAdded as i128 - self.objectiveRemoved as i128
    }

    pub fn from_bytes(bytes: &[u8; Self::SIZE]) -> StorageUsage {
        let u = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        StorageUsage {
            objectiveAdded: u(0),
            objectiveRemoved: u(8),
            writeOnlyAdded: u(16),
            writeOnlyRemoved: u(24),
        }
    }
}

/// What this execution has written so far (gofractally/psibase#2437).
/// Privileged services only: the node aborts any other caller.
pub fn kv_get_storage_usage() -> StorageUsage {
    let mut bytes = [0u8; StorageUsage::SIZE];
    unsafe {
        let size = native_raw::kvGetStorageUsage();
        if size as usize != StorageUsage::SIZE {
            abort_message("kvGetStorageUsage: unexpected result size");
        }
        native_raw::getResult(bytes.as_mut_ptr(), size, 0);
    }
    StorageUsage::from_bytes(&bytes)
}

/// Get the most-recent result when the size is known in advance
///
/// Other functions set the result.
pub fn get_result_bytes(size: u32) -> Vec<u8> {
    let mut result = Vec::with_capacity(size as usize);
    if size > 0 {
        unsafe {
            let actual_size = native_raw::getResult(result.as_mut_ptr(), size, 0);
            result.set_len(std::cmp::min(size, actual_size) as usize);
        }
    }
    result
}

/// Get the most-recent key
///
/// Other functions set the key.
pub fn get_key_bytes() -> Vec<u8> {
    unsafe {
        let size = native_raw::getKey(std::ptr::null_mut(), 0);
        let mut result = Vec::with_capacity(size as usize);
        if size > 0 {
            native_raw::getKey(result.as_mut_ptr(), size);
            result.set_len(size as usize);
        }
        result
    }
}

/// Get the currently-executing action.
///
/// If the contract, while handling action A, calls itself with action B:
///    * Before the call to B, [get_current_action] returns A.
///    * After the call to B, [get_current_action] returns B.
///    * After B returns, [get_current_action] returns A.
///
/// Note: The above only applies if the contract uses [crate::native_raw::call].
pub fn get_current_action_bytes() -> Vec<u8> {
    let size;
    unsafe {
        size = native_raw::getCurrentAction();
    };
    get_result_bytes(size)
}

/// Get the currently-executing action.
///
/// This version creates an extra copy of [crate::Action::rawData];
/// consider using [with_current_action] instead.
///
/// If the contract, while handling action A, calls itself with action B:
///    * Before the call to B, [get_current_action] returns A.
///    * After the call to B, [get_current_action] returns B.
///    * After B returns, [get_current_action] returns A.
///
/// Note: The above only applies if the contract uses [crate::native_raw::call].
pub fn get_current_action() -> crate::Action {
    let bytes = get_current_action_bytes();
    psio::from_pssz::<crate::Action>(&bytes[..]).unwrap() // unwrap won't panic
}

/// Get the currently-executing action and pass it to `f`.
///
/// This is more efficient than [get_current_action] since it avoids
/// creating an extra copy of [crate::Action::rawData].
///
/// If the contract, while handling action A, calls itself with action B:
///    * Before the call to B, [get_current_action] returns A.
///    * After the call to B, [get_current_action] returns B.
///    * After B returns, [get_current_action] returns A.
///
/// Note: The above only applies if the contract uses [crate::native_raw::call].
pub fn with_current_action<R, F: Fn(psio::PsszView<'_, crate::Action>) -> R>(f: F) -> R {
    let bytes = get_current_action_bytes();
    let act = psio::PsszView::<crate::Action>::new(&bytes[..]).unwrap(); // unwrap won't panic
    f(act)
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

pub fn get_optional_result_bytes(size: u32) -> Option<Vec<u8>> {
    if size < u32::MAX {
        Some(get_result_bytes(size))
    } else {
        None
    }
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
        let handles = psio::from_pssz::<Vec<u32>>(&get_result_bytes(native_raw::importHandles())).unwrap();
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

/// Set a key-value pair
///
/// If key already exists, then replace the existing value.
pub fn kv_put_bytes(db: &KvHandle, key: &[u8], value: &[u8]) {
    unsafe {
        native_raw::kvPut(
            db.0,
            key.as_ptr(),
            key.len() as u32,
            value.as_ptr(),
            value.len() as u32,
        )
    }
}

/// Set a key-value pair
///
/// If key already exists, then replace the existing value.
pub fn kv_put<K: KeyPack, V: PsszPack<Pssz>>(db: &KvHandle, key: &K, value: &V) {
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

/// Get a key-value pair, if any
pub fn kv_get_bytes(db: &KvHandle, key: &[u8]) -> Option<Vec<u8>> {
    let size = unsafe { native_raw::kvGet(db.0, key.as_ptr(), key.len() as u32) };
    get_optional_result_bytes(size)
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

/// Get the first key-value pair which is greater than or equal to the provided
/// key
///
/// If one is found, and the first `match_key_size` bytes of the found key
/// matches the provided key, then returns the value. Use [get_key_bytes] to get
/// the found key.
pub fn kv_greater_equal_bytes(db: &KvHandle, key: &[u8], match_key_size: u32) -> Option<Vec<u8>> {
    kv_greater_equal_value_size(db, key, match_key_size).map(get_result_bytes)
}

/// Get the value size of the first key-value pair which is greater than or
/// equal to the provided key.
///
/// Like [kv_greater_equal_bytes], but returns only the value's size. Use
/// [get_key_bytes] to read the matched key. Returns `None` when no row matches.
pub fn kv_greater_equal_value_size(db: &KvHandle, key: &[u8], match_key_size: u32) -> Option<u32> {
    let size =
        unsafe { native_raw::kvGreaterEqual(db.0, key.as_ptr(), key.len() as u32, match_key_size) };
    (size < u32::MAX).then_some(size)
}

/// Get the first key-value pair which is greater than or equal to the provided
/// key
///
/// If one is found, and the first `match_key_size` bytes of the found key
/// matches the provided key, then returns the value. Use [get_key_bytes] to get
/// the found key.
pub fn kv_greater_equal<K: KeyPack, V: PsszPack<Pssz> + PsszUnpack<Pssz>>(
    db: &KvHandle,
    key: &K,
    match_key_size: u32,
) -> Option<V> {
    let bytes = kv_greater_equal_bytes(db, &psio::to_key(key), match_key_size);
    bytes.map(|v| psio::from_pssz::<V>(&v[..]).unwrap())
}

/// Get the key-value pair immediately-before provided key
///
/// If one is found, and the first `match_key_size` bytes of the found key
/// matches the provided key, then returns the value. Use [get_key_bytes] to get
/// the found key.
pub fn kv_less_than_bytes(db: &KvHandle, key: &[u8], match_key_size: u32) -> Option<Vec<u8>> {
    let size =
        unsafe { native_raw::kvLessThan(db.0, key.as_ptr(), key.len() as u32, match_key_size) };
    get_optional_result_bytes(size)
}

/// Get the key-value pair immediately-before provided key
///
/// If one is found, and the first `match_key_size` bytes of the found key
/// matches the provided key, then returns the value. Use [get_key_bytes] to get
/// the found key.
pub fn kv_less_than<K: KeyPack, V: PsszPack<Pssz> + PsszUnpack<Pssz>>(
    db: &KvHandle,
    key: &K,
    match_key_size: u32,
) -> Option<V> {
    let bytes = kv_less_than_bytes(db, &psio::to_key(key), match_key_size);
    bytes.map(|v| psio::from_pssz::<V>(&v[..]).unwrap())
}

/// Get the maximum key-value pair which has key as a prefix
///
/// If one is found, then returns the value. Use [get_key_bytes] to get the found key.
pub fn kv_max_bytes(db: &KvHandle, key: &[u8]) -> Option<Vec<u8>> {
    let size = unsafe { native_raw::kvMax(db.0, key.as_ptr(), key.len() as u32) };
    get_optional_result_bytes(size)
}

/// Get the maximum key-value pair which has key as a prefix
///
/// If one is found, then returns the value. Use [get_key_bytes] to get the found key.
pub fn kv_max<K: KeyPack, V: PsszPack<Pssz> + PsszUnpack<Pssz>>(db: &KvHandle, key: &K) -> Option<V> {
    let bytes = kv_max_bytes(db, &psio::to_key(key));
    bytes.map(|v| psio::from_pssz::<V>(&v[..]).unwrap())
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
