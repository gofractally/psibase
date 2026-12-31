//! Wrapped native functions for tests to use
//!
//! Native functions give tests the ability to execute shell commands,
//! read files, create block chains, push transactions to those chains,
//! and control block production on those chains.
//!
//! These functions and types wrap the [Raw Native Functions](crate::tester_raw).

#![cfg_attr(not(target_family = "wasm"), allow(unused_imports, dead_code))]

#[cfg(target_family = "wasm")]
use crate::code_store::CodeStore;
use crate::{
    self as psibase, account, actions::login_action, create_boot_transactions, fetch_packages,
    services, status_key, tester_raw, AccountNumber, Action, ActionFormatter, BlockTime, Caller,
    Checksum256, CodeByHashRow, CodeRow, DbId, DirectoryRegistry, Error, EssentialServices,
    HostConfigRow, HttpBody, HttpHeader, HttpReply, HttpRequest, JointRegistry, KvHandle, KvMode,
    PackageOpFull, PackageRegistry, RunMode, SchemaFetcher, SchemaMap, Seconds, SequenceMemory,
    ServiceSchema, ServiceWrapper, SignedTransaction, StatusRow, Table, TableRecord, Tapos,
    TimePointSec, Transaction, TransactionBuilder, TransactionTrace,
};
#[cfg(target_family = "wasm")]
use crate::{MicroSeconds, PackageList};

/// Where this test run keeps the code of modules between runs: the folder
/// `cargo psibase test` names. No other program is handed one.
#[cfg(target_family = "wasm")]
fn code_store() -> Option<CodeStore> {
    std::env::var_os("CARGO_PSIBASE_CODE_STORE").map(|folder| CodeStore::new(folder.into()))
}

/// The last result of the tester's own module (`tester_raw`), which keeps
/// the forms it had: `size` bytes of it.
fn get_result_bytes(size: u32) -> Vec<u8> {
    // Written only where the tester's module exists.
    #[cfg_attr(not(target_family = "wasm"), allow(unused_mut))]
    let mut result = Vec::with_capacity(size as usize);
    if size > 0 {
        #[cfg(target_family = "wasm")]
        unsafe {
            let actual_size = tester_raw::getResult(result.as_mut_ptr(), size, 0);
            result.set_len(std::cmp::min(size, actual_size) as usize);
        }
        #[cfg(not(target_family = "wasm"))]
        unreachable!("the tester's module is a wasm import");
    }
    result
}

fn get_optional_result_bytes(size: u32) -> Option<Vec<u8>> {
    (size < u32::MAX).then(|| get_result_bytes(size))
}
use anyhow::anyhow;
use async_trait::async_trait;
use chrono::Utc;

use futures::executor::block_on;
use psibase_macros::account_raw;
use serde::{de::DeserializeOwned, Deserialize};
use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

/// Execute a shell command
///
/// Returns the process exit code
pub fn execute(command: &str) -> i32 {
    unsafe { tester_raw::testerExecute(command.as_ptr(), command.len()) }
}

/// Asks the tester to remove what the program makes at `path` if the
/// program does not end with success: called before a chain is opened
/// there. A path that was not there is removed with all in it; from one
/// that was there, every entry that was not in it. Several paths may be
/// asked for.
pub fn remove_on_failure(path: &str) {
    unsafe { tester_raw::removeOnFailure(path.as_ptr(), path.len() as u32) }
}

/// Block chain under test
#[derive(Debug)]
pub struct Chain {
    chain_handle: u32,
    status: RefCell<Option<StatusRow>>,
    producing: Cell<bool>,
    is_auto_block_start: bool,
    public: bool,
    /// The last sequence signed on this chain for each account
    /// ([Chain::next_sequence]).
    sequences: RefCell<SequenceMemory>,
}

pub const PRODUCER_ACCOUNT: AccountNumber = AccountNumber::new(account_raw!("prod"));

impl Default for Chain {
    fn default() -> Self {
        Self::new()
    }
}

