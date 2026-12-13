//! The abort rule of the host API (`doc/consensus/host-api.md`, section 4):
//! a service's abort returns to its caller, and a caller that was told of
//! an abort must itself abort. Until it does it can make no host call but
//! `abortMessage` and an event for the user interface, and if it returns
//! instead the node ends the transaction with its own cause.
//!
//! The services are written here, in the forms of the definition: `called`
//! takes five numbers and `call` answers `-size - 1` for an abort. One
//! module runs under two accounts that call each other, so that an abort
//! passes through an instance that is entered more than once.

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

/// Aborts with "no".
const LEAF_WAT: &str = r#"
(module
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (memory 1)
  (data (i32.const 16) "no")
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $abort (i32.const 16) (i32.const 2))))
"#;

/// What a service does once it is told, in the low four bits of the method.
const ABORTS: u64 = 0;
const RETURNS: u64 = 1;
const READS: u64 = 2;
const EMITS_UI: u64 = 3;
const EMITS_HISTORY: u64 = 4;
/// With this bit the service two calls above the lowest returns.
const SECOND_RETURNS: u64 = 0x1000;

/// The method's bits 4 to 7 are how many more times the two accounts call
/// each other before the last calls the leaf. A call that does not answer
/// with an abort is a trap, which no case expects.
fn mid_wat(peer: AccountNumber, leaf: AccountNumber) -> String {
    format!(
        r#"
(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (import "env" "emitEvent" (func $emit (param i32 i32 i32)))
  (import "env" "getResult" (func $getResult (param i32 i32 i32) (result i64)))
  (memory 1)
  (data (i32.const 16) "mine")
  (data (i32.const 32) "up")
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64) (param i32 i32)
    (local $depth i64) (local $what i64) (local $to i64) (local $next i64)
    (local.set $depth (i64.and (i64.shr_u (local.get $method) (i64.const 4)) (i64.const 15)))
    (local.set $what (i64.and (local.get $method) (i64.const 15)))
    (if (i64.eqz (local.get $depth))
      (then (local.set $to (i64.const {leaf})) (local.set $next (i64.const 0)))
      (else
        (local.set $to (i64.const {peer}))
        (local.set $next (i64.sub (local.get $method) (i64.const 16)))))
    (if (i64.ge_s
          (call $call (local.get $service) (local.get $to) (local.get $next)
                      (i32.const 0) (i32.const 0) (i64.const 0)
                      (i32.const 1024) (i32.const 64))
          (i64.const 0))
      (then unreachable))
    (if (i64.eqz (local.get $depth))
      (then
        (if (i64.eq (local.get $what) (i64.const {returns})) (then return))
        (if (i64.eq (local.get $what) (i64.const {reads}))
          (then (drop (call $getResult (i32.const 1024) (i32.const 64) (i32.const 0)))))
        (if (i64.eq (local.get $what) (i64.const {emits_ui}))
          (then (call $emit (i32.const 0) (i32.const 2048) (i32.const 0))))
        (if (i64.eq (local.get $what) (i64.const {emits_history}))
          (then (call $emit (i32.const 1) (i32.const 2048) (i32.const 0))))
        (call $abort (i32.const 16) (i32.const 4)))
      (else
        (if (i32.and
              (i64.ne (i64.and (local.get $method) (i64.const {second_returns})) (i64.const 0))
              (i64.eq (local.get $depth) (i64.const 2)))
          (then return))
        (call $abort (i32.const 32) (i32.const 2))))))
"#,
        leaf = leaf.value as i64,
        peer = peer.value as i64,
        returns = RETURNS,
        reads = READS,
        emits_ui = EMITS_UI,
        emits_history = EMITS_HISTORY,
        second_returns = SECOND_RETURNS,
    )
}

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

struct Chain {
    _scratch: Scratch,
    system_context: Rc<SystemContext>,
    writer: WriterPtr,
    revision: ConstRevisionPtr,
}

