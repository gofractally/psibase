//! The host functions a service may import, as the interface the node's
//! native functions plug into.
//!
//! The list is `PSIBASE_NATIVE_HOST_FUNCTIONS` and
//! `PSIBASE_LOCAL_HOST_FUNCTIONS` (`NativeHostFunctions.hpp`), 33 + 9, each
//! with the parameters of the C++ member function of `NativeFunctions`
//! (`NativeFunctions.hpp:29-79`). In C++ the wasm signature of each is
//! derived from the C++ one: an integer is `i32` or `i64` by size, a span is
//! a pointer and a length, a pointer proxy is an `i32`. Here it is derived
//! the same way from the Rust one, and [`host_imports`] refuses to produce a
//! table that is not exactly `psizam::admission`'s (`checkNativeHostFunction`
//! and `checkNativeHostFunctionCount`: a node whose engine disagrees with the
//! admission rule must not start).
//!
//! What a function may do in a given context is decided when it is called,
//! by its implementation. This crate knows nothing about the chain.

use crate::engine::error::{HostError, HostMemoryError};
use crate::engine::runtime::{check_pointer, check_span, HostContext, Ptr, Span};
use std::mem::MaybeUninit;
use wasmtime::ValRaw;

const I32: u8 = 0x7f;
const I64: u8 = 0x7e;

/// How one parameter of a host function maps onto wasm values
/// (`psizam::wasmtime::detail::value_traits`).
pub trait HostArg: Sized {
    /// Value types as a module encodes them.
    const TYPES: &'static [u8];
    /// Whether loading it looks at linear memory.
    const READS_MEMORY: bool = false;
    /// `values` starts at this parameter's first slot.
    ///
    /// # Safety
    ///
    /// The first `TYPES.len()` slots are initialized with values of `TYPES`.
    /// `memory` is the size of the caller's linear memory and whether it is
    /// a memory16 one.
    unsafe fn load(
        values: &[MaybeUninit<ValRaw>],
        memory: (usize, bool),
    ) -> Result<Self, HostMemoryError>;
}

unsafe fn slot_i32(values: &[MaybeUninit<ValRaw>], index: usize) -> i32 {
    // SAFETY: the caller's contract.
    unsafe { values[index].assume_init_ref().get_i32() }
}

impl HostArg for u32 {
    const TYPES: &'static [u8] = &[I32];
    unsafe fn load(
        values: &[MaybeUninit<ValRaw>],
        _: (usize, bool),
    ) -> Result<u32, HostMemoryError> {
        // SAFETY: the caller's contract.
        Ok(unsafe { slot_i32(values, 0) } as u32)
    }
}

impl HostArg for i32 {
    const TYPES: &'static [u8] = &[I32];
    unsafe fn load(
        values: &[MaybeUninit<ValRaw>],
        _: (usize, bool),
    ) -> Result<i32, HostMemoryError> {
        // SAFETY: the caller's contract.
        Ok(unsafe { slot_i32(values, 0) })
    }
}

impl HostArg for u64 {
    const TYPES: &'static [u8] = &[I64];
    unsafe fn load(
        values: &[MaybeUninit<ValRaw>],
        _: (usize, bool),
    ) -> Result<u64, HostMemoryError> {
        // SAFETY: the caller's contract.
        Ok(unsafe { values[0].assume_init_ref().get_i64() } as u64)
    }
}

impl HostArg for Span {
    const TYPES: &'static [u8] = &[I32, I32];
    const READS_MEMORY: bool = true;
    unsafe fn load(
        values: &[MaybeUninit<ValRaw>],
        memory: (usize, bool),
    ) -> Result<Span, HostMemoryError> {
        // SAFETY: the caller's contract.
        let span = unsafe {
            Span {
                ptr: slot_i32(values, 0) as u32,
                len: slot_i32(values, 1) as u32,
            }
        };
        check_span(span, memory.0, memory.1)?;
        Ok(span)
    }
}

impl<T> HostArg for Ptr<T> {
    const TYPES: &'static [u8] = &[I32];
    const READS_MEMORY: bool = true;
    unsafe fn load(
        values: &[MaybeUninit<ValRaw>],
        memory: (usize, bool),
    ) -> Result<Ptr<T>, HostMemoryError> {
        // SAFETY: the caller's contract.
        let ptr = unsafe { slot_i32(values, 0) } as u32;
        check_pointer(ptr, std::mem::size_of::<T>(), memory.0)?;
        Ok(Ptr::new(ptr))
    }
}

/// How the result of a host function maps onto wasm values.
pub trait HostRet {
    const TYPES: &'static [u8];
    fn store(self, values: &mut [MaybeUninit<ValRaw>]);
}