thread_local! {
    static NUM_PUBLIC_CHAINS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

impl Drop for Chain {
    fn drop(&mut self) {
        unsafe { tester_raw::destroyChain(self.chain_handle) }
        if self.public {
            NUM_PUBLIC_CHAINS.with(|cell| {
                cell.set(cell.get() - 1);
            })
        }
        tester_raw::tester_clear_chain_for_db(self.chain_handle)
    }
}

// Following are stub functions for the linter (running in a non-wasm environment)
// can see that these functions exist; otherwise, tests show linter errors for valid calls.
#[cfg(not(target_family = "wasm"))]
impl Chain {
    pub fn cut_runs(&self, _on: bool) {
        unimplemented!();
    }
    pub fn unlock_vault(&self) {
        unimplemented!();
    }
    pub fn set_vault_secret(&self, _label: &str, _value: &[u8]) {
        unimplemented!();
    }
    pub fn lock_vault(&self) {
        unimplemented!();
    }
    pub fn new() -> Chain {
        unimplemented!();
    }
    pub fn fork(&self) -> Chain {
        unimplemented!();
    }
    pub fn push(&self, _transaction: &SignedTransaction) -> TransactionTrace {
        unimplemented!();
    }
    pub fn start_block(&self) {
        unimplemented!();
    }
    fn claim_gas_record(&self) -> crate::claim_gas::Record {
        unimplemented!();
    }
}

#[cfg(target_family = "wasm")]
impl Chain {
    /// Whether this chain ends a run at the limit a service armed for it,
    /// as a node that produces does (`transaction timed out`): the
    /// default run limit of `transact`, 200 ms unless the chain set
    /// another, and the limit of a billing service.
    ///
    /// A NEW CHAIN ENDS NO RUN AT SUCH A LIMIT. The limit is on the
    /// clock, so with it a test would fail whenever its machine is busy
    /// enough. A test of the cut itself asks for it, for its own chain
    /// (a fork starts without it), and is then on the clock by its own
    /// choice. psitestr only.
    pub fn cut_runs(&self, on: bool) {
        unsafe { tester_raw::testerCutRuns(self.chain_handle, on as u32) }
    }

    /// Makes this chain's node vault (the first time) and unlocks it
    /// with the tester's fixed secret, so that a node-local service that
    /// keeps its keys in the vault can be tested. A new chain has no
    /// vault, as a node nobody signed in to. psitestr only.
    pub fn unlock_vault(&self) {
        unsafe { tester_raw::testerVault(self.chain_handle, 1) }
    }

    /// Sets a typed secret of this chain's node vault (what an admin sets
    /// on a node), under its whole label, `<service>.<name>`; an empty
    /// value takes it away. The vault is one `unlock_vault` made.
    /// psitestr only.
    pub fn set_vault_secret(&self, label: &str, value: &[u8]) {
        unsafe {
            tester_raw::testerVaultSecret(
                self.chain_handle,
                label.as_ptr(),
                label.len() as u32,
                value.as_ptr(),
                value.len() as u32,
            )
        }
    }

    /// Locks this chain's node vault. psitestr only.
    pub fn lock_vault(&self) {
        unsafe { tester_raw::testerVault(self.chain_handle, 2) }
    }

    /// Create a new chain and make it active for database native functions.
    ///
    /// Shortcut for `Tester::create(1 << 27, 1 << 27, 1 << 27, 1 << 27)`
    pub fn new() -> Chain {
        Self::create(1 << 27, 1 << 27, 1 << 27, 1 << 27)
    }

    fn make_test_chain_prototype() -> Chain {
        let result = Chain::create_impl(1 << 27, 1 << 27, 1 << 27, 1 << 27, false);
        // A package under test may also belong to TestDefault. Select its local
        // build during boot; installing the same version afterward is a no-op.
        result
            .boot_with(&Self::test_registry(), &["TestDefault".to_string()])
            .unwrap();
        result
    }

    /// Returns a booted chain with TestDefault installed
    pub fn test_chain() -> Chain {
        thread_local! {
            static PROTOTYPE: Chain = Chain::make_test_chain_prototype();
        }
        println!("TESTER CREATE");
        let mut result = PROTOTYPE.with(|proto| Chain {
            chain_handle: unsafe { tester_raw::cloneChain(proto.chain_handle) },
            status: proto.status.clone(),
            producing: proto.producing.clone(),
            is_auto_block_start: proto.is_auto_block_start,
            public: true,
            sequences: proto.sequences.clone(),
        });
        result.auto_select_chain();
        result.start_session();
        result.start_block();
        result
    }

    /// Fork a completed fixture for independent deterministic scenarios.
    ///
    /// Finishes the parent's current block, clones its committed native
    /// database, and starts a new session/block in the child. Transactions in
    /// one child never modify the parent or a sibling. Repeated children have
    /// identical chain state and time, allowing transaction-time measurements
    /// without repeatedly booting an unrelated baseline.
    pub fn fork(&self) -> Chain {
        if self.producing.get() {
            self.finish_block();
        }
        let mut result = Chain {
            chain_handle: unsafe { tester_raw::cloneChain(self.chain_handle) },
            status: self.status.clone(),
            producing: Cell::new(false),
            is_auto_block_start: self.is_auto_block_start,
            public: true,
            sequences: self.sequences.clone(),
        };
        result.auto_select_chain();
        result.start_session();
        result.start_block();
        result
    }

    /// Boot the tester chain with default services being deployed
    pub fn boot(&self) -> Result<(), Error> {
        let default_services: Vec<String> = vec!["TestDefault".to_string()];
        self.boot_with(&Self::default_registry(), &default_services[..])
    }

    pub fn test_registry() -> JointRegistry<BufReader<File>> {
        let mut registry = JointRegistry::new();
        if let Ok(local_packages) = std::env::var("CARGO_PSIBASE_PACKAGE_PATH") {
            for path in local_packages.split(':') {
                registry.push(DirectoryRegistry::new(path.into())).unwrap();
            }
        }
        registry.push(Self::default_registry()).unwrap();
        registry
    }

    pub fn default_registry() -> DirectoryRegistry {
        let psibase_data_dir = std::env::var("PSIBASE_DATADIR")
            .expect("Cannot find package directory: PSIBASE_DATADIR not defined");
        let packages_dir = Path::new(&psibase_data_dir).join("packages");
        DirectoryRegistry::new(packages_dir)
    }

    pub fn boot_with<R: PackageRegistry>(&self, reg: &R, services: &[String]) -> Result<(), Error> {
        let essential = EssentialServices::with_key(&None);
        let mut services = block_on(reg.resolve(services, false, &essential))?;
        if let Some(store) = code_store() {
            for package in &mut services {
                package.keep_code_in(store.clone());
            }
        }

        const COMPRESSION_LEVEL: u32 = 4;
        let (boot_tx, subsequent_tx) = create_boot_transactions(
            &None,
            &None,
            PRODUCER_ACCOUNT,
            false,
            TimePointSec::from_ticks(120),
            &mut services[..],
            &essential,
            COMPRESSION_LEVEL,
        )
        .unwrap();

        for trx in boot_tx {
            self.push(&trx).ok()?;
        }

        self.start_block();

        for (_, group, _) in subsequent_tx {
            for trx in group {
                self.push(&trx).ok()?;
                self.start_block();
            }
        }

        self.start_block();

        Ok(())
    }

    fn auto_select_chain(&mut self) {
        if self.public {
            let first = NUM_PUBLIC_CHAINS.with(|n| {
                let old = n.get();
                n.set(old + 1);
                old == 0
            });
            if first {
                self.select_chain()
            }
        }
    }

    /// Create a new chain and make it active for database native functions.
    ///
    /// The arguments are the file sizes in bytes for the database's
    /// various files.
    pub fn create(hot_bytes: u64, warm_bytes: u64, cool_bytes: u64, cold_bytes: u64) -> Chain {
        println!("TESTER CREATE");
        Self::create_impl(hot_bytes, warm_bytes, cool_bytes, cold_bytes, true)
    }
    fn create_impl(
        hot_bytes: u64,
        warm_bytes: u64,
        cool_bytes: u64,
        cold_bytes: u64,
        public: bool,
    ) -> Chain {
        let chain_handle =
            unsafe { tester_raw::createChain(hot_bytes, warm_bytes, cool_bytes, cold_bytes) };
        let mut result = Chain {
            chain_handle,
            status: None.into(),
            producing: false.into(),
            is_auto_block_start: true,
            public,
            sequences: Default::default(),
        };
        result.auto_select_chain();
        result.load_local_services();
        result.start_session();
        result
    }

    fn load_local_services(&mut self) {
        use crate::{CODE_TABLE, NATIVE_TABLE_PRIMARY_INDEX};
        let prefix = psio::to_key(&(CODE_TABLE, NATIVE_TABLE_PRIMARY_INDEX));
        if unsafe {
            tester_raw::kvGreaterEqual(
                self.chain_handle,
                DbId::NativeSubjective,
                prefix.as_ptr(),
                prefix.len() as u32,
                prefix.len() as u32,
            )
        } != u32::MAX
        {
            return;
        }

        let packages_root: PathBuf = std::env::var_os("PSIBASE_DATADIR")
            .expect("Cannot find local service directory")
            .into();
        let packages_dir = packages_root.join("packages");
        let registry = DirectoryRegistry::new(packages_dir);
        self.install_local_from(&registry, &["XDefault".to_string()]);
    }

    /// Installs node-local packages (and what they depend on) on this
    /// simulated node, as `psibase install --local` does on a real one:
    /// for a test of a node-local service that is not one of XDefault's.
    /// The packages are looked for where the test's own are
    /// (`CARGO_PSIBASE_PACKAGE_PATH`), then in the tester's set.
    pub fn install_local(&mut self, names: &[&str]) {
        let names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
        self.install_local_from(&Self::test_registry(), &names);
    }

    fn install_local_from<R: PackageRegistry>(&mut self, registry: &R, package_names: &[String]) {
        let packages =
            block_on(registry.resolve(package_names, true, &EssentialServices::empty())).unwrap();
        let mut requests = Vec::new();
        let mut early_requests = Vec::new();
        unsafe {
            tester_raw::checkoutSubjective(self.chain_handle);
        }
        let root_host = "\0";
        for mut package in packages {
            for (account, info, code) in package.services() {
                // A package holds the module as it was built: the row's
                // code is compressed here and its length stated.
                let code_by_hash_row = CodeByHashRow::of_module(&code, 0, 0);
                let code_hash: Checksum256 = code_by_hash_row.codeHash.clone();

                let code_row = CodeRow {
                    codeNum: *account,
                    flags: info.parse_flags(),
                    codeHash: code_hash.clone(),
                    vmType: 0,
                    vmVersion: 0,
                };
                let key = code_row.key();
                self.kv_put(DbId::NativeSubjective, &key, &code_row);
                let key = code_by_hash_row.key();
                self.kv_put(DbId::NativeSubjective, &key, &code_by_hash_row);

                if let Some(server) = &info.server {
                    let body: Vec<u8> = psio::to_ijson(&services::x_http::RegisterServerRequest {
                        service: *account,
                        server: *server,
                    })
                    .into();
                    let req = HttpRequest {
                        host: services::x_http::SERVICE.to_string() + "." + root_host,
                        method: "POST".to_string(),
                        target: "/register_server".to_string().into(),
                        contentType: "application/json".to_string(),
                        headers: vec![],
                        body: body.into(),
                    };
                    if account == &services::x_packages::SERVICE {
                        early_requests.push(req);
                    } else {
                        requests.push(req);
                    }
                }
            }

            for (account, path, file) in package.data() {
                let Some(mime_type) = mime_guess::from_path(&path).first() else {
                    panic!("Cannot determine Mime-Type for {}", path)
                };
                requests.push(HttpRequest {
                    host: account.to_string() + "." + root_host,
                    method: "PUT".to_string(),
                    target: path.into(),
                    contentType: mime_type.to_string(),
                    headers: Vec::new(),
                    body: file.into(),
                });
            }
            requests.push(HttpRequest {
                host: services::x_packages::SERVICE.to_string() + "." + root_host,
                method: "PUT".to_string(),
                target: crate::local_manifest_path(package.handle()).into(),
                contentType: "application/json".to_string(),
                headers: vec![],
                body: psio::to_ijson(&package.manifest()).into_bytes(),
            });
            requests.push(HttpRequest {
                host: services::x_packages::SERVICE.to_string() + "." + root_host,
                method: "POST".to_string(),
                target: "/postinstall".to_string().into(),
                contentType: "application/json".to_string(),
                headers: vec![],
                body: psio::to_ijson(&crate::LocalPackageInfo::from(&package)).into_bytes(),
            });
        }
        assert!(
            unsafe { tester_raw::commitSubjective(self.chain_handle) },
            "Failed to commit changes",
        );
        for request in early_requests {
            let reply = self.http(&request).unwrap();
            if reply.status != 200 {
                panic!(
                    "{} {} failed: {}",
                    request.method,
                    request.target.to_string_lossy(),
                    reply.text().unwrap()
                );
            }
        }
        for request in requests {
            let reply = self.http(&request).unwrap();
            if reply.status != 200 {
                panic!("PUT failed: {}", reply.text().unwrap());
            }
        }
    }

    fn start_session(&mut self) {
        let row = HostConfigRow {
            hostVersion: format!("psitest-{}", env!("CARGO_PKG_VERSION")),
            config: r#"{"host":{"hosts":["psibase.io"]}}"#.to_string(),
        };

        unsafe {
            tester_raw::checkoutSubjective(self.chain_handle);
        }
        self.kv_put(DbId::NativeSession, &row.key(), &row);
        assert!(
            unsafe { tester_raw::commitSubjective(self.chain_handle) },
            "Failed to commit changes",
        );
        let trace = self.run_action(
            RunMode::RPC,
            true,
            services::x_http::Wrapper::pack_from(AccountNumber::default()).startSession(),
        );
        ChainEmptyResult { trace }.get().unwrap()
    }

    /// Advance the blockchain time by `time` and start a new block.
    ///
    /// A block's time is a whole number of seconds
    /// (gofractally/psibase#2580, #2581): a `time` with a part of a
    /// second is refused, not rounded. If no current block exists, the
    /// time is counted from 1970.
    pub fn start_block_after(&self, time: MicroSeconds) {
        // Scope the immutable borrow to ensure it’s dropped before calling start_block_at
        let current_time = {
            let status = self.status.borrow();
            status.as_ref().map_or(0, |s| s.current.time.ticks())
        };
        assert!(
            time.ticks() % 1_000_000 == 0,
            "a block's time must be a whole number of seconds"
        );
        let at = crate::block_time_from_seconds(i64::from(current_time) + time.ticks() / 1_000_000)
            .expect("a block's time must be within 1970 to 2106");
        self.start_block_at(at);
    }

    fn push_start_block(&self, expiration: BlockTime) {
        let trx = Transaction {
            tapos: Tapos {
                expiration: crate::seconds_of(expiration),
                flags: 0,
                refBlockIndex: 0,
                claimBudget: 0,
            },
            actions: vec![
                services::transact::Wrapper::pack_from(AccountNumber::new(0)).startBlock(),
            ],
            claims: vec![],
        };
        let strx = psio::to_pssz(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: vec![],
            subjectiveData: None,
        });
        let size =
            unsafe { tester_raw::pushTransaction(self.chain_handle, strx.as_ptr(), strx.len()) };
        let trace = psio::from_pssz::<TransactionTrace>(&get_result_bytes(size)).unwrap();
        if let Some(error) = trace.error_text() {
            panic!("startBlock failed: {error}");
        }
    }

    /// Start a new block
    ///
    /// Starts a new block at `time`. If `time` is the epoch,
    /// then starts a new block 1 second after the most recent.
    pub fn start_block_at(&self, time: BlockTime) {
        let status = &mut *self.status.borrow_mut();

        let (producer, term, mut commit_num) = if let Some(status) = status {
            let producers = if let Some(next) = &status.consensus.next {
                if status.current.commitNum < next.blockNum {
                    status.consensus.current.data.producers()
                } else {
                    next.consensus.data.producers()
                }
            } else {
                status.consensus.current.data.producers()
            };
            (
                if producers.is_empty() {
                    account!("firstprod")
                } else {
                    producers[0].name
                },
                status.current.term,
                // What the block names as committed: the block before the
                // head it is built on, which is the block before the one
                // this status was read in (zero where that was a chain's
                // first). Not the cached `head`: `finish_block` moves that
                // one on, and the number a test's blocks carry must not
                // depend on whether the test finished them itself.
                crate::get_block_num(&status.current.previous),
            )
        } else {
            (account!("firstprod"), 0, 0)
        };

        // Guarantee that there is a recent block for fillTapos to use.
        if let Some(status) = status {
            if i64::from(status.current.time.ticks()) + 1 < i64::from(time.ticks()) {
                unsafe {
                    tester_raw::startBlock(
                        self.chain_handle,
                        time.ticks() - 1,
                        producer.value,
                        term,
                        commit_num,
                    )
                }
                self.push_start_block(time);
                commit_num += 1;
            }
        }
        unsafe {
            tester_raw::startBlock(
                self.chain_handle,
                time.ticks(),
                producer.value,
                term,
                commit_num,
            )
        }
        if status.is_some() {
            self.push_start_block(BlockTime::from_ticks(time.ticks().saturating_add(1)));
        }
        *status = self
            .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
            .unwrap();
        self.producing.replace(true);
    }

    /// Start a new block
    ///
    /// Starts a new block 1 second after the most recent.
    pub fn start_block(&self) {
        self.start_block_after(MicroSeconds::from_ticks(1_000_000))
    }

    /// The UI and history events (gofractally/psibase#2311) of the blocks
    /// finished since this was last called, in the order they were
    /// emitted, each with its block: what a node would deliver, to whoever
    /// the audience of each allows. Group them by `blockNum` to get what a
    /// subscriber receives per block. The block being built is not
    /// included until it is finished.
    pub fn take_events(&self) -> Vec<EmittedEvent> {
        let size = unsafe { tester_raw::takeEvents(self.chain_handle) };
        psio::from_pssz::<Vec<EmittedEvent>>(&get_result_bytes(size)).unwrap()
    }

    /// Finish a block
    ///
    /// This does nothing if a block isn't currently being produced.
    ///
    /// The block finished is the chain's head from here on, and what a
    /// test signs for ([`Chain::signing_head`], [`Chain::fill_tapos`]) is
    /// that head. Only the head is read again: the time the next block is
    /// counted from and the number it names as committed stay what they
    /// were when the block was started, so the next block is the one it
    /// would have been had `start_block` finished this one.
    pub fn finish_block(&self) {
        unsafe { tester_raw::finishBlock(self.chain_handle) }
        self.producing.replace(false);
        if let Some(cached) = &mut *self.status.borrow_mut() {
            if let Some(now) = self
                .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
                .unwrap()
            {
                cached.head = now.head;
            }
        }
    }

    /// Pushes a block given as the row a block log stores it in: what
    /// `kv_get_bytes(DbId::BlockLog, key of the block number)` returns on
    /// a chain that has the block. The row is taken as a node takes a row
    /// of a block log (refused unless its header and every part are
    /// exactly their packing; the id is the hash of the header's bytes as
    /// they lie in the row), and the block is run on this chain's head:
    /// it must follow the head. A block being built is finished first. A
    /// row that is refused ends the test. Returns the block's id.
    pub fn push_stored_block(&self, row: &[u8]) -> Checksum256 {
        let size = unsafe {
            tester_raw::pushStoredBlock(self.chain_handle, row.as_ptr(), row.len() as u32)
        };
        self.producing.replace(false);
        get_result_bytes(size)
            .try_into()
            .expect("the id of a block is 32 bytes")
    }

    /// What names the state delta of the block `id` (what the header of
    /// the block after it carries as `previousDelta`), from the block's
    /// entry in the chain's fork database. `None` if the entry names
    /// none.
    pub fn delta_ref(&self, id: &Checksum256) -> Option<crate::StateDeltaRef> {
        let size = unsafe { tester_raw::getDeltaRef(self.chain_handle, id.as_ptr()) };
        if size == u32::MAX {
            return None;
        }
        Some(psio::from_pssz(&get_result_bytes(size)).expect("a packed StateDeltaRef"))
    }

    /// Keeps what the test wrote in the chain's state while no block was
    /// being built (`kv_put` after `finish_block`): it becomes the head's
    /// state, and the chain's next block starts on it. What is written and
    /// not kept is gone when the next block starts, which starts from the
    /// head. THE ROWS ARE WRITTEN RAW: no rule of the node holds them and
    /// nothing is counted for them, so a test can see a state no block
    /// makes.
    pub fn commit_state(&self) {
        unsafe { tester_raw::commitState(self.chain_handle) }
    }

    /// Writes what the test changed in the chain's state outside a block
    /// (`commitState`), and `reference` to the head's entry as what names
    /// the head's state delta: for a state the chain did not run a block
    /// to (a snapshot's).
    pub fn commit_state_with_delta(&self, reference: &crate::StateDeltaRef) {
        let packed = psio::to_pssz(reference);
        unsafe {
            tester_raw::commitStateWithDelta(
                self.chain_handle,
                packed.as_ptr(),
                packed.len() as u32,
            )
        }
    }

    /// By default, the TestChain will automatically advance blocks.
    /// When disabled, the the chain will only advance blocks manually.
    /// To manually advance a block, call start_block.
    pub fn set_auto_block_start(&mut self, enable: bool) {
        self.is_auto_block_start = enable;
    }

    /// Push a transaction
    ///
    /// The returned trace includes detailed information about the execution,
    /// including whether it succeeded, and the cause if it failed.
    pub fn push(&self, transaction: &SignedTransaction) -> TransactionTrace {
        if !self.producing.get() {
            self.start_block();
        }

        let transaction = psio::to_pssz(&transaction);
        let size = unsafe {
            tester_raw::pushTransaction(self.chain_handle, transaction.as_ptr(), transaction.len())
        };
        psio::from_pssz::<TransactionTrace>(&get_result_bytes(size)).unwrap()
    }

    pub fn run_action(&self, mode: RunMode, head: bool, action: Action) -> TransactionTrace {
        let packed = psio::to_pssz(&action);
        let size = unsafe {
            tester_raw::runAction(self.chain_handle, mode, head, packed.as_ptr(), packed.len())
        };
        psio::from_pssz::<TransactionTrace>(&get_result_bytes(size)).unwrap()
    }

    /// Select chain for database native functions
    ///
    /// After you call `select_chain`, the following functions will use
    /// this chain's database:
    ///
    /// * [`native_raw::kvGet`](crate::native_raw::kvGet)
    /// * [`native_raw::kvGreaterEqual`](crate::native_raw::kvGreaterEqual)
    /// * [`native_raw::kvLessThan`](crate::native_raw::kvLessThan)
    /// * [`native_raw::kvMax`](crate::native_raw::kvMax)
    pub fn select_chain(&self) {
        tester_raw::tester_select_chain_for_db(self.chain_handle)
    }

    pub fn open<R: TableRecord, T: Table<R>>(&self) -> T {
        let prefix = psio::to_key(&(T::SERVICE, T::TABLE_INDEX));
        let handle = unsafe {
            KvHandle::from_raw(polyfill::open_in_chain(
                self.chain_handle,
                R::DB,
                prefix,
                KvMode::Read,
            ))
        };
        T::from_handle(handle)
    }

    pub fn kv_get_bytes(&self, db: DbId, key: &[u8]) -> Option<Vec<u8>> {
        let size =
            unsafe { tester_raw::kvGet(self.chain_handle, db, key.as_ptr(), key.len() as u32) };
        get_optional_result_bytes(size)
    }

    pub fn kv_get<
        V: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>,
        K: psio::key::KeyPack,
    >(
        &self,
        db: DbId,
        key: &K,
    ) -> psio::pssz::PsszResult<Option<V>> {
        if let Some(v) = self.kv_get_bytes(db, &psio::to_key(key)) {
            Ok(Some(psio::from_pssz::<V>(&v)?))
        } else {
            Ok(None)
        }
    }

    /// The hash of the code `account` holds on this chain now: the 32
    /// bytes its code row names, which are the hash of the code as it is
    /// stored. `None` where the account holds no code.
    ///
    /// For a claim whose checker is not in the table of key types (a
    /// verify service of a test's own): `psibase::key_claim(&hash, data)`.
    /// A TRANSACTION'S CLAIM IS NEVER FORMED FROM THE CHECKER ACCOUNT'S
    /// NUMBER: it names the checker's code by this hash. The hash is read
    /// from the chain, as here, and never worked out from a module (the
    /// same module compressed another way is other code with another
    /// hash).
    pub fn code_hash_of(&self, account: AccountNumber) -> Option<Checksum256> {
        let code = self
            .kv_get::<CodeRow, _>(CodeRow::DB, &crate::code_key(account))
            .expect("a code row the chain wrote")?;
        (code.codeHash != Checksum256::default()).then_some(code.codeHash)
    }

    /// This chain's claim gas record as its state holds it
    /// ([`crate::ClaimGasRow`], native table 32): the pair in force, the
    /// pair before it and the block that changed it. The default record
    /// where the chain never wrote the row.
    fn claim_gas_record(&self) -> crate::claim_gas::Record {
        self.kv_get::<crate::ClaimGasRow, _>(crate::ClaimGasRow::DB, &crate::claim_gas_key())
            .expect("a claim gas row the chain wrote")
            .unwrap_or_default()
            .record()
    }

    /// THE CLAIM A TRANSACTION CARRIES FOR A PUBLIC KEY, as whoever signs
    /// reads it from this chain: the hash of the code that the default
    /// checker account of the key's type ([`crate::verifier_for`]) holds
    /// now, and the key ([`crate::key_claim`]). `key` is the DER bytes of
    /// a SubjectPublicKeyInfo.
    ///
    /// NEVER THE CHECKER ACCOUNT'S NUMBER: a claim that names the account
    /// counts for no key (doc/consensus/claims-build.md, 3.3 and 3.4). A
    /// test that signs a transaction by hand takes its claims from here.
    ///
    /// A key an auth service stored counts by the hash stored WITH it.
    /// That is this hash unless the checker's account was given other code
    /// after the key was stored; a test of that case reads the stored hash
    /// from the auth service's record and forms the claim with
    /// [`crate::key_claim`].
    ///
    /// Panics where no verify service takes the key, or the checker's
    /// account holds no code on this chain.
    #[track_caller]
    pub fn key_claim(&self, key: &[u8]) -> crate::Claim {
        let checker = crate::verifier_for(key).expect("no verify service takes this kind of key");
        let hash = self.code_hash_of(checker).unwrap_or_else(|| {
            panic!("`{checker}` holds no code on this chain: no claim is formed for its keys")
        });
        crate::key_claim(&hash, key)
    }

    /// The packed header of a finished block, as the block has it
    /// (`authCode` included if the block carries one), or nothing if the
    /// chain's block log has no such block.
    ///
    /// A test reads headers here and not from the block log itself: a
    /// row of the log is a stored block (doc/consensus/block-sections.md,
    /// section 11), not a packed `Block`, and only
    /// [`stored_header_bytes`](crate::stored_header_bytes) knows where
    /// the header lies in it. No host function of its own: the row is
    /// read with `kvGet`, so the C++ tester needs nothing new.
    pub fn block_header_bytes(&self, block_num: crate::BlockNum) -> Option<Vec<u8>> {
        let row = self.kv_get_bytes(DbId::BlockLog, &psio::to_key(&block_num))?;
        match crate::stored_header_bytes(&row) {
            Ok(header) => Some(header.to_vec()),
            Err(e) => panic!("block {block_num}: {e}"),
        }
    }

    /// The header of a finished block ([`Chain::block_header_bytes`],
    /// decoded).
    pub fn block_header(&self, block_num: crate::BlockNum) -> Option<crate::BlockHeader> {
        let bytes = self.block_header_bytes(block_num)?;
        match psio::from_pssz(&bytes) {
            Ok(header) => Some(header),
            Err(e) => panic!("block {block_num}: its header does not decode: {e}"),
        }
    }

    /// The bytes the id of a finished block is the hash of: its header
    /// packed without `authCode`
    /// ([`header_without_auth_code`](crate::header_without_auth_code)).
    /// What a light record holds for the block.
    pub fn block_header_hashed(&self, block_num: crate::BlockNum) -> Option<Vec<u8>> {
        let bytes = self.block_header_bytes(block_num)?;
        match crate::header_without_auth_code(&bytes) {
            Ok(hashed) => Some(hashed.into_owned()),
            Err(e) => panic!("block {block_num}: {e}"),
        }
    }

    /// Set a key-value pair
    ///
    /// If key already exists, then replace the existing value.
    pub fn kv_put_bytes(&mut self, db: DbId, key: &[u8], value: &[u8]) {
        unsafe {
            tester_raw::kvPut(
                self.chain_handle,
                db,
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
    pub fn kv_put<K: psio::key::KeyPack, V: psio::pssz::PsszPack<psio::Pssz>>(
        &mut self,
        db: DbId,
        key: &K,
        value: &V,
    ) {
        self.kv_put_bytes(db, &psio::to_key(key), &psio::to_pssz(value))
    }

    /// Create a new account
    ///
    /// Create a new account which authenticates using `auth-any`.
    /// Doesn't fail if the account already exists.
    /// Pass a parsed [crate::AccountName] for a hash-backed primary account.
    pub fn new_account(&self, account: impl Into<crate::AccountName>) -> Result<(), anyhow::Error> {
        let account = account.into();
        let service = services::accounts::Wrapper::push(self);
        let auth = AccountNumber::new(account_raw!("auth-any"));
        let mode = services::accounts::NewAccountMode::KeepExisting;
        match account.registration_spelling() {
            Some(name) => service.newNamed(name, auth, mode),
            None => service.newAccount(account.number(), auth, mode),
        }
        .get()?;
        Ok(())
    }

    /// Finishes blocks until no change of the producers is waiting to
    /// take over, and returns the chain's status then.
    fn producers_settled(&self) -> Result<StatusRow, anyhow::Error> {
        for _ in 0..20 {
            let status = self
                .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())?
                .ok_or_else(|| anyhow!("the chain has no status"))?;
            if status.consensus.next.is_none() {
                return Ok(status);
            }
            self.start_block();
        }
        Err(anyhow!(
            "a change of the producers did not end in 20 blocks"
        ))
    }

    /// Makes the producers of this chain `names`, in this order, under
    /// BFT or else CFT, as the producers themselves do it
    /// (gofractally/psibase#2484): a name that is neither a producer in
    /// force nor a candidate registers as a candidate, with no block key
    /// and no address; the first producer in force proposes the set and
    /// the others vote yes, in their order, until it is decided; and
    /// blocks are finished until the set is the one in force.
    ///
    /// A producer in force keeps its seat and its key; a candidate comes
    /// in with the key it registered. A change of the producers that is
    /// waiting when this is called (a chain's first block leaves one) is
    /// let take over first.
    ///
    /// Every account that acts here is one the chain takes at its word
    /// (`auth-any`, as a tester chain's own producer and the accounts of
    /// [`Chain::new_account`] are): the transactions are not signed. A
    /// set the service refuses is this call's error, with the service's
    /// text.
    pub fn set_producers(&self, names: &[AccountNumber], bft: bool) -> Result<(), anyhow::Error> {
        use services::producers::{Change, Wrapper, SERVICE, YES};
        let status = self.producers_settled()?;
        let in_force: Vec<AccountNumber> = status
            .consensus
            .current
            .data
            .producers()
            .iter()
            .map(|seat| seat.name)
            .collect();
        let Some(first) = in_force.first() else {
            return Err(anyhow!("the chain has no producers"));
        };
        for name in names {
            // (the service's table 0, by account: its candidates)
            let registration = psio::to_key(&(SERVICE, 0u16, 0u8, *name));
            if !in_force.contains(name) && self.kv_get_bytes(DbId::Service, &registration).is_none()
            {
                Wrapper::push_from(self, *name)
                    .regCandidate(String::new(), crate::Claim::default(), Vec::new())
                    .get()?;
            }
        }
        let set = Change::Set {
            bft,
            producers: psio::pssz::BoundedList(names.to_vec()),
        };
        let id = Wrapper::push_from(self, *first).propose(set).get()?;
        for voter in &in_force[1..] {
            let decided = |status: Option<StatusRow>| {
                status.is_some_and(|status| status.consensus.next.is_some())
            };
            if decided(self.kv_get::<StatusRow, _>(StatusRow::DB, &status_key())?) {
                break;
            }
            Wrapper::push_from(self, *voter).vote(id, YES).get()?;
        }
        let status = self.producers_settled()?;
        let now = &status.consensus.current.data;
        let seated: Vec<AccountNumber> = now.producers().iter().map(|seat| seat.name).collect();
        if seated != names || matches!(now, crate::ConsensusData::BftConsensus(_)) != bft {
            let seated: Vec<String> = seated.iter().map(|name| name.to_string()).collect();
            return Err(anyhow!(
                "the producers' set was not decided: in force are {}",
                seated.join(", ")
            ));
        }
        Ok(())
    }

    /// Deploy a service
    ///
    /// Set code on an account. Also creates the account if needed.
    pub fn deploy_service(
        &self,
        account: impl Into<crate::AccountName>,
        code: &[u8],
    ) -> Result<(), anyhow::Error> {
        let account = account.into();
        self.new_account(account)?;
        let account = account.number();
        // (A test's service: its module is compressed quickly; the bytes
        // are published nowhere.)
        // TODO: update setcode::setCode to not need a vec. Needs changes to the service macro.
        services::setcode::Wrapper::push_from(self, account)
            .setCode(
                account,
                0,
                0,
                u32::try_from(code.len()).expect("a module is under 4 GiB"),
                crate::compress_code_quick(code).into(),
            )
            .get()
    }

    /// Deploy a service and set its code flags in a single transaction.
    pub fn deploy_service_with_flags(
        &self,
        account: impl Into<crate::AccountName>,
        code: &[u8],
        flags: u64,
    ) -> Result<(), anyhow::Error> {
        let account = account.into();
        self.new_account(account)?;
        let account = account.number();
        let actions = vec![
            services::setcode::Wrapper::pack_from(account).setCode(
                account,
                0,
                0,
                u32::try_from(code.len()).expect("a module is under 4 GiB"),
                crate::compress_code_quick(code).into(),
            ),
            services::setcode::Wrapper::pack().setFlags(account, flags),
        ];
        let mut trx = Transaction {
            tapos: Default::default(),
            actions,
            claims: vec![],
        };
        self.fill_tapos(&mut trx, 2);
        let trace = self.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: Default::default(),
            subjectiveData: None,
        });
        self.start_block();
        ChainEmptyResult { trace }.get()
    }

    /// Total database usage footprint in bytes: every row's key and value
    pub fn database_usage(&self, db: DbId) -> u64 {
        self.database_usage_as(db, |key, value| (key + value) as u64)
    }

    /// Every row of a database: its key and the size of its value
    pub fn database_rows(&self, db: DbId) -> Vec<(Vec<u8>, usize)> {
        let rows = std::cell::RefCell::new(Vec::new());
        self.database_scan(db, |key, value| {
            rows.borrow_mut().push((key.to_vec(), value))
        });
        rows.into_inner()
    }

    /// What every row of a database is billed as, in all
    /// ([`crate::storage_cost`], gofractally/psibase#2509): what the
    /// node's storage counters add up to for the rows that are there.
    pub fn database_storage_cost(&self, db: DbId) -> u64 {
        self.database_usage_as(db, |key, value| {
            crate::storage_cost(key as u64, value as u64)
        })
    }

    /// The sum over every row of a database of `row(key size, value size)`
    pub fn database_usage_as(&self, db: DbId, row: impl Fn(usize, usize) -> u64) -> u64 {
        let total = std::cell::Cell::new(0u64);
        self.database_scan(db, |key, value| {
            total.set(total.get() + row(key.len(), value))
        });
        total.get()
    }

    fn database_scan(&self, db: DbId, row: impl Fn(&[u8], usize)) {
        let mut key: Vec<u8> = Vec::new();
        loop {
            let value_size = unsafe {
                tester_raw::kvGreaterEqual(self.chain_handle, db, key.as_ptr(), key.len() as u32, 0)
            };
            if value_size == u32::MAX {
                break;
            }
            let key_size = unsafe { tester_raw::getKey(null_mut(), 0) };
            key = Vec::with_capacity(key_size as usize);
            unsafe {
                tester_raw::getKey(key.as_mut_ptr(), key_size);
                key.set_len(key_size as usize);
            }
            row(&key, value_size as usize);
            key.push(0); // advance the cursor past the matched key
        }
    }

    fn push_transactions(
        &self,
        transactions: Vec<(String, Vec<Vec<Action>>, bool)>,
    ) -> Result<(), anyhow::Error> {
        for (_label, group, _carry) in transactions {
            for actions in group {
                let mut trx = Transaction {
                    tapos: Default::default(),
                    actions: actions,
                    claims: vec![],
                };
                self.fill_tapos(&mut trx, 2);
                let trace = self.push(&SignedTransaction {
                    transaction: psio::pssz::Nested::new(&trx).unwrap(),
                    proofs: Default::default(),
                    subjectiveData: None,
                });
                self.start_block();
                ChainEmptyResult { trace }.get()?
            }
        }
        Ok(())
    }

    pub fn install<R: PackageRegistry>(
        &self,
        reg: &R,
        packages: &[String],
    ) -> Result<(), anyhow::Error> {
        use crate::Table;
        let sender = services::producers::ROOT;
        let installed_table = self.open::<services::packages::InstalledPackage, services::packages::InstalledPackageTable>();
        let mut installed = PackageList::new();
        for p in &installed_table.get_index_pk() {
            installed.insert_installed(p)
        }
        let packages = block_on(installed.resolve_changes(reg, packages, false, false))?;
        let mut schemas = SchemaMap::new();
        let packages = block_on(fetch_packages(
            reg,
            packages,
            &installed,
            &ChainSchemaFetcher { chain: self },
            &mut schemas,
            &EssentialServices::empty(),
        ))?;
        let updated_packages = installed.into_updated(&packages, sender);

        const TARGET_SIZE: usize = 1024 * 1024;
        const COMPRESSION_LEVEL: u32 = 4;
        // The sites kept in Files are stored after every package is
        // installed (PackagedService::order_services), each in the
        // groups `store_site` gives: the switch of a site is one group,
        // which the builder does not cut.
        let mut sites: Vec<Vec<Vec<Action>>> = Vec::new();
        let store = code_store();
        for op in packages {
            match op {
                PackageOpFull::Install(mut package) => {
                    if let Some(store) = &store {
                        package.keep_code_in(store.clone());
                    }
                    let mut builder = TransactionBuilder::new(TARGET_SIZE, |actions| Ok(actions));
                    builder.set_label(format!(
                        "Installing {}-{}",
                        package.name(),
                        package.version()
                    ));
                    let mut account_actions = vec![];
                    package.install_accounts(&mut account_actions, None, sender)?;
                    builder.push_all(account_actions)?;
                    let mut actions = vec![];
                    package.install_but_site(
                        &mut actions,
                        None,
                        sender,
                        true,
                        COMPRESSION_LEVEL,
                        &mut schemas,
                        &updated_packages,
                        false,
                    )?;
                    builder.push_all(actions)?;

                    self.push_transactions(builder.finish()?)?;
                    if package.has_site() {
                        let mut site = Vec::new();
                        package.store_site(&mut site, None)?;
                        sites.push(site);
                    }
                }
                _ => {
                    unimplemented!("Replacing or removing packages")
                }
            }
        }
        for site in sites {
            let mut builder = TransactionBuilder::new(TARGET_SIZE, |actions| Ok(actions));
            builder.set_label("Storing a site".to_string());
            builder.push_all(site)?;
            self.push_transactions(builder.finish()?)?;
        }
        Ok(())
    }

    pub fn http(&self, request: &HttpRequest) -> Result<HttpReply, anyhow::Error> {
        let packed_request = psio::to_pssz(&request);
        let fd = unsafe {
            tester_raw::httpRequest(
                self.chain_handle,
                packed_request.as_ptr(),
                packed_request.len(),
            )
        };
        let mut size: u32 = 0;
        let err = unsafe { tester_raw::socketRecv(fd, &mut size) };
        if err != 0 {
            Err(anyhow!("Could not read response: {}", err))?;
        }

        Ok(psio::from_pssz::<HttpReply>(&get_result_bytes(size))?)
    }

    /// A request answered from the chain's state AS OF block `block_num`
    /// exactly: what a query said when that block was the head, whatever
    /// was pushed since. The blocks that can be asked are the last ones
    /// the chain finished (256); any other is refused, never answered
    /// from a later block.
    ///
    /// What is as of the block is the chain's state: every service's
    /// tables. What a node keeps beside the state (the history index a
    /// query service may read) is as it is now.
    pub fn http_at(
        &self,
        block_num: u32,
        request: &HttpRequest,
    ) -> Result<HttpReply, anyhow::Error> {
        let packed_request = psio::to_pssz(&request);
        let fd = unsafe {
            tester_raw::httpRequestAt(
                self.chain_handle,
                block_num,
                packed_request.as_ptr(),
                packed_request.len(),
            )
        };
        if fd < 0 {
            Err(anyhow!(
                "the state as of block {block_num} is not kept: a chain can be asked as of the last 256 blocks it finished"
            ))?;
        }
        let mut size: u32 = 0;
        let err = unsafe { tester_raw::socketRecv(fd, &mut size) };
        if err != 0 {
            Err(anyhow!("Could not read response: {}", err))?;
        }
        Ok(psio::from_pssz::<HttpReply>(&get_result_bytes(size))?)
    }

    /// `get`, as of block `block_num` (see [Chain::http_at]).
    pub fn get_at(
        &self,
        block_num: u32,
        account: AccountNumber,
        target: &str,
    ) -> Result<HttpReply, anyhow::Error> {
        self.get_at_auth(block_num, account, target, "")
    }

    /// `get_auth`, as of block `block_num` (see [Chain::http_at]). The
    /// token is checked against that block's state too (one from
    /// [Chain::login] made at the head is taken as of an earlier block).
    pub fn get_at_auth(
        &self,
        block_num: u32,
        account: AccountNumber,
        target: &str,
        token: &str,
    ) -> Result<HttpReply, anyhow::Error> {
        self.http_at(
            block_num,
            &HttpRequest {
                host: format!("{}.psibase.io", account),
                method: "GET".into(),
                target: target.into(),
                contentType: "".into(),
                body: <Vec<u8>>::new().into(),
                headers: Self::bearer(token),
            },
        )
    }

    /// `graphql`, as of block `block_num` (see [Chain::http_at]).
    pub fn graphql_at<T: DeserializeOwned>(
        &self,
        block_num: u32,
        account: AccountNumber,
        query: &str,
    ) -> Result<T, anyhow::Error> {
        self.graphql_at_auth(block_num, account, query, "")
    }

    /// `graphql_auth`, as of block `block_num`: what the query said to
    /// the account the token is of when that block was the head (see
    /// [Chain::http_at] and [Chain::get_at_auth]).
    pub fn graphql_at_auth<T: DeserializeOwned>(
        &self,
        block_num: u32,
        account: AccountNumber,
        query: &str,
        token: &str,
    ) -> Result<T, anyhow::Error> {
        let data = HttpBody::graphql(query);
        self.http_at(
            block_num,
            &HttpRequest {
                host: format!("{}.psibase.io", account),
                method: "POST".into(),
                target: "/graphql".into(),
                contentType: data.contentType,
                body: data.body,
                headers: Self::bearer(token),
            },
        )?
        .json()
    }

    fn bearer(token: &str) -> Vec<HttpHeader> {
        if token.is_empty() {
            Vec::new()
        } else {
            vec![HttpHeader::new(
                "Authorization",
                &format!("Bearer {}", token),
            )]
        }
    }

    pub fn get(&self, account: AccountNumber, target: &str) -> Result<HttpReply, anyhow::Error> {
        self.get_auth(account, target, "")
    }

    pub fn post(
        &self,
        account: AccountNumber,
        target: &str,
        data: HttpBody,
    ) -> Result<HttpReply, anyhow::Error> {
        self.post_auth(account, target, data, "")
    }

    pub fn graphql<T: DeserializeOwned>(
        &self,
        account: AccountNumber,
        query: &str,
    ) -> Result<T, anyhow::Error> {
        self.graphql_auth(account, query, "")
    }

    pub fn get_auth(
        &self,
        account: AccountNumber,
        target: &str,
        token: &str,
    ) -> Result<HttpReply, anyhow::Error> {
        let mut headers = Vec::new();
        if !token.is_empty() {
            headers.push(HttpHeader::new(
                "Authorization",
                &format!("Bearer {}", token),
            ));
        }
        self.http(&HttpRequest {
            host: format!("{}.psibase.io", account),
            method: "GET".into(),
            target: target.into(),
            contentType: "".into(),
            body: <Vec<u8>>::new().into(),
            headers,
        })
    }

    pub fn post_auth(
        &self,
        account: AccountNumber,
        target: &str,
        data: HttpBody,
        token: &str,
    ) -> Result<HttpReply, anyhow::Error> {
        let mut headers = Vec::new();
        if !token.is_empty() {
            headers.push(HttpHeader::new(
                "Authorization",
                &format!("Bearer {}", token),
            ));
        }
        self.http(&HttpRequest {
            host: format!("{}.psibase.io", account),
            method: "POST".into(),
            target: target.into(),
            contentType: data.contentType,
            body: data.body,
            headers,
        })
    }

    pub fn graphql_auth<T: DeserializeOwned>(
        &self,
        account: AccountNumber,
        query: &str,
        token: &str,
    ) -> Result<T, anyhow::Error> {
        self.post_auth(account, "/graphql", HttpBody::graphql(query), token)?
            .json()
    }

    pub fn login(
        &self,
        user: AccountNumber,
        service: AccountNumber,
    ) -> Result<String, anyhow::Error> {
        // A signed login counts once (transact's /login refuses one it has
        // seen: "Login already used"), and two made for the same account
        // and service in the same second would be the same bytes. Each
        // gets its own expiration, within the ten minutes a login may
        // lie ahead.
        static LOGINS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = LOGINS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 500;
        let expiration = TimePointSec::from_chrono_floor(Utc::now()).unwrap()
            + Seconds::from_ticks(10 + n as i64);

        let tapos = Tapos {
            expiration,
            flags: Tapos::DO_NOT_BROADCAST_FLAG,
            refBlockIndex: 0,
            claimBudget: 0,
        };

        let trx = Transaction {
            tapos,
            actions: vec![login_action(user, service, "psibase.io", n)],
            claims: vec![],
        };

        let strx = SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: vec![],
            subjectiveData: None,
        };

        let reply = self.post(
            services::transact::SERVICE,
            "/login",
            HttpBody {
                contentType: "application/octet-stream".into(),
                body: psio::to_pssz(&strx).into(),
            },
        )?;

        #[derive(Deserialize)]
        struct LoginReply {
            access_token: String,
        }

        let login_reply: LoginReply = reply.json()?;
        Ok(login_reply.access_token)
    }

    pub fn display_trace<'a>(&'a self, trace: &'a TransactionTrace) -> ChainDisplayTrace<'a> {
        ChainDisplayTrace { chain: self, trace }
    }

    /// What the transaction stored in all, as it was settled
    /// (gofractally/psibase#2437); the figures are
    /// [`TransactionTrace::storage_settled`].
    pub fn trace_disk_usage<'a>(
        &'a self,
        trace: &'a TransactionTrace,
    ) -> crate::DisplayDiskUsageTrace<'a> {
        crate::DisplayDiskUsageTrace::new(trace)
    }
}

