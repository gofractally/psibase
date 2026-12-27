//! Code version 2 on the node (`doc/consensus/tail-calls.md`): a service
//! stored under version 2 makes its tail calls; the same code is refused
//! where it is stored under version 0 or 1; verify code is stored under
//! version 0 or 1 and no other (the first block, a state delta, the verify
//! services a header names and those of a state's consensus here; a write
//! in a block by `setcode` in `system_services.rs`); and verify mode makes
//! no tail call: a listed verify service of version 2 is not run, and code
//! that is named by its id is judged and run by the rules of version 0,
//! whatever version it is stored under.
//!
//! The rule itself, to the byte, is held by the vectors
//! (`rust/node/psizam/tests/tail_calls.rs`). Here: that the node applies it
//! to the code rows it holds.

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, BlockHeader, BlockHeaderAuthAccount, BlockHeaderCode, Claim,
    CodeByHashRow, CodeRow, Consensus, GenesisActionData, GenesisService, MethodNumber,
    SignedTransaction, StatusRow, Tapos, Transaction, WasmConfigRow,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::{ConstRevisionPtr, Database, SharedDatabase, WriterPtr};
use psinode_native::db_mode::DbMode;
use psinode_native::fork_db::BlockAuthState;
use psinode_native::prover::FixedProver;
use psinode_native::state_delta;
use psinode_native::state_deltas;
use psinode_native::system_context::SystemContext;
use psinode_native::transaction_context::TransactionContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::rc::Rc;

const TRANSACT_WAT: &str = r#"
(module
  (memory 1)
  (func (export "called") (param i64 i64 i64 i32 i32)))
"#;

/// A verify service that accepts: `called` answers `true`, the one byte
/// 01, and the code a claim names accepts in no other way
/// (doc/consensus/claims-build.md, 5.3, P4).
const ACCEPTS_WAT: &str = r#"
(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $setRetval (i32.const 0) (i32.const 1))))
"#;

/// `called` counts down from half the method number: by tail calls if the
/// number is even, by calls if it is odd. A level costs 40 bytes of the
/// stack budget (16, the parameter, and 16 of operands).
const COUNTS_WAT: &str = r#"
(module
  (memory 1)
  (func $down (param $n i64) (result i64)
    (if (result i64) (i64.eqz (local.get $n))
      (then (i64.const 7))
      (else (return_call $down (i64.sub (local.get $n) (i64.const 1))))))
  (func $down_call (param $n i64) (result i64)
    (if (result i64) (i64.eqz (local.get $n))
      (then (i64.const 7))
      (else (call $down_call (i64.sub (local.get $n) (i64.const 1))))))
  (func (export "called") (param i64 i64) (param $method i64) (param i32 i32)
    (if (i64.eqz (i64.and (local.get $method) (i64.const 1)))
      (then (drop (call $down (i64.shr_u (local.get $method) (i64.const 1)))))
      (else (drop (call $down_call (i64.shr_u (local.get $method) (i64.const 1))))))))
"#;

const NOT_ENABLED: &str = "tail calls not enabled: tail calls not enabled";

/// What the node refuses an account's code row with where it is flagged for
/// verify mode and names another version than 0 or 1: version 2, which
/// admits tail calls, and 3 to 255, which no node knows (tail-calls.md,
/// section 1).
const VERIFY_CODE: &str = "verify code is stored without tail calls: name version 1";

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

/// (The module goes in as stored code does: one compressed stream and the
/// size it inflates to. A version is stored in no other way.)
fn service(name: &str, flags: u64, vm_version: u8, wat: &str) -> GenesisService {
    GenesisService::of_module(
        account(name),
        flags,
        vm_version,
        &wat::parse_str(wat).unwrap(),
    )
}

/// The conformance module (`rust/node/conformance`): a service that does
/// what a script in its action says. Here it is what puts rows into the
/// chain's state, by `kvPut` in a transaction.
const CONFORMANCE_WASM: &[u8] = include_bytes!("../../conformance/native-conformance.wasm");
const MAGIC: &[u8] = b"PSICONF\x02";

fn conf() -> AccountNumber {
    account("conformcap")
}

/// The conformance service of a chain's first block, with the privilege:
/// only code that has it opens the database `native`.
fn writer() -> GenesisService {
    GenesisService::of_module(conf(), CodeRow::IS_PRIVILEGED, 1, CONFORMANCE_WASM)
}

/// The script that puts one row into `native` (the one of
/// `native_functions.rs`): the database is opened to read and write, the
/// row is put, the script ends.
fn native_put(key: &[u8], value: &[u8]) -> Vec<u8> {
    let word = |data: &mut Vec<u8>, n: u32| data.extend_from_slice(&n.to_le_bytes());
    let bytes = |data: &mut Vec<u8>, b: &[u8]| {
        data.extend_from_slice(&(b.len() as u32).to_le_bytes());
        data.extend_from_slice(b);
    };
    let mut data = MAGIC.to_vec();
    word(&mut data, 11);
    word(&mut data, 2);
    bytes(&mut data, &[]);
    word(&mut data, 3);
    word(&mut data, 16);
    word(&mut data, 2);
    bytes(&mut data, key);
    bytes(&mut data, value);
    word(&mut data, 0);
    data
}

struct Chain {
    _scratch: Scratch,
    system_context: Rc<SystemContext>,
    writer: WriterPtr,
    revision: ConstRevisionPtr,
}