impl HostRet for () {
    const TYPES: &'static [u8] = &[];
    fn store(self, _: &mut [MaybeUninit<ValRaw>]) {}
}

impl HostRet for u32 {
    const TYPES: &'static [u8] = &[I32];
    fn store(self, values: &mut [MaybeUninit<ValRaw>]) {
        values[0].write(ValRaw::i32(self as i32));
    }
}

impl HostRet for u64 {
    const TYPES: &'static [u8] = &[I64];
    fn store(self, values: &mut [MaybeUninit<ValRaw>]) {
        values[0].write(ValRaw::i64(self as i64));
    }
}

impl HostRet for i64 {
    const TYPES: &'static [u8] = &[I64];
    fn store(self, values: &mut [MaybeUninit<ValRaw>]) {
        values[0].write(ValRaw::i64(self));
    }
}

impl HostRet for i32 {
    const TYPES: &'static [u8] = &[I32];
    fn store(self, values: &mut [MaybeUninit<ValRaw>]) {
        values[0].write(ValRaw::i32(self));
    }
}

impl HostRet for bool {
    const TYPES: &'static [u8] = &[I32];
    fn store(self, values: &mut [MaybeUninit<ValRaw>]) {
        values[0].write(ValRaw::i32(i32::from(self)));
    }
}

/// What a host function returns.
pub type HostResult<R> = Result<R, HostError>;

/// Unpacks the arguments of one host function, calls it and stores its
/// result.
pub(crate) type HostCall<T> =
    fn(&mut HostContext<'_, T>, &mut [MaybeUninit<ValRaw>]) -> Result<(), HostError>;

/// One importable function, as an engine registers it: `env.<name>`.
pub struct Import<T: 'static> {
    pub name: &'static str,
    /// Whether only a node-local service may import it. Not a property of
    /// the engine, which registers both lists; admission decides.
    pub local: bool,
    /// Value types as a module encodes them (0x7f `i32`, 0x7e `i64`).
    pub params: &'static [u8],
    pub results: &'static [u8],
    /// Unpacks the arguments (checking every span and pointer against the
    /// caller's memory, in order, before anything runs), calls the function
    /// and stores its result.
    pub(crate) call: HostCall<T>,
}

// A slice concatenation usable in a `const`.
const fn concat<const N: usize>(parts: &[&[u8]]) -> [u8; N] {
    let mut out = [0u8; N];
    let mut n = 0;
    let mut i = 0;
    while i < parts.len() {
        let mut j = 0;
        while j < parts[i].len() {
            out[n] = parts[i][j];
            n += 1;
            j += 1;
        }
        i += 1;
    }
    assert!(n == N);
    out
}

