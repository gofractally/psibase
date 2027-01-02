//! Raw native functions for tests to use
//!
//! Native functions give tests the ability to execute shell commands,
//! read files, create block chains, push transactions to those chains,
//! and control block production on those chains.
//!
//! This is the set of raw native functions (wasm imports) exposed by `psitest`.
//! They are available for test cases to use directly, but we recommend using
//! [Wrapped Native Functions](crate::tester) instead.

// (The tester gives this one as `env.testerExecute`. The module is named:
// a wasi target does not link an import that has none.)
#[link(wasm_import_module = "env")]
extern "C" {
    /// Execute a shell command
    ///
    /// Returns the process exit code
    pub fn testerExecute(command: *const u8, command_size: usize) -> i32;
}

#[link(wasm_import_module = "psibase")]
extern "C" {
    /// Create a new chain and make it active for database native functions.
    ///
    /// Returns a chain handle
    pub fn createChain(hot_bytes: u64, warm_bytes: u64, cool_bytes: u64, cold_bytes: u64) -> u32;

    /// Clones a chain. Should only be used for temporary chains.
    pub fn cloneChain(chain_id: u32) -> u32;

    /// Destroy chain
    ///
    /// This destroys the chain and deletes its database from the filesystem.
    pub fn destroyChain(chain_handle: u32);

    /// Finish a block
    ///
    /// This does nothing if a block isn't currently being produced.
    pub fn finishBlock(chain_handle: u32);

    /// Push a block given as the row a block log stores it in
    ///
    /// The row (`kvGetRaw` of `DbId::BlockLog` on a chain) is refused
    /// unless it is exactly a stored block and the block follows the
    /// chain's head; the block is run and becomes the head. The block's
    /// id, 32 bytes, is read with `getResult`; returns its size.
    pub fn pushStoredBlock(chain_handle: u32, row: *const u8, row_len: u32) -> u32;

    /// What names the state delta of the block `id` (32 bytes), from the
    /// block's entry in the chain's fork database: the packed
    /// `StateDeltaRef`, 40 bytes, read with `getResult`; returns its
    /// size, or `0xffffffff` if the entry names none.
    pub fn getDeltaRef(chain_handle: u32, id: *const u8) -> u32;

    /// Makes what the test wrote in the chain's state while no block was
    /// being built the head's state: the chain's next block starts on it.
    /// (Not committed, what was written is gone when the next block
    /// starts.)
    pub fn commitState(chain_handle: u32);

    /// `commitState`, and the packed `StateDeltaRef` at `reference`
    /// (`len` exactly 40) is written to the head's entry as what names
    /// the head's state delta.
    pub fn commitStateWithDelta(chain_handle: u32, reference: *const u8, len: u32);

    /// Called before a chain is opened at `path`: if the program does
    /// not end with success (its start function returning, or
    /// `proc_exit(0)`), then once every chain is closed a path that was
    /// not there is removed with all in it, and from one that was there
    /// every entry that was not in it is removed. Several paths may be
    /// asked for.
    pub fn removeOnFailure(path: *const u8, path_len: u32);

    /// The events (gofractally/psibase#2311) of the blocks finished since
    /// the last call: a packed `Vec<EmittedEvent>`, read with `getResult`.
    pub fn takeEvents(chain_handle: u32) -> u32;

    /// Push a transaction
    ///
    /// `chain_handle` identifies the chain to push to. `transaction/transaction_size`
    /// contains a PSSZ-packed [`SignedTransaction`](crate::SignedTransaction).
    ///
    /// Stores the transaction trace into result and returns the result size
    pub fn pushTransaction(
        chain_handle: u32,
        transaction: *const u8,
        transaction_size: usize,
    ) -> u32;

    /// Start a new block
    ///
    /// Starts a new block at `time_seconds` (seconds since 1970, 32
    /// unsigned bits: gofractally/psibase#2581). If it is 0, then starts
    /// a new block 1 second after the most recent.
    pub fn startBlock(
        chain_handle: u32,
        time_seconds: u32,
        producer: u64,
        term: u32,
        commit_num: u32,
    );

    /// Runs an action
    ///
    /// Stores the transaction trace into result and returns the result size
    pub fn runAction(
        chain_index: u32,
        mode: crate::RunMode,
        head: bool,
        args_packed: *const u8,
        args_packed_size: usize,
    ) -> u32;

    /// Runs an HttpRequest and returns a socket
    pub fn httpRequest(
        chain_handle: u32,
        request_packed: *const u8,
        request_packed_size: usize,
    ) -> i32;

    /// Runs an HttpRequest against the state as of block `block_num`
    /// exactly, and returns a socket; -1 for a block the chain does not
    /// keep the state of.
    pub fn httpRequestAt(
        chain_handle: u32,
        block_num: u32,
        request_packed: *const u8,
        request_packed_size: usize,
    ) -> i32;

    /// Reads a message from a socket
    pub fn socketRecv(fd: i32, size: *mut u32) -> u32;
}