impl Chain {
    /// A chain whose genesis holds the transaction service and `services`,
    /// or what genesis is refused with.
    fn new(name: &str, services: Vec<GenesisService>) -> Result<Chain, String> {
        let scratch = Scratch::new(name);
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::CreateNew,
        )
        .unwrap();
        let system_context = Rc::new(SystemContext::new(
            shared.clone(),
            WasmCache::new(16, None).unwrap(),
        ));
        let writer = shared.create_writer();
        let revision = shared.get_head();
        let mut chain = Chain {
            _scratch: scratch,
            system_context,
            writer,
            revision,
        };
        let mut all = vec![service("transact", CodeRow::IS_PRIVILEGED, 1, TRANSACT_WAT)];
        assert_eq!(all[0].service, psibase::TRANSACTION_SERVICE);
        all.extend(services);
        let data = GenesisActionData {
            debug: None,
            memo: String::new(),
            services: all,
        };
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
        let (_trace, result) = bc.push_transaction(trx, false, true);
        result.map_err(|e| e.what())?;
        let (revision, _) = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .unwrap();
        chain.revision = revision;
        Ok(chain)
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

    /// What the action `method` of `service` ends with, run as `mode` runs.
    fn run(&self, service: &str, method: u64, mode: DbMode) -> Result<(), String> {
        self.run_after(service, method, mode, |_| {})
    }

    /// The same, with the account's row given the verify flag first: written
    /// into the database as no block can write it (the node refuses that
    /// write), and gone with the run.
    fn run_flagged(&self, service: &str, method: u64, mode: DbMode) -> Result<(), String> {
        self.run_after(service, method, mode, |bc| {
            let mut row: CodeRow = bc
                .db
                .kv_get(CodeRow::DB, &psibase::code_key(account(service)))
                .unwrap()
                .unwrap();
            row.flags |= CodeRow::IS_VERIFY;
            bc.db.kv_put(CodeRow::DB, &row.key(), &row).unwrap();
        })
    }

    fn run_after(
        &self,
        service: &str,
        method: u64,
        mode: DbMode,
        prepare: impl FnOnce(&BlockContext),
    ) -> Result<(), String> {
        let bc = self.block();
        let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), mode);
        let _session = bc.db.start_write(self.writer.clone()).unwrap();
        prepare(&bc);
        let result = tc.exec_non_trx_action(
            0,
            Action {
                sender: account(service),
                service: account(service),
                method: MethodNumber::new(method),
                rawData: Vec::new(),
            },
        );
        tc.set_failed();
        result.map_err(|e| e.what())
    }

    /// What the action `method` of `service`, given `data`, returns, run as
    /// `mode` runs; or what it ends with. Nothing it wrote is kept.
    fn act(
        &self,
        service: &str,
        method: u64,
        data: Vec<u8>,
        mode: DbMode,
    ) -> Result<Vec<u8>, String> {
        let bc = self.block();
        let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), mode);
        let _session = bc.db.start_write(self.writer.clone()).unwrap();
        let result = tc.exec_non_trx_action(
            0,
            Action {
                sender: account(service),
                service: account(service),
                method: MethodNumber::new(method),
                rawData: data,
            },
        );
        let trace = tc.take_trace();
        tc.set_failed();
        result
            .map(|()| trace.action_traces[0].raw_retval.clone())
            .map_err(|e| e.what())
    }

    /// One row put into `native` by the conformance service (a chain made
    /// with [`writer`]): `kvPut` in a transaction, which the node holds to
    /// the checks of the row's table and counts, and which is kept in a
    /// block of its own. Or what the put is refused with.
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), String> {
        let bc = self.block();
        let tc = TransactionContext::new(
            &bc,
            Rc::new(SignedTransaction::default()),
            DbMode::transaction(),
        );
        let session = bc.db.start_write(self.writer.clone()).unwrap();
        let result = tc.exec_non_trx_action(
            0,
            Action {
                sender: conf(),
                service: conf(),
                method: MethodNumber::from("run"),
                rawData: native_put(key, value),
            },
        );
        if let Err(e) = result {
            tc.set_failed();
            return Err(e.what());
        }
        session.commit().unwrap();
        drop(tc);
        let (revision, _) = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .unwrap();
        self.revision = revision;
        Ok(())
    }

    /// Stores `module` as code the chain runs, under `vm_version`: its row
    /// of stored code, put as [`Chain::put`] puts a row. Nothing here
    /// writes the binding of the code's id (native table 31): the node
    /// makes it where it takes the row.
    fn store(&mut self, module: &[u8], vm_version: u8) -> Result<CodeByHashRow, String> {
        let row = CodeByHashRow::of_module(module, 0, vm_version);
        self.put(&psio::to_key(&row.key()), &psio::to_pssz(&row))?;
        Ok(row)
    }

    /// Makes `name` an ordinary service that runs `code`, under the version
    /// the code is stored under: the account's code row, put the same way.
    fn give(&mut self, name: &str, code: &CodeByHashRow) {
        let row = CodeRow {
            codeNum: account(name),
            flags: 0,
            codeHash: code.codeHash,
            vmType: 0,
            vmVersion: code.vmVersion,
        };
        self.put(&psio::to_key(&row.key()), &psio::to_pssz(&row))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }

    /// The check of a transaction's claim that names `code` by its id, as
    /// a node checks a proof of a transaction of a block (with no token of
    /// a run made before): taken, or what it is refused with.
    fn claim(&self, code: &CodeByHashRow) -> Result<(), String> {
        let bc = self.block();
        let status: StatusRow = bc
            .db
            .kv_get(StatusRow::DB, &psibase::status_key())
            .unwrap()
            .unwrap();
        let head = status.head.expect("a head").header.blockNum;
        // The transaction states a budget for its one claim
        // (doc/consensus/claims-build.md, 4.3): room for 100,000,000 units
        // beyond the claim's setup under the default pair, which holds the
        // setup of a code the claim's code calls and the pages of both.
        // What a check costs is not what these tests are about.
        let budget =
            psibase::claim_gas::budget(psibase::claim_gas::DEFAULT_PAIR, &[100_000_000]).unwrap();
        let transaction = Transaction {
            tapos: Tapos {
                refBlockIndex: psibase::recent_block_slots(head).0,
                claimBudget: budget,
                ..Default::default()
            },
            actions: vec![Action {
                sender: conf(),
                service: conf(),
                ..Default::default()
            }],
            claims: vec![Claim {
                service: AccountNumber::new(id_number(code)),
                rawData: b"a key".to_vec(),
            }],
        };
        let trx = Rc::new(SignedTransaction {
            transaction: psio::pssz::Nested::new(&transaction).unwrap(),
            proofs: vec![b"a proof".to_vec()],
            subjectiveData: None,
        });
        let (_traces, result) = self.block().verify_proofs(
            trx.transaction.bytes(),
            &trx.proofs,
            None,
            None,
            &[[0u8; 32]],
        );
        result.map(|_| ()).map_err(|e| e.what())
    }

    /// The service `asker` (the module [`asker`]) has a claim checked by
    /// the code `code`, named by its id, in a transaction: what it was
    /// answered, or what its run ended with.
    fn ask(&self, asker: &str, code: &CodeByHashRow) -> Result<Vec<u8>, String> {
        self.act(
            asker,
            MethodNumber::from("verifySys").value,
            id_number(code).to_le_bytes().to_vec(),
            DbMode::transaction(),
        )
    }

    /// How many modules this chain's node has compiled so far: by the
    /// cache of its services, and by the one of the engines that count a
    /// claim's gas, on which code named by its id is compiled and run
    /// (`WasmCache::claims`).
    fn compiled(&self) -> u64 {
        let cache = &self.system_context.wasm_cache;
        cache.stats().compiled + cache.claims().unwrap().stats().compiled
    }
}