impl Chain {
    /// Fills the header of `trx` in HASH mode, the default
    /// (gofractally/psibase#2512): it expires `expire_seconds` after the
    /// time of the block being built and names the head as its reference
    /// block. The chain accepts at most
    /// [`Tapos::HASH_WINDOW_SECONDS`] and refuses a transaction it has
    /// applied before ("duplicate transaction").
    ///
    /// `expire_seconds` is relative to the most-recent block.
    pub fn fill_tapos(&self, trx: &mut Transaction, expire_seconds: u32) {
        let (time, index) = self.head_reference();
        trx.tapos = Tapos {
            expiration: time + Seconds::from_ticks(expire_seconds as i64),
            flags: trx.tapos.flags & !Tapos::SEQUENCED_FLAG,
            refBlockIndex: index,
            claimBudget: trx.tapos.claimBudget,
        };
    }

    /// Fills the header of `trx` in SEQUENCED mode
    /// (gofractally/psibase#2512): `sequence` is a number of the account
    /// that sends its first action, above the last that account used
    /// ([`Chain::next_sequence`] gives one), and the head is its reference
    /// block. The transaction is valid for
    /// [`Tapos::SEQUENCED_LIFETIME_BLOCKS`] blocks.
    pub fn fill_tapos_sequenced(&self, trx: &mut Transaction, sequence: u32) {
        let (_, index) = self.head_reference();
        let (flags, budget) = (trx.tapos.flags, trx.tapos.claimBudget);
        trx.tapos = Tapos::sequenced(sequence, index);
        trx.tapos.flags |= flags;
        trx.tapos.claimBudget = budget;
    }

