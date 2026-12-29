//! Raw native functions for services to use
//!
//! This is the set of raw native functions (wasm imports). They are
//! available for services to use directly, but we recommend using
//! the [Wrapped Native Functions](crate::native) instead.

use crate::DbId;

#[derive(Debug, Clone, Copy)]
#[repr(transparent)]
pub struct KvHandle(pub(crate) u32);

impl KvHandle {
    pub const INVALID: KvHandle = KvHandle(u32::MAX);
}

#[derive(Debug, Clone, Copy)]
#[repr(u8)]
pub enum KvMode {
    None = 0,
    Read = 1,
    Write = 2,
    ReadWrite = 3,
}

#[link(wasm_import_module = "env")]
extern "C" {
    /// Copy `min(dest_size, resultSize - offset)` bytes from
    /// `result + offset` into `dest` and return `resultSize`
    ///
    /// If `offset >= resultSize`, then skip the copy.
    ///
    /// Other functions set or clear result. `getResult`, [getKey], and
    /// [writeConsole] are the only raw functions which leave the current
    /// result and key intact.
    pub fn getResult(dest: *mut u8, dest_size: u32, offset: u32) -> u32;

    /// Copy `min(dest_size, key_size)` bytes of the most-recent key into
    /// dest and return `key_size`
    ///
    /// Other functions set or clear the key. [getResult], `getKey`, and
    /// [writeConsole] are the only raw functions which leave the current
    /// result and key intact.
    pub fn getKey(dest: *mut u8, dest_size: u32) -> u32;

    /// Write `message` to console
    ///
    /// Message should be UTF8.
    pub fn writeConsole(message: *const u8, len: u32);

    /// Abort with `message`
    ///
    /// Message should be UTF8.
    pub fn abortMessage(message: *const u8, len: u32) -> !;

    /// Store the currently-executing action into result and return the result size
    ///
    /// The result contains a PSSZ-packed [crate::Action]; use [getResult] to get it.
    ///
    /// If the service, while handling action A, calls itself with action B:
    /// * Before the call to B, `getCurrentAction()` returns A.
    /// * After the call to B, `getCurrentAction()` returns B.
    /// * After B returns, `getCurrentAction()` returns A.
    ///
    /// Note: The above only applies if the service uses [call].
    pub fn getCurrentAction() -> u32;

    /// Call a service, store the return value into result, and return the result size
    ///
    /// `action` must contain a PSSZ-packed [crate::Action].
    ///
    /// Use [getResult] to get result.
    pub fn call(action: *const u8, len: u32, flags: u64) -> u32;

    /// Set the currently-executing action's return value
    pub fn setRetval(retval: *const u8, len: u32);

    /// Opens a key-value database
    ///
    /// The prefix will be added automatically to all accesses using the handle.
    ///
    /// Access control is checked at open:
    /// - Native databases can only be opened by privileged services
    /// - For regular databases, the first 8 bytes of the prefix must be the
    ///   caller service (big endian)
    /// - Some databases forbid reading or writing depending on the run mode
    ///
    /// The maximum number of handles that a service can have open
    /// simultaneously is `WasmConfigRow::maxHandles`. If the limit
    /// is exceeded, this function will abort.
    ///
    /// The handle is only usable by the current service. Use `exportHandles`
    /// to pass it to another service.
    pub fn kvOpen(db: DbId, prefix: *const u8, len: u32, mode: KvMode) -> KvHandle;

    /// Opens a subtree of a key-value database
    ///
    /// - The prefix will be appended to any prefix that the source has
    /// - The mode must be at least as restrictive as the source mode
    ///
    /// The maximum number of handles that a service can have open
    /// simultaneously is `WasmConfigRow::maxHandles`. If the limit
    /// is exceeded, this function will abort.
    pub fn kvOpenAt(db: KvHandle, prefix: *const u8, len: u32, mode: KvMode) -> KvHandle;

    /// Closes a key-value database
    ///
    /// If the handle was exported, all copies are unaffected and
    /// will remain usable until they are also closed.
    pub fn kvClose(handle: KvHandle);

    pub fn exportHandles(data: *const u8, len: u32);
    pub fn importHandles() -> u32;

    /// Set a key-value pair
    ///
    /// If key already exists, then replace the existing value.
    pub fn kvPut(db: KvHandle, key: *const u8, key_len: u32, value: *const u8, value_len: u32);

    /// Remove a key-value pair if it exists
    pub fn kvRemove(db: KvHandle, key: *const u8, key_len: u32);

    /// Get a key-value pair, if any
    ///
    /// If key exists, then sets result to value and returns size. If key does not
    /// exist, returns `u32::MAX` and clears result. Use [getResult] to get result.
    pub fn kvGet(db: KvHandle, key: *const u8, key_len: u32) -> u32;

    /// Get the first key-value pair which is greater than or equal to the provided
    /// key
    ///
    /// If one is found, and the first `match_key_size` bytes of the found key
    /// matches the provided key, then sets result to value and returns size. Also
    /// sets key. Otherwise returns `u32::MAX` and clears result. Use [getResult] to get
    /// result and [getKey] to get found key.
    pub fn kvGreaterEqual(db: KvHandle, key: *const u8, key_len: u32, match_key_size: u32) -> u32;

    /// Get the key-value pair immediately-before provided key
    ///
    /// If one is found, and the first `match_key_size` bytes of the found key
    /// matches the provided key, then sets result to value and returns size.
    /// Also sets key. Otherwise returns `u32::MAX` and clears result. Use [getResult]
    /// to get result and [getKey] to get found key.
    pub fn kvLessThan(db: KvHandle, key: *const u8, key_len: u32, match_key_size: u32) -> u32;

    /// Get the maximum key-value pair which has key as a prefix
    ///
    /// If one is found, then sets result to value and returns size. Also sets key.
    /// Otherwise returns `u32::MAX` and clears result. Use [getResult] to get result
    /// and [getKey] to get found key.
    pub fn kvMax(db: KvHandle, key: *const u8, key_len: u32) -> u32;

    /// Gets the current value of a clock in nanoseconds.
    ///
    /// This function is non-deterministic and is only available in subjective services.
    ///
    /// The following clocks are supported
    /// - `__WASI_CLOCKID_REALTIME` returns wall-clock time since the unix epoch.
    /// - `__WASI_CLOCKID_MONOTONIC` returns monotonic time since an unspecified epoch.
    ///   All uses of CLOCK_MONOTONIC within the same block use the same epoch.
    /// - `__WASI_CLOCKID_PROCESS_CPUTIME_ID` measures CPU time spent executing the
    ///   current transaction.
    ///
    /// Returns 0 on success or an error code on failure.
    ///
    /// Errors:
    /// - `EINVAL`: the clock id is not supported
    pub fn clockTimeGet(id: u32, time: *mut u64) -> i32;

    /// Fills a buffer with random bytes
    ///
    /// This function is non-deterministic and is only available in subjective services.
    pub fn getRandom(buf: *mut u8, len: usize);

    /// Sets the CPU timer to expire after the current transaction/query/callback
    /// context has run for a given number of nanoseconds. When the timer
    /// expires, the current context will be terminated. Setting the timeout
    /// replaces any previous timeout.
    pub fn setMaxCpuTime(ns: u64);

    /// Makes the result the storage use of the current execution so far
    /// (`StorageUsage`: 32 bytes) and returns its size. Privileged services
    /// only. See doc/consensus/storage-billing.md.
    pub fn kvGetStorageUsage() -> u32;

    pub fn checkoutSubjective();
    pub fn commitSubjective() -> bool;
    pub fn abortSubjective();

    /// Starts a new HTTP request
    ///
    /// Returns a socket on success or a negative error code on failure
    ///
    /// Errors:
    /// - `ENOSYS`: the host does not support sockets
    pub fn socketOpen(data: *const u8, len: usize) -> i32;

    /// Send a message to a socket
    ///
    /// Returns 0 on success or an error code on failure
    ///
    /// Errors:
    /// - `EBADF`: fd is not a valid file descriptor
    /// - `ENOTSOCK`: fd is not a socket
    pub fn socketSend(fd: i32, data: *const u8, len: usize, flags: u32) -> i32;

    /// Change flags on a socket. The mask determines which flags are set.
    ///
    /// If this function is called within a subjectiveCheckout, it will only take
    /// effect if the top-level commit succeeds. If another context changes the
    /// flags, subjectiveCommit may fail.
    ///
    /// Returns 0 on success or an error code on failure.
    ///
    /// Errors:
    /// - `EBADF`: fd is not a valid file descriptor
    /// - `ENOTSUP`: The socket does not support the requested flags
    /// - `ENOTSOCK`: fd is not a socket
    /// - `EACCES`: The socket is owned by another context
    pub fn socketSetFlags(fd: i32, mask: u32, value: u32) -> i32;

    /// Emits an event (gofractally/psibase#2311). `kind` 0 is a UI event:
    /// `event` is then a packed `UiEvent`. Nothing is returned; a node
    /// that serves no UI drops the event. Only a transaction may emit.
    pub fn emitEvent(kind: u32, event: *const u8, size: u32);

    /// Asks the index service `service` to index an event on index thread
    /// `thread` (gofractally/psibase#2405; see `index_event.rs`). `flags`
    /// bit 0: a tombstone, and `value` is not read. Returns the number of
    /// the request among its block's. Only a transaction may call it.
    pub fn indexEvent(
        gas: u64,
        thread: u32,
        service: u64,
        key: *const u8,
        key_len: u32,
        value: *const u8,
        value_len: u32,
        flags: u32,
    ) -> u32;

    /// On an index thread: the root of the calling service, 32 bytes. Kept
    /// only from the chain's root service.
    pub fn indexSetRoot(root: *const u8, len: u32);

    /// In a transaction, for a privileged service: the gas the
    /// transaction's index requests have stated so far.
    pub fn indexGasStated() -> u64;

    /// Writes the SHA-256 of the `len` bytes at `data` to the 32 bytes at
    /// `out`. In every kind of run. A module that imports it is admitted
    /// only by a node that has it (the Rust node, from 2026-12-09).
    pub fn sha256(data: *const u8, len: u32, out: *mut u8);

    /// Run one isolated, fuel-limited module during proof verification.
    /// Returns the number of bytes available through getResult.
    pub fn verifyWasm(
        code: *const u8,
        code_len: u32,
        input: *const u8,
        input_len: u32,
        fuel: u64,
    ) -> u32;

    /// For node-local services: sets which UI events a WebSocket is sent.
    /// `subscription` is a packed `UiSubscription`. Returns 0 or a negative
    /// error number.
    pub fn socketSubscribe(fd: i32, subscription: *const u8, size: u32) -> i32;

    /// For the node-local history indexer: registers the region of this
    /// service's memory that the node writes a block's history events into.
    pub fn eventsRegion(region: *mut u8, size: u32) -> u32;
    /// Waits for more of them; see the C++ declaration for the result.
    pub fn eventsWait(region: *mut u8, size: u32, consumed: u32) -> u32;
}