/// The id of a row's code, as the number its 8 bytes are.
fn id_number(row: &CodeByHashRow) -> u64 {
    u64::from_le_bytes(psibase::code_id(&row.codeHash))
}

const BY_TAIL_CALLS: u64 = 0;
const BY_CALLS: u64 = 1;

/// A million tail calls in a service of version 2 end within the chain's
/// budget. A million calls of the same function, at 40 bytes a level, are
/// stopped by it, and a thousand are not. (That the tail calls take the
/// budget of one level and no more is the vectors' to hold, at the byte:
/// a test here has no way to give a service a smaller budget.)
#[test]
fn a_service_of_version_2_makes_a_million_tail_calls_within_the_budget() {
    let chain = Chain::new("tail-calls-run", vec![service("counts", 0, 2, COUNTS_WAT)])
        .unwrap_or_else(|e| panic!("genesis: {e}"));
    let count =
        |levels: u64, how: u64| chain.run("counts", levels << 1 | how, DbMode::transaction());
    assert_eq!(count(1_000_000, BY_TAIL_CALLS), Ok(()));
    assert_eq!(count(1_000, BY_CALLS), Ok(()));
    let error = count(1_000_000, BY_CALLS).unwrap_err();
    assert!(error.contains("stack overflow"), "{error}");
    // The instance of a failed run is not the next run's.
    assert_eq!(count(1_000_000, BY_TAIL_CALLS), Ok(()));
}

/// The same code under versions 0 and 1 in the first block: refused, with
/// the text those versions always had for a tail call. A version the node
/// does not know is refused as before. (Stored by a transaction, the same
/// code is refused the same way: `setcode_its_rows_checks_and_texts` of
/// `system_services.rs`.)
#[test]
fn the_first_block_refuses_under_versions_0_and_1_the_code_that_version_2_admits() {
    for version in [0, 1] {
        let refused = Chain::new(
            &format!("tail-calls-refused-{version}"),
            vec![service("counts", 0, version, COUNTS_WAT)],
        )
        .err()
        .unwrap_or_else(|| panic!("version {version} took a tail call"));
        assert_eq!(refused, NOT_ENABLED, "version {version}");
    }
    let refused = Chain::new(
        "tail-calls-refused-3",
        vec![service("counts", 0, 3, COUNTS_WAT)],
    )
    .err()
    .expect("version 3 is no version");
    assert_eq!(refused, "vmVersion is not supported");
}

/// Verify code is stored without tail calls, in the first block as in
/// every other: a service that is flagged for verify mode and of version 2
/// fails the block, with or without a tail call in its code and whatever
/// other flags it has. So does one of a version no node knows, with the
/// same text: the rule of the row comes before the code is looked at. The
/// flag with version 0 or 1, and version 2 without the flag, are taken.
#[test]
fn the_first_block_takes_no_verify_service_of_version_2() {
    for (name, flags, wat) in [
        ("plain", CodeRow::IS_VERIFY, TRANSACT_WAT),
        ("tail", CodeRow::IS_VERIFY, COUNTS_WAT),
        (
            "flags",
            CodeRow::IS_VERIFY | CodeRow::IS_PRIVILEGED,
            TRANSACT_WAT,
        ),
    ] {
        let refused = Chain::new(
            &format!("tail-calls-first-block-{name}"),
            vec![service("verifytwo", flags, 2, wat)],
        )
        .err()
        .unwrap_or_else(|| panic!("{name}: taken"));
        assert_eq!(refused, VERIFY_CODE, "{name}");
    }
    for version in [3, 255] {
        let refused = Chain::new(
            &format!("tail-calls-first-block-{version}"),
            vec![service(
                "verifymore",
                CodeRow::IS_VERIFY,
                version,
                TRANSACT_WAT,
            )],
        )
        .err()
        .unwrap_or_else(|| panic!("version {version}: taken"));
        assert_eq!(refused, VERIFY_CODE, "version {version}");
    }
    let taken = Chain::new(
        "tail-calls-first-block-taken",
        vec![
            service("verifyzero", CodeRow::IS_VERIFY, 0, TRANSACT_WAT),
            service("verifyone", CodeRow::IS_VERIFY, 1, TRANSACT_WAT),
            service("plaintwo", CodeRow::IS_PRIVILEGED, 2, COUNTS_WAT),
        ],
    );
    assert!(taken.is_ok(), "{:?}", taken.err());
}

