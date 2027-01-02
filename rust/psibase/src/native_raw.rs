//! Raw native functions for services to use
//!
//! This is the set of raw native functions (wasm imports). They are
//! available for services to use directly, but we recommend using
//! the [Wrapped Native Functions](crate::native) instead.
//!
//! The table of record is `doc/consensus/host-api.json`; the rules are
//! `doc/consensus/host-api.md`. Every call that answers with bytes takes a
//! destination `(dest, dest_size)`, `dest_size` signed: positive, the
//! caller's own buffer of that size; negative, the node calls this module's
//! `psibase_alloc` for at most `-dest_size` bytes; zero, the same without
//! a cap of the caller's. In the last two `dest` must be null.

use crate::DbId;

#[derive(Debug, Clone, Copy)]
#[repr(transparent)]
pub struct KvHandle(pub(crate) u32);

/// [kvScan] and [kvRemoveRange]: from the greatest key down.
pub const SCAN_REVERSE: u32 = 1;
/// [kvScan] and [kvRemoveRange]: the range does not hold `lower` itself.
pub const SCAN_LOWER_EXCLUDED: u32 = 2;
/// [kvScan] and [kvRemoveRange]: the range holds `upper` itself.
pub const SCAN_UPPER_INCLUDED: u32 = 4;
/// [kvPut]: write only if no row is there.
pub const PUT_INSERT_ONLY: u32 = 1;
/// [kvPut]: write only if a row is there.
pub const PUT_UPDATE_ONLY: u32 = 2;

impl KvHandle {
    pub const INVALID: KvHandle = KvHandle(u32::MAX);

    /// One of the two handles the node gives every instance of a service
    /// when it makes the instance (doc/consensus/host-api.md, "The two
    /// handles a service starts with"; gofractally/psibase#3406): the
    /// service database under the service's own 8 bytes, to read and to
    /// write. On an index thread it is the thread's events database. A
    /// verify run has neither of the two.
    ///
    /// The node refuses a close of either, and the refusal ends the
    /// transaction. So the two are constants of this type, which does not
    /// close, and are never put into [crate::KvHandle], which does. A
    /// service does not name them (tools/check-service-handles.py): its
    /// tables and [crate::KvHandle::new] are answered from them.
    pub const STARTING_OWN: KvHandle = KvHandle(0);

    /// The other of the two: the same database under the first 7 of
    /// those bytes, which the service shares with the accounts beside it,
    /// to read only.
    pub const STARTING_FAMILY: KvHandle = KvHandle(1);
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
    /// The remainder of the last result of this action that is not a
    /// database's (a return value or other answer longer than the
    /// destination it was given): copies from `offset` by the destination
    /// rule and returns the result's full size. Database reads never set
    /// or clear it.
    pub fn getResult(dest: *mut u8, dest_size: i32, offset: u32) -> i64;

    /// Write `message` to console
    ///
    /// Message should be UTF8. A DEBUG import: a module that imports it is
    /// refused on a chain whose debug status is not set, so it is declared
    /// only when the service is built with the `debug-console` feature.
    #[cfg(any(feature = "debug-console", not(target_family = "wasm")))]
    pub fn writeConsole(message: *const u8, len: u32);

    /// Abort with these bytes: the service's error (by the SDK's
    /// convention a packed variant whose alternative 0 is text). The node
    /// keeps them as bytes. The action ends; its caller is told.
    pub fn abortMessage(message: *const u8, len: u32) -> !;

    /// Call a service. No packed envelope: the three words and the
    /// arguments. `sender` other than the calling service is refused
    /// unless the caller is privileged.
    ///
    /// Returns the size of the callee's return value, which is written to
    /// the destination; or `-size - 1` if the callee aborted, its `size`
    /// bytes of error written to the destination in place of a value. In
    /// the alloc form (`dest_size <= 0`, `dest` null) a size is in the
    /// high half and the pointer in the low half.
    pub fn call(
        sender: u64,
        service: u64,
        method: u64,
        args: *const u8,
        args_len: u32,
        flags: u64,
        dest: *mut u8,
        dest_size: i32,
    ) -> i64;