    /// The next sequence to sign for `account` on this chain: the time of
    /// the block being built in seconds, or one above the last this
    /// function gave for the account, whichever is higher
    /// ([`SequenceMemory`]).
    pub fn next_sequence(&self, account: AccountNumber) -> u32 {
        let (time, _) = self.head_reference();
        self.sequences.borrow_mut().next(account, time)
    }

    /// The time transactions are signed against (the block being built,
    /// whole seconds) and the index that names the head. Both zero before
    /// the chain has a block.
    fn head_reference(&self) -> (TimePointSec, u8) {
        let mut result = (TimePointSec::from_ticks(0), 0);
        if let Some(status) = &*self.status.borrow() {
            result.0 = crate::seconds_of(status.current.time);
            if let Some(head) = &status.head {
                result.1 = crate::recent_block_slots(head.header.blockNum).0;
            }
        }
        result
    }

    /// THE PAIR A TRANSACTION THAT NAMES THIS CHAIN'S HEAD IS HELD TO: the
    /// one in force at the head by the chain's own claim gas record, read
    /// from its state each time ([`crate::ClaimGasRow`],
    /// [`crate::claim_gas::in_force`]). The default pair on a chain that
    /// never wrote a pair, which is every chain whose test did not write
    /// one.
    fn claim_gas_pair(&self) -> crate::claim_gas::Pair {
        let status = self.status.borrow();
        let head = status.as_ref().and_then(|status| status.head.as_ref());
        crate::claim_gas::in_force(
            &self.claim_gas_record(),
            head.map(|head| head.header.blockNum),
        )
    }

