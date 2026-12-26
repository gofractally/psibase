//! Code version 2 on the node (`doc/consensus/tail-calls.md`): a service
//! stored under version 2 makes its tail calls; the same code is refused
//! where it is stored under version 0 or 1; verify code is not stored
//! under version 2 (the first block and a state delta here; a write in a
//! block by `setcode` in `system_services.rs`); and verify mode runs no
//! code of version 2.
//!
//! The rule itself, to the byte, is held by the vectors
//! (`rust/node/psizam/tests/tail_calls.rs`). Here: that the node applies it
//! to the code rows it holds.

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, Claim, CodeRow, GenesisActionData, GenesisService, MethodNumber,
    SignedTransaction, Transaction,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::{ConstRevisionPtr, SharedDatabase, WriterPtr};
use psinode_native::db_mode::DbMode;
use psinode_native::prover::FixedProver;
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
/// verify mode and names version 2 (tail-calls.md, section 1).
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
/// other flags it has. The flag with version 0 or 1, and version 2 without
/// the flag, are taken.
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
/// the check every row of a delta gets.
#[test]
fn a_state_delta_brings_no_verify_code_row_of_version_2() {
    let check = |flags: u64, version: u8| {
        let row = CodeRow {
            codeNum: account("verifytwo"),
            flags,
            codeHash: [7; 32],
            vmType: 0,
            vmVersion: version,
        };
        psinode_native::native_functions::verify_native_row_of_delta(
            &psio::to_key(&row.key()),
            Some(&psio::to_pssz(&row)),
        )
        .map_err(|e| e.what())
    };
    assert_eq!(
        check(CodeRow::IS_VERIFY, 2),
        Err(format!("state delta: native table 2: {VERIFY_CODE}"))
    );
    assert_eq!(
        check(CodeRow::IS_VERIFY | CodeRow::IS_PRIVILEGED, 2),
        Err(format!("state delta: native table 2: {VERIFY_CODE}"))
    );
    assert_eq!(check(CodeRow::IS_VERIFY, 1), Ok(()));
    assert_eq!(check(CodeRow::IS_VERIFY, 0), Ok(()));
    assert_eq!(check(CodeRow::IS_PRIVILEGED, 2), Ok(()));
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
