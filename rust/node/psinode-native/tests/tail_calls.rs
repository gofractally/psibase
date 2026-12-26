//! Code version 2 on the node (`doc/consensus/tail-calls.md`): a service
//! stored under version 2 runs its tail calls in a constant stack budget;
//! the same code is refused where it is stored under version 0 or 1; and
//! verify mode runs no code of version 2.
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
        let bc = self.block();
        let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), mode);
        let _session = bc.db.start_write(self.writer.clone()).unwrap();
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

/// A million tail calls in a service of version 2: the budget of one level
/// is all they take. A million calls of the same function are stopped by
/// the budget, and a thousand are not.
#[test]
fn a_service_of_version_2_runs_its_tail_calls_in_a_constant_budget() {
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

/// The same code under versions 0 and 1: refused when it is stored, with
/// the text those versions always had for a tail call. A version the node
/// does not know is refused as before.
#[test]
fn versions_0_and_1_refuse_the_code_that_version_2_admits() {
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

/// Verify mode runs no code of version 2, with or without a tail call in
/// it: the code that checks a claim stays without tail calls whatever
/// version a chain stores code under.
#[test]
fn verify_mode_runs_no_code_of_version_2() {
    let chain = Chain::new(
        "tail-calls-verify",
        vec![
            service("verifyone", CodeRow::IS_VERIFY, 1, TRANSACT_WAT),
            service("verifytwo", CodeRow::IS_VERIFY, 2, TRANSACT_WAT),
            service("verifytail", CodeRow::IS_VERIFY, 2, COUNTS_WAT),
            service("plaintwo", 0, 2, TRANSACT_WAT),
        ],
    )
    .unwrap_or_else(|e| panic!("genesis: {e}"));
    let refused = |name: &str| {
        Err(format!(
            "service account {name} cannot be used in verify mode: its code version admits tail calls"
        ))
    };
    assert_eq!(chain.run("verifyone", 0, DbMode::verify()), Ok(()));
    assert_eq!(
        chain.run("verifytwo", 0, DbMode::verify()),
        refused("verifytwo")
    );
    assert_eq!(
        chain.run("verifytail", 0, DbMode::verify()),
        refused("verifytail")
    );
    // An account that is not flagged for verify mode is refused for that,
    // in the words it always was.
    assert_eq!(
        chain.run("plaintwo", 0, DbMode::verify()),
        Err("service account plaintwo cannot be used in verify mode".to_string())
    );
    // Outside verify mode the version is no obstacle.
    for name in ["verifyone", "verifytwo", "verifytail", "plaintwo"] {
        assert_eq!(chain.run(name, 0, DbMode::transaction()), Ok(()), "{name}");
    }
}