    /// What a signer reads of this chain ([`crate::SigningHead`]): the head
    /// names itself, with its whole id, and carries the pair a transaction
    /// that names it is held to (this chain's own, where a test wrote one;
    /// the default pair otherwise). `None` before the chain has a
    /// block. A test that signs a transaction signs for this
    /// ([`crate::sign_transaction`]); the header [`Chain::fill_tapos`]
    /// fills names the same block.
    pub fn signing_head(&self) -> Option<crate::SigningHead> {
        let status = self.status.borrow();
        let head = status.as_ref()?.head.as_ref()?;
        Some(crate::SigningHead::of_block(
            head.header.blockNum,
            &head.blockId,
            crate::seconds_of(head.header.time),
            self.claim_gas_pair(),
        ))
    }

    /// The header's budget for a transaction whose claims `verifiers`
    /// check, one for each claim in the claims' order, counted in this
    /// chain's pair: what a test that signs states in `tapos.claimBudget`
    /// before it packs its transaction ([`crate::signature_budget`]: what
    /// a check by each verifier needs under that pair, its pages at that
    /// pair's price). THE PAIR IS THE CHAIN'S, read from its claim gas
    /// record: the one a transaction that names the head is held to, and
    /// the default pair on a chain that never wrote one. A verifier with
    /// no need stated, or more claims than the limit covers, fails the
    /// test with the reason.
    pub fn signature_budget(&self, verifiers: &[AccountNumber]) -> u16 {
        crate::signature_budget(self.claim_gas_pair(), verifiers)
            .unwrap_or_else(|why| panic!("{why}"))
    }