/// A row of the code table in a state delta is held to the same rule, by
/// the check every row of a delta gets. The delta is applied as a node
/// that joins by deltas applies one (`state_deltas::apply`): a put record
/// of such a row is refused, and so is a part record that makes a stored
/// row one; a delta that is refused is not applied. (This is the node's
/// own function on a delta made here. The refusal is not shown from one
/// node to another: the tests in which a node joins another's chain by
/// deltas, `psinode/tests/delta_join.rs`, join on chains that have no
/// such row.)
#[test]
fn a_state_delta_brings_no_verify_code_row_of_version_2() {
    let chain = Chain::new(
        "tail-calls-delta",
        vec![
            service("plainone", 0, 1, TRANSACT_WAT),
            service("plaintwo", 0, 2, TRANSACT_WAT),
            service("verifyone", CodeRow::IS_VERIFY, 1, TRANSACT_WAT),
        ],
    )
    .unwrap_or_else(|e| panic!("genesis: {e}"));
    let shared = &chain.system_context.shared_database;
    let refused: Result<[u64; 3], String> =
        Err(format!("state delta: native table 2: {VERIFY_CODE}"));
    // What applying a delta of one record gives: the records applied, by
    // kind (put, remove, part).
    let apply = |record: &dyn Fn(&mut state_delta::Writer)| -> Result<[u64; 3], String> {
        let mut delta = state_delta::Writer::new(2, 2);
        record(&mut delta);
        let bytes = delta.finish();
        let database = Database::new(shared.clone(), chain.revision.clone());
        let _session = database.start_write(chain.writer.clone()).unwrap();
        state_deltas::apply(&database, &bytes)
            .map(|applied| applied.records)
            .map_err(|e| e.what())
    };
    let key_of = |row: &CodeRow| psio::to_key(&row.key());

    // A put record: a row of an account the state does not have.
    let put = |name: &str, flags: u64, version: u8| {
        let row = CodeRow {
            codeNum: account(name),
            flags,
            codeHash: [7; 32],
            vmType: 0,
            vmVersion: version,
        };
        apply(&|delta| delta.put(state_delta::NATIVE, &key_of(&row), &psio::to_pssz(&row)))
    };
    for version in [2, 3, 255] {
        assert_eq!(
            put("verifynew", CodeRow::IS_VERIFY, version),
            refused,
            "{version}"
        );
        assert_eq!(
            put(
                "verifynew",
                CodeRow::IS_VERIFY | CodeRow::IS_PRIVILEGED,
                version
            ),
            refused,
            "{version}"
        );
    }
    for version in [0, 1] {
        assert_eq!(
            put("verifynew", CodeRow::IS_VERIFY, version),
            Ok([1, 0, 0]),
            "{version}"
        );
    }
    // (the rule is of rows with the flag: without it, version 2 is taken,
    // and so is a version no node knows, as before)
    assert_eq!(put("plainnew", CodeRow::IS_PRIVILEGED, 2), Ok([1, 0, 0]));
    assert_eq!(put("plainnew", 0, 3), Ok([1, 0, 0]));

    // A part record: bytes of a row the state has are changed, and the row
    // as it would then be is what the check sees.
    let part = |name: &str, change: &dyn Fn(&mut CodeRow)| {
        let stored: CodeRow = {
            let database = Database::new(shared.clone(), chain.revision.clone());
            let _session = database.start_read().unwrap();
            database
                .kv_get(CodeRow::DB, &psibase::code_key(account(name)))
                .unwrap()
                .unwrap()
        };
        let before = psio::to_pssz(&stored);
        let key = key_of(&stored);
        let mut changed = stored;
        change(&mut changed);
        let after = psio::to_pssz(&changed);
        assert!(before.len() == after.len() && before != after, "{name}");
        let xor: Vec<u8> = before.iter().zip(&after).map(|(a, b)| a ^ b).collect();
        apply(&|delta| delta.part(state_delta::NATIVE, &key, &xor))
    };
    assert_eq!(
        part("plaintwo", &|row| row.flags |= CodeRow::IS_VERIFY),
        refused
    );
    assert_eq!(part("verifyone", &|row| row.vmVersion = 2), refused);
    assert_eq!(part("verifyone", &|row| row.vmVersion = 3), refused);
    assert_eq!(
        part("plainone", &|row| row.flags |= CodeRow::IS_VERIFY),
        Ok([0, 0, 1])
    );
    assert_eq!(part("verifyone", &|row| row.vmVersion = 0), Ok([0, 0, 1]));
    assert_eq!(
        part("plaintwo", &|row| row.flags |= CodeRow::IS_PRIVILEGED),
        Ok([0, 0, 1])
    );
}

