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
    /// no, which a chain starts with, anything else yes. psitest-rs only.
    pub fn testerCutRuns(chain_handle: u32, on: u32);

    /// The chain's vault (the node vault of a node-local service's
    /// `vault` call). A new chain has none. Mode 1 makes it and unlocks it
    /// with the tester's fixed secret; mode 2 locks it. psitest-rs only.
    pub fn testerVault(chain_handle: u32, mode: u32);
    /// A typed secret of the chain's vault, under its whole label
    /// (`<service>.<name>`), on a vault unlocked with `testerVault`. An
    /// empty value takes it away. psitest-rs only.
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
