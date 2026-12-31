//! The system services in Rust (`packages/system/<Name>/service-rs`), run
//! on the node: `db` (the rules of `open` with the texts of
//! `packages/system/Db/src/Db.cpp`, a handle it granted in use, the header
//! reads against the block log's rows), `accounts` (its tables through
//! that `db`, its checks and their texts, its calls of an auth service),
//! and at the end `transact` itself, running the transactions of blocks.
//!
//! The chain is the one of `native_functions.rs` with the services beside
//! it: a `transact` that does nothing, the conformance service (which
//! calls `db` and uses the handle it is given), and the Rust services.
//! `tests/data/*-service.wasm` are the built services
//! (`tools/check-stored-modules.py` builds each again and says whether the
//! stored file is that; `--store NAME` writes it over the stored file).
//! These tests run the stored modules: a change of a service's source
//! shows here only after its module is stored again.

mod common;
use common::Scratch;
use psibase::services::billing::{
    BillingInit, TransactionLimits, TransactionStart, TransactionUsage,
};
use psibase::services::db::{BlockHeaderRead, BlockLogRange};
use psibase::{
    AccountNumber, Action, BlockHeader, Claim, CodeRow, DbId, GenesisActionData, GenesisService,
    MethodNumber, SignedTransaction, Transaction,
};
use psinode_native::block_context::{BlockContext, StatedGas};
use psinode_native::db::{ConstRevisionPtr, SharedDatabase, WriterPtr};
use psinode_native::db_mode::DbMode;
use psinode_native::prover::FixedProver;
use psinode_native::system_context::SystemContext;
use psinode_native::transaction_context::{ClaimDraws, TransactionContext};
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::rc::Rc;

const DB_WASM: &[u8] = include_bytes!("data/db-service.wasm");
const ACCOUNTS_WASM: &[u8] = include_bytes!("data/accounts-service.wasm");
const AUTH_ANY_WASM: &[u8] = include_bytes!("data/auth-any-service.wasm");
const AUTH_NONE_WASM: &[u8] = include_bytes!("data/auth-none-service.wasm");
const STORED_CPU_LIMIT_WASM: &[u8] = include_bytes!("data/cpu-limit-service.wasm");
const SETCODE_WASM: &[u8] = include_bytes!("data/setcode-service.wasm");
const PRODUCERS_WASM: &[u8] = include_bytes!("data/producers-service.wasm");
const AUTH_DELEGATE_WASM: &[u8] = include_bytes!("data/auth-delg-service.wasm");
const VERIFY_K1_WASM: &[u8] = include_bytes!("data/verify-k1-service.wasm");
const VERIFY_R1_WASM: &[u8] = include_bytes!("data/verify-r1-service.wasm");
const AUTH_SIG_WASM: &[u8] = include_bytes!("data/auth-sig-service.wasm");
const VERIFY_BLS_WASM: &[u8] = include_bytes!("data/verify-bls-service.wasm");
const STORED_TRANSACT_WASM: &[u8] = include_bytes!("data/transact-service.wasm");
const CREDENTIALS_WASM: &[u8] = include_bytes!("data/credentials-service.wasm");
const CONFORMANCE_WASM: &[u8] = include_bytes!("../../conformance/native-conformance.wasm");
const ASKER_WASM: &[u8] = include_bytes!("data/asker-rs.wasm");
const MAGIC: &[u8] = b"PSICONF\x02";
const TRANSACT_WAT: &str = r#"
(module
  (memory 1)
  (func (export "called") (param i64 i64 i64 i32 i32)))
"#;

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

/// THE `Transact` THE CHAINS OF THIS FILE RUN: the stored module of its
/// Rust build (`tests/data/transact-service.wasm`), or the module the
/// environment names, `TRANSACT_SERVICE_WASM=<path>`.
///
/// The variable is for a change of the service whose stored module has
/// not been made again yet: with it the tests run the `Transact` this
/// tree builds. `tools/check-stored-modules.py SOURCE_DIR SCRATCH_DIR
/// --only transact-service` leaves that module at
/// `SCRATCH_DIR/transact-service.wasm` and writes nothing in the tree.
/// Without the variable nothing is different from before.
fn transact_wasm() -> Vec<u8> {
    match std::env::var_os("TRANSACT_SERVICE_WASM") {
        Some(path) => std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}")),
        None => STORED_TRANSACT_WASM.to_vec(),
    }
}

/// THE `cpu-limit` THE CHAINS OF THIS FILE RUN: the stored module of its
/// Rust build (`tests/data/cpu-limit-service.wasm`), or the module the
/// environment names, `CPU_LIMIT_SERVICE_WASM=<path>`, as
/// [`transact_wasm`] does for `Transact` and for the same use
/// (`--only cpu-limit-service` leaves it at
/// `SCRATCH_DIR/cpu-limit-service.wasm`).
fn cpu_limit_wasm() -> Vec<u8> {
    match std::env::var_os("CPU_LIMIT_SERVICE_WASM") {
        Some(path) => std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}")),
        None => STORED_CPU_LIMIT_WASM.to_vec(),
    }
}

struct Chain {
    _scratch: Scratch,
    system_context: Rc<SystemContext>,
    writer: WriterPtr,
    revision: ConstRevisionPtr,
    /// The events of the block of the last action run by itself (`act_in`)
    events: Vec<psinode_native::block_context::EmittedEvent>,
}

impl Chain {
    fn new(name: &str) -> Chain {
        Chain::with_transact(name, wat::parse_str(TRANSACT_WAT).unwrap(), false, |_| {})
    }

    /// `boot`: the rest of the genesis block, after the genesis action
    /// `delegate`: with the `auth-delg` service and the verify services
    fn with_transact(
        name: &str,
        transact: Vec<u8>,
        delegate: bool,
        boot: impl FnOnce(&Rc<BlockContext>),
    ) -> Chain {
        Chain::with_services(name, transact, delegate, Vec::new(), boot)
    }

    /// `more`: services beside the usual ones (name, flags, code)
    fn with_services(
        name: &str,
        transact: Vec<u8>,
        delegate: bool,
        more: Vec<(&str, u64, Vec<u8>)>,
        boot: impl FnOnce(&Rc<BlockContext>),
    ) -> Chain {
        let scratch = Scratch::new(name);
        // `max_bytes`: a store reserves address space for the largest size
        // its file may reach, and with no limit given that is tens of TiB
        // of the 128 TiB a process has. With this file's tests side by
        // side, a chain each, the space was used up (127.1 TiB reserved
        // when it was measured), and the next large allocation ended the
        // process in a trap inside the system's allocator, in whichever
        // test came then: two runs of eleven on eighteen threads. A chain
        // here is a few MB. (As `open_node` of
        // psinode/tests/consensus_sim/harness.rs does, for the same.)
        let config = DatabaseConfig {
            max_bytes: 1 << 30,
            ..DatabaseConfig::with_sizes(1 << 27)
        };
        let shared =
            SharedDatabase::open(&scratch.join("node"), &config, OpenMode::CreateNew).unwrap();
        let mut system_context =
            SystemContext::new(shared.clone(), WasmCache::new(16, None).unwrap());
        // (the events of a block stay in its context, for the tests that
        // read them: `applied_events`)
        system_context.keep_events = true;
        let system_context = Rc::new(system_context);
        let writer = shared.create_writer();
        let revision = shared.get_head();
        let mut chain = Chain {
            _scratch: scratch,
            system_context,
            writer,
            revision,
            events: Vec::new(),
        };
        let service = |name: AccountNumber, flags: u64, code: Vec<u8>| {
            GenesisService::of_module(name, flags, 1, &code)
        };
        let mut data = GenesisActionData {
            debug: None,
            memo: String::new(),
            services: vec![
                service(
                    psibase::TRANSACTION_SERVICE,
                    CodeRow::IS_PRIVILEGED,
                    transact,
                ),
                service(account("db"), CodeRow::IS_PRIVILEGED, DB_WASM.to_vec()),
                service(account("accounts"), 0, ACCOUNTS_WASM.to_vec()),
                service(
                    account("setcode"),
                    CodeRow::IS_PRIVILEGED,
                    SETCODE_WASM.to_vec(),
                ),
                service(
                    account("producers"),
                    CodeRow::IS_PRIVILEGED,
                    PRODUCERS_WASM.to_vec(),
                ),
                service(account("auth-any"), 0, AUTH_ANY_WASM.to_vec()),
                service(account("auth-none"), 0, AUTH_NONE_WASM.to_vec()),
                service(
                    account("cpu-limit"),
                    CodeRow::IS_PRIVILEGED | CodeRow::ALLOW_SUBJECTIVE_MODE,
                    cpu_limit_wasm(),
                ),
                service(account("conformcap"), 0, CONFORMANCE_WASM.to_vec()),
                // (an account with the privilege, to open as)
                service(
                    account("root"),
                    CodeRow::IS_PRIVILEGED,
                    CONFORMANCE_WASM.to_vec(),
                ),
            ],
        };
        if delegate {
            data.services.push(service(
                account("auth-delg"),
                0,
                AUTH_DELEGATE_WASM.to_vec(),
            ));
            data.services
                .push(service(account("auth-sig"), 0, AUTH_SIG_WASM.to_vec()));
            data.services.push(service(
                account("verify-k1"),
                CodeRow::IS_VERIFY,
                VERIFY_K1_WASM.to_vec(),
            ));
            data.services.push(service(
                account("verify-r1"),
                CodeRow::IS_VERIFY,
                VERIFY_R1_WASM.to_vec(),
            ));
            data.services.push(service(
                account("verify-bls"),
                CodeRow::IS_VERIFY,
                VERIFY_BLS_WASM.to_vec(),
            ));
        }
        // A caller providing a current build of a service replaces the
        // stored module of the same name.
        for (name, flags, code) in more {
            let id = account(name);
            data.services.retain(|s| s.service != id);
            data.services.push(service(id, flags, code));
        }
        let transaction = Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                rawData: psio::to_pssz(&data),
                ..Default::default()
            }],
            claims: Vec::new(),
        };
        let trx = SignedTransaction {
            transaction: psio::pssz::Nested::new(&transaction).unwrap(),
            proofs: Vec::new(),
            subjectiveData: None,
        };
        let bc = chain.block();
        let (_, result) = bc.push_transaction(trx, false, true);
        result.map_err(|e| e.what()).expect("genesis");
        boot(&bc);
        chain.finish(bc);
        chain
    }

    fn block(&self) -> Rc<BlockContext> {
        let bc = BlockContext::new(
            &self.system_context,
            self.revision.clone(),
            self.writer.clone(),
            true,
        )
        .unwrap();
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        bc
    }

    /// A block whose header says that block `final_num` is final (it
    /// says so where the chain has more than one producer; with one, every
    /// block is final when it is written).
    fn block_final(&self, final_num: u32) -> Rc<BlockContext> {
        let bc = BlockContext::new(
            &self.system_context,
            self.revision.clone(),
            self.writer.clone(),
            true,
        )
        .unwrap();
        bc.start(None, AccountNumber::default(), 0, final_num)
            .unwrap();
        bc
    }

    /// A block at this time (seconds)
    fn block_at(&self, seconds: i64) -> Rc<BlockContext> {
        let bc = BlockContext::new(
            &self.system_context,
            self.revision.clone(),
            self.writer.clone(),
            true,
        )
        .unwrap();
        bc.start(
            Some(psibase::block_time_from_seconds(seconds).unwrap()),
            AccountNumber::default(),
            0,
            0,
        )
        .unwrap();
        bc
    }

    fn finish(&mut self, bc: Rc<BlockContext>) {
        let (revision, _) = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .unwrap();
        self.revision = revision;
    }

    /// One action in this mode, in a block of its own: its return value,
    /// or the text it failed with.
    fn act(&mut self, mode: DbMode, action: Action) -> Result<Vec<u8>, String> {
        self.act_as_given(mode, packed_empty(action))
    }

    /// [`Self::act`] with the action's arguments exactly as given
    fn act_as_given(&mut self, mode: DbMode, action: Action) -> Result<Vec<u8>, String> {
        let bc = self.block();
        self.act_in(bc, mode, action)
    }

    /// [`Self::call`] in a block in which `startBlock` ran first: for a
    /// chain whose Transact holds every block to that.
    fn call_started(
        &mut self,
        sender: &str,
        service: &str,
        method: &str,
        args: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        self.call_started_traced(sender, service, method, args).1
    }

    /// [`Self::call_started`], and before its answer the trace of the
    /// action: what was called from inside it.
    fn call_started_traced(
        &mut self,
        sender: &str,
        service: &str,
        method: &str,
        args: Vec<u8>,
    ) -> (psibase::TransactionTrace, Result<Vec<u8>, String>) {
        let bc = self.block();
        bc.call_start_block().unwrap();
        self.act_in_traced(
            bc,
            DbMode::transaction(),
            packed_empty(Action {
                sender: account(sender),
                service: account(service),
                method: MethodNumber::from(method),
                rawData: args.into(),
            }),
        )
    }

    /// One action by itself in this block, which is then finished
    fn act_in(
        &mut self,
        bc: Rc<BlockContext>,
        mode: DbMode,
        action: Action,
    ) -> Result<Vec<u8>, String> {
        self.act_in_traced(bc, mode, action).1
    }

    /// [`Self::act_in`], and before its answer the trace of the action
    fn act_in_traced(
        &mut self,
        bc: Rc<BlockContext>,
        mode: DbMode,
        action: Action,
    ) -> (psibase::TransactionTrace, Result<Vec<u8>, String>) {
        let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), mode);
        // A run of code by its hash is counted, whoever makes it: it is
        // given far more than any check here uses, and the node draws
        // nothing for a code or a page from it.
        if mode.verify_by_hash() {
            tc.count_claim(1 << 40, ClaimDraws::NOTHING);
        }
        let session = bc.db.start_write(self.writer.clone()).unwrap();
        let result = tc.exec_non_trx_action(0, action);
        let trace = tc.take_trace();
        let answer = match result {
            Ok(()) => {
                session.commit().unwrap();
                Ok(trace.action_traces[0].raw_retval.clone().into())
            }
            Err(e) => {
                tc.set_failed();
                drop(session);
                Err(e.what())
            }
        };
        drop(tc);
        self.events = bc.events.borrow().clone();
        self.finish(bc);
        (trace, answer)
    }

    /// An action of a transaction: its return value, or the text it
    /// failed with.
    fn call(
        &mut self,
        sender: &str,
        service: &str,
        method: &str,
        args: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        self.act(
            DbMode::transaction(),
            Action {
                sender: account(sender),
                service: account(service),
                method: MethodNumber::from(method),
                rawData: args.into(),
            },
        )
    }

    fn open(&mut self, sender: &str, db: DbId, prefix: &[u8], mode: u8) -> Result<Vec<u8>, String> {
        self.open_number(sender, db as u32, prefix, mode)
    }

    fn open_number(
        &mut self,
        sender: &str,
        db: u32,
        prefix: &[u8],
        mode: u8,
    ) -> Result<Vec<u8>, String> {
        self.act(
            DbMode::transaction(),
            Action {
                sender: account(sender),
                service: account("db"),
                method: MethodNumber::from("open"),
                rawData: psio::to_pssz(&(db, prefix.to_vec(), mode)).into(),
            },
        )
    }

    fn query<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
        &mut self,
        method: &str,
        args: Vec<u8>,
    ) -> T {
        let answer = self
            .act(
                DbMode::rpc(),
                Action {
                    sender: account("conformcap"),
                    service: account("db"),
                    method: MethodNumber::from(method),
                    rawData: args.into(),
                },
            )
            .unwrap_or_else(|e| panic!("{method}: {e}"));
        psio::from_pssz(&answer).unwrap()
    }
}

/// An action that takes no arguments is sent the packed empty argument
/// list (one byte, 00), as every caller sends it
fn packed_empty(mut action: Action) -> Action {
    if action.rawData.is_empty() {
        action.rawData = psio::to_pssz(&()).into();
    }
    action
}

fn key(name: &str) -> Vec<u8> {
    account(name).value.to_be_bytes().to_vec()
}

fn refused(result: Result<Vec<u8>, String>, text: &str) {
    refused_by("db", result, text)
}

// (`_service` says which service refuses, for the reader: a service's abort
// is its bytes alone, so the text does not name it)
fn refused_by(_service: &str, result: Result<Vec<u8>, String>, text: &str) {
    let error = result.expect_err(text);
    assert!(
        error == format!("{text}"),
        "{error:?} is not the refusal {text:?}"
    );
}

#[test]
fn the_rules_of_open_and_their_texts() {
    let mut chain = Chain::new("db-open");
    let granted: Result<Vec<u8>, String> = Ok(psio::to_pssz(&0u32));
    let alice = key("alice");
    let mut bob_table = key("bob");
    bob_table.extend_from_slice(&[0x01, 0x02]);

    // service and writeOnly: written under the account, read under it and
    // under the other sub-accounts of its primary account
    for db in [DbId::Service, DbId::WriteOnly] {
        // (what the service lets through is the node's to answer: a
        // transaction reads no row of writeOnly)
        let read = if db == DbId::Service {
            granted.clone()
        } else {
            Err("subjective databases cannot be read in a deterministic context".to_string())
        };
        assert_eq!(chain.open("alice", db, &alice, 1), read);
        assert_eq!(chain.open("alice", db, &alice, 2), granted);
        assert_eq!(chain.open("alice", db, &alice, 3), read);
        refused(
            chain.open("alice", db, &bob_table, 2),
            "alice cannot write to another service's prefix: bob:258",
        );
        refused(
            chain.open("alice", db, &bob_table, 3),
            "alice cannot write to another service's prefix: bob:258",
        );
        refused(
            chain.open("alice", db, &key("bob"), 1),
            "alice cannot read from another service's prefix: bob",
        );
        refused(
            chain.open("alice", db, &alice[..7], 2),
            "alice cannot write to another service's prefix",
        );
        refused(
            chain.open("alice", db, &[], 1),
            "alice cannot read from another service's prefix",
        );
        assert_eq!(chain.open("alice", db, &alice[..7], 1), read);
        let mut sibling = alice.clone();
        sibling[7] ^= 1;
        assert_eq!(chain.open("alice", db, &sibling, 1), read);
        refused(
            chain.open("alice", db, &sibling, 2),
            &format!(
                "alice cannot write to another service's prefix: {}",
                AccountNumber::new(account("alice").value ^ 1)
            ),
        );
    }

    // native: read by all, written by the privileged
    assert_eq!(chain.open("alice", DbId::Native, &[], 1), granted);
    refused(
        chain.open("alice", DbId::Native, &[], 2),
        "alice cannot write db native",
    );
    refused(
        chain.open("conformcap", DbId::Native, &[], 3),
        "conformcap cannot write db native",
    );
    assert_eq!(chain.open("root", DbId::Native, &[], 3), granted);

    // the block log and what proves blocks: the privileged, read only
    for (db, name) in [
        (DbId::BlockLog, "blockLog"),
        (DbId::BlockProof, "blockProof"),
        (DbId::BlockConfirm, "blockConfirm"),
        (DbId::ProducerChange, "producerChange"),
        (DbId::FirstBlock, "firstBlock"),
        (DbId::DeltaReveal, "deltaReveal"),
    ] {
        refused(
            chain.open("alice", db, &[], 1),
            &format!("alice cannot open db {name}"),
        );
        refused(
            chain.open("alice", db, &[], 2),
            &format!("alice cannot open db {name}"),
        );
        refused(
            chain.open("root", db, &[], 2),
            &format!("root cannot write db {name}"),
        );
        refused(
            chain.open("root", db, &[], 3),
            &format!("root cannot write db {name}"),
        );
    }
    refused(
        chain.open("merkle+1", DbId::BlockLog, &[], 1),
        "merkle+1 cannot open db blockLog",
    );
    refused(
        chain.open("merkle+1", DbId::BlockProof, &[], 2),
        "merkle+1 cannot write db blockProof",
    );

    // an index thread's database: read only, by the read rule of `service`
    for (db, name) in [
        (DbId::Events1, "events1"),
        (DbId::Events2, "events2"),
        (DbId::Events3, "events3"),
    ] {
        refused(
            chain.open("alice", db, &alice, 2),
            &format!("alice cannot write db {name}"),
        );
        refused(
            chain.open("alice", db, &alice, 3),
            &format!("alice cannot write db {name}"),
        );
        refused(
            chain.open("alice", db, &bob_table, 1),
            "alice cannot read from another service's prefix: bob:258",
        );
    }

    // everything else is another service's to give
    for (db, name) in [
        (DbId::PrevAuthServices, "5"),
        (DbId::Subjective, "subjective"),
        (DbId::NativeSubjective, "nativeSubjective"),
        (DbId::Session, "session"),
        (DbId::NativeSession, "nativeSession"),
        (DbId::Temporary, "temporary"),
    ] {
        refused(
            chain.open("root", db, &[], 1),
            &format!("root cannot open db {name}"),
        );
    }
    // a number that is no database
    for db in [6u32, 16, 20, 63, 69, 100, u32::MAX] {
        refused(
            chain.open_number("root", db, &[], 1),
            &format!("root cannot open db {db}"),
        );
    }
    // a number that is no mode goes to the node as the caller gave it, and
    // the node refuses it in its own words
    for mode in [0u8, 4, 255] {
        refused_by(
            "the node",
            chain.open("alice", DbId::Service, &alice, mode),
            "invalid mode",
        );
    }
}

/// A script of the conformance service
#[derive(Default)]
struct Script(Vec<u8>);

impl Script {
    fn new() -> Script {
        Script(MAGIC.to_vec())
    }
    fn u32(mut self, value: u32) -> Script {
        self.0.extend_from_slice(&value.to_le_bytes());
        self
    }
    fn u64(mut self, value: u64) -> Script {
        self.0.extend_from_slice(&value.to_le_bytes());
        self
    }
    fn bytes(self, bytes: &[u8]) -> Script {
        let mut script = self.u32(bytes.len() as u32);
        script.0.extend_from_slice(bytes);
        script
    }
    /// db::open of this prefix of `service`, read and write, and the
    /// handles it exported taken (16 bytes of them)
    fn open(self, prefix: &[u8]) -> Script {
        self.u32(9)
            .u64(account("conformcap").value)
            .u64(account("db").value)
            .u64(MethodNumber::from("open").value)
            .bytes(&psio::to_pssz(&(DbId::Service, prefix.to_vec(), 3u8)))
            .u64(0)
            .u32(4)
            .u32(15)
            .u32(16)
    }
}

#[test]
fn a_handle_it_granted_is_the_callers_to_use() {
    let mut chain = Chain::new("db-handle");
    let prefix = key("conformcap");
    let run = |chain: &mut Chain, script: Script| {
        chain
            .act(
                DbMode::transaction(),
                Action {
                    sender: account("conformcap"),
                    service: account("conformcap"),
                    method: MethodNumber::from("run"),
                    rawData: script.0.into(),
                },
            )
            .unwrap()
    };
    // The call's answer (its size, the index 0) and the exported handles
    let out = run(&mut chain, Script::new().open(&prefix));
    assert_eq!(out[..12], [4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], "{out:?}");
    let size = u64::from_le_bytes(out[12..20].try_into().unwrap()) as usize;
    let handles: Vec<u32> = psio::from_pssz(&out[20..20 + size]).unwrap();
    assert_eq!(handles.len(), 1);
    // A row put through the handle, and read through one granted again
    let out = run(
        &mut chain,
        Script::new()
            .open(&prefix)
            .u32(16)
            .u32(handles[0])
            .bytes(b"k")
            .bytes(b"value")
            .u32(0),
    );
    assert_eq!(
        out[36..44],
        (-1i64).to_le_bytes(),
        "no row was there: {out:?}"
    );
    let out = run(
        &mut chain,
        Script::new()
            .open(&prefix)
            .u32(18)
            .u32(handles[0])
            .bytes(b"k")
            .u32(5)
            .u32(0),
    );
    assert_eq!(out[36..44], 5u64.to_le_bytes(), "{out:?}");
    assert_eq!(&out[44..49], b"value");
    // The row is under the prefix asked for
    let bc = chain.block();
    let mut at = prefix.clone();
    at.push(b'k');
    assert_eq!(
        bc.db.kv_get_raw(DbId::Service, &at).unwrap().as_deref(),
        Some(&b"value"[..])
    );
}

// A HANDLE IT GRANTED IS THE CALLER'S ALONE (gofractally/psibase#2725). What
// `open` exports is a copy for the caller to take; `db` keeps no handle of
// its own after the call. A service has 62 handles of its own in a
// transaction (`WasmConfigRow::MAX_HANDLES`, 64, less the two it starts
// with), and `db` is one instance for all its callers there, so a handle it
// kept for each call would bound the opens of a whole transaction at 62,
// whoever asked and whatever they closed.
#[test]
fn db_keeps_no_handle_of_a_table_it_opened_for_a_caller() {
    let mut chain = Chain::new("db-opens");
    let prefix = key("conformcap");
    // One open: the handle taken (the first after the two the caller
    // starts with, 2) and closed
    let open_and_close = |script: Script| script.open(&prefix).u32(13).u32(2);
    let run = |chain: &mut Chain, script: Script| {
        chain.act(
            DbMode::transaction(),
            Action {
                sender: account("conformcap"),
                service: account("conformcap"),
                method: MethodNumber::from("run"),
                rawData: script.0.into(),
            },
        )
    };
    let one = run(&mut chain, open_and_close(Script::new())).unwrap();
    assert_eq!(one[..12], [4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], "{one:?}");
    // This many opens in one action, so in one transaction: each handle but
    // the last is closed before the next open, so the caller never holds
    // more than one, and every open is answered as the first was (closing
    // adds nothing to the output)
    for opens in [64usize, 65, 201] {
        let script = (1..opens)
            .fold(Script::new(), |script, _| open_and_close(script))
            .open(&prefix);
        let out = run(&mut chain, script).unwrap_or_else(|e| panic!("{opens} opens: {e}"));
        assert!(out == one.repeat(opens), "{opens} opens: {out:?}");
    }
}

// A HANDLE A SERVICE STARTS WITH IS HANDED ON AS A COPY OF THE CALLER'S
// (gofractally/psibase#3406, rule 13). `conformcap` exports its handle 0,
// its own rows, and calls `root` (the same module under another account):
// what `root` imports is an ordinary handle of its own table, number 2,
// and a row it puts through it is under `conformcap`'s 8 bytes, not its
// own. The copy of handle 1 is to read, as handle 1 is: `root`'s put
// through it is refused, in words that name `conformcap`'s 7 bytes.
#[test]
fn a_starting_handle_is_exported_as_a_copy_of_the_callers() {
    let mut chain = Chain::new("starting-export");
    let caller_key = key("conformcap");
    let callee_key = key("root");
    let run = |chain: &mut Chain, script: Script| {
        chain.act(
            DbMode::transaction(),
            Action {
                sender: account("conformcap"),
                service: account("conformcap"),
                method: MethodNumber::from("run"),
                rawData: script.0.into(),
            },
        )
    };
    // What `root` does: it takes what was exported for it (16 bytes of
    // the list), puts a row through number 2, and closes number 2
    let callee = |row: &[u8]| {
        Script::new()
            .u32(15)
            .u32(16)
            .u32(16)
            .u32(2)
            .bytes(row)
            .bytes(b"from root")
            .u32(0)
            .u32(13)
            .u32(2)
    };
    // What `conformcap` does: it exports this handle, calls `root` (40
    // bytes of what it returns), and reads row `x` through its handle 0
    let caller = |handle: u32, inner: Script| {
        Script::new()
            .u32(14)
            .bytes(&psio::to_pssz(&vec![handle]))
            .u32(9)
            .u64(account("conformcap").value)
            .u64(account("root").value)
            .u64(MethodNumber::from("run").value)
            .bytes(&inner.0)
            .u64(0)
            .u32(40)
            .u32(18)
            .u32(0)
            .bytes(b"x")
            .u32(16)
            .u32(0)
    };
    let out = run(&mut chain, caller(0, callee(b"x"))).unwrap();
    // `root` returned 32 bytes: the list it imported and its put's answer
    assert_eq!(out[..8], 32u64.to_le_bytes(), "{out:?}");
    let returned = &out[8..48];
    let size = u64::from_le_bytes(returned[..8].try_into().unwrap()) as usize;
    let handles: Vec<u32> = psio::from_pssz(&returned[8..8 + size]).unwrap();
    assert_eq!(handles, [2]);
    assert_eq!(returned[24..32], (-1i64).to_le_bytes(), "no row was there");
    // After the return `conformcap` reads the row through its handle 0
    assert_eq!(out[48..56], 9u64.to_le_bytes());
    assert_eq!(&out[56..65], b"from root");
    let bc = chain.block();
    let stored = |account: &[u8]| {
        bc.db
            .kv_get_raw(DbId::Service, &[account, b"x"].concat())
            .unwrap()
    };
    assert_eq!(stored(&caller_key).as_deref(), Some(&b"from root"[..]));
    assert_eq!(stored(&callee_key), None);
    drop(bc);

    let through_family = [&caller_key[7..], b"y"].concat();
    let family: String = caller_key[..7]
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect();
    assert_eq!(
        run(&mut chain, caller(1, callee(&through_family))),
        Err(format!(
            "Cannot write to this db handle db=0 prefix={family} mode=1"
        ))
    );
}

#[test]
fn the_header_reads_are_the_block_logs() {
    let mut chain = Chain::new("db-headers");
    for _ in 0..6 {
        let bc = chain.block();
        chain.finish(bc);
    }
    // What the log holds, read from under the service
    let bc = chain.block();
    let mut rows: Vec<(u32, Vec<u8>)> = Vec::new();
    for block_num in 0..64u32 {
        if let Some(row) = bc
            .db
            .kv_get_raw(DbId::BlockLog, &block_num.to_be_bytes())
            .unwrap()
        {
            rows.push((block_num, row.to_vec()));
        }
    }
    drop(bc);
    assert!(rows.len() >= 7, "{} rows", rows.len());
    let first = rows[0].0;
    let last = rows.last().unwrap().0;
    let expected: Vec<BlockHeaderRead> = rows
        .iter()
        .map(|(_, row)| {
            assert_eq!(row[0], 1);
            let size = u32::from_le_bytes(row[1..5].try_into().unwrap()) as usize;
            let header = row[5..5 + size].to_vec();
            BlockHeaderRead {
                id: psibase::block_id(&psio::from_pssz::<BlockHeader>(&header).unwrap()),
                header,
                size: row.len() as u32,
            }
        })
        .collect();

    // (each query makes a block of its own, after `last`)
    let range: Option<BlockLogRange> = chain.query("blockRange", Vec::new());
    let range = range.unwrap();
    assert_eq!(range.first, first);
    assert_eq!(range.last, last);

    for (i, (block_num, _)) in rows.iter().enumerate() {
        let one: Option<BlockHeaderRead> =
            chain.query("blockHeader", psio::to_pssz(&(*block_num,)));
        assert_eq!(one.as_ref(), Some(&expected[i]), "block {block_num}");
    }
    let none: Option<BlockHeaderRead> = chain.query("blockHeader", psio::to_pssz(&(1_000_000u32,)));
    assert_eq!(none, None);

    let all: Vec<BlockHeaderRead> = chain.query("blockHeaders", psio::to_pssz(&(first, 7u32)));
    assert_eq!(all, expected[..7]);
    let some: Vec<BlockHeaderRead> = chain.query("blockHeaders", psio::to_pssz(&(first + 2, 3u32)));
    assert_eq!(some, expected[2..5]);
    let none: Vec<BlockHeaderRead> = chain.query("blockHeaders", psio::to_pssz(&(first, 0u32)));
    assert!(none.is_empty());
    let none: Vec<BlockHeaderRead> =
        chain.query("blockHeaders", psio::to_pssz(&(1_000_000u32, 5u32)));
    assert!(none.is_empty());

    // To the newest block: its id is the status row's, not the next block's
    let to_end: Vec<BlockHeaderRead> =
        chain.query("blockHeaders", psio::to_pssz(&(first, 1024u32)));
    assert!(to_end.len() > rows.len());
    for pair in to_end.windows(2) {
        let next: BlockHeader = psio::from_pssz(&pair[1].header).unwrap();
        assert_eq!(next.previous, pair[0].id);
    }
    let newest = to_end.last().unwrap();
    assert_eq!(
        newest.id,
        psibase::block_id(&psio::from_pssz::<BlockHeader>(&newest.header).unwrap())
    );

    // A transaction is given no header
    let error = chain
        .act(
            DbMode::transaction(),
            Action {
                sender: account("alice"),
                service: account("db"),
                method: MethodNumber::from("blockRange"),
                rawData: Vec::new().into(),
            },
        )
        .unwrap_err();
    println!("in a transaction: {error}");
}

// ---------------------------------------------------------------------
// accounts

use psibase::services::accounts::{Account, NewAccountMode};

fn acc(chain: &mut Chain, sender: &str, method: &str, args: Vec<u8>) -> Result<Vec<u8>, String> {
    chain.call(sender, "accounts", method, args)
}

/// The accounts whose `authSequence` the last action said moved
/// (gofractally/psibase#3381): the accounts service's UI events in that
/// action's block, in order. Each is the event of bit 3 (`AuthSeqMoved`),
/// names one account and is for that account alone.
fn auth_seq_moved(chain: &Chain) -> Vec<AccountNumber> {
    chain
        .events
        .iter()
        // (a UI event: kind 0)
        .filter(|e| e.service == account("accounts") && e.kind == 0)
        .map(|e| {
            let event = psibase::unpack_event(&e.event).expect("an event the node takes");
            assert_eq!(event.r#type, 1 << 3);
            let (said,): (AccountNumber,) = psio::from_pssz(&event.data).unwrap();
            assert_eq!(event.readers, Some(vec![said]), "for the account alone");
            said
        })
        .collect()
}

fn new_account(
    chain: &mut Chain,
    sender: &str,
    name: &str,
    auth: &str,
    mode: NewAccountMode,
) -> Result<Vec<u8>, String> {
    acc(
        chain,
        sender,
        "newAccount",
        psio::to_pssz(&(account(name), account(auth), mode)),
    )
}

fn get_account(chain: &mut Chain, name: &str) -> Option<(AccountNumber, AccountNumber, u64, u32)> {
    let answer = acc(
        chain,
        "alice",
        "getAccount",
        psio::to_pssz(&(account(name),)),
    )
    .unwrap();
    let row: Option<Account> = psio::from_pssz(&answer).unwrap();
    row.map(|row| {
        (
            row.accountNum,
            row.authService,
            row.authSequence,
            row.txSequence,
        )
    })
}

/// The account's row as `getAccount` answers it, whole.
fn account_row(chain: &mut Chain, id: AccountNumber) -> Option<Account> {
    let answer = acc(chain, "alice", "getAccount", psio::to_pssz(&(id,))).unwrap();
    psio::from_pssz(&answer).unwrap()
}

/// Whether the accounts service holds `name`: the bit of its row.
fn account_held(chain: &mut Chain, name: &str) -> bool {
    let answer = acc(
        chain,
        "alice",
        "getAccount",
        psio::to_pssz(&(account(name),)),
    )
    .unwrap();
    let row: Option<Account> = psio::from_pssz(&answer).unwrap();
    row.unwrap().state & psibase::services::accounts::HELD != 0
}

// Seed each side independently to model a pre-existing reservation, a
// colliding ID, or a damaged index. No real colliding pair is necessary.
fn check_unique_registration(chain: &mut Chain, name: &str, spelling: &[u8]) {
    use NewAccountMode::*;
    let id = account(name);
    let primary = psio::to_key(&(account("accounts"), 1u16, 0u8, id));
    let change = |chain: &mut Chain, key: &[u8], value: Option<&[u8]>| {
        let bc = chain.block();
        let session = bc.db.start_write(chain.writer.clone()).unwrap();
        if let Some(value) = value {
            bc.db.kv_put_raw(DbId::Service, key, value).unwrap();
        } else {
            bc.db.kv_remove_raw(DbId::Service, key).unwrap();
        }
        session.commit().unwrap();
        chain.finish(bc);
    };
    let register = |chain: &mut Chain, mode: NewAccountMode| {
        let data = psio::to_pssz(&(name.to_string(), account("auth-any"), mode));
        acc(chain, "alice", "newNamed", data)
    };
    let reject = |chain: &mut Chain, message: &str| {
        for mode in [RequireNew, MatchExisting, KeepExisting] {
            refused_by("accounts", register(chain, mode), message);
        }
    };
    change(chain, spelling, Some(&[]));
    reject(chain, "account name already exists");
    assert!(get_account(chain, name).is_none());
    change(chain, spelling, None);
    let mut existing = Account {
        accountNum: id,
        authService: account("auth-any"),
        authSequence: 0,
        txSequence: 0,
        fullName: psibase::pack_account_name("someotherreservedname"),
        state: 0,
    };
    change(chain, &primary, Some(&psio::to_pssz(&existing)));
    reject(chain, "account number collision");
    existing.fullName = psibase::pack_account_name(name);
    existing.accountNum = account("someoneelse");
    change(chain, &primary, Some(&psio::to_pssz(&existing)));
    reject(chain, "account number collision");
    existing.accountNum = id;
    change(chain, &primary, Some(&psio::to_pssz(&existing)));
    reject(chain, "invalid account name index");
    change(chain, spelling, Some(&[1]));
    reject(chain, "invalid account name index");
    change(chain, spelling, Some(&[]));
    for mode in [KeepExisting, MatchExisting] {
        assert_eq!(register(chain, mode).unwrap(), psio::to_pssz(&false));
    }
    refused_by(
        "accounts",
        register(chain, RequireNew),
        "account already exists",
    );
    change(chain, &primary, None);
    change(chain, spelling, None);
}

fn register_and_check_name(chain: &mut Chain) -> (&'static str, AccountNumber, String) {
    use NewAccountMode::*;
    acc(chain, "accounts", "init", Vec::new()).unwrap();
    let name = "abcdefghijklmnopqrstuvwx";
    let id = account(name);
    assert!(id.is_hashed());
    let mut key = psio::to_key(&(account("accounts"), 3u16, 0u8));
    for first in (12u16..36).step_by(3) {
        key.extend_from_slice(&(first * 38 * 38 + (first + 1) * 38 + first + 2).to_be_bytes());
    }
    check_unique_registration(chain, name, &key);
    let args = |s: &str| psio::to_pssz(&(s.to_string(), account("auth-any"), RequireNew));
    refused_by(
        "accounts",
        new_account(chain, "alice", name, "auth-any", RequireNew),
        "invalid account name",
    );
    refused_by(
        "accounts",
        acc(chain, "alice", "newNamed", args(&id.to_string())),
        "invalid account name",
    );
    refused_by(
        "accounts",
        acc(chain, "alice", "newNamed", args("x-abcdefghijklmnopqrstuv")),
        "The 'x-' account prefix is reserved for infrastructure providers",
    );
    assert_eq!(
        acc(chain, "alice", "newNamed", args(name)).unwrap(),
        psio::to_pssz(&true)
    );
    // TWO REAL SPELLINGS OF ONE NUMBER. A hashed number keeps 55 bits of
    // XXH64, and a second name with the same 55 bits is found in about a
    // second (these two pairs were). The first spelling registered holds
    // the number: the second is refused in every mode, and the row keeps
    // the first spelling.
    for (first, second) in [
        (name, "76igmfir3jka7u8jv522o588"),
        ("erlf0wfqr4zea2ig5j3dtmg6", "grryhn4d3x0"),
    ] {
        assert_ne!(first, second);
        assert_eq!(account(first), account(second));
        assert!(account(first).is_hashed());
        if first != name {
            assert_eq!(
                acc(chain, "alice", "newNamed", args(first)).unwrap(),
                psio::to_pssz(&true)
            );
        }
        for mode in [RequireNew, MatchExisting, KeepExisting] {
            let data = psio::to_pssz(&(second.to_string(), account("auth-any"), mode));
            refused_by(
                "accounts",
                acc(chain, "alice", "newNamed", data),
                "account number collision",
            );
        }
        let data = acc(
            chain,
            "alice",
            "getAccount",
            psio::to_pssz(&(account(second),)),
        )
        .unwrap();
        let row = psio::from_pssz::<Option<Account>>(&data).unwrap().unwrap();
        assert_eq!(row.numbered_name(&row), first);
        assert_eq!(row.fullName, psibase::pack_account_name(first));
    }
    // A sub-account's row does not hold the primary's name: the name its
    // number is written as is the primary's, from the primary's row, and
    // its own `fullName` is 0 until the primary names it (`setSubName`).
    let child = format!("{name}+255");
    new_account(chain, name, &child, "auth-any", RequireNew).unwrap();
    let primary = account_row(chain, account(name)).unwrap();
    for spelling in [name, child.as_str()] {
        let row = account_row(chain, account(spelling)).unwrap();
        assert_eq!(row.numbered_name(&primary), spelling);
        assert_eq!(row.display_name(&primary), spelling);
        let own = if spelling == name {
            psibase::pack_account_name(name)
        } else {
            0
        };
        assert_eq!(row.fullName, own, "{spelling}");
    }
    // A range query can reconstruct both account numbers from keys alone.
    let bc = chain.block();
    assert_eq!(
        bc.db.kv_get_raw(DbId::Service, &key).unwrap(),
        Some(Vec::new())
    );
    key.extend_from_slice(&[0, 255]);
    assert_eq!(
        bc.db.kv_get_raw(DbId::Service, &key).unwrap(),
        Some(Vec::new())
    );
    drop(bc);
    (name, id, child)
}

#[test]
fn hashed_account_row_and_index() {
    register_and_check_name(&mut Chain::new("accounts"));
}

/// What the accounts query service (`accounts+1`) answers to this query:
/// the member `data` of its answer, which has no errors
fn accounts_query(chain: &mut Chain, text: &str) -> serde_json::Value {
    let request = psibase::HttpRequest {
        host: "accounts.test".into(),
        method: "POST".into(),
        target: "/graphql".into(),
        contentType: "application/graphql".into(),
        headers: vec![],
        body: text.as_bytes().to_vec(),
    };
    let bytes = chain
        .act(
            DbMode::rpc(),
            Action {
                sender: account("http-server"),
                service: account("accounts+1"),
                method: MethodNumber::from("serveSys"),
                rawData: psio::to_pssz(&(request,)),
            },
        )
        .unwrap();
    let reply = psio::from_pssz::<Option<psibase::HttpReply>>(&bytes)
        .unwrap()
        .unwrap();
    let response: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
    assert_eq!(reply.status, 200, "{response}");
    assert!(response.get("errors").is_none(), "{response}");
    response["data"].clone()
}

/// THE FIRST PART OF THE TEST BELOW, on a chain whose `accounts+1` is the
/// query service written in C++ (RAccounts): a long name, which is
/// hashed, and its sub-account 255 are registered and held row by row
/// (`register_and_check_name`), and the query service then answers for
/// both by the name of the number: asked by number, by name, among other
/// names, as a held account, and page by page of the names of a prefix.
/// Returns the long name and its sub-account's.
fn the_query_service_answers_by_name(chain: &mut Chain) -> (&'static str, String) {
    let (name, id, child) = register_and_check_name(chain);
    // The spelling index must go from a hashed primary and its child
    // to a numerically smaller ID. Neither neighboring prefix belongs.
    let later = "abcdezzz";
    assert!(name < later && id > account(later));
    for other in ["abcddzzz", later, "abcdface"] {
        new_account(
            chain,
            "alice",
            other,
            "auth-any",
            NewAccountMode::RequireNew,
        )
        .unwrap();
    }
    acc(
        chain,
        "accounts",
        "freeze",
        psio::to_pssz(&(vec![account(&child)], None::<String>)),
    )
    .unwrap();
    let mut query = |text: &str| accounts_query(chain, text);
    let result = query(&format!(
        r#"{{accountNames(accountNames:["{id}","{id}+255","nobody"])
        getAccount(accountName:"{name}"){{accountNum authService}}}}"#
    ));
    assert_eq!(
        result["accountNames"],
        serde_json::json!([name, child, null])
    );
    assert_eq!(result["getAccount"]["accountNum"], name);
    // TODO(cpp-catch-up): the C++ form of accounts does not set the bit
    // of the row that RAccounts lists the frozen accounts by.
    let frozen = query(r#"{frozenAccounts(first:1){edges{node{account authService}}}}"#);
    assert_eq!(
        frozen["frozenAccounts"]["edges"][0]["node"],
        serde_json::json!({"account":child, "authService":"auth-any"})
    );
    let mixed = query(&format!(
        r#"{{getAccounts(accountNames:["db","{name}","{child}","nobody"]){{accountNum}}}}"#
    ));
    assert_eq!(
        mixed["getAccounts"],
        serde_json::json!([{"accountNum":"db"}, {"accountNum":name}, {"accountNum":child}, null])
    );
    let invalid = query(r#"{accountsByPre(prefix:"a--",first:1){edges{node{accountNum}}}}"#);
    assert_eq!(invalid["accountsByPre"]["edges"], serde_json::json!([]));
    let first = query(
        r#"{accountsByPre(prefix:"abcde",first:1){edges{node{accountNum}} pageInfo{endCursor hasNextPage}}}"#,
    );
    let page = &first["accountsByPre"];
    assert_eq!(page["edges"][0]["node"]["accountNum"], name);
    assert_eq!(page["pageInfo"]["hasNextPage"], true);
    let cursor = &page["pageInfo"]["endCursor"];
    assert!(cursor.is_string());
    let second = query(&format!(
        r#"{{accountsByPre(prefix:"abcde",first:1,after:{cursor}){{edges{{node{{accountNum}}}} pageInfo{{endCursor hasNextPage}}}}}}"#
    ));
    assert_eq!(
        second["accountsByPre"]["edges"][0]["node"]["accountNum"],
        child
    );
    assert_eq!(second["accountsByPre"]["pageInfo"]["hasNextPage"], true);
    let next_cursor = &second["accountsByPre"]["pageInfo"]["endCursor"];
    assert!(next_cursor.is_string());
    assert_ne!(cursor, next_cursor);
    let third = query(&format!(
        r#"{{accountsByPre(prefix:"abcde",first:1,after:{next_cursor}){{edges{{node{{accountNum}}}} pageInfo{{hasNextPage}}}}}}"#
    ));
    assert_eq!(
        third["accountsByPre"]["edges"][0]["node"]["accountNum"],
        later
    );
    assert_eq!(third["accountsByPre"]["pageInfo"]["hasNextPage"], false);
    (name, child)
}

/// The modules a build of the C++ services left in the folder
/// `PSIBASE_ACCOUNT_WASM` names (the main build folder), by their names.
/// The ctest entry `rust-node-cpp-raccounts` (rust/CMakeLists.txt) names
/// that folder and runs the test below.
fn built_cpp_module(name: &str) -> Vec<u8> {
    let dir = std::path::PathBuf::from(std::env::var_os("PSIBASE_ACCOUNT_WASM").unwrap());
    std::fs::read(dir.join(format!("{name}.wasm"))).unwrap()
}

/// THE PAIR EVERY BUILD PACKS: the Rust form of accounts (the stored
/// module) and the query service written in C++, which has no Rust form
/// and reads the rows the Rust form writes. The body above, and then:
///
/// THE TEXT BEFORE `+N` IS THE NAME IN THE PRIMARY'S ROW, WHATEVER THE
/// SUB-ACCOUNT IS NAMED. The long name's sub-account 255 is named after
/// another account, which has a sub-account 255 of its own: each of the
/// two is still answered, and found, by its own primary's name and its
/// number, and neither by the other's.
///
/// Fails on a query service that takes the text from the sub-account's
/// own row: that row holds the label (nothing at first), so the
/// sub-account was written `+255`, and once named as the sub-account 255
/// of the account it is named after.
#[test]
#[ignore = "set PSIBASE_ACCOUNT_WASM to the CMake directory with Db and RAccounts WASM"]
fn the_cpp_query_service_names_a_sub_account_by_its_primarys_row() {
    let mut chain = Chain::with_services(
        "accounts-query",
        wat::parse_str(TRANSACT_WAT).unwrap(),
        false,
        vec![
            ("db", CodeRow::IS_PRIVILEGED, built_cpp_module("Db")),
            ("accounts+1", 0, built_cpp_module("RAccounts")),
        ],
        |_| {},
    );
    let (name, child) = the_query_service_answers_by_name(&mut chain);
    // (an account the body made, and its sub-account of the same number)
    let other = "abcdezzz";
    let others = format!("{other}+255");
    new_account(
        &mut chain,
        other,
        &others,
        "auth-any",
        NewAccountMode::RequireNew,
    )
    .unwrap();
    assert_eq!(
        set_sub_name(&mut chain, account(name), account(&child), other),
        Ok(Vec::new())
    );
    assert_eq!(
        get_sub(&mut chain, account(name), other),
        Ok(Some(account(&child)))
    );
    let (id, other_id) = (account(&child), account(&others));
    let named = accounts_query(
        &mut chain,
        &format!(r#"{{accountNames(accountNames:["{id}","{other_id}"])}}"#),
    );
    assert_eq!(named["accountNames"], serde_json::json!([child, others]));
    for (asked, auth) in [(&child, "auth-any"), (&others, "auth-any")] {
        let found = accounts_query(
            &mut chain,
            &format!(r#"{{getAccount(accountName:"{asked}"){{accountNum authService}}}}"#),
        );
        assert_eq!(
            found["getAccount"],
            serde_json::json!({"accountNum":asked, "authService":auth}),
            "{asked}"
        );
    }
    // The held sub-account is listed by that name still
    let frozen = accounts_query(
        &mut chain,
        r#"{frozenAccounts(first:1){edges{node{account}}}}"#,
    );
    assert_eq!(
        frozen["frozenAccounts"]["edges"][0]["node"]["account"],
        child
    );
    // ... and the names of the prefix are the same four, in their order:
    // the label is no name of the index
    let page = accounts_query(
        &mut chain,
        r#"{accountsByPre(prefix:"abcde",first:10){edges{node{accountNum}}}}"#,
    );
    let listed: Vec<&str> = page["accountsByPre"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| edge["node"]["accountNum"].as_str().unwrap())
        .collect();
    assert_eq!(listed, [name, child.as_str(), other, others.as_str()]);
}

#[test]
fn accounts_its_rows_checks_and_texts() {
    let mut chain = Chain::new("accounts");
    let yes: Result<Vec<u8>, String> = Ok(psio::to_pssz(&true));
    let no: Result<Vec<u8>, String> = Ok(psio::to_pssz(&false));
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let no_refusal =
        |result: Result<Vec<u8>, String>, text: &str| refused_by("accounts", result, text);
    use NewAccountMode::*;

    no_refusal(
        new_account(&mut chain, "accounts", "alice", "auth-any", RequireNew),
        "not started",
    );

    // init: every account with code, under auth-delg; a second init changes nothing
    assert_eq!(acc(&mut chain, "alice", "init", Vec::new()), nothing);
    for name in [
        "transact",
        "db",
        "accounts",
        "setcode",
        "producers",
        "auth-any",
        "auth-none",
        "cpu-limit",
        "conformcap",
        "root",
    ] {
        assert_eq!(
            get_account(&mut chain, name),
            Some((account(name), account("auth-delg"), 0, 0)),
            "{name}"
        );
    }
    assert_eq!(get_account(&mut chain, "alice"), None);
    assert_eq!(acc(&mut chain, "alice", "init", Vec::new()), nothing);
    // The rows as they lie in the service database: status (table 0, a
    // singleton) and one account (table 1)
    let bc = chain.block();
    let mut key = account("accounts").value.to_be_bytes().to_vec();
    key.extend_from_slice(&[0, 0, 0]);
    assert_eq!(
        bc.db.kv_get_raw(DbId::Service, &key).unwrap().as_deref(),
        Some(&psio::to_pssz(&(10u32,))[..])
    );
    let mut key = account("accounts").value.to_be_bytes().to_vec();
    key.extend_from_slice(&[0, 1, 0]);
    key.extend_from_slice(&account("db").value.to_be_bytes());
    assert_eq!(
        bc.db.kv_get_raw(DbId::Service, &key).unwrap().as_deref(),
        Some(
            &psio::to_pssz(&(
                account("db"),
                account("auth-delg"),
                0u64,
                0u32,
                psibase::pack_account_name("db"),
                0u8
            ))[..]
        )
    );
    drop(bc);

    // newAccount: the name checks, in order
    no_refusal(
        acc(
            &mut chain,
            "accounts",
            "newAccount",
            psio::to_pssz(&(AccountNumber::new(0), account("auth-any"), RequireNew)),
        ),
        "invalid account name",
    );
    no_refusal(
        new_account(&mut chain, "bob", "alice", "auth-any", RequireNew),
        "account name must be at least 8 characters: alice",
    );
    no_refusal(
        new_account(&mut chain, "bob", "x-provider", "auth-any", RequireNew),
        "The 'x-' account prefix is reserved for infrastructure providers",
    );
    no_refusal(
        new_account(&mut chain, "bob", "longname+1", "auth-any", RequireNew),
        "Subaccounts can only be created by the primary account",
    );
    no_refusal(
        new_account(&mut chain, "bob", "longname1", "nobody", RequireNew),
        "unknown auth service",
    );
    assert_eq!(
        new_account(&mut chain, "accounts", "alice", "auth-any", RequireNew),
        yes
    );
    assert_eq!(
        new_account(&mut chain, "bob", "longname1", "auth-any", RequireNew),
        yes
    );
    assert_eq!(
        new_account(
            &mut chain,
            "longname1",
            "longname1+1",
            "auth-any",
            RequireNew
        ),
        yes
    );
    assert_eq!(
        get_account(&mut chain, "alice"),
        Some((account("alice"), account("auth-any"), 0, 0))
    );

    // an account that exists
    no_refusal(
        new_account(&mut chain, "accounts", "alice", "auth-any", RequireNew),
        "account already exists",
    );
    no_refusal(
        new_account(&mut chain, "accounts", "alice", "auth-none", MatchExisting),
        "account already exists",
    );
    assert_eq!(
        new_account(&mut chain, "accounts", "alice", "auth-any", MatchExisting),
        no
    );
    assert_eq!(
        new_account(&mut chain, "accounts", "alice", "auth-none", KeepExisting),
        no
    );
    // (the name checks come before the look for the row)
    no_refusal(
        new_account(&mut chain, "bob", "alice", "auth-any", KeepExisting),
        "account name must be at least 8 characters: alice",
    );

    // preapproveAcc
    no_refusal(
        acc(
            &mut chain,
            "bob",
            "preapproveAcc",
            psio::to_pssz(&(account("carolina"),)),
        ),
        "unauthorized",
    );
    no_refusal(
        acc(
            &mut chain,
            "bob",
            "preapproveAcc",
            psio::to_pssz(&(account("x-carol"),)),
        ),
        "The 'x-' account prefix is reserved for infrastructure providers",
    );
    no_refusal(
        acc(
            &mut chain,
            "bob",
            "preapproveAcc",
            psio::to_pssz(&(account("alice+2"),)),
        ),
        "subaccount alice+2 can only be created by alice",
    );
    // (no account has this by its name: gofractally/psibase#3441)
    no_refusal(
        acc(
            &mut chain,
            "namemarket",
            "preapproveAcc",
            psio::to_pssz(&(account("carolina"),)),
        ),
        "unauthorized",
    );
    assert_eq!(
        acc(
            &mut chain,
            "accounts",
            "preapproveAcc",
            psio::to_pssz(&(account("carolina"),))
        ),
        nothing
    );

    // exists, getAuthOf
    assert_eq!(
        acc(
            &mut chain,
            "bob",
            "exists",
            psio::to_pssz(&(account("alice"),))
        ),
        yes
    );
    assert_eq!(
        acc(
            &mut chain,
            "bob",
            "exists",
            psio::to_pssz(&(account("zed"),))
        ),
        no
    );
    assert_eq!(
        acc(
            &mut chain,
            "bob",
            "getAuthOf",
            psio::to_pssz(&(account("alice"),))
        ),
        Ok(psio::to_pssz(&account("auth-any")))
    );
    no_refusal(
        acc(
            &mut chain,
            "bob",
            "getAuthOf",
            psio::to_pssz(&(account("zed"),)),
        ),
        "account zed does not exist",
    );

    // useTxSeq
    no_refusal(
        acc(
            &mut chain,
            "bob",
            "useTxSeq",
            psio::to_pssz(&(account("alice"), 1u32)),
        ),
        "only transact may use a transaction sequence",
    );
    assert_eq!(
        acc(
            &mut chain,
            "transact",
            "useTxSeq",
            psio::to_pssz(&(account("alice"), 5u32))
        ),
        Ok(psio::to_pssz(&account("auth-any")))
    );
    for sequence in [5u32, 2] {
        no_refusal(
            acc(&mut chain, "transact", "useTxSeq", psio::to_pssz(&(account("alice"), sequence))),
            &format!("transaction sequence {sequence} is not above the last of alice, 5: this or a later transaction of the account was applied"),
        );
    }
    no_refusal(
        acc(
            &mut chain,
            "transact",
            "useTxSeq",
            psio::to_pssz(&(account("zed"), 1u32)),
        ),
        "account zed does not exist",
    );
    assert_eq!(
        get_account(&mut chain, "alice"),
        Some((account("alice"), account("auth-any"), 0, 5))
    );

    // setAuthServ asks the auth service (canAuthUserSys), then counts
    assert_eq!(
        acc(
            &mut chain,
            "alice",
            "setAuthServ",
            psio::to_pssz(&(account("auth-none"),))
        ),
        nothing
    );
    // ... and says that the number moved, to the account
    assert_eq!(auth_seq_moved(&chain), [account("alice")]);
    assert_eq!(
        get_account(&mut chain, "alice"),
        Some((account("alice"), account("auth-none"), 1, 5))
    );
    no_refusal(
        acc(
            &mut chain,
            "zed",
            "setAuthServ",
            psio::to_pssz(&(account("auth-none"),)),
        ),
        "account zed does not exist",
    );
    // incAuthSeq: the account's auth service only
    assert_eq!(
        acc(
            &mut chain,
            "bob",
            "incAuthSeq",
            psio::to_pssz(&(account("alice"),))
        ),
        nothing
    );
    // (nothing moved, and nothing is said)
    assert_eq!(auth_seq_moved(&chain), []);
    assert_eq!(
        get_account(&mut chain, "alice"),
        Some((account("alice"), account("auth-none"), 1, 5))
    );
    assert_eq!(
        acc(
            &mut chain,
            "auth-none",
            "incAuthSeq",
            psio::to_pssz(&(account("alice"),))
        ),
        nothing
    );
    assert_eq!(auth_seq_moved(&chain), [account("alice")]);
    assert_eq!(
        get_account(&mut chain, "alice"),
        Some((account("alice"), account("auth-none"), 2, 5))
    );

    // The accounts service is no account's auth service: not chosen, not
    // given to a new account, and it says so to whoever asks
    const NOT_AN_AUTH_SERVICE: &str = "accounts cannot be an account's auth service";
    no_refusal(
        acc(
            &mut chain,
            "alice",
            "setAuthServ",
            psio::to_pssz(&(account("accounts"),)),
        ),
        NOT_AN_AUTH_SERVICE,
    );
    no_refusal(
        new_account(&mut chain, "bob", "longname2", "accounts", RequireNew),
        NOT_AN_AUTH_SERVICE,
    );
    no_refusal(
        acc(
            &mut chain,
            "bob",
            "canAuthUserSys",
            psio::to_pssz(&(account("alice"),)),
        ),
        NOT_AN_AUTH_SERVICE,
    );
    assert_eq!(
        get_account(&mut chain, "alice"),
        Some((account("alice"), account("auth-none"), 2, 5))
    );
    assert_eq!(get_account(&mut chain, "longname2"), None);

    // decider: the auth service of an account that is not held
    let who = |name: &str| psio::to_pssz(&(account(name),));
    let is = |name: &str| -> Result<Vec<u8>, String> { Ok(psio::to_pssz(&account(name))) };
    assert_eq!(
        acc(&mut chain, "bob", "decider", who("longname1")),
        is("auth-any")
    );
    no_refusal(
        acc(&mut chain, "bob", "decider", who("zed")),
        "account zed does not exist",
    );

    // freeze and unfreeze: a bit of the account's row. The auth service
    // stays, the number does not move and nothing is said of it.
    let both = psio::to_pssz(&(vec![account("longname1")], Some("why".to_string())));
    no_refusal(
        acc(&mut chain, "bob", "freeze", both.clone()),
        "unauthorized",
    );
    no_refusal(
        acc(&mut chain, "bob", "unfreeze", both.clone()),
        "unauthorized",
    );
    no_refusal(
        acc(
            &mut chain,
            "accounts",
            "freeze",
            psio::to_pssz(&(vec![account("zed")], None::<String>)),
        ),
        "account zed does not exist",
    );
    let unchanged = Some((account("longname1"), account("auth-any"), 0, 0));
    assert!(!account_held(&mut chain, "longname1"));
    for _again in 0..2 {
        assert_eq!(acc(&mut chain, "accounts", "freeze", both.clone()), nothing);
        assert_eq!(auth_seq_moved(&chain), []);
        assert_eq!(get_account(&mut chain, "longname1"), unchanged);
        assert!(account_held(&mut chain, "longname1"));
    }
    // (the row as it lies: the bit is its last byte)
    let bc = chain.block();
    let mut key = account("accounts").value.to_be_bytes().to_vec();
    key.extend_from_slice(&[0, 1, 0]);
    key.extend_from_slice(&account("longname1").value.to_be_bytes());
    assert_eq!(
        bc.db.kv_get_raw(DbId::Service, &key).unwrap().as_deref(),
        Some(
            &psio::to_pssz(&(
                account("longname1"),
                account("auth-any"),
                0u64,
                0u32,
                psibase::pack_account_name("longname1"),
                1u8
            ))[..]
        )
    );
    drop(bc);

    // While it is held the accounts service decides for it: `decider`
    // and `useTxSeq` answer `accounts`, `getAuthOf` the auth service
    // still. Its sub-account is not held.
    assert_eq!(
        acc(&mut chain, "bob", "decider", who("longname1")),
        is("accounts")
    );
    assert_eq!(
        acc(&mut chain, "bob", "getAuthOf", who("longname1")),
        is("auth-any")
    );
    assert_eq!(
        acc(&mut chain, "bob", "decider", who("longname1+1")),
        is("auth-any")
    );
    let sequence = |name: &str, n: u32| psio::to_pssz(&(account(name), n));
    assert_eq!(
        acc(&mut chain, "transact", "useTxSeq", sequence("longname1", 1)),
        is("accounts")
    );

    // ... and answers no to everything: to Transact in words a person
    // reads, to any other asker with a plain no
    const HELD_WORDS: &str =
        "longname1 is held: nothing can be done as it until the hold is released";
    let question = || auth_question(0, "longname1", NO_ACTION, &[], None);
    no_refusal(
        acc(&mut chain, "transact", "checkAuthSys", question()),
        HELD_WORDS,
    );
    assert_eq!(acc(&mut chain, "bob", "checkAuthSys", question()), no);
    let backers = psio::to_pssz(&(account("longname1"), vec![account("longname1")]));
    for method in ["isAuthSys", "isRejectSys"] {
        assert_eq!(
            acc(&mut chain, "bob", method, backers.clone()),
            no,
            "{method}"
        );
    }
    assert_eq!(
        acc(&mut chain, "bob", "getDlgsSys", who("longname1")),
        Ok(psio::to_pssz(&Vec::<AccountNumber>::new()))
    );

    // Its auth service can be set while it is held: the hold stays
    assert_eq!(
        acc(
            &mut chain,
            "longname1",
            "setAuthServ",
            psio::to_pssz(&(account("auth-none"),))
        ),
        nothing
    );
    assert!(account_held(&mut chain, "longname1"));
    assert_eq!(
        acc(&mut chain, "bob", "decider", who("longname1")),
        is("accounts")
    );
    let set = Some((account("longname1"), account("auth-none"), 1, 1));
    assert_eq!(get_account(&mut chain, "longname1"), set);

    // Released, and released again: the auth service decides, as it is now
    for _again in 0..2 {
        assert_eq!(
            acc(&mut chain, "accounts", "unfreeze", both.clone()),
            nothing
        );
        assert_eq!(auth_seq_moved(&chain), []);
        assert_eq!(get_account(&mut chain, "longname1"), set);
        assert!(!account_held(&mut chain, "longname1"));
    }
    assert_eq!(
        acc(&mut chain, "bob", "decider", who("longname1")),
        is("auth-none")
    );
    assert_eq!(
        acc(&mut chain, "transact", "useTxSeq", sequence("longname1", 2)),
        is("auth-none")
    );
}

// A NAME GIVES NO RIGHT TO PREAPPROVE (gofractally/psibase#3441).
// `preapproveAcc` frees a name from the rules `newAccount` holds an
// ordinary name to (eight characters at least). FAULT: it took the call
// from a sender NAMED `namemarket` as well as from the service itself, and
// nothing makes that account: it has ten characters, so `newAccount` gives
// it to whoever asks first, and its holder made any ordinary name of any
// length in two actions of one transaction (a preapproval stands until the
// transaction ends). The whole road here, each action as its sender, with
// the Rust Transact checking the authority.
#[test]
fn accounts_gives_no_short_name_through_an_account_named_namemarket() {
    let mut chain = chain_of_alice("accounts-namemarket");
    let new = |sender: &str, name: &str| {
        action(
            sender,
            "accounts",
            "newAccount",
            psio::to_pssz(&(
                account(name),
                account("auth-any"),
                NewAccountMode::RequireNew,
            )),
        )
    };
    let preapprove = |sender: &str, name: &str| {
        action(
            sender,
            "accounts",
            "preapproveAcc",
            psio::to_pssz(&(account(name),)),
        )
    };
    let bc = chain.block();
    bc.call_start_block().unwrap();
    // An ordinary account is refused a name of three characters
    assert_eq!(
        push(&bc, tapos_of(&chain, 5), vec![new("alice", "qzx")]),
        Err("account name must be at least 8 characters: qzx".to_string())
    );
    // and is given `namemarket`, as it is given any free name of ten
    assert_eq!(
        push(&bc, tapos_of(&chain, 5), vec![new("alice", "namemarket")]),
        Ok(vec![psio::to_pssz(&true)])
    );
    // The holder of that name preapproves nothing, so the short name is
    // not made by the action after it either. (The transaction is refused
    // whole: nothing of it is left to look for.)
    assert_eq!(
        push(
            &bc,
            tapos_of(&chain, 5),
            vec![preapprove("namemarket", "qzx"), new("namemarket", "qzx")]
        ),
        Err("unauthorized".to_string()),
        "preapproveAcc and newAccount of a short name, as the account `namemarket`"
    );
    chain.finish(bc);
}

// ONE ACTION THAT ASKS ABOUT MANY ACCOUNTS (gofractally/psibase#2725): a
// service that asks `exists` and `getAuthOf` about each member of a list
// (a shared account does, about every member, and again when its record
// changes) asks far more than 64 times in a transaction. Each call opens
// the account table for itself, through `db`; none of them leaves a handle
// open anywhere, so the count of the calls has no bound in the handles.
#[test]
fn accounts_answers_many_questions_in_one_transaction() {
    const QUESTIONS: u32 = 70;
    let mut chain = Chain::new("accounts-asked");
    assert_eq!(acc(&mut chain, "alice", "init", Vec::new()), Ok(Vec::new()));
    // The next call, this many times: conformcap asks accounts about `db`
    let ask = |script: Script, method: &str, answer_size: u32| {
        script
            .u32(34)
            .u32(QUESTIONS)
            .u32(9)
            .u64(account("conformcap").value)
            .u64(account("accounts").value)
            .u64(MethodNumber::from(method).value)
            .bytes(&psio::to_pssz(&(account("db"),)))
            .u64(0)
            .u32(answer_size)
    };
    let out = chain
        .act(
            DbMode::transaction(),
            Action {
                sender: account("conformcap"),
                service: account("conformcap"),
                method: MethodNumber::from("run"),
                rawData: ask(ask(Script::new(), "exists", 1), "getAuthOf", 8)
                    .0
                    .into(),
            },
        )
        .unwrap_or_else(|e| panic!("{QUESTIONS} of exists and of getAuthOf: {e}"));
    // Each answer: its size, and the value (true; the auth service)
    let mut exists = 1u64.to_le_bytes().to_vec();
    exists.push(1);
    let mut auth_of = 8u64.to_le_bytes().to_vec();
    auth_of.extend_from_slice(&psio::to_pssz(&account("auth-delg")));
    let mut expected = exists.repeat(QUESTIONS as usize);
    expected.extend(auth_of.repeat(QUESTIONS as usize));
    assert!(out == expected, "{out:?}");
}

// THE NAME A PRIMARY ACCOUNT GIVES A SUB-ACCOUNT (gofractally/psibase#3612).
// A sub-account is a number under its primary's. Its primary gives it a
// label (`setSubName`), which is kept in the sub-account's own row
// (`fullName`) and in an index of labels (table 4) that finds the
// sub-account by it (`getSub`). The row of a sub-account no longer holds
// its primary's name, and no sub-account is made without its primary's row.

/// An action of `accounts` sent by the account of this number
fn acc_as(
    chain: &mut Chain,
    sender: AccountNumber,
    method: &str,
    args: Vec<u8>,
) -> Result<Vec<u8>, String> {
    chain.act(
        DbMode::transaction(),
        Action {
            sender,
            service: account("accounts"),
            method: MethodNumber::from(method),
            rawData: args.into(),
        },
    )
}

/// `setSubName`, the action as the library's wrapper of the service packs
/// it (`psibase::services::accounts`): so the wrapper's declaration is held
/// to the service's.
fn set_sub_name(
    chain: &mut Chain,
    sender: AccountNumber,
    child: AccountNumber,
    label: &str,
) -> Result<Vec<u8>, String> {
    use psibase::ServiceWrapper;
    let action =
        psibase::services::accounts::Wrapper::pack_from(sender).setSubName(child, label.into());
    chain.act(DbMode::transaction(), action)
}

/// `getSub`, packed by the wrapper too
fn get_sub(
    chain: &mut Chain,
    parent: AccountNumber,
    label: &str,
) -> Result<Option<AccountNumber>, String> {
    use psibase::ServiceWrapper;
    let action = psibase::services::accounts::Wrapper::pack_from(account("alice"))
        .getSub(parent, label.into());
    chain
        .act(DbMode::transaction(), action)
        .map(|answer| psio::from_pssz(&answer).unwrap())
}

/// A row of the service database put or removed as it lies, in a block of
/// its own: what no action of a service does (a state a test starts from,
/// or damage).
fn put_raw(chain: &mut Chain, key: &[u8], value: Option<&[u8]>) {
    let bc = chain.block();
    let session = bc.db.start_write(chain.writer.clone()).unwrap();
    match value {
        Some(value) => bc.db.kv_put_raw(DbId::Service, key, value).unwrap(),
        None => bc.db.kv_remove_raw(DbId::Service, key).unwrap(),
    }
    session.commit().unwrap();
    chain.finish(bc);
}

/// An account's row put as it lies (table 1 of `accounts`)
fn put_account_row(chain: &mut Chain, row: &Account) {
    let key = psio::to_key(&(account("accounts"), 1u16, 0u8, row.accountNum));
    put_raw(chain, &key, Some(&psio::to_pssz(row)));
}

/// The table of the index of labels: table 4 of `accounts`
fn label_table() -> Vec<u8> {
    psio::to_key(&(account("accounts"), 4u16, 0u8))
}

/// The key of a label in the index: the table, the primary's number and
/// the packed label, each most significant byte first
fn label_key(primary: AccountNumber, label: &str) -> Vec<u8> {
    let mut key = label_table();
    key.extend_from_slice(&primary.value.to_be_bytes());
    key.extend_from_slice(&psibase::pack_account_name(label).to_be_bytes());
    key
}

/// Every row the index of labels holds under `primary`, in the order of
/// their keys: the key, whole, and the value
fn labels_of(chain: &Chain, primary: AccountNumber) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut under = label_table();
    under.extend_from_slice(&primary.value.to_be_bytes());
    let bc = chain.block();
    let mut rows = Vec::new();
    let mut from = under.clone();
    while let Some(row) = bc
        .db
        .kv_greater_equal_raw(DbId::Service, &from, under.len())
        .unwrap()
    {
        from = row.key.clone();
        from.push(0);
        rows.push((row.key, row.value));
    }
    rows
}

/// A chain with `accounts` started and these primary accounts registered
/// by name, each under `auth-any`
fn chain_with_primaries(name: &str, primaries: &[&str]) -> Chain {
    let mut chain = Chain::new(name);
    acc(&mut chain, "accounts", "init", Vec::new()).unwrap();
    for primary in primaries {
        let args = psio::to_pssz(&(
            primary.to_string(),
            account("auth-any"),
            NewAccountMode::RequireNew,
        ));
        assert_eq!(
            acc(&mut chain, "accounts", "newNamed", args),
            Ok(psio::to_pssz(&true)),
            "{primary}"
        );
    }
    chain
}

/// The primary makes its sub-account of this number, under `auth-any`
fn new_sub_account(chain: &mut Chain, child: AccountNumber) -> Result<Vec<u8>, String> {
    let args = psio::to_pssz(&(child, account("auth-any"), NewAccountMode::RequireNew));
    acc_as(chain, child.base(), "newAccount", args)
}

/// EVERY CASE OF THE VECTOR FILE (doc/consensus/vectors/sub-accounts.json,
/// `labels`), through the stored module of `accounts`. A case is one call
/// of `setSubName` by the primary, on a chain of its own: the primary is
/// registered by its name, the sub-account is made by `newAccount`, the
/// label it had is given by the same action, and the byte `state` of its
/// row is put as the case says (the action that sets its second bit is
/// not in this service yet). What the file says is held to what the chain
/// then holds: the row's `fullName`, every row of the index under the
/// primary, the rest of the row as it was, no event; or the refusal, and
/// nothing changed.
#[test]
fn a_sub_accounts_label_is_as_the_vectors_say() {
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/sub-accounts.json"
    ))
    .unwrap();
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let text = |case: &serde_json::Value, member: &str| case[member].as_str().unwrap().to_string();
    assert_eq!(file["labelTable"], hex(&label_table()));
    // The actions as the wrappers of the two services pack them: the
    // number and the arguments the file states
    {
        use psibase::services::accounts::Wrapper;
        use psibase::services::setcode::Wrapper as SetCode;
        use psibase::ServiceWrapper;
        let (bob, pit) = (account("bob"), "pit".to_string());
        let packed: Vec<serde_json::Value> = [
            (
                "setSubName",
                Wrapper::pack().setSubName(account("bob+2"), pit.clone()),
            ),
            ("getSub", Wrapper::pack().getSub(bob, pit)),
            ("codeChanged", Wrapper::pack().codeChanged(account("bob+2"))),
            (
                "setCodeByHash",
                SetCode::pack().setCodeByHash(account("bob+2"), [0x11; 32], 0, 1),
            ),
        ]
        .iter()
        .map(|(name, action)| {
            serde_json::json!({
                "action": name,
                "method": format!("{:016x}", action.method.value),
                "arguments": hex(&action.rawData),
            })
        })
        .collect();
        assert_eq!(serde_json::Value::Array(packed), file["calls"]);
    }
    let cases = file["labels"].as_array().unwrap();
    assert_eq!(
        cases
            .iter()
            .map(|case| text(case, "case"))
            .collect::<Vec<_>>(),
        [
            "N01", "N02", "N03", "N04", "N05", "N06", "N07", "N08", "N09", "N10", "N11", "N12",
            "NB0", "NB1", "NB2", "NB3", "NB4", "NB5", "NB6"
        ],
        "the cases this test is known to run"
    );
    // Every primary account a case names is registered on every case's
    // chain: a label may be the name of another account that exists (N12)
    let mut primaries: Vec<String> = cases.iter().map(|case| text(case, "primary")).collect();
    primaries.sort();
    primaries.dedup();
    assert_eq!(primaries, ["alice", "bob", "zzzzzzzzzzzzzzzzzzzzzzzz"]);
    let primaries: Vec<&str> = primaries.iter().map(String::as_str).collect();
    let (mut taken, mut refused) = (0, 0);
    for case in cases {
        let id = text(case, "case");
        let name = text(case, "primary");
        let child = AccountNumber::new(u64::from_str_radix(&text(case, "child"), 16).unwrap());
        let primary = account(&name);
        assert_eq!(primary, child.base(), "{id}: the number of the name");
        let (had, label) = (text(case, "had"), text(case, "label"));
        let state = u8::try_from(case["state"].as_u64().unwrap()).unwrap();

        let mut chain = chain_with_primaries(&format!("label-{id}"), &primaries);
        if child.is_subaccount() {
            assert_eq!(new_sub_account(&mut chain, child), Ok(psio::to_pssz(&true)));
            assert_eq!(
                set_sub_name(&mut chain, primary, child, &had),
                Ok(Vec::new()),
                "{id}: the label it had"
            );
            let mut row = account_row(&mut chain, child).unwrap();
            row.state = state;
            put_account_row(&mut chain, &row);
        }
        let before = (
            account_row(&mut chain, child).map(|row| psio::to_pssz(&row)),
            labels_of(&chain, primary),
        );

        let answer = set_sub_name(&mut chain, primary, child, &label);
        let said = chain.events.len();
        let after = (
            account_row(&mut chain, child).map(|row| psio::to_pssz(&row)),
            labels_of(&chain, primary),
        );
        if let Some(words) = case.get("refused") {
            refused_by("accounts", answer, words.as_str().unwrap());
            assert!(after == before, "{id}: a refused call changed something");
            refused += 1;
            continue;
        }
        assert_eq!(answer, Ok(Vec::new()), "{id}");
        assert_eq!(said, 0, "{id}: naming a sub-account says nothing");
        let primary_row = account_row(&mut chain, primary).unwrap();
        let row = account_row(&mut chain, child).unwrap();
        assert_eq!(
            format!("{:032x}", row.fullName),
            text(case, "fullName"),
            "{id}"
        );
        let index: Vec<serde_json::Value> = after
            .1
            .iter()
            .map(|(key, value)| serde_json::json!([hex(key), hex(value)]))
            .collect();
        assert_eq!(
            serde_json::Value::Array(index),
            case["index"],
            "{id}: the rows of the index under the primary"
        );
        // Nothing of the row but the name: its auth service, the two
        // sequences and `state` are what they were.
        let was: Account = psio::from_pssz(before.0.as_ref().unwrap()).unwrap();
        assert_eq!(
            (
                row.accountNum,
                row.authService,
                row.authSequence,
                row.txSequence,
                row.state
            ),
            (
                child,
                was.authService,
                was.authSequence,
                was.txSequence,
                state
            ),
            "{id}"
        );
        // The primary's row is not touched either
        assert_eq!(primary_row.fullName, psibase::pack_account_name(&name));
        // The two names of the sub-account are the ones the file states
        // (the C++ readers of a row are held to the same member,
        // `numbered`: Accounts-subaccounts-test.cpp): the one its number
        // is written as, which read back is its number, and the one it
        // is shown by. Of the primary both are its registered name.
        let numbered = text(case, "numbered");
        assert_eq!(row.numbered_name(&primary_row), numbered, "{id}");
        assert_eq!(account(&numbered), child, "{id}");
        assert_eq!(row.display_name(&primary_row), text(case, "shown"), "{id}");
        assert_eq!(primary_row.numbered_name(&primary_row), name, "{id}");
        assert_eq!(primary_row.display_name(&primary_row), name, "{id}");
        assert_eq!(row.own_name(), label, "{id}");
        // No name of the sub-account begins with its label: that text and
        // `+N` is the number of another account's sub-account
        if !label.is_empty() && label != name {
            let others = format!("{label}+{}", child.subaccount().0);
            assert_ne!(numbered, others, "{id}");
            assert_ne!(account(&others), child, "{id}");
        }
        // The label finds the sub-account, and the one it had finds nobody
        if !label.is_empty() {
            assert_eq!(
                get_sub(&mut chain, primary, &label),
                Ok(Some(child)),
                "{id}"
            );
        }
        if !had.is_empty() && had != label {
            assert_eq!(get_sub(&mut chain, primary, &had), Ok(None), "{id}");
        }
        taken += 1;
    }
    assert_eq!((taken, refused), (11, 8));
}

/// The rules of the two actions the vector file does not hold: who may
/// name a sub-account, which rows have to be there, that no two
/// sub-accounts of one primary have one label, what `getSub` answers, and
/// what either does where a row and the index do not agree.
#[test]
fn accounts_names_a_sub_account_for_its_primary_alone() {
    let mut chain = chain_with_primaries("accounts-labels", &["alice", "bob"]);
    let (alice, bob) = (account("alice"), account("bob"));
    let sub = |name: &str| account(name);
    for child in ["alice+1", "alice+2", "bob+1"] {
        assert_eq!(
            new_sub_account(&mut chain, sub(child)),
            Ok(psio::to_pssz(&true))
        );
    }
    let no = |result: Result<Vec<u8>, String>, text: &str| refused_by("accounts", result, text);
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let all_rows = |chain: &mut Chain| {
        let rows: Vec<_> = ["alice", "alice+1", "alice+2", "bob", "bob+1"]
            .iter()
            .map(|name| account_row(chain, account(name)).map(|row| psio::to_pssz(&row)))
            .collect();
        (
            rows,
            labels_of(chain, account("alice")),
            labels_of(chain, account("bob")),
        )
    };

    // setSubName: the checks, in their order. Each refusal is given a
    // label that is none as well, where the check before the label's
    // decides.
    let start = all_rows(&mut chain);
    // (a primary account, and a sub-account of the account that is none)
    no(
        set_sub_name(&mut chain, alice, alice, "-"),
        "expected subaccount",
    );
    no(
        set_sub_name(&mut chain, alice, AccountNumber::new(7), "pit"),
        "expected subaccount",
    );
    // (anybody but the primary: another account, the sub-account itself,
    // its sibling, the service)
    for sender in ["bob", "alice+1", "alice+2", "accounts"] {
        no(
            set_sub_name(&mut chain, account(sender), sub("alice+1"), "-"),
            "only primary may manage subaccount",
        );
    }
    // (a primary that has no row, then a sub-account that has none)
    no(
        set_sub_name(&mut chain, account("carol"), sub("carol+1"), "-"),
        "unknown primary account",
    );
    no(
        set_sub_name(&mut chain, alice, sub("alice+9"), "-"),
        "unknown subaccount",
    );
    no(
        set_sub_name(&mut chain, alice, sub("alice+1"), "-"),
        "invalid subaccount label",
    );
    assert!(all_rows(&mut chain) == start, "a refused call wrote");

    // One label, one sub-account of a primary; another primary's are
    // its own.
    assert_eq!(
        set_sub_name(&mut chain, alice, sub("alice+1"), "pit"),
        nothing
    );
    no(
        set_sub_name(&mut chain, alice, sub("alice+2"), "pit"),
        "subaccount label already exists",
    );
    assert_eq!(account_row(&mut chain, sub("alice+2")).unwrap().fullName, 0);
    assert_eq!(set_sub_name(&mut chain, bob, sub("bob+1"), "pit"), nothing);
    assert_eq!(get_sub(&mut chain, alice, "pit"), Ok(Some(sub("alice+1"))));
    assert_eq!(get_sub(&mut chain, bob, "pit"), Ok(Some(sub("bob+1"))));
    // The label it has, given again: nothing is different
    let named = all_rows(&mut chain);
    assert_eq!(
        set_sub_name(&mut chain, alice, sub("alice+1"), "pit"),
        nothing
    );
    assert!(all_rows(&mut chain) == named);
    // A label that is given up is free at once: its sibling takes it
    assert_eq!(
        set_sub_name(&mut chain, alice, sub("alice+1"), "den"),
        nothing
    );
    assert_eq!(
        set_sub_name(&mut chain, alice, sub("alice+2"), "pit"),
        nothing
    );
    assert_eq!(get_sub(&mut chain, alice, "pit"), Ok(Some(sub("alice+2"))));
    assert_eq!(get_sub(&mut chain, alice, "den"), Ok(Some(sub("alice+1"))));
    assert_eq!(
        labels_of(&chain, alice),
        // (in the order of the packed labels: `den` is below `pit`)
        [
            (label_key(alice, "den"), vec![1u8]),
            (label_key(alice, "pit"), vec![2u8])
        ]
    );
    // ... and one taken is not: the refusal leaves both as they were
    no(
        set_sub_name(&mut chain, alice, sub("alice+1"), "pit"),
        "subaccount label already exists",
    );
    assert_eq!(get_sub(&mut chain, alice, "den"), Ok(Some(sub("alice+1"))));
    // Naming moved no account's `authSequence`
    for name in ["alice", "alice+1", "alice+2", "bob", "bob+1"] {
        assert_eq!(
            account_row(&mut chain, account(name)).unwrap().authSequence,
            0
        );
    }

    // getSub: a primary's number and a label, or it is refused; no row of
    // the primary, or no such label, and the answer is none
    for parent in [sub("alice+1"), AccountNumber::new(0)] {
        assert_eq!(
            get_sub(&mut chain, parent, "pit"),
            Err("expected primary account".to_string())
        );
    }
    for label in ["", "-a", "Pit", "aaaaaaaaaaaaaaaaaaaaaaaaa"] {
        assert_eq!(
            get_sub(&mut chain, alice, label),
            Err("invalid subaccount label".to_string()),
            "{label:?}"
        );
    }
    assert_eq!(get_sub(&mut chain, account("carol"), "pit"), Ok(None));
    assert_eq!(get_sub(&mut chain, alice, "nobody"), Ok(None));

    // WHERE A ROW AND THE INDEX DO NOT AGREE, nothing is built on either.
    // No action leaves them so: each state here is put as it lies.
    const DAMAGE: &str = "invalid subaccount index";
    // (the index names a sub-account that has no row; no sub-account;
    // more than one byte; a sub-account that has another label)
    for value in [&[9u8][..], &[0], &[], &[1, 2], &[1]] {
        put_raw(&mut chain, &label_key(alice, "ghost"), Some(value));
        assert_eq!(
            get_sub(&mut chain, alice, "ghost"),
            Err(DAMAGE.to_string()),
            "{value:?}"
        );
    }
    put_raw(&mut chain, &label_key(alice, "ghost"), None);
    // (the row has a label the index does not hold for it: gone, or
    // another sub-account's)
    put_raw(&mut chain, &label_key(alice, "den"), None);
    for label in ["den", "new", ""] {
        no(
            set_sub_name(&mut chain, alice, sub("alice+1"), label),
            DAMAGE,
        );
    }
    put_raw(&mut chain, &label_key(alice, "den"), Some(&[2]));
    no(
        set_sub_name(&mut chain, alice, sub("alice+1"), "new"),
        DAMAGE,
    );
    put_raw(&mut chain, &label_key(alice, "den"), Some(&[1]));
    // (the row's `fullName` is no packed label: a digit after the end)
    let mut row = account_row(&mut chain, sub("bob+1")).unwrap();
    let good = row.clone();
    row.fullName += 5;
    put_account_row(&mut chain, &row);
    no(set_sub_name(&mut chain, bob, sub("bob+1"), "new"), DAMAGE);
    assert_eq!(get_sub(&mut chain, bob, "pit"), Err(DAMAGE.to_string()));
    put_account_row(&mut chain, &good);
    // Mended, each is as before
    assert_eq!(
        set_sub_name(&mut chain, alice, sub("alice+1"), "new"),
        nothing
    );
    assert_eq!(set_sub_name(&mut chain, bob, sub("bob+1"), ""), nothing);
    assert!(labels_of(&chain, bob).is_empty());
    assert_eq!(
        labels_of(&chain, alice),
        [
            (label_key(alice, "new"), vec![1u8]),
            (label_key(alice, "pit"), vec![2u8])
        ]
    );
}

/// NO SUB-ACCOUNT WITHOUT ITS PRIMARY'S ROW, at `newAccount` and at the
/// start of a chain, and a sub-account's row begins with no name of its
/// own. (An approval beforehand changes nothing of it: `preapproveAcc`
/// takes a sub-account from its primary alone, and the check of the row
/// comes after what an approval frees a name from.)
#[test]
fn accounts_makes_no_sub_account_without_its_primarys_row() {
    let mut chain = chain_with_primaries("accounts-sub-needs-primary", &["alice"]);
    // (`carol` sends, and nothing made her: no row)
    assert_eq!(account_row(&mut chain, account("carol")).map(|_| ()), None);
    refused_by(
        "accounts",
        new_sub_account(&mut chain, account("carol+1")),
        "unknown primary account",
    );
    assert_eq!(
        account_row(&mut chain, account("carol+1")).map(|_| ()),
        None
    );
    // With the row it is made, and a second asking finds it there
    assert_eq!(
        new_sub_account(&mut chain, account("alice+1")),
        Ok(psio::to_pssz(&true))
    );
    let row = account_row(&mut chain, account("alice+1")).unwrap();
    assert_eq!((row.fullName, row.state, row.authSequence), (0, 0, 0));
    let again = psio::to_pssz(&(
        account("alice+1"),
        account("auth-any"),
        NewAccountMode::MatchExisting,
    ));
    assert_eq!(
        acc(&mut chain, "alice", "newAccount", again),
        Ok(psio::to_pssz(&false))
    );
    // ... also when it has a label by then: the label is not held to the
    // primary's name, and asking again takes nothing from the row
    assert_eq!(
        set_sub_name(&mut chain, account("alice"), account("alice+1"), "pit"),
        Ok(Vec::new())
    );
    let again = psio::to_pssz(&(
        account("alice+1"),
        account("auth-any"),
        NewAccountMode::KeepExisting,
    ));
    assert_eq!(
        acc(&mut chain, "alice", "newAccount", again),
        Ok(psio::to_pssz(&false))
    );
    assert_eq!(
        account_row(&mut chain, account("alice+1"))
            .unwrap()
            .fullName,
        psibase::pack_account_name("pit")
    );

    // The start of a chain: every account with code gets a row. A
    // sub-account with code under a primary with code begins with no name
    // of its own, and the primary's row has the primary's name.
    let chain_with = |name: &str, more: &str| {
        Chain::with_services(
            name,
            wat::parse_str(TRANSACT_WAT).unwrap(),
            false,
            vec![(more, 0, AUTH_ANY_WASM.to_vec())],
            |_| {},
        )
    };
    let mut chain = chain_with("accounts-start-sub", "db+3");
    assert_eq!(
        acc(&mut chain, "accounts", "init", Vec::new()),
        Ok(Vec::new())
    );
    let (primary, child) = (
        account_row(&mut chain, account("db")).unwrap(),
        account_row(&mut chain, account("db+3")).unwrap(),
    );
    assert_eq!(primary.fullName, psibase::pack_account_name("db"));
    assert_eq!(child.fullName, 0);
    assert_eq!(child.numbered_name(&primary), "db+3");
    // A sub-account with code whose primary has none: the chain does not
    // start
    let mut chain = chain_with("accounts-start-orphan", "orphan+3");
    refused_by(
        "accounts",
        acc(&mut chain, "accounts", "init", Vec::new()),
        "unknown primary account",
    );
}

// ---------------------------------------------------------------------
// accounts and setcode: the number that ends what was signed for an
// account before (`authSequence`; gofractally/psibase#3612). Every change
// of the code an account runs is told to `accounts` by `setcode`
// (`codeChanged`) and moves the account's number, as a new auth service
// and a sign-out do; no addition to the number wraps; a hold and its
// release leave it; and an account takes stored code by its hash
// (`setCodeByHash`).

/// The vector file of sub-accounts
fn sub_account_vectors() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/sub-accounts.json"
    ))
    .unwrap()
}

const CODE_NOT_AUTHORISED: &str = "sender must match service account, or the account must have authorised this code, with this vmType and vmVersion, (authCode) in this transaction";

/// An action of `setcode` sent by the account of this number
fn sc_as(
    chain: &mut Chain,
    sender: AccountNumber,
    method: &str,
    args: Vec<u8>,
) -> Result<Vec<u8>, String> {
    chain.act(
        DbMode::transaction(),
        Action {
            sender,
            service: account("setcode"),
            method: MethodNumber::from(method),
            rawData: args.into(),
        },
    )
}

/// `setCodeByHash`, the action as the library's wrapper of the service
/// packs it (`psibase::services::setcode`): so the wrapper's declaration is
/// held to the service's.
fn by_hash(
    sender: AccountNumber,
    service: AccountNumber,
    hash: psibase::Checksum256,
    vm_type: u8,
    version: u8,
) -> Action {
    use psibase::ServiceWrapper;
    psibase::services::setcode::Wrapper::pack_from(sender)
        .setCodeByHash(service, hash, vm_type, version)
}

/// What the code row of the account of this number says it runs, and its
/// flags: (hash, type, version, flags)
fn code_tuple(chain: &Chain, id: AccountNumber) -> Option<(psibase::Checksum256, u8, u8, u64)> {
    let row: Option<CodeRow> = chain
        .block()
        .db
        .kv_get(CodeRow::DB, &psibase::code_key(id))
        .unwrap();
    row.map(|row| (row.codeHash, row.vmType, row.vmVersion, row.flags))
}

/// An account's row as it lies in the database of `accounts` (table 1),
/// read without the service
fn stored_account_row(chain: &Chain, id: AccountNumber) -> Option<Account> {
    let key = psio::to_key(&(account("accounts"), 1u16, 0u8, id));
    chain
        .block()
        .db
        .kv_get_raw(DbId::Service, &key)
        .unwrap()
        .map(|row| psio::from_pssz(&row.to_vec()).unwrap())
}

/// The changes of code `setcode` said in the block of the last action or
/// transaction (the first of its public events): the account, and the
/// hash, type and version it then runs
fn code_changes(chain: &Chain) -> Vec<(AccountNumber, psibase::Checksum256, u8, u8)> {
    chain
        .events
        .iter()
        // (a UI event: kind 0)
        .filter(|e| e.service == account("setcode") && e.kind == 0)
        .filter_map(|e| {
            let event = psibase::unpack_event(&e.event).expect("an event the node takes");
            if event.r#type & ((1 << 56) - 1) != 1 {
                return None;
            }
            Some(psio::from_pssz(&event.data).unwrap())
        })
        .collect()
}

/// One transaction in a block of its own, begun as `transact` has every
/// block begun: what its actions answered. The block's events are kept as
/// an action's are (`Chain::events`). (Once a block was begun so,
/// `transact` begins none after a block that was not: between two
/// transactions a test reads the database, and sends no action by itself.)
fn trx(chain: &mut Chain, actions: Vec<Action>) -> Result<Vec<Vec<u8>>, String> {
    let bc = chain.block();
    bc.call_start_block().unwrap();
    let answer = push(&bc, tapos_of(chain, 5), actions);
    chain.events = bc.events.borrow().clone();
    chain.finish(bc);
    answer
}

/// EVERY CASE OF THE VECTOR FILE'S `moves`
/// (doc/consensus/vectors/sub-accounts.json), through the stored modules
/// of `accounts` and `setcode`, on a chain whose transactions `transact`
/// runs. A case is one move of the sub-account `alice+2`, on a chain of its
/// own: the account is made by `newAccount`, what it runs and what is
/// staged for it before the move is put there by `setCode` and
/// `stageCode`, and the `authSequence` and `state` of its row are put as
/// the case says. The move is the action the file names for it
/// (`moveSteps`), sent by the sender it names; the move `undone` is a
/// transaction of two actions, the second of which fails. What the file
/// says is held to what the chain then holds: the number, the byte
/// `state`, how often the account was told, the rest of the row and the
/// code the account runs; or the refusal, and nothing changed, the code
/// neither.
///
/// The move `setAuthServNoRow` names, as the new auth service, an account
/// that runs code and has no row: `alice+3`, which nobody made, is given
/// the code of `auth-any` by its hash before the move (setcode asks for no
/// row), so its code would say yes to the account. The file says the move
/// is refused, and the row is as it was.
///
/// The four cases of the action that lets a sub-account act as its primary
/// (`setActAs`) are in the file and wait: the service does not have the
/// action. They are exactly the cases the file marks as waiting, and each
/// is held to that: the action is sent, by the sender the file names for
/// it, and the answer is the refusal a service gives for an action it does
/// not have. So the day the service has the action this test fails until
/// the file's mark is gone and the cases are run as the others are.
#[test]
fn an_accounts_auth_sequence_moves_as_the_vectors_say() {
    let file = sub_account_vectors();
    let text = |case: &serde_json::Value, member: &str| case[member].as_str().unwrap().to_string();
    let number = |value: &serde_json::Value| value.as_str().unwrap().parse::<u64>().unwrap();
    let byte = |value: &serde_json::Value| u8::try_from(value.as_u64().unwrap()).unwrap();
    let cases = file["moves"].as_array().unwrap();
    assert_eq!(
        cases
            .iter()
            .map(|case| text(case, "case"))
            .collect::<Vec<_>>(),
        [
            "S00", "S01", "S02", "S03", "S04", "S05", "S06", "S07", "S08", "S09", "S10", "S11",
            "S12", "S13", "S14", "S15", "S16", "S17", "S18", "S19", "S20", "S21", "S22", "S23",
            "S24", "S25", "S26", "A01", "A02", "H01", "H02", "H03", "H04", "H05", "E01", "E02",
            "E03", "E04", "E05", "E06", "E07", "E08", "E09"
        ],
        "the cases this test is known to run"
    );
    // Every move the file knows is the move of some case
    let known: std::collections::BTreeSet<String> = file["moveSteps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| text(step, "move"))
        .collect();
    let used: std::collections::BTreeSet<String> =
        cases.iter().map(|case| text(case, "move")).collect();
    assert_eq!(known, used);

    // Two modules, compressed as code is sent, and the code another
    // account runs (the auth service's, stored by the chain's first block)
    let (c1, c2) = (module(1), module(2));
    let (size1, size2) = (c1.len() as u32, c2.len() as u32);
    let (one, two) = (psibase::compress_code(&c1), psibase::compress_code(&c2));
    let (h1, h2) = (psibase::sha256(&one), psibase::sha256(&two));
    let others = genesis_hash(AUTH_ANY_WASM);
    let (alice, subject) = (account("alice"), account("alice+2"));
    let (any, none) = (account("auth-any"), account("auth-none"));
    // An account nobody made, which runs code before the move that names it
    let bare = account("alice+3");
    let set = |service: AccountNumber, size: u32, code: &[u8]| {
        psio::to_pssz(&(service, 0u8, 0u8, size, code.to_vec()))
    };
    let stage =
        |size: u32, code: &[u8]| psio::to_pssz(&(subject, 7u64, 0u8, 0u8, size, code.to_vec()));
    let staged = |hash: psibase::Checksum256| psio::to_pssz(&(alice, 7u64, 0u8, 0u8, hash));
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());

    let (mut waiting, mut taken, mut refused) = (Vec::new(), 0, 0);
    for case in cases {
        let id = text(case, "case");
        let step = text(case, "move");
        let before = (number(&case["authSequence"]), byte(&case["state"]));

        let mut chain = entries_chain(&format!("move-{id}"), Vec::new());
        assert_eq!(sc(&mut chain, "alice", "init", Vec::new()), nothing);
        assert_eq!(
            new_sub_account(&mut chain, subject),
            Ok(psio::to_pssz(&true))
        );
        // What the account runs, and what is staged for it, before the move
        let runs_c1 = matches!(
            step.as_str(),
            "otherCode"
                | "sameCode"
                | "noCode"
                | "stageCode"
                | "stagedCode"
                | "stagedSame"
                | "holdCode"
                | "otherCodeByHash"
                | "sameCodeByHash"
        );
        if runs_c1 {
            assert_eq!(
                sc_as(&mut chain, subject, "setCode", set(subject, size1, &one)),
                nothing,
                "{id}"
            );
        }
        match step.as_str() {
            "stagedCode" => assert_eq!(
                sc(&mut chain, "alice", "stageCode", stage(size2, &two)),
                nothing
            ),
            "stagedSame" => assert_eq!(
                sc(&mut chain, "alice", "stageCode", stage(size1, &one)),
                nothing
            ),
            // The account that is named as the auth service runs the code
            // of `auth-any`, which says yes to every account, and has no
            // row: setcode gave it the code without one.
            "setAuthServNoRow" => {
                assert_eq!(
                    chain.act(DbMode::transaction(), by_hash(bare, bare, others, 0, 1)),
                    nothing,
                    "{id}"
                );
                assert_eq!(code_tuple(&chain, bare), Some((others, 0, 1, 0)), "{id}");
                assert!(account_row(&mut chain, bare).is_none(), "{id}");
            }
            _ => {}
        }
        // The row as the case has it before the move
        let mut row = account_row(&mut chain, subject).unwrap();
        (row.authSequence, row.state) = before;
        put_account_row(&mut chain, &row);
        let service_before = account_row(&mut chain, any).unwrap().authSequence;
        let code_and_counts = |chain: &Chain| {
            (
                code_tuple(chain, subject),
                refs(chain, &h1),
                refs(chain, &h2),
                refs(chain, &others),
            )
        };
        let had = code_and_counts(&chain);

        // A case that waits for an action the service does not have: the
        // action is refused as any action the service does not have is
        // (before its arguments are read: what is sent with it here is
        // not what the action will take), and nothing changed.
        if let Some(action) = case.get("waits") {
            assert_eq!(action, "setActAs", "{id}");
            assert!(matches!(step.as_str(), "actAsPrimary" | "actAsItself"));
            let answer = acc(
                &mut chain,
                "alice",
                "setActAs",
                psio::to_pssz(&(subject, step == "actAsPrimary")),
            );
            assert_eq!(
                answer,
                Err("unknown service action: setactas".to_string()),
                "{id}: the service has the action the case waits for: \
                 take the mark out of the vector file's maker and run the case"
            );
            assert_eq!(auth_seq_moved(&chain), [], "{id}");
            assert!(
                psio::to_pssz(&account_row(&mut chain, subject).unwrap()) == psio::to_pssz(&row),
                "{id}: an action the service does not have changed the row"
            );
            assert!(code_and_counts(&chain) == had, "{id}");
            waiting.push(id);
            continue;
        }

        let answer = match step.as_str() {
            "firstCode" => sc_as(&mut chain, subject, "setCode", set(subject, size1, &one)),
            "otherCode" => sc_as(&mut chain, subject, "setCode", set(subject, size2, &two)),
            "sameCode" => sc_as(&mut chain, subject, "setCode", set(subject, size1, &one)),
            "noCode" | "noCodeStill" => sc_as(&mut chain, subject, "setCode", set(subject, 0, &[])),
            "stageCode" => sc(&mut chain, "alice", "stageCode", stage(size2, &two)),
            "stagedCode" => sc_as(&mut chain, subject, "setCodeStaged", staged(h2)),
            "stagedSame" => sc_as(&mut chain, subject, "setCodeStaged", staged(h1)),
            "holdCode" => sc_as(
                &mut chain,
                subject,
                "holdCode",
                psio::to_pssz(&(h1, 0u8, 1u8)),
            ),
            "firstCodeByHash" | "otherCodeByHash" => chain.act(
                DbMode::transaction(),
                by_hash(subject, subject, others, 0, 1),
            ),
            "sameCodeByHash" => {
                chain.act(DbMode::transaction(), by_hash(subject, subject, h1, 0, 1))
            }
            "authServiceCode" => sc(&mut chain, "auth-any", "setCode", set(any, size2, &two)),
            // The account's first code, in a transaction whose next action
            // is refused: the transaction fails with that action's words,
            // and nothing of it stays.
            "undone" => {
                let answer = trx(
                    &mut chain,
                    vec![
                        Action {
                            sender: subject,
                            service: account("setcode"),
                            method: MethodNumber::from("setCode"),
                            rawData: set(subject, size1, &one).into(),
                        },
                        action("bob", "setcode", "setCode", set(alice, size1, &one)),
                    ],
                );
                transact_refused_by("setcode", answer, CODE_NOT_AUTHORISED);
                Ok(Vec::new())
            }
            "setAuthServ" => acc_as(&mut chain, subject, "setAuthServ", psio::to_pssz(&(none,))),
            "setAuthServNoRow" => {
                acc_as(&mut chain, subject, "setAuthServ", psio::to_pssz(&(bare,)))
            }
            "signOut" => acc_as(&mut chain, subject, "signOut", Vec::new()),
            "incAuthSeq" => acc(
                &mut chain,
                "auth-any",
                "incAuthSeq",
                psio::to_pssz(&(subject,)),
            ),
            "incAuthSeqOther" => acc(&mut chain, "bob", "incAuthSeq", psio::to_pssz(&(subject,))),
            "setSubName" => set_sub_name(&mut chain, alice, subject, "pit"),
            "freeze" | "unfreeze" => acc(
                &mut chain,
                "accounts",
                &step,
                psio::to_pssz(&(vec![subject], None::<String>)),
            ),
            other => panic!("{id}: a move this test does not know: {other}"),
        };
        let told = auth_seq_moved(&chain);
        let after = account_row(&mut chain, subject).unwrap();

        if let Some(words) = case.get("refused") {
            refused_by("accounts", answer, words.as_str().unwrap());
            assert_eq!(told, [], "{id}");
            assert!(
                psio::to_pssz(&after) == psio::to_pssz(&row),
                "{id}: a refused move changed the row"
            );
            assert!(
                code_and_counts(&chain) == had,
                "{id}: a refused move changed the code"
            );
            refused += 1;
            continue;
        }
        assert_eq!(answer, nothing, "{id}");
        let expected = &case["after"];
        assert_eq!(
            (after.authSequence, after.state),
            (number(&expected["authSequence"]), byte(&expected["state"])),
            "{id}: the number and the state"
        );
        // The account is told once for each move of its number, and nobody
        // else is told of it; the auth service whose own code changed is
        // told of its own number, which moved by one.
        let times = usize::try_from(expected["told"].as_u64().unwrap()).unwrap();
        let service_after = account_row(&mut chain, any).unwrap().authSequence;
        if step == "authServiceCode" {
            assert_eq!(times, 0, "{id}");
            assert_eq!(told, [any], "{id}");
            assert_eq!(service_after, service_before + 1, "{id}");
        } else {
            assert_eq!(told, vec![subject; times], "{id}");
            assert_eq!(service_after, service_before, "{id}");
        }
        // The rest of the row is what it was, but for what the move is
        // there to change
        let auth = if step == "setAuthServ" {
            none
        } else {
            row.authService
        };
        let name = if step == "setSubName" {
            psibase::pack_account_name("pit")
        } else {
            row.fullName
        };
        assert_eq!(
            (
                after.accountNum,
                after.authService,
                after.txSequence,
                after.fullName
            ),
            (subject, auth, row.txSequence, name),
            "{id}"
        );
        // ... and the account runs what the move says it runs
        let runs = match step.as_str() {
            "firstCode" | "sameCode" | "stageCode" | "stagedSame" | "holdCode"
            | "sameCodeByHash" => Some(h1),
            "otherCode" | "stagedCode" => Some(h2),
            "firstCodeByHash" | "otherCodeByHash" => Some(others),
            _ => None,
        };
        assert_eq!(
            code_tuple(&chain, subject),
            runs.map(|hash| (hash, 0, 1, 0)),
            "{id}: the code the account runs"
        );
        taken += 1;
    }
    assert_eq!(waiting, ["S11", "S12", "S13", "S14"]);
    assert_eq!((taken, refused), (29, 10));
}

/// THE CASES OF THE VECTOR FILE'S `links`: a sub-account from its making
/// on, in transactions `transact` runs, with the number of the sub-account
/// (and of the service it names) held to the file after every step.
///
/// L01: `bob` makes `bob+2` and names it; `bob+2` gets the code another
/// account runs by its hash, sent by a third account under the primary's
/// consent, in one transaction; it then names itself as its auth service
/// (its own code is asked, and decides for it from then on); it takes other
/// code by its hash, and the first again, and the number goes on from where
/// it was. L02: `bob+2` names the service `carol` as its auth service; the
/// service's code changes afterwards, and the service's number moves alone.
#[test]
fn a_sub_accounts_code_and_auth_service_move_its_number_as_the_vectors_say() {
    use psibase::ServiceWrapper;
    let file = sub_account_vectors();
    let steps_of = |name: &str| -> Vec<serde_json::Value> {
        let cases = file["links"].as_array().unwrap();
        assert_eq!(cases.len(), 2, "the cases this test is known to run");
        let case = cases.iter().find(|case| case["case"] == name).unwrap();
        case["steps"].as_array().unwrap().clone()
    };
    let (bob, carol, child) = (account("bob"), account("carol"), account("bob+2"));
    let (any, none) = (genesis_hash(AUTH_ANY_WASM), genesis_hash(AUTH_NONE_WASM));
    let consent = |hash: psibase::Checksum256| {
        action(
            "bob",
            "setcode",
            "authCode",
            psio::to_pssz(&(child, hash, 0u8, 1u8)),
        )
    };
    let make = || {
        action(
            "bob",
            "accounts",
            "newAccount",
            psio::to_pssz(&(child, account("auth-any"), NewAccountMode::RequireNew)),
        )
    };
    let auth_service = |service: AccountNumber| Action {
        sender: child,
        service: account("accounts"),
        method: MethodNumber::from("setAuthServ"),
        rawData: psio::to_pssz(&(service,)).into(),
    };
    // Each step of a case: whose move it is, the move, and the
    // transaction that makes it (none: the row was made by the chain's
    // first block). After it, the numbers the file states.
    let run = |name: &str, steps: Vec<(&str, &str, Vec<Action>)>| -> Chain {
        let mut chain = entries_chain(&format!("link-{name}"), Vec::new());
        assert_eq!(sc(&mut chain, "alice", "init", Vec::new()), Ok(Vec::new()));
        let stated = steps_of(name);
        assert_eq!(stated.len(), steps.len(), "{name}");
        for (at, ((who, step, actions), says)) in steps.into_iter().zip(&stated).enumerate() {
            assert_eq!(
                (says["account"].as_str(), says["move"].as_str()),
                (Some(who), Some(step)),
                "{name}, step {at}"
            );
            if !actions.is_empty() {
                assert_eq!(
                    trx(&mut chain, actions).map(|_| ()),
                    Ok(()),
                    "{name}, step {at}"
                );
            }
            for (member, id) in [("child", child), ("service", carol)] {
                let Some(number) = says.get(member) else {
                    continue;
                };
                assert_eq!(
                    stored_account_row(&chain, id).map(|row| row.authSequence.to_string()),
                    number.as_str().map(|number| number.to_string()),
                    "{name}, step {at}: the number of the {member}"
                );
            }
        }
        chain
    };

    let mut chain = run(
        "L01",
        vec![
            ("child", "newAccount", vec![make()]),
            (
                "child",
                "setSubName",
                vec![psibase::services::accounts::Wrapper::pack_from(bob)
                    .setSubName(child, "pit".into())],
            ),
            (
                "child",
                "firstCodeByHash",
                vec![consent(any), by_hash(carol, child, any, 0, 1)],
            ),
            ("child", "setAuthServ", vec![auth_service(child)]),
            (
                "child",
                "otherCodeByHash",
                vec![by_hash(child, child, none, 0, 1)],
            ),
            // (its code now refuses every transaction of its own: the
            // primary consents, and sends)
            (
                "child",
                "otherCodeByHash",
                vec![consent(any), by_hash(bob, child, any, 0, 1)],
            ),
        ],
    );
    let row = account_row(&mut chain, child).unwrap();
    assert_eq!((row.authService, row.own_name()), (child, "pit".into()));
    assert_eq!(get_sub(&mut chain, bob, "pit"), Ok(Some(child)));
    assert_eq!(code_tuple(&chain, child), Some((any, 0, 1, 0)));
    // (the code is the auth service's and the sub-account's; the other
    // code is its first holder's alone again)
    assert_eq!(
        (refs(&chain, &any), refs(&chain, &none)),
        (Some(2), Some(1))
    );
    // Nothing of the primary's row moved
    assert_eq!(account_row(&mut chain, bob).unwrap().authSequence, 0);

    let (c1, size1) = (psibase::compress_code(&module(1)), module(1).len() as u32);
    let mut chain = run(
        "L02",
        vec![
            ("service", "newAccount", Vec::new()),
            (
                "service",
                "firstCodeByHash",
                vec![by_hash(carol, carol, any, 0, 1)],
            ),
            ("child", "newAccount", vec![make()]),
            ("child", "setAuthServ", vec![auth_service(carol)]),
            (
                "service",
                "otherCode",
                vec![action(
                    "carol",
                    "setcode",
                    "setCode",
                    psio::to_pssz(&(carol, 0u8, 0u8, size1, c1.clone())),
                )],
            ),
        ],
    );
    assert_eq!(account_row(&mut chain, child).unwrap().authService, carol);
    assert_eq!(
        code_tuple(&chain, carol),
        Some((psibase::sha256(&c1), 0, 1, 0))
    );
}

/// `setCodeByHash`: what it refuses and in which order, that the version
/// is the one the code is stored under, what the account's row, the counts
/// of the code and the two services' events are after it, that the
/// account's flags stay its own, that code goes when its last holder lets
/// go of it by this action too, and the consent of the account
/// (`authCode`), which lets exactly one taking through in the transaction
/// it was given in.
#[test]
fn setcode_gives_an_account_stored_code_by_its_hash() {
    let file = sub_account_vectors();
    let words = |name: &str| file["texts"][name].as_str().unwrap().to_string();
    let (empty_hash, not_stored) = (words("emptyHash"), words("notStored"));
    const UNSUPPORTED: &str = "unsupported type or version";
    let mut chain = entries_chain("setcode-by-hash", Vec::new());
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let no = |result: Result<Vec<u8>, String>, text: &str| refused_by("setcode", result, text);
    assert_eq!(sc(&mut chain, "alice", "init", Vec::new()), nothing);
    let (alice, bob, carol) = (account("alice"), account("bob"), account("carol"));
    let zed = account("zed");
    let any = genesis_hash(AUTH_ANY_WASM);
    let none = genesis_hash(AUTH_NONE_WASM);
    let privileged = genesis_hash(SETCODE_WASM);
    let act = |chain: &mut Chain, action: Action| chain.act(DbMode::transaction(), action);
    let seq =
        |chain: &Chain, id: AccountNumber| stored_account_row(chain, id).unwrap().authSequence;
    let asks =
        |chain: &mut Chain| chain.call("bob", "alice", "canAuthUserSys", psio::to_pssz(&(bob,)));
    assert_eq!(
        (
            refs(&chain, &any),
            refs(&chain, &none),
            refs(&chain, &privileged)
        ),
        (Some(1), Some(1), Some(1))
    );
    assert!(asks(&mut chain).is_err(), "alice runs no code yet");

    // WHAT IS REFUSED, in this order: a type or version there is none of;
    // no hash; a sender that is not the account and has no consent of it;
    // code that is not stored.
    no(
        act(&mut chain, by_hash(bob, alice, [0u8; 32], 1, 1)),
        UNSUPPORTED,
    );
    no(
        act(&mut chain, by_hash(bob, alice, [0u8; 32], 0, 3)),
        UNSUPPORTED,
    );
    no(
        act(&mut chain, by_hash(bob, alice, [0u8; 32], 0, 1)),
        &empty_hash,
    );
    no(
        act(&mut chain, by_hash(bob, alice, [0x77; 32], 0, 1)),
        CODE_NOT_AUTHORISED,
    );
    no(
        act(&mut chain, by_hash(alice, alice, [0x77; 32], 0, 1)),
        &not_stored,
    );
    // THE VERSION IS THE ONE THE CODE IS STORED UNDER, EXACTLY: the code
    // is stored under 1; under 2 there is none, and 0 is no word for "the
    // chain's default" here (the default is 1).
    assert_eq!(
        sc(&mut chain, "alice", "defaultVmVersion", Vec::new()),
        Ok(psio::to_pssz(&1u8))
    );
    no(
        act(&mut chain, by_hash(alice, alice, any, 0, 2)),
        &not_stored,
    );
    no(
        act(&mut chain, by_hash(alice, alice, any, 0, 0)),
        &not_stored,
    );
    assert_eq!(code_tuple(&chain, alice), None);
    assert_eq!((refs(&chain, &any), seq(&chain, alice)), (Some(1), 0));

    // THE ACCOUNT TAKES THE CODE: its row names it, the code has one
    // holder more, `setcode` says the change and `accounts` that the
    // account's number moved; and the account runs it.
    assert_eq!(act(&mut chain, by_hash(alice, alice, any, 0, 1)), nothing);
    assert_eq!(code_changes(&chain), [(alice, any, 0, 1)]);
    assert_eq!(auth_seq_moved(&chain), [alice]);
    assert_eq!(code_tuple(&chain, alice), Some((any, 0, 1, 0)));
    assert_eq!((refs(&chain, &any), seq(&chain, alice)), (Some(2), 1));
    assert_eq!(asks(&mut chain), nothing);

    // THE CODE IT RUNS ALREADY: nothing is written, counted or said
    assert_eq!(act(&mut chain, by_hash(alice, alice, any, 0, 1)), nothing);
    assert_eq!(code_changes(&chain), Vec::new());
    assert_eq!(auth_seq_moved(&chain), []);
    assert_eq!((refs(&chain, &any), seq(&chain, alice)), (Some(2), 1));

    // ITS FLAGS STAY ITS OWN. The code of a privileged service brings no
    // privilege with it ...
    assert_eq!(
        act(&mut chain, by_hash(alice, alice, privileged, 0, 1)),
        nothing
    );
    assert_eq!(code_tuple(&chain, alice), Some((privileged, 0, 1, 0)));
    assert_eq!(
        code_tuple(&chain, account("setcode")),
        Some((privileged, 0, 1, CodeRow::IS_PRIVILEGED))
    );
    assert_eq!(
        (
            refs(&chain, &any),
            refs(&chain, &privileged),
            seq(&chain, alice)
        ),
        (Some(1), Some(2), 2)
    );
    // ... and the flags an account has are kept through other code
    assert_eq!(
        sc(
            &mut chain,
            "setcode",
            "setFlags",
            psio::to_pssz(&(alice, CodeRow::ALLOW_SUBJECTIVE_MODE))
        ),
        nothing
    );
    assert_eq!(act(&mut chain, by_hash(alice, alice, none, 0, 1)), nothing);
    assert_eq!(
        code_tuple(&chain, alice),
        Some((none, 0, 1, CodeRow::ALLOW_SUBJECTIVE_MODE))
    );
    assert_eq!(
        (
            refs(&chain, &privileged),
            refs(&chain, &none),
            seq(&chain, alice)
        ),
        (Some(1), Some(2), 3)
    );

    // CODE GOES WHEN ITS LAST HOLDER LETS GO OF IT: carol sends a module,
    // alice takes it by its hash, carol removes hers (it stays stored, for
    // alice), and alice takes other code (it is erased).
    let module_one = module(1);
    let one = psibase::compress_code(&module_one);
    let h1 = psibase::sha256(&one);
    let set = |size: u32, code: &[u8]| psio::to_pssz(&(carol, 0u8, 0u8, size, code.to_vec()));
    assert_eq!(
        sc(
            &mut chain,
            "carol",
            "setCode",
            set(module_one.len() as u32, &one)
        ),
        nothing
    );
    assert_eq!(act(&mut chain, by_hash(alice, alice, h1, 0, 1)), nothing);
    assert_eq!(refs(&chain, &h1), Some(2));
    assert_eq!(sc(&mut chain, "carol", "setCode", set(0, &[])), nothing);
    assert_eq!(refs(&chain, &h1), Some(1));
    assert!(code_by_hash(&chain, &h1).is_some());
    assert_eq!(act(&mut chain, by_hash(alice, alice, any, 0, 1)), nothing);
    assert_eq!(refs(&chain, &h1), None);
    assert!(code_by_hash(&chain, &h1).is_none());
    assert_eq!(
        code_tuple(&chain, alice),
        Some((any, 0, 1, CodeRow::ALLOW_SUBJECTIVE_MODE))
    );
    assert_eq!(seq(&chain, alice), 5);

    // AN ACCOUNT THAT HAS NO ROW OF `accounts` takes code as any other:
    // no row is made for it, and nobody is told of a number
    assert!(stored_account_row(&chain, zed).is_none());
    assert_eq!(act(&mut chain, by_hash(zed, zed, any, 0, 1)), nothing);
    assert_eq!(code_changes(&chain), [(zed, any, 0, 1)]);
    assert_eq!(auth_seq_moved(&chain), []);
    assert!(stored_account_row(&chain, zed).is_none());

    // WITH THE ACCOUNT'S CONSENT, ANYONE: in the transaction the consent
    // was given in, for exactly that code and version.
    let consent = |service: AccountNumber, hash: psibase::Checksum256, version: u8| {
        action(
            "bob",
            "setcode",
            "authCode",
            psio::to_pssz(&(service, hash, 0u8, version)),
        )
    };
    let refused = |chain: &mut Chain, actions: Vec<Action>| {
        transact_refused_by("setcode", trx(chain, actions), CODE_NOT_AUTHORISED);
        assert_eq!(
            code_changes(chain),
            Vec::new(),
            "a transaction that fails says nothing"
        );
        assert_eq!(auth_seq_moved(chain), []);
    };
    assert_eq!(
        trx(
            &mut chain,
            vec![consent(bob, any, 1), by_hash(carol, bob, any, 0, 1)]
        ),
        Ok(Vec::new())
    );
    assert_eq!(code_changes(&chain), [(bob, any, 0, 1)]);
    assert_eq!(auth_seq_moved(&chain), [bob]);
    assert_eq!(code_tuple(&chain, bob), Some((any, 0, 1, 0)));
    assert_eq!(seq(&chain, bob), 1);
    // (a consent that names version 0 is for the chain's default, 1)
    assert_eq!(
        trx(
            &mut chain,
            vec![consent(bob, none, 0), by_hash(carol, bob, none, 0, 1)]
        ),
        Ok(Vec::new())
    );
    assert_eq!(code_tuple(&chain, bob), Some((none, 0, 1, 0)));
    assert_eq!(seq(&chain, bob), 2);
    // Not without one; not in a later transaction; not for other code,
    // another version or another account; and not twice
    refused(&mut chain, vec![by_hash(carol, bob, any, 0, 1)]);
    assert_eq!(trx(&mut chain, vec![consent(bob, any, 1)]), Ok(Vec::new()));
    refused(&mut chain, vec![by_hash(carol, bob, any, 0, 1)]);
    refused(
        &mut chain,
        vec![consent(bob, none, 1), by_hash(carol, bob, any, 0, 1)],
    );
    refused(
        &mut chain,
        vec![consent(bob, any, 2), by_hash(carol, bob, any, 0, 1)],
    );
    refused(
        &mut chain,
        vec![consent(bob, any, 1), by_hash(carol, alice, any, 0, 1)],
    );
    refused(
        &mut chain,
        vec![
            consent(bob, any, 1),
            by_hash(carol, bob, any, 0, 1),
            by_hash(carol, bob, none, 0, 1),
        ],
    );
    // A taking that changes nothing uses the consent up as well: bob
    // runs that code already, so the first of the two changes nothing,
    // and the second finds no consent
    assert_eq!(
        trx(
            &mut chain,
            vec![consent(bob, none, 1), by_hash(carol, bob, none, 0, 1)]
        ),
        Ok(Vec::new())
    );
    assert_eq!(code_changes(&chain), Vec::new());
    assert_eq!(auth_seq_moved(&chain), []);
    refused(
        &mut chain,
        vec![
            consent(bob, none, 1),
            by_hash(carol, bob, none, 0, 1),
            by_hash(carol, bob, none, 0, 1),
        ],
    );
    // (every one of those failed whole)
    assert_eq!(code_tuple(&chain, bob), Some((none, 0, 1, 0)));
    assert_eq!(seq(&chain, bob), 2);
    assert_eq!(
        (refs(&chain, &any), refs(&chain, &none)),
        (Some(3), Some(2))
    );
}

/// `accounts.codeChanged`: `setcode` alone says it; it moves the number
/// of that account by one and tells the account; an account that has no
/// row has no number, and nothing is done or made for it, which is how a
/// chain's first block goes (code is set before `init` gives rows). And
/// what `setcode` does about it: it tells `accounts` after the change is
/// written, also where the code that changes is the code of `accounts` or
/// its own, and tells nobody where no code is `accounts`.
#[test]
fn accounts_is_told_of_changed_code_by_setcode_alone() {
    use psibase::ServiceWrapper;
    let file = sub_account_vectors();
    let only_setcode = file["texts"]["onlySetcode"].as_str().unwrap().to_string();
    let mut chain = Chain::new("code-changed");
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let (alice, bob) = (account("alice"), account("bob"));
    let (accounts, setcode) = (account("accounts"), account("setcode"));
    let (c1, c2) = (module(1), module(2));
    let (one, two) = (psibase::compress_code(&c1), psibase::compress_code(&c2));
    let set = |service: AccountNumber, version: u8, size: usize, code: &[u8]| {
        psio::to_pssz(&(service, 0u8, version, size as u32, code.to_vec()))
    };
    // (the action as the library's wrapper of `accounts` packs it)
    let told = |chain: &mut Chain, sender: &str, of: AccountNumber| {
        chain.act(
            DbMode::transaction(),
            psibase::services::accounts::Wrapper::pack_from(account(sender)).codeChanged(of),
        )
    };
    let number = |chain: &Chain, id: AccountNumber| {
        stored_account_row(chain, id).map(|row| row.authSequence)
    };
    // (`setcode` counts the code of the chain's first block)
    assert_eq!(sc(&mut chain, "alice", "init", Vec::new()), nothing);

    // BEFORE `init` OF `accounts`, as in a chain's first block: no account
    // has a row. Code is set, and set again, and nothing is made or said.
    assert_eq!(
        sc_as(&mut chain, alice, "setCode", set(alice, 0, c1.len(), &one)),
        nothing
    );
    assert_eq!(
        sc_as(&mut chain, alice, "setCode", set(alice, 0, c2.len(), &two)),
        nothing
    );
    assert_eq!(code_changes(&chain).len(), 1);
    assert_eq!(auth_seq_moved(&chain), []);
    assert_eq!(told(&mut chain, "setcode", alice), nothing);
    assert_eq!(auth_seq_moved(&chain), []);
    assert_eq!(number(&chain, alice), None);

    // `init` gives every account that has code a row, with the number 0
    // whatever code it had and changed before
    assert_eq!(acc(&mut chain, "accounts", "init", Vec::new()), nothing);
    for name in ["alice", "accounts", "setcode", "auth-any", "transact"] {
        assert_eq!(number(&chain, account(name)), Some(0), "{name}");
    }

    // ONLY SETCODE SAYS IT
    for sender in ["alice", "accounts", "transact", "bob"] {
        refused_by("accounts", told(&mut chain, sender, alice), &only_setcode);
    }
    assert_eq!(number(&chain, alice), Some(0));
    // ... and then the account's number moves by one and the account is
    // told, each time it is said
    assert_eq!(told(&mut chain, "setcode", alice), nothing);
    assert_eq!(auth_seq_moved(&chain), [alice]);
    assert_eq!(told(&mut chain, "setcode", alice), nothing);
    assert_eq!(auth_seq_moved(&chain), [alice]);
    assert_eq!(number(&chain, alice), Some(2));
    // An account with no row: nothing is done, and no row is made
    assert_eq!(told(&mut chain, "setcode", bob), nothing);
    assert_eq!(auth_seq_moved(&chain), []);
    assert_eq!(number(&chain, bob), None);

    // SETCODE SAYS IT ONCE FOR A CHANGE, and not for what changes nothing
    assert_eq!(
        sc_as(&mut chain, alice, "setCode", set(alice, 0, c1.len(), &one)),
        nothing
    );
    assert_eq!(auth_seq_moved(&chain), [alice]);
    assert_eq!(
        sc_as(&mut chain, alice, "setCode", set(alice, 0, c1.len(), &one)),
        nothing
    );
    assert_eq!(auth_seq_moved(&chain), []);
    assert_eq!(number(&chain, alice), Some(3));

    // THE CODE OF `accounts` ITSELF CHANGES (the same module under
    // another version: other code, as the code table has it). The change
    // is written before it is told, so the telling runs the code that is
    // then the service's; the service's own number moves.
    let accounts_code = psibase::compress_code(ACCOUNTS_WASM);
    assert_eq!(
        sc_as(
            &mut chain,
            accounts,
            "setCode",
            set(accounts, 2, ACCOUNTS_WASM.len(), &accounts_code)
        ),
        nothing
    );
    assert_eq!(
        code_tuple(&chain, accounts),
        Some((psibase::sha256(&accounts_code), 0, 2, 0))
    );
    assert_eq!(auth_seq_moved(&chain), [accounts]);
    assert_eq!(number(&chain, accounts), Some(1));
    // ... and the code of `setcode`, by the code that is running
    let setcode_code = psibase::compress_code(SETCODE_WASM);
    assert_eq!(
        sc_as(
            &mut chain,
            setcode,
            "setCode",
            set(setcode, 2, SETCODE_WASM.len(), &setcode_code)
        ),
        nothing
    );
    assert_eq!(
        code_tuple(&chain, setcode),
        Some((psibase::sha256(&setcode_code), 0, 2, CodeRow::IS_PRIVILEGED))
    );
    assert_eq!(auth_seq_moved(&chain), [setcode]);
    assert_eq!(number(&chain, setcode), Some(1));
    // Both services go on as before under their new code
    assert_eq!(
        sc_as(&mut chain, alice, "setCode", set(alice, 0, c2.len(), &two)),
        nothing
    );
    assert_eq!(auth_seq_moved(&chain), [alice]);
    assert_eq!(number(&chain, alice), Some(4));

    // A CHAIN WITH NO `accounts` (no code under the name) HAS NOBODY TO
    // TELL: the service's own code is removed, and code is set after it
    assert_eq!(
        sc_as(&mut chain, accounts, "setCode", set(accounts, 0, 0, &[])),
        nothing
    );
    assert_eq!(code_tuple(&chain, accounts), None);
    assert_eq!(auth_seq_moved(&chain), []);
    assert_eq!(number(&chain, accounts), Some(1));
    assert_eq!(
        sc_as(&mut chain, alice, "setCode", set(alice, 0, c1.len(), &one)),
        nothing
    );
    assert_eq!(code_changes(&chain).len(), 1);
    assert_eq!(auth_seq_moved(&chain), []);
    assert_eq!(number(&chain, alice), Some(4));
}

/// A service that, whatever action it is called with, has `setcode` run
/// `setCode` with the arguments `args`, sent as itself, and answers
/// nothing. Where that call fails it aborts with the words that came back.
fn has_setcode_set_code(name: &str, args: &[u8]) -> Vec<u8> {
    let data: String = args.iter().map(|byte| format!("\\{byte:02x}")).collect();
    wat::parse_str(format!(
        r#"(module
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (memory (export "memory") 2)
  (data (i32.const 4096) "{data}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64)
    (param $args i32) (param $size i32)
    (local $answer i64)
    (local.set $answer
      (call $call (i64.const {me}) (i64.const {setcode}) (i64.const {set_code})
        (i32.const 4096) (i32.const {size}) (i64.const 0)
        (i32.const 65536) (i32.const 32768)))
    (if (i64.lt_s (local.get $answer) (i64.const 0))
      (then
        (call $abort (i32.const 65536)
          (i32.wrap_i64 (i64.sub (i64.const -1) (local.get $answer))))))))"#,
        me = account(name).value as i64,
        setcode = account("setcode").value as i64,
        set_code = MethodNumber::from("setCode").value as i64,
        size = args.len(),
    ))
    .unwrap()
}

/// A CHANGE OF CODE MADE WHILE AN ACTION OF `accounts` RUNS FAILS WHOLE.
/// `setcode` tells `accounts` of every change of the code an account runs
/// (`codeChanged`), and `accounts` is not entered a second time while one
/// of its actions runs: so where `accounts` calls out (it asks a new auth
/// service whether it takes the account) and what it called has an
/// account's code set, the telling is refused, and with it the change of
/// code and the action of `accounts` that led to it.
///
/// `carol` runs a service that has `setcode` give it other code whenever
/// it is called. `alice` names it as her auth service: `accounts` asks it,
/// it has its code changed, and the whole is refused with the words of the
/// guard; `carol` runs what it ran, no number moved and nobody was told.
/// The same service called while no action of `accounts` runs has its code
/// changed, and its number moves: the refusal is of the entry, and not of
/// what the service does.
#[test]
fn a_change_of_code_while_accounts_runs_fails_whole() {
    let mut chain = entries_chain("accounts-reentry", Vec::new());
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let (alice, carol) = (account("alice"), account("carol"));
    let other = module(2);
    let two = psibase::compress_code(&other);
    let set =
        |size: usize, code: &[u8]| psio::to_pssz(&(carol, 0u8, 0u8, size as u32, code.to_vec()));
    let asks = has_setcode_set_code("carol", &set(other.len(), &two));
    let first = psibase::compress_code(&asks);
    let (h1, h2) = (psibase::sha256(&first), psibase::sha256(&two));
    assert_eq!(sc(&mut chain, "alice", "init", Vec::new()), nothing);
    assert_eq!(
        sc_as(&mut chain, carol, "setCode", set(asks.len(), &first)),
        nothing
    );
    assert_eq!(code_tuple(&chain, carol), Some((h1, 0, 1, 0)));
    let rows = |chain: &mut Chain| {
        (
            psio::to_pssz(&account_row(chain, alice).unwrap()),
            psio::to_pssz(&account_row(chain, carol).unwrap()),
        )
    };
    let had = rows(&mut chain);
    assert_eq!(account_row(&mut chain, carol).unwrap().authSequence, 1);

    // WHILE AN ACTION OF `accounts` RUNS: refused whole
    refused_by(
        "accounts",
        acc_as(&mut chain, alice, "setAuthServ", psio::to_pssz(&(carol,))),
        "Cannot reenter service",
    );
    assert_eq!(auth_seq_moved(&chain), []);
    assert_eq!(code_changes(&chain), []);
    assert_eq!(code_tuple(&chain, carol), Some((h1, 0, 1, 0)));
    assert_eq!((refs(&chain, &h1), refs(&chain, &h2)), (Some(1), None));
    assert!(rows(&mut chain) == had, "a refused action changed a row");

    // WHILE NONE RUNS: the same service, called by anybody, has its code
    // changed, and its number moves
    let called = chain.act(
        DbMode::transaction(),
        Action {
            sender: alice,
            service: carol,
            method: MethodNumber::from("canAuthUserSys"),
            rawData: psio::to_pssz(&(alice,)).into(),
        },
    );
    assert_eq!(called, nothing);
    assert_eq!(auth_seq_moved(&chain), [carol]);
    assert_eq!(code_changes(&chain), [(carol, h2, 0, 1)]);
    assert_eq!(code_tuple(&chain, carol), Some((h2, 0, 1, 0)));
    assert_eq!((refs(&chain, &h1), refs(&chain, &h2)), (None, Some(1)));
    assert_eq!(account_row(&mut chain, carol).unwrap().authSequence, 2);
    assert!(
        psio::to_pssz(&account_row(&mut chain, alice).unwrap()) == had.0,
        "the account that named no auth service was changed"
    );
}

/// AN AUTH SERVICE THAT HAS NO ROW IS REFUSED BEFORE IT IS ASKED ANYTHING.
/// `alice+3`, which nobody made, runs the service of the test above: asked
/// anything, it has `setcode` give it other code, which no action of
/// `accounts` outlives. So what `setAuthServ` answers says whether the
/// service was asked: the words of the file for an auth service that has
/// no row (texts.unknownAuthService) where it was not, the words of the
/// guard where it was.
///
/// And the service is not idle: called while no action of `accounts` runs
/// it has its code changed. It has no row, so no number moves for that.
#[test]
fn an_auth_service_that_has_no_row_is_refused_before_it_is_asked() {
    let mut chain = entries_chain("accounts-no-row-not-asked", Vec::new());
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let words = sub_account_vectors()["texts"]["unknownAuthService"]
        .as_str()
        .unwrap()
        .to_string();
    let (alice, bare) = (account("alice"), account("alice+3"));
    let other = module(2);
    let two = psibase::compress_code(&other);
    let set =
        |size: usize, code: &[u8]| psio::to_pssz(&(bare, 0u8, 0u8, size as u32, code.to_vec()));
    let asks = has_setcode_set_code("alice+3", &set(other.len(), &two));
    let first = psibase::compress_code(&asks);
    let (h1, h2) = (psibase::sha256(&first), psibase::sha256(&two));
    assert_eq!(sc(&mut chain, "alice", "init", Vec::new()), nothing);
    assert_eq!(
        sc_as(&mut chain, bare, "setCode", set(asks.len(), &first)),
        nothing
    );
    assert_eq!(code_tuple(&chain, bare), Some((h1, 0, 1, 0)));
    assert!(account_row(&mut chain, bare).is_none());
    let had = psio::to_pssz(&account_row(&mut chain, alice).unwrap());

    // NOT ASKED: the refusal is of the row, and the service ran nothing
    refused_by(
        "accounts",
        acc_as(&mut chain, alice, "setAuthServ", psio::to_pssz(&(bare,))),
        &words,
    );
    assert_eq!(auth_seq_moved(&chain), []);
    assert_eq!(code_changes(&chain), []);
    assert_eq!(code_tuple(&chain, bare), Some((h1, 0, 1, 0)));
    assert_eq!((refs(&chain, &h1), refs(&chain, &h2)), (Some(1), None));
    assert!(
        psio::to_pssz(&account_row(&mut chain, alice).unwrap()) == had,
        "a refused action changed the row"
    );
    assert!(account_row(&mut chain, bare).is_none());

    // ASKED, while no action of `accounts` runs: it has its code changed
    let called = chain.act(
        DbMode::transaction(),
        Action {
            sender: alice,
            service: bare,
            method: MethodNumber::from("canAuthUserSys"),
            rawData: psio::to_pssz(&(alice,)).into(),
        },
    );
    assert_eq!(called, nothing);
    assert_eq!(code_changes(&chain), [(bare, h2, 0, 1)]);
    assert_eq!(code_tuple(&chain, bare), Some((h2, 0, 1, 0)));
    assert_eq!(auth_seq_moved(&chain), []);
    assert!(account_row(&mut chain, bare).is_none());
}

#[test]
fn the_small_services_answer() {
    let mut chain = Chain::new("small-services");
    let list = psio::to_pssz(&(account("alice"), vec![account("bob"), account("alice")]));
    let other = psio::to_pssz(&(account("alice"), vec![account("bob")]));
    assert_eq!(
        chain.call("x", "auth-any", "isAuthSys", list.clone()),
        Ok(psio::to_pssz(&true))
    );
    assert_eq!(
        chain.call("x", "auth-any", "isAuthSys", other.clone()),
        Ok(psio::to_pssz(&false))
    );
    assert_eq!(
        chain.call("x", "auth-any", "isRejectSys", list.clone()),
        Ok(psio::to_pssz(&true))
    );
    assert_eq!(
        chain.call("x", "auth-any", "isRejectSys", other),
        Ok(psio::to_pssz(&false))
    );
    assert_eq!(
        chain.call("x", "auth-none", "isAuthSys", list.clone()),
        Ok(psio::to_pssz(&false))
    );
    assert_eq!(
        chain.call("x", "auth-none", "isRejectSys", list),
        Ok(psio::to_pssz(&true))
    );
    let user = psio::to_pssz(&(account("alice"),));
    for service in ["auth-any", "auth-none"] {
        assert_eq!(
            chain.call("x", service, "canAuthUserSys", user.clone()),
            Ok(Vec::new())
        );
        assert_eq!(
            chain.call("x", service, "getDlgsSys", user.clone()),
            Ok(psio::to_pssz(&Vec::<AccountNumber>::new()))
        );
    }
    // IT SETS NO LIMIT: the action `setCpuLimit` it had is gone, whoever
    // sends it, with a limit or with none
    // (`nobody_moves_a_transactions_limit_through_cpu_limit` for a chain
    // that names a billing service, and for an ask from inside a
    // transaction).
    for sender in ["alice", "vserver", "transact"] {
        for limit in [Some(1_000_000_000u64), None] {
            refused_by(
                "cpu-limit",
                chain.call(sender, "cpu-limit", "setCpuLimit", psio::to_pssz(&(limit,))),
                "unknown service action: setcpulimit",
            );
        }
    }
    // AN ACTION THAT TAKES NO ARGUMENTS takes the packed empty list and
    // nothing else: no bytes and other bytes are refused, as the C++
    // dispatch refuses them
    for (service, method) in [
        ("accounts", "init"),
        ("producers", "getProducers"),
        ("db", "blockRange"),
    ] {
        for bytes in [Vec::new(), vec![1u8], vec![0u8, 0], b"junk".to_vec()] {
            let error = chain
                .act_as_given(
                    DbMode::rpc(),
                    Action {
                        sender: account("conformcap"),
                        service: account(service),
                        method: MethodNumber::from(method),
                        rawData: bytes.clone().into(),
                    },
                )
                .expect_err("arguments of an action that takes none");
            let start = format!(
                "invalid argument encoding for {}: ",
                MethodNumber::from(method)
            );
            assert!(
                error.starts_with(&start),
                "{service}::{method} {bytes:?}: {error}"
            );
        }
    }

    // The clock is not a transaction's
    let error = chain
        .call("transact", "cpu-limit", "getCpuTime", Vec::new())
        .unwrap_err();
    assert_eq!(
        error,
        "clockGetTime cannot be called in a deterministic context"
    );
    let time = chain
        .act(
            DbMode::rpc(),
            Action {
                sender: account("transact"),
                service: account("cpu-limit"),
                method: MethodNumber::from("getCpuTime"),
                rawData: Vec::new().into(),
            },
        )
        .unwrap();
    assert_eq!(time.len(), 8);
}

// ---------------------------------------------------------------------
// setcode

/// A module that does nothing, different for each `n`
fn module(n: u32) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module (memory 1) (global i32 (i32.const {n}))
             (func (export "called") (param i64 i64 i64 i32 i32)))"#
    ))
    .unwrap()
}

fn sc(chain: &mut Chain, sender: &str, method: &str, args: Vec<u8>) -> Result<Vec<u8>, String> {
    chain.call(sender, "setcode", method, args)
}

/// setcode's row of table `table` at `key`, and a row of `native`
fn setcode_row(chain: &Chain, table: u16, key: &[u8]) -> Option<Vec<u8>> {
    let bc = chain.block();
    let mut at = psio::to_key(&(account("setcode"), table, 0u8));
    at.extend_from_slice(key);
    bc.db
        .kv_get_raw(DbId::Service, &at)
        .unwrap()
        .map(|row| row.to_vec())
}

fn code_of(chain: &Chain, name: &str) -> Option<CodeRow> {
    chain
        .block()
        .db
        .kv_get(CodeRow::DB, &psibase::code_key(account(name)))
        .unwrap()
}

fn code_by_hash(chain: &Chain, hash: &psibase::Checksum256) -> Option<psibase::CodeByHashRow> {
    chain
        .block()
        .db
        .kv_get(DbId::Native, &psibase::code_by_hash_key(hash, 0, 1))
        .unwrap()
}

/// setcode's count of the code rows and staged rows that name this code,
/// with the size the code was stored with: (inflatedSize, numRefs)
fn counted(chain: &Chain, hash: &psibase::Checksum256) -> Option<(u32, u32)> {
    setcode_row(chain, 0, &psio::to_key(&(*hash, 0u8, 1u8))).map(|row| {
        let (h, t, v, size, n): (psibase::Checksum256, u8, u8, u32, u32) =
            psio::from_pssz(&row).unwrap();
        assert_eq!((h, t, v), (*hash, 0, 1));
        (size, n)
    })
}

fn refs(chain: &Chain, hash: &psibase::Checksum256) -> Option<u32> {
    counted(chain, hash).map(|(_, n)| n)
}

/// The hash the code of a module of the first block is stored under: the
/// chain's genesis compresses it as `GenesisService::of_module` does.
fn genesis_hash(module: &[u8]) -> psibase::Checksum256 {
    psibase::CodeByHashRow::of_module(module, 0, 1).codeHash
}

#[test]
fn setcode_its_rows_checks_and_texts() {
    let mut chain = Chain::new("setcode");
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let no = |result: Result<Vec<u8>, String>, text: &str| refused_by("setcode", result, text);
    // Code is the module compressed; with it goes what it inflates to
    // (doc/consensus/claims.md, section 5).
    let (module_one, module_two) = (module(1), module(2));
    let (size1, size2) = (module_one.len() as u32, module_two.len() as u32);
    let one = psibase::compress_code(&module_one);
    let two = psibase::compress_code(&module_two);
    let h1 = psibase::sha256(&one);
    let h2 = psibase::sha256(&two);

    // init counts what the code table names, each with the size in its
    // code's row: the conformance module is two accounts'
    assert_eq!(sc(&mut chain, "alice", "init", Vec::new()), nothing);
    assert_eq!(
        counted(&chain, &genesis_hash(CONFORMANCE_WASM)),
        Some((CONFORMANCE_WASM.len() as u32, 2))
    );
    assert_eq!(
        counted(&chain, &genesis_hash(DB_WASM)),
        Some((DB_WASM.len() as u32, 1))
    );
    assert_eq!(sc(&mut chain, "alice", "init", Vec::new()), nothing);
    assert_eq!(
        counted(&chain, &genesis_hash(CONFORMANCE_WASM)),
        Some((CONFORMANCE_WASM.len() as u32, 2))
    );

    // the default version
    assert_eq!(
        sc(&mut chain, "alice", "defaultVmVersion", Vec::new()),
        Ok(psio::to_pssz(&1u8))
    );
    no(
        sc(
            &mut chain,
            "alice",
            "setDefaultVmVersion",
            psio::to_pssz(&(1u8,)),
        ),
        "only setcode may set the default version",
    );
    no(
        sc(
            &mut chain,
            "setcode",
            "setDefaultVmVersion",
            psio::to_pssz(&(3u8,)),
        ),
        "unsupported type or version",
    );
    // version 2 (version 1 with tail calls, doc/consensus/tail-calls.md)
    // may be made the default
    assert_eq!(
        sc(
            &mut chain,
            "setcode",
            "setDefaultVmVersion",
            psio::to_pssz(&(2u8,))
        ),
        nothing
    );
    assert_eq!(setcode_row(&chain, 3, &[]), Some(psio::to_pssz(&(2u8,))));
    assert_eq!(
        sc(&mut chain, "alice", "defaultVmVersion", Vec::new()),
        Ok(psio::to_pssz(&2u8))
    );
    assert_eq!(
        sc(
            &mut chain,
            "setcode",
            "setDefaultVmVersion",
            psio::to_pssz(&(1u8,))
        ),
        nothing
    );
    assert_eq!(setcode_row(&chain, 3, &[]), Some(psio::to_pssz(&(1u8,))));

    // setCode: the account itself
    const ABOVE: &str = "the code states a size above the limit for a module";
    const OTHER_SIZE: &str = "the code does not inflate to the size stated for it";
    const STORED_OTHER: &str = "the code is stored with another size than was stated";
    let set = |service: &str, vm_type: u8, version: u8, size: u32, code: &[u8]| {
        psio::to_pssz(&(account(service), vm_type, version, size, code.to_vec()))
    };
    no(
        sc(&mut chain, "bob", "setCode", set("alice", 0, 0, size1, &one)),
        "sender must match service account, or the account must have authorised this code, with this vmType and vmVersion, (authCode) in this transaction",
    );
    no(
        sc(
            &mut chain,
            "alice",
            "setCode",
            set("alice", 1, 0, size1, &one),
        ),
        "unsupported type or version",
    );
    no(
        sc(
            &mut chain,
            "alice",
            "setCode",
            set("alice", 0, 3, size1, &one),
        ),
        "unsupported type or version",
    );
    // The stated size of code that is new is the NODE's to hold, when the
    // code's row is written: above the limit, or any other wrong size, and
    // nothing of the action stays.
    no(
        sc(
            &mut chain,
            "alice",
            "setCode",
            set("alice", 0, 0, psibase::MAX_INFLATED_CODE + 1, &one),
        ),
        ABOVE,
    );
    for wrong in [size1 + 1, size1 - 1, 0] {
        no(
            sc(
                &mut chain,
                "alice",
                "setCode",
                set("alice", 0, 0, wrong, &one),
            ),
            OTHER_SIZE,
        );
    }
    // the module as it was built, not compressed, is not code
    let not_code = psibase::stored_module(&module_one, size1)
        .expect_err("a module that is not compressed")
        .to_string();
    no(
        sc(
            &mut chain,
            "alice",
            "setCode",
            set("alice", 0, 0, size1, &module_one),
        ),
        &not_code,
    );
    assert_eq!(counted(&chain, &h1), None);
    assert!(code_by_hash(&chain, &h1).is_none());
    assert!(counted(&chain, &psibase::sha256(&module_one)).is_none());
    assert_eq!(
        sc(
            &mut chain,
            "alice",
            "setCode",
            set("alice", 0, 0, size1, &one)
        ),
        nothing
    );
    let row = code_of(&chain, "alice").unwrap();
    assert_eq!(
        (
            row.codeNum,
            row.flags,
            row.codeHash,
            row.vmType,
            row.vmVersion
        ),
        (account("alice"), 0, h1, 0, 1)
    );
    // the row holds the code as it was sent, with the size stated; the
    // count's row holds that size too
    assert_eq!(
        code_by_hash(&chain, &h1).map(|row| (row.inflatedSize, row.code)),
        Some((size1, one.clone()))
    );
    assert_eq!(counted(&chain, &h1), Some((size1, 1)));
    // Code that is stored: no row is written for it again, so the service
    // holds the size stated to the one it is stored with, for the account
    // that has it and for another.
    for (who, wrong) in [("alice", size1 + 1), ("bob", size1 - 1), ("bob", 0)] {
        no(
            sc(&mut chain, who, "setCode", set(who, 0, 0, wrong, &one)),
            STORED_OTHER,
        );
    }
    // a size above the limit is another size than the stored one, and no
    // more: no row is written, so the node is not asked
    no(
        sc(
            &mut chain,
            "bob",
            "setCode",
            set("bob", 0, 0, psibase::MAX_INFLATED_CODE + 1, &one),
        ),
        STORED_OTHER,
    );
    assert_eq!(counted(&chain, &h1), Some((size1, 1)));
    assert!(code_of(&chain, "bob").is_none());
    // the same code again changes nothing; a second account shares it
    assert_eq!(
        sc(
            &mut chain,
            "alice",
            "setCode",
            set("alice", 0, 1, size1, &one)
        ),
        nothing
    );
    assert_eq!(refs(&chain, &h1), Some(1));
    assert_eq!(
        sc(&mut chain, "bob", "setCode", set("bob", 0, 0, size1, &one)),
        nothing
    );
    assert_eq!(counted(&chain, &h1), Some((size1, 2)));
    // other code: the old count drops, and the code goes with its last user
    assert_eq!(
        sc(
            &mut chain,
            "alice",
            "setCode",
            set("alice", 0, 0, size2, &two)
        ),
        nothing
    );
    assert_eq!(
        (counted(&chain, &h1), counted(&chain, &h2)),
        (Some((size1, 1)), Some((size2, 1)))
    );
    // no bytes remove the account's code, and state no size
    no(
        sc(&mut chain, "bob", "setCode", set("bob", 0, 0, 1, &[])),
        "removing code states no size",
    );
    assert_eq!(code_of(&chain, "bob").map(|row| row.codeHash), Some(h1));
    assert_eq!(
        sc(&mut chain, "bob", "setCode", set("bob", 0, 0, 0, &[])),
        nothing
    );
    assert_eq!(refs(&chain, &h1), None);
    assert!(code_by_hash(&chain, &h1).is_none());
    assert!(code_of(&chain, "bob").is_none());

    // authCode
    no(
        sc(
            &mut chain,
            "bob",
            "authCode",
            psio::to_pssz(&(account("alice"), h1, 0u8, 0u8)),
        ),
        "only the account itself, or the primary account of a sub-account, may authorise its code",
    );
    no(
        sc(
            &mut chain,
            "alice",
            "authCode",
            psio::to_pssz(&(account("alice"), [0u8; 32], 0u8, 0u8)),
        ),
        "authCode names the hash of the code to be set",
    );
    assert_eq!(
        sc(
            &mut chain,
            "alice",
            "authCode",
            psio::to_pssz(&(account("alice+1"), h1, 0u8, 0u8))
        ),
        nothing
    );

    // staged code
    let stage = |service: &str, id: u64, size: u32, code: &[u8]| {
        psio::to_pssz(&(account(service), id, 0u8, 0u8, size, code.to_vec()))
    };
    no(
        sc(&mut chain, "carolina", "stageCode", stage("bob", 7, 0, &[])),
        "Cannot stage empty code",
    );
    // staged code states its size as set code does: `one` is new again
    // (the node checks its row), `two` is stored (the service does)
    no(
        sc(
            &mut chain,
            "carolina",
            "stageCode",
            stage("bob", 7, psibase::MAX_INFLATED_CODE + 1, &one),
        ),
        ABOVE,
    );
    no(
        sc(
            &mut chain,
            "carolina",
            "stageCode",
            stage("bob", 7, size1 + 1, &one),
        ),
        OTHER_SIZE,
    );
    no(
        sc(
            &mut chain,
            "carolina",
            "stageCode",
            stage("bob", 7, size2 + 1, &two),
        ),
        STORED_OTHER,
    );
    no(
        sc(
            &mut chain,
            "carolina",
            "stageCode",
            stage("bob", 7, psibase::MAX_INFLATED_CODE + 1, &two),
        ),
        STORED_OTHER,
    );
    assert_eq!(
        (counted(&chain, &h1), counted(&chain, &h2)),
        (None, Some((size2, 1)))
    );
    assert_eq!(
        sc(
            &mut chain,
            "carolina",
            "stageCode",
            stage("bob", 7, size1, &one)
        ),
        nothing
    );
    no(
        sc(
            &mut chain,
            "carolina",
            "stageCode",
            stage("bob", 7, size2, &two),
        ),
        "staged code id must be unique",
    );
    assert_eq!(counted(&chain, &h1), Some((size1, 1)));
    assert_eq!(
        code_by_hash(&chain, &h1).map(|row| (row.inflatedSize, row.code)),
        Some((size1, one.clone()))
    );
    assert_eq!(
        setcode_row(
            &chain,
            1,
            &psio::to_key(&(account("carolina"), 7u64, account("bob")))
        ),
        Some(psio::to_pssz(&(
            account("carolina"),
            account("bob"),
            7u64,
            h1,
            0u8,
            1u8
        )))
    );
    let staged = |from: &str, id: u64, version: u8, hash: psibase::Checksum256| {
        psio::to_pssz(&(account(from), id, 0u8, version, hash))
    };
    no(
        sc(
            &mut chain,
            "bob",
            "setCodeStaged",
            staged("carolina", 8, 0, h1),
        ),
        "staged code does not exist",
    );
    no(
        sc(
            &mut chain,
            "alice",
            "setCodeStaged",
            staged("carolina", 7, 0, h1),
        ),
        "staged code does not exist",
    );
    no(
        sc(
            &mut chain,
            "bob",
            "setCodeStaged",
            staged("carolina", 7, 0, h2),
        ),
        "staged code does not match",
    );
    no(
        sc(
            &mut chain,
            "bob",
            "setCodeStaged",
            psio::to_pssz(&(account("carolina"), 7u64, 1u8, 0u8, h1)),
        ),
        "unsupported type or version",
    );
    assert_eq!(
        sc(
            &mut chain,
            "bob",
            "setCodeStaged",
            staged("carolina", 7, 0, h1)
        ),
        nothing
    );
    assert_eq!(code_of(&chain, "bob").map(|row| row.codeHash), Some(h1));
    assert_eq!(refs(&chain, &h1), Some(1));
    assert!(setcode_row(
        &chain,
        1,
        &psio::to_key(&(account("carolina"), 7u64, account("bob")))
    )
    .is_none());
    // unstage: the stager's own
    assert_eq!(
        sc(
            &mut chain,
            "carolina",
            "stageCode",
            stage("davidson", 1, size2, &two)
        ),
        nothing
    );
    assert_eq!(counted(&chain, &h2), Some((size2, 2)));
    no(
        sc(
            &mut chain,
            "bob",
            "unstageCode",
            psio::to_pssz(&(account("davidson"), 1u64)),
        ),
        "staged code does not exist",
    );
    assert_eq!(
        sc(
            &mut chain,
            "carolina",
            "unstageCode",
            psio::to_pssz(&(account("davidson"), 1u64))
        ),
        nothing
    );
    assert_eq!(refs(&chain, &h2), Some(1));

    // flags, and the verify sequence
    no(
        sc(
            &mut chain,
            "alice",
            "setFlags",
            psio::to_pssz(&(account("alice"), 1u64)),
        ),
        "incorrect sender",
    );
    assert_eq!(
        sc(&mut chain, "alice", "verifySeq", Vec::new()),
        Ok(psio::to_pssz(&0u64))
    );
    assert_eq!(
        sc(
            &mut chain,
            "setcode",
            "setFlags",
            psio::to_pssz(&(account("alice"), CodeRow::IS_VERIFY))
        ),
        nothing
    );
    assert_eq!(
        code_of(&chain, "alice").map(|row| row.flags),
        Some(CodeRow::IS_VERIFY)
    );
    assert_eq!(
        sc(&mut chain, "alice", "verifySeq", Vec::new()),
        Ok(psio::to_pssz(&1u64))
    );
    assert_eq!(setcode_row(&chain, 2, &[]), Some(psio::to_pssz(&(1u64,))));
    // an account with flags and no code keeps its row; with neither it has none
    assert_eq!(
        sc(
            &mut chain,
            "setcode",
            "setFlags",
            psio::to_pssz(&(account("erin"), 4u64))
        ),
        nothing
    );
    assert_eq!(
        code_of(&chain, "erin").map(|row| (row.flags, row.codeHash)),
        Some((4, [0u8; 32]))
    );
    assert_eq!(
        sc(
            &mut chain,
            "setcode",
            "setFlags",
            psio::to_pssz(&(account("erin"), 0u64))
        ),
        nothing
    );
    assert!(code_of(&chain, "erin").is_none());

    // version 2 (doc/consensus/tail-calls.md): code may name it, and the
    // node admits a tail call under it and under no other version. Its code
    // is stored as any code is: one stream and the size it inflates to.
    let tail_module = wat::parse_str(
        r#"(module (memory 1)
             (func (export "psibase_alloc") (param i32) (result i32) (i32.const 4096))
             (func $last (param i64 i64 i64 i32 i32))
             (func (export "called") (param i64 i64 i64 i32 i32)
               (return_call $last (local.get 0) (local.get 1) (local.get 2)
                                  (local.get 3) (local.get 4))))"#,
    )
    .unwrap();
    let size_tail = tail_module.len() as u32;
    let tail = psibase::compress_code(&tail_module);
    let ht = psibase::sha256(&tail);
    let stored_under = |chain: &Chain, version: u8| {
        chain
            .block()
            .db
            .kv_get::<psibase::CodeByHashRow, _>(
                DbId::Native,
                &psibase::code_by_hash_key(&ht, 0, version),
            )
            .unwrap()
    };
    // setcode's count of the code under a version: (inflatedSize, numRefs)
    let counted_under = |chain: &Chain, version: u8| {
        setcode_row(chain, 0, &psio::to_key(&(ht, 0u8, version))).map(|row| {
            let (_, _, _, size, n): (psibase::Checksum256, u8, u8, u32, u32) =
                psio::from_pssz(&row).unwrap();
            (size, n)
        })
    };
    let not_enabled: Result<Vec<u8>, String> =
        Err("tail calls not enabled: tail calls not enabled".into());
    // named 1, and not named while the default is 1: the node refuses the code
    assert_eq!(
        sc(
            &mut chain,
            "bob",
            "setCode",
            set("bob", 0, 1, size_tail, &tail)
        ),
        not_enabled
    );
    assert_eq!(
        sc(
            &mut chain,
            "bob",
            "setCode",
            set("bob", 0, 0, size_tail, &tail)
        ),
        not_enabled
    );
    // (and bob keeps the code it had; nothing of the two actions stays)
    let row = code_of(&chain, "bob").unwrap();
    assert_eq!((row.codeHash, row.vmType, row.vmVersion), (h1, 0, 1));
    for version in [1, 2] {
        assert!(stored_under(&chain, version).is_none(), "{version}");
        assert!(counted_under(&chain, version).is_none(), "{version}");
    }
    // named 2: stored under 2, and it runs
    assert_eq!(
        sc(
            &mut chain,
            "bob",
            "setCode",
            set("bob", 0, 2, size_tail, &tail)
        ),
        nothing
    );
    let row = code_of(&chain, "bob").unwrap();
    assert_eq!((row.codeHash, row.vmType, row.vmVersion), (ht, 0, 2));
    let stored = stored_under(&chain, 2).unwrap();
    assert_eq!(
        (stored.vmVersion, stored.inflatedSize, stored.module()),
        (2, size_tail, Ok(tail_module.clone()))
    );
    assert!(stored_under(&chain, 1).is_none());
    assert_eq!(counted_under(&chain, 2), Some((size_tail, 1)));
    assert!(counted_under(&chain, 1).is_none());
    assert_eq!(chain.call("alice", "bob", "anything", Vec::new()), nothing);

    // The other actions that name a version: 2 is one, 3 is none. (Every
    // line is looked at; those that differ are named together.)
    let unsupported: Result<Vec<u8>, String> = Err("unsupported type or version".into());
    let no_match: Result<Vec<u8>, String> = Err("staged code does not match".into());
    let consent = |version: u8| psio::to_pssz(&(account("bob"), ht, 0u8, version));
    let stage_as = |service: &str, id: u64, version: u8| {
        psio::to_pssz(&(account(service), id, 0u8, version, size_tail, tail.clone()))
    };
    let take =
        |from: &str, id: u64, version: u8| psio::to_pssz(&(account(from), id, 0u8, version, ht));
    let staged_row = |chain: &Chain, id: u64, service: &str| {
        setcode_row(
            chain,
            1,
            &psio::to_key(&(account("carolina"), id, account(service))),
        )
    };
    let staged_as = |id: u64, service: &str, version: u8| {
        Some(psio::to_pssz(&(
            account("carolina"),
            account(service),
            id,
            ht,
            0u8,
            version,
        )))
    };
    let version_of =
        |chain: &Chain, name: &str| code_of(chain, name).map(|row| (row.codeHash, row.vmVersion));
    let mut differing = Vec::new();
    let mut hold = |what: &str, holds: bool| {
        if !holds {
            differing.push(what.to_string());
        }
    };
    // authCode: consent for code under version 2
    hold(
        "authCode naming 2",
        sc(&mut chain, "bob", "authCode", consent(2)) == nothing,
    );
    hold(
        "authCode naming 3",
        sc(&mut chain, "bob", "authCode", consent(3)) == unsupported,
    );
    // stageCode: staged under the version it names; under 1, named or the
    // default, the node refuses this code as it does for setCode
    hold(
        "stageCode naming 3",
        sc(
            &mut chain,
            "carolina",
            "stageCode",
            stage_as("davidson", 21, 3),
        ) == unsupported,
    );
    hold(
        "stageCode naming 1",
        sc(
            &mut chain,
            "carolina",
            "stageCode",
            stage_as("davidson", 21, 1),
        ) == not_enabled,
    );
    hold(
        "stageCode naming none",
        sc(
            &mut chain,
            "carolina",
            "stageCode",
            stage_as("davidson", 21, 0),
        ) == not_enabled,
    );
    hold(
        "nothing staged yet",
        staged_row(&chain, 21, "davidson").is_none(),
    );
    hold(
        "stageCode naming 2",
        sc(
            &mut chain,
            "carolina",
            "stageCode",
            stage_as("davidson", 21, 2),
        ) == nothing,
    );
    hold(
        "staged under 2",
        staged_row(&chain, 21, "davidson") == staged_as(21, "davidson", 2),
    );
    hold(
        "counted under 2: bob's and the staged row's",
        counted_under(&chain, 2) == Some((size_tail, 2)),
    );
    // setCodeStaged: the version is the one the code was staged under; a
    // named 3 or 1 does not name it
    hold(
        "setCodeStaged naming 3",
        sc(
            &mut chain,
            "davidson",
            "setCodeStaged",
            take("carolina", 21, 3),
        ) == no_match,
    );
    hold(
        "setCodeStaged naming 1",
        sc(
            &mut chain,
            "davidson",
            "setCodeStaged",
            take("carolina", 21, 1),
        ) == no_match,
    );
    hold(
        "the staged row stays",
        staged_row(&chain, 21, "davidson") == staged_as(21, "davidson", 2),
    );
    hold(
        "setCodeStaged naming 2",
        sc(
            &mut chain,
            "davidson",
            "setCodeStaged",
            take("carolina", 21, 2),
        ) == nothing,
    );
    hold(
        "davidson runs it under 2",
        version_of(&chain, "davidson") == Some((ht, 2))
            && chain.call("alice", "davidson", "anything", Vec::new()) == nothing,
    );
    // (a named 0 takes the staged version as well)
    hold(
        "staged for fiona",
        sc(
            &mut chain,
            "carolina",
            "stageCode",
            stage_as("fiona", 22, 2),
        ) == nothing,
    );
    hold(
        "setCodeStaged naming none",
        sc(
            &mut chain,
            "fiona",
            "setCodeStaged",
            take("carolina", 22, 0),
        ) == nothing,
    );
    hold(
        "fiona runs it under 2",
        version_of(&chain, "fiona") == Some((ht, 2)),
    );
    hold(
        "counted under 2: bob, davidson, fiona",
        counted_under(&chain, 2) == Some((size_tail, 3))
            && staged_row(&chain, 21, "davidson").is_none()
            && staged_row(&chain, 22, "fiona").is_none(),
    );
    assert!(differing.is_empty(), "{differing:?}");

    // with 2 the default, code that names no version is stored under 2
    assert_eq!(
        sc(
            &mut chain,
            "setcode",
            "setDefaultVmVersion",
            psio::to_pssz(&(2u8,))
        ),
        nothing
    );
    assert_eq!(
        sc(
            &mut chain,
            "erin",
            "setCode",
            set("erin", 0, 0, size_tail, &tail)
        ),
        nothing
    );
    assert_eq!(code_of(&chain, "erin").map(|row| row.vmVersion), Some(2));
    assert_eq!(counted_under(&chain, 2), Some((size_tail, 4)));
    assert_eq!(chain.call("alice", "erin", "anything", Vec::new()), nothing);
}

/// Verify code is stored without tail calls (doc/consensus/tail-calls.md,
/// section 1). The NODE refuses the write of an account's code row that is
/// flagged for verify mode and names version 2, however `setcode` comes to
/// write it: code set with a named 2, code set with no version on a chain
/// whose default is 2, staged code taken, and the flag set on an account
/// whose code is of version 2. Nothing of a refused action stays. On the
/// chain whose default is 2, a flagged account's code that names version 1
/// is taken, and so it is where no code is given (which takes an account's
/// code away): the row a flagged account keeps names a version too.
#[test]
fn the_node_stores_no_verify_code_under_version_2() {
    let mut chain = Chain::new("setcode-verify-version");
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let refused: Result<Vec<u8>, String> =
        Err("verify code is stored without tail calls: name version 1".into());
    assert_eq!(sc(&mut chain, "alice", "init", Vec::new()), nothing);
    let (module_one, module_two) = (module(1), module(2));
    let (size1, size2) = (module_one.len() as u32, module_two.len() as u32);
    let one = psibase::compress_code(&module_one);
    let two = psibase::compress_code(&module_two);
    let h1 = psibase::sha256(&one);
    let h2 = psibase::sha256(&two);
    let set = |service: &str, version: u8, size: u32, code: &[u8]| {
        psio::to_pssz(&(account(service), 0u8, version, size, code.to_vec()))
    };
    let flag = |service: &str, flags: u64| psio::to_pssz(&(account(service), flags));
    let default = |version: u8| psio::to_pssz(&(version,));
    // an account's row: (flags, codeHash, vmVersion)
    let row_of = |chain: &Chain, name: &str| {
        code_of(chain, name).map(|row| (row.flags, row.codeHash, row.vmVersion))
    };
    let stored = |chain: &Chain, hash: &psibase::Checksum256, version: u8| {
        chain
            .block()
            .db
            .kv_get::<psibase::CodeByHashRow, _>(
                DbId::Native,
                &psibase::code_by_hash_key(hash, 0, version),
            )
            .unwrap()
            .is_some()
    };
    const VERIFY: u64 = CodeRow::IS_VERIFY;
    let staged_row = |chain: &Chain| {
        setcode_row(
            chain,
            1,
            &psio::to_key(&(account("carolina"), 9u64, account("alice"))),
        )
    };
    // Every line is looked at; those that differ are named together.
    let mut differing = Vec::new();
    let mut hold = |what: &str, holds: bool| {
        if !holds {
            differing.push(what.to_string());
        }
    };
    let unset = Some((VERIFY, [0u8; 32], 0));

    // alice is flagged for verify mode and has no code
    hold(
        "the flag on an account without code",
        sc(&mut chain, "setcode", "setFlags", flag("alice", VERIFY)) == nothing
            && row_of(&chain, "alice") == unset,
    );

    // 1. a named 2
    hold(
        "a named 2",
        sc(&mut chain, "alice", "setCode", set("alice", 2, size1, &one)) == refused,
    );
    hold(
        "a named 2: nothing stays",
        row_of(&chain, "alice") == unset && !stored(&chain, &h1, 2),
    );

    // 2. no version named, on a chain whose default is 2
    assert_eq!(
        sc(&mut chain, "setcode", "setDefaultVmVersion", default(2)),
        nothing
    );
    hold(
        "no version named, the default 2",
        sc(&mut chain, "alice", "setCode", set("alice", 0, size1, &one)) == refused,
    );
    hold(
        "no version named: nothing stays",
        row_of(&chain, "alice") == unset && !stored(&chain, &h1, 2),
    );

    // 3. staged code (under 2, the default), taken by the flagged account
    let stage = psio::to_pssz(&(account("alice"), 9u64, 0u8, 0u8, size1, one.clone()));
    hold(
        "code staged for the flagged account, under the default 2",
        sc(&mut chain, "carolina", "stageCode", stage) == nothing
            && stored(&chain, &h1, 2)
            && staged_row(&chain).is_some(),
    );
    let take = psio::to_pssz(&(account("carolina"), 9u64, 0u8, 0u8, h1));
    hold(
        "staged code taken",
        sc(&mut chain, "alice", "setCodeStaged", take) == refused,
    );
    hold(
        "staged code taken: nothing changes",
        row_of(&chain, "alice") == unset && staged_row(&chain).is_some(),
    );

    // 4. the flag set afterwards: erin's code is of version 2
    hold(
        "code of version 2 for an account without the flag",
        sc(&mut chain, "erin", "setCode", set("erin", 0, size2, &two)) == nothing
            && row_of(&chain, "erin") == Some((0, h2, 2)),
    );
    for flags in [VERIFY, VERIFY | 4] {
        hold(
            &format!("the flag set afterwards ({flags})"),
            sc(&mut chain, "setcode", "setFlags", flag("erin", flags)) == refused,
        );
        hold(
            &format!("the flag set afterwards ({flags}): nothing stays"),
            row_of(&chain, "erin") == Some((0, h2, 2)),
        );
    }
    // (any other flag is no obstacle)
    hold(
        "another flag on an account of version 2",
        sc(&mut chain, "setcode", "setFlags", flag("erin", 4)) == nothing
            && row_of(&chain, "erin") == Some((4, h2, 2)),
    );

    // 4b. code that is stored under version 2 (erin's), taken by its hash
    // by the flagged account (`setCodeByHash`): one more writer of an
    // account's code row, and the row is the node's to refuse here too
    let taken = chain.act(
        DbMode::transaction(),
        by_hash(account("alice"), account("alice"), h2, 0, 2),
    );
    hold(
        &format!("code of version 2 taken by its hash: {taken:?}"),
        taken == refused && row_of(&chain, "alice") == unset,
    );

    // 5. the same where no code is given, which is how an account's code
    // is taken away: a flagged account keeps its row, and the row names
    // the version the request resolves to. With no version named that is
    // the default, 2, and the row is refused; naming version 1 it is
    // taken. (alice has no code here. An account that has the flag and
    // code is a verify service of the chain, and `setcode` changes none
    // while a change of consensus is pending, which the block that gave
    // it code began: this chain never ends one.)
    let remove = |service: &str, version: u8| {
        psio::to_pssz(&(account(service), 0u8, version, 0u32, Vec::<u8>::new()))
    };
    let unnamed = sc(&mut chain, "alice", "setCode", remove("alice", 0));
    hold(
        &format!("no code and no version named, the default 2: {unnamed:?}"),
        unnamed == refused && row_of(&chain, "alice") == unset,
    );
    let named = sc(&mut chain, "alice", "setCode", remove("alice", 1));
    hold(
        &format!("no code, naming version 1: {named:?}"),
        named == nothing && row_of(&chain, "alice") == Some((VERIFY, [0u8; 32], 1)),
    );

    // 6. on the chain whose default is 2, a flagged account's code that
    // names version 1 is taken
    hold(
        "a flagged account's code naming version 1, the default 2",
        sc(&mut chain, "alice", "setCode", set("alice", 1, size1, &one)) == nothing
            && row_of(&chain, "alice") == Some((VERIFY, h1, 1))
            && stored(&chain, &h1, 1),
    );
    assert!(differing.is_empty(), "{differing:?}");
}

/// `setCodeByHash` on an account flagged for verify mode is a change of a
/// verify service of the chain, as `setCode` on it is: the verify sequence
/// goes up by one, and while a change of consensus is pending the call is
/// refused and changes nothing. (The first code of a flagged account begins
/// such a change: the account is a verify service from then on.) Once the
/// change has ended the account takes other code by its hash, and the
/// sequence goes up again. An account without the flag moves no sequence.
#[test]
fn code_taken_by_its_hash_by_a_verify_service_moves_the_verify_sequence() {
    const PENDING: &str = "Cannot update verify services while a consensus update is pending";
    let mut chain = Chain::new("setcode-by-hash-verify");
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    assert_eq!(sc(&mut chain, "alice", "init", Vec::new()), nothing);
    let (module_one, module_two) = (module(1), module(2));
    let (size1, size2) = (module_one.len() as u32, module_two.len() as u32);
    let one = psibase::compress_code(&module_one);
    let two = psibase::compress_code(&module_two);
    let (h1, h2) = (psibase::sha256(&one), psibase::sha256(&two));
    let set = |service: &str, size: u32, code: &[u8]| {
        psio::to_pssz(&(account(service), 0u8, 1u8, size, code.to_vec()))
    };
    let sequence = |chain: &mut Chain| -> u64 {
        psio::from_pssz(&sc(chain, "alice", "verifySeq", Vec::new()).unwrap()).unwrap()
    };
    let row_of = |chain: &Chain, name: &str| {
        code_of(chain, name).map(|row| (row.flags, row.codeHash, row.vmVersion))
    };
    let take = |chain: &mut Chain, who: &str, hash: psibase::Checksum256| {
        chain.act(
            DbMode::transaction(),
            by_hash(account(who), account(who), hash, 0, 1),
        )
    };
    let alice = |hash: psibase::Checksum256| Some((CodeRow::IS_VERIFY, hash, 1));

    // Both codes are stored: erin and carolina run them, without the flag
    assert_eq!(
        sc(&mut chain, "erin", "setCode", set("erin", size1, &one)),
        nothing
    );
    assert_eq!(
        sc(
            &mut chain,
            "carolina",
            "setCode",
            set("carolina", size2, &two)
        ),
        nothing
    );
    assert_eq!(sequence(&mut chain), 0);
    // An account without the flag takes code by its hash: no sequence moves
    assert_eq!(take(&mut chain, "bob", h1), nothing);
    assert_eq!(row_of(&chain, "bob"), Some((0, h1, 1)));
    assert_eq!(sequence(&mut chain), 0);

    // alice is flagged for verify mode and has no code: no verify service
    // yet, and no change of consensus
    assert_eq!(
        sc(
            &mut chain,
            "setcode",
            "setFlags",
            psio::to_pssz(&(account("alice"), CodeRow::IS_VERIFY))
        ),
        nothing
    );
    assert_eq!(sequence(&mut chain), 1);
    assert!(status(&chain).consensus.next.is_none());

    // Its first code, by the hash: the sequence goes up by one, and the
    // chain has a verify service more, which is a change of consensus
    assert_eq!(take(&mut chain, "alice", h1), nothing);
    assert_eq!(row_of(&chain, "alice"), alice(h1));
    assert_eq!(sequence(&mut chain), 2);
    let pending_since = status(&chain).consensus.next.unwrap().blockNum;

    // While that change is pending the account takes no other code by its
    // hash, and nothing changed: its row, the sequence, the holders
    let held = (refs(&chain, &h1), refs(&chain, &h2));
    assert_eq!(held, (Some(3), Some(1)));
    refused_by("setcode", take(&mut chain, "alice", h2), PENDING);
    assert_eq!(row_of(&chain, "alice"), alice(h1));
    assert_eq!(sequence(&mut chain), 2);
    assert_eq!((refs(&chain, &h1), refs(&chain, &h2)), held);
    // (the code it runs already is no change, pending or not)
    assert_eq!(take(&mut chain, "alice", h1), nothing);
    assert_eq!(sequence(&mut chain), 2);

    // The change ends: a block whose header says the block of the change
    // is final, and the block after it takes the change up
    let bc = chain.block_final(pending_since);
    chain.finish(bc);
    let bc = chain.block();
    chain.finish(bc);
    assert!(status(&chain).consensus.next.is_none());

    // ... and the account takes the other code: the sequence goes up again
    assert_eq!(take(&mut chain, "alice", h2), nothing);
    assert_eq!(row_of(&chain, "alice"), alice(h2));
    assert_eq!(sequence(&mut chain), 3);
    assert_eq!((refs(&chain, &h1), refs(&chain, &h2)), (Some(2), Some(2)));
}

// ---------------------------------------------------------------------
// producers

use psibase::{CftConsensus, ConsensusData, Producer, StatusRow};
use psio::pssz::BoundedList;

fn pr(chain: &mut Chain, sender: &str, method: &str, args: Vec<u8>) -> Result<Vec<u8>, String> {
    chain.call(sender, "producers", method, args)
}

fn status(chain: &Chain) -> StatusRow {
    chain
        .block()
        .db
        .kv_get(DbId::Native, &psibase::status_key())
        .unwrap()
        .unwrap()
}

fn producer(name: &str) -> Producer {
    Producer {
        name: account(name),
        auth: Claim::default(),
        finality: None,
    }
}

/// Starts the `accounts` service of a chain where nothing has, and makes
/// `names` accounts of it, each under `auth-any`. Whoever the producers
/// admit or seat must be an account: the service asks `accounts` for its
/// auth service and refuses a name that has none
/// (gofractally/psibase#2484).
fn accounts_to_seat(chain: &mut Chain, names: &[&str]) {
    assert_eq!(acc(chain, "accounts", "init", Vec::new()), Ok(Vec::new()));
    for name in names {
        assert_eq!(
            new_account(
                chain,
                "accounts",
                name,
                "auth-any",
                NewAccountMode::RequireNew
            ),
            Ok(psio::to_pssz(&true)),
            "{name}"
        );
    }
}

/// gofractally/psibase#3296: code staged for an account that ALREADY RUNS
/// exactly that code. `setCodeStaged` takes the staged row away and
/// changes nothing else; the staged row's hold on the code must go with
/// it, or the code is held once too often for good and its bytes are never
/// removed.
#[test]
fn setcode_gives_back_the_hold_of_staged_code_the_account_already_runs() {
    let mut chain = Chain::new("setcode-staged-same");
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    assert_eq!(sc(&mut chain, "alice", "init", Vec::new()), nothing);
    let module_x = module(1);
    let size = module_x.len() as u32;
    let x = psibase::compress_code(&module_x);
    let hash = psibase::sha256(&x);
    let set = |service: &str, size: u32, code: &[u8]| {
        psio::to_pssz(&(account(service), 0u8, 0u8, size, code.to_vec()))
    };
    // 1. alice runs X: one holder.
    assert_eq!(
        sc(&mut chain, "alice", "setCode", set("alice", size, &x)),
        nothing
    );
    assert_eq!(counted(&chain, &hash), Some((size, 1)));
    // 2. bob stages X for alice: two.
    assert_eq!(
        sc(
            &mut chain,
            "bob",
            "stageCode",
            psio::to_pssz(&(account("alice"), 5u64, 0u8, 0u8, size, x.clone()))
        ),
        nothing
    );
    assert_eq!(counted(&chain, &hash), Some((size, 2)));
    // 3. alice takes the staged code, which is the code she runs: the
    // staged row is gone, and so is its hold.
    assert_eq!(
        sc(
            &mut chain,
            "alice",
            "setCodeStaged",
            psio::to_pssz(&(account("bob"), 5u64, 0u8, 0u8, hash))
        ),
        nothing
    );
    assert!(setcode_row(
        &chain,
        1,
        &psio::to_key(&(account("bob"), 5u64, account("alice")))
    )
    .is_none());
    assert_eq!(code_of(&chain, "alice").map(|row| row.codeHash), Some(hash));
    assert_eq!(counted(&chain, &hash), Some((size, 1)), "one holder: alice");
    assert!(code_by_hash(&chain, &hash).is_some());
    // 4. alice removes her code: nobody holds X, and its bytes are gone.
    assert_eq!(
        sc(&mut chain, "alice", "setCode", set("alice", 0, &[])),
        nothing
    );
    assert_eq!(counted(&chain, &hash), None, "no count row is left for it");
    assert!(
        code_by_hash(&chain, &hash).is_none(),
        "the code's row is removed"
    );
}

#[test]
fn producers_its_rows_checks_and_texts() {
    let mut chain = Chain::new("producers");
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let no = |result: Result<Vec<u8>, String>, text: &str| refused_by("producers", result, text);
    let not_the_service = "sender must match service account";
    let by_decisions = "the producers are changed by their own decisions";
    // (what a registration is told whose claim names code the chain's
    // record does not list: the service asks the record, and no account)
    let not_listed = "a producer's claim names code the consensus does not list";
    // (a claim names code by its hash: the code `auth-any` holds, which
    // is no verify service's and so is not listed, and for `nobody` a
    // hash no code of the chain has)
    let any_code = code_of(&chain, "auth-any").expect("its code").codeHash;
    let key = move |service: &str| Claim {
        verifier: match service {
            "auth-any" => any_code,
            "nobody" => [9; 32],
            other => panic!("{other}"),
        },
        rawData: vec![1, 2, 3],
    };
    // What a producer packs to open a decision, and the number of the
    // decision as `propose` returns it. The chain of the test has one
    // producer, the name 0 that makes its blocks (sent here as ""): it
    // is enough alone, so what it proposes is made at once.
    let asks = |change: &Change| psio::to_pssz(&(change.clone(),));
    let set_of = |names: &[&str]| Change::Set {
        bft: false,
        producers: BoundedList(names.iter().map(|name| account(name)).collect()),
    };
    let decision = |id: u32| -> Result<Vec<u8>, String> { Ok(psio::to_pssz(&id)) };

    // The two doors that are the service's own take no other sender.
    no(pr(&mut chain, "alice", "init", Vec::new()), not_the_service);
    no(
        pr(
            &mut chain,
            "alice",
            "setProducers",
            psio::to_pssz(&(vec![producer("alice")],)),
        ),
        not_the_service,
    );
    // THE DOORS THAT TOOK THE SERVICE'S OWN ACCOUNT AS SENDER ARE GONE
    // (gofractally/psibase#2484): the producers decide a change by the
    // votes of their accounts. Five are no actions of the service, for
    // anybody and for the service itself.
    let gone: [(&str, Vec<u8>); 5] = [
        ("setConsensus", psio::to_pssz(&(ConsensusData::default(),))),
        ("addProducer", psio::to_pssz(&(account("alice"),))),
        ("removeProducer", psio::to_pssz(&(account("alice"),))),
        ("setFinality", psio::to_pssz(&(None::<AccountNumber>,))),
        ("setMaxProds", psio::to_pssz(&(3u8,))),
    ];
    for (method, args) in gone {
        for sender in ["alice", "producers"] {
            let error = pr(&mut chain, sender, method, args.clone()).unwrap_err();
            assert!(
                error.starts_with("unknown service action"),
                "{method} sent by {sender}: {error}"
            );
        }
    }
    // `setProducers` is the first block's: this chain has a producer, so
    // the service's own account is refused too.
    no(
        pr(
            &mut chain,
            "producers",
            "setProducers",
            psio::to_pssz(&(vec![producer("alice")],)),
        ),
        by_decisions,
    );

    // The chain of the test has one producer, the account 0 that makes
    // its blocks, with no key. init makes the producers' accounts: here
    // `accounts` refuses (it has not started), and init fails with it.
    let error = pr(&mut chain, "producers", "init", Vec::new()).unwrap_err();
    println!("init: {error}");
    assert_eq!(
        pr(&mut chain, "alice", "getProducers", Vec::new()),
        Ok(psio::to_pssz(&vec![AccountNumber::new(0)]))
    );
    assert_eq!(
        pr(
            &mut chain,
            "alice",
            "getDlgsSys",
            psio::to_pssz(&(account("alice"),))
        ),
        Ok(psio::to_pssz(&vec![AccountNumber::new(0)]))
    );
    // The producers have ONE joint account, `producers+3`. (`producers+2`,
    // which took fewer of them, is gone: it is an account like any other
    // here.)
    assert_eq!(
        pr(
            &mut chain,
            "alice",
            "getThreshold",
            psio::to_pssz(&(account("producers+3"),))
        ),
        Ok(psio::to_pssz(&1u32))
    );
    assert_eq!(
        pr(
            &mut chain,
            "alice",
            "antiThreshold",
            psio::to_pssz(&(account("producers+3"),))
        ),
        Ok(psio::to_pssz(&1u32))
    );
    for name in ["alice", "producers+2"] {
        for method in ["getThreshold", "antiThreshold"] {
            no(
                pr(
                    &mut chain,
                    "alice",
                    method,
                    psio::to_pssz(&(account(name),)),
                ),
                "Invalid account",
            );
        }
    }
    let who = |names: &[u64]| {
        psio::to_pssz(&(
            account("producers+3"),
            names
                .iter()
                .map(|n| AccountNumber::new(*n))
                .collect::<Vec<_>>(),
        ))
    };
    assert_eq!(
        pr(
            &mut chain,
            "alice",
            "isAuthSys",
            who(&[account("alice").value])
        ),
        Ok(psio::to_pssz(&false))
    );
    assert_eq!(
        pr(&mut chain, "alice", "isAuthSys", who(&[0])),
        Ok(psio::to_pssz(&true))
    );
    assert_eq!(
        pr(
            &mut chain,
            "alice",
            "isRejectSys",
            who(&[account("alice").value])
        ),
        Ok(psio::to_pssz(&false))
    );
    assert_eq!(
        pr(&mut chain, "alice", "isRejectSys", who(&[0])),
        Ok(psio::to_pssz(&true))
    );
    // The producers' authority is proven by the producers' accounts, each
    // asked through its own auth service; a producer's block key, or its
    // having none, proves nothing. The one producer here is the name 0,
    // which is no account's: it is not counted, and the threshold of one
    // is not met.
    let auth = |sender: &str| {
        psio::to_pssz(&(
            0u32,
            account(sender),
            (account("x"), MethodNumber::from("y")),
            Vec::<Claim>::new(),
        ))
    };
    assert_eq!(
        pr(&mut chain, "alice", "checkAuthSys", auth("producers+3")),
        Ok(psio::to_pssz(&false))
    );
    for name in ["alice", "producers+2"] {
        no(
            pr(&mut chain, "alice", "checkAuthSys", auth(name)),
            "Invalid account",
        );
        no(
            pr(
                &mut chain,
                "alice",
                "canAuthUserSys",
                psio::to_pssz(&(account(name),)),
            ),
            "Can only authorize predefined accounts",
        );
    }
    assert_eq!(
        pr(
            &mut chain,
            "alice",
            "canAuthUserSys",
            psio::to_pssz(&(account("producers+3"),))
        ),
        nothing
    );

    // the most producers
    assert_eq!(
        pr(&mut chain, "alice", "getMaxProds", Vec::new()),
        Ok(psio::to_pssz(&13u8))
    );
    // (the producers' decision, and the one producer's alone: number 1)
    assert_eq!(
        pr(&mut chain, "", "propose", asks(&Change::MaxProducers(2))),
        decision(1)
    );
    assert_eq!(
        pr(&mut chain, "alice", "getMaxProds", Vec::new()),
        Ok(psio::to_pssz(&2u8))
    );
    no(
        pr(&mut chain, "", "propose", asks(&set_of(&[]))),
        "There must be at least one producer",
    );
    no(
        pr(
            &mut chain,
            "",
            "propose",
            asks(&set_of(&["alice", "bob", "carolina"])),
        ),
        "Maximum producers (2) exceeded",
    );
    // (A set names accounts: a seat's key is the one in force or the one
    // its account registered, and a key is held to its checker where it
    // is registered, below.)

    // candidates
    let candidate = |endpoint: &str, claim: &Claim, proof: &[u8]| {
        psio::to_pssz(&(endpoint.to_string(), claim.clone(), proof.to_vec()))
    };
    no(
        pr(
            &mut chain,
            "alice",
            "regCandidate",
            candidate("a:1", &Claim::default(), b"proof"),
        ),
        "A candidate with no key has nothing to prove",
    );
    no(
        pr(
            &mut chain,
            "alice",
            "regCandidate",
            candidate("a:1", &key("auth-any"), b"proof"),
        ),
        not_listed,
    );
    no(
        pr(
            &mut chain,
            "alice",
            "regCandidate",
            candidate("a:1", &key("nobody"), b"proof"),
        ),
        not_listed,
    );
    assert_eq!(
        pr(
            &mut chain,
            "alice",
            "regCandidate",
            candidate("a:1", &Claim::default(), b"")
        ),
        nothing
    );
    assert_eq!(
        pr(
            &mut chain,
            "bob",
            "getCandidate",
            psio::to_pssz(&(account("alice"),))
        ),
        Ok(psio::to_pssz(&Some((
            account("alice"),
            "a:1".to_string(),
            Claim::default(),
            None::<Claim>,
            false
        ))))
    );
    assert_eq!(
        pr(
            &mut chain,
            "bob",
            "getCandidate",
            psio::to_pssz(&(account("bob"),))
        ),
        Ok(psio::to_pssz(
            &None::<(AccountNumber, String, Claim, Option<Claim>, bool)>
        ))
    );
    no(
        pr(
            &mut chain,
            "bob",
            "regFinality",
            psio::to_pssz(&(Some(key("auth-any")), Vec::<u8>::new())),
        ),
        "Not a registered candidate",
    );
    no(
        pr(
            &mut chain,
            "alice",
            "regFinality",
            psio::to_pssz(&(Some(key("auth-any")), Vec::<u8>::new())),
        ),
        not_listed,
    );
    assert_eq!(
        pr(
            &mut chain,
            "alice",
            "regFinality",
            psio::to_pssz(&(None::<Claim>, Vec::<u8>::new()))
        ),
        nothing
    );

    // changes of the producers
    no(
        pr(
            &mut chain,
            "",
            "propose",
            asks(&Change::Admit(account("zed"))),
        ),
        "zed is not a registered candidate",
    );
    no(
        pr(
            &mut chain,
            "",
            "propose",
            asks(&Change::Remove(account("zed"))),
        ),
        "zed is not a producer",
    );
    // Whoever is seated must be an account: a candidate that is none is
    // refused by its name, and nothing is decided.
    no(
        pr(&mut chain, "", "propose", asks(&set_of(&["alice"]))),
        "alice is not an account",
    );
    accounts_to_seat(&mut chain, &["alice"]);
    // A set the producers decide: asked for in the status row, for this
    // block. (alice is a candidate, registered above with no key.)
    let before = status(&chain);
    assert!(
        before.consensus.next.is_none(),
        "{:?}",
        before.consensus.next
    );
    assert_eq!(
        pr(&mut chain, "", "propose", asks(&set_of(&["alice"]))),
        decision(2)
    );
    let after = status(&chain);
    let asked = ConsensusData::CftConsensus(CftConsensus {
        producers: vec![producer("alice")],
    });
    assert!(
        after
            .consensus
            .next
            .as_ref()
            .is_some_and(|next| next.consensus.data == asked)
            || after.consensus.current.data == asked
    );

    // unregCand: not while it is, or is to become, a producer
    let error = pr(&mut chain, "alice", "unregCand", Vec::new()).unwrap_err();
    assert!(
        error == "Cannot unregister: account is an active producer"
            || error == "Cannot unregister: account is scheduled to become a producer",
        "{error}"
    );
    assert_eq!(
        pr(
            &mut chain,
            "bob",
            "regCandidate",
            candidate("b:1", &Claim::default(), b"")
        ),
        nothing
    );
    assert_eq!(pr(&mut chain, "bob", "unregCand", Vec::new()), nothing);
    assert_eq!(
        pr(
            &mut chain,
            "bob",
            "getCandidate",
            psio::to_pssz(&(account("bob"),))
        ),
        Ok(psio::to_pssz(
            &None::<(AccountNumber, String, Claim, Option<Claim>, bool)>
        ))
    );
}

// THE PRODUCERS' OWN DECISIONS (gofractally/psibase#2484), on the node. A
// change of the producers is opened by one of them (`propose`), voted on
// by their ACCOUNTS (`vote`) and made by the yes that reaches the number
// needed; however a decision ends, its record is erased and how it ended
// is kept and said. Held here: the stored module's records as the chain
// holds them, its UI events as the node keeps them, and its texts. (The
// rules, one by one, are held by the service's own tests,
// packages/system/Producers/service-rs/src/tests.rs.)

use psibase::services::producers::Change;

const VOTE_YES: u8 = psibase::services::producers::YES;
const VOTE_NO: u8 = psibase::services::producers::NO;
const DECISION_LIFETIME: u32 = 604_800;
const NOT_A_PRODUCER: &str = "only a producer in force opens or votes on a decision";
const NO_SUCH_DECISION: &str = "no such decision";

/// The service's record of an open decision (its table 3)
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct DecisionRow {
    id: u32,
    change: Change,
    proposer: AccountNumber,
    proposed: u32,
    expires: u32,
    yes: Vec<AccountNumber>,
    no: Vec<AccountNumber>,
    kind: u8,
    subject: u64,
}

/// How a decision ended: the service's record of it (its table 5), and
/// what the event that says it (`Decided`) tells. `outcome`: 1 applied,
/// 2 refused, 3 expired, 4 withdrawn, 5 void.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct DecisionEnd {
    id: u32,
    change: Change,
    outcome: u8,
    yes: u8,
    no: u8,
    block: u32,
    at: u32,
}

/// The data of the service's UI events, by their bits
#[derive(Debug, Clone, PartialEq, Eq)]
enum ProducersSaid {
    /// bit 0: the account, its node's address, the hash of the code its
    /// key's claim names (32 zero bytes with no key), the hash of its
    /// packed key, whether the key is proven, whether it has a finality
    /// key
    CandidateSet(
        AccountNumber,
        psio::pssz::BoundedString<256>,
        [u8; 32],
        [u8; 32],
        bool,
        bool,
    ),
    /// bit 1
    CandidateGone(AccountNumber),
    /// bit 2: the number, the change, the proposer, when, open until.
    /// (On the wire the change is the number of its kind and its packed
    /// bytes: `said_change`.)
    Proposed(u32, Change, AccountNumber, u32, u32),
    /// bit 3: the number, the voter, the vote
    Voted(u32, AccountNumber, u8),
    /// bit 4
    Decided(DecisionEnd),
    /// bit 5: the account, the hash of the code the claim of the key it
    /// took names, the hash of that packed key, the block
    KeyTaken(AccountNumber, [u8; 32], [u8; 32], u32),
    /// Another of the service's events, by its bit: its data is not read
    /// here (packages/system/Producers/service-rs/src/tests.rs reads
    /// them all).
    Other(u64),
}

/// What one action of `producers` did by itself in a block: its answer,
/// and the UI events the service left in the block, in order, each with
/// who is sent it (`None`: anybody).
struct ProducersDid {
    answer: Result<Vec<u8>, String>,
    said: Vec<(Option<Vec<AccountNumber>>, ProducersSaid)>,
    /// The block's number and its time
    block: u32,
    at: u32,
}

/// An action of `producers`, by itself in a block one second after the
/// head, or `later` seconds more. The block's header says the head is
/// final (read only where the chain has more than one producer), so a set
/// the producers decided is in force two blocks after the block that
/// decided it.
fn producers_act(
    chain: &mut Chain,
    later: u32,
    sender: AccountNumber,
    method: &str,
    args: Vec<u8>,
) -> ProducersDid {
    let head = status(chain).head.unwrap().header;
    let at = seconds(head.time) + 1 + i64::from(later);
    let bc = BlockContext::new(
        &chain.system_context,
        chain.revision.clone(),
        chain.writer.clone(),
        true,
    )
    .unwrap();
    bc.start(
        Some(psibase::block_time_from_seconds(at).unwrap()),
        AccountNumber::default(),
        0,
        head.blockNum,
    )
    .unwrap();
    let tc = TransactionContext::new(
        &bc,
        Rc::new(SignedTransaction::default()),
        DbMode::transaction(),
    );
    let session = bc.db.start_write(chain.writer.clone()).unwrap();
    let result = tc.exec_non_trx_action(
        0,
        packed_empty(Action {
            sender,
            service: account("producers"),
            method: MethodNumber::from(method),
            rawData: args.into(),
        }),
    );
    let trace = tc.take_trace();
    let (answer, said) = match result {
        Ok(()) => {
            session.commit().unwrap();
            (
                Ok(trace.action_traces[0].raw_retval.clone().into()),
                producers_said(&bc),
            )
        }
        Err(e) => {
            tc.set_failed();
            drop(session);
            (Err(e.what()), Vec::new())
        }
    };
    drop(tc);
    chain.finish(bc);
    ProducersDid {
        answer,
        said,
        block: head.blockNum + 1,
        at: at as u32,
    }
}

/// The change an event carries (`Proposed`, `Decided`): beside the
/// number of its kind, the bytes of the packed change, which a reader of
/// the event does not have to understand. Here they are a change this
/// test knows, and the number is that change's.
fn said_change(kind: u8, bytes: &[u8]) -> Change {
    let change: Change = psio::from_pssz(bytes).expect("the bytes of a change");
    assert_eq!(kind, change.kind(), "the number of the kind of {change:?}");
    change
}

/// The UI events of `producers` in the block so far
fn producers_said(bc: &BlockContext) -> Vec<(Option<Vec<AccountNumber>>, ProducersSaid)> {
    bc.events
        .borrow()
        .iter()
        // (a UI event: kind 0)
        .filter(|e| e.service == account("producers") && e.kind == 0)
        .map(|e| {
            let event = psibase::unpack_event(&e.event).expect("an event the node takes");
            let data = &event.data;
            let said = match event.r#type & ((1 << 56) - 1) {
                1 => {
                    let (account, endpoint, verifier, id, proven, finality) =
                        psio::from_pssz(data).unwrap();
                    ProducersSaid::CandidateSet(account, endpoint, verifier, id, proven, finality)
                }
                2 => {
                    let (account,) = psio::from_pssz(data).unwrap();
                    ProducersSaid::CandidateGone(account)
                }
                4 => {
                    let (id, kind, change, proposer, proposed, expires): (
                        u32,
                        u8,
                        Vec<u8>,
                        AccountNumber,
                        u32,
                        u32,
                    ) = psio::from_pssz(data).unwrap();
                    let change = said_change(kind, &change);
                    ProducersSaid::Proposed(id, change, proposer, proposed, expires)
                }
                8 => {
                    let (id, voter, vote) = psio::from_pssz(data).unwrap();
                    ProducersSaid::Voted(id, voter, vote)
                }
                16 => {
                    let (id, kind, change, outcome, yes, no, block, at): (
                        u32,
                        u8,
                        Vec<u8>,
                        u8,
                        u8,
                        u8,
                        u32,
                        u32,
                    ) = psio::from_pssz(data).unwrap();
                    ProducersSaid::Decided(DecisionEnd {
                        id,
                        change: said_change(kind, &change),
                        outcome,
                        yes,
                        no,
                        block,
                        at,
                    })
                }
                32 => {
                    let (account, verifier, id, block) = psio::from_pssz(data).unwrap();
                    ProducersSaid::KeyTaken(account, verifier, id, block)
                }
                other => ProducersSaid::Other(other),
            };
            (event.readers, said)
        })
        .collect()
}

/// producers' record of table `table` under `key` (its first index)
fn producers_row<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
    chain: &Chain,
    table: u16,
    key: &[u8],
) -> Option<T> {
    let bc = chain.block();
    let mut at = psio::to_key(&(account("producers"), table, 0u8));
    at.extend_from_slice(key);
    bc.db
        .kv_get_raw(DbId::Service, &at)
        .unwrap()
        .map(|row| psio::from_pssz(&row.to_vec()).unwrap())
}

fn open_decision(chain: &Chain, id: u32) -> Option<DecisionRow> {
    producers_row(chain, 3, &psio::to_key(&id))
}

fn decision_end(chain: &Chain, id: u32) -> Option<DecisionEnd> {
    producers_row(chain, 5, &psio::to_key(&id))
}

fn names_in_force(chain: &Chain) -> Vec<AccountNumber> {
    match &status(chain).consensus.current.data {
        ConsensusData::CftConsensus(cft) => cft.producers.iter().map(|p| p.name).collect(),
        other => panic!("the chain of the test is CFT: {other:?}"),
    }
}

#[test]
fn producers_decide_a_change_by_the_votes_of_their_accounts() {
    let mut chain = Chain::new("producers-decisions");
    let no = |did: ProducersDid, text: &str| refused_by("producers", did.answer, text);
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    // The chain of the test has one producer, the name 0 that makes its
    // blocks. The test sends its actions as that name (no transaction
    // could: it is no account).
    let zero = AccountNumber::new(0);
    let alice = account("alice");
    let bob = account("bob");
    let asks = |change: &Change| psio::to_pssz(&(change.clone(),));
    let vote = |id: u32, vote: u8| psio::to_pssz(&(id, vote));
    let numbered = |id: u32| psio::to_pssz(&(id,));
    let candidate =
        |endpoint: &str| psio::to_pssz(&(endpoint.to_string(), Claim::default(), Vec::<u8>::new()));
    let most = Change::MaxProducers(5);
    // (The two this test admits are accounts: nobody else is seated.)
    accounts_to_seat(&mut chain, &["alice", "bob"]);
    assert_eq!(names_in_force(&chain), vec![zero]);

    // ONLY A PRODUCER IN FORCE opens a decision or votes.
    no(
        producers_act(&mut chain, 0, alice, "propose", asks(&most)),
        NOT_A_PRODUCER,
    );
    no(
        producers_act(&mut chain, 0, alice, "vote", vote(1, VOTE_YES)),
        NOT_A_PRODUCER,
    );
    no(
        producers_act(&mut chain, 0, zero, "vote", vote(1, 3)),
        "a vote is 0 (none), 1 (yes) or 2 (no)",
    );
    no(
        producers_act(&mut chain, 0, zero, "vote", vote(1, VOTE_YES)),
        NO_SUCH_DECISION,
    );
    no(
        producers_act(&mut chain, 0, zero, "withdraw", numbered(1)),
        NO_SUCH_DECISION,
    );
    // What cannot be decided as things stand is refused when it is
    // proposed, with the reason.
    no(
        producers_act(&mut chain, 0, zero, "propose", asks(&Change::Admit(alice))),
        "alice is not a registered candidate",
    );
    no(
        producers_act(&mut chain, 0, zero, "propose", asks(&Change::Remove(zero))),
        "The last producer cannot be removed",
    );
    assert_eq!(open_decision(&chain, 1), None);

    // A CANDIDATE is said to anybody, whole, when it registers.
    let did = producers_act(&mut chain, 0, alice, "regCandidate", candidate("a:1"));
    assert_eq!(did.answer, nothing);
    let no_key: [u8; 32] = psibase::sha256(&psio::to_pssz(&Claim::default())).into();
    assert_eq!(
        did.said,
        vec![(
            None,
            ProducersSaid::CandidateSet(
                alice,
                psio::pssz::BoundedString("a:1".into()),
                // (no key: the claim names no code)
                [0; 32],
                no_key,
                false,
                false
            )
        )]
    );

    // ONE PRODUCER IS ENOUGH ALONE: its proposal is its yes, the change is
    // made by the action that proposes it, and nothing stays open. The
    // open decision is said to the producers and to the candidate it
    // would admit; how it ended, to anybody.
    let admit = Change::Admit(alice);
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&admit));
    assert_eq!(did.answer, Ok(psio::to_pssz(&1u32)));
    let ended = DecisionEnd {
        id: 1,
        change: admit.clone(),
        outcome: 1,
        yes: 1,
        no: 0,
        block: did.block,
        at: did.at,
    };
    assert_eq!(
        did.said,
        vec![
            (
                Some(vec![zero, alice]),
                ProducersSaid::Proposed(1, admit.clone(), zero, did.at, did.at + DECISION_LIFETIME)
            ),
            (None, ProducersSaid::Decided(ended.clone())),
        ]
    );
    assert_eq!(open_decision(&chain, 1), None);
    assert_eq!(decision_end(&chain, 1), Some(ended));
    // The set it made is pending from that block, and changes nothing
    // until it is in force: alice is no producer yet.
    let next = status(&chain).consensus.next.unwrap();
    assert_eq!(next.blockNum, did.block);
    assert_eq!(
        next.consensus.data,
        ConsensusData::CftConsensus(CftConsensus {
            producers: vec![
                Producer {
                    name: zero,
                    auth: Claim::default(),
                    finality: None
                },
                producer("alice")
            ],
        })
    );
    no(
        producers_act(&mut chain, 0, alice, "propose", asks(&most)),
        NOT_A_PRODUCER,
    );
    // In force (the block before said the deciding block is final).
    assert_eq!(names_in_force(&chain), vec![zero, alice]);
    assert!(status(&chain).consensus.next.is_none());

    // TWO PRODUCERS: a change needs both. The proposal stays open with its
    // proposer's yes, as the service's record of it.
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&most));
    assert_eq!(did.answer, Ok(psio::to_pssz(&2u32)));
    assert_eq!(
        did.said,
        vec![(
            Some(vec![zero, alice]),
            ProducersSaid::Proposed(2, most.clone(), zero, did.at, did.at + DECISION_LIFETIME)
        )]
    );
    let open = DecisionRow {
        id: 2,
        change: most.clone(),
        proposer: zero,
        proposed: did.at,
        expires: did.at + DECISION_LIFETIME,
        yes: vec![zero],
        no: vec![],
        kind: 3,
        subject: 5,
    };
    assert_eq!(open_decision(&chain, 2), Some(open.clone()));
    assert_eq!(decision_end(&chain, 2), None);
    // The same change proposed again is the same decision, and a vote
    // the account already has there changes nothing and says nothing.
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&most));
    assert_eq!(did.answer, Ok(psio::to_pssz(&2u32)));
    assert_eq!(did.said, vec![]);
    assert_eq!(open_decision(&chain, 2), Some(open));
    // A no that leaves too few to carry it closes it: refused.
    let did = producers_act(&mut chain, 0, alice, "vote", vote(2, VOTE_NO));
    assert_eq!(did.answer, nothing);
    let ended = DecisionEnd {
        id: 2,
        change: most.clone(),
        outcome: 2,
        yes: 1,
        no: 1,
        block: did.block,
        at: did.at,
    };
    assert_eq!(
        did.said,
        vec![
            (
                Some(vec![zero, alice]),
                ProducersSaid::Voted(2, alice, VOTE_NO)
            ),
            (None, ProducersSaid::Decided(ended.clone())),
        ]
    );
    assert_eq!(open_decision(&chain, 2), None);
    assert_eq!(decision_end(&chain, 2), Some(ended));
    let most_now = |chain: &mut Chain| {
        producers_act(chain, 0, bob, "getMaxProds", Vec::new())
            .answer
            .unwrap()
    };
    assert_eq!(most_now(&mut chain), psio::to_pssz(&13u8));

    // The yes that reaches the number needed makes the change.
    let did = producers_act(&mut chain, 0, alice, "propose", asks(&most));
    assert_eq!(did.answer, Ok(psio::to_pssz(&3u32)));
    assert_eq!(most_now(&mut chain), psio::to_pssz(&13u8));
    let did = producers_act(&mut chain, 0, zero, "vote", vote(3, VOTE_YES));
    assert_eq!(did.answer, nothing);
    assert_eq!(
        did.said,
        vec![
            (
                Some(vec![zero, alice]),
                ProducersSaid::Voted(3, zero, VOTE_YES)
            ),
            (
                None,
                ProducersSaid::Decided(DecisionEnd {
                    id: 3,
                    change: most.clone(),
                    outcome: 1,
                    yes: 2,
                    no: 0,
                    block: did.block,
                    at: did.at,
                })
            ),
        ]
    );
    assert_eq!(open_decision(&chain, 3), None);
    assert_eq!(most_now(&mut chain), psio::to_pssz(&5u8));

    // A DECISION IS OPEN FOR A WEEK. A vote on one that is past its time
    // retires it as expired and counts for nothing.
    let leave = Change::Remove(alice);
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&leave));
    assert_eq!(did.answer, Ok(psio::to_pssz(&4u32)));
    let expires = did.at + DECISION_LIFETIME;
    assert_eq!(open_decision(&chain, 4).unwrap().expires, expires);
    let did = producers_act(
        &mut chain,
        DECISION_LIFETIME,
        alice,
        "vote",
        vote(4, VOTE_YES),
    );
    assert_eq!(did.answer, nothing);
    assert!(did.at >= expires);
    assert_eq!(
        did.said,
        vec![(
            None,
            ProducersSaid::Decided(DecisionEnd {
                id: 4,
                change: leave.clone(),
                outcome: 3,
                yes: 1,
                no: 0,
                block: did.block,
                at: did.at,
            })
        )]
    );
    assert_eq!(open_decision(&chain, 4), None);
    assert!(status(&chain).consensus.next.is_none());

    // ITS PROPOSER TAKES A DECISION BACK, and nobody else.
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&leave));
    assert_eq!(did.answer, Ok(psio::to_pssz(&5u32)));
    no(
        producers_act(&mut chain, 0, alice, "withdraw", numbered(5)),
        "only its proposer takes a decision back",
    );
    let did = producers_act(&mut chain, 0, zero, "withdraw", numbered(5));
    assert_eq!(did.answer, nothing);
    assert_eq!(
        did.said,
        vec![(
            None,
            ProducersSaid::Decided(DecisionEnd {
                id: 5,
                change: leave,
                outcome: 4,
                yes: 1,
                no: 0,
                block: did.block,
                at: did.at,
            })
        )]
    );
    assert_eq!(open_decision(&chain, 5), None);

    // A CANDIDATE THAT LEAVES ends the decision to admit it: void.
    let did = producers_act(&mut chain, 0, bob, "regCandidate", candidate("b:1"));
    assert_eq!(did.answer, nothing);
    let admit = Change::Admit(bob);
    let did = producers_act(&mut chain, 0, alice, "propose", asks(&admit));
    assert_eq!(did.answer, Ok(psio::to_pssz(&6u32)));
    assert_eq!(
        did.said,
        vec![(
            Some(vec![zero, alice, bob]),
            ProducersSaid::Proposed(6, admit.clone(), alice, did.at, did.at + DECISION_LIFETIME)
        )]
    );
    let did = producers_act(&mut chain, 0, bob, "unregCand", Vec::new());
    assert_eq!(did.answer, nothing);
    assert_eq!(
        did.said,
        vec![
            (None, ProducersSaid::CandidateGone(bob)),
            (
                None,
                ProducersSaid::Decided(DecisionEnd {
                    id: 6,
                    change: admit,
                    outcome: 5,
                    yes: 1,
                    no: 0,
                    block: did.block,
                    at: did.at,
                })
            ),
        ]
    );
    assert_eq!(open_decision(&chain, 6), None);
    // The results are kept, each under its number.
    assert_eq!(
        (1..=7)
            .map(|id| decision_end(&chain, id).map(|end| end.outcome))
            .collect::<Vec<_>>(),
        vec![Some(1), Some(2), Some(1), Some(3), Some(4), Some(5), None]
    );
}

/// Whether `holder` holds this code at setcode (`holdCode`)
fn held(chain: &Chain, holder: &str, hash: &psibase::Checksum256) -> bool {
    setcode_row(chain, 4, &psio::to_key(&(account(holder), *hash, 0u8, 1u8))).is_some()
}

// SETCODE READS WHAT STORED CODE INFLATES TO FROM THE HEAD OF ITS ROW, NOT
// THE WHOLE ROW (doc/consensus/claims.md, section 5: the size is the four
// bytes at 38 of the packed row; the C++ library's `storedCodeSize`). A
// row is megabytes of code and the size is asked at every hold and by
// `init` for every code. No row too short to hold its size can be written
// through the node's check; put there under the check, as damage would,
// setcode says so in the row's own words.
// FAULT (found by the reading of the C++ half): the Rust service unpacked
// the whole row to read four bytes, and a row that did not unpack ended
// the service with the unpacker's words.
#[test]
fn setcode_reads_a_stored_codes_size_from_the_head_of_its_row() {
    let mut chain = Chain::new("setcode-size");
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let of = |hash: &psibase::Checksum256| psio::to_pssz(&(*hash, 0u8, 1u8));
    let native_put = |chain: &mut Chain, key: &[u8], value: &[u8]| {
        let bc = chain.block();
        let session = bc.db.start_write(chain.writer.clone()).unwrap();
        bc.db.kv_put_raw(DbId::Native, key, value).unwrap();
        session.commit().unwrap();
        chain.finish(bc);
    };
    let row_of = |hash: &psibase::Checksum256, size: u32| {
        psio::to_pssz(&psibase::CodeByHashRow {
            codeHash: *hash,
            vmType: 0,
            vmVersion: 1,
            inflatedSize: size,
            code: vec![1, 2, 3],
        })
    };
    let at = |hash: &psibase::Checksum256| psio::to_key(&psibase::code_by_hash_key(hash, 0, 1));

    // The head alone, 42 bytes: up to the size and with it, and nothing of
    // the code, not even where it begins. It does not unpack as a row; the
    // size is read from it all the same.
    let head_only = psibase::sha256(b"the head of a row");
    let whole = row_of(&head_only, 77);
    assert_eq!(&whole[38..42], &77u32.to_le_bytes());
    assert!(psio::from_pssz::<psibase::CodeByHashRow>(&whole[..42]).is_err());
    native_put(&mut chain, &at(&head_only), &whole[..42]);
    assert_eq!(
        sc(&mut chain, "keeper", "holdCode", of(&head_only)),
        nothing
    );
    assert_eq!(counted(&chain, &head_only), Some((77, 1)));

    // One byte less: the size is not all there
    const NO_ROW: &str = "CodeByHashRow has invalid format";
    let short = psibase::sha256(b"a row too short");
    native_put(&mut chain, &at(&short), &row_of(&short, 78)[..41]);
    refused_by(
        "setcode",
        sc(&mut chain, "keeper", "holdCode", of(&short)),
        NO_ROW,
    );
    assert!(!held(&chain, "keeper", &short));
    // `init` meets it where an account's row names it, and says the same
    native_put(
        &mut chain,
        &psio::to_key(&psibase::code_key(account("ghost"))),
        &psio::to_pssz(&CodeRow {
            codeNum: account("ghost"),
            flags: 0,
            codeHash: short,
            vmType: 0,
            vmVersion: 1,
        }),
    );
    refused_by(
        "setcode",
        sc(&mut chain, "alice", "init", Vec::new()),
        NO_ROW,
    );
}

// CODE THAT AN ACCOUNT HOLDS STAYS STORED (doc/consensus/claims-build.md,
// 3.3): `holdCode` makes the sender one more holder of code that is
// stored, without running it. FAULT (found by the second reading of the
// services): a key is stored with the id of its checker's code, and
// nothing kept that code. This is what a key service keeps it with.
#[test]
fn setcode_keeps_code_that_an_account_holds() {
    let mut chain = Chain::new("setcode-hold");
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let no = |result: Result<Vec<u8>, String>, text: &str| refused_by("setcode", result, text);
    const NOT_STORED: &str = "the code to hold is not stored";
    const NO_HOLD: &str = "the sender does not hold that code";
    let module_one = module(1);
    let size = module_one.len() as u32;
    let one = psibase::compress_code(&module_one);
    let h1 = psibase::sha256(&one);
    let set = |service: &str, size: u32, code: &[u8]| {
        psio::to_pssz(&(account(service), 0u8, 0u8, size, code.to_vec()))
    };
    let of = |hash: &psibase::Checksum256, version: u8| psio::to_pssz(&(*hash, 0u8, version));

    // HELD BEFORE `init` HAS COUNTED ANYTHING (a chain's first block): the
    // hold is there, and `init` counts it beside the account that runs
    // the code.
    let db = genesis_hash(DB_WASM);
    assert_eq!(sc(&mut chain, "keeper", "holdCode", of(&db, 1)), nothing);
    assert!(held(&chain, "keeper", &db));
    assert_eq!(sc(&mut chain, "alice", "init", Vec::new()), nothing);
    assert_eq!(counted(&chain, &db), Some((DB_WASM.len() as u32, 2)));

    // Code nobody stored is not held; nor is code under a version it is
    // not stored under (version 0 is not read as the chain's default)
    no(sc(&mut chain, "keeper", "holdCode", of(&h1, 1)), NOT_STORED);
    assert_eq!(
        sc(&mut chain, "alice", "setCode", set("alice", size, &one)),
        nothing
    );
    no(sc(&mut chain, "keeper", "holdCode", of(&h1, 0)), NOT_STORED);
    assert_eq!(
        (refs(&chain, &h1), held(&chain, "keeper", &h1)),
        (Some(1), false)
    );

    // A hold is one more holder. A second by the same account changes
    // nothing; another account's is its own.
    assert_eq!(sc(&mut chain, "keeper", "holdCode", of(&h1, 1)), nothing);
    assert_eq!(
        (refs(&chain, &h1), held(&chain, "keeper", &h1)),
        (Some(2), true)
    );
    assert_eq!(sc(&mut chain, "keeper", "holdCode", of(&h1, 1)), nothing);
    assert_eq!(refs(&chain, &h1), Some(2));
    assert_eq!(sc(&mut chain, "other", "holdCode", of(&h1, 1)), nothing);
    assert_eq!(refs(&chain, &h1), Some(3));

    // THE ONLY ACCOUNT THAT RUNS THE CODE LETS GO OF IT: the code stays
    assert_eq!(
        sc(&mut chain, "alice", "setCode", set("alice", 0, &[])),
        nothing
    );
    assert!(code_of(&chain, "alice").is_none());
    assert_eq!(counted(&chain, &h1), Some((size, 2)));
    assert!(code_by_hash(&chain, &h1).is_some());
    // (`init` counts the holds again)
    assert_eq!(sc(&mut chain, "alice", "init", Vec::new()), nothing);
    assert_eq!(counted(&chain, &h1), Some((size, 2)));

    // Letting go: only of a hold the sender has. The last holder's
    // removes the code, as for any holder.
    no(sc(&mut chain, "alice", "releaseCode", of(&h1, 1)), NO_HOLD);
    assert_eq!(sc(&mut chain, "other", "releaseCode", of(&h1, 1)), nothing);
    no(sc(&mut chain, "other", "releaseCode", of(&h1, 1)), NO_HOLD);
    assert_eq!(
        (refs(&chain, &h1), held(&chain, "other", &h1)),
        (Some(1), false)
    );
    assert!(code_by_hash(&chain, &h1).is_some());
    assert_eq!(sc(&mut chain, "keeper", "releaseCode", of(&h1, 1)), nothing);
    assert_eq!(
        (refs(&chain, &h1), held(&chain, "keeper", &h1)),
        (None, false)
    );
    assert!(code_by_hash(&chain, &h1).is_none());

    // THE ZERO HASH NAMES NO CODE, whatever is counted under it: an
    // account that has flags and no code has a row of the zero hash, and
    // `init` counts it. FAULT (found by the second reading): that count
    // let the zero hash be held.
    let zero = psibase::Checksum256::default();
    assert_eq!(
        sc(
            &mut chain,
            "setcode",
            "setFlags",
            psio::to_pssz(&(account("flagged"), 4u64))
        ),
        nothing
    );
    assert_eq!(sc(&mut chain, "alice", "init", Vec::new()), nothing);
    no(
        sc(&mut chain, "keeper", "holdCode", of(&zero, 0)),
        NOT_STORED,
    );
    assert!(setcode_row(
        &chain,
        4,
        &psio::to_key(&(account("keeper"), zero, 0u8, 0u8))
    )
    .is_none());
}

/// A service that answers every action with one byte, or with nothing
fn answers(byte: Option<u8>) -> Vec<u8> {
    let body = match byte {
        Some(byte) => format!("(call $setRetval (i32.const {}) (i32.const 1))", byte),
        None => "(nop)".to_string(),
    };
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\00\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32) {body}))"#
    ))
    .unwrap()
}

// A CANDIDATE'S KEY IS PROVEN ONLY WHERE ITS CHECKER ANSWERS `true`
// (doc/consensus/claims-build.md, 3.3: a checker accepts by returning the
// one byte 01, and for nothing else). FAULT (found by the second reading
// of the services): `producers` threw the answer away, so a checker that
// returned without accepting had proven the key.
#[test]
fn producers_take_a_proof_only_from_a_checker_that_answers_true() {
    let mut chain = Chain::with_services(
        "producers-proof",
        wat::parse_str(TRANSACT_WAT).unwrap(),
        false,
        vec![
            ("says-yes", CodeRow::IS_VERIFY, answers(Some(1))),
            ("says-no", CodeRow::IS_VERIFY, answers(Some(0))),
            ("says-nothing", CodeRow::IS_VERIFY, answers(None)),
            // (aborts with the one byte 01: the node writes an abort's
            // bytes where a value's would be)
            ("says-aborts", CodeRow::IS_VERIFY, says(&[1], true)),
        ],
        |_| {},
    );
    // (a claim names the code a verify service holds, by its hash)
    let codes = ["says-yes", "says-no", "says-nothing", "says-aborts"]
        .map(|name| (name, code_of(&chain, name).expect("its code").codeHash));
    let key = move |service: &str| Claim {
        verifier: codes
            .iter()
            .find(|(name, _)| *name == service)
            .expect("one of the four")
            .1,
        rawData: vec![1, 2, 3],
    };
    let candidate =
        |claim: &Claim| psio::to_pssz(&("a:1".to_string(), claim.clone(), b"proof".to_vec()));
    let proven = |chain: &mut Chain, who: &str| {
        let row = pr(
            chain,
            "bob",
            "getCandidate",
            psio::to_pssz(&(account(who),)),
        )
        .unwrap();
        psio::from_pssz::<Option<(AccountNumber, String, Claim, Option<Claim>, bool)>>(&row)
            .unwrap()
            .map(|row| row.4)
    };
    refused_by(
        "producers",
        pr(
            &mut chain,
            "alice",
            "regCandidate",
            candidate(&key("says-no")),
        ),
        "the claim's code did not accept the proof",
    );
    // (no answer at all is no `true` either. The code is asked by its
    // hash, and the library takes the one byte 01 and nothing else: an
    // answer of no bytes is a no, in the same words, where a caller by
    // account stopped at reading it)
    refused_by(
        "producers",
        pr(
            &mut chain,
            "alice",
            "regCandidate",
            candidate(&key("says-nothing")),
        ),
        "the claim's code did not accept the proof",
    );
    // (an abort is no `true` either, whatever its bytes are: this code
    // aborts with the one byte 01. The service's run goes on, and it
    // refuses in the same words)
    refused_by(
        "producers",
        pr(
            &mut chain,
            "alice",
            "regCandidate",
            candidate(&key("says-aborts")),
        ),
        "the claim's code did not accept the proof",
    );
    assert_eq!(proven(&mut chain, "alice"), None);
    assert_eq!(
        pr(
            &mut chain,
            "alice",
            "regCandidate",
            candidate(&key("says-yes"))
        ),
        Ok(Vec::new())
    );
    assert_eq!(proven(&mut chain, "alice"), Some(true));

    // THE PROOF THAT A FINALITY KEY IS HELD, the same way (`verifyPop`).
    // THE FAULT THIS HOLDS: `regFinality` went on wherever the checker
    // returned, whatever it answered.
    let finality = |service: &str| psio::to_pssz(&(Some(key(service)), b"proof".to_vec()));
    let registered = |chain: &mut Chain| {
        let row = pr(
            chain,
            "bob",
            "getCandidate",
            psio::to_pssz(&(account("alice"),)),
        )
        .unwrap();
        psio::from_pssz::<Option<(AccountNumber, String, Claim, Option<Claim>, bool)>>(&row)
            .unwrap()
            .and_then(|row| row.3)
    };
    refused_by(
        "producers",
        pr(&mut chain, "alice", "regFinality", finality("says-no")),
        "the claim's code did not accept the proof",
    );
    refused_by(
        "producers",
        pr(&mut chain, "alice", "regFinality", finality("says-nothing")),
        "the claim's code did not accept the proof",
    );
    refused_by(
        "producers",
        pr(&mut chain, "alice", "regFinality", finality("says-aborts")),
        "the claim's code did not accept the proof",
    );
    assert_eq!(registered(&mut chain), None);
    assert_eq!(
        pr(&mut chain, "alice", "regFinality", finality("says-yes")),
        Ok(Vec::new())
    );
    assert_eq!(registered(&mut chain), Some(key("says-yes")));
}

// A SEAT'S FINALITY KEY IS ITS ACCOUNT'S REGISTRATION, AND STAYS SO
// (gofractally/psibase#2484). Every set the service asks for is held to
// that, seat by seat. THE FAULT THIS HOLDS: `regFinality` was open to a
// seated producer, and `None` needs no proof. One producer that sent it
// had a seat that was no longer its registration, and from then on every
// set that kept it was refused: no admission, no removal of another, no
// key taken by another. One account stopped every change of the set but
// its own removal.
//
// So `regFinality` is refused while the sender has a seat, in force or
// waiting. A seated producer changes its finality key by leaving the set
// and being admitted again.
const FINALITY_SEATED: &str = "Cannot change the finality key: account is an active producer";
const FINALITY_WAITING: &str =
    "Cannot change the finality key: account is scheduled to become a producer";

/// A chain whose one checker accepts every proof (`says-yes`), with the
/// accounts `alice`, `bob` and `carol`, and its one producer the name 0.
fn chain_of_finality_keys(name: &str) -> Chain {
    let mut chain = Chain::with_services(
        name,
        wat::parse_str(TRANSACT_WAT).unwrap(),
        false,
        vec![("says-yes", CodeRow::IS_VERIFY, answers(Some(1)))],
        |_| {},
    );
    accounts_to_seat(&mut chain, &["alice", "bob", "carol"]);
    // (a seat's key names code the chain's record lists, or the node
    // refuses the set at the put of the status row: the record lists
    // the code of `says-yes` under the hash `yes_key` names)
    assert!(status(&chain)
        .consensus
        .current
        .services
        .iter()
        .any(|service| service.codeNum == account("says-yes") && service.codeHash == yes_code()));
    chain
}

/// The hash of the code of the checker `says-yes`, as a chain of this
/// file stores it
fn yes_code() -> psibase::Checksum256 {
    psibase::CodeByHashRow::of_module(&answers(Some(1)), 0, 1).codeHash
}

/// A key of the checker `says-yes`: a claim names the checker's code
fn yes_key(n: u8) -> Claim {
    Claim {
        verifier: yes_code(),
        rawData: vec![n, n, n],
    }
}

/// The arguments of `regCandidate`: an address, the key, its proof
fn offers(claim: &Claim) -> Vec<u8> {
    let proof = if *claim == Claim::default() {
        Vec::new()
    } else {
        b"proof".to_vec()
    };
    psio::to_pssz(&("x:1".to_string(), claim.clone(), proof))
}

/// The arguments of `regFinality`: the key and its proof, or none
fn finality_of(key: Option<Claim>) -> Vec<u8> {
    let proof = key.as_ref().map_or(Vec::new(), |_| b"proof".to_vec());
    psio::to_pssz(&(key, proof))
}

/// A block that says the block before it is final, and does nothing
/// else: a set that was decided in the block before is in force after it.
fn a_block_more(chain: &mut Chain) {
    producers_act(chain, 0, account("carol"), "getMaxProds", Vec::new())
        .answer
        .unwrap();
}

/// The seat of `name` in the set in force
fn seat_in_force(chain: &Chain, name: AccountNumber) -> Option<Producer> {
    match &status(chain).consensus.current.data {
        ConsensusData::CftConsensus(cft) => cft.producers.iter().find(|p| p.name == name).cloned(),
        other => panic!("the chain of the test is CFT: {other:?}"),
    }
}

/// The finality key `name` has registered (`None`: none, or no candidate)
fn finality_registered(chain: &mut Chain, name: AccountNumber) -> Option<Claim> {
    let row = pr(chain, "carol", "getCandidate", psio::to_pssz(&(name,))).unwrap();
    psio::from_pssz::<Option<(AccountNumber, String, Claim, Option<Claim>, bool)>>(&row)
        .unwrap()
        .and_then(|row| row.3)
}

// THE SCENARIO OF THE READING. alice is seated with a finality key and
// sends `regFinality(None, [])`. Afterwards the set still changes: another
// is admitted, another producer takes a key of its own, another is
// removed. (On the service as it was, the yes that decides the admission
// was refused with "The finality key of alice is not the one it
// registered", and so was each of the other two.)
#[test]
fn a_seated_producer_does_not_stop_the_set_by_its_finality_key() {
    let mut chain = chain_of_finality_keys("producers-finality-seat");
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let zero = AccountNumber::new(0);
    let (alice, bob) = (account("alice"), account("bob"));
    let asks = |change: &Change| psio::to_pssz(&(change.clone(),));
    let yes = |id: u32| psio::to_pssz(&(id, VOTE_YES));

    // alice offers itself with no key to sign blocks with (a test chain's
    // seat) and a finality key, and the one producer admits it.
    let did = producers_act(
        &mut chain,
        0,
        alice,
        "regCandidate",
        offers(&Claim::default()),
    );
    assert_eq!(did.answer, nothing);
    let did = producers_act(
        &mut chain,
        0,
        alice,
        "regFinality",
        finality_of(Some(yes_key(1))),
    );
    assert_eq!(did.answer, nothing);
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&Change::Admit(alice)));
    assert_eq!(did.answer, Ok(psio::to_pssz(&1u32)));
    a_block_more(&mut chain);
    assert_eq!(names_in_force(&chain), vec![zero, alice]);
    assert_eq!(
        seat_in_force(&chain, alice).unwrap().finality,
        Some(yes_key(1))
    );

    // SEATED, IT SENDS `regFinality(None, [])`. (What it was answered is
    // looked at last: first, what the set can still do.)
    let answered = producers_act(&mut chain, 0, alice, "regFinality", finality_of(None)).answer;

    // AN ADMISSION OF ANOTHER: both producers' yes.
    let did = producers_act(
        &mut chain,
        0,
        bob,
        "regCandidate",
        offers(&Claim::default()),
    );
    assert_eq!(did.answer, nothing);
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&Change::Admit(bob)));
    assert_eq!(did.answer, Ok(psio::to_pssz(&2u32)));
    let did = producers_act(&mut chain, 0, alice, "vote", yes(2));
    assert_eq!(did.answer, nothing, "the yes that admits bob");
    a_block_more(&mut chain);
    assert_eq!(names_in_force(&chain), vec![zero, alice, bob]);

    // ANOTHER PRODUCER TAKES A KEY OF ITS OWN: the set with that key in
    // its seat, and every other seat as it is.
    let did = producers_act(&mut chain, 0, bob, "regCandidate", offers(&yes_key(2)));
    assert_eq!(did.answer, nothing);
    // (WHAT IS SAID OF A KEY names the code of its claim by the hash
    // the claim holds, and no account: a function of the claim alone.)
    let key_id: [u8; 32] = psibase::sha256(&psio::to_pssz(&yes_key(2))).into();
    assert_eq!(
        did.said,
        vec![(
            None,
            ProducersSaid::CandidateSet(
                bob,
                psio::pssz::BoundedString("x:1".into()),
                yes_code(),
                key_id,
                true,
                false
            )
        )]
    );
    let did = producers_act(&mut chain, 0, bob, "takeKey", Vec::new());
    assert_eq!(did.answer, nothing, "bob takes its key");
    assert!(
        did.said.contains(&(
            None,
            ProducersSaid::KeyTaken(bob, yes_code(), key_id, did.block)
        )),
        "{:?}",
        did.said
    );
    a_block_more(&mut chain);
    assert_eq!(seat_in_force(&chain, bob).unwrap().auth, yes_key(2));

    // A REMOVAL OF ANOTHER: two of the three.
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&Change::Remove(bob)));
    assert_eq!(did.answer, Ok(psio::to_pssz(&3u32)));
    let did = producers_act(&mut chain, 0, alice, "vote", yes(3));
    assert_eq!(did.answer, nothing, "the yes that removes bob");
    a_block_more(&mut chain);
    assert_eq!(names_in_force(&chain), vec![zero, alice]);

    // AND WHY: the seated producer was refused, so its seat is its
    // registration still.
    refused_by("producers", answered, FINALITY_SEATED);
    assert_eq!(
        seat_in_force(&chain, alice).unwrap().finality,
        Some(yes_key(1))
    );
    assert_eq!(finality_registered(&mut chain, alice), Some(yes_key(1)));
}

// THE NODE REFUSES A SET WHOSE CLAIM NAMES CODE THE RECORD NO LONGER
// LISTS, THROUGH EACH ACTION BY WHICH THE SERVICE ASKS FOR A SET
// (doc/consensus/claims-build.md, 5.5). The service holds a key to the
// record where the key is REGISTERED, and asks nothing of a claim's code
// where it asks for a set: that rule is the node's, written in the node
// alone and asked at the service's put of the status row
// (`verify_status_change`). Between a registration and a seat the
// record may change, and then the node is what refuses.
//
// alice has a seat and bob is a candidate. Each registers a key of the
// checker `says-yes`, whose code the record lists. The checker's account
// loses its mark, and the record that follows lists its code no more.
// alice's `takeKey` and the vote that decides bob's admission each ask
// for a set with such a key in a seat: each is refused in the node's
// words, and the set in force is what it was.
//
// (The third action that asks for a set, `setProducers`, is a first
// block's alone, and of a first block's claims the node asks nothing
// yet: "The first block is held to the claims rule", 5.2 of that text,
// is a later step with a test of its own.)
#[test]
fn the_node_refuses_a_set_whose_claim_names_code_the_record_lost() {
    use psinode_native::header_validation::CLAIM_WITHOUT_SERVICE;
    let mut chain = chain_of_finality_keys("producers-code-not-listed");
    let no = |did: ProducersDid, text: &str| refused_by("the node", did.answer, text);
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let zero = AccountNumber::new(0);
    let (alice, bob) = (account("alice"), account("bob"));
    let asks = |change: &Change| psio::to_pssz(&(change.clone(),));
    let yes = |id: u32| psio::to_pssz(&(id, VOTE_YES));

    // alice is seated, with no key. Then she and bob each register one.
    let did = producers_act(
        &mut chain,
        0,
        alice,
        "regCandidate",
        offers(&Claim::default()),
    );
    assert_eq!(did.answer, nothing);
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&Change::Admit(alice)));
    assert_eq!(did.answer, Ok(psio::to_pssz(&1u32)));
    a_block_more(&mut chain);
    assert_eq!(names_in_force(&chain), vec![zero, alice]);
    for (who, key) in [(alice, yes_key(1)), (bob, yes_key(2))] {
        let did = producers_act(&mut chain, 0, who, "regCandidate", offers(&key));
        assert_eq!(did.answer, nothing, "{who} registers a key of listed code");
    }

    // THE CHECKER LOSES ITS MARK. No seat has a key of it, so the node
    // lets the mark go; the block announces the list without it, and
    // that list is in office once the change has ended.
    assert_eq!(
        sc(
            &mut chain,
            "setcode",
            "setFlags",
            psio::to_pssz(&(account("says-yes"), 0u64))
        ),
        nothing
    );
    for _ in 0..4 {
        a_block_more(&mut chain);
    }
    let record = status(&chain).consensus;
    assert!(record.next.is_none(), "the change of the list has ended");
    assert!(
        record.current.listed(&yes_code()).is_none(),
        "the record lists the code no more"
    );

    // `takeKey`: the set with alice's key in her seat.
    no(
        producers_act(&mut chain, 0, alice, "takeKey", Vec::new()),
        CLAIM_WITHOUT_SERVICE,
    );
    // The vote that decides an admission: the set with bob's key in a
    // seat. (The proposal is the first yes of the two it needs.)
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&Change::Admit(bob)));
    assert_eq!(did.answer, Ok(psio::to_pssz(&2u32)));
    no(
        producers_act(&mut chain, 0, alice, "vote", yes(2)),
        CLAIM_WITHOUT_SERVICE,
    );
    // Nothing of either was kept.
    a_block_more(&mut chain);
    assert_eq!(names_in_force(&chain), vec![zero, alice]);
    assert_eq!(seat_in_force(&chain, alice).unwrap().auth, Claim::default());
    assert!(status(&chain).consensus.next.is_none(), "no set waits");
    assert_eq!(
        open_decision(&chain, 2).map(|row| row.yes),
        Some(vec![zero])
    );
}

// WHO CHANGES A FINALITY KEY, AND WHEN. A candidate with no seat, as it
// likes; the key it gives up is free for another. An account with a
// seat, waiting or in force, not at all: neither another key, nor none,
// nor the key it has. It leaves the set, registers the key, and is
// admitted again with it. Beside these, the refusals of `regFinality`
// that no test held: one holder for a key, and only a candidate has one.
#[test]
fn a_producer_changes_its_finality_key_only_by_leaving_the_set() {
    let mut chain = chain_of_finality_keys("producers-finality-change");
    let no = |did: ProducersDid, text: &str| refused_by("producers", did.answer, text);
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let zero = AccountNumber::new(0);
    let (alice, bob, carol) = (account("alice"), account("bob"), account("carol"));
    let asks = |change: &Change| psio::to_pssz(&(change.clone(),));
    let yes = |id: u32| psio::to_pssz(&(id, VOTE_YES));
    let registers = |chain: &mut Chain, who: AccountNumber, key: Option<Claim>| {
        producers_act(chain, 0, who, "regFinality", finality_of(key))
    };

    // ONLY A CANDIDATE HAS A FINALITY KEY, AND A KEY HAS ONE HOLDER.
    no(
        registers(&mut chain, carol, Some(yes_key(1))),
        "Not a registered candidate",
    );
    for who in [alice, bob] {
        let did = producers_act(
            &mut chain,
            0,
            who,
            "regCandidate",
            offers(&Claim::default()),
        );
        assert_eq!(did.answer, nothing);
    }
    assert_eq!(
        registers(&mut chain, alice, Some(yes_key(1))).answer,
        nothing
    );
    no(
        registers(&mut chain, bob, Some(yes_key(1))),
        "Finality key already registered by alice",
    );
    assert_eq!(finality_registered(&mut chain, bob), None);

    // A CANDIDATE WITH NO SEAT changes its key as it likes, and the key
    // it gave up is free.
    assert_eq!(
        registers(&mut chain, alice, Some(yes_key(2))).answer,
        nothing
    );
    assert_eq!(registers(&mut chain, bob, Some(yes_key(1))).answer, nothing);
    assert_eq!(registers(&mut chain, bob, None).answer, nothing);
    assert_eq!(finality_registered(&mut chain, alice), Some(yes_key(2)));
    assert_eq!(finality_registered(&mut chain, bob), None);

    // WHILE ITS SEAT WAITS (decided in the block before, not in force
    // yet), alice changes nothing of it.
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&Change::Admit(alice)));
    assert_eq!(did.answer, Ok(psio::to_pssz(&1u32)));
    assert_eq!(names_in_force(&chain), vec![zero]);
    no(registers(&mut chain, alice, None), FINALITY_WAITING);
    // IN FORCE: not another key, not none, not the key it has.
    assert_eq!(names_in_force(&chain), vec![zero, alice]);
    no(registers(&mut chain, alice, None), FINALITY_SEATED);
    no(
        registers(&mut chain, alice, Some(yes_key(3))),
        FINALITY_SEATED,
    );
    no(
        registers(&mut chain, alice, Some(yes_key(2))),
        FINALITY_SEATED,
    );
    assert_eq!(finality_registered(&mut chain, alice), Some(yes_key(2)));
    assert_eq!(
        seat_in_force(&chain, alice).unwrap().finality,
        Some(yes_key(2))
    );

    // IT LEAVES THE SET (both producers' yes), and until the set without
    // it is in force its seat is in force.
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&Change::Remove(alice)));
    assert_eq!(did.answer, Ok(psio::to_pssz(&2u32)));
    let did = producers_act(&mut chain, 0, alice, "vote", yes(2));
    assert_eq!(did.answer, nothing);
    no(
        registers(&mut chain, alice, Some(yes_key(3))),
        FINALITY_SEATED,
    );
    assert_eq!(names_in_force(&chain), vec![zero]);
    // With no seat it registers the other key, and is admitted with it.
    assert_eq!(
        registers(&mut chain, alice, Some(yes_key(3))).answer,
        nothing
    );
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&Change::Admit(alice)));
    assert_eq!(did.answer, Ok(psio::to_pssz(&3u32)));
    a_block_more(&mut chain);
    assert_eq!(
        seat_in_force(&chain, alice).unwrap().finality,
        Some(yes_key(3))
    );
}

// WHAT IS VOTED IS WHAT IS SEATED, for the finality key as for the key
// that signs blocks. An admission is of one candidate, and its seat is
// that candidate's registration as it is when the last yes is counted:
// the yes given before was given to the finality key it had then. So a
// candidate that registers another finality key, or none in place of
// one, ends its own open admission as void, with the votes it had (as a
// changed block key does, and as leaving does). Registering the key it
// has ends nothing. Proposed again, it is admitted with what it has.
#[test]
fn a_changed_finality_key_ends_the_open_admission() {
    let mut chain = chain_of_finality_keys("producers-finality-admit");
    let no = |did: ProducersDid, text: &str| refused_by("producers", did.answer, text);
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let zero = AccountNumber::new(0);
    let (alice, bob) = (account("alice"), account("bob"));
    let asks = |change: &Change| psio::to_pssz(&(change.clone(),));
    let yes = |id: u32| psio::to_pssz(&(id, VOTE_YES));
    let registers = |chain: &mut Chain, who: AccountNumber, key: Option<Claim>| {
        producers_act(chain, 0, who, "regFinality", finality_of(key))
    };
    // How the admission `id` of bob ended in the block of `did`: void,
    // with the proposer's yes, and said to anybody, once.
    let ended_void = |chain: &Chain, did: &ProducersDid, id: u32| {
        let ended = DecisionEnd {
            id,
            change: Change::Admit(bob),
            outcome: 5,
            yes: 1,
            no: 0,
            block: did.block,
            at: did.at,
        };
        assert_eq!(open_decision(chain, id), None);
        assert_eq!(decision_end(chain, id), Some(ended.clone()));
        let decided: Vec<_> = did
            .said
            .iter()
            .filter(|(_, said)| matches!(said, ProducersSaid::Decided(_)))
            .cloned()
            .collect();
        assert_eq!(decided, vec![(None, ProducersSaid::Decided(ended))]);
    };

    // Two producers, so that one yes leaves a decision open.
    let did = producers_act(
        &mut chain,
        0,
        alice,
        "regCandidate",
        offers(&Claim::default()),
    );
    assert_eq!(did.answer, nothing);
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&Change::Admit(alice)));
    assert_eq!(did.answer, Ok(psio::to_pssz(&1u32)));
    a_block_more(&mut chain);
    assert_eq!(names_in_force(&chain), vec![zero, alice]);

    // bob offers itself with a finality key, and its admission is open
    // with the proposer's yes.
    let did = producers_act(
        &mut chain,
        0,
        bob,
        "regCandidate",
        offers(&Claim::default()),
    );
    assert_eq!(did.answer, nothing);
    assert_eq!(registers(&mut chain, bob, Some(yes_key(1))).answer, nothing);
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&Change::Admit(bob)));
    assert_eq!(did.answer, Ok(psio::to_pssz(&2u32)));
    assert_eq!(open_decision(&chain, 2).unwrap().yes, vec![zero]);

    // THE KEY IT HAS, AGAIN: nothing ends, and nothing is said.
    let did = registers(&mut chain, bob, Some(yes_key(1)));
    assert_eq!(did.answer, nothing);
    assert_eq!(did.said, vec![]);
    assert_eq!(open_decision(&chain, 2).unwrap().yes, vec![zero]);

    // ANOTHER KEY: the admission ends void, and the yes that would have
    // carried it finds nothing to count.
    let did = registers(&mut chain, bob, Some(yes_key(2)));
    assert_eq!(did.answer, nothing);
    ended_void(&chain, &did, 2);
    no(
        producers_act(&mut chain, 0, alice, "vote", yes(2)),
        NO_SUCH_DECISION,
    );
    a_block_more(&mut chain);
    assert_eq!(names_in_force(&chain), vec![zero, alice]);
    assert_eq!(finality_registered(&mut chain, bob), Some(yes_key(2)));

    // NONE IN PLACE OF ONE, likewise.
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&Change::Admit(bob)));
    assert_eq!(did.answer, Ok(psio::to_pssz(&3u32)));
    let did = registers(&mut chain, bob, None);
    assert_eq!(did.answer, nothing);
    ended_void(&chain, &did, 3);
    assert_eq!(finality_registered(&mut chain, bob), None);

    // AND ONE IN PLACE OF NONE. Proposed again after it, bob is admitted
    // with the key it has.
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&Change::Admit(bob)));
    assert_eq!(did.answer, Ok(psio::to_pssz(&4u32)));
    let did = registers(&mut chain, bob, Some(yes_key(3)));
    assert_eq!(did.answer, nothing);
    ended_void(&chain, &did, 4);
    let did = producers_act(&mut chain, 0, zero, "propose", asks(&Change::Admit(bob)));
    assert_eq!(did.answer, Ok(psio::to_pssz(&5u32)));
    let did = producers_act(&mut chain, 0, alice, "vote", yes(5));
    assert_eq!(did.answer, nothing);
    a_block_more(&mut chain);
    assert_eq!(names_in_force(&chain), vec![zero, alice, bob]);
    assert_eq!(
        seat_in_force(&chain, bob).unwrap().finality,
        Some(yes_key(3))
    );
}

// THE SAME RULE AT A CHAIN'S FIRST BLOCK, the one place a set is taken
// as it is given (`setProducers`): a seat's finality key is the one its
// account registered in that block, and no other. (After the first
// block every seat is built from a registration or kept as it is in
// force, so this is where the refusal can still be met.)
#[test]
fn a_first_block_seats_no_finality_key_its_account_has_not_registered() {
    const NOT_REGISTERED: &str = "The finality key of alice is not the one it registered";
    let seated = std::rc::Rc::new(std::cell::RefCell::new(None));
    let wrote = seated.clone();
    let _chain = Chain::with_services(
        "producers-first-finality",
        transact_wasm(),
        true,
        vec![("says-yes", CodeRow::IS_VERIFY, answers(Some(1)))],
        move |bc| {
            let boot = || Tapos {
                expiration: TimePointSec::from_ticks(3),
                ..Default::default()
            };
            // A first block in which alice registers `registered` and
            // the set names alice with `named`
            let first = |registered: Option<Claim>, named: Claim| {
                let mut actions = vec![
                    action("accounts", "accounts", "init", Vec::new()),
                    action(
                        "accounts",
                        "accounts",
                        "newAccount",
                        psio::to_pssz(&(
                            account("alice"),
                            account("auth-any"),
                            NewAccountMode::RequireNew,
                        )),
                    ),
                    action(
                        "alice",
                        "producers",
                        "regCandidate",
                        offers(&Claim::default()),
                    ),
                ];
                if registered.is_some() {
                    actions.push(action(
                        "alice",
                        "producers",
                        "regFinality",
                        finality_of(registered),
                    ));
                }
                let set = vec![Producer {
                    name: account("alice"),
                    auth: Claim::default(),
                    finality: Some(named),
                }];
                actions.push(action(
                    "producers",
                    "producers",
                    "setProducers",
                    psio::to_pssz(&(set,)),
                ));
                actions.push(action("transact", "transact", "finishBoot", Vec::new()));
                actions
            };
            // alice registered none; alice registered another.
            transact_refused_by(
                "producers",
                push(bc, boot(), first(None, yes_key(1))),
                NOT_REGISTERED,
            );
            transact_refused_by(
                "producers",
                push(bc, boot(), first(Some(yes_key(2)), yes_key(1))),
                NOT_REGISTERED,
            );
            // The key it registered is the key of its seat.
            push(bc, boot(), first(Some(yes_key(1)), yes_key(1))).unwrap();
            let status: StatusRow = bc
                .db
                .kv_get(DbId::Native, &psibase::status_key())
                .unwrap()
                .unwrap();
            *wrote.borrow_mut() = status.consensus.next.map(|next| next.consensus.data);
        },
    );
    assert_eq!(
        seated.borrow().clone(),
        Some(ConsensusData::CftConsensus(CftConsensus {
            producers: vec![Producer {
                name: account("alice"),
                auth: Claim::default(),
                finality: Some(yes_key(1)),
            }],
        }))
    );
}

// IN A FIRST BLOCK THE PROOF OF A KEY IS ASKED ALL THE SAME. A chain's
// first block has no record yet, so there the service does not ask
// whether the record lists the code of a key that is registered (the
// test above registers one). That is the only thing it leaves out. The
// claim's code is asked for the proof, by its hash, in a first block as
// in every other: a key whose code does not answer `true` is registered
// in no block, as a candidate's key or as a finality key. (That the
// record IS asked from the second block on:
// `producers_its_rows_checks_and_texts`, a candidate's key and a finality
// key of code the record does not list.)
#[test]
fn a_first_block_asks_the_proof_of_a_key_all_the_same() {
    const NOT_ACCEPTED: &str = "the claim's code did not accept the proof";
    // A key of the checker `says-no`, whose code answers `false`
    let no_key = |n: u8| Claim {
        verifier: psibase::CodeByHashRow::of_module(&answers(Some(0)), 0, 1).codeHash,
        rawData: vec![n, n, n],
    };
    let seated = std::rc::Rc::new(std::cell::RefCell::new(None));
    let wrote = seated.clone();
    let _chain = Chain::with_services(
        "producers-first-proof",
        transact_wasm(),
        true,
        vec![
            ("says-yes", CodeRow::IS_VERIFY, answers(Some(1))),
            ("says-no", CodeRow::IS_VERIFY, answers(Some(0))),
        ],
        move |bc| {
            let boot = || Tapos {
                expiration: TimePointSec::from_ticks(3),
                ..Default::default()
            };
            // A first block in which alice registers `key` to sign
            // blocks with and `finality`, and the set seats alice with
            // the two
            let first = |key: Claim, finality: Claim| {
                let set = vec![Producer {
                    name: account("alice"),
                    auth: key.clone(),
                    finality: Some(finality.clone()),
                }];
                vec![
                    action("accounts", "accounts", "init", Vec::new()),
                    action(
                        "accounts",
                        "accounts",
                        "newAccount",
                        psio::to_pssz(&(
                            account("alice"),
                            account("auth-any"),
                            NewAccountMode::RequireNew,
                        )),
                    ),
                    action("alice", "producers", "regCandidate", offers(&key)),
                    action(
                        "alice",
                        "producers",
                        "regFinality",
                        finality_of(Some(finality)),
                    ),
                    action(
                        "producers",
                        "producers",
                        "setProducers",
                        psio::to_pssz(&(set,)),
                    ),
                    action("transact", "transact", "finishBoot", Vec::new()),
                ]
            };
            // A candidate's key whose code says no; a finality key whose
            // code says no.
            transact_refused_by(
                "producers",
                push(bc, boot(), first(no_key(1), yes_key(2))),
                NOT_ACCEPTED,
            );
            transact_refused_by(
                "producers",
                push(bc, boot(), first(yes_key(1), no_key(2))),
                NOT_ACCEPTED,
            );
            // The same block with both keys under the code that says
            // yes is taken: what was refused was the proof.
            push(bc, boot(), first(yes_key(1), yes_key(2))).unwrap();
            let status: StatusRow = bc
                .db
                .kv_get(DbId::Native, &psibase::status_key())
                .unwrap()
                .unwrap();
            *wrote.borrow_mut() = status.consensus.next.map(|next| next.consensus.data);
        },
    );
    assert_eq!(
        seated.borrow().clone(),
        Some(ConsensusData::CftConsensus(CftConsensus {
            producers: vec![Producer {
                name: account("alice"),
                auth: yes_key(1),
                finality: Some(yes_key(2)),
            }],
        }))
    );
}

// ---------------------------------------------------------------------
// transact: the Rust service in the place of the stub. Transactions go
// through its `processTransaction`, in blocks begun with its startBlock.

use psibase::{Tapos, TimePointSec};

fn action(sender: &str, service: &str, method: &str, args: Vec<u8>) -> Action {
    Action {
        sender: account(sender),
        service: account(service),
        method: MethodNumber::from(method),
        rawData: args.into(),
    }
}

fn signed(tapos: Tapos, actions: Vec<Action>) -> SignedTransaction {
    let actions = actions.into_iter().map(packed_empty).collect();
    let transaction = Transaction {
        tapos,
        actions,
        claims: Vec::new(),
    };
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    }
}

/// What the actions of an applied transaction returned (the service's
/// answer to `processTransaction`), or the text it failed with
fn push(bc: &Rc<BlockContext>, tapos: Tapos, actions: Vec<Action>) -> Result<Vec<Vec<u8>>, String> {
    let (trace, result) = bc.push_transaction(signed(tapos, actions), true, true);
    result.map_err(|e| e.what())?;
    let answer: Vec<u8> = trace.action_traces[0].raw_retval.clone().into();
    Ok(if answer.is_empty() {
        Vec::new()
    } else {
        psio::from_pssz(&answer).unwrap()
    })
}

fn seconds(time: psibase::BlockTime) -> i64 {
    i64::from(time.ticks())
}

/// A tapos of a transaction that is not sequenced, for the block after the
/// head: the head named, expiring `ahead` seconds after the block's time
fn tapos_of(chain: &Chain, ahead: i64) -> Tapos {
    let head = status(chain).head.unwrap();
    Tapos {
        expiration: TimePointSec::from_ticks(seconds(head.header.time) + 1 + ahead),
        flags: 0,
        refBlockIndex: psibase::recent_block_slots(head.header.blockNum).0,
        claimBudget: 0,
    }
}

/// The record of recent blocks as the chain's state holds it (native
/// table 30): the id under each slot that has a row.
fn recent_blocks(chain: &Chain) -> std::collections::BTreeMap<u8, psibase::Checksum256> {
    let bc = chain.block();
    (0..=255u8)
        .filter_map(|slot| {
            let row: Option<psibase::RecentBlockRow> = bc
                .db
                .kv_get(DbId::Native, &psibase::recent_block_key(slot))
                .unwrap();
            row.map(|row| {
                assert_eq!(row.slot, slot, "the row is under its own slot's key");
                (slot, row.blockId)
            })
        })
        .collect()
}

fn transact_refused(result: Result<Vec<Vec<u8>>, String>, text: &str) {
    transact_refused_by("transact", result, text)
}

// (`_service`: as for `refused_by`)
fn transact_refused_by(_service: &str, result: Result<Vec<Vec<u8>>, String>, text: &str) {
    let error = result.expect_err(text);
    assert!(
        error == format!("{text}"),
        "{error:?} is not the refusal {text:?}"
    );
}

#[test]
fn transact_runs_the_transactions_of_blocks() {
    let get_auth = |name: &str| {
        action(
            "alice",
            "accounts",
            "getAuthOf",
            psio::to_pssz(&(account(name),)),
        )
    };
    // THE BOOT, all of it in the genesis block: there is no block to name
    // and no authority is checked until finishBoot has run.
    let mut chain = Chain::with_transact("transact", transact_wasm(), true, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        let mut named = boot.clone();
        named.refBlockIndex = 1;
        transact_refused(
            push(bc, named, vec![get_auth("alice")]),
            psibase::NAMES_NO_BLOCK,
        );
        let answer = push(
            bc,
            boot.clone(),
            vec![
                action("accounts", "accounts", "init", Vec::new()),
                action(
                    "accounts",
                    "accounts",
                    "newAccount",
                    psio::to_pssz(&(
                        account("alice"),
                        account("auth-any"),
                        NewAccountMode::RequireNew,
                    )),
                ),
                action(
                    "accounts",
                    "accounts",
                    "newAccount",
                    psio::to_pssz(&(
                        account("nobody"),
                        account("auth-none"),
                        NewAccountMode::RequireNew,
                    )),
                ),
                // carol is alice's, dave is carol's, eve is nobody's
                action(
                    "alice",
                    "auth-delg",
                    "newAccount",
                    psio::to_pssz(&(
                        account("carolina"),
                        account("alice"),
                        NewAccountMode::RequireNew,
                    )),
                ),
                action(
                    "alice",
                    "auth-delg",
                    "newAccount",
                    psio::to_pssz(&(
                        account("davidson"),
                        account("carolina"),
                        NewAccountMode::RequireNew,
                    )),
                ),
                action(
                    "alice",
                    "auth-delg",
                    "newAccount",
                    psio::to_pssz(&(
                        account("evelynne"),
                        account("nobody"),
                        NewAccountMode::RequireNew,
                    )),
                ),
                action("transact", "transact", "finishBoot", Vec::new()),
            ],
        );
        answer.unwrap();
        // Authority is checked from here on: the services' accounts are
        // under auth-delg (accounts' init) and have no owner
        transact_refused_by(
            "auth-delg",
            push(
                bc,
                boot,
                vec![action("transact", "transact", "finishBoot", Vec::new())],
            ),
            "account does not have an owning account",
        );
    });

    let bc = chain.block();
    transact_refused(
        push(&bc, tapos_of(&chain, 5), vec![get_auth("alice")]),
        "startBlock has not been run",
    );
    bc.call_start_block().unwrap();
    // One entry per action once any of them returned something
    let nothing = action("alice", "transact", "setWork", psio::to_pssz(&(false,)));
    assert_eq!(
        push(
            &bc,
            tapos_of(&chain, 5),
            vec![nothing.clone(), get_auth("alice"), nothing.clone()]
        ),
        Ok(vec![
            Vec::new(),
            psio::to_pssz(&account("auth-any")),
            Vec::new()
        ])
    );
    assert_eq!(
        push(&bc, tapos_of(&chain, 6), vec![nothing.clone()]),
        Ok(Vec::new())
    );
    // Applied once
    transact_refused(
        push(&bc, tapos_of(&chain, 6), vec![nothing.clone()]),
        "duplicate transaction",
    );
    // The header
    transact_refused(
        push(&bc, tapos_of(&chain, -1), vec![get_auth("alice")]),
        "transaction has expired",
    );
    transact_refused(
        push(&bc, tapos_of(&chain, 11), vec![get_auth("alice")]),
        "transaction was submitted too early: it may expire at most 10 seconds after the block's time",
    );
    // (WHICH block the index names is not this service's to check: the
    // node holds each proof to the named block's whole id,
    // `a_proof_is_checked_against_the_block_the_transaction_names`.)
    let mut wrong = tapos_of(&chain, 5);
    wrong.refBlockIndex = wrong.refBlockIndex.wrapping_add(1);
    transact_refused(
        push(&bc, wrong, vec![get_auth("alice")]),
        psibase::NAMES_NO_BLOCK,
    );
    let mut wrong = tapos_of(&chain, 5);
    wrong.flags = 4;
    transact_refused(
        push(&bc, wrong, vec![get_auth("alice")]),
        "unsupported flags on transaction",
    );
    transact_refused(
        push(&bc, tapos_of(&chain, 5), Vec::new()),
        "transaction has no actions",
    );
    // Authority: the sender's auth service is asked
    let error = push(
        &bc,
        tapos_of(&chain, 5),
        vec![action(
            "nobody",
            "accounts",
            "getAuthOf",
            psio::to_pssz(&(account("alice"),)),
        )],
    )
    .unwrap_err();
    assert_eq!(
        error,
        "Authorization for nobody -> accounts::getauthof failed"
    );
    // Work a sender left undone
    transact_refused(
        push(
            &bc,
            tapos_of(&chain, 7),
            vec![action(
                "alice",
                "transact",
                "setWork",
                psio::to_pssz(&(true,)),
            )],
        ),
        "Work not completed: alice",
    );
    // A sequenced transaction: its sequence in place of a time, kept by
    // the accounts service
    let mut sequenced = tapos_of(&chain, 0);
    sequenced.flags = Tapos::SEQUENCED_FLAG;
    sequenced.expiration = TimePointSec::from_ticks(1);
    assert_eq!(
        push(&bc, sequenced.clone(), vec![nothing.clone()]),
        Ok(Vec::new())
    );
    let error = push(&bc, sequenced.clone(), vec![nothing.clone()]).unwrap_err();
    assert_eq!(
        error,
        "transaction sequence 1 is not above the last of alice, 1: this or a later transaction of the account was applied"
    );
    sequenced.expiration = TimePointSec::from_ticks(0);
    transact_refused(
        push(&bc, sequenced.clone(), vec![nothing.clone()]),
        "transaction sequence must be above 0",
    );
    // runAs: an account as itself, and the answer of the action passed on
    let inner = get_auth("nobody");
    assert_eq!(
        push(
            &bc,
            tapos_of(&chain, 8),
            vec![action(
                "alice",
                "transact",
                "runAs",
                psio::to_pssz(&(inner, Vec::<psibase::ServiceMethod>::new()))
            )]
        ),
        Ok(vec![psio::to_pssz(&psio::to_pssz(&account("auth-none")))])
    );
    // as another: its auth service says (auth-none: nobody is), and
    // auth-any's says yes
    let as_nobody = action(
        "nobody",
        "accounts",
        "getAuthOf",
        psio::to_pssz(&(account("alice"),)),
    );
    let error = push(
        &bc,
        tapos_of(&chain, 9),
        vec![action(
            "alice",
            "transact",
            "runAs",
            psio::to_pssz(&(as_nobody, Vec::<psibase::ServiceMethod>::new())),
        )],
    )
    .unwrap_err();
    assert_eq!(error, "runAs: caller is not authorized");
    // auth-delg: an account's authority is its owner's, and its owner's
    // owner's
    let as_ = |sender: &str| {
        action(
            sender,
            "accounts",
            "getAuthOf",
            psio::to_pssz(&(account(sender),)),
        )
    };
    let delegated = vec![psio::to_pssz(&account("auth-delg"))];
    assert_eq!(
        push(&bc, tapos_of(&chain, 5), vec![as_("carolina")]),
        Ok(delegated.clone())
    );
    assert_eq!(
        push(&bc, tapos_of(&chain, 5), vec![as_("davidson")]),
        Ok(delegated.clone())
    );
    transact_refused(
        push(&bc, tapos_of(&chain, 5), vec![as_("evelynne")]),
        "Authorization for evelynne -> accounts::getauthof failed",
    );
    // runAs through the graph of delegates: alice stands behind carol and
    // (through carol) dave, not behind eve; carol does not stand behind
    // alice
    let run_as = |requester: &str, inner: Action| {
        action(
            requester,
            "transact",
            "runAs",
            psio::to_pssz(&(inner, Vec::<psibase::ServiceMethod>::new())),
        )
    };
    let inner_answer = vec![psio::to_pssz(&psio::to_pssz(&account("auth-delg")))];
    assert_eq!(
        push(
            &bc,
            tapos_of(&chain, 5),
            vec![run_as("alice", as_("carolina"))]
        ),
        Ok(inner_answer.clone())
    );
    assert_eq!(
        push(
            &bc,
            tapos_of(&chain, 5),
            vec![run_as("alice", as_("davidson"))]
        ),
        Ok(inner_answer.clone())
    );
    transact_refused(
        push(
            &bc,
            tapos_of(&chain, 5),
            vec![run_as("alice", as_("evelynne"))],
        ),
        "runAs: caller is not authorized",
    );
    transact_refused(
        push(
            &bc,
            tapos_of(&chain, 5),
            vec![run_as("carolina", as_("alice"))],
        ),
        "runAs: caller is not authorized",
    );
    // isAuth: the same graph, asked about
    let is_auth = |sender: &str, authorizers: &[&str]| {
        let targets = vec![(account(sender), None::<psibase::ServiceMethod>)];
        let authorizers: Vec<AccountNumber> =
            authorizers.iter().map(|name| account(name)).collect();
        push(
            &bc,
            tapos_of(&chain, 5),
            vec![action(
                "alice",
                "transact",
                "isAuth",
                psio::to_pssz(&(targets, authorizers)),
            )],
        )
    };
    assert_eq!(
        is_auth("davidson", &["alice"]),
        Ok(vec![psio::to_pssz(&true)])
    );
    assert_eq!(
        is_auth("davidson", &["carolina"]),
        Ok(vec![psio::to_pssz(&true)])
    );
    assert_eq!(
        is_auth("davidson", &["nobody"]),
        Ok(vec![psio::to_pssz(&false)])
    );
    assert_eq!(
        is_auth("evelynne", &["alice", "carolina", "davidson"]),
        Ok(vec![psio::to_pssz(&false)])
    );
    chain.finish(bc);

    // The rows: the summary names the head; the applied rows
    let bc = chain.block();
    bc.call_start_block().unwrap();
    assert_eq!(
        push(&bc, tapos_of(&chain, 5), vec![get_auth("alice")]),
        Ok(vec![psio::to_pssz(&account("auth-any"))])
    );
    // The index a transaction names the head with is the slot the node
    // keeps the head's id under.
    let head = status(&chain).head.unwrap();
    assert_eq!(
        recent_blocks(&chain).get(&tapos_of(&chain, 0).refBlockIndex),
        Some(&head.blockId)
    );
    chain.finish(bc);

    // WHAT A SIGNER READS (`signingHead`). One producer: every head is
    // final when it is written, so the head is named, and is final.
    let (answered, expected) = signing_head_answered(&mut chain, 0);
    assert_eq!(answered, expected);
    assert_eq!(
        (answered.refBlockNum, answered.isFinal),
        (answered.headNum, true)
    );
    // More than one producer: a header says which block is final. The
    // newest final block is named while the record holds it, with the id
    // the record has, three blocks behind the head here.
    two_producers(&mut chain);
    let last_final = status(&chain).head.unwrap();
    let final_num = last_final.header.blockNum;
    for _ in 0..3 {
        let bc = chain.block_final(final_num);
        bc.call_start_block().unwrap();
        chain.finish(bc);
    }
    let (answered, expected) = signing_head_answered(&mut chain, final_num);
    assert_eq!(answered, expected);
    assert_eq!(
        (
            answered.headNum,
            answered.refBlockNum,
            answered.refBlockId,
            answered.isFinal
        ),
        (final_num + 3, final_num, last_final.blockId, true)
    );
    assert_eq!(
        answered.refBlockIndex,
        psibase::recent_block_slots(final_num).0
    );
    // 127 blocks past the final block is the last head whose record still
    // holds it; one block later its slot holds the head, and the head is
    // named, which is not final.
    while status(&chain).head.unwrap().header.blockNum < final_num + 127 {
        let bc = chain.block_final(final_num);
        bc.call_start_block().unwrap();
        chain.finish(bc);
    }
    let (answered, expected) = signing_head_answered(&mut chain, final_num);
    assert_eq!(answered, expected);
    assert_eq!(
        (
            answered.headNum,
            answered.refBlockNum,
            answered.refBlockId,
            answered.isFinal
        ),
        (final_num + 127, final_num, last_final.blockId, true)
    );
    let (answered, expected) = signing_head_answered(&mut chain, final_num);
    assert_eq!(answered, expected);
    assert_eq!(
        (answered.headNum, answered.refBlockNum, answered.isFinal),
        (final_num + 128, final_num + 128, false)
    );
    // (the slot that held the final block is the one the head was written
    // to, 128 blocks later)
    assert_eq!(
        answered.refBlockIndex,
        psibase::recent_block_slots(final_num).0
    );
    assert_ne!(answered.refBlockId, last_final.blockId);
}

/// What Transact answers a signer (its action `signingHead`) in the block
/// after the head, and what the library's rule gives for that head and the
/// node's record of recent blocks. `final_num`: what the header of that
/// next block says is final (read only where the chain has more than one
/// producer).
fn signing_head_answered(
    chain: &mut Chain,
    final_num: u32,
) -> (psibase::SigningHead, psibase::SigningHead) {
    let head = status(chain).head.unwrap();
    let record = recent_blocks(chain);
    let bc = chain.block_final(final_num);
    bc.call_start_block().unwrap();
    let answered: psibase::SigningHead = psio::from_pssz(
        &push(
            &bc,
            tapos_of(chain, 4),
            vec![action("alice", "transact", "signingHead", Vec::new())],
        )
        .unwrap()[0],
    )
    .unwrap();
    chain.finish(bc);
    let expected = psibase::SigningHead::of_chain(
        head.header.blockNum,
        &head.blockId,
        psibase::seconds_of(head.header.time),
        head.header.commitNum,
        psibase::claim_gas::DEFAULT_PAIR,
        |slot| record.get(&slot).copied(),
    );
    (answered, expected)
}

/// [`signing_head_answered`] on a chain that keeps a claim gas record:
/// `put` is a record the test puts under the row's key (native table 32)
/// in the block it asks in, before it asks, as a put the node accepted
/// leaves it; `pair` is the pair the test says the answer carries.
fn signing_head_under(
    chain: &mut Chain,
    final_num: u32,
    put: Option<&psibase::claim_gas::Record>,
    pair: psibase::claim_gas::Pair,
) -> (psibase::SigningHead, psibase::SigningHead) {
    let head = status(chain).head.unwrap();
    let record = recent_blocks(chain);
    let bc = chain.block_final(final_num);
    bc.call_start_block().unwrap();
    if let Some(put) = put {
        let session = bc.db.start_write(chain.writer.clone()).unwrap();
        bc.db
            .kv_put_raw(
                DbId::Native,
                &psio::to_key(&psibase::claim_gas_key()),
                &psio::to_pssz(&psibase::ClaimGasRow::of_record(put)),
            )
            .unwrap();
        session.commit().unwrap();
    }
    let answered: psibase::SigningHead = psio::from_pssz(
        &push(
            &bc,
            tapos_of(chain, 4),
            vec![action("alice", "transact", "signingHead", Vec::new())],
        )
        .unwrap()[0],
    )
    .unwrap();
    chain.finish(bc);
    let expected = psibase::SigningHead::of_chain(
        head.header.blockNum,
        &head.blockId,
        psibase::seconds_of(head.header.time),
        head.header.commitNum,
        pair,
        |slot| record.get(&slot).copied(),
    );
    (answered, expected)
}

/// Makes `alice` and `bob` the producers of a chain whose one producer
/// is the name 0, as the producers do it (gofractally/psibase#2484): the
/// two register as candidates, with no key, and the one producer in
/// force proposes the set, which it decides alone. The set is pending
/// from the block of that proposal. Whoever is seated must be an
/// account: `alice` is one from the chain's first block, and `bob`
/// becomes one here.
fn two_producers(chain: &mut Chain) {
    assert_eq!(
        chain.call_started(
            "accounts",
            "accounts",
            "newAccount",
            psio::to_pssz(&(
                account("bob"),
                account("auth-any"),
                NewAccountMode::RequireNew
            ))
        ),
        Ok(psio::to_pssz(&true))
    );
    for name in ["alice", "bob"] {
        assert_eq!(
            chain.call_started(
                name,
                "producers",
                "regCandidate",
                psio::to_pssz(&(String::new(), Claim::default(), Vec::<u8>::new()))
            ),
            Ok(Vec::new())
        );
    }
    let set = Change::Set {
        bft: false,
        producers: BoundedList(vec![account("alice"), account("bob")]),
    };
    assert_eq!(
        chain.call_started("", "producers", "propose", psio::to_pssz(&(set,))),
        Ok(psio::to_pssz(&1u32))
    );
    let asked = ConsensusData::CftConsensus(CftConsensus {
        producers: vec![producer("alice"), producer("bob")],
    });
    assert_eq!(
        status(chain).consensus.next.map(|next| next.consensus.data),
        Some(asked)
    );
}

/// A chain of the Rust Transact past its boot, with one account, `alice`,
/// whose auth service asks nothing (`auth-any`).
fn chain_of_alice(name: &str) -> Chain {
    Chain::with_transact(name, transact_wasm(), true, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        push(
            bc,
            boot,
            vec![
                action("accounts", "accounts", "init", Vec::new()),
                action(
                    "accounts",
                    "accounts",
                    "newAccount",
                    psio::to_pssz(&(
                        account("alice"),
                        account("auth-any"),
                        NewAccountMode::RequireNew,
                    )),
                ),
                action("transact", "transact", "finishBoot", Vec::new()),
            ],
        )
        .unwrap();
    })
}

// A CHAIN'S FIRST BLOCK NAMES ITS PRODUCERS BY A CHANGE, AND WRITES
// NOTHING AS IN OFFICE (gofractally/psibase#3430;
// doc/consensus/claims-build.md, 4.3). The boot of a chain calls
// `producers::setProducers` in the first block, with the keys the
// producers sign blocks with. The service asks for them there as it asks
// in every block: it writes the change (`consensus.next`) and hands the
// consensus in office back as it read it. No producers are in office
// while the first block is made, so the block is final by itself, however
// many producers it names, and the block after it begins with them in
// office.
//
// So the block after the first is a named producer's to make, signed with
// ITS key: here the node signs with a real key, and the chain's
// `verify-k1` is the judge. A block of `bob` under `alice`'s signature is
// refused, a block of `bob` under his own is taken, and an account the
// first block did not name makes no block.
#[test]
fn a_first_block_names_two_producers_and_the_next_block_is_signed_under_them() {
    use k256::ecdsa::signature::hazmat::PrehashSigner;
    use psibase::{BlockInfo, BlockSignatureInfo, BlockTime, Consensus, PendingConsensus};
    use psibase::{SignedBlock, TRANSACTION_SERVICE};
    use psinode_native::db::Database;
    use psinode_native::fork_db::ForkDb;
    use psinode_native::prover::Prover;

    /// The key's signature of what a block's producer signs
    fn signature(key: &Key, data: &[u8]) -> Vec<u8> {
        let signature: k256::ecdsa::Signature =
            key.signing.sign_prehash(&psibase::sha256(data)).unwrap();
        signature
            .normalize_s()
            .unwrap_or(signature)
            .to_bytes()
            .to_vec()
    }
    /// (a claim names code by its hash: the code `verify-k1` holds)
    fn claim_of(key: &Key) -> Claim {
        Claim {
            verifier: checker(VERIFY_K1_WASM),
            rawData: key.spki.clone().into(),
        }
    }
    /// A node's prover: it signs with the key a claim names, if it holds
    /// that key.
    struct Keys(Vec<Key>);
    impl Prover for Keys {
        fn prove(&self, data: &[u8], claim: &Claim) -> psinode_native::Result<Vec<u8>> {
            let key = self.0.iter().find(|key| claim_of(key) == *claim);
            let key = key.ok_or_else(|| psinode_native::Error::msg("no key for the claim"))?;
            Ok(signature(key, data))
        }
    }
    let (alice, bob) = (k1_key(41), k1_key(42));
    let two = vec![
        Producer {
            name: account("alice"),
            auth: claim_of(&alice),
            finality: None,
        },
        Producer {
            name: account("bob"),
            auth: claim_of(&bob),
            finality: None,
        },
    ];
    let named = ConsensusData::CftConsensus(CftConsensus {
        producers: two.clone(),
    });

    let scratch = Scratch::new("first-block-two-producers");
    let config = DatabaseConfig {
        max_bytes: 1 << 30,
        ..DatabaseConfig::with_sizes(1 << 27)
    };
    let shared = SharedDatabase::open(&scratch.join("node"), &config, OpenMode::CreateNew).unwrap();
    let system_context = Rc::new(SystemContext::new(
        shared.clone(),
        WasmCache::new(16, None).unwrap(),
    ));
    let mut node = ForkDb::new(system_context).unwrap();
    let service = |name: AccountNumber, flags: u64, code: &[u8]| {
        GenesisService::of_module(name, flags, 1, code)
    };
    let genesis = GenesisActionData {
        debug: None,
        memo: String::new(),
        services: vec![
            service(
                TRANSACTION_SERVICE,
                CodeRow::IS_PRIVILEGED,
                &transact_wasm(),
            ),
            service(account("db"), CodeRow::IS_PRIVILEGED, DB_WASM),
            service(account("accounts"), 0, ACCOUNTS_WASM),
            service(account("setcode"), CodeRow::IS_PRIVILEGED, SETCODE_WASM),
            service(account("producers"), CodeRow::IS_PRIVILEGED, PRODUCERS_WASM),
            service(account("auth-any"), 0, AUTH_ANY_WASM),
            service(account("auth-none"), 0, AUTH_NONE_WASM),
            service(
                account("cpu-limit"),
                CodeRow::IS_PRIVILEGED | CodeRow::ALLOW_SUBJECTIVE_MODE,
                &cpu_limit_wasm(),
            ),
            service(account("verify-k1"), CodeRow::IS_VERIFY, VERIFY_K1_WASM),
        ],
    };
    let genesis = SignedTransaction {
        transaction: psio::pssz::Nested::new(&Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                rawData: psio::to_pssz(&genesis),
                ..Default::default()
            }],
            claims: Vec::new(),
        })
        .unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    };
    let status_in = |db: &Database| -> StatusRow {
        db.kv_get(DbId::Native, &psibase::status_key())
            .unwrap()
            .unwrap()
    };

    // THE FIRST BLOCK: the genesis transaction, then the boot's own, which
    // names the two producers.
    node.start_block(BlockTime::from_ticks(1), account("alice"), 0, 2)
        .unwrap();
    let bc = node.get_block_context().unwrap().clone();
    let (_, result) = bc.push_transaction(genesis, false, true);
    result.map_err(|e| e.what()).expect("genesis");
    // (the row as the node begins a first block with it: nothing in
    // office, and a change of this block that names nothing yet)
    let begun = status_in(&bc.db);
    assert_eq!(begun.consensus.current, Consensus::default());
    assert_eq!(
        begun.consensus.next,
        Some(PendingConsensus {
            consensus: Consensus::default(),
            blockNum: 2
        })
    );
    let new_account = |name: &str| {
        action(
            "accounts",
            "accounts",
            "newAccount",
            psio::to_pssz(&(
                account(name),
                account("auth-any"),
                NewAccountMode::RequireNew,
            )),
        )
    };
    push(
        &bc,
        Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        },
        vec![
            action("accounts", "accounts", "init", Vec::new()),
            new_account("alice"),
            new_account("bob"),
            action(
                "producers",
                "producers",
                "setProducers",
                psio::to_pssz(&(two.clone(),)),
            ),
            action("transact", "transact", "finishBoot", Vec::new()),
        ],
    )
    .unwrap();
    // What the service wrote: the two, as a change of this block. The
    // consensus in office is as it was. (The change names no verify
    // service yet: the node writes those of the state into it where the
    // block ends.)
    let asked = status_in(&bc.db);
    assert_eq!(asked.consensus.current, Consensus::default());
    let change = asked.consensus.next.expect("the change");
    assert_eq!(change.blockNum, 2);
    assert_eq!(change.consensus.data, named);
    assert!(change.consensus.services.is_empty());
    drop(bc);
    let first = node.finish_block().expect("the first block");
    assert_eq!(first.block_num(), 2);
    // It announces the two with the verify service of the state, and it
    // is final by itself.
    let announced = first
        .info
        .header
        .newConsensus
        .clone()
        .expect("the first block announces its consensus");
    assert_eq!(announced.data, named);
    assert_eq!(
        announced
            .services
            .iter()
            .map(|service| service.codeNum)
            .collect::<Vec<_>>(),
        [account("verify-k1")]
    );
    assert_eq!(first.info.header.commitNum, 2);
    let stored = {
        let db = Database::new(shared.clone(), first.revision.clone().unwrap());
        let _session = db.start_read().unwrap();
        status_in(&db)
    };
    assert_eq!(stored.consensus.current, Consensus::default());
    assert_eq!(
        stored.consensus.next,
        Some(PendingConsensus {
            consensus: announced.clone(),
            blockNum: 2
        })
    );
    // The claim the block after it is signed with: each of the two under
    // its own key, and nobody else.
    let claimed = |name: &str| first.get_next_producer_claim(account(name));
    assert_eq!(claimed("alice"), Some(claim_of(&alice)));
    assert_eq!(claimed("bob"), Some(claim_of(&bob)));
    assert_eq!(claimed("carol"), None);

    // THE BLOCK AFTER IT. An account that was not named makes none.
    node.set_prover(Rc::new(Keys(vec![k1_key(41), k1_key(42)])));
    node.start_block(BlockTime::from_ticks(2), account("carol"), 0, 2)
        .unwrap();
    assert!(node.finish_block().is_none());
    // `alice` makes it: the two are in office from its start, nothing is
    // pending, and the block is signed with her key.
    node.start_block(BlockTime::from_ticks(2), account("alice"), 0, 2)
        .unwrap();
    let bc = node.get_block_context().unwrap().clone();
    let begun = status_in(&bc.db);
    assert_eq!(begun.consensus.current, announced);
    assert_eq!(begun.consensus.next, None);
    drop(bc);
    let third = node.finish_block().expect("block 3, of alice");
    assert_eq!(third.block_num(), 3);
    let block3: SignedBlock = (*node
        .get(third.block_id())
        .unwrap()
        .expect("block 3 is kept")
        .block)
        .clone();
    let signed_with = |key: &Key, block: &SignedBlock| -> Vec<u8> {
        let id = BlockInfo::new(block.block.header.clone()).blockId;
        signature(key, &BlockSignatureInfo::new(&id).data)
    };
    assert_eq!(block3.block.header.producer, account("alice"));
    assert_eq!(block3.signature, signed_with(&alice, &block3));
    assert_ne!(block3.signature, signed_with(&bob, &block3));

    // AS A BLOCK ARRIVES: another block 3 on the first block, of
    // `producer`, signed with `key`. `None`: it is taken. Each arrives
    // once.
    let arrives = |node: &mut ForkDb, producer: &str, seconds: u32, key: &Key| -> Option<String> {
        let mut block = block3.clone();
        block.block.header.producer = account(producer);
        block.block.header.time = BlockTime::from_ticks(seconds);
        block.signature = signed_with(key, &block);
        let id = BlockInfo::new(block.block.header.clone()).blockId;
        match node.insert_block(block) {
            Ok((state, new)) => {
                assert!(new, "the block arrives for the first time");
                assert_eq!(state, Some(id));
                None
            }
            Err(error) => {
                assert!(
                    matches!(error, psinode_native::Error::Other(_)),
                    "the block's own failure, not the node's: {error:?}"
                );
                assert!(node.get_state(&id).is_none());
                Some(error.to_string())
            }
        }
    };
    assert_eq!(arrives(&mut node, "alice", 3, &alice), None);
    assert_eq!(arrives(&mut node, "bob", 4, &bob), None);
    let under_alices = arrives(&mut node, "bob", 5, &alice).expect("refused");
    let under_bobs = arrives(&mut node, "alice", 6, &bob).expect("refused");
    println!("a block of bob under alice's signature: {under_alices}");
    assert!(under_alices.contains("signature invalid"), "{under_alices}");
    assert_eq!(under_alices, under_bobs);
    assert_eq!(
        arrives(&mut node, "carol", 7, &alice).as_deref(),
        Some("Invalid producer for block")
    );
}

// A SIGNER IS ANSWERED THE PAIR ITS TRANSACTION IS HELD TO
// (doc/consensus/claims-build.md, 4.2, "The head a signer reads"). The
// node holds a transaction to the pair in force at the block it NAMES: a
// named block before the record's `changeBlock` to the pair before the
// change, any other to the pair in force (`BlockContext::verify_proofs`).
// `signingHead` names a block, and the pair it answers is that block's.
// That is not always the pair of the head: on a chain with more than one
// producer the block named is the newest final one, and it is behind the
// block that changed the pair for as long as that block is not final.
// FAULT: the service answered the library's default pair on every chain,
// so a signer on a chain that had changed its pair stated its budget under
// a pair no node held it to.
#[test]
fn transact_answers_a_signer_the_pair_in_force_for_the_block_it_names() {
    use psibase::claim_gas::{Pair, Record, DEFAULT_PAIR};
    // (neither number is the default pair's)
    const CHANGED: Pair = Pair {
        limit: 6_000_000_000,
        setup: 2_500_000,
    };
    assert!(CHANGED.limit != DEFAULT_PAIR.limit && CHANGED.setup != DEFAULT_PAIR.setup);
    // The record a chain holds whose pair changed in block `block`, as
    // the node holds a put to it (4.2, G5): the pair before is the
    // previous one, and `changeBlock` is the block of the put.
    let changed_in = |block: u32| Record {
        current: CHANGED,
        previous: DEFAULT_PAIR,
        change_block: block,
    };
    let head_num = |chain: &Chain| status(chain).head.unwrap().header.blockNum;

    // ONE PRODUCER: the head is named. No row: the default pair.
    let mut chain = chain_of_alice("signing-pair-one");
    let (answered, expected) = signing_head_under(&mut chain, 0, None, DEFAULT_PAIR);
    assert_eq!(answered, expected);
    assert_eq!(answered.pair(), DEFAULT_PAIR);
    assert_eq!(answered.refBlockNum, answered.headNum);
    // In the block that changes the pair, after the change: the head is
    // the block before, and a transaction that names it is held to the
    // pair before.
    let change = head_num(&chain) + 1;
    let (answered, expected) =
        signing_head_under(&mut chain, 0, Some(&changed_in(change)), DEFAULT_PAIR);
    assert_eq!(answered, expected);
    assert_eq!(
        (answered.headNum, answered.refBlockNum, answered.pair()),
        (change - 1, change - 1, DEFAULT_PAIR)
    );
    // One block later the head is the block that changed it.
    let (answered, expected) = signing_head_under(&mut chain, 0, None, CHANGED);
    assert_eq!(answered, expected);
    assert_eq!(
        (answered.headNum, answered.refBlockNum, answered.pair()),
        (change, change, CHANGED)
    );

    // MORE THAN ONE PRODUCER: the newest final block is named.
    let mut chain = chain_of_alice("signing-pair-two");
    two_producers(&mut chain);
    let final_num = head_num(&chain);
    for _ in 0..2 {
        let bc = chain.block_final(final_num);
        bc.call_start_block().unwrap();
        chain.finish(bc);
    }
    let change = head_num(&chain) + 1;
    assert!(final_num < change - 1);
    let (answered, expected) = signing_head_under(
        &mut chain,
        final_num,
        Some(&changed_in(change)),
        DEFAULT_PAIR,
    );
    assert_eq!(answered, expected);
    assert_eq!(
        (answered.headNum, answered.refBlockNum, answered.pair()),
        (change - 1, final_num, DEFAULT_PAIR)
    );
    // The head is the block that changed the pair and then a later one;
    // the block named is still before the change, and so is its pair.
    for head in [change, change + 1] {
        let (answered, expected) = signing_head_under(&mut chain, final_num, None, DEFAULT_PAIR);
        assert_eq!(answered, expected);
        assert_eq!(
            (answered.headNum, answered.refBlockNum, answered.pair()),
            (head, final_num, DEFAULT_PAIR)
        );
    }
    // The last block before the change is final: the pair before, still.
    // (A header says which block is final; the answer follows the head's.)
    let (answered, expected) = signing_head_under(&mut chain, change - 1, None, DEFAULT_PAIR);
    assert_eq!(answered, expected);
    assert_eq!(answered.refBlockNum, final_num);
    let (answered, expected) = signing_head_under(&mut chain, change, None, DEFAULT_PAIR);
    assert_eq!(answered, expected);
    assert_eq!(
        (answered.refBlockNum, answered.isFinal, answered.pair()),
        (change - 1, true, DEFAULT_PAIR)
    );
    // The block that changed the pair is final: the pair it wrote.
    let (answered, expected) = signing_head_under(&mut chain, change, None, CHANGED);
    assert_eq!(answered, expected);
    assert_eq!(
        (answered.refBlockNum, answered.isFinal, answered.pair()),
        (change, true, CHANGED)
    );
    assert!(answered.headNum > change);
}

// A TRANSACTION SIGNED FOR THE HEAD TRANSACT ANSWERS IS TAKEN ON A CHAIN
// THAT CHANGED ITS PAIR. The node is the judge here, not a reading of its
// rule: the answer of `signingHead` goes to the library's signer
// (`psibase::sign_transaction`), which names the block the answer names,
// states the budget of a K1 key's check under the pair the answer carries
// and signs for that block; the node then checks the transaction's proofs
// as it does before it runs one, and runs it. The pair written here is
// half the default limit with a larger setup, so the budget the same
// signer states under the default pair is less than this chain draws for
// the check, and the node refuses it.
// FAULT: `signingHead` answered the default pair, and the transaction the
// library signed for its answer was refused on such a chain.
#[test]
fn a_transaction_signed_for_the_head_transact_answers_is_taken_after_the_pair_changed() {
    use psibase::claim_gas::{Pair, Record, DEFAULT_PAIR};
    use std::str::FromStr;
    const CHANGED: Pair = Pair {
        limit: DEFAULT_PAIR.limit / 2,
        setup: 2_500_000,
    };
    let wif = psibase::wif_encode(&[21; 32], true, psibase::WifNetwork::Mainnet).unwrap();
    let key = psibase::AnyPrivateKey::from_str(&wif).unwrap();
    // (the claim names the code this chain's first block stored for
    // `verify-k1`, by its hash)
    let keys = [key.checked_by(genesis_hash(VERIFY_K1_WASM))];

    let mut chain = chain_of_alice("signing-pair-taken");
    let change = status(&chain).head.unwrap().header.blockNum + 1;
    let record = Record {
        current: CHANGED,
        previous: DEFAULT_PAIR,
        change_block: change,
    };
    signing_head_under(&mut chain, 0, Some(&record), DEFAULT_PAIR);
    // One block later the head is the block that changed the pair, and it
    // is the block named.
    let (answered, _) = signing_head_under(&mut chain, 0, None, CHANGED);
    assert_eq!(answered.refBlockNum, change);

    // What the node says of the proofs of alice's transaction signed for
    // `head` by the library, in a block of its own; accepted, it is run.
    let mut taken = |head: &psibase::SigningHead| -> Result<(), String> {
        let transaction = Transaction {
            tapos: head.hash_tapos(),
            actions: vec![action(
                "alice",
                "transact",
                "setWork",
                psio::to_pssz(&(false,)),
            )],
            claims: Vec::new(),
        };
        let signed = Rc::new(psibase::sign_transaction(transaction, head, &keys).unwrap());
        let bc = chain.block();
        bc.call_start_block().unwrap();
        let checked = proofs_checked(&bc, &signed);
        let proofs = checked.as_ref().map(|_| ()).map_err(String::clone);
        if let Ok(checked) = checked {
            let (_, result, _) = bc.push_shared(signed, Some(checked), true, true);
            result.map_err(|e| e.what()).unwrap();
        }
        chain.finish(bc);
        proofs
    };
    assert_eq!(taken(&answered), Ok(()));
    // The same head with the default pair in the place of the chain's:
    // what the service answered before.
    let by_default = psibase::SigningHead {
        claimGasLimit: DEFAULT_PAIR.limit,
        claimGasSetup: DEFAULT_PAIR.setup,
        ..answered
    };
    assert_eq!(
        taken(&by_default),
        Err("a run is over the budget".to_string())
    );
}

// TRANSACT HANDS THE BILLING SERVICE THE GAS A TRANSACTION STATES FOR THE
// CHECKS OF ITS CLAIMS (doc/consensus/claims-build.md, 4.7): `claimGas` of
// the record of `startTransaction`, in the units a run is counted in. It
// is the WHOLE amount the header's 16 bits state under the pair the node
// held the transaction to (the one in force at the block it names), as the
// library reads the pattern (`claim_gas::gas`): not the pattern, and not
// what the runs used. A transaction with no claim states nothing: 0.
//
// What these tests show and what they do not: the chain has, at `vserver`,
// a module that takes every call and does nothing, and its boot names
// that account as the billing service, so the Rust Transact makes the
// calls it makes on a chain that bills, and the record of
// `startTransaction` is read from the transaction's trace. What a billing
// service does with it is not shown here (its own tests are its
// package's), and neither is the C++ build of Transact, which is the one
// in the packages.

/// A BILLING SERVICE THAT TAKES EVERY CALL AND DOES NOTHING. It answers
/// each with the one byte `00`: the shortest answer `startTransaction`
/// may give, a record of limits that names none (the default run limit
/// stays). The answer of no other call is read. (A service that answers
/// `startTransaction` with nothing fails every transaction:
/// `an_answer_that_cannot_be_read_fails_its_transaction_alone`.)
fn takes_every_call() -> Vec<u8> {
    answers(Some(0))
}

/// What `transact` handed `service` in every call of `method` that a
/// transaction's trace holds, in the order the calls were made: the one
/// argument of the call, a record of the billing interface.
fn handed<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
    trace: &psibase::TransactionTrace,
    service: &str,
    method: &str,
) -> Vec<T> {
    fn walk<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
        trace: &psibase::ActionTrace,
        service: AccountNumber,
        method: MethodNumber,
        out: &mut Vec<T>,
    ) {
        if trace.action.service == service
            && trace.action.sender == psibase::TRANSACTION_SERVICE
            && trace.action.method == method
        {
            let arguments = &trace.action.rawData[..];
            let (record,): (T,) = psio::from_pssz(arguments).unwrap_or_else(|e| {
                panic!(
                    "{method} was not handed its record: {e} ({} bytes)",
                    arguments.len()
                )
            });
            out.push(record);
        }
        for inner in &trace.inner_traces {
            if let psibase::InnerTraceEnum::ActionTrace(inner) = &inner.inner {
                walk(inner, service, method, out);
            }
        }
    }
    let mut out = Vec::new();
    for trace in &trace.action_traces {
        walk(
            trace,
            account(service),
            MethodNumber::from(method),
            &mut out,
        );
    }
    out
}

/// The record of every `startTransaction` a trace holds for `service`.
fn starts_of(trace: &psibase::TransactionTrace, service: &str) -> Vec<TransactionStart> {
    handed(trace, service, "startTransaction")
}

/// The record of every `endTransaction` a trace holds for `service`.
fn ends_of(trace: &psibase::TransactionTrace, service: &str) -> Vec<TransactionUsage> {
    handed(trace, service, "endTransaction")
}

/// A chain as [`chain_of_alice`] makes it, with `vserver` set as the
/// billing service and, at `vserver`, a module that takes every call and
/// does nothing ([`takes_every_call`]).
fn chain_that_bills(name: &str) -> Chain {
    chain_that_bills_with(name, Vec::new())
}

/// [`chain_that_bills`] with these services beside it.
fn chain_that_bills_with(name: &str, mut more: Vec<(&str, u64, Vec<u8>)>) -> Chain {
    more.push(("vserver", 0, takes_every_call()));
    Chain::with_services(name, transact_wasm(), true, more, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        push(
            bc,
            boot,
            vec![
                action("accounts", "accounts", "init", Vec::new()),
                action(
                    "accounts",
                    "accounts",
                    "newAccount",
                    psio::to_pssz(&(
                        account("alice"),
                        account("auth-any"),
                        NewAccountMode::RequireNew,
                    )),
                ),
                // (Transact takes this from the account `transact` only)
                action(
                    "transact",
                    "transact",
                    "setBillingService",
                    billing_of(Some("vserver")),
                ),
                action("transact", "transact", "finishBoot", Vec::new()),
            ],
        )
        .unwrap();
    })
}

/// One transaction of alice's in the block `bc`, which names the block
/// `named` (its number and its id), states `budget` and carries a claim
/// and a proof for each key: what the node's check of its proofs kept
/// (the node accepts them, or this fails), and what Transact handed
/// `vserver` in `startTransaction` when the transaction was applied.
fn run_billed(
    bc: &Rc<BlockContext>,
    expiration: i64,
    named: (u32, psibase::Checksum256),
    budget: u16,
    keys: &[&Key],
) -> (
    psinode_native::block_context::ProofsChecked,
    Vec<TransactionStart>,
) {
    let act = action("alice", "transact", "setWork", psio::to_pssz(&(false,)));
    run_billed_action(bc, expiration, named, budget, keys, act)
}

/// [`run_billed`] of a transaction whose one action is `act`.
fn run_billed_action(
    bc: &Rc<BlockContext>,
    expiration: i64,
    named: (u32, psibase::Checksum256),
    budget: u16,
    keys: &[&Key],
    act: Action,
) -> (
    psinode_native::block_context::ProofsChecked,
    Vec<TransactionStart>,
) {
    let tapos = Tapos {
        expiration: TimePointSec::from_ticks(expiration),
        flags: 0,
        refBlockIndex: psibase::recent_block_slots(named.0).0,
        claimBudget: budget,
    };
    let trx = Rc::new(signed_by(&named.1, tapos, vec![act], keys));
    let (_, checked) = bc.verify_proofs(
        trx.transaction.bytes(),
        &trx.proofs,
        None,
        None,
        &[],
        StatedGas::Held,
    );
    let checked = checked
        .map_err(|e| e.what())
        .expect("the node takes the proofs");
    let (trace, result, _) = bc.push_shared(trx, Some(checked.clone()), true, true);
    result
        .map_err(|e| e.what())
        .expect("the transaction is applied");
    (checked, starts_of(&trace, "vserver"))
}

// THE STATED BUDGET IN UNITS, STATED AND NOT USED, AND 0 WITH NO CLAIM.
// Two transactions carry the same check (one K1 signature) under two
// budgets, each more than the check uses: each is billed its own stated
// gas, so the two figures differ where the runs do not, and both are above
// what either run drew.
// FAULTS this fails from: the gas left out of the record, or left at 0
// for a transaction with a claim; the header's 16 bits handed as they are;
// what the run used handed in the place of what was stated.
#[test]
fn transact_hands_the_billing_service_the_gas_a_transaction_states() {
    use psibase::claim_gas::{self, DEFAULT_PAIR};
    let key = k1_key(31);
    let mut chain = chain_that_bills("billed-stated-gas");
    let head = status(&chain).head.unwrap();
    let named = (head.header.blockNum, head.blockId);
    let expiration = seconds(head.header.time) + 5;
    let bc = chain.block();
    bc.call_start_block().unwrap();

    // (room for 150,000,000 units beyond the setup, and for 2,000,000,000)
    let small = claim_gas::budget(DEFAULT_PAIR, &[150_000_000]).unwrap();
    let large = claim_gas::budget(DEFAULT_PAIR, &[2_000_000_000]).unwrap();
    let stated_small = claim_gas::gas(DEFAULT_PAIR.limit, small);
    let stated_large = claim_gas::gas(DEFAULT_PAIR.limit, large);
    assert!((151_000_000..152_000_000).contains(&stated_small));
    assert!((2_001_000_000..2_002_000_000).contains(&stated_large));
    for (budget, stated) in [(small, stated_small), (large, stated_large)] {
        let (checked, billed) = run_billed(&bc, expiration, named, budget, &[&key]);
        assert_eq!(billed.len(), 1, "one start a transaction");
        assert_eq!(
            (billed[0].payer, billed[0].claimGas),
            (account("alice"), stated)
        );
        // It is the node's own figure for what the transaction stated,
        assert_eq!(checked.gas, stated);
        // and the run drew less than the SMALLER of the two budgets: with
        // the setup of its claim, what the node counted of it.
        assert_eq!(checked.runs.len(), 1);
        let drew = u128::from(DEFAULT_PAIR.setup) + checked.runs[0].used(DEFAULT_PAIR);
        assert!(drew < u128::from(stated_small), "{drew}");
    }

    // No claim: nothing is stated, and 0 is handed.
    let (checked, billed) = run_billed(&bc, expiration, named, 0, &[]);
    assert_eq!(billed.len(), 1);
    assert_eq!((billed[0].payer, billed[0].claimGas), (account("alice"), 0));
    assert_eq!((checked.gas, checked.runs.len()), (0, 0));
    chain.finish(bc);
}

// THE PAIR IS THE ONE IN FORCE AT THE BLOCK THE TRANSACTION NAMES, which
// is the pair the node held it to (4.2): on a chain whose pair has
// changed, the same 16 bits state one amount in a transaction that names
// the block of the change and another in one that names the block before
// it, and both are in the same block here.
// FAULT this fails from: the gas worked out under the record's current
// pair whatever block is named (or under the default pair on a chain that
// has written its own).
#[test]
fn the_gas_transact_hands_is_stated_under_the_pair_of_the_block_named() {
    use psibase::claim_gas::{self, Pair, Record, DEFAULT_PAIR};
    const CHANGED: Pair = Pair {
        limit: DEFAULT_PAIR.limit / 2,
        setup: 2_500_000,
    };
    let key = k1_key(32);
    let mut chain = chain_that_bills("billed-pair-named");
    // (one block past the boot, so that the block before the change is
    // not the chain's first)
    signing_head_under(&mut chain, 0, None, DEFAULT_PAIR);
    let before = status(&chain).head.unwrap();
    let change = before.header.blockNum + 1;
    let record = Record {
        current: CHANGED,
        previous: DEFAULT_PAIR,
        change_block: change,
    };
    signing_head_under(&mut chain, 0, Some(&record), DEFAULT_PAIR);
    let head = status(&chain).head.unwrap();
    assert_eq!(head.header.blockNum, change);

    // One pattern, which holds the check under either pair
    let budget = claim_gas::budget(CHANGED, &[150_000_000]).unwrap();
    let under_changed = claim_gas::gas(CHANGED.limit, budget);
    let under_default = claim_gas::gas(DEFAULT_PAIR.limit, budget);
    assert!((152_500_000..153_000_000).contains(&under_changed));
    assert!((305_000_000..306_000_000).contains(&under_default));
    let expiration = seconds(head.header.time) + 5;
    let bc = chain.block();
    bc.call_start_block().unwrap();
    for (named, stated) in [
        ((change, head.blockId), under_changed),
        ((change - 1, before.blockId), under_default),
    ] {
        let (checked, billed) = run_billed(&bc, expiration, named, budget, &[&key]);
        assert_eq!(billed.len(), 1);
        assert_eq!(
            (billed[0].payer, billed[0].claimGas),
            (account("alice"), stated)
        );
        assert_eq!(checked.gas, stated, "what the node held it to");
    }
    chain.finish(bc);
}

/// A service that puts the bytes it is handed as the row of the claim gas
/// record: a privileged service with a write handle to `native`, as
/// whoever sets a chain's pair is. The node holds its put to the rule of
/// the record (doc/consensus/claims-build.md, 4.2, G1 to G6).
fn puts_the_claim_gas_row() -> Vec<u8> {
    let (key, key_len) = common::index_services::escaped(&psio::to_key(&psibase::claim_gas_key()));
    wat::parse_str(format!(
        r#"(module
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (memory (export "memory") 1)
  (data (i32.const 16) "{key}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (drop (call $kvPut
      (call $kvOpen (i32.const {native}) (i32.const 0) (i32.const 0) (i32.const {write}))
      (i32.const 16) (i32.const {key_len}) (local.get 3) (local.get 4) (i32.const 0)))))"#,
        native = DbId::Native as u32,
        write = psibase::native_raw::KvMode::Write as u32,
    ))
    .unwrap()
}

// IN THE BLOCK THAT CHANGES THE PAIR, EVERY TRANSACTION IS BILLED UNDER THE
// PAIR BEFORE (4.7). Transact reads the record BEFORE THE TRANSACTION'S
// ACTIONS RUN (the figure goes in `startTransaction`), and so did the
// node: for the transaction that makes the change both read the record
// before its put; for a transaction after it in the block, both read the
// changed record, whose `changeBlock` is this block. A transaction of
// this block names an earlier block, so each reading answers the pair
// before, and the node's figure and Transact's are one.
//
// The change is made as a chain makes it: a service with a write handle
// to `native` puts the row in a transaction that carries a claim, and the
// node holds the put to the record's rule (G1 to G6). Then a second
// transaction with a claim, in the same block. Then, one block later, one
// that names the block of the change: the changed pair.
// FAULT this fails from: Transact taking the record's current pair for a
// transaction of the block that changed it (the first two would be billed
// under the changed pair, which the node did not hold them to).
#[test]
fn a_transaction_of_the_block_that_changes_the_pair_is_billed_under_the_pair_before() {
    use psibase::claim_gas::{self, Pair, Record, DEFAULT_PAIR};
    const CHANGED: Pair = Pair {
        limit: DEFAULT_PAIR.limit / 2,
        setup: 2_500_000,
    };
    let key = k1_key(33);
    let mut chain = chain_that_bills_with(
        "billed-in-the-block-of-the-change",
        vec![(
            "pair-writer",
            CodeRow::IS_PRIVILEGED,
            puts_the_claim_gas_row(),
        )],
    );
    // (one block past the boot)
    signing_head_under(&mut chain, 0, None, DEFAULT_PAIR);
    let before = status(&chain).head.unwrap();
    let change = before.header.blockNum + 1;
    let named = (before.header.blockNum, before.blockId);
    let record = Record {
        current: CHANGED,
        previous: DEFAULT_PAIR,
        change_block: change,
    };
    let row = psio::to_pssz(&psibase::ClaimGasRow::of_record(&record));
    let row_key = psio::to_key(&psibase::claim_gas_key());

    // One pattern, which holds the check under either pair
    let budget = claim_gas::budget(CHANGED, &[150_000_000]).unwrap();
    let under_changed = claim_gas::gas(CHANGED.limit, budget);
    let under_default = claim_gas::gas(DEFAULT_PAIR.limit, budget);
    assert!((152_500_000..153_000_000).contains(&under_changed));
    assert!((305_000_000..306_000_000).contains(&under_default));
    let expiration = seconds(before.header.time) + 5;
    let bc = chain.block();
    bc.call_start_block().unwrap();
    assert_eq!(bc.db.kv_get_raw(DbId::Native, &row_key).unwrap(), None);

    // THE TRANSACTION THAT CHANGES THE PAIR. The node read no row before
    // it, and neither did Transact: its start is before the action.
    let put = action("alice", "pair-writer", "put", row.clone());
    let (checked, billed) = run_billed_action(&bc, expiration, named, budget, &[&key], put);
    assert_eq!(
        bc.db.kv_get_raw(DbId::Native, &row_key).unwrap(),
        Some(row),
        "the pair changed in this block"
    );
    assert_eq!(billed.len(), 1);
    assert_eq!(
        (billed[0].payer, billed[0].claimGas),
        (account("alice"), under_default)
    );
    assert_eq!(checked.gas, under_default, "what the node held it to");

    // A TRANSACTION AFTER IT IN THE SAME BLOCK: both read the changed
    // record, and the block it names is before the change.
    let (checked, billed) = run_billed(&bc, expiration, named, budget, &[&key]);
    assert_eq!(billed.len(), 1);
    assert_eq!(
        (billed[0].payer, billed[0].claimGas),
        (account("alice"), under_default)
    );
    assert_eq!(checked.gas, under_default, "what the node held it to");
    chain.finish(bc);

    // ONE BLOCK LATER a transaction can name the block of the change.
    let head = status(&chain).head.unwrap();
    assert_eq!(head.header.blockNum, change);
    let bc = chain.block();
    bc.call_start_block().unwrap();
    let (checked, billed) = run_billed(
        &bc,
        seconds(head.header.time) + 5,
        (change, head.blockId),
        budget,
        &[&key],
    );
    assert_eq!(billed.len(), 1);
    assert_eq!(
        (billed[0].payer, billed[0].claimGas),
        (account("alice"), under_changed)
    );
    assert_eq!(checked.gas, under_changed, "what the node held it to");
    chain.finish(bc);
}

// TRANSACT IS TOLD WHICH SERVICE BILLS. Its row names the billing
// service's account, and no row means that nothing bills: no call is made
// and nothing is stored for it. One action writes the row,
// `setBillingService(service)`, with an account, or with THE NULL ACCOUNT,
// WHICH SAYS NONE and takes the row away; only the account `transact`
// sends it. One action reads it, `getBillingService`, which answers the
// account, and the null account where none is named. There is one form of
// "none", going in and coming out: no optional account that could also
// hold the null one.
// The calls Transact makes of a billing service go to the account the row
// names: THE TWO CALLS of a transaction, `startTransaction` and
// `endTransaction`, and no other. The one action it takes from a billing
// service, `setTransactionLimits`, it takes from the service a
// transaction was started with, and from nobody else.
//
// NO NAME IS IN THE SERVICE'S CODE. Before this the service called the
// account `vserver` and took `resMonitoring` and `systemWrite` from that
// name alone: on a chain where nobody installed a billing service, whoever
// held the account `vserver` was trusted with both.
//
// What these tests show and what they do not: the chain has, at `vserver`
// AND at `biller`, a module that takes every call and does nothing
// ([`takes_every_call`]); what Transact called, and the records it handed,
// are read from a transaction's trace. The Transact is the Rust build. The
// queue service, which asks a
// billing service whether a transaction may be offered, has a C++ build
// only and is not on these chains.

/// The methods of every call of an action of `service` that a
/// transaction's trace holds, in the order they were made.
fn calls_of(trace: &psibase::TransactionTrace, service: &str) -> Vec<MethodNumber> {
    let made = callers_of(trace, service);
    made.into_iter().map(|(_, method)| method).collect()
}

/// [`calls_of`], and with each call who made it (its sender).
fn callers_of(
    trace: &psibase::TransactionTrace,
    service: &str,
) -> Vec<(AccountNumber, MethodNumber)> {
    fn within(
        trace: &psibase::ActionTrace,
        service: AccountNumber,
        out: &mut Vec<(AccountNumber, MethodNumber)>,
    ) {
        if trace.action.service == service {
            out.push((trace.action.sender, trace.action.method));
        }
        for inner in &trace.inner_traces {
            if let psibase::InnerTraceEnum::ActionTrace(inner) = &inner.inner {
                within(inner, service, out);
            }
        }
    }
    let mut out = Vec::new();
    for trace in &trace.action_traces {
        within(trace, account(service), &mut out);
    }
    out
}

fn methods(names: &[&str]) -> Vec<MethodNumber> {
    names.iter().map(|name| MethodNumber::from(*name)).collect()
}

/// THE TWO CALLS of an ordinary transaction to its billing service, in
/// their order.
fn two_calls() -> Vec<MethodNumber> {
    methods(&["startTransaction", "endTransaction"])
}

/// The arguments of `setBillingService`: this account, or the null
/// account, which says none.
fn billing_of(service: Option<&str>) -> Vec<u8> {
    psio::to_pssz(&(service.map(account).unwrap_or_default(),))
}

/// What `getBillingService` answers, in a block of its own, as it is sent:
/// the 8 bytes of an account.
fn billing_answer(chain: &mut Chain) -> Vec<u8> {
    chain
        .call_started("alice", "transact", "getBillingService", Vec::new())
        .expect("getBillingService answers")
}

/// The null account, as `getBillingService` answers it: nobody bills.
const NOBODY_BILLS: [u8; 8] = [0; 8];

/// [`billing_answer`] as an account, and `None` for the null account.
fn billing_service(chain: &mut Chain) -> Option<AccountNumber> {
    let named: AccountNumber = psio::from_pssz(&billing_answer(chain)).unwrap();
    (named.value != 0).then_some(named)
}

/// What stands at the place of Transact's row that names the billing
/// service (the one row of its table 1), if anything does.
fn billing_row(chain: &Chain) -> Option<Vec<u8>> {
    let bc = chain.block();
    bc.db
        .kv_get_raw(
            DbId::Service,
            &psio::to_key(&(psibase::TRANSACTION_SERVICE, 1u16, 0u8)),
        )
        .unwrap()
        .map(|row| row.to_vec())
}

/// A chain as [`chain_of_alice`] makes it, with the module that takes
/// every call ([`takes_every_call`]) at `vserver` and at `biller`. Its
/// boot sets `billing` as the billing service, as the account `transact`,
/// where one is given.
fn chain_with_two_billers(name: &str, billing: Option<&str>) -> Chain {
    let more = vec![
        ("vserver", 0, takes_every_call()),
        ("biller", 0, takes_every_call()),
    ];
    chain_with_billers(name, more, billing)
}

/// [`chain_with_two_billers`] with these services beside the usual ones
/// (name, flags, code).
fn chain_with_billers(name: &str, more: Vec<(&str, u64, Vec<u8>)>, billing: Option<&str>) -> Chain {
    chain_with_billers_and_transact_on(name, more, billing, None)
}

/// [`chain_with_billers`], whose boot puts the account `transact` on this
/// auth service, where one is given: on `auth-any`, a transaction that
/// `transact` sends passes the check of its authority; on `auth-none` it
/// does not. (On a chain of the packages `transact` answers to `root`, and
/// `root` to the producers' strong threshold: the boot's test
/// `transact_answers_to_root_and_root_to_the_producers_strong_threshold`
/// holds that. Here only whether the check passes matters.)
fn chain_with_billers_and_transact_on(
    name: &str,
    more: Vec<(&str, u64, Vec<u8>)>,
    billing: Option<&str>,
    transact_on: Option<&str>,
) -> Chain {
    Chain::with_services(name, transact_wasm(), true, more, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        let mut actions = vec![
            action("accounts", "accounts", "init", Vec::new()),
            action(
                "accounts",
                "accounts",
                "newAccount",
                psio::to_pssz(&(
                    account("alice"),
                    account("auth-any"),
                    NewAccountMode::RequireNew,
                )),
            ),
        ];
        if let Some(auth) = transact_on {
            actions.push(action(
                "transact",
                "accounts",
                "setAuthServ",
                psio::to_pssz(&(account(auth),)),
            ));
        }
        if billing.is_some() {
            actions.push(action(
                "transact",
                "transact",
                "setBillingService",
                billing_of(billing),
            ));
        }
        actions.push(action("transact", "transact", "finishBoot", Vec::new()));
        push(bc, boot, actions).unwrap();
    })
}

/// One block of `chain`: the trace of its start (`startBlock`), and the
/// trace of one transaction of alice's in it, which is applied.
fn a_block_and_a_transaction(
    chain: &mut Chain,
) -> (psibase::TransactionTrace, psibase::TransactionTrace) {
    a_block_and_a_transaction_expiring(chain, 5)
}

/// [`a_block_and_a_transaction`], the transaction expiring `ahead` seconds
/// after the block's time (10 is the furthest a transaction may).
fn a_block_and_a_transaction_expiring(
    chain: &mut Chain,
    ahead: i64,
) -> (psibase::TransactionTrace, psibase::TransactionTrace) {
    let bc = chain.block();
    let start = bc.call_start_block().unwrap();
    let asks = action(
        "alice",
        "accounts",
        "getAuthOf",
        psio::to_pssz(&(account("alice"),)),
    );
    let (trace, result) =
        bc.push_transaction(signed(tapos_of(chain, ahead), vec![asks]), true, true);
    result
        .map_err(|e| e.what())
        .expect("the transaction is applied");
    chain.finish(bc);
    (start, trace)
}

// NO ROW, NO CALL: a chain that set no billing service calls none, though
// a service stands at `vserver` and another at `biller`, and its
// transactions run: not at a block's start and not in a transaction. What
// Transact answers whoever asks is the null account. (The owner's
// sentence, which this test and the next hold: "a default psibase chain
// requires no billing service, transact should see a null account for
// billing and just skip the call util producers set it.") The queue
// service, which asks a billing service whether a transaction may be
// offered, has a C++ build only and is on none of these chains: the case
// "With no billing service named, nothing is called for billing" of
// packages/system/Transact/test/Transact-test.cpp holds it.
// The clock is not read either (`cpu-limit`): the default run limit of a
// transaction is armed by
// `transact` itself, with the host call, and is in no trace
// (gofractally/psibase#3471; the tests of it are further down).
// FAULTS this fails from: a call made to the account `vserver` because it
// is there; a transaction refused for want of a billing service; no
// action that tells which service bills; the clock read with nobody to
// bill; a call of `cpu-limit` for every transaction of every chain, whose
// answer every block would then record.
#[test]
fn a_chain_that_set_no_billing_service_calls_none() {
    let mut chain = chain_with_two_billers("billing-none-set", None);
    assert_eq!(billing_answer(&mut chain), NOBODY_BILLS);
    assert_eq!(billing_row(&chain), None);
    let (start, trace) = a_block_and_a_transaction(&mut chain);
    for service in ["vserver", "biller", "cpu-limit"] {
        assert_eq!(
            calls_of(&start, service),
            Vec::new(),
            "{service}, at the start"
        );
        assert_eq!(calls_of(&trace, service), Vec::new(), "{service}");
    }
}

// ONLY THE ACCOUNT `transact` SETS THE BILLING SERVICE: every other sender
// is refused, the service that would be set and the account `vserver`
// among them, and what was set stays as it was. Set by `transact`, the
// reading action tells the account; set to the null account, it tells the
// null account again, no row is left, and NOTHING IS CALLED FOR BILLING
// ANY MORE: not at a block's start, not in a transaction, and no limit and
// no clock is asked of `cpu-limit`. (While it was named a transaction's
// calls were made and the clock was read: shown first, so that what is
// looked for is seen where it is. A block's start calls no billing
// service, named or not.)
// And the door of before is closed: `resMonitoring`, which the service
// took from the account `vserver`, turns nothing on.
// FAULTS this fails from: the action taken from the service that is to
// bill, or from the name `vserver`; `resMonitoring` still taken; the row
// kept, with a mark for "off" or with the null account in it, where none
// was set; the service that billed still told of a transaction, or the
// clock still read for it, after its name was taken away.
#[test]
fn only_the_account_transact_sets_the_billing_service() {
    let mut chain = chain_with_two_billers("billing-who-sets", None);
    assert_eq!(billing_row(&chain), None);
    for sender in ["alice", "vserver", "biller", "accounts"] {
        refused_by(
            "transact",
            chain.call_started(
                sender,
                "transact",
                "setBillingService",
                billing_of(Some("biller")),
            ),
            "Wrong sender",
        );
        assert_eq!(billing_service(&mut chain), None, "{sender}");
    }
    assert!(chain
        .call_started(
            "vserver",
            "transact",
            "resMonitoring",
            psio::to_pssz(&(true,))
        )
        .is_err());
    assert_eq!(billing_service(&mut chain), None);
    let (_, trace) = a_block_and_a_transaction(&mut chain);
    assert_eq!(calls_of(&trace, "vserver"), Vec::new());

    assert_eq!(
        chain.call_started(
            "transact",
            "transact",
            "setBillingService",
            billing_of(Some("biller"))
        ),
        Ok(Vec::new())
    );
    assert_eq!(billing_service(&mut chain), Some(account("biller")));
    assert_eq!(
        billing_answer(&mut chain),
        account("biller").value.to_le_bytes()
    );
    // (named, it is told of a transaction, and the clock is read for it;
    // a block's start calls no billing service: gofractally/psibase#3478)
    let (start, trace) = a_block_and_a_transaction(&mut chain);
    assert_eq!(calls_of(&start, "biller"), Vec::new());
    assert_eq!(calls_of(&trace, "biller"), two_calls());
    assert_eq!(calls_of(&trace, "cpu-limit"), methods(&["getCpuTime"]));
    // THE ROW'S FORM, which both builds of the service write and the
    // queue service reads: a record of one member, the account (one byte
    // that says 8, then the 8 bytes of the account's number).
    assert_eq!(
        billing_row(&chain),
        Some([&[8u8][..], &account("biller").value.to_le_bytes()].concat())
    );
    // (whoever else asks is still refused, and it stays)
    refused_by(
        "transact",
        chain.call_started("biller", "transact", "setBillingService", billing_of(None)),
        "Wrong sender",
    );
    assert_eq!(billing_service(&mut chain), Some(account("biller")));

    assert_eq!(
        chain.call_started(
            "transact",
            "transact",
            "setBillingService",
            billing_of(None)
        ),
        Ok(Vec::new())
    );
    // WAS NAMED, AND IS SET BACK TO THE NULL ACCOUNT: nothing is called
    // for billing, as on a chain that never named one.
    let (start, trace) = a_block_and_a_transaction(&mut chain);
    for service in ["vserver", "biller", "cpu-limit"] {
        assert_eq!(
            calls_of(&start, service),
            Vec::new(),
            "{service}, at the start"
        );
        assert_eq!(calls_of(&trace, service), Vec::new(), "{service}");
    }
    assert_eq!(billing_answer(&mut chain), NOBODY_BILLS);
    // No row is left: none means that the place of the row is empty.
    assert_eq!(billing_row(&chain), None);
}

// THE TWO CALLS, AND NO OTHER, GO TO THE ACCOUNT THE ROW NAMES, which is
// not `vserver` here: `startTransaction` and then `endTransaction`, once
// each, sent by `transact`, in a transaction; no call after the end;
// none to `vserver`, which stands beside it. At the start of a block no
// billing service is called,
// whatever its name (gofractally/psibase#3478). The clock is read once,
// for the end.
// FAULTS this fails from: a call of before left in (`prestartTx`,
// `setBillableAcc`, `useNetSys`, `useCpuSys`, `finishTx`, `sysStored`);
// the two in another order; a call still made to the account `vserver`; a
// call left out for a service of another name; a call made at a block's
// start; a call after the end.
#[test]
fn the_two_calls_and_no_other_reach_the_billing_service() {
    let mut chain = chain_with_two_billers("billing-by-name", Some("biller"));
    assert_eq!(billing_service(&mut chain), Some(account("biller")));
    let (start, trace) = a_block_and_a_transaction(&mut chain);
    assert_eq!(
        calls_of(&start, "biller"),
        Vec::new(),
        "at the start of a block: no billing service is called there"
    );
    assert_eq!(
        callers_of(&trace, "biller"),
        vec![
            (account("transact"), MethodNumber::from("startTransaction")),
            (account("transact"), MethodNumber::from("endTransaction")),
        ],
        "in a transaction"
    );
    assert_eq!(calls_of(&trace, "cpu-limit"), methods(&["getCpuTime"]));
    assert_eq!(calls_of(&start, "vserver"), Vec::new());
    assert_eq!(calls_of(&trace, "vserver"), Vec::new());

    // Set to another account, the next transaction's calls go there.
    assert_eq!(
        chain.call_started(
            "transact",
            "transact",
            "setBillingService",
            billing_of(Some("vserver"))
        ),
        Ok(Vec::new())
    );
    let (_, trace) = a_block_and_a_transaction(&mut chain);
    assert_eq!(calls_of(&trace, "biller"), Vec::new());
    assert_eq!(calls_of(&trace, "vserver"), two_calls());
}

// THE ONE CALL BACK: `transact::setTransactionLimits`. A billing service
// answers `startTransaction` with the first limits of a transaction, and
// may set others while the transaction's actions run (a payer that buys
// more in the middle of its transaction is given more time:
// gofractally/psibase#2217). Transact takes the call
//
// * from THE SERVICE THE TRANSACTION WAS STARTED WITH and from nobody
//   else (`Wrong sender`): not from another account, not from anybody
//   where no billing service is named, not from the named service where
//   it was not started in a transaction (an action by itself), not from a
//   service an action of this transaction named, and not from the service
//   that was started once another one is named;
// * only in THE STRETCH between the return of `startTransaction` and the
//   call of `endTransaction` (`no transaction was started`): not from
//   inside either of those two calls.
//
// It refuses no value. A limit it names is armed at once, longer or
// shorter than the one before; none named is the default again; and its
// answer is the limits in force after the call.

/// The limit a stand-in sets by the call back: another than the default,
/// and longer.
const CALLED_BACK: std::time::Duration = std::time::Duration::from_millis(350);
const NO_TRANSACTION_STARTED: &str = "no transaction was started";

/// A SERVICE THAT CALLS BACK: called `when`, it calls
/// `transact::setTransactionLimits` with `limit` (or with no limit
/// named), as itself, in the run mode of its caller. Refused, it aborts
/// with the words it was refused in, as a service built on the library
/// does: the transaction ends with Transact's own words. It answers
/// every call with the one byte `00`, as [`takes_every_call`] does.
fn calls_back(when: &str, limit: Option<std::time::Duration>) -> Vec<u8> {
    let data =
        |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!("\\{byte:02x}")).collect() };
    let number = |method: &str| MethodNumber::from(method).value as i64;
    let arguments = psio::to_pssz(&(TransactionLimits {
        runNs: limit.map(|limit| limit.as_nanos() as u64),
    },));
    assert!(arguments.len() <= 64);
    wat::parse_str(format!(
        r#"(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "{arguments}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64) (param $me i64) (param $method i64) (param i32 i32)
    (local $answer i64)
    (if (i64.eq (local.get $method) (i64.const {when}))
      (then
        (local.set $answer
          (call $call (local.get $me) (i64.const {transact}) (i64.const {set_limits})
            (i32.const 0) (i32.const {size}) (i64.const 0)
            (i32.const 512) (i32.const 256)))
        ;; refused: `-size - 1`, and the words are in the buffer
        (if (i64.lt_s (local.get $answer) (i64.const 0))
          (then
            (call $abort (i32.const 512)
              (i32.wrap_i64 (i64.sub (i64.const -1) (local.get $answer))))))))
    (call $setRetval (i32.const 900) (i32.const 1))))"#,
        arguments = data(&arguments),
        size = arguments.len(),
        when = number(when),
        transact = psibase::TRANSACTION_SERVICE.value as i64,
        set_limits = number("setTransactionLimits"),
    ))
    .unwrap()
}

/// What `transact` answered every `setTransactionLimits` a trace holds:
/// who called, and the limits in force after the call.
fn called_back(trace: &psibase::TransactionTrace) -> Vec<(AccountNumber, TransactionLimits)> {
    fn within(trace: &psibase::ActionTrace, out: &mut Vec<(AccountNumber, TransactionLimits)>) {
        if trace.action.service == psibase::TRANSACTION_SERVICE
            && trace.action.method == MethodNumber::from("setTransactionLimits")
        {
            let answer = psio::from_pssz(&trace.raw_retval[..]).expect("the limits in force");
            out.push((trace.action.sender, answer));
        }
        for inner in &trace.inner_traces {
            if let psibase::InnerTraceEnum::ActionTrace(inner) = &inner.inner {
                within(inner, out);
            }
        }
    }
    let mut out = Vec::new();
    for trace in &trace.action_traces {
        within(trace, &mut out);
    }
    out
}

/// One block of `chain` with one transaction of these actions in it: its
/// trace, whether it was applied, and what its run was left armed with.
fn one_transaction(
    chain: &mut Chain,
    actions: Vec<Action>,
) -> (
    psibase::TransactionTrace,
    Result<(), String>,
    Option<std::time::Duration>,
) {
    let bc = chain.block();
    bc.call_start_block().unwrap();
    assert_eq!(armed(&bc), None, "the start of the block");
    let (trace, result) = bc.push_transaction(signed(tapos_of(chain, 5), actions), true, true);
    let left = armed(&bc);
    chain.finish(bc);
    (trace, result.map_err(|e| e.what()), left)
}

// IN THE STRETCH, FROM THE SERVICE THE TRANSACTION WAS STARTED WITH: the
// limit is armed, and the answer names it. With no limit named the
// default is armed again and the answer names the default.
// FAULTS this fails from: the call back refused the billing service; the
// limit taken and not handed to the node; an answer that repeats what was
// asked where none was named; the default not armed again.
#[test]
fn a_billing_service_sets_the_limits_of_a_transaction_it_was_started_with() {
    for (name, limit) in [
        ("billing-calls-back", Some(CALLED_BACK)),
        ("billing-calls-back-none", None),
    ] {
        // (its answer to `startTransaction` names no limit)
        let more = vec![("biller", 0, calls_back("raise", limit))];
        let mut chain = chain_with_billers(name, more, Some("biller"));
        // Not asked to: the default stays, and nothing is called back
        let (trace, result, left) = one_transaction(&mut chain, vec![alice_asks()]);
        assert_eq!(result, Ok(()), "{name}");
        assert_eq!(left, Some(DEFAULT_RUN_LIMIT), "{name}");
        assert_eq!(called_back(&trace), Vec::new(), "{name}");
        // Asked to by an action of the transaction
        let raise = action("alice", "biller", "raise", Vec::new());
        let (trace, result, left) = one_transaction(&mut chain, vec![raise]);
        assert_eq!(result, Ok(()), "{name}");
        let in_force = limit.unwrap_or(DEFAULT_RUN_LIMIT);
        assert_eq!(left, Some(in_force), "{name}: what the node was handed");
        assert_eq!(
            called_back(&trace),
            vec![(
                account("biller"),
                TransactionLimits {
                    runNs: Some(nanoseconds(in_force))
                }
            )],
            "{name}: the answer is the limits in force"
        );
        assert_eq!(
            calls_of(&trace, "biller"),
            methods(&["startTransaction", "raise", "endTransaction"]),
            "{name}"
        );
    }
}

// OUTSIDE THE STRETCH the service a transaction is started with is
// refused, in words of its own: from inside `startTransaction` (the
// answer of that call is how the first limits are given) and from inside
// `endTransaction` (the run is over).
// FAULTS this fails from: the call back taken from the moment the default
// is armed; taken after the end has begun.
#[test]
fn the_call_back_is_refused_outside_its_stretch() {
    for call in ["startTransaction", "endTransaction"] {
        let name = format!("billing-calls-back-in-{call}");
        let more = vec![("biller", 0, calls_back(call, Some(CALLED_BACK)))];
        // (named after the boot, by an action that is in no transaction:
        // a transaction that names a service is ended with it, though it
        // was not started with it, and a call back from that end is a
        // wrong sender's, which the next test holds)
        let mut chain = chain_with_billers_and_transact_on(&name, more, None, Some("auth-any"));
        assert_eq!(
            chain.call_started(
                "transact",
                "transact",
                "setBillingService",
                billing_of(Some("biller"))
            ),
            Ok(Vec::new())
        );
        let (trace, result, left) = one_transaction(&mut chain, vec![alice_asks()]);
        assert_eq!(result, Err(NO_TRANSACTION_STARTED.to_string()), "{call}");
        assert_eq!(
            calls_of(&trace, "biller").last(),
            Some(&MethodNumber::from(call)),
            "{call}: refused from inside this call"
        );
        assert_eq!(left, Some(DEFAULT_RUN_LIMIT), "{call}: nothing was set");
    }
}

// EVERY SENDER BUT THE SERVICE THE TRANSACTION WAS STARTED WITH IS
// REFUSED, `Wrong sender`: with no billing service named, anybody; with
// one named, another account; the named service itself in an action that
// is in no transaction; a service that an action of the transaction
// names, from its start action, from the end it is given and after its
// naming; and the service the transaction was started with, once another
// one is named.
// FAULTS this fails from: the sender held against the row and not against
// the service the transaction was started with (a service just named
// would set the limits of the transaction that named it); the call back
// taken from anybody where none is named.
#[test]
fn the_call_back_is_refused_every_sender_but_the_service_the_transaction_started_with() {
    let wrong_sender: Result<(), String> = Err("Wrong sender".to_string());
    let raise = |service: &str| action("alice", service, "raise", Vec::new());
    let names = |service: &str| {
        action(
            "transact",
            "transact",
            "setBillingService",
            billing_of(Some(service)),
        )
    };
    let more = vec![
        ("biller", 0, calls_back("raise", Some(CALLED_BACK))),
        ("other", 0, calls_back("raise", Some(CALLED_BACK))),
        ("eager", 0, calls_back("startBilling", Some(CALLED_BACK))),
        ("late", 0, calls_back("endTransaction", Some(CALLED_BACK))),
    ];
    let mut chain =
        chain_with_billers_and_transact_on("billing-calls-back-who", more, None, Some("auth-any"));

    // NO BILLING SERVICE IS NAMED: nobody
    for service in ["biller", "other"] {
        let (_, result, left) = one_transaction(&mut chain, vec![raise(service)]);
        assert_eq!(result, wrong_sender, "{service}, none named");
        assert_eq!(left, Some(DEFAULT_RUN_LIMIT));
    }

    // `biller` IS NAMED: `biller`, in a transaction it was started with ...
    assert_eq!(
        chain.call_started(
            "transact",
            "transact",
            "setBillingService",
            billing_of(Some("biller"))
        ),
        Ok(Vec::new())
    );
    let (_, result, left) = one_transaction(&mut chain, vec![raise("biller")]);
    assert_eq!(result, Ok(()));
    assert_eq!(left, Some(CALLED_BACK));
    // ... and not another account,
    let (_, result, left) = one_transaction(&mut chain, vec![raise("other")]);
    assert_eq!(result, wrong_sender, "another account");
    assert_eq!(left, Some(DEFAULT_RUN_LIMIT));
    // ... and not `biller` in an action that is in no transaction,
    let limits = psio::to_pssz(&(TransactionLimits {
        runNs: Some(nanoseconds(CALLED_BACK)),
    },));
    refused_by(
        "transact",
        chain.call_started("biller", "transact", "setTransactionLimits", limits),
        "Wrong sender",
    );

    // A SERVICE THAT AN ACTION OF THE TRANSACTION NAMES: not from its
    // start action,
    let (trace, result, _) = one_transaction(&mut chain, vec![names("eager"), alice_asks()]);
    assert_eq!(result, wrong_sender, "from the start action");
    assert_eq!(
        calls_of(&trace, "eager"),
        methods(&["startBilling"]),
        "it was started, and called back from there"
    );
    assert_eq!(billing_service(&mut chain), Some(account("biller")));
    // ... not from the end it is given in the transaction that names it,
    let (trace, result, _) = one_transaction(&mut chain, vec![names("late"), alice_asks()]);
    assert_eq!(result, wrong_sender, "from the end");
    assert_eq!(
        calls_of(&trace, "late"),
        methods(&["startBilling", "endTransaction"]),
        "it was ended with, and called back from there"
    );
    assert_eq!(billing_service(&mut chain), Some(account("biller")));
    // ... and not after it; and THE SERVICE THE TRANSACTION WAS STARTED
    // WITH no more, once another is named.
    for service in ["other", "biller"] {
        let (trace, result, left) =
            one_transaction(&mut chain, vec![names("other"), raise(service)]);
        assert_eq!(result, wrong_sender, "{service}, after `other` was named");
        assert_eq!(calls_of(&trace, "biller")[0], two_calls()[0]);
        assert_eq!(left, Some(DEFAULT_RUN_LIMIT));
    }
    assert_eq!(billing_service(&mut chain), Some(account("biller")));
}

// THE SET MAKES THE FIRST CALL. `setBillingService(some account)` writes
// the row and, in the same action, calls that account once: `startBilling`,
// the start action of the billing interface, sent by `transact`, with the
// block the service is started in. A service
// that counts what the chain holds takes its count there. Transact reads
// what the execution has stored when the start action has returned, and
// tells of what is stored after that reading only: so the count and the
// telling meet at one point, and nothing an installer sends, in however
// many transactions, falls between them.
//
// A set to none calls nobody. A set from one service to another tells only
// the new one. A set that names the service that is set already changes
// nothing and tells nobody. A start action that fails fails the set.
//
// What the tests below show and what they do not: at `biller` stands a
// module that holds its start action to the rule a billing service is to
// hold it to ([`starts_billing`]); the billing service of the package set
// (`vserver`) is not on these chains.

const NOT_TRANSACT: &str = "a billing service is started by transact alone";
const NOT_NAMED: &str = "transact has not named this service as the one that bills";
const NO_START: &str = "this billing service does not start";

/// A BILLING SERVICE THAT HOLDS ITS START ACTION TO THE RULE. Called
/// `startBilling`, it ends in an abort with these words:
///
/// * [`NOT_TRANSACT`] where the sender is not `transact`;
/// * [`NOT_NAMED`] where `transact::getBillingService`, which it asks
///   from inside the action, does not answer its own account;
/// * [`NO_START`] where `starts` is false: a start that fails.
///
/// Otherwise it stores a row of its own, of 100 bytes (through the handle
/// a service starts with), as a service that counts what the chain holds
/// stores its count. Any other action is answered with the one byte `00`,
/// as [`takes_every_call`] answers.
fn starts_billing(starts: bool) -> Vec<u8> {
    let number = |method: &str| MethodNumber::from(method).value as i64;
    let fails = if starts {
        String::new()
    } else {
        format!(
            "(call $abort (i32.const 192) (i32.const {}))",
            NO_START.len()
        )
    };
    wat::parse_str(format!(
        r#"(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  ;; (the packed empty argument list, for `getBillingService`; and the
  ;; answer to every other call)
  (data (i32.const 0) "\00")
  (data (i32.const 16) "started")
  (data (i32.const 64) "{NOT_TRANSACT}")
  (data (i32.const 128) "{NOT_NAMED}")
  (data (i32.const 192) "{NO_START}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64) (param i32 i32)
    (if (i64.ne (local.get $method) (i64.const {start_billing}))
      (then (call $setRetval (i32.const 0) (i32.const 1)) (return)))
    (if (i64.ne (local.get $sender) (i64.const {transact}))
      (then (call $abort (i32.const 64) (i32.const {not_transact_size}))))
    ;; (the answer: the 8 bytes of an account, the null account where none is set)
    (if (i64.ne
          (call $call (local.get $service) (i64.const {transact})
            (i64.const {get_billing_service}) (i32.const 0) (i32.const 1) (i64.const 0)
            (i32.const 512) (i32.const 256))
          (i64.const 8))
      (then (call $abort (i32.const 128) (i32.const {not_named_size}))))
    (if (i64.ne (i64.load (i32.const 512)) (local.get $service))
      (then (call $abort (i32.const 128) (i32.const {not_named_size}))))
    {fails}
    (drop (call $kvPut (i32.const 0) (i32.const 16) (i32.const 7)
      (i32.const 256) (i32.const 100) (i32.const 0)))))"#,
        start_billing = number("startBilling"),
        get_billing_service = number("getBillingService"),
        transact = psibase::TRANSACTION_SERVICE.value as i64,
        not_transact_size = NOT_TRANSACT.len(),
        not_named_size = NOT_NAMED.len(),
    ))
    .unwrap()
}

/// What every `endTransaction` of a transaction's trace handed `service`
/// of what was stored: what each root action stored, and what the system
/// did.
fn settled_with(
    trace: &psibase::TransactionTrace,
    service: &str,
) -> Vec<(Vec<psibase::StorageUsage>, psibase::StorageUsage)> {
    ends_of(trace, service)
        .into_iter()
        .map(|usage| (usage.storedByAction, usage.systemStored))
        .collect()
}

// ONE CALL, THE START ACTION, BY `transact`, WITH THE ROW WRITTEN AND THE
// BLOCK HANDED: the service is asked nothing else by the set, and asking
// Transact from inside its start it is told that it bills (or the stand-in
// had refused the start, and the set with it). The record of the call is
// the number and the time of the block the set is in.
// FAULTS this fails from: no call made by the set; the call made before
// the row is written; Transact not to be entered while it makes the call;
// the call sent as another account than `transact`; the head's number or
// time handed for the block's.
#[test]
fn the_set_makes_the_first_call_to_the_service_it_names() {
    let more = vec![
        ("vserver", 0, takes_every_call()),
        ("biller", 0, starts_billing(true)),
    ];
    let mut chain = chain_with_billers("billing-first-call", more, None);
    // (what the stand-in holds a start to, shown first: nobody but
    // `transact` starts it, and nobody by hand while it is not named)
    refused_by(
        "biller",
        chain.call_started("alice", "biller", "startBilling", Vec::new()),
        NOT_TRANSACT,
    );
    refused_by(
        "biller",
        chain.call_started("transact", "biller", "startBilling", Vec::new()),
        NOT_NAMED,
    );

    let (trace, result) = chain.call_started_traced(
        "transact",
        "transact",
        "setBillingService",
        billing_of(Some("biller")),
    );
    assert_eq!(result, Ok(Vec::new()));
    // (the block of the set is the head now)
    let block = status(&chain).head.unwrap().header;
    assert_eq!(
        callers_of(&trace, "biller"),
        vec![(account("transact"), MethodNumber::from("startBilling"))]
    );
    assert_eq!(
        calls_of(&trace, "transact"),
        methods(&["setBillingService", "getBillingService"]),
        "the service asked from inside its start"
    );
    assert_eq!(calls_of(&trace, "vserver"), Vec::new());
    assert_eq!(billing_service(&mut chain), Some(account("biller")));
    assert_eq!(
        handed::<BillingInit>(&trace, "biller", "startBilling"),
        vec![BillingInit {
            blockNum: block.blockNum,
            blockTime: block.time,
        }]
    );

    // From the next transaction on it is told as a billing service is.
    let (start, trace) = a_block_and_a_transaction(&mut chain);
    assert_eq!(calls_of(&start, "biller"), Vec::new());
    assert_eq!(calls_of(&trace, "biller"), two_calls());
}

// NONE CALLS NOBODY; A SET TO ANOTHER TELLS ONLY THE NEW ONE; THE SAME
// AGAIN TELLS NOBODY. (The service that billed before is not told that it
// no longer does: it learns it from `getBillingService` if it asks.)
// FAULTS this fails from: the service that billed before called by a set
// to another or to none; a service started again by a set that names it
// while it is set; a call made where none is set.
#[test]
fn a_set_to_none_calls_nobody_and_a_set_to_another_tells_only_the_new_one() {
    let mut chain = chain_with_two_billers("billing-who-is-told", Some("biller"));
    // What a set called of `biller` and of `vserver`
    let set = |chain: &mut Chain, service: Option<&str>| {
        let (trace, result) = chain.call_started_traced(
            "transact",
            "transact",
            "setBillingService",
            billing_of(service),
        );
        assert_eq!(result, Ok(Vec::new()), "{service:?}");
        (calls_of(&trace, "biller"), calls_of(&trace, "vserver"))
    };
    let start = || methods(&["startBilling"]);
    let nothing = Vec::new;
    // To another: the new one alone
    assert_eq!(set(&mut chain, Some("vserver")), (nothing(), start()));
    // The same again: nobody, and it stays
    assert_eq!(set(&mut chain, Some("vserver")), (nothing(), nothing()));
    assert_eq!(billing_service(&mut chain), Some(account("vserver")));
    // To none: nobody, and to none again
    assert_eq!(set(&mut chain, None), (nothing(), nothing()));
    assert_eq!(set(&mut chain, None), (nothing(), nothing()));
    assert_eq!(billing_service(&mut chain), None);
    // From none to a service: that one
    assert_eq!(set(&mut chain, Some("biller")), (start(), nothing()));
}

// A START ACTION THAT FAILS FAILS THE SET: the set ends in the service's
// own abort, so nothing of it is kept (the node undoes a failed action),
// and what was set before, a service or none, is set after.
// FAULTS this fails from: a set that goes on where the start it called
// failed, which leaves a service named that never took its count.
#[test]
fn a_start_action_that_fails_fails_the_set_whole() {
    let more = vec![
        ("vserver", 0, takes_every_call()),
        ("biller", 0, starts_billing(false)),
    ];
    let mut chain = chain_with_billers("billing-start-fails", more, Some("vserver"));
    let set = |chain: &mut Chain, service: Option<&str>| {
        chain.call_started(
            "transact",
            "transact",
            "setBillingService",
            billing_of(service),
        )
    };
    let row_of_vserver = billing_row(&chain);
    assert!(row_of_vserver.is_some());
    // With another service set
    refused_by("biller", set(&mut chain, Some("biller")), NO_START);
    assert_eq!(billing_service(&mut chain), Some(account("vserver")));
    assert_eq!(billing_row(&chain), row_of_vserver);
    let (_, trace) = a_block_and_a_transaction(&mut chain);
    assert_eq!(calls_of(&trace, "vserver"), two_calls());
    assert_eq!(calls_of(&trace, "biller"), Vec::new());

    // With none set
    assert_eq!(set(&mut chain, None), Ok(Vec::new()));
    refused_by("biller", set(&mut chain, Some("biller")), NO_START);
    assert_eq!(billing_service(&mut chain), None);
    assert_eq!(billing_row(&chain), None);
    let (_, trace) = a_block_and_a_transaction(&mut chain);
    for service in ["vserver", "biller"] {
        assert_eq!(calls_of(&trace, service), Vec::new(), "{service}");
    }
}

// THE POINT: WHAT IS STORED UP TO THE RETURN OF THE START ACTION IS THE
// SERVICE'S TO COUNT, AND WHAT IS STORED AFTER IT IS TOLD. In one
// transaction (the first block's), an account is made, the service is set,
// which stores Transact's row and then the service's own row in its start,
// and another account is made. The end of that transaction tells the
// service of the root actions from the set on: of the set, nothing, and
// of the account made after it, what it stored.
//
// AN END WITHOUT A START. The service was not started in this transaction
// (it is a boot's, and the service was named in the middle of it): it
// gets its start action and the end, `cpuNs` is 0, and THE CLOCK IS NOT
// READ: no call of `cpu-limit`, whose answer a block would record. The
// end names the services that ran all the same.
// FAULTS this fails from: the reading taken before the row is written, or
// before the start action is called, which tells the service again of
// rows it has counted; no reading taken, which tells it of what the
// transaction stored before it was set; the clock read where nobody is
// billed for the run.
#[test]
fn what_is_stored_up_to_the_return_of_the_start_is_not_told() {
    let more = vec![("biller", 0, starts_billing(true))];
    let mut ended = Vec::new();
    let _chain = Chain::with_services("billing-the-point", transact_wasm(), true, more, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        let new_account = |name: &str| {
            action(
                "accounts",
                "accounts",
                "newAccount",
                psio::to_pssz(&(
                    account(name),
                    account("auth-any"),
                    NewAccountMode::RequireNew,
                )),
            )
        };
        let actions = vec![
            action("accounts", "accounts", "init", Vec::new()),
            new_account("alice"),
            action(
                "transact",
                "transact",
                "setBillingService",
                billing_of(Some("biller")),
            ),
            new_account("bob"),
            action("transact", "transact", "finishBoot", Vec::new()),
        ];
        let (trace, result) = bc.push_transaction(signed(boot, actions), true, true);
        result
            .map_err(|e| e.what())
            .expect("the transaction is applied");
        assert_eq!(
            calls_of(&trace, "biller"),
            methods(&["startBilling", "endTransaction"]),
            "started, and ended; never called `startTransaction`"
        );
        assert_eq!(calls_of(&trace, "cpu-limit"), Vec::new());
        ended = ends_of(&trace, "biller");
    });
    assert_eq!(ended.len(), 1, "one end");
    assert_eq!(ended[0].cpuNs, 0, "nobody is billed for the run");
    for ran in ["transact", "accounts", "biller"] {
        assert!(
            ended[0].calledServices.contains(&account(ran)),
            "{ran} ran: {:?}",
            ended[0].calledServices
        );
    }
    let by_action = &ended[0].storedByAction;
    // The set, bob's account, `finishBoot`
    assert_eq!(by_action.len(), 3);
    assert_eq!(
        by_action[0],
        psibase::StorageUsage::default(),
        "the set: its row and the row of the start are before the reading"
    );
    assert!(
        by_action[1].objectiveAdded > 0,
        "an account made after the set is told: {:?}",
        by_action[1]
    );
}

// A FAULTY BILLING SERVICE CANNOT STOP THE CHAIN (gofractally/psibase#3478).
// A billing service is a network's own code, and Transact called it for
// every transaction and at every block's start. If the service the row
// names failed in one of those calls, every transaction failed with it,
// the one that would name another service or none among them, and where
// it failed at a block's start no block was made at all. Two rules:
//
// 1. THE ONE TRANSACTION. A transaction of exactly one action,
//    `transact::setBillingService` sent by the account `transact`, makes
//    NONE of the calls of a transaction to a billing service: not to the
//    one that is named, not to the one it names. It is known by its form
//    alone. Everything else is as for every transaction: its authority is
//    checked, the default run limit is armed for it, it is recorded as
//    applied, and a service it names is started (`startBilling`).
// 2. A BLOCK'S START CALLS NO BILLING SERVICE: not for the block's number
//    (a service is handed the block when a transaction is started with
//    it) and not to end the node's own transaction. What that
//    transaction stored is not lost to the service's count: see "THE
//    BYTES OF A BLOCK'S START" below.
//
// What these tests show and what they do not: the Transact is the Rust
// build, on the node's own test chains, with stand-in billing services.
// The queue service, which is not to ask a billing service before it
// hands such a transaction out, has a C++ build only and is on none of
// these chains.

/// THE ONE TRANSACTION, pushed in `bc` as a producer pushes a transaction:
/// one action, `transact::setBillingService(service)`, sent by `transact`.
/// Its trace, and whether it was applied.
fn names_billing(
    chain: &Chain,
    bc: &Rc<BlockContext>,
    service: Option<&str>,
) -> (psibase::TransactionTrace, Result<(), String>) {
    let sets = action(
        "transact",
        "transact",
        "setBillingService",
        billing_of(service),
    );
    let (trace, result) = bc.push_transaction(signed(tapos_of(chain, 5), vec![sets]), true, true);
    (trace, result.map_err(|e| e.what()))
}

/// A transaction of alice's that asks the accounts service one thing.
fn alice_asks() -> Action {
    action(
        "alice",
        "accounts",
        "getAuthOf",
        psio::to_pssz(&(account("alice"),)),
    )
}

// THE ONE TRANSACTION MAKES NO BILLING CALL, AND IS A TRANSACTION IN
// EVERYTHING ELSE. With `biller` named, the transaction that names
// `vserver` calls `biller` not at all and `vserver` once, to start it; no
// clock is read (nobody is billed); its authority is checked; the default
// run limit is armed; it is recorded, so it is refused a second time.
// From the next transaction on `vserver` is told as a billing service is.
// KNOWN BY ITS FORM: the same action beside another one, the same action
// from another sender, an action of that name on another service, and
// another action of `transact` from `transact` are ordinary transactions,
// with every call.
// FAULTS this fails from: a call made to the service that is named, or one
// of a transaction's calls to the service being named, in the one
// transaction; no start of the service it names; the run limit or the
// record left out with the calls; a transaction that only holds the action
// among others, sends it as another account, or sends an action of that
// name to another service as `transact`, let through without the calls.
#[test]
fn the_transaction_that_names_the_billing_service_makes_no_billing_call() {
    let more = vec![
        ("vserver", 0, takes_every_call()),
        ("biller", 0, takes_every_call()),
    ];
    let mut chain = chain_with_billers_and_transact_on(
        "billing-one-transaction",
        more,
        Some("biller"),
        Some("auth-any"),
    );
    let bc = chain.block();
    bc.call_start_block().unwrap();
    assert_eq!(armed(&bc), None, "the start of the block");
    let sets = signed(
        tapos_of(&chain, 5),
        vec![action(
            "transact",
            "transact",
            "setBillingService",
            billing_of(Some("vserver")),
        )],
    );
    let (trace, result) = bc.push_transaction(sets.clone(), true, true);
    assert_eq!(result.map_err(|e| e.what()), Ok(()));
    assert_eq!(
        armed(&bc),
        Some(DEFAULT_RUN_LIMIT),
        "the run limit is armed as for every transaction"
    );
    assert_eq!(
        calls_of(&trace, "biller"),
        Vec::new(),
        "the service that was named"
    );
    assert_eq!(
        calls_of(&trace, "vserver"),
        methods(&["startBilling"]),
        "the service it names: started, and nothing else"
    );
    assert_eq!(
        calls_of(&trace, "cpu-limit"),
        Vec::new(),
        "no clock is read where nobody is billed"
    );
    assert_eq!(
        calls_of(&trace, "auth-any"),
        methods(&["checkAuthSys"]),
        "its authority is checked"
    );
    // (recorded as applied: the same transaction again is refused)
    let (_, again) = bc.push_transaction(sets, true, true);
    assert_eq!(
        again.map_err(|e| e.what()),
        Err("duplicate transaction".to_string())
    );
    chain.finish(bc);
    assert_eq!(billing_service(&mut chain), Some(account("vserver")));
    let (_, next) = a_block_and_a_transaction(&mut chain);
    assert_eq!(calls_of(&next, "vserver"), two_calls());
    assert_eq!(calls_of(&next, "biller"), Vec::new());

    // NOT OF THE FORM: the action beside another one. `vserver`, which is
    // named, is started with the transaction as with every one; from the
    // action that names `biller` on the service is `biller`, which is
    // started and then ended. `biller` was not called `startTransaction`
    // in this transaction: its end has `cpuNs` 0 and the clock is not
    // read.
    let bc = chain.block();
    bc.call_start_block().unwrap();
    let two = vec![
        action(
            "transact",
            "transact",
            "setBillingService",
            billing_of(Some("biller")),
        ),
        alice_asks(),
    ];
    let (trace, result) = bc.push_transaction(signed(tapos_of(&chain, 5), two), true, true);
    assert_eq!(result.map_err(|e| e.what()), Ok(()));
    chain.finish(bc);
    assert_eq!(
        calls_of(&trace, "vserver"),
        methods(&["startTransaction"]),
        "two actions"
    );
    assert_eq!(
        calls_of(&trace, "biller"),
        methods(&["startBilling", "endTransaction"]),
        "two actions"
    );
    assert_eq!(calls_of(&trace, "cpu-limit"), Vec::new(), "two actions");
    let ended = ends_of(&trace, "biller");
    assert_eq!((ended.len(), ended[0].cpuNs), (1, 0), "two actions");
    // (the set and what follows it: what was stored before is not told)
    assert_eq!(ended[0].storedByAction.len(), 2);

    // NOT OF THE FORM: the action alone, from another sender. It is an
    // ordinary transaction, whose action is then refused.
    let bc = chain.block();
    bc.call_start_block().unwrap();
    let alone = vec![action(
        "alice",
        "transact",
        "setBillingService",
        billing_of(None),
    )];
    let (trace, result) = bc.push_transaction(signed(tapos_of(&chain, 5), alone), true, true);
    assert_eq!(
        result.map_err(|e| e.what()),
        Err("Wrong sender".to_string())
    );
    // (A TRANSACTION THAT FAILS REACHES NO END: it was started, and
    // nothing of it is kept.)
    assert_eq!(
        calls_of(&trace, "biller"),
        methods(&["startTransaction"]),
        "another sender"
    );
    // NOT OF THE FORM: an action of that name on ANOTHER SERVICE, sent as
    // `transact` (`vserver` here takes whatever it is sent). The form
    // names the service as well as the sender and the method.
    let elsewhere = vec![action(
        "transact",
        "vserver",
        "setBillingService",
        billing_of(None),
    )];
    let (trace, result) = bc.push_transaction(signed(tapos_of(&chain, 5), elsewhere), true, true);
    assert_eq!(result.map_err(|e| e.what()), Ok(()));
    assert_eq!(calls_of(&trace, "biller"), two_calls(), "another service");
    // NOT OF THE FORM: another action of `transact`, from `transact`.
    let other = vec![action(
        "transact",
        "transact",
        "setRunLimit",
        run_limit_of(DEFAULT_RUN_LIMIT),
    )];
    let (trace, result) = bc.push_transaction(signed(tapos_of(&chain, 5), other), true, true);
    assert_eq!(result.map_err(|e| e.what()), Ok(()));
    chain.finish(bc);
    assert_eq!(calls_of(&trace, "biller"), two_calls(), "another action");
    assert_eq!(billing_service(&mut chain), Some(account("biller")));
}

// ITS AUTHORITY IS CHECKED AS ALWAYS: on a chain whose account `transact`
// is on an auth service that refuses, the one transaction is refused, with
// the authority's words, and the service that is named stays named. The
// service that is named is not called on the way to that check either.
// FAULTS this fails from: the transaction of this form applied whoever
// signed it, which would hand the choice of the billing service to
// anybody; a billing call made before the check.
#[test]
fn the_transaction_that_names_the_billing_service_is_held_to_its_authority() {
    let more = vec![
        ("vserver", 0, takes_every_call()),
        ("biller", 0, takes_every_call()),
    ];
    let mut chain = chain_with_billers_and_transact_on(
        "billing-one-transaction-authority",
        more,
        Some("biller"),
        Some("auth-none"),
    );
    let bc = chain.block();
    bc.call_start_block().unwrap();
    let (trace, result) = names_billing(&chain, &bc, None);
    chain.finish(bc);
    assert_eq!(
        result,
        Err("Authorization for transact -> transact::setbillingservice failed".to_string())
    );
    assert_eq!(calls_of(&trace, "auth-none"), methods(&["checkAuthSys"]));
    assert_eq!(calls_of(&trace, "biller"), Vec::new());
    assert_eq!(billing_service(&mut chain), Some(account("biller")));
}

const FAULTY: &str = "this billing service is faulty";

/// A BILLING SERVICE THAT IS FAULTY IN ONE CALL: called `call`, it ends in
/// an abort with [`FAULTY`]. Every other call, its start among them, is
/// answered with the one byte `00`, as [`takes_every_call`] answers.
fn faulty_in(call: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "{FAULTY}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64) (param i32 i32)
    (if (i64.eq (local.get $method) (i64.const {call}))
      (then (call $abort (i32.const 0) (i32.const {size}))))
    (call $setRetval (i32.const 900) (i32.const 1))))"#,
        call = MethodNumber::from(call).value as i64,
        size = FAULTY.len(),
    ))
    .unwrap()
}

/// A chain whose billing service is faulty in `call`, from the service's
/// naming to its removal:
///
/// * BLOCKS GO ON: a block starts, and the next ones do;
/// * an ordinary transaction is refused with the service's own abort
///   (the fault is there);
/// * THE ONE TRANSACTION takes the service away, and calls it nowhere;
/// * TRANSACTIONS ARE TAKEN AGAIN, and nothing is called for billing.
fn a_billing_service_faulty_in(call: &str) {
    let name = format!("billing-faulty-{call}");
    let more = vec![("biller", 0, faulty_in(call))];
    let mut chain = chain_with_billers_and_transact_on(&name, more, None, Some("auth-any"));
    // Named after the boot, by the account `transact`, in an action by
    // itself (which is no transaction, so none of its calls is made).
    assert_eq!(
        chain.call_started(
            "transact",
            "transact",
            "setBillingService",
            billing_of(Some("biller"))
        ),
        Ok(Vec::new())
    );

    let bc = chain.block();
    let start = bc.call_start_block().map_err(|e| e.what());
    assert_eq!(start.err(), None, "{call}: a block starts");
    let (_, result) =
        bc.push_transaction(signed(tapos_of(&chain, 5), vec![alice_asks()]), true, true);
    let result = result.map_err(|e| e.what());
    assert_eq!(result, Err(FAULTY.to_string()), "{call}: the fault");
    chain.finish(bc);

    let bc = chain.block();
    let start = bc.call_start_block().map_err(|e| e.what());
    assert_eq!(start.err(), None, "{call}: the next block starts");
    let (trace, result) = names_billing(&chain, &bc, None);
    // (THIS LINE fails without the mend where the fault is in the call
    // made before a transaction's first action: `startTransaction`. It
    // does NOT for `endTransaction`: that is made after the actions, of
    // the service named then, and a transaction that takes the service
    // away has named none by then. It never met it, before the mend
    // either.)
    assert_eq!(result, Ok(()), "{call}: the one transaction");
    // (THIS LINE fails without the mend whatever the call: the service is
    // called nowhere in the one transaction. For `endTransaction` it is
    // the one line that holds the mend.)
    assert_eq!(calls_of(&trace, "biller"), Vec::new(), "{call}");
    chain.finish(bc);
    assert_eq!(billing_row(&chain), None, "{call}");

    let (start, trace) = a_block_and_a_transaction(&mut chain);
    assert_eq!(calls_of(&start, "biller"), Vec::new(), "{call}");
    assert_eq!(calls_of(&trace, "biller"), Vec::new(), "{call}");
}

// A BILLING SERVICE THAT FAILS IN ONE OF ITS TWO CALLS, EACH IN TURN:
// blocks go on, the one transaction takes it away, and transactions are
// taken again.
// FAULTS each fails from, and by which line of `a_billing_service_faulty_in`:
//
// * `startTransaction`: the one transaction met by the call that fails,
//   so that the faulty service could never be taken away (the line "the
//   one transaction");
// * `endTransaction`: a call made to the service in the one transaction
//   (the line after it, which reads the trace). THAT IT IS TAKEN AWAY IS
//   NO PROOF OF THE MEND FOR THIS ONE: a transaction that names none
//   never made that call of the service it took away;
// * either: a call made at a block's start, where its failure gives the
//   block up (the two lines "a block starts").
//
// A service that fails in EVERY call, taken away on a chain with a boot's
// ownership by enough producers: the test after these.
#[test]
fn a_billing_service_faulty_in_start_transaction_is_taken_away() {
    a_billing_service_faulty_in("startTransaction");
}

#[test]
fn a_billing_service_faulty_in_end_transaction_is_taken_away() {
    a_billing_service_faulty_in("endTransaction");
}

// NOTHING OF BILLING STOPS A BLOCK. With a billing service named that
// fails in every call but its start, five blocks are made, each with its
// start, and the service is called at none of them. (A service whose
// calls never END is held by the same line: no call is made at a block's
// start, so what the service would do in one does not matter there. The
// run limit that cuts such a call inside a transaction is the default's
// and the billing service's own: the tests of a run that never ends.)
// FAULTS this fails from: a call at a block's start left in; the node's
// own transaction ended with the billing service.
#[test]
fn nothing_of_billing_stops_a_block() {
    let more = vec![("biller", 0, faulty_but_for_its_start())];
    let mut chain = chain_with_billers("billing-stops-no-block", more, None);
    assert_eq!(
        chain.call_started(
            "transact",
            "transact",
            "setBillingService",
            billing_of(Some("biller"))
        ),
        Ok(Vec::new())
    );
    let before = status(&chain).head.unwrap().header.blockNum;
    for block in 1..=5 {
        let bc = chain.block();
        let start = bc.call_start_block().map_err(|e| e.what());
        let start = start.unwrap_or_else(|e| panic!("block {block} did not start: {e}"));
        assert_eq!(calls_of(&start, "biller"), Vec::new(), "block {block}");
        // (and an ordinary transaction is refused in it, by the service)
        let (_, result) =
            bc.push_transaction(signed(tapos_of(&chain, 5), vec![alice_asks()]), true, true);
        assert_eq!(result.map_err(|e| e.what()), Err(FAULTY.to_string()));
        chain.finish(bc);
    }
    assert_eq!(status(&chain).head.unwrap().header.blockNum, before + 5);
    assert_eq!(billing_service(&mut chain), Some(account("biller")));
}

/// A BILLING SERVICE THAT IS FAULTY IN EVERY CALL BUT ITS START: called
/// `startBilling` it returns nothing, so that it can be named; called
/// anything else, it ends in an abort with [`FAULTY`].
fn faulty_but_for_its_start() -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "{FAULTY}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64) (param i32 i32)
    (if (i64.ne (local.get $method) (i64.const {start}))
      (then (call $abort (i32.const 0) (i32.const {size}))))))"#,
        start = MethodNumber::from("startBilling").value as i64,
        size = FAULTY.len(),
    ))
    .unwrap()
}

// THE WAY OUT ON A BOOTED CHAIN: ONE TRANSACTION, SIGNED BY ENOUGH
// PRODUCERS (gofractally/psibase#3478). The tests above put the account
// `transact` on an auth service that asks nothing. A booted chain does
// not: there `transact` is owned by `root`, and `root` by the producers'
// strong account (`producers+3`), for which the producers' service
// answers when enough producers authorize, each through its own account
// (`psibase::boot`, whose test
// `transact_answers_to_root_and_root_to_the_producers_strong_threshold`
// holds that a boot sends exactly these owners). This chain is given that
// ownership by the same actions, with the stored modules of `auth-delg`,
// `producers`, `auth-sig` and `verify-k1`: three producers, each an
// account of `auth-sig` on a key of its own, so the strong threshold is
// two UNDER CFT, which this chain runs (more than half; under BFT it is
// more than two thirds, all three). The test reads the two back.
//
// * "UNTIL PRODUCERS SET IT": the one transaction signed by two producers
//   names the billing service; signed by one, it is refused.
// * The service named FAILS IN EVERY CALL but its start. From then on no
//   ordinary transaction is taken: not a user's, and NOT A PRODUCER'S OWN,
//   which is what making and approving a proposal are. The action signed
//   by two producers but beside another action is no transaction of the
//   form: it is billed, and stopped too.
// * ONE CLAIM SHORT, the one transaction is refused and the service
//   stays: one producer's claim, and one producer's with the claim of a
//   key that is no producer's.
// * WITH THE CLAIMS OF TWO PRODUCERS IT IS TAKEN, with no call to the
//   service it takes away; the service is gone, and transactions are
//   taken again.
//
// WHAT THIS DOES NOT HOLD: a proposal itself (the stored modules have no
// service of proposals; what is held is that a producer's own ordinary
// transaction is stopped). The road through a node's queue: each
// transaction here is put straight into a block. And `root` holds code
// on this chain, as on every chain of this file; its authority is its
// owner's all the same.
//
// FAULTS PLANTED AND SEEN RED, each in a module of Transact built beside
// the tree and run in place of the stored one:
//
// * the one transaction billed like any other (it meets the call that
//   fails, and the chain has no way out. It meets it already where it
//   NAMES this service: the calls a transaction makes after its action
//   go to the service just named, so the test stops there, at "two
//   producers name a billing service");
// * its authority not asked: at "one producer names a billing service";
// * the action that takes the service away calling it (`startBilling`,
//   the one call the stand-in returns from): at the removal, by the
//   line that reads the trace and by no other line of this test.
//
// HELD BY READING ONLY, NOT PLANTED: the authority met by fewer
// producers than the strong threshold, and a key that is no producer's
// counted. Those would be faults of the stored modules of `producers`
// and `auth-delg`, which this test takes as they are; by reading they
// are red at the two steps "one claim short".
#[test]
fn enough_producers_take_a_faulty_billing_service_away_by_one_transaction() {
    const PRODUCERS: [&str; 3] = ["producera", "producerb", "producerc"];
    const STRONG: &str = "producers+3";
    let keys = [k1_key(91), k1_key(92), k1_key(93)];
    let stranger = k1_key(94);
    let more = vec![("biller", 0, faulty_but_for_its_start())];
    let mut chain = Chain::with_services("billing-way-out", transact_wasm(), true, more, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        let mut actions = vec![
            action("accounts", "accounts", "init", Vec::new()),
            action(
                "accounts",
                "accounts",
                "newAccount",
                psio::to_pssz(&(
                    account("alice"),
                    account("auth-any"),
                    NewAccountMode::RequireNew,
                )),
            ),
        ];
        // (each producer's account, on a key of its own)
        for (name, key) in PRODUCERS.iter().zip(&keys) {
            actions.push(action(
                "accounts",
                "auth-sig",
                "newAccount",
                psio::to_pssz(&(account(name), key.spec(), key.spec(), None::<AccountNumber>)),
            ));
        }
        actions.extend([
            // (the producers' strong account, as the producers' package
            // makes it when it is installed)
            action(
                "producers",
                "accounts",
                "newAccount",
                psio::to_pssz(&(
                    account(STRONG),
                    account("producers"),
                    NewAccountMode::MatchExisting,
                )),
            ),
            // (the two owners a boot sets)
            action(
                "root",
                "auth-delg",
                "setOwner",
                psio::to_pssz(&(account(STRONG),)),
            ),
            action(
                "transact",
                "auth-delg",
                "setOwner",
                psio::to_pssz(&(account("root"),)),
            ),
            action(
                "producers",
                "producers",
                "setProducers",
                psio::to_pssz(&(PRODUCERS.map(producer).to_vec(),)),
            ),
            action("transact", "transact", "finishBoot", Vec::new()),
        ]);
        push(bc, boot, actions).unwrap();
    });

    // THE CHAIN IS AS A BOOT LEAVES IT: who answers for `transact`
    let auth_of = |chain: &mut Chain, name: &str| {
        chain
            .call_started(
                "alice",
                "accounts",
                "getAuthOf",
                psio::to_pssz(&(account(name),)),
            )
            .map(|answer| psio::from_pssz::<AccountNumber>(&answer).unwrap())
    };
    let owner_of = |chain: &mut Chain, name: &str| {
        chain
            .call_started(
                "alice",
                "auth-delg",
                "getDlgsSys",
                psio::to_pssz(&(account(name),)),
            )
            .map(|answer| psio::from_pssz::<Vec<AccountNumber>>(&answer).unwrap())
    };
    assert_eq!(auth_of(&mut chain, "transact"), Ok(account("auth-delg")));
    assert_eq!(owner_of(&mut chain, "transact"), Ok(vec![account("root")]));
    assert_eq!(auth_of(&mut chain, "root"), Ok(account("auth-delg")));
    assert_eq!(owner_of(&mut chain, "root"), Ok(vec![account(STRONG)]));
    assert_eq!(auth_of(&mut chain, STRONG), Ok(account("producers")));
    for name in PRODUCERS {
        assert_eq!(auth_of(&mut chain, name), Ok(account("auth-sig")));
    }
    // The three are in office, and the strong threshold is two of them
    assert_eq!(
        chain.call_started("alice", "producers", "getProducers", Vec::new()),
        Ok(psio::to_pssz(&PRODUCERS.map(account).to_vec()))
    );
    assert_eq!(
        chain.call_started(
            "alice",
            "producers",
            "getThreshold",
            psio::to_pssz(&(account(STRONG),))
        ),
        Ok(psio::to_pssz(&2u32))
    );

    // One transaction in a block of its own, with a claim and a good
    // signature of each of these keys: applied, or the refusal. (Its
    // trace is kept until the next one: `last_trace`.)
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let mut nonce = 0u32;
    let last_trace = std::cell::RefCell::new(None);
    let mut run = |chain: &mut Chain, acts: Vec<Action>, signers: &[&Key]| {
        let mut now = seconds(status(chain).head.unwrap().header.time);
        let claimed: Vec<(psibase::Checksum256, Signs)> =
            signers.iter().map(|key| (k1, Signs::K1(key))).collect();
        let (proofs, answers, trace) =
            run_all_claims_traced(chain, &mut now, &mut nonce, acts, &claimed);
        assert_eq!(proofs, Ok(()), "every signature is good");
        *last_trace.borrow_mut() = Some(trace);
        answers.map(|_| ())
    };
    let names = |service: Option<&str>| {
        action(
            "transact",
            "transact",
            "setBillingService",
            billing_of(service),
        )
    };
    let producer_asks = || {
        action(
            PRODUCERS[0],
            "accounts",
            "getAuthOf",
            psio::to_pssz(&(account(PRODUCERS[0]),)),
        )
    };
    let not_authorized: Result<(), String> =
        Err("Authorization for transact -> transact::setbillingservice failed".to_string());
    let faulty: Result<(), String> = Err(FAULTY.to_string());

    // "UNTIL PRODUCERS SET IT": one producer names none, two name it
    assert_eq!(billing_row(&chain), None);
    assert_eq!(
        run(&mut chain, vec![names(Some("biller"))], &[&keys[0]]),
        not_authorized,
        "one producer names a billing service"
    );
    assert_eq!(billing_row(&chain), None);
    assert_eq!(run(&mut chain, vec![alice_asks()], &[]), Ok(()));
    assert_eq!(
        run(
            &mut chain,
            vec![names(Some("biller"))],
            &[&keys[0], &keys[1]]
        ),
        Ok(()),
        "two producers name a billing service"
    );
    assert_eq!(billing_service(&mut chain), Some(account("biller")));

    // NO ORDINARY TRANSACTION IS TAKEN: a user's, a producer's own, and
    // the action signed by enough producers but beside another one
    assert_eq!(run(&mut chain, vec![alice_asks()], &[]), faulty);
    assert_eq!(
        run(&mut chain, vec![producer_asks()], &[&keys[0]]),
        faulty,
        "a producer's own transaction"
    );
    assert_eq!(
        run(
            &mut chain,
            vec![names(None), alice_asks()],
            &[&keys[0], &keys[1]]
        ),
        faulty,
        "not of the form"
    );
    assert_eq!(billing_service(&mut chain), Some(account("biller")));

    // ONE CLAIM SHORT OF THE THRESHOLD: refused, and the service stays
    assert_eq!(
        run(&mut chain, vec![names(None)], &[&keys[2]]),
        not_authorized,
        "one producer"
    );
    assert_eq!(
        run(&mut chain, vec![names(None)], &[&keys[2], &stranger]),
        not_authorized,
        "one producer and a key that is no producer's"
    );
    assert_eq!(billing_service(&mut chain), Some(account("biller")));

    // THE CLAIMS OF ENOUGH PRODUCERS: taken, and the service is gone
    assert_eq!(
        run(&mut chain, vec![names(None)], &[&keys[1], &keys[2]]),
        Ok(()),
        "two producers take the billing service away"
    );
    // NO CALL AT ALL GOES TO THE SERVICE THAT IS TAKEN AWAY, IN THE
    // TRANSACTION THAT TAKES IT. (That it was applied holds this for
    // every call the stand-in aborts in. It returns from its start, so
    // a `startBilling` sent to it here would pass that line unseen:
    // this one reads the trace.)
    let removal = last_trace.borrow_mut().take().expect("the trace");
    assert_eq!(
        calls_of(&removal, "biller"),
        Vec::new(),
        "the service taken away is called nowhere in the transaction"
    );
    assert_eq!(billing_row(&chain), None);
    assert_eq!(billing_service(&mut chain), None);
    // TRANSACTIONS ARE TAKEN AGAIN
    assert_eq!(run(&mut chain, vec![alice_asks()], &[]), Ok(()));
    assert_eq!(run(&mut chain, vec![producer_asks()], &[&keys[0]]), Ok(()));
}

// THE BYTES OF A BLOCK'S START (gofractally/psibase#3478). A block's
// start is a transaction of the node's own, and what it stores is told to
// nobody when it ends: no billing service is called there. So that a
// billing service's measure of what the chain holds does not drift,
// Transact keeps what the node's own transaction stored, added less
// removed, in ONE ROW OF ITS OWN (its table 8), and hands it on with the
// end of the next transaction that is ended with the billing service (in
// `systemStored` of `endTransaction`), taking the row away:
//
// * only while a billing service is named: a chain that names none writes
//   no such row, and a service set back to none, or another one named,
//   leaves none behind;
// * only where a block's start stored something net: most starts store
//   nothing and write nothing;
// * added to what the row holds, where no transaction was settled since;
// * the row's own bytes are in what it holds, from when it is made, and
//   its removal is in the end that takes it: so what is told is what the
//   starts stored, to the byte.
//
// THE SAME ROW KEEPS WHAT A TRANSACTION STORED AFTER THE LAST READING ITS
// BILLING SERVICE WAS TOLD: see "THE SAVE OF THE EVENT TREE IS LAST"
// below.

/// The row in which Transact keeps what blocks' starts stored (the one
/// row of its table 8), if it is there: the row as it lies, and what it
/// holds, added and removed.
fn start_bytes(chain: &Chain) -> Option<(Vec<u8>, u64, u64)> {
    let bc = chain.block();
    let row = bc
        .db
        .kv_get_raw(DbId::Service, &start_bytes_key())
        .unwrap()?
        .to_vec();
    let (added, removed): (u64, u64) = psio::from_pssz(&row).expect("two counts");
    Some((row, added, removed))
}

fn start_bytes_key() -> Vec<u8> {
    psio::to_key(&(psibase::TRANSACTION_SERVICE, 8u16, 0u8))
}

/// [`start_bytes`] as one number: added less removed, 0 where no row is.
fn start_bytes_net(chain: &Chain) -> i128 {
    start_bytes(chain).map_or(0, |(_, added, removed)| added as i128 - removed as i128)
}

/// A block of `chain` in which nothing but its start runs: the start's
/// trace.
fn a_block_of_its_start_alone(chain: &mut Chain) -> psibase::TransactionTrace {
    let bc = chain.block();
    let start = bc.call_start_block().unwrap();
    chain.finish(bc);
    start
}

/// A block of `chain` with one transaction of alice's in it, which is
/// applied: what its one end told `service` of the system's bytes, added
/// less removed, and what its root action stored. (The transaction
/// expires as late as one may, 10 seconds after its block: the record of
/// it is not removed by a transaction of the ten blocks after it.)
fn settled_in_a_block(chain: &mut Chain, service: &str) -> (i128, psibase::StorageUsage) {
    let (start, trace) = a_block_and_a_transaction_expiring(chain, 10);
    assert_eq!(calls_of(&start, service), Vec::new(), "at a block's start");
    let mut settled = settled_with(&trace, service);
    assert_eq!(settled.len(), 1, "one end");
    let (by_action, system) = settled.remove(0);
    assert_eq!(by_action.len(), 1, "one root action");
    (
        system.objectiveAdded as i128 - system.objectiveRemoved as i128,
        by_action[0],
    )
}

/// The snapshot interval of `chain` is set, by the account `transact`: 1
/// second makes every block's start store a row (the snapshot it
/// schedules), 0 none.
fn snapshots_every(chain: &mut Chain, seconds: u32) {
    assert_eq!(
        chain.call_started(
            "transact",
            "transact",
            "setSnapTime",
            psio::to_pssz(&(seconds,))
        ),
        Ok(Vec::new())
    );
}

// WHAT BLOCKS' STARTS STORED IS HANDED ON WITH THE NEXT SETTLEMENT, TO THE
// BYTE. With a snapshot scheduled at every block's start, each start
// stores one row of the same size (C). After one start the row holds C and
// its own bytes (R); after two and three, C more each time and nothing
// more of its own; no start calls the billing service. The transaction
// after four starts is settled with four of them in the system's bytes,
// beyond what a transaction's own settlement holds, and the row is gone;
// the one after a single start with one. So the service is told 4 C and
// then C: neither R more nor R less.
// FAULTS this fails from: the start's bytes dropped (the service's measure
// then drifts by every block's start); told again and again (the row not
// taken away); a start's bytes replacing the row's instead of joining
// them; the row's own bytes told as if the start had stored them, or their
// removal told with nothing to match it; a call still made at the start.
#[test]
fn what_blocks_starts_stored_is_handed_on_with_the_next_settlement() {
    let mut chain = chain_with_two_billers("billing-start-bytes", Some("biller"));
    // (to a time at which the records of the boot's transactions have
    // expired: a transaction removes up to two records that have, so the
    // first ones here remove those, and no record expires again in the
    // nine blocks below)
    let bc = chain.block_at(100);
    bc.call_start_block().unwrap();
    chain.finish(bc);
    settled_in_a_block(&mut chain, "biller");
    settled_in_a_block(&mut chain, "biller");
    // A TRANSACTION'S OWN: what its settlement holds of the system's
    // bytes where no start stored anything (the record of the
    // transaction), the same each time
    assert_eq!(start_bytes(&chain), None);
    let (before, _) = settled_in_a_block(&mut chain, "biller");
    let (own, user) = settled_in_a_block(&mut chain, "biller");
    assert_eq!(own, before, "no record is removed any more");
    assert!(own > 0, "a transaction's record");
    assert_eq!(user, psibase::StorageUsage::default());
    assert_eq!(start_bytes(&chain), None);

    snapshots_every(&mut chain, 1);
    assert_eq!(
        start_bytes(&chain),
        None,
        "the interval was set after the start"
    );
    let mut held = Vec::new();
    for _ in 0..3 {
        let start = a_block_of_its_start_alone(&mut chain);
        assert_eq!(calls_of(&start, "biller"), Vec::new());
        held.push(start_bytes_net(&chain));
    }
    let scheduled = held[1] - held[0];
    assert!(
        scheduled > 0,
        "a start stores the row of a snapshot: {held:?}"
    );
    assert_eq!(held[2] - held[1], scheduled, "{held:?}");
    // THE ROW'S OWN BYTES, once: what a row of its key and size counts for
    let (row, _, _) = start_bytes(&chain).expect("the row");
    let own_row = psibase::storage_cost(start_bytes_key().len() as u64, row.len() as u64) as i128;
    assert_eq!(held[0], scheduled + own_row, "{held:?}");
    // THE ROW'S FORM, which both builds of the service write: a record of
    // two members, added and removed (one byte that says 16, then the two
    // numbers).
    assert_eq!(row.len(), 17);
    assert_eq!(row[0], 16);

    // The fourth start, and a transaction: four starts are told, exactly
    let (told, user) = settled_in_a_block(&mut chain, "biller");
    assert_eq!(user, psibase::StorageUsage::default());
    assert_eq!(told - own, 4 * scheduled);
    assert_eq!(start_bytes(&chain), None, "handed on, the row is gone");
    // One start, and a transaction: one
    let (told, _) = settled_in_a_block(&mut chain, "biller");
    assert_eq!(told - own, scheduled);
    assert_eq!(start_bytes(&chain), None);
}

// NO BILLING SERVICE, NO ROW: a chain that names none keeps nothing of its
// blocks' starts, whatever they store. And a row that is there when the
// service is taken away, or another one named, goes with it: the service
// that comes counts what the chain holds at its own start.
// FAULTS this fails from: the row written on every chain; a row left
// behind by a service that no longer bills, which the next service named
// would be told of as if it had happened in its time.
#[test]
fn a_chain_with_no_billing_service_keeps_nothing_of_its_blocks_starts() {
    let more = vec![
        ("vserver", 0, takes_every_call()),
        ("biller", 0, takes_every_call()),
    ];
    let mut chain = chain_with_billers_and_transact_on(
        "billing-start-bytes-none",
        more,
        None,
        Some("auth-any"),
    );
    snapshots_every(&mut chain, 1);
    for _ in 0..2 {
        a_block_of_its_start_alone(&mut chain);
        assert_eq!(start_bytes(&chain), None, "no service is named");
    }
    let (_, trace) = a_block_and_a_transaction(&mut chain);
    assert_eq!(calls_of(&trace, "biller"), Vec::new());
    assert_eq!(start_bytes(&chain), None);

    // Named: the row is there after a start ...
    assert_eq!(
        chain.call_started(
            "transact",
            "transact",
            "setBillingService",
            billing_of(Some("biller"))
        ),
        Ok(Vec::new())
    );
    assert_eq!(start_bytes(&chain), None, "named after the block's start");
    a_block_of_its_start_alone(&mut chain);
    assert!(start_bytes(&chain).is_some());
    // ... and ANOTHER SERVICE NAMED takes it away, by the one transaction
    let bc = chain.block();
    bc.call_start_block().unwrap();
    assert!(start_bytes_in(&bc).is_some());
    let (_, result) = names_billing(&chain, &bc, Some("vserver"));
    assert_eq!(result, Ok(()));
    assert_eq!(start_bytes_in(&bc), None, "another service is named");
    chain.finish(bc);
    // ... and SET BACK TO NONE, the same, in an action by itself
    a_block_of_its_start_alone(&mut chain);
    assert!(start_bytes(&chain).is_some());
    assert_eq!(
        chain.call_started(
            "transact",
            "transact",
            "setBillingService",
            billing_of(None)
        ),
        Ok(Vec::new())
    );
    assert_eq!(start_bytes(&chain), None, "set back to none");
    assert_eq!(billing_row(&chain), None);
    a_block_of_its_start_alone(&mut chain);
    assert_eq!(start_bytes(&chain), None);
}

/// [`start_bytes`] as the block being built has it.
fn start_bytes_in(bc: &BlockContext) -> Option<Vec<u8>> {
    bc.db
        .kv_get_raw(DbId::Service, &start_bytes_key())
        .unwrap()
        .map(|row| row.to_vec())
}

// WHAT A BILLING SERVICE STORES IN A CALL OF THE INTERFACE IS THE SYSTEM'S
// OWN (gofractally/psibase#3478), and each byte of it is told once.
//
// * In `startTransaction`, which is made inside a transaction's storage
//   window, before its first action: told with the end's `systemStored`,
//   and the first root action is told to have stored what the action
//   stored, here nothing. (A billing service that brings its figures up
//   to the block being built does it there: were that the first action's,
//   the first payer of each block would be charged for the service's own
//   rows.)
// * In `endTransaction`, THE LAST CALL OF A TRANSACTION: nothing is read
//   and nobody is called when it has returned. What it stored is kept in
//   Transact's row (table 8) and told with the NEXT end, in
//   `systemStored`, and to nobody twice. An ordinary transaction's end
//   stores nothing net, and no row is written for it.
// * By the save of the event tree's root, which comes after the end: kept
//   in the same row, for the same end.

/// The key of the row [`stores_in`] stores, below the service's own.
const STORED_KEY: &str = "stored";

/// A BILLING SERVICE THAT STORES IN ONE CALL: called `call`, it stores a
/// row of its own, of 100 bytes, always the same row (through the handle
/// a service starts with). It answers every call, its start among them,
/// with the one byte `00`, as [`takes_every_call`] answers.
fn stores_in(call: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 16) "{STORED_KEY}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64) (param i32 i32)
    (if (i64.eq (local.get $method) (i64.const {call}))
      (then (drop (call $kvPut (i32.const 0) (i32.const 16) (i32.const {key_size})
        (i32.const 256) (i32.const 100) (i32.const 0)))))
    (call $setRetval (i32.const 900) (i32.const 1))))"#,
        call = MethodNumber::from(call).value as i64,
        key_size = STORED_KEY.len(),
    ))
    .unwrap()
}

/// A chain whose billing service `biller` stores its row in `call`
/// ([`stores_in`]), named after two transactions have removed the records
/// of the boot (no record expires in the blocks after); the key of the
/// service's row; and what a row of that key and 100 bytes counts for.
fn chain_whose_billing_stores_in(name: &str, call: &str) -> (Chain, Vec<u8>, i128) {
    let more = vec![("biller", 0, stores_in(call))];
    let mut chain = chain_with_billers_and_transact_on(name, more, None, Some("auth-any"));
    // (to a time at which the records of the boot's transactions have
    // expired, and two transactions, which remove them)
    let bc = chain.block_at(100);
    bc.call_start_block().unwrap();
    chain.finish(bc);
    for _ in 0..2 {
        a_block_and_a_transaction_expiring(&mut chain, 10);
    }
    assert_eq!(
        chain.call_started(
            "transact",
            "transact",
            "setBillingService",
            billing_of(Some("biller"))
        ),
        Ok(Vec::new())
    );
    let key = [psio::to_key(&account("biller")), STORED_KEY.into()].concat();
    let counts = psibase::storage_cost(key.len() as u64, 100) as i128;
    (chain, key, counts)
}

/// How long the row at `key` is, if it is there.
fn row_size(chain: &Chain, key: &[u8]) -> Option<usize> {
    let bc = chain.block();
    let row = bc.db.kv_get_raw(DbId::Service, key).unwrap();
    row.map(|row| row.len())
}

// IN `startTransaction`: the transaction in which the row is made is
// ended with the row in the system's bytes, to the byte, and with nothing
// stored by its one action.
// FAULTS this fails from: the call made outside the span in which the
// system works on its own account, so that what the service stores there
// is told as the first action's and charged to its payer; the bytes told
// to nobody.
#[test]
fn what_a_billing_service_stores_in_start_transaction_is_the_systems_own() {
    let call = "startTransaction";
    let (mut chain, key, counts) = chain_whose_billing_stores_in("billing-stores-start", call);
    assert_eq!(row_size(&chain, &key), None, "its start stores nothing");

    // THE TRANSACTION IN WHICH THE SERVICE MAKES ITS ROW
    let (with_row, user) = settled_in_a_block(&mut chain, "biller");
    assert_eq!(row_size(&chain, &key), Some(100), "the row is made");
    assert_eq!(
        user,
        psibase::StorageUsage::default(),
        "the one action stored nothing, and the service's row is not its"
    );
    // ... and one in which the row is written again as it lies: nothing
    // is stored by that, and what is left is a transaction's own
    let (own, user) = settled_in_a_block(&mut chain, "biller");
    assert_eq!(user, psibase::StorageUsage::default());
    assert_eq!(
        with_row - own,
        counts,
        "the row is told as the system's, to the byte"
    );
    assert_eq!(start_bytes(&chain), None, "nothing is left to tell");
}

// IN `endTransaction`: HANDED TO THE NEXT END, AND TO NOBODY TWICE. A
// transaction has exactly two calls of its billing service
// (gofractally/psibase#3478): the end is the last, and Transact reads
// nothing and calls nobody when it has returned. The transaction in whose
// end the service makes its row has the two calls, and its end's own
// figure does not hold the row (it was read before the end ran). What the
// end stored waits in Transact's row (table 8), which holds it and its own
// bytes; the NEXT transaction's end is told of it in `systemStored`, to
// the byte, and takes the row away; the end after that is told nothing of
// it. (The service writes its row again in every end, as it lies: only the
// first of them stores something net.)
// FAULTS this fails from: a call made after the end; the last reading
// taken after the end, so that what a settlement stores is told to nobody
// and a service's count of what the chain holds is short by it for good;
// the row handed on and left where it lies, so that the end after the next
// is told of it again; a row of table 8 written for an end that stored
// nothing net.
#[test]
fn what_an_end_stores_is_handed_to_the_next_end_and_to_nobody_twice() {
    let call = "endTransaction";
    let (mut chain, key, counts) = chain_whose_billing_stores_in("billing-stores-end", call);
    let system = |trace: &psibase::TransactionTrace| -> (i128, i128) {
        let end = ends_of(trace, "biller").remove(0).systemStored;
        (end.objectiveAdded as i128, end.objectiveRemoved as i128)
    };
    assert_eq!(start_bytes(&chain), None, "nothing waits before");

    // THE TRANSACTION IN WHOSE END THE SERVICE MAKES ITS ROW: two calls,
    // and its own figure is a transaction's own
    let (_, trace) = a_block_and_a_transaction_expiring(&mut chain, 10);
    assert_eq!(row_size(&chain, &key), Some(100), "the row is made");
    assert_eq!(
        calls_of(&trace, "biller"),
        two_calls(),
        "nothing is called after the end"
    );
    let own = system(&trace);
    // WHAT THE END STORED WAITS IN TRANSACT'S ROW, with the row's own bytes
    let (kept, added, removed) = start_bytes(&chain).expect("the end stored: a row is kept");
    let own_row = psibase::storage_cost(start_bytes_key().len() as u64, kept.len() as u64) as i128;
    assert_eq!(
        (added as i128, removed),
        (counts + own_row, 0),
        "the service's row, to the byte, and the kept row's own bytes"
    );

    // THE NEXT END IS TOLD OF IT, as the system's: the service's row, and
    // the kept row made and taken away. Its own end stores nothing net
    // (the service's row is written again as it lies): nothing waits.
    let (_, trace) = a_block_and_a_transaction_expiring(&mut chain, 10);
    assert_eq!(calls_of(&trace, "biller"), two_calls());
    let next = system(&trace);
    assert_eq!(
        (next.0 - own.0, next.1 - own.1),
        (counts + own_row, own_row),
        "handed to the next end: {next:?} beside a transaction's own {own:?}"
    );
    assert_eq!(start_bytes(&chain), None, "handed on, the row is gone");

    // AND TO NOBODY TWICE: the end after it is told a transaction's own
    let (_, trace) = a_block_and_a_transaction_expiring(&mut chain, 10);
    assert_eq!(calls_of(&trace, "biller"), two_calls());
    assert_eq!(system(&trace), own, "told once");
    assert_eq!(start_bytes(&chain), None);
}

// THE SAVE OF THE EVENT TREE IS LAST, AND WHAT IS STORED AFTER THE LAST
// READING IS TOLD WITH THE NEXT END. Where an event indexer is set,
// Transact has it save the root of the block's tree of proven events
// after a transaction. It does so AFTER the end and after everything of
// the billing service: a billing service may emit a proven event while it
// settles, and no code of one runs once the root is saved (an event
// emitted then would be refused). What the save stores is therefore after
// the last reading the billing service was told. It is not lost: Transact
// keeps it in its row (table 8) and hands it on with the next end, as it
// does what a block's start stored.
//
// The indexer here is a stand-in ([`keeps_a_tree`]) that does what the
// event service's tree row does in a transaction that emitted a proven
// event: its save makes the row, or makes it longer. In a transaction
// that emitted none its save stores nothing (the save of a block's start
// is one of those: the root is saved at the end of the node's own
// transaction too). A billing service that counts what the chain holds
// from what it is told is told of the row with the end after the one
// that made it, to the byte, and once.
// FAULTS this fails from: the root saved before the end (the order of
// before: an event a settlement emits is then not under the root); a call
// to the billing service after the save; what the save stored dropped, so
// that the service is never told of the row and its count is short by it;
// the row told with the end of the transaction that made it and again
// with the next; a row of table 8 written where nothing was stored.

/// The key of the row [`keeps_a_tree`] stores, below the service's own.
const TREE_KEY: &str = "tree";

/// AN EVENT INDEXER THAT KEEPS A ROW, as the event service keeps the tree
/// of a block's proven events. Called `emit` in a transaction, its save
/// in that transaction (`saveMerkle`) leaves a row of 100 bytes under
/// [`TREE_KEY`] (through the handle a service starts with); called
/// `emitMore`, one of 200 bytes. In a transaction in which it was called
/// neither, its save stores nothing. Every save answers 32 bytes, a root.
/// Any other call does nothing.
fn keeps_a_tree() -> Vec<u8> {
    let number = |method: &str| MethodNumber::from(method).value as i64;
    wat::parse_str(format!(
        r#"(module
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 16) "{TREE_KEY}")
  ;; the size of the row after this transaction's save (0: nothing was
  ;; emitted in it, and its save stores nothing)
  (global $size (mut i32) (i32.const 0))
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64) (param i32 i32)
    (if (i64.eq (local.get $method) (i64.const {emit}))
      (then (global.set $size (i32.const 100))))
    (if (i64.eq (local.get $method) (i64.const {emit_more}))
      (then (global.set $size (i32.const 200))))
    (if (i64.eq (local.get $method) (i64.const {save}))
      (then
        (if (global.get $size)
          (then
            (drop (call $kvPut (i32.const 0) (i32.const 16) (i32.const {key_size})
              (i32.const 256) (global.get $size) (i32.const 0)))))
        (call $setRetval (i32.const 512) (i32.const 32))))))"#,
        emit = number("emit"),
        emit_more = number("emitMore"),
        save = number("saveMerkle"),
        key_size = TREE_KEY.len(),
    ))
    .unwrap()
}

/// The services a transaction's trace holds a call of, each call in the
/// order it was made: who was called, and by which method.
fn every_call(trace: &psibase::TransactionTrace) -> Vec<(AccountNumber, MethodNumber)> {
    fn within(trace: &psibase::ActionTrace, out: &mut Vec<(AccountNumber, MethodNumber)>) {
        out.push((trace.action.service, trace.action.method));
        for inner in &trace.inner_traces {
            if let psibase::InnerTraceEnum::ActionTrace(inner) = &inner.inner {
                within(inner, out);
            }
        }
    }
    let mut out = Vec::new();
    for trace in &trace.action_traces {
        within(trace, &mut out);
    }
    out
}

#[test]
fn the_save_of_the_event_tree_is_last_and_what_it_stores_is_told_with_the_next_end() {
    let more = vec![
        ("biller", 0, takes_every_call()),
        ("indexer", 0, keeps_a_tree()),
    ];
    let mut chain = chain_with_billers_and_transact_on(
        "billing-save-last",
        more,
        Some("biller"),
        Some("auth-any"),
    );
    // (to a time at which the records of the boot's transactions have
    // expired, and two transactions, which remove them: no record expires
    // in the blocks below)
    let bc = chain.block_at(100);
    bc.call_start_block().unwrap();
    chain.finish(bc);
    settled_in_a_block(&mut chain, "biller");
    settled_in_a_block(&mut chain, "biller");
    // A TRANSACTION'S OWN, where nothing is saved: the same each time
    let (own, _) = settled_in_a_block(&mut chain, "biller");
    assert_eq!(settled_in_a_block(&mut chain, "biller").0, own);
    assert_eq!(start_bytes(&chain), None);

    assert_eq!(
        chain.call_started(
            "transact",
            "transact",
            "regEvIdx",
            psio::to_pssz(&(account("indexer"),))
        ),
        Ok(Vec::new())
    );
    let tree = [psio::to_key(&account("indexer")), TREE_KEY.into()].concat();
    let counts = |size: u64| psibase::storage_cost(tree.len() as u64, size) as i128;
    // One block, its start and one transaction of alice's, which calls
    // the indexer by this method: the transaction's trace. No billing
    // service is called at the block's start.
    let emits = |chain: &mut Chain, method: &str| -> psibase::TransactionTrace {
        let bc = chain.block();
        let start = bc.call_start_block().unwrap();
        assert_eq!(calls_of(&start, "biller"), Vec::new(), "at a block's start");
        let emit = action("alice", "indexer", method, Vec::new());
        let (trace, result) =
            bc.push_transaction(signed(tapos_of(chain, 10), vec![emit]), true, true);
        result
            .map_err(|e| e.what())
            .expect("the transaction is applied");
        chain.finish(bc);
        trace
    };
    // What the one end of a transaction told `biller` of the system's
    // bytes, added less removed
    let told = |trace: &psibase::TransactionTrace| {
        let system = ends_of(trace, "biller").remove(0).systemStored;
        system.objectiveAdded as i128 - system.objectiveRemoved as i128
    };
    // The save is the last thing of a transaction. (It is two calls: the
    // indexer is asked for the root, and Transact opens the node's own
    // tables to write it into the status row.)
    let save_is_last = |trace: &psibase::TransactionTrace| {
        let calls = every_call(trace);
        assert_eq!(
            calls[calls.len() - 2..],
            [
                (account("indexer"), MethodNumber::from("saveMerkle")),
                (account("db"), MethodNumber::from("open")),
            ],
            "the save is last: {calls:?}"
        );
        assert_eq!(calls_of(trace, "biller"), two_calls());
    };

    // A SAVE THAT STORES NOTHING: a transaction's own is told, as before
    // an indexer was set, and no row is kept.
    let (_, trace) = a_block_and_a_transaction_expiring(&mut chain, 10);
    save_is_last(&trace);
    assert_eq!(told(&trace), own, "a save that stores nothing");
    assert_eq!(row_size(&chain, &tree), None);
    assert_eq!(start_bytes(&chain), None, "nothing stored, no row");

    // THE FIRST SAVE THAT STORES. The save is after the end, and nothing
    // of the billing service follows it; the end was told nothing of the
    // tree's row, which the save made after it; and Transact keeps the
    // row's bytes.
    let trace = emits(&mut chain, "emit");
    save_is_last(&trace);
    assert_eq!(told(&trace), own, "the save is after the last reading");
    assert_eq!(row_size(&chain, &tree), Some(100));
    let (row, _, _) = start_bytes(&chain).expect("kept for the next end");
    let own_row = psibase::storage_cost(start_bytes_key().len() as u64, row.len() as u64) as i128;
    assert_eq!(start_bytes_net(&chain), counts(100) + own_row);

    // THE NEXT END IS TOLD OF IT, to the byte, and nothing is kept on.
    let (_, trace) = a_block_and_a_transaction_expiring(&mut chain, 10);
    save_is_last(&trace);
    assert_eq!(told(&trace), own + counts(100), "told with the next end");
    assert_eq!(start_bytes(&chain), None, "told once");

    // (on again to a time at which every record so far has expired. A
    // transaction removes some of them, and is told of that; the first
    // that finds none left is told a transaction's own again, and nothing
    // of the tree's row a second time. None expires below.)
    let bc = chain.block_at(200);
    bc.call_start_block().unwrap();
    chain.finish(bc);
    let mut removing = 0;
    while settled_in_a_block(&mut chain, "biller").0 != own {
        removing += 1;
        assert!(removing < 8, "the expired records are removed");
    }
    assert_eq!(start_bytes(&chain), None);

    // A SAVE THAT MAKES THE ROW LONGER: what it added is kept. A block
    // with no transaction tells nobody, and the row waits; the end after
    // it is told.
    let trace = emits(&mut chain, "emitMore");
    assert_eq!(told(&trace), own, "the save is after the last reading");
    assert_eq!(row_size(&chain, &tree), Some(200));
    let longer = counts(200) - counts(100);
    assert!(longer > 0);
    assert_eq!(start_bytes_net(&chain), longer + own_row);
    let start = a_block_of_its_start_alone(&mut chain);
    assert_eq!(calls_of(&start, "biller"), Vec::new());
    assert_eq!(start_bytes_net(&chain), longer + own_row, "it waits");
    assert_eq!(
        settled_in_a_block(&mut chain, "biller").0,
        own + longer,
        "told with the next end"
    );
    assert_eq!(start_bytes(&chain), None, "told once");
    assert_eq!(row_size(&chain, &tree), Some(200));
}

// THE END NAMES THE SERVICES THAT RAN (gofractally/psibase#3275;
// doc/consensus/service-count.md, "What a privileged service is told").
// Transact asks the node once, at the end of a transaction and only where
// a billing service is named, for the accounts the transaction's
// execution has called, and hands the answer on in `calledServices` of
// the end's record: each service whose code ran in the transaction, once,
// the lowest number first. Nothing is written for it and nothing is kept.
// (A billing service of the package set takes the list and does nothing
// with it.)
//
// What these tests show and what they do not: the list handed to a
// stand-in billing service, read from the trace, against the services
// that ran, which the test knows because it built the chain. THAT THE
// NODE IS NOT ASKED WHERE NO BILLING SERVICE IS NAMED IS NOT SHOWN: a
// host call leaves no trace. It is held by reading
// (`process_transaction`: the call stands inside the branch of a named
// service).

/// A service that calls `service` this many times, one call after the
/// other, as itself and with no flag, whenever it is called.
fn calls_on(service: &str, times: u32) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (memory (export "memory") 1)
  ;; (the packed empty argument list)
  (data (i32.const 0) "\00")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64) (param $me i64) (param i64 i32 i32)
    (local $left i32)
    (local.set $left (i32.const {times}))
    (loop $again
      (drop (call $call (local.get $me) (i64.const {service}) (i64.const {method})
        (i32.const 0) (i32.const 1) (i64.const 0) (i32.const 512) (i32.const 256)))
      (local.set $left (i32.sub (local.get $left) (i32.const 1)))
      (br_if $again (local.get $left)))))"#,
        service = account(service).value as i64,
        method = MethodNumber::from("run").value as i64,
    ))
    .unwrap()
}

/// A chain that bills (`biller`, which takes every call), with `outer`,
/// which calls `inner` `times` times; `inner`, which does nothing; and
/// `bystander`, which nobody calls.
fn chain_of_nested_services(name: &str, times: u32) -> Chain {
    let more = vec![
        ("biller", 0, takes_every_call()),
        ("outer", 0, calls_on("inner", times)),
        ("inner", 0, answers(None)),
        ("bystander", 0, answers(None)),
    ];
    chain_with_billers(name, more, Some("biller"))
}

/// The one list of called services that the one end of a transaction's
/// trace handed `biller`.
fn told_to_have_run(trace: &psibase::TransactionTrace) -> Vec<AccountNumber> {
    let mut ended = ends_of(trace, "biller");
    assert_eq!(ended.len(), 1, "one end");
    ended.remove(0).calledServices
}

/// These names as the node tells them: each once, the lowest number first.
fn lowest_first(names: &[&str]) -> Vec<AccountNumber> {
    let mut accounts: Vec<AccountNumber> = names.iter().map(|name| account(name)).collect();
    accounts.sort_by_key(|account| account.value);
    accounts.dedup();
    accounts
}

/// What runs in every transaction of alice's on these chains, whatever
/// its action: `transact`; `db`, which it asks for the node's own tables
/// (the status row is read there); `accounts`, which is asked for her
/// auth service; that auth service; and the billing service, in its
/// start.
const RAN_IN_EVERY_TRANSACTION: [&str; 5] = ["transact", "db", "accounts", "auth-any", "biller"];

// A NESTED CALL: alice's action goes to `outer`, which calls `inner`.
// Both are named, the one alice never named among them; `bystander` is
// not; and the transaction that calls neither names neither.
// FAULTS this fails from: no list handed; the services of the root
// actions only (`inner` would be missing); every account that has code;
// the list of an earlier transaction of the block carried on.
#[test]
fn the_end_names_every_service_that_ran_a_nested_call_among_them() {
    let mut chain = chain_of_nested_services("billing-called-nested", 1);
    let bc = chain.block();
    bc.call_start_block().unwrap();
    let nested = action("alice", "outer", "run", Vec::new());
    let (trace, result) =
        bc.push_transaction(signed(tapos_of(&chain, 5), vec![nested]), true, true);
    assert_eq!(result.map_err(|e| e.what()), Ok(()));
    let mut ran = RAN_IN_EVERY_TRANSACTION.to_vec();
    ran.extend(["outer", "inner"]);
    assert_eq!(told_to_have_run(&trace), lowest_first(&ran));
    // (what is looked for is in the trace: `outer` called `inner`)
    assert_eq!(
        callers_of(&trace, "inner"),
        vec![(account("outer"), MethodNumber::from("run"))]
    );

    // THE NEXT TRANSACTION OF THE SAME BLOCK calls neither: a count
    // starts with its execution.
    let (trace, result) =
        bc.push_transaction(signed(tapos_of(&chain, 6), vec![alice_asks()]), true, true);
    assert_eq!(result.map_err(|e| e.what()), Ok(()));
    chain.finish(bc);
    assert_eq!(
        told_to_have_run(&trace),
        lowest_first(&RAN_IN_EVERY_TRANSACTION)
    );
}

// A SERVICE CALLED TWICE IS NAMED ONCE: `outer` calls `inner` twice, and
// the transaction has two root actions that go to `outer`, and a third
// straight to `inner`: `inner` ran five times and `outer` twice, and each
// is in the list once.
// FAULTS this fails from: a name for every call (the list would be the
// trace over again, and could pass 64 names in an ordinary transaction);
// a name for every root action.
#[test]
fn the_end_names_a_service_called_twice_once() {
    let mut chain = chain_of_nested_services("billing-called-twice", 2);
    let bc = chain.block();
    bc.call_start_block().unwrap();
    let actions = vec![
        action("alice", "outer", "run", Vec::new()),
        action("alice", "outer", "run", Vec::new()),
        action("alice", "inner", "run", Vec::new()),
    ];
    let (trace, result) = bc.push_transaction(signed(tapos_of(&chain, 5), actions), true, true);
    assert_eq!(result.map_err(|e| e.what()), Ok(()));
    chain.finish(bc);
    // (what is looked for is in the trace: five calls of `inner`)
    assert_eq!(calls_of(&trace, "inner").len(), 5);
    assert_eq!(calls_of(&trace, "outer").len(), 2);
    let mut ran = RAN_IN_EVERY_TRANSACTION.to_vec();
    ran.extend(["outer", "inner"]);
    let told = told_to_have_run(&trace);
    assert_eq!(told, lowest_first(&ran));
    assert_eq!(
        told.iter()
            .filter(|name| **name == account("inner"))
            .count(),
        1
    );
}

// THE START'S RECORD: WHO, THE SIZE, AND THE BLOCK. `startTransaction` is
// handed the sender of the first action as the payer and as the actor,
// the length of the packed transaction (its proofs are not in it), and
// the number and the time of THE BLOCK THE TRANSACTION IS IN. A billing
// service is told of no block's start: this record is how it learns that
// a block has begun, so a block with no transaction reaches it in no call.
// Five blocks, a transaction in the first, the second and the fifth.
// (`claimGas`: the three tests of the gas a transaction states, above.)
// FAULTS this fails from: the head's number or time handed for the
// block's (a service would price by the block before); a size that is
// not the transaction's; a call in a block with no transaction.
#[test]
fn start_carries_the_size_and_the_block_of_its_transaction() {
    let mut chain = chain_with_two_billers("billing-start-record", Some("biller"));
    let mut seen = Vec::new();
    // (blocks 3 seconds apart, so that a block's time is not the head's)
    let mut time = seconds(status(&chain).head.unwrap().header.time);
    for block in 1..=5 {
        time += 3;
        let bc = chain.block_at(time);
        let start = bc.call_start_block().unwrap();
        assert_eq!(calls_of(&start, "biller"), Vec::new(), "block {block}");
        let mut started = Vec::new();
        if [1, 2, 5].contains(&block) {
            let trx = signed(tapos_of(&chain, 5 + 3), vec![alice_asks()]);
            let size = trx.transaction.bytes().len();
            let (trace, result) = bc.push_transaction(trx, true, true);
            assert_eq!(result.map_err(|e| e.what()), Ok(()), "block {block}");
            started = starts_of(&trace, "biller");
            assert_eq!(started.len(), 1, "block {block}");
            assert_eq!(started[0].netBytes as usize, size, "block {block}");
        }
        let head_before = status(&chain).head.unwrap().header;
        chain.finish(bc);
        let this = status(&chain).head.unwrap().header;
        assert_eq!(this.blockNum, head_before.blockNum + 1);
        assert_eq!(seconds(this.time), time);
        seen.push((block, this, started));
    }
    for (block, header, started) in seen {
        if started.is_empty() {
            assert!([3, 4].contains(&block), "block {block}");
            continue;
        }
        assert_eq!(
            started[0],
            TransactionStart {
                payer: account("alice"),
                actor: account("alice"),
                netBytes: started[0].netBytes,
                claimGas: 0,
                blockNum: header.blockNum,
                blockTime: header.time,
            },
            "block {block}"
        );
    }
}

// AN ANSWER OF `startTransaction` THAT CANNOT BE READ FAILS ITS
// TRANSACTION, AND NOTHING ELSE. The answer is the transaction's first
// limits: a service that answers with no bytes at all, or with bytes that
// are no record of limits, fails every transaction that is started with
// it, in the library's words for an answer that does not read; blocks go
// on, and the one transaction takes it away. It is never taken for "no
// limit": the shortest answer that says that is the one byte `00`.
// FAULTS this fails from: an answer that does not read taken as no limit
// named (a service of before, which answers nothing, would then bill
// nothing and be handed no record it understands); a block given up.
#[test]
fn an_answer_that_cannot_be_read_fails_its_transaction_alone() {
    const NOT_READ: &str = "value returned from startTransaction was not serialized as expected";
    for (name, answer) in [
        ("billing-answer-none", answers(None)),
        // (one byte, 01: a record that says it has a member and has none)
        ("billing-answer-short", answers(Some(1))),
    ] {
        let more = vec![("biller", 0, answer)];
        let mut chain = chain_with_billers_and_transact_on(name, more, None, Some("auth-any"));
        assert_eq!(
            chain.call_started(
                "transact",
                "transact",
                "setBillingService",
                billing_of(Some("biller"))
            ),
            Ok(Vec::new())
        );
        let bc = chain.block();
        bc.call_start_block().unwrap();
        for _ in 0..2 {
            let (trace, result) =
                bc.push_transaction(signed(tapos_of(&chain, 5), vec![alice_asks()]), true, true);
            let refused = result.map_err(|e| e.what()).unwrap_err();
            assert!(refused.starts_with(NOT_READ), "{name}: {refused}");
            assert_eq!(
                calls_of(&trace, "biller"),
                methods(&["startTransaction"]),
                "{name}: it was asked, and nothing of the transaction ran"
            );
            assert_eq!(calls_of(&trace, "accounts"), Vec::new(), "{name}");
        }
        // The block goes on, and the one transaction takes it away
        let (_, result) = names_billing(&chain, &bc, None);
        assert_eq!(result, Ok(()), "{name}");
        chain.finish(bc);
        let (trace, result, left) = one_transaction(&mut chain, vec![alice_asks()]);
        assert_eq!(result, Ok(()), "{name}");
        assert_eq!(calls_of(&trace, "biller"), Vec::new(), "{name}");
        assert_eq!(left, Some(DEFAULT_RUN_LIMIT), "{name}");
    }
}

// EVERY ACCOUNT A TRANSACTION IS APPLIED AS IS TOLD
// (gofractally/psibase#2720; the C++ service's cases are "Transact applied:
// ..." in packages/system/Transact/test/Transact-test.cpp). `applied` names
// at most 64 accounts, so a transaction with more distinct top-level senders
// is announced with one event for each 64 of them, in action order by first
// occurrence: every sender is in exactly one event's audience.

/// The `applied` events of transact in the block so far, in order: the
/// transaction, and who is told (the accounts the node sends the event to,
/// which are the ones its first argument names)
fn applied_events(bc: &BlockContext) -> Vec<(psibase::Checksum256, Vec<AccountNumber>)> {
    bc.events
        .borrow()
        .iter()
        .filter(|e| e.service == psibase::TRANSACTION_SERVICE && e.kind == 1)
        .filter_map(|e| {
            let event = psibase::unpack_event(&e.event).expect("an event the node takes");
            // (the second of the service's history events)
            if event.r#type & ((1 << 56) - 1) != 2 {
                return None;
            }
            assert_eq!(
                event.data[..8],
                MethodNumber::from("applied").value.to_le_bytes()
            );
            let (who, id): (psibase::Audience, psibase::Checksum256) =
                psio::from_pssz(&event.data[8..]).unwrap();
            assert!(!who.everyone);
            assert_eq!(event.readers.as_ref(), Some(&who.readers));
            Some((id, who.readers))
        })
        .collect()
}

fn sender_name(i: usize) -> String {
    format!(
        "snd{}{}",
        (b'a' + (i / 26) as u8) as char,
        (b'a' + (i % 26) as u8) as char
    )
}

/// `newAccount` of these senders ([`sender_name`]), each under auth-any
fn new_senders(which: std::ops::Range<usize>) -> Vec<Action> {
    which
        .map(|i| {
            action(
                "accounts",
                "accounts",
                "newAccount",
                psio::to_pssz(&(
                    account(&sender_name(i)),
                    account("auth-any"),
                    NewAccountMode::RequireNew,
                )),
            )
        })
        .collect()
}

#[test]
fn transact_tells_every_account_a_transaction_was_applied_as() {
    // One action as each of the first `count` accounts, in their order
    let nothing = |i: usize| {
        action(
            &sender_name(i),
            "transact",
            "setWork",
            psio::to_pssz(&(false,)),
        )
    };
    let senders = |count: usize| -> Vec<AccountNumber> {
        (0..count).map(|i| account(&sender_name(i))).collect()
    };
    let id_of = |trx: &SignedTransaction| psibase::sha256(trx.transaction.bytes());
    // Transactions of 3, 64, 65 and 130 senders, applied in this block
    let every_sender_is_told = |bc: &Rc<BlockContext>, tapos: &Tapos, place: &str| {
        let mut told_so_far = applied_events(bc).len();
        for count in [3usize, 64, 65, 130] {
            let mut actions: Vec<Action> = (0..count).map(nothing).collect();
            // (one of them twice: it is told once)
            actions.push(nothing(0));
            let trx = signed(tapos.clone(), actions);
            let id = id_of(&trx);
            let (_, result) = bc.push_transaction(trx, true, true);
            if let Err(e) = result {
                panic!("{place}, {count} senders: {}", e.what());
            }
            let applied = applied_events(bc).split_off(told_so_far);
            told_so_far += applied.len();
            let mut told = Vec::new();
            for (event_id, audience) in &applied {
                assert_eq!(*event_id, id, "{place}, {count} senders");
                assert!(
                    !audience.is_empty() && audience.len() <= 64,
                    "{place}, {count} senders: an event names {}",
                    audience.len()
                );
                told.extend(audience.iter().copied());
            }
            // Every sender in exactly one event, none twice, none left out
            assert!(
                told == senders(count),
                "{place}, {count} senders: {} were told in {} event(s)",
                told.len(),
                applied.len()
            );
            assert_eq!(
                applied.len(),
                count.div_ceil(64),
                "{place}, {count} senders"
            );
        }
    };
    // IN THE BOOT, before finishBoot: no authority is checked there, so
    // the transactions are transact's alone.
    let boot = Tapos {
        expiration: TimePointSec::from_ticks(3),
        ..Default::default()
    };
    let mut chain = Chain::with_transact("applied", transact_wasm(), true, |bc| {
        every_sender_is_told(bc, &boot, "in the boot");
        let told_so_far = applied_events(bc).len();

        // A transaction that fails is in no block: nobody is told
        let mut actions: Vec<Action> = (0..65).map(nothing).collect();
        actions.push(action(
            &sender_name(0),
            "no-such-svc",
            "nothing",
            Vec::new(),
        ));
        push(bc, boot.clone(), actions).unwrap_err();
        assert_eq!(applied_events(bc).len(), told_so_far);
        // (the senders' accounts, for the blocks after the boot)
        let mut actions = vec![action("accounts", "accounts", "init", Vec::new())];
        actions.extend(new_senders(0..130));
        actions.push(action("transact", "transact", "finishBoot", Vec::new()));
        push(bc, boot.clone(), actions).unwrap();
    });

    // A trial run (execTrx, as r-transact runs what is pushed to a node)
    // names a block, so it is of a block after the boot
    let bc = chain.block();
    bc.call_start_block().unwrap();
    assert_eq!(applied_events(&bc), Vec::new());
    let trx = signed(tapos_of(&chain, 5), (0..3).map(nothing).collect());
    {
        let tc = TransactionContext::new(
            &bc,
            Rc::new(SignedTransaction::default()),
            DbMode::speculative(),
        );
        let session = bc.db.start_write(chain.writer.clone()).unwrap();
        let result = tc.exec_non_trx_action(
            0,
            Action {
                sender: AccountNumber::default(),
                service: psibase::TRANSACTION_SERVICE,
                method: MethodNumber::from("execTrx"),
                rawData: psio::to_pssz(&(trx.transaction.clone(), true)).into(),
            },
        );
        result.map_err(|e| e.what()).expect("the trial passes");
        tc.set_failed();
        drop(session);
    }
    assert_eq!(applied_events(&bc), Vec::new());
    // (and applied, it is announced: the trial above was of this one)
    let id = id_of(&trx);
    let (_, result) = bc.push_transaction(trx, true, true);
    result.map_err(|e| e.what()).unwrap();
    assert_eq!(applied_events(&bc), vec![(id, senders(3))]);

    // IN AN ORDINARY BLOCK, where transact asks every sender's auth
    // service: the same transactions are announced in the same way
    every_sender_is_told(&bc, &tapos_of(&chain, 6), "after the boot");
    chain.finish(bc);
}

// A TRANSACTION OF MANY ACTIONS IN AN ORDINARY BLOCK
// (gofractally/psibase#2725). After the boot transact asks `accounts` for
// the auth service of every action's sender, and each of those calls opens
// the account table through `db`. The number of actions a transaction may
// have is not bounded by the 62 handles of its own a service has: the C++
// services run 130, and so do these.
#[test]
fn a_transaction_of_130_senders_is_applied_in_a_block_after_the_boot() {
    const SENDERS: usize = 130;
    let boot = Tapos {
        expiration: TimePointSec::from_ticks(3),
        ..Default::default()
    };
    let mut chain = Chain::with_transact("many-actions", transact_wasm(), true, |bc| {
        // The accounts, ten to a transaction
        let mut actions = vec![action("accounts", "accounts", "init", Vec::new())];
        for first in (0..SENDERS).step_by(10) {
            actions.extend(new_senders(first..first + 10));
            push(bc, boot.clone(), std::mem::take(&mut actions)).unwrap();
        }
        let finish = action("transact", "transact", "finishBoot", Vec::new());
        push(bc, boot.clone(), vec![finish]).unwrap();
    });

    let bc = chain.block();
    bc.call_start_block().unwrap();
    // Each account asks, as itself, for its own auth service
    let actions: Vec<Action> = (0..SENDERS)
        .map(|i| {
            let name = sender_name(i);
            action(
                &name,
                "accounts",
                "getAuthOf",
                psio::to_pssz(&(account(&name),)),
            )
        })
        .collect();
    let answers = push(&bc, tapos_of(&chain, 5), actions)
        .unwrap_or_else(|e| panic!("{SENDERS} senders after the boot: {e}"));
    assert!(
        answers == vec![psio::to_pssz(&account("auth-any")); SENDERS],
        "{answers:?}"
    );
    chain.finish(bc);
}

// ---------------------------------------------------------------------
// setcode: an account's further code entries (gofractally/psibase#3374).
// The row of native table 34 beside the account's code row, one entry a
// kind, written with `setEntry` by the account itself or by whoever the
// account gave its consent to (`authEntry`), for exactly one write.

const ENTRY_KIND_ZERO: &str = "kind 0 is the account's own program, which is set with setCode";
const ENTRY_NO_ACCOUNT: &str =
    "an account whose primary is 0 is no account: it has no code entries";
// Account 0 (the empty name is its name) and numbers whose primary is 0. A
// number that has no name is written `#`, its primary in 13 letters, and
// its last byte.
const NO_ACCOUNTS: [&str; 4] = [
    "",
    "#aaaaaaaaaaaaa+1",
    "#aaaaaaaaaaaaa+7",
    "#aaaaaaaaaaaaa+255",
];
// 256, the first primary that is not 0. No name is its spelling, so no
// account has this number: the tests run an action with it by itself.
const NUMBER_256: &str = "#aaaaaaaaaaaia";
const ENTRY_NOT_AUTHORISED: &str = "sender must match the account, or the account must have authorised this entry, with this kind and hash, (authEntry) in this transaction";
const ENTRY_AUTH_BY: &str =
    "only the account itself, or the primary account of a sub-account, may authorise its code entries";

type Entry = (u8, psibase::Checksum256);
type EntryEvent = (AccountNumber, u8, psibase::Checksum256);

/// The arguments of `setEntry` and of `authEntry`
fn entry(name: &str, kind: u8, hash: psibase::Checksum256) -> Vec<u8> {
    psio::to_pssz(&(account(name), kind, hash))
}

/// The entries of an account as the chain holds them: `None` where the
/// account has no row. What is there is in canonical form, by the one
/// check the node and the service make.
fn entries_of(chain: &Chain, name: &str) -> Option<Vec<Entry>> {
    let key = psio::to_key(&psibase::code_entries_key(account(name)));
    let row = chain.block().db.kv_get_raw(DbId::Native, &key).unwrap()?;
    let row = psibase::CodeEntriesRow::canonical(&key, &row).expect("a row in canonical form");
    assert_eq!(row.account, account(name));
    Some(row.entries.into_iter().map(|e| (e.kind, e.hash)).collect())
}

/// setcode's public events of changed entries in the block so far, in
/// order: the account, the kind, and the hash the entry has from there on
/// (all zeros: the entry was removed).
fn entry_events(bc: &BlockContext) -> Vec<EntryEvent> {
    bc.events
        .borrow()
        .iter()
        // (a UI event: kind 0)
        .filter(|e| e.service == account("setcode") && e.kind == 0)
        .filter_map(|e| {
            let event = psibase::unpack_event(&e.event).expect("an event the node takes");
            // (the second of the service's UI events; the first is the one
            // of a change of code)
            if event.r#type & ((1 << 56) - 1) != 2 {
                return None;
            }
            assert_eq!(event.readers, None, "the event is public");
            let said: EntryEvent = psio::from_pssz(&event.data).unwrap();
            // its bytes: the size of the record's fixed part, the account
            // (least significant byte first), the kind, the hash
            let mut bytes = vec![41u8];
            bytes.extend_from_slice(&said.0.value.to_le_bytes());
            bytes.push(said.1);
            bytes.extend_from_slice(&said.2);
            assert_eq!(event.data, bytes);
            Some(said)
        })
        .collect()
}

/// What one action of setcode did, by itself in a block.
struct EntryAct {
    answer: Result<Vec<u8>, String>,
    /// What its writes were counted as, for storage
    usage: psibase::StorageUsage,
    /// The events of changed entries it left in the block
    changed: Vec<EntryEvent>,
}

fn entry_act(
    chain: &mut Chain,
    mode: DbMode,
    sender: &str,
    method: &str,
    args: Vec<u8>,
) -> EntryAct {
    let bc = chain.block();
    let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), mode);
    let session = bc.db.start_write(chain.writer.clone()).unwrap();
    let result = tc.exec_non_trx_action(0, action(sender, "setcode", method, args));
    let usage = tc.storage_usage.get();
    let trace = tc.take_trace();
    let (answer, changed) = match result {
        Ok(()) => {
            session.commit().unwrap();
            (
                Ok(trace.action_traces[0].raw_retval.clone().into()),
                entry_events(&bc),
            )
        }
        Err(e) => {
            tc.set_failed();
            drop(session);
            (Err(e.what()), Vec::new())
        }
    };
    drop(tc);
    chain.finish(bc);
    EntryAct {
        answer,
        usage,
        changed,
    }
}

/// `setEntry` run by itself in a block of its own, outside any
/// transaction, where the chain's state can be written as a transaction's
/// actions write it
fn set_entry(
    chain: &mut Chain,
    sender: &str,
    name: &str,
    kind: u8,
    hash: psibase::Checksum256,
) -> EntryAct {
    let args = entry(name, kind, hash);
    entry_act(chain, DbMode::transaction(), sender, "setEntry", args)
}

const NOT_COUNTED: psibase::StorageUsage = psibase::StorageUsage {
    objectiveAdded: 0,
    objectiveRemoved: 0,
    writeOnlyAdded: 0,
    writeOnlyRemoved: 0,
};

/// What a row of code entries with `n` entries is counted as: its key is
/// 11 bytes (the table, the index, the account) and its value 16 bytes and
/// 38 an entry.
fn entries_cost(n: u64) -> u64 {
    if n == 0 {
        0
    } else {
        psibase::storage_cost(11, 16 + 38 * n)
    }
}

/// What a write is counted as that leaves `after` entries where there
/// were `before`: the difference, added or removed.
fn counted_from(before: u64, after: u64) -> psibase::StorageUsage {
    let (old, new) = (entries_cost(before), entries_cost(after));
    psibase::StorageUsage {
        objectiveAdded: new.saturating_sub(old),
        objectiveRemoved: old.saturating_sub(new),
        ..NOT_COUNTED
    }
}

/// An account sets an entry, sets more, changes one and removes them. The
/// row holds one entry a kind, kinds rising, whatever order they were set
/// in; the last entry removed, the account has no row. Each write that
/// changes the row is counted for storage by what the row grew or shrank,
/// and says so in one public event.
#[test]
fn setcode_an_account_sets_changes_and_removes_its_code_entries() {
    let mut chain = Chain::new("setcode-entries");
    let (h1, h2, h3, h4) = ([0x11u8; 32], [0x22u8; 32], [0x33u8; 32], [0x44u8; 32]);
    let alice = account("alice");
    let site = psibase::SITE_KIND;
    assert_eq!(site, 1);
    assert!(entries_cost(1) < entries_cost(2) && entries_cost(2) < entries_cost(3));
    assert_eq!(entries_of(&chain, "alice"), None, "no account has entries");

    // the first entry: the row
    let did = set_entry(&mut chain, "alice", "alice", site, h1);
    assert_eq!(did.answer, Ok(Vec::new()));
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h1)]));
    assert_eq!(did.usage, counted_from(0, 1));
    assert_eq!(did.changed, vec![(alice, site, h1)]);
    // a second, of a higher kind, and a third between the two
    let did = set_entry(&mut chain, "alice", "alice", 7, h2);
    assert_eq!(did.answer, Ok(Vec::new()));
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h1), (7, h2)]));
    assert_eq!(did.usage, counted_from(1, 2));
    assert_eq!(did.changed, vec![(alice, 7, h2)]);
    let did = set_entry(&mut chain, "alice", "alice", 3, h3);
    assert_eq!(did.answer, Ok(Vec::new()));
    assert_eq!(
        entries_of(&chain, "alice"),
        Some(vec![(site, h1), (3, h3), (7, h2)])
    );
    assert_eq!(did.usage, counted_from(2, 3));
    assert_eq!(did.changed, vec![(alice, 3, h3)]);
    // an entry changed: the row is as long as it was. (Two kinds may name
    // the same hash.)
    let did = set_entry(&mut chain, "alice", "alice", site, h2);
    assert_eq!(did.answer, Ok(Vec::new()));
    assert_eq!(
        entries_of(&chain, "alice"),
        Some(vec![(site, h2), (3, h3), (7, h2)])
    );
    assert_eq!(did.usage, NOT_COUNTED);
    assert_eq!(did.changed, vec![(alice, site, h2)]);
    let did = set_entry(&mut chain, "alice", "alice", 255, h4);
    assert_eq!(did.answer, Ok(Vec::new()));
    assert_eq!(
        entries_of(&chain, "alice"),
        Some(vec![(site, h2), (3, h3), (7, h2), (255, h4)])
    );
    assert_eq!(did.usage, counted_from(3, 4));

    // another account's entries are another row
    let did = set_entry(&mut chain, "bob", "bob", 3, h1);
    assert_eq!(did.answer, Ok(Vec::new()));
    assert_eq!(entries_of(&chain, "bob"), Some(vec![(3, h1)]));
    assert_eq!(did.usage, counted_from(0, 1));
    assert_eq!(did.changed, vec![(account("bob"), 3, h1)]);
    assert_eq!(
        entries_of(&chain, "alice"),
        Some(vec![(site, h2), (3, h3), (7, h2), (255, h4)])
    );

    // THE HASH OF ALL ZEROS REMOVES the entry of that kind: from the
    // middle, from the end, from the start
    let zero = [0u8; 32];
    let did = set_entry(&mut chain, "alice", "alice", 3, zero);
    assert_eq!(did.answer, Ok(Vec::new()));
    assert_eq!(
        entries_of(&chain, "alice"),
        Some(vec![(site, h2), (7, h2), (255, h4)])
    );
    assert_eq!(did.usage, counted_from(4, 3));
    assert_eq!(did.changed, vec![(alice, 3, zero)]);
    let did = set_entry(&mut chain, "alice", "alice", 255, zero);
    assert_eq!(did.answer, Ok(Vec::new()));
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h2), (7, h2)]));
    assert_eq!(did.usage, counted_from(3, 2));
    let did = set_entry(&mut chain, "alice", "alice", site, zero);
    assert_eq!(did.answer, Ok(Vec::new()));
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(7, h2)]));
    assert_eq!(did.usage, counted_from(2, 1));
    assert_eq!(did.changed, vec![(alice, site, zero)]);
    // the last entry removed: no row
    let did = set_entry(&mut chain, "alice", "alice", 7, zero);
    assert_eq!(did.answer, Ok(Vec::new()));
    assert_eq!(entries_of(&chain, "alice"), None);
    assert_eq!(did.usage, counted_from(1, 0));
    assert_eq!(did.changed, vec![(alice, 7, zero)]);
    assert_eq!(entries_of(&chain, "bob"), Some(vec![(3, h1)]));
    // and set again after
    let did = set_entry(&mut chain, "alice", "alice", site, h3);
    assert_eq!(did.answer, Ok(Vec::new()));
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h3)]));
    assert_eq!(did.usage, counted_from(0, 1));

    // KIND 0 IS NO ENTRY'S: it is refused, to set and to remove
    for hash in [h1, zero] {
        let did = set_entry(&mut chain, "alice", "alice", 0, hash);
        refused_by("setcode", did.answer, ENTRY_KIND_ZERO);
    }
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h3)]));
    // The entries are not the code row: the account has no code.
    assert!(code_of(&chain, "alice").is_none());
}

/// A WRITE THAT LEAVES THE ROW AS IT IS DOES NOTHING: the same hash set
/// again, or the removal of an entry the account does not have. Nothing
/// is put and nothing removed, so it is done even where the chain's state
/// cannot be written (a query), where a write that changes the row is
/// refused; and no event says an entry changed.
#[test]
fn setcode_a_write_that_leaves_the_entries_as_they_are_writes_nothing() {
    let mut chain = Chain::new("setcode-entries-same");
    let (h1, h2) = ([0x11u8; 32], [0x22u8; 32]);
    let zero = [0u8; 32];
    let site = psibase::SITE_KIND;
    let did = set_entry(&mut chain, "alice", "alice", site, h1);
    assert_eq!(did.answer, Ok(Vec::new()));
    let key = psio::to_key(&psibase::code_entries_key(account("alice")));
    let stored = |chain: &Chain| -> Option<Vec<u8>> {
        let row = chain.block().db.kv_get_raw(DbId::Native, &key).unwrap();
        row.map(|row| row.to_vec())
    };
    let row = stored(&chain).expect("alice's row");

    // where the state can be written
    for (kind, hash) in [(site, h1), (2, zero), (255, zero)] {
        let did = set_entry(&mut chain, "alice", "alice", kind, hash);
        assert_eq!(did.answer, Ok(Vec::new()));
        assert_eq!(did.usage, NOT_COUNTED);
        assert_eq!(did.changed, Vec::new(), "nothing changed, nothing is said");
        assert_eq!(stored(&chain), Some(row.clone()));
    }
    // an account with no row: the removal of an entry leaves it without
    let did = set_entry(&mut chain, "bob", "bob", site, zero);
    assert_eq!(did.answer, Ok(Vec::new()));
    assert_eq!((did.usage, did.changed), (NOT_COUNTED, Vec::new()));
    assert_eq!(entries_of(&chain, "bob"), None);

    // WHERE THE STATE CANNOT BE WRITTEN: the same three are done, and the
    // writes that would change the row are refused by the node.
    let query = |chain: &mut Chain, name: &str, kind: u8, hash: psibase::Checksum256| {
        entry_act(
            chain,
            DbMode::rpc(),
            name,
            "setEntry",
            entry(name, kind, hash),
        )
    };
    for (kind, hash) in [(site, h1), (2, zero), (255, zero)] {
        let did = query(&mut chain, "alice", kind, hash);
        assert_eq!(did.answer, Ok(Vec::new()), "kind {kind}");
        assert_eq!(did.changed, Vec::new());
    }
    assert_eq!(query(&mut chain, "bob", site, zero).answer, Ok(Vec::new()));
    const NOT_WRITTEN_THERE: &str = "database cannot be written in subjective context";
    for (kind, hash) in [(site, h2), (site, zero), (2, h2)] {
        let did = query(&mut chain, "alice", kind, hash);
        refused_by("the node", did.answer, NOT_WRITTEN_THERE);
    }
    let did = query(&mut chain, "bob", site, h1);
    refused_by("the node", did.answer, NOT_WRITTEN_THERE);
    assert_eq!(stored(&chain), Some(row));
    assert_eq!(entries_of(&chain, "bob"), None);
}

/// Another account sets none of an account's entries, and removes none.
/// Who may give the consent that lets another do it is who may give it for
/// the account's code: the account itself, or the primary account of a
/// sub-account. A consent given in one run of the service is no leave in
/// another.
#[test]
fn setcode_another_account_sets_no_entry_of_an_account() {
    let mut chain = Chain::new("setcode-entries-who");
    let (h1, h2) = ([0x11u8; 32], [0x22u8; 32]);
    let zero = [0u8; 32];
    let site = psibase::SITE_KIND;
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let no = |result: Result<Vec<u8>, String>, text: &str| refused_by("setcode", result, text);

    let did = set_entry(&mut chain, "bob", "alice", site, h1);
    no(did.answer, ENTRY_NOT_AUTHORISED);
    assert_eq!(entries_of(&chain, "alice"), None);
    assert_eq!(
        set_entry(&mut chain, "alice", "alice", site, h1).answer,
        nothing
    );
    // not to change it, not to remove it, not to set another kind, and
    // not to set it to what it is
    for (kind, hash) in [(site, h2), (site, zero), (2, h2), (site, h1), (2, zero)] {
        let did = set_entry(&mut chain, "bob", "alice", kind, hash);
        no(did.answer, ENTRY_NOT_AUTHORISED);
        assert_eq!(did.changed, Vec::new());
        assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h1)]));
    }
    // (privileged services have no leave of their own either)
    for sender in ["setcode", "transact", "root"] {
        let did = set_entry(&mut chain, sender, "alice", site, h2);
        no(did.answer, ENTRY_NOT_AUTHORISED);
    }
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h1)]));
    // nor the primary account of a sub-account, without its consent given
    // in the transaction; the sub-account itself does
    let did = set_entry(&mut chain, "alice", "alice+1", site, h1);
    no(did.answer, ENTRY_NOT_AUTHORISED);
    assert_eq!(entries_of(&chain, "alice+1"), None);
    assert_eq!(
        set_entry(&mut chain, "alice+1", "alice+1", site, h2).answer,
        nothing
    );
    assert_eq!(entries_of(&chain, "alice+1"), Some(vec![(site, h2)]));
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h1)]));

    // WHO MAY CONSENT
    no(
        sc(&mut chain, "bob", "authEntry", entry("alice", site, h2)),
        ENTRY_AUTH_BY,
    );
    no(
        sc(&mut chain, "alice+1", "authEntry", entry("alice", site, h2)),
        ENTRY_AUTH_BY,
    );
    no(
        sc(&mut chain, "bob", "authEntry", entry("alice+1", site, h2)),
        ENTRY_AUTH_BY,
    );
    // (another sub-account of the same primary is another account)
    no(
        sc(
            &mut chain,
            "alice+2",
            "authEntry",
            entry("alice+1", site, h2),
        ),
        ENTRY_AUTH_BY,
    );
    no(
        sc(&mut chain, "setcode", "authEntry", entry("alice", site, h2)),
        ENTRY_AUTH_BY,
    );
    assert_eq!(
        sc(&mut chain, "alice", "authEntry", entry("alice", site, h2)),
        nothing
    );
    assert_eq!(
        sc(&mut chain, "alice", "authEntry", entry("alice+1", site, h1)),
        nothing
    );
    assert_eq!(
        sc(
            &mut chain,
            "alice+1",
            "authEntry",
            entry("alice+1", site, h1)
        ),
        nothing
    );
    // (to a removal too: the hash of all zeros)
    assert_eq!(
        sc(&mut chain, "alice", "authEntry", entry("alice", site, zero)),
        nothing
    );
    // there is no consent to an entry of kind 0
    no(
        sc(&mut chain, "alice", "authEntry", entry("alice", 0, h2)),
        ENTRY_KIND_ZERO,
    );
    // A consent writes nothing, and it does not outlast the run it was
    // given in: each action above ran by itself, outside any transaction,
    // and none of them left bob a leave. (That a consent does not outlast
    // its TRANSACTION is the test of the consent, below.)
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h1)]));
    for (name, hash) in [("alice", h2), ("alice", zero), ("alice+1", h1)] {
        let did = set_entry(&mut chain, "bob", name, site, hash);
        no(did.answer, ENTRY_NOT_AUTHORISED);
    }
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h1)]));
    assert_eq!(entries_of(&chain, "alice+1"), Some(vec![(site, h2)]));
}

/// AN ACCOUNT WHOSE PRIMARY IS 0 IS NO ACCOUNT AND HAS NO ENTRIES: account
/// 0, and the numbers 1 to 255, which would be its numbered accounts.
/// `setEntry` for one of them is refused before anything else is looked
/// at. Whoever sends it: account 0 is the sender of what the node runs by
/// itself, so "the sender is the account" would let such an action through
/// for account 0, and the number itself as sender for each of the others.
/// Whatever the kind and the hash, also kind 0, and also a write that
/// would change nothing. NO OTHER NUMBER: 256 is a primary.
#[test]
fn setcode_sets_no_entry_of_an_account_whose_primary_is_0() {
    let mut chain = Chain::new("setcode-entries-no-account");
    let (h1, zero) = ([0x11u8; 32], [0u8; 32]);
    let site = psibase::SITE_KIND;
    assert_eq!(NO_ACCOUNTS.map(|name| account(name).value), [0, 1, 7, 255]);
    for name in NO_ACCOUNTS {
        for sender in ["", name, "alice", "setcode"] {
            for (kind, hash) in [(site, h1), (site, zero), (0, h1), (200, zero)] {
                let did = set_entry(&mut chain, sender, name, kind, hash);
                refused_by("setcode", did.answer, ENTRY_NO_ACCOUNT);
                assert_eq!(did.changed, Vec::new(), "{name:?} by {sender:?}");
            }
        }
        let key = psio::to_key(&psibase::code_entries_key(account(name)));
        let row = chain.block().db.kv_get_raw(DbId::Native, &key).unwrap();
        assert!(row.is_none(), "{name:?} has no row");
    }
    // no other number: the write is done
    assert_eq!(account(NUMBER_256).value, 256);
    let did = set_entry(&mut chain, NUMBER_256, NUMBER_256, site, h1);
    assert_eq!(did.answer, Ok(Vec::new()));
    assert_eq!(did.changed, vec![(account(NUMBER_256), site, h1)]);
    assert_eq!(entries_of(&chain, NUMBER_256), Some(vec![(site, h1)]));
    // (and an account's own write of its entry is done on this chain)
    let did = set_entry(&mut chain, "alice", "alice", site, h1);
    assert_eq!(did.answer, Ok(Vec::new()));
}

/// NO CONSENT IS TAKEN FOR AN ACCOUNT WHOSE PRIMARY IS 0, from whoever
/// sends it. Account 0 as sender would be "the account itself" for account
/// 0 and "the account's primary" for the numbers 1 to 255, and each of
/// those numbers "the account itself" for its own. Whatever the kind and
/// the hash: refused before anything else is looked at. NO OTHER NUMBER:
/// the consent of 256 for itself is taken.
#[test]
fn setcode_takes_no_consent_for_an_account_whose_primary_is_0() {
    let mut chain = Chain::new("setcode-entries-consent-no-account");
    let (h1, zero) = ([0x11u8; 32], [0u8; 32]);
    let site = psibase::SITE_KIND;
    for name in NO_ACCOUNTS {
        for sender in ["", name, "alice", "setcode"] {
            for (kind, hash) in [(site, h1), (site, zero), (0, h1)] {
                refused_by(
                    "setcode",
                    sc(&mut chain, sender, "authEntry", entry(name, kind, hash)),
                    ENTRY_NO_ACCOUNT,
                );
            }
        }
    }
    assert_eq!(
        sc(
            &mut chain,
            NUMBER_256,
            "authEntry",
            entry(NUMBER_256, site, h1)
        ),
        Ok(Vec::new())
    );
    // (and an account's own consent is taken on this chain)
    assert_eq!(
        sc(&mut chain, "alice", "authEntry", entry("alice", site, h1)),
        Ok(Vec::new())
    );
}

/// THE NUMBERS OF THE TWO ACTIONS, as an action of a transaction carries
/// them (`MethodNumber::from_name`, the one function that makes a number of
/// a name), and that no two actions of setcode have one number: the
/// service finds an action by its number alone. The list is written here
/// by hand. What ties `setEntry` and `authEntry` to the module the node
/// runs is the tests of this section that call the stored module by those
/// two names: it answers no action whose number it does not have.
#[test]
fn setcodes_actions_each_have_a_number_of_their_own() {
    let names = [
        "init",
        "setCode",
        "authCode",
        "stageCode",
        "unstageCode",
        "setCodeStaged",
        "holdCode",
        "releaseCode",
        "setEntry",
        "authEntry",
        "setFlags",
        "verifySeq",
        "defaultVmVersion",
        "setDefaultVmVersion",
        "setCodeByHash",
    ];
    let numbers: std::collections::BTreeSet<u64> = names
        .iter()
        .map(|name| MethodNumber::from_name(name).value)
        .collect();
    assert_eq!(numbers.len(), names.len());
    assert_eq!(MethodNumber::from_name("setEntry").value, SET_ENTRY_NUMBER);
    assert_eq!(
        MethodNumber::from_name("authEntry").value,
        AUTH_ENTRY_NUMBER
    );
}
const SET_ENTRY_NUMBER: u64 = 7907879074058469376;
const AUTH_ENTRY_NUMBER: u64 = 3163919067425800192;

/// One transaction in a block of its own: what its actions answered, and
/// the events of changed entries it left in the block.
fn entry_trx(
    chain: &mut Chain,
    actions: Vec<Action>,
) -> (Result<Vec<Vec<u8>>, String>, Vec<EntryEvent>) {
    let bc = chain.block();
    bc.call_start_block().unwrap();
    let answer = push(&bc, tapos_of(chain, 5), actions);
    let changed = entry_events(&bc);
    chain.finish(bc);
    (answer, changed)
}

/// A chain whose transactions `transact` runs, with the accounts alice,
/// bob and carol (anybody's signature is theirs), and the services of
/// `more` beside the usual ones.
fn entries_chain(name: &str, more: Vec<(&str, u64, Vec<u8>)>) -> Chain {
    Chain::with_services(name, transact_wasm(), true, more, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        let mut actions = vec![action("accounts", "accounts", "init", Vec::new())];
        for name in ["alice", "bob", "carol"] {
            actions.push(action(
                "accounts",
                "accounts",
                "newAccount",
                psio::to_pssz(&(
                    account(name),
                    account("auth-any"),
                    NewAccountMode::RequireNew,
                )),
            ));
        }
        actions.push(action("transact", "transact", "finishBoot", Vec::new()));
        push(bc, boot, actions).unwrap();
    })
}

/// A CONSENT LETS EXACTLY ONE WRITE THROUGH: the write of that account's
/// entry of that kind to that hash, in the transaction the consent was
/// given in. It is used up by it, and it is no leave for another hash,
/// another kind or another account.
#[test]
fn setcode_a_consent_lets_exactly_that_one_write_of_an_entry_through() {
    let mut chain = entries_chain("setcode-entries-consent", Vec::new());
    let (h1, h2, h3) = ([0x11u8; 32], [0x22u8; 32], [0x33u8; 32]);
    let zero = [0u8; 32];
    let site = psibase::SITE_KIND;
    let alice = account("alice");
    let auth = |giver: &str, name: &str, kind: u8, hash: psibase::Checksum256| {
        action(giver, "setcode", "authEntry", entry(name, kind, hash))
    };
    let set = |sender: &str, name: &str, kind: u8, hash: psibase::Checksum256| {
        action(sender, "setcode", "setEntry", entry(name, kind, hash))
    };
    let no = |(answer, changed): (Result<Vec<Vec<u8>>, String>, Vec<EntryEvent>)| {
        transact_refused_by("setcode", answer, ENTRY_NOT_AUTHORISED);
        assert_eq!(changed, Vec::new(), "a transaction that fails says nothing");
    };

    // Without a consent: refused, as an action of a transaction too.
    no(entry_trx(&mut chain, vec![set("bob", "alice", site, h1)]));
    assert_eq!(entries_of(&chain, "alice"), None);

    // THE CONSENT, AND THE WRITE IT IS FOR
    let (answer, changed) = entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", site, h1),
            set("bob", "alice", site, h1),
        ],
    );
    assert_eq!(answer, Ok(Vec::new()));
    assert_eq!(changed, vec![(alice, site, h1)]);
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h1)]));

    // NO SECOND WRITE: not the same one again, and not another
    no(entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", site, h2),
            set("bob", "alice", site, h2),
            set("bob", "alice", site, h2),
        ],
    ));
    no(entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", site, h2),
            set("bob", "alice", site, h2),
            set("carol", "alice", site, h2),
        ],
    ));
    no(entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", site, h2),
            set("bob", "alice", site, h2),
            set("bob", "alice", site, h3),
        ],
    ));
    // NOT FOR ANOTHER HASH, ANOTHER KIND OR ANOTHER ACCOUNT
    no(entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", site, h2),
            set("bob", "alice", site, h3),
        ],
    ));
    no(entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", site, h2),
            set("bob", "alice", site, zero),
        ],
    ));
    no(entry_trx(
        &mut chain,
        vec![auth("alice", "alice", site, h2), set("bob", "alice", 2, h2)],
    ));
    no(entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", site, h2),
            set("bob", "carol", site, h2),
        ],
    ));
    no(entry_trx(
        &mut chain,
        vec![
            auth("carol", "carol", site, h2),
            set("bob", "alice", site, h2),
        ],
    ));
    // (every one of those failed whole: nothing of them is there)
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h1)]));
    assert_eq!(entries_of(&chain, "carol"), None);

    // NOT IN A LATER TRANSACTION
    let (answer, changed) = entry_trx(&mut chain, vec![auth("alice", "alice", site, h2)]);
    assert_eq!(answer, Ok(Vec::new()));
    assert_eq!(changed, Vec::new(), "a consent changes no entry");
    no(entry_trx(&mut chain, vec![set("bob", "alice", site, h2)]));
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h1)]));
    // NOR IN ANOTHER TRANSACTION OF THE SAME BLOCK. (The block goes on
    // after the transaction that failed: a consent and its write in one
    // transaction are done in it, and that consent too is gone with its
    // transaction.)
    let bc = chain.block();
    bc.call_start_block().unwrap();
    let tapos = tapos_of(&chain, 5);
    assert_eq!(
        push(&bc, tapos.clone(), vec![auth("alice", "alice", site, h2)]),
        Ok(Vec::new())
    );
    transact_refused_by(
        "setcode",
        push(&bc, tapos.clone(), vec![set("bob", "alice", site, h2)]),
        ENTRY_NOT_AUTHORISED,
    );
    assert_eq!(
        push(
            &bc,
            tapos.clone(),
            vec![
                auth("alice", "alice", 2, h2),
                auth("alice", "alice", 2, h3),
                set("bob", "alice", 2, h2)
            ]
        ),
        Ok(Vec::new())
    );
    transact_refused_by(
        "setcode",
        push(&bc, tapos, vec![set("bob", "alice", 2, h3)]),
        ENTRY_NOT_AUTHORISED,
    );
    assert_eq!(entry_events(&bc), vec![(alice, 2, h2)]);
    chain.finish(bc);
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h1), (2, h2)]));

    // TWO CONSENTS, TWO WRITES, in either order; the account's own write
    // between them needs none and uses none up
    let (answer, changed) = entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", site, h2),
            auth("alice", "alice", 2, h3),
            set("alice", "alice", 9, h1),
            set("carol", "alice", 2, h3),
            set("bob", "alice", site, h2),
        ],
    );
    assert_eq!(answer, Ok(Vec::new()));
    assert_eq!(
        changed,
        vec![(alice, 9, h1), (alice, 2, h3), (alice, site, h2)]
    );
    assert_eq!(
        entries_of(&chain, "alice"),
        Some(vec![(site, h2), (2, h3), (9, h1)])
    );
    // the same consent given twice is two: one for each write. (The
    // second write changes nothing, and still needs its own.)
    let (answer, changed) = entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", site, h3),
            auth("alice", "alice", site, h3),
            set("bob", "alice", site, h3),
            set("bob", "alice", site, h3),
        ],
    );
    assert_eq!(answer, Ok(Vec::new()));
    assert_eq!(changed, vec![(alice, site, h3)]);
    // A WRITE THAT CHANGES NOTHING USES ITS CONSENT UP ALL THE SAME. The
    // entry is at h3. Bob's write of h3 changes nothing and has the
    // consent; alice then sets h1; bob's second write of h3 would now
    // change the entry, and there is no consent left for it.
    no(entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", site, h3),
            set("bob", "alice", site, h3),
            set("alice", "alice", site, h1),
            set("bob", "alice", site, h3),
        ],
    ));
    // (without the write that changed nothing, the consent is there for
    // the last one)
    let (answer, changed) = entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", site, h3),
            set("alice", "alice", site, h1),
            set("bob", "alice", site, h3),
        ],
    );
    assert_eq!(answer, Ok(Vec::new()));
    assert_eq!(changed, vec![(alice, site, h1), (alice, site, h3)]);
    // The same of a removal that removes nothing: alice has no entry of
    // kind 5 until she sets one.
    no(entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", 5, zero),
            set("bob", "alice", 5, zero),
            set("alice", "alice", 5, h1),
            set("bob", "alice", 5, zero),
        ],
    ));
    let (answer, changed) = entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", 5, zero),
            set("alice", "alice", 5, h1),
            set("bob", "alice", 5, zero),
        ],
    );
    assert_eq!(answer, Ok(Vec::new()));
    assert_eq!(changed, vec![(alice, 5, h1), (alice, 5, zero)]);
    assert_eq!(
        entries_of(&chain, "alice"),
        Some(vec![(site, h3), (2, h3), (9, h1)])
    );
    // THE ACCOUNT'S OWN WRITE USES NO CONSENT UP, not even the write the
    // consent is for: the account needs none. A consent is used up only
    // by a matching write whose sender is not the account, and until then
    // it stands to the end of its transaction. Alice consents to h1 and
    // sets h1 herself, then h2; bob's write of h1 still has the consent.
    let (answer, changed) = entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", site, h1),
            set("alice", "alice", site, h1),
            set("alice", "alice", site, h2),
            set("bob", "alice", site, h1),
        ],
    );
    assert_eq!(answer, Ok(Vec::new()));
    assert_eq!(
        changed,
        vec![(alice, site, h1), (alice, site, h2), (alice, site, h1)]
    );
    assert_eq!(
        entries_of(&chain, "alice"),
        Some(vec![(site, h1), (2, h3), (9, h1)])
    );
    // (it was one consent: bob's write used it up, and carol has none)
    no(entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", site, h2),
            set("alice", "alice", site, h2),
            set("bob", "alice", site, h2),
            set("carol", "alice", site, h2),
        ],
    ));
    let (answer, _) = entry_trx(&mut chain, vec![set("alice", "alice", site, h3)]);
    assert_eq!(answer, Ok(Vec::new()));

    // A CONSENT TO A REMOVAL is for the removal
    let (answer, changed) = entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", 2, zero),
            set("bob", "alice", 2, zero),
        ],
    );
    assert_eq!(answer, Ok(Vec::new()));
    assert_eq!(changed, vec![(alice, 2, zero)]);
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h3), (9, h1)]));

    // THE PRIMARY ACCOUNT CONSENTS FOR ITS SUB-ACCOUNT
    let (answer, changed) = entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice+1", site, h1),
            set("bob", "alice+1", site, h1),
        ],
    );
    assert_eq!(answer, Ok(Vec::new()));
    assert_eq!(changed, vec![(account("alice+1"), site, h1)]);
    assert_eq!(entries_of(&chain, "alice+1"), Some(vec![(site, h1)]));
    // (and that consent was for the sub-account, not for the primary)
    no(entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice+1", site, h2),
            set("bob", "alice", site, h2),
        ],
    ));
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h3), (9, h1)]));
}

/// A SERVICE'S WRITE OF AN ENTRY IS THAT SERVICE'S OWN, whoever called it.
/// A service that another account called needs the consent of the entry's
/// account as anyone does and uses it up as anyone does; the consent is
/// for the write, from whatever depth it is made. The account's own call
/// through a service is that service's write too, and no consent is given
/// through a service: the service is not the account.
#[test]
fn setcode_takes_a_services_write_of_an_entry_as_that_services_own() {
    const RELAY: &str = "relay";
    let mut chain = entries_chain(
        "setcode-entries-nested",
        vec![(RELAY, 0, asks_the_same_of(RELAY, "setcode"))],
    );
    let (h1, h2, h3) = ([0x11u8; 32], [0x22u8; 32], [0x33u8; 32]);
    let site = psibase::SITE_KIND;
    let alice = account("alice");
    let auth = |giver: &str, name: &str, kind: u8, hash: psibase::Checksum256| {
        action(giver, "setcode", "authEntry", entry(name, kind, hash))
    };
    let set = |sender: &str, name: &str, kind: u8, hash: psibase::Checksum256| {
        action(sender, "setcode", "setEntry", entry(name, kind, hash))
    };
    // `who` calls the relay, which sends the same action to setcode as
    // itself
    let through = |who: &str, method: &str, name: &str, kind: u8, hash: psibase::Checksum256| {
        action(who, RELAY, method, entry(name, kind, hash))
    };
    let no = |(answer, changed): (Result<Vec<Vec<u8>>, String>, Vec<EntryEvent>), text: &str| {
        transact_refused_by("setcode", answer, text);
        assert_eq!(changed, Vec::new(), "a transaction that fails says nothing");
    };

    // WITHOUT THE ACCOUNT'S CONSENT the relay writes nothing of it, whoever
    // called the relay: somebody else, or the account itself.
    for who in ["bob", "alice"] {
        no(
            entry_trx(
                &mut chain,
                vec![through(who, "setEntry", "alice", site, h1)],
            ),
            ENTRY_NOT_AUTHORISED,
        );
    }
    assert_eq!(entries_of(&chain, "alice"), None);
    // WITH IT, the relay's write is the one the consent was for
    let (answer, changed) = entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", site, h1),
            through("bob", "setEntry", "alice", site, h1),
        ],
    );
    assert_eq!(answer, Ok(Vec::new()));
    assert_eq!(changed, vec![(alice, site, h1)]);
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h1)]));
    // and it is used up by it: it is not there for the write of whoever
    // called the relay, nor for the relay's second; and the consent a
    // write from the transaction's own action used is not there for the
    // relay's
    for second in [
        set("bob", "alice", site, h2),
        through("bob", "setEntry", "alice", site, h2),
        through("carol", "setEntry", "alice", site, h2),
    ] {
        no(
            entry_trx(
                &mut chain,
                vec![
                    auth("alice", "alice", site, h2),
                    through("bob", "setEntry", "alice", site, h2),
                    second,
                ],
            ),
            ENTRY_NOT_AUTHORISED,
        );
    }
    no(
        entry_trx(
            &mut chain,
            vec![
                auth("alice", "alice", site, h2),
                set("bob", "alice", site, h2),
                through("bob", "setEntry", "alice", site, h2),
            ],
        ),
        ENTRY_NOT_AUTHORISED,
    );
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h1)]));
    // THE ACCOUNT'S OWN CALL THROUGH THE RELAY is the relay's write: done
    // with the account's consent (refused without, above)
    let (answer, changed) = entry_trx(
        &mut chain,
        vec![
            auth("alice", "alice", site, h2),
            through("alice", "setEntry", "alice", site, h2),
        ],
    );
    assert_eq!(answer, Ok(Vec::new()));
    assert_eq!(changed, vec![(alice, site, h2)]);

    // NO CONSENT IS GIVEN THROUGH A SERVICE: what the relay sends is the
    // relay's, and the relay is not the account
    no(
        entry_trx(
            &mut chain,
            vec![through("alice", "authEntry", "alice", site, h3)],
        ),
        ENTRY_AUTH_BY,
    );
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h2)]));

    // THE RELAY'S OWN ENTRIES are the relay's to set and its consent its
    // own to give. (A service that passes on whatever it is called with
    // lets anyone do both: that is its own affair.)
    let relay = account(RELAY);
    let (answer, changed) = entry_trx(
        &mut chain,
        vec![through("bob", "setEntry", RELAY, site, h3)],
    );
    assert_eq!(answer, Ok(Vec::new()));
    assert_eq!(changed, vec![(relay, site, h3)]);
    no(
        entry_trx(&mut chain, vec![set("bob", RELAY, 7, h1)]),
        ENTRY_NOT_AUTHORISED,
    );
    let (answer, changed) = entry_trx(
        &mut chain,
        vec![
            through("carol", "authEntry", RELAY, 7, h1),
            set("bob", RELAY, 7, h1),
        ],
    );
    assert_eq!(answer, Ok(Vec::new()));
    assert_eq!(changed, vec![(relay, 7, h1)]);
    assert_eq!(entries_of(&chain, RELAY), Some(vec![(site, h3), (7, h1)]));
    assert_eq!(entries_of(&chain, "alice"), Some(vec![(site, h2)]));
}

/// AN ACCOUNT HAS AT MOST ONE ENTRY OF EACH OF THE 255 KINDS, and the row
/// that holds them all is the longest a row may be. The entries are set
/// through the service one by one, in an order that is not the kinds'.
/// There is no 256th to set: a kind is one byte, kind 0 is refused, and a
/// write of any other kind changes the entry that is there.
#[test]
fn setcode_writes_a_row_of_every_kind_and_no_entry_more() {
    let mut chain = Chain::new("setcode-entries-full");
    let alice = account("alice");
    let of = |kind: u8, rest: u8| -> psibase::Checksum256 {
        let mut hash = [rest; 32];
        hash[0] = kind;
        hash
    };
    // the even kinds rising, then the odd ones falling
    let order: Vec<u8> = (1..=255u8)
        .filter(|kind| kind % 2 == 0)
        .chain((1..=255u8).rev().filter(|kind| kind % 2 == 1))
        .collect();
    assert_eq!(order.len(), 255);
    for (had, kind) in order.iter().enumerate() {
        let had = had as u64;
        let did = set_entry(&mut chain, "alice", "alice", *kind, of(*kind, 1));
        assert_eq!(did.answer, Ok(Vec::new()), "kind {kind}");
        assert_eq!(did.usage, counted_from(had, had + 1), "kind {kind}");
        assert_eq!(did.changed, vec![(alice, *kind, of(*kind, 1))]);
    }
    let all = |rest: u8| -> Vec<Entry> { (1..=255u8).map(|kind| (kind, of(kind, rest))).collect() };
    assert_eq!(entries_of(&chain, "alice"), Some(all(1)));
    let key = psio::to_key(&psibase::code_entries_key(alice));
    let stored = |chain: &Chain| -> Option<usize> {
        let row = chain.block().db.kv_get_raw(DbId::Native, &key).unwrap();
        row.map(|row| row.len())
    };
    assert_eq!(psibase::CodeEntriesRow::MAX_PACKED, 9706);
    assert_eq!(stored(&chain), Some(9706), "the longest row there is");

    // NO 256TH: every kind a write can name
    for kind in 0..=255u8 {
        let did = set_entry(&mut chain, "alice", "alice", kind, of(kind, 2));
        if kind == 0 {
            refused_by("setcode", did.answer, ENTRY_KIND_ZERO);
        } else {
            assert_eq!(did.answer, Ok(Vec::new()), "kind {kind}");
            assert_eq!(did.usage, NOT_COUNTED, "kind {kind}: an entry changed");
        }
        assert_eq!(stored(&chain), Some(9706), "kind {kind}");
    }
    assert_eq!(entries_of(&chain, "alice"), Some(all(2)));
    // the full row is shortened and filled again as any other
    let did = set_entry(&mut chain, "alice", "alice", 128, [0u8; 32]);
    assert_eq!(did.answer, Ok(Vec::new()));
    assert_eq!(did.usage, counted_from(255, 254));
    assert_eq!(stored(&chain), Some(9706 - 38));
    let did = set_entry(&mut chain, "alice", "alice", 128, of(128, 2));
    assert_eq!(did.answer, Ok(Vec::new()));
    assert_eq!(did.usage, counted_from(254, 255));
    assert_eq!(entries_of(&chain, "alice"), Some(all(2)));
}

/// THE SERVICE BUILDS ON NO ROW THAT IS NOT IN CANONICAL FORM. No put of a
/// service and no record of a state delta leaves such a row: the node
/// holds both to the form. A row put raw, as the rows of a snapshot are
/// (gofractally/psibase#3379), is held by nothing. Where an account's row
/// is not in the form, `setEntry` for that account is refused in the words
/// of the rule the row breaks, whatever the write asks for: also a write
/// that would have left a row in the form (a hash of zeros set to another),
/// also one that changes nothing. The row stays as it was.
///
/// The rows are those of the vector file (doc/consensus/vectors/
/// code-entries.json), each put raw under its key where that key is an
/// account's; a row the file calls accepted is built on.
#[test]
fn setcode_builds_on_no_row_of_entries_that_is_not_in_canonical_form() {
    let mut chain = Chain::new("setcode-entries-not-canonical");
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/code-entries.json"
    ))
    .unwrap();
    let unhex = |text: &str| -> Vec<u8> {
        (0..text.len() / 2)
            .map(|at| u8::from_str_radix(&text[2 * at..2 * at + 2], 16).unwrap())
            .collect()
    };
    // The row is written into the state of the chain's head as it stands,
    // and no block is ended on it: so a snapshot's rows come. (A raw put
    // inside a block that then ends is another thing. The end of a block
    // makes the leaf of every account whose rows the block wrote, of the
    // rows it finds; a row there that is not in the form is the node's
    // own damaged state, and the block does not end.)
    let native_put = |chain: &mut Chain, key: &[u8], value: Option<&[u8]>| {
        let database = psinode_native::db::Database::new(
            chain.system_context.shared_database.clone(),
            chain.revision.clone(),
        );
        let writing = database.start_write(chain.writer.clone()).unwrap();
        let head = database
            .kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key())
            .unwrap()
            .and_then(|status| status.head)
            .expect("the chain's head")
            .blockId;
        match value {
            Some(value) => database.kv_put_raw(DbId::Native, key, value).unwrap(),
            None => database.kv_remove_raw(DbId::Native, key).unwrap(),
        }
        chain.revision = writing.write_revision(&head).unwrap();
    };
    let stored = |chain: &Chain, key: &[u8]| -> Option<Vec<u8>> {
        let row = chain.block().db.kv_get_raw(DbId::Native, key).unwrap();
        row.map(|row| row.to_vec())
    };
    let (new, zero) = ([0x5au8; 32], [0u8; 32]);
    let site = psibase::SITE_KIND;
    let mut built_on = 0;
    let mut refused_for = std::collections::BTreeMap::<String, usize>::new();
    for case in file["rows"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let key = unhex(case["key"].as_str().unwrap());
        let value = unhex(case["value"].as_str().unwrap());
        // (a row of the file under a key that is no account's key of this
        // table is no account's row: the service reads none there)
        let Some(who) = ["alice", "bob"]
            .into_iter()
            .find(|who| key == psio::to_key(&psibase::code_entries_key(account(who))))
        else {
            continue;
        };
        native_put(&mut chain, &key, Some(&value));
        assert_eq!(stored(&chain, &key), Some(value.clone()), "{name}");
        let accepted = match case["outcome"].as_str().unwrap() {
            "accepted" => true,
            "refused" => false,
            other => panic!("{name}: the outcome {other:?}"),
        };
        // a first entry or a changed one, a removal, another kind, and
        // the removal of what may not be there
        for (kind, hash) in [(site, new), (site, zero), (200, new), (200, zero)] {
            let did = set_entry(&mut chain, who, who, kind, hash);
            if accepted {
                assert_eq!(did.answer, Ok(Vec::new()), "{name}: kind {kind}");
            } else {
                // (the file's words for the rule the row breaks)
                let why = case["why"].as_str().unwrap();
                assert_eq!(did.answer, Err(why.to_string()), "{name}: kind {kind}");
                assert_eq!(did.changed, Vec::new(), "{name}: kind {kind}");
                assert_eq!(stored(&chain, &key), Some(value.clone()), "{name}");
                *refused_for.entry(why.to_string()).or_default() += 1;
            }
        }
        built_on += usize::from(accepted);
        native_put(&mut chain, &key, None);
        assert_eq!(stored(&chain, &key), None, "{name}");
    }
    // (that the file's rows were tried: rows of every rule, and rows in
    // the form)
    assert!(built_on >= 7, "{built_on} rows in the form");
    // (but the rule of the account: a row of an account whose primary is 0
    // stands under no account's key, and the service refuses such an
    // account before it reads a row)
    let rules: Vec<&str> = file["refusals"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(name, _)| *name != "noAccount")
        .map(|(_, words)| words.as_str().unwrap())
        .collect();
    assert_eq!(rules.len(), 6);
    for rule in rules {
        assert!(
            refused_for.get(rule).is_some_and(|tried| *tried >= 4),
            "no row of the file breaks the rule {rule:?} under an account's key: {refused_for:?}"
        );
    }
}

// ---------------------------------------------------------------------
// The verify services: the claims and proofs they accept and refuse, with
// the texts of the C++ services (packages/psibase_tests/test/
// test_verifier_keys.cpp has the same cases).

const K1_ALGORITHM: &[u8] = &[
    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04,
    0x00, 0x0a,
];
const R1_ALGORITHM: &[u8] = &[
    0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48,
    0xce, 0x3d, 0x03, 0x01, 0x07,
];

fn spki(algorithm: &[u8], point: &[u8]) -> Vec<u8> {
    let mut key = vec![0x30, (algorithm.len() + 3 + point.len()) as u8];
    key.extend_from_slice(algorithm);
    key.extend_from_slice(&[0x03, (point.len() + 1) as u8, 0x00]);
    key.extend_from_slice(point);
    key
}

struct Curve {
    service: &'static str,
    algorithm: &'static [u8],
    other_algorithm: &'static [u8],
    /// The key's point, uncompressed and compressed
    points: [Vec<u8>; 2],
    /// r || s over `HASH`, low S, and the same with n - s
    signature: Vec<u8>,
    high_s: Vec<u8>,
    /// The field prime
    prime: [u8; 32],
}

const HASH: [u8; 32] = [0x5a; 32];

fn k1() -> Curve {
    use k256::ecdsa::signature::hazmat::PrehashSigner;
    use k256::ecdsa::{Signature, SigningKey};
    let key = SigningKey::from_slice(&[7u8; 32]).unwrap();
    let signature: Signature = key.sign_prehash(&HASH).unwrap();
    let signature = signature.normalize_s().unwrap_or(signature);
    let high = Signature::from_scalars(signature.r(), -*signature.s()).unwrap();
    let mut prime = [0xff; 32];
    prime[27] = 0xfe;
    prime[28..].copy_from_slice(&[0xff, 0xff, 0xfc, 0x2f]);
    Curve {
        service: "verify-k1",
        algorithm: K1_ALGORITHM,
        other_algorithm: R1_ALGORITHM,
        points: [
            key.verifying_key()
                .to_encoded_point(false)
                .as_bytes()
                .to_vec(),
            key.verifying_key()
                .to_encoded_point(true)
                .as_bytes()
                .to_vec(),
        ],
        signature: signature.to_bytes().to_vec(),
        high_s: high.to_bytes().to_vec(),
        prime,
    }
}

fn r1() -> Curve {
    use p256::ecdsa::signature::hazmat::PrehashSigner;
    use p256::ecdsa::{Signature, SigningKey};
    let key = SigningKey::from_slice(&[7u8; 32]).unwrap();
    let signature: Signature = key.sign_prehash(&HASH).unwrap();
    let signature = signature.normalize_s().unwrap_or(signature);
    let high = Signature::from_scalars(signature.r(), -*signature.s()).unwrap();
    let prime: [u8; 32] = [
        0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff,
    ];
    Curve {
        service: "verify-r1",
        algorithm: R1_ALGORITHM,
        other_algorithm: K1_ALGORITHM,
        points: [
            key.verifying_key()
                .to_encoded_point(false)
                .as_bytes()
                .to_vec(),
            key.verifying_key()
                .to_encoded_point(true)
                .as_bytes()
                .to_vec(),
        ],
        signature: signature.to_bytes().to_vec(),
        high_s: high.to_bytes().to_vec(),
        prime,
    }
}

#[test]
fn the_verify_services_accept_and_refuse_by_their_vectors() {
    let mut chain = Chain::with_transact(
        "verify",
        wat::parse_str(TRANSACT_WAT).unwrap(),
        true,
        |_| {},
    );
    for curve in [k1(), r1()] {
        let name = curve.service;
        // As the node runs the code a transaction's claim names: by the
        // hash of the stored code, entered by the action the library's
        // one place forms (doc/consensus/claims-build.md, 3.2, 3.3 and
        // H.5). An accepted case is the one byte 01 the code returned.
        let named = checker(if name == "verify-k1" {
            VERIFY_K1_WASM
        } else {
            VERIFY_R1_WASM
        });
        let mut verify = |hash: &[u8; 32], key: Vec<u8>, proof: &[u8]| {
            chain.act(
                DbMode::verify(),
                psibase::make_verify(
                    hash,
                    &Claim {
                        verifier: named,
                        rawData: key,
                    },
                    proof,
                ),
            )
        };
        let invalid = "signature invalid";
        let unsupported = "unsupported public key";
        let bad_key = "invalid public key";
        let uncompressed = spki(curve.algorithm, &curve.points[0]);
        let compressed = spki(curve.algorithm, &curve.points[1]);

        // Both encodings of the point
        assert_eq!(
            verify(&HASH, uncompressed.clone(), &curve.signature),
            Ok(vec![1]),
            "{name}"
        );
        assert_eq!(
            verify(&HASH, compressed.clone(), &curve.signature),
            Ok(vec![1]),
            "{name}"
        );
        // Another hash, a changed signature
        refused_by(
            name,
            verify(&[0x5b; 32], uncompressed.clone(), &curve.signature),
            invalid,
        );
        let mut changed = curve.signature.clone();
        changed[5] ^= 1;
        refused_by(name, verify(&HASH, uncompressed.clone(), &changed), invalid);
        // Only the low-S form
        refused_by(
            name,
            verify(&HASH, uncompressed.clone(), &curve.high_s),
            invalid,
        );
        // The signature's length; r or s zero; r or s all ones (not below n)
        refused_by(
            name,
            verify(&HASH, uncompressed.clone(), &curve.signature[..63]),
            invalid,
        );
        let mut long = curve.signature.clone();
        long.push(0);
        refused_by(name, verify(&HASH, uncompressed.clone(), &long), invalid);
        refused_by(name, verify(&HASH, uncompressed.clone(), &[]), invalid);
        for (from, byte) in [(0, 0u8), (32, 0), (0, 0xff), (32, 0xff)] {
            let mut signature = curve.signature.clone();
            signature[from..from + 32].fill(byte);
            refused_by(
                name,
                verify(&HASH, uncompressed.clone(), &signature),
                invalid,
            );
        }
        // The other parity: a point of the curve, another key
        let mut other = curve.points[1].clone();
        other[0] ^= 1;
        refused_by(
            name,
            verify(&HASH, spki(curve.algorithm, &other), &curve.signature),
            invalid,
        );
        // The hybrid form, and prefixes that are no encoding at all
        let y_odd = curve.points[0][64] & 1;
        for prefix in [0x06 | y_odd, 0x06 | (y_odd ^ 1), 0x00, 0x05, 0x02, 0x03] {
            let mut point = curve.points[0].clone();
            point[0] = prefix;
            refused_by(
                name,
                verify(&HASH, spki(curve.algorithm, &point), &curve.signature),
                bad_key,
            );
        }
        for prefix in [0x00, 0x04, 0x05, 0x06] {
            let mut point = curve.points[1].clone();
            point[0] = prefix;
            refused_by(
                name,
                verify(&HASH, spki(curve.algorithm, &point), &curve.signature),
                bad_key,
            );
        }
        // Unused bits in the bit string; trailing data; a wrong length
        let mut bits = uncompressed.clone();
        let unused = 2 + curve.algorithm.len() + 2;
        bits[unused] = 1;
        refused_by(name, verify(&HASH, bits, &curve.signature), unsupported);
        let mut trailing = uncompressed.clone();
        trailing.push(0);
        refused_by(name, verify(&HASH, trailing, &curve.signature), unsupported);
        refused_by(
            name,
            verify(
                &HASH,
                uncompressed[..uncompressed.len() - 1].to_vec(),
                &curve.signature,
            ),
            unsupported,
        );
        // No key; a key of the other curve
        refused_by(
            name,
            verify(&HASH, Vec::new(), &curve.signature),
            unsupported,
        );
        refused_by(
            name,
            verify(
                &HASH,
                spki(curve.other_algorithm, &curve.points[0]),
                &curve.signature,
            ),
            unsupported,
        );
        // A point that is not on the curve
        let mut off = curve.points[0].clone();
        off[64] ^= 1;
        refused_by(
            name,
            verify(&HASH, spki(curve.algorithm, &off), &curve.signature),
            bad_key,
        );
        // A coordinate that is not below the field prime
        let mut above = curve.points[0].clone();
        above[1..33].copy_from_slice(&curve.prime);
        refused_by(
            name,
            verify(&HASH, spki(curve.algorithm, &above), &curve.signature),
            bad_key,
        );
        let mut above = curve.points[1].clone();
        above[1..33].copy_from_slice(&curve.prime);
        refused_by(
            name,
            verify(&HASH, spki(curve.algorithm, &above), &curve.signature),
            bad_key,
        );
        // The key is looked at before the signature
        refused_by(name, verify(&HASH, Vec::new(), &curve.high_s), unsupported);
    }
}

// ---------------------------------------------------------------------
// auth-sig: accounts controlled by keys, through the Rust transact, with
// the claims of signed transactions and the Rust verify-k1.

use psibase::services::auth_sig::{
    AccountState, AuthRecord, ChangeKind, KeySpec, SubjectPublicKeyInfo,
};

struct Key {
    signing: k256::ecdsa::SigningKey,
    spki: Vec<u8>,
}

fn k1_key(seed: u8) -> Key {
    let signing = k256::ecdsa::SigningKey::from_slice(&[seed; 32]).unwrap();
    let point = signing.verifying_key().to_encoded_point(true);
    Key {
        spki: spki(K1_ALGORITHM, point.as_bytes()),
        signing,
    }
}

impl Key {
    fn spec(&self) -> KeySpec {
        KeySpec::of(SubjectPublicKeyInfo(self.spki.clone()))
    }
}

/// What a claim names to be checked by the code the first block stored
/// for this module: the code's hash
fn checker(module: &[u8]) -> psibase::Checksum256 {
    genesis_hash(module)
}

/// An account's number where a hash belongs: its 8 bytes, and zeros after
/// them. No code has such a hash.
fn number_as_hash(account: AccountNumber) -> psibase::Checksum256 {
    let mut hash = [0u8; 32];
    hash[..8].copy_from_slice(&account.value.to_le_bytes());
    hash
}

/// A hash no code has that begins like `hash`: its first 8 bytes, and
/// zeros after them.
fn look_alike(hash: &psibase::Checksum256) -> psibase::Checksum256 {
    let mut like = [0u8; 32];
    like[..8].copy_from_slice(&hash[..8]);
    like
}

/// A transaction with a claim and a proof for each key, signed for the
/// block of this id (`psibase::signed_hash`): the block its header names,
/// if the node is to accept it. Each claim names the code the chain's
/// first block stored for `verify-k1`, by its hash.
fn signed_by(
    block_id: &psibase::Checksum256,
    tapos: Tapos,
    actions: Vec<Action>,
    keys: &[&Key],
) -> SignedTransaction {
    signed_naming(checker(VERIFY_K1_WASM), block_id, tapos, actions, keys)
}

/// [`signed_by`] with claims that name `named`
fn signed_naming(
    named: psibase::Checksum256,
    block_id: &psibase::Checksum256,
    tapos: Tapos,
    actions: Vec<Action>,
    keys: &[&Key],
) -> SignedTransaction {
    use k256::ecdsa::signature::hazmat::PrehashSigner;
    let claims = keys
        .iter()
        .map(|key| Claim {
            verifier: named,
            rawData: key.spki.clone().into(),
        })
        .collect();
    let actions: Vec<Action> = actions.into_iter().map(packed_empty).collect();
    let transaction = psio::pssz::Nested::new(&Transaction {
        tapos,
        actions,
        claims,
    })
    .unwrap();
    let signed = psibase::signed_hash(block_id, &psibase::sha256(transaction.bytes()));
    let proofs = keys
        .iter()
        .map(|key| {
            let signature: k256::ecdsa::Signature = key.signing.sign_prehash(&signed).unwrap();
            signature
                .normalize_s()
                .unwrap_or(signature)
                .to_bytes()
                .to_vec()
                .into()
        })
        .collect();
    SignedTransaction {
        transaction,
        proofs,
        subjectiveData: None,
    }
}

/// The budget a test's transaction of `claims` claims states: room for
/// 150,000,000 units a claim under the default pair, which a check of a
/// K1, a P-256 or a P-384 signature fits with the pages of its instance
/// (doc/consensus/claims-build.md, 4.1). No claim: 0.
fn budget_for(claims: usize) -> u16 {
    psibase::claim_gas::budget(psibase::claim_gas::DEFAULT_PAIR, &vec![150_000_000; claims])
        .expect("the default limit holds them")
}

/// All the proofs of a transaction, under its budget, as a node checks
/// them before it runs the transaction (`BlockContext::verify_proofs`):
/// what the node said of them. Accepted, what the check left: handed to
/// `bc` with the transaction, it is the transaction's when `bc` runs it.
fn proofs_checked(
    bc: &BlockContext,
    trx: &SignedTransaction,
) -> Result<psinode_native::block_context::ProofsChecked, String> {
    let (_, checked) = bc.verify_proofs(
        trx.transaction.bytes(),
        &trx.proofs,
        None,
        None,
        &[],
        StatedGas::Held,
    );
    checked.map_err(|e| e.what())
}

/// One transaction of one action in a block of its own at `now + 1`, its
/// claims naming `named`: what the node said of the proofs (its check of
/// each claim, by the code the claim names; the first refusal), and what
/// the action returned or the refusal. The transaction is put to the
/// chain whatever the node said of its proofs, so that what the auth
/// service decides shows by itself.
fn run_naming(
    chain: &mut Chain,
    now: &mut i64,
    nonce: &mut u32,
    named: psibase::Checksum256,
    act: Action,
    keys: &[&Key],
) -> (Result<(), String>, Result<Vec<u8>, String>) {
    let (proofs, answer, _) = run_emitting(chain, now, nonce, named, act, keys);
    (proofs, answer)
}

/// [`run_naming`], and the events of that block, each whole as the node
/// holds it (a refused transaction leaves none).
fn run_emitting(
    chain: &mut Chain,
    now: &mut i64,
    nonce: &mut u32,
    named: psibase::Checksum256,
    act: Action,
    keys: &[&Key],
) -> (
    Result<(), String>,
    Result<Vec<u8>, String>,
    Vec<psinode_native::block_context::EmittedEvent>,
) {
    *now += 1;
    *nonce += 1;
    let bc = chain.block_at(*now);
    bc.call_start_block().unwrap();
    let head = status(chain).head.unwrap();
    let tapos = Tapos {
        expiration: TimePointSec::from_ticks(*now + 1 + (*nonce % 8) as i64),
        flags: 0,
        refBlockIndex: psibase::recent_block_slots(head.header.blockNum).0,
        claimBudget: budget_for(keys.len()),
    };
    let trx = Rc::new(signed_naming(named, &head.blockId, tapos, vec![act], keys));
    let checked = proofs_checked(&bc, &trx);
    let proofs = checked.as_ref().map(|_| ()).map_err(String::clone);
    let (trace, result, _) = bc.push_shared(trx, checked.ok(), true, true);
    let answer = result.map_err(|e| e.what()).map(|_| {
        let answer: Vec<u8> = trace.action_traces[0].raw_retval.clone().into();
        let results: Vec<Vec<u8>> = if answer.is_empty() {
            Vec::new()
        } else {
            psio::from_pssz(&answer).unwrap()
        };
        results.into_iter().next().unwrap_or_default()
    });
    let events = bc.events.borrow().clone();
    chain.finish(bc);
    (proofs, answer, events)
}

// A KEY IS STORED WITH THE ID OF ITS CHECKER'S CODE, and a claim counts for
// it where it names that id (doc/consensus/claims-build.md, 3.3;
// gofractally/psibase#3275). FAULT (before this change): a key was stored
// with its checker's ACCOUNT, so whoever could replace that account's code
// replaced the check of every key stored with it.
#[test]
fn auth_sig_stores_a_key_with_the_hash_of_its_checkers_code() {
    let (owner, active, active2) = (k1_key(11), k1_key(12), k1_key(13));
    const USER: &str = "keyholder";
    let mut chain = Chain::with_services(
        "auth-sig-ids",
        transact_wasm(),
        true,
        vec![
            // An allowed checker of this chain: its account carries the
            // flag, which only the chain's own authority sets
            ("verify-r1", CodeRow::IS_VERIFY, VERIFY_R1_WASM.to_vec()),
            // Another holder of the code `verify-k1` starts with
            ("k1-keeper", 0, VERIFY_K1_WASM.to_vec()),
        ],
        |bc| {
            let boot = Tapos {
                expiration: TimePointSec::from_ticks(3),
                ..Default::default()
            };
            let new = |name: &str| {
                action(
                    "accounts",
                    "accounts",
                    "newAccount",
                    psio::to_pssz(&(
                        account(name),
                        account("auth-any"),
                        NewAccountMode::RequireNew,
                    )),
                )
            };
            push(
                bc,
                boot,
                vec![
                    action("accounts", "accounts", "init", Vec::new()),
                    new("alice"),
                    action(
                        "alice",
                        "auth-sig",
                        "newAccount",
                        psio::to_pssz(&(
                            account(USER),
                            owner.spec(),
                            active.spec(),
                            Some(account("alice")),
                        )),
                    ),
                    action("transact", "transact", "finishBoot", Vec::new()),
                ],
            )
            .unwrap();
        },
    );
    let mut now = seconds(status(&chain).head.unwrap().header.time);
    let mut nonce = 0u32;
    let ordinary = || {
        action(
            USER,
            "accounts",
            "getAuthOf",
            psio::to_pssz(&(account(USER),)),
        )
    };
    let taken: Result<Vec<u8>, String> = Ok(psio::to_pssz(&account("auth-sig")));
    let unauthorized = |method: &str, service: &str| {
        Err::<Vec<u8>, String>(format!(
            "Authorization for {USER} -> {service}::{} failed",
            MethodNumber::from(method)
        ))
    };
    let not_held = Err::<(), String>("the claim names code this chain does not hold".to_string());
    let record = |chain: &mut Chain, now: &mut i64, nonce: &mut u32| -> AuthRecord {
        let get = action(
            "alice",
            "auth-sig",
            "getRecord",
            psio::to_pssz(&(account(USER),)),
        );
        let (_, answer) = run_naming(chain, now, nonce, [0; 32], get, &[]);
        psio::from_pssz::<Option<AuthRecord>>(&answer.unwrap())
            .unwrap()
            .unwrap()
    };
    // One action of a service, by itself, in a block of its own
    let direct = |chain: &mut Chain,
                  now: &mut i64,
                  sender: &str,
                  service: &str,
                  method: &str,
                  args: Vec<u8>| {
        let answer = chain.call_started(sender, service, method, args);
        *now = seconds(status(chain).head.unwrap().header.time);
        answer
    };

    // The two streams of the one module: what the first block stored, and
    // the module not compressed. Different bytes, so different ids; the
    // same check.
    let first = genesis_hash(VERIFY_K1_WASM);
    let plain = psibase::code_not_compressed(VERIFY_K1_WASM);
    let second = psibase::sha256(&plain);
    assert_ne!(first, second);
    let (by_first, by_second) = (first, second);

    // Both keys were stored with the hash of the code their checker's
    // account holds
    let r = record(&mut chain, &mut now, &mut nonce);
    assert_eq!((r.owner.verifier, r.active.verifier), (first, first));

    // A claim that names that id: checked by that code, and taken
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            ordinary(),
            &[&active]
        ),
        (Ok(()), taken.clone())
    );
    // A claim that names a hash which only begins like the checker's
    // names no code: the node refuses the proof, and the auth service
    // does not count the claim
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            look_alike(&first),
            ordinary(),
            &[&active]
        ),
        (not_held.clone(), unauthorized("getAuthOf", "accounts"))
    );

    // A key of another type is stored with the hash of the code its own
    // type's checker holds; then the checker named for a key.
    let r1_point = {
        let mut point = vec![0x02];
        point.extend_from_slice(&[0x11; 32]);
        point
    };
    const R1_ALGORITHM: &[u8] = &[
        0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86,
        0x48, 0xce, 0x3d, 0x03, 0x01, 0x07,
    ];
    let r1_key = KeySpec::of(SubjectPublicKeyInfo(spki(R1_ALGORITHM, &r1_point)));
    let set_active = |spec: &KeySpec| {
        action(
            USER,
            "auth-sig",
            "setActive",
            psio::to_pssz(&(spec.clone(),)),
        )
    };
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            set_active(&r1_key),
            &[&owner]
        ),
        (Ok(()), Ok(Vec::new()))
    );
    let r = record(&mut chain, &mut now, &mut nonce);
    assert_eq!(
        (r.owner.verifier, r.active.verifier),
        (first, genesis_hash(VERIFY_R1_WASM))
    );
    // (an allowed checker the chain does not have)
    let mut other_checker = r1_key.clone();
    other_checker.verifier = Some(account("verify-br1"));
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            set_active(&other_checker),
            &[&owner]
        ),
        (
            Ok(()),
            Err("this chain has no verify-br1 service: P-256 keys cannot be used here".to_string())
        )
    );
    let mut named_checker = active.spec();
    named_checker.verifier = Some(account("verify-k1"));
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            set_active(&named_checker),
            &[&owner]
        ),
        (Ok(()), Ok(Vec::new()))
    );
    let r = record(&mut chain, &mut now, &mut nonce);
    assert_eq!((r.owner.verifier, r.active.verifier), (first, first));

    // THE CHECKER'S ACCOUNT IS GIVEN OTHER CODE. The stored pairs are as
    // they were, and the keys are checked by the code they were stored
    // with.
    assert_eq!(
        direct(&mut chain, &mut now, "alice", "setcode", "init", Vec::new()),
        Ok(Vec::new())
    );
    // (the first code has three holders: the checker's account, the other
    // account that runs it, and auth-sig, which stored keys with its id
    // in the first block)
    assert_eq!(refs(&chain, &genesis_hash(VERIFY_K1_WASM)), Some(3));

    // AN ALLOWED CHECKER'S NAME, TAKEN BY ANYBODY. The table of verifiers
    // names accounts, and an account this chain does not have can be made
    // by any sender and given any code. It is a checker of this chain only
    // where the chain's own authority made it one: the flag `isVerify` on
    // its code row, which only setcode's own authority sets.
    // FAULT (found by the second reading of the services): K3 asked only
    // that the account held code. Code that accepts everything, put under
    // the name of a checker this chain lacked, was stored as a key's
    // checker, and a claim that named it was taken for a credential's key
    // and for every key under auth-recover (the same library function).
    let yes = accepts_anything();
    assert_eq!(
        direct(
            &mut chain,
            &mut now,
            "alice",
            "accounts",
            "newAccount",
            psio::to_pssz(&(
                account("verify-br1"),
                account("auth-any"),
                NewAccountMode::RequireNew
            )),
        )
        .map(|_| ()),
        Ok(())
    );
    assert_eq!(
        direct(
            &mut chain,
            &mut now,
            "verify-br1",
            "setcode",
            "setCode",
            psio::to_pssz(&(
                account("verify-br1"),
                0u8,
                1u8,
                yes.len() as u32,
                psibase::code_not_compressed(&yes).to_vec()
            )),
        ),
        Ok(Vec::new())
    );
    assert_eq!(code_of(&chain, "verify-br1").map(|row| row.flags), Some(0));
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            set_active(&other_checker),
            &[&owner]
        ),
        (
            Ok(()),
            Err("this chain has no verify-br1 service: P-256 keys cannot be used here".to_string())
        )
    );
    let r = record(&mut chain, &mut now, &mut nonce);
    assert_eq!((r.owner.verifier, r.active.verifier), (first, first));

    let set_code = |holder: &str, code: &[u8]| {
        psio::to_pssz(&(
            account(holder),
            0u8,
            1u8,
            VERIFY_K1_WASM.len() as u32,
            code.to_vec(),
        ))
    };
    assert_eq!(
        direct(
            &mut chain,
            &mut now,
            "verify-k1",
            "setcode",
            "setCode",
            set_code("verify-k1", &plain)
        ),
        Ok(Vec::new())
    );
    assert_eq!(
        code_of(&chain, "verify-k1").map(|row| row.codeHash),
        Some(second)
    );
    let r = record(&mut chain, &mut now, &mut nonce);
    assert_eq!((r.owner.verifier, r.active.verifier), (first, first));
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            ordinary(),
            &[&active]
        ),
        (Ok(()), taken.clone())
    );
    // A claim that names the code the account holds now: that code takes
    // the proof, and the claim does not count for a key stored with the
    // other id. FAULT: a claim counted by its key alone.
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_second,
            ordinary(),
            &[&active]
        ),
        (Ok(()), unauthorized("getAuthOf", "accounts"))
    );
    // A key stored again takes the hash of the code the account holds
    // now; the key not stored again keeps its own
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            set_active(&active2.spec()),
            &[&owner]
        ),
        (Ok(()), Ok(Vec::new()))
    );
    let r = record(&mut chain, &mut now, &mut nonce);
    assert_eq!((r.owner.verifier, r.active.verifier), (first, second));
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_second,
            ordinary(),
            &[&active2]
        ),
        (Ok(()), taken.clone())
    );
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            ordinary(),
            &[&active2]
        ),
        (Ok(()), unauthorized("getAuthOf", "accounts"))
    );

    // NO ACCOUNT RUNS THE FIRST CODE ANY MORE, AND ITS BYTES STAY: auth-sig
    // holds the code of every id it stores a key with (`setcode::holdCode`),
    // so a key stored with that id goes on signing.
    // FAULT (found by the second reading of the services): nothing kept
    // that code. Once the checker's account and every other holder had
    // other code (a new version; the same module compressed again by an
    // install) no key stored with the id could sign, not even to move
    // itself to the code the account holds now.
    let first_hash = genesis_hash(VERIFY_K1_WASM);
    assert_eq!(
        direct(
            &mut chain,
            &mut now,
            "k1-keeper",
            "setcode",
            "setCode",
            set_code("k1-keeper", &plain)
        ),
        Ok(Vec::new())
    );
    assert!(held(&chain, "auth-sig", &first_hash));
    assert_eq!(refs(&chain, &first_hash), Some(1));
    assert!(code_by_hash(&chain, &first_hash).is_some());
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            ordinary(),
            &[&owner]
        ),
        (Ok(()), taken.clone())
    );
    // (the code a key was stored with later is held as well)
    assert!(held(&chain, "auth-sig", &psibase::sha256(&plain)));
    // The owner key moves the account's keys as before
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            set_active(&active.spec()),
            &[&owner]
        ),
        (Ok(()), Ok(Vec::new()))
    );
    let r = record(&mut chain, &mut now, &mut nonce);
    assert_eq!((r.owner.verifier, r.active.verifier), (first, second));

    // A PAIR IS SETTLED WHEN ITS ACTION RUNS, NOT WHEN IT TAKES EFFECT. A
    // change of the owner key is asked while the checker's account holds
    // one code and confirmed after the account was given another: the new
    // keys have the hash of the code held at the asking.
    // (A change of a checker's code is a change of consensus, and setcode
    // refuses the next one until that one is final: `Cannot update verify
    // services while a consensus update is pending`. Seen here first, then
    // a block whose header says the block of the change is final, and the
    // block after it takes the change up.)
    assert_eq!(
        direct(
            &mut chain,
            &mut now,
            "verify-k1",
            "setcode",
            "setCode",
            set_code("verify-k1", &psibase::compress_code(VERIFY_K1_WASM))
        ),
        Err("Cannot update verify services while a consensus update is pending".to_string())
    );
    let pending_since = status(&chain).consensus.next.unwrap().blockNum;
    let bc = chain.block_final(pending_since);
    bc.call_start_block().unwrap();
    chain.finish(bc);
    let bc = chain.block();
    bc.call_start_block().unwrap();
    chain.finish(bc);
    assert!(status(&chain).consensus.next.is_none());
    now = seconds(status(&chain).head.unwrap().header.time);

    let (owner2, active3) = (k1_key(14), k1_key(15));
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            action(
                USER,
                "auth-sig",
                "requestOwnerChange",
                psio::to_pssz(&(owner2.spec(), active3.spec()))
            ),
            &[&owner]
        ),
        (Ok(()), Ok(Vec::new()))
    );
    let third_stream = psibase::compress_code(VERIFY_K1_WASM);
    let third = psibase::sha256(&third_stream);
    assert!(third != first && third != second);
    assert_eq!(
        direct(
            &mut chain,
            &mut now,
            "verify-k1",
            "setcode",
            "setCode",
            set_code("verify-k1", &third_stream)
        ),
        Ok(Vec::new())
    );
    assert_eq!(
        direct(
            &mut chain,
            &mut now,
            "alice",
            "auth-sig",
            "confirm",
            psio::to_pssz(&(account(USER),))
        ),
        Ok(Vec::new())
    );
    let r = record(&mut chain, &mut now, &mut nonce);
    assert!(r.pending.is_none());
    assert_eq!((r.owner.verifier, r.active.verifier), (second, second));
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_second,
            ordinary(),
            &[&active3]
        ),
        (Ok(()), taken.clone())
    );
    // (the code the account holds now takes the proof; the claim is not
    // counted for a key settled with the other id)
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            third,
            ordinary(),
            &[&active3]
        ),
        (Ok(()), unauthorized("getAuthOf", "accounts"))
    );
}

/// One transaction of one action in a block of its own at `now + 1`, with
/// this one claim, whole as it is given, and this key's signature as its
/// proof. Its budget is the one the node's admin page states for its
/// transactions as the producer's account: one setup and
/// `claim_gas::SIGNATURE_CHECK` under the pair in force (a chain that
/// wrote none: the default). What the node said of the proof, and what the
/// action returned or the refusal; the transaction is put to the chain
/// whatever the node said of its proof.
fn run_claiming(
    chain: &mut Chain,
    now: &mut i64,
    nonce: &mut u32,
    act: Action,
    claim: Claim,
    key: &P256Key,
) -> (Result<(), String>, Result<Vec<u8>, String>) {
    *now += 1;
    *nonce += 1;
    let bc = chain.block_at(*now);
    bc.call_start_block().unwrap();
    let head = status(chain).head.unwrap();
    let tapos = Tapos {
        expiration: TimePointSec::from_ticks(*now + 1 + (*nonce % 8) as i64),
        flags: 0,
        refBlockIndex: psibase::recent_block_slots(head.header.blockNum).0,
        claimBudget: psibase::claim_gas::budget(
            psibase::claim_gas::DEFAULT_PAIR,
            &[psibase::claim_gas::SIGNATURE_CHECK],
        )
        .expect("the default limit covers one signature"),
    };
    let transaction = psio::pssz::Nested::new(&Transaction {
        tapos,
        actions: vec![packed_empty(act)],
        claims: vec![claim],
    })
    .unwrap();
    let signed = psibase::signed_hash(&head.blockId, &psibase::sha256(transaction.bytes()));
    let trx = Rc::new(SignedTransaction {
        transaction,
        proofs: vec![Signs::P256(key).proof(&signed).into()],
        subjectiveData: None,
    });
    let checked = proofs_checked(&bc, &trx);
    let proofs = checked.as_ref().map(|_| ()).map_err(String::clone);
    let (trace, result, _) = bc.push_shared(trx, checked.ok(), true, true);
    let answer = result.map_err(|e| e.what()).map(|_| {
        let answer: Vec<u8> = trace.action_traces[0].raw_retval.clone().into();
        let results: Vec<Vec<u8>> = if answer.is_empty() {
            Vec::new()
        } else {
            psio::from_pssz(&answer).unwrap()
        };
        results.into_iter().next().unwrap_or_default()
    });
    chain.finish(bc);
    (proofs, answer)
}

// A PRODUCER'S ACCOUNT HELD BY THE NODE ACTS BY A CLAIM THAT NAMES THE
// CHECKER'S CODE, NEVER ITS ACCOUNT (gofractally/psibase#3412). The chain
// is booted with the actions the boot library sends for
// `ProducerAccount::HeldByNode` (`psibase::held_by_node_actions`): `prod`
// is on auth-delegate, owned by `fndrkey`, which is on auth-sig with the
// key the node holds. Until the hand-over the node's admin page sends as
// `prod`, signed by that key ("Pay the miner's pot", "Open sign-up").
// FAULT (as the page was): its builder took the claim of
// `AnyPublicKey::from_spki`, which names the checker's ACCOUNT. The chain
// counts such a claim for no key, and every transaction of the page as
// `prod` was refused: `Authorization for prod -> tokens::transfer failed`.
// No test booted such a chain and sent as its producer.
//
// IN PLACE OF A TRANSFER: the stored set has no token service. What is
// sent as `prod` is the smallest ordinary action there is (`accounts`'
// `getAuthOf`), and then the first action of "Open sign-up" by hand, the
// making of the sign-up account on a key (`auth-sig`'s `newAccount`, as
// `psibase::new_account_key_action` packs it). An action of `prod` passes
// the same question of authority whatever it is.
//
// The claim that is taken is formed as the page's builders form theirs:
// `psibase::key_claim`, with the hash of the code that the key type's
// default checker account holds (what a node lists at `/common/checkers`).
#[test]
fn a_producers_account_held_by_the_node_acts_by_a_claim_of_the_checkers_code_hash() {
    const PROD: &str = "prod";
    let held = p256_key(81);
    let held_public = psibase::AnyPublicKey::from_spki(held.spki.clone()).unwrap();
    let mut chain = Chain::with_transact("producer-held-by-node", transact_wasm(), true, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        let mut actions = vec![
            action("accounts", "accounts", "init", Vec::new()),
            // (the producer's account, made with the auth service it
            // is left with, as the boot makes it)
            action(
                "accounts",
                "accounts",
                "newAccount",
                psio::to_pssz(&(
                    account(PROD),
                    account("auth-delg"),
                    NewAccountMode::RequireNew,
                )),
            ),
        ];
        actions.extend(psibase::held_by_node_actions(account(PROD), &held_public));
        actions.push(action("transact", "transact", "finishBoot", Vec::new()));
        push(bc, boot, actions).unwrap();
    });
    let auth_of = |chain: &mut Chain, name: &str| {
        chain
            .call_started(
                "accounts",
                "accounts",
                "getAuthOf",
                psio::to_pssz(&(account(name),)),
            )
            .map(|answer| psio::from_pssz::<AccountNumber>(&answer).unwrap())
    };
    // The chain is the one the boot leaves
    assert_eq!(auth_of(&mut chain, PROD), Ok(account("auth-delg")));
    assert_eq!(auth_of(&mut chain, "fndrkey"), Ok(account("auth-sig")));
    let mut now = seconds(status(&chain).head.unwrap().header.time);
    let mut nonce = 0u32;

    // The hash of the code that the key type's checker account holds
    let checker_account = psibase::verifier_for(&held.spki).unwrap();
    assert_eq!(checker_account, account("verify-r1"));
    let checker = code_of(&chain, "verify-r1")
        .map(|row| row.codeHash)
        .unwrap();
    assert_eq!(checker, genesis_hash(VERIFY_R1_WASM));
    let by_hash = psibase::key_claim(&checker, &held.spki);
    // The key as it is at rest names the checker's account
    assert_eq!(
        (held_public.key.service, &held_public.key.rawData[..]),
        (checker_account, &held.spki[..])
    );
    // What the page's builder formed stood for that account: the claim
    // that holds the account's number where the hash belongs
    let by_account = psibase::key_claim(&number_as_hash(checker_account), &held.spki);

    let ordinary = || {
        action(
            PROD,
            "accounts",
            "getAuthOf",
            psio::to_pssz(&(account(PROD),)),
        )
    };
    let unauthorized = |method: &str, service: &str| {
        Err::<Vec<u8>, String>(format!(
            "Authorization for {PROD} -> {service}::{} failed",
            MethodNumber::from(method)
        ))
    };
    let not_held = Err::<(), String>("the claim names code this chain does not hold".to_string());

    // TAKEN: claimed by the hash of the checker's code, signed by the held
    // key
    assert_eq!(
        run_claiming(
            &mut chain,
            &mut now,
            &mut nonce,
            ordinary(),
            by_hash.clone(),
            &held
        ),
        (Ok(()), Ok(psio::to_pssz(&account("auth-delg"))))
    );
    // REFUSED, in the words the page was told: the same action, the same
    // key and signature, claimed by the checker's account. The account's
    // number names no code, and the claim counts for no key.
    assert_eq!(
        run_claiming(
            &mut chain,
            &mut now,
            &mut nonce,
            ordinary(),
            by_account.clone(),
            &held
        ),
        (not_held.clone(), unauthorized("getAuthOf", "accounts"))
    );
    // (the hash alone is not the authority: another key under it, with its
    // own good signature, is nobody's here)
    let other = p256_key(82);
    assert_eq!(
        run_claiming(
            &mut chain,
            &mut now,
            &mut nonce,
            ordinary(),
            psibase::key_claim(&checker, &other.spki),
            &other
        ),
        (Ok(()), unauthorized("getAuthOf", "accounts"))
    );

    // "OPEN SIGN-UP" BY HAND, its first action: the sign-up account made
    // on a key, the producer's account its recovery partner. Refused by
    // the account's number, taken by the hash; the refused one made nothing,
    // or the second would find the name taken.
    const SIGNUP: &str = "signupsvc";
    let signup_key = psibase::AnyPublicKey::from_spki(p256_spki(83)).unwrap();
    let make_signup =
        || psibase::new_account_key_action(account(PROD), account(SIGNUP), &signup_key);
    assert_eq!(
        run_claiming(
            &mut chain,
            &mut now,
            &mut nonce,
            make_signup(),
            by_account,
            &held
        ),
        (not_held, unauthorized("newAccount", "auth-sig"))
    );
    let (proof, made) = run_claiming(
        &mut chain,
        &mut now,
        &mut nonce,
        make_signup(),
        by_hash,
        &held,
    );
    assert_eq!((proof, made.map(|_| ())), (Ok(()), Ok(())));
    assert_eq!(auth_of(&mut chain, SIGNUP), Ok(account("auth-sig")));
}

/// Code that accepts whatever claim and proof it is handed
fn accepts_anything() -> Vec<u8> {
    answers(Some(1))
}

// A CREDENTIAL IS THE ACTIVE ONE ONLY FOR A CLAIM THAT NAMES A CHECKER OF
// ITS KEY (doc/consensus/claims-build.md, 3.3). Any stored code can check
// a claim, so every reader of a transaction's claims has to ask which code
// a claim names, not only which key it carries.
// FAULT (found by the second reading of the services): `get_active` took
// a claim for a credential's key by the key alone. A claim that named code
// which accepts everything, with the public key of somebody's credential,
// made that credential the active one: an invite could be accepted, and
// its funds spent, by anyone who had seen its public key.
#[test]
fn a_credential_is_active_only_by_a_claim_that_names_its_keys_checker() {
    let key = k1_key(31);
    let mut chain = Chain::with_services(
        "credential-active",
        transact_wasm(),
        true,
        vec![
            ("credential", 0, CREDENTIALS_WASM.to_vec()),
            // (what the service's `init` calls: here it answers nothing)
            ("nft", 0, answers(None)),
            ("yes-code", 0, accepts_anything()),
            // (a name the table of verifiers allows for a P-256 key, held
            // here by code that is nobody's checker: no flag)
            ("verify-br1", 0, accepts_anything()),
        ],
        |bc| {
            let boot = Tapos {
                expiration: TimePointSec::from_ticks(3),
                ..Default::default()
            };
            let new = |name: &str, auth: &str| {
                action(
                    "accounts",
                    "accounts",
                    "newAccount",
                    psio::to_pssz(&(account(name), account(auth), NewAccountMode::RequireNew)),
                )
            };
            push(
                bc,
                boot,
                vec![
                    action("accounts", "accounts", "init", Vec::new()),
                    new("alice", "auth-any"),
                    new("cred-sys", "credential"),
                    action("credential", "credential", "init", Vec::new()),
                    action("transact", "transact", "finishBoot", Vec::new()),
                ],
            )
            .unwrap();
        },
    );
    let mut nonce = 0u32;
    let issued = chain
        .call_started(
            "alice",
            "credential",
            "issue",
            psio::to_pssz(&(
                psibase::sha256(&key.spki),
                None::<u32>,
                Vec::<MethodNumber>::new(),
            )),
        )
        .unwrap();
    let id: u32 = psio::from_pssz(&issued).unwrap();
    let mut now = seconds(status(&chain).head.unwrap().header.time);
    let active = || action("alice", "credential", "get_active", Vec::new());
    let answer = |id: Option<u32>| Ok::<Vec<u8>, String>(psio::to_pssz(&id));

    // No claim: none is active
    assert_eq!(
        run_naming(&mut chain, &mut now, &mut nonce, [0; 32], active(), &[]),
        (Ok(()), answer(None))
    );
    // The key's claim names the code its checker's account holds: active
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            checker(VERIFY_K1_WASM),
            active(),
            &[&key]
        ),
        (Ok(()), answer(Some(id)))
    );
    // THE SAME KEY UNDER A HASH THAT ONLY BEGINS LIKE ITS CHECKER'S: the
    // first 8 bytes of the hash of the code `verify-k1` holds, and zeros
    // after them. All 32 bytes are asked of a current checker, so the
    // credential is not the active one. (No code has that hash, so the
    // node refuses the proof; what is shown beside it is the service's
    // own answer.) It fails where the hashes are compared by their first
    // bytes. The answer is held to its value at this test's end, in one
    // assertion with `checkAuthSys`, so that one run shows both.
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let not_held: Result<(), String> =
        Err("the claim names code this chain does not hold".to_string());
    let active_by_look_alike = run_naming(
        &mut chain,
        &mut now,
        &mut nonce,
        look_alike(&k1),
        active(),
        &[&key],
    );
    // THE FAULT: the same key, claimed with code that accepts everything.
    // The node takes the proof (that code said yes); the credential is
    // not the active one.
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            checker(&accepts_anything()),
            active(),
            &[&key]
        ),
        (Ok(()), answer(None))
    );

    // AN ALLOWED CHECKER'S NAME IS NOT ENOUGH (rule K3). The table allows
    // `verify-br1` for a P-256 key, and on this chain that name holds code
    // that accepts everything and carries no flag: the chain's authority
    // made it nobody's checker. A credential for a P-256 key is not the
    // active one by a claim that names that code.
    // FAULT (found by the second reading, in its second round): the
    // library's rule asked only that an account of the table held the
    // code, so this claim made the credential the active one.
    assert_eq!(code_of(&chain, "verify-br1").map(|row| row.flags), Some(0));
    let p256_key = Key {
        spki: spki(
            R1_ALGORITHM,
            p256::ecdsa::SigningKey::from_slice(&[33u8; 32])
                .unwrap()
                .verifying_key()
                .to_encoded_point(true)
                .as_bytes(),
        ),
        // (the proof is this key's signature: no proof of a P-256 key,
        // and the code named takes it all the same)
        signing: k256::ecdsa::SigningKey::from_slice(&[34u8; 32]).unwrap(),
    };
    let issued = chain
        .call_started(
            "alice",
            "credential",
            "issue",
            psio::to_pssz(&(
                psibase::sha256(&p256_key.spki),
                None::<u32>,
                Vec::<MethodNumber>::new(),
            )),
        )
        .unwrap();
    let other: u32 = psio::from_pssz(&issued).unwrap();
    assert_ne!(other, id);
    now = seconds(status(&chain).head.unwrap().header.time);
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            checker(&accepts_anything()),
            active(),
            &[&p256_key]
        ),
        (Ok(()), answer(None))
    );

    // `checkAuthSys` BY THE SAME RULE, asked as transact asks it: with the
    // one claim of a transaction whose sender is the credentials' account.
    // A credential that allows one action of its issuer; the claim for its
    // key under the hash of the code `verify-k1` holds is taken, and under
    // a hash that only begins like that one it is refused in the rule's
    // words. It fails where the hashes are compared by their first bytes:
    // the look-alike is then taken as the checker's own.
    let spender = k1_key(35);
    chain
        .call_started(
            "alice",
            "credential",
            "issue",
            psio::to_pssz(&(
                psibase::sha256(&spender.spki),
                None::<u32>,
                vec![MethodNumber::from("ping")],
            )),
        )
        .unwrap();
    let mut asked = |named: psibase::Checksum256| {
        chain.call_started(
            "alice",
            "credential",
            "checkAuthSys",
            psio::to_pssz(&(
                0u32,
                account("cred-sys"),
                psibase::ServiceMethod {
                    service: account("alice"),
                    method: MethodNumber::from("ping"),
                },
                vec![Claim {
                    verifier: named,
                    rawData: spender.spki.clone().into(),
                }],
            )),
        )
    };
    // BOTH DOORS IN ONE ASSERTION: `get_active` under the look-alike
    // (asked above), then `checkAuthSys` under the checker's hash and
    // under the look-alike. Where the hashes are compared by their first
    // bytes, the first answer names the credential and the third is
    // `true`.
    let by_checker = asked(k1);
    let by_look_alike = asked(look_alike(&k1));
    assert_eq!(
        (active_by_look_alike, by_checker, by_look_alike),
        (
            (not_held, answer(None)),
            Ok(psio::to_pssz(&true)),
            Err("Claim must name a verifier allowed for its key".to_string())
        )
    );
}

#[test]
fn auth_sig_keys_and_the_states_of_an_account() {
    let (owner, active, active2, owner2, owner3) =
        (k1_key(1), k1_key(2), k1_key(3), k1_key(4), k1_key(5));
    const USER: &str = "keyholder";
    let mut chain = Chain::with_transact("auth-sig", transact_wasm(), true, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        push(
            bc,
            boot,
            vec![
                action("accounts", "accounts", "init", Vec::new()),
                action(
                    "accounts",
                    "accounts",
                    "newAccount",
                    psio::to_pssz(&(
                        account("alice"),
                        account("auth-any"),
                        NewAccountMode::RequireNew,
                    )),
                ),
                action(
                    "accounts",
                    "accounts",
                    "newAccount",
                    psio::to_pssz(&(
                        account("bob"),
                        account("auth-any"),
                        NewAccountMode::RequireNew,
                    )),
                ),
                // alice makes the account, and names herself its recovery partner
                action(
                    "alice",
                    "auth-sig",
                    "newAccount",
                    psio::to_pssz(&(
                        account(USER),
                        owner.spec(),
                        active.spec(),
                        Some(account("alice")),
                    )),
                ),
                action("transact", "transact", "finishBoot", Vec::new()),
            ],
        )
        .unwrap();
    });

    // The blocks of this test are a second apart unless it says otherwise
    let mut now = seconds(status(&chain).head.unwrap().header.time);
    let mut nonce = 0u32;
    // One transaction of one action in a block of its own at `now + 1`:
    // what the action returned, or the refusal
    let mut run =
        |chain: &mut Chain, now: &mut i64, act: Action, keys: &[&Key]| -> Result<Vec<u8>, String> {
            let named = checker(VERIFY_K1_WASM);
            let (proofs, answer) = run_naming(chain, now, &mut nonce, named, act, keys);
            proofs.expect("proof");
            answer
        };
    let sig = |method: &str, args: Vec<u8>| action(USER, "auth-sig", method, args);
    let by = |sender: &str, method: &str, args: Vec<u8>| action(sender, "auth-sig", method, args);
    let ordinary = || {
        action(
            USER,
            "accounts",
            "getAuthOf",
            psio::to_pssz(&(account(USER),)),
        )
    };
    let ok: Result<Vec<u8>, String> = Ok(Vec::new());
    let unauthorized = |method: &str, service: &str| {
        Err::<Vec<u8>, String>(format!(
            "Authorization for {USER} -> {service}::{} failed",
            MethodNumber::from(method)
        ))
    };
    let refused = |text: &str| Err::<Vec<u8>, String>(format!("{text}"));
    let record =
        |chain: &mut Chain,
         now: &mut i64,
         run: &mut dyn FnMut(&mut Chain, &mut i64, Action, &[&Key]) -> Result<Vec<u8>, String>|
         -> AuthRecord {
            let answer = run(
                chain,
                now,
                action(
                    "alice",
                    "auth-sig",
                    "getRecord",
                    psio::to_pssz(&(account(USER),)),
                ),
                &[],
            )
            .unwrap();
            psio::from_pssz::<Option<AuthRecord>>(&answer)
                .unwrap()
                .unwrap()
        };

    // A key whose verify service the chain does not have is not stored
    // (gofractally/psibase#2554): this chain has verify-k1 and verify-r1 and
    // no verify-384, and a P-384 key is refused as either key of an account.
    // FAULT: a key stored by the table of verifiers alone, for an account
    // that could then never sign.
    {
        // AlgorithmIdentifier { id-ecPublicKey, secp384r1 } and a compressed
        // point's 49 bytes (whether it is on the curve is not examined)
        const P384_ALGORITHM: &[u8] = &[
            0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b,
            0x81, 0x04, 0x00, 0x22,
        ];
        let mut point = vec![0x02];
        point.extend_from_slice(&[0x11; 48]);
        let p384 = KeySpec::of(SubjectPublicKeyInfo(spki(P384_ALGORITHM, &point)));
        let words = "this chain has no verify-384 service: P-384 keys cannot be used here";
        for (first, second) in [(p384.clone(), owner.spec()), (owner.spec(), p384.clone())] {
            assert_eq!(
                run(
                    &mut chain,
                    &mut now,
                    by("alice", "setKeys", psio::to_pssz(&(first, second))),
                    &[]
                ),
                refused(words)
            );
        }
        // (keys of a type the chain verifies were stored at the boot, by
        // the same action's check: USER's)
    }

    // NORMAL. The active key: ordinary actions, no control action. No key:
    // nothing. A key that is not the account's: nothing.
    assert_eq!(
        run(&mut chain, &mut now, ordinary(), &[&active]),
        Ok(psio::to_pssz(&account("auth-sig")))
    );
    assert_eq!(
        run(&mut chain, &mut now, ordinary(), &[]),
        unauthorized("getAuthOf", "accounts")
    );
    assert_eq!(
        run(&mut chain, &mut now, ordinary(), &[&owner2]),
        unauthorized("getAuthOf", "accounts")
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig("setActive", psio::to_pssz(&(active2.spec(),))),
            &[&active]
        ),
        unauthorized("setActive", "auth-sig")
    );
    // The owner key: everything
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig("setActive", psio::to_pssz(&(active2.spec(),))),
            &[&owner]
        ),
        ok
    );
    assert_eq!(
        run(&mut chain, &mut now, ordinary(), &[&active]),
        unauthorized("getAuthOf", "accounts")
    );
    assert_eq!(
        run(&mut chain, &mut now, ordinary(), &[&active2]),
        Ok(psio::to_pssz(&account("auth-sig")))
    );
    let r = record(&mut chain, &mut now, &mut run);
    assert_eq!(
        (
            r.state,
            r.partner,
            r.pauseSeconds,
            r.freezeSeconds,
            r.nextRequestId
        ),
        (
            AccountState::Normal,
            Some(account("alice")),
            86_400,
            604_800,
            1
        )
    );
    assert_eq!(
        (r.owner.key.0, r.active.key.0, r.owner.verifier),
        (
            owner.spki.clone(),
            active2.spki.clone(),
            genesis_hash(VERIFY_K1_WASM)
        )
    );
    // A key no verifier takes
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig(
                "setActive",
                psio::to_pssz(&(KeySpec::of(SubjectPublicKeyInfo(vec![1, 2, 3])),))
            ),
            &[&owner]
        ),
        refused("unsupported public key")
    );
    let mut wrong_verifier = active.spec();
    wrong_verifier.verifier = Some(account("verify-r1"));
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig("setActive", psio::to_pssz(&(wrong_verifier,))),
            &[&owner]
        ),
        refused("verifier is not allowed for this type of key")
    );

    // A CHANGE OF THE OWNER KEY pauses the account; the partner confirms it
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig(
                "requestOwnerChange",
                psio::to_pssz(&(owner2.spec(), active.spec()))
            ),
            &[&owner]
        ),
        ok
    );
    let requested = now;
    let r = record(&mut chain, &mut now, &mut run);
    assert_eq!(r.state, AccountState::Paused);
    assert_eq!(
        r.stateSince.map(|t| t.since_epoch().ticks() as i64),
        Some(requested)
    );
    assert_eq!(
        r.stateUntil.map(|t| t.since_epoch().ticks() as i64),
        Some(requested + 86_400)
    );
    assert_eq!(
        r.pending.as_ref().map(|p| p.kind),
        Some(ChangeKind::OwnerKeys)
    );
    // Paused: nothing but freeze, and that with an owner key
    assert_eq!(
        run(&mut chain, &mut now, ordinary(), &[&owner]),
        unauthorized("getAuthOf", "accounts")
    );
    assert_eq!(
        run(&mut chain, &mut now, ordinary(), &[&active2]),
        unauthorized("getAuthOf", "accounts")
    );
    // Only the partner
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            by("bob", "confirm", psio::to_pssz(&(account(USER),))),
            &[]
        ),
        refused("sender is not the recovery partner of this account")
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            by("alice", "endPause", psio::to_pssz(&(account(USER),))),
            &[]
        ),
        refused("account has a pending change: confirm or reject it")
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            by("alice", "confirm", psio::to_pssz(&(account(USER),))),
            &[]
        ),
        ok
    );
    let r = record(&mut chain, &mut now, &mut run);
    assert_eq!(
        (
            r.state,
            r.stateSince,
            r.stateUntil,
            r.pending.is_none(),
            r.priorOwners.len()
        ),
        (AccountState::Normal, None, None, true, 0)
    );
    assert_eq!(
        (r.owner.key.0, r.active.key.0),
        (owner2.spki.clone(), active.spki.clone())
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            by("alice", "confirm", psio::to_pssz(&(account(USER),))),
            &[]
        ),
        refused("account has no pending change")
    );
    // The replaced key, confirmed away, is nothing
    assert_eq!(
        run(&mut chain, &mut now, sig("freeze", Vec::new()), &[&owner]),
        unauthorized("freeze", "auth-sig")
    );

    // A CHANGE NOBODY CONFIRMS takes effect when the pause runs out, and
    // leaves the replaced key its freeze window
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig(
                "requestOwnerChange",
                psio::to_pssz(&(owner3.spec(), active.spec()))
            ),
            &[&owner2]
        ),
        ok
    );
    let until = now + 86_400;
    now = until + 10;
    let r = record(&mut chain, &mut now, &mut run);
    assert_eq!((r.state, r.pending.is_none()), (AccountState::Normal, true));
    assert_eq!(r.owner.key.0, owner3.spki.clone());
    assert_eq!(r.priorOwners.len(), 1);
    assert_eq!(r.priorOwners[0].key.0, owner2.spki.clone());
    assert_eq!(
        r.priorOwners[0].expires.since_epoch().ticks() as i64,
        until + 604_800
    );
    // The replaced key: pause once, freeze; nothing else
    assert_eq!(
        run(&mut chain, &mut now, ordinary(), &[&owner2]),
        unauthorized("getAuthOf", "accounts")
    );
    assert_eq!(
        run(&mut chain, &mut now, sig("pause", Vec::new()), &[&owner2]),
        ok
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            by("alice", "reject", psio::to_pssz(&(account(USER),))),
            &[]
        ),
        refused("account has no pending change")
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            by("alice", "endPause", psio::to_pssz(&(account(USER),))),
            &[]
        ),
        ok
    );
    assert_eq!(
        run(&mut chain, &mut now, sig("pause", Vec::new()), &[&owner2]),
        unauthorized("pause", "auth-sig")
    );
    // (the row as stored still has the expired pause's state until written)
    assert_eq!(
        run(&mut chain, &mut now, sig("freeze", Vec::new()), &[&owner2]),
        ok
    );
    let r = record(&mut chain, &mut now, &mut run);
    assert_eq!((r.state, r.stateUntil), (AccountState::Frozen, None));

    // FROZEN: an owner key proposes keys, the partner installs them
    assert_eq!(
        run(&mut chain, &mut now, ordinary(), &[&owner3]),
        unauthorized("getAuthOf", "accounts")
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig(
                "proposeRecovery",
                psio::to_pssz(&(owner.spec(), active2.spec()))
            ),
            &[&owner2]
        ),
        Ok(psio::to_pssz(&1u32))
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig(
                "proposeRecovery",
                psio::to_pssz(&(owner2.spec(), active2.spec()))
            ),
            &[&owner3]
        ),
        Ok(psio::to_pssz(&2u32))
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            by("alice", "unfreeze", psio::to_pssz(&(account(USER), 7u32))),
            &[]
        ),
        refused("recovery request not found")
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            by(
                "alice",
                "rejectRecovery",
                psio::to_pssz(&(account(USER), 2u32))
            ),
            &[]
        ),
        ok
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            by("bob", "unfreeze", psio::to_pssz(&(account(USER), 1u32))),
            &[]
        ),
        refused("sender is not the recovery partner of this account")
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            by("alice", "unfreeze", psio::to_pssz(&(account(USER), 1u32))),
            &[]
        ),
        ok
    );
    let r = record(&mut chain, &mut now, &mut run);
    assert_eq!(
        (r.state, r.priorOwners.len(), r.nextRequestId),
        (AccountState::Normal, 0, 3)
    );
    assert_eq!(
        (r.owner.key.0, r.active.key.0),
        (owner.spki.clone(), active2.spki.clone())
    );
    assert_eq!(
        run(&mut chain, &mut now, ordinary(), &[&active2]),
        Ok(psio::to_pssz(&account("auth-sig")))
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            by(
                "alice",
                "unfreezeWith",
                psio::to_pssz(&(account(USER), owner.spec(), active.spec()))
            ),
            &[]
        ),
        refused("account is not frozen")
    );

    // The other pending changes and their bounds
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig("requestDelays", psio::to_pssz(&(3_599u32, 86_400u32))),
            &[&owner]
        ),
        refused("pause length out of range")
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig("requestDelays", psio::to_pssz(&(3_600u32, 86_399u32))),
            &[&owner]
        ),
        refused("freeze window out of range")
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig(
                "requestPartnerChange",
                psio::to_pssz(&(Some(account(USER)),))
            ),
            &[&owner]
        ),
        refused("an account cannot be its own recovery partner")
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig(
                "requestPartnerChange",
                psio::to_pssz(&(Some(account("nosuchacct")),))
            ),
            &[&owner]
        ),
        refused("recovery partner does not exist")
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig("requestDelays", psio::to_pssz(&(3_600u32, 86_400u32))),
            &[&owner]
        ),
        ok
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig(
                "requestPartnerChange",
                psio::to_pssz(&(Some(account("bob")),))
            ),
            &[&owner]
        ),
        unauthorized("requestPartnerChange", "auth-sig")
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            by("alice", "confirm", psio::to_pssz(&(account(USER),))),
            &[]
        ),
        ok
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig(
                "requestPartnerChange",
                psio::to_pssz(&(Some(account("bob")),))
            ),
            &[&owner]
        ),
        ok
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            by("alice", "confirm", psio::to_pssz(&(account(USER),))),
            &[]
        ),
        ok
    );
    let r = record(&mut chain, &mut now, &mut run);
    assert_eq!(
        (r.state, r.partner, r.pauseSeconds, r.freezeSeconds),
        (AccountState::Normal, Some(account("bob")), 3_600, 86_400)
    );

    // Not for an account that already uses the service; no record, no say
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig("setKeys", psio::to_pssz(&(owner.spec(), active.spec()))),
            &[&owner]
        ),
        refused("account already uses auth-sig: use setActive or requestOwnerChange")
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            by("alice", "refresh", psio::to_pssz(&(account("bob"),))),
            &[]
        ),
        refused("account has no keys")
    );
}

// AUTH-SIG SAYS THAT WHAT IS STORED OF AN ACCOUNT CHANGED, AND TO WHOM
// (gofractally/psibase#2712; the C++ build's case is "auth-sig says what
// changed: ..." in packages/system/AuthSig/test/src/AuthSig-events-test.cpp,
// the same story with the same accounts). One UI event, bit 0, `Changed
// { account }`: emitted once by an action that changed what is stored of
// the account and by none that is refused; sent to the account and, where
// the table at `changed` in the service says so, to its recovery partner;
// not public; nothing of the record in it. Each row of that table is a
// step below, with the action's name.
//
// FAULTS: an action that says nothing (the partner's lists and the
// account's own page keep what they read before); one that leaves the
// partner untold of a new active key (its list shows a key that is no
// longer the account's); one that leaves the partner before untold when
// another account becomes the partner (its list keeps an account that is
// no longer its to act on); one that tells a partner of what no list
// shows; an event for a refused action; an event to everybody.
//
// AN EVENT IS READ HERE AS THE NODE DELIVERS IT, NOT AS THE BLOCK'S BUFFER
// HOLDS IT. The buffer (`BlockContext::events`) keeps the record as the
// service packed it: the node has written nothing in it yet, so the
// service in its body is 0 and its type has no kind's bit. The
// node's own check, `psinode_native::ui_events::check_event`, by which it
// delivers, writes the service and the kind bit in the body: what it
// returns is what a subscriber is sent, and what the C++ tester's
// `takeEvents` hands the C++ build's case. Each event of the story goes
// through that check, and its service, its type, its readers and its
// whole body are held to what the check returns.
//
// THE STORED MODULE (tests/data/auth-sig-service.wasm) HAS TO BE A BUILD
// OF THE SERVICE WITH THE EVENT: one from before it emits nothing, and the
// first step fails with no event where one is due.
//
// The story is a function of its own, for the two tests after this one
// hold what it leaves to the two files of vectors, which the C++ build's
// test writes from the running service.
#[test]
fn auth_sig_says_what_changed_to_the_account_and_to_its_partner_by_the_table() {
    let (bodies, actions) = auth_sig_changed_story();
    // Something was said of both accounts the first file names, and the
    // five actions of a partner were applied: what the two tests of the
    // files compare is there
    for name in ["keyholder", "abcdefghijklmnopqrstuvwx"] {
        assert!(bodies.iter().any(|(named, _)| *named == account(name)));
    }
    for method in [
        "confirm",
        "reject",
        "endPause",
        "rejectRecovery",
        "unfreeze",
    ] {
        assert!(
            actions
                .iter()
                .any(|(applied, _)| *applied == MethodNumber::from(method)),
            "{method}"
        );
    }
}

/// The story of auth-sig's one UI event, each step held as it is taken.
/// What it leaves: the body a subscriber is sent of every event auth-sig
/// emitted, by the account its data names; and every action that was
/// applied, by its name and its packed arguments.
fn auth_sig_changed_story() -> (Vec<(AccountNumber, Vec<u8>)>, Vec<(MethodNumber, Vec<u8>)>) {
    use psinode_native::block_context::EmittedEvent;
    use psinode_native::ui_events::{check_event, Audience};
    const USER: &str = "keyholder";
    const ALONE: &str = "nopartner";
    // (its number is a hash of its spelling)
    const HASHED: &str = "abcdefghijklmnopqrstuvwx";
    assert!(account(HASHED).is_hashed());
    let key = |seed: u8| k1_key(seed);
    let (owner, active, active2, active3) = (key(41), key(42), key(43), key(44));
    let (owner2, owner3, owner4, owner5) = (key(45), key(46), key(47), key(48));
    let (lone_owner, lone_active, hashed_key, bobs) = (key(49), key(50), key(51), key(52));
    let mut chain = Chain::with_transact("auth-sig-tells", transact_wasm(), true, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        let made = |name: &str| {
            action(
                "accounts",
                "accounts",
                "newAccount",
                psio::to_pssz(&(
                    account(name),
                    account("auth-any"),
                    NewAccountMode::RequireNew,
                )),
            )
        };
        push(
            bc,
            boot,
            vec![
                action("accounts", "accounts", "init", Vec::new()),
                made("alice"),
                made("bob"),
                action("transact", "transact", "finishBoot", Vec::new()),
            ],
        )
        .unwrap();
    });
    let mut now = seconds(status(&chain).head.unwrap().header.time);
    let mut nonce = 0u32;

    // The body a subscriber is sent of every event auth-sig emitted in the
    // story, by the account its data names (for the test of the file)
    let seen: std::cell::RefCell<Vec<(AccountNumber, Vec<u8>)>> = Default::default();
    // What auth-sig emitted in a block: of each event the account its data
    // names and who is sent it, in the order they are named. Each is read
    // as the node delivers it (`check_event`; the buffered record itself
    // names no service yet), and every one of them is the service's one UI
    // event: emitted by auth-sig, bit 0 with the UI kind's bit and no mark,
    // readers that are named, and a body that is, whole,
    //   [u16 18][u64 auth-sig][u64 type][u16 18] and the data,
    // the data being the record of one account (the record's size in one
    // byte, then the account) and nothing else.
    let told = |events: &[EmittedEvent]| -> Vec<(AccountNumber, Vec<AccountNumber>)> {
        events
            .iter()
            .filter(|e| e.service == account("auth-sig"))
            .map(|e| {
                assert_eq!(e.kind, 0, "a UI event");
                let event =
                    check_event(e.service, e.kind, &e.event).expect("an event the node delivers");
                assert_eq!(event.service, account("auth-sig").value);
                assert_eq!(event.r#type, psibase::UI_EVENT_KIND_BIT | 1);
                assert_eq!(event.body.len(), 29, "{:?}", event.body);
                let named =
                    AccountNumber::new(u64::from_le_bytes(event.body[21..].try_into().unwrap()));
                let mut body = vec![18, 0];
                body.extend_from_slice(&account("auth-sig").value.to_le_bytes());
                body.extend_from_slice(&(psibase::UI_EVENT_KIND_BIT | 1).to_le_bytes());
                body.extend_from_slice(&[18, 0, 8]);
                body.extend_from_slice(&named.value.to_le_bytes());
                assert_eq!(event.body, body);
                seen.borrow_mut().push((named, event.body));
                let readers = match event.audience {
                    Audience::Readers(readers) => readers,
                    other => panic!("not public: its readers are named, not {other:?}"),
                };
                (named, readers.into_iter().map(AccountNumber::new).collect())
            })
            .collect()
    };
    // Every action that was applied, by its name and its packed arguments
    // (for the step after the last)
    let applied: std::cell::RefCell<Vec<(MethodNumber, Vec<u8>)>> = Default::default();
    // One transaction of one action in a block of its own at `now + 1`:
    // what the action returned or the refusal, and what auth-sig said
    let mut step = |chain: &mut Chain, now: &mut i64, act: Action, keys: &[&Key]| {
        let named = checker(VERIFY_K1_WASM);
        let sent = (act.method, act.rawData.clone());
        let (proofs, answer, events) = run_emitting(chain, now, &mut nonce, named, act, keys);
        proofs.expect("proof");
        if answer.is_ok() {
            applied.borrow_mut().push(sent);
        }
        (answer, told(&events))
    };
    let sig = |method: &str, args: Vec<u8>| action(USER, "auth-sig", method, args);
    let by = |sender: &str, method: &str, args: Vec<u8>| action(sender, "auth-sig", method, args);
    let of_user = || psio::to_pssz(&(account(USER),));
    let ok = || Ok::<Vec<u8>, String>(Vec::new());
    let refused = |text: &str| Err::<Vec<u8>, String>(text.to_string());
    // One event that names `who`, sent to these accounts in this order
    let said = |who: &str, readers: &[&str]| {
        vec![(
            account(who),
            readers.iter().map(|r| account(r)).collect::<Vec<_>>(),
        )]
    };
    let nothing = || Vec::<(AccountNumber, Vec<AccountNumber>)>::new();
    const DAY: i64 = 86_400;

    // newAccount: the account, and the partner it names
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            by(
                "alice",
                "newAccount",
                psio::to_pssz(&(
                    account(USER),
                    owner.spec(),
                    active.spec(),
                    Some(account("alice")),
                )),
            ),
            &[]
        ),
        (ok(), said(USER, &[USER, "alice"])),
        "newAccount with a partner"
    );
    // ... the account alone where it names none
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            by(
                "alice",
                "newAccount",
                psio::to_pssz(&(
                    account(ALONE),
                    lone_owner.spec(),
                    lone_active.spec(),
                    None::<AccountNumber>,
                )),
            ),
            &[]
        ),
        (ok(), said(ALONE, &[ALONE])),
        "newAccount without a partner"
    );
    // newNamed: as newAccount
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            by(
                "alice",
                "newNamed",
                psio::to_pssz(&(
                    HASHED.to_string(),
                    hashed_key.spec(),
                    hashed_key.spec(),
                    Some(account("bob")),
                )),
            ),
            &[]
        ),
        (ok(), said(HASHED, &[HASHED, "bob"])),
        "newNamed"
    );

    // setActive: the partner too. Its list shows the account's active
    // key, and would go on showing one that is no longer the account's.
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            sig("setActive", psio::to_pssz(&(active2.spec(),))),
            &[&owner]
        ),
        (ok(), said(USER, &[USER, "alice"])),
        "setActive"
    );
    // A refused action says nothing
    assert_eq!(
        step(&mut chain, &mut now, by("bob", "confirm", of_user()), &[]),
        (
            refused("sender is not the recovery partner of this account"),
            nothing()
        ),
        "confirm by another account than the partner"
    );

    // requestOwnerChange, and reject by the partner
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            sig(
                "requestOwnerChange",
                psio::to_pssz(&(owner2.spec(), active2.spec()))
            ),
            &[&owner]
        ),
        (ok(), said(USER, &[USER, "alice"])),
        "requestOwnerChange"
    );
    assert_eq!(
        step(&mut chain, &mut now, by("alice", "reject", of_user()), &[]),
        (ok(), said(USER, &[USER, "alice"])),
        "reject"
    );
    // requestDelays, and confirm by the partner
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            sig("requestDelays", psio::to_pssz(&(86_400u32, 604_800u32))),
            &[&owner]
        ),
        (ok(), said(USER, &[USER, "alice"])),
        "requestDelays"
    );
    assert_eq!(
        step(&mut chain, &mut now, by("alice", "confirm", of_user()), &[]),
        (ok(), said(USER, &[USER, "alice"])),
        "confirm of new delays"
    );
    // pause, and endPause by the partner
    assert_eq!(
        step(&mut chain, &mut now, sig("pause", Vec::new()), &[&owner]),
        (ok(), said(USER, &[USER, "alice"])),
        "pause"
    );
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            by("alice", "endPause", of_user()),
            &[]
        ),
        (ok(), said(USER, &[USER, "alice"])),
        "endPause"
    );
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            by("alice", "endPause", of_user()),
            &[]
        ),
        (refused("account is not paused"), nothing()),
        "endPause of an account that is not paused"
    );

    // requestPartnerChange: the partner there is, and not the account
    // that is only asked for
    let partner = |name: &str| psio::to_pssz(&(Some(account(name)),));
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            sig("requestPartnerChange", partner("bob")),
            &[&owner]
        ),
        (ok(), said(USER, &[USER, "alice"])),
        "requestPartnerChange"
    );
    // confirm of it: the new partner, and the partner before, once
    assert_eq!(
        step(&mut chain, &mut now, by("alice", "confirm", of_user()), &[]),
        (ok(), said(USER, &[USER, "bob", "alice"])),
        "confirm of a new partner"
    );

    // A PAUSE THAT RUNS OUT IS NO ACTION AND SAYS NOTHING; THE FIRST
    // ACTION THAT SEES IT TELLS THE PARTNERS, WHATEVER IT IS. Here
    // refresh, which by itself tells nobody but the account: alice is the
    // partner now, and bob, as stored, was.
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            sig("requestPartnerChange", partner("alice")),
            &[&owner]
        ),
        (ok(), said(USER, &[USER, "bob"])),
        "requestPartnerChange back"
    );
    now += DAY + 10;
    assert_eq!(
        step(&mut chain, &mut now, by("alice", "refresh", of_user()), &[]),
        (ok(), said(USER, &[USER, "alice", "bob"])),
        "refresh, the first action after the pause ran out"
    );
    // refresh where what is stored is as it was: nothing is said
    assert_eq!(
        step(&mut chain, &mut now, by("alice", "refresh", of_user()), &[]),
        (ok(), nothing()),
        "refresh with nothing due"
    );
    // ... and here setActive, which by itself tells the partner there
    // is: bob is the partner now, and alice, as stored, was
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            sig("requestPartnerChange", partner("bob")),
            &[&owner]
        ),
        (ok(), said(USER, &[USER, "alice"])),
        "requestPartnerChange a third time"
    );
    now += DAY + 10;
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            sig("setActive", psio::to_pssz(&(active3.spec(),))),
            &[&owner]
        ),
        (ok(), said(USER, &[USER, "bob", "alice"])),
        "setActive, the first action after the pause ran out"
    );

    // An owner key change nobody confirms; pause, signed with the new
    // owner key, is the first action to see it
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            sig(
                "requestOwnerChange",
                psio::to_pssz(&(owner2.spec(), active3.spec()))
            ),
            &[&owner]
        ),
        (ok(), said(USER, &[USER, "bob"])),
        "requestOwnerChange, left to run out"
    );
    now += DAY + 10;
    assert_eq!(
        step(&mut chain, &mut now, sig("pause", Vec::new()), &[&owner2]),
        (ok(), said(USER, &[USER, "bob"])),
        "pause, the first action after the pause ran out"
    );
    assert_eq!(
        step(&mut chain, &mut now, by("bob", "endPause", of_user()), &[]),
        (ok(), said(USER, &[USER, "bob"])),
        "endPause by the new partner"
    );
    // refresh that writes a replaced owner key away and nothing else:
    // what is stored changed, no pause ended, the account alone
    now += 9 * DAY;
    assert_eq!(
        step(&mut chain, &mut now, by("alice", "refresh", of_user()), &[]),
        (ok(), said(USER, &[USER])),
        "refresh that drops a replaced owner key"
    );
    assert_eq!(
        step(&mut chain, &mut now, by("alice", "refresh", of_user()), &[]),
        (ok(), nothing()),
        "refresh with nothing due, again"
    );

    // freeze, proposeRecovery, rejectRecovery, unfreeze
    assert_eq!(
        step(&mut chain, &mut now, sig("freeze", Vec::new()), &[&owner2]),
        (ok(), said(USER, &[USER, "bob"])),
        "freeze"
    );
    for (id, new_owner) in [(1u32, &owner3), (2u32, &owner4)] {
        assert_eq!(
            step(
                &mut chain,
                &mut now,
                sig(
                    "proposeRecovery",
                    psio::to_pssz(&(new_owner.spec(), active.spec()))
                ),
                &[&owner2]
            ),
            (Ok(psio::to_pssz(&id)), said(USER, &[USER, "bob"])),
            "proposeRecovery {id}"
        );
    }
    let request = |id: u32| psio::to_pssz(&(account(USER), id));
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            by("bob", "rejectRecovery", request(1)),
            &[]
        ),
        (ok(), said(USER, &[USER, "bob"])),
        "rejectRecovery"
    );
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            by("bob", "rejectRecovery", request(1)),
            &[]
        ),
        (refused("recovery request not found"), nothing()),
        "rejectRecovery of a request that is gone"
    );
    assert_eq!(
        step(&mut chain, &mut now, by("bob", "unfreeze", request(2)), &[]),
        (ok(), said(USER, &[USER, "bob"])),
        "unfreeze"
    );
    // unfreezeWith
    assert_eq!(
        step(&mut chain, &mut now, sig("freeze", Vec::new()), &[&owner4]),
        (ok(), said(USER, &[USER, "bob"])),
        "freeze again"
    );
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            by(
                "bob",
                "unfreezeWith",
                psio::to_pssz(&(account(USER), owner5.spec(), active.spec()))
            ),
            &[]
        ),
        (ok(), said(USER, &[USER, "bob"])),
        "unfreezeWith"
    );

    // An account that has no partner: an action the partner would be told
    // of tells the account alone
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            action(ALONE, "auth-sig", "pause", Vec::new()),
            &[&lone_owner]
        ),
        (ok(), said(ALONE, &[ALONE])),
        "pause of an account without a partner"
    );

    // setKeys, by an account that does not use this service: the account
    // alone where no record is replaced
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            by("bob", "setKeys", psio::to_pssz(&(bobs.spec(), bobs.spec()))),
            &[]
        ),
        (ok(), said("bob", &["bob"])),
        "setKeys, no record before"
    );
    // ... and the partner of the record it replaces: the account went to
    // another auth service and left a record here that names bob
    let (left, said_then) = step(
        &mut chain,
        &mut now,
        action(
            USER,
            "accounts",
            "setAuthServ",
            psio::to_pssz(&(account("auth-any"),)),
        ),
        &[&owner5],
    );
    left.expect("setAuthServ");
    assert_eq!(said_then, nothing(), "setAuthServ is not this service's");
    assert_eq!(
        step(
            &mut chain,
            &mut now,
            sig("setKeys", psio::to_pssz(&(owner.spec(), active.spec()))),
            &[]
        ),
        (ok(), said(USER, &[USER, "bob"])),
        "setKeys over a record that named a partner"
    );

    (seen.take(), applied.take())
}

// THE BODY A SUBSCRIBER IS SENT IS THE FILE'S, for each account the file
// has (packages/system/AuthSig/test/vectors/ui-changed.json): both builds
// of the service write these bytes, and the one reader of them
// (packages/system/AuthSig/record) is held to the file. The body is the
// one the node's check returns, whole. A fault: the two builds emit
// different bytes for one change, and a page that reads one build's event
// reads nothing of the other's.
//
// The file's bytes are written by the C++ build's test and by nothing else
// (AuthSig-events-test, run with PSIO_WRITE_FIXTURES=1); a case without
// them fails here, saying so.
#[test]
fn auth_sig_sends_the_event_its_vector_has() {
    const USER: &str = "keyholder";
    const HASHED: &str = "abcdefghijklmnopqrstuvwx";
    let (seen, _) = auth_sig_changed_story();
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../packages/system/AuthSig/test/vectors/ui-changed.json"
    ))
    .unwrap();
    let cases = file["cases"].as_array().unwrap();
    assert_eq!(
        cases
            .iter()
            .map(|case| case["account"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [USER, HASHED]
    );
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    for case in cases {
        let name = case["account"].as_str().unwrap();
        let body = case["body"].as_str().unwrap_or_else(|| {
            panic!(
                "ui-changed.json has no bytes for {name}: the C++ build's test writes them \
                 (AuthSig-events-test, run with PSIO_WRITE_FIXTURES=1)"
            )
        });
        let sent: Vec<&Vec<u8>> = seen
            .iter()
            .filter(|(named, _)| *named == account(name))
            .map(|(_, body)| body)
            .collect();
        assert!(!sent.is_empty(), "{name}");
        for sent in sent {
            assert_eq!(hex(sent), body, "{name}");
        }
    }
}

// THE FIVE ACTIONS OF A RECOVERY PARTNER, AS A TRANSACTION CARRIES THEM,
// ARE THE SECOND FILE'S (packages/system/AuthSig/test/vectors/
// partner-actions.json): an action with each case's name and bytes was
// applied in the story, by this build of the service as by the other. Who
// builds one of them elsewhere (auth-sig's client plugin) is held to the
// file. A fault: the two builds of the service take different bytes for
// one action, and a client that builds it for one is refused by the other.
//
// The file's bytes are written by the same run of the C++ build's test; a
// case without them fails here, saying so.
#[test]
fn auth_sig_takes_a_partners_actions_as_their_vector_has_them() {
    const USER: &str = "keyholder";
    let (_, applied) = auth_sig_changed_story();
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../packages/system/AuthSig/test/vectors/partner-actions.json"
    ))
    .unwrap();
    let cases = file["cases"].as_array().unwrap();
    assert_eq!(
        cases
            .iter()
            .map(|case| case["method"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "confirm",
            "reject",
            "endPause",
            "rejectRecovery",
            "unfreeze"
        ]
    );
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    for case in cases {
        let name = case["method"].as_str().unwrap();
        assert_eq!(case["account"], USER, "{name}");
        let data = case["data"].as_str().unwrap_or_else(|| {
            panic!(
                "partner-actions.json has no bytes for {name}: the C++ build's test writes \
                 them (AuthSig-events-test, run with PSIO_WRITE_FIXTURES=1)"
            )
        });
        assert!(
            applied
                .iter()
                .any(|(method, sent)| *method == MethodNumber::from(name) && hex(sent) == data),
            "{name}: no action with the arguments {data} was applied"
        );
    }
}

// A KEY THAT IS BOTH THE ACTIVE KEY AND A REPLACED OWNER KEY DOES WHAT
// EITHER MAY (gofractally/psibase#3322). The plain case: an account made
// with one key as its owner key and its active key changes its owner key
// and keeps the old key as its active key. The old key stays in the record
// as a replaced owner key for the freeze window, and it is the active key.
// FAULT (before this change): a claim was given ONE role, the first of
// owner key, replaced owner key, active key. So for that window the
// account's active key counted as a replaced owner key only, and every
// ordinary action signed with it was refused.
#[test]
fn auth_sig_a_key_that_is_active_and_a_replaced_owner_key_does_what_either_may() {
    let (first, second, other) = (k1_key(21), k1_key(22), k1_key(23));
    // Two accounts with the same keys and the same story. The first
    // freezes from the state Normal, the second pauses and freezes from
    // the state Paused.
    const USER: &str = "keyholder";
    // (a name auth-sig takes for a new account has 8 characters or more)
    const PAUSER: &str = "keypauser";
    let mut chain = Chain::with_transact("auth-sig-roles", transact_wasm(), true, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        // One key as the owner key and as the active key
        let made = |user: &str| {
            action(
                "alice",
                "auth-sig",
                "newAccount",
                psio::to_pssz(&(
                    account(user),
                    first.spec(),
                    first.spec(),
                    Some(account("alice")),
                )),
            )
        };
        push(
            bc,
            boot,
            vec![
                action("accounts", "accounts", "init", Vec::new()),
                action(
                    "accounts",
                    "accounts",
                    "newAccount",
                    psio::to_pssz(&(
                        account("alice"),
                        account("auth-any"),
                        NewAccountMode::RequireNew,
                    )),
                ),
                made(USER),
                made(PAUSER),
                action("transact", "transact", "finishBoot", Vec::new()),
            ],
        )
        .unwrap();
    });
    let mut now = seconds(status(&chain).head.unwrap().header.time);
    let mut nonce = 0u32;
    let mut run =
        |chain: &mut Chain, now: &mut i64, act: Action, keys: &[&Key]| -> Result<Vec<u8>, String> {
            let named = checker(VERIFY_K1_WASM);
            let (proofs, answer) = run_naming(chain, now, &mut nonce, named, act, keys);
            proofs.expect("proof");
            answer
        };
    let sig = |user: &str, method: &str, args: Vec<u8>| action(user, "auth-sig", method, args);
    let ordinary = |user: &str| {
        action(
            user,
            "accounts",
            "getAuthOf",
            psio::to_pssz(&(account(user),)),
        )
    };
    let record =
        |chain: &mut Chain,
         now: &mut i64,
         run: &mut dyn FnMut(&mut Chain, &mut i64, Action, &[&Key]) -> Result<Vec<u8>, String>,
         user: &str|
         -> AuthRecord {
            let get = action(
                "alice",
                "auth-sig",
                "getRecord",
                psio::to_pssz(&(account(user),)),
            );
            let answer = run(chain, now, get, &[]).unwrap();
            psio::from_pssz::<Option<AuthRecord>>(&answer)
                .unwrap()
                .unwrap()
        };
    let ok: Result<Vec<u8>, String> = Ok(Vec::new());
    let as_auth_sig: Result<Vec<u8>, String> = Ok(psio::to_pssz(&account("auth-sig")));
    let unauthorized = |user: &str, method: &str, service: &str| {
        Err::<Vec<u8>, String>(format!(
            "Authorization for {user} -> {service}::{} failed",
            MethodNumber::from(method)
        ))
    };

    // The owner key is changed to another key; the old key stays the
    // active key. Nobody confirms: the change takes effect when the pause
    // runs out, and leaves the replaced key its freeze window.
    for user in [USER, PAUSER] {
        assert_eq!(
            run(
                &mut chain,
                &mut now,
                sig(
                    user,
                    "requestOwnerChange",
                    psio::to_pssz(&(second.spec(), first.spec()))
                ),
                &[&first]
            ),
            ok,
            "{user}"
        );
    }
    now += 86_400 + 10;
    for user in [USER, PAUSER] {
        let r = record(&mut chain, &mut now, &mut run, user);
        assert_eq!(
            (r.state, r.pending.is_none()),
            (AccountState::Normal, true),
            "{user}"
        );
        assert_eq!(
            (r.owner.key.0, r.active.key.0),
            (second.spki.clone(), first.spki.clone())
        );
        assert_eq!(r.priorOwners.len(), 1);
        // The same pair twice in the record: the active key and a
        // replaced owner key
        assert_eq!(
            (r.priorOwners[0].key.0.clone(), r.priorOwners[0].verifier),
            (first.spki.clone(), r.active.verifier)
        );

        // INSIDE THE WINDOW the old key is still the active key: an
        // ordinary action signed with it is taken
        assert_eq!(
            run(&mut chain, &mut now, ordinary(user), &[&first]),
            as_auth_sig,
            "{user}"
        );
        // It is not the owner key: what needs the owner key is refused
        assert_eq!(
            run(
                &mut chain,
                &mut now,
                sig(user, "setActive", psio::to_pssz(&(other.spec(),))),
                &[&first]
            ),
            unauthorized(user, "setActive", "auth-sig")
        );
        assert_eq!(
            run(&mut chain, &mut now, ordinary(user), &[&first]),
            as_auth_sig,
            "{user}"
        );
        // A key that is neither is nothing, as before
        assert_eq!(
            run(&mut chain, &mut now, ordinary(user), &[&other]),
            unauthorized(user, "getAuthOf", "accounts")
        );
    }

    // And it is still a replaced owner key. FROM THE STATE NORMAL it
    // freezes the account
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig(USER, "freeze", Vec::new()),
            &[&first]
        ),
        ok
    );

    // In the other account it pauses first
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig(PAUSER, "pause", Vec::new()),
            &[&first]
        ),
        ok
    );
    let r = record(&mut chain, &mut now, &mut run, PAUSER);
    assert_eq!(r.state, AccountState::Paused);
    // PAUSED: `freeze` alone, from the owner key or a replaced owner key.
    // That the key is the active key too gives it nothing here: an
    // ordinary action signed with it is refused
    assert_eq!(
        run(&mut chain, &mut now, ordinary(PAUSER), &[&first]),
        unauthorized(PAUSER, "getAuthOf", "accounts")
    );
    // ... and as a replaced owner key it freezes FROM THE STATE PAUSED
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            sig(PAUSER, "freeze", Vec::new()),
            &[&first]
        ),
        ok
    );

    for user in [USER, PAUSER] {
        let r = record(&mut chain, &mut now, &mut run, user);
        assert_eq!(r.state, AccountState::Frozen, "{user}");
        // Frozen: nothing ordinary, by any key
        assert_eq!(
            run(&mut chain, &mut now, ordinary(user), &[&first]),
            unauthorized(user, "getAuthOf", "accounts")
        );
        assert_eq!(
            run(&mut chain, &mut now, ordinary(user), &[&second]),
            unauthorized(user, "getAuthOf", "accounts")
        );
    }
}

// A chain for the two cases below: `alice` and `bob`, who need no key, and
// `keyholder`, an account of auth-sig with an owner key and an active key
// whose recovery partner is alice.
fn auth_sig_chain_of_one_keyholder(name: &str, owner: &Key, active: &Key) -> Chain {
    Chain::with_transact(name, transact_wasm(), true, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        let new = |name: &str| {
            action(
                "accounts",
                "accounts",
                "newAccount",
                psio::to_pssz(&(
                    account(name),
                    account("auth-any"),
                    NewAccountMode::RequireNew,
                )),
            )
        };
        push(
            bc,
            boot,
            vec![
                action("accounts", "accounts", "init", Vec::new()),
                new("alice"),
                new("bob"),
                action(
                    "alice",
                    "auth-sig",
                    "newAccount",
                    psio::to_pssz(&(
                        account("keyholder"),
                        owner.spec(),
                        active.spec(),
                        Some(account("alice")),
                    )),
                ),
                action("transact", "transact", "finishBoot", Vec::new()),
            ],
        )
        .unwrap();
    })
}

/// What a sign-in asks of the account's auth service (r-transact, POST
/// /login): `checkAuthSys` for no action, with the claim a signer forms
/// for `key`. Asked by alice, as anybody may.
fn auth_sig_sign_in_question(user: &str, key: &Key) -> Action {
    action(
        "alice",
        "auth-sig",
        "checkAuthSys",
        psio::to_pssz(&(
            0u32,
            account(user),
            (AccountNumber::new(0), MethodNumber::new(0)),
            vec![Claim {
                verifier: checker(VERIFY_K1_WASM),
                rawData: key.spki.clone().into(),
            }],
        )),
    )
}

/// The `authSequence` of an account's row in the accounts service, asked
/// by alice
fn auth_sequence_question(user: &str) -> Action {
    action(
        "alice",
        "accounts",
        "getAccount",
        psio::to_pssz(&(account(user),)),
    )
}

// A FREEZE ENDS WHAT WAS GIVEN UNDER THE ACCOUNT'S KEYS BEFORE IT
// (gofractally/psibase#2817). A frozen account signs nobody in: its auth
// service answers no to a sign-in under any of its keys. What was given
// under those keys before (a sign-in's token; an acceptance of a staged
// transaction) counts only while the `authSequence` of the account's row
// in the accounts service is what it was then. So the freeze moves that
// number, as a replaced key does: whatever makes a NEW sign-in refused
// ends the old ones.
// FAULT (before this change): `freeze` left the number as it was. A token
// kept from before the freeze went on being the account at every read
// while the account itself could not sign in.
#[test]
fn auth_sig_a_freeze_moves_the_accounts_auth_sequence() {
    let (owner, active, owner2, active2) = (k1_key(31), k1_key(32), k1_key(33), k1_key(34));
    const USER: &str = "keyholder";
    let mut chain = auth_sig_chain_of_one_keyholder("auth-sig-freeze-sequence", &owner, &active);
    let mut now = seconds(status(&chain).head.unwrap().header.time);
    let mut nonce = 0u32;
    let mut run =
        |chain: &mut Chain, now: &mut i64, act: Action, keys: &[&Key]| -> Result<Vec<u8>, String> {
            let named = checker(VERIFY_K1_WASM);
            let (proofs, answer) = run_naming(chain, now, &mut nonce, named, act, keys);
            proofs.expect("proof");
            answer
        };
    let yes: Result<Vec<u8>, String> = Ok(psio::to_pssz(&true));
    let no: Result<Vec<u8>, String> = Ok(psio::to_pssz(&false));
    let ok: Result<Vec<u8>, String> = Ok(Vec::new());
    let sequence =
        |chain: &mut Chain,
         now: &mut i64,
         run: &mut dyn FnMut(&mut Chain, &mut i64, Action, &[&Key]) -> Result<Vec<u8>, String>|
         -> u64 {
            let answer = run(chain, now, auth_sequence_question(USER), &[]).unwrap();
            psio::from_pssz::<Option<Account>>(&answer)
                .unwrap()
                .unwrap()
                .authSequence
        };

    // Normal: a sign-in under the active key is taken
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            auth_sig_sign_in_question(USER, &active),
            &[]
        ),
        yes
    );
    let before = sequence(&mut chain, &mut now, &mut run);

    // The owner key freezes the account
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            action(USER, "auth-sig", "freeze", Vec::new()),
            &[&owner]
        ),
        ok
    );
    // DURING THE FREEZE a new sign-in is refused, under either key ...
    for key in [&active, &owner] {
        assert_eq!(
            run(
                &mut chain,
                &mut now,
                auth_sig_sign_in_question(USER, key),
                &[]
            ),
            no
        );
    }
    // ... and what was given before it is over: the number has moved
    let during = sequence(&mut chain, &mut now, &mut run);
    assert_ne!(during, before, "a freeze moves the account's authSequence");

    // AFTER IT: the partner gives the account new keys. The number is not
    // what it was before the freeze, nor what it was during it (the keys
    // are other keys now).
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            action(
                "alice",
                "auth-sig",
                "unfreezeWith",
                psio::to_pssz(&(account(USER), owner2.spec(), active2.spec()))
            ),
            &[]
        ),
        ok
    );
    let after = sequence(&mut chain, &mut now, &mut run);
    assert_ne!(after, before);
    assert_ne!(after, during);
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            auth_sig_sign_in_question(USER, &active2),
            &[]
        ),
        yes
    );
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            auth_sig_sign_in_question(USER, &active),
            &[]
        ),
        no
    );
}

// A PAUSE ENDS WHAT WAS GIVEN UNDER THE ACCOUNT'S KEYS BEFORE IT, TOO
// (gofractally/psibase#2817). A paused account signs nobody in: its auth
// service takes one thing while the pause lasts, `freeze` from an owner
// key. So the pause moves the account's `authSequence`, however it began:
// by `pause`, or by the request of a change that replaces no key (here: of
// the recovery partner). The keys are the same when the pause is over and
// sign in again: that is a new sign-in, and the number is not back at what
// it was.
// FAULT (before this change): a pause left the number as it was, and so
// did the request of a change that is not of the owner key. A token kept
// from before the pause went on being the account all through it.
#[test]
fn auth_sig_a_pause_moves_the_accounts_auth_sequence() {
    let (owner, active) = (k1_key(35), k1_key(36));
    const USER: &str = "keyholder";
    let mut chain = auth_sig_chain_of_one_keyholder("auth-sig-pause-sequence", &owner, &active);
    let mut now = seconds(status(&chain).head.unwrap().header.time);
    let mut nonce = 0u32;
    let mut run =
        |chain: &mut Chain, now: &mut i64, act: Action, keys: &[&Key]| -> Result<Vec<u8>, String> {
            let named = checker(VERIFY_K1_WASM);
            let (proofs, answer) = run_naming(chain, now, &mut nonce, named, act, keys);
            proofs.expect("proof");
            answer
        };
    let yes: Result<Vec<u8>, String> = Ok(psio::to_pssz(&true));
    let no: Result<Vec<u8>, String> = Ok(psio::to_pssz(&false));
    let ok: Result<Vec<u8>, String> = Ok(Vec::new());
    let sequence =
        |chain: &mut Chain,
         now: &mut i64,
         run: &mut dyn FnMut(&mut Chain, &mut i64, Action, &[&Key]) -> Result<Vec<u8>, String>|
         -> u64 {
            let answer = run(chain, now, auth_sequence_question(USER), &[]).unwrap();
            psio::from_pssz::<Option<Account>>(&answer)
                .unwrap()
                .unwrap()
                .authSequence
        };
    let sign_in = |key: &Key| auth_sig_sign_in_question(USER, key);
    let by_partner = |method: &str| {
        action(
            "alice",
            "auth-sig",
            method,
            psio::to_pssz(&(account(USER),)),
        )
    };

    // BY `pause`
    assert_eq!(run(&mut chain, &mut now, sign_in(&active), &[]), yes);
    let before = sequence(&mut chain, &mut now, &mut run);
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            action(USER, "auth-sig", "pause", Vec::new()),
            &[&owner]
        ),
        ok
    );
    // While it lasts a new sign-in is refused, under either key ...
    for key in [&active, &owner] {
        assert_eq!(run(&mut chain, &mut now, sign_in(key), &[]), no);
    }
    // ... and what was given before it is over: the number has moved
    let paused = sequence(&mut chain, &mut now, &mut run);
    assert_ne!(paused, before, "a pause moves the account's authSequence");
    // The partner ends the pause. The same keys sign in again, and the
    // number is not back at what it was before the pause.
    assert_eq!(run(&mut chain, &mut now, by_partner("endPause"), &[]), ok);
    assert_eq!(run(&mut chain, &mut now, sign_in(&active), &[]), yes);
    let resumed = sequence(&mut chain, &mut now, &mut run);
    assert_ne!(resumed, before);

    // BY THE REQUEST OF A CHANGE THAT REPLACES NO KEY: another partner
    assert_eq!(
        run(
            &mut chain,
            &mut now,
            action(
                USER,
                "auth-sig",
                "requestPartnerChange",
                psio::to_pssz(&(Some(account("bob")),))
            ),
            &[&owner]
        ),
        ok
    );
    for key in [&active, &owner] {
        assert_eq!(run(&mut chain, &mut now, sign_in(key), &[]), no);
    }
    let requested = sequence(&mut chain, &mut now, &mut run);
    assert_ne!(
        requested, resumed,
        "the request of a change pauses the account: the number moves"
    );
    // The partner says no to the change: the pause is over, the keys sign
    // in again
    assert_eq!(run(&mut chain, &mut now, by_partner("reject"), &[]), ok);
    assert_eq!(run(&mut chain, &mut now, sign_in(&active), &[]), yes);
    assert_ne!(sequence(&mut chain, &mut now, &mut run), resumed);
}

// ---------------------------------------------------------------------
// A NUMBERED NAME OF AN AUTH SERVICE'S OWN IS NOT MADE FOR WHOEVER ASKS.
// `accounts` holds a numbered name (`name+1` to `name+255`) to one rule:
// who asks for it is the name's base, or the base approved the name before
// in the same transaction (`preapproveAcc`). An auth service makes an
// account for anybody by asking `accounts` AS ITSELF, so for a numbered
// name of ITS OWN the first half of that rule holds whoever asked the
// service. A numbered name of a service is taken for a part of it (its
// query service is `+1`), so the service itself refuses to make one.

/// The auth service of the account `name`, or none where the name is no
/// account (what the accounts service answers bob)
fn made_on(chain: &mut Chain, name: &str) -> Option<AccountNumber> {
    let arguments = psio::to_pssz(&(account(name),));
    let answer = chain.call_started("bob", "accounts", "getAccount", arguments);
    psio::from_pssz::<Option<Account>>(&answer.unwrap())
        .unwrap()
        .map(|found| found.authService)
}

// auth-sig. FAULT (before this change): any account had `auth-sig` make
// `auth-sig+1` to `auth-sig+255`, each on keys of the asker's choice.
// (`newNamed` is no way to one: a spelling holds no `+`, and a name that
// is kept by its spelling is not this service's.)
#[test]
fn auth_sig_makes_no_numbered_name_of_its_own() {
    let mut chain = auth_sig_chain_of_one_keyholder("auth-sig-numbered", &k1_key(71), &k1_key(72));
    const WORDS: &str = "Subaccounts can only be created by the primary account";
    let key = k1_key(73);
    let asked = |chain: &mut Chain, sender: &str, name: &str| {
        let nobody: Option<AccountNumber> = None;
        let arguments = psio::to_pssz(&(account(name), key.spec(), key.spec(), nobody));
        chain.call_started(sender, "auth-sig", "newAccount", arguments)
    };
    let no_keys_of = |chain: &mut Chain, name: &str| {
        let arguments = psio::to_pssz(&(account(name),));
        refused_by(
            "auth-sig",
            chain.call_started("bob", "auth-sig", "canAuthUserSys", arguments),
            "sender does not have a public key",
        );
    };
    for name in ["auth-sig+1", "auth-sig+2", "auth-sig+255"] {
        // (the service's own number, with a number of 1 to 255 in its
        // last byte)
        assert_eq!(account(name).base(), account("auth-sig"));
        assert!(account(name).is_subaccount());
        for sender in ["alice", "bob"] {
            // THE FAULT
            refused_by("auth-sig", asked(&mut chain, sender, name), WORDS);
        }
        assert_eq!(made_on(&mut chain, name), None, "{name}");
        no_keys_of(&mut chain, name);
    }

    // A numbered name of ANOTHER account: refused by `accounts` in the
    // same words, whoever asks, the base itself included (who asks
    // `accounts` here is `auth-sig`, not the base). No keys stay.
    for sender in ["bob", "alice"] {
        refused_by("accounts", asked(&mut chain, sender, "alice+1"), WORDS);
        assert_eq!(made_on(&mut chain, "alice+1"), None);
        no_keys_of(&mut chain, "alice+1");
    }

    // (and a name that is no numbered name is made as before: one that
    // is its own number, as `newAccount` takes it)
    const NEW: &str = "holderone";
    assert!(!account(NEW).is_hashed());
    assert_eq!(asked(&mut chain, "alice", NEW), Ok(Vec::new()));
    assert_eq!(made_on(&mut chain, NEW), Some(account("auth-sig")));
}

// auth-delg. FAULT (before this change): any account had `auth-delg` make
// a numbered name of `auth-delg` that was no account yet, with an owner of
// the asker's choice.
// THE RULE DIFFERS FROM auth-sig's IN ONE THING. The accounts of a package
// are made THROUGH `auth-delg`: every install asks it for each account of
// the package, in the mode that takes an account that is there, and this
// service's own query service is `auth-delg+1`. So a numbered name of its
// own THAT IS AN ACCOUNT is met as any account that exists. What is
// refused is MAKING one: for anybody, its owner included, and also where
// the base approved the name before (this service cannot see an
// approval; the approval of another account's numbered name is seen by
// `accounts`, as before).
#[test]
fn auth_delg_makes_no_numbered_name_of_its_own() {
    const WORDS: &str = "Subaccounts can only be created by the primary account";
    const THERE: &str = "auth-delg+1";
    use NewAccountMode::{KeepExisting, MatchExisting, RequireNew};
    // A chain on which `auth-delg+1` is an account, made by its base, and
    // `auth-delg` is owned by alice (so a transaction may hold an action
    // sent as `auth-delg`: alice needs no key).
    let mut chain = Chain::with_transact("auth-delg-numbered", transact_wasm(), true, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        let new = |sender: &str, name: &str, auth: &str| {
            let arguments = psio::to_pssz(&(account(name), account(auth), RequireNew));
            action(sender, "accounts", "newAccount", arguments)
        };
        let owner = psio::to_pssz(&(account("alice"),));
        push(
            bc,
            boot,
            vec![
                action("accounts", "accounts", "init", Vec::new()),
                new("accounts", "alice", "auth-any"),
                new("accounts", "bob", "auth-any"),
                new("auth-delg", THERE, "auth-delg"),
                action("auth-delg", "auth-delg", "setOwner", owner),
                action("transact", "transact", "finishBoot", Vec::new()),
            ],
        )
        .unwrap();
    });
    let owned = |name: &str, owner: &str, mode: NewAccountMode| {
        let arguments = psio::to_pssz(&(account(name), account(owner), mode));
        action(owner, "auth-delg", "newAccount", arguments)
    };
    let asked = |chain: &mut Chain, name: &str, owner: &str, mode: NewAccountMode| {
        let arguments = psio::to_pssz(&(account(name), account(owner), mode));
        chain.call_started(owner, "auth-delg", "newAccount", arguments)
    };
    let owner_of = |chain: &mut Chain, name: &str| -> Option<AccountNumber> {
        let arguments = psio::to_pssz(&(account(name),));
        let answer = chain.call_started("bob", "auth-delg", "getOwner", arguments);
        psio::from_pssz(&answer.unwrap()).unwrap()
    };
    let approved_by = |base: &str, name: &str| {
        let arguments = psio::to_pssz(&(account(name),));
        action(base, "accounts", "preapproveAcc", arguments)
    };
    let made = Ok(psio::to_pssz(&true));
    let not_made = Ok(psio::to_pssz(&false));

    // THE FAULT: one that is no account is made for nobody, in no mode
    // (alice owns `auth-delg` here: not for its owner either)
    for name in ["auth-delg+2", "auth-delg+3", "auth-delg+255"] {
        assert_eq!(account(name).base(), account("auth-delg"));
        assert!(account(name).is_subaccount());
        for sender in ["bob", "alice"] {
            for mode in [RequireNew, MatchExisting, KeepExisting] {
                refused_by("auth-delg", asked(&mut chain, name, sender, mode), WORDS);
            }
        }
        assert_eq!(made_on(&mut chain, name), None, "{name}");
        assert_eq!(owner_of(&mut chain, name), None, "{name}");
    }

    // ... also where the base approved the name before in the same
    // transaction, as an install does for each numbered name of a package
    let bc = chain.block();
    bc.call_start_block().unwrap();
    assert_eq!(
        push(
            &bc,
            tapos_of(&chain, 5),
            vec![
                approved_by("auth-delg", "auth-delg+2"),
                owned("auth-delg+2", "alice", MatchExisting)
            ]
        ),
        Err(WORDS.to_string()),
        "a numbered name of auth-delg that its base approved"
    );
    // (the same two actions for a numbered name of ANOTHER account, which
    // its base approved: made, as before)
    assert_eq!(
        push(
            &bc,
            tapos_of(&chain, 5),
            vec![
                approved_by("alice", "alice+1"),
                owned("alice+1", "alice", MatchExisting)
            ]
        ),
        Ok(vec![Vec::new(), psio::to_pssz(&true)]),
        "a numbered name of alice that alice approved"
    );
    chain.finish(bc);
    assert_eq!(made_on(&mut chain, "auth-delg+2"), None);
    assert_eq!(made_on(&mut chain, "alice+1"), Some(account("auth-delg")));
    assert_eq!(owner_of(&mut chain, "alice+1"), Some(account("alice")));

    // ONE THAT IS AN ACCOUNT is met as any account that exists: what an
    // install asks again each time this service's package is installed.
    // Nothing is made, and nobody becomes its owner by asking.
    assert_eq!(made_on(&mut chain, THERE), Some(account("auth-delg")));
    for sender in ["bob", "alice"] {
        for mode in [MatchExisting, KeepExisting] {
            assert_eq!(
                asked(&mut chain, THERE, sender, mode),
                not_made,
                "{sender}, {mode:?}"
            );
        }
        refused_by(
            "accounts",
            asked(&mut chain, THERE, sender, RequireNew),
            "account already exists",
        );
    }
    assert_eq!(owner_of(&mut chain, THERE), None);

    // A numbered name of ANOTHER account that nobody approved: refused by
    // `accounts` in the same words, whoever asks, the base itself included
    // (who asks `accounts` here is `auth-delg`, not the base).
    for sender in ["bob", "alice"] {
        refused_by(
            "accounts",
            asked(&mut chain, "alice+2", sender, RequireNew),
            WORDS,
        );
        assert_eq!(made_on(&mut chain, "alice+2"), None);
        assert_eq!(owner_of(&mut chain, "alice+2"), None);
    }

    // (and a name that is no numbered name is made as before)
    assert_eq!(asked(&mut chain, "ownedone", "alice", RequireNew), made);
    assert_eq!(made_on(&mut chain, "ownedone"), Some(account("auth-delg")));
    assert_eq!(owner_of(&mut chain, "ownedone"), Some(account("alice")));
}

// auth-multi. FAULT (before this change): any account had `auth-multi`
// make a numbered name of `auth-multi` as a shared account whose only
// member is the asker. (Its query service, `auth-multi+1`, is an account
// of `auth-delg` that is made with the service's package: not through
// this action. So the rule is auth-sig's: refused first, whoever asks.)
#[test]
fn auth_multi_makes_no_numbered_name_of_its_own() {
    const WORDS: &str = "Subaccounts can only be created by the primary account";
    let (mut chain, mut now) = multi_chain("auth-multi-numbered", Vec::new());
    for name in ["alice", "bob"] {
        plain_account(&mut chain, &mut now, name);
    }
    // (one approval needed, of the one member the asker is; nobody invited)
    let asked = |chain: &mut Chain, now: &mut i64, sender: &str, name: &str| {
        let invited: Vec<(AccountNumber, u8)> = Vec::new();
        let arguments = psio::to_pssz(&(account(name), 1u8, 1u8, invited));
        by_itself(
            chain,
            now,
            action(sender, "auth-multi", "newAccount", arguments),
        )
    };
    for name in ["auth-multi+1", "auth-multi+2", "auth-multi+255"] {
        assert_eq!(account(name).base(), account("auth-multi"));
        assert!(account(name).is_subaccount());
        for sender in ["alice", "bob"] {
            // THE FAULT
            refused_by(
                "auth-multi",
                asked(&mut chain, &mut now, sender, name),
                WORDS,
            );
        }
        assert_eq!(made_on(&mut chain, name), None, "{name}");
        assert_eq!(multi_record(&chain, name), None, "{name}");
    }

    // A numbered name of ANOTHER account: refused by `accounts` in the
    // same words, whoever asks, the base itself included (who asks
    // `accounts` here is `auth-multi`, not the base). No record stays.
    for sender in ["bob", "alice"] {
        refused_by(
            "accounts",
            asked(&mut chain, &mut now, sender, "alice+1"),
            WORDS,
        );
        assert_eq!(made_on(&mut chain, "alice+1"), None);
        assert_eq!(multi_record(&chain, "alice+1"), None);
    }

    // (and a name that is no numbered name is made as before: a shared
    // account whose one member is who asked)
    const NEW: &str = "sharedone";
    assert!(!account(NEW).is_hashed());
    assert_eq!(asked(&mut chain, &mut now, "alice", NEW), Ok(Vec::new()));
    assert_eq!(made_on(&mut chain, NEW), Some(account("auth-multi")));
    let members: Option<Vec<Option<AccountNumber>>> = multi_record(&chain, NEW)
        .map(|record| record.members.iter().map(|one| one.account).collect());
    assert_eq!(members, Some(vec![Some(account("alice"))]));
}

const AUTH_DYN_WASM: &[u8] = include_bytes!("data/auth-dyn-service.wasm");

/// `auth-dyn`'s `Management`, member for member as the service declares
/// it: it packs the same.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct DynManagement {
    account: AccountNumber,
    manager: AccountNumber,
}

/// Who `auth-dyn` keeps as the manager of this account
fn dyn_manager(chain: &Chain, name: &str) -> Option<AccountNumber> {
    let mut at = psio::to_key(&(account("auth-dyn"), 0u16, 0u8));
    at.extend_from_slice(&psio::to_key(&account(name)));
    chain
        .block()
        .db
        .kv_get_raw(DbId::Service, &at)
        .unwrap()
        .map(|row| psio::from_pssz::<DynManagement>(&row.to_vec()).unwrap())
        .map(|kept| kept.manager)
}

// auth-dyn. FAULT (before this change): any account had `auth-dyn` make a
// numbered name of `auth-dyn` with the asker as its manager. (Its query
// service, `auth-dyn+1`, is an account of `auth-delg` that is made with
// the service's package: not through this action. So the rule is
// auth-sig's: refused first, whoever asks.)
#[test]
fn auth_dyn_makes_no_numbered_name_of_its_own() {
    const WORDS: &str = "Subaccounts can only be created by the primary account";
    let services = vec![("auth-dyn", 0, AUTH_DYN_WASM.to_vec())];
    let mut chain =
        Chain::with_services("auth-dyn-numbered", transact_wasm(), true, services, |bc| {
            let boot = Tapos {
                expiration: TimePointSec::from_ticks(3),
                ..Default::default()
            };
            let new = |name: &str| {
                let arguments = psio::to_pssz(&(
                    account(name),
                    account("auth-any"),
                    NewAccountMode::RequireNew,
                ));
                action("accounts", "accounts", "newAccount", arguments)
            };
            push(
                bc,
                boot,
                vec![
                    action("accounts", "accounts", "init", Vec::new()),
                    new("alice"),
                    new("bob"),
                    action("transact", "transact", "finishBoot", Vec::new()),
                ],
            )
            .unwrap();
        });
    let asked = |chain: &mut Chain, sender: &str, name: &str| {
        let arguments = psio::to_pssz(&(account(name),));
        chain.call_started(sender, "auth-dyn", "newAccount", arguments)
    };
    for name in ["auth-dyn+1", "auth-dyn+2", "auth-dyn+255"] {
        assert_eq!(account(name).base(), account("auth-dyn"));
        assert!(account(name).is_subaccount());
        for sender in ["alice", "bob"] {
            // THE FAULT
            refused_by("auth-dyn", asked(&mut chain, sender, name), WORDS);
        }
        assert_eq!(made_on(&mut chain, name), None, "{name}");
        assert_eq!(dyn_manager(&chain, name), None, "{name}");
    }

    // A numbered name of ANOTHER account: refused by `accounts` in the
    // same words, whoever asks, the base itself included (who asks
    // `accounts` here is `auth-dyn`, not the base). No manager stays.
    for sender in ["bob", "alice"] {
        refused_by("accounts", asked(&mut chain, sender, "alice+1"), WORDS);
        assert_eq!(made_on(&mut chain, "alice+1"), None);
        assert_eq!(dyn_manager(&chain, "alice+1"), None);
    }

    // (and a name that is no numbered name is made as before: its
    // manager is who asked)
    const NEW: &str = "tendedone";
    assert!(!account(NEW).is_hashed());
    assert_eq!(asked(&mut chain, "alice", NEW), Ok(Vec::new()));
    assert_eq!(made_on(&mut chain, NEW), Some(account("auth-dyn")));
    assert_eq!(dyn_manager(&chain, NEW), Some(account("alice")));
}

// ---------------------------------------------------------------------
// verify-bls: one key, several keys' sum, and the proof of possession.

#[test]
fn verify_bls_accepts_and_refuses() {
    use blst::min_pk::{AggregateSignature, SecretKey};
    const SIGNATURE_TAG: &[u8] = b"BLS_SIG_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_";
    const POSSESSION_TAG: &[u8] = b"BLS_POP_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_";
    let mut chain = Chain::with_transact(
        "verify-bls",
        wat::parse_str(TRANSACT_WAT).unwrap(),
        true,
        |_| {},
    );
    // Each action as the node runs the code a claim names: by the hash
    // of the stored code
    let named = checker(VERIFY_BLS_WASM);
    let mut call = |method: &str, args: Vec<u8>| {
        chain.act(
            DbMode::verify(),
            psibase::action_by_hash(&named, MethodNumber::from(method), &args),
        )
    };
    let secrets: Vec<SecretKey> = (1u8..=3)
        .map(|seed| SecretKey::key_gen(&[seed; 32], &[]).unwrap())
        .collect();
    let keys: Vec<Vec<u8>> = secrets
        .iter()
        .map(|secret| secret.sk_to_pk().compress().to_vec())
        .collect();
    let signatures: Vec<_> = secrets
        .iter()
        .map(|secret| secret.sign(&HASH, SIGNATURE_TAG, &[]))
        .collect();
    // (a claim names the code, as the claim the node hands a checker does)
    let claim = |key: &[u8]| Claim {
        verifier: named,
        rawData: key.to_vec().into(),
    };
    // (each action accepts by answering `true`, the one byte 01)
    let ok: Result<Vec<u8>, String> = Ok(vec![1]);
    let invalid = "signature invalid";
    let bad_key = "invalid public key";
    let mut infinity_key = vec![0u8; 48];
    infinity_key[0] = 0xc0;
    let mut infinity_signature = vec![0u8; 96];
    infinity_signature[0] = 0xc0;

    // verifySys
    let proof = signatures[0].compress().to_vec();
    assert_eq!(
        call(
            "verifySys",
            psio::to_pssz(&(HASH, claim(&keys[0]), proof.clone()))
        ),
        Ok(vec![1])
    );
    refused_by(
        "verify-bls",
        call(
            "verifySys",
            psio::to_pssz(&([0x5bu8; 32], claim(&keys[0]), proof.clone())),
        ),
        invalid,
    );
    refused_by(
        "verify-bls",
        call(
            "verifySys",
            psio::to_pssz(&(HASH, claim(&keys[1]), proof.clone())),
        ),
        invalid,
    );
    refused_by(
        "verify-bls",
        call(
            "verifySys",
            psio::to_pssz(&(HASH, claim(&keys[0][..47]), proof.clone())),
        ),
        bad_key,
    );
    refused_by(
        "verify-bls",
        call(
            "verifySys",
            psio::to_pssz(&(HASH, claim(&infinity_key), proof.clone())),
        ),
        bad_key,
    );
    // The uncompressed form, and a coordinate that is no field element
    let uncompressed = secrets[0].sk_to_pk().serialize().to_vec();
    refused_by(
        "verify-bls",
        call(
            "verifySys",
            psio::to_pssz(&(HASH, claim(&uncompressed), proof.clone())),
        ),
        bad_key,
    );
    refused_by(
        "verify-bls",
        call(
            "verifySys",
            psio::to_pssz(&(HASH, claim(&uncompressed[..48]), proof.clone())),
        ),
        bad_key,
    );
    refused_by(
        "verify-bls",
        call(
            "verifySys",
            psio::to_pssz(&(HASH, claim(&[0xffu8; 48]), proof.clone())),
        ),
        bad_key,
    );
    refused_by(
        "verify-bls",
        call(
            "verifySys",
            psio::to_pssz(&(HASH, claim(&keys[0]), proof[..95].to_vec())),
        ),
        invalid,
    );
    refused_by(
        "verify-bls",
        call(
            "verifySys",
            psio::to_pssz(&(HASH, claim(&keys[0]), infinity_signature.clone())),
        ),
        invalid,
    );
    refused_by(
        "verify-bls",
        call(
            "verifySys",
            psio::to_pssz(&(HASH, claim(&keys[0]), vec![0xffu8; 96])),
        ),
        invalid,
    );
    // The key is looked at first
    refused_by(
        "verify-bls",
        call(
            "verifySys",
            psio::to_pssz(&(HASH, claim(&infinity_key), infinity_signature.clone())),
        ),
        bad_key,
    );

    // verifyAgg: one signature of the hash by the sum of the keys
    let all = AggregateSignature::aggregate(&signatures.iter().collect::<Vec<_>>(), false)
        .unwrap()
        .to_signature()
        .compress()
        .to_vec();
    assert_eq!(
        call(
            "verifyAgg",
            psio::to_pssz(&(HASH, keys.clone(), all.clone()))
        ),
        ok
    );
    assert_eq!(
        call(
            "verifyAgg",
            psio::to_pssz(&(HASH, vec![keys[0].clone()], proof.clone()))
        ),
        ok
    );
    refused_by(
        "verify-bls",
        call(
            "verifyAgg",
            psio::to_pssz(&(HASH, keys[..2].to_vec(), all.clone())),
        ),
        invalid,
    );
    refused_by(
        "verify-bls",
        call(
            "verifyAgg",
            psio::to_pssz(&(HASH, Vec::<Vec<u8>>::new(), all.clone())),
        ),
        "no public keys",
    );
    refused_by(
        "verify-bls",
        call(
            "verifyAgg",
            psio::to_pssz(&(
                HASH,
                vec![keys[0].clone(), infinity_key.clone()],
                all.clone(),
            )),
        ),
        bad_key,
    );
    // A key and its negative add up to nothing
    let mut negative = keys[0].clone();
    negative[0] ^= 0x20;
    refused_by(
        "verify-bls",
        call(
            "verifyAgg",
            psio::to_pssz(&(HASH, vec![keys[0].clone(), negative], all.clone())),
        ),
        bad_key,
    );

    // verifyPop: the account's number, low byte first, and the key, under
    // the possession tag
    let who = account("alice");
    let mut message = who.value.to_le_bytes().to_vec();
    message.extend_from_slice(&keys[0]);
    let possession = secrets[0]
        .sign(&message, POSSESSION_TAG, &[])
        .compress()
        .to_vec();
    assert_eq!(
        call(
            "verifyPop",
            psio::to_pssz(&(who, keys[0].clone(), possession.clone()))
        ),
        Ok(vec![1])
    );
    refused_by(
        "verify-bls",
        call(
            "verifyPop",
            psio::to_pssz(&(account("bob"), keys[0].clone(), possession.clone())),
        ),
        invalid,
    );
    refused_by(
        "verify-bls",
        call(
            "verifyPop",
            psio::to_pssz(&(who, keys[1].clone(), possession.clone())),
        ),
        invalid,
    );
    // A signature under the other tag is not a proof of possession
    let other_tag = secrets[0]
        .sign(&message, SIGNATURE_TAG, &[])
        .compress()
        .to_vec();
    refused_by(
        "verify-bls",
        call(
            "verifyPop",
            psio::to_pssz(&(who, keys[0].clone(), other_tag)),
        ),
        invalid,
    );
}

// ---------------------------------------------------------------------
// THE SDK CONFORMANCE PAIR: one service written once with each SDK
// (rust/node/conformance/sdk, and its C++ twin), the same actions and
// tables. One script is run against each module that is there
// (tests/data/sdkconform-rs.wasm, sdkconform-cpp.wasm); every answer,
// refusal text and row of one must be those of the other, and some are
// fixed here.

/// What the script saw: one line for each step
fn sdk_conform_script(code: &[u8], round: u32) -> Vec<String> {
    let mut chain = Chain::with_services(
        "sdkconform",
        wat::parse_str(TRANSACT_WAT).unwrap(),
        false,
        vec![
            ("sdkconform", 0, code.to_vec()),
            ("sdkpeer", 0, code.to_vec()),
        ],
        |_| {},
    );
    let seen: std::cell::RefCell<Vec<String>> = Default::default();
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    // A step: the answer's bytes, or the refusal. Of a refusal for bytes
    // that do not decode only the part before the codec's own detail is
    // kept (each SDK's codec words it its own way).
    let step = |chain: &mut Chain,
                what: &str,
                sender: &str,
                method: &str,
                args: Vec<u8>,
                as_given: bool| {
        let action = Action {
            sender: account(sender),
            service: account("sdkconform"),
            method: MethodNumber::from(method),
            rawData: args.into(),
        };
        let result = if as_given {
            chain.act_as_given(DbMode::transaction(), action)
        } else {
            chain.act(DbMode::transaction(), action)
        };
        let line = match result {
            Ok(bytes) => format!("{what}: ok {}", hex(&bytes)),
            Err(error) => {
                let marker = "invalid argument encoding for ";
                match error.find(marker) {
                    Some(at) => {
                        let rest = &error[at + marker.len()..];
                        let method = rest.split(':').next().unwrap_or("");
                        format!("{what}: refused {}{marker}{method}: <detail>", &error[..at])
                    }
                    None => format!("{what}: refused {error}"),
                }
            }
        };
        seen.borrow_mut().push(line);
    };
    let name = |text: &str| MethodNumber::from(text);
    let me = account("sdkconform");
    let peer = account("sdkpeer");

    // 1. Arguments and the return value
    let tuple = (
        7u8,
        70_000u32,
        u64::MAX,
        String::from("héllo"),
        Some(5u32),
        vec![
            (account("alice"), String::from("a")),
            (account("bob"), String::new()),
        ],
    );
    step(
        &mut chain,
        "echo",
        "alice",
        "echo",
        psio::to_pssz(&tuple),
        false,
    );
    let empty = (
        0u8,
        0u32,
        0u64,
        String::new(),
        None::<u32>,
        Vec::<(AccountNumber, String)>::new(),
    );
    step(
        &mut chain,
        "echo empty",
        "alice",
        "echo",
        psio::to_pssz(&empty),
        false,
    );
    // 2, 3, 4. No arguments; bytes that do not decode; no such method
    step(&mut chain, "nothing 00", "alice", "nothing", vec![0], true);
    step(
        &mut chain,
        "nothing no bytes",
        "alice",
        "nothing",
        Vec::new(),
        true,
    );
    step(
        &mut chain,
        "nothing junk",
        "alice",
        "nothing",
        b"junk".to_vec(),
        true,
    );
    step(
        &mut chain,
        "echo junk",
        "alice",
        "echo",
        vec![0xff; 5],
        true,
    );
    step(
        &mut chain,
        "echo no bytes",
        "alice",
        "echo",
        Vec::new(),
        true,
    );
    step(
        &mut chain,
        "unknown",
        "alice",
        "nosuchmethod",
        vec![0],
        true,
    );
    step(
        &mut chain,
        "unknown junk",
        "alice",
        "nosuchmethod",
        b"junk".to_vec(),
        true,
    );
    // 7. Who
    step(&mut chain, "who", "alice", "who", Vec::new(), false);
    // 8. Calls, re-entry and the order of the refusals
    step(
        &mut chain,
        "callEcho",
        "alice",
        "callEcho",
        psio::to_pssz(&(peer, String::from("through a call"))),
        false,
    );
    step(
        &mut chain,
        "callSelf",
        "alice",
        "callSelf",
        Vec::new(),
        false,
    );
    step(
        &mut chain,
        "callSelfAllowed",
        "alice",
        "callSelfAllowed",
        Vec::new(),
        false,
    );
    step(
        &mut chain,
        "reenter unknown",
        "alice",
        "reenter",
        psio::to_pssz(&(name("nosuchmethod"), vec![0u8], false)),
        false,
    );
    step(
        &mut chain,
        "reenter junk",
        "alice",
        "reenter",
        psio::to_pssz(&(name("echo"), vec![0xffu8; 5], false)),
        false,
    );
    step(
        &mut chain,
        "reenter allowed unknown",
        "alice",
        "reenter",
        psio::to_pssz(&(name("nosuchmethod"), vec![0u8], true)),
        false,
    );
    step(
        &mut chain,
        "reenter allowed junk",
        "alice",
        "reenter",
        psio::to_pssz(&(name("echo"), vec![0xffu8; 5], true)),
        false,
    );
    step(
        &mut chain,
        "reenter allowed nothing",
        "alice",
        "reenter",
        psio::to_pssz(&(name("nothing"), vec![0u8], true)),
        false,
    );
    // 9, 10. Failures
    step(
        &mut chain,
        "fail",
        "alice",
        "fail",
        psio::to_pssz(&(String::from("my own text"),)),
        false,
    );
    step(
        &mut chain,
        "callFail",
        "alice",
        "callFail",
        psio::to_pssz(&(peer, String::from("the callee's text"))),
        false,
    );
    step(
        &mut chain,
        "check true",
        "alice",
        "check",
        psio::to_pssz(&(true, String::from("unused"))),
        false,
    );
    step(
        &mut chain,
        "check false",
        "alice",
        "check",
        psio::to_pssz(&(false, String::from("the check's text"))),
        false,
    );
    // 11. Return values of some sizes, here and through a call
    for n in [0u32, 1, 255, 256, 257, 65_536, 300_000] {
        let action = Action {
            sender: account("alice"),
            service: me,
            method: name("big"),
            rawData: psio::to_pssz(&(n,)).into(),
        };
        let line = match chain.act(DbMode::transaction(), action) {
            Ok(bytes) => format!(
                "big {n}: ok {} bytes, sha256 {}",
                bytes.len(),
                hex(&psibase::sha256(&bytes))
            ),
            Err(error) => format!("big {n}: refused {error}"),
        };
        seen.borrow_mut().push(line);
        step(
            &mut chain,
            &format!("callBig {n}"),
            "alice",
            "callBig",
            psio::to_pssz(&(peer, n)),
            false,
        );
    }
    // 13. The status row (the block's number and time differ by step: only
    // that it answers)
    let status = chain.act(
        DbMode::transaction(),
        Action {
            sender: account("alice"),
            service: me,
            method: name("status"),
            rawData: Vec::new().into(),
        },
    );
    seen.borrow_mut().push(format!(
        "status: {}",
        if status.is_ok_and(|bytes| bytes.len() == 13) {
            "ok, 13 bytes"
        } else {
            "NOT as expected"
        }
    ));

    // 5, 6. The table
    for (id, owner, note) in [
        (5u32, "alice", "five"),
        (1, "bob", "one"),
        (3, "alice", "three"),
        (2, "carol", ""),
        (4, "bob", "four"),
    ] {
        step(
            &mut chain,
            &format!("put {id}"),
            "alice",
            "put",
            psio::to_pssz(&(id, account(owner), String::from(note))),
            false,
        );
    }
    step(
        &mut chain,
        "nextPut",
        "alice",
        "nextPut",
        psio::to_pssz(&(0u32,)),
        false,
    );
    step(
        &mut chain,
        "get 3",
        "alice",
        "get",
        psio::to_pssz(&(3u32,)),
        false,
    );
    step(
        &mut chain,
        "get 9",
        "alice",
        "get",
        psio::to_pssz(&(9u32,)),
        false,
    );
    step(
        &mut chain,
        "byOwner alice",
        "alice",
        "byOwner",
        psio::to_pssz(&(account("alice"),)),
        false,
    );
    step(
        &mut chain,
        "byOwner nobody",
        "alice",
        "byOwner",
        psio::to_pssz(&(account("nobody"),)),
        false,
    );
    for (lower, upper, reverse, limit) in [
        (0u32, u32::MAX, false, 100u32),
        (0, u32::MAX, true, 100),
        (2, 4, false, 100),
        (2, 4, true, 100),
        (2, 5, true, 2),
        (0, u32::MAX, false, 2),
        (0, u32::MAX, false, 0),
        (6, 9, false, 100),
        (6, 9, true, 100),
        (3, 3, false, 100),
        (5, u32::MAX, false, 100),
    ] {
        step(
            &mut chain,
            &format!("range {lower}..{upper} reverse={reverse} limit={limit}"),
            "alice",
            "range",
            psio::to_pssz(&(lower, upper, reverse, limit)),
            false,
        );
    }
    // 6. Another owner for a row that is there
    step(
        &mut chain,
        "put 3 again",
        "alice",
        "put",
        psio::to_pssz(&(3u32, account("bob"), String::from("three, moved"))),
        false,
    );
    step(
        &mut chain,
        "byOwner alice after",
        "alice",
        "byOwner",
        psio::to_pssz(&(account("alice"),)),
        false,
    );
    step(
        &mut chain,
        "byOwner bob after",
        "alice",
        "byOwner",
        psio::to_pssz(&(account("bob"),)),
        false,
    );
    // A long key in the third index: 100 bytes of note, and 200
    step(
        &mut chain,
        "put long 100",
        "alice",
        "put",
        psio::to_pssz(&(6u32, account("alice"), "n".repeat(100))),
        false,
    );
    step(
        &mut chain,
        "put long 200",
        "alice",
        "put",
        psio::to_pssz(&(7u32, account("alice"), "n".repeat(200))),
        false,
    );
    step(
        &mut chain,
        "range after long",
        "alice",
        "range",
        psio::to_pssz(&(6u32, 8u32, false, 100u32)),
        false,
    );
    // The singleton
    step(
        &mut chain,
        "oneGet none",
        "alice",
        "oneGet",
        Vec::new(),
        false,
    );
    step(
        &mut chain,
        "onePut",
        "alice",
        "onePut",
        psio::to_pssz(&(77u64,)),
        false,
    );
    step(&mut chain, "oneGet", "alice", "oneGet", Vec::new(), false);
    // Only if new, only if there
    step(
        &mut chain,
        "putExisting none",
        "alice",
        "putExisting",
        psio::to_pssz(&(b"k".to_vec(), b"v0".to_vec())),
        false,
    );
    step(
        &mut chain,
        "putNew",
        "alice",
        "putNew",
        psio::to_pssz(&(b"k".to_vec(), b"v1".to_vec())),
        false,
    );
    step(
        &mut chain,
        "putNew again",
        "alice",
        "putNew",
        psio::to_pssz(&(b"k".to_vec(), b"v2".to_vec())),
        false,
    );
    step(
        &mut chain,
        "putExisting",
        "alice",
        "putExisting",
        psio::to_pssz(&(b"k".to_vec(), b"v3".to_vec())),
        false,
    );
    // 12. Events
    step(
        &mut chain,
        "emit",
        "alice",
        "emit",
        psio::to_pssz(&(9u32, String::from("an event"))),
        false,
    );

    // THE ROWS as they lie under the service's prefix, every table and
    // index, and what a handle reads of one
    let rows = |chain: &Chain, what: &str| {
        let bc = chain.block();
        let prefix = me.value.to_be_bytes().to_vec();
        let mut key = prefix.clone();
        let mut count = 0;
        while let Some(row) = bc
            .db
            .kv_greater_equal_raw(DbId::Service, &key, prefix.len())
            .unwrap()
        {
            let (found, value) = (row.key, row.value);
            seen.borrow_mut().push(format!(
                "{what} row {} = {}",
                hex(&found[prefix.len()..]),
                hex(&value)
            ));
            key = found.to_vec();
            key.push(0);
            count += 1;
        }
        seen.borrow_mut().push(format!("{what}: {count} rows"));
    };
    rows(&chain, "full");
    let mut first = Vec::new();
    first.extend_from_slice(&[0, 0, 0]);
    first.extend_from_slice(&3u32.to_be_bytes());
    step(
        &mut chain,
        "readRaw",
        "alice",
        "readRaw",
        psio::to_pssz(&(DbId::Service as u32, me.value.to_be_bytes().to_vec(), first)),
        false,
    );
    // Removals: one row, a range, the singleton
    step(
        &mut chain,
        "remove 1",
        "alice",
        "remove",
        psio::to_pssz(&(1u32,)),
        false,
    );
    step(
        &mut chain,
        "remove 1 again",
        "alice",
        "remove",
        psio::to_pssz(&(1u32,)),
        false,
    );
    step(
        &mut chain,
        "removeRange 3..7",
        "alice",
        "removeRange",
        psio::to_pssz(&(3u32, 7u32)),
        false,
    );
    step(
        &mut chain,
        "removeRange none",
        "alice",
        "removeRange",
        psio::to_pssz(&(3u32, 7u32)),
        false,
    );
    step(
        &mut chain,
        "oneRemove",
        "alice",
        "oneRemove",
        Vec::new(),
        false,
    );
    step(
        &mut chain,
        "oneGet after",
        "alice",
        "oneGet",
        Vec::new(),
        false,
    );
    rows(&chain, "after removals");
    if round < 2 {
        return seen.into_inner();
    }

    // THE SECOND ROUND (its lines follow the first round's)
    seen.borrow_mut().push("second round".to_string());
    // 3. Two more kinds of bytes that do not decode: a valid argument
    // list with a byte after it, and one whose heap starts a byte late
    let valid = psio::to_pssz(&tuple);
    let mut trailing = valid.clone();
    trailing.push(0xaa);
    // (In PSSZ a byte after the last variable-size member is that
    // member's: the last text, "", becomes the one byte aa, which is no
    // UTF-8.)
    step(
        &mut chain,
        "echo last text not UTF-8",
        "alice",
        "echo",
        trailing,
        true,
    );
    // A byte after arguments that are all of fixed size belongs to nothing
    let mut after = psio::to_pssz(&(1u32, 9u32, false, 5u32));
    after.push(0xaa);
    step(
        &mut chain,
        "range with a byte after its arguments",
        "alice",
        "range",
        after,
        true,
    );
    let mut gap = valid.clone();
    let fixed = 4 + u32::from_le_bytes(gap[..4].try_into().unwrap()) as usize;
    for at in [fixed - 12, fixed - 8, fixed - 4] {
        let offset = u32::from_le_bytes(gap[at..at + 4].try_into().unwrap()) + 1;
        gap[at..at + 4].copy_from_slice(&offset.to_le_bytes());
    }
    gap.insert(fixed, 0);
    step(
        &mut chain,
        "echo heap a byte late",
        "alice",
        "echo",
        gap,
        true,
    );
    // 15. A secondary key that two rows would share
    step(
        &mut chain,
        "tagPut 1 red",
        "alice",
        "tagPut",
        psio::to_pssz(&(1u32, String::from("red"))),
        false,
    );
    step(
        &mut chain,
        "tagPut 2 blue",
        "alice",
        "tagPut",
        psio::to_pssz(&(2u32, String::from("blue"))),
        false,
    );
    step(
        &mut chain,
        "tagPut 3 red",
        "alice",
        "tagPut",
        psio::to_pssz(&(3u32, String::from("red"))),
        false,
    );
    step(
        &mut chain,
        "tagPut 1 red again",
        "alice",
        "tagPut",
        psio::to_pssz(&(1u32, String::from("red"))),
        false,
    );
    step(
        &mut chain,
        "tagPut 1 blue",
        "alice",
        "tagPut",
        psio::to_pssz(&(1u32, String::from("blue"))),
        false,
    );
    step(
        &mut chain,
        "tagPut 1 green",
        "alice",
        "tagPut",
        psio::to_pssz(&(1u32, String::from("green"))),
        false,
    );
    step(
        &mut chain,
        "tagPut 3 red now",
        "alice",
        "tagPut",
        psio::to_pssz(&(3u32, String::from("red"))),
        false,
    );
    // 16. Raw rows, and ranges of them removed by the host
    for key in [&b"a"[..], b"b", b"ba", b"c", b"d", b"e"] {
        step(
            &mut chain,
            &format!("rawPut {}", String::from_utf8_lossy(key)),
            "alice",
            "rawPut",
            psio::to_pssz(&(key.to_vec(), key.to_vec())),
            false,
        );
    }
    let remove = |chain: &mut Chain, lower: &[u8], upper: &[u8], max: u32| {
        let what = format!(
            "rawRemoveRange {:?}..{:?} at most {max}",
            String::from_utf8_lossy(lower),
            String::from_utf8_lossy(upper)
        );
        step(
            chain,
            &what,
            "alice",
            "rawRemoveRange",
            psio::to_pssz(&(lower.to_vec(), upper.to_vec(), max)),
            false,
        );
    };
    remove(&mut chain, b"b", b"c", 10);
    remove(&mut chain, b"b", b"c", 10);
    remove(&mut chain, b"c", b"e", 2);
    remove(&mut chain, b"", b"", 1);
    remove(&mut chain, b"", b"", 10);
    remove(&mut chain, b"", b"", 10);
    // 17. Who is asking, after a call returned
    step(
        &mut chain,
        "callThenWho",
        "alice",
        "callThenWho",
        psio::to_pssz(&(peer,)),
        false,
    );
    // 18. The service calling itself, to the chain's depth and past it
    for depth in [0u32, 1, 2, 3, 4, 5, 11, 12, 13, 14, 15] {
        step(
            &mut chain,
            &format!("nest {depth}"),
            "alice",
            "nest",
            psio::to_pssz(&(depth,)),
            false,
        );
    }
    rows(&chain, "second round");
    seen.into_inner()
}

/// The second round of the pair. The C++ twin is compared when the module
/// in tests/data has the round's actions.
#[test]
fn the_sdks_agree_in_the_second_round() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let second = |code: &[u8]| -> Vec<String> {
        let lines = sdk_conform_script(code, 2);
        let at = lines
            .iter()
            .position(|line| line == "second round")
            .unwrap();
        lines[at + 1..].to_vec()
    };
    let rust = second(&std::fs::read(data.join("sdkconform-rs.wasm")).unwrap());
    for line in &rust {
        println!("{line}");
    }
    let cpp = data.join("sdkconform-cpp.wasm");
    if cpp.exists() {
        let cpp = second(&std::fs::read(cpp).unwrap());
        if cpp
            .iter()
            .any(|line| line == "tagPut 1 red: refused unknown service action: tagput")
        {
            println!(
                "(tests/data/sdkconform-cpp.wasm has no second round yet: the Rust service alone)"
            );
            return;
        }
        for (i, (r, c)) in rust.iter().zip(&cpp).enumerate() {
            assert_eq!(
                r, c,
                "step {i}: the Rust service (left) and the C++ service (right) differ"
            );
        }
        assert_eq!(rust.len(), cpp.len());
    }
}

#[test]
fn the_sdks_agree() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let rust = sdk_conform_script(&std::fs::read(data.join("sdkconform-rs.wasm")).unwrap(), 1);
    for line in &rust {
        println!("{line}");
    }
    let line = |what: &str| -> &str {
        let start = format!("{what}: ");
        rust.iter()
            .find_map(|line| line.strip_prefix(&start))
            .unwrap_or_else(|| panic!("no step {what}"))
    };
    // What is fixed whatever the SDK
    assert_eq!(line("nothing 00"), "ok ");
    assert_eq!(
        line("nothing no bytes"),
        "refused invalid argument encoding for nothing: <detail>"
    );
    assert_eq!(
        line("nothing junk"),
        "refused invalid argument encoding for nothing: <detail>"
    );
    assert_eq!(
        line("echo junk"),
        "refused invalid argument encoding for echo: <detail>"
    );
    assert_eq!(
        line("unknown"),
        "refused unknown service action: nosuchmethod"
    );
    assert_eq!(
        line("unknown junk"),
        "refused unknown service action: nosuchmethod"
    );
    assert_eq!(line("callSelf"), "refused Cannot reenter service");
    // Re-entry is refused before the method is looked at, and the method
    // before its arguments
    assert_eq!(line("reenter unknown"), "refused Cannot reenter service");
    assert_eq!(line("reenter junk"), "refused Cannot reenter service");
    assert_eq!(
        line("reenter allowed unknown"),
        "refused unknown service action: nosuchmethod"
    );
    assert_eq!(
        line("reenter allowed junk"),
        "refused invalid argument encoding for echo: <detail>"
    );
    assert_eq!(line("reenter allowed nothing"), "ok ");
    assert_eq!(line("fail"), "refused my own text");
    assert_eq!(line("check false"), "refused the check's text");
    assert_eq!(line("status"), "ok, 13 bytes");
    assert_eq!(
        line("range 0..4294967295 reverse=false limit=0"),
        format!(
            "ok {}",
            rust.iter()
                .find_map(|l| l.strip_prefix("byOwner nobody: ok "))
                .unwrap()
        )
    );
    assert_eq!(line("putExisting none"), "ok 00");
    assert_eq!(line("putNew"), "ok 01");
    assert_eq!(line("putNew again"), "ok 00");
    assert_eq!(line("putExisting"), "ok 01");
    assert_eq!(line("removeRange none"), "ok 00000000");

    // The C++ twin, when it is there: line for line
    let cpp = data.join("sdkconform-cpp.wasm");
    if cpp.exists() {
        let cpp = sdk_conform_script(&std::fs::read(cpp).unwrap(), 1);
        for (i, (r, c)) in rust.iter().zip(&cpp).enumerate() {
            assert_eq!(
                r, c,
                "step {i}: the Rust service (left) and the C++ service (right) differ"
            );
        }
        assert_eq!(rust.len(), cpp.len());
    } else {
        println!("(no tests/data/sdkconform-cpp.wasm: the Rust service alone)");
    }
}

// THE RECORD OF RECENT BLOCKS (doc/consensus/claims-build.md, 2.2;
// gofractally/psibase#3275). At the end of every block the node writes the
// new head's id to each slot its number writes: the number's low 7 bits,
// and for the chain's first block the first old slot too. Nothing else of
// the record changes, and no row is removed.
#[test]
fn the_node_keeps_each_new_heads_id_under_the_slots_its_number_writes() {
    let mut chain = Chain::new("recent-blocks");
    let mut model = std::collections::BTreeMap::new();
    let mut first = None;
    for _ in 0..140 {
        let head = status(&chain).head.unwrap();
        let number = head.header.blockNum;
        first.get_or_insert((number, head.blockId));
        assert_eq!(
            head.blockId[..4],
            number.to_be_bytes(),
            "an id begins with its number"
        );
        let (recent, old) = psibase::recent_block_slots(number);
        model.insert(recent, head.blockId);
        if let Some(old) = old {
            model.insert(old, head.blockId);
        }
        assert_eq!(
            recent_blocks(&chain),
            model,
            "the whole record after block {number}"
        );
        let bc = chain.block();
        chain.finish(bc);
    }
    let (first_number, first_id) = first.unwrap();
    assert_eq!(first_number, psibase::FIRST_BLOCK);
    let record = recent_blocks(&chain);
    let head = status(&chain).head.unwrap().header.blockNum;
    assert_eq!(head, 142);
    // The first block's own slot was written again by block 130; the old
    // slot it stands in still holds it.
    assert_ne!(record[&2], first_id);
    assert_eq!(record[&0x80], first_id);
    assert_eq!(record.len(), 129, "128 recent slots and one old one");
    // Each index names, by the rule, the block whose id its slot holds.
    for (slot, id) in &record {
        let named = psibase::named_block(head, *slot).expect("a written slot names a block");
        assert_eq!(id[..4], named.to_be_bytes(), "slot {slot}");
    }
    for slot in 0..=255u8 {
        assert_eq!(
            psibase::named_block(head, slot).is_some(),
            record.contains_key(&slot),
            "slot {slot}"
        );
    }
}

// WHAT A KEY SIGNS (doc/consensus/claims.md, section 3; claims-build.md,
// 2.3): the node hands verify code the hash over the WHOLE id of the block
// the transaction names and the transaction's id, the block's id read from
// its own record. FAULT (before this change): verify code was given the
// transaction's id, and the header carried 4 bytes of the block's id: a
// signature was good on every fork whose block of that number ended in
// the same 4 bytes, and a signature made for no block at all was good.
#[test]
fn a_proof_is_checked_against_the_block_the_transaction_names() {
    let key = k1_key(7);
    let mut chain = Chain::with_transact(
        "signed-for-a-block",
        wat::parse_str(TRANSACT_WAT).unwrap(),
        true,
        |_| {},
    );
    for _ in 0..3 {
        let bc = chain.block();
        chain.finish(bc);
    }
    let head = status(&chain).head.unwrap();
    let index = psibase::recent_block_slots(head.header.blockNum).0;
    let tapos = |index: u8| Tapos {
        expiration: TimePointSec::from_ticks(seconds(head.header.time) + 5),
        flags: 0,
        refBlockIndex: index,
        claimBudget: 0x2000,
    };
    let act = || {
        action(
            "alice",
            "accounts",
            "getAuthOf",
            psio::to_pssz(&(account("alice"),)),
        )
    };
    let bc = chain.block();
    let check = |trx: SignedTransaction| -> Result<(), String> {
        let (_, verified) = bc.verify_proofs(
            trx.transaction.bytes(),
            &trx.proofs,
            None,
            None,
            &[],
            StatedGas::Held,
        );
        verified.map(|_| ()).map_err(|e| e.what())
    };
    let wrong_signature = |result: Result<(), String>| {
        let text = result.expect_err("accepted");
        assert_ne!(
            text,
            psibase::NAMES_NO_BLOCK,
            "refused for the slot, not the signature"
        );
        text
    };

    // Signed for the block its header names: accepted.
    assert_eq!(
        check(signed_by(&head.blockId, tapos(index), vec![act()], &[&key])),
        Ok(())
    );

    // Signed for another block of the same number whose id ends in the
    // same 4 bytes (a block of another fork, as far as the old header
    // could tell): refused.
    let mut other = head.blockId;
    other[10] ^= 1;
    assert_eq!(other[28..], head.blockId[28..]);
    let refusal = wrong_signature(check(signed_by(&other, tapos(index), vec![act()], &[&key])));

    // Signed as before this change (the transaction's id alone is what
    // `signed_hash` is NOT): refused, with the same words a bad signature
    // always had.
    let old_form = {
        use k256::ecdsa::signature::hazmat::PrehashSigner;
        let mut trx = signed_by(&head.blockId, tapos(index), vec![act()], &[&key]);
        let id = psibase::sha256(trx.transaction.bytes());
        let signature: k256::ecdsa::Signature = key.signing.sign_prehash(&id).unwrap();
        trx.proofs = vec![signature
            .normalize_s()
            .unwrap_or(signature)
            .to_bytes()
            .to_vec()
            .into()];
        trx
    };
    assert_eq!(wrong_signature(check(old_form)), refusal);

    // Signed for no block (a sign-in's form) but naming one: refused.
    assert_eq!(
        wrong_signature(check(signed_by(
            &psibase::NO_BLOCK_ID,
            tapos(index),
            vec![act()],
            &[&key]
        ))),
        refusal
    );

    // An earlier block of this chain, named by its own index and signed
    // for its id: accepted. Named by the head's index: refused.
    let record = recent_blocks(&chain);
    let earlier = index - 1;
    let earlier_id = record[&earlier];
    assert_ne!(earlier_id, head.blockId);
    assert_eq!(
        check(signed_by(&earlier_id, tapos(earlier), vec![act()], &[&key])),
        Ok(())
    );
    assert_eq!(
        wrong_signature(check(signed_by(
            &earlier_id,
            tapos(index),
            vec![act()],
            &[&key]
        ))),
        refusal
    );

    // An index whose slot was never written names no block: refused with
    // the node's own words, whatever it was signed for.
    let empty = index + 1;
    assert!(!record.contains_key(&empty));
    assert_eq!(
        check(signed_by(&head.blockId, tapos(empty), vec![act()], &[&key])),
        Err(psibase::NAMES_NO_BLOCK.to_string())
    );
    assert_eq!(
        check(signed_by(
            &psibase::NO_BLOCK_ID,
            tapos(0),
            vec![act()],
            &[&key]
        )),
        Err(psibase::NAMES_NO_BLOCK.to_string())
    );
}

// ---------------------------------------------------------------------
// THE GATEWAY CHECK: what a node's own HTTP gateway adds to the question
// Transact asks an account's auth service (`checkAuthSys`). Two facts: a
// bit of `flags` that says a node's gateway asks, and a new LAST OPTIONAL
// argument, `signedIn`: whose sign-in the request carries. An auth service
// that leaves an account to its host answers by them; every other auth
// service answers as it did and is not taught the argument.

use psibase::services::transact::auth_interface::GATEWAY_FLAG;

// The bit is one value in both languages (C++ `AuthInterface::gatewayFlag`,
// packages/system/Transact/include/services/system/Transact.hpp) and is
// none of the two bits `flags` had.
const _: () = assert!(GATEWAY_FLAG == 0x2000_0000);

/// No action: what a sign-in asks about
const NO_ACTION: (AccountNumber, MethodNumber) = (AccountNumber::new(0), MethodNumber::new(0));

/// The arguments of `checkAuthSys`. `signed_in`: the fifth argument as a
/// caller that names it packs it (`Some(None)`: named, and nobody is signed
/// in); `None`: the four arguments of a caller that was not taught it.
fn auth_question(
    flags: u32,
    sender: &str,
    action: (AccountNumber, MethodNumber),
    claims: &[Claim],
    signed_in: Option<Option<&str>>,
) -> Vec<u8> {
    let (sender, claims) = (account(sender), claims.to_vec());
    match signed_in {
        None => psio::to_pssz(&(flags, sender, action, claims)),
        Some(who) => psio::to_pssz(&(flags, sender, action, claims, who.map(account))),
    }
}

/// One question the ways a caller can put it, each with its name: as
/// before the gateway's facts; with the bit by a caller that was not
/// taught the argument and passes `flags` on; with the bit and nobody
/// signed in; with the bit and `sender`'s own sign-in; with the bit and
/// the sign-in of `other`; and with a sign-in named but no bit, `sender`'s
/// own and that of `other` (Transact never asks so, but anybody may send
/// an auth service this call as an action).
fn the_ways_to_ask(
    flags: u32,
    sender: &str,
    action: (AccountNumber, MethodNumber),
    claims: &[Claim],
    other: &str,
) -> Vec<(&'static str, Vec<u8>)> {
    let gateway = flags | GATEWAY_FLAG;
    let ask = |flags, signed_in| auth_question(flags, sender, action, claims, signed_in);
    vec![
        ("as before", ask(flags, None)),
        ("the bit, four arguments", ask(gateway, None)),
        ("the bit, nobody signed in", ask(gateway, Some(None))),
        ("the bit, its own sign-in", ask(gateway, Some(Some(sender)))),
        (
            "the bit, another's sign-in",
            ask(gateway, Some(Some(other))),
        ),
        ("no bit, its own sign-in", ask(flags, Some(Some(sender)))),
        ("no bit, another's sign-in", ask(flags, Some(Some(other)))),
    ]
}

/// What `service` answers bob for each of these ways to ask, with the
/// way's name
fn asked_each_way(
    chain: &mut Chain,
    service: &str,
    ways: Vec<(&'static str, Vec<u8>)>,
) -> Vec<(&'static str, Result<Vec<u8>, String>)> {
    ways.into_iter()
        .map(|(way, question)| {
            (
                way,
                chain.call_started("bob", service, "checkAuthSys", question),
            )
        })
        .collect()
}

// AN AUTH SERVICE THAT WAS NOT TAUGHT THE FACTS ANSWERS AS BEFORE. The
// stored modules of auth-none, auth-sig and credentials declare four
// arguments. Each is asked the same question every way a caller can put
// it now ([`the_ways_to_ask`]), and answers the same each time: a yes stays
// a yes, a no a no and a refusal the same refusal. A sign-in buys nothing
// where a key decides, and a call that carries the fifth argument is taken
// by a module that does not declare it. (The gateway's carrier rests on
// that: these services are not touched.)
#[test]
fn an_auth_service_not_taught_the_gateway_facts_answers_as_before() {
    let yes: Result<Vec<u8>, String> = Ok(psio::to_pssz(&true));
    let no: Result<Vec<u8>, String> = Ok(psio::to_pssz(&false));
    let the_same = |chain: &mut Chain,
                    service: &str,
                    ways: Vec<(&'static str, Vec<u8>)>,
                    expected: &Result<Vec<u8>, String>| {
        for (way, answer) in asked_each_way(chain, service, ways) {
            assert_eq!(&answer, expected, "{service}, asked {way}");
        }
    };

    // A SIGN-IN THAT IS NOT NAMED IS NOT IN THE BYTES: the call of a caller
    // that names nobody is the call of a caller that was not taught the
    // argument.
    assert_eq!(
        auth_question(GATEWAY_FLAG, "alice", NO_ACTION, &[], Some(None)),
        auth_question(GATEWAY_FLAG, "alice", NO_ACTION, &[], None)
    );

    // A chain with `alice` and `bob`, who need no key, and `keyholder`, an
    // account of auth-sig
    let (owner, active) = (k1_key(41), k1_key(42));
    const USER: &str = "keyholder";
    let mut chain = auth_sig_chain_of_one_keyholder("gateway-untaught", &owner, &active);

    // auth-none: no, to everybody
    for flags in [
        0,
        psibase::services::transact::auth_interface::FIRST_AUTH_FLAG,
    ] {
        let ways = the_ways_to_ask(flags, "alice", NO_ACTION, &[], "bob");
        the_same(&mut chain, "auth-none", ways, &no);
    }

    // auth-sig: the account's key decides
    let claim_of = |key: &Key| Claim {
        verifier: checker(VERIFY_K1_WASM),
        rawData: key.spki.clone().into(),
    };
    // with the key: yes
    let ways = the_ways_to_ask(0, USER, NO_ACTION, &[claim_of(&active)], "alice");
    the_same(&mut chain, "auth-sig", ways, &yes);
    // with no key: no, whoever is signed in
    let ways = the_ways_to_ask(0, USER, NO_ACTION, &[], "alice");
    the_same(&mut chain, "auth-sig", ways, &no);
    // with another key: no
    let ways = the_ways_to_ask(0, USER, NO_ACTION, &[claim_of(&k1_key(43))], "alice");
    the_same(&mut chain, "auth-sig", ways, &no);
    // an account that has no key there: the same refusal
    let ways = the_ways_to_ask(0, "alice", NO_ACTION, &[], "bob");
    the_same(
        &mut chain,
        "auth-sig",
        ways,
        &Err("sender does not have a public key".to_string()),
    );

    // credentials: the credential's key decides, for `cred-sys` alone
    let key = k1_key(44);
    let mut chain = Chain::with_services(
        "gateway-untaught-credentials",
        transact_wasm(),
        true,
        vec![
            ("credential", 0, CREDENTIALS_WASM.to_vec()),
            // (what the service's `init` calls: here it answers nothing)
            ("nft", 0, answers(None)),
        ],
        |bc| {
            let boot = Tapos {
                expiration: TimePointSec::from_ticks(3),
                ..Default::default()
            };
            let new = |name: &str, auth: &str| {
                action(
                    "accounts",
                    "accounts",
                    "newAccount",
                    psio::to_pssz(&(account(name), account(auth), NewAccountMode::RequireNew)),
                )
            };
            push(
                bc,
                boot,
                vec![
                    action("accounts", "accounts", "init", Vec::new()),
                    new("alice", "auth-any"),
                    new("bob", "auth-any"),
                    new("cred-sys", "credential"),
                    action("credential", "credential", "init", Vec::new()),
                    action("transact", "transact", "finishBoot", Vec::new()),
                ],
            )
            .unwrap();
        },
    );
    // alice issues a credential for the key that may send her `spend`
    let spend = MethodNumber::from("spend");
    chain
        .call_started(
            "alice",
            "credential",
            "issue",
            psio::to_pssz(&(psibase::sha256(&key.spki), None::<u32>, vec![spend])),
        )
        .unwrap();
    let allowed = (account("alice"), spend);
    let claims = [claim_of(&key)];
    let ways = the_ways_to_ask(0, "cred-sys", allowed, &claims, "alice");
    the_same(&mut chain, "credential", ways, &yes);
    // an action the credential does not allow: the same refusal
    let other = (account("alice"), MethodNumber::from("keep"));
    let answers = asked_each_way(
        &mut chain,
        "credential",
        the_ways_to_ask(0, "cred-sys", other, &claims, "alice"),
    );
    for (way, answer) in &answers {
        let refusal = answer.as_ref().expect_err(way);
        assert!(
            refusal.contains("not allowed using this credential"),
            "credential, asked {way}: {refusal}"
        );
        assert_eq!(answer, &answers[0].1, "credential, asked {way}");
    }
}

// AN ACCOUNT THAT IS LEFT TO ITS HOST. `auth-any` checks nothing on the
// chain for an account that selects it. It keeps bytes for an account
// whose host has it do so (`setHost`): the account's "host data". Nothing
// on the chain looks inside them; that there are any is what counts. The
// stored Rust module is asked here, through the Rust transact and
// accounts services.

/// The row `auth-any` keeps for an account with host data, member for
/// member as the service declares it: it packs the same.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct HostRecord {
    account: AccountNumber,
    data: Vec<u8>,
}

/// Where the row of `name` lies: the service's first table, by the account
fn host_row_key(name: &str) -> Vec<u8> {
    psio::to_key(&(account("auth-any"), 0u16, 0u8, account(name)))
}

/// The row `auth-any` keeps for `name`, as it lies in the database
fn host_row(chain: &Chain, name: &str) -> Option<HostRecord> {
    chain
        .block()
        .db
        .kv_get_raw(DbId::Service, &host_row_key(name))
        .unwrap()
        .map(|row| psio::from_pssz(&row.to_vec()).unwrap())
}

/// `sender` has `auth-any` keep `data` for its account
fn set_host(chain: &mut Chain, sender: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    let arguments = psio::to_pssz(&(data.to_vec(),));
    chain.call_started(sender, "auth-any", "setHost", arguments)
}

/// What `auth-any` answers bob for `sender`, a question put each way of
/// [`the_ways_to_ask`] and with each of the bits `flags` had before, against
/// what it is to answer, in the order of the ways. `when`: said of a
/// difference.
fn auth_any_answers(chain: &mut Chain, sender: &str, other: &str, expected: [bool; 7], when: &str) {
    use psibase::services::transact::auth_interface::{FIRST_AUTH_FLAG, READ_ONLY_FLAG};
    // (an action and a claim are not looked at: the answers are the same
    // with them)
    let spend = (account("tokens"), MethodNumber::from("credit"));
    let claim = Claim {
        verifier: checker(VERIFY_K1_WASM),
        rawData: k1_key(45).spki.clone().into(),
    };
    for (flags, action, claims) in [
        (0, NO_ACTION, vec![]),
        (FIRST_AUTH_FLAG, spend, vec![claim]),
        (READ_ONLY_FLAG, spend, vec![]),
    ] {
        let ways = the_ways_to_ask(flags, sender, action, &claims, other);
        let answers = asked_each_way(chain, "auth-any", ways);
        assert_eq!(answers.len(), expected.len(), "an answer for each way");
        for ((way, answer), expected) in answers.into_iter().zip(expected) {
            assert_eq!(
                answer,
                Ok(psio::to_pssz(&expected)),
                "{sender} {when}, flags {flags:#x}, asked {way}"
            );
        }
    }
}

/// An account with no host data is open: yes, however it is asked
const OPEN: [bool; 7] = [true; 7];

/// An account with host data, in the order of [`the_ways_to_ask`]: yes as
/// before (a block, a transaction received from another node); where a
/// node's gateway asks, no from a caller that names no sign-in, no with
/// nobody signed in, yes with the account's own sign-in, no with another's;
/// and where the bit is absent, yes whichever sign-in the call names: the
/// sign-in is not looked at before the bit.
const LEFT_TO_ITS_HOST: [bool; 7] = [true, false, false, true, false, true, true];

// THE RULE. Where no gateway asks, yes, whatever sign-in the call names,
// and nothing is read. Where one asks: an account with no host data is
// open as it was, and an account with host data is its own sign-in's
// alone.
// The row is put in the database by hand first, as the service is to
// write it, so that the rule is shown apart from `setHost`; then through
// `setHost`, which is to write that same row.
#[test]
fn auth_any_leaves_an_account_with_host_data_to_its_own_sign_in_at_a_gateway() {
    let mut chain = auth_sig_chain_of_one_keyholder("gateway-auth-any", &k1_key(45), &k1_key(46));

    // nobody has host data: open, both
    auth_any_answers(&mut chain, "alice", "bob", OPEN, "with no host data");
    auth_any_answers(&mut chain, "bob", "alice", OPEN, "with no host data");

    // alice's row, by hand
    let row = HostRecord {
        account: account("alice"),
        data: vec![1, 2, 3],
    };
    let bc = chain.block();
    bc.call_start_block().unwrap();
    let session = bc.db.start_write(chain.writer.clone()).unwrap();
    bc.db
        .kv_put_raw(DbId::Service, &host_row_key("alice"), &psio::to_pssz(&row))
        .unwrap();
    session.commit().unwrap();
    chain.finish(bc);
    auth_any_answers(
        &mut chain,
        "alice",
        "bob",
        LEFT_TO_ITS_HOST,
        "with a row put by hand",
    );
    // (bob's own sign-in, and alice's, buy bob nothing he had not: open)
    auth_any_answers(&mut chain, "bob", "alice", OPEN, "beside alice's row");

    // The row taken away through the service: open again
    assert_eq!(set_host(&mut chain, "alice", &[]), Ok(Vec::new()));
    assert_eq!(host_row(&chain, "alice"), None);
    auth_any_answers(&mut chain, "alice", "bob", OPEN, "with its data removed");

    // The row written through the service is the row put by hand, and the
    // rule reads it
    assert_eq!(set_host(&mut chain, "alice", &[1, 2, 3]), Ok(Vec::new()));
    assert_eq!(host_row(&chain, "alice"), Some(row));
    auth_any_answers(
        &mut chain,
        "alice",
        "bob",
        LEFT_TO_ITS_HOST,
        "with host data",
    );
    auth_any_answers(&mut chain, "bob", "alice", OPEN, "beside alice's data");
}

/// What `auth-any` answers bob for the host data of `name` (`getHost`)
fn host_data_of(chain: &mut Chain, name: &str) -> Option<Vec<u8>> {
    let arguments = psio::to_pssz(&(account(name),));
    let answer = chain.call_started("bob", "auth-any", "getHost", arguments);
    psio::from_pssz(&answer.unwrap()).unwrap()
}

/// The number of `name` in the accounts service that a sign-in's token is
/// held to (`authSequence`), as the service answers bob
fn auth_sequence_of(chain: &mut Chain, name: &str) -> u64 {
    let arguments = psio::to_pssz(&(account(name),));
    let answer = chain.call_started("bob", "accounts", "getAccount", arguments);
    psio::from_pssz::<Option<Account>>(&answer.unwrap())
        .unwrap()
        .unwrap()
        .authSequence
}

// `setHost` AND `getHost`. The sender's own row and no other; the bytes
// as they were given, whatever they are; at most 2,048 of them, and more
// is refused in words that name the bound; no bytes removes the row. Each
// call that is not refused moves the account's number in the accounts
// service (`authSequence`), the number a sign-in's token is held to, as a
// replaced key does.
// THAT THE NUMBER MOVES IS ALL THAT IS SHOWN HERE: no token is made and
// none is refused. That no new sign-in is made as an account with host
// data is the door's (`/login` of r-transact asks with the bit and with
// nobody signed in): its case is in the C++ tests of that service.
#[test]
fn set_host_keeps_the_senders_bytes_and_moves_the_accounts_number() {
    let mut chain = auth_sig_chain_of_one_keyholder("gateway-set-host", &k1_key(47), &k1_key(48));
    let (get, sequence) = (host_data_of, auth_sequence_of);
    let ok: Result<Vec<u8>, String> = Ok(Vec::new());
    let kept = |name: &str, data: &[u8]| {
        Some(HostRecord {
            account: account(name),
            data: data.to_vec(),
        })
    };

    // (the two names are kept as they read, in lower case, and not as a
    // hash of them)
    for name in ["setHost", "getHost"] {
        let number = MethodNumber::from(name);
        assert!(!number.is_hashed(), "{name}");
        assert_eq!(number.to_string(), name.to_lowercase());
    }

    // nobody has host data
    assert_eq!(get(&mut chain, "alice"), None);
    assert_eq!(host_row(&chain, "alice"), None);
    let (alice_before, bob_before) = (sequence(&mut chain, "alice"), sequence(&mut chain, "bob"));

    // alice's bytes, as they were given: nothing has to be text
    let first = [0x00, 0xff, 0x7b, 0x22, 0x00];
    assert_eq!(set_host(&mut chain, "alice", &first), ok);
    assert_eq!(get(&mut chain, "alice"), Some(first.to_vec()));
    assert_eq!(host_row(&chain, "alice"), kept("alice", &first));
    // her row and no other
    assert_eq!(get(&mut chain, "bob"), None);
    assert_eq!(host_row(&chain, "bob"), None);
    // her number moved, and nobody else's
    assert_eq!(sequence(&mut chain, "alice"), alice_before + 1);
    assert_eq!(sequence(&mut chain, "bob"), bob_before);

    // the bound itself is taken, in place of what was kept
    let most: Vec<u8> = (0..2048u32).map(|i| (i % 251) as u8).collect();
    assert_eq!(set_host(&mut chain, "alice", &most), ok);
    assert_eq!(get(&mut chain, "alice"), Some(most.clone()));
    assert_eq!(sequence(&mut chain, "alice"), alice_before + 2);

    // one byte more is refused, and nothing changes
    let mut more = most.clone();
    more.push(7);
    refused_by(
        "auth-any",
        set_host(&mut chain, "alice", &more),
        "host data is at most 2048 bytes",
    );
    assert_eq!(get(&mut chain, "alice"), Some(most.clone()));
    assert_eq!(sequence(&mut chain, "alice"), alice_before + 2);

    // bob's row is bob's
    assert_eq!(set_host(&mut chain, "bob", &[9]), ok);
    assert_eq!(host_row(&chain, "bob"), kept("bob", &[9]));
    assert_eq!(host_row(&chain, "alice"), kept("alice", &most));
    assert_eq!(sequence(&mut chain, "bob"), bob_before + 1);
    assert_eq!(sequence(&mut chain, "alice"), alice_before + 2);

    // no bytes: the row is removed, not kept empty
    assert_eq!(set_host(&mut chain, "alice", &[]), ok);
    assert_eq!(get(&mut chain, "alice"), None);
    assert_eq!(host_row(&chain, "alice"), None);
    assert_eq!(sequence(&mut chain, "alice"), alice_before + 3);
    assert_eq!(host_row(&chain, "bob"), kept("bob", &[9]));

    // An account of another auth service: its bytes are kept (they decide
    // nothing: `auth-any` is not asked about it), and its number stays,
    // which is its own service's to move.
    let keyholder_before = sequence(&mut chain, "keyholder");
    assert_eq!(set_host(&mut chain, "keyholder", &[1]), ok);
    assert_eq!(get(&mut chain, "keyholder"), Some(vec![1]));
    assert_eq!(sequence(&mut chain, "keyholder"), keyholder_before);
}

// A CALL OF `setHost` THAT CHANGES NOTHING MOVES THE NUMBER TOO. The
// account's number moves on every call that is not refused: with no bytes
// where there is no row (and there is no row after), and with the bytes
// that are kept already (and the row is as it was).
#[test]
fn set_host_moves_the_accounts_number_also_where_it_changes_nothing() {
    let mut chain =
        auth_sig_chain_of_one_keyholder("gateway-set-host-again", &k1_key(53), &k1_key(54));
    let ok: Result<Vec<u8>, String> = Ok(Vec::new());
    let before = auth_sequence_of(&mut chain, "alice");

    // no bytes where there is no row: no row after, and the number moved
    assert_eq!(host_row(&chain, "alice"), None);
    assert_eq!(set_host(&mut chain, "alice", &[]), ok);
    assert_eq!(host_row(&chain, "alice"), None);
    assert_eq!(host_data_of(&mut chain, "alice"), None);
    assert_eq!(auth_sequence_of(&mut chain, "alice"), before + 1);

    // the bytes that are kept already: the row as it was, and the number
    // moved
    let kept = Some(HostRecord {
        account: account("alice"),
        data: vec![5, 6],
    });
    assert_eq!(set_host(&mut chain, "alice", &[5, 6]), ok);
    assert_eq!(host_row(&chain, "alice"), kept);
    assert_eq!(auth_sequence_of(&mut chain, "alice"), before + 2);
    assert_eq!(set_host(&mut chain, "alice", &[5, 6]), ok);
    assert_eq!(host_row(&chain, "alice"), kept);
    assert_eq!(auth_sequence_of(&mut chain, "alice"), before + 3);
}

/// The arguments of every call of `checkAuthSys` of `service` that a
/// transaction's trace holds, in the order the calls were made
fn auth_questions_in(trace: &psibase::TransactionTrace, service: &str) -> Vec<Vec<u8>> {
    fn within(trace: &psibase::ActionTrace, service: AccountNumber, out: &mut Vec<Vec<u8>>) {
        if trace.action.service == service
            && trace.action.method == MethodNumber::from("checkAuthSys")
        {
            out.push(trace.action.rawData[..].to_vec());
        }
        for inner in &trace.inner_traces {
            if let psibase::InnerTraceEnum::ActionTrace(inner) = &inner.inner {
                within(inner, service, out);
            }
        }
    }
    let mut out = Vec::new();
    for trace in &trace.action_traces {
        within(trace, account(service), &mut out);
    }
    out
}

// IN A BLOCK TRANSACT ASKS WHAT IT ASKED BEFORE. The auth interface
// declares the sign-in as a last optional argument, and Transact, which
// is the caller, names it as none: so the call it makes for a transaction
// in a block is, byte for byte, the four arguments it was, with no new
// bit in `flags`. No block's bytes and no block's answer move with the
// gateway's facts. (The Rust transact; read from the transaction's trace.)
#[test]
fn transact_asks_an_auth_service_in_a_block_as_it_asked_before() {
    use psibase::services::transact::auth_interface::FIRST_AUTH_FLAG;
    let mut chain = chain_of_alice("gateway-transact-asks");
    let (_, trace) = a_block_and_a_transaction(&mut chain);
    // (the transaction's one action, of alice's)
    let action = (account("accounts"), MethodNumber::from("getAuthOf"));
    assert_eq!(
        auth_questions_in(&trace, "auth-any"),
        vec![auth_question(FIRST_AUTH_FLAG, "alice", action, &[], None)]
    );
}

// AN OWNED ACCOUNT FOLLOWS ITS OWNER AT A GATEWAY. An account of
// `auth-delg` is sent as by whoever its owner's auth service lets through:
// the service passes the question on to the owner's. It passes both of
// the gateway's facts on unchanged, the bit of `flags` and whose sign-in
// the request carries. So where the owner is left to its host, the owned
// account is sent as, at a node's gateway, under the OWNER's sign-in and
// no other: not with none, not under another account's, and not under the
// owned account's own (the owner decides, and the owner is not signed in).
// In a block the answer is the yes it was.
// The stored Rust module of auth-delg is asked directly: no road sets the
// bit yet.

/// A chain past its boot with alice and bob, who need no key, and two
/// accounts of `auth-delg`: `carolina`, who is alice's, and `davidson`,
/// who is carolina's.
fn chain_of_owned_accounts(name: &str) -> Chain {
    Chain::with_transact(name, transact_wasm(), true, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        let new = |name: &str| {
            let mode = NewAccountMode::RequireNew;
            let arguments = psio::to_pssz(&(account(name), account("auth-any"), mode));
            action("accounts", "accounts", "newAccount", arguments)
        };
        let owned = |name: &str, owner: &str| {
            let mode = NewAccountMode::RequireNew;
            let arguments = psio::to_pssz(&(account(name), account(owner), mode));
            action("alice", "auth-delg", "newAccount", arguments)
        };
        push(
            bc,
            boot,
            vec![
                action("accounts", "accounts", "init", Vec::new()),
                new("alice"),
                new("bob"),
                owned("carolina", "alice"),
                owned("davidson", "carolina"),
                action("transact", "transact", "finishBoot", Vec::new()),
            ],
        )
        .unwrap();
    })
}

/// What `auth-delg` answers bob for `sender`, whose owner at the end of
/// the line is alice, against what it is to answer: asked as before; with
/// the bit by a caller that names no sign-in; with the bit and nobody
/// signed in; with the bit and alice's sign-in; with the bit and
/// `sender`'s own; with the bit and that of `other`. Each with the bit
/// `flags` had before, and without. `when`: said of a difference.
fn auth_delg_answers(
    chain: &mut Chain,
    sender: &str,
    other: &str,
    expected: [bool; 6],
    when: &str,
) {
    use psibase::services::transact::auth_interface::FIRST_AUTH_FLAG;
    for flags in [0, FIRST_AUTH_FLAG] {
        let gateway = flags | GATEWAY_FLAG;
        let ask = |flags, signed_in| auth_question(flags, sender, NO_ACTION, &[], signed_in);
        let ways = vec![
            ("as before", ask(flags, None)),
            ("the bit, four arguments", ask(gateway, None)),
            ("the bit, nobody signed in", ask(gateway, Some(None))),
            (
                "the bit, the owner's sign-in",
                ask(gateway, Some(Some("alice"))),
            ),
            ("the bit, its own sign-in", ask(gateway, Some(Some(sender)))),
            (
                "the bit, another's sign-in",
                ask(gateway, Some(Some(other))),
            ),
        ];
        let answers = asked_each_way(chain, "auth-delg", ways);
        for ((way, answer), expected) in answers.into_iter().zip(expected) {
            assert_eq!(
                answer,
                Ok(psio::to_pssz(&expected)),
                "{sender} {when}, flags {flags:#x}, asked {way}"
            );
        }
    }
}

#[test]
fn auth_delg_passes_the_gateway_facts_on_to_the_owners_service() {
    let mut chain = chain_of_owned_accounts("gateway-auth-delg");

    // alice is open: so is what she owns, and what that owns
    auth_delg_answers(&mut chain, "carolina", "bob", [true; 6], "of an open owner");
    auth_delg_answers(
        &mut chain,
        "davidson",
        "carolina",
        [true; 6],
        "of an open owner, at two steps",
    );

    // alice is left to her host
    assert_eq!(set_host(&mut chain, "alice", &[1, 2, 3]), Ok(Vec::new()));
    // yes as before; at a gateway, alice's sign-in and no other
    const THE_OWNERS: [bool; 6] = [true, false, false, true, false, false];
    auth_delg_answers(
        &mut chain,
        "carolina",
        "bob",
        THE_OWNERS,
        "of an owner with host data",
    );
    // ... and through two services that pass the question on: carolina,
    // who stands between, cannot send as davidson either
    auth_delg_answers(
        &mut chain,
        "davidson",
        "carolina",
        THE_OWNERS,
        "of an owner with host data, at two steps",
    );
}

// THE C++ CASE OF THE SAME QUESTION, SET UP AS IT IS SET UP THERE
// (packages/system/AuthDelegate/test/src/AuthDelegate-test.cpp, "auth-delg:
// at a gateway an owned account is its owner's sign-in's"). The accounts
// of the test above are made THROUGH `auth-delg` (`newAccount`). Those of
// the C++ case are made as its tester's `addAccount` makes them, each an
// account of `auth-any`, and then come under their owners: `owned` under
// `owner`, `kiosk` under `owned`, and `owner` is left to its host. The
// questions, who asks them (`other`) and the answers asked for are that
// case's, check for check. The stored Rust modules of auth-delg, auth-any
// and accounts.
//
// AN ACCOUNT COMES UNDER AN OWNER IN TWO ACTIONS: `setOwner` at auth-delg
// writes who its owner is and no more, and `setAuthServ` at accounts makes
// auth-delg its auth service. auth-delg, asked about an account, asks the
// auth service `accounts` has for the account's owner, whatever record
// auth-delg itself keeps for that owner. So an owner that named an owner
// of its own and is still an account of auth-any is answered for by
// auth-any, and where it has no host data that is a yes to anybody: an
// account is as open as its owner. (The C++ case had the two `setOwner`
// and no `setAuthServ`, and was red in every check that asks for a no
// about `kiosk`: its question went to auth-any about `owned`.)
// FAULT: auth-delg follows its own records in place of asking the owner's
// auth service, so an owner that left auth-delg is still answered for by
// an owner it no longer has.

/// A chain past its boot with the four accounts of the C++ case, each
/// made as the C++ tester's `addAccount` makes one: an account of
/// `auth-any`, which asks nothing.
fn chain_of_the_cpp_gateway_case(name: &str) -> Chain {
    Chain::with_transact(name, transact_wasm(), true, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        let new = |name: &str| {
            let mode = NewAccountMode::RequireNew;
            let arguments = psio::to_pssz(&(account(name), account("auth-any"), mode));
            action("accounts", "accounts", "newAccount", arguments)
        };
        push(
            bc,
            boot,
            vec![
                action("accounts", "accounts", "init", Vec::new()),
                new("owner"),
                new("owned"),
                new("kiosk"),
                new("other"),
                action("transact", "transact", "finishBoot", Vec::new()),
            ],
        )
        .unwrap();
    })
}

/// `account` names `owner` its owner at `auth-delg`
fn set_owner(chain: &mut Chain, account_name: &str, owner: &str) -> Result<Vec<u8>, String> {
    let arguments = psio::to_pssz(&(account(owner),));
    chain.call_started(account_name, "auth-delg", "setOwner", arguments)
}

/// `account` makes `service` its auth service
fn set_auth_service(
    chain: &mut Chain,
    account_name: &str,
    service: &str,
) -> Result<Vec<u8>, String> {
    let arguments = psio::to_pssz(&(account(service),));
    chain.call_started(account_name, "accounts", "setAuthServ", arguments)
}

/// What `auth-delg` answers `other` about `sender` with these `flags` and
/// this sign-in, and the services its question went through
/// ([`auth_services_asked`])
fn auth_delg_asked_by_other(
    chain: &mut Chain,
    names: &[&str],
    flags: u32,
    sender: &str,
    signed_in: Option<&str>,
) -> (Result<Vec<u8>, String>, Vec<String>) {
    let question = auth_question(flags, sender, NO_ACTION, &[], Some(signed_in));
    let (trace, answer) = chain.call_started_traced("other", "auth-delg", "checkAuthSys", question);
    let went = auth_services_asked(&trace, names, flags, signed_in);
    (answer, went)
}

/// Every call of `checkAuthSys` made below the first action of a trace,
/// in the order made: the service asked and, of `names`, the account it
/// was asked about with these `flags` and this sign-in (`?` where the
/// question is none of those).
fn auth_services_asked(
    trace: &psibase::TransactionTrace,
    names: &[&str],
    flags: u32,
    signed_in: Option<&str>,
) -> Vec<String> {
    fn within(trace: &psibase::ActionTrace, out: &mut Vec<(AccountNumber, Vec<u8>)>) {
        for inner in &trace.inner_traces {
            if let psibase::InnerTraceEnum::ActionTrace(inner) = &inner.inner {
                if inner.action.method == MethodNumber::from("checkAuthSys") {
                    out.push((inner.action.service, inner.action.rawData[..].to_vec()));
                }
                within(inner, out);
            }
        }
    }
    let mut calls = Vec::new();
    for trace in &trace.action_traces {
        within(trace, &mut calls);
    }
    calls
        .into_iter()
        .map(|(service, question)| {
            let about = names.iter().find(|name| {
                question == auth_question(flags, name, NO_ACTION, &[], Some(signed_in))
            });
            format!("{service} about {}", about.unwrap_or(&"?"))
        })
        .collect()
}

#[test]
fn auth_delg_at_a_gateway_with_the_accounts_of_the_cpp_case() {
    use psibase::services::transact::auth_interface::FIRST_AUTH_FLAG;
    const NAMES: [&str; 4] = ["owner", "owned", "kiosk", "other"];
    let (gateway, first) = (GATEWAY_FLAG, FIRST_AUTH_FLAG);
    let ok: Result<Vec<u8>, String> = Ok(Vec::new());
    let yes: Result<Vec<u8>, String> = Ok(psio::to_pssz(&true));
    let no: Result<Vec<u8>, String> = Ok(psio::to_pssz(&false));
    let went = |services: &[&str]| -> Vec<String> {
        services.iter().map(|service| service.to_string()).collect()
    };
    let mut chain = chain_of_the_cpp_gateway_case("gateway-auth-delg-cpp-case");

    // owned is owner's, and kiosk is owned's: two steps to the owner. Both
    // actions of each: the record at auth-delg, and auth-delg as the
    // account's auth service.
    assert_eq!(set_owner(&mut chain, "owned", "owner"), ok);
    assert_eq!(set_auth_service(&mut chain, "owned", "auth-delg"), ok);
    assert_eq!(set_owner(&mut chain, "kiosk", "owned"), ok);
    assert_eq!(set_auth_service(&mut chain, "kiosk", "auth-delg"), ok);

    // Every check of the case is made, as there (its CHECK goes on after
    // a difference), and the differences are said together at the end:
    // each with the services auth-delg's question went through.
    let mut differences: Vec<String> = Vec::new();
    let mut asked =
        |chain: &mut Chain, flags: u32, sender: &str, signed_in: Option<&str>, expected: bool| {
            let (answer, to) = auth_delg_asked_by_other(chain, &NAMES, flags, sender, signed_in);
            if answer != Ok(psio::to_pssz(&expected)) {
                differences.push(format!(
                    "asked about {sender}, flags {flags:#x}, signed in {signed_in:?}: answered \
                     {answer:?} where {expected} is right; auth-delg's question went to {to:?}"
                ));
            }
        };

    // The owner has no host data: open, and so is what it owns
    for sender in ["owned", "kiosk"] {
        asked(&mut chain, 0, sender, None, true);
        asked(&mut chain, gateway, sender, None, true);
        asked(&mut chain, gateway, sender, Some("other"), true);
    }

    assert_eq!(set_host(&mut chain, "owner", b"k"), ok);

    for sender in ["owned", "kiosk"] {
        // In a block (no flag): yes, whoever is signed in
        asked(&mut chain, 0, sender, None, true);
        asked(&mut chain, first, sender, None, true);
        asked(&mut chain, 0, sender, Some("other"), true);
        // At a gateway: the owner's sign-in, and no other
        asked(&mut chain, gateway, sender, Some("owner"), true);
        asked(&mut chain, gateway | first, sender, Some("owner"), true);
        asked(&mut chain, gateway, sender, None, false);
        asked(&mut chain, gateway | first, sender, None, false);
        asked(&mut chain, gateway, sender, Some("other"), false);
        asked(&mut chain, gateway, sender, Some(sender), false);
    }
    // ... nor the one that stands between
    asked(&mut chain, gateway, "kiosk", Some("owned"), false);

    assert!(
        differences.is_empty(),
        "{} of the checks of the C++ case differ:\n{}",
        differences.len(),
        differences.join("\n")
    );

    // The question about kiosk is passed on twice: auth-delg asks itself
    // about owned, and then owner's service about owner.
    assert_eq!(
        auth_delg_asked_by_other(&mut chain, &NAMES, gateway, "kiosk", None),
        (
            no.clone(),
            went(&["auth-delg about owned", "auth-any about owner"])
        )
    );

    // owned goes back to auth-any; its record at auth-delg stays (what a
    // `setOwner` alone leaves: the C++ case as it was). Its own service
    // answers for it now, and it has no host data: the question about
    // kiosk ends at auth-any about owned, with a yes to anybody, and
    // nothing is asked about owner.
    assert_eq!(set_auth_service(&mut chain, "owned", "auth-any"), ok);
    for signed_in in [None, Some("other"), Some("kiosk"), Some("owned")] {
        assert_eq!(
            auth_delg_asked_by_other(&mut chain, &NAMES, gateway, "kiosk", signed_in),
            (yes.clone(), went(&["auth-any about owned"])),
            "about kiosk, whose owner left auth-delg, signed in {signed_in:?}"
        );
    }
    // (auth-delg, asked about owned itself, still answers by the record it
    // keeps: the checks about owned were green in the C++ case all along)
    assert_eq!(
        auth_delg_asked_by_other(&mut chain, &NAMES, gateway, "owned", None),
        (no, went(&["auth-any about owner"]))
    );
}

// WHAT A GATEWAY TELLS TRANSACT. A node runs a transaction that came to it
// over HTTP twice before it is in any block: it asks whether the first
// sender's auth service lets it in (`checkFirstAuth`), and it runs it on
// trial (`execTrx`). Both actions take a new LAST OPTIONAL argument,
// `gateway`: a record with one member, `signedIn`, whose sign-in the
// request carries. A caller that names a gateway says by that alone that a
// node's gateway asks: Transact then sets the bit in the `flags` of every
// question it asks an auth service for that transaction and passes the
// sign-in on with it. A caller that names none is answered as before, and
// the entry a block's transactions are applied through names none.
// The stored Rust modules of transact, auth-any and auth-delg; nothing
// calls the two actions with a gateway yet, so they are sent here as a
// node sends them.

/// The record of what a gateway tells, as the library every caller links
/// declares it
use psibase::services::transact::Gateway;

/// A gateway that tells whose sign-in a request carries: nobody's, or that
/// of `signed_in`. (No gateway is `None` in its place.)
fn gateway_told(signed_in: Option<&str>) -> Option<Gateway> {
    Some(Gateway {
        signedIn: signed_in.map(account),
    })
}

/// The action the transactions of these tests are made of: `sender` asks
/// the accounts service for its own auth service
fn asks_its_auth_service(sender: &str) -> Action {
    let arguments = psio::to_pssz(&(account(sender),));
    action(sender, "accounts", "getAuthOf", arguments)
}

/// What [`asks_its_auth_service`] is to an auth service
fn asked_action() -> (AccountNumber, MethodNumber) {
    (account("accounts"), MethodNumber::from("getAuthOf"))
}

/// What Transact refuses a transaction with whose `sender` is not let
/// through by its auth service
fn no_authority_for(sender: &str) -> String {
    // (a method is printed as its number reads: in lower case)
    let method = MethodNumber::from("getAuthOf");
    format!("Authorization for {sender} -> accounts::{method} failed")
}

/// `checkFirstAuth` of a transaction of these actions, asked by bob in a
/// block after its start and told `gateway`: the trace of the call, and
/// its answer or the text it failed with.
fn first_auth_checked(
    chain: &mut Chain,
    actions: Vec<Action>,
    gateway: Option<Gateway>,
) -> (psibase::TransactionTrace, Result<Vec<u8>, String>) {
    let transaction = Transaction {
        tapos: tapos_of(chain, 5),
        actions,
        claims: Vec::new(),
    };
    let id = psibase::sha256(&psio::to_pssz(&transaction));
    let arguments = psio::to_pssz(&(id, transaction, gateway));
    chain.call_started_traced("bob", "transact", "checkFirstAuth", arguments)
}

/// A trial run of a transaction of these actions (`execTrx`, as a node
/// runs what is pushed to it) in a block after its start, told `gateway`:
/// the trace of the run, and the text it failed with if it did. Nothing
/// of the run is kept.
fn tried(
    chain: &mut Chain,
    actions: Vec<Action>,
    gateway: Option<Gateway>,
) -> (psibase::TransactionTrace, Result<(), String>) {
    let trx = signed(tapos_of(chain, 5), actions);
    let bc = chain.block();
    bc.call_start_block().unwrap();
    let tc = TransactionContext::new(
        &bc,
        Rc::new(SignedTransaction::default()),
        DbMode::speculative(),
    );
    let session = bc.db.start_write(chain.writer.clone()).unwrap();
    let result = tc.exec_non_trx_action(
        0,
        Action {
            sender: AccountNumber::default(),
            service: psibase::TRANSACTION_SERVICE,
            method: MethodNumber::from("execTrx"),
            rawData: psio::to_pssz(&(trx.transaction.clone(), true, gateway)).into(),
        },
    );
    let trace = tc.take_trace();
    tc.set_failed();
    drop(session);
    drop(tc);
    chain.finish(bc);
    (trace, result.map_err(|e| e.what()))
}

// THE FIRST SENDER'S AUTH SERVICE IS TOLD. `checkFirstAuth` with a gateway
// asks the first sender's auth service with the bit and the gateway's
// sign-in; with none it asks as it did. So an account that is left to its
// host is let in at a gateway under its own sign-in alone, an open account
// is let in as before, and an owned account follows its owner's sign-in
// through the service that passes the question on.
// The question itself is read from the trace, by its bytes.
#[test]
fn transact_tells_the_first_senders_auth_service_what_a_gateway_told_it() {
    use psibase::services::transact::auth_interface::READ_ONLY_FLAG;
    let mut chain = chain_of_owned_accounts("gateway-first-auth");
    // alice is left to her host; bob is open; carolina is alice's
    assert_eq!(set_host(&mut chain, "alice", &[1, 2, 3]), Ok(Vec::new()));
    let yes: Result<Vec<u8>, String> = Ok(psio::to_pssz(&true));
    let at_gateway = READ_ONLY_FLAG | GATEWAY_FLAG;

    // (a caller that names no gateway sends the two arguments it sent)
    let two = (psibase::Checksum256::default(), Transaction::default());
    assert_eq!(
        psio::to_pssz(&(two.0, two.1.clone(), None::<Gateway>)),
        psio::to_pssz(&two)
    );

    // sender; its auth service; what the gateway told; whether it is let in
    let cases: [(&str, &str, Option<Option<&str>>, bool); 12] = [
        ("alice", "auth-any", None, true),
        ("alice", "auth-any", Some(None), false),
        ("alice", "auth-any", Some(Some("alice")), true),
        ("alice", "auth-any", Some(Some("bob")), false),
        ("bob", "auth-any", None, true),
        ("bob", "auth-any", Some(None), true),
        ("bob", "auth-any", Some(Some("bob")), true),
        ("bob", "auth-any", Some(Some("alice")), true),
        ("carolina", "auth-delg", None, true),
        ("carolina", "auth-delg", Some(None), false),
        ("carolina", "auth-delg", Some(Some("alice")), true),
        ("carolina", "auth-delg", Some(Some("carolina")), false),
    ];
    for (sender, service, told, let_in) in cases {
        let gateway = told.and_then(gateway_told);
        let actions = vec![asks_its_auth_service(sender)];
        let (trace, answer) = first_auth_checked(&mut chain, actions, gateway);
        let when = format!("{sender}, the gateway told {told:?}");
        // the one question, of the sender's own service
        let flags = if told.is_some() {
            at_gateway
        } else {
            READ_ONLY_FLAG
        };
        assert_eq!(
            auth_questions_in(&trace, service),
            vec![auth_question(flags, sender, asked_action(), &[], told)],
            "{when}: the question"
        );
        let expected = if let_in {
            yes.clone()
        } else {
            Err(no_authority_for(sender))
        };
        assert_eq!(answer, expected, "{when}");
    }
}

// A TRIAL HOLDS EVERY SENDER TO WHAT THE GATEWAY TOLD, not the first alone:
// a transaction's later actions are sent as their own senders, and each is
// asked about with the bit and the same sign-in. So no signed-in account
// carries an action of another account that is left to its host through a
// node's gateway behind an action of its own.
#[test]
fn a_trial_holds_every_sender_to_what_the_gateway_told() {
    use psibase::services::transact::auth_interface::FIRST_AUTH_FLAG;
    let mut chain = chain_of_owned_accounts("gateway-trial");
    assert_eq!(set_host(&mut chain, "alice", &[1, 2, 3]), Ok(Vec::new()));
    // bob's action first, then alice's
    let both = || vec![asks_its_auth_service("bob"), asks_its_auth_service("alice")];
    let question = |flags: u32, sender: &str, told: Option<Option<&str>>| {
        auth_question(flags, sender, asked_action(), &[], told)
    };

    // no gateway: it runs, asked as before
    let (trace, result) = tried(&mut chain, both(), None);
    assert_eq!(result, Ok(()));
    assert_eq!(
        auth_questions_in(&trace, "auth-any"),
        vec![
            question(FIRST_AUTH_FLAG, "bob", None),
            question(0, "alice", None)
        ]
    );

    // a gateway and nobody signed in: alice's action is not let through
    let (trace, result) = tried(&mut chain, both(), gateway_told(None));
    assert_eq!(result, Err(no_authority_for("alice")));
    assert_eq!(
        auth_questions_in(&trace, "auth-any"),
        vec![
            question(FIRST_AUTH_FLAG | GATEWAY_FLAG, "bob", Some(None)),
            question(GATEWAY_FLAG, "alice", Some(None))
        ]
    );

    // ... nor under bob's sign-in, whose own action is the first
    let (_, result) = tried(&mut chain, both(), gateway_told(Some("bob")));
    assert_eq!(result, Err(no_authority_for("alice")));

    // under alice's sign-in it runs: bob is open
    let (trace, result) = tried(&mut chain, both(), gateway_told(Some("alice")));
    assert_eq!(result, Ok(()));
    assert_eq!(
        auth_questions_in(&trace, "auth-any"),
        vec![
            question(FIRST_AUTH_FLAG | GATEWAY_FLAG, "bob", Some(Some("alice"))),
            question(GATEWAY_FLAG, "alice", Some(Some("alice")))
        ]
    );

    // alice's action first: refused at the first question
    let alice_first = || vec![asks_its_auth_service("alice"), asks_its_auth_service("bob")];
    let (trace, result) = tried(&mut chain, alice_first(), gateway_told(Some("bob")));
    assert_eq!(result, Err(no_authority_for("alice")));
    assert_eq!(
        auth_questions_in(&trace, "auth-any"),
        vec![question(
            FIRST_AUTH_FLAG | GATEWAY_FLAG,
            "alice",
            Some(Some("bob"))
        )]
    );
}

// A BLOCK NAMES NO GATEWAY. The entry a block's transactions are applied
// through takes a transaction and nothing of a gateway, so Transact asks
// for it as before: an account that is left to its host is sent as in a
// block with no sign-in anywhere, and the question is the four arguments
// with no new bit. What a node's gateway holds back is held back at that
// node and in no block.
#[test]
fn a_block_names_no_gateway() {
    use psibase::services::transact::auth_interface::FIRST_AUTH_FLAG;
    let mut chain = chain_of_owned_accounts("gateway-block");
    assert_eq!(set_host(&mut chain, "alice", &[1, 2, 3]), Ok(Vec::new()));
    // (at a gateway with nobody signed in, the transaction is refused)
    let (_, result) = tried(
        &mut chain,
        vec![asks_its_auth_service("alice")],
        gateway_told(None),
    );
    assert_eq!(result, Err(no_authority_for("alice")));
    // in a block it is applied
    let (_, trace) = a_block_and_a_transaction(&mut chain);
    assert_eq!(
        auth_questions_in(&trace, "auth-any"),
        vec![auth_question(
            FIRST_AUTH_FLAG,
            "alice",
            asked_action(),
            &[],
            None
        )]
    );
}

// THE BOOT'S OWN ACTIONS FOR THE HOST'S ACCOUNT, ON A CHAIN. A boot whose
// set holds auth-any sends the actions of `psibase::host_account_actions`
// as one group. Here they are part of the boot of a chain that runs the
// stored accounts and auth-any modules, exactly as the boot gives them,
// and the chain is read back: `hosting` is an account on auth-any;
// auth-any keeps for it the host data of a password account with no
// password, the bytes the vectors of the sign-in rules have; a node's
// gateway that names nobody, or another account, is told no about it, and
// one that names its own sign-in is told yes (which no password makes).
// On a chain whose boot did not make it, the name is nobody's to make:
// seven characters.
// (The fault: the boot sends the first action alone. Then the account is
// open: no bytes are kept for it, and a gateway that names nobody is told
// yes.)
#[test]
fn a_boots_actions_for_the_hosts_account_leave_it_to_no_sign_in() {
    use psibase::services::transact::auth_interface::READ_ONLY_FLAG;
    const HOST: &str = "hosting";
    assert_eq!(account(HOST), psibase::HOST_ACCOUNT);
    // A chain past its boot with alice and bob; `with_host`: the boot's
    // own actions for the host's account are part of its boot
    let booted = |name: &str, with_host: bool| {
        Chain::with_transact(name, transact_wasm(), true, |bc| {
            let boot = Tapos {
                expiration: TimePointSec::from_ticks(3),
                ..Default::default()
            };
            let new = |name: &str| {
                let mode = NewAccountMode::RequireNew;
                let arguments = psio::to_pssz(&(account(name), account("auth-any"), mode));
                action("accounts", "accounts", "newAccount", arguments)
            };
            let mut actions = vec![
                action("accounts", "accounts", "init", Vec::new()),
                new("alice"),
                new("bob"),
            ];
            if with_host {
                actions.extend(psibase::host_account_actions());
            }
            actions.push(action("transact", "transact", "finishBoot", Vec::new()));
            push(bc, boot, actions).unwrap();
        })
    };
    let mut chain = booted("gateway-boot-host", true);

    // an account on auth-any (its number is 1: `setHost` moved it)
    assert_eq!(
        account_made(&mut chain, HOST),
        Some((account("auth-any"), 1))
    );
    // ... whose host data is that of a password account with no password
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../psibase_signin/vectors/sign-in.json")).unwrap();
    let text = vectors["host_data_with_no_password"].as_str().unwrap();
    let no_password: Vec<u8> = (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect();
    assert!(!no_password.is_empty());
    assert_eq!(
        host_row(&chain, HOST),
        Some(HostRecord {
            account: account(HOST),
            data: no_password.clone(),
        })
    );

    // what a gateway is told about a transaction of the account. (With no
    // gateway the answer is a block's: yes, as for every account that is
    // left to its host.)
    let yes: Result<Vec<u8>, String> = Ok(psio::to_pssz(&true));
    let cases: [(Option<Option<&str>>, bool); 4] = [
        (None, true),
        (Some(None), false),
        (Some(Some("bob")), false),
        (Some(Some(HOST)), true),
    ];
    for (told, let_in) in cases {
        let actions = vec![asks_its_auth_service(HOST)];
        let (trace, answer) = first_auth_checked(&mut chain, actions, told.and_then(gateway_told));
        let flags = if told.is_some() {
            READ_ONLY_FLAG | GATEWAY_FLAG
        } else {
            READ_ONLY_FLAG
        };
        assert_eq!(
            auth_questions_in(&trace, "auth-any"),
            vec![auth_question(flags, HOST, asked_action(), &[], told)],
            "the gateway told {told:?}: the question"
        );
        let expected = if let_in {
            yes.clone()
        } else {
            Err(no_authority_for(HOST))
        };
        assert_eq!(answer, expected, "the gateway told {told:?}");
    }

    // A CHAIN WHOSE BOOT DID NOT MAKE IT: the name is refused to whoever
    // asks for it later, at accounts and through auth-any
    let mut bare = booted("gateway-boot-no-host", false);
    assert_eq!(account_made(&mut bare, HOST), None);
    const TOO_SHORT: &str = "account name must be at least 8 characters: hosting";
    let asked = psio::to_pssz(&(
        account(HOST),
        account("auth-any"),
        NewAccountMode::RequireNew,
    ));
    refused_by(
        "accounts",
        bare.call_started("alice", "accounts", "newAccount", asked),
        TOO_SHORT,
    );
    refused_by(
        "auth-any",
        new_hosted(&mut bare, "alice", HOST, &no_password),
        TOO_SHORT,
    );
    assert_eq!(account_made(&mut bare, HOST), None);
    assert_eq!(host_row(&bare, HOST), None);
}

// THE NEW ARGUMENTS WHERE THEY ARE NOT WELL FORMED: three calls, the same
// for the two forms of a service (for the C++ forms: "Transact: a gateway
// that is not well formed" of Transact-test.cpp and "auth-any: a fifth
// argument of the wrong size is refused" of AuthAny-test.cpp), with one
// expectation each, a test for each here:
// 1. a `gateway` with a member after `signedIn` that no reader knows yet
//    is READ: the member a reader knows is taken and the later one is
//    passed over (a record grows by optional members at its end);
// 2. a `gateway` that is not in its shortest form is REFUSED. A last
//    member that is absent is left out by whoever writes the bytes:
//    nobody signed in is not an absent `signedIn` written in its place,
//    and no gateway is not an absent `gateway` written in its place;
// 3. a fifth argument of `checkAuthSys` that is not the eight bytes of an
//    account is REFUSED.
// A refusal is the entry's, before the action runs: "invalid argument
// encoding for <method>: ", and then the codec's own words. The refusals
// are asked for about bob, who is open: whatever is read in the argument's
// place, he is let in, so only the reading of the bytes decides.
// (The faults: `checkFirstAuth` declares no `gateway`, and `checkAuthSys`
// no `signedIn`. Whatever bytes stand in that place are then passed over
// as a later member is.)

/// The entry's refusal of arguments it cannot read, for `method`
fn not_read(result: Result<Vec<u8>, String>, method: &str, when: &str) {
    // (a method is printed as its number reads: in lower case)
    let words = format!(
        "invalid argument encoding for {}: ",
        MethodNumber::from(method)
    );
    let text = result.expect_err(when);
    assert!(text.starts_with(&words), "{when}: {text:?}");
}

/// `checkFirstAuth` of a transaction of `sender`'s, asked by bob, with
/// these bytes where the gateway stands. Bytes in that place are the
/// gateway as written: a present gateway packs as its own bytes (held
/// here for a gateway that every caller writes).
fn first_auth_checked_with(
    chain: &mut Chain,
    sender: &str,
    gateway: Vec<u8>,
) -> (psibase::TransactionTrace, Result<Vec<u8>, String>) {
    let told = Gateway {
        signedIn: Some(account("alice")),
    };
    let sample = (psibase::Checksum256::default(), Transaction::default());
    assert_eq!(
        psio::to_pssz(&(sample.0, sample.1.clone(), psio::to_pssz(&told))),
        psio::to_pssz(&(sample.0, sample.1, Some(told)))
    );
    let transaction = Transaction {
        tapos: tapos_of(chain, 5),
        actions: vec![asks_its_auth_service(sender)],
        claims: Vec::new(),
    };
    let id = psibase::sha256(&psio::to_pssz(&transaction));
    let arguments = psio::to_pssz(&(id, transaction, gateway));
    chain.call_started_traced("bob", "transact", "checkFirstAuth", arguments)
}

// 1. A LATER MEMBER IS PASSED OVER, and the member that is known is taken:
// for alice, who is left to her host, the answer is that of her own
// sign-in where the gateway names it, and a no where it names nobody.
#[test]
fn a_gateway_with_a_later_member_is_read_for_the_member_that_is_known() {
    use psibase::services::transact::auth_interface::READ_ONLY_FLAG;
    let mut chain = chain_of_owned_accounts("gateway-later-member");
    assert_eq!(set_host(&mut chain, "alice", &[1, 2, 3]), Ok(Vec::new()));
    let yes: Result<Vec<u8>, String> = Ok(psio::to_pssz(&true));
    let alice = account("alice").value.to_le_bytes();
    let at_gateway = READ_ONLY_FLAG | GATEWAY_FLAG;
    let question = |told| auth_question(at_gateway, "alice", asked_action(), &[], Some(told));

    // (a gateway as every caller writes it: one member, and the account)
    let told = psio::to_pssz(&Gateway {
        signedIn: Some(account("alice")),
    });
    assert_eq!(told, [&[1, 1][..], &alice[..]].concat());
    let (trace, answer) = first_auth_checked_with(&mut chain, "alice", told);
    assert_eq!(answer, yes);
    assert_eq!(
        auth_questions_in(&trace, "auth-any"),
        vec![question(Some("alice"))]
    );

    #[derive(psio::PsszPack)]
    #[allow(non_snake_case)]
    struct GatewayOfLater {
        signedIn: Option<AccountNumber>,
        more: Option<u32>,
    }
    let later = psio::to_pssz(&GatewayOfLater {
        signedIn: Some(account("alice")),
        more: Some(7),
    });
    // (two members written, the account, then the later member)
    assert_eq!(
        later,
        [&[2, 2, 10][..], &alice[..], &[7, 0, 0, 0][..]].concat()
    );
    let (trace, answer) = first_auth_checked_with(&mut chain, "alice", later);
    assert_eq!(answer, yes, "a later member beside alice's sign-in");
    assert_eq!(
        auth_questions_in(&trace, "auth-any"),
        vec![question(Some("alice"))]
    );

    let later = psio::to_pssz(&GatewayOfLater {
        signedIn: None,
        more: Some(7),
    });
    assert_eq!(later, [2, 2, 2, 7, 0, 0, 0]);
    let (trace, answer) = first_auth_checked_with(&mut chain, "alice", later);
    assert_eq!(
        answer,
        Err(no_authority_for("alice")),
        "a later member and nobody signed in"
    );
    assert_eq!(auth_questions_in(&trace, "auth-any"), vec![question(None)]);
}

// 2. NOT THE SHORTEST FORM: refused, and nothing is asked.
#[test]
fn a_gateway_that_is_not_in_its_shortest_form_is_refused() {
    let mut chain = chain_of_owned_accounts("gateway-not-shortest");
    let yes: Result<Vec<u8>, String> = Ok(psio::to_pssz(&true));
    // (the shortest form of a gateway that names nobody is taken)
    let nobody = psio::to_pssz(&Gateway { signedIn: None });
    assert_eq!(nobody, [0]);
    let (_, answer) = first_auth_checked_with(&mut chain, "bob", nobody);
    assert_eq!(answer, yes);

    let longer: [(&str, Vec<u8>); 2] = [
        // (one member written, and it is absent)
        ("nobody signed in, written as an absent member", vec![1, 1]),
        ("no gateway, written as an absent argument", Vec::new()),
    ];
    for (when, gateway) in longer {
        let (trace, answer) = first_auth_checked_with(&mut chain, "bob", gateway);
        not_read(answer, "checkFirstAuth", when);
        assert_eq!(
            auth_questions_in(&trace, "auth-any"),
            Vec::<Vec<u8>>::new(),
            "{when}"
        );
    }
}

// 3. THE FIFTH ARGUMENT OF `checkAuthSys`, asked of auth-any about bob
// with these bytes where the sign-in stands: eight bytes are an account,
// and no other size is.
#[test]
fn a_fifth_argument_that_is_not_the_bytes_of_an_account_is_refused() {
    let mut chain = chain_of_owned_accounts("gateway-fifth-argument");
    let yes: Result<Vec<u8>, String> = Ok(psio::to_pssz(&true));
    let alice = account("alice").value.to_le_bytes();
    let asked = |chain: &mut Chain, signed_in: &[u8]| {
        let (sender, claims) = (account("bob"), Vec::<Claim>::new());
        let arguments = psio::to_pssz(&(
            GATEWAY_FLAG,
            sender,
            asked_action(),
            claims,
            signed_in.to_vec(),
        ));
        (
            arguments.clone(),
            chain.call_started("bob", "auth-any", "checkAuthSys", arguments),
        )
    };
    // (eight bytes in that place are the argument: alice's sign-in)
    let (arguments, answer) = asked(&mut chain, &alice);
    assert_eq!(
        arguments,
        auth_question(
            GATEWAY_FLAG,
            "bob",
            asked_action(),
            &[],
            Some(Some("alice"))
        )
    );
    assert_eq!(answer, yes);

    let nine = [&alice[..], &[0][..]].concat();
    let wrong: [(&str, &[u8]); 4] = [
        ("one byte", &alice[..1]),
        ("four bytes", &alice[..4]),
        ("seven bytes", &alice[..7]),
        ("nine bytes", &nine),
    ];
    for (when, signed_in) in wrong {
        let (_, answer) = asked(&mut chain, signed_in);
        not_read(answer, "checkAuthSys", when);
    }
}

// SIGNING OUT EVERYWHERE. `accounts.signOut` moves the sender's own number
// (`authSequence`) by one and says so to the account (the UI event that
// every write of the number emits). A sign-in's token is held to the
// number, so every sign-in of the account made before ends, on every node
// that has the block. It takes no argument: the account is the sender, and
// nobody moves another account's number by it. Whatever auth service the
// account has: the number is the accounts service's own.
// THAT THE NUMBER MOVES AND IS SAID IS ALL THAT IS SHOWN HERE: no token is
// made and none is refused.
#[test]
fn sign_out_moves_the_senders_number_by_one_and_says_so() {
    let mut chain = auth_sig_chain_of_one_keyholder("sign-out", &k1_key(55), &k1_key(56));
    let ok: Result<Vec<u8>, String> = Ok(Vec::new());
    let everybody = ["alice", "bob", "keyholder"];
    let numbers = |chain: &mut Chain| everybody.map(|name| auth_sequence_of(chain, name));

    // (the name is kept as it reads, in lower case, and not as a hash)
    let number = MethodNumber::from("signOut");
    assert!(!number.is_hashed());
    assert_eq!(number.to_string(), "signout");

    let before = numbers(&mut chain);

    // alice: her number by one, said to her, and nobody else's
    assert_eq!(
        chain.call_started("alice", "accounts", "signOut", Vec::new()),
        ok
    );
    assert_eq!(auth_seq_moved(&chain), [account("alice")]);
    assert_eq!(
        numbers(&mut chain),
        [before[0] + 1, before[1], before[2]],
        "after alice signed out"
    );

    // again: by one each time
    assert_eq!(
        chain.call_started("alice", "accounts", "signOut", Vec::new()),
        ok
    );
    assert_eq!(auth_seq_moved(&chain), [account("alice")]);
    assert_eq!(
        numbers(&mut chain),
        [before[0] + 2, before[1], before[2]],
        "after alice signed out again"
    );

    // an account whose key decides signs out the same way
    assert_eq!(
        chain.call_started("keyholder", "accounts", "signOut", Vec::new()),
        ok
    );
    assert_eq!(auth_seq_moved(&chain), [account("keyholder")]);
    assert_eq!(
        numbers(&mut chain),
        [before[0] + 2, before[1], before[2] + 1],
        "after keyholder signed out"
    );

    // a sender that is no account: refused, and nothing is said
    refused_by(
        "accounts",
        chain.call_started("zed", "accounts", "signOut", Vec::new()),
        "account zed does not exist",
    );
    assert_eq!(auth_seq_moved(&chain), []);
    assert_eq!(
        numbers(&mut chain),
        [before[0] + 2, before[1], before[2] + 1],
        "after a refusal"
    );
}

// AN ACCOUNT MADE WITH ITS HOST DATA, IN ONE ACTION. `auth-any.newAccount`
// makes an account on auth-any together with its row, so the account is
// left to its host from the start: a gateway that names no sign-in is told
// no about it in the block that made it. Made by two actions
// (`accounts.newAccount`, then its own `setHost`) it is open between them.
// Empty data, more than the bound and a name that is an account already
// are refused, and a refusal leaves no account and no row. `newNamed` is
// the same for a name that is kept by its spelling.
// The stored Rust module of auth-any, through the Rust accounts service.

/// `sender` has `auth-any` make the account `name` with `data`
fn new_hosted(chain: &mut Chain, sender: &str, name: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    let arguments = psio::to_pssz(&(account(name), data.to_vec()));
    chain.call_started(sender, "auth-any", "newAccount", arguments)
}

/// The row of `name` in the accounts service, as it answers bob: its auth
/// service and its number
fn account_made(chain: &mut Chain, name: &str) -> Option<(AccountNumber, u64)> {
    let arguments = psio::to_pssz(&(account(name),));
    let answer = chain.call_started("bob", "accounts", "getAccount", arguments);
    psio::from_pssz::<Option<Account>>(&answer.unwrap())
        .unwrap()
        .map(|row| (row.authService, row.authSequence))
}

#[test]
fn auth_any_makes_an_account_with_its_host_data_in_one_action() {
    let mut chain = auth_sig_chain_of_one_keyholder("auth-any-new", &k1_key(57), &k1_key(58));
    let ok: Result<Vec<u8>, String> = Ok(Vec::new());
    const NEW: &str = "hostedone";
    let kept = |name: &str, data: &[u8]| {
        Some(HostRecord {
            account: account(name),
            data: data.to_vec(),
        })
    };

    // (the two names are kept as they read, in lower case, and not as a
    // hash of them)
    for name in ["newAccount", "newNamed"] {
        let number = MethodNumber::from(name);
        assert!(!number.is_hashed(), "{name}");
        assert_eq!(number.to_string(), name.to_lowercase());
    }

    // THE REFUSALS: no data, more than the bound, a name that is an
    // account. None leaves an account or a row.
    refused_by(
        "auth-any",
        new_hosted(&mut chain, "alice", NEW, &[]),
        "no host data: an account made here is left to its host",
    );
    let most: Vec<u8> = (0..2048u32).map(|i| (i % 251) as u8).collect();
    let mut more = most.clone();
    more.push(7);
    refused_by(
        "auth-any",
        new_hosted(&mut chain, "alice", NEW, &more),
        "host data is at most 2048 bytes",
    );
    // (`keyholder` is on auth-sig and has no host data: none is left
    // behind for it by a refusal)
    refused_by(
        "accounts",
        new_hosted(&mut chain, "alice", "keyholder", &[1]),
        "account already exists",
    );
    assert_eq!(account_made(&mut chain, NEW), None);
    assert_eq!(host_row(&chain, NEW), None);
    assert_eq!(host_row(&chain, "keyholder"), None);
    assert_eq!(
        account_made(&mut chain, "keyholder"),
        Some((account("auth-sig"), 0))
    );
    auth_any_answers(&mut chain, "bob", "alice", OPEN, "after a refusal");

    // MADE: on auth-any, with the bytes as they were given
    let data = [0x00, 0xff, 0x7b, 0x22, 0x00];
    assert_eq!(new_hosted(&mut chain, "alice", NEW, &data), ok);
    assert_eq!(
        account_made(&mut chain, NEW),
        Some((account("auth-any"), 0))
    );
    assert_eq!(host_data_of(&mut chain, NEW), Some(data.to_vec()));
    assert_eq!(host_row(&chain, NEW), kept(NEW, &data));
    // ... and left to its host at once: its own sign-in and no other
    auth_any_answers(
        &mut chain,
        NEW,
        "alice",
        LEFT_TO_ITS_HOST,
        "made with host data",
    );
    // (nothing of whoever made it: alice is open as she was)
    assert_eq!(host_row(&chain, "alice"), None);
    auth_any_answers(&mut chain, "alice", NEW, OPEN, "who made the account");

    // a second time: the name is an account, and its row stays
    refused_by(
        "accounts",
        new_hosted(&mut chain, "alice", NEW, &[9]),
        "account already exists",
    );
    assert_eq!(host_row(&chain, NEW), kept(NEW, &data));

    // the bound itself is taken
    assert_eq!(new_hosted(&mut chain, "bob", "hostedtwo", &most), ok);
    assert_eq!(host_data_of(&mut chain, "hostedtwo"), Some(most.clone()));

    // the rules of `accounts` for a new name hold: a short name is its
    // own to make, and nothing is kept for it
    refused_by(
        "accounts",
        new_hosted(&mut chain, "alice", "short", &[1]),
        "account name must be at least 8 characters: short",
    );
    assert_eq!(host_row(&chain, "short"), None);

    // BY ITS SPELLING, for a name that is not its own number
    const SPELLED: &str = "abcdefghijklmnopqrstuvwx";
    assert!(account(SPELLED).is_hashed());
    let named = |name: &str| psio::to_pssz(&(name.to_string(), vec![5u8, 6]));
    assert_eq!(
        chain.call_started("alice", "auth-any", "newNamed", named(SPELLED)),
        ok
    );
    assert_eq!(
        account_made(&mut chain, SPELLED),
        Some((account("auth-any"), 0))
    );
    assert_eq!(host_row(&chain, SPELLED), kept(SPELLED, &[5, 6]));
    auth_any_answers(
        &mut chain,
        SPELLED,
        "alice",
        LEFT_TO_ITS_HOST,
        "made by its spelling",
    );
    // ... and a name that is its own number is not taken there
    refused_by(
        "auth-any",
        chain.call_started("alice", "auth-any", "newNamed", named("hostedtri")),
        "expected a hashed account name",
    );
    assert_eq!(account_made(&mut chain, "hostedtri"), None);
    assert_eq!(host_row(&chain, "hostedtri"), None);
}

// A SUBACCOUNT OF `auth-any` IS NOBODY'S TO MAKE THERE. `accounts` holds a
// numbered name to one rule: its sender is the name's base. `auth-any`
// makes an account by asking `accounts` as itself, so for a numbered name
// of ITS OWN that rule would pass for whoever asked. It refuses such a
// name itself, before anything is kept, with the words `accounts` has for
// a numbered name.
// FAULT (before this change, found by the second reading of it): any
// account had `auth-any` make `auth-any+1` to `auth-any+255`, each with
// host data of the asker's choice.
#[test]
fn auth_any_makes_no_subaccount_of_its_own_name() {
    let mut chain = auth_sig_chain_of_one_keyholder("auth-any-sub", &k1_key(59), &k1_key(60));
    const WORDS: &str = "Subaccounts can only be created by the primary account";
    for name in ["auth-any+1", "auth-any+2", "auth-any+255"] {
        // (the service's own number, with a number of 1 to 255 in its
        // last byte)
        assert_eq!(account(name).base(), account("auth-any"));
        assert!(account(name).is_subaccount());
        // THE FAULT
        refused_by(
            "auth-any",
            new_hosted(&mut chain, "alice", name, &[1, 2, 3]),
            WORDS,
        );
        assert_eq!(account_made(&mut chain, name), None, "{name}");
        assert_eq!(host_row(&chain, name), None, "{name}");
    }

    // A numbered name of ANOTHER account: refused by `accounts` in the
    // same words, whoever asks, the base itself included (who asks
    // `accounts` here is `auth-any`, not the base). No row stays.
    for sender in ["bob", "alice"] {
        refused_by(
            "accounts",
            new_hosted(&mut chain, sender, "alice+1", &[1, 2, 3]),
            WORDS,
        );
        assert_eq!(account_made(&mut chain, "alice+1"), None);
        assert_eq!(host_row(&chain, "alice+1"), None);
    }

    // (and a name that is no numbered name is made as before)
    assert_eq!(
        new_hosted(&mut chain, "alice", "hostedone", &[1, 2, 3]),
        Ok(Vec::new())
    );
    assert_eq!(
        account_made(&mut chain, "hostedone"),
        Some((account("auth-any"), 0))
    );
}

// WHAT ELSE A NEW NAME IS REFUSED FOR THERE. The rules of `accounts` hold
// for a name made through `auth-any`: a name that starts with `x-` is not
// made, by its number or by its spelling. And `newNamed` is `newAccount`
// in every refusal of the data: none, and more than the bound. A spelling
// is looked at before the data: one that is no name, or a name that is
// its own number, is refused for that whatever data comes with it. (No
// spelling is a numbered name of `auth-any`: a spelling holds no `+`, and
// a name kept by its spelling is not `auth-any`'s.) None of these leaves
// an account or a row.
#[test]
fn auth_any_refuses_a_new_name_by_its_spelling_as_by_its_number() {
    let mut chain = auth_sig_chain_of_one_keyholder("auth-any-named", &k1_key(61), &k1_key(62));
    const FOR_PROVIDERS: &str = "The 'x-' account prefix is reserved for infrastructure providers";
    const NO_DATA: &str = "no host data: an account made here is left to its host";
    const TOO_MUCH: &str = "host data is at most 2048 bytes";
    const NO_SPELLING: &str = "expected a hashed account name";
    // a name kept by its spelling
    const SPELLED: &str = "abcdefghijklmnopqrstuvwx";
    assert!(account(SPELLED).is_hashed());
    let named = |chain: &mut Chain, name: &str, data: &[u8]| {
        let arguments = psio::to_pssz(&(name.to_string(), data.to_vec()));
        chain.call_started("alice", "auth-any", "newNamed", arguments)
    };
    let nothing_of = |chain: &mut Chain, name: &str| {
        assert_eq!(account_made(chain, name), None, "{name}");
        assert_eq!(host_row(chain, name), None, "{name}");
    };

    // `x-`: by its number (a name that is its own number) ...
    const A_PROVIDERS: &str = "x-notify";
    assert!(!account(A_PROVIDERS).is_hashed());
    refused_by(
        "accounts",
        new_hosted(&mut chain, "alice", A_PROVIDERS, &[1]),
        FOR_PROVIDERS,
    );
    nothing_of(&mut chain, A_PROVIDERS);
    // ... and by its spelling
    const A_PROVIDERS_SPELLED: &str = "x-abcdefghijklmnopqrstuv";
    assert!(account(A_PROVIDERS_SPELLED).is_hashed());
    refused_by(
        "accounts",
        named(&mut chain, A_PROVIDERS_SPELLED, &[1]),
        FOR_PROVIDERS,
    );
    nothing_of(&mut chain, A_PROVIDERS_SPELLED);

    // `newNamed` with no data, and with more than the bound
    refused_by("auth-any", named(&mut chain, SPELLED, &[]), NO_DATA);
    let more = vec![7u8; 2049];
    refused_by("auth-any", named(&mut chain, SPELLED, &more), TOO_MUCH);
    nothing_of(&mut chain, SPELLED);

    // a spelling that is no name: a capital, a numbered name, the text of
    // a number, nothing, and more characters than a name has. Refused for
    // the spelling, also where the data would be refused too.
    let no_names = [
        "Abcdefghijklmnopqrstuvwx",
        "abcdefghijklmnopqrstuvwx+1",
        "auth-any+1",
        "#aaaaaaaaaaaab",
        "",
        "abcdefghijklmnopqrstuvwxy",
    ];
    for name in no_names {
        for data in [&[1u8, 2][..], &[], &more] {
            refused_by("auth-any", named(&mut chain, name, data), NO_SPELLING);
        }
    }
    // (nothing was kept for any of them: the one name that is a number)
    nothing_of(&mut chain, "abcdefghijklmnopqrstuvwx+1");
    nothing_of(&mut chain, "auth-any+1");
    // ... and a name that is its own number, with no data
    refused_by("auth-any", named(&mut chain, "hostedtri", &[]), NO_SPELLING);
    nothing_of(&mut chain, "hostedtri");

    // (the spelling with data is made, as before)
    assert_eq!(named(&mut chain, SPELLED, &[5, 6]), Ok(Vec::new()));
    assert_eq!(
        account_made(&mut chain, SPELLED),
        Some((account("auth-any"), 0))
    );
}

// THE TWO OTHER SERVICES THAT PASS THE QUESTION ON: `producers`, for the
// producers' joint account, asks each producer's own auth service; and
// `auth-multi`, for a shared account, asks the auth service of a member
// that is an account. `producers` passes both of the gateway's facts on
// unchanged, the bit of `flags` and whose sign-in the request carries, as
// `auth-delg` does. `auth-multi` passes the bit on each time and the
// sign-in as ONE thing a member is met by, asked about with no claim (the
// tests after this one). So a producer, or a member, whose account is
// left to its host is counted at a node's gateway under ITS OWN sign-in
// and no other: not with none, not under the joint or shared account's
// own, and not under another account's. In a block it is counted as
// before.
// The stored Rust modules are asked directly: no road sets the bit yet.

/// What a service that passes the question on answers for `sender`, whose
/// authority is that of the account `behind` it (a producer, a member),
/// against what it is to answer: asked as before; with the bit by a caller
/// that names no sign-in; with the bit and nobody signed in; with the bit
/// and the sign-in of `behind`; with the bit and `sender`'s own; with the
/// bit and that of `other`; and with no bit and the sign-in of `other`.
/// Each with the bit `flags` had before, and without. `ask` puts a packed
/// question to the service. `when`: said of a difference.
fn passed_on_answers(
    ask: &mut dyn FnMut(Vec<u8>) -> Result<Vec<u8>, String>,
    sender: &str,
    claims: &[Claim],
    behind: &str,
    other: &str,
    expected: [bool; 7],
    when: &str,
) {
    use psibase::services::transact::auth_interface::FIRST_AUTH_FLAG;
    for flags in [0, FIRST_AUTH_FLAG] {
        let gateway = flags | GATEWAY_FLAG;
        let question =
            |flags, signed_in| auth_question(flags, sender, asked_action(), claims, signed_in);
        let ways = [
            ("as before", question(flags, None)),
            ("the bit, four arguments", question(gateway, None)),
            ("the bit, nobody signed in", question(gateway, Some(None))),
            (
                "the bit, the sign-in of who stands behind",
                question(gateway, Some(Some(behind))),
            ),
            (
                "the bit, its own sign-in",
                question(gateway, Some(Some(sender))),
            ),
            (
                "the bit, another's sign-in",
                question(gateway, Some(Some(other))),
            ),
            (
                "no bit, another's sign-in",
                question(flags, Some(Some(other))),
            ),
        ];
        for ((way, question), expected) in ways.into_iter().zip(expected) {
            assert_eq!(
                ask(question),
                Ok(psio::to_pssz(&expected)),
                "{sender} {when}, flags {flags:#x}, asked {way}"
            );
        }
    }
}

/// Who stands behind is open: yes, however it is asked
const BEHIND_IS_OPEN: [bool; 7] = [true; 7];

/// Who stands behind is left to its host, in the order of
/// [`passed_on_answers`]: yes as before; at a gateway, under the sign-in
/// of who stands behind and no other; and yes where the bit is absent,
/// whichever sign-in the call names.
const BEHIND_IS_LEFT_TO_ITS_HOST: [bool; 7] = [true, false, false, true, false, false, true];

// THE PRODUCERS. A chain whose one producer in office is the account
// `hostprod`; the producers' joint account is asked about. (A chain of the
// first kind of this file: its services are called directly, and the name
// 0 makes its blocks.)
#[test]
fn producers_pass_the_gateway_facts_on_to_each_producers_service() {
    let mut chain = Chain::new("gateway-producers");
    const PRODUCER: &str = "hostprod";
    const JOINT: &str = "producers+3";
    let zero = AccountNumber::new(0);
    accounts_to_seat(&mut chain, &[PRODUCER, "bob"]);

    // `hostprod` is seated: a candidate with no key, and the one producer
    // in office (the name 0) decides the set alone
    let candidate = psio::to_pssz(&(String::new(), Claim::default(), Vec::<u8>::new()));
    let registered = producers_act(&mut chain, 0, account(PRODUCER), "regCandidate", candidate);
    assert_eq!(registered.answer, Ok(Vec::new()));
    let set = Change::Set {
        bft: false,
        producers: BoundedList(vec![account(PRODUCER)]),
    };
    let decided = producers_act(&mut chain, 0, zero, "propose", psio::to_pssz(&(set,)));
    decided.answer.expect("the one producer decides the set");
    a_block_more(&mut chain);
    a_block_more(&mut chain);
    assert_eq!(names_in_force(&chain), vec![account(PRODUCER)]);

    let ask = |chain: &mut Chain, expected: [bool; 7], when: &str| {
        passed_on_answers(
            &mut |question| pr(chain, "bob", "checkAuthSys", question),
            JOINT,
            &[],
            PRODUCER,
            "bob",
            expected,
            when,
        )
    };

    // the producer is open: the producers' account is what it was
    ask(&mut chain, BEHIND_IS_OPEN, "of an open producer");

    // the producer is left to its host
    let data = psio::to_pssz(&(vec![1u8, 2, 3],));
    assert_eq!(
        chain.call(PRODUCER, "auth-any", "setHost", data),
        Ok(Vec::new())
    );
    ask(
        &mut chain,
        BEHIND_IS_LEFT_TO_ITS_HOST,
        "of a producer with host data",
    );
}

// TWO PRODUCERS, ONE LEFT TO ITS HOST: what one sign-in counts for there.
// Both producers are needed (two of two). `producers` asks each producer's
// own service with the request's sign-in and counts every yes: one sign-in
// is not paired with one producer, as `auth-multi` pairs it with one
// member. So, with `hostprod` left to its host and seated
// - beside an OPEN producer: the joint account is let through at a gateway
//   under `hostprod`'s sign-in and no other;
// - beside a producer that `hostprod` OWNS (`auth-delg`): that ONE sign-in
//   is the yes of both, and it lets the joint account through alone. ONE
//   SIGN-IN COUNTS FOR EVERY PRODUCER IT STANDS BEHIND, as one key does
//   there in a block;
// - beside a second producer that is left to its host: no sign-in is both
//   producers', and at a gateway nothing lets the joint account through.
// Where no gateway asks, the answer is the yes it was.
// (The fault: `producers` passes no sign-in on. Then no sign-in lets the
// joint account through at a gateway.)
#[test]
fn producers_count_one_sign_in_for_every_producer_it_stands_behind() {
    const HOST: &str = "hostprod";
    const OPEN: &str = "openprod";
    const OWNED: &str = "ownedprod";
    const OTHER: &str = "otherprod";
    const JOINT: &str = "producers+3";
    /// At a gateway nothing lets it through; yes where no gateway asks
    const NO_SIGN_IN_IS_BOTH: [bool; 7] = [true, false, false, false, false, false, true];
    let cases = [
        (OPEN, BEHIND_IS_LEFT_TO_ITS_HOST, "beside an open producer"),
        (
            OWNED,
            BEHIND_IS_LEFT_TO_ITS_HOST,
            "beside a producer it owns",
        ),
        (
            OTHER,
            NO_SIGN_IN_IS_BOTH,
            "beside a second producer left to its host",
        ),
    ];
    for (second, expected, when) in cases {
        let mut chain = Chain::with_transact(
            &format!("gateway-two-producers-{second}"),
            wat::parse_str(TRANSACT_WAT).unwrap(),
            true,
            |_| {},
        );
        let zero = AccountNumber::new(0);
        accounts_to_seat(&mut chain, &[HOST, OPEN, OTHER, "bob"]);
        // `ownedprod` is an account of auth-delg whose owner is `hostprod`
        let owned = psio::to_pssz(&(account(OWNED), account(HOST), NewAccountMode::RequireNew));
        let made = chain.call(HOST, "auth-delg", "newAccount", owned);
        assert_eq!(made.map(|_| ()), Ok(()));
        // `hostprod` and `otherprod` are left to their host
        for left in [HOST, OTHER] {
            let data = psio::to_pssz(&(vec![1u8, 2, 3],));
            assert_eq!(
                chain.call(left, "auth-any", "setHost", data),
                Ok(Vec::new())
            );
        }

        // the two are seated: candidates with no key, and the one producer
        // in office (the name 0) decides the set alone
        for name in [HOST, second] {
            let candidate = psio::to_pssz(&(String::new(), Claim::default(), Vec::<u8>::new()));
            let registered = producers_act(&mut chain, 0, account(name), "regCandidate", candidate);
            assert_eq!(registered.answer, Ok(Vec::new()), "{name}");
        }
        let set = Change::Set {
            bft: false,
            producers: BoundedList(vec![account(HOST), account(second)]),
        };
        let decided = producers_act(&mut chain, 0, zero, "propose", psio::to_pssz(&(set,)));
        decided.answer.expect("the one producer decides the set");
        a_block_more(&mut chain);
        a_block_more(&mut chain);
        assert_eq!(names_in_force(&chain), vec![account(HOST), account(second)]);
        // (both are needed)
        assert_eq!(
            pr(
                &mut chain,
                "bob",
                "getThreshold",
                psio::to_pssz(&(account(JOINT),))
            ),
            Ok(psio::to_pssz(&2u32))
        );

        passed_on_answers(
            &mut |question| pr(&mut chain, "bob", "checkAuthSys", question),
            JOINT,
            &[],
            HOST,
            "bob",
            expected,
            when,
        );
    }
}

// A SHARED ACCOUNT. `team` is under `auth-multi` with one member that may
// approve, the account `hostmember`, and one approval needed. Every
// question here carries one claim, of a key that is nobody's: with no bit
// the member is met by it (its service asks nothing in a block); with the
// bit it is met by its own sign-in alone, and the claim counts for nothing.
#[test]
fn auth_multi_passes_the_gateway_facts_on_to_a_members_service() {
    let first = k1_key(71);
    let (mut chain, mut now) = multi_chain("gateway-auth-multi", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const MEMBER: &str = "hostmember";
    plain_account(&mut chain, &mut now, MEMBER);
    multi_team(
        &mut chain,
        &mut now,
        TEAM,
        &[key_member(genesis_hash(VERIFY_K1_WASM), &first.spki)],
        1,
    );
    members_become(&mut chain, &mut now, &mut nonce, TEAM, &first, &[MEMBER], 1);

    let claim = Claim {
        verifier: checker(VERIFY_K1_WASM),
        rawData: k1_key(72).spki.clone().into(),
    };
    let ask = |chain: &mut Chain, expected: [bool; 7], when: &str| {
        passed_on_answers(
            &mut |question| chain.call_started(MEMBER, "auth-multi", "checkAuthSys", question),
            TEAM,
            std::slice::from_ref(&claim),
            MEMBER,
            "bob",
            expected,
            when,
        )
    };

    // the member is open: the shared account is what it was
    ask(&mut chain, BEHIND_IS_OPEN, "of an open member");

    // the member is left to its host
    assert_eq!(set_host(&mut chain, MEMBER, &[1, 2, 3]), Ok(Vec::new()));
    ask(
        &mut chain,
        BEHIND_IS_LEFT_TO_ITS_HOST,
        "of a member with host data",
    );
}

// ONE SIGN-IN IS ONE MEMBER, AND IT NEEDS NO KEY. Where a shared account's
// own transaction is asked about, the things a member can be met by are
// each KEY among the claims and, where a node's gateway asks and the
// request carries a sign-in, that ONE sign-in. One thing counts for one
// member. A member that is a stored key is met by a key only. A member that
// is an account is asked about for a key with that key's claim alone and NO
// sign-in named, and for the sign-in with NO claim. So at a gateway an
// account that is left to its host is never met by a key, and is met by its
// own sign-in with no claim at all; and one sign-in is one approval,
// whatever accounts it stands behind (the same person in two capacities
// approves twice by a proposal, not here). Where no gateway asks there is
// no sign-in to pair with, whatever the call names: a block is applied
// with no gateway.
// FAULTS (before this change, found by the second reading of it): the
// sign-in went along with every key's question, so one sign-in and two
// keys that are nobody's were two approvals where the second member is an
// account the first owns; and a question with no claim was refused before
// any member was asked, so a member left to its host was not met by its
// sign-in alone.
// The stored Rust modules of auth-multi, auth-any and auth-delg.

/// Makes `name` an account that is left to its host
fn host_account(chain: &mut Chain, now: &mut i64, name: &str) {
    plain_account(chain, now, name);
    let data = psio::to_pssz(&(vec![1u8, 2, 3],));
    let kept = by_itself(chain, now, action(name, "auth-any", "setHost", data));
    assert_eq!(kept, Ok(Vec::new()));
}

/// Makes `name` an account of `auth-delg` whose owner is `owner`
fn owned_account(chain: &mut Chain, now: &mut i64, name: &str, owner: &str) {
    let mode = NewAccountMode::RequireNew;
    let arguments = psio::to_pssz(&(account(name), account(owner), mode));
    let made = by_itself(
        chain,
        now,
        action(owner, "auth-delg", "newAccount", arguments),
    );
    assert_eq!(made.map(|_| ()), Ok(()));
}

/// Makes the shared account `team` whose members are these accounts,
/// `needed` of them for a send ([`members_become`])
fn team_of_accounts(
    chain: &mut Chain,
    now: &mut i64,
    nonce: &mut u32,
    team: &str,
    names: &[&str],
    needed: u8,
) {
    let first = k1_key(73);
    let starts = [key_member(genesis_hash(VERIFY_K1_WASM), &first.spki)];
    multi_team(chain, now, team, &starts, 1);
    members_become(chain, now, nonce, team, &first, names, needed);
}

/// The claim a transaction carries for this K1 key
fn k1_claim(key: &Key) -> Claim {
    Claim {
        verifier: checker(VERIFY_K1_WASM),
        rawData: key.spki.clone().into(),
    }
}

/// Two claims of keys that are nobody's
fn claims_of_nobody() -> [Claim; 2] {
    [k1_claim(&k1_key(74)), k1_claim(&k1_key(75))]
}

/// What `auth-multi` answers about a send of the shared account `team`,
/// asked outright as anybody may ask it: with these flags, these claims
/// and this sign-in named (`None`: nobody's)
fn shared_account_asked(
    chain: &mut Chain,
    team: &str,
    flags: u32,
    claims: &[Claim],
    signed_in: Option<&str>,
) -> Result<bool, String> {
    let question = auth_question(flags, team, asked_action(), claims, Some(signed_in));
    chain
        .call_started(team, "auth-multi", "checkAuthSys", question)
        .map(|answer| psio::from_pssz(&answer).unwrap())
}

// THE FIRST FAULT, as the second reading gave it: `team` needs two of its
// two members, `hostmember`, who is left to its host, and `hostowned`, an
// account of `auth-delg` that `hostmember` owns. One sign-in as
// `hostmember` is yes for each of them asked by itself, and it is ONE
// approval.
#[test]
fn auth_multi_counts_one_sign_in_for_one_member() {
    let (mut chain, mut now) = multi_chain("gateway-multi-one-sign-in", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const EITHER: &str = "teameither";
    const HOST: &str = "hostmember";
    const OWNED: &str = "hostowned";
    host_account(&mut chain, &mut now, HOST);
    owned_account(&mut chain, &mut now, OWNED, HOST);
    let both = [HOST, OWNED];
    team_of_accounts(&mut chain, &mut now, &mut nonce, TEAM, &both, 2);
    // (the same two members, one needed)
    team_of_accounts(&mut chain, &mut now, &mut nonce, EITHER, &both, 1);
    let [c1, c2] = claims_of_nobody();
    let two = [c1.clone(), c2];
    let mut ask = |team: &str, flags: u32, claims: &[Claim], signed_in: Option<&str>| {
        shared_account_asked(&mut chain, team, flags, claims, signed_in)
    };

    // THE FAULT: one sign-in and two claims of keys that are nobody's
    assert_eq!(
        ask(TEAM, GATEWAY_FLAG, &two, Some(HOST)),
        Ok(false),
        "two claims of nobody's and the one sign-in"
    );
    // ... and with one such claim, and with none: the sign-in is one
    // thing, and it is met by one member
    assert_eq!(
        ask(TEAM, GATEWAY_FLAG, &[c1.clone()], Some(HOST)),
        Ok(false),
        "one claim of nobody's and the one sign-in"
    );
    assert_eq!(
        ask(TEAM, GATEWAY_FLAG, &[], Some(HOST)),
        Ok(false),
        "the one sign-in alone"
    );
    // (each of the two is met by that sign-in: where one is needed it is
    // enough, with no claim)
    assert_eq!(
        ask(EITHER, GATEWAY_FLAG, &[], Some(HOST)),
        Ok(true),
        "one needed"
    );
    // (the owned account's own sign-in is nobody's approval: its owner
    // decides)
    assert_eq!(
        ask(EITHER, GATEWAY_FLAG, &two, Some(OWNED)),
        Ok(false),
        "one needed, the owned account's sign-in"
    );

    // IN A BLOCK, AS BEFORE: no gateway asks, each member's service says
    // yes for any claim, and two keys are two members
    assert_eq!(ask(TEAM, 0, &two, None), Ok(true), "a block, two claims");
    assert_eq!(ask(TEAM, 0, &[c1], None), Ok(false), "a block, one claim");
}

// THE SECOND FAULT: `team` needs its one member, who is left to its host.
// A transaction of a password account carries no claim and no signature:
// the member is met by its own sign-in with no claim.
#[test]
fn auth_multi_meets_a_host_member_by_its_sign_in_with_no_claim() {
    let (mut chain, mut now) = multi_chain("gateway-multi-no-claim", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const HOST: &str = "hostmember";
    const OTHER: &str = "otherhost";
    host_account(&mut chain, &mut now, HOST);
    host_account(&mut chain, &mut now, OTHER);
    team_of_accounts(&mut chain, &mut now, &mut nonce, TEAM, &[HOST], 1);
    let mut ask = |signed_in: Option<&str>| {
        shared_account_asked(&mut chain, TEAM, GATEWAY_FLAG, &[], signed_in)
    };

    // THE FAULT
    assert_eq!(ask(Some(HOST)), Ok(true), "the member's own sign-in");
    // nobody's sign-in, another account's, and the shared account's own
    assert_eq!(ask(None), Ok(false), "nobody signed in");
    assert_eq!(ask(Some(OTHER)), Ok(false), "another's sign-in");
    assert_eq!(ask(Some(TEAM)), Ok(false), "the shared account's own");
}

// A KEY AND A SIGN-IN ARE TWO THINGS: `team` needs two of its two members,
// `hostmember`, who is left to its host, and a key. The key's claim meets
// the key, the sign-in meets the account: two approvals. Without the
// sign-in a second key meets nobody: at a gateway the account is not met
// by a key.
#[test]
fn auth_multi_pairs_a_sign_in_with_one_member_and_a_key_with_another() {
    let first = k1_key(73);
    let (mut chain, mut now) = multi_chain("gateway-multi-key-and-sign-in", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const HOST: &str = "hostmember";
    const OTHER: &str = "otherhost";
    host_account(&mut chain, &mut now, HOST);
    host_account(&mut chain, &mut now, OTHER);
    let starts = [key_member(genesis_hash(VERIFY_K1_WASM), &first.spki)];
    multi_team(&mut chain, &mut now, TEAM, &starts, 1);
    assert_eq!(
        accounts_join_the_first_key(&mut chain, &mut now, &mut nonce, TEAM, &first, &[HOST], 2),
        Some((vec![(Some(account(HOST)), false), (None, true)], 2, 2))
    );
    let (of_the_key, [of_nobody, _]) = (k1_claim(&first), claims_of_nobody());
    let mut ask = |claims: &[Claim], signed_in: Option<&str>| {
        shared_account_asked(&mut chain, TEAM, GATEWAY_FLAG, claims, signed_in)
    };

    // the key's claim and the account's sign-in: two
    let the_key = [of_the_key.clone()];
    assert_eq!(ask(&the_key, Some(HOST)), Ok(true), "the key, the sign-in");
    // either alone: one
    assert_eq!(ask(&the_key, None), Ok(false), "the key alone");
    assert_eq!(ask(&[], Some(HOST)), Ok(false), "the sign-in alone");
    // the key and another account's sign-in: one
    assert_eq!(ask(&the_key, Some(OTHER)), Ok(false), "another's sign-in");
    // the key and a key that is nobody's, with nobody signed in: at a
    // gateway the account is not met by a key
    let two_keys = [of_the_key, of_nobody.clone()];
    assert_eq!(ask(&two_keys, None), Ok(false), "two keys, no sign-in");
    // a key that is nobody's and the sign-in: the key member is met by its
    // own key only
    assert_eq!(
        ask(&[of_nobody], Some(HOST)),
        Ok(false),
        "nobody's key, the sign-in"
    );
}

// WHERE NO GATEWAY ASKS THERE IS NO SIGN-IN TO PAIR WITH, whatever the call
// names: anybody may send this question as an action, with any sign-in
// named, and that action runs in a block. And a block is as it was: a
// member that is left to its host is met there by ANY key's claim (its
// service asks nothing in a block), as an open account is.
#[test]
fn auth_multi_pairs_no_sign_in_where_no_gateway_asks() {
    use psibase::services::transact::auth_interface::FIRST_AUTH_FLAG;
    let (mut chain, mut now) = multi_chain("gateway-multi-no-bit", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const HOST: &str = "hostmember";
    host_account(&mut chain, &mut now, HOST);
    team_of_accounts(&mut chain, &mut now, &mut nonce, TEAM, &[HOST], 1);
    let [of_nobody, _] = claims_of_nobody();
    for flags in [0, FIRST_AUTH_FLAG] {
        let mut ask = |claims: &[Claim], signed_in: Option<&str>| {
            shared_account_asked(&mut chain, TEAM, flags, claims, signed_in)
        };
        // a sign-in named and no claim: no
        assert_eq!(ask(&[], Some(HOST)), Ok(false), "{flags:#x}, a sign-in");
        assert_eq!(ask(&[], None), Ok(false), "{flags:#x}, nothing");
        // one claim of a key that is nobody's: yes, as in a block today
        let one = [of_nobody.clone()];
        assert_eq!(ask(&one, None), Ok(true), "{flags:#x}, a claim");
        assert_eq!(ask(&one, Some(HOST)), Ok(true), "{flags:#x}, both");
    }
}

// A MEMBER THAT IS ITSELF A SHARED ACCOUNT is asked as any member that is an
// account: for the sign-in with no claim, and the sign-in is one thing
// there too. So one sign-in meets a member account that needs ONE of its
// members and not one that needs TWO: neither where its two members are
// each left to its host (`teampair`), nor where the second is an account
// the first owns (`teamkin`), each of which that sign-in opens.
#[test]
fn auth_multi_counts_one_sign_in_once_inside_a_member_that_is_a_shared_account() {
    let (mut chain, mut now) = multi_chain("gateway-multi-nested", Vec::new());
    let mut nonce = 0u32;
    const ONE: &str = "hostone";
    const TWO: &str = "hosttwo";
    const OWNED: &str = "hostowned";
    // (inner account, its members, how many it needs; the account above it)
    let teams: [(&str, [&str; 2], u8, &str); 3] = [
        ("teameither", [ONE, TWO], 1, "overeither"),
        ("teampair", [ONE, TWO], 2, "overpair"),
        ("teamkin", [ONE, OWNED], 2, "overkin"),
    ];
    host_account(&mut chain, &mut now, ONE);
    host_account(&mut chain, &mut now, TWO);
    owned_account(&mut chain, &mut now, OWNED, ONE);
    for (inner, members, needed, over) in teams {
        team_of_accounts(&mut chain, &mut now, &mut nonce, inner, &members, needed);
        team_of_accounts(&mut chain, &mut now, &mut nonce, over, &[inner], 1);
    }
    let two = claims_of_nobody();
    // what each inner account and the account above it answer: with the
    // sign-in alone, and with two claims of nobody's beside it
    let mut answers = |signed_in: Option<&str>| {
        teams.map(|(inner, _, _, over)| {
            [inner, over].map(|team| {
                let alone = shared_account_asked(&mut chain, team, GATEWAY_FLAG, &[], signed_in);
                let beside = shared_account_asked(&mut chain, team, GATEWAY_FLAG, &two, signed_in);
                assert_eq!(alone, beside, "{team} under {signed_in:?}");
                alone.unwrap()
            })
        })
    };
    // (either, pair, kin), each as [the inner account, the one above it]
    let (yes, no) = ([true, true], [false, false]);
    assert_eq!(answers(Some(ONE)), [yes, no, no], "one sign-in");
    assert_eq!(answers(Some(TWO)), [yes, no, no], "the other sign-in");
    assert_eq!(answers(Some(OWNED)), [no, no, no], "the owned account's");
    assert_eq!(answers(None), [no, no, no], "nobody signed in");
}

// THROUGH TRANSACT: a shared account's own transaction, as a node's
// gateway asks about it before it runs it (`checkFirstAuth`) and tries it
// (`execTrx`). `team` needs its one member, who is left to its host; the
// transaction carries no claim. Transact asks `auth-multi` with the
// gateway's two facts, and `auth-multi` asks the member's service for the
// sign-in with no claim.
#[test]
fn a_shared_accounts_send_is_let_in_at_a_gateway_under_a_host_members_sign_in() {
    use psibase::services::transact::auth_interface::READ_ONLY_FLAG;
    let (mut chain, mut now) = multi_chain("gateway-multi-transact", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const HOST: &str = "hostmember";
    // (who asks, and another account)
    plain_account(&mut chain, &mut now, "bob");
    host_account(&mut chain, &mut now, HOST);
    team_of_accounts(&mut chain, &mut now, &mut nonce, TEAM, &[HOST], 1);
    let yes: Result<Vec<u8>, String> = Ok(psio::to_pssz(&true));
    let the_send = || vec![asks_its_auth_service(TEAM)];

    // what the gateway told; whether the transaction is let in
    let cases: [(Option<Option<&str>>, bool); 5] = [
        (None, false),
        (Some(None), false),
        (Some(Some(HOST)), true),
        (Some(Some(TEAM)), false),
        (Some(Some("bob")), false),
    ];
    for (told, let_in) in cases {
        let gateway = told.and_then(gateway_told);
        let (trace, answer) = first_auth_checked(&mut chain, the_send(), gateway);
        let when = format!("the gateway told {told:?}");
        // the one question of Transact's, with no claim
        let flags = if told.is_some() {
            READ_ONLY_FLAG | GATEWAY_FLAG
        } else {
            READ_ONLY_FLAG
        };
        assert_eq!(
            auth_questions_in(&trace, "auth-multi"),
            vec![auth_question(flags, TEAM, asked_action(), &[], told)],
            "{when}: the question"
        );
        // what the member's service is asked: about the member, with the
        // flags whole, no claim and the sign-in; with no sign-in, nothing
        let of_the_member = match told {
            Some(Some(_)) => vec![auth_question(flags, HOST, asked_action(), &[], told)],
            _ => Vec::new(),
        };
        assert_eq!(
            auth_questions_in(&trace, "auth-any"),
            of_the_member,
            "{when}: the member's question"
        );
        let expected = if let_in {
            yes.clone()
        } else {
            Err(no_authority_for(TEAM))
        };
        assert_eq!(answer, expected, "{when}");
    }

    // the trial: it runs under the member's sign-in and under no other
    let (_, result) = tried(&mut chain, the_send(), gateway_told(None));
    assert_eq!(result, Err(no_authority_for(TEAM)));
    let (_, result) = tried(&mut chain, the_send(), gateway_told(Some("bob")));
    assert_eq!(result, Err(no_authority_for(TEAM)));
    let (_, result) = tried(&mut chain, the_send(), gateway_told(Some(HOST)));
    assert_eq!(result, Ok(()));
}

// ---------------------------------------------------------------------
// auth-multi: A MEMBER'S KEY IS A CLAIM BY THE ID OF ITS CHECKER'S CODE
// (doc/consensus/claims-build.md, 3.3; gofractally/psibase#3275). The
// Rust service of a shared account (packages/system/MultiAuth/service;
// its module is stored in tests/data), through the Rust transact, accounts,
// setcode and verify services. What it calls beside those has no stored
// module and is stood in by a module that answers one packed value:
// `roles` (the registry it tells an account's members to, which answers
// who was told before: here nobody) and a definer (which answers an
// account's members).

const AUTH_MULTI_WASM: &[u8] = include_bytes!("data/auth-multi-service.wasm");

/// What `auth-multi` refuses a key with that is not in the record and
/// does not name the code a checker of its type holds
const NEW_KEY: &str = "a new key must name the code a verifier allowed for its type holds now";

// `auth-multi`'s `Member`, `Record` and `MemberSet` and `roles`' `Grant`,
// member for member as the services declare them: they pack the same.

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct MultiMember {
    account: Option<AccountNumber>,
    /// The claim a transaction carries for this key
    key: Option<Claim>,
    /// 3: may approve
    level: u8,
    label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct MultiRecord {
    account: AccountNumber,
    members: Vec<MultiMember>,
    needed: u8,
    control: u8,
    public: bool,
    lifetime: u32,
    definer: Option<AccountNumber>,
    changes: u32,
    changed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct MultiSet {
    members: Vec<MultiMember>,
    needed: u8,
    control: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct RolesGrant {
    user: AccountNumber,
    level: u8,
}

/// A service that answers every action with these bytes
fn answering(bytes: &[u8]) -> Vec<u8> {
    let data: String = bytes.iter().map(|byte| format!("\\{byte:02x}")).collect();
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "{data}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 32768))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $setRetval (i32.const 0) (i32.const {size}))))"#,
        size = bytes.len()
    ))
    .unwrap()
}

/// Other code than `accepts_anything` that accepts whatever claim and
/// proof it is handed
fn accepts_anything_too() -> Vec<u8> {
    answering(&[1])
}

/// A P-256 key
fn p256_spki(seed: u8) -> Vec<u8> {
    spki(
        R1_ALGORITHM,
        p256::ecdsa::SigningKey::from_slice(&[seed; 32])
            .unwrap()
            .verifying_key()
            .to_encoded_point(true)
            .as_bytes(),
    )
}

/// A member that is a key: the claim a transaction carries for it, which
/// names `code`
fn key_member(code: psibase::Checksum256, spki: &[u8]) -> MultiMember {
    MultiMember {
        account: None,
        key: Some(Claim {
            verifier: code,
            rawData: spki.to_vec().into(),
        }),
        level: 3,
        label: String::new(),
    }
}

/// `team` sets its record: these members, `needed` of them for a send
/// and for a change of control
fn set_record(team: &str, members: &[MultiMember], needed: u8) -> Action {
    action(
        team,
        "auth-multi",
        "setRecord",
        psio::to_pssz(&(
            account(team),
            members.to_vec(),
            needed,
            needed,
            false,
            3600u32,
        )),
    )
}

fn set_definer(sender: &str, team: &str, definer: Option<&str>) -> Action {
    action(
        sender,
        "auth-multi",
        "setDefiner",
        psio::to_pssz(&(account(team), definer.map(account))),
    )
}

/// The record `auth-multi` keeps of this account
fn multi_record(chain: &Chain, team: &str) -> Option<MultiRecord> {
    let mut at = psio::to_key(&(account("auth-multi"), 0u16, 0u8));
    at.extend_from_slice(&psio::to_key(&account(team)));
    chain
        .block()
        .db
        .kv_get_raw(DbId::Service, &at)
        .unwrap()
        .map(|row| psio::from_pssz(&row.to_vec()).unwrap())
}

/// The members of the record, and the definer it names
fn members_of(chain: &Chain, team: &str) -> Option<(Vec<MultiMember>, Option<AccountNumber>)> {
    multi_record(chain, team).map(|record| (record.members, record.definer))
}

/// One action by itself in a block of its own. No transaction, so nobody's
/// auth service is asked: for what a test sets up, and for an action whose
/// sender needs no approval of a shared account.
fn by_itself(chain: &mut Chain, now: &mut i64, act: Action) -> Result<Vec<u8>, String> {
    let bc = chain.block();
    bc.call_start_block().unwrap();
    let answer = chain.act_in(bc, DbMode::transaction(), packed_empty(act));
    *now = seconds(status(chain).head.unwrap().header.time);
    answer
}

/// A chain with `auth-multi` and what it calls, the accounts of `more`
/// beside them, and the time of its head. `setcode` has counted the code
/// of the first block (`init`), so a hold from here on is one more holder.
fn multi_chain(name: &str, more: Vec<(&str, u64, Vec<u8>)>) -> (Chain, i64) {
    // `verify-br1` with no flag: the chain's authority made it nobody's
    // checker
    multi_chain_with(name, 0, more)
}

/// [`multi_chain`] with these flags on `verify-br1`
fn multi_chain_with(name: &str, br1_flags: u64, more: Vec<(&str, u64, Vec<u8>)>) -> (Chain, i64) {
    let mut services = vec![
        ("auth-multi", 0, AUTH_MULTI_WASM.to_vec()),
        (
            "roles",
            0,
            answering(&psio::to_pssz(&Vec::<RolesGrant>::new())),
        ),
        // Code that accepts every proof, under an account the table of
        // verifiers does not name
        ("yes-code", 0, accepts_anything()),
        // and under a name the table allows for a P-256 key
        ("verify-br1", br1_flags, accepts_anything_too()),
    ];
    services.extend(more);
    let mut chain = Chain::with_services(name, transact_wasm(), true, services, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        push(
            bc,
            boot,
            vec![
                action("accounts", "accounts", "init", Vec::new()),
                action("transact", "transact", "finishBoot", Vec::new()),
            ],
        )
        .unwrap();
    });
    let mut now = 0;
    assert_eq!(
        by_itself(
            &mut chain,
            &mut now,
            action("yes-code", "setcode", "init", Vec::new())
        ),
        Ok(Vec::new())
    );
    (chain, now)
}

/// Makes the account `name`, under an auth service that asks nothing
fn plain_account(chain: &mut Chain, now: &mut i64, name: &str) {
    let made = by_itself(
        chain,
        now,
        action(
            "accounts",
            "accounts",
            "newAccount",
            psio::to_pssz(&(
                account(name),
                account("auth-any"),
                NewAccountMode::RequireNew,
            )),
        ),
    );
    assert_eq!(made.map(|_| ()), Ok(()));
}

/// `team` selects `auth-multi`, which then has its record
fn select_multi(chain: &mut Chain, now: &mut i64, team: &str) {
    let selected = by_itself(
        chain,
        now,
        action(
            team,
            "accounts",
            "setAuthServ",
            psio::to_pssz(&(account("auth-multi"),)),
        ),
    );
    assert_eq!(selected, Ok(Vec::new()));
}

/// Makes the account `team`, has it set this record and puts it under
/// `auth-multi`
fn multi_team(chain: &mut Chain, now: &mut i64, team: &str, members: &[MultiMember], needed: u8) {
    plain_account(chain, now, team);
    assert_eq!(
        by_itself(chain, now, set_record(team, members, needed)),
        Ok(Vec::new())
    );
    select_multi(chain, now, team);
}

/// An ordinary action sent as `team`: it answers the account's auth
/// service where the transaction is taken ([`taken_as_multi`])
fn asks_its_auth(team: &str) -> Action {
    action(
        team,
        "accounts",
        "getAuthOf",
        psio::to_pssz(&(account(team),)),
    )
}

fn taken_as_multi() -> Result<Vec<u8>, String> {
    Ok(psio::to_pssz(&account("auth-multi")))
}

/// What transact refuses an action with whose sender's auth service said
/// no
fn not_approved(team: &str, service: &str, method: &str) -> Result<Vec<u8>, String> {
    Err(format!(
        "Authorization for {team} -> {service}::{} failed",
        MethodNumber::from(method)
    ))
}

/// `verify-k1` is given the module not compressed: other bytes than the
/// first block stored for it, so another id, and the same check. Answers
/// that code's hash.
fn give_k1_other_code(chain: &mut Chain, now: &mut i64) -> psibase::Checksum256 {
    let plain = psibase::code_not_compressed(VERIFY_K1_WASM);
    let hash = psibase::sha256(&plain);
    assert_ne!(hash, genesis_hash(VERIFY_K1_WASM));
    let given = by_itself(
        chain,
        now,
        action(
            "verify-k1",
            "setcode",
            "setCode",
            psio::to_pssz(&(
                account("verify-k1"),
                0u8,
                1u8,
                VERIFY_K1_WASM.len() as u32,
                plain.to_vec(),
            )),
        ),
    );
    assert_eq!(given, Ok(Vec::new()));
    assert_eq!(
        code_of(chain, "verify-k1").map(|row| row.codeHash),
        Some(hash)
    );
    hash
}

// A NEW KEY IS STORED BY THE HASH OF THE CODE ITS TYPE'S CHECKER HOLDS
// NOW, AND `auth-multi` THEN HOLDS THAT CODE at `setcode`, as `auth-sig` does:
// the hold is what keeps the key usable when the checker's account is
// given other code. FAULT (before this change): `setRecord` looked at the
// length of a key's bytes and at nothing else, and nothing held the code
// a stored key names.
#[test]
fn auth_multi_stores_a_new_key_by_the_hash_of_its_checkers_code_and_holds_that_code() {
    let (a, b) = (k1_key(41), k1_key(42));
    let p256 = p256_spki(43);
    let (mut chain, mut now) = multi_chain("auth-multi-new-key", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    let (k1_hash, r1_hash) = (genesis_hash(VERIFY_K1_WASM), genesis_hash(VERIFY_R1_WASM));
    let (k1, r1) = (genesis_hash(VERIFY_K1_WASM), genesis_hash(VERIFY_R1_WASM));

    // Each checker's code has one holder, the checker's account
    assert_eq!(
        (refs(&chain, &k1_hash), refs(&chain, &r1_hash)),
        (Some(1), Some(1))
    );
    assert!(!held(&chain, "auth-multi", &k1_hash));

    // AN ACCOUNT THAT IS NOT UNDER THE SERVICE YET sets its record, as
    // every account does before it selects the service: the key is stored
    // as the claim that names the code `verify-k1` holds, and the service
    // is one more holder of that code.
    plain_account(&mut chain, &mut now, TEAM);
    let first = vec![key_member(k1, &a.spki)];
    assert_eq!(
        by_itself(&mut chain, &mut now, set_record(TEAM, &first, 1)),
        Ok(Vec::new())
    );
    assert_eq!(members_of(&chain, TEAM), Some((first.clone(), None)));
    assert!(held(&chain, "auth-multi", &k1_hash));
    assert_eq!(refs(&chain, &k1_hash), Some(2));
    select_multi(&mut chain, &mut now, TEAM);
    // The key signs for the account by a claim that names that id
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            k1,
            asks_its_auth(TEAM),
            &[&a]
        ),
        (Ok(()), taken_as_multi())
    );

    // UNDER THE SERVICE, BY ITS CONTROL RULE: a key of another type comes
    // in with the hash of the code its own type's checker holds, and that
    // code is held too. A second key of the first type: the code is held
    // already, and is held once.
    let second = vec![
        key_member(k1, &a.spki),
        key_member(r1, &p256),
        key_member(k1, &b.spki),
    ];
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            k1,
            set_record(TEAM, &second, 1),
            &[&a]
        ),
        (Ok(()), Ok(Vec::new()))
    );
    assert_eq!(members_of(&chain, TEAM), Some((second, None)));
    assert!(held(&chain, "auth-multi", &r1_hash));
    assert_eq!(
        (refs(&chain, &k1_hash), refs(&chain, &r1_hash)),
        (Some(2), Some(2))
    );
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            k1,
            asks_its_auth(TEAM),
            &[&b]
        ),
        (Ok(()), taken_as_multi())
    );
}

// A NEW KEY THAT NAMES ANYTHING ELSE IS REFUSED, in the rule's words, as
// an account's first record and beside the key of an account under the
// service alike. FAULT (before this change): each of these was stored. The
// first is what the pages and the terminal once wrote (a checker
// account's NUMBER where the hash belongs: bytes that name no code); the
// third and fourth are keys that code which accepts everything would
// have signed for.
#[test]
fn auth_multi_refuses_a_new_key_that_names_no_current_checker_of_its_type() {
    let (a, b) = (k1_key(44), k1_key(45));
    let p256 = p256_spki(46);
    let (mut chain, mut now) = multi_chain("auth-multi-refused-key", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const NEW: &str = "newteam";
    let (k1, r1) = (genesis_hash(VERIFY_K1_WASM), genesis_hash(VERIFY_R1_WASM));
    let (yes, br1) = (
        genesis_hash(&accepts_anything()),
        genesis_hash(&accepts_anything_too()),
    );
    // (what holds the two on this chain: neither carries the flag)
    let holds =
        |chain: &Chain, name: &str| code_of(chain, name).map(|row| (row.codeHash, row.flags));
    assert_eq!(holds(&chain, "yes-code"), Some((yes, 0)));
    assert_eq!(holds(&chain, "verify-br1"), Some((br1, 0)));
    assert_ne!(yes, br1);

    let stored = vec![key_member(k1, &a.spki)];
    multi_team(&mut chain, &mut now, TEAM, &stored, 1);
    plain_account(&mut chain, &mut now, NEW);

    let cases = [
        (
            "the number of the checker's account where the hash belongs",
            key_member(number_as_hash(account("verify-k1")), &b.spki),
        ),
        (
            "32 zero bytes, which name no code",
            key_member([0; 32], &b.spki),
        ),
        // (The service asks this one twice over: the library's test of a
        // current checker, and then the code row to hold, found by the
        // whole hash. Either alone refuses it in these words.)
        (
            "a hash that only begins like the checker's: its first 8 bytes, zeros after",
            key_member(look_alike(&k1), &b.spki),
        ),
        (
            "code that accepts everything, under an account the table does not name",
            key_member(yes, &b.spki),
        ),
        (
            "such code under a name the table allows for the key's type, without the flag",
            key_member(br1, &p256),
        ),
        (
            "the code of another type's checker",
            key_member(r1, &b.spki),
        ),
        (
            "a checker's code, for bytes that are no key of a type the table knows",
            key_member(k1, b"no key"),
        ),
    ];
    let refused: Result<Vec<u8>, String> = Err(NEW_KEY.to_string());
    let (mut seen, mut meant) = (Vec::new(), Vec::new());
    for (what, member) in &cases {
        // As the first record of an account
        let first = by_itself(&mut chain, &mut now, set_record(NEW, &[member.clone()], 1));
        // Beside the key the record has, by the control rule (that key's
        // claim)
        let mut members = stored.clone();
        members.push(member.clone());
        let later = run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            k1,
            set_record(TEAM, &members, 1),
            &[&a],
        );
        seen.push((*what, first, later));
        meant.push((*what, refused.clone(), (Ok(()), refused.clone())));
    }
    assert_eq!(seen, meant);

    // Nothing of them stayed, and nothing more is held
    assert_eq!(multi_record(&chain, NEW), None);
    assert_eq!(members_of(&chain, TEAM), Some((stored, None)));
    for module in [
        accepts_anything(),
        accepts_anything_too(),
        VERIFY_R1_WASM.to_vec(),
    ] {
        assert!(!held(&chain, "auth-multi", &genesis_hash(&module)));
    }
}

// A KEY THAT IS IN THE RECORD IS KEPT AS IT IS: with the id it was stored
// with, whatever its checker's account holds by then, and it goes on
// signing by that id because `auth-multi` holds the code. FAULT (before
// this change): nothing held that code, so a key member could approve
// nothing from the moment its checker's account was given other code (a
// new version; the same module compressed again by an install).
#[test]
fn auth_multi_keeps_a_stored_key_when_its_checkers_account_is_given_other_code() {
    let (a, b, c) = (k1_key(47), k1_key(48), k1_key(49));
    let (mut chain, mut now) = multi_chain("auth-multi-kept-key", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    let first_hash = genesis_hash(VERIFY_K1_WASM);
    let first = genesis_hash(VERIFY_K1_WASM);
    let by_first = first;
    let no = not_approved(TEAM, "accounts", "getAuthOf");

    multi_team(&mut chain, &mut now, TEAM, &[key_member(first, &a.spki)], 1);
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            asks_its_auth(TEAM),
            &[&a]
        ),
        (Ok(()), taken_as_multi())
    );

    // THE CHECKER'S ACCOUNT IS GIVEN OTHER CODE. No account runs the first
    // code any more; the key still signs by the id it was stored with,
    // checked by that code, which `auth-multi` alone holds now.
    let second_hash = give_k1_other_code(&mut chain, &mut now);
    let second = second_hash;
    let by_second = second;
    assert_ne!(first, second);
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            asks_its_auth(TEAM),
            &[&a]
        ),
        (Ok(()), taken_as_multi())
    );
    assert!(held(&chain, "auth-multi", &first_hash));
    assert_eq!(refs(&chain, &first_hash), Some(1));
    assert!(code_by_hash(&chain, &first_hash).is_some());
    // A claim that names the code the account holds now: that code takes
    // the proof, and the claim is not the member's
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_second,
            asks_its_auth(TEAM),
            &[&a]
        ),
        (Ok(()), no.clone())
    );

    // THE RECORD IS SET AGAIN WITH THE KEY AS IT IS: kept, and not asked
    // whether its id is still a checker's. The new key beside it names the
    // code the account holds now, and that code is held from here.
    assert!(!held(&chain, "auth-multi", &second_hash));
    let kept = vec![key_member(first, &a.spki), key_member(second, &b.spki)];
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            set_record(TEAM, &kept, 1),
            &[&a]
        ),
        (Ok(()), Ok(Vec::new()))
    );
    assert_eq!(members_of(&chain, TEAM), Some((kept.clone(), None)));
    assert!(held(&chain, "auth-multi", &second_hash));
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            asks_its_auth(TEAM),
            &[&a]
        ),
        (Ok(()), taken_as_multi())
    );
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_second,
            asks_its_auth(TEAM),
            &[&b]
        ),
        (Ok(()), taken_as_multi())
    );
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            asks_its_auth(TEAM),
            &[&b]
        ),
        (Ok(()), no.clone())
    );

    // ONLY A KEY THAT IS IN THE RECORD: another key gets the id the stored
    // key has no more, though the code is held
    let mut with_another = kept.clone();
    with_another.push(key_member(first, &c.spki));
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            set_record(TEAM, &with_another, 1),
            &[&a]
        ),
        (Ok(()), Err(NEW_KEY.to_string()))
    );
    assert_eq!(members_of(&chain, TEAM), Some((kept, None)));

    // THE KEY MOVES to the code its checker's account holds now when the
    // record names it with that hash (other 32 bytes: a new key by the
    // rule). From then the hash it had is not in the record, and it cannot
    // go back.
    let moved = vec![key_member(second, &a.spki), key_member(second, &b.spki)];
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            set_record(TEAM, &moved, 1),
            &[&a]
        ),
        (Ok(()), Ok(Vec::new()))
    );
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_second,
            asks_its_auth(TEAM),
            &[&a]
        ),
        (Ok(()), taken_as_multi())
    );
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            asks_its_auth(TEAM),
            &[&a]
        ),
        (Ok(()), no)
    );
    let back = vec![key_member(first, &a.spki), key_member(second, &b.spki)];
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_second,
            set_record(TEAM, &back, 1),
            &[&a]
        ),
        (Ok(()), Err(NEW_KEY.to_string()))
    );
    assert_eq!(members_of(&chain, TEAM), Some((moved, None)));
}

// A CLAIM COUNTS FOR A MEMBER'S KEY WHERE IT IS THAT MEMBER'S STORED
// CLAIM: the same 32 bytes and the same key. Any stored code can check a
// claim, so the key a claim carries says nothing by itself. (The service
// compared whole claims before this change too: this did not fail against
// the module as it was. It fails where a claim is counted by its key
// alone.)
#[test]
fn auth_multi_counts_a_claim_for_a_members_key_only_under_the_hash_stored_with_it() {
    let (a, b, c) = (k1_key(50), k1_key(51), k1_key(52));
    let (mut chain, mut now) = multi_chain("auth-multi-claim", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const PAIR: &str = "pair";
    let by_k1 = checker(VERIFY_K1_WASM);
    let by_yes = checker(&accepts_anything());
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let no = not_approved(TEAM, "accounts", "getAuthOf");

    let stored = vec![key_member(k1, &a.spki)];
    multi_team(&mut chain, &mut now, TEAM, &stored, 1);
    // The transaction's claim is the stored one
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_k1,
            asks_its_auth(TEAM),
            &[&a]
        ),
        (Ok(()), taken_as_multi())
    );
    // THE SAME KEY UNDER A HASH THAT ONLY BEGINS LIKE THE STORED ONE: its
    // first 8 bytes, and zeros after them. It names no code, so the node
    // refuses the proof; and the claim is not the member's, whose claim
    // is all 32 bytes.
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            look_alike(&k1),
            asks_its_auth(TEAM),
            &[&a]
        ),
        (
            Err("the claim names code this chain does not hold".to_string()),
            no.clone()
        )
    );
    // THE SAME KEY UNDER ANOTHER ID. The code named accepts everything, so
    // the node takes the proof; the claim is not the member's.
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_yes,
            asks_its_auth(TEAM),
            &[&a]
        ),
        (Ok(()), no.clone())
    );
    // The same for the control rule: the record is not changed by it
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_yes,
            set_record(TEAM, &[key_member(k1, &c.spki)], 1),
            &[&a]
        ),
        (Ok(()), not_approved(TEAM, "auth-multi", "setRecord"))
    );
    assert_eq!(members_of(&chain, TEAM), Some((stored, None)));
    // Another key under the stored id, and no claim at all
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_k1,
            asks_its_auth(TEAM),
            &[&c]
        ),
        (Ok(()), no.clone())
    );
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_k1,
            asks_its_auth(TEAM),
            &[]
        ),
        (Ok(()), no)
    );

    // EACH CLAIM COUNTS FOR ONE MEMBER: two of two keys
    multi_team(
        &mut chain,
        &mut now,
        PAIR,
        &[key_member(k1, &a.spki), key_member(k1, &b.spki)],
        2,
    );
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_k1,
            asks_its_auth(PAIR),
            &[&a]
        ),
        (Ok(()), not_approved(PAIR, "accounts", "getAuthOf"))
    );
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_k1,
            asks_its_auth(PAIR),
            &[&a, &b]
        ),
        (Ok(()), taken_as_multi())
    );
}

// A KEY IN A DEFINER'S ANSWER WAS NEVER SETTLED BY THIS SERVICE: it counts
// only where the transaction's claim equals it AND its id is that of the
// code a checker of the key's type holds now. FAULT (before this change):
// a definer's key counted by equality alone, so a definer that answered a
// key under code which accepts everything had made an account anybody
// could send as who knew that key's public bytes.
#[test]
fn auth_multi_counts_a_definers_key_only_under_the_hash_of_a_current_checker() {
    let (a, d1, d2) = (k1_key(53), k1_key(54), k1_key(55));
    let d3 = Key {
        spki: p256_spki(56),
        // (the proof is this key's signature: no proof of a P-256 key,
        // and the code named takes it all the same)
        signing: k256::ecdsa::SigningKey::from_slice(&[57u8; 32]).unwrap(),
    };
    // (a K1 key that the definer answers under the code of the P-256
    // checker)
    let d4 = k1_key(65);
    // (a K1 key that the definer answers under a hash that only begins
    // like its checker's)
    let d5 = k1_key(66);
    let first = genesis_hash(VERIFY_K1_WASM);
    let r1 = genesis_hash(VERIFY_R1_WASM);
    let (yes, br1) = (
        genesis_hash(&accepts_anything()),
        genesis_hash(&accepts_anything_too()),
    );
    let answer = MultiSet {
        members: vec![
            key_member(first, &d1.spki),
            key_member(yes, &d2.spki),
            key_member(br1, &d3.spki),
            key_member(r1, &d4.spki),
            key_member(look_alike(&first), &d5.spki),
        ],
        needed: 1,
        control: 1,
    };
    // (the definer: a module that answers this set to every `authSet`)
    let (mut chain, mut now) = multi_chain(
        "auth-multi-definer",
        vec![("definer", 0, answering(&psio::to_pssz(&answer)))],
    );
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    let by_first = first;
    let no = not_approved(TEAM, "accounts", "getAuthOf");

    // The account names the definer, a change of control by its key. From
    // here no list is stored, and the key the record had is no member.
    multi_team(&mut chain, &mut now, TEAM, &[key_member(first, &a.spki)], 1);
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            set_definer(TEAM, TEAM, Some("definer")),
            &[&a]
        ),
        (Ok(()), Ok(Vec::new()))
    );
    assert_eq!(
        members_of(&chain, TEAM),
        Some((Vec::new(), Some(account("definer"))))
    );
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            asks_its_auth(TEAM),
            &[&a]
        ),
        (Ok(()), no.clone())
    );

    // The definer's key under the hash of the code its type's checker
    // holds
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            asks_its_auth(TEAM),
            &[&d1]
        ),
        (Ok(()), taken_as_multi())
    );
    // THE FAULT: its key under code that accepts everything. The claim is
    // the definer's, the node takes the proof, and it counts for nothing.
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            yes,
            asks_its_auth(TEAM),
            &[&d2]
        ),
        (Ok(()), no.clone())
    );
    // The same under a name the table allows for the key's type, which
    // carries no flag on this chain (K3)
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            br1,
            asks_its_auth(TEAM),
            &[&d3]
        ),
        (Ok(()), no.clone())
    );
    // A KEY UNDER THE CODE OF ANOTHER TYPE'S CHECKER. `verify-r1` is a
    // checker of this chain and its id is a current checker's: of P-256
    // keys, and this key is none. The id is asked for the key's own type.
    // (That code takes no proof for such a key, so the node refuses the
    // proof here; what is shown is the service's own answer.)
    assert!(code_of(&chain, "verify-r1")
        .is_some_and(|row| { row.flags & CodeRow::IS_VERIFY != 0 && row.codeHash == r1 }));
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            r1,
            asks_its_auth(TEAM),
            &[&d4]
        )
        .1,
        no.clone()
    );
    // A KEY UNDER A HASH THAT ONLY BEGINS LIKE ITS CHECKER'S: the first 8
    // bytes of the hash of the code `verify-k1` holds, and zeros after
    // them. The claim is the definer's to the byte, and it counts for
    // nothing: all 32 bytes are asked of a current checker. (No code has
    // that hash, so the node refuses the proof; what is shown beside it
    // is the service's own answer.) It fails where the hashes are
    // compared by their first bytes: the key then approves.
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            look_alike(&first),
            asks_its_auth(TEAM),
            &[&d5]
        ),
        (
            Err("the claim names code this chain does not hold".to_string()),
            no.clone()
        )
    );

    // THE CHECKER'S ACCOUNT IS GIVEN OTHER CODE. The definer's key, under
    // the hash of the code that account held, counts no more (the code is
    // still stored, held for the key the record had, so the node takes
    // the proof); and a claim under the hash of the code held now is not
    // what the definer answers.
    let second = give_k1_other_code(&mut chain, &mut now);
    assert!(code_by_hash(&chain, &genesis_hash(VERIFY_K1_WASM)).is_some());
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            asks_its_auth(TEAM),
            &[&d1]
        ),
        (Ok(()), no.clone())
    );
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            second,
            asks_its_auth(TEAM),
            &[&d1]
        ),
        (Ok(()), no)
    );
}

// `setDefiner` GIVING THE MEMBERS BACK TO THE RECORD FOLLOWS THE RULE OF
// `setRecord`. The record has no members while a definer is named, so
// every key of the definer's answer is a new key: it names the code a
// checker of its type holds now, and `auth-multi` then holds that code.
// FAULT (before this change): the answer became the stored list as it
// was, a key under code that accepts everything included.
#[test]
fn auth_multi_takes_the_members_back_from_a_definer_by_the_rule_of_set_record() {
    let (a, d1, d2) = (k1_key(58), k1_key(59), k1_key(60));
    let p256 = p256_spki(61);
    let first = genesis_hash(VERIFY_K1_WASM);
    let second_hash = psibase::sha256(&psibase::code_not_compressed(VERIFY_K1_WASM));
    let second = second_hash;
    let r1_hash = genesis_hash(VERIFY_R1_WASM);
    let (r1, yes) = (
        genesis_hash(VERIFY_R1_WASM),
        genesis_hash(&accepts_anything()),
    );
    let answers_members = |members: Vec<MultiMember>| {
        answering(&psio::to_pssz(&MultiSet {
            members,
            needed: 1,
            control: 1,
        }))
    };
    let now_members = vec![key_member(second, &d1.spki), key_member(r1, &p256)];
    let (mut chain, mut now) = multi_chain(
        "auth-multi-definer-back",
        vec![
            // A key under code that accepts everything
            (
                "def-yes",
                0,
                answers_members(vec![key_member(yes, &d2.spki)]),
            ),
            // The key the record had when the first definer was named,
            // under the id it had: the code `verify-k1` starts with
            (
                "def-old",
                0,
                answers_members(vec![key_member(first, &a.spki)]),
            ),
            // Keys under the code `verify-k1` is given below, and under
            // `verify-r1`'s
            ("def-now", 0, answers_members(now_members.clone())),
        ],
    );
    let mut nonce = 0u32;
    const TEAM: &str = "team";

    // The account names a definer, by its key; then the checker's account
    // is given other code
    multi_team(&mut chain, &mut now, TEAM, &[key_member(first, &a.spki)], 1);
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            first,
            set_definer(TEAM, TEAM, Some("def-yes")),
            &[&a]
        ),
        (Ok(()), Ok(Vec::new()))
    );
    assert_eq!(give_k1_other_code(&mut chain, &mut now), second_hash);
    assert!(!held(&chain, "auth-multi", &second_hash) && !held(&chain, "auth-multi", &r1_hash));

    // A KEY UNDER CODE THAT ACCEPTS EVERYTHING is not taken into the record
    assert_eq!(
        by_itself(&mut chain, &mut now, set_definer("def-yes", TEAM, None)),
        Err(NEW_KEY.to_string())
    );
    assert_eq!(
        members_of(&chain, TEAM),
        Some((Vec::new(), Some(account("def-yes"))))
    );

    // NOR IS THE KEY THE RECORD ONCE HAD, under the id it had then: it is
    // not in the record now, and its checker's account holds other code.
    // (A definer hands the account to another definer.)
    assert_eq!(
        by_itself(
            &mut chain,
            &mut now,
            set_definer("def-yes", TEAM, Some("def-old"))
        ),
        Ok(Vec::new())
    );
    assert_eq!(
        by_itself(&mut chain, &mut now, set_definer("def-old", TEAM, None)),
        Err(NEW_KEY.to_string())
    );
    assert_eq!(
        members_of(&chain, TEAM),
        Some((Vec::new(), Some(account("def-old"))))
    );

    // KEYS UNDER THE CODE THEIR CHECKERS' ACCOUNTS HOLD NOW are taken, and
    // `auth-multi` holds that code from here
    assert_eq!(
        by_itself(
            &mut chain,
            &mut now,
            set_definer("def-old", TEAM, Some("def-now"))
        ),
        Ok(Vec::new())
    );
    assert_eq!(
        by_itself(&mut chain, &mut now, set_definer("def-now", TEAM, None)),
        Ok(Vec::new())
    );
    assert_eq!(members_of(&chain, TEAM), Some((now_members, None)));
    assert!(held(&chain, "auth-multi", &second_hash) && held(&chain, "auth-multi", &r1_hash));
    // and the key signs for the account as any stored key does
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            second,
            asks_its_auth(TEAM),
            &[&d1]
        ),
        (Ok(()), taken_as_multi())
    );
}

/// What `auth-multi` refuses a list of members with in which one key is
/// two members
const KEY_TWICE: &str = "the same key is a member twice";

// A LIST OF MEMBERS NEVER HOLDS ONE KEY TWICE: no two members that are
// keys have the same key bytes, whatever code each names. A claim is an id
// and a key, so one key under two ids is two claims, and its one holder
// would be two approvals. FAULT (before this change): members were told
// apart by whole claims, so a key came in a second time under the id of a
// second checker of its type, or, once its checker's account had been
// given other code, under the id of that code beside the id it was stored
// with. (A definer's answer is not a record: a key it holds twice counts
// once, the test `auth_multi_counts_a_key_a_definer_answers_twice_once`.)
#[test]
fn auth_multi_refuses_one_key_as_two_members_whatever_code_each_names() {
    let a = k1_key(62);
    let p256 = p256_spki(64);
    let first = genesis_hash(VERIFY_K1_WASM);
    let by_first = first;
    let r1_hash = genesis_hash(VERIFY_R1_WASM);
    let br1_hash = genesis_hash(&accepts_anything_too());
    // One P-256 key under the code of each of the two checkers the table
    // allows for its type
    let twice = vec![key_member(r1_hash, &p256), key_member(br1_hash, &p256)];
    // ON THIS CHAIN `verify-br1` IS A CHECKER (the flag, from the first
    // block): a P-256 key has two checkers, and the code of either can be
    // named for it.
    let (mut chain, mut now) =
        multi_chain_with("auth-multi-one-key-twice", CodeRow::IS_VERIFY, Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const NEW: &str = "newteam";
    const ONE: &str = "oneteam";

    // The key under the second checker's code, by itself, is taken and
    // that code held
    assert_eq!(
        code_of(&chain, "verify-br1").map(|row| (row.flags, row.codeHash)),
        Some((CodeRow::IS_VERIFY, br1_hash))
    );
    plain_account(&mut chain, &mut now, ONE);
    assert_eq!(
        by_itself(&mut chain, &mut now, set_record(ONE, &twice[1..], 1)),
        Ok(Vec::new())
    );
    assert!(held(&chain, "auth-multi", &br1_hash));

    let stored = vec![key_member(first, &a.spki)];
    multi_team(&mut chain, &mut now, TEAM, &stored, 1);
    plain_account(&mut chain, &mut now, NEW);

    // (each step with what the node said of the proofs and what the action
    // answered; a step that is no transaction has no proofs)
    let mut seen = Vec::new();
    // AS THE FIRST RECORD OF AN ACCOUNT
    let first_record = by_itself(&mut chain, &mut now, set_record(NEW, &twice, 1));
    seen.push(("as a first record", (Ok(()), first_record)));
    // UNDER THE CONTROL RULE, beside the key the record has
    let mut beside = stored.clone();
    beside.extend(twice.clone());
    seen.push((
        "beside the stored key, by the control rule",
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            set_record(TEAM, &beside, 1),
            &[&a],
        ),
    ));
    // THE KEY THE RECORD HAS, A SECOND TIME: its checker's account is
    // given other code, and the key is named under the hash it is stored
    // with (kept) and under the hash of the code held now (a new key that
    // names a current checker).
    let second_hash = give_k1_other_code(&mut chain, &mut now);
    let again = vec![key_member(first, &a.spki), key_member(second_hash, &a.spki)];
    seen.push((
        "the stored key again, under the code its checker's account holds now",
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_first,
            set_record(TEAM, &again, 1),
            &[&a],
        ),
    ));

    let refused: Result<Vec<u8>, String> = Err(KEY_TWICE.to_string());
    let meant = vec![
        ("as a first record", (Ok(()), refused.clone())),
        (
            "beside the stored key, by the control rule",
            (Ok(()), refused.clone()),
        ),
        (
            "the stored key again, under the code its checker's account holds now",
            (Ok(()), refused),
        ),
    ];
    assert_eq!(seen, meant);

    // Nothing of them stayed, and no code is held for them
    assert_eq!(multi_record(&chain, NEW), None);
    assert_eq!(members_of(&chain, TEAM), Some((stored, None)));
    assert!(!held(&chain, "auth-multi", &r1_hash) && !held(&chain, "auth-multi", &second_hash));
}

/// `auth-multi`'s `Invite`: one person an account invites
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct MultiInvite {
    person: AccountNumber,
    /// 3: may approve
    level: u8,
    label: String,
}

/// A member that is an account and may approve
fn account_member(name: &str) -> MultiMember {
    MultiMember {
        account: Some(account(name)),
        key: None,
        level: 3,
        label: String::new(),
    }
}

/// Makes the members of `team` these accounts, `needed` of them for a send
/// and for a change of control. (An account becomes a member by an invite
/// it accepts: the team has the K1 key `first`, which then leaves.) Answers
/// the record's members.
fn members_become(
    chain: &mut Chain,
    now: &mut i64,
    nonce: &mut u32,
    team: &str,
    first: &Key,
    names: &[&str],
    needed: u8,
) -> Vec<MultiMember> {
    let may_approve: Vec<(&str, u8)> = names.iter().map(|name| (*name, 3)).collect();
    members_become_at(chain, now, nonce, team, first, &may_approve, needed)
}

/// [`members_become`], each account at the level given with it (1: may
/// view; 2: may also propose; 3: may also approve)
fn members_become_at(
    chain: &mut Chain,
    now: &mut i64,
    nonce: &mut u32,
    team: &str,
    first: &Key,
    names: &[(&str, u8)],
    needed: u8,
) -> Vec<MultiMember> {
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let invites: Vec<MultiInvite> = names
        .iter()
        .map(|(name, level)| MultiInvite {
            person: account(name),
            level: *level,
            label: String::new(),
        })
        .collect();
    let invited = action(
        team,
        "auth-multi",
        "inviteMembers",
        psio::to_pssz(&(account(team), invites)),
    );
    assert_eq!(
        run_naming(chain, now, nonce, k1, invited, &[first]),
        (Ok(()), Ok(Vec::new()))
    );
    for (name, _) in names {
        let accepted = by_itself(
            chain,
            now,
            action(
                name,
                "auth-multi",
                "acceptInvite",
                psio::to_pssz(&(account(team),)),
            ),
        );
        assert_eq!(accepted, Ok(Vec::new()));
    }
    let members: Vec<MultiMember> = names
        .iter()
        .map(|(name, level)| MultiMember {
            level: *level,
            ..account_member(name)
        })
        .collect();
    assert_eq!(
        run_naming(
            chain,
            now,
            nonce,
            k1,
            set_record(team, &members, needed),
            &[first]
        ),
        (Ok(()), Ok(Vec::new()))
    );
    assert_eq!(
        multi_record(chain, team).map(|record| (record.members, record.needed, record.control)),
        Some((members.clone(), needed, needed))
    );
    members
}

/// Makes the account `team` whose members are three accounts under the
/// service, each with the one key given for it, two of them needed for a
/// send and for a change of control ([`members_become`]). Answers the
/// record's members.
fn team_of_three(
    chain: &mut Chain,
    now: &mut i64,
    nonce: &mut u32,
    team: &str,
    first: &Key,
    members: [(&str, MultiMember); 3],
) -> Vec<MultiMember> {
    let names = members.iter().map(|(name, _)| *name).collect::<Vec<_>>();
    for (name, key) in members {
        multi_team(chain, now, name, &[key], 1);
    }
    multi_team(
        chain,
        now,
        team,
        &[key_member(genesis_hash(VERIFY_K1_WASM), &first.spki)],
        1,
    );
    members_become(chain, now, nonce, team, first, &names, 2)
}

// EACH CLAIM COUNTS FOR ONE MEMBER, AND A CLAIM A TRANSACTION CARRIES TWICE
// IS ONE CLAIM: a key two members share is one approval, however often the
// transaction carries its claim. FAULT (found by reading while the mend
// above was built; before this change): the claims were paired with the
// members as the transaction listed them, and nothing refuses a
// transaction that lists one claim twice (the proof is the same bytes
// twice). So where two members that are accounts answered to one key, its
// one holder sent that key's claim twice and was two approvals.
#[test]
fn auth_multi_counts_a_claim_a_transaction_carries_twice_once() {
    let (first, shared, other) = (k1_key(66), k1_key(67), k1_key(68));
    let (mut chain, mut now) = multi_chain("auth-multi-claim-twice", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const ONE: &str = "memberone";
    const TWO: &str = "membertwo";
    const THREE: &str = "memberthree";
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let by_k1 = k1;

    // Three accounts under the service, each with one key, the first two
    // with THE SAME key; and a team of the three, two of them needed
    team_of_three(
        &mut chain,
        &mut now,
        &mut nonce,
        TEAM,
        &first,
        [
            (ONE, key_member(k1, &shared.spki)),
            (TWO, key_member(k1, &shared.spki)),
            (THREE, key_member(k1, &other.spki)),
        ],
    );

    let no = not_approved(TEAM, "accounts", "getAuthOf");
    // The shared key is the first member's and the second's, and is one
    // approval
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_k1,
            asks_its_auth(TEAM),
            &[&shared]
        ),
        (Ok(()), no.clone())
    );
    // THE FAULT: its claim carried twice. The node takes both proofs (they
    // are the same bytes); it is still one key and one approval.
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_k1,
            asks_its_auth(TEAM),
            &[&shared, &shared]
        ),
        (Ok(()), no.clone())
    );
    // The same for the control rule
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_k1,
            set_record(TEAM, &[account_member(ONE)], 1),
            &[&shared, &shared]
        ),
        (Ok(()), not_approved(TEAM, "auth-multi", "setRecord"))
    );
    // Two keys are two approvals, also where one of them is carried twice
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_k1,
            asks_its_auth(TEAM),
            &[&shared, &other]
        ),
        (Ok(()), taken_as_multi())
    );
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_k1,
            asks_its_auth(TEAM),
            &[&shared, &shared, &other]
        ),
        (Ok(()), taken_as_multi())
    );
}

/// A P-256 key that signs
struct P256Key {
    signing: p256::ecdsa::SigningKey,
    spki: Vec<u8>,
}

fn p256_key(seed: u8) -> P256Key {
    P256Key {
        signing: p256::ecdsa::SigningKey::from_slice(&[seed; 32]).unwrap(),
        spki: p256_spki(seed),
    }
}

/// A key of either curve, for a claim that names code of its own
#[derive(Clone, Copy)]
enum Signs<'a> {
    K1(&'a Key),
    P256(&'a P256Key),
}

impl Signs<'_> {
    fn spki(&self) -> &[u8] {
        match self {
            Signs::K1(key) => &key.spki,
            Signs::P256(key) => &key.spki,
        }
    }

    /// The proof for what a transaction's keys sign: this key's signature
    /// of it, in the low-S form the checkers take
    fn proof(&self, signed: &[u8]) -> Vec<u8> {
        match self {
            Signs::K1(key) => {
                use k256::ecdsa::signature::hazmat::PrehashSigner;
                let signature: k256::ecdsa::Signature = key.signing.sign_prehash(signed).unwrap();
                signature
                    .normalize_s()
                    .unwrap_or(signature)
                    .to_bytes()
                    .to_vec()
            }
            Signs::P256(key) => {
                use p256::ecdsa::signature::hazmat::PrehashSigner;
                let signature: p256::ecdsa::Signature = key.signing.sign_prehash(signed).unwrap();
                signature
                    .normalize_s()
                    .unwrap_or(signature)
                    .to_bytes()
                    .to_vec()
            }
        }
    }
}

/// [`run_naming`] for a transaction whose claims each name code of their
/// own: for each claim, the id it names and the key
fn run_claims(
    chain: &mut Chain,
    now: &mut i64,
    nonce: &mut u32,
    act: Action,
    claimed: &[(psibase::Checksum256, Signs)],
) -> (Result<(), String>, Result<Vec<u8>, String>) {
    let (proofs, answers) = run_all_claims(chain, now, nonce, vec![act], claimed);
    (
        proofs,
        answers.map(|answers| answers.into_iter().next().unwrap_or_default()),
    )
}

/// [`run_claims`] for a transaction of several actions: what each of them
/// answered, or the refusal
fn run_all_claims(
    chain: &mut Chain,
    now: &mut i64,
    nonce: &mut u32,
    acts: Vec<Action>,
    claimed: &[(psibase::Checksum256, Signs)],
) -> (Result<(), String>, Result<Vec<Vec<u8>>, String>) {
    let (proofs, answers, _) = run_all_claims_traced(chain, now, nonce, acts, claimed);
    (proofs, answers)
}

/// [`run_all_claims`], and the transaction's trace with it: every call
/// that was made in it, whether it was applied or refused.
fn run_all_claims_traced(
    chain: &mut Chain,
    now: &mut i64,
    nonce: &mut u32,
    acts: Vec<Action>,
    claimed: &[(psibase::Checksum256, Signs)],
) -> (
    Result<(), String>,
    Result<Vec<Vec<u8>>, String>,
    psibase::TransactionTrace,
) {
    *now += 1;
    *nonce += 1;
    let bc = chain.block_at(*now);
    bc.call_start_block().unwrap();
    let head = status(chain).head.unwrap();
    let tapos = Tapos {
        expiration: TimePointSec::from_ticks(*now + 1 + (*nonce % 8) as i64),
        flags: 0,
        refBlockIndex: psibase::recent_block_slots(head.header.blockNum).0,
        claimBudget: budget_for(claimed.len()),
    };
    let claims = claimed
        .iter()
        .map(|(code, key)| Claim {
            verifier: *code,
            rawData: key.spki().to_vec().into(),
        })
        .collect();
    let transaction = psio::pssz::Nested::new(&Transaction {
        tapos,
        actions: acts.into_iter().map(packed_empty).collect(),
        claims,
    })
    .unwrap();
    let signed = psibase::signed_hash(&head.blockId, &psibase::sha256(transaction.bytes()));
    let proofs = claimed
        .iter()
        .map(|(_, key)| key.proof(&signed).into())
        .collect();
    let trx = Rc::new(SignedTransaction {
        transaction,
        proofs,
        subjectiveData: None,
    });
    let checked = proofs_checked(&bc, &trx);
    let proofs = checked.as_ref().map(|_| ()).map_err(String::clone);
    let (trace, result, _) = bc.push_shared(trx, checked.ok(), true, true);
    let answers = result.map_err(|e| e.what()).map(|_| {
        let answer: Vec<u8> = trace.action_traces[0].raw_retval.clone().into();
        if answer.is_empty() {
            Vec::new()
        } else {
            psio::from_pssz(&answer).unwrap()
        }
    });
    chain.finish(bc);
    (proofs, answers, trace)
}

// IN A TRANSACTION OF THE ACCOUNT'S OWN, ONE KEY IS ONE MEMBER, WHATEVER IDS
// IT IS CLAIMED UNDER. Each member is met by its own whole claim (the id
// and the key); what is COUNTED is keys, by their bytes alone. FAULT
// (before this change): members were told apart by whole claims, and a
// claim is an id and a key. Two members that are accounts, whose own auth
// service has the same key stored under the ids of two checkers of its
// type, were two approvals by that key's one holder, in a transaction of
// the account that lists both claims. (A PROPOSAL's approvals are counted
// by seat, not by key: the test of that is below.)
#[test]
fn auth_multi_counts_one_key_once_in_the_accounts_own_transaction_under_whatever_ids() {
    let (first, other) = (k1_key(69), k1_key(70));
    let shared = p256_key(71);
    // (`verify-br1` is a checker of this chain: a P-256 key has two)
    let (mut chain, mut now) =
        multi_chain_with("auth-multi-one-key-two-ids", CodeRow::IS_VERIFY, Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const ONE: &str = "memberone";
    const TWO: &str = "membertwo";
    const THREE: &str = "memberthree";
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let (r1, br1) = (
        genesis_hash(VERIFY_R1_WASM),
        genesis_hash(&accepts_anything_too()),
    );
    // The claims: the shared key under the code of each of its type's two
    // checkers, and the other key
    let by_r1 = (r1, Signs::P256(&shared));
    let by_br1 = (br1, Signs::P256(&shared));
    let by_other = (k1, Signs::K1(&other));

    // THREE ACCOUNTS UNDER THE SERVICE, the members of a team that needs
    // two of them. The first two have THE SAME KEY, each stored under
    // another id; the third has another key.
    let three = team_of_three(
        &mut chain,
        &mut now,
        &mut nonce,
        TEAM,
        &first,
        [
            (ONE, key_member(r1, &shared.spki)),
            (TWO, key_member(br1, &shared.spki)),
            (THREE, key_member(k1, &other.spki)),
        ],
    );
    // Each of the two is met by ITS OWN WHOLE CLAIM, the id and the key,
    // and not by the other's
    assert_eq!(
        run_claims(
            &mut chain,
            &mut now,
            &mut nonce,
            asks_its_auth(ONE),
            &[by_r1]
        ),
        (Ok(()), taken_as_multi())
    );
    assert_eq!(
        run_claims(
            &mut chain,
            &mut now,
            &mut nonce,
            asks_its_auth(TWO),
            &[by_br1]
        ),
        (Ok(()), taken_as_multi())
    );
    assert_eq!(
        run_claims(
            &mut chain,
            &mut now,
            &mut nonce,
            asks_its_auth(TWO),
            &[by_r1]
        ),
        (Ok(()), not_approved(TWO, "accounts", "getAuthOf"))
    );

    let no = not_approved(TEAM, "accounts", "getAuthOf");
    // (each step with what the node said of the proofs and what the action
    // answered)
    let mut seen = Vec::new();

    // One claim of the shared key is one approval; so are its two claims,
    // each the stored claim of another member, and the node takes both
    // proofs.
    seen.push((
        "the team's action, one claim of the shared key",
        run_claims(
            &mut chain,
            &mut now,
            &mut nonce,
            asks_its_auth(TEAM),
            &[by_r1],
        ),
    ));
    seen.push((
        "the team's action, the shared key's two claims",
        run_claims(
            &mut chain,
            &mut now,
            &mut nonce,
            asks_its_auth(TEAM),
            &[by_r1, by_br1],
        ),
    ));
    // Two different keys are two approvals, whichever claim of the shared
    // key is listed
    seen.push((
        "the team's action, the shared key by one id and the other key",
        run_claims(
            &mut chain,
            &mut now,
            &mut nonce,
            asks_its_auth(TEAM),
            &[by_r1, by_other],
        ),
    ));
    seen.push((
        "the team's action, the shared key by the other id and the other key",
        run_claims(
            &mut chain,
            &mut now,
            &mut nonce,
            asks_its_auth(TEAM),
            &[by_br1, by_other],
        ),
    ));

    // FOR THE CONTROL RULE the same: the shared key's two claims do not
    // change the record.
    let fewer = vec![account_member(TWO), account_member(THREE)];
    seen.push((
        "a change of the record, the shared key's two claims",
        run_claims(
            &mut chain,
            &mut now,
            &mut nonce,
            set_record(TEAM, &fewer, 2),
            &[by_r1, by_br1],
        ),
    ));
    let record_before = multi_record(&chain, TEAM).map(|record| record.members);
    // NO CLAIM THAT IS RIGHTLY THERE IS DROPPED. With the other key the
    // record is changed: the first member leaves. The shared key now
    // stands for the second member alone, whose claim is listed AFTER the
    // one under the other id, which is nobody's: it is still met.
    seen.push((
        "the change, with the other key too",
        run_claims(
            &mut chain,
            &mut now,
            &mut nonce,
            set_record(TEAM, &fewer, 2),
            &[by_r1, by_br1, by_other],
        ),
    ));
    seen.push((
        "the team's action, the second member's claim listed after the other id's",
        run_claims(
            &mut chain,
            &mut now,
            &mut nonce,
            asks_its_auth(TEAM),
            &[by_r1, by_br1, by_other],
        ),
    ));
    seen.push((
        "the team's action, the shared key under the id no member has it stored with",
        run_claims(
            &mut chain,
            &mut now,
            &mut nonce,
            asks_its_auth(TEAM),
            &[by_r1, by_other],
        ),
    ));

    let meant = vec![
        (
            "the team's action, one claim of the shared key",
            (Ok(()), no.clone()),
        ),
        (
            "the team's action, the shared key's two claims",
            (Ok(()), no.clone()),
        ),
        (
            "the team's action, the shared key by one id and the other key",
            (Ok(()), taken_as_multi()),
        ),
        (
            "the team's action, the shared key by the other id and the other key",
            (Ok(()), taken_as_multi()),
        ),
        (
            "a change of the record, the shared key's two claims",
            (Ok(()), not_approved(TEAM, "auth-multi", "setRecord")),
        ),
        (
            "the change, with the other key too",
            (Ok(()), Ok(Vec::new())),
        ),
        (
            "the team's action, the second member's claim listed after the other id's",
            (Ok(()), taken_as_multi()),
        ),
        (
            "the team's action, the shared key under the id no member has it stored with",
            (Ok(()), no),
        ),
    ];
    assert_eq!(seen, meant);
    assert_eq!(record_before, Some(three));
    assert_eq!(
        multi_record(&chain, TEAM).map(|record| record.members),
        Some(fewer)
    );
}

// ---------------------------------------------------------------------
// A SERVICE HAS A SIGNATURE CHECKED BY THE CODE AN ID NAMES
// (doc/consensus/claims-build.md, 3.5): `call` with the flag value 3,
// where `service` is the id of stored code. Here the code is the stored
// module of `verify-k1`, and who asks is an account without the
// privilege. The node's own tests of the flag are in `native_functions`;
// this one has a real checker answer a real signature.
#[test]
fn a_service_has_a_signature_checked_by_the_code_of_verify_k1() {
    let mut chain = Chain::with_transact(
        "verify-call-k1",
        wat::parse_str(TRANSACT_WAT).unwrap(),
        true,
        |_| {},
    );
    let curve = k1();
    let named = checker(VERIFY_K1_WASM);
    let key = spki(curve.algorithm, &curve.points[1]);
    // What `call` answered the service: its result and the 8 bytes of its
    // destination. (The script ends there and the service returns: where
    // the checker aborted, the service was told, and went on.)
    let mut ask = |hash: &[u8; 32], proof: &[u8]| -> Result<Vec<u8>, String> {
        let args = psio::to_pssz(&(
            *hash,
            Claim {
                verifier: named,
                rawData: key.clone().into(),
            },
            proof.to_vec(),
        ));
        chain.act(
            DbMode::transaction(),
            Action {
                sender: account("conformcap"),
                service: account("conformcap"),
                method: MethodNumber::from("run"),
                rawData: Script::new()
                    .u32(9)
                    .u64(account("conformcap").value)
                    .u64(0)
                    .u64(MethodNumber::from("verifySys").value)
                    .bytes(&[&named[..], &args[..]].concat())
                    .u64(3)
                    .u32(8)
                    // (and `getResult`, into 16 bytes, from the 9th byte
                    // of what the call left as the service's result)
                    .u32(1)
                    .u32(16)
                    .u32(8)
                    .0
                    .into(),
            },
        )
    };
    // A signature of the hash by the key: the checker's `true`. (It is
    // one byte: `getResult` has nothing after the 8th.)
    let answer = ask(&HASH, &curve.signature).unwrap();
    assert_eq!(answer[..8], 1u64.to_le_bytes());
    assert_eq!(answer[8..16], [1, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE]);
    assert_eq!(answer[16..24], 1u64.to_le_bytes());
    assert_eq!(answer[24..], [0xEE; 16]);
    // Another hash, and a changed signature: the checker's abort, which
    // is an answer. The service is told `-size - 1` for the 17 bytes of
    // "signature invalid", the first 8 of them at its destination, and
    // its run is taken. The abort's bytes are the service's result as the
    // value of any call is: `getResult` states the 17 and has the rest.
    let told = [
        (-18i64).to_le_bytes().to_vec(),
        b"signatur".to_vec(),
        17u64.to_le_bytes().to_vec(),
        b"e invalid".to_vec(),
        vec![0xEE; 7],
    ]
    .concat();
    assert_eq!(ask(&[0x5b; 32], &curve.signature), Ok(told.clone()));
    let mut changed = curve.signature.clone();
    changed[5] ^= 1;
    assert_eq!(ask(&HASH, &changed), Ok(told));
}

/// Code that answers every action with these bytes, or, with `aborts`,
/// that aborts every action with them
fn says(bytes: &[u8], aborts: bool) -> Vec<u8> {
    let data: String = bytes.iter().map(|b| format!("\\{b:02x}")).collect();
    let import = if aborts { "abortMessage" } else { "setRetval" };
    wat::parse_str(format!(
        r#"(module
  (import "env" "{import}" (func $say (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 16) "{data}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $say (i32.const 16) (i32.const {}))))"#,
        bytes.len()
    ))
    .unwrap()
}

// ---------------------------------------------------------------------
// THE LIBRARY ASKS A CODE AND TAKES ONLY `true`
// (doc/consensus/claims-build.md, 3.5, "The library's function"). The
// service `asker` (rust/node/conformance/asker, built with the Rust
// library) hands a question to `psibase::checker_accepts`, the one way the
// library asks in the run mode `verify`, and returns its answer. The codes
// it asks are stored code of every kind of answer: the answer is `true`
// for the one byte 01 that a code returned, and `false` for everything
// else a code can say. And a real checker, the stored code of `verify-k1`:
// what the library hands it is what the node hands the code of a
// transaction's claim.
#[test]
fn the_library_asks_a_code_and_takes_only_true() {
    let yes = says(&[1], false);
    let no = says(&[0], false);
    let longer = says(&[1, 0], false);
    let other = says(&[2], false);
    let nothing = answers(None);
    // (an abort's bytes are written where a value's would be: this one's
    // first byte is 01)
    let aborts = says(&[1], true);
    let aborts_with_text = says(b"no", true);
    let hash = [0x5au8; 32];
    let question = (b"a key".to_vec(), b"a proof".to_vec());
    // Code that accepts only a claim that names it. Code cannot know its
    // own hash and is told no name (doc/consensus/claims-build.md, H.5),
    // so it asks the node: it calls the code that the claim in its
    // arguments names, by the 32 bytes of the claim's `verifier`, with
    // the method 1. Where they are its own hash, the one instance this
    // run has of it is entered again and sets a mark in its memory; where
    // they name other code, that code runs and the mark stays unset. It
    // accepts where the mark is set. (Where the 32 bytes lie in the
    // packed arguments of this question is found with bytes in their
    // place that occur nowhere else.)
    let claim_names = |code: psibase::Checksum256| {
        psio::to_pssz(&(
            hash,
            Claim {
                verifier: code,
                rawData: question.0.clone().into(),
            },
            question.1.clone(),
        ))
    };
    let mark: psibase::Checksum256 = std::array::from_fn(|i| 0xa0 + i as u8);
    let marked = claim_names(mark);
    let places: Vec<usize> = (0..marked.len() - 31)
        .filter(|at| marked[*at..*at + 32] == mark)
        .collect();
    assert_eq!(places.len(), 1);
    let named_itself = wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (memory (export "memory") 1)
  (data (i32.const 16) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param i64 i64) (param $method i64) (param $args i32) (param $len i32)
    ;; entered again, by its own call: the mark
    (if (i64.eq (local.get $method) (i64.const 1))
      (then (i32.store8 (i32.const 32) (i32.const 1)) (return)))
    (if (i32.lt_u (local.get $len) (i32.const {}))
      (then (return)))
    (drop (call $call (i64.const 0) (i64.const 0) (i64.const 1)
      (i32.add (local.get $args) (i32.const {})) (i32.const 32)
      (i64.const 0) (i32.const 64) (i32.const 8)))
    (if (i32.load8_u (i32.const 32))
      (then (call $setRetval (i32.const 16) (i32.const 1))))))"#,
        marked.len(),
        places[0]
    ))
    .unwrap();
    let mut chain = Chain::with_services(
        "library-asks",
        wat::parse_str(TRANSACT_WAT).unwrap(),
        true,
        vec![
            ("asker", 0, ASKER_WASM.to_vec()),
            ("code-named", 0, named_itself.clone()),
            ("code-yes", 0, yes.clone()),
            ("code-no", 0, no.clone()),
            ("code-longer", 0, longer.clone()),
            ("code-other", 0, other.clone()),
            ("code-nothing", 0, nothing.clone()),
            ("code-aborts", 0, aborts.clone()),
            ("code-text", 0, aborts_with_text.clone()),
        ],
        |_| {},
    );
    // What the service returned: a packed `bool` is one byte
    let accepts = |chain: &mut Chain, code: psibase::Checksum256| {
        chain.call(
            "conformcap",
            "asker",
            "accepts",
            psio::to_pssz(&(code, hash, question.0.clone(), question.1.clone())),
        )
    };
    let id = checker;
    assert_eq!(accepts(&mut chain, id(&yes)), Ok(vec![1]));
    for (name, module) in [
        ("00", &no),
        ("01 00", &longer),
        ("02", &other),
        ("nothing", &nothing),
        ("an abort with the byte 01", &aborts),
        ("an abort with a text", &aborts_with_text),
    ] {
        assert_eq!(accepts(&mut chain, id(module)), Ok(vec![0]), "{name}");
    }

    // THE CLAIM THE LIBRARY FORMS NAMES THE CODE THAT IS ASKED: its
    // `verifier` is the hash. The code that accepts only such a claim
    // accepts the library's; asked with the same question under the hash
    // of other code in that place, it returns nothing.
    assert_eq!(accepts(&mut chain, id(&named_itself)), Ok(vec![1]));
    for (named, answer) in [(id(&named_itself), 1u64), (id(&yes), 0), (id(&no), 0)] {
        let answered = chain.act(
            DbMode::transaction(),
            Action {
                sender: account("conformcap"),
                service: account("conformcap"),
                method: MethodNumber::from("run"),
                rawData: Script::new()
                    .u32(9)
                    .u64(account("conformcap").value)
                    .u64(0)
                    .u64(MethodNumber::from("verifySys").value)
                    .bytes(&[&id(&named_itself)[..], &claim_names(named)[..]].concat())
                    .u64(3)
                    .u32(8)
                    .0
                    .into(),
            },
        );
        assert_eq!(
            answered.map(|output| output[..8].to_vec()),
            Ok(answer.to_le_bytes().to_vec()),
            "{named:x?}"
        );
    }

    // TWO QUESTIONS IN ONE ACTION. A refusal does not end the action, and
    // each answer is read from a buffer of its own: a `true` leaves
    // nothing for the answer after it.
    let twice = |chain: &mut Chain, first: &[u8], second: &[u8]| {
        let answers = chain.call(
            "conformcap",
            "asker",
            "acceptsTwice",
            psio::to_pssz(&(
                id(first),
                id(second),
                hash,
                question.0.clone(),
                question.1.clone(),
            )),
        );
        answers.map(|packed| psio::from_pssz::<(bool, bool)>(&packed).unwrap())
    };
    assert_eq!(twice(&mut chain, &aborts, &yes), Ok((false, true)));
    assert_eq!(twice(&mut chain, &yes, &aborts), Ok((true, false)));
    assert_eq!(twice(&mut chain, &yes, &nothing), Ok((true, false)));
    assert_eq!(twice(&mut chain, &yes, &yes), Ok((true, true)));

    // A REAL CHECKER AND A REAL SIGNATURE: the stored code of `verify-k1`,
    // asked by its hash. The hash, the key and the proof reach it at
    // `verifySys` as the node hands them to the code of a transaction's
    // claim: it accepts the signature of the hash by the key, and not that
    // signature for another hash, a changed signature, or the key named as
    // one of another curve (each of which it refuses by aborting).
    let curve = k1();
    let k1_code = checker(VERIFY_K1_WASM);
    let key = spki(curve.algorithm, &curve.points[1]);
    let signed = |chain: &mut Chain, hash: [u8; 32], key: &[u8], proof: &[u8]| {
        chain.call(
            "conformcap",
            "asker",
            "accepts",
            psio::to_pssz(&(k1_code, hash, key.to_vec(), proof.to_vec())),
        )
    };
    assert_eq!(
        signed(&mut chain, HASH, &key, &curve.signature),
        Ok(vec![1])
    );
    assert_eq!(
        signed(&mut chain, [0x5b; 32], &key, &curve.signature),
        Ok(vec![0])
    );
    let mut changed = curve.signature.clone();
    changed[5] ^= 1;
    assert_eq!(signed(&mut chain, HASH, &key, &changed), Ok(vec![0]));
    let other_curve = spki(curve.other_algorithm, &curve.points[1]);
    assert_eq!(
        signed(&mut chain, HASH, &other_curve, &curve.signature),
        Ok(vec![0])
    );

    // WHAT THE NODE REFUSES IS NO `false`: the service's run ends. (A hash
    // no code of the chain has.)
    refused(
        accepts(&mut chain, [7; 32]),
        "the claim names code this chain does not hold",
    );

    // NO OTHER WAY OF THE LIBRARY ASKS IN THIS RUN MODE: its ordinary
    // call, which every typed call of an action goes through, and the call
    // into the caller's own buffer abort where they are handed the value 3.
    for method in ["byCall", "byCallInto"] {
        assert_eq!(
            chain.call("conformcap", "asker", method, psio::to_pssz(&(id(&yes),))),
            Err("the run mode verify is asked through checker_accepts".to_string()),
            "{method}"
        );
    }
}

/// Makes the account `name` under `auth-sig`, this key its owner key and
/// its active key
fn sig_account(chain: &mut Chain, now: &mut i64, name: &str, spki: &[u8]) {
    let key = KeySpec::of(SubjectPublicKeyInfo(spki.to_vec()));
    let made = by_itself(
        chain,
        now,
        action(
            "accounts",
            "auth-sig",
            "newAccount",
            psio::to_pssz(&(account(name), key.clone(), key, None::<AccountNumber>)),
        ),
    );
    assert_eq!(made.map(|_| ()), Ok(()));
}

// `auth-multi`'s `Approval`, `Rejection` and `Proposal`, member for member
// as the service declares them: they pack the same.

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct MultiApproval {
    member: AccountNumber,
    /// Block time, seconds
    when: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct MultiRejection {
    member: AccountNumber,
    when: u32,
    reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct MultiProposal {
    id: u64,
    account: AccountNumber,
    proposer: AccountNumber,
    reason: String,
    actions: Vec<Action>,
    control: bool,
    approvals: Vec<MultiApproval>,
    rejections: Vec<MultiRejection>,
    proposed: u32,
    expires: u32,
}

/// The row `auth-multi` keeps of this proposal while it is open, as it is
/// stored
fn proposal_row(chain: &Chain, id: u64) -> Option<Vec<u8>> {
    let mut at = psio::to_key(&(account("auth-multi"), 1u16, 0u8));
    at.extend_from_slice(&psio::to_key(&id));
    chain
        .block()
        .db
        .kv_get_raw(DbId::Service, &at)
        .unwrap()
        .map(|row| row.to_vec())
}

/// THE SEATS THAT APPROVED, as a proposal's row holds them, in the order
/// they were given; none: there was no row. (An approval is `member` and
/// `when` and nothing else: a row whose approvals are anything more does
/// not read as these.)
fn seats_of(row: &Option<Vec<u8>>) -> Option<Vec<AccountNumber>> {
    row.as_ref().map(|row| {
        let proposal: MultiProposal =
            psio::from_pssz(row).expect("a proposal's row, each approval `member` and `when`");
        proposal
            .approvals
            .iter()
            .map(|approval| approval.member)
            .collect()
    })
}

/// What `auth-multi` refuses an approval with whose sender may not approve
const NOT_APPROVER: &str = "not authorized: only a member who may approve";

// A PROPOSAL'S APPROVALS ARE COUNTED BY SEAT; A TRANSACTION OF THE
// ACCOUNT'S OWN BY KEY (doc/consensus/claims-build.md, 3.3). An approval
// is the act of one member account, `approve` sent as it (and what
// `propose` records for its proposer): it counts for that seat and for no
// other, whatever key stood behind it. So two members that are accounts
// with THE SAME KEY are two approvals of a proposal, each by its own
// `approve`: in two transactions, or in one that is signed once. In a
// transaction of the account's own that key is one member, as it was.
// BEFORE THIS CHANGE an approval was kept with the keys behind it and no
// two approvals counted by the same one key (the two were one approval),
// and an approval whose transaction carried more than eight claims was
// refused.
#[test]
fn auth_multi_counts_a_proposals_approvals_by_seat() {
    let (first, shared, other) = (k1_key(100), k1_key(101), k1_key(102));
    let strays: Vec<Key> = (103..111).map(k1_key).collect();
    let (mut chain, mut now) = multi_chain("auth-multi-by-seat", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const ONE: &str = "memberone";
    const TWO: &str = "membertwo";
    const THREE: &str = "memberthree";
    const PROPOSER: &str = "proposer";
    const VIEWER: &str = "viewonly";
    const ANYBODY: &str = "anybody";
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let by_k1 = k1;

    // A TEAM THAT NEEDS TWO OF THREE accounts under `auth-sig`. THE FIRST
    // TWO HAVE THE SAME KEY (one holder), the third has another. Beside
    // them a member that may only propose and one that may only view (each
    // under an auth service that asks nothing); `anybody` is no member.
    sig_account(&mut chain, &mut now, ONE, &shared.spki);
    sig_account(&mut chain, &mut now, TWO, &shared.spki);
    sig_account(&mut chain, &mut now, THREE, &other.spki);
    for name in [PROPOSER, VIEWER, ANYBODY] {
        plain_account(&mut chain, &mut now, name);
    }
    multi_team(
        &mut chain,
        &mut now,
        TEAM,
        &[key_member(k1, &first.spki)],
        1,
    );
    let members = members_become_at(
        &mut chain,
        &mut now,
        &mut nonce,
        TEAM,
        &first,
        &[(ONE, 3), (TWO, 3), (THREE, 3), (PROPOSER, 2), (VIEWER, 1)],
        2,
    );

    let propose_these = |name: &str, actions: Vec<Action>| {
        action(
            name,
            "auth-multi",
            "propose",
            psio::to_pssz(&(account(TEAM), actions, String::from("by seat"), None::<u32>)),
        )
    };
    let propose = |name: &str| propose_these(name, vec![asks_its_auth(TEAM)]);
    let approve =
        |name: &str, id: u64| action(name, "auth-multi", "approve", psio::to_pssz(&(id,)));
    let send =
        |name: &str, id: u64| action(name, "auth-multi", "sendPreApproved", psio::to_pssz(&(id,)));
    // (each step with what the node said of the proofs and what the action
    // answered)
    let mut seen = Vec::new();
    macro_rules! step {
        ($name:expr, $act:expr, $keys:expr) => {
            let ran = run_naming(&mut chain, &mut now, &mut nonce, by_k1, $act, $keys);
            seen.push(($name, ran));
        };
    }

    // IN A TRANSACTION OF THE TEAM'S OWN the shared key is one member,
    // though it is the key of two: signed once with it, refused.
    step!(
        "the team's own action, signed once with the shared key",
        asks_its_auth(TEAM),
        &[&shared]
    );
    step!(
        "the team's own action, the shared key and the other key",
        asks_its_auth(TEAM),
        &[&shared, &other]
    );

    // AS APPROVALS OF A PROPOSAL they are two seats. The first member
    // proposes (its proposal carries its approval): one seat, and the
    // second member, whose key it also is, has not approved. A send that
    // another member signs and pays for adds nothing, and the same seat
    // does not approve twice.
    step!("the first member proposes", propose(ONE), &[&shared]);
    step!(
        "a member sends it before the second approved",
        send(THREE, 1),
        &[&other]
    );
    step!(
        "the first member approves what it proposed",
        approve(ONE, 1),
        &[&shared]
    );
    // THE SECOND MEMBER APPROVES, in a transaction of its own that the same
    // key signs: the second seat, and the proposal can be sent.
    step!(
        "the second member approves, by the same key",
        approve(TWO, 1),
        &[&shared]
    );
    let in_two_transactions = proposal_row(&chain, 1);
    step!("a member sends it", send(THREE, 1), &[&other]);

    // ONE TRANSACTION THAT HOLDS BOTH APPROVALS, SIGNED ONCE: each is the
    // explicit act of its own seat, and they are two. (The proposal is by a
    // member that may only propose: it carries no approval.)
    step!(
        "the member that may only propose proposes",
        propose(PROPOSER),
        &[]
    );
    let by_a_proposer = proposal_row(&chain, 2);
    let (proofs, answers) = run_all_claims(
        &mut chain,
        &mut now,
        &mut nonce,
        vec![approve(ONE, 2), approve(TWO, 2)],
        &[(k1, Signs::K1(&shared))],
    );
    seen.push((
        "the first and the second approve in one transaction, signed once",
        (proofs, answers.map(|answers| answers.concat())),
    ));
    let in_one_transaction = proposal_row(&chain, 2);
    step!("a member sends that", send(THREE, 2), &[&other]);

    // WHO MAY NOT APPROVE gives no approval: a member that may only view,
    // one that may only propose, and somebody who is no member.
    step!("the first member proposes again", propose(ONE), &[&shared]);
    step!(
        "the member that may only view approves",
        approve(VIEWER, 3),
        &[]
    );
    step!(
        "the member that may only propose approves",
        approve(PROPOSER, 3),
        &[]
    );
    step!(
        "somebody who is no member approves",
        approve(ANYBODY, 3),
        &[]
    );
    // A FORMER APPROVER'S APPROVAL IS NOT COUNTED. The second member
    // approves; then the record changes (by a proposal of the team that
    // the first and the third approve) and it may only view: its approval
    // is gone, and it gives no other.
    // (A DETOUR, to be removed with gofractally/psibase#2725: the change
    // goes by a proposal because the same `setRecord` in a transaction of
    // the team's own, signed with the two keys, is refused on this tree
    // with "Too many database handles". The Rust `accounts` keeps a handle
    // open for every call, the direct path asks it about every member it
    // asks about, and a transaction has 64. Once that is mended the change
    // is one step on the direct path, signed with the shared key and the
    // other key.)
    step!(
        "the second member approves the third proposal",
        approve(TWO, 3),
        &[&shared]
    );
    let before_the_change = proposal_row(&chain, 3);
    let mut demoted = members.clone();
    demoted[1].level = 1;
    step!(
        "the first member proposes that the second may only view",
        propose_these(ONE, vec![set_record(TEAM, &demoted, 2)]),
        &[&shared]
    );
    step!(
        "the third member approves that change",
        approve(THREE, 4),
        &[&other]
    );
    step!("the team sends the change", send(TEAM, 4), &[]);
    let after_the_change = proposal_row(&chain, 3);
    step!(
        "a member sends the third proposal",
        send(THREE, 3),
        &[&other]
    );
    step!(
        "the former approver approves again",
        approve(TWO, 3),
        &[&shared]
    );
    // AN APPROVAL'S TRANSACTION MAY CARRY ANY NUMBER OF CLAIMS: this
    // service reads none of them for it. The third member approves, its key
    // the ninth claim; and the first proposes so.
    let mut nine: Vec<&Key> = strays.iter().collect();
    nine.push(&other);
    step!(
        "the third member approves, its key the ninth claim",
        approve(THREE, 3),
        &nine
    );
    step!(
        "a member sends the third proposal again",
        send(THREE, 3),
        &[&other]
    );
    nine.pop();
    nine.push(&shared);
    step!(
        "the first member proposes, its key the ninth claim",
        propose(ONE),
        &nine
    );

    let id = |id: u64| -> (Result<(), String>, Result<Vec<u8>, String>) {
        (Ok(()), Ok(psio::to_pssz(&id)))
    };
    let said = |yes: bool| -> (Result<(), String>, Result<Vec<u8>, String>) {
        (Ok(()), Ok(psio::to_pssz(&yes)))
    };
    let sent = || -> (Result<(), String>, Result<Vec<u8>, String>) { (Ok(()), Ok(Vec::new())) };
    let refused = |words: &str| -> (Result<(), String>, Result<Vec<u8>, String>) {
        (Ok(()), Err(words.to_string()))
    };
    let one_of_two = "proposal is not approved: 1 of 2 approvals";
    let meant = vec![
        (
            "the team's own action, signed once with the shared key",
            (Ok(()), not_approved(TEAM, "accounts", "getAuthOf")),
        ),
        (
            "the team's own action, the shared key and the other key",
            (Ok(()), taken_as_multi()),
        ),
        ("the first member proposes", id(1)),
        (
            "a member sends it before the second approved",
            refused(one_of_two),
        ),
        (
            "the first member approves what it proposed",
            refused("already approved"),
        ),
        ("the second member approves, by the same key", said(true)),
        ("a member sends it", sent()),
        ("the member that may only propose proposes", id(2)),
        (
            "the first and the second approve in one transaction, signed once",
            (
                Ok(()),
                Ok([psio::to_pssz(&false), psio::to_pssz(&true)].concat()),
            ),
        ),
        ("a member sends that", sent()),
        ("the first member proposes again", id(3)),
        (
            "the member that may only view approves",
            refused(NOT_APPROVER),
        ),
        (
            "the member that may only propose approves",
            refused(NOT_APPROVER),
        ),
        ("somebody who is no member approves", refused(NOT_APPROVER)),
        ("the second member approves the third proposal", said(true)),
        (
            "the first member proposes that the second may only view",
            id(4),
        ),
        ("the third member approves that change", said(true)),
        ("the team sends the change", sent()),
        ("a member sends the third proposal", refused(one_of_two)),
        ("the former approver approves again", refused(NOT_APPROVER)),
        (
            "the third member approves, its key the ninth claim",
            said(true),
        ),
        ("a member sends the third proposal again", sent()),
        ("the first member proposes, its key the ninth claim", id(5)),
    ];
    assert_eq!(seen, meant);
    // THE SEATS, as each proposal's row held them: an approval is its
    // sender's and nobody else's
    let seats = |names: &[&str]| Some(names.iter().map(|name| account(name)).collect::<Vec<_>>());
    assert_eq!(seats_of(&in_two_transactions), seats(&[ONE, TWO]));
    assert_eq!(seats_of(&by_a_proposer), seats(&[]));
    assert_eq!(seats_of(&in_one_transaction), seats(&[ONE, TWO]));
    assert_eq!(seats_of(&before_the_change), seats(&[ONE, TWO]));
    assert_eq!(seats_of(&after_the_change), seats(&[ONE]));
}

// A MEMBER TEAM'S APPROVAL BY A PROPOSAL OF ITS OWN IS THE TEAM'S SEAT, and
// carries nothing of the keys that passed that proposal. A member that is
// itself an account of this service approves by a proposal of its own,
// which it sends itself or a member of its own sends, however deep. So a
// key that is one member's, and also the key of the approver inside a
// member team, stands behind two seats, and the two are two approvals.
// BEFORE THIS CHANGE such an approval carried the keys behind the team's
// proposal, and the two were one.
#[test]
fn auth_multi_counts_a_member_teams_approval_by_its_own_proposal_for_the_teams_seat() {
    let (first, shared, other) = (k1_key(84), k1_key(85), k1_key(86));
    let (mut chain, mut now) = multi_chain("auth-multi-seat-of-a-team", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const ONE: &str = "memberone";
    const THREE: &str = "memberthree";
    const INNER: &str = "innerteam";
    const MIDDLE: &str = "middleteam";
    const SOLE: &str = "soleperson";
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let by_k1 = k1;

    // A TEAM THAT NEEDS TWO OF THREE: an account with the shared key, an
    // account with another key, and A TEAM, which needs one of its two: an
    // account WITH THE SHARED KEY TOO, and a team again, whose one member
    // is that same account.
    let starts = [key_member(k1, &first.spki)];
    multi_team(
        &mut chain,
        &mut now,
        ONE,
        &[key_member(k1, &shared.spki)],
        1,
    );
    multi_team(
        &mut chain,
        &mut now,
        THREE,
        &[key_member(k1, &other.spki)],
        1,
    );
    multi_team(
        &mut chain,
        &mut now,
        SOLE,
        &[key_member(k1, &shared.spki)],
        1,
    );
    multi_team(&mut chain, &mut now, MIDDLE, &starts, 1);
    members_become(&mut chain, &mut now, &mut nonce, MIDDLE, &first, &[SOLE], 1);
    multi_team(&mut chain, &mut now, INNER, &starts, 1);
    members_become(
        &mut chain,
        &mut now,
        &mut nonce,
        INNER,
        &first,
        &[SOLE, MIDDLE],
        1,
    );
    multi_team(&mut chain, &mut now, TEAM, &starts, 1);
    members_become(
        &mut chain,
        &mut now,
        &mut nonce,
        TEAM,
        &first,
        &[ONE, INNER, THREE],
        2,
    );

    let propose = |name: &str, at: &str, actions: Vec<Action>| {
        action(
            name,
            "auth-multi",
            "propose",
            psio::to_pssz(&(
                account(at),
                actions,
                String::from("through a team"),
                None::<u32>,
            )),
        )
    };
    // The inner team's approval of a proposal of the team
    let approves = |id: u64| {
        vec![action(
            INNER,
            "auth-multi",
            "approve",
            psio::to_pssz(&(id,)),
        )]
    };
    let send =
        |name: &str, id: u64| action(name, "auth-multi", "sendPreApproved", psio::to_pssz(&(id,)));
    let asks = || vec![asks_its_auth(TEAM)];
    // (each step with what the node said of the proofs and what the action
    // answered; a team's own send carries no claim)
    let mut seen = Vec::new();
    macro_rules! step {
        ($name:expr, $act:expr, $keys:expr) => {
            let ran = run_naming(&mut chain, &mut now, &mut nonce, by_k1, $act, $keys);
            seen.push(($name, ran));
        };
    }

    // THE INNER TEAM APPROVES BY ITS OWN PROPOSAL, WHICH IT SENDS ITSELF.
    // The proposal of the team has the first member's approval. The inner
    // team's proposal passed by the approval of its member, whose key is
    // the first member's key: the inner team's approval is the inner
    // team's seat, the second of two.
    step!(
        "the first member proposes",
        propose(ONE, TEAM, asks()),
        &[&shared]
    );
    step!(
        "the inner team's member proposes its approval",
        propose(SOLE, INNER, approves(1)),
        &[&shared]
    );
    step!("the inner team sends that", send(INNER, 2), &[]);
    let sent_by_the_team = proposal_row(&chain, 1);
    // THE SAME SEAT DOES NOT APPROVE TWICE, by a second proposal either
    step!(
        "the inner team's member proposes its approval once more",
        propose(SOLE, INNER, approves(1)),
        &[&shared]
    );
    step!("the inner team sends that too", send(INNER, 3), &[]);
    step!(
        "a member sends the team's proposal",
        send(THREE, 1),
        &[&other]
    );

    // THE SAME, THE INNER TEAM'S PROPOSAL SENT BY ITS MEMBER, who signs and
    // pays for that send and is no member of the team: the seat is the
    // inner team's.
    step!(
        "the first member proposes again",
        propose(ONE, TEAM, asks()),
        &[&shared]
    );
    step!(
        "the inner team's member proposes its approval again",
        propose(SOLE, INNER, approves(4)),
        &[&shared]
    );
    step!(
        "the inner team's member sends that",
        send(SOLE, 5),
        &[&shared]
    );
    let sent_by_its_member = proposal_row(&chain, 4);
    step!(
        "a member sends the team's second proposal",
        send(THREE, 4),
        &[&other]
    );

    // HOWEVER DEEP. The middle team proposes the inner team's approval by
    // a proposal of its own.
    step!(
        "the first member proposes a third time",
        propose(ONE, TEAM, asks()),
        &[&shared]
    );
    step!(
        "the middle team's member proposes that it propose the inner team's approval",
        propose(SOLE, MIDDLE, vec![propose(MIDDLE, INNER, approves(6))]),
        &[&shared]
    );
    step!("the middle team sends that", send(MIDDLE, 7), &[]);
    step!(
        "the inner team sends what the middle team proposed",
        send(INNER, 8),
        &[]
    );
    let two_teams_deep = proposal_row(&chain, 6);
    step!(
        "a member sends the team's third proposal",
        send(THREE, 6),
        &[&other]
    );

    let id = |id: u64| -> (Result<(), String>, Result<Vec<u8>, String>) {
        (Ok(()), Ok(psio::to_pssz(&id)))
    };
    let sent = || -> (Result<(), String>, Result<Vec<u8>, String>) { (Ok(()), Ok(Vec::new())) };
    let meant = vec![
        ("the first member proposes", id(1)),
        ("the inner team's member proposes its approval", id(2)),
        ("the inner team sends that", sent()),
        (
            "the inner team's member proposes its approval once more",
            id(3),
        ),
        (
            "the inner team sends that too",
            (Ok(()), Err("already approved".to_string())),
        ),
        ("a member sends the team's proposal", sent()),
        ("the first member proposes again", id(4)),
        ("the inner team's member proposes its approval again", id(5)),
        ("the inner team's member sends that", sent()),
        ("a member sends the team's second proposal", sent()),
        ("the first member proposes a third time", id(6)),
        (
            "the middle team's member proposes that it propose the inner team's approval",
            id(7),
        ),
        ("the middle team sends that", sent()),
        ("the inner team sends what the middle team proposed", sent()),
        ("a member sends the team's third proposal", sent()),
    ];
    assert_eq!(seen, meant);
    // THE SEATS: the first member's and the inner team's, each time, and
    // never the seat of whoever stood behind the inner team
    let two = Some(vec![account(ONE), account(INNER)]);
    assert_eq!(seats_of(&sent_by_the_team), two);
    assert_eq!(seats_of(&sent_by_its_member), two);
    assert_eq!(seats_of(&two_teams_deep), two);
}

// AN APPROVAL IS ITS MEMBER'S SEAT BY WHATEVER ROUTE THAT MEMBER'S AUTH
// SERVICE ALLOWS. A member that is an account OWNED by another (under
// `auth-delg`: its owner's key signs for it) approves through
// `auth-delg::actAs`, through `transact::runAs` and in a transaction of its
// own that its owner signs: each time the owned account's seat, never its
// owner's. The owner is a member too: its one key stands behind two seats,
// and approving once as each it is two approvals. BEFORE THIS CHANGE the
// two were one, by the one key.
#[test]
fn auth_multi_counts_an_owned_members_approval_through_its_owner_for_the_owned_seat() {
    let (first, owners, other) = (k1_key(111), k1_key(112), k1_key(113));
    let (mut chain, mut now) = multi_chain("auth-multi-seat-by-owner", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const OWNER: &str = "memberone";
    const OWNED: &str = "memberowned";
    const THREE: &str = "memberthree";
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let by_k1 = k1;

    // A TEAM THAT NEEDS TWO OF THREE: an account under `auth-sig`, AN
    // ACCOUNT IT OWNS, and an account with another key.
    sig_account(&mut chain, &mut now, OWNER, &owners.spki);
    sig_account(&mut chain, &mut now, THREE, &other.spki);
    let owned = by_itself(
        &mut chain,
        &mut now,
        action(
            OWNER,
            "auth-delg",
            "newAccount",
            psio::to_pssz(&(account(OWNED), account(OWNER), NewAccountMode::RequireNew)),
        ),
    );
    assert_eq!(owned, Ok(psio::to_pssz(&true)));
    multi_team(
        &mut chain,
        &mut now,
        TEAM,
        &[key_member(k1, &first.spki)],
        1,
    );
    members_become(
        &mut chain,
        &mut now,
        &mut nonce,
        TEAM,
        &first,
        &[OWNER, OWNED, THREE],
        2,
    );

    let propose = |name: &str| {
        action(
            name,
            "auth-multi",
            "propose",
            psio::to_pssz(&(
                account(TEAM),
                vec![asks_its_auth(TEAM)],
                String::from("through its owner"),
                None::<u32>,
            )),
        )
    };
    let approve =
        |name: &str, id: u64| action(name, "auth-multi", "approve", psio::to_pssz(&(id,)));
    let send =
        |name: &str, id: u64| action(name, "auth-multi", "sendPreApproved", psio::to_pssz(&(id,)));
    // (each step with what the node said of the proofs and what the action
    // answered)
    let mut seen = Vec::new();
    macro_rules! step {
        ($name:expr, $act:expr, $keys:expr) => {
            let ran = run_naming(&mut chain, &mut now, &mut nonce, by_k1, $act, $keys);
            seen.push(($name, ran));
        };
    }

    // THROUGH `auth-delg::actAs`, as the dock wraps what an owned account
    // sends. It is the owned account's seat and not the owner's: the owner
    // then approves as itself.
    step!("the third member proposes", propose(THREE), &[&other]);
    step!(
        "the owner sends the owned member's approval through auth-delg's actAs",
        action(
            OWNER,
            "auth-delg",
            "actAs",
            psio::to_pssz(&(account(OWNED), vec![approve(OWNED, 1)])),
        ),
        &[&owners]
    );
    let through_act_as = proposal_row(&chain, 1);
    step!(
        "the owner approves as itself",
        approve(OWNER, 1),
        &[&owners]
    );
    let and_the_owner = proposal_row(&chain, 1);
    step!("a member sends it", send(THREE, 1), &[&other]);

    // THE OWNER'S ONE KEY, ONCE AS EACH: the owner proposes, and the owned
    // account approves through `transact::runAs` by its owner. Two seats.
    step!("the owner proposes", propose(OWNER), &[&owners]);
    step!(
        "the owner asks transact to run the owned member's approval",
        action(
            OWNER,
            "transact",
            "runAs",
            psio::to_pssz(&(approve(OWNED, 2), Vec::<psibase::ServiceMethod>::new())),
        ),
        &[&owners]
    );
    let through_run_as = proposal_row(&chain, 2);
    step!("a member sends the second", send(THREE, 2), &[&other]);

    // and IN A TRANSACTION OF THE OWNED ACCOUNT'S OWN, which its owner's
    // key signs
    step!("the owner proposes again", propose(OWNER), &[&owners]);
    step!(
        "the owned member approves by a transaction of its own, signed with its owner's key",
        approve(OWNED, 3),
        &[&owners]
    );
    let in_its_own = proposal_row(&chain, 3);
    step!("a member sends the third", send(THREE, 3), &[&other]);

    let id = |id: u64| -> (Result<(), String>, Result<Vec<u8>, String>) {
        (Ok(()), Ok(psio::to_pssz(&id)))
    };
    let yes =
        || -> (Result<(), String>, Result<Vec<u8>, String>) { (Ok(()), Ok(psio::to_pssz(&true))) };
    let sent = || -> (Result<(), String>, Result<Vec<u8>, String>) { (Ok(()), Ok(Vec::new())) };
    let meant = vec![
        ("the third member proposes", id(1)),
        (
            "the owner sends the owned member's approval through auth-delg's actAs",
            sent(),
        ),
        ("the owner approves as itself", yes()),
        ("a member sends it", sent()),
        ("the owner proposes", id(2)),
        (
            "the owner asks transact to run the owned member's approval",
            // (`runAs` answers what the action answered)
            yes(),
        ),
        ("a member sends the second", sent()),
        ("the owner proposes again", id(3)),
        (
            "the owned member approves by a transaction of its own, signed with its owner's key",
            yes(),
        ),
        ("a member sends the third", sent()),
    ];
    assert_eq!(seen, meant);
    // THE SEATS: an approval sent as the owned account is the owned
    // account's, by each route
    let seats = |names: &[&str]| Some(names.iter().map(|name| account(name)).collect::<Vec<_>>());
    assert_eq!(seats_of(&through_act_as), seats(&[THREE, OWNED]));
    assert_eq!(seats_of(&and_the_owner), seats(&[THREE, OWNED, OWNER]));
    assert_eq!(seats_of(&through_run_as), seats(&[OWNER, OWNED]));
    assert_eq!(seats_of(&in_its_own), seats(&[OWNER, OWNED]));
}

// WHOEVER SIGNS AND PAYS FOR A SEND IS NO APPROVER BY IT AND IS COUNTED FOR
// NOTHING: not of the proposal it sends, and not of anything that proposal
// does. A member that has not approved sends, in a transaction it signs:
// an approval the proposal's account then gives is that account's seat,
// and the member's own seat is still to be given, by its own `approve`.
#[test]
fn auth_multi_counts_whoever_pays_for_a_send_for_nothing() {
    let (first, a, b, c) = (k1_key(114), k1_key(115), k1_key(116), k1_key(117));
    let (mut chain, mut now) = multi_chain("auth-multi-who-paid", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const INNER: &str = "innerteam";
    const ONE: &str = "memberone";
    const TWO: &str = "membertwo";
    const THREE: &str = "memberthree";
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let by_k1 = k1;

    // AN INNER TEAM THAT NEEDS TWO OF THREE accounts under `auth-sig`, each
    // with a key of its own. THE TEAM NEEDS ALL THREE of its members: the
    // first of those accounts, the inner team, and the third of them.
    let starts = [key_member(k1, &first.spki)];
    sig_account(&mut chain, &mut now, ONE, &a.spki);
    sig_account(&mut chain, &mut now, TWO, &b.spki);
    sig_account(&mut chain, &mut now, THREE, &c.spki);
    multi_team(&mut chain, &mut now, INNER, &starts, 1);
    members_become(
        &mut chain,
        &mut now,
        &mut nonce,
        INNER,
        &first,
        &[ONE, TWO, THREE],
        2,
    );
    multi_team(&mut chain, &mut now, TEAM, &starts, 1);
    members_become(
        &mut chain,
        &mut now,
        &mut nonce,
        TEAM,
        &first,
        &[ONE, INNER, THREE],
        3,
    );

    let propose = |name: &str, at: &str, actions: Vec<Action>| {
        action(
            name,
            "auth-multi",
            "propose",
            psio::to_pssz(&(account(at), actions, String::from("who paid"), None::<u32>)),
        )
    };
    let approve =
        |name: &str, id: u64| action(name, "auth-multi", "approve", psio::to_pssz(&(id,)));
    let send =
        |name: &str, id: u64| action(name, "auth-multi", "sendPreApproved", psio::to_pssz(&(id,)));
    // (each step with what the node said of the proofs and what the action
    // answered)
    let mut seen = Vec::new();
    macro_rules! step {
        ($name:expr, $act:expr, $key:expr) => {
            let ran = run_naming(&mut chain, &mut now, &mut nonce, by_k1, $act, &[$key]);
            seen.push(($name, ran));
        };
    }

    // THE INNER TEAM'S APPROVAL, PASSED BY THE FIRST AND THE SECOND, SENT
    // AND PAID FOR BY THE THIRD, which is a member of the team too and has
    // not approved the team's proposal. The approval is the inner team's
    // seat: two of three.
    step!(
        "the first proposes at the team",
        propose(ONE, TEAM, vec![asks_its_auth(TEAM)]),
        &a
    );
    step!(
        "the first proposes the inner team's approval",
        propose(ONE, INNER, vec![approve(INNER, 1)]),
        &a
    );
    step!("the second approves that proposal", approve(TWO, 2), &b);
    step!("the third sends it, and pays", send(THREE, 2), &c);
    let after_the_inner_send = proposal_row(&chain, 1);
    // THE THIRD SENDS THE TEAM'S PROPOSAL, signs and pays: its signature on
    // a send is no approval
    step!(
        "the third sends the team's proposal, and pays",
        send(THREE, 1),
        &c
    );
    let after_its_own_send = proposal_row(&chain, 1);
    // ITS SEAT IS GIVEN BY ITS OWN `approve`, which it had not given
    step!(
        "the third approves the team's proposal",
        approve(THREE, 1),
        &c
    );
    let after_its_approval = proposal_row(&chain, 1);
    step!("the first sends the team's proposal", send(ONE, 1), &a);

    let id = |id: u64| -> (Result<(), String>, Result<Vec<u8>, String>) {
        (Ok(()), Ok(psio::to_pssz(&id)))
    };
    let yes =
        || -> (Result<(), String>, Result<Vec<u8>, String>) { (Ok(()), Ok(psio::to_pssz(&true))) };
    let sent = || -> (Result<(), String>, Result<Vec<u8>, String>) { (Ok(()), Ok(Vec::new())) };
    let meant = vec![
        ("the first proposes at the team", id(1)),
        ("the first proposes the inner team's approval", id(2)),
        ("the second approves that proposal", yes()),
        ("the third sends it, and pays", sent()),
        (
            "the third sends the team's proposal, and pays",
            (
                Ok(()),
                Err("proposal is not approved: 2 of 3 approvals".to_string()),
            ),
        ),
        ("the third approves the team's proposal", yes()),
        ("the first sends the team's proposal", sent()),
    ];
    assert_eq!(seen, meant);
    // THE SEATS: the third's is there only once it approved
    let seats = |names: &[&str]| Some(names.iter().map(|name| account(name)).collect::<Vec<_>>());
    assert_eq!(seats_of(&after_the_inner_send), seats(&[ONE, INNER]));
    assert_eq!(seats_of(&after_its_own_send), seats(&[ONE, INNER]));
    assert_eq!(seats_of(&after_its_approval), seats(&[ONE, INNER, THREE]));
}

// ONE KEY IS ONE KEY IN EITHER OF ITS FORMS. A key of a curve has two forms
// that its checker takes, its point compressed or uncompressed, and they
// are other bytes. FAULT (before this change): keys were told apart by
// their bytes, so one key was two keys: in a transaction of the account's
// own, two members that hold it, one in each form, were two approvals by
// its one holder, who lists both claims with the one signature; and it
// came into a record a second time in its other form. (A PROPOSAL's
// approvals are counted by seat, not by key: the test of that is above.)
#[test]
fn auth_multi_takes_a_key_in_either_of_its_forms_for_one_key() {
    let (first, shared, other) = (k1_key(92), k1_key(93), k1_key(94));
    // The shared key with its point not compressed: the same key, signing
    // the same
    let wide = Key {
        spki: spki(
            K1_ALGORITHM,
            shared
                .signing
                .verifying_key()
                .to_encoded_point(false)
                .as_bytes(),
        ),
        signing: shared.signing.clone(),
    };
    assert_ne!(wide.spki, shared.spki);
    let (mut chain, mut now) = multi_chain("auth-multi-key-in-two-forms", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const ONE: &str = "memberone";
    const TWO: &str = "membertwo";
    const THREE: &str = "memberthree";
    const NEW: &str = "newteam";
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let by_k1 = k1;

    // Three accounts under the service, the members of a team that needs
    // two. The first two have THE SAME KEY, ONE IN EACH FORM; the third has
    // another key.
    team_of_three(
        &mut chain,
        &mut now,
        &mut nonce,
        TEAM,
        &first,
        [
            (ONE, key_member(k1, &shared.spki)),
            (TWO, key_member(k1, &wide.spki)),
            (THREE, key_member(k1, &other.spki)),
        ],
    );
    // A record keeps a key in the bytes it was given
    let in_two_forms = vec![key_member(k1, &shared.spki), key_member(k1, &wide.spki)];
    assert_eq!(
        members_of(&chain, TWO),
        Some((in_two_forms[1..].to_vec(), None))
    );

    let no = not_approved(TEAM, "accounts", "getAuthOf");
    // (each step with what the node said of the proofs and what the action
    // answered; a step that is no transaction has no proofs)
    let mut seen = Vec::new();
    let mut step = |name: &'static str, act: Action, keys: &[&Key]| {
        let ran = run_naming(&mut chain, &mut now, &mut nonce, by_k1, act, keys);
        seen.push((name, ran));
    };

    // Each member is met by its own whole claim, the key in the form it
    // has it in, and the checker takes the proof for either form
    step(
        "the first member's action, the key compressed",
        asks_its_auth(ONE),
        &[&shared],
    );
    step(
        "the second member's action, the key not compressed",
        asks_its_auth(TWO),
        &[&wide],
    );
    step(
        "the second member's action, the key compressed",
        asks_its_auth(TWO),
        &[&shared],
    );
    // IN A TRANSACTION OF THE TEAM its one holder lists the key in both
    // forms, with the one signature: one key, one approval
    step(
        "the team's action, the key in one form",
        asks_its_auth(TEAM),
        &[&shared],
    );
    step(
        "the team's action, the key in both forms",
        asks_its_auth(TEAM),
        &[&shared, &wide],
    );
    // Two different keys are two approvals, in whichever form
    step(
        "the team's action, the key and the other key",
        asks_its_auth(TEAM),
        &[&wide, &other],
    );
    // THE KEY IN ITS OTHER FORM IS NO SECOND MEMBER: beside the stored key
    // by the control rule, and as an account's first record
    step(
        "the first member's record, its key in the other form too",
        set_record(ONE, &in_two_forms, 1),
        &[&shared],
    );
    plain_account(&mut chain, &mut now, NEW);
    let first_record = by_itself(&mut chain, &mut now, set_record(NEW, &in_two_forms, 1));
    seen.push((
        "a first record with the key in both forms",
        (Ok(()), first_record),
    ));

    let taken = || -> (Result<(), String>, Result<Vec<u8>, String>) { (Ok(()), taken_as_multi()) };
    let refused: Result<Vec<u8>, String> = Err(KEY_TWICE.to_string());
    let meant = vec![
        ("the first member's action, the key compressed", taken()),
        (
            "the second member's action, the key not compressed",
            taken(),
        ),
        (
            "the second member's action, the key compressed",
            (Ok(()), not_approved(TWO, "accounts", "getAuthOf")),
        ),
        (
            "the team's action, the key in one form",
            (Ok(()), no.clone()),
        ),
        ("the team's action, the key in both forms", (Ok(()), no)),
        ("the team's action, the key and the other key", taken()),
        (
            "the first member's record, its key in the other form too",
            (Ok(()), refused.clone()),
        ),
        (
            "a first record with the key in both forms",
            (Ok(()), refused),
        ),
    ];
    assert_eq!(seen, meant);
    assert_eq!(
        members_of(&chain, ONE),
        Some((in_two_forms[..1].to_vec(), None))
    );
    assert_eq!(multi_record(&chain, NEW), None);
}

// A KEY A DEFINER ANSWERS TWICE COUNTS ONCE, for one member, and the
// account goes on by its other keys. A stored record never holds one key
// twice (refused at the write, the test above); a definer's answer is
// taken as it is, each time it is needed. FAULT (before this change): an
// answer that held a key twice met no claims at all, so one repeated key
// stopped the account for every transaction of its own; and the answer
// could not be given back to the record.
#[test]
fn auth_multi_counts_a_key_a_definer_answers_twice_once() {
    let (a, d1, d2, d3) = (k1_key(95), k1_key(96), k1_key(97), k1_key(98));
    let d4 = k1_key(100);
    let shared = p256_key(99);
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let r1_hash = genesis_hash(VERIFY_R1_WASM);
    let br1_hash = genesis_hash(&accepts_anything_too());
    let (r1, br1) = (r1_hash, br1_hash);
    // (code that accepts everything, under an account the table of
    // verifiers does not name: the id of no checker)
    let nobodys = genesis_hash(&accepts_anything());
    // THE DEFINER'S ANSWER, two of its members needed: a key once; ONE KEY
    // UNDER THE IDS OF ITS TYPE'S TWO CHECKERS; THE SAME WHOLE CLAIM
    // TWICE; one key under an id that is no checker's and then under
    // its checker's; and one key under a hash that only BEGINS like its
    // checker's (its first 8 bytes, zeros after) and then under its
    // checker's.
    let answer = vec![
        key_member(k1, &d1.spki),
        key_member(r1, &shared.spki),
        key_member(br1, &shared.spki),
        key_member(k1, &d2.spki),
        key_member(k1, &d2.spki),
        key_member(nobodys, &d3.spki),
        key_member(k1, &d3.spki),
        key_member(look_alike(&k1), &d4.spki),
        key_member(k1, &d4.spki),
    ];
    // (`verify-br1` is a checker of this chain: a P-256 key has two)
    let (mut chain, mut now) = multi_chain_with(
        "auth-multi-definer-key-twice",
        CodeRow::IS_VERIFY,
        vec![(
            "def-twice",
            0,
            answering(&psio::to_pssz(&MultiSet {
                members: answer.clone(),
                needed: 2,
                control: 2,
            })),
        )],
    );
    let mut nonce = 0u32;
    const DEFINED: &str = "defined";
    multi_team(&mut chain, &mut now, DEFINED, &[key_member(k1, &a.spki)], 1);
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            k1,
            set_definer(DEFINED, DEFINED, Some("def-twice")),
            &[&a]
        ),
        (Ok(()), Ok(Vec::new()))
    );

    let by_r1 = (r1, Signs::P256(&shared));
    let by_br1 = (br1, Signs::P256(&shared));
    let (by_d1, by_d2, by_d3, by_d4) = (
        (k1, Signs::K1(&d1)),
        (k1, Signs::K1(&d2)),
        (k1, Signs::K1(&d3)),
        (k1, Signs::K1(&d4)),
    );
    let no = not_approved(DEFINED, "accounts", "getAuthOf");
    // An ordinary action of the account, by these claims: what the node
    // said of the proofs and what the action answered
    let mut by = |chain: &mut Chain, now: &mut i64, claims: &[(psibase::Checksum256, Signs)]| {
        run_claims(chain, now, &mut nonce, asks_its_auth(DEFINED), claims)
    };
    let mut seen = Vec::new();

    // THE REPEATED KEY IS ONE APPROVAL: its two claims, and the claim that
    // is answered twice, carried twice
    seen.push((
        "the key under two ids, both claims",
        by(&mut chain, &mut now, &[by_r1, by_br1]),
    ));
    seen.push((
        "the claim answered twice, carried twice",
        by(&mut chain, &mut now, &[by_d2, by_d2]),
    ));
    // THE ACCOUNT GOES ON BY ITS OTHER KEYS, and a repeated key is one of
    // two
    seen.push((
        "a key answered once and the key under two ids",
        by(&mut chain, &mut now, &[by_d1, by_br1]),
    ));
    seen.push((
        "the two repeated keys",
        by(&mut chain, &mut now, &[by_r1, by_d2]),
    ));
    seen.push((
        "the key under its checker's id and a key answered once",
        by(&mut chain, &mut now, &[by_d3, by_d1]),
    ));
    // (Of the two members of this key the one under its checker's whole
    // hash is the one that counts and stays. While the definer answers,
    // this entry holds whichever of the two stays: the claim is met by
    // the member it equals. Which one stays is shown at the next step.)
    seen.push((
        "the key answered under a hash that begins like its checker's, by its checker's",
        by(&mut chain, &mut now, &[by_d4, by_d1]),
    ));

    // GIVEN BACK TO THE RECORD, which never holds one key twice: each key
    // stays once, under the id it counted by. Here a comparison of the
    // hashes by their first bytes fails: the look-alike, which stands
    // first, is then the member that stays for its key, and the record
    // refuses a new key under a hash no code has. So this entry is
    // refused, and the entry after it reads the record that was not
    // written.
    let back = by_itself(
        &mut chain,
        &mut now,
        set_definer("def-twice", DEFINED, None),
    );
    seen.push(("the answer given back to the record", (Ok(()), back)));
    let stored = vec![
        answer[0].clone(),
        answer[1].clone(),
        answer[3].clone(),
        answer[6].clone(),
        answer[8].clone(),
    ];
    let record = multi_record(&chain, DEFINED).map(|record| {
        (
            record.members,
            record.needed,
            record.control,
            record.definer,
        )
    });
    // The record's key is met by its own whole claim, as every stored key
    seen.push((
        "the record, the key under the id that left",
        by(&mut chain, &mut now, &[by_d1, by_br1]),
    ));
    seen.push((
        "the record, the key under the id that stayed",
        by(&mut chain, &mut now, &[by_d1, by_r1]),
    ));

    let taken = || -> (Result<(), String>, Result<Vec<u8>, String>) { (Ok(()), taken_as_multi()) };
    let meant = vec![
        ("the key under two ids, both claims", (Ok(()), no.clone())),
        (
            "the claim answered twice, carried twice",
            (Ok(()), no.clone()),
        ),
        ("a key answered once and the key under two ids", taken()),
        ("the two repeated keys", taken()),
        (
            "the key under its checker's id and a key answered once",
            taken(),
        ),
        (
            "the key answered under a hash that begins like its checker's, by its checker's",
            taken(),
        ),
        (
            "the answer given back to the record",
            (Ok(()), Ok(Vec::new())),
        ),
        ("the record, the key under the id that left", (Ok(()), no)),
        ("the record, the key under the id that stayed", taken()),
    ];
    assert_eq!(seen, meant);
    assert_eq!(record, Some((stored, 2, 2, None)));
    // The code of each key that stayed is held, and no code for one that
    // left
    assert!(held(&chain, "auth-multi", &r1_hash) && !held(&chain, "auth-multi", &br1_hash));
}

/// `requester` asks transact to run `act` as its sender, with no consent
/// asked for anything more
fn run_as(requester: &str, act: Action) -> Action {
    action(
        requester,
        "transact",
        "runAs",
        psio::to_pssz(&(act, Vec::<psibase::ServiceMethod>::new())),
    )
}

/// What transact refuses a `runAs` with whose requester does not stand
/// behind the sender by the walk of who stands behind whom
const NOT_BY_A_WALK: &str = "runAs: caller is not authorized";

// FROM A WALK OF WHO STANDS BEHIND WHOM, AT MOST ONE SEAT IS COUNTED
// (doc/consensus/claims-build.md, 3.3). `transact::runAs` and the
// staged-transaction service ask `isAuthSys` with the accounts a walk found
// behind the requester or the accepters. Such a walk cannot tell two acts
// of two people from one act of one person who stands behind two members:
// an account one member owns (under `auth-delg`) is found behind that
// member's one signature. So an account that needs two or more approvals
// is acted for only by a transaction of its own with enough keys, or by a
// proposal of its own, by seat; a walk meets a number of one, with one
// member, and no more. `isRejectSys` by the same rule.
// FAULT (before this change): every member a walk found was counted, so ONE
// member who owned another member was two approvals at once, with one
// signature and no proposal: it ran the account's actions, and changed the
// account's auth service where a change of control needed two.
#[test]
fn auth_multi_counts_at_most_one_seat_from_a_walk_of_who_stands_behind_whom() {
    let (first, owners, other) = (k1_key(118), k1_key(119), k1_key(120));
    let (mut chain, mut now) = multi_chain("auth-multi-one-seat-from-a-walk", Vec::new());
    let mut nonce = 0u32;
    // needs two of its two members
    const TEAM: &str = "team";
    // needs one of its two members, and two for a change of control
    const OF_ONE: &str = "teamofone";
    // needs two of its three members
    const OF_THREE: &str = "teamofthree";
    const OWNER: &str = "memberone";
    const OWNED: &str = "memberowned";
    const THREE: &str = "memberthree";
    const ANYBODY: &str = "anybody";
    // needs one of its two members, for a change of control too
    const OF_ANY: &str = "teamofany";
    const NO_KEY: &str = "membernokey";
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let by_k1 = k1;

    // A MEMBER AND AN ACCOUNT IT OWNS, both members: the owner's one key
    // stands behind both.
    sig_account(&mut chain, &mut now, OWNER, &owners.spki);
    sig_account(&mut chain, &mut now, THREE, &other.spki);
    plain_account(&mut chain, &mut now, ANYBODY);
    let owned = by_itself(
        &mut chain,
        &mut now,
        action(
            OWNER,
            "auth-delg",
            "newAccount",
            psio::to_pssz(&(account(OWNED), account(OWNER), NewAccountMode::RequireNew)),
        ),
    );
    assert_eq!(owned, Ok(psio::to_pssz(&true)));
    let starts = [key_member(k1, &first.spki)];
    multi_team(&mut chain, &mut now, TEAM, &starts, 1);
    members_become(
        &mut chain,
        &mut now,
        &mut nonce,
        TEAM,
        &first,
        &[OWNER, OWNED],
        2,
    );
    multi_team(&mut chain, &mut now, OF_THREE, &starts, 1);
    members_become(
        &mut chain,
        &mut now,
        &mut nonce,
        OF_THREE,
        &first,
        &[OWNER, OWNED, THREE],
        2,
    );
    // (a team that needs one, for a send and for a change of control: one of
    // its members is an account that needs no key)
    plain_account(&mut chain, &mut now, NO_KEY);
    multi_team(&mut chain, &mut now, OF_ANY, &starts, 1);
    members_become(
        &mut chain,
        &mut now,
        &mut nonce,
        OF_ANY,
        &first,
        &[NO_KEY, OWNER],
        1,
    );
    multi_team(&mut chain, &mut now, OF_ONE, &starts, 1);
    let two = members_become(
        &mut chain,
        &mut now,
        &mut nonce,
        OF_ONE,
        &first,
        &[OWNER, OWNED],
        1,
    );
    // (one for a send, TWO FOR A CHANGE OF CONTROL: by the member's key,
    // which is one member and meets the control rule of one it had)
    let control_of_two = action(
        OF_ONE,
        "auth-multi",
        "setRecord",
        psio::to_pssz(&(account(OF_ONE), two.clone(), 1u8, 2u8, false, 3600u32)),
    );
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_k1,
            control_of_two,
            &[&owners]
        ),
        (Ok(()), Ok(Vec::new()))
    );
    assert_eq!(
        multi_record(&chain, OF_ONE).map(|record| (record.members, record.needed, record.control)),
        Some((two, 1, 2))
    );

    let leaves = |team: &str| {
        action(
            team,
            "accounts",
            "setAuthServ",
            psio::to_pssz(&(account("auth-any"),)),
        )
    };
    // (each step with what the node said of the proofs and what the action
    // answered)
    let mut seen = Vec::new();
    macro_rules! step {
        ($name:expr, $act:expr) => {
            let ran = run_naming(&mut chain, &mut now, &mut nonce, by_k1, $act, &[&owners]);
            eprintln!("{}: {:?}", $name, ran);
            seen.push(($name, ran));
        };
    }
    // What the service answers when it is asked outright, as a walk asks it
    macro_rules! asked {
        ($name:expr, $question:expr, $team:expr, $who:expr, $service:expr, $method:expr) => {
            let who: Vec<AccountNumber> = $who.iter().map(|name: &&str| account(name)).collect();
            let about = Some(psibase::ServiceMethod {
                service: account($service),
                method: MethodNumber::from($method),
            });
            let answer = by_itself(
                &mut chain,
                &mut now,
                action(
                    ANYBODY,
                    "auth-multi",
                    $question,
                    psio::to_pssz(&(account($team), who, about)),
                ),
            );
            eprintln!("{}: {:?}", $name, answer);
            seen.push(($name, (Ok(()), answer)));
        };
    }

    // ONE MEMBER, ONE SIGNATURE, THROUGH `transact::runAs`: the walk finds
    // the member, and the account it owns behind it. AN ACCOUNT THAT NEEDS
    // TWO IS NOT ACTED FOR SO: not for an ordinary action,
    step!(
        "the member asks transact to run an action of the team that needs two",
        run_as(OWNER, asks_its_auth(TEAM))
    );
    // not for a change of its record (which the service's own control rule
    // would refuse next, by the transaction's one key),
    step!(
        "the member asks transact to change the record of the team that needs two",
        run_as(OWNER, set_record(TEAM, &[account_member(OWNER)], 1))
    );
    // and not for a change of its auth service, which nothing else holds.
    step!(
        "the member asks transact to change the auth service of the team that needs two",
        run_as(OWNER, leaves(TEAM))
    );
    let team_is_under = by_itself(&mut chain, &mut now, asks_its_auth(TEAM));
    // AN ACCOUNT THAT NEEDS ONE IS ACTED FOR BY ONE MEMBER, as it was,
    step!(
        "the member asks transact to run an action of the team that needs one",
        run_as(OWNER, asks_its_auth(OF_ONE))
    );
    // BUT NOT FOR A CHANGE OF CONTROL THAT NEEDS TWO,
    step!(
        "the member asks transact to change the auth service of the team that needs one, two for control",
        run_as(OWNER, leaves(OF_ONE))
    );
    let of_one_is_under = by_itself(&mut chain, &mut now, asks_its_auth(OF_ONE));
    // and by nobody who is no member.
    {
        let ran = run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_k1,
            run_as(THREE, asks_its_auth(OF_ONE)),
            &[&other],
        );
        eprintln!("somebody who is no member asks the same: {:?}", ran);
        seen.push(("somebody who is no member asks the same", ran));
    }

    // WHERE A WALK IS ENOUGH (one member, a number of one), A CHANGE OF THE
    // RECORD STILL NEEDS THE SERVICE'S OWN CONTROL RULE, which reads the
    // transaction's keys: a member that signs with no key changes nothing.
    {
        let ran = run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_k1,
            run_as(NO_KEY, set_record(OF_ANY, &[account_member(NO_KEY)], 1)),
            &[],
        );
        eprintln!("a member with no key asks transact to change the record of a team that needs one: {:?}", ran);
        seen.push((
            "a member with no key asks transact to change the record of a team that needs one",
            ran,
        ));
    }

    // THE SERVICE'S OWN ANSWERS, asked as a walk asks them: with the two
    // members a walk finds behind the one,
    asked!(
        "two members stand behind the team that needs two",
        "isAuthSys",
        TEAM,
        [OWNER, OWNED],
        "accounts",
        "getAuthOf"
    );
    asked!(
        "one member stands behind the team that needs two",
        "isAuthSys",
        TEAM,
        [OWNER],
        "accounts",
        "getAuthOf"
    );
    asked!(
        "one member stands behind the team that needs one",
        "isAuthSys",
        OF_ONE,
        [OWNED],
        "accounts",
        "getAuthOf"
    );
    asked!(
        "two members stand behind the team that needs one, for a change of control that needs two",
        "isAuthSys",
        OF_ONE,
        [OWNER, OWNED],
        "accounts",
        "setAuthServ"
    );
    asked!(
        "nobody who is a member stands behind the team that needs one",
        "isAuthSys",
        OF_ONE,
        [THREE, ANYBODY],
        "accounts",
        "getAuthOf"
    );
    // THE ACCOUNT ITSELF (it accepted, by a proposal of its own: by seat)
    // is enough for what a send may do, and not for a change of control
    asked!(
        "the team that needs two stands behind itself",
        "isAuthSys",
        TEAM,
        [TEAM],
        "accounts",
        "getAuthOf"
    );
    asked!(
        "the team that needs two stands behind itself, for a change of control",
        "isAuthSys",
        TEAM,
        [TEAM],
        "accounts",
        "setAuthServ"
    );
    // A REJECTION FROM A WALK IS ONE SEAT'S: two members a walk finds
    // behind one rejecter do not close what two of three may still approve;
    // one seat closes what needs every member.
    asked!(
        "two members reject for the team that needs two of three",
        "isRejectSys",
        OF_THREE,
        [OWNER, OWNED],
        "accounts",
        "getAuthOf"
    );
    asked!(
        "one member rejects for the team that needs two of three",
        "isRejectSys",
        OF_THREE,
        [OWNER],
        "accounts",
        "getAuthOf"
    );
    asked!(
        "one member rejects for the team that needs two of two",
        "isRejectSys",
        TEAM,
        [OWNED],
        "accounts",
        "getAuthOf"
    );

    let refused = || -> (Result<(), String>, Result<Vec<u8>, String>) {
        (Ok(()), Err(NOT_BY_A_WALK.to_string()))
    };
    let taken = || -> (Result<(), String>, Result<Vec<u8>, String>) { (Ok(()), taken_as_multi()) };
    let says = |yes: bool| -> (Result<(), String>, Result<Vec<u8>, String>) {
        (Ok(()), Ok(psio::to_pssz(&yes)))
    };
    let meant = vec![
        ("the member asks transact to run an action of the team that needs two", refused()),
        (
            "the member asks transact to change the record of the team that needs two",
            refused(),
        ),
        (
            "the member asks transact to change the auth service of the team that needs two",
            refused(),
        ),
        ("the member asks transact to run an action of the team that needs one", taken()),
        (
            "the member asks transact to change the auth service of the team that needs one, two for control",
            refused(),
        ),
        ("somebody who is no member asks the same", refused()),
        (
            "a member with no key asks transact to change the record of a team that needs one",
            (
                Ok(()),
                Err("changing who controls the account needs its control rule".to_string()),
            ),
        ),
        ("two members stand behind the team that needs two", says(false)),
        ("one member stands behind the team that needs two", says(false)),
        ("one member stands behind the team that needs one", says(true)),
        (
            "two members stand behind the team that needs one, for a change of control that needs two",
            says(false),
        ),
        ("nobody who is a member stands behind the team that needs one", says(false)),
        ("the team that needs two stands behind itself", says(true)),
        (
            "the team that needs two stands behind itself, for a change of control",
            says(false),
        ),
        ("two members reject for the team that needs two of three", says(false)),
        ("one member rejects for the team that needs two of three", says(false)),
        ("one member rejects for the team that needs two of two", says(true)),
    ];
    // THE STEPS THAT RAN BEFORE THIS RULE (gofractally/psibase#3339), and the
    // one beside them that nobody stands behind, each by its own name and
    // BEFORE the list: each fails by itself, whatever the list below holds.
    let said = |step: &str| {
        let found = seen.iter().find(|(name, _)| *name == step);
        found.map(|(_, ran)| ran.1.clone())
    };
    let not_by_a_walk = Some(Err(NOT_BY_A_WALK.to_string()));
    assert_eq!(
        said("the member asks transact to change the auth service of the team that needs two"),
        not_by_a_walk
    );
    assert_eq!(
        said(
            "the member asks transact to change the auth service of the team that needs one, two for control"
        ),
        not_by_a_walk
    );
    assert_eq!(
        said("somebody who is no member asks the same"),
        not_by_a_walk
    );
    // (the record: the walk refuses first where the control rule is two;
    // where a walk is enough, the service refuses in its own words)
    assert_eq!(
        said("the member asks transact to change the record of the team that needs two"),
        not_by_a_walk
    );
    assert_eq!(
        said("a member with no key asks transact to change the record of a team that needs one"),
        Some(Err(
            "changing who controls the account needs its control rule".to_string()
        ))
    );
    // Every step and every answer, in their order
    assert_eq!(seen, meant);
    // Both teams are under the service still, each with the record it had
    assert_eq!(team_is_under, taken_as_multi());
    assert_eq!(of_one_is_under, taken_as_multi());
    assert_eq!(
        multi_record(&chain, TEAM).map(|record| (
            record.members.len(),
            record.needed,
            record.control
        )),
        Some((2, 2, 2))
    );
}

/// A DEFINER WHOSE CODE ACTS WHILE IT IS ASKED who the members are. It
/// answers every question with `set`. Called with `propose`, it has
/// `auth-multi` store the proposal `proposes` as itself. Told
/// `armWithdraw(id)` or `armReject(id)`, it does that to the proposal the
/// next time it is asked in the same transaction, as itself, before it
/// answers. And where `on_second` is a proposal's number, it withdraws that
/// proposal the second time it is asked in one transaction: an account's
/// own send asks twice, once to be let in and once when it runs.
fn acting_definer(name: &str, set: &[u8], proposes: &[u8], on_second: u64) -> Vec<u8> {
    // The arguments of `reject` and of `withdraw`, as they are packed: the
    // module writes the proposal's number it was told into each, where the
    // number stands (found by packing one that shows).
    const SHOWS: u64 = 0x1122_3344_5566_7788;
    let number_at = |packed: &[u8]| -> usize {
        let at: Vec<usize> = (0..packed.len().saturating_sub(7))
            .filter(|at| packed[*at..*at + 8] == SHOWS.to_le_bytes())
            .collect();
        assert_eq!(
            at.len(),
            1,
            "where a proposal's number stands in the packed arguments"
        );
        at[0]
    };
    let reject_args = psio::to_pssz(&(SHOWS, String::new()));
    let withdraw_args = psio::to_pssz(&(SHOWS,));
    let (in_reject, in_withdraw) = (number_at(&reject_args), number_at(&withdraw_args));
    // (the test tells the module a number with the arguments of `withdraw`)
    let in_told = in_withdraw;
    assert!(set.len() <= 8192 && proposes.len() <= 8192);
    let data =
        |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!("\\{byte:02x}")).collect() };
    let method = |name: &str| MethodNumber::from(name).value as i64;
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (memory (export "memory") 2)
  (data (i32.const 0) "{set}")
  (data (i32.const 8192) "{proposes}")
  (data (i32.const 16384) "{reject_args}")
  (data (i32.const 20480) "{withdraw_args}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 32768))
  (func $ask (param $method i64) (param $args i32) (param $size i32) (result i32)
    (local $answer i64)
    (local.set $answer
      (call $call (i64.const {me}) (i64.const {auth_multi}) (local.get $method)
        (local.get $args) (local.get $size) (i64.const 0)
        (i32.const 65536) (i32.const 32768)))
    (if (i64.lt_s (local.get $answer) (i64.const 0))
      (then
        (call $abort (i32.const 65536)
          (i32.wrap_i64 (i64.sub (i64.const -1) (local.get $answer))))))
    (i32.wrap_i64 (local.get $answer)))
  (func $number (param $id i64)
    (i64.store (i32.const {reject_number}) (local.get $id))
    (i64.store (i32.const {withdraw_number}) (local.get $id)))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64)
    (param $args i32) (param $size i32)
    (local $armed i32)
    (if (i64.eq (local.get $method) (i64.const {propose}))
      (then
        (call $setRetval (i32.const 65536)
          (call $ask (i64.const {propose}) (i32.const 8192) (i32.const {proposes_len})))
        (return)))
    (if (i64.eq (local.get $method) (i64.const {arm_withdraw}))
      (then
        (call $number (i64.load (i32.add (local.get $args) (i32.const {in_told}))))
        (i32.store8 (i32.const 49152) (i32.const 1))
        (return)))
    (if (i64.eq (local.get $method) (i64.const {arm_reject}))
      (then
        (call $number (i64.load (i32.add (local.get $args) (i32.const {in_told}))))
        (i32.store8 (i32.const 49152) (i32.const 2))
        (return)))
    (i32.store (i32.const 49156) (i32.add (i32.load (i32.const 49156)) (i32.const 1)))
    (local.set $armed (i32.load8_u (i32.const 49152)))
    (if (i32.and (i32.eqz (local.get $armed))
          (i32.and (i32.eq (i32.load (i32.const 49156)) (i32.const 2))
            (i64.ne (i64.const {on_second}) (i64.const 0))))
      (then
        (call $number (i64.const {on_second}))
        (local.set $armed (i32.const 1))))
    (if (local.get $armed)
      (then
        (i32.store8 (i32.const 49152) (i32.const 0))
        (if (i32.eq (local.get $armed) (i32.const 1))
          (then
            (drop
              (call $ask (i64.const {withdraw}) (i32.const 20480) (i32.const {withdraw_len}))))
          (else
            (drop
              (call $ask (i64.const {reject}) (i32.const 16384) (i32.const {reject_len})))))))
    (call $setRetval (i32.const 0) (i32.const {set_len}))))"#,
        set = data(set),
        proposes = data(proposes),
        reject_args = data(&reject_args),
        withdraw_args = data(&withdraw_args),
        me = account(name).value as i64,
        auth_multi = account("auth-multi").value as i64,
        propose = method("propose"),
        arm_withdraw = method("armWithdraw"),
        arm_reject = method("armReject"),
        withdraw = method("withdraw"),
        reject = method("reject"),
        reject_number = 16384 + in_reject,
        withdraw_number = 20480 + in_withdraw,
        proposes_len = proposes.len(),
        reject_len = reject_args.len(),
        withdraw_len = withdraw_args.len(),
        set_len = set.len(),
        on_second = on_second as i64,
    ))
    .unwrap()
}

/// Who approved and who rejected, as a proposal's row holds them; none:
/// there was no row
fn votes_of(row: &Option<Vec<u8>>) -> Option<(Vec<AccountNumber>, Vec<AccountNumber>)> {
    row.as_ref().map(|row| {
        let proposal: MultiProposal = psio::from_pssz(row).expect("a proposal's row");
        (
            proposal
                .approvals
                .iter()
                .map(|approval| approval.member)
                .collect(),
            proposal
                .rejections
                .iter()
                .map(|rejection| rejection.member)
                .collect(),
        )
    })
}

// NO ACTION WRITES BACK, CLOSES OR SENDS A PROPOSAL IT READ BEFORE A CALL IT
// MADE TO CODE THAT IS NOT THE CHAIN'S OWN. The service asks a definer who
// the members are, and a definer is somebody's code: it may run anything
// while it is asked, this service's actions among it. A definer that is a
// member acts on the proposal while another member's action is asking it:
// what the definer did stands, and the other action goes on from the row as
// it is then.
// FAULT (before this change): `approve`, `reject` and `sendPreApproved` read
// the proposal, asked the definer, and went on with the row they had read.
// A proposal its proposer had withdrawn meanwhile was written back open,
// with the approval that made it ready, and was sent; a member's vote given
// meanwhile was lost; and the account's own send ran the actions of a
// proposal that had just been withdrawn.
#[test]
fn auth_multi_goes_on_from_a_proposal_as_it_is_after_a_definers_code_ran() {
    let (first, a, b) = (k1_key(121), k1_key(122), k1_key(123));
    const TEAM: &str = "defined";
    const SENDS: &str = "definedtoo";
    const DEFINER: &str = "def-acts";
    const SENDS_DEFINER: &str = "def-sends";
    const ONE: &str = "memberone";
    const TWO: &str = "membertwo";
    const ANYBODY: &str = "anybody";
    // Each definer answers: two accounts and itself, two of the three
    // needed. So it may propose, approve, reject and withdraw as any member.
    let answer = |definer: &str| {
        psio::to_pssz(&MultiSet {
            members: vec![
                account_member(ONE),
                account_member(TWO),
                account_member(definer),
            ],
            needed: 2,
            control: 2,
        })
    };
    let proposes = |team: &str| {
        psio::to_pssz(&(
            account(team),
            vec![asks_its_auth(team)],
            String::from("by the definer"),
            None::<u32>,
        ))
    };
    let (mut chain, mut now) = multi_chain(
        "auth-multi-definer-acts",
        vec![
            (
                DEFINER,
                0,
                acting_definer(DEFINER, &answer(DEFINER), &proposes(TEAM), 0),
            ),
            // (its own proposal at its team is the chain's fourth)
            (
                SENDS_DEFINER,
                0,
                acting_definer(SENDS_DEFINER, &answer(SENDS_DEFINER), &proposes(SENDS), 4),
            ),
        ],
    );
    let mut nonce = 0u32;
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let by_k1 = k1;
    sig_account(&mut chain, &mut now, ONE, &a.spki);
    sig_account(&mut chain, &mut now, TWO, &b.spki);
    plain_account(&mut chain, &mut now, ANYBODY);
    for (team, definer) in [(TEAM, DEFINER), (SENDS, SENDS_DEFINER)] {
        multi_team(
            &mut chain,
            &mut now,
            team,
            &[key_member(k1, &first.spki)],
            1,
        );
        assert_eq!(
            run_naming(
                &mut chain,
                &mut now,
                &mut nonce,
                by_k1,
                set_definer(team, team, Some(definer)),
                &[&first]
            ),
            (Ok(()), Ok(Vec::new()))
        );
    }

    let propose = |name: &str| {
        action(
            name,
            "auth-multi",
            "propose",
            psio::to_pssz(&(
                account(TEAM),
                vec![asks_its_auth(TEAM)],
                String::from("while the definer acts"),
                None::<u32>,
            )),
        )
    };
    let approve =
        |name: &str, id: u64| action(name, "auth-multi", "approve", psio::to_pssz(&(id,)));
    let reject = |name: &str, id: u64| {
        action(
            name,
            "auth-multi",
            "reject",
            psio::to_pssz(&(id, String::from("no"))),
        )
    };
    let send =
        |name: &str, id: u64| action(name, "auth-multi", "sendPreApproved", psio::to_pssz(&(id,)));
    // The definer is told what to do the next time it is asked in this
    // transaction
    let told = |what: &str, id: u64| action(ANYBODY, DEFINER, what, psio::to_pssz(&(id,)));
    let definer_proposes = |definer: &str| action(ANYBODY, definer, "propose", Vec::new());
    // (what each action of a transaction answered, or the refusal)
    let mut seen: Vec<(&str, Result<Vec<Vec<u8>>, String>)> = Vec::new();
    macro_rules! step {
        ($name:expr, $acts:expr, $keys:expr) => {
            let keys: &[&Key] = $keys;
            let claimed: Vec<(psibase::Checksum256, Signs)> =
                keys.iter().map(|key| (k1, Signs::K1(key))).collect();
            let (proofs, ran) = run_all_claims(&mut chain, &mut now, &mut nonce, $acts, &claimed);
            assert_eq!(proofs, Ok(()));
            eprintln!("{}: {:?}", $name, ran);
            seen.push(($name, ran));
        };
    }

    // THE PROPOSER WITHDRAWS WHILE A MEMBER APPROVES. The definer proposes;
    // it is told to withdraw; the first member's `approve` asks it who the
    // members are, and it withdraws then. The proposal stays closed: the
    // approval is not given, and nothing is there to send.
    let proposed = by_itself(&mut chain, &mut now, definer_proposes(DEFINER));
    assert_eq!(proposed, Ok(psio::to_pssz(&1u64)));
    step!(
        "the first member approves what its proposer withdraws meanwhile",
        vec![told("armWithdraw", 1), approve(ONE, 1)],
        &[&a]
    );
    let withdrawn_meanwhile = proposal_row(&chain, 1);
    step!("the second member sends it", vec![send(TWO, 1)], &[&b]);

    // A MEMBER REJECTS WHILE ANOTHER APPROVES, and the proposal stays open
    // (two of three may still approve): both votes are in the row.
    step!("the first member proposes", vec![propose(ONE)], &[&a]);
    step!(
        "the second member approves what the definer rejects meanwhile",
        vec![told("armReject", 2), approve(TWO, 2)],
        &[&b]
    );
    let both_votes = proposal_row(&chain, 2);

    // A MEMBER REJECTS WHILE ANOTHER REJECTS: the two rejections are counted
    // together, and two of three close it.
    step!("the first member proposes again", vec![propose(ONE)], &[&a]);
    step!(
        "the second member rejects what the definer rejects meanwhile",
        vec![told("armReject", 3), reject(TWO, 3)],
        &[&b]
    );
    let both_rejections = proposal_row(&chain, 3);

    // THE PROPOSER WITHDRAWS WHILE THE ACCOUNT SENDS. The other definer
    // proposes at its team and the first member approves: two of three. The
    // account's own send asks the definer twice, and the second time the
    // definer withdraws: nothing is sent.
    let proposed = by_itself(&mut chain, &mut now, definer_proposes(SENDS_DEFINER));
    assert_eq!(proposed, Ok(psio::to_pssz(&4u64)));
    step!(
        "the first member approves the other definer's proposal",
        vec![approve(ONE, 4)],
        &[&a]
    );
    step!(
        "the account sends what its proposer withdraws meanwhile",
        vec![send(SENDS, 4)],
        &[]
    );
    let after_the_send = proposal_row(&chain, 4);

    let said = |answers: &[Vec<u8>]| -> Result<Vec<Vec<u8>>, String> { Ok(answers.to_vec()) };
    let (yes, no, nothing) = (
        psio::to_pssz(&true),
        psio::to_pssz(&false),
        Vec::<u8>::new(),
    );
    let meant = vec![
        (
            "the first member approves what its proposer withdraws meanwhile",
            said(&[nothing.clone(), no.clone()]),
        ),
        (
            "the second member sends it",
            Err("no such proposal".to_string()),
        ),
        ("the first member proposes", said(&[psio::to_pssz(&2u64)])),
        (
            "the second member approves what the definer rejects meanwhile",
            said(&[nothing.clone(), yes.clone()]),
        ),
        (
            "the first member proposes again",
            said(&[psio::to_pssz(&3u64)]),
        ),
        // (neither action answers anything)
        (
            "the second member rejects what the definer rejects meanwhile",
            said(&[]),
        ),
        (
            "the first member approves the other definer's proposal",
            said(&[yes]),
        ),
        (
            "the account sends what its proposer withdraws meanwhile",
            Err("no such proposal".to_string()),
        ),
    ];
    let names = |names: &[&str]| names.iter().map(|name| account(name)).collect::<Vec<_>>();
    // (the answers and the rows are compared together, so that every part
    // shows where one is wrong)
    assert_eq!(
        (
            seen,
            votes_of(&withdrawn_meanwhile),
            votes_of(&both_votes),
            votes_of(&both_rejections),
            votes_of(&after_the_send),
        ),
        (
            meant,
            // Withdrawn while it was approved: closed, and not written back
            None,
            // The definer's rejection and the member's approval, both
            Some((names(&[ONE, TWO]), names(&[DEFINER]))),
            // Two rejections of three approvers where two are needed: closed
            None,
            // The send was refused whole, so the withdrawal in it is undone
            // with it: the proposal is as it was, and nothing of it ran
            Some((names(&[SENDS_DEFINER, ONE]), Vec::new())),
        )
    );
}

// AN APPROVAL COUNTS ONLY WHILE ITS APPROVER MAY APPROVE: the count looks at
// the members as they are when it is made, whatever the proposal's row
// holds. Where the members are a DEFINER's answer nobody tells this service
// that the answer changed (`refresh` does, when somebody sends it), so the
// row keeps the approval of somebody the answer no longer names; it is not
// counted. The definer says who the members are now: an approval stands
// while its approver is in the answer, and counts again if the approver
// returns to it.
#[test]
fn auth_multi_counts_no_approval_of_whoever_a_definers_answer_no_longer_names() {
    let (first, a, b, c) = (k1_key(124), k1_key(125), k1_key(126), k1_key(127));
    const TEAM: &str = "defined";
    const DEFINER: &str = "def-seats";
    const ONE: &str = "memberone";
    const TWO: &str = "membertwo";
    const THREE: &str = "memberthree";
    // A definer that answers these accounts, two of them needed
    let answers = |names: &[&str]| {
        answering(&psio::to_pssz(&MultiSet {
            members: names.iter().map(|name| account_member(name)).collect(),
            needed: 2,
            control: 2,
        }))
    };
    let (mut chain, mut now) = multi_chain(
        "auth-multi-definer-answer-changes",
        vec![(DEFINER, 0, answers(&[ONE, TWO, THREE]))],
    );
    let mut nonce = 0u32;
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let by_k1 = k1;
    sig_account(&mut chain, &mut now, ONE, &a.spki);
    sig_account(&mut chain, &mut now, TWO, &b.spki);
    sig_account(&mut chain, &mut now, THREE, &c.spki);
    multi_team(
        &mut chain,
        &mut now,
        TEAM,
        &[key_member(k1, &first.spki)],
        1,
    );
    assert_eq!(
        run_naming(
            &mut chain,
            &mut now,
            &mut nonce,
            by_k1,
            set_definer(TEAM, TEAM, Some(DEFINER)),
            &[&first]
        ),
        (Ok(()), Ok(Vec::new()))
    );
    // THE DEFINER'S ANSWER CHANGES, AND NOBODY TELLS THIS SERVICE: the
    // definer's account is given other code
    let answer_becomes = |chain: &mut Chain, now: &mut i64, names: &[&str]| {
        let module = answers(names);
        let given = by_itself(
            chain,
            now,
            action(
                DEFINER,
                "setcode",
                "setCode",
                psio::to_pssz(&(
                    account(DEFINER),
                    0u8,
                    1u8,
                    module.len() as u32,
                    psibase::code_not_compressed(&module).to_vec(),
                )),
            ),
        );
        assert_eq!(given, Ok(Vec::new()));
    };

    let propose = |name: &str| {
        action(
            name,
            "auth-multi",
            "propose",
            psio::to_pssz(&(
                account(TEAM),
                vec![asks_its_auth(TEAM)],
                String::from("while the answer changes"),
                None::<u32>,
            )),
        )
    };
    let approve =
        |name: &str, id: u64| action(name, "auth-multi", "approve", psio::to_pssz(&(id,)));
    let send =
        |name: &str, id: u64| action(name, "auth-multi", "sendPreApproved", psio::to_pssz(&(id,)));
    let mut seen = Vec::new();
    macro_rules! step {
        ($name:expr, $act:expr, $key:expr) => {
            let ran = run_naming(&mut chain, &mut now, &mut nonce, by_k1, $act, &[$key]);
            seen.push(($name, ran));
        };
    }

    step!("the first member proposes", propose(ONE), &a);
    step!("the second member approves", approve(TWO, 1), &b);
    // THE SECOND MEMBER LEAVES THE ANSWER. Its approval is in the row still,
    // and is not counted.
    answer_becomes(&mut chain, &mut now, &[ONE, THREE]);
    step!("the third member sends it", send(THREE, 1), &c);
    let after_it_left = proposal_row(&chain, 1);
    step!("who left approves again", approve(TWO, 1), &b);
    // IT RETURNS TO THE ANSWER: its approval counts as it did.
    answer_becomes(&mut chain, &mut now, &[ONE, TWO, THREE]);
    step!("the third member sends it once more", send(THREE, 1), &c);

    let meant = vec![
        (
            "the first member proposes",
            (Ok(()), Ok(psio::to_pssz(&1u64))),
        ),
        (
            "the second member approves",
            (Ok(()), Ok(psio::to_pssz(&true))),
        ),
        (
            "the third member sends it",
            (
                Ok(()),
                Err("proposal is not approved: 1 of 2 approvals".to_string()),
            ),
        ),
        (
            "who left approves again",
            (Ok(()), Err(NOT_APPROVER.to_string())),
        ),
        (
            "the third member sends it once more",
            (Ok(()), Ok(Vec::new())),
        ),
    ];
    assert_eq!(seen, meant);
    // Nothing took the approval out of the row: the count left it out
    assert_eq!(
        seats_of(&after_it_left),
        Some(vec![account(ONE), account(TWO)])
    );
}

// AN APPROVAL IS ITS SENDER'S, AND THE SENDER MUST ITSELF BE A MEMBER THAT
// MAY APPROVE: who owns a member, and an account a member owns, approve
// nothing as themselves. (The owner gives the owned member's approval by
// sending it AS the owned member: the test of the owned seat, above.)
#[test]
fn auth_multi_takes_no_approval_from_an_owner_or_an_owned_account_that_is_no_member() {
    let (first, owners, a) = (k1_key(128), k1_key(129), k1_key(130));
    let (mut chain, mut now) = multi_chain("auth-multi-owner-is-no-member", Vec::new());
    let mut nonce = 0u32;
    // its members: an account, and an account that another OWNS
    const OF_THE_OWNED: &str = "teamofowned";
    // its members: an account, and an account that OWNS another
    const OF_THE_OWNER: &str = "teamofowner";
    const OWNER: &str = "memberone";
    const OWNED: &str = "memberowned";
    const OTHER: &str = "memberthree";
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let by_k1 = k1;
    sig_account(&mut chain, &mut now, OWNER, &owners.spki);
    sig_account(&mut chain, &mut now, OTHER, &a.spki);
    let owned = by_itself(
        &mut chain,
        &mut now,
        action(
            OWNER,
            "auth-delg",
            "newAccount",
            psio::to_pssz(&(account(OWNED), account(OWNER), NewAccountMode::RequireNew)),
        ),
    );
    assert_eq!(owned, Ok(psio::to_pssz(&true)));
    let starts = [key_member(k1, &first.spki)];
    multi_team(&mut chain, &mut now, OF_THE_OWNED, &starts, 1);
    members_become(
        &mut chain,
        &mut now,
        &mut nonce,
        OF_THE_OWNED,
        &first,
        &[OTHER, OWNED],
        2,
    );
    multi_team(&mut chain, &mut now, OF_THE_OWNER, &starts, 1);
    members_become(
        &mut chain,
        &mut now,
        &mut nonce,
        OF_THE_OWNER,
        &first,
        &[OTHER, OWNER],
        2,
    );

    let propose = |at: &str| {
        action(
            OTHER,
            "auth-multi",
            "propose",
            psio::to_pssz(&(
                account(at),
                vec![asks_its_auth(at)],
                String::from("who is a member"),
                None::<u32>,
            )),
        )
    };
    let approve =
        |name: &str, id: u64| action(name, "auth-multi", "approve", psio::to_pssz(&(id,)));
    let mut seen = Vec::new();
    macro_rules! step {
        ($name:expr, $act:expr, $key:expr) => {
            let ran = run_naming(&mut chain, &mut now, &mut nonce, by_k1, $act, &[$key]);
            seen.push(($name, ran));
        };
    }
    step!(
        "a member proposes where the owned account is a member",
        propose(OF_THE_OWNED),
        &a
    );
    step!("its owner approves as itself", approve(OWNER, 1), &owners);
    let by_the_owner = proposal_row(&chain, 1);
    step!(
        "a member proposes where the owner is a member",
        propose(OF_THE_OWNER),
        &a
    );
    step!(
        "the account it owns approves as itself",
        approve(OWNED, 2),
        &owners
    );
    step!(
        "the owner asks transact to run that approval of the account it owns",
        run_as(OWNER, approve(OWNED, 2)),
        &owners
    );
    let by_the_owned = proposal_row(&chain, 2);
    // Each member gives its own
    step!(
        "the owned account approves where it is a member",
        approve(OWNED, 1),
        &owners
    );
    step!(
        "the owner approves where it is a member",
        approve(OWNER, 2),
        &owners
    );

    let no = || -> (Result<(), String>, Result<Vec<u8>, String>) {
        (Ok(()), Err(NOT_APPROVER.to_string()))
    };
    let yes =
        || -> (Result<(), String>, Result<Vec<u8>, String>) { (Ok(()), Ok(psio::to_pssz(&true))) };
    let meant = vec![
        (
            "a member proposes where the owned account is a member",
            (Ok(()), Ok(psio::to_pssz(&1u64))),
        ),
        ("its owner approves as itself", no()),
        (
            "a member proposes where the owner is a member",
            (Ok(()), Ok(psio::to_pssz(&2u64))),
        ),
        ("the account it owns approves as itself", no()),
        (
            "the owner asks transact to run that approval of the account it owns",
            no(),
        ),
        ("the owned account approves where it is a member", yes()),
        ("the owner approves where it is a member", yes()),
    ];
    assert_eq!(seen, meant);
    assert_eq!(seats_of(&by_the_owner), Some(vec![account(OTHER)]));
    assert_eq!(seats_of(&by_the_owned), Some(vec![account(OTHER)]));
}

/// A service that has `auth-multi` run the action it is called with, the
/// same method and arguments, AS ITSELF, and answers what that answered
fn asks_auth_multi_the_same(name: &str) -> Vec<u8> {
    asks_the_same_of(name, "auth-multi")
}

/// A service that has the service `asked` run the action it is called
/// with, the same method and arguments, AS ITSELF, and answers what that
/// answered
fn asks_the_same_of(name: &str, asked: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (memory (export "memory") 2)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64)
    (param $args i32) (param $size i32)
    (local $answer i64)
    (local.set $answer
      (call $call (i64.const {me}) (i64.const {asked}) (local.get $method)
        (local.get $args) (local.get $size) (i64.const 0)
        (i32.const 65536) (i32.const 32768)))
    (if (i64.lt_s (local.get $answer) (i64.const 0))
      (then
        (call $abort (i32.const 65536)
          (i32.wrap_i64 (i64.sub (i64.const -1) (local.get $answer))))))
    (call $setRetval (i32.const 65536) (i32.wrap_i64 (local.get $answer)))))"#,
        me = account(name).value as i64,
        asked = account(asked).value as i64,
    ))
    .unwrap()
}

// A SERVICE THAT CALLS `approve` IS TAKEN AS THAT SERVICE: the approval is
// the seat of the account that sent the action to this service, and that is
// the service whose code made the call, whoever called the service and
// whoever signed the transaction. A member that calls a service which is no
// member gives nothing by it; a service that is a member approves as
// itself, whoever asked it to.
#[test]
fn auth_multi_takes_a_services_approval_as_that_services_own() {
    let (first, a, b) = (k1_key(131), k1_key(132), k1_key(133));
    const TEAM: &str = "team";
    const ONE: &str = "memberone";
    const TWO: &str = "membertwo";
    const NOBODY: &str = "nomember";
    const IS_MEMBER: &str = "svc-member";
    const NO_MEMBER: &str = "svc-other";
    let (mut chain, mut now) = multi_chain(
        "auth-multi-a-service-approves",
        vec![
            (IS_MEMBER, 0, asks_auth_multi_the_same(IS_MEMBER)),
            (NO_MEMBER, 0, asks_auth_multi_the_same(NO_MEMBER)),
        ],
    );
    let mut nonce = 0u32;
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let by_k1 = k1;
    sig_account(&mut chain, &mut now, ONE, &a.spki);
    sig_account(&mut chain, &mut now, TWO, &b.spki);
    sig_account(&mut chain, &mut now, NOBODY, &first.spki);
    // THREE MEMBERS, ALL NEEDED: two accounts, and a service
    multi_team(
        &mut chain,
        &mut now,
        TEAM,
        &[key_member(k1, &first.spki)],
        1,
    );
    members_become(
        &mut chain,
        &mut now,
        &mut nonce,
        TEAM,
        &first,
        &[ONE, TWO, IS_MEMBER],
        3,
    );

    let propose = action(
        ONE,
        "auth-multi",
        "propose",
        psio::to_pssz(&(
            account(TEAM),
            vec![asks_its_auth(TEAM)],
            String::from("a service approves"),
            None::<u32>,
        )),
    );
    // `who` calls `service`, which sends `approve` as itself
    let through =
        |who: &str, service: &str| action(who, service, "approve", psio::to_pssz(&(1u64,)));
    let mut seen = Vec::new();
    macro_rules! step {
        ($name:expr, $act:expr, $key:expr) => {
            let ran = run_naming(&mut chain, &mut now, &mut nonce, by_k1, $act, &[$key]);
            seen.push(($name, ran));
        };
    }
    step!("the first member proposes", propose, &a);
    // A member that has not approved calls a service that is no member: the
    // call is the service's, and the service may not approve
    step!(
        "the second member calls a service that is no member",
        through(TWO, NO_MEMBER),
        &b
    );
    let by_no_member = proposal_row(&chain, 1);
    // Somebody who is no member calls the service that is one: the approval
    // is the service's seat
    step!(
        "somebody who is no member calls the service that is a member",
        through(NOBODY, IS_MEMBER),
        &first
    );
    let by_the_service = proposal_row(&chain, 1);
    // and it has given it: a member that calls it gives nothing more
    step!(
        "the second member calls the service that is a member",
        through(TWO, IS_MEMBER),
        &b
    );
    let again = proposal_row(&chain, 1);

    let meant = vec![
        (
            "the first member proposes",
            (Ok(()), Ok(psio::to_pssz(&1u64))),
        ),
        (
            "the second member calls a service that is no member",
            (Ok(()), Err(NOT_APPROVER.to_string())),
        ),
        (
            "somebody who is no member calls the service that is a member",
            (Ok(()), Ok(psio::to_pssz(&false))),
        ),
        (
            "the second member calls the service that is a member",
            (Ok(()), Err("already approved".to_string())),
        ),
    ];
    assert_eq!(seen, meant);
    let seats = |names: &[&str]| Some(names.iter().map(|name| account(name)).collect::<Vec<_>>());
    assert_eq!(seats_of(&by_no_member), seats(&[ONE]));
    assert_eq!(seats_of(&by_the_service), seats(&[ONE, IS_MEMBER]));
    assert_eq!(seats_of(&again), seats(&[ONE, IS_MEMBER]));
}

// THE APPROVALS OF ONE PROPOSAL ARE READ FOR NO OTHER: each proposal is
// approved by itself, though the account, the members and the actions are
// the same.
#[test]
fn auth_multi_reads_the_approvals_of_one_proposal_for_no_other() {
    let (first, a, b) = (k1_key(134), k1_key(135), k1_key(136));
    let (mut chain, mut now) = multi_chain("auth-multi-each-proposal-by-itself", Vec::new());
    let mut nonce = 0u32;
    const TEAM: &str = "team";
    const ONE: &str = "memberone";
    const TWO: &str = "membertwo";
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let by_k1 = k1;
    sig_account(&mut chain, &mut now, ONE, &a.spki);
    sig_account(&mut chain, &mut now, TWO, &b.spki);
    multi_team(
        &mut chain,
        &mut now,
        TEAM,
        &[key_member(k1, &first.spki)],
        1,
    );
    members_become(
        &mut chain,
        &mut now,
        &mut nonce,
        TEAM,
        &first,
        &[ONE, TWO],
        2,
    );

    let propose = || {
        action(
            ONE,
            "auth-multi",
            "propose",
            psio::to_pssz(&(
                account(TEAM),
                vec![asks_its_auth(TEAM)],
                String::from("the same twice"),
                None::<u32>,
            )),
        )
    };
    let approve =
        |name: &str, id: u64| action(name, "auth-multi", "approve", psio::to_pssz(&(id,)));
    let send =
        |name: &str, id: u64| action(name, "auth-multi", "sendPreApproved", psio::to_pssz(&(id,)));
    let mut seen = Vec::new();
    macro_rules! step {
        ($name:expr, $act:expr, $key:expr) => {
            let ran = run_naming(&mut chain, &mut now, &mut nonce, by_k1, $act, &[$key]);
            seen.push(($name, ran));
        };
    }
    step!("the first member proposes", propose(), &a);
    step!("the first member proposes the same again", propose(), &a);
    step!(
        "the second member approves the first proposal",
        approve(TWO, 1),
        &b
    );
    step!("a member sends the second proposal", send(TWO, 2), &b);
    let the_second = proposal_row(&chain, 2);
    step!("a member sends the first proposal", send(TWO, 1), &b);
    step!(
        "a member sends the second proposal once the first is sent",
        send(ONE, 2),
        &a
    );

    let one_of_two = || -> (Result<(), String>, Result<Vec<u8>, String>) {
        (
            Ok(()),
            Err("proposal is not approved: 1 of 2 approvals".to_string()),
        )
    };
    let meant = vec![
        (
            "the first member proposes",
            (Ok(()), Ok(psio::to_pssz(&1u64))),
        ),
        (
            "the first member proposes the same again",
            (Ok(()), Ok(psio::to_pssz(&2u64))),
        ),
        (
            "the second member approves the first proposal",
            (Ok(()), Ok(psio::to_pssz(&true))),
        ),
        ("a member sends the second proposal", one_of_two()),
        (
            "a member sends the first proposal",
            (Ok(()), Ok(Vec::new())),
        ),
        (
            "a member sends the second proposal once the first is sent",
            one_of_two(),
        ),
    ];
    assert_eq!(seen, meant);
    assert_eq!(seats_of(&the_second), Some(vec![account(ONE)]));
}

/// The accounts `names` become members of `team` BESIDE THE KEY IT STARTED
/// WITH (`first`, which stays a member): `needed` of them all for a send and
/// for a change of control. Answers what the record then holds: each member
/// as an account or as a key.
fn accounts_join_the_first_key(
    chain: &mut Chain,
    now: &mut i64,
    nonce: &mut u32,
    team: &str,
    first: &Key,
    names: &[&str],
    needed: u8,
) -> Option<(Vec<(Option<AccountNumber>, bool)>, u8, u8)> {
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let invites: Vec<MultiInvite> = names
        .iter()
        .map(|name| MultiInvite {
            person: account(name),
            level: 3,
            label: String::new(),
        })
        .collect();
    let invited = action(
        team,
        "auth-multi",
        "inviteMembers",
        psio::to_pssz(&(account(team), invites)),
    );
    assert_eq!(
        run_naming(chain, now, nonce, k1, invited, &[first]),
        (Ok(()), Ok(Vec::new()))
    );
    for name in names {
        let accepted = by_itself(
            chain,
            now,
            action(
                name,
                "auth-multi",
                "acceptInvite",
                psio::to_pssz(&(account(team),)),
            ),
        );
        assert_eq!(accepted, Ok(Vec::new()));
    }
    let mut members: Vec<MultiMember> = names.iter().map(|name| account_member(name)).collect();
    members.push(key_member(k1, &first.spki));
    assert_eq!(
        run_naming(
            chain,
            now,
            nonce,
            k1,
            set_record(team, &members, needed),
            &[first]
        ),
        (Ok(()), Ok(Vec::new()))
    );
    multi_record(chain, team).map(|record| {
        let seats = record
            .members
            .iter()
            .map(|m| (m.account, m.key.is_some()))
            .collect();
        (seats, record.needed, record.control)
    })
}

// A REJECTION A WALK FOUND IS FINAL ONLY WHERE A MEMBER REJECTED, AND ONE
// SEAT TAKEN AWAY LEAVES FEWER APPROVING SEATS THAN THE NUMBER ASKED: every
// approving seat of the record, ITS KEYS INCLUDED
// (doc/consensus/claims-build.md, 3.3).
// FAULT (before this change): `isRejectSys` weighed the rejecters against
// the approvers that are ACCOUNTS, and a record's keys count toward the
// number it needs. An account of one account and one key that needs two
// "rejected" with NOBODY rejecting, so the staged-transaction service
// staged nothing for it (its `propose` ends with "sender ... rejects the
// action"); and one account's rejection closed what another account and a
// key could still approve.
#[test]
fn auth_multi_takes_nobodys_rejection_for_none_and_counts_a_key_as_a_seat() {
    let first = k1_key(137);
    let (mut chain, mut now) = multi_chain("auth-multi-rejection-by-seat", Vec::new());
    let mut nonce = 0u32;
    // needs two: one account and one key
    const TEAM: &str = "team";
    // needs two: two accounts and one key
    const OF_KEYS: &str = "teamofkeys";
    // needs two of its three accounts
    const OF_THREE: &str = "teamofthree";
    const ONE: &str = "memberone";
    const TWO: &str = "membertwo";
    const THREE: &str = "memberthree";
    const ANYBODY: &str = "anybody";
    let k1 = genesis_hash(VERIFY_K1_WASM);
    for name in [ONE, TWO, THREE, ANYBODY] {
        plain_account(&mut chain, &mut now, name);
    }
    let starts = [key_member(k1, &first.spki)];
    let (an_account, a_key) = (|name: &str| (Some(account(name)), false), (None, true));
    multi_team(&mut chain, &mut now, TEAM, &starts, 1);
    assert_eq!(
        accounts_join_the_first_key(&mut chain, &mut now, &mut nonce, TEAM, &first, &[ONE], 2),
        Some((vec![an_account(ONE), a_key], 2, 2))
    );
    multi_team(&mut chain, &mut now, OF_KEYS, &starts, 1);
    let two = [ONE, TWO];
    assert_eq!(
        accounts_join_the_first_key(&mut chain, &mut now, &mut nonce, OF_KEYS, &first, &two, 2),
        Some((vec![an_account(ONE), an_account(TWO), a_key], 2, 2))
    );
    multi_team(&mut chain, &mut now, OF_THREE, &starts, 1);
    members_become(
        &mut chain,
        &mut now,
        &mut nonce,
        OF_THREE,
        &first,
        &[ONE, TWO, THREE],
        2,
    );

    // What the service answers when it is asked outright, as a walk asks it
    let mut seen = Vec::new();
    macro_rules! rejected {
        ($name:expr, $team:expr, $who:expr) => {
            let names: &[&str] = &$who;
            let who: Vec<AccountNumber> = names.iter().map(|name| account(name)).collect();
            let about = Some(psibase::ServiceMethod {
                service: account("accounts"),
                method: MethodNumber::from("getAuthOf"),
            });
            let asks = psio::to_pssz(&(account($team), who, about));
            let answer = by_itself(
                &mut chain,
                &mut now,
                action(ANYBODY, "auth-multi", "isRejectSys", asks),
            );
            eprintln!("{}: {:?}", $name, answer);
            seen.push(($name, answer));
        };
    }
    // NOBODY REJECTING CLOSES NOTHING, and neither does somebody who is no
    // member,
    rejected!(
        "nobody rejects for the team of one account and one key",
        TEAM,
        []
    );
    rejected!("somebody who is no member rejects for it", TEAM, [ANYBODY]);
    // its one account does: both seats are needed.
    rejected!("its account rejects for it", TEAM, [ONE]);
    // A KEY IS A SEAT: with one account gone, another account and the key
    // are the two that are needed.
    rejected!(
        "one account rejects for the team of two accounts and one key",
        OF_KEYS,
        [ONE]
    );
    // (and where the seats are all accounts, as it was)
    rejected!(
        "one member rejects for the team that needs two of three",
        OF_THREE,
        [ONE]
    );

    let says = |yes: bool| -> Result<Vec<u8>, String> { Ok(psio::to_pssz(&yes)) };
    let meant = vec![
        (
            "nobody rejects for the team of one account and one key",
            says(false),
        ),
        ("somebody who is no member rejects for it", says(false)),
        ("its account rejects for it", says(true)),
        (
            "one account rejects for the team of two accounts and one key",
            says(false),
        ),
        (
            "one member rejects for the team that needs two of three",
            says(false),
        ),
    ];
    assert_eq!(seen, meant);
}

/// [`members_become`], with a number of its own for a change of control
fn members_become_for(
    chain: &mut Chain,
    now: &mut i64,
    nonce: &mut u32,
    team: &str,
    first: &Key,
    names: &[&str],
    needed: u8,
    control: u8,
) -> Vec<MultiMember> {
    let k1 = genesis_hash(VERIFY_K1_WASM);
    let invites: Vec<MultiInvite> = names
        .iter()
        .map(|name| MultiInvite {
            person: account(name),
            level: 3,
            label: String::new(),
        })
        .collect();
    let invited = action(
        team,
        "auth-multi",
        "inviteMembers",
        psio::to_pssz(&(account(team), invites)),
    );
    assert_eq!(
        run_naming(chain, now, nonce, k1, invited, &[first]),
        (Ok(()), Ok(Vec::new()))
    );
    for name in names {
        let accepted = by_itself(
            chain,
            now,
            action(
                name,
                "auth-multi",
                "acceptInvite",
                psio::to_pssz(&(account(team),)),
            ),
        );
        assert_eq!(accepted, Ok(Vec::new()));
    }
    let members: Vec<MultiMember> = names.iter().map(|name| account_member(name)).collect();
    let record = action(
        team,
        "auth-multi",
        "setRecord",
        psio::to_pssz(&(
            account(team),
            members.clone(),
            needed,
            control,
            false,
            3600u32,
        )),
    );
    assert_eq!(
        run_naming(chain, now, nonce, k1, record, &[first]),
        (Ok(()), Ok(Vec::new()))
    );
    assert_eq!(
        multi_record(chain, team).map(|record| (record.members, record.needed, record.control)),
        Some((members.clone(), needed, control))
    );
    members
}

// THE ACCOUNT ITSELF AMONG THE REJECTERS IS FINAL, WHATEVER THE METHOD: a
// refusal needs no control rule. AND A QUESTION WITH NO METHOD NAMED ASKS
// ABOUT EVERY ACTION, the control actions among them: the number asked is
// the LARGER of the two, and the account's own word is not taken, as it is
// not for a control action (doc/consensus/claims-build.md, 3.3).
// FAULT (before this change): `isRejectSys` had no answer for the account
// itself, so where not every seat is needed nothing closed what is asked
// for the account, not even the account by a transaction or a proposal of
// its own. And with no method named both answers went by `needed` with the
// account's own word taken: one member of an account that needs one, and
// two for a change of control, stood behind "all actions".
#[test]
fn auth_multi_takes_the_accounts_own_rejection_and_asks_every_action_where_none_is_named() {
    let first = k1_key(138);
    let (mut chain, mut now) = multi_chain("auth-multi-own-word", Vec::new());
    let mut nonce = 0u32;
    // one of two for a send, both for a change of control
    const TEAM: &str = "team";
    // one of two, for a change of control too
    const OF_ONE: &str = "teamofone";
    // one of three for a send, all three for a change of control
    const OF_THREE: &str = "teamofthree";
    const ONE: &str = "memberone";
    const TWO: &str = "membertwo";
    const THREE: &str = "memberthree";
    const ANYBODY: &str = "anybody";
    let k1 = genesis_hash(VERIFY_K1_WASM);
    for name in [ONE, TWO, THREE, ANYBODY] {
        plain_account(&mut chain, &mut now, name);
    }
    let starts = [key_member(k1, &first.spki)];
    multi_team(&mut chain, &mut now, TEAM, &starts, 1);
    members_become_for(
        &mut chain,
        &mut now,
        &mut nonce,
        TEAM,
        &first,
        &[ONE, TWO],
        1,
        2,
    );
    multi_team(&mut chain, &mut now, OF_ONE, &starts, 1);
    members_become_for(
        &mut chain,
        &mut now,
        &mut nonce,
        OF_ONE,
        &first,
        &[ONE, TWO],
        1,
        1,
    );
    multi_team(&mut chain, &mut now, OF_THREE, &starts, 1);
    let three = [ONE, TWO, THREE];
    members_become_for(
        &mut chain, &mut now, &mut nonce, OF_THREE, &first, &three, 1, 3,
    );

    let about = |method: &str| {
        Some(psibase::ServiceMethod {
            service: account("accounts"),
            method: MethodNumber::from(method),
        })
    };
    let a_send = || about("getAuthOf");
    let a_change_of_control = || about("setAuthServ");
    // What the service answers when it is asked outright
    let mut seen = Vec::new();
    macro_rules! asked {
        ($name:expr, $question:expr, $team:expr, $who:expr, $about:expr) => {
            let names: &[&str] = &$who;
            let who: Vec<AccountNumber> = names.iter().map(|name| account(name)).collect();
            let about: Option<psibase::ServiceMethod> = $about;
            let asks = psio::to_pssz(&(account($team), who, about));
            let answer = by_itself(
                &mut chain,
                &mut now,
                action(ANYBODY, "auth-multi", $question, asks),
            );
            eprintln!("{}: {:?}", $name, answer);
            seen.push(($name, answer));
        };
    }
    // THE ACCOUNT'S OWN REJECTION, where one of two is needed:
    asked!(
        "the team rejects for itself, an ordinary action",
        "isRejectSys",
        TEAM,
        [TEAM],
        a_send()
    );
    asked!(
        "the team rejects for itself, a change of control",
        "isRejectSys",
        TEAM,
        [TEAM],
        a_change_of_control()
    );
    asked!(
        "the team rejects for itself, no method named",
        "isRejectSys",
        TEAM,
        [TEAM],
        None
    );
    // (and nobody else's word is the account's)
    asked!(
        "somebody who is no member rejects for the team",
        "isRejectSys",
        TEAM,
        [ANYBODY],
        a_send()
    );
    asked!(
        "one member rejects for the team, where one of two is needed",
        "isRejectSys",
        TEAM,
        [ONE],
        a_send()
    );
    // NO METHOD NAMED: every action, so the larger number,
    asked!(
        "one member stands behind the team, an ordinary action",
        "isAuthSys",
        TEAM,
        [ONE],
        a_send()
    );
    asked!(
        "one member stands behind the team, no method named",
        "isAuthSys",
        TEAM,
        [ONE],
        None
    );
    // which one member meets where a change of control needs one too;
    asked!(
        "one member stands behind the team that needs one for control too, no method named",
        "isAuthSys",
        OF_ONE,
        [ONE],
        None
    );
    // and the account's own word is not taken for it.
    asked!(
        "the team stands behind itself, an ordinary action",
        "isAuthSys",
        TEAM,
        [TEAM],
        a_send()
    );
    asked!(
        "the team stands behind itself, no method named",
        "isAuthSys",
        TEAM,
        [TEAM],
        None
    );
    asked!(
        "the team that needs one for control too stands behind itself, no method named",
        "isAuthSys",
        OF_ONE,
        [OF_ONE],
        None
    );
    // A rejection is weighed against the same number.
    asked!(
        "one of three rejects where control needs all three, an ordinary action",
        "isRejectSys",
        OF_THREE,
        [ONE],
        a_send()
    );
    asked!(
        "one of three rejects where control needs all three, no method named",
        "isRejectSys",
        OF_THREE,
        [ONE],
        None
    );

    let says = |yes: bool| -> Result<Vec<u8>, String> { Ok(psio::to_pssz(&yes)) };
    let meant = vec![
        (
            "the team rejects for itself, an ordinary action",
            says(true),
        ),
        (
            "the team rejects for itself, a change of control",
            says(true),
        ),
        ("the team rejects for itself, no method named", says(true)),
        (
            "somebody who is no member rejects for the team",
            says(false),
        ),
        (
            "one member rejects for the team, where one of two is needed",
            says(false),
        ),
        (
            "one member stands behind the team, an ordinary action",
            says(true),
        ),
        (
            "one member stands behind the team, no method named",
            says(false),
        ),
        (
            "one member stands behind the team that needs one for control too, no method named",
            says(true),
        ),
        (
            "the team stands behind itself, an ordinary action",
            says(true),
        ),
        (
            "the team stands behind itself, no method named",
            says(false),
        ),
        (
            "the team that needs one for control too stands behind itself, no method named",
            says(false),
        ),
        (
            "one of three rejects where control needs all three, an ordinary action",
            says(false),
        ),
        (
            "one of three rejects where control needs all three, no method named",
            says(true),
        ),
    ];
    assert_eq!(seen, meant);
}

// ---------------------------------------------------------------------
// WHAT BOUNDS THE RUN OF A PUSHED TRANSACTION ON A NODE THAT PRODUCES.
// The chain is the one above, with the built `transact` and `cpu-limit`,
// and the node has a watchdog as a running node has.
//
// THE RULE (gofractally/psibase#3471). A producer gives the run of a
// pushed transaction no limit of its own (`BlockContext::push_transaction`,
// `ForkDb::push_transaction`: the time limit there is for the proofs).
// The one limit is the one a service arms with the host call
// `setMaxCpuTime`, which a privileged service may make.
//
// `transact` ARMS A DEFAULT RUN LIMIT for every transaction whose
// authority it checks, before that check, with or without a billing
// service: it makes the host call itself, with the value of a row of its
// own, 200 ms where the row is absent. It calls no service for it, so
// nothing of it is in a trace and nothing of it is recorded in a block. A
// BILLING SERVICE that `transact`'s row names may then set another limit
// for that transaction: `transact` starts the transaction with it
// (`startTransaction`), and ITS ANSWER IS THE TRANSACTION'S FIRST LIMITS,
// a limit where billing is enabled and none where it is not; `transact`
// makes the host call again only for a limit. THE LIMIT SET LAST HOLDS,
// longer or shorter than the one before it (`Watchdog::set_limit`, and its
// own tests of a limit raised and lowered in flight). While the
// transaction's actions run the service may set another
// (`transact::setTransactionLimits`: the tests of the call back, above).
// (`cpu-limit` sets no limit: the action it had for it, `setCpuLimit`, is
// gone, and nobody moves a limit through it. Its test is the last but one
// of this file.)
//
// NOT ARMED: the transactions of a chain's first block (its boot, where an
// install may be long) and the node's own transaction at the start of a
// block. The run of a transaction counts no gas, and the end of the
// block's time ends no run. The limit acts only where a block is being
// produced and is no rule of blocks: a node that applies a block applies
// none.
//
// BEFORE THIS the one limit was the billing service's. On a chain with no
// billing service, and with the billing service there and billing not
// enabled, nothing ended a run that never ends
// (gofractally/psibase#3401, which was seen on these chains).
//
// HOW THESE TESTS SEE A LIMIT. WHAT WAS ARMED IS READ FROM THE NODE: the
// block context keeps what the last host call gave
// (`BlockContext::armed_run_limit`), and a test takes it after a run. No
// test here measures how long a run took before it was cut. Where a run
// is to be cut it never ends; where one is not to be cut it has by then
// run ten times the limit that would have cut it.
//
// THE BILLING SERVICE is not among the built services of these tests.
// What stands for it does the one thing of it that reaches a run's limit,
// as its `startTransaction` does it: it answers with a limit or with
// none. Everything else `transact` tells it, it takes and does nothing
// with. (The billing service gives none until its `enable_billing` has
// run: before its `init_billing` there is no billing configuration, and
// that writes one that is not enabled.)
//
// A RUN THAT NEVER ENDS CANNOT BE STOPPED FROM INSIDE ITS PROCESS by
// anything but the node. So each run here is made in a process of its
// own, which a test starts and which is ended from outside the run: by a
// thread of its own that is not the run's, `HARD_LIMIT` after the
// transaction was pushed; by the test, which kills it; and by itself at
// `PROCESS_LIFE`, whoever is still there. A run that nothing cuts is so a
// failed assertion with words, a few seconds on, and never a test that
// hangs.

/// The limit `transact` arms where its row is absent: the starting value
/// in its code.
const DEFAULT_RUN_LIMIT: std::time::Duration = std::time::Duration::from_millis(200);
/// The least the row may be set to.
const LEAST_RUN_LIMIT: std::time::Duration = std::time::Duration::from_millis(50);
/// The limit what stands for the billing service sets, where it sets one:
/// another than the default, and longer.
const ARMED: std::time::Duration = std::time::Duration::from_millis(500);
/// Another again, shorter than the default and than the least of it. (For
/// chains on which nothing cuts.)
const SHORTER: std::time::Duration = std::time::Duration::from_millis(20);
/// A limit no run of these tests comes near.
const AN_HOUR: std::time::Duration = std::time::Duration::from_secs(3600);
/// THE HARD LIMIT, from outside the run: a run that nothing of the node
/// has ended this long after its transaction was pushed is ended with its
/// process. Ten times the longest limit a run here is cut at.
const HARD_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);
/// How long the process of a run lives at the most, the boot of its
/// chain included.
const PROCESS_LIFE: std::time::Duration = std::time::Duration::from_secs(60);
/// What tells the process which run to make: the billing, and the loop.
const WHICH_RUN: &str = "PSINODE_TEST_RUN_THAT_NEVER_ENDS";
/// The line in which the process says what became of the run begins so.
const REPORT: &str = "RUN-THAT-NEVER-ENDS";
const THE_PROCESS: &str = "the_process_of_one_run_under_the_hard_limit";

/// The loops: wasm and nothing else, and one that calls a cheap host
/// function each time round.
const LOOPS: [(&str, &str); 2] = [
    ("a loop of wasm alone", ""),
    (
        "a loop that calls a host function",
        "(call $setRetval (i32.const 0) (i32.const 0))",
    ),
];

/// A service whose action never ends: a loop, with `body` in it.
fn loops_for_ever(body: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (loop $again {body} (br $again))))"#
    ))
    .unwrap()
}

/// What stands for the billing service: it answers `startTransaction`
/// (and every other call, whose answer nobody reads) with a record of
/// limits that names `limit`, as the billing service does where billing
/// is enabled, or names none, as it does where it is not: the one byte
/// `00`. (It does not turn itself on: no billing service can. The account
/// `transact` names it, see `setBillingService`.)
///
/// It stands at any account.
fn stands_for_billing(limit: Option<std::time::Duration>) -> Vec<u8> {
    let data =
        |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!("\\{byte:02x}")).collect() };
    let limits = psio::to_pssz(&TransactionLimits {
        runNs: limit.map(|limit| limit.as_nanos() as u64),
    });
    assert!(limits.len() <= 64);
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "{limits}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $setRetval (i32.const 0) (i32.const {size}))))"#,
        limits = data(&limits),
        size = limits.len(),
    ))
    .unwrap()
}

/// What stands for a billing service that asks `cpu-limit` for a limit,
/// as the billing service of the package set did while `cpu-limit` had
/// the action: called `ask`, it calls the built `cpu-limit` in the run
/// mode `rpc` (the value 1 of `call`'s flags), `setCpuLimit` with `limit`
/// or with none. A call of it that is refused ends it in a trap. It
/// answers every call with the one byte `00`, as [`takes_every_call`]
/// does.
///
/// It stands at any account, and calls as the account it stands at.
fn asks_cpu_limit(limit: Option<std::time::Duration>) -> Vec<u8> {
    let data =
        |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!("\\{byte:02x}")).collect() };
    let number = |method: &str| MethodNumber::from(method).value as i64;
    let limit = psio::to_pssz(&(limit.map(|limit| limit.as_nanos() as u64),));
    assert!(limit.len() <= 64);
    wat::parse_str(format!(
        r#"(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "{limit_bytes}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64) (param $me i64) (param $method i64) (param i32 i32)
    (if (i64.eq (local.get $method) (i64.const {ask}))
      (then
        (if (i64.lt_s
              (call $call (local.get $me) (i64.const {cpu_limit}) (i64.const {set_cpu_limit})
                (i32.const 0) (i32.const {limit_size}) (i64.const 1)
                (i32.const 512) (i32.const 256))
              (i64.const 0))
          (then (unreachable)))))
    (call $setRetval (i32.const 900) (i32.const 1))))"#,
        limit_bytes = data(&limit),
        limit_size = limit.len(),
        ask = number("ask"),
        cpu_limit = account("cpu-limit").value as i64,
        set_cpu_limit = number("setCpuLimit"),
    ))
    .unwrap()
}

/// The answer of every `startTransaction` a transaction's trace holds, in
/// the order the calls were made: which service answered, and the limit
/// its answer names (nanoseconds), or none.
fn limits_answered(trace: &psibase::TransactionTrace) -> Vec<(AccountNumber, Option<u64>)> {
    fn within(trace: &psibase::ActionTrace, out: &mut Vec<(AccountNumber, Option<u64>)>) {
        if trace.action.sender == psibase::TRANSACTION_SERVICE
            && trace.action.method == MethodNumber::from("startTransaction")
        {
            let limits: TransactionLimits =
                psio::from_pssz(&trace.raw_retval[..]).expect("the limits of the answer");
            out.push((trace.action.service, limits.runNs));
        }
        for inner in &trace.inner_traces {
            if let psibase::InnerTraceEnum::ActionTrace(inner) = &inner.inner {
                within(inner, out);
            }
        }
    }
    let mut out = Vec::new();
    for trace in &trace.action_traces {
        within(trace, &mut out);
    }
    out
}

/// The limit in nanoseconds, as the records and the actions take it.
fn nanoseconds(limit: std::time::Duration) -> u64 {
    limit.as_nanos() as u64
}

/// WHAT THE RUN MADE LAST UNDER THIS BLOCK ARMED for itself, taken: the
/// limit the last host call `setMaxCpuTime` gave, or none where the run
/// made no such call. The node keeps it whether or not it cuts.
fn armed(bc: &BlockContext) -> Option<std::time::Duration> {
    bc.armed_run_limit.take()
}

/// THE PROCESS OF ONE RUN. Started by [`pushed_on_a_producing_node`], which
/// says which run in [`WHICH_RUN`]; started by anything else it does
/// nothing. It boots the chain, and in one block pushes an ordinary
/// transaction, then the transaction whose action never ends, then an
/// ordinary one again, and says in one line what became of the second.
#[test]
#[ignore = "no test by itself: the process that the tests of a run that never ends start"]
fn the_process_of_one_run_under_the_hard_limit() {
    use std::io::Write;
    let Ok(which) = std::env::var(WHICH_RUN) else {
        return;
    };
    // This process ends, whatever becomes of the run in it and of the
    // test that started it.
    std::thread::spawn(|| {
        std::thread::sleep(PROCESS_LIFE);
        std::process::abort();
    });
    let (billing, body) = which.split_once('/').expect("the billing, and the loop");
    let (_, body) = LOOPS[body.parse::<usize>().unwrap()];
    let mut more = vec![("loops", 0, loops_for_ever(body))];
    // (at `biller`: no name makes a billing service, the row does)
    match billing {
        "none" => {}
        "not-enabled" => more.push(("biller", 0, stands_for_billing(None))),
        "enabled" => more.push(("biller", 0, stands_for_billing(Some(ARMED)))),
        other => panic!("no such billing: {other}"),
    }
    let mut chain = entries_chain("never-ends", more);
    // As a running node has it: a run of this node can be cut.
    *chain.system_context.watchdog_manager.borrow_mut() = Some(std::sync::Arc::new(
        psinode_native::watchdog::WatchdogManager::new(),
    ));
    let alice_asks = || {
        action(
            "alice",
            "accounts",
            "getAuthOf",
            psio::to_pssz(&(account("alice"),)),
        )
    };
    if billing != "none" {
        // `transact` is told which service bills, in a block before, by
        // the account `transact` itself
        assert_eq!(
            chain.call_started(
                "transact",
                "transact",
                "setBillingService",
                billing_of(Some("biller"))
            ),
            Ok(Vec::new())
        );
    }
    assert_eq!(
        billing_service(&mut chain),
        (billing != "none").then(|| account("biller"))
    );

    let bc = chain.block();
    bc.call_start_block().unwrap();
    // An ordinary transaction first: what its run armed, in nanoseconds
    // (0: nothing)
    assert_eq!(armed(&bc), None, "the start of the block");
    let (_, result) =
        bc.push_transaction(signed(tapos_of(&chain, 5), vec![alice_asks()]), true, true);
    result.map_err(|e| e.what()).unwrap();
    let asked = armed(&bc).map_or(0, nanoseconds);
    // (two: the node's own transaction at the start of the block,
    // `startBlock`, and that one)
    let before = bc.current.borrow().transactions.len();

    // THE TRANSACTION WHOSE ACTION NEVER ENDS, and the hard limit from
    // outside its run
    let never = signed(
        tapos_of(&chain, 5),
        vec![action("alice", "loops", "run", Vec::new())],
    );
    let (ended, wait) = std::sync::mpsc::channel::<()>();
    let begun = std::time::Instant::now();
    let outside = std::thread::spawn(move || {
        if wait.recv_timeout(HARD_LIMIT) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            println!(
                "\n{REPORT}\tstill-running\t{}\t{asked}",
                begun.elapsed().as_millis()
            );
            let _ = std::io::stdout().flush();
            std::process::exit(0);
        }
    });
    let (trace, result) = bc.push_transaction(never, true, true);
    let after = begun.elapsed();
    ended.send(()).unwrap();
    outside.join().unwrap();

    // The node ended it (or it ended, which a loop does not)
    let one_line = |text: String| text.replace(['\n', '\t'], " ");
    let error = one_line(result.err().map_or("-".to_string(), |e| e.what()));
    let cause = trace
        .cause
        .map_or("-".to_string(), |cause| cause.to_string());
    let in_block = bc.current.borrow().transactions.len();
    // What the block is after it: an ordinary transaction more
    let next = one_line(
        push(&bc, tapos_of(&chain, 6), vec![alice_asks()])
            .err()
            .unwrap_or("ok".to_string()),
    );
    let at_the_end = bc.current.borrow().transactions.len();
    chain.finish(bc);
    println!(
        "\n{REPORT}\tended\t{}\t{asked}\t{cause}\t{before}\t{in_block}\t{at_the_end}\t{next}\t{error}",
        after.as_millis()
    );
    let _ = std::io::stdout().flush();
}

/// What became of a transaction whose action never ends.
#[derive(Debug)]
enum Became {
    /// The node ended its run.
    Cut {
        /// How long after the transaction was pushed
        after: std::time::Duration,
        error: String,
        cause: Option<u8>,
        /// How many transactions the block held before it was pushed
        before: usize,
        /// How many when its run was ended
        in_block: usize,
        /// How many when the block was finished (one more was pushed
        /// after it)
        at_the_end: usize,
        /// What the one pushed after it came to
        next: String,
    },
    /// Nothing of the node had ended its run when the hard limit passed,
    /// this long after the transaction was pushed: it was ended with its
    /// process, from outside.
    StillRunning { after: std::time::Duration },
}

/// A transaction whose action never ends, pushed on a node that
/// produces, in a process of its own
/// ([`the_process_of_one_run_under_the_hard_limit`]). `billing`: "none"
/// (the chain has no billing service), "not-enabled" or "enabled".
/// `body`: which of [`LOOPS`]. What became of it, and what the run of an
/// ordinary transaction of the same block armed before it.
fn pushed_on_a_producing_node(billing: &str, body: usize) -> (Became, Option<std::time::Duration>) {
    let answer = in_a_process_of_its_own(billing, body);
    println!(
        "billing {billing}, {}: armed {:?}, {:?}",
        LOOPS[body].0, answer.1, answer.0
    );
    answer
}

/// Each of [`LOOPS`] in turn, all of them run and said before anything is
/// asserted of one.
fn each_loop_pushed(billing: &str) -> Vec<(&'static str, Became, Option<std::time::Duration>)> {
    let runs: Vec<_> = (0..LOOPS.len())
        .map(|body| pushed_on_a_producing_node(billing, body))
        .collect();
    LOOPS
        .iter()
        .zip(runs)
        .map(|((named, _), (became, asked))| (*named, became, asked))
        .collect()
}

/// [`pushed_on_a_producing_node`]: the process started, ended where it
/// does not end by itself, and what it said read.
fn in_a_process_of_its_own(billing: &str, body: usize) -> (Became, Option<std::time::Duration>) {
    use std::io::Read;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    let mut process = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", THE_PROCESS, "--ignored", "--nocapture"])
        .env(WHICH_RUN, format!("{billing}/{body}"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let id = process.id();
    // What it says, as it says it
    let read = |mut pipe: Box<dyn Read + Send>| {
        let said = Arc::new(Mutex::new(Vec::new()));
        let filled = said.clone();
        std::thread::spawn(move || {
            let mut bytes = [0u8; 4096];
            while let Ok(count @ 1..) = pipe.read(&mut bytes) {
                filled.lock().unwrap().extend_from_slice(&bytes[..count]);
            }
        });
        move || String::from_utf8_lossy(&said.lock().unwrap()).into_owned()
    };
    let said = read(Box::new(process.stdout.take().unwrap()));
    let errors = read(Box::new(process.stderr.take().unwrap()));
    let report = || -> Option<String> {
        let said = said();
        let line = said.lines().find(|line| line.starts_with(REPORT))?;
        Some(line.to_string())
    };
    // It ends by itself: when the run was cut, at the hard limit, or at
    // the end of its life. Where it does not, it is killed: at the end of
    // its life, or two seconds after it has said what it has to say.
    let begun = Instant::now();
    let mut reported = None;
    while process.try_wait().unwrap().is_none() {
        if reported.is_none() && report().is_some() {
            reported = Some(Instant::now());
        }
        let late = begun.elapsed() > PROCESS_LIFE + Duration::from_secs(5)
            || reported.is_some_and(|at: Instant| at.elapsed() > Duration::from_secs(2));
        if late {
            let _ = process.kill();
            let _ = process.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // (the last of what it said)
    std::thread::sleep(Duration::from_millis(100));
    // What a process that was ended with its run still going left
    // behind: the folder of its chain
    let left = format!("psinode-native-test-{id}-");
    let left_behind = || -> Vec<std::path::PathBuf> {
        std::fs::read_dir(std::env::temp_dir())
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(&left))
            .map(|entry| entry.path())
            .collect()
    };
    for folder in left_behind() {
        let _ = std::fs::remove_dir_all(folder);
    }
    assert_eq!(left_behind(), Vec::<std::path::PathBuf>::new());
    let Some(report) = report() else {
        panic!(
            "the process of the run did not say what became of it:\n{}\n{}",
            said(),
            errors()
        );
    };
    let fields: Vec<&str> = report.split('\t').collect();
    let after = Duration::from_millis(fields[2].parse().unwrap());
    let asked = match fields[3].parse().unwrap() {
        0 => None,
        armed => Some(Duration::from_nanos(armed)),
    };
    let became = match fields[1] {
        "still-running" => Became::StillRunning { after },
        "ended" => Became::Cut {
            after,
            cause: fields[4].parse().ok(),
            before: fields[5].parse().unwrap(),
            in_block: fields[6].parse().unwrap(),
            at_the_end: fields[7].parse().unwrap(),
            next: fields[8].to_string(),
            error: fields[9..].join("\t"),
        },
        other => panic!("{other}: {report}"),
    };
    (became, asked)
}

/// What a run that was cut is: ended by the node's watchdog, with the
/// node's words and cause, under the hard limit. The transaction is not
/// in the block, and the block goes on: what it held before is there, and
/// one transaction pushed after it is applied.
fn cut_and_the_block_goes_on(became: &Became, named: &str) {
    let (after, error, cause, before, in_block, at_the_end, next) = match became {
        Became::Cut {
            after,
            error,
            cause,
            before,
            in_block,
            at_the_end,
            next,
        } => (after, error, cause, before, in_block, at_the_end, next),
        Became::StillRunning { after } => panic!(
            "{named}: THE NODE DID NOT END THE RUN of a transaction whose action never ends. \
             It was still running {} ms after the transaction was pushed, when its process \
             was ended from outside. Nothing of the node bounds it.",
            after.as_millis()
        ),
    };
    assert!(*after < HARD_LIMIT, "{named}: {became:?}");
    assert_eq!(
        (error.as_str(), *cause),
        ("transaction timed out", Some(1)),
        "{named}"
    );
    assert_eq!(
        (*before, *in_block, *at_the_end, next.as_str()),
        (2, 2, 3, "ok"),
        "{named}"
    );
}

/// A CHAIN WITH NO BILLING SERVICE: `transact` has no row that names
/// one and starts no transaction with anybody, and the run of every transaction
/// is armed with the default, by `transact`. The run of a transaction
/// whose action never ends is ended by the node, with the node's words
/// and cause; the transaction is not in the block, and the block goes on.
/// With either loop.
///
/// THIS IS THE TEST OF gofractally/psibase#3471. Before the default,
/// with either loop, nothing was armed and the transaction was still
/// running when the hard limit passed, and its process was ended from
/// outside (gofractally/psibase#3401).
#[test]
fn a_pushed_transaction_that_never_ends_is_cut_on_a_chain_with_no_billing_service() {
    for (named, became, armed) in each_loop_pushed("none") {
        assert_eq!(armed, Some(DEFAULT_RUN_LIMIT), "{named}");
        cut_and_the_block_goes_on(&became, named);
    }
}

/// THE BILLING SERVICE IS THERE AND BILLING IS NOT ENABLED: `transact`
/// is told that it bills, and the billing service gives no limit. The
/// default holds: it is what the run of every transaction is armed with,
/// and the run of a transaction whose action never ends is ended by the
/// node. With either loop.
///
/// Before the default, with either loop, the transaction was still
/// running when the hard limit passed (gofractally/psibase#3401).
#[test]
fn a_pushed_transaction_that_never_ends_is_cut_where_billing_is_not_enabled() {
    for (named, became, armed) in each_loop_pushed("not-enabled") {
        assert_eq!(armed, Some(DEFAULT_RUN_LIMIT), "{named}");
        cut_and_the_block_goes_on(&became, named);
    }
}

/// A BILLING SERVICE SETS ANOTHER LIMIT, AND THAT ONE HOLDS: the billing
/// is there, `transact` is told that it bills, and the limit the run of
/// every transaction is left with is the billing service's, which it
/// answered after `transact` armed the default. The transaction whose action never
/// ends is ended by the node, with the node's words and cause; it is not
/// in the block, and the block goes on. With either loop.
/// (A limit shorter than the default is among the chains of
/// `transact_arms_the_default_run_limit_and_a_billing_service_sets_another_after_it`,
/// where nothing cuts: under one, a busy machine would cut the ordinary
/// transactions of this test too.)
/// FAULTS this fails from: the default armed after the billing service's
/// limit, or in its place; a limit of the billing service refused.
#[test]
fn a_pushed_transaction_that_never_ends_is_cut_at_the_limit_billing_armed() {
    for (named, became, armed) in each_loop_pushed("enabled") {
        assert_eq!(armed, Some(ARMED), "{named}");
        cut_and_the_block_goes_on(&became, named);
    }
}

/// A chain as [`chain_with_billers`] makes it, and what its boot's own
/// transaction (the one of its first block that ends the boot) armed.
fn chain_and_what_its_boot_armed(
    name: &str,
    more: Vec<(&str, u64, Vec<u8>)>,
    billing: Option<&str>,
) -> (Chain, Option<std::time::Duration>) {
    let seen = std::cell::Cell::new(None);
    let chain = Chain::with_services(name, transact_wasm(), true, more, |bc| {
        let boot = Tapos {
            expiration: TimePointSec::from_ticks(3),
            ..Default::default()
        };
        let mut actions = vec![
            action("accounts", "accounts", "init", Vec::new()),
            action(
                "accounts",
                "accounts",
                "newAccount",
                psio::to_pssz(&(
                    account("alice"),
                    account("auth-any"),
                    NewAccountMode::RequireNew,
                )),
            ),
        ];
        if billing.is_some() {
            actions.push(action(
                "transact",
                "transact",
                "setBillingService",
                billing_of(billing),
            ));
        }
        actions.push(action("transact", "transact", "finishBoot", Vec::new()));
        assert_eq!(armed(bc), None, "before the boot's transaction");
        push(bc, boot, actions).expect("the boot");
        seen.set(Some(armed(bc)));
    });
    (chain, seen.get().expect("the boot ran"))
}

/// One block of `chain`: what its start (`startBlock`) armed, and what one
/// transaction of alice's in it armed, which is applied, with that
/// transaction's trace.
fn armed_in_a_block(
    chain: &mut Chain,
) -> (
    Option<std::time::Duration>,
    Option<std::time::Duration>,
    psibase::TransactionTrace,
) {
    let bc = chain.block();
    assert_eq!(armed(&bc), None, "a block that has run nothing");
    bc.call_start_block().unwrap();
    let start = armed(&bc);
    let asks = action(
        "alice",
        "accounts",
        "getAuthOf",
        psio::to_pssz(&(account("alice"),)),
    );
    let (trace, result) = bc.push_transaction(signed(tapos_of(chain, 5), vec![asks]), true, true);
    result
        .map_err(|e| e.what())
        .expect("the transaction is applied");
    let transaction = armed(&bc);
    chain.finish(bc);
    (start, transaction, trace)
}

// WHAT IS ARMED, AND WHOSE LIMIT IS THE LAST. For an ordinary transaction
// `transact` arms the default, 200 ms where it has no row, and asks no
// service for it: its trace holds no call of `cpu-limit`. A billing
// service that is set is started with the transaction after that, once,
// and answers its own limit or none; where its answer names a limit, that
// one is what the run is left with, a longer one and a shorter one alike,
// and where it names none the default stays. No service is called to set
// a limit: `cpu-limit` is asked the time of the run, at the end, and
// nothing else. Nothing is armed for a transaction of the first block, nor
// for the node's own transaction at a block's start.
// FAULTS this fails from: no default without a billing service (the fault
// of gofractally/psibase#3471); the default armed after the billing
// service's limit, which it would then replace; the answer not applied; a
// limit armed for the boot or for the block's start; another starting
// value than 200 ms; a limit asked of `cpu-limit`, whose answer every
// block would record.
#[test]
fn transact_arms_the_default_run_limit_and_a_billing_service_sets_another_after_it() {
    // No billing service
    let (mut chain, boot) = chain_and_what_its_boot_armed("run-limit-none", Vec::new(), None);
    assert_eq!(boot, None, "the first block");
    let (start, transaction, trace) = armed_in_a_block(&mut chain);
    assert_eq!(start, None, "the start of a block");
    assert_eq!(transaction, Some(DEFAULT_RUN_LIMIT));
    assert_eq!(limits_answered(&trace), Vec::new());
    assert_eq!(calls_of(&trace, "cpu-limit"), Vec::new());

    // A billing service that sets a longer limit, one that sets a shorter
    // one, and one that gives none
    for (name, limit) in [
        ("run-limit-longer", Some(ARMED)),
        ("run-limit-shorter", Some(SHORTER)),
        ("run-limit-not-set", None),
    ] {
        let more = vec![("biller", 0, stands_for_billing(limit))];
        let (mut chain, boot) = chain_and_what_its_boot_armed(name, more, Some("biller"));
        assert_eq!(boot, None, "{name}: the first block");
        let (start, transaction, trace) = armed_in_a_block(&mut chain);
        assert_eq!(start, None, "{name}: the start of a block");
        assert_eq!(
            transaction,
            Some(limit.unwrap_or(DEFAULT_RUN_LIMIT)),
            "{name}"
        );
        assert_eq!(
            limits_answered(&trace),
            vec![(account("biller"), limit.map(nanoseconds))],
            "{name}"
        );
        assert_eq!(
            calls_of(&trace, "cpu-limit"),
            methods(&["getCpuTime"]),
            "{name}: the clock, and no limit"
        );
    }
}

/// The arguments of `setRunLimit`.
fn run_limit_of(limit: std::time::Duration) -> Vec<u8> {
    psio::to_pssz(&(nanoseconds(limit),))
}

/// What `getRunLimit` answers, in a block of its own.
fn run_limit(chain: &mut Chain) -> u64 {
    let answer = chain
        .call_started("alice", "transact", "getRunLimit", Vec::new())
        .expect("getRunLimit answers");
    psio::from_pssz(&answer).unwrap()
}

/// What stands at the place of Transact's row of the default run limit
/// (the one row of its table 7), if anything does.
fn run_limit_row(chain: &Chain) -> Option<Vec<u8>> {
    let bc = chain.block();
    bc.db
        .kv_get_raw(
            DbId::Service,
            &psio::to_key(&(psibase::TRANSACTION_SERVICE, 7u16, 0u8)),
        )
        .unwrap()
        .map(|row| row.to_vec())
}

// THE DEFAULT IS A ROW OF TRANSACT'S OWN, WHICH THE ACCOUNT `transact`
// ALONE SETS. With no row the reading action answers the starting value
// of the code, 200 ms. `setRunLimit` is taken from `transact` and refused
// every other sender, the billing service among them; a limit under the
// least, 50 ms, is refused whoever sends it (a chain whose default cuts
// every transaction could not set it again). What is set is what the
// reading action answers and what the next transaction is armed with.
// FAULTS this fails from: no row and no action; the action taken from the
// billing service or from anybody; a limit of 0 taken; the row written and
// the starting value still armed.
#[test]
fn the_default_run_limit_is_a_row_that_the_account_transact_alone_sets() {
    let more = vec![("biller", 0, takes_every_call())];
    let mut chain = chain_with_billers("run-limit-row", more, Some("biller"));
    assert_eq!(run_limit_row(&chain), None);
    assert_eq!(run_limit(&mut chain), nanoseconds(DEFAULT_RUN_LIMIT));

    let longer = std::time::Duration::from_millis(350);
    for sender in ["alice", "biller", "accounts", "cpu-limit"] {
        refused_by(
            "transact",
            chain.call_started(sender, "transact", "setRunLimit", run_limit_of(longer)),
            "Wrong sender",
        );
        assert_eq!(run_limit_row(&chain), None, "{sender}");
    }
    for under in [
        std::time::Duration::ZERO,
        std::time::Duration::from_nanos(1),
        LEAST_RUN_LIMIT - std::time::Duration::from_nanos(1),
    ] {
        refused_by(
            "transact",
            chain.call_started("transact", "transact", "setRunLimit", run_limit_of(under)),
            "the default run limit is at least 50 ms",
        );
    }
    assert_eq!(run_limit(&mut chain), nanoseconds(DEFAULT_RUN_LIMIT));
    let (_, transaction, _) = armed_in_a_block(&mut chain);
    assert_eq!(transaction, Some(DEFAULT_RUN_LIMIT));

    for set in [longer, LEAST_RUN_LIMIT] {
        assert_eq!(
            chain.call_started("transact", "transact", "setRunLimit", run_limit_of(set)),
            Ok(Vec::new())
        );
        assert_eq!(run_limit(&mut chain), nanoseconds(set));
        // THE ROW'S FORM, which both builds of the service write: a record
        // of one member, the limit in nanoseconds (one byte that says 8,
        // then its 8 bytes).
        assert_eq!(
            run_limit_row(&chain),
            Some([&[8u8][..], &nanoseconds(set).to_le_bytes()].concat())
        );
        let (start, transaction, _) = armed_in_a_block(&mut chain);
        assert_eq!(start, None);
        assert_eq!(transaction, Some(set));
    }
}

// NOBODY MOVES A TRANSACTION'S LIMIT THROUGH `cpu-limit`. The service had
// an action for it, `setCpuLimit`, which it took from the billing service
// `transact`'s row names: a second way to the setting `transact` keeps,
// open to that service at any time, in the stretch of
// `setTransactionLimits` and outside it. THE ACTION IS GONE
// (gofractally/psibase#3478). A transaction's limit is moved through
// `transact` alone: the default it arms, the answer of the billing
// service to `startTransaction`, and that service's call back in its
// stretch, which the tests
// `transact_arms_the_default_run_limit_and_a_billing_service_sets_another_after_it`,
// `a_billing_service_sets_the_limits_of_a_transaction_it_was_started_with`,
// `the_call_back_is_refused_outside_its_stretch` and
// `the_call_back_is_refused_every_sender_but_the_service_the_transaction_started_with`
// hold.
//
// Asked two ways, as the action was while it was there: sent as each
// account by itself, with a limit and with none, and from inside a
// transaction in the run mode `rpc` by a service that asks it
// ([`asks_cpu_limit`]), at `biller` and at `vserver`. With `biller`
// named, whose ask is then made in the stretch of a transaction it was
// started with, and with no billing service named. Every one is refused,
// as an action the service has not, and the run is left armed with the
// default.
// FAULTS this fails from: the action left in, or put back, for the
// billing service that is named or for anybody. (The module of before
// takes the named service's limit: the transaction it asks in is applied
// and its run is left armed with what it asked for.)
#[test]
fn nobody_moves_a_transactions_limit_through_cpu_limit() {
    const GONE: &str = "unknown service action: setcpulimit";
    // (what stands for a billing service ends in a trap where its call
    // of `cpu-limit` is refused: the transaction fails with the trap's
    // words)
    const TRAPPED: &str = "wasm trap: wasm `unreachable` instruction executed";
    let sets = |chain: &mut Chain, sender: &str, limit: Option<u64>| {
        chain.call_started(sender, "cpu-limit", "setCpuLimit", psio::to_pssz(&(limit,)))
    };
    // The service is asked to by alice, in a transaction: it asks
    // `cpu-limit` for a limit in the run mode `rpc`. Whether the
    // transaction was applied, and what its run was left armed with.
    let asks = |chain: &mut Chain, service: &str| {
        let ask = action("alice", service, "ask", Vec::new());
        let (_, result, left) = one_transaction(chain, vec![ask]);
        (result, left)
    };
    let more = vec![
        ("vserver", 0, asks_cpu_limit(Some(ARMED))),
        ("biller", 0, asks_cpu_limit(Some(ARMED))),
    ];
    let mut chain = chain_with_billers("cpu-limit-who", more, None);
    let refused = (Err(TRAPPED.to_string()), Some(DEFAULT_RUN_LIMIT));

    // (`biller` named first, then nobody)
    for named in [Some("biller"), None] {
        assert_eq!(
            chain.call_started(
                "transact",
                "transact",
                "setBillingService",
                billing_of(named)
            ),
            Ok(Vec::new())
        );
        assert_eq!(billing_service(&mut chain), named.map(account));
        // (the named service first: it is the one the action was for)
        for service in ["biller", "vserver"] {
            assert_eq!(asks(&mut chain, service), refused, "{service}, {named:?}");
        }
        for sender in ["biller", "transact", "alice", "vserver", "accounts"] {
            for limit in [Some(1_000_000_000u64), None] {
                refused_by("cpu-limit", sets(&mut chain, sender, limit), GONE);
            }
        }
    }
}

/// A service whose action runs a loop as many times round as its
/// arguments say (8 bytes, the count), and ends.
fn counts_down() -> Vec<u8> {
    wat::parse_str(
        r#"(module
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64) (param $args i32) (param i32)
    (local $left i64)
    (local.set $left (i64.load (local.get $args)))
    (loop $again
      (local.set $left (i64.sub (local.get $left) (i64.const 1)))
      (br_if $again (i64.ne (local.get $left) (i64.const 0))))))"#,
    )
    .unwrap()
}

// A RUN TEN TIMES AS LONG AS THE DEFAULT IS NOT CUT IN A CHAIN'S FIRST
// BLOCK, NOR AFTER IT WHERE THE BILLING SERVICE SET A LONGER LIMIT. The
// node has a watchdog from before the first transaction of its boot, and
// every block here is being produced: a limit that was armed would cut.
// The default is the starting value, 200 ms: ten times it is two seconds.
//
// IN THE FIRST BLOCK a loop is run with twice the count each time until
// one run has taken ten times the default (the service's code was made
// ready by a run before them); each ends by itself and is applied, and
// none armed anything.
//
// AFTER IT, with a billing service named that sets a limit of an hour, the
// same count is pushed as an ordinary transaction, and again with twice
// the count until one run has again taken ten times the default: each ends
// by itself and is applied, and what each was left with is the hour. This
// is "billing can override and increase it": had the node kept the
// shorter of the two limits, the default armed first would have cut them.
//
// (The count is found by the runs and not written here: how long a turn
// of a loop takes is the engine's and the machine's. Each run that counts
// is timed by itself, so a machine that is busier or less busy from one
// run to the next changes nothing.)
// FAULTS this fails from: a limit armed for the transactions of a boot
// (an install that is long could then not be made); the shorter of two
// limits kept, or the first; a longer limit of the billing service
// refused.
#[test]
fn a_run_ten_times_the_default_is_not_cut_in_the_first_block_nor_under_a_longer_limit() {
    use std::time::{Duration, Instant};
    let long = 10 * DEFAULT_RUN_LIMIT;
    let runs =
        |sender: &str, count: u64| action(sender, "counts", "run", count.to_le_bytes().to_vec());
    let found = std::cell::Cell::new((0u64, Duration::ZERO));
    let more = vec![
        ("counts", 0, counts_down()),
        ("biller", 0, stands_for_billing(Some(AN_HOUR))),
    ];
    let mut chain = Chain::with_services("run-limit-boot", transact_wasm(), true, more, |bc| {
        // As a running node has it: a run of this node can be cut.
        *bc.system_context.watchdog_manager.borrow_mut() = Some(std::sync::Arc::new(
            psinode_native::watchdog::WatchdogManager::new(),
        ));
        let boot = |ticks: i64| Tapos {
            expiration: TimePointSec::from_ticks(ticks),
            ..Default::default()
        };
        // (one turn first: making the service's code ready is not part of
        // a run's time, and is done once)
        push(bc, boot(3), vec![runs("accounts", 1)]).unwrap();
        let mut count = 1u64 << 20;
        loop {
            let begun = Instant::now();
            push(bc, boot(3), vec![runs("accounts", count)])
                .expect("a run of the first block is not cut");
            let took = begun.elapsed();
            if took >= long {
                found.set((count, took));
                break;
            }
            assert!(count < 1 << 40, "{count} turns took {took:?}");
            count *= 2;
        }
        assert_eq!(armed(bc), None, "the first block");
        let actions = vec![
            action("accounts", "accounts", "init", Vec::new()),
            action(
                "accounts",
                "accounts",
                "newAccount",
                psio::to_pssz(&(
                    account("alice"),
                    account("auth-any"),
                    NewAccountMode::RequireNew,
                )),
            ),
            action(
                "transact",
                "transact",
                "setBillingService",
                billing_of(Some("biller")),
            ),
            action("transact", "transact", "finishBoot", Vec::new()),
        ];
        push(bc, boot(4), actions).unwrap();
        assert_eq!(armed(bc), None, "the first block");
    });
    let (mut count, took) = found.get();
    println!("{count} turns of the loop took {took:?} in the first block");

    // After it, as ordinary transactions of a later block
    let bc = chain.block();
    bc.call_start_block().unwrap();
    let before = bc.current.borrow().transactions.len();
    let mut pushed = 0;
    loop {
        pushed += 1;
        let begun = Instant::now();
        let result = push(
            &bc,
            tapos_of(&chain, 5 + pushed),
            vec![runs("alice", count)],
        );
        let took = begun.elapsed();
        if let Err(error) = result {
            panic!(
                "A RUN UNDER THE BILLING SERVICE'S HOUR DID NOT END BY ITSELF: {count} turns, \
                 {error}, after {took:?}"
            );
        }
        assert_eq!(armed(&bc), Some(AN_HOUR));
        println!("{count} turns of the loop took {took:?} under the billing service's limit");
        if took >= long {
            break;
        }
        assert!(count < 1 << 40, "{count} turns took {took:?}");
        count *= 2;
    }
    assert_eq!(
        bc.current.borrow().transactions.len(),
        before + pushed as usize
    );
    chain.finish(bc);
}