/// A verify service as a header names it, under `version`, and its code as
/// a header carries it.
fn named_in_a_header(version: u8) -> (BlockHeaderAuthAccount, BlockHeaderCode) {
    let stored = service("verify", CodeRow::IS_VERIFY, version, TRANSACT_WAT);
    (
        BlockHeaderAuthAccount {
            codeNum: stored.service,
            codeHash: psibase::sha256(&stored.code),
            vmType: 0,
            vmVersion: version,
        },
        BlockHeaderCode {
            vmType: 0,
            vmVersion: version,
            code: stored.code,
        },
    )
}

/// The code row of the account `verify` in a revision: its flags and its
/// version.
fn verify_row(chain: &Chain, revision: &ConstRevisionPtr) -> Option<(u64, u8)> {
    let database = Database::new(
        chain.system_context.shared_database.clone(),
        revision.clone(),
    );
    let _session = database.start_read().unwrap();
    database
        .kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(account("verify")))
        .unwrap()
        .map(|row| (row.flags, row.vmVersion))
}

/// The verify services a header names (`newConsensus.services`, their code
/// in `authCode`) become code rows flagged for verify mode in the database
/// that block signatures are checked with. That is a writer of code rows
/// too, and no transaction: a header that names a verify service under
/// version 2, or under a version no node knows, is refused with the text
/// of the rule, and one that names it under version 0 or 1 gives the row.
#[test]
fn a_header_names_no_verify_service_of_version_2() {
    let chain =
        Chain::new("tail-calls-header", Vec::new()).unwrap_or_else(|e| panic!("genesis: {e}"));
    let before = Rc::new(BlockAuthState {
        revision: chain.system_context.shared_database.empty_revision(),
        services: Vec::new(),
        wasm_config: Default::default(),
    });
    let next = |version: u8| {
        let (named, code) = named_in_a_header(version);
        let header = BlockHeader {
            newConsensus: Some(Consensus {
                services: vec![named],
                ..Default::default()
            }),
            authCode: Some(vec![code]),
            ..Default::default()
        };
        BlockAuthState::next(&chain.system_context, &chain.writer, &before, &header)
            .map(|state| verify_row(&chain, &state.revision))
            .map_err(|e| e.what())
    };
    for version in [0, 1] {
        assert_eq!(
            next(version),
            Ok(Some((CodeRow::IS_VERIFY, version))),
            "{version}"
        );
    }
    for version in [2, 3, 255] {
        assert_eq!(next(version), Err(VERIFY_CODE.to_string()), "{version}");
    }
}

/// The same where the node makes that database from a state, out of the
/// verify services the state's consensus names: as for a state that came
/// from a snapshot, whose rows are stored as the file has them. The state
/// is made here by writing its rows into the database directly, as no
/// block can.
#[test]
fn a_state_whose_consensus_names_a_verify_service_of_version_2_gives_no_auth_state() {
    let chain =
        Chain::new("tail-calls-auth-state", Vec::new()).unwrap_or_else(|e| panic!("genesis: {e}"));
    let shared = &chain.system_context.shared_database;
    let read = |version: u8| {
        let (named, code) = named_in_a_header(version);
        let state = {
            let database = Database::new(shared.clone(), chain.revision.clone());
            let _session = database.start_write(chain.writer.clone()).unwrap();
            let mut status: StatusRow = database
                .kv_get(StatusRow::DB, &psibase::status_key())
                .unwrap()
                .expect("a status row");
            status.consensus.current.services = vec![named.clone()];
            status.consensus.next = None;
            database
                .kv_put(StatusRow::DB, &psibase::status_key(), &status)
                .unwrap();
            let stored = CodeByHashRow {
                codeHash: named.codeHash,
                vmType: 0,
                vmVersion: version,
                inflatedSize: wat::parse_str(TRANSACT_WAT).unwrap().len() as u32,
                code: code.code,
            };
            database
                .kv_put(
                    CodeByHashRow::DB,
                    &psibase::code_by_hash_key(&named.codeHash, 0, version),
                    &stored,
                )
                .unwrap();
            database.get_modified_revision().unwrap()
        };
        let database = Database::new(shared.clone(), state);
        let _session = database.start_read().unwrap();
        BlockAuthState::read(&chain.system_context, &chain.writer, &database)
            .map(|state| verify_row(&chain, &state.revision))
            .map_err(|e| e.what())
    };
    for version in [0, 1] {
        assert_eq!(
            read(version),
            Ok(Some((CodeRow::IS_VERIFY, version))),
            "{version}"
        );
    }
    for version in [2, 3, 255] {
        assert_eq!(read(version), Err(VERIFY_CODE.to_string()), "{version}");
    }
}

/// Code that accepts every claim: it returns the one byte 01, from a
/// function that `called` reaches by a tail call (`tail`) or by a call.
/// `mark` is a number in the code that changes its bytes and nothing it
/// does. Each use has its own, so that the hash and the id are that use's
/// alone and nothing else in this process has compiled the module.
fn accepting(tail: bool, mark: u32) -> Vec<u8> {
    let reach = if tail { "return_call" } else { "call" };
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func $accept
    (drop (i32.const {mark}))
    (call $setRetval (i32.const 0) (i32.const 1)))
  (func (export "called") (param i64 i64 i64 i32 i32)
    ({reach} $accept)))"#
    ))
    .unwrap()
}

/// The same by a tail call, with a start function that aborts with
/// "started": whatever enters this code ends with that text.
fn starting(mark: u32) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01started")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func $start (call $abort (i32.const 1) (i32.const 7)))
  (start $start)
  (func $accept
    (drop (i32.const {mark}))
    (call $setRetval (i32.const 0) (i32.const 1)))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (return_call $accept)))"#
    ))
    .unwrap()
}