#[cfg(target_family = "wasm")]
#[link(wasm_import_module = "psibase")]
extern "C" {
    pub fn getResult(dest: *mut u8, dest_size: u32, offset: u32) -> u32;
    pub fn getKey(dest: *mut u8, dest_size: u32) -> u32;
    pub fn abortMessage(message: *const u8, len: u32) -> !;
    pub fn kvGet(chain_handle: u32, db: crate::DbId, key: *const u8, key_len: u32) -> u32;
    pub fn kvGreaterEqual(
        chain_handle: u32,
        db: crate::DbId,
        key: *const u8,
        key_len: u32,
        match_key_size: u32,
    ) -> u32;
    pub fn kvLessThan(
        chain_handle: u32,
        db: crate::DbId,
        key: *const u8,
        key_len: u32,
        match_key_size: u32,
    ) -> u32;
    pub fn kvMax(chain_handle: u32, db: crate::DbId, key: *const u8, key_len: u32) -> u32;
    pub fn kvPut(
        chain_handle: u32,
        db: crate::DbId,
        key: *const u8,
        key_len: u32,
        value: *const u8,
        value_len: u32,
    );
    pub fn kvRemove(chain_handle: u32, db: crate::DbId, key: *const u8, key_len: u32);

    /// Whether a limit that a service arms for a run of the chain (the
    /// host function `setMaxCpuTime`: the default run limit of `transact`,
    /// a billing service's) ends the run, as on a node that produces: 0
    /// no, which a chain starts with, anything else yes. psitestr only.
    pub fn testerCutRuns(chain_handle: u32, on: u32);

    /// The chain's vault (the node vault of a node-local service's
    /// `vault` call). A new chain has none. Mode 1 makes it and unlocks it
    /// with the tester's fixed secret; mode 2 locks it. psitestr only.
    pub fn testerVault(chain_handle: u32, mode: u32);
    /// A typed secret of the chain's vault, under its whole label
    /// (`<service>.<name>`), on a vault unlocked with `testerVault`. An
    /// empty value takes it away. psitestr only.
    pub fn testerVaultSecret(
        chain_handle: u32,
        label: *const u8,
        label_len: u32,
        value: *const u8,
        value_len: u32,
    );

    pub fn checkoutSubjective(chain_handle: u32);
    pub fn commitSubjective(chain_handle: u32) -> bool;
    pub fn abortSubjective(chain_handle: u32);
}

thread_local! {
    static SELECTED_CHAIN: std::cell::Cell<Option<u32>> = std::cell::Cell::new(None);
    pub(crate) static KEY_PREFIX_LEN: std::cell::Cell<u32> = std::cell::Cell::new(0);
}

pub fn get_selected_chain() -> u32 {
    SELECTED_CHAIN.with(|c| c.get().unwrap())
}

/// Select chain for database native functions
///
/// After you call `tester_select_chain_for_db`, the following functions will use
/// this chain's database:
///
/// * [`raw::kvGet`](crate::native_raw::kvGet)
/// * [`raw::kvGreaterEqual`](crate::native_raw::kvGreaterEqual)
/// * [`raw::kvLessThan`](crate::native_raw::kvLessThan)
/// * [`raw::kvMax`](crate::native_raw::kvMax)
pub fn tester_select_chain_for_db(chain_handle: u32) {
    SELECTED_CHAIN.with(|c| c.set(Some(chain_handle)));
}