    /// Set the currently-executing action's return value
    pub fn setRetval(retval: *const u8, len: u32);

    /// Opens a key-value database
    ///
    /// The prefix will be added automatically to all accesses using the handle.
    ///
    /// Access control is checked at open:
    /// - Only a privileged service is answered: the node refuses every
    ///   other service, whatever the prefix. Which prefix a service may
    ///   open is the rule of the `db` service (and of `x-db`), which the
    ///   library asks ([crate::KvHandle::new])
    /// - Some databases forbid reading or writing depending on the run mode
    ///
    /// A service can have at most `WasmConfigRow::MAX_HANDLES` (64)
    /// handles open at once, the two it starts with included
    /// ([KvHandle::STARTING_OWN], [KvHandle::STARTING_FAMILY]): 62 beside
    /// them. If the limit is exceeded, this function will abort.
    ///
    /// The handle is only usable by the current service. Use `exportHandles`
    /// to pass it to another service.
    pub fn kvOpen(db: DbId, prefix: *const u8, len: u32, mode: KvMode) -> KvHandle;

    /// Opens a subtree of a key-value database
    ///
    /// - The prefix will be appended to any prefix that the source has
    /// - The mode must be at least as restrictive as the source mode
    ///
    /// The limit of open handles is [kvOpen]'s. If it is exceeded, this
    /// function will abort.
    pub fn kvOpenAt(db: KvHandle, prefix: *const u8, len: u32, mode: KvMode) -> KvHandle;

    /// Closes a key-value database
    ///
    /// If the handle was exported, all copies are unaffected and
    /// will remain usable until they are also closed.
    pub fn kvClose(handle: KvHandle);

    pub fn exportHandles(data: *const u8, len: u32);
    /// The handles the caller exported, by the destination rule.
    pub fn importHandles(dest: *mut u8, dest_size: i32) -> i64;

    /// Set a key-value pair
    ///
    /// `flags`: 0 any; 1 insert only; 2 update only. Returns the size of
    /// the value that was there, -1 if there was no row, or -2 where the
    /// node cannot say (a database the service may write but not read;
    /// `flags` must then be 0). Nothing is written when `flags` forbids
    /// it: insert only and a size `>= 0`, update only and -1.
    pub fn kvPut(
        db: KvHandle,
        key: *const u8,
        key_len: u32,
        value: *const u8,
        value_len: u32,
        flags: u32,
    ) -> i64;

    /// Remove a key-value pair if it exists
    pub fn kvRemove(db: KvHandle, key: *const u8, key_len: u32);

    /// Remove the rows [kvScan] would return for the same range and
    /// flags, in that order, at most `max_rows` of them (0 traps; above
    /// 1,024 is 1,024). Returns `(more << 32) | removed`.
    pub fn kvRemoveRange(
        db: KvHandle,
        lower: *const u8,
        lower_len: u32,
        upper: *const u8,
        upper_len: u32,
        flags: u32,
        max_rows: u32,
    ) -> i64;

    /// Get a row's value
    ///
    /// Returns the row's FULL value size, or -1 for no row. Copies
    /// `min(size - offset, dest_size)` bytes from `offset`. In the alloc
    /// form (`dest_size <= 0`, `dest` null) returns `(size << 32) | ptr`.
    pub fn kvGet(
        db: KvHandle,
        key: *const u8,
        key_len: u32,
        dest: *mut u8,
        dest_size: i32,
        offset: u32,
    ) -> i64;

    /// The rows of `[lower, upper)`, up to `max_rows` (at most 64) and to
    /// what the destination holds, as one packed [crate::ScanResult].
    ///
    /// `flags`: bit 0 reverse; bit 1 `lower` excluded; bit 2 `upper`
    /// included. An empty `upper` is the end of the handle's keys. Each
    /// value is its first `min(size, max_value)` bytes; `max_value` 0 is
    /// keys only. Returns the packed size, or `(size << 32) | ptr` in the
    /// alloc form.
    pub fn kvScan(
        db: KvHandle,
        lower: *const u8,
        lower_len: u32,
        upper: *const u8,
        upper_len: u32,
        flags: u32,
        dest: *mut u8,
        dest_size: i32,
        max_rows: u32,
        max_value: u32,
    ) -> i64;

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