/// Code with no tail call that tells by what float profile it is run. It
/// returns 01 where (a * b) + c of a relaxed multiply-add is computed in
/// two steps, as the strict profile of version 0 computes it, and nothing
/// where it is computed in one, as the profile of versions 1 and 2 does:
/// a = b = 1 + 2^-12 and c = -(1 + 2^-11) give exactly 0 in two steps and
/// 2^-24 in one. It runs as a service; a claim that names it is refused
/// for its vector operators. `mark`: as for [`accepting`].
fn accepting_in_two_steps(mark: u32) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (drop (i32.const {mark}))
    (if (i32.eqz (i32x4.extract_lane 0 (f32x4.relaxed_madd
          (v128.const i32x4 0x3f800800 0 0 0) (v128.const i32x4 0x3f800800 0 0 0)
          (v128.const i32x4 0xbf801000 0 0 0))))
      (then (call $setRetval (i32.const 0) (i32.const 1))))))"#
    ))
    .unwrap()
}

/// Verify code that calls the code of the id `callee`, as verify code
/// calls verify code (by its id, as itself), and returns what it got.
fn calling(callee: u64) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64) (param i32 i32)
    (call $setRetval (i32.const 512)
      (i32.wrap_i64 (call $call (local.get $service) (i64.const {}) (local.get $method)
        (i32.const 0) (i32.const 0) (i64.const 0) (i32.const 512) (i32.const 16))))))"#,
        callee as i64
    ))
    .unwrap()
}

/// A service that has a claim checked (doc/consensus/claims-build.md,
/// 3.5): the 8 bytes of its arguments are the id of the code it asks, by
/// `call` in the run mode `verify` (the flag value 3). It returns what it
/// was answered.
fn asker() -> Vec<u8> {
    wat::parse_str(
        r#"(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64) (param $args i32) (param i32)
    (local $answer i64)
    (local.set $answer
      (call $call (local.get $service) (i64.load align=1 (local.get $args)) (local.get $method)
        (i32.const 0) (i32.const 0) (i64.const 3) (i32.const 64) (i32.const 64)))
    (if (i64.ge_s (local.get $answer) (i64.const 0))
      (then (call $setRetval (i32.const 64) (i32.wrap_i64 (local.get $answer)))))))"#,
    )
    .unwrap()
}

/// What code that is named by its id is refused with where it has a tail
/// call in it (tail-calls.md, section 1). It is what the admission of
/// version 0 refuses with `tail calls not enabled`, said in the rule's own
/// words where the code was named by its id.
const BY_ID_TAIL_CALL: &str = "code named by its id has a tail call: \
    it is run by the rules of code version 0, which have none";

/// What a claim is refused with whose code holds a vector operator, here
/// the constant that [`accepting_in_two_steps`] begins with: the code a
/// claim names holds no float and no vector (doc/consensus/claims.md,
/// section 7).
const NO_VECTOR: &str = "the vector operator 0xfd 12: a claim's code may hold none";