pub fn tester_clear_chain_for_db(chain_handle: u32) {
    SELECTED_CHAIN.with(|c| {
        if let Some(current) = c.get() {
            if chain_handle == current {
                c.set(None)
            }
        }
    });
}

#[cfg(target_family = "wasm")]
#[allow(non_snake_case)]
pub mod polyfill {
    use crate::native_raw::{KvHandle, KvMode};
    use crate::tester_raw;
    use crate::tester_raw::get_selected_chain;
    use crate::DbId;

    struct KvBucket {
        chain_handle: u32,
        db: DbId,
        prefix: Vec<u8>,
        _mode: KvMode,
    }
    impl KvBucket {
        unsafe fn new<'a>(
            chain_handle: u32,
            db: DbId,
            prefix: Vec<u8>,
            mode: KvMode,
        ) -> &'a mut KvBucket {
            let ptr = std::alloc::alloc(std::alloc::Layout::new::<KvBucket>()) as *mut KvBucket;
            assert!(!ptr.is_null());
            ptr.write(KvBucket {
                chain_handle,
                db,
                prefix,
                _mode: mode,
            });
            &mut *ptr
        }
        unsafe fn key(&self, key: *const u8, len: u32) -> Vec<u8> {
            let mut result = Vec::with_capacity(self.prefix.len() + len as usize);
            result.extend_from_slice(&self.prefix);
            result.extend_from_slice(std::slice::from_raw_parts(key, len as usize));
            return result;
        }
        unsafe fn handle(&self) -> KvHandle {
            KvHandle(self as *const KvBucket as usize as u32)
        }
        unsafe fn from_handle<'a>(handle: KvHandle) -> &'a mut KvBucket {
            &mut *(handle.0 as usize as *mut KvBucket)
        }
    }

    pub(crate) unsafe fn open_in_chain(
        chain_handle: u32,
        db: DbId,
        prefix: Vec<u8>,
        mode: KvMode,
    ) -> KvHandle {
        KvBucket::new(chain_handle, db, prefix, mode).handle()
    }

    pub unsafe fn kvOpen(db: DbId, prefix: *const u8, len: u32, mode: KvMode) -> KvHandle {
        KvBucket::new(
            get_selected_chain(),
            db,
            std::slice::from_raw_parts(prefix, len as usize).to_owned(),
            mode,
        )
        .handle()
    }

    pub unsafe fn kvOpenAt(
        handle: KvHandle,
        prefix: *const u8,
        len: u32,
        mode: KvMode,
    ) -> KvHandle {
        let src = KvBucket::from_handle(handle);
        KvBucket::new(src.chain_handle, src.db, src.key(prefix, len), mode).handle()
    }

    pub unsafe fn kvClose(handle: KvHandle) {
        let ptr = KvBucket::from_handle(handle) as *mut KvBucket;
        ptr.drop_in_place();
        std::alloc::dealloc(ptr as *mut u8, std::alloc::Layout::new::<KvBucket>());
    }

    /// The last result of the tester's own module: `size` bytes of it.
    unsafe fn result(size: u32) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(size as usize);
        if size > 0 {
            let actual = tester_raw::getResult(bytes.as_mut_ptr(), size, 0);
            bytes.set_len(size.min(actual) as usize);
        }
        bytes
    }

    /// The key the tester's last search found, whole.
    unsafe fn found_key() -> Vec<u8> {
        let size = tester_raw::getKey(std::ptr::null_mut(), 0);
        let mut key = Vec::with_capacity(size as usize);
        if size > 0 {
            tester_raw::getKey(key.as_mut_ptr(), size);
            key.set_len(size as usize);
        }
        key
    }

    /// The destination rule (`doc/consensus/host-api.md`, section 1) for
    /// an answer of `bytes`, `count` of which are to be written: into the
    /// caller's buffer and `full` returned, or through `psibase_alloc`
    /// and `(full << 32) | ptr` returned.
    unsafe fn deliver(bytes: &[u8], full: usize, dest: *mut u8, dest_size: i32) -> i64 {
        if dest_size > 0 {
            let count = bytes.len().min(dest_size as usize);
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), dest, count);
            return full as i64;
        }
        assert!(dest.is_null(), "the alloc form takes no destination");
        let cap = if dest_size == 0 {
            usize::MAX
        } else {
            dest_size.unsigned_abs() as usize
        };
        let count = bytes.len().min(cap);
        if count == 0 {
            return (full as i64) << 32;
        }
        let ptr = crate::native::psibase_alloc(count as u32);
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, count);
        ((full as i64) << 32) | (ptr as usize as i64)
    }

    /// The room a destination gives: `None` for no limit.
    fn room(dest_size: i32) -> Option<usize> {
        (dest_size != 0).then_some(dest_size.unsigned_abs() as usize)
    }

    pub unsafe fn kvGet(
        db: KvHandle,
        key: *const u8,
        key_len: u32,
        dest: *mut u8,
        dest_size: i32,
        offset: u32,
    ) -> i64 {
        let bucket = KvBucket::from_handle(db);
        let full_key = bucket.key(key, key_len);
        let size = tester_raw::kvGet(
            bucket.chain_handle,
            bucket.db,
            full_key.as_ptr(),
            full_key.len() as u32,
        );
        if size == u32::MAX {
            return -1;
        }
        let value = result(size);
        let from = (offset as usize).min(value.len());
        let answer = deliver(&value[from..], value.len(), dest, dest_size);
        if dest_size > 0 {
            answer
        } else if from == value.len() {
            // Nothing copied: no pointer
            (value.len() as i64) << 32
        } else {
            answer
        }
    }

    /// The rows a scan or a range removal goes over: `[lower, upper)` of
    /// the handle, by the flags, one search of the tester at a time. `row`
    /// is given each row's key (without the handle's prefix) and value
    /// and says whether to go on.
    unsafe fn walk(
        bucket: &KvBucket,
        lower: &[u8],
        upper: &[u8],
        flags: u32,
        mut row: impl FnMut(&[u8], Vec<u8>) -> bool,
    ) {
        use crate::native_raw::{SCAN_LOWER_EXCLUDED, SCAN_REVERSE, SCAN_UPPER_INCLUDED};
        assert!(flags & !7 == 0, "kvScan: unknown flags");
        let prefix = bucket.prefix.len();
        // The flags, by one zero byte on the node's own copy of a bound
        let mut low = [&bucket.prefix[..], lower].concat();
        if flags & SCAN_LOWER_EXCLUDED != 0 {
            low.push(0);
        }
        let mut high = if upper.is_empty() {
            // The end of the handle's own keys (empty: the end of all)
            crate::native::prefix_end(&bucket.prefix)
        } else {
            let mut high = [&bucket.prefix[..], upper].concat();
            if flags & SCAN_UPPER_INCLUDED != 0 {
                high.push(0);
            }
            high
        };
        let unbounded = high.is_empty();
        loop {
            if !unbounded && low >= high {
                return;
            }
            let size = if flags & SCAN_REVERSE == 0 {
                tester_raw::kvGreaterEqual(
                    bucket.chain_handle,
                    bucket.db,
                    low.as_ptr(),
                    low.len() as u32,
                    0,
                )
            } else if high.is_empty() {
                tester_raw::kvMax(bucket.chain_handle, bucket.db, low.as_ptr(), 0)
            } else {
                tester_raw::kvLessThan(
                    bucket.chain_handle,
                    bucket.db,
                    high.as_ptr(),
                    high.len() as u32,
                    0,
                )
            };
            if size == u32::MAX {
                return;
            }
            let value = result(size);
            let key = found_key();
            if flags & SCAN_REVERSE == 0 {
                if !unbounded && key >= high {
                    return;
                }
            } else if key < low {
                return;
            }
            if !row(&key[prefix..], value) {
                return;
            }
            if flags & SCAN_REVERSE == 0 {
                low = key;
                low.push(0);
            } else {
                // Never empty: a key in the range is not below `low`, and
                // the walk ends when the two meet
                high = key;
                if high.is_empty() {
                    return;
                }
            }
        }
    }

    pub unsafe fn kvScan(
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
    ) -> i64 {
        use psio::pssz::BoundedList;
        assert!(max_rows != 0, "kvScan: maxRows is 0");
        let room = room(dest_size);
        assert!(
            room.map_or(true, |room| room >= crate::SCAN_RESULT_FIXED),
            "kvScan: no room for a result"
        );
        let max_rows = (max_rows as usize).min(crate::MAX_SCAN_ROWS);
        let bucket = KvBucket::from_handle(db);
        let mut found = crate::ScanResult::default();
        let mut size = crate::SCAN_RESULT_FIXED;
        walk(
            bucket,
            std::slice::from_raw_parts(lower, lower_len as usize),
            std::slice::from_raw_parts(upper, upper_len as usize),
            flags,
            |key, mut value| {
                let copied = value.len().min(max_value as usize);
                let with =
                    size + crate::scan_row_size(key.len(), (max_value != 0).then_some(copied));
                if room.is_some_and(|room| with > room) {
                    found.more = true;
                    found.need = with as u32;
                    return false;
                }
                size = with;
                found.value_sizes.0.push(value.len() as u32);
                found.keys.0.push(BoundedList(key.to_vec()));
                if max_value != 0 {
                    value.truncate(copied);
                    found.values.0.push(BoundedList(value));
                }
                found.more = found.keys.0.len() == max_rows;
                !found.more
            },
        );
        let packed = psio::to_pssz(&found);
        debug_assert_eq!(packed.len(), size);
        deliver(&packed, packed.len(), dest, dest_size)
    }

    pub unsafe fn kvRemoveRange(
        db: KvHandle,
        lower: *const u8,
        lower_len: u32,
        upper: *const u8,
        upper_len: u32,
        flags: u32,
        max_rows: u32,
    ) -> i64 {
        assert!(max_rows != 0, "kvRemoveRange: maxRows is 0");
        let max_rows = max_rows.min(1024) as usize;
        let bucket = KvBucket::from_handle(db);
        let mut keys: Vec<Vec<u8>> = Vec::new();
        let mut more = false;
        walk(
            bucket,
            std::slice::from_raw_parts(lower, lower_len as usize),
            std::slice::from_raw_parts(upper, upper_len as usize),
            flags,
            |key, _| {
                keys.push(key.to_vec());
                more = keys.len() == max_rows;
                !more
            },
        );
        for key in &keys {
            let full_key = [&bucket.prefix[..], key].concat();
            tester_raw::kvRemove(
                bucket.chain_handle,
                bucket.db,
                full_key.as_ptr(),
                full_key.len() as u32,
            );
        }
        ((more as i64) << 32) | keys.len() as i64
    }

    pub unsafe fn kvPut(
        db: KvHandle,
        key: *const u8,
        key_len: u32,
        value: *const u8,
        value_len: u32,
        flags: u32,
    ) -> i64 {
        assert!(flags <= 2, "kvPut: unknown flags");
        let bucket = KvBucket::from_handle(db);
        let full_key = bucket.key(key, key_len);
        let was = tester_raw::kvGet(
            bucket.chain_handle,
            bucket.db,
            full_key.as_ptr(),
            full_key.len() as u32,
        );
        let was = if was == u32::MAX { -1 } else { was as i64 };
        let write = match flags {
            crate::native_raw::PUT_INSERT_ONLY => was < 0,
            crate::native_raw::PUT_UPDATE_ONLY => was >= 0,
            _ => true,
        };
        if write {
            tester_raw::kvPut(
                bucket.chain_handle,
                bucket.db,
                full_key.as_ptr(),
                full_key.len() as u32,
                value,
                value_len,
            );
        }
        was
    }

    pub unsafe fn kvRemove(db: KvHandle, key: *const u8, key_len: u32) {
        let bucket = KvBucket::from_handle(db);
        let full_key = bucket.key(key, key_len);
        tester_raw::kvRemove(
            bucket.chain_handle,
            bucket.db,
            full_key.as_ptr(),
            full_key.len() as u32,
        )
    }
}