    /// What a key signs for a packed transaction whose header
    /// [`Chain::fill_tapos`] filled: the hash over the whole id of the head
    /// block, which that header names, and the transaction's id
    /// ([`crate::signed_hash`]). A test that signs by hand signs this, not
    /// the transaction's id.
    pub fn signed_hash(&self, packed_transaction: &[u8]) -> crate::Checksum256 {
        self.signing_head()
            .expect("the chain has no block yet for a transaction to name")
            .signed_hash(&crate::sha256(packed_transaction))
    }

    /// Propose, via [`staged_tx`](crate::services::staged_tx), that `sender`
    /// call an action on the `W` service, wrapped in a proposal by `proposer`.
    /// Intended for tests.
    ///
    /// ```ignore
    /// chain.propose::<Wrapper>(proposer, sender).some_action(args).get()?;
    /// ```
    pub fn propose<W: crate::ToServiceSchema + crate::ServiceWrapper>(
        &self,
        proposer: AccountNumber,
        sender: AccountNumber,
    ) -> <W as crate::ServiceWrapper>::Actions<ProposalPusher<'_>> {
        W::with_caller(ProposalPusher {
            chain: self,
            proposer,
            sender,
            service: <W as crate::ToServiceSchema>::SERVICE,
        })
    }
}