/// VERIFY MODE MAKES NO TAIL CALL (tail-calls.md, section 1), by either of
/// the two ways code comes to run in it.
///
/// BY ACCOUNT: a listed verify service, which checks a producer's claim.
/// No code of version 2 is run, with or without a tail call in it. No
/// block leads to an account that is flagged for verify mode and of
/// version 2 (the node refuses to store its row: the tests above, and
/// `the_node_stores_no_verify_code_under_version_2` of
/// `system_services.rs`), so the flag is written into the database here,
/// as only a test can.
///
/// BY ID: the code a transaction's claim names, code that such code
/// calls, and the code a service asks to check a claim
/// (doc/consensus/claims-build.md, 3.2 and 3.5). An id is the hash of the
/// bytes and carries no version, so the rule is of the bytes: they are
/// judged and run by the rules of version 0, whatever version their row
/// is stored under.
/// (a) Bytes with a tail call in them are refused by each of the three
///     ways in, before anything of them runs, though the chain stores
///     them under version 2 and runs them as a service. The words are the
///     rule's, and they are of code named by its id alone.
/// (b) Bytes with no tail call that are stored under version 2 alone are
///     run by their id, and so are such bytes stored under version 1
///     alone. What else the versions differ in, the float profile, no
///     code named by its id can show: code that tells the profiles apart
///     by a relaxed multiply-add returns nothing as the service of
///     version 2 it is, and is refused by its id, under whichever version
///     it is stored, because the code a claim names holds no vector and
///     no float (doc/consensus/claims.md, section 7).
///
/// The rows of stored code are put by a service in a transaction, and the
/// node binds each code's id where it takes the row.
#[test]
fn verify_mode_makes_no_tail_call_by_account_or_by_id() {
    let mut chain = Chain::new(
        "tail-calls-verify",
        vec![
            writer(),
            service("verifyone", CodeRow::IS_VERIFY, 1, ACCEPTS_WAT),
            service("plainone", 0, 1, ACCEPTS_WAT),
            service("plaintwo", 0, 2, TRANSACT_WAT),
            service("tailtwo", 0, 2, COUNTS_WAT),
        ],
    )
    .unwrap_or_else(|e| panic!("genesis: {e}"));
    let transaction = DbMode::transaction();

    // BY ACCOUNT. (The two of version 1 answer `true`: a run in the listed
    // mode that ends without it is a claim not accepted, whatever the
    // version. The two of version 2 are refused before anything runs.)
    let listed = DbMode::verify_listed();
    assert_eq!(chain.run("verifyone", 0, listed), Ok(()));
    // An account that is not flagged for verify mode is refused for that,
    // in the words it always was; flagged as here, one of version 1 runs.
    assert_eq!(
        chain.run("plaintwo", 0, listed),
        Err("service account plaintwo cannot be used in verify mode".to_string())
    );
    assert_eq!(chain.run_flagged("plainone", 0, listed), Ok(()));
    for name in ["plaintwo", "tailtwo"] {
        assert_eq!(
            chain.run_flagged(name, 0, listed),
            Err(format!(
                "service account {name} cannot be used in verify mode: \
                 its code version admits tail calls"
            )),
        );
        // Outside verify mode the version is no obstacle.
        assert_eq!(chain.run_flagged(name, 0, transaction), Ok(()), "{name}");
        assert_eq!(chain.run(name, 0, transaction), Ok(()), "{name}");
    }

    // BY ID, (a): a tail call in the bytes. The chain stores them under
    // version 2 and runs them as a service.
    let refused: Result<(), String> = Err(BY_ID_TAIL_CALL.to_string());
    let tail = chain.store(&accepting(true, 1), 2).unwrap();
    chain.give("tail", &tail);
    assert_eq!(chain.act("tail", 0, Vec::new(), transaction), Ok(vec![1]));
    // Named by a claim:
    assert_eq!(chain.claim(&tail), refused);
    // called by the code a claim names, which has no tail call itself:
    let through = chain.store(&calling(id_number(&tail)), 0).unwrap();
    assert_eq!(chain.claim(&through), refused);
    // asked by a service:
    let asking = chain.store(&asker(), 0).unwrap();
    chain.give("asker", &asking);
    assert_eq!(chain.ask("asker", &tail), Err(BY_ID_TAIL_CALL.to_string()));
    // Nothing of such bytes runs. These have a start function that ends
    // whatever enters them: the service they are ends with its text, and
    // the claim that names them is refused for the tail call.
    let starts = chain.store(&starting(2), 2).unwrap();
    chain.give("starts", &starts);
    let entered = chain.act("starts", 0, Vec::new(), transaction).unwrap_err();
    assert!(entered.contains("started"), "{entered}");
    assert_eq!(chain.claim(&starts), refused);
    // The words are of code named by its id. A row of version 1 that
    // holds such bytes ends the run of a service with the words of
    // admission. No block stores such a row (a put of it is refused, as
    // the first block is), so it is written into the database here, as
    // only a test can.
    let under_one = CodeByHashRow::of_module(&accepting(true, 1), 0, 1);
    assert_eq!(under_one.codeHash, tail.codeHash);
    assert_eq!(
        chain.store(&accepting(true, 1), 1).err().as_deref(),
        Some(NOT_ENABLED)
    );
    let by_hand = chain.run_after("byhand", 0, transaction, |bc| {
        bc.db
            .kv_put(CodeByHashRow::DB, &under_one.key(), &under_one)
            .unwrap();
        let row = CodeRow {
            codeNum: account("byhand"),
            flags: 0,
            codeHash: under_one.codeHash,
            vmType: 0,
            vmVersion: 1,
        };
        bc.db.kv_put(CodeRow::DB, &row.key(), &row).unwrap();
    });
    assert_eq!(by_hand, Err(NOT_ENABLED.to_string()));

    // BY ID, (b): no tail call in the bytes, stored under version 2 alone.
    let plain = chain.store(&accepting(false, 3), 2).unwrap();
    assert_eq!(chain.claim(&plain), Ok(()));
    let through = chain.store(&calling(id_number(&plain)), 2).unwrap();
    assert_eq!(chain.claim(&through), Ok(()));
    assert_eq!(chain.ask("asker", &plain), Ok(vec![1]));
    // The same of a row of version 1 alone:
    let one_alone = chain.store(&accepting(false, 5), 1).unwrap();
    assert_eq!(chain.claim(&one_alone), Ok(()));
    // THE OTHER THING THE VERSIONS DIFFER IN, THE FLOAT PROFILE, NO CODE
    // NAMED BY ITS ID CAN SHOW. This code tells the profiles apart, by a
    // relaxed multiply-add: as the service of version 2 it is, it returns
    // nothing. Named by a claim it is refused, whatever version it is
    // stored under: the code a claim names holds no vector and no float
    // (doc/consensus/claims.md, section 7).
    let no_vector: Result<(), String> = Err(NO_VECTOR.to_string());
    let two_steps = chain.store(&accepting_in_two_steps(4), 2).unwrap();
    chain.give("twosteps", &two_steps);
    assert_eq!(chain.claim(&two_steps), no_vector);
    assert_eq!(
        chain.act("twosteps", 0, Vec::new(), transaction),
        Ok(Vec::new())
    );
    let under_one = chain.store(&accepting_in_two_steps(6), 1).unwrap();
    assert_eq!(chain.claim(&under_one), no_vector);
}