    /// The storage use of the current execution so far (`StorageUsage`:
    /// 32 bytes), by the destination rule. Privileged services only. See
    /// doc/consensus/storage-billing.md.
    pub fn kvGetStorageUsage(dest: *mut u8, dest_size: i32) -> i64;

    /// Commits to a key and a value, which the node hashes: the
    /// `merkleRoot` of the next block's header covers them. A `value_len`
    /// of `u32::MAX` takes the key out; `value` is then not read.
    pub fn merkleSet(key: *const u8, key_len: u32, value: *const u8, value_len: u32);

    /// Appends a merkle event to the block's. Returns its place among them.
    /// `emitter`: the calling service; any account where the caller is the
    /// service that [`crate::IndexConfigRow::eventRootService`] names.
    pub fn merkleEvent(
        emitter: u64,
        key: *const u8,
        key_len: u32,
        value: *const u8,
        value_len: u32,
    ) -> u32;

    /// How many times this transaction called [merkleSet] so far.
    pub fn merkleCount() -> u32;

    /// For a query only: the proof that `key` of the calling service has
    /// this value (a `value_len` of `u32::MAX`: has none) under the
    /// `merkleRoot` of the header in the status row (`head`). By the
    /// destination rule: the event root of the block before that header (20
    /// bytes), then the proof (`psibase_provable::Proof::to_bytes`), at most
    /// 3,288 bytes in all. Aborts if it is not so, or if the last block
    /// changed it: the next block's header proves that.
    pub fn merkleProve(
        key: *const u8,
        key_len: u32,
        value: *const u8,
        value_len: u32,
        dest: *mut u8,
        dest_size: i32,
    ) -> i64;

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

    /// In a transaction, for a privileged service: the gas the
    /// transaction's index requests have stated so far.
    pub fn indexGasStated() -> u64;

    /// A number no other call returns, for the life of the chain: the
    /// time of the block in whole seconds (bits 63..32), the database root the caller
    /// writes to (bits 31..24: 0 in a transaction) and a count per root
    /// that starts at 0 in each block (bits 23..0). In a transaction and
    /// in an index request; refused in a query and every other run. A
    /// module that does not call it does not import it.
    pub fn getSequence() -> u64;

    /// The accounts the current execution has called so far in its own
    /// run mode, the caller's among them: 8 bytes each with the low byte
    /// first, the lowest number first, by the destination rule. At most
    /// 64 names (512 bytes). Privileged services only; refused for code
    /// named by its hash and in an index request. See
    /// doc/consensus/service-count.md, "What a privileged service is
    /// told". A module that does not call it does not import it.
    pub fn getCalledServices(dest: *mut u8, dest_size: i32) -> i64;

    /// Writes the SHA-256 of the `len` bytes at `data` to the 32 bytes at
    /// `out`. In every kind of run. A module that imports it is admitted
    /// only by a node that has it (the Rust node, from 2026-12-09).
    pub fn sha256(data: *const u8, len: u32, out: *mut u8);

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

#[link(wasm_import_module = "env")]
extern "C" {
    /// [kvOpen] with the mode as a number that is not yet a `KvMode`, which
    /// a number that is no mode cannot be made (a `KvMode` is passed as
    /// the same `u8`). The library's own, behind
    /// `KvHandle::open_direct_mode_number` of [crate::native]: a service
    /// gets the closing type from it and never the bare handle.
    #[link_name = "kvOpen"]
    #[allow(clashing_extern_declarations)]
    pub(crate) fn kvOpenModeNumber(db: DbId, prefix: *const u8, len: u32, mode: u8) -> KvHandle;
}