#[cfg(target_family = "wasm")]
pub struct ChainDisplayTrace<'a> {
    chain: &'a Chain,
    trace: &'a TransactionTrace,
}

#[cfg(target_family = "wasm")]
impl<'a> std::fmt::Display for ChainDisplayTrace<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let formatter = ActionFormatter::new(ChainSchemaFetcher { chain: self.chain });
        let _ = block_on(formatter.prepare_transaction_trace(self.trace));
        write!(f, "{}", formatter.display_transaction_trace(self.trace))
    }
}

#[cfg(target_family = "wasm")]
struct ChainSchemaFetcher<'a> {
    chain: &'a Chain,
}

#[cfg(target_family = "wasm")]
#[async_trait(?Send)]
impl<'a> SchemaFetcher for ChainSchemaFetcher<'a> {
    async fn fetch_schema(&self, service: AccountNumber) -> Result<ServiceSchema, anyhow::Error> {
        let index = self
            .chain
            .open::<services::packages::InstalledSchema, services::packages::InstalledSchemaTable>()
            .get_index_pk();
        index
            .get(&service)
            .map(|row| row.schema)
            .ok_or_else(|| anyhow!("Could not find schema for {service}"))
    }
}

pub struct ChainEmptyResult {
    pub trace: TransactionTrace,
}