impl Chain {
    fn new(name: &str) -> Chain {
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
        chain.genesis();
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

    fn genesis(&mut self) {
        let service = |name: AccountNumber, flags: u64, wat: &str| GenesisService {
            service: name,
            flags,
            vmType: 0,
            vmVersion: 1,
            code: wat::parse_str(wat).unwrap(),
        };
        let (a, b, leaf) = (account("mida"), account("midb"), account("leaf"));
        let data = GenesisActionData {
            debug: None,
            memo: String::new(),
            services: vec![
                service(
                    psibase::TRANSACTION_SERVICE,
                    CodeRow::IS_PRIVILEGED,
                    TRANSACT_WAT,
                ),
                service(a, 0, &mid_wat(b, leaf)),
                service(b, 0, &mid_wat(a, leaf)),
                service(leaf, 0, LEAF_WAT),
            ],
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
        let bc = self.block();
        let (trace, result) = bc.push_transaction(trx, false, true);
        result.unwrap_or_else(|e| panic!("genesis: {e}\n{trace}"));
        let (revision, _) = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .unwrap();
        self.revision = revision;
    }

    /// The error the action `method` of `mida` ends with.
    fn error_of(&self, method: u64) -> String {
        let bc = self.block();
        let tc = TransactionContext::new(
            &bc,
            Rc::new(SignedTransaction::default()),
            DbMode::transaction(),
        );
        let _session = bc.db.start_write(self.writer.clone()).unwrap();
        let result = tc.exec_non_trx_action(
            0,
            Action {
                sender: account("mida"),
                service: account("mida"),
                method: MethodNumber::new(method),
                rawData: Vec::new(),
            },
        );
        tc.set_failed();
        result
            .expect_err("an aborting run never succeeds")
            .what()
            .to_string()
    }
}

const WENT_ON: &str = "a service went on after it was told of an abort";

fn depth(levels: u64) -> u64 {
    levels << 4
}

#[test]
fn a_caller_that_aborts_ends_with_a_services_abort() {
    let chain = Chain::new("aborts-own");
    let error = chain.error_of(ABORTS);
    assert_eq!(error, "no");
    assert!(!error.starts_with(WENT_ON), "{error}");
}

#[test]
fn a_caller_that_returns_ends_with_the_nodes_cause() {
    let chain = Chain::new("aborts-returns");
    assert!(chain.error_of(RETURNS).starts_with(WENT_ON));
}

#[test]
fn a_caller_that_makes_another_host_call_ends_with_the_nodes_cause() {
    let chain = Chain::new("aborts-reads");
    assert!(chain.error_of(READS).starts_with(WENT_ON));
}

#[test]
fn only_an_event_for_the_user_interface_is_emitted_while_aborting() {
    let chain = Chain::new("aborts-events");
    let error = chain.error_of(EMITS_UI);
    assert!(!error.starts_with(WENT_ON), "{error}");
    assert!(chain.error_of(EMITS_HISTORY).starts_with(WENT_ON));
}

/// `mida` is entered once, twice and three times when the leaf aborts, and
/// every level is told and aborts in turn.
#[test]
fn an_abort_passes_through_an_instance_that_is_entered_again() {
    let chain = Chain::new("aborts-reentry");
    for levels in [1, 2, 3, 4, 5] {
        let error = chain.error_of(depth(levels) | ABORTS);
        assert_eq!(error, "no", "{levels}");
        assert!(!error.starts_with(WENT_ON), "{levels}: {error}");
        // The chain is as it was: the next run starts clean.
    }
}

/// A level in the middle of a re-entered instance returns: nothing above it
/// runs again, the lowest entries of the same instance included.
#[test]
fn a_return_in_the_middle_of_reentry_ends_with_the_nodes_cause() {
    let chain = Chain::new("aborts-reentry-returns");
    for levels in [2, 3, 4, 5] {
        let error = chain.error_of(depth(levels) | SECOND_RETURNS);
        assert!(error.starts_with(WENT_ON), "{levels}: {error}");
    }
    // And the instances are usable by the next transaction
    let error = chain.error_of(depth(4) | ABORTS);
    assert_eq!(error, "no");
}
