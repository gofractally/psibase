//! Code version 2 on the node (`doc/consensus/tail-calls.md`): a service
//! stored under version 2 makes its tail calls; the same code is refused
//! where it is stored under version 0 or 1; verify code is stored under
//! version 0 or 1 and no other (the first block, a state delta, the verify
//! services a header names and those of a state's consensus here; a write
//! in a block by `setcode` in `system_services.rs`); and verify mode runs
//! no code of version 2.
//!
//! The rule itself, to the byte, is held by the vectors
//! (`rust/node/psizam/tests/tail_calls.rs`). Here: that the node applies it
//! to the code rows it holds.

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, BlockHeader, BlockHeaderAuthAccount, BlockHeaderCode, Claim,
    CodeByHashRow, CodeRow, Consensus, GenesisActionData, GenesisService, MethodNumber,
    SignedTransaction, StatusRow, Transaction, WasmConfigRow,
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
/// own function on a delta made here. The test in which one node joins
/// another's chain by deltas, `the_fallback_case_both_nodes_run` of
/// `psinode/tests/delta_join.rs`, does not pass on the branch this is
/// built on, for a reason that is not this rule: the refusal is not shown
/// from one node to another.)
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

/// Verify mode runs no code of version 2, with or without a tail call in
/// it. No block leads to an account that is flagged for verify mode and of
/// version 2 (the node refuses to store its row: the tests above, and
/// `the_node_stores_no_verify_code_under_version_2` of
/// `system_services.rs`), so the flag is written into the database here,
/// as only a test can.
#[test]
fn verify_mode_runs_no_code_of_version_2() {
    let chain = Chain::new(
        "tail-calls-verify",
        vec![
            service("verifyone", CodeRow::IS_VERIFY, 1, TRANSACT_WAT),
            service("plainone", 0, 1, TRANSACT_WAT),
            service("plaintwo", 0, 2, TRANSACT_WAT),
            service("tailtwo", 0, 2, COUNTS_WAT),
        ],
    )
    .unwrap_or_else(|e| panic!("genesis: {e}"));
    assert_eq!(chain.run("verifyone", 0, DbMode::verify()), Ok(()));
    // An account that is not flagged for verify mode is refused for that,
    // in the words it always was; flagged as here, one of version 1 runs.
    assert_eq!(
        chain.run("plaintwo", 0, DbMode::verify()),
        Err("service account plaintwo cannot be used in verify mode".to_string())
    );
    assert_eq!(chain.run_flagged("plainone", 0, DbMode::verify()), Ok(()));
    for name in ["plaintwo", "tailtwo"] {
        assert_eq!(
            chain.run_flagged(name, 0, DbMode::verify()),
            Err(format!(
                "service account {name} cannot be used in verify mode: \
                 its code version admits tail calls"
            )),
        );
        // Outside verify mode the version is no obstacle.
        assert_eq!(
            chain.run_flagged(name, 0, DbMode::transaction()),
            Ok(()),
            "{name}"
        );
        assert_eq!(chain.run(name, 0, DbMode::transaction()), Ok(()), "{name}");
    }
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