impl ChainEmptyResult {
    #[track_caller]
    pub fn get(&self) -> Result<(), anyhow::Error> {
        if let Some(e) = self.trace.error_text() {
            let loc = std::panic::Location::caller();
            Err(anyhow!("{} (at {}:{})", e, loc.file(), loc.line()))
        } else {
            Ok(())
        }
    }

    #[track_caller]
    pub fn match_error(self, msg: &str) -> Result<TransactionTrace, anyhow::Error> {
        self.trace.match_error(msg)
    }
}

/// An event as a test reads it back ([Chain::take_events]): what a node
/// would hold of it once the block it was emitted in is the head. `event`
/// is the packed event (audience and body) after the node has checked it
/// and written the emitting service and the kind bits into its body. `kind`
/// is 0 for a UI event and 1 for a history event.
#[allow(non_snake_case)]
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
pub struct EmittedEvent {
    pub blockNum: u32,
    pub service: AccountNumber,
    pub kind: u32,
    pub event: Vec<u8>,
}

pub struct ChainResult<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>> {
    pub trace: TransactionTrace,
    /// Reads the result as the called method declares it
    /// (`Method::result_from_pssz`: validated, `returns(...)` applied)
    decode: fn(&[u8]) -> psio::pssz::PsszResult<T>,
}

impl<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>> ChainResult<T> {
    #[track_caller]
    pub fn get(&self) -> Result<T, anyhow::Error> {
        self.get_with_debug(false)
    }

    #[track_caller]
    pub fn get_with_debug(&self, debug: bool) -> Result<T, anyhow::Error> {
        if let Some(e) = self.trace.error_text() {
            let loc = std::panic::Location::caller();
            return Err(anyhow!("{} (at {}:{})", e, loc.file(), loc.line()));
        }
        // The transaction service returns what the transaction's actions
        // returned, one entry per action, as the result of the root call
        // (nothing at all when no action returned anything). This does not
        // look at the nested traces, so it is the same whether or not the
        // node keeps them (gofractally/psibase#2311).
        if let Some(transact) = self.trace.action_traces.last() {
            let ret: Vec<u8> = if transact.raw_retval.is_empty() {
                Vec::new()
            } else {
                let mut results = psio::from_pssz::<Vec<Vec<u8>>>(&transact.raw_retval)?;
                if results.is_empty() {
                    Vec::new()
                } else {
                    results.swap_remove(0)
                }
            };
            if debug {
                println!(
                    ">>> ChainResult::get - Unpacking ret: `{}`",
                    psio::to_hex(&ret)
                );
            }
            let unpacked_ret = (self.decode)(&ret)?;
            return Ok(unpacked_ret);
        }
        let loc = std::panic::Location::caller();
        Err(anyhow!(
            "Can't find action in trace (at {}:{})",
            loc.file(),
            loc.line()
        ))
    }

    #[track_caller]
    pub fn match_error(self, msg: &str) -> Result<TransactionTrace, anyhow::Error> {
        self.trace.match_error(msg)
    }
}

#[derive(Clone, Debug)]
pub struct ChainPusher<'a> {
    pub chain: &'a Chain,
    pub sender: AccountNumber,
    pub service: AccountNumber,
}

impl<'a> Caller for ChainPusher<'a> {
    type ReturnsNothing = ChainEmptyResult;
    type ReturnType<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>> =
        ChainResult<T>;

    fn call_returns_nothing<Args: psio::interface::Method>(
        &self,
        method: crate::MethodNumber,
        args: Args,
    ) -> Self::ReturnsNothing {
        let mut trx = Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                sender: self.sender,
                service: self.service,
                method,
                rawData: psio::to_pssz(&args).into(),
            }],
            claims: vec![],
        };
        self.chain.fill_tapos(&mut trx, 2);
        let trace = self.chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: Default::default(),
            subjectiveData: None,
        });

        if self.chain.is_auto_block_start {
            self.chain.start_block();
        }

        ChainEmptyResult { trace }
    }

    fn call<
        Ret: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>,
        Args: psio::interface::Method<Result = Ret>,
    >(
        &self,
        method: crate::MethodNumber,
        args: Args,
    ) -> Self::ReturnType<Ret> {
        let mut trx = Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                sender: self.sender,
                service: self.service,
                method,
                rawData: psio::to_pssz(&args).into(),
            }],
            claims: vec![],
        };
        self.chain.fill_tapos(&mut trx, 2);
        let trace = self.chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: Default::default(),
            subjectiveData: None,
        });
        let ret = ChainResult::<Ret> {
            trace,
            decode: Args::result_from_pssz,
        };

        if self.chain.is_auto_block_start {
            self.chain.start_block();
        }

        ret
    }
}

pub trait Push: ServiceWrapper {
    /// push transactions to [psibase::Chain](psibase::Chain).
    ///
    /// This method returns an object which has methods
    /// (one per action) which push transactions to a test chain and return a
    /// [psibase::ChainResult](psibase::ChainResult) or
    /// [psibase::ChainEmptyResult](psibase::ChainEmptyResult). This final object
    /// can verify success or failure and can retrieve the return value, if any.
    ///
    /// This method defaults both `sender` and `service` to Self::SERVICE
    fn push<'a>(chain: &'a Chain) -> Self::Actions<ChainPusher<'a>> {
        Self::push_from_to(chain, Self::SERVICE, Self::SERVICE)
    }

    /// push transactions to [psibase::Chain](psibase::Chain).
    ///
    /// This method returns an object which has methods
    /// (one per action) which push transactions to a test chain and return a
    /// [psibase::ChainResult](psibase::ChainResult) or
    /// [psibase::ChainEmptyResult](psibase::ChainEmptyResult). This final object
    /// can verify success or failure and can retrieve the return value, if any.
    ///
    /// This method defaults `sender` to Self::SERVICE
    fn push_to<'a>(chain: &'a Chain, service: AccountNumber) -> Self::Actions<ChainPusher<'a>> {
        Self::push_from_to(chain, Self::SERVICE, service)
    }

    /// push transactions to [psibase::Chain](psibase::Chain).
    ///
    /// This method returns an object which has methods
    /// (one per action) which push transactions to a test chain and return a
    /// [psibase::ChainResult](psibase::ChainResult) or
    /// [psibase::ChainEmptyResult](psibase::ChainEmptyResult). This final object
    /// can verify success or failure and can retrieve the return value, if any.
    ///
    /// This method defaults `service` to Self::SERVICE
    fn push_from<'a>(chain: &'a Chain, sender: AccountNumber) -> Self::Actions<ChainPusher<'a>> {
        Self::push_from_to(chain, sender, Self::SERVICE)
    }

    /// push transactions to [psibase::Chain](psibase::Chain).
    ///
    /// This method returns an object which has methods
    /// (one per action) which push transactions to a test chain and return a
    /// [psibase::ChainResult](psibase::ChainResult) or
    /// [psibase::ChainEmptyResult](psibase::ChainEmptyResult). This final object
    /// can verify success or failure and can retrieve the return value, if any.
    fn push_from_to<'a>(
        chain: &'a Chain,
        sender: AccountNumber,
        service: AccountNumber,
    ) -> Self::Actions<ChainPusher<'a>> {
        Self::with_caller(ChainPusher {
            chain,
            sender,
            service,
        })
    }
}

impl<T: ServiceWrapper> Push for T {}

/// A [`Caller`] that uses [`staged_tx::propose`](crate::services::staged_tx)
/// to wrap an action call (from `sender` to `service`) in a proposal by `proposer`.
#[derive(Clone, Debug)]
pub struct ProposalPusher<'a> {
    pub chain: &'a Chain,
    pub proposer: AccountNumber,
    pub sender: AccountNumber,
    pub service: AccountNumber,
}

impl<'a> Caller for ProposalPusher<'a> {
    type ReturnsNothing = ChainEmptyResult;
    type ReturnType<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>> =
        ChainEmptyResult;

    fn call_returns_nothing<Args: psio::interface::Method>(
        &self,
        method: crate::MethodNumber,
        args: Args,
    ) -> Self::ReturnsNothing {
        let action = Action {
            sender: self.sender,
            service: self.service,
            method,
            rawData: psio::to_pssz(&args).into(),
        };
        let result = crate::services::staged_tx::Wrapper::push_from(self.chain, self.proposer)
            .propose(vec![action], true);
        ChainEmptyResult {
            trace: result.trace,
        }
    }

    fn call<
        Ret: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>,
        Args: psio::interface::Method<Result = Ret>,
    >(
        &self,
        method: crate::MethodNumber,
        args: Args,
    ) -> Self::ReturnType<Ret> {
        self.call_returns_nothing(method, args)
    }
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