macro_rules! host_functions {
    ($( $(#[$doc:meta])* $scope:ident fn $rust:ident = $name:literal
          ( $($arg:ident : $ty:ty),* ) -> $ret:ty; )*) => {
        /// The host functions of a node, one method for each importable
        /// function, in the order of `PSIBASE_ALL_HOST_FUNCTIONS`. The
        /// node's native functions implement this for the type a store
        /// holds (in C++, `ExecutionContextImpl : NativeFunctions`).
        ///
        /// Each method receives the calling instance's [`HostContext`]:
        /// the host object ([`HostContext::host_mut`]), the caller's linear
        /// memory ([`HostContext::memory_and_host`]), the remaining stack
        /// budget, and the means to re-enter. An `Err` ends the call into
        /// wasm that led here and is handed, unchanged, to whoever made it.
        pub trait Host: Sized + 'static {
            /// Called before each host function, with the name a module
            /// imports it by: the host may refuse the call or take gas
            /// for it ([`HostContext::charge_gas`]). An `Err` ends the
            /// call as an `Err` of the function would.
            #[inline]
            fn enter(_cx: &mut HostContext<'_, Self>, _name: &'static str) -> HostResult<()> {
                Ok(())
            }
            $( $(#[$doc])*
               fn $rust(cx: &mut HostContext<'_, Self>, $($arg: $ty),*) -> HostResult<$ret>; )*
        }

        /// Every host function of `T`, in list order.
        fn all_imports<T: Host>() -> Vec<Import<T>> {
            vec![ $( {
                const PARAMS_LEN: usize = 0 $(+ <$ty as HostArg>::TYPES.len())*;
                const PARAMS: [u8; PARAMS_LEN] = concat(&[$(<$ty as HostArg>::TYPES),*]);
                const NEEDS_MEMORY: bool = false $(|| <$ty as HostArg>::READS_MEMORY)*;
                Import {
                    name: $name,
                    local: host_functions!(@local $scope),
                    params: &PARAMS,
                    results: <$ret as HostRet>::TYPES,
                    call: |cx, values| {
                        // Only functions with a pointer argument look the
                        // memory up.
                        T::enter(cx, $name)?;
                        let size = if NEEDS_MEMORY { cx.memory_shape() } else { (0, false) };
                        #[allow(unused_mut)]
                        let mut slot = 0usize;
                        $(
                            // SAFETY: wasmtime initialized the parameter
                            // slots with values of the function's type,
                            // which was built from the same declaration.
                            let $arg = unsafe { <$ty as HostArg>::load(&values[slot..], size) }?;
                            slot += <$ty as HostArg>::TYPES.len();
                        )*
                        let _ = (size, slot);
                        let result = T::$rust(cx, $($arg),*)?;
                        HostRet::store(result, values);
                        Ok(())
                    },
                }
            } ),* ]
        }
    };
    (@local chain) => { false };
    (@local local) => { true };
}

host_functions! {
    /// The remainder of the last answer of this action that is not a
    /// database's, from `offset`, by the destination rule
    /// (`doc/consensus/host-api.md`, section 1); returns its full size.
    chain fn get_result = "getResult" (dest: u32, dest_size: i32, offset: u32) -> i64;
    chain fn write_console = "writeConsole" (text: Span) -> ();
    /// Never returns to wasm: the implementation fails with the bytes.
    chain fn abort_message = "abortMessage" (text: Span) -> ();
    chain fn clock_time_get = "clockTimeGet" (id: u32, time: Ptr<u64>) -> i32;
    chain fn get_random = "getRandom" (dest: Span) -> ();
    chain fn set_max_cpu_time = "setMaxCpuTime" (nanoseconds: u64) -> ();
    /// Calls another service (or this one): the three words and the
    /// arguments, no envelope. The callee starts with the caller's
    /// remaining stack minus
    /// [`STACK_USAGE_FOR_CALL`](crate::engine::STACK_USAGE_FOR_CALL).
    /// Returns the size of the return value, written by the destination
    /// rule.
    chain fn call = "call" (sender: u64, service: u64, method: u64, args: Span, flags: u64, dest: u32, dest_size: i32) -> i64;
    chain fn set_retval = "setRetval" (data: Span) -> ();
    chain fn kv_open = "kvOpen" (db: u32, prefix: Span, mode: u32) -> u32;
    chain fn kv_open_at = "kvOpenAt" (handle: u32, prefix: Span, mode: u32) -> u32;
    chain fn kv_close = "kvClose" (handle: u32) -> ();
    chain fn export_handles = "exportHandles" (data: Span) -> ();
    chain fn import_handles = "importHandles" (dest: u32, dest_size: i32) -> i64;
    /// Returns the size of the value that was there, -1 for no row, -2
    /// where the node cannot say. `flags`: 0 any, 1 insert only, 2 update
    /// only.
    chain fn kv_put = "kvPut" (handle: u32, key: Span, value: Span, flags: u32) -> i64;
    chain fn kv_remove = "kvRemove" (handle: u32, key: Span) -> ();
    /// Removes the rows a scan of the same range and flags returns, at
    /// most `max_rows`; returns `(more << 32) | removed`.
    chain fn kv_remove_range = "kvRemoveRange" (handle: u32, lower: Span, upper: Span, flags: u32, max_rows: u32) -> i64;
    /// The row's full value size, -1 for no row; the value from `offset`
    /// by the destination rule.
    chain fn kv_get = "kvGet" (handle: u32, key: Span, dest: u32, dest_size: i32, offset: u32) -> i64;
    /// The rows of a range as one packed `ScanResult`, by the destination
    /// rule.
    chain fn kv_scan = "kvScan" (handle: u32, lower: Span, upper: Span, flags: u32, dest: u32, dest_size: i32, max_rows: u32, max_value: u32) -> i64;
    /// The storage use of the execution, by the destination rule.
    chain fn kv_get_storage_usage = "kvGetStorageUsage" (dest: u32, dest_size: i32) -> i64;
    /// Commits to `key` and the value, which the node hashes; a `value_len`
    /// of `u32::MAX` takes the key out, and `value` is not read.
    chain fn merkle_set = "merkleSet" (key: Span, value: u32, value_len: u32) -> ();
    /// Appends a merkle event of `emitter`; returns its place in the block.
    chain fn merkle_event = "merkleEvent" (emitter: u64, key: Span, value: Span) -> u32;
    /// How many times this transaction called `merkleSet`.
    chain fn merkle_count = "merkleCount" () -> u32;
    /// For a query: the proof that `key` has the value (a `value_len` of
    /// `u32::MAX`: has none) under the head's `merkleRoot`, by the
    /// destination rule: the event root beside it (20 bytes), then the proof.
    chain fn merkle_prove = "merkleProve" (key: Span, value: u32, value_len: u32, dest: u32, dest_size: i32) -> i64;
    chain fn checkout_subjective = "checkoutSubjective" () -> ();
    chain fn commit_subjective = "commitSubjective" () -> bool;
    chain fn abort_subjective = "abortSubjective" () -> ();
    chain fn socket_open = "socketOpen" (args: Span) -> i32;
    chain fn socket_send = "socketSend" (fd: i32, message: Span, flags: u32) -> i32;
    chain fn socket_set_flags = "socketSetFlags" (fd: i32, mask: u32, value: u32) -> i32;
    chain fn read_file = "readFile" (path: Span, dest: u32, dest_size: i32) -> i64;
    chain fn emit_event = "emitEvent" (kind: u32, event: Span) -> ();
    /// The SHA-256 of `data`, written to the 32 bytes at `out`. A function
    /// of its input alone: the same in every kind of run, and no state is
    /// kept between calls (the whole input is given in one call).
    chain fn sha256 = "sha256" (data: Span, out: Ptr<[u8; 32]>) -> ();
    /// An index request (`psinode-native/INDEX-THREADS.md`): the event
    /// `key` -> `value` (`flags` bit 0: a tombstone, no value) for the
    /// index service `service` on index thread `thread`, with the stated
    /// `gas`. Returns the event's number in the block.
    chain fn index_event = "indexEvent" (gas: u64, thread: u32, service: u64, key: Span, value: Span, flags: u32) -> u32;
    /// In a transaction: the sum of the gas stated in the index requests
    /// the transaction has made so far (those to the thread of the
    /// services that cannot fail state none). For the service that bills
    /// it, where it reads the transaction's CPU time.
    chain fn index_gas_stated = "indexGasStated" () -> u64;
    /// A number no other call returns, for the life of the chain: the
    /// time in seconds of the block being produced (bits 63..32), the database root the caller
    /// writes to (bits 31..24: 0 the main state, `t` on index thread
    /// `t`, the number of its `events` database) and how many calls that root has made in the block before
    /// this one (bits 23..0). In a transaction and on an index thread.
    chain fn get_sequence = "getSequence" () -> u64;
    /// The accounts the execution has called so far in its own run mode,
    /// 8 bytes each, the lowest number first, by the destination rule
    /// (`doc/consensus/service-count.md`). For a privileged service.
    chain fn get_called_services = "getCalledServices" (dest: u32, dest_size: i32) -> i64;
    local fn file_append = "fileAppend" (name: Span, data: Span) -> i32;
    local fn file_commit = "fileCommit" (pending: Span, name: Span) -> i32;
    local fn file_remove = "fileRemove" (name: Span, pending: u32) -> i32;
    /// The file's size, -1 for no file.
    local fn file_size = "fileSize" (name: Span, pending: u32) -> i64;
    /// The file's bytes from `offset`, by the destination rule, at most
    /// `MAX_FILE_READ` a call; -1 for no file.
    local fn file_read = "fileRead" (name: Span, offset: u64, dest: u32, dest_size: i32) -> i64;
    local fn socket_subscribe = "socketSubscribe" (fd: i32, subscription: Span) -> i32;
    local fn events_region = "eventsRegion" (region: Span) -> u32;
    local fn events_wait = "eventsWait" (region: Span, consumed: u32) -> u32;
    /// The node's vault (`psinode/VAULT.md`): a packed request; the packed
    /// reply is the call's result, and its size is returned.
    local fn vault = "vault" (request: Span) -> u32;
}

/// The host functions of `T` as an engine registers them, after checking
/// that they are exactly the table admission checks imports against:
/// `psizam::admission::HOST_FUNCTIONS` then `LOCAL_HOST_FUNCTIONS`, same
/// names, same order, same signatures.
pub fn host_imports<T: Host>() -> Result<Vec<Import<T>>, String> {
    let imports = all_imports::<T>();
    let table = crate::admission::HOST_FUNCTIONS
        .iter()
        .map(|f| (f, false))
        .chain(
            crate::admission::LOCAL_HOST_FUNCTIONS
                .iter()
                .map(|f| (f, true)),
        );
    let mut count = 0;
    for (index, (function, local)) in table.enumerate() {
        count += 1;
        let Some(import) = imports.get(index) else {
            return Err(format!(
                "the engine does not register the host function {}",
                function.name
            ));
        };
        if function.module != "env" || import.name != function.name || import.local != local {
            return Err(format!(
                "the engine registers {} where the admission table has {}",
                import.name, function.name
            ));
        }
        if import.params != function.params || import.results != function.results {
            return Err(format!(
                "the engine's signature of the host function {} is not the admission table's",
                function.name
            ));
        }
    }
    if imports.len() != count {
        return Err(format!(
            "the engine registers {} host functions; the admission table has {count}",
            imports.len()
        ));
    }
    Ok(imports)
}