/// (c) A NODE THAT HOLDS THE BYTES COMPILED UNDER VERSION 2 AND ONE THAT
/// DOES NOT GIVE THE SAME ANSWER where the bytes are named by their id.
/// A node holds a compiled module by the hash of its code, the limits and
/// the code version it was compiled for, so what a service of version 2
/// left compiled is not what a check by id finds: the check has the bytes
/// judged by the rules of version 0 and, where they pass, compiled for
/// version 0.
///
/// In one process, in both orders, each with bytes of its own (a module
/// that was compiled is held for as long as the process runs): the bytes
/// run as a service of version 2 and are then named by a claim; and they
/// are named by a claim first and then run as a service. The answers are
/// the same, and the count of what the node compiled shows why: a refusal
/// compiles nothing, and bytes with no tail call are compiled once as the
/// service and once more for the check by id. Bytes with a vector
/// operator in them are refused by their id in the same way, before and
/// after the node compiled them as a service.
#[test]
fn code_named_by_its_id_is_answered_the_same_whatever_the_node_has_compiled() {
    let mut chain = Chain::new("tail-calls-by-id-compiled", vec![writer()])
        .unwrap_or_else(|e| panic!("genesis: {e}"));
    let transaction = DbMode::transaction();
    let refused: Result<(), String> = Err(BY_ID_TAIL_CALL.to_string());
    let runs = |chain: &Chain, name: &str| chain.act(name, 0, Vec::new(), transaction);

    // FIRST A SERVICE OF VERSION 2, THEN NAMED BY ID.
    let tail = chain.store(&accepting(true, 11), 2).unwrap();
    let plain = chain.store(&accepting(false, 12), 2).unwrap();
    chain.give("tailfirst", &tail);
    chain.give("plainfirst", &plain);
    let before = chain.compiled();
    assert_eq!(runs(&chain, "tailfirst"), Ok(vec![1]));
    assert_eq!(runs(&chain, "plainfirst"), Ok(vec![1]));
    // (the node now holds both compiled, for version 2)
    assert_eq!(chain.compiled(), before + 2);
    assert_eq!(chain.claim(&tail), refused);
    assert_eq!(chain.compiled(), before + 2);
    assert_eq!(chain.claim(&plain), Ok(()));
    assert_eq!(chain.compiled(), before + 3);

    // FIRST NAMED BY ID, THEN A SERVICE OF VERSION 2: on a node that has
    // compiled none of it.
    let tail = chain.store(&accepting(true, 21), 2).unwrap();
    let plain = chain.store(&accepting(false, 22), 2).unwrap();
    chain.give("tailsecond", &tail);
    chain.give("plainsecond", &plain);
    let before = chain.compiled();
    assert_eq!(chain.claim(&tail), refused);
    assert_eq!(chain.compiled(), before);
    assert_eq!(chain.claim(&plain), Ok(()));
    assert_eq!(chain.compiled(), before + 1);
    // The service runs as it does on a node that checked no claim: what a
    // check by id left behind is not what a service finds either.
    assert_eq!(runs(&chain, "tailsecond"), Ok(vec![1]));
    assert_eq!(runs(&chain, "plainsecond"), Ok(vec![1]));
    assert_eq!(chain.compiled(), before + 3);
    // And by id again, now that the node holds everything compiled:
    assert_eq!(chain.claim(&tail), refused);
    assert_eq!(chain.claim(&plain), Ok(()));
    assert_eq!(chain.compiled(), before + 3);

    // CODE THAT HOLDS A VECTOR OPERATOR is refused by its id as code with a
    // tail call is, and compiles nothing either, whether or not the node
    // holds it compiled as a service.
    let no_vector: Result<(), String> = Err(NO_VECTOR.to_string());
    let two_steps = chain.store(&accepting_in_two_steps(23), 2).unwrap();
    chain.give("stepsthird", &two_steps);
    let before = chain.compiled();
    assert_eq!(chain.claim(&two_steps), no_vector);
    assert_eq!(chain.compiled(), before);
    assert_eq!(runs(&chain, "stepsthird"), Ok(Vec::new()));
    assert_eq!(chain.compiled(), before + 1);
    assert_eq!(chain.claim(&two_steps), no_vector);
    assert_eq!(chain.compiled(), before + 1);
}

/// The engine's limit of the native stack is made for a budget of at most
/// 16 MiB, the ceiling of `max_stack_bytes` (tail-calls.md, section 5). A
/// chain's limits are held to the ceiling where a block writes them, so a
/// larger budget comes into a state only another way; written into the
/// database directly here. The node runs no code under it, of version 1
/// or of version 2, and runs both at the ceiling.
#[test]
fn a_budget_above_the_ceiling_runs_no_code() {
    let chain = Chain::new(
        "tail-calls-budget",
        vec![
            service("plainone", 0, 1, TRANSACT_WAT),
            service("plaintwo", 0, 2, COUNTS_WAT),
        ],
    )
    .unwrap_or_else(|e| panic!("genesis: {e}"));
    const CEILING: u32 = 16 << 20;
    let run = |name: &str, max_stack_bytes: u32| {
        chain.run_after(name, 0, DbMode::transaction(), |bc| {
            let mut row = WasmConfigRow::default();
            row.vmOptions.max_stack_bytes = max_stack_bytes;
            let key = WasmConfigRow::key(psibase::TRANSACTION_WASM_CONFIG_TABLE);
            bc.db.kv_put(WasmConfigRow::DB, &key, &row).unwrap();
        })
    };
    for name in ["plainone", "plaintwo"] {
        assert_eq!(run(name, CEILING), Ok(()), "{name}");
        assert_eq!(
            run(name, CEILING + 1),
            Err(
                "max_stack_bytes is larger than the wasmtime engine's native stack allows"
                    .to_string()
            ),
            "{name}"
        );
    }
}

/// One number is version 2 for the node's admission and for the library
/// the services are built with, which is what `setcode` holds a named
/// version against.
#[test]
fn the_node_and_the_services_mean_the_same_version_2() {
    assert_eq!(
        psizam::admission::VM_VERSION_TAIL_CALLS,
        psibase::VM_VERSION_TAIL_CALLS
    );
    assert_eq!(psibase::VM_VERSION_TAIL_CALLS, 2);
    assert!(psizam::admission::admits_tail_calls(
        psibase::VM_VERSION_TAIL_CALLS
    ));
    assert!(!psizam::admission::admits_tail_calls(
        psibase::DEFAULT_VM_VERSION
    ));
}
