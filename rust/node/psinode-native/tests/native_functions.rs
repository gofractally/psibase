//! The host functions, table-driven (plan T09): every case is a script of
//! host calls run by the conformance service (`rust/node/conformance`), and
//! what it must return, or the error it must end with, is recorded in
//! `doc/consensus/host-api-vectors/conformance.json`, which this node
//! writes (`PSIBASE_WRITE_VECTORS=1`) and every node must answer alike.
//! The scripts are `tests/data/conformance-scripts.json`: those the C++
//! `psinode` was first measured with, in the forms of
//! `doc/consensus/host-api.md`.
//!
//! There is no chain around a case: a genesis block with a `transact` that
//! does nothing (it has to exist: it is the service a chain starts with)
//! and the conformance service, and each script is a root action in
//! `transaction` mode on a producing block context, which is how a node
//! first runs a transaction it is given.

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, Claim, CodeRow, GenesisActionData, GenesisService, MethodNumber,
    SignedTransaction, Transaction, TransactionTrace,
};
use psinode_native::block_context::{BlockContext, StatedGas};
use psinode_native::db::{ConstRevisionPtr, Database, SharedDatabase, WriterPtr};
use psinode_native::db_mode::DbMode;
use psinode_native::prover::FixedProver;
use psinode_native::system_context::SystemContext;
use psinode_native::transaction_context::{ClaimDraws, ProofsOf, TransactionContext};
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::rc::Rc;

const CONFORMANCE_WASM: &[u8] = include_bytes!("../../conformance/native-conformance.wasm");
/// The same service with `writeConsole`: what a debug chain admits.
const CONFORMANCE_DEBUG_WASM: &[u8] =
    include_bytes!("../../conformance/native-conformance-debug.wasm");
const SCRIPTS: &str = include_str!("data/conformance-scripts.json");
const MAGIC: &[u8] = b"PSICONF\x02";

/// A `transact` that accepts every call and does nothing.
const TRANSACT_WAT: &str = r#"
(module
  (memory 1)
  (func (export "called") (param i64 i64 i64 i32 i32)))
"#;

/// A `transact` that runs what a transaction asks for. A transaction that
/// holds the marker `RUN!` has after it the size of a script (4 bytes)
/// and the script: the conformance service is called with it, as itself
/// (`run`), as [`Chain::run`] calls it. So a test's transaction does what
/// a script does, in a transaction a node takes or applies.
fn runs_transact() -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (memory (export "memory") 2)
  ;; (the transaction is placed at 1024 for processTransaction)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32))
  (func (export "processTransaction") (param $at i32) (param $size i32)
    (local $p i32) (local $end i32)
    (local.set $end (i32.add (local.get $at) (local.get $size)))
    (local.set $p (local.get $at))
    (block $found
      (loop $scan
        (if (i32.gt_u (i32.add (local.get $p) (i32.const 8)) (local.get $end))
          (then (return)))
        (br_if $found (i32.eq (i32.load align=1 (local.get $p)) (i32.const 0x214e5552)))
        (local.set $p (i32.add (local.get $p) (i32.const 1)))
        (br $scan)))
    (drop (call $call (i64.const {conf}) (i64.const {conf}) (i64.const {run})
      (i32.add (local.get $p) (i32.const 8))
      (i32.load align=1 (i32.add (local.get $p) (i32.const 4)))
      (i64.const 0) (i32.const 130000) (i32.const 8)))))"#,
        conf = conf().value as i64,
        run = MethodNumber::from("run").value as i64,
    ))
    .unwrap()
}

struct Chain {
    _scratch: Scratch,
    system_context: Rc<SystemContext>,
    writer: WriterPtr,
    /// The cause of the last run's failure: 0 the service's own abort,
    /// otherwise the node's code (`causes` of host-api.json; a failure
    /// whose place gave none is the node's, 12). `None`: it succeeded.
    last_cause: Option<u32>,
    revision: ConstRevisionPtr,
    /// The last block this chain made or applied.
    last: Option<psibase::Block>,
    /// Limits for proofs that no block could have written, held by hand
    /// around each block ([`Chain::hold_proofs_limits_by_hand`]).
    proofs_limits_by_hand: Option<psibase::WasmConfigRow>,
}

fn conf() -> AccountNumber {
    "conformcap".parse().unwrap()
}

/// What names the code of [`conf`] where code is named by its hash (the
/// two verify modes): the hash of the stored code the account holds.
fn conf_hash(chain: &Chain) -> psibase::Checksum256 {
    let code: CodeRow = chain
        .block()
        .db
        .kv_get(CodeRow::DB, &psibase::code_key(conf()))
        .unwrap()
        .expect("the service's code row");
    code.codeHash
}

/// Bytes as a data segment of a module's text has them.
fn wat_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("\\{byte:02x}")).collect()
}

/// THE CONTEXT OF A RUN OF THE CONFORMANCE SERVICE'S CODE IN `mode`, and
/// the action `run` with `data` that enters the code there. Outside the
/// verify modes the code is the account's, and the service names itself
/// as the sender. In the two verify modes code is named by its hash
/// (doc/consensus/claims-build.md, H.5): the action is an action by hash
/// of `code`, the hash of the stored code the account holds
/// ([`conf_hash`]); a context in the mode of a transaction's claim is
/// given ample gas ([`count_by_hash`]); and a context of the listed mode
/// has the list its check is handed (5.3), here that one code.
fn conf_run(
    bc: &Rc<BlockContext>,
    mode: DbMode,
    code: &psibase::Checksum256,
    data: Vec<u8>,
) -> (Rc<TransactionContext>, Action) {
    let run = MethodNumber::from("run");
    if !mode.verify_only {
        let tc = TransactionContext::new(bc, Rc::new(SignedTransaction::default()), mode);
        let action = Action {
            sender: conf(),
            service: conf(),
            method: run,
            rawData: data,
        };
        return (tc, action);
    }
    let tc = if mode.verify_listed {
        let list = vec![psibase::BlockHeaderAuthAccount {
            codeNum: conf(),
            codeHash: *code,
            vmType: 0,
            vmVersion: 0,
        }];
        TransactionContext::listed(bc, Rc::from(list))
    } else {
        TransactionContext::new(bc, Rc::new(SignedTransaction::default()), mode)
    };
    count_by_hash(&tc);
    (tc, psibase::action_by_hash(code, run, &data))
}

impl Chain {
    fn new(name: &str) -> Chain {
        Chain::with(name, None, CONFORMANCE_WASM).unwrap_or_else(|e| panic!("genesis: {e}"))
    }

    /// A chain whose genesis record has this debug status and this code
    /// for the conformance service, or what its genesis failed with.
    fn with(name: &str, debug: Option<bool>, conformance: &[u8]) -> Result<Chain, String> {
        Chain::with_service(name, debug, Chain::conformance_service(conformance))
    }

    /// The conformance service of a chain's first block, with this module:
    /// it calls itself in both run modes (gofractally/psibase#2416).
    fn conformance_service(module: &[u8]) -> GenesisService {
        GenesisService::of_module(
            conf(),
            CodeRow::ALLOW_SUBJECTIVE_MODE | CodeRow::ALLOW_CALLBACK_MODE,
            1,
            module,
        )
    }

    /// A chain whose first block has this record for the conformance
    /// service, or what its genesis failed with.
    fn with_service(
        name: &str,
        debug: Option<bool>,
        conformance: GenesisService,
    ) -> Result<Chain, String> {
        let transact = wat::parse_str(TRANSACT_WAT).unwrap();
        Chain::with_services(name, debug, &transact, conformance)
    }

    /// A chain whose `transact` runs the script a transaction holds
    /// ([`runs_transact`]), and whose conformance service has the
    /// privilege.
    fn running(name: &str) -> Chain {
        let mut chain = Chain::with_services(
            name,
            None,
            &runs_transact(),
            Chain::conformance_service(CONFORMANCE_WASM),
        )
        .unwrap_or_else(|e| panic!("genesis: {e}"));
        chain.set_privileged(true);
        chain
    }

    /// A chain whose first block has this module as `transact` and this
    /// record for the conformance service, or what its genesis failed with.
    fn with_services(
        name: &str,
        debug: Option<bool>,
        transact: &[u8],
        conformance: GenesisService,
    ) -> Result<Chain, String> {
        Chain::with_boot(name, debug, transact, vec![conformance], |_| Ok(()))
    }

    /// The same with these services beside `transact`, and with the rest
    /// of the first block: what `boot` pushes after the genesis action.
    fn with_boot(
        name: &str,
        debug: Option<bool>,
        transact: &[u8],
        services: Vec<GenesisService>,
        boot: impl FnOnce(&Rc<BlockContext>) -> Result<(), String>,
    ) -> Result<Chain, String> {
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
            last_cause: None,
            revision,
            last: None,
            proofs_limits_by_hand: None,
        };
        chain.genesis(debug, transact, services, boot)?;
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

    fn finish(&mut self, bc: Rc<BlockContext>) {
        // (limits held by hand are taken out before the block ends)
        if self.proofs_limits_by_hand.is_some() {
            bc.db
                .kv_remove(
                    psibase::WasmConfigRow::DB,
                    &psibase::WasmConfigRow::key(psibase::PROOF_WASM_CONFIG_TABLE),
                )
                .unwrap();
        }
        let (revision, _) = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .unwrap();
        self.revision = revision;
        self.last = Some(bc.current.borrow().clone());
        drop(bc);
        self.put_limits_held_by_hand();
    }

    /// A STATE WHOSE LIMITS FOR PROOFS NO BLOCK COULD HAVE WRITTEN, for
    /// the rules that are asked of such limits before a claim's code runs
    /// (4.3, B2a to B2d).
    ///
    /// A NODE HOLDS NO SUCH STATE. A service's write of the row is
    /// refused; so is a header that announces such limits, and a snapshot
    /// file whose state has them; and a node does not finish a block on a
    /// state that would announce them: that is its own failure
    /// (`header_validation::copy_services`,
    /// `a_state_with_limits_no_block_could_have_written_is_not_made_final`
    /// in tests/replaced_change.rs). So the row is held here BY THE NODE'S
    /// OWN HAND AROUND EACH BLOCK of this chain: it is put into the state
    /// a block starts from, with no block (where the proofs of the block's
    /// transactions are checked, and where they run), and taken out again
    /// before the block ends, so that the block announces nothing. What is
    /// asked of the limits while a block runs is what the tests that use
    /// this are about; the state itself is one no node comes to hold.
    fn hold_proofs_limits_by_hand(&mut self, limits: &psibase::WasmConfigRow) {
        assert!(self.proofs_limits_by_hand.is_none());
        self.proofs_limits_by_hand = Some(limits.clone());
        self.put_limits_held_by_hand();
    }

    fn put_limits_held_by_hand(&mut self) {
        let Some(limits) = &self.proofs_limits_by_hand else {
            return;
        };
        let database = Database::new(
            self.system_context.shared_database.clone(),
            self.revision.clone(),
        );
        let _session = database.start_write(self.writer.clone()).unwrap();
        let key = psibase::WasmConfigRow::key(psibase::PROOF_WASM_CONFIG_TABLE);
        // (the state has no row of its own that would have to be given
        // back: with none, a table has the default)
        assert!(database
            .kv_get::<psibase::WasmConfigRow, _>(psibase::WasmConfigRow::DB, &key)
            .unwrap()
            .is_none());
        database
            .kv_put(psibase::WasmConfigRow::DB, &key, limits)
            .unwrap();
        self.revision = database.get_modified_revision().unwrap();
    }

    fn genesis(
        &mut self,
        debug: Option<bool>,
        transact: &[u8],
        services: Vec<GenesisService>,
        boot: impl FnOnce(&Rc<BlockContext>) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut data = GenesisActionData {
            debug,
            memo: String::new(),
            services: vec![GenesisService::of_module(
                psibase::TRANSACTION_SERVICE,
                CodeRow::IS_PRIVILEGED,
                1,
                transact,
            )],
        };
        data.services.extend(services);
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
        let _ = trace;
        result.map_err(|e| e.what())?;
        boot(&bc)?;
        self.finish(bc);
        Ok(())
    }

    /// A context at the state the next block starts from that writes
    /// nothing, with that block begun: where a node checks the proofs of
    /// the block's transactions.
    fn proofs_block(&self) -> Rc<BlockContext> {
        let bc = BlockContext::new_read_only(&self.system_context, self.revision.clone()).unwrap();
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        bc
    }

    /// The check of all the proofs of a transaction under its budget, as
    /// a node makes it before it runs the transaction
    /// (`BlockContext::verify_proofs`, with no token): what the check
    /// left, or the text it refused the transaction with.
    fn check_proofs(
        &self,
        trx: &SignedTransaction,
    ) -> Result<psinode_native::block_context::ProofsChecked, String> {
        self.proofs_block()
            .verify_proofs(
                trx.transaction.bytes(),
                &trx.proofs,
                None,
                None,
                &[],
                StatedGas::Held,
            )
            .1
            .map_err(|e| e.what())
    }

    /// ONE TRANSACTION AS A PRODUCER TAKES IT INTO A BLOCK
    /// (`ForkDb::push_transaction`): all its proofs under its budget, on
    /// the state the block starts from; what that check left is handed to
    /// the block; then the transaction is run in it. The block is kept
    /// where the transaction was taken. The text it was refused with, by
    /// the check or by its run.
    fn take(&mut self, trx: SignedTransaction) -> Result<(), String> {
        let bc = self.block();
        let checked = self.check_proofs(&trx)?;
        let (_trace, result) = bc.push_transaction_checked(trx, checked, true, true);
        result.map_err(|e| e.what())?;
        self.finish(bc);
        Ok(())
    }

    /// The same without the check of its proofs: the transaction is run
    /// in a block with nothing said of them.
    fn take_unchecked(&mut self, trx: SignedTransaction) -> Result<(), String> {
        let bc = self.block();
        let (_trace, result) = bc.push_transaction(trx, true, true);
        result.map_err(|e| e.what())?;
        self.finish(bc);
        Ok(())
    }

    /// ONE BLOCK OF THESE TRANSACTIONS BY A PRODUCER THAT CHECKS NONE OF
    /// THEM AND SAYS IT CHECKED THEM ALL: of each it hands its block what a
    /// check would have left of a transaction that stated the whole limit
    /// and whose runs used nothing (of a transaction with no claim, one
    /// such run). So the block holds whatever its transactions do when
    /// they run, also a change of the claim gas pair that no check lets
    /// through: the blocks a node that applies them has to refuse.
    fn take_block_unchecked(&mut self, transactions: Vec<SignedTransaction>) -> Result<(), String> {
        use psinode_native::block_context::ProofsChecked;
        let bc = self.block();
        for trx in transactions {
            let claims = psio::from_pssz::<Transaction>(trx.transaction.bytes())
                .map_or(0, |t| t.claims.len());
            let said = ProofsChecked {
                id: psibase::sha256(trx.transaction.bytes()),
                gas: 0,
                budget: 0xffff,
                runs: vec![psibase::claim_gas::Run::default(); claims.max(1)],
            };
            let (_trace, result) = bc.push_transaction_checked(trx, said, true, true);
            result.map_err(|e| e.what())?;
        }
        self.finish(bc);
        Ok(())
    }

    /// A BLOCK ANOTHER CHAIN MADE, AS A NODE APPLIES IT on the state this
    /// chain is at (the two chains were built alike): the block is begun;
    /// where the node `checks`, all the proofs of each of its
    /// transactions are checked under the transaction's budget on the
    /// state before the block (`fork_db::validate_transaction_signatures`);
    /// then its transactions are run. The text the block was refused
    /// with; where it was taken the chain is at it.
    fn apply(&mut self, block: &psibase::Block, checks: bool) -> Result<(), String> {
        self.apply_as_the_door_sees_it(block, checks)
            .map_err(|e| e.what())
    }

    /// [`Chain::apply`] with the failure AS THE BLOCK'S DOOR IS GIVEN IT
    /// (`ForkDb::execute_block`): the door reads what a failure says of
    /// the block from its KIND and not from its words. An `Other` is the
    /// block's own refusal, and the block is marked invalid; an `Engine`,
    /// a `Timeout` or a `Deferred` says nothing of the block, which is
    /// left untaken and tried again; a `Storage` stops the node.
    fn apply_as_the_door_sees_it(
        &mut self,
        block: &psibase::Block,
        checks: bool,
    ) -> Result<(), psinode_native::Error> {
        let bc = BlockContext::new(
            &self.system_context,
            self.revision.clone(),
            self.writer.clone(),
            false,
        )
        .unwrap();
        bc.make_state_delta(block.header.previousDelta)?;
        bc.start_block(block.clone())?;
        let checked = if checks {
            psinode_native::fork_db::validate_transaction_signatures(
                &self.system_context,
                &bc,
                block,
                &self.revision,
            )?
            .1
        } else {
            None
        };
        bc.exec_all_in_block(checked)?;
        self.finish(bc);
        Ok(())
    }

    /// The `refBlockIndex` that names the chain's head.
    fn head_slot(&self) -> u8 {
        let status: psibase::StatusRow = self
            .block()
            .db
            .kv_get(psibase::StatusRow::DB, &psibase::status_key())
            .unwrap()
            .unwrap();
        psibase::recent_block_slots(status.head.expect("a head").header.blockNum).0
    }

    /// Gives or takes the conformance service's privilege, as `setcode`
    /// does on a chain: by rewriting its code row.
    fn set_privileged(&mut self, privileged: bool) {
        let bc = self.block();
        let mut row: CodeRow = bc
            .db
            .kv_get(CodeRow::DB, &psibase::code_key(conf()))
            .unwrap()
            .unwrap();
        // (isVerify as well, so that the service can run in verify mode.)
        // It calls itself in both run modes, which its row allows with and
        // without the privilege, as on the chain of the capture
        // (gofractally/psibase#2416).
        let run_modes = CodeRow::ALLOW_SUBJECTIVE_MODE | CodeRow::ALLOW_CALLBACK_MODE;
        row.flags = if privileged {
            CodeRow::IS_PRIVILEGED | CodeRow::IS_VERIFY | run_modes
        } else {
            run_modes
        };
        bc.db.kv_put(CodeRow::DB, &row.key(), &row).unwrap();
        self.finish(bc);
    }

    fn run(&mut self, data: Vec<u8>) -> TransactionTrace {
        self.run_usage(data).0
    }

    /// Runs one action as a C++ node runs a posted speculative run
    /// (`BlockContext::callRun`), keeps what it wrote if it succeeded, and
    /// makes a block of it. Also what the run's writes were billed.
    fn run_usage(&mut self, data: Vec<u8>) -> (TransactionTrace, psibase::StorageUsage) {
        let bc = self.block();
        let tc = TransactionContext::new(
            &bc,
            Rc::new(SignedTransaction::default()),
            DbMode::transaction(),
        );
        // (as a node's trial run: it has no check of a transaction's
        // proofs in hand, and the one rule that asks for it is not asked
        // of it; claims-build.md, 4.2, G6)
        *tc.proofs.borrow_mut() = ProofsOf::NotJudged;
        let session = bc.db.start_write(self.writer.clone()).unwrap();
        let result = tc.exec_non_trx_action(
            0,
            Action {
                sender: conf(),
                service: conf(),
                method: MethodNumber::from("run"),
                rawData: data,
            },
        );
        let mut trace = tc.take_trace();
        self.last_cause = match &result {
            Ok(()) => None,
            Err(e) => Some(match e.cause() {
                Some(cause) => cause as u32,
                None if tc.service_abort.get() => 0,
                None => 12,
            }),
        };
        match result {
            Ok(()) => session.commit().unwrap(),
            Err(e) => {
                tc.set_failed();
                psinode_native::error::fail_trace(&mut trace, &e);
                // The trace says who failed it as the context does
                assert_eq!(trace.cause.map(u32::from), self.last_cause, "{}", e.what());
                drop(session);
            }
        }
        let usage = tc.storage_usage.get();
        drop(tc);
        self.finish(bc);
        (trace, usage)
    }
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

#[test]
fn every_case_ends_as_recorded() {
    let scripts: serde_json::Value = serde_json::from_str(SCRIPTS).unwrap();
    let scripts = scripts.as_array().unwrap();
    assert!(scripts.len() >= 100, "{} scripts", scripts.len());
    let mut chain = Chain::new("conformance");
    let mut privileged = false;
    let mut cases = Vec::new();
    let mut errors = 0;
    for script in scripts {
        if script["privileged"].as_bool().unwrap() != privileged {
            privileged = !privileged;
            chain.set_privileged(privileged);
        }
        let data = script["data"].as_str().unwrap();
        let trace = chain.run(unhex(data));
        let error = trace.error_text();
        errors += usize::from(error.is_some());
        // (the return value of an action that failed is what it had set
        // before it failed)
        cases.push(serde_json::json!({
            "name": script["name"],
            "privileged": privileged,
            "data": data,
            "cause": chain.last_cause,
            "error": error,
            "retval": hex(&trace.action_traces[0].raw_retval),
        }));
    }
    let text = serde_json::to_string_pretty(&serde_json::json!({
        "what": "Scripts of the host API conformance service (rust/node/conformance: the operations are in the head of its src/lib.rs) and what a node answers for each: the action's return value, or the error it ends with: `cause` is 0 for the service's own abort and otherwise the node's code (`causes` of host-api.json), and `error` is the text, which a release node does not hand out for a node cause. The chain is a genesis block with a transact that does nothing and the service as account conformcap; each script is the arguments of one action conformcap::run sent by conformcap, run as a transaction, in the order given on the one chain (a row a script wrote is there for the next); `privileged` says whether the service's code row has the privileged flag (and isVerify) for it. Written by the Rust node (PSIBASE_WRITE_VECTORS=1).",
        "cases": cases,
    }))
    .unwrap()
        + "\n";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/host-api-vectors/conformance.json");
    if std::env::var_os("PSIBASE_WRITE_VECTORS").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let recorded = std::fs::read_to_string(&path).unwrap_or_default();
    println!("{} cases, {errors} of them end with an error", cases.len());
    assert!(
        recorded == text,
        "doc/consensus/host-api-vectors/conformance.json is not what the node does (PSIBASE_WRITE_VECTORS=1 writes it)"
    );
}

/// The chain's debug status (host-api.md, section 6): the genesis record's,
/// copied to the status row, changed by no write; `writeConsole` is
/// imported by the services of a debug chain only.
#[test]
fn write_console_is_imported_on_a_debug_chain_only() {
    const REFUSED: &str =
        "native WASM imports env.writeConsole, which only a service of a debug chain may";
    const FIXED: &str = "the chain's debug status does not change";
    const REST_NOT_WRITTEN: &str = "a service writes only the pending change and the root of \
         events of the status row: the rest is the node's";
    let word = |data: &mut Vec<u8>, n: u32| data.extend_from_slice(&n.to_le_bytes());
    let bytes = |data: &mut Vec<u8>, b: &[u8]| {
        data.extend_from_slice(&(b.len() as u32).to_le_bytes());
        data.extend_from_slice(b);
    };
    // kvOpen native (2), read and write, then one put
    let put = |key: &[u8], value: &[u8]| {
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
    };
    let status = |chain: &Chain| -> psibase::StatusRow {
        let bc = chain.block();
        bc.db
            .kv_get(psibase::StatusRow::DB, &psibase::status_key())
            .unwrap()
            .unwrap()
    };
    let status_key = psio::to_key(&psibase::status_key());
    let code_row = psibase::CodeByHashRow::of_module(CONFORMANCE_DEBUG_WASM, 0, 1);
    let set_code = put(&psio::to_key(&code_row.key()), &psio::to_pssz(&code_row));

    // A genesis service that imports it, on a chain that is not one
    for debug in [None, Some(false)] {
        let refused = Chain::with("debug-refused", debug, CONFORMANCE_DEBUG_WASM).err();
        assert_eq!(refused.as_deref(), Some(REFUSED), "{debug:?}");
    }

    // A chain that is not a debug chain: the row says so, code that
    // imports writeConsole is not set, and no write makes it one
    let mut chain = Chain::new("debug-off");
    chain.set_privileged(true);
    assert!(!status(&chain).is_debug());
    assert_eq!(
        chain.run(set_code.clone()).error_text().as_deref(),
        Some(REFUSED)
    );
    let mut row = status(&chain);
    assert_eq!(
        chain
            .run(put(&status_key, &psio::to_pssz(&row)))
            .error_text(),
        None
    );
    // (Absent is false. The member is the node's to write all the same:
    // a put that says "false" where the row has nothing is refused as
    // any put of a member that is the node's, tests/replaced_change.rs.)
    row.debug = Some(false);
    assert_eq!(
        chain
            .run(put(&status_key, &psio::to_pssz(&row)))
            .error_text()
            .as_deref(),
        Some(REST_NOT_WRITTEN)
    );
    row.debug = Some(true);
    assert_eq!(
        chain
            .run(put(&status_key, &psio::to_pssz(&row)))
            .error_text()
            .as_deref(),
        Some(FIXED)
    );
    assert!(!status(&chain).is_debug());

    // A debug chain: the genesis service is admitted and writes to the
    // console, code that imports it is set, and no write ends the status
    let mut chain = Chain::with("debug-on", Some(true), CONFORMANCE_DEBUG_WASM).unwrap();
    chain.set_privileged(true);
    assert!(status(&chain).is_debug());
    let mut console = MAGIC.to_vec();
    word(&mut console, 3);
    bytes(&mut console, b"hello");
    assert_eq!(chain.run(console).error_text(), None);
    assert_eq!(chain.run(set_code).error_text(), None);
    let mut row = status(&chain);
    assert_eq!(
        chain
            .run(put(&status_key, &psio::to_pssz(&row)))
            .error_text(),
        None
    );
    for debug in [None, Some(false)] {
        row.debug = debug;
        assert_eq!(
            chain
                .run(put(&status_key, &psio::to_pssz(&row)))
                .error_text()
                .as_deref(),
            Some(FIXED)
        );
    }
    assert!(status(&chain).is_debug());
}

/// The data of a run of the conformance service that opens the native
/// database to read and write and puts one row.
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

/// Stored code (doc/consensus/claims.md, section 5): a code row holds one
/// Brotli stream that inflates to exactly the size the row states, within
/// the limit, or the write fails and its transaction with it. The cases
/// are those of `stored-code.json`, which the C++ node reads too. The
/// first block's code is held to the same.
#[test]
fn a_code_row_is_held_to_the_size_stated_for_it() {
    const ABOVE: &str = "the code states a size above the limit for a module";
    const OTHER_SIZE: &str = "the code does not inflate to the size stated for it";
    const NOT_A_STREAM: &str = "the code is not one complete Brotli stream";
    const AFTER_THE_END: &str = "bytes follow the end of the code's Brotli stream";
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/stored-code.json"
    ))
    .unwrap();
    // The limit: the file's, the library's, and the ceiling of the
    // engine's own limit for a module are one number.
    let ceiling = psizam::admission::VmOptions::MEMBERS
        .iter()
        .find(|member| member.name == "max_module_bytes")
        .unwrap()
        .ceiling;
    assert_eq!(psibase::MAX_INFLATED_CODE, ceiling);
    assert_eq!(file["limit"].as_u64(), Some(u64::from(ceiling)));
    let mut chain = Chain::new("stored-code");
    chain.set_privileged(true);
    let row_of = |code: &[u8], stated: u32, vm_type: u8| {
        let row = psibase::CodeByHashRow {
            codeHash: psibase::sha256(code),
            vmType: vm_type,
            vmVersion: 1,
            inflatedSize: stated,
            code: code.to_vec(),
        };
        native_put(&psio::to_key(&row.key()), &psio::to_pssz(&row))
    };

    // The vector's cases, as rows of a kind of code the chain does not run
    // (vmType 1): held to the stream and the size, and to nothing else.
    let (mut taken, mut refused) = (0, 0);
    for case in file["stated"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let code = unhex(case["code"].as_str().unwrap());
        let stated = u32::try_from(case["inflatedSize"].as_u64().unwrap()).unwrap();
        let error = chain.run(row_of(&code, stated, 1)).error_text();
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                assert_eq!(error, None, "{name}");
                taken += 1;
            }
            "refused" => {
                // The text is the file's: the same in both nodes.
                assert_eq!(error.as_deref(), case["why"].as_str(), "{name}");
                assert!(case["why"].is_string(), "{name}");
                refused += 1;
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert!(
        taken >= 4 && refused >= 18,
        "{taken} accepted, {refused} refused"
    );

    // A row's own checks come first, in their order: its form, its hash,
    // its key, the limit; then its code. Every refused row of the file is
    // wrong in one of them and holds code that is no stream.
    let mut texts = std::collections::BTreeSet::new();
    for case in file["rows"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let key = unhex(case["key"].as_str().unwrap());
        let value = unhex(case["value"].as_str().unwrap());
        let error = chain.run(native_put(&key, &value)).error_text();
        match case["outcome"].as_str().unwrap() {
            "accepted" => assert_eq!(error, None, "{name}"),
            "refused" => {
                assert_eq!(error.as_deref(), case["why"].as_str(), "{name}");
                texts.insert(error.unwrap());
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert_eq!(texts.len(), 5, "form, hash, key, limit, stream: {texts:?}");

    // The file's streams, good and damaged, as such rows: a stream that is
    // code is taken at its size, and one that is not is taken at no size
    // (the sizes tried: nothing, those of the file's two small modules,
    // the stream's own length).
    let (mut taken, mut refused) = (0, 0);
    for case in file["streams"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let code = unhex(case["code"].as_str().unwrap());
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                let size = u32::try_from(case["inflatedSize"].as_u64().unwrap()).unwrap();
                assert_eq!(
                    chain.run(row_of(&code, size, 1)).error_text(),
                    None,
                    "{name}"
                );
                taken += 1;
            }
            "refused" => {
                for stated in [0, 16, 41, code.len() as u32] {
                    let error = chain.run(row_of(&code, stated, 1)).error_text();
                    assert!(
                        matches!(
                            error.as_deref(),
                            Some(OTHER_SIZE | NOT_A_STREAM | AFTER_THE_END)
                        ),
                        "{name}, stated {stated}: {error:?}"
                    );
                }
                refused += 1;
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert!(
        taken >= 13 && refused >= 13,
        "{taken} accepted, {refused} refused"
    );

    // The limit itself may be stated (the stream is then held to it), and
    // one byte above it is refused before anything is inflated.
    let empty = unhex("06");
    assert_eq!(
        chain
            .run(row_of(&empty, psibase::MAX_INFLATED_CODE, 1))
            .error_text()
            .as_deref(),
        Some(OTHER_SIZE)
    );
    assert_eq!(
        chain
            .run(row_of(&empty, psibase::MAX_INFLATED_CODE + 1, 1))
            .error_text()
            .as_deref(),
        Some(ABOVE)
    );

    // The file's row: code the chain runs, under version 1. The node
    // takes exactly that key and value.
    let (key, value) = (
        unhex(file["row"]["key"].as_str().unwrap()),
        unhex(file["row"]["value"].as_str().unwrap()),
    );
    assert_eq!(chain.run(native_put(&key, &value)).error_text(), None);
    let stored: psibase::CodeByHashRow = psio::from_pssz(&value).unwrap();
    assert_eq!((stored.vmType, stored.vmVersion), (0, 1));
    assert_eq!(psio::to_key(&stored.key()), key);

    // A module the chain runs: the same, and then the admission rule.
    let module = CONFORMANCE_WASM;
    let size = module.len() as u32;
    let code = psibase::compress_code_quick(module);
    assert_eq!(chain.run(row_of(&code, size, 0)).error_text(), None);
    for wrong in [size - 1, size + 1, 0] {
        assert_eq!(
            chain.run(row_of(&code, wrong, 0)).error_text().as_deref(),
            Some(OTHER_SIZE),
            "{wrong} stated for {size}"
        );
    }
    assert_eq!(
        chain
            .run(row_of(&code, psibase::MAX_INFLATED_CODE + 1, 0))
            .error_text()
            .as_deref(),
        Some(ABOVE)
    );
    // The module as it was built, not compressed, is not code.
    let plain = chain.run(row_of(module, size, 0)).error_text();
    assert!(
        matches!(plain.as_deref(), Some(NOT_A_STREAM) | Some(OTHER_SIZE)),
        "{plain:?}"
    );
    // Bytes that are no module, compressed and at their size: the stream
    // and the size are right, and admission refuses them.
    let no_module = psibase::compress_code_quick(b"not a module");
    let admission = chain
        .run(row_of(&no_module, 12, 0))
        .error_text()
        .expect("bytes that are no module are not admitted");
    assert!(
        ![ABOVE, OTHER_SIZE, NOT_A_STREAM].contains(&admission.as_str()),
        "{admission}"
    );
    assert_eq!(chain.run(row_of(&no_module, 12, 1)).error_text(), None);

    // The first block: its services' code is held to the same.
    let service = |stated: u32| GenesisService {
        inflatedSize: stated,
        ..Chain::conformance_service(module)
    };
    assert!(Chain::with_service("stored-code-first", None, service(size)).is_ok());
    for (wrong, why) in [
        (size + 1, OTHER_SIZE),
        (size - 1, OTHER_SIZE),
        (psibase::MAX_INFLATED_CODE + 1, ABOVE),
    ] {
        let refused = Chain::with_service("stored-code-first-refused", None, service(wrong)).err();
        assert_eq!(refused.as_deref(), Some(why), "{wrong} stated for {size}");
    }
    let plain = GenesisService {
        code: module.to_vec(),
        ..Chain::conformance_service(module)
    };
    let refused = Chain::with_service("stored-code-first-plain", None, plain).err();
    assert!(
        matches!(refused.as_deref(), Some(NOT_A_STREAM) | Some(OTHER_SIZE)),
        "{refused:?}"
    );
}

/// The data of a run of the conformance service that opens the native
/// database to read and write and removes one row.
fn native_remove(key: &[u8]) -> Vec<u8> {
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
    word(&mut data, 17);
    word(&mut data, 2);
    bytes(&mut data, key);
    data
}

/// Storage billing of stored code (doc/consensus/claims.md, section 5;
/// storage-billing.md): a code row is counted as its key and the larger of
/// its value's length and 4 times the size its code inflates to, when it
/// is written where no row was, and nothing is taken off when it is
/// removed or written over. A stream that
/// carries bytes which give no output is counted by its length: nothing is
/// stored for less than its bytes.
#[test]
fn a_code_row_is_counted_as_four_times_what_it_inflates_to() {
    let mut chain = Chain::new("stored-code-counted");
    chain.set_privileged(true);
    let none = psibase::StorageUsage {
        objectiveAdded: 0,
        objectiveRemoved: 0,
        writeOnlyAdded: 0,
        writeOnlyRemoved: 0,
    };
    // The sizes and what each is counted as are the vector file's: the
    // node's count is held to numbers a third reading of the rule wrote.
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/stored-code.json"
    ))
    .unwrap();
    let cases = file["counted"].as_array().unwrap();
    assert!(cases.len() >= 13);
    let (mut by_value, mut by_size) = (0, 0);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let size = case["inflatedSize"].as_u64().unwrap() as usize;
        // (a kind of code the chain does not run: no admission rule)
        let stored = match case["code"].as_str() {
            // the stream is the file's
            Some(code) => psibase::CodeByHashRow::of_code(unhex(code), size as u32, 1, 1),
            // a larger module: any stream that is not longer than 4 times it
            None => psibase::CodeByHashRow::of_module(&vec![7u8; size], 1, 1),
        };
        let key = psio::to_key(&stored.key());
        let value = psio::to_pssz(&stored);
        assert_eq!(case["keyLen"].as_u64(), Some(key.len() as u64), "{name}");
        match case["valueLen"].as_u64() {
            Some(len) => assert_eq!(len, value.len() as u64, "{name}"),
            None => assert!(value.len() <= 4 * size, "{name}"),
        }
        if value.len() >= 4 * size {
            by_value += 1;
        } else {
            by_size += 1;
        }
        let by_its_size = value.len() < 4 * size;
        let size = name;
        let counted = case["counted"].as_u64().unwrap();
        // (where 4 times the size is the larger, the row's own length
        // would count less)
        assert_eq!(
            counted != psibase::storage_cost(key.len() as u64, value.len() as u64),
            by_its_size,
            "{size}"
        );
        let (trace, usage) = chain.run_usage(native_put(&key, &value));
        assert_eq!(trace.error_text(), None, "{size}");
        assert_eq!(
            usage,
            psibase::StorageUsage {
                objectiveAdded: counted,
                ..none.clone()
            },
            "{size}: written"
        );
        // the same row again: nothing is added
        let (trace, usage) = chain.run_usage(native_put(&key, &value));
        assert_eq!(trace.error_text(), None, "{size}");
        assert_eq!(usage, none, "{size}: written again");
        // REMOVED: NOTHING IS COUNTED. Code is shared between the accounts
        // that run it, and the one that lets go of it last is not counted
        // the removal of what another's upload was counted for (the file's
        // `removed`, which is 0 for every row of code).
        let removed = case["removed"].as_u64().unwrap();
        assert_eq!(removed, 0, "{size}");
        let (trace, usage) = chain.run_usage(native_remove(&key));
        assert_eq!(trace.error_text(), None, "{size}");
        assert_eq!(
            usage,
            psibase::StorageUsage {
                objectiveRemoved: removed,
                ..none.clone()
            },
            "{size}: removed"
        );
        // (and it is gone: written again, it is counted again)
        let (trace, usage) = chain.run_usage(native_put(&key, &value));
        assert_eq!(trace.error_text(), None, "{size}");
        assert_eq!(
            usage.objectiveAdded, counted,
            "{size}: written after it was removed"
        );
        assert_eq!(chain.run(native_remove(&key)).error_text(), None, "{size}");
    }
    // Both sides of the rule were among the cases.
    assert!(
        by_value >= 6 && by_size >= 6,
        "{by_value} by value, {by_size} by size"
    );
    // CODE OF THE KIND THE CHAIN RUNS (vmType 0). The rows above are of a
    // kind it does not run and pass no admission; this one is admitted
    // before it is counted, which is another path through the write. It
    // is counted once by its size, and the same row written again, in a
    // later block, over the row that is there, is counted nothing more.
    // (The node program written in C++ read the old row's count after the
    // checks on exactly this path; found by reading, and this is the case
    // its test is a twin of.) The module is the chain's own service, which
    // a chain that is not a debug chain admits, compressed the other way:
    // other bytes, so another id, and a row the first block did not store.
    let run = psibase::CodeByHashRow::of_code(
        psibase::compress_code(CONFORMANCE_WASM),
        CONFORMANCE_WASM.len() as u32,
        0,
        1,
    );
    let first_block = psibase::CodeByHashRow::of_module(CONFORMANCE_WASM, 0, 1);
    assert_ne!(run.codeHash, first_block.codeHash);
    let (key, value) = (psio::to_key(&run.key()), psio::to_pssz(&run));
    let counted = psibase::storage_cost(
        key.len() as u64,
        (value.len() as u64).max(4 * CONFORMANCE_WASM.len() as u64),
    );
    let (trace, usage) = chain.run_usage(native_put(&key, &value));
    assert_eq!(trace.error_text(), None);
    assert_eq!(
        usage,
        psibase::StorageUsage {
            objectiveAdded: counted,
            ..none.clone()
        },
        "code the chain runs: written"
    );
    for _ in 0..2 {
        let (trace, usage) = chain.run_usage(native_put(&key, &value));
        assert_eq!(trace.error_text(), None);
        assert_eq!(usage, none, "code the chain runs: written again");
    }
    let (trace, usage) = chain.run_usage(native_remove(&key));
    assert_eq!(trace.error_text(), None);
    assert_eq!(usage, none, "code the chain runs: removed");
    // A row that is not code is counted when it is removed, as ever: the
    // account's code row (table 2) beside it.
    let account = psibase::CodeRow {
        codeNum: psibase::AccountNumber::new(0x7777),
        flags: 0,
        codeHash: Default::default(),
        vmType: 0,
        vmVersion: 0,
    };
    let (key, value) = (psio::to_key(&account.key()), psio::to_pssz(&account));
    let cost = psibase::storage_cost(key.len() as u64, value.len() as u64);
    let (trace, usage) = chain.run_usage(native_put(&key, &value));
    assert_eq!(trace.error_text(), None);
    assert_eq!(usage.objectiveAdded, cost);
    let (trace, usage) = chain.run_usage(native_remove(&key));
    assert_eq!(trace.error_text(), None);
    assert_eq!(
        usage,
        psibase::StorageUsage {
            objectiveRemoved: cost,
            ..none.clone()
        }
    );
}

/// The data of a run of the conformance service that opens the native
/// database to read and write and removes every row from `lower` up to
/// `upper` (kvRemoveRange).
fn native_remove_range(lower: &[u8], upper: &[u8]) -> Vec<u8> {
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
    word(&mut data, 19);
    word(&mut data, 2);
    bytes(&mut data, lower);
    bytes(&mut data, upper);
    word(&mut data, 0);
    word(&mut data, 100);
    data
}

/// The data of a run of the conformance service that opens the native
/// database to read and write and puts these rows, one after the other,
/// each under its condition (`flags` of kvPut: 0 always, 1 where there is
/// no row, 2 where there is one).
fn native_puts(rows: &[(&[u8], &[u8], u32)]) -> Vec<u8> {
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
    for (key, value, flags) in rows {
        word(&mut data, 16);
        word(&mut data, 2);
        bytes(&mut data, key);
        bytes(&mut data, value);
        word(&mut data, *flags);
    }
    data
}

/// NO CODE IS BOUND (doc/consensus/claims-build.md, H.4; H.8, test 6). A
/// claim names the code that checks it by the whole hash of that code, so
/// a chain keeps no record of what a shorter name stands for: 31 is the
/// number of no table of `native`. The first block stores the code of its
/// services and a service stores code, and neither leaves a row under
/// that number. A service's put there is refused as a put in any table
/// the node does not know; so is its removal of a row there; and so is a
/// row there in a state delta, whatever its bytes.
#[test]
fn no_code_is_bound() {
    use psibase::{CodeByHashRow, DbId};
    const UNKNOWN: &str = "Unrecognized key in nativeConstrained";
    let mut chain = Chain::new("no-code-bound");
    chain.set_privileged(true);
    // Every key of `native` that begins with the number 31.
    let under_31 = |chain: &Chain| -> Vec<Vec<u8>> {
        let bc = chain.block();
        let mut keys = Vec::new();
        let mut key = vec![0u8, 31];
        while let Some(found) = bc.db.kv_greater_equal_raw(DbId::Native, &key, 2).unwrap() {
            keys.push(found.key.clone());
            key = found.key;
            key.push(0);
        }
        keys
    };
    let none: Vec<Vec<u8>> = Vec::new();

    // THE FIRST BLOCK stored the code of its two services.
    assert_eq!(under_31(&chain), none, "after the first block");

    // A SERVICE STORES CODE (of a kind the chain does not run, vmType 1:
    // no admission rule): the code row is there, and no row beside it.
    let code = CodeByHashRow::of_module(b"code a service stores", 1, 1);
    let (code_key, code_value) = (psio::to_key(&code.key()), psio::to_pssz(&code));
    let put = chain.run(native_put(&code_key, &code_value));
    assert_eq!(put.error_text(), None);
    assert!(chain
        .block()
        .db
        .kv_get_raw(DbId::Native, &code_key)
        .unwrap()
        .is_some());
    assert_eq!(under_31(&chain), none, "after a code row's put");

    // A row as a node once kept one there for that code: under the
    // number, the index and the first 8 bytes of the hash, those 8 bytes
    // and the hash. And bytes of no form, under the number and the index.
    let mut old_key = vec![0u8, 31, 0];
    old_key.extend_from_slice(&code.codeHash[..8]);
    let mut old_row = code.codeHash[..8].to_vec();
    old_row.extend_from_slice(&code.codeHash[..]);
    assert_eq!((old_key.len(), old_row.len()), (11, 40));
    let rows: [(&[u8], &[u8]); 2] = [(&old_key, &old_row), (&[0, 31, 0], b"any bytes")];

    // A SERVICE'S PUT THERE IS REFUSED AS AN UNKNOWN TABLE, privileged or
    // not, whether or not the put's condition holds (1: where no row is;
    // 2: where one is).
    for privileged in [true, false] {
        chain.set_privileged(privileged);
        for (key, value) in rows {
            for condition in [0, 1, 2] {
                let error = chain
                    .run(native_puts(&[(key, value, condition)]))
                    .error_text();
                // (a service without the privilege does not open `native`
                // to write at all)
                if privileged {
                    assert_eq!(error.as_deref(), Some(UNKNOWN), "condition {condition}");
                } else {
                    assert!(error.is_some(), "condition {condition}");
                }
            }
        }
        assert_eq!(under_31(&chain), none);
    }

    // A SERVICE'S REMOVAL THERE IS REFUSED THE SAME WAY. Of a key with no
    // row nothing is asked, and no put leaves a row there (above): so each
    // of the two rows is written straight into the database, as the
    // database of a node that bound ids held it, and a service removes
    // it, by its key and by a range that holds it alone. Each time the
    // removal is refused and the row is as it was. (A service without the
    // privilege does not open `native` to write at all.)
    chain.set_privileged(true);
    for (key, value) in rows {
        let bc = chain.block();
        bc.db.kv_put_raw(DbId::Native, key, value).unwrap();
        chain.finish(bc);
        let mut past = key.to_vec();
        past.push(0);
        for (how, removal) in [
            ("kvRemove", native_remove(key)),
            ("kvRemoveRange", native_remove_range(key, &past)),
        ] {
            assert_eq!(
                chain.run(removal).error_text().as_deref(),
                Some(UNKNOWN),
                "{how} of {key:?}"
            );
            assert_eq!(
                chain
                    .block()
                    .db
                    .kv_get_raw(DbId::Native, key)
                    .unwrap()
                    .as_deref(),
                Some(value),
                "{how} of {key:?}"
            );
        }
        // (the row leaves as it came, for what is asked after it)
        let bc = chain.block();
        bc.db.kv_remove_raw(DbId::Native, key).unwrap();
        chain.finish(bc);
    }
    assert_eq!(under_31(&chain), none);

    // A STATE DELTA'S ROW THERE IS REFUSED THE SAME WAY: the check every
    // row of `native` in a delta goes through, for a put of each of the
    // two rows and for a removal.
    let of_delta = psinode_native::native_functions::verify_native_row_of_delta;
    for (key, value) in rows {
        for value in [Some(value), None] {
            assert_eq!(
                of_delta(key, value).err().map(|e| e.to_string()),
                Some(format!("state delta: native table 31: {UNKNOWN}")),
                "key {key:?}, {} bytes",
                value.map_or(0, |v| v.len())
            );
        }
    }
}

/// A checker for the test below: a module whose `called` is `body`. At
/// address 0 its memory holds the bytes 01 00 and the text "no".
fn checker(body: &str) -> Vec<u8> {
    checker_with("", body)
}

/// The same with more of a module before `called`: `items` (a start
/// function, a `start` export).
fn checker_with(items: &str, body: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "getResult" (func $getResult (param i32 i32 i32) (result i64)))
  (import "env" "sha256" (func $sha256 (param i32 i32 i32)))
  (import "env" "importHandles" (func $importHandles (param i32 i32) (result i64)))
  (import "env" "exportHandles" (func $exportHandles (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01\00no")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  {items}
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64) (param i32 i32)
    {body}))"#
    ))
    .unwrap()
}

/// A TRANSACTION'S CLAIM IS CHECKED BY THE CODE ITS HASH NAMES
/// (doc/consensus/claims-build.md, 3.2 and H.3). The 32 bytes of a claim
/// are the hash of code (of the stored, compressed module), not an
/// account: the node finds a stored row of that hash, runs it under the
/// strict profile with no account, no name and no flag, and takes the
/// claim only where it returns the one byte 01. All 32 bytes name the
/// code: code whose hash begins as the claim's does is other code.
#[test]
fn a_transactions_claim_is_checked_by_the_code_its_hash_names() {
    use psibase::{CodeByHashRow, StatusRow, Tapos};
    const NO_CODE: &str = "a transaction's claim names no code";
    const NOT_HELD: &str = "the claim names code this chain does not hold";
    const NOT_ACCEPTED: &str = "the claim's code did not accept the proof";
    const CALLS_NOT_HELD: &str = "verify code calls code this chain does not hold";
    const OTHER_SENDER: &str = "service is not authorized to call as another sender";
    const SERVICE_0: &str = "an action that names code by its hash has service 0";
    const THE_HASH: &str =
        "an action that names code has the code's 32-byte hash before its arguments";
    const NO_DATABASE: &str = "service may not open databases";
    const NOT_ADMITTED_FOR_PROOFS: &str = "native WASM exceeds max_pages: 2 is more than 1";
    let _tokens = token_tests();
    let mut chain = Chain::new("claim-by-hash");
    chain.set_privileged(true);
    // The transaction of one claim that names `verifier`, for the chain's
    // head now. A check of it made later is a check of the same action, as
    // long as the block it names is in the chain's record.
    let claim_of =
        |chain: &Chain, verifier: psibase::Checksum256, proof: &[u8]| -> Rc<SignedTransaction> {
            let bc = chain.block();
            let status: StatusRow = bc
                .db
                .kv_get(StatusRow::DB, &psibase::status_key())
                .unwrap()
                .unwrap();
            let head = status.head.expect("a head").header.blockNum;
            let transaction = Transaction {
                tapos: Tapos {
                    refBlockIndex: psibase::recent_block_slots(head).0,
                    // (ample for every checker here: this test is of what a
                    // claim's code is, not of its budget)
                    claimBudget: one_claim_budget(),
                    ..Default::default()
                },
                actions: vec![Action {
                    sender: conf(),
                    service: conf(),
                    ..Default::default()
                }],
                claims: vec![Claim {
                    verifier,
                    rawData: b"a key".to_vec(),
                }],
            };
            Rc::new(SignedTransaction {
                transaction: psio::pssz::Nested::new(&transaction).unwrap(),
                proofs: vec![proof.to_vec()],
                subjectiveData: None,
            })
        };
    // The check of that claim against the chain's head, as a node checks a
    // transaction's proof, with the token the node has for it (zeros:
    // none): the error or None where the claim is taken, and whether the
    // node went to run the claim's code (the check then leaves the trace of
    // the claim's action; a token that stood for the run leaves none).
    let check_with =
        |chain: &Chain, trx: &Rc<SignedTransaction>, token: &[u8; 32]| -> (Option<String>, bool) {
            let bc = chain.block();
            let (traces, result) = bc.verify_proofs(
                trx.transaction.bytes(),
                &trx.proofs,
                None,
                None,
                &[(*token).into()],
                StatedGas::Held,
            );
            (
                result.err().map(|e| e.what()),
                traces.iter().any(|trace| !trace.action_traces.is_empty()),
            )
        };
    let check = |chain: &Chain, verifier: psibase::Checksum256| {
        check_with(chain, &claim_of(chain, verifier, b"a proof"), &[0u8; 32]).0
    };
    // A node's own pre-check of that claim: the claim's action run as a
    // posted verify row on the chain's head. The token it leaves, and what
    // the run ended with.
    let pre_check = |chain: &Chain, trx: &Rc<SignedTransaction>| -> ([u8; 32], Option<String>) {
        let bc = chain.block();
        let id = psibase::sha256(trx.transaction.bytes());
        let signed = bc.signed_hash_of(trx.transaction.bytes(), &id).unwrap();
        let row = psibase::RunRow {
            id: 1,
            mode: psibase::RunMode::VERIFY,
            maxTime: psibase::MicroSeconds::from_ticks(5_000_000),
            action: psibase::make_verify_for(trx, &signed, 0).unwrap(),
            continuation: psibase::ServiceMethod::new(conf(), MethodNumber::from("done")),
        };
        let done = psinode_native::run_queue::run_action(&bc, &row, None, None);
        (
            done.token
                .map_err(|e| e.what())
                .expect("a token")
                .try_into()
                .expect("a token of 32 bytes"),
            done.trace.error.map(|e| e.to_string()),
        )
    };
    // The other entry to the check of a claim (`exec_verify_proof`)
    let entry = |chain: &Chain, verifier: psibase::Checksum256| -> Option<String> {
        let bc = chain.block();
        let tc =
            TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), DbMode::verify());
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        tc.count_claim(AMPLE_GAS, ClaimDraws::NOTHING);
        tc.exec_verify_proof(
            &[0u8; 32].into(),
            Claim {
                verifier,
                rawData: b"a key".to_vec(),
            },
            b"a proof".to_vec(),
        )
        .err()
        .map(|e| e.what())
    };
    // Stores a module as code the chain runs, under a version; its row.
    let store = |chain: &mut Chain, module: &[u8], vm_version: u8| -> CodeByHashRow {
        let row = CodeByHashRow::of_module(module, 0, vm_version);
        let put = native_put(&psio::to_key(&row.key()), &psio::to_pssz(&row));
        assert_eq!(chain.run(put).error_text(), None);
        row
    };
    let hash_of = |row: &CodeByHashRow| row.codeHash;
    let returns = |len: u32| format!("(call $setRetval (i32.const 0) (i32.const {len}))");

    // RETURNS TRUE: taken, by its hash. No account holds the code and none
    // has the flag of a verify service: the row alone is enough.
    let accepts = store(&mut chain, &checker(&returns(1)), 0);
    assert_eq!(check(&chain, hash_of(&accepts)), None);

    // ONLY A RETURNED TRUE ACCEPTS: nothing returned, the byte 00, two
    // bytes, are refused; an abort is refused with the checker's text.
    let nothing = store(&mut chain, &checker(""), 0);
    assert_eq!(
        check(&chain, hash_of(&nothing)).as_deref(),
        Some(NOT_ACCEPTED)
    );
    let zero = store(
        &mut chain,
        &checker("(call $setRetval (i32.const 1) (i32.const 1))"),
        0,
    );
    assert_eq!(check(&chain, hash_of(&zero)).as_deref(), Some(NOT_ACCEPTED));
    let two = store(&mut chain, &checker(&returns(2)), 0);
    assert_eq!(check(&chain, hash_of(&two)).as_deref(), Some(NOT_ACCEPTED));
    let aborts = store(
        &mut chain,
        &checker("(call $abort (i32.const 2) (i32.const 2))"),
        0,
    );
    assert_eq!(check(&chain, hash_of(&aborts)).as_deref(), Some("no"));

    // BEFORE `called`, THE SAME ACTION: the first time a check enters a
    // code the node runs the module's start function and then its `start`
    // export, handed 0 (code named by its hash has no number). What either
    // leaves with
    // `setRetval` is the action's value unless `called` sets another, and
    // an abort in either refuses the claim. FOUND by the second reading:
    // the text named the start function and not the export, and neither
    // had a case.
    let in_start = "(func $init (call $setRetval (i32.const 0) (i32.const 1))) (start $init)";
    let in_export =
        r#"(func (export "start") (param i64) (call $setRetval (i32.const 0) (i32.const 1)))"#;
    let by_start = store(&mut chain, &checker_with(in_start, "(nop)"), 0);
    assert_eq!(check(&chain, hash_of(&by_start)), None);
    let by_export = store(&mut chain, &checker_with(in_export, "(nop) (nop)"), 0);
    assert_eq!(check(&chain, hash_of(&by_export)), None);
    // (the last value counts: `called` says 00 after `start` said 01)
    let overruled = store(
        &mut chain,
        &checker_with(in_export, "(call $setRetval (i32.const 1) (i32.const 1))"),
        0,
    );
    assert_eq!(
        check(&chain, hash_of(&overruled)).as_deref(),
        Some(NOT_ACCEPTED)
    );
    let start_aborts = store(
        &mut chain,
        &checker_with(
            "(func $init (call $abort (i32.const 2) (i32.const 2))) (start $init)",
            &returns(1),
        ),
        0,
    );
    assert_eq!(check(&chain, hash_of(&start_aborts)).as_deref(), Some("no"));
    let export_aborts = store(
        &mut chain,
        &checker_with(
            r#"(func (export "start") (param i64) (call $abort (i32.const 2) (i32.const 2)))"#,
            &returns(1),
        ),
        0,
    );
    assert_eq!(
        check(&chain, hash_of(&export_aborts)).as_deref(),
        Some("no")
    );
    // (the export is handed 0, and `called` no sender and no name: the
    // export leaves a mark that it ran, and its argument beside it, and
    // `called` accepts only where the mark is there and the argument, its
    // own sender and its own service are all 0)
    let no_name = store(
        &mut chain,
        &checker_with(
            r#"(func (export "start") (param i64)
                 (i64.store (i32.const 600) (i64.const 1))
                 (i64.store (i32.const 608) (local.get 0)))"#,
            "(if (i64.eq (i64.load (i32.const 600)) (i64.const 1)) \
             (then (if (i64.eqz (i64.or (i64.load (i32.const 608)) \
             (i64.or (local.get $sender) (local.get $service)))) \
             (then (call $setRetval (i32.const 0) (i32.const 1))))))",
        ),
        0,
    );
    assert_eq!(check(&chain, hash_of(&no_name)), None);
    // (A call cannot reach a code whose first entry is still in `start`,
    // as a service's can: the code would have to name its own hash there,
    // no code holds the hash of its own bytes, and `start` is handed
    // nothing to read it from.)

    // NO CODE, AND CODE THE CHAIN DOES NOT HOLD: 32 zero bytes; a hash no
    // stored code has; code of a kind the chain does not run (vmType 1).
    assert_eq!(check(&chain, [0u8; 32].into()).as_deref(), Some(NO_CODE));
    assert_eq!(check(&chain, [7u8; 32].into()).as_deref(), Some(NOT_HELD));
    // (eight zero bytes and then others are a hash like any other)
    let mut zeros_first = [7u8; 32];
    zeros_first[..8].fill(0);
    assert_eq!(check(&chain, zeros_first.into()).as_deref(), Some(NOT_HELD));

    // THE LOOK-ALIKE. A hash that shares its first 8 bytes, or its first
    // 31, with the hash of code the chain holds names none of it: the
    // claim is refused, and the held code is not run for it.
    let like = |hash: &psibase::Checksum256, shared: usize| {
        let mut like = *hash;
        for byte in &mut like[shared..] {
            *byte ^= 0x5a;
        }
        like
    };
    for shared in [8, 31] {
        assert_eq!(
            check(&chain, like(&hash_of(&accepts), shared)).as_deref(),
            Some(NOT_HELD),
            "a claim whose hash shares {shared} bytes with held code's"
        );
    }
    // And the other way about: the code a claim names is not held, and
    // the chain has a row of stored code under a key whose hash begins as
    // the claim's does. No block makes such a row (a row's key is held to
    // the hash of its code where it is put), so it is written by the
    // node's own hand: code that accepts, under a made-up hash.
    let never_stored = CodeByHashRow::of_module(&checker(&returns(1).repeat(2)), 0, 0);
    for shared in [8, 31] {
        let made_up = like(&never_stored.codeHash, shared);
        let bc = chain.block();
        bc.db
            .kv_put(
                CodeByHashRow::DB,
                &psibase::code_by_hash_key(&made_up, 0, 0),
                &accepts,
            )
            .unwrap();
        chain.finish(bc);
        assert_eq!(
            check(&chain, hash_of(&never_stored)).as_deref(),
            Some(NOT_HELD),
            "stored code under a key that shares {shared} bytes with the claim's hash"
        );
    }

    let other_kind = CodeByHashRow::of_module(&checker("(nop)"), 1, 0);
    let put = native_put(
        &psio::to_key(&other_kind.key()),
        &psio::to_pssz(&other_kind),
    );
    assert_eq!(chain.run(put).error_text(), None);
    assert_eq!(
        check(&chain, hash_of(&other_kind)).as_deref(),
        Some(NOT_HELD)
    );

    // REMOVED: refused, though this node has the module compiled (the
    // checks of the state are made in every check); and taken again once
    // the same bytes are stored again, under whatever version.
    let key = psio::to_key(&accepts.key());
    assert_eq!(chain.run(native_remove(&key)).error_text(), None);
    assert_eq!(check(&chain, hash_of(&accepts)).as_deref(), Some(NOT_HELD));
    let again = store(&mut chain, &checker(&returns(1)), 1);
    assert_eq!(again.codeHash, accepts.codeHash);
    assert_eq!(check(&chain, hash_of(&accepts)), None);

    // WHAT IT MAY CALL: other verify code, by its hash
    // (`verify_code_calls_code_by_its_hash`: claims-build.md, H.5, place
    // 2). The call is of an action by hash: no sender (the caller has no
    // number of its own), `service` 0, and as data the 32 bytes of the
    // callee's hash before the arguments. This one has the data of its
    // call built into it, `named`, and returns what it got.
    let calls_with = |named: &[u8], sender: &str, service: &str| {
        checker_with(
            &format!(r#"(data (i32.const 2048) "{}")"#, wat_bytes(named)),
            &format!(
                "(call $setRetval (i32.const 512) (i32.wrap_i64 (call $call {sender} \
                 {service} (local.get $method) (i32.const 2048) (i32.const {}) (i64.const 0) \
                 (i32.const 512) (i32.const 16))))",
                named.len()
            ),
        )
    };
    let nobody = "(i64.const 0)";
    let calls = |callee: psibase::Checksum256, sender: &str| {
        calls_with(&callee[..], sender, "(i64.const 0)")
    };
    let through = store(&mut chain, &calls(hash_of(&again), nobody), 0);
    assert_eq!(check(&chain, hash_of(&through)), None);
    let through_refusing = store(&mut chain, &calls(hash_of(&zero), nobody), 0);
    assert_eq!(
        check(&chain, hash_of(&through_refusing)).as_deref(),
        Some(NOT_ACCEPTED)
    );
    let to_nothing = store(&mut chain, &calls([9u8; 32].into(), nobody), 0);
    assert_eq!(
        check(&chain, hash_of(&to_nothing)).as_deref(),
        Some(CALLS_NOT_HELD)
    );
    // (a hash that begins as held code's does is a hash the chain does
    // not hold)
    for shared in [8, 31] {
        let to_a_look_alike = store(
            &mut chain,
            &calls(like(&hash_of(&again), shared), nobody),
            0,
        );
        assert_eq!(
            check(&chain, hash_of(&to_a_look_alike)).as_deref(),
            Some(CALLS_NOT_HELD),
            "a call of a hash that shares {shared} bytes with held code's"
        );
    }
    let as_another = store(&mut chain, &calls(hash_of(&again), "(i64.const 7)"), 0);
    assert_eq!(
        check(&chain, hash_of(&as_another)).as_deref(),
        Some(OTHER_SENDER)
    );
    // (an action that is none by hash: a `service` other than 0, here the
    // number the callee's hash begins with, as a call by 8 bytes had it;
    // and data too short to hold a hash)
    let first_8 = u64::from_le_bytes(hash_of(&again)[..8].try_into().unwrap()) as i64;
    let by_a_number = store(
        &mut chain,
        &calls_with(
            &hash_of(&again)[..],
            nobody,
            &format!("(i64.const {first_8})"),
        ),
        0,
    );
    assert_eq!(
        check(&chain, hash_of(&by_a_number)).as_deref(),
        Some(SERVICE_0)
    );
    let short = store(
        &mut chain,
        &calls_with(&hash_of(&again)[..31], nobody, "(i64.const 0)"),
        0,
    );
    assert_eq!(check(&chain, hash_of(&short)).as_deref(), Some(THE_HASH));
    // THE OTHER ENTRY makes the same checks with the same texts. FAULT
    // (found by the second reading): it went to the code without them, and
    // refused a claim that names no code with the text of a call.
    assert_eq!(entry(&chain, [0u8; 32].into()).as_deref(), Some(NO_CODE));
    assert_eq!(entry(&chain, [7u8; 32].into()).as_deref(), Some(NOT_HELD));
    assert_eq!(entry(&chain, hash_of(&again)), None);
    assert_eq!(entry(&chain, hash_of(&zero)).as_deref(), Some(NOT_ACCEPTED));

    // A NODE'S OWN SHORTCUT. The token its pre-check of a claim leaves
    // stands for that run where nothing its outcome hangs on has changed:
    // the same action, the same code, the same limits for proofs, and for
    // a run that made a call each code it called, held as it was, and the
    // chain's limit of open calls (`nested_check_reuse` has each of them,
    // on two nodes).
    // FAULT (found by the second reading): the token stood for a run
    // whatever had become of the code it called. A node that held it took
    // a claim whose checker called code that was gone from the chain; a
    // node without it refused: two honest nodes disagreeing about a block.
    let direct = claim_of(&chain, hash_of(&again), b"a proof");
    let (token, ended) = pre_check(&chain, &direct);
    assert_eq!(ended, None);
    // Taken without a run. With no token, and with the token of another
    // claim, it is run.
    assert_eq!(check_with(&chain, &direct, &token), (None, false));
    assert_eq!(check_with(&chain, &direct, &[0u8; 32]), (None, true));
    let other_proof = claim_of(&chain, hash_of(&again), b"another proof");
    assert_eq!(check_with(&chain, &other_proof, &token), (None, true));
    // A run that called other code is taken too, where the code it called
    // is held as it was. With no token it is run.
    let calling = claim_of(&chain, hash_of(&through), b"a proof");
    let (calling_token, ended) = pre_check(&chain, &calling);
    assert_eq!(ended, None);
    assert_eq!(check_with(&chain, &calling, &calling_token), (None, false));
    assert_eq!(check_with(&chain, &calling, &[0u8; 32]), (None, true));
    // A TOKEN STANDS FOR A RUN ONLY WHERE THE NODE REMEMBERS WHAT THE RUN
    // USED (4.5): the claim is held to its budget by that, and a node that
    // does not remember it (it was started again since) runs the claim.
    psinode_native::block_context::forget_claim_runs();
    assert_eq!(check_with(&chain, &direct, &token), (None, true));
    assert_eq!(check_with(&chain, &calling, &calling_token), (None, true));
    let (token, ended) = pre_check(&chain, &direct);
    assert_eq!(ended, None);
    assert_eq!(check_with(&chain, &direct, &token), (None, false));
    // A token made under other limits for proofs stands for nothing here
    let limits_key = psio::to_key(&psibase::WasmConfigRow::key(
        psibase::PROOF_WASM_CONFIG_TABLE,
    ));
    let mut limits = psibase::WasmConfigRow::default();
    limits.numExecutionMemories -= 1;
    let put = native_put(&limits_key, &psio::to_pssz(&limits));
    assert_eq!(chain.run(put).error_text(), None);
    assert_eq!(check_with(&chain, &direct, &token), (None, true));
    let (token, ended) = pre_check(&chain, &direct);
    assert_eq!(ended, None);
    assert_eq!(check_with(&chain, &direct, &token), (None, false));
    let (calling_token, ended) = pre_check(&chain, &calling);
    assert_eq!(ended, None);
    assert_eq!(check_with(&chain, &calling, &calling_token), (None, false));
    // The code the checker calls is gone from the chain: the claim is RUN,
    // whatever token and remembered run there is, and refused as with no
    // token. And the claim that names the code which is gone: its own
    // token does not help it, nor a claim that names no code.
    let key = psio::to_key(&again.key());
    assert_eq!(chain.run(native_remove(&key)).error_text(), None);
    assert_eq!(
        check_with(&chain, &calling, &calling_token),
        (Some(CALLS_NOT_HELD.to_string()), true)
    );
    assert_eq!(
        check_with(&chain, &direct, &token),
        (Some(NOT_HELD.to_string()), false)
    );
    assert_eq!(
        check_with(
            &chain,
            &claim_of(&chain, [0u8; 32].into(), b"a proof"),
            &token
        ),
        (Some(NO_CODE.to_string()), false)
    );
    // NOTHING ELSE: no database.
    let opens = store(
        &mut chain,
        &checker("(drop (call $kvOpen (i32.const 0) (i32.const 0) (i32.const 0) (i32.const 1)))"),
        0,
    );
    assert_eq!(check(&chain, hash_of(&opens)).as_deref(), Some(NO_DATABASE));

    // A FLOAT AND A VECTOR, UNDER THE STRICT PROFILE (doc/consensus/
    // claims.md, section 7). This checker accepts only where (a * b) + c
    // of a relaxed multiply-add is computed in two steps, as the strict
    // profile does: a = b = 1 + 2^-12 and c = -(1 + 2^-11) give exactly 0
    // in two steps and 2^-24 fused. Code named by its hash is run by the
    // rules of code version 0, whatever version it is stored under: here
    // it is stored under version 1, whose profile fuses, and it accepts.
    let strict_only = checker(
        "(if (i32.eqz (i32x4.extract_lane 0 (f32x4.relaxed_madd \
         (v128.const i32x4 0x3f800800 0 0 0) (v128.const i32x4 0x3f800800 0 0 0) \
         (v128.const i32x4 0xbf801000 0 0 0)))) \
         (then (call $setRetval (i32.const 0) (i32.const 1))))",
    );
    let telling = store(&mut chain, &strict_only, 1);
    assert_eq!(check(&chain, hash_of(&telling)), None);
    // ONE BEHAVIOUR, WHATEVER VERSION THE ROW IS STORED UNDER: code stored
    // under the performance version only is run by its hash.
    let of_version_1 = store(
        &mut chain,
        &checker("(drop (i32.const 7)) (call $setRetval (i32.const 0) (i32.const 1))"),
        1,
    );
    assert_eq!(check(&chain, hash_of(&of_version_1)), None);

    // THE COUNT of different codes one check may run is the number in the
    // limits for proofs, the claim's own code included: with room for one,
    // code that calls other code is refused; with room for two it is taken.
    let through = store(&mut chain, &calls(hash_of(&of_version_1), nobody), 0);
    let put_limits = |chain: &mut Chain, limits: &psibase::WasmConfigRow| {
        let put = native_put(&limits_key, &psio::to_pssz(limits));
        assert_eq!(chain.run(put).error_text(), None);
    };
    limits.numExecutionMemories = 1;
    put_limits(&mut chain, &limits);
    assert_eq!(check(&chain, hash_of(&of_version_1)), None);
    assert_eq!(
        check(&chain, hash_of(&through)).as_deref(),
        Some("exceeded maximum number of running services")
    );
    // (a hash is counted before it is looked for: with no room, a call to
    // a hash the chain does not hold is refused by the count)
    assert_eq!(
        check(&chain, hash_of(&to_nothing)).as_deref(),
        Some("exceeded maximum number of running services")
    );
    limits.numExecutionMemories = 2;
    put_limits(&mut chain, &limits);
    assert_eq!(check(&chain, hash_of(&through)), None);
    assert_eq!(
        check(&chain, hash_of(&to_nothing)).as_deref(),
        Some(CALLS_NOT_HELD)
    );

    // V4. A MODULE THE LIMITS FOR PROOFS DO NOT ADMIT refuses every claim
    // that names it, though the chain holds it: it was stored under the
    // limits for transactions. Under limits that admit it, it is taken.
    let two_pages = wat::parse_str(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 2)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $setRetval (i32.const 0) (i32.const 1))))"#,
    )
    .unwrap();
    let large = store(&mut chain, &two_pages, 0);
    assert_eq!(check(&chain, hash_of(&large)), None);
    limits.vmOptions.max_pages = 1;
    put_limits(&mut chain, &limits);
    assert_eq!(
        check(&chain, hash_of(&large)).as_deref(),
        Some(NOT_ADMITTED_FOR_PROOFS)
    );
    assert_eq!(check(&chain, hash_of(&of_version_1)), None);
    limits.vmOptions.max_pages = psibase::WasmConfigRow::default().vmOptions.max_pages;
    put_limits(&mut chain, &limits);
    assert_eq!(check(&chain, hash_of(&large)), None);

    // TWO VERSIONS of one code are one code: the same bytes stored under
    // version 0 and under version 1. The claim is taken while either row
    // is there, and refused when both are gone.
    let v0 = store(&mut chain, &checker(&returns(1)), 0);
    let v1 = store(&mut chain, &checker(&returns(1)), 1);
    assert_eq!(v0.codeHash, v1.codeHash);
    assert_eq!(check(&chain, hash_of(&v0)), None);
    let key = psio::to_key(&v0.key());
    assert_eq!(chain.run(native_remove(&key)).error_text(), None);
    assert_eq!(check(&chain, hash_of(&v0)), None);
    let key = psio::to_key(&v1.key());
    assert_eq!(chain.run(native_remove(&key)).error_text(), None);
    assert_eq!(check(&chain, hash_of(&v0)).as_deref(), Some(NOT_HELD));

    // THE ENTRY, as the trace has it and as the code is handed it (H.5).
    // The trace records the action as it is entered: no sender, `service`
    // 0, the method `verifySys`, and as data the code's hash and then the
    // packed `VerifyArgs`. The code is handed no sender and no name, the
    // method, and the arguments alone, without the 32 bytes. The
    // conformance module puts the three words it was entered with and the
    // size of its arguments into what it returns (so its claim is
    // refused: that is not `true`).
    let entered = conf_hash(&chain);
    let mut proof = MAGIC.to_vec();
    proof.extend_from_slice(&8u32.to_le_bytes());
    let trx = claim_of(&chain, entered, &proof);
    let bc = chain.block();
    let (traces, result) = bc.verify_proofs(
        trx.transaction.bytes(),
        &trx.proofs,
        None,
        None,
        &[],
        StatedGas::Held,
    );
    assert_eq!(
        result.err().map(|e| e.what()).as_deref(),
        Some(NOT_ACCEPTED)
    );
    assert_eq!(traces.len(), 1);
    let trace = &traces[0];
    let signed = bc
        .signed_hash_of(
            trx.transaction.bytes(),
            &psibase::sha256(trx.transaction.bytes()),
        )
        .unwrap();
    let arguments = psio::to_pssz(&psibase::VerifyArgs {
        transactionHash: signed,
        claim: Claim {
            verifier: entered,
            rawData: b"a key".to_vec(),
        },
        proof: proof.clone(),
    });
    let verify_sys = MethodNumber::from("verifySys");
    let root = &trace.action_traces[0];
    assert_eq!(
        (
            root.action.sender.value,
            root.action.service.value,
            root.action.method,
            &root.action.rawData[..]
        ),
        (
            0,
            0,
            verify_sys,
            &[&entered[..], &arguments[..]].concat()[..]
        )
    );
    assert_eq!(
        root.action,
        psibase::action_by_hash(&entered, verify_sys, &arguments)
    );
    // (sender 0, service 0)
    let mut words = [0u8; 16].to_vec();
    words.extend_from_slice(&verify_sys.value.to_le_bytes());
    words.extend_from_slice(&(arguments.len() as u32).to_le_bytes());
    assert_eq!(&root.raw_retval[..], &words[..]);
    drop(bc);

    // THE SAME LOOKUP ON A STATE THE NODE ONLY READS (no block is being
    // written): the hash of code that is held, with the version of its
    // row; of code that is gone; a hash no code ever had; 32 zero bytes.
    use psinode_native::execution_context::code_of_hash;
    let database = psinode_native::db::Database::new(
        chain.system_context.shared_database.clone(),
        chain.revision.clone(),
    );
    let _reading = database.start_read().unwrap();
    assert_eq!(
        code_of_hash(&database, &of_version_1.codeHash).unwrap(),
        Some(1)
    );
    assert_eq!(code_of_hash(&database, &large.codeHash).unwrap(), Some(0));
    assert_eq!(code_of_hash(&database, &v0.codeHash).unwrap(), None);
    assert_eq!(code_of_hash(&database, &[7u8; 32].into()).unwrap(), None);
    assert_eq!(code_of_hash(&database, &[0u8; 32].into()).unwrap(), None);
}

/// What the C++ answers do not cover, because a chain service cannot reach
/// it: the checks behind `isLocal`, and the modes other than `transaction`.
#[test]
fn modes_and_local_checks() {
    let mut chain = Chain::new("modes");
    admit_the_conformance_module_as_verify_code(&mut chain);
    chain.set_privileged(true);
    // (the conformance module has no operation for `getCalledServices`:
    // the probe of that call is the code named by its hash)
    let probe = hash_of(&store_code(&mut chain, &called_services_probe(), 0));
    let script = |ops: &[(u32, Vec<Arg>)]| {
        let mut data = MAGIC.to_vec();
        for (op, args) in ops {
            data.extend_from_slice(&op.to_le_bytes());
            for arg in args {
                match arg {
                    Arg::U32(v) => data.extend_from_slice(&v.to_le_bytes()),
                    Arg::Bytes(b) => {
                        data.extend_from_slice(&(b.len() as u32).to_le_bytes());
                        data.extend_from_slice(b);
                    }
                }
            }
        }
        data
    };
    enum Arg {
        U32(u32),
        Bytes(Vec<u8>),
    }
    use Arg::*;
    // In the two verify modes the code is named by the hash of its stored
    // code (doc/consensus/claims-build.md, 3.2 and H.5): the same module,
    // with no account, no name and no flag.
    let by_hash = conf_hash(&chain);
    let run_in = |chain: &Chain, mode: DbMode, data: Vec<u8>| -> Option<String> {
        let bc = chain.block();
        let (tc, action) = conf_run(&bc, mode, &by_hash, data);
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        tc.exec_non_trx_action(0, action).err().map(|e| e.what())
    };
    // A 64-bit number of a script: its two halves, the low one first
    let wide = |value: u64| [U32(value as u32), U32((value >> 32) as u32)];
    // `call` (op 9) from the code named by its hash: as whom, of which
    // `service`, with which flags; the action's data is `named` (the 32
    // bytes of the callee's hash, in every case but one) and then the
    // callee's script, `inner`
    let calls = |sender: u64, service: u64, named: &[u8], flags: u64, inner: Vec<u8>| {
        let mut args = Vec::new();
        args.extend(wide(sender));
        args.extend(wide(service));
        args.extend(wide(MethodNumber::from("run").value));
        args.push(Bytes([named, &inner[..]].concat()));
        args.extend(wide(flags));
        args.push(U32(16));
        // (and it returns `true`, so what refuses is the call)
        script(&[(9, args), (10, vec![Bytes(vec![1])])])
    };
    const NO_SECTIONS: &str = "subjective sections are disabled during proof verification";
    const NOT_SUBJECTIVE: &str = "Sockets are only available during subjective execution";
    const NO_HANDLE: &str = "Invalid bucket";
    let open = |db: u32, mode: u32| script(&[(11, vec![U32(db), Bytes(vec![]), U32(mode)])]);
    // (mode, script, the error or None), from plan 2.6 and
    // NativeFunctions.cpp:868-932.
    let table: Vec<(&str, DbMode, Vec<u8>, Option<&str>)> = vec![
        // A verify service keeps no flag but isVerify in verify mode, so it
        // is never privileged there: the check "database access disabled
        // during proof verification" behind the privilege check cannot be
        // reached (NOTES.md).
        (
            "verify: native",
            DbMode::verify_listed(),
            open(2, 1),
            Some("service may not open databases"),
        ),
        (
            "verify: service",
            DbMode::verify_listed(),
            open(0, 1),
            Some("service may not open databases"),
        ),
        (
            "verify: clockTimeGet",
            DbMode::verify_listed(),
            script(&[(5, vec![U32(0)])]),
            Some("clockGetTime cannot be called in a deterministic context"),
        ),
        (
            "verify: emitEvent",
            DbMode::verify_listed(),
            script(&[(29, vec![U32(0), Bytes(vec![1])])]),
            Some("events can only be emitted by a transaction"),
        ),
        // Verify code of either kind opens, commits and aborts no section
        // of the node's own data. FAULT (found by the second reading): the
        // three calls were answered in verify mode.
        (
            "verify: checkoutSubjective",
            DbMode::verify_listed(),
            script(&[(22, vec![])]),
            Some(NO_SECTIONS),
        ),
        (
            "verify: commitSubjective",
            DbMode::verify_listed(),
            script(&[(23, vec![])]),
            Some(NO_SECTIONS),
        ),
        (
            "verify: abortSubjective",
            DbMode::verify_listed(),
            script(&[(24, vec![])]),
            Some(NO_SECTIONS),
        ),
        // THE CODE A CLAIM NAMES BY ITS HASH: what it is refused, each
        // with its text. It is accepted only where it returns `true`.
        (
            "by hash: returns true",
            DbMode::verify(),
            script(&[(10, vec![Bytes(vec![1])])]),
            None,
        ),
        (
            "by hash: returns nothing",
            DbMode::verify(),
            script(&[(10, vec![Bytes(vec![])])]),
            Some("the claim's code did not accept the proof"),
        ),
        (
            "by hash: native",
            DbMode::verify(),
            open(2, 1),
            Some("service may not open databases"),
        ),
        (
            "by hash: service",
            DbMode::verify(),
            open(0, 1),
            Some("service may not open databases"),
        ),
        (
            "by hash: clockTimeGet",
            DbMode::verify(),
            script(&[(5, vec![U32(0)])]),
            Some("clockGetTime cannot be called in a deterministic context"),
        ),
        (
            "by hash: getRandom",
            DbMode::verify(),
            script(&[(6, vec![U32(8)])]),
            Some("getRandom cannot be called in a deterministic context"),
        ),
        (
            "by hash: setMaxCpuTime",
            DbMode::verify(),
            script(&[(7, wide(1).into())]),
            Some("setMaxCpuTime requires privileges"),
        ),
        (
            "by hash: checkoutSubjective",
            DbMode::verify(),
            script(&[(22, vec![])]),
            Some(NO_SECTIONS),
        ),
        (
            "by hash: commitSubjective",
            DbMode::verify(),
            script(&[(23, vec![])]),
            Some(NO_SECTIONS),
        ),
        (
            "by hash: abortSubjective",
            DbMode::verify(),
            script(&[(24, vec![])]),
            Some(NO_SECTIONS),
        ),
        (
            "by hash: socketOpen",
            DbMode::verify(),
            script(&[(25, vec![Bytes(vec![])])]),
            Some(NOT_SUBJECTIVE),
        ),
        (
            "by hash: socketSend",
            DbMode::verify(),
            script(&[(26, vec![U32(0), Bytes(vec![]), U32(0)])]),
            Some(NOT_SUBJECTIVE),
        ),
        (
            "by hash: socketSetFlags",
            DbMode::verify(),
            script(&[(27, vec![U32(0), U32(0), U32(0)])]),
            Some(NOT_SUBJECTIVE),
        ),
        (
            "by hash: readFile",
            DbMode::verify(),
            script(&[(28, vec![Bytes(b"x".to_vec()), U32(0)])]),
            Some("Files are only available during subjective execution"),
        ),
        (
            "by hash: emitEvent",
            DbMode::verify(),
            script(&[(29, vec![U32(0), Bytes(vec![1])])]),
            Some("events can only be emitted by a transaction"),
        ),
        // It has no database handle and can come by none: every call on a
        // handle finds none, nothing can be exported, and what it imports
        // is an empty list (a close of handle 0 after it finds no handle).
        // (The two handles a service starts with are not made for it: the
        // cases with handle 1, and those of a listed verify service, are
        // after this table.)
        (
            "by hash: kvOpenAt",
            DbMode::verify(),
            script(&[(12, vec![U32(0), Bytes(vec![]), U32(1)])]),
            Some(NO_HANDLE),
        ),
        (
            "by hash: kvClose",
            DbMode::verify(),
            script(&[(13, vec![U32(0)])]),
            Some(NO_HANDLE),
        ),
        (
            "by hash: kvPut",
            DbMode::verify(),
            script(&[(
                16,
                vec![U32(0), Bytes(b"k".to_vec()), Bytes(b"v".to_vec()), U32(0)],
            )]),
            Some(NO_HANDLE),
        ),
        (
            "by hash: kvRemove",
            DbMode::verify(),
            script(&[(17, vec![U32(0), Bytes(b"k".to_vec())])]),
            Some(NO_HANDLE),
        ),
        (
            "by hash: kvGet",
            DbMode::verify(),
            script(&[(18, vec![U32(0), Bytes(b"k".to_vec()), U32(8), U32(0)])]),
            Some(NO_HANDLE),
        ),
        (
            "by hash: kvRemoveRange",
            DbMode::verify(),
            script(&[(
                19,
                vec![U32(0), Bytes(vec![]), Bytes(vec![]), U32(0), U32(1)],
            )]),
            Some(NO_HANDLE),
        ),
        (
            "by hash: kvScan",
            DbMode::verify(),
            script(&[(
                2,
                vec![
                    U32(0),
                    Bytes(vec![]),
                    Bytes(vec![]),
                    U32(0),
                    U32(64),
                    U32(1),
                    U32(8),
                ],
            )]),
            Some(NO_HANDLE),
        ),
        (
            "by hash: exportHandles, a handle",
            DbMode::verify(),
            script(&[(14, vec![Bytes(psio::to_pssz(&vec![0u32]))])]),
            Some(NO_HANDLE),
        ),
        (
            "by hash: exportHandles, none",
            DbMode::verify(),
            script(&[
                (14, vec![Bytes(psio::to_pssz(&Vec::<u32>::new()))]),
                (10, vec![Bytes(vec![1])]),
            ]),
            None,
        ),
        (
            "by hash: importHandles",
            DbMode::verify(),
            script(&[(15, vec![U32(16)]), (10, vec![Bytes(vec![1])])]),
            None,
        ),
        (
            "by hash: importHandles gives no handle",
            DbMode::verify(),
            script(&[(15, vec![U32(16)]), (13, vec![U32(0)])]),
            Some(NO_HANDLE),
        ),
        (
            "by hash: kvGetStorageUsage",
            DbMode::verify(),
            script(&[(20, vec![U32(16)])]),
            Some("kvGetStorageUsage requires privileges"),
        ),
        // What it may call: verify code by its hash, as nobody (it has no
        // number of its own); itself too, where it is handed its hash.
        (
            "by hash: calls itself",
            DbMode::verify(),
            calls(0, 0, &by_hash[..], 0, script(&[(10, vec![Bytes(vec![1])])])),
            None,
        ),
        (
            "by hash: calls as another sender",
            DbMode::verify(),
            calls(7, 0, &by_hash[..], 0, script(&[])),
            Some("service is not authorized to call as another sender"),
        ),
        // (the checks keep their order: the flags and the sender are asked
        // before the action's form is)
        (
            "by hash: calls an account",
            DbMode::verify(),
            calls(0, conf().value, &by_hash[..], 0, script(&[])),
            Some("an action that names code by its hash has service 0"),
        ),
        (
            "by hash: calls the number its hash begins with",
            DbMode::verify(),
            calls(
                0,
                u64::from_le_bytes(by_hash[..8].try_into().unwrap()),
                &by_hash[..],
                0,
                script(&[]),
            ),
            Some("an action that names code by its hash has service 0"),
        ),
        (
            "by hash: a call whose data is no hash",
            DbMode::verify(),
            calls(0, 0, &by_hash[..31], 0, Vec::new()),
            Some("an action that names code has the code's 32-byte hash before its arguments"),
        ),
        (
            "by hash: calls code the chain does not hold",
            DbMode::verify(),
            calls(0, 0, &[9u8; 32], 0, script(&[])),
            Some("verify code calls code this chain does not hold"),
        ),
        (
            "by hash: a call in another run mode",
            DbMode::verify(),
            calls(0, 0, &by_hash[..], 1, script(&[])),
            Some("Can only change run mode in a transaction"),
        ),
        (
            "by hash: a call with a flag that is none",
            DbMode::verify(),
            calls(0, 0, &by_hash[..], 99, script(&[])),
            Some("Invalid call flags: 99"),
        ),
        // The listed mode's root has the same rule, and a list: listed
        // code that returns `true` is taken, and code that returns nothing
        // is not (5.3, P4); a call of code the list lacks is refused in
        // the listed mode's own words though the chain holds none of it
        // (5.4, C1: the list is asked before the store).
        (
            "listed: returns true",
            DbMode::verify_listed(),
            script(&[(10, vec![Bytes(vec![1])])]),
            None,
        ),
        (
            "listed: returns nothing",
            DbMode::verify_listed(),
            script(&[(10, vec![Bytes(vec![])])]),
            Some("the claim's code did not accept the proof"),
        ),
        (
            "listed: calls itself",
            DbMode::verify_listed(),
            calls(0, 0, &by_hash[..], 0, script(&[(10, vec![Bytes(vec![1])])])),
            None,
        ),
        (
            "listed: calls code that is not listed",
            DbMode::verify_listed(),
            calls(0, 0, &[9u8; 32], 0, script(&[])),
            Some("listed verify code calls code that is not listed"),
        ),
        ("rpc: read service", DbMode::rpc(), open(0, 1), None),
        (
            "rpc: write service",
            DbMode::rpc(),
            open(0, 2),
            Some("database cannot be written in subjective context"),
        ),
        (
            "callback: write native",
            DbMode::callback(),
            open(2, 3),
            Some("database cannot be written in subjective context"),
        ),
        (
            "speculative: write service",
            DbMode::speculative(),
            open(0, 3),
            None,
        ),
        ("rpc: read writeOnly", DbMode::rpc(), open(1, 1), None),
        (
            "rpc: write writeOnly",
            DbMode::rpc(),
            open(1, 2),
            Some("database cannot be written in async context"),
        ),
        (
            "callback: write writeOnly",
            DbMode::callback(),
            open(1, 3),
            None,
        ),
        ("rpc: read blockLog", DbMode::rpc(), open(3, 1), None),
        (
            "rpc: subjective, not local",
            DbMode::rpc(),
            open(64, 1),
            Some("service may not open this db"),
        ),
        (
            "callback: nativeSession, not local",
            DbMode::callback(),
            open(67, 3),
            Some("service may not open this db"),
        ),
        (
            "rpc: prevAuthServices",
            DbMode::rpc(),
            open(5, 1),
            Some("service may not read this db, or must use another intrinsic"),
        ),
        // blockProof and the node's records (LIGHT-RECORDS.md): read
        // where the block log is read, written by no service. Not the
        // C++ node's answer for blockProof, which refuses it.
        ("rpc: read blockProof", DbMode::rpc(), open(4, 1), None),
        (
            "callback: read blockProof",
            DbMode::callback(),
            open(4, 1),
            None,
        ),
        ("rpc: read blockConfirm", DbMode::rpc(), open(96, 1), None),
        ("rpc: read producerChange", DbMode::rpc(), open(97, 1), None),
        ("rpc: read firstBlock", DbMode::rpc(), open(98, 1), None),
        (
            "callback: read producerChange",
            DbMode::callback(),
            open(97, 1),
            None,
        ),
        ("rpc: read deltaReveal", DbMode::rpc(), open(99, 1), None),
        (
            "transaction: read deltaReveal",
            DbMode::transaction(),
            open(99, 1),
            Some("service may not read this db, or must use another intrinsic"),
        ),
        (
            "callback: write deltaReveal",
            DbMode::callback(),
            open(99, 3),
            Some("database is written by the node only"),
        ),
        (
            "rpc: no database 100",
            DbMode::rpc(),
            open(100, 1),
            Some("service may not read this db, or must use another intrinsic"),
        ),
        (
            "transaction: read blockProof",
            DbMode::transaction(),
            open(4, 1),
            Some("service may not read this db, or must use another intrinsic"),
        ),
        (
            "transaction: read blockConfirm",
            DbMode::transaction(),
            open(96, 1),
            Some("service may not read this db, or must use another intrinsic"),
        ),
        (
            "speculative: read producerChange",
            DbMode::speculative(),
            open(97, 1),
            Some("service may not read this db, or must use another intrinsic"),
        ),
        (
            "speculative: read firstBlock",
            DbMode::speculative(),
            open(98, 1),
            Some("service may not read this db, or must use another intrinsic"),
        ),
        (
            "rpc: write blockProof",
            DbMode::rpc(),
            open(4, 2),
            Some("database is written by the node only"),
        ),
        (
            "callback: write blockConfirm",
            DbMode::callback(),
            open(96, 3),
            Some("database is written by the node only"),
        ),
        (
            "transaction: write producerChange",
            DbMode::transaction(),
            open(97, 2),
            Some("database is written by the node only"),
        ),
        (
            "speculative: write firstBlock",
            DbMode::speculative(),
            open(98, 3),
            Some("database is written by the node only"),
        ),
        (
            "rpc: clockTimeGet",
            DbMode::rpc(),
            script(&[
                (5, vec![U32(0)]),
                (5, vec![U32(1)]),
                (5, vec![U32(2)]),
                (5, vec![U32(9)]),
            ]),
            None,
        ),
        (
            "rpc: getRandom",
            DbMode::rpc(),
            script(&[(6, vec![U32(16)])]),
            None,
        ),
        (
            "rpc: socketOpen, not local",
            DbMode::rpc(),
            script(&[(25, vec![Bytes(vec![])])]),
            Some("Service is not allowed to open sockets"),
        ),
        (
            "rpc: socketSend, not local",
            DbMode::rpc(),
            script(&[(26, vec![U32(3), Bytes(vec![1]), U32(0)])]),
            Some("Service is not allowed to write to socket"),
        ),
        (
            "rpc: readFile, not local",
            DbMode::rpc(),
            script(&[(28, vec![Bytes(b"/x".to_vec()), U32(64)])]),
            Some("Service is not allowed to read files"),
        ),
        (
            "rpc: emitEvent",
            DbMode::rpc(),
            script(&[(29, vec![U32(0), Bytes(vec![1])])]),
            Some("events can only be emitted by a transaction"),
        ),
        (
            "speculative: emitEvent",
            DbMode::speculative(),
            script(&[(29, vec![U32(0), Bytes(vec![1])])]),
            None,
        ),
        (
            "rpc: run mode call",
            DbMode::rpc(),
            script(&[(
                9,
                vec![
                    U32(conf().value as u32),
                    U32((conf().value >> 32) as u32),
                    U32(conf().value as u32),
                    U32((conf().value >> 32) as u32),
                    U32(0),
                    U32(0),
                    Bytes(vec![]),
                    U32(1),
                    U32(0),
                    U32(64),
                ],
            )]),
            Some("Can only change run mode in a transaction"),
        ),
    ];
    let mut failures = Vec::new();
    for (name, mode, data, expected) in &table {
        let error = run_in(&chain, *mode, data.clone());
        if error.as_deref() != *expected {
            failures.push(format!("{name}: expected {expected:?}, got {error:?}"));
        }
    }
    // One row more, of a module of its own
    let error = act_in(
        &chain,
        DbMode::verify(),
        psibase::action_by_hash(&probe, MethodNumber::new(PROBE_ASKS), &[]),
    )
    .err();
    if error.as_deref() != Some("getCalledServices requires privileges") {
        failures.push(format!("by hash: getCalledServices: got {error:?}"));
    }
    // NEITHER KIND OF VERIFY CODE HAS THE TWO HANDLES A SERVICE STARTS
    // WITH (gofractally/psibase#3406, rule 6). Each call that names a
    // handle finds none under number 0 and none under number 1: the code
    // a claim names by its hash, and a listed verify service.
    let naming = |handle: u32| -> Vec<(&str, Vec<u8>)> {
        let key = || Bytes(b"k".to_vec());
        let none = || Bytes(vec![]);
        vec![
            (
                "kvOpenAt",
                script(&[(12, vec![U32(handle), none(), U32(1)])]),
            ),
            ("kvClose", script(&[(13, vec![U32(handle)])])),
            (
                "kvPut",
                script(&[(16, vec![U32(handle), key(), key(), U32(0)])]),
            ),
            ("kvRemove", script(&[(17, vec![U32(handle), key()])])),
            (
                "kvGet",
                script(&[(18, vec![U32(handle), key(), U32(8), U32(0)])]),
            ),
            (
                "kvRemoveRange",
                script(&[(19, vec![U32(handle), none(), none(), U32(0), U32(1)])]),
            ),
            (
                "kvScan",
                script(&[(
                    2,
                    vec![U32(handle), none(), none(), U32(0), U32(64), U32(1), U32(8)],
                )]),
            ),
            (
                "exportHandles",
                script(&[(14, vec![Bytes(psio::to_pssz(&vec![handle]))])]),
            ),
        ]
    };
    let mut named = 0;
    for (kind, mode) in [
        ("by hash", DbMode::verify()),
        ("listed", DbMode::verify_listed()),
    ] {
        for handle in [0, 1] {
            for (call, data) in naming(handle) {
                let error = run_in(&chain, mode, data);
                if error.as_deref() != Some(NO_HANDLE) {
                    failures.push(format!(
                        "{kind}: {call} of handle {handle}: expected {NO_HANDLE:?}, got {error:?}"
                    ));
                }
                named += 1;
            }
        }
    }
    assert_eq!(named, 32);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    println!("{} cases", table.len());
}

const STORAGE_BILLING: &str =
    include_str!("../../../../doc/consensus/vectors/storage-billing.json");

/// Storage billing (gofractally/psibase#2437, #2509): the sequences of
/// doc/consensus/vectors/storage-billing.json, each run as one execution of
/// the conformance service, end with the counters the vectors give.
#[test]
fn storage_usage_is_as_the_vectors_say() {
    fn script(prefix: &[u8], ops: &serde_json::Value) -> Vec<u8> {
        let mut data = MAGIC.to_vec();
        let word = |data: &mut Vec<u8>, n: u32| data.extend_from_slice(&n.to_le_bytes());
        let bytes = |data: &mut Vec<u8>, b: &[u8]| {
            data.extend_from_slice(&(b.len() as u32).to_le_bytes());
            data.extend_from_slice(b);
        };
        // kvOpen: handle 2 the service database (read and write), handle 3
        // the write-only database (write): the first two numbers after
        // the two a service starts with
        for (db, mode) in [(0, 3), (1, 2)] {
            word(&mut data, 11);
            word(&mut data, db);
            bytes(&mut data, prefix);
            word(&mut data, mode);
        }
        for op in ops.as_array().unwrap() {
            let handle = match op["db"].as_str().unwrap() {
                "service" => 2,
                "writeOnly" => 3,
                other => panic!("{other}"),
            };
            let key_len = op["keyLen"].as_u64().unwrap() as usize;
            let mut key = op["row"].as_str().unwrap().as_bytes().to_vec();
            assert!(prefix.len() + key.len() <= key_len);
            key.resize(key_len - prefix.len(), 0);
            match op["op"].as_str().unwrap() {
                "put" => {
                    // kvPut filled
                    word(&mut data, 31);
                    word(&mut data, handle);
                    bytes(&mut data, &key);
                    word(&mut data, op["valueLen"].as_u64().unwrap() as u32);
                    word(&mut data, 0x5a);
                }
                "remove" => {
                    word(&mut data, 17);
                    word(&mut data, handle);
                    bytes(&mut data, &key);
                }
                other => panic!("{other}"),
            }
        }
        data
    }
    let vectors: serde_json::Value = serde_json::from_str(STORAGE_BILLING).unwrap();
    let cases = vectors["sequences"].as_array().unwrap();
    assert!(cases.len() >= 30);
    let mut chain = Chain::new("storage-billing");
    chain.set_privileged(true);
    let mut failures = Vec::new();
    for (index, case) in cases.iter().enumerate() {
        let name = case["name"].as_str().unwrap();
        // every case has rows of its own
        let prefix = format!("case{index:04}");
        if !case["setup"].as_array().unwrap().is_empty() {
            let trace = chain.run(script(prefix.as_bytes(), &case["setup"]));
            assert_eq!(trace.error_text(), None, "{name}: setup");
        }
        let (trace, usage) = chain.run_usage(script(prefix.as_bytes(), &case["ops"]));
        assert_eq!(trace.error_text(), None, "{name}");
        let expect = &case["expect"];
        let expected = psibase::StorageUsage {
            objectiveAdded: expect["objectiveAdded"].as_u64().unwrap(),
            objectiveRemoved: expect["objectiveRemoved"].as_u64().unwrap(),
            writeOnlyAdded: expect["writeOnlyAdded"].as_u64().unwrap(),
            writeOnlyRemoved: expect["writeOnlyRemoved"].as_u64().unwrap(),
        };
        if usage != expected {
            failures.push(format!("{name}: {usage:?}, the vectors say {expected:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The methods of [`CALLED_SERVICES_PROBE`] other than 0, by which it
/// does nothing: it runs its script; it runs its script and then asks;
/// it runs its script and returns what its last call returned.
const PROBE_RUNS: u64 = 1;
const PROBE_ASKS: u64 = 2;
const PROBE_HANDS_ON: u64 = 3;

/// THE PROBE OF `getCalledServices`: a service that makes the calls a
/// script names and then asks the node which services its execution has
/// called.
///
/// Called by method 0 it does nothing. By any other it runs the script
/// its arguments hold, call by call ([`probe_call`]), each as itself and
/// with a destination of 32,768 bytes at 65536; by [`PROBE_RUNS`] no
/// more. By [`PROBE_HANDS_ON`] it then returns what the last of those
/// calls returned. By [`PROBE_ASKS`] it then asks three times, once by
/// each form of the destination rule, and returns its memory from 1024
/// to the end of what its `psibase_alloc` has given room for (which
/// starts at 4096 and gives each byte once):
///
/// - at 1024, 1032 and 1040, the three results;
/// - asked with room for 1,024 bytes, at 1072;
/// - asked with room for 8 bytes, at 1048, where 24 bytes held EE;
/// - asked with no destination: where its `psibase_alloc` said.
const CALLED_SERVICES_PROBE: &str = r#"
(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "getCalledServices" (func $told (param i32 i32) (result i64)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 2)
  (data (i32.const 1048)
    "\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee\ee")
  (global $top (mut i32) (i32.const 4096))
  (func (export "psibase_alloc") (param $size i32) (result i32)
    (local $at i32)
    (local.set $at (global.get $top))
    (global.set $top (i32.add (local.get $at) (local.get $size)))
    (local.get $at))
  (func (export "called")
    (param $sender i64) (param $self i64) (param $method i64)
    (param $at i32) (param $len i32)
    (local $end i32) (local $size i32) (local $last i64)
    (if (i64.eqz (local.get $method)) (then (return)))
    (local.set $end (i32.add (local.get $at) (local.get $len)))
    (block $ran
      (loop $next
        (br_if $ran (i32.ge_u (local.get $at) (local.get $end)))
        (local.set $size (i32.load (i32.add (local.get $at) (i32.const 24))))
        (local.set $last (call $call
          (local.get $self)
          (i64.load (local.get $at))
          (i64.load (i32.add (local.get $at) (i32.const 8)))
          (i32.add (local.get $at) (i32.const 28))
          (local.get $size)
          (i64.load (i32.add (local.get $at) (i32.const 16)))
          (i32.const 65536) (i32.const 32768)))
        (local.set $at
          (i32.add (local.get $at) (i32.add (local.get $size) (i32.const 28))))
        (br $next)))
    (if (i64.eq (local.get $method) (i64.const 1)) (then (return)))
    (if (i64.eq (local.get $method) (i64.const 3))
      (then
        (call $setRetval (i32.const 65536) (i32.wrap_i64 (local.get $last)))
        (return)))
    (i64.store (i32.const 1024) (call $told (i32.const 1072) (i32.const 1024)))
    (i64.store (i32.const 1032) (call $told (i32.const 1048) (i32.const 8)))
    (i64.store (i32.const 1040) (call $told (i32.const 0) (i32.const 0)))
    (call $setRetval
      (i32.const 1024) (i32.sub (global.get $top) (i32.const 1024)))))
"#;

fn called_services_probe() -> Vec<u8> {
    wat::parse_str(CALLED_SERVICES_PROBE).unwrap()
}

/// One call of the probe's script: the service, the method, the flags
/// (8 bytes each), the size of the arguments (4 bytes), the arguments.
/// A call of code by its hash is `service` 0 with the 32 bytes of the
/// hash before the arguments (doc/consensus/claims-build.md, H.5).
fn probe_call(service: u64, method: u64, flags: u64, args: &[u8]) -> Vec<u8> {
    let mut call = Vec::new();
    for word in [service, method, flags] {
        call.extend_from_slice(&word.to_le_bytes());
    }
    call.extend_from_slice(&(args.len() as u32).to_le_bytes());
    call.extend_from_slice(args);
    call
}

/// The action that has the probe under `service` run `script` and ask
fn probe_asks(service: AccountNumber, script: Vec<u8>) -> Action {
    Action {
        sender: service,
        service,
        method: MethodNumber::new(PROBE_ASKS),
        rawData: script,
    }
}

/// THE BYTES THE PROBE WAS TOLD, from what it returned, and that the three
/// forms of the destination rule told it the same (the rule of
/// `kvGetStorageUsage` and of every answer of the node,
/// doc/consensus/host-api.md, section 3).
fn told_the_probe(returned: &[u8]) -> Vec<u8> {
    let word = |at: usize| i64::from_le_bytes(returned[at..at + 8].try_into().unwrap());
    // With room for all of it: the size, and that many bytes
    let size = word(0) as usize;
    assert!((8..=1024).contains(&size), "told {size} bytes");
    let told = &returned[48..48 + size];
    // With room for 8 bytes: the whole size all the same, the first 8
    // bytes, and the bytes after them as they were
    assert_eq!(word(8) as usize, size);
    assert_eq!(returned[24..32], told[..8]);
    assert_eq!(returned[32..48], [0xee; 16]);
    // With no destination: the size above the place its `psibase_alloc`
    // gave, which was asked for exactly that many bytes (they are the
    // last it gave room for)
    assert_eq!((word(16) >> 32) as usize, size);
    let at = (word(16) & 0xffff_ffff) as usize - 1024;
    assert_eq!(returned[at..], *told);
    told.to_vec()
}

/// The names in such bytes: 8 bytes each, the low byte first
fn names_in(told: &[u8]) -> Vec<u64> {
    assert_eq!(told.len() % 8, 0);
    told.chunks(8)
        .map(|name| u64::from_le_bytes(name.try_into().unwrap()))
        .collect()
}

/// `getCalledServices` (doc/consensus/service-count.md, "What a
/// privileged service is told"): A SERVICE WITH THE PRIVILEGE IS TOLD THE
/// NAMES ITS EXECUTION HAS CALLED SO FAR. The accounts the execution has
/// counted in its own run mode, each once, the lowest number first, 8
/// bytes a name with the low byte first. Not what was called in another
/// run mode, and not the code a service asked by its hash. An execution
/// starts with none of the names of the one before. No other code is
/// told: not a service without the privilege, not code named by its
/// hash, not an index service.
#[test]
fn a_privileged_service_is_told_the_names_its_execution_has_called() {
    const REFUSED: &str = "getCalledServices requires privileges";
    let mut chain = Chain::new("called-services");
    // (the conformance service stores the codes)
    chain.set_privileged(true);
    let probe_code = store_code(&mut chain, &called_services_probe(), 0);
    let idle_code = store_code(&mut chain, &wat::parse_str(IDLE_WAT).unwrap(), 0);
    // The probe with the privilege and without it. Three accounts that do
    // nothing when called: `twice` is below `low` as a number and above
    // it byte by byte (ff 00 against 00 01). One that may be called in
    // the other run mode.
    let account = AccountNumber::new;
    let (probe, plain) = (account(0x1_0000_0000), account(0x2_0000_0000));
    let (high, low, twice) = (
        account(0xff00_0000_0000_0001),
        account(0x0100),
        account(0x00ff),
    );
    let other_mode = account(0x0300);
    give_code_with(&mut chain, &[probe], &probe_code, CodeRow::IS_PRIVILEGED);
    give_code(&mut chain, &[plain], &probe_code);
    give_code(&mut chain, &[high, low, twice], &idle_code);
    give_code_with(
        &mut chain,
        &[other_mode],
        &idle_code,
        CodeRow::ALLOW_SUBJECTIVE_MODE,
    );
    {
        // Two executions of one context
        let bc = chain.block();
        let tc = TransactionContext::new(
            &bc,
            Rc::new(SignedTransaction::default()),
            DbMode::transaction(),
        );
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        let told = |script: Vec<u8>| -> Vec<u64> {
            if let Err(e) = tc.exec_non_trx_action(0, probe_asks(probe, script)) {
                panic!("{}", e.what());
            }
            let trace = tc.take_trace();
            names_in(&told_the_probe(&trace.action_traces[0].raw_retval))
        };
        // The probe calls a high number, a low one, itself, one twice,
        // one in the RPC run mode and one code by its hash, and asks
        let script = [
            probe_call(high.value, 0, 0, &[]),
            probe_call(low.value, 0, 0, &[]),
            probe_call(probe.value, 0, 0, &[]),
            probe_call(twice.value, 0, 0, &[]),
            probe_call(twice.value, 0, 0, &[]),
            probe_call(other_mode.value, 0, 1, &[]),
            probe_call(0, 0, RUN_MODE_VERIFY, &hash_of(&idle_code)[..]),
        ]
        .concat();
        assert_eq!(
            told(script),
            [twice.value, low.value, probe.value, high.value]
        );
        // The next execution has called itself and no more
        assert_eq!(told(Vec::new()), [probe.value]);
    }
    // A service without the privilege
    assert_eq!(
        act_in(&chain, DbMode::transaction(), probe_asks(plain, Vec::new())),
        Err(REFUSED.to_string())
    );
    // Code named by its hash has no flag, whose code it is: the code of
    // a claim, and code that a service with the privilege asks
    let by_hash = hash_of(&probe_code);
    assert_eq!(
        act_in(
            &chain,
            DbMode::verify(),
            psibase::action_by_hash(&by_hash, MethodNumber::new(PROBE_ASKS), &[]),
        ),
        Err(REFUSED.to_string())
    );
    let asks_its_code = probe_call(0, PROBE_ASKS, RUN_MODE_VERIFY, &by_hash[..]);
    assert_eq!(
        act_in(
            &chain,
            DbMode::transaction(),
            probe_asks(probe, asks_its_code)
        ),
        Err(REFUSED.to_string())
    );
    // An index service, which is refused every call but its own
    assert_eq!(
        act_in(&chain, DbMode::index(1), probe_asks(probe, Vec::new())),
        Err("an index service cannot call getCalledServices".to_string())
    );
}

const CALLED_SERVICES: &str =
    include_str!("../../../../doc/consensus/vectors/called-services.json");

/// `getCalledServices` by the cases of
/// doc/consensus/vectors/called-services.json: each is one execution on a
/// chain that holds the file's accounts, and the one service that asks in
/// it is told the file's bytes, or is refused in the file's words. So
/// are code named by its hash and an index service, in the two texts of
/// the file.
#[test]
fn called_services_are_as_the_vectors_say() {
    fn number(value: &serde_json::Value) -> u64 {
        u64::from_str_radix(value.as_str().unwrap(), 16).unwrap()
    }
    // The calls a service makes, as the probe's script. A service that is
    // to make calls in its turn is handed them as its own script.
    fn script(calls: &serde_json::Value, idle: &psibase::Checksum256) -> Vec<u8> {
        let mut made = Vec::new();
        for call in calls.as_array().unwrap() {
            let flags = call["flags"].as_u64().unwrap();
            if call.get("code").is_some() {
                assert_eq!(call["code"], "idle");
                assert_eq!(flags, RUN_MODE_VERIFY);
                made.extend(probe_call(0, 0, flags, &idle[..]));
                continue;
            }
            let inner = call
                .get("calls")
                .map_or(Vec::new(), |calls| script(calls, idle));
            let method = if call.get("asks").is_some() {
                PROBE_ASKS
            } else if inner.is_empty() {
                0
            } else {
                PROBE_RUNS
            };
            made.extend(probe_call(number(&call["service"]), method, flags, &inner));
        }
        made
    }
    let vectors: serde_json::Value = serde_json::from_str(CALLED_SERVICES).unwrap();
    let mut chain = Chain::new("called-services-vectors");
    // (the conformance service stores the codes)
    chain.set_privileged(true);
    let probe_code = store_code(&mut chain, &called_services_probe(), 0);
    let idle_code = store_code(&mut chain, &wat::parse_str(IDLE_WAT).unwrap(), 0);
    let idle = hash_of(&idle_code);
    put_services_limit(
        &mut chain,
        vectors["maxServicesPerTransaction"].as_u64().unwrap() as u32,
    );
    for account in vectors["accounts"].as_array().unwrap() {
        let code = match account["code"].as_str().unwrap() {
            "probe" => &probe_code,
            "idle" => &idle_code,
            other => panic!("{other}"),
        };
        let flags = account["flags"]
            .as_array()
            .unwrap()
            .iter()
            .map(|flag| match flag.as_str().unwrap() {
                "isPrivileged" => CodeRow::IS_PRIVILEGED,
                "allowSubjectiveMode" => CodeRow::ALLOW_SUBJECTIVE_MODE,
                "allowCallbackMode" => CodeRow::ALLOW_CALLBACK_MODE,
                other => panic!("{other}"),
            })
            .fold(0, |all, flag| all | flag);
        let account = AccountNumber::new(number(&account["number"]));
        give_code_with(&mut chain, &[account], code, flags);
    }
    let mut failures = Vec::new();
    let (mut answered, mut refused) = (0, 0);
    for case in vectors["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let root = AccountNumber::new(number(&case["root"]));
        // The service that asks: the root, or the service of the root's
        // last call, whose answer the root hands on
        let method = if case["rootAsks"].as_bool().unwrap() {
            PROBE_ASKS
        } else {
            assert_eq!(
                case["calls"].as_array().unwrap().last().unwrap()["asks"],
                true,
                "{name}"
            );
            PROBE_HANDS_ON
        };
        let action = Action {
            sender: root,
            service: root,
            method: MethodNumber::new(method),
            rawData: script(&case["calls"], &idle),
        };
        let result = act_in(&chain, DbMode::transaction(), action);
        let expected = match case.get("answer") {
            Some(answer) => {
                answered += 1;
                Ok(unhex(answer.as_str().unwrap()))
            }
            None => {
                refused += 1;
                Err(case["refused"].as_str().unwrap().to_string())
            }
        };
        let told = result.map(|returned| told_the_probe(&returned));
        if told != expected {
            failures.push(format!(
                "{name}: {told:02x?}, the vectors say {expected:02x?}"
            ));
        }
    }
    assert_eq!((answered, refused), (12, 2));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // The two texts. Code named by its hash has no flag: the probe's code
    // as the code of a claim. An index service: the first case's root,
    // which has the privilege.
    let texts = &vectors["texts"];
    assert_eq!(
        act_in(
            &chain,
            DbMode::verify(),
            psibase::action_by_hash(&hash_of(&probe_code), MethodNumber::new(PROBE_ASKS), &[]),
        )
        .err()
        .as_deref(),
        texts["noPrivilege"].as_str()
    );
    let privileged = AccountNumber::new(number(&vectors["cases"][0]["root"]));
    assert_eq!(
        act_in(&chain, DbMode::index(1), probe_asks(privileged, Vec::new()))
            .err()
            .as_deref(),
        texts["indexService"].as_str()
    );
}

/// A chain whose stored config row has the two members that
/// gofractally/psibase#2509 removed (`storageRowOverhead`,
/// `storageMinObject`: the last two of four optional members). Such a row
/// can only be there from before: a write of it is refused
/// (`config_row_tests` in src/native_functions.rs). The node reads it as
/// the row without the two: a block starts, a write is counted by the
/// curve, and the member before them is the stored one.
#[test]
fn a_stored_config_row_with_the_removed_storage_members_is_read_without_them() {
    let mut chain = Chain::new("old-config-row");
    chain.set_privileged(true);
    // maxCallDepth 8, storageRowOverhead 64, storageMinObject 32
    let old = unhex("188000000000008000000040000020000000e00000181c1c20080000004000000020000000");
    let key = psio::to_key(&psibase::config_key());
    {
        let bc = chain.block();
        // The node's own write: not `kvPut`, so not checked.
        bc.db
            .kv_put_raw(psibase::ConfigRow::DB, &key, &old)
            .unwrap();
        chain.finish(bc);
    }
    {
        let bc = chain.block();
        assert_eq!(
            bc.db.kv_get_raw(psibase::ConfigRow::DB, &key).unwrap(),
            Some(old.clone())
        );
        let row: psibase::ConfigRow = bc
            .db
            .kv_get_or_default(psibase::ConfigRow::DB, &psibase::config_key())
            .unwrap();
        assert_eq!(
            row,
            psibase::ConfigRow {
                maxCallDepth: Some(8),
                ..Default::default()
            }
        );
    }
    // One new row of the service database, key of 16 bytes and value of
    // 25: counted by the curve (41 -> 59), not 64 + max(41, 32).
    let mut data = MAGIC.to_vec();
    let word = |data: &mut Vec<u8>, n: u32| data.extend_from_slice(&n.to_le_bytes());
    let bytes = |data: &mut Vec<u8>, b: &[u8]| {
        data.extend_from_slice(&(b.len() as u32).to_le_bytes());
        data.extend_from_slice(b);
    };
    let prefix = b"oldrow";
    word(&mut data, 11);
    word(&mut data, 0);
    bytes(&mut data, prefix);
    word(&mut data, 3);
    word(&mut data, 31);
    word(&mut data, 2);
    bytes(&mut data, &[0u8; 16 - 6]);
    word(&mut data, 25);
    word(&mut data, 0x5a);
    let (trace, usage) = chain.run_usage(data);
    assert_eq!(trace.error_text(), None);
    assert_eq!(usage.objectiveAdded, psibase::storage_cost(16, 25));
    assert_eq!(usage.objectiveAdded, 59);
}

/// The tables of `native` a service may not write, it may not remove from
/// either (doc/consensus/delta-set-attestation.md, section 9: the rows of
/// the commits to delta sets, tables 25 and 26, are written by the node,
/// "neither put nor remove" by a service). Every table of `native` is
/// asked: a privileged service puts a row and removes a row the node wrote.
/// A table a service writes keeps its own checks of the value; here only
/// whether the table is refused as a whole.
#[test]
fn a_service_removes_no_row_of_a_table_the_node_alone_writes() {
    use psibase::DbId;
    const REFUSED: &str = "Unrecognized key in nativeConstrained";
    let mut chain = Chain::new("node-only-tables");
    chain.set_privileged(true);
    let word = |data: &mut Vec<u8>, n: u32| data.extend_from_slice(&n.to_le_bytes());
    let bytes = |data: &mut Vec<u8>, b: &[u8]| {
        data.extend_from_slice(&(b.len() as u32).to_le_bytes());
        data.extend_from_slice(b);
    };
    // kvOpen native (2), read and write, then one put or one remove
    let script = |key: &[u8], value: Option<&[u8]>| {
        let mut data = MAGIC.to_vec();
        word(&mut data, 11);
        word(&mut data, 2);
        bytes(&mut data, &[]);
        word(&mut data, 3);
        word(&mut data, if value.is_some() { 16 } else { 17 });
        word(&mut data, 2);
        bytes(&mut data, key);
        if let Some(value) = value {
            bytes(&mut data, value);
            word(&mut data, 0);
        }
        data
    };
    let node_writes = |chain: &mut Chain, key: &[u8], value: &[u8]| {
        let bc = chain.block();
        bc.db.kv_put_raw(DbId::Native, key, value).unwrap();
        chain.finish(bc);
    };
    let stored = |chain: &Chain, key: &[u8]| {
        let bc = chain.block();
        bc.db.kv_get_raw(DbId::Native, key).unwrap()
    };

    // The two rows themselves, as the node writes them
    let producer: AccountNumber = "prod".parse().unwrap();
    let commit_row = psibase::DeltaCommitRow {
        producer,
        through: 7,
        commit: [9u8; 32].into(),
    };
    let commit_key = psio::to_key(&psibase::delta_commit_key(7, producer));
    let attest_row = psibase::DeltaAttestRow {
        changes: vec![psibase::ProducerChangeBlocks { first: 2, last: 2 }],
        ..Default::default()
    };
    let attest_key = psio::to_key(&psibase::delta_attest_key());
    let rows = [
        (
            "the commit row",
            commit_key.clone(),
            psio::to_pssz(&commit_row),
        ),
        (
            "the attest row",
            attest_key.clone(),
            psio::to_pssz(&attest_row),
        ),
    ];
    let mut failures = Vec::new();
    for (name, key, value) in &rows {
        node_writes(&mut chain, key, value);
        let error = chain.run(script(key, None)).error_text();
        if error.as_deref() != Some(REFUSED) || stored(&chain, key).as_ref() != Some(value) {
            failures.push(format!(
                "remove of {name}: ended with {error:?}, the row after: {:?}",
                stored(&chain, key).map(|v| v.len())
            ));
        }
        let mut other = value.clone();
        *other.last_mut().unwrap() ^= 1;
        let error = chain.run(script(key, Some(&other))).error_text();
        if error.as_deref() != Some(REFUSED) || stored(&chain, key).as_ref() != Some(value) {
            failures.push(format!("put of {name}: ended with {error:?}"));
        }
    }
    // Of a key with no row nothing is asked: it ends as it did before, in
    // any table (the answer in conformance.json, "native:
    // notify row is not checked, remove", removes such a key of table 99).
    for (name, key) in [
        (
            "a commit row that is not there",
            psio::to_key(&psibase::delta_commit_key(8, producer)),
        ),
        ("a key of one byte", vec![0u8]),
    ] {
        let error = chain.run(script(&key, None)).error_text();
        if error.is_some() {
            failures.push(format!("remove of {name}: ended with {error:?}"));
        }
    }
    // A key of one byte cannot be put, so a row of the node's there (there
    // is none on a chain) is refused as any other of its rows.
    node_writes(&mut chain, &[0u8], b"a row of the node");
    let error = chain.run(script(&[0u8], None)).error_text();
    if error.as_deref() != Some(REFUSED) {
        failures.push(format!(
            "remove of a row at a key of one byte: ended with {error:?}"
        ));
    }

    // Every table: (number, whether a service's put and remove are refused
    // for the whole table). 1 status, 2 code, 3 codeByHash, 5 and 6 the
    // wasm configurations, 7 the configuration, 8 notify, 12 scheduled
    // snapshots and 24 the index threads' settings are written by services
    // (each put has its own check of the value). 25 and 26 are the node's.
    // The other numbers are tables of other databases or of none.
    let service_written = [1u16, 2, 3, 5, 6, 7, 8, 12, 24];
    for table in 0u16..=28 {
        // (not the key of a row the chain has: three more bytes)
        let mut key = table.to_be_bytes().to_vec();
        key.extend_from_slice(&[0, 0xEE, 0xEE, 0xEE]);
        node_writes(&mut chain, &key, b"a row of the node");
        let error = chain.run(script(&key, None)).error_text();
        let refused = !service_written.contains(&table);
        let now = stored(&chain, &key);
        let as_expected = if refused {
            error.as_deref() == Some(REFUSED) && now.is_some()
        } else {
            error.is_none() && now.is_none()
        };
        if !as_expected {
            failures.push(format!(
                "remove in table {table}: ended with {error:?}, the row is {}",
                if now.is_some() { "there" } else { "gone" }
            ));
        }
        // The put of a value no table's check accepts ends with the
        // table's own error where a service writes the table, and with
        // the refusal of the table where it does not.
        let error = chain.run(script(&key, Some(b"\xff"))).error_text();
        let put_refused = error.as_deref() == Some(REFUSED);
        // (notify takes any value)
        if put_refused != refused || (error.is_none() && table != 8) {
            failures.push(format!("put in table {table}: ended with {error:?}"));
        }
        if now.is_some() || error.is_none() {
            let bc = chain.block();
            bc.db.kv_remove_raw(DbId::Native, &key).unwrap();
            chain.finish(bc);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// ── The claim gas record: native table 32 ──────────────────────────────────
//
// doc/consensus/claims-build.md, 4.2. The chain's limit for the proofs of
// one transaction and its charge for making one verify code ready, the
// pair that was in force before, and the block that changed it: one row,
// which a privileged service writes and the node holds to the record's
// rule (G1 to G5), and which is never removed.

/// The key of the record's row.
fn claim_gas_key() -> Vec<u8> {
    psio::to_key(&psibase::claim_gas_key())
}

/// The row of a record.
fn claim_gas_row(record: &psibase::claim_gas::Record) -> Vec<u8> {
    psio::to_pssz(&psibase::ClaimGasRow::of_record(record))
}

/// The row the chain holds, if it has one.
fn claim_gas_stored(chain: &Chain) -> Option<Vec<u8>> {
    chain
        .block()
        .db
        .kv_get_raw(psibase::DbId::Native, &claim_gas_key())
        .unwrap()
}

/// The record the node reads from the chain's state.
fn claim_gas_read(chain: &Chain) -> Result<psibase::claim_gas::Record, String> {
    psinode_native::native_functions::claim_gas_record(&chain.block().db).map_err(|e| e.what())
}

/// The number of the block the next run is in.
fn next_block(chain: &Chain) -> u32 {
    chain.block().current.borrow().header.blockNum
}

/// The privileged service puts the row of the record `make` gives for the
/// number of the block the put is in: what the run ended with.
fn put_claim_gas(
    chain: &mut Chain,
    make: impl Fn(u32) -> psibase::claim_gas::Record,
) -> Option<String> {
    let block = next_block(chain);
    let value = claim_gas_row(&make(block));
    chain.run(native_put(&claim_gas_key(), &value)).error_text()
}

/// A chain whose conformance service is privileged and has changed the
/// pair once, and the record since.
fn chain_with_a_changed_pair(name: &str) -> (Chain, psibase::claim_gas::Record) {
    use psibase::claim_gas::{changed, Pair, DEFAULT_RECORD};
    let mut chain = Chain::new(name);
    chain.set_privileged(true);
    let block = next_block(&chain);
    let to = Pair {
        limit: 2_000_000_000,
        setup: 60_000,
    };
    let record = changed(&DEFAULT_RECORD, block, to);
    let error = put_claim_gas(&mut chain, |block| changed(&DEFAULT_RECORD, block, to));
    assert_eq!(error, None, "the first change");
    assert_eq!(claim_gas_stored(&chain), Some(claim_gas_row(&record)));
    (chain, record)
}

const CLAIM_GAS_FORMAT: &str = "ClaimGasRow has invalid format";
const CLAIM_GAS_KEY: &str = "ClaimGasRow has incorrect key";
const CLAIM_GAS_WITHOUT_PAIR: &str = "ClaimGasRow changes its record without its pair";
const CLAIM_GAS_TOO_SOON: &str = "the claim gas pair changed less than 1,048,576 blocks ago";
const CLAIM_GAS_NOT_RECORDED: &str = "ClaimGasRow does not record its change";
const CLAIM_GAS_REMOVED: &str = "the claim gas record is not removed";

/// A chain that never wrote the row is held to the default record: the
/// pair a chain boots with as both pairs, never changed.
#[test]
fn a_chain_with_no_claim_gas_row_is_held_to_the_default_record() {
    use psibase::claim_gas::{in_force, DEFAULT_PAIR, DEFAULT_RECORD};
    let chain = Chain::new("claim-gas-default");
    assert_eq!(
        claim_gas_stored(&chain),
        None,
        "the first block writes no row"
    );
    assert_eq!(claim_gas_read(&chain), Ok(DEFAULT_RECORD));
    // (whatever block a transaction names, and where it names none)
    let record = claim_gas_read(&chain).unwrap();
    assert_eq!(in_force(&record, Some(2)), DEFAULT_PAIR);
    assert_eq!(in_force(&record, None), DEFAULT_PAIR);
}

/// A privileged service changes the pair by putting the record changed in
/// the block of its put, and the node reads the new record from the state
/// after. Which pair a transaction would be held to is shown here ON THE
/// LIBRARY'S FUNCTION ALONE (`in_force` of the record read back: the pair
/// before for a transaction that names a block before the change): no
/// node holds a transaction to a pair yet. The row is counted for storage
/// as any row a service writes.
#[test]
fn a_service_changes_the_claim_gas_pair_by_writing_its_record() {
    use psibase::claim_gas::{changed, in_force, Pair, DEFAULT_PAIR, DEFAULT_RECORD};
    let mut chain = Chain::new("claim-gas-change");
    chain.set_privileged(true);
    let none = psibase::StorageUsage {
        objectiveAdded: 0,
        objectiveRemoved: 0,
        writeOnlyAdded: 0,
        writeOnlyRemoved: 0,
    };
    let key = claim_gas_key();
    let block = next_block(&chain);
    let to = Pair {
        limit: 2_000_000_000,
        setup: 60_000,
    };
    let record = changed(&DEFAULT_RECORD, block, to);
    let value = claim_gas_row(&record);
    assert_eq!((key.as_slice(), value.len()), (&[0u8, 32, 0][..], 36));
    let (trace, usage) = chain.run_usage(native_put(&key, &value));
    assert_eq!(trace.error_text(), None);
    assert_eq!(claim_gas_stored(&chain), Some(value.clone()));
    assert_eq!(claim_gas_read(&chain), Ok(record));
    assert_eq!(
        usage,
        psibase::StorageUsage {
            objectiveAdded: psibase::storage_cost(3, 36),
            ..none.clone()
        },
        "counted by its key and its value"
    );
    assert_eq!(in_force(&record, Some(block - 1)), DEFAULT_PAIR);
    assert_eq!(in_force(&record, Some(block)), to);
    assert_eq!(in_force(&record, None), to);
    // The same record again, a block later: taken, and nothing changes.
    assert_eq!(next_block(&chain), block + 1);
    let (trace, usage) = chain.run_usage(native_put(&key, &value));
    assert_eq!(trace.error_text(), None);
    assert_eq!(usage, none);
    assert_eq!(claim_gas_read(&chain), Ok(record));
    // A service without the privilege opens no write handle to `native`:
    // the record is as it was.
    chain.set_privileged(false);
    assert!(chain.run(native_put(&key, &value)).error_text().is_some());
    assert_eq!(claim_gas_read(&chain), Ok(record));
}

/// G1: the value is exactly a packing of the row, and that is looked at
/// before the key.
#[test]
fn a_claim_gas_row_of_another_form_is_refused() {
    use psibase::claim_gas::{changed, Pair, DEFAULT_RECORD};
    let mut chain = Chain::new("claim-gas-form");
    chain.set_privileged(true);
    let key = claim_gas_key();
    let to = Pair {
        limit: 2_000_000_000,
        setup: 60_000,
    };
    let row = |chain: &Chain| claim_gas_row(&changed(&DEFAULT_RECORD, next_block(chain), to));
    type Spoil = fn(Vec<u8>) -> Vec<u8>;
    let forms: [(&str, Spoil); 4] = [
        ("one byte short", |row: Vec<u8>| row[..35].to_vec()),
        ("one byte more", |mut row: Vec<u8>| {
            row.push(0);
            row
        }),
        ("no bytes", |_: Vec<u8>| Vec::new()),
        ("other bytes", |_: Vec<u8>| b"junk".to_vec()),
    ];
    for (name, spoil) in forms {
        let value = spoil(row(&chain));
        let error = chain.run(native_put(&key, &value)).error_text();
        assert_eq!(error.as_deref(), Some(CLAIM_GAS_FORMAT), "{name}");
        assert_eq!(claim_gas_stored(&chain), None, "{name}");
    }
    let mut other_key = key.clone();
    other_key.push(0);
    let short = row(&chain)[..35].to_vec();
    let error = chain.run(native_put(&other_key, &short)).error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_FORMAT), "before the key");
    // The row whole is taken: only its bytes were at fault.
    let whole = row(&chain);
    assert_eq!(chain.run(native_put(&key, &whole)).error_text(), None);
    assert_eq!(claim_gas_stored(&chain), Some(whole));
}

/// G2: the key is the table's one key.
#[test]
fn a_claim_gas_row_under_another_key_is_refused() {
    use psibase::claim_gas::{changed, Pair, DEFAULT_RECORD};
    let mut chain = Chain::new("claim-gas-key");
    chain.set_privileged(true);
    let to = Pair {
        limit: 2_000_000_000,
        setup: 60_000,
    };
    let row = |chain: &Chain| claim_gas_row(&changed(&DEFAULT_RECORD, next_block(chain), to));
    for (name, key) in [
        ("index 1", vec![0u8, 32, 1]),
        ("a byte after the index", vec![0, 32, 0, 0]),
        ("the table alone", vec![0, 32]),
    ] {
        let value = row(&chain);
        let error = chain.run(native_put(&key, &value)).error_text();
        assert_eq!(error.as_deref(), Some(CLAIM_GAS_KEY), "{name}");
        let there = chain
            .block()
            .db
            .kv_get_raw(psibase::DbId::Native, &key)
            .unwrap();
        assert_eq!(there, None, "{name}");
        assert_eq!(claim_gas_stored(&chain), None, "{name}");
    }
    // The same row under the table's key is taken.
    let value = row(&chain);
    assert_eq!(
        chain.run(native_put(&claim_gas_key(), &value)).error_text(),
        None
    );
    assert_eq!(claim_gas_stored(&chain), Some(value));
}

/// G3: a put that keeps the pair in force keeps the whole record. FAULT:
/// a row that makes the previous pair equal to the pair reads as a record
/// that never changed, and could then change again at once; a row that
/// moves the change block moves which pair a transaction is held to.
#[test]
fn the_claim_gas_record_does_not_change_without_its_pair() {
    use psibase::claim_gas::{Pair, Record, DEFAULT_RECORD};
    // No row: the default pair is in force.
    let mut chain = Chain::new("claim-gas-without-pair-none");
    chain.set_privileged(true);
    let other = Pair {
        limit: 1_000_000_000,
        setup: 50_000,
    };
    let cases: [(&str, &dyn Fn(u32) -> Record); 3] = [
        ("the default pair with a change block", &|block: u32| {
            Record {
                change_block: block,
                ..DEFAULT_RECORD
            }
        }),
        ("the default pair with another previous pair", &|_: u32| {
            Record {
                previous: other,
                ..DEFAULT_RECORD
            }
        }),
        ("both", &|block: u32| Record {
            previous: other,
            change_block: block,
            ..DEFAULT_RECORD
        }),
    ];
    for (name, make) in cases {
        let error = put_claim_gas(&mut chain, make);
        assert_eq!(error.as_deref(), Some(CLAIM_GAS_WITHOUT_PAIR), "{name}");
        assert_eq!(claim_gas_stored(&chain), None, "{name}");
    }
    // The default record as it is, is taken: the chain then has the row.
    assert_eq!(put_claim_gas(&mut chain, |_| DEFAULT_RECORD), None);
    assert_eq!(
        claim_gas_stored(&chain),
        Some(claim_gas_row(&DEFAULT_RECORD))
    );

    // A row: the pair changed once.
    let (mut chain, record) = chain_with_a_changed_pair("claim-gas-without-pair");
    let cases: [(&str, &dyn Fn(u32) -> Record); 3] = [
        ("the change block moved to this block", &|block: u32| {
            Record {
                change_block: block,
                ..record
            }
        }),
        ("the previous pair made equal to the pair", &|_: u32| {
            Record {
                previous: record.current,
                ..record
            }
        }),
        (
            "the record of a chain that never changed, with this pair",
            &|_: u32| Record {
                previous: record.current,
                change_block: 0,
                ..record
            },
        ),
    ];
    for (name, make) in cases {
        let error = put_claim_gas(&mut chain, make);
        assert_eq!(error.as_deref(), Some(CLAIM_GAS_WITHOUT_PAIR), "{name}");
        assert_eq!(
            claim_gas_stored(&chain),
            Some(claim_gas_row(&record)),
            "{name}"
        );
    }
}

/// G4: the pair changes once in 1,048,576 blocks, whatever it changes to.
/// Each put here is the record changed in the block of its put: only the
/// time is wrong. FAULT: a second change while transactions can still name
/// a block under the pair before the first would leave them held to a pair
/// their signers never read.
#[test]
fn the_claim_gas_pair_does_not_change_again_within_its_reach() {
    use psibase::claim_gas::{changed, Pair, DEFAULT_RECORD};
    let (mut chain, record) = chain_with_a_changed_pair("claim-gas-too-soon");
    let other = Pair {
        limit: 3_000_000_000,
        setup: 60_000,
    };
    for (name, to) in [
        ("another pair", other),
        ("back to the pair before", record.previous),
        (
            "another setup alone",
            Pair {
                setup: 70_000,
                ..record.current
            },
        ),
    ] {
        let error = put_claim_gas(&mut chain, |block| changed(&record, block, to));
        assert_eq!(error.as_deref(), Some(CLAIM_GAS_TOO_SOON), "{name}");
        assert_eq!(
            claim_gas_stored(&chain),
            Some(claim_gas_row(&record)),
            "{name}"
        );
    }

    // Twice in one block: the second put finds the record the first left.
    // The run fails, and the first change with it.
    let mut chain = Chain::new("claim-gas-twice");
    chain.set_privileged(true);
    let key = claim_gas_key();
    let block = next_block(&chain);
    let first = changed(&DEFAULT_RECORD, block, other);
    let second = changed(
        &first,
        block,
        Pair {
            limit: 4_000_000_000,
            setup: 60_000,
        },
    );
    let (first, second) = (claim_gas_row(&first), claim_gas_row(&second));
    let error = chain
        .run(native_puts(&[(&key, &first, 0), (&key, &second, 0)]))
        .error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_TOO_SOON));
    assert_eq!(claim_gas_stored(&chain), None);
    // The first change put twice in one run is one change.
    let first = claim_gas_row(&changed(&DEFAULT_RECORD, next_block(&chain), other));
    let error = chain
        .run(native_puts(&[(&key, &first, 0), (&key, &first, 0)]))
        .error_text();
    assert_eq!(error, None);
    assert_eq!(claim_gas_stored(&chain), Some(first));
}

/// G5: a put that changes the pair is the record changed in the block of
/// the put: the pair that was in force as its previous pair, that block as
/// its change block. FAULT: a change block in the past holds transactions
/// already signed under the old pair to the new one; one in the future
/// holds every transaction to the previous pair the row names.
#[test]
fn a_change_of_the_claim_gas_pair_is_recorded_in_its_row() {
    use psibase::claim_gas::{changed, Pair, Record, DEFAULT_RECORD};
    let mut chain = Chain::new("claim-gas-recorded");
    chain.set_privileged(true);
    let to = Pair {
        limit: 2_000_000_000,
        setup: 60_000,
    };
    let change = |block: u32| changed(&DEFAULT_RECORD, block, to);
    let cases: [(&str, &dyn Fn(u32) -> Record); 5] = [
        ("recorded one block back", &|block: u32| Record {
            change_block: block - 1,
            ..change(block)
        }),
        ("recorded one block on", &|block: u32| Record {
            change_block: block + 1,
            ..change(block)
        }),
        ("recorded in block 0", &|block: u32| Record {
            change_block: 0,
            ..change(block)
        }),
        ("another previous pair", &|block: u32| Record {
            previous: Pair { limit: 1, setup: 1 },
            ..change(block)
        }),
        ("the new pair as its own previous pair", &|block: u32| {
            Record {
                previous: to,
                ..change(block)
            }
        }),
    ];
    for (name, make) in cases {
        let error = put_claim_gas(&mut chain, make);
        assert_eq!(error.as_deref(), Some(CLAIM_GAS_NOT_RECORDED), "{name}");
        assert_eq!(claim_gas_stored(&chain), None, "{name}");
    }
    // The record changed in the block of the put is taken.
    let block = next_block(&chain);
    assert_eq!(put_claim_gas(&mut chain, &change), None);
    assert_eq!(
        claim_gas_stored(&chain),
        Some(claim_gas_row(&change(block)))
    );
}

/// A put whose condition does not hold writes nothing, and its row is held
/// to the rule all the same, as every row of `native` a service writes.
#[test]
fn a_put_of_the_claim_gas_row_is_checked_whether_or_not_its_condition_holds() {
    use psibase::claim_gas::{changed, Pair, DEFAULT_RECORD};
    let other = Pair {
        limit: 3_000_000_000,
        setup: 60_000,
    };
    let key = claim_gas_key();
    // A row is there, and the condition is "where there is none" (1).
    let (mut chain, record) = chain_with_a_changed_pair("claim-gas-condition");
    let stored = claim_gas_row(&record);
    let soon = claim_gas_row(&changed(&record, next_block(&chain), other));
    let error = chain.run(native_puts(&[(&key, &soon, 1)])).error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_TOO_SOON));
    let error = chain
        .run(native_puts(&[(&key, &b"junk"[..], 1)]))
        .error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_FORMAT));
    assert_eq!(claim_gas_stored(&chain), Some(stored.clone()));
    // No row is there, and the condition is "where there is one" (2).
    let mut chain = Chain::new("claim-gas-condition-none");
    chain.set_privileged(true);
    let error = chain
        .run(native_puts(&[(&key, &b"junk"[..], 2)]))
        .error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_FORMAT));
    let unrecorded = claim_gas_row(&changed(&DEFAULT_RECORD, 0, other));
    let error = chain
        .run(native_puts(&[(&key, &unrecorded, 2)]))
        .error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_NOT_RECORDED));
    // A row the rule takes, under that condition: no error, and no row.
    let taken = claim_gas_row(&changed(&DEFAULT_RECORD, next_block(&chain), other));
    assert_eq!(
        chain.run(native_puts(&[(&key, &taken, 2)])).error_text(),
        None
    );
    assert_eq!(claim_gas_stored(&chain), None);
}

/// The row is never removed, by its key or in a range: a chain that has
/// set a pair does not fall back to the default record.
#[test]
fn the_claim_gas_record_is_not_removed() {
    use psibase::claim_gas::DEFAULT_RECORD;
    let (mut chain, record) = chain_with_a_changed_pair("claim-gas-removed");
    let key = claim_gas_key();
    let stored = claim_gas_row(&record);
    let error = chain.run(native_remove(&key)).error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_REMOVED));
    assert_eq!(claim_gas_stored(&chain), Some(stored.clone()));
    let error = chain
        .run(native_remove_range(&[0, 32], &[0, 33]))
        .error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_REMOVED), "in a range");
    assert_eq!(claim_gas_stored(&chain), Some(stored));
    assert_eq!(claim_gas_read(&chain), Ok(record));
    // Of a key that has no row nothing is asked, as everywhere in `native`.
    let mut chain = Chain::new("claim-gas-removed-none");
    chain.set_privileged(true);
    assert_eq!(chain.run(native_remove(&key)).error_text(), None);
    assert_eq!(claim_gas_read(&chain), Ok(DEFAULT_RECORD));
}

/// The rule itself, by the vector file's cases (`table.puts` of
/// `claim-gas.json`, which the node program written in C++ is to read
/// too), through the one function a put of the row calls: the row there,
/// the number of the block, the key and the value, and what the put ends
/// with. A test chain does not reach 1,048,576 blocks: the cases at the
/// reach are held here. Then the file's `change` cases, each as a put.
#[test]
fn a_put_of_the_claim_gas_row_is_as_the_vectors_say() {
    use psibase::claim_gas::{changed, Pair, Record};
    use psinode_native::native_functions::verify_claim_gas_put;
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/claim-gas.json"
    ))
    .unwrap();
    let table = &file["table"];
    assert_eq!(table["number"].as_u64(), Some(32));
    assert_eq!(unhex(table["key"].as_str().unwrap()), claim_gas_key());
    assert_eq!(table["removed"].as_str(), Some(CLAIM_GAS_REMOVED));
    let bytes = |v: &serde_json::Value| unhex(v.as_str().unwrap());
    let mut failures = Vec::new();
    let mut texts = std::collections::BTreeMap::new();
    let mut accepted = 0;
    for case in table["puts"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let before = case["before"].as_str().map(unhex);
        let block = u32::try_from(case["block"].as_u64().unwrap()).unwrap();
        let result = verify_claim_gas_put(
            &bytes(&case["key"]),
            &bytes(&case["value"]),
            before.as_deref(),
            block,
        )
        .map_err(|e| e.what());
        let expected = match case["outcome"].as_str().unwrap() {
            "accepted" => Ok(()),
            "refused" => Err(case["why"].as_str().unwrap().to_string()),
            other => panic!("{name}: outcome {other}"),
        };
        if result != expected {
            failures.push(format!("{name}: {result:?}, the file: {expected:?}"));
        }
        match expected {
            Ok(()) => accepted += 1,
            Err(why) => *texts.entry(why).or_insert(0) += 1,
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let seen: Vec<&str> = texts.keys().map(String::as_str).collect();
    let mut all = vec![
        CLAIM_GAS_FORMAT,
        CLAIM_GAS_KEY,
        CLAIM_GAS_WITHOUT_PAIR,
        CLAIM_GAS_TOO_SOON,
        CLAIM_GAS_NOT_RECORDED,
    ];
    all.sort();
    assert_eq!(seen, all, "G1 to G5");
    assert!(accepted >= 11, "{accepted}");

    let n64 = |v: &serde_json::Value| v.as_str().unwrap().parse::<u64>().unwrap();
    let (mut may, mut may_not) = (0, 0);
    for case in file["change"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let before = Record {
            current: Pair {
                limit: n64(&case["limit"]),
                setup: n64(&case["setup"]),
            },
            previous: Pair {
                limit: n64(&case["previousLimit"]),
                setup: n64(&case["previousSetup"]),
            },
            change_block: u32::try_from(case["changeBlock"].as_u64().unwrap()).unwrap(),
        };
        let block = u32::try_from(case["block"].as_u64().unwrap()).unwrap();
        let to = Pair {
            limit: before.current.limit + 1,
            setup: before.current.setup,
        };
        let result = verify_claim_gas_put(
            &claim_gas_key(),
            &claim_gas_row(&changed(&before, block, to)),
            Some(claim_gas_row(&before).as_slice()),
            block,
        )
        .map_err(|e| e.what());
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                assert_eq!(result, Ok(()), "{name}");
                may += 1;
            }
            "refused" => {
                assert_eq!(result, Err(CLAIM_GAS_TOO_SOON.to_string()), "{name}");
                may_not += 1;
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert!(may >= 3 && may_not >= 3, "{may} and {may_not}");
}

// THE FURTHER CODE ENTRIES OF ACCOUNTS (gofractally/psibase#3374): native
// table 34, one row an account beside its code row, which a privileged
// service writes (`setcode`) and the node holds, at every put, to the one
// canonical form (`psibase::CodeEntriesRow::canonical`).

/// The key of an account's row of code entries.
fn entries_key(name: &str) -> Vec<u8> {
    psio::to_key(&psibase::code_entries_key(name.parse().unwrap()))
}

/// The row of an account with these entries, packed: each a kind and the
/// byte its hash is 32 of.
fn entries_row(name: &str, entries: &[(u8, u8)]) -> Vec<u8> {
    psio::to_pssz(&psibase::CodeEntriesRow {
        account: name.parse().unwrap(),
        entries: entries
            .iter()
            .map(|(kind, byte)| psibase::CodeEntry {
                kind: *kind,
                hash: [*byte; 32].into(),
            })
            .collect(),
    })
}

/// `code-entries.json`: the rows of table 34 and what each is held to,
/// written by a program that packs and reads the row by itself. The node
/// program written in C++ is to read the same file.
fn code_entries_vectors() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/code-entries.json"
    ))
    .unwrap()
}

/// The cases of the vector file with a member this node does not know
/// (in the row, in each entry, in one entry among others): each its name
/// and its bytes. A reader that skips what it does not know reads a row
/// from every one of them, so a check built on such a reader takes them;
/// that is asserted here, of each.
fn rows_with_a_member_more() -> Vec<(String, Vec<u8>)> {
    let file = code_entries_vectors();
    let rows: Vec<(String, Vec<u8>)> = file["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|case| case.get("skipping").is_some())
        .map(|case| {
            assert_eq!(case["key"].as_str().map(unhex), Some(entries_key("alice")));
            (
                case["name"].as_str().unwrap().to_string(),
                unhex(case["value"].as_str().unwrap()),
            )
        })
        .collect();
    assert!(rows.len() >= 4);
    for (name, value) in &rows {
        assert!(
            psio::from_pssz::<psibase::CodeEntriesRow>(value).is_ok(),
            "{name}: a reader that skips what it does not know reads a row"
        );
    }
    rows
}

/// The row the chain holds under a key of `native`, if it has one.
fn native_stored(chain: &Chain, key: &[u8]) -> Option<Vec<u8>> {
    chain
        .block()
        .db
        .kv_get_raw(psibase::DbId::Native, key)
        .unwrap()
}

/// A privileged service puts, changes and removes an account's row of
/// code entries, and each write is counted for storage as any row a
/// service writes: by the row's key and value, and by the difference when
/// a row takes the place of another. A service without the privilege
/// writes none.
#[test]
fn a_privileged_service_writes_an_accounts_code_entries() {
    use psibase::{storage_cost, StorageUsage};
    let mut chain = Chain::new("code-entries");
    chain.set_privileged(true);
    let none = StorageUsage {
        objectiveAdded: 0,
        objectiveRemoved: 0,
        writeOnlyAdded: 0,
        writeOnlyRemoved: 0,
    };
    let key = entries_key("alice");
    assert_eq!(key, [0, 34, 0, 0x09, 0x17, 0x8f, 0, 0, 0, 0, 0]);
    let one = entries_row("alice", &[(psibase::SITE_KIND, 0xab)]);
    let two = entries_row("alice", &[(psibase::SITE_KIND, 0xab), (2, 0xcd)]);
    assert_eq!((one.len(), two.len()), (54, 92));
    assert_eq!(native_stored(&chain, &key), None, "no account has a row");

    let (trace, usage) = chain.run_usage(native_put(&key, &one));
    assert_eq!(trace.error_text(), None);
    assert_eq!(native_stored(&chain, &key), Some(one.clone()));
    assert_eq!(
        usage,
        StorageUsage {
            objectiveAdded: storage_cost(11, 54),
            ..none.clone()
        },
        "a new row: its key and its value"
    );
    // One entry more: the difference.
    let (trace, usage) = chain.run_usage(native_put(&key, &two));
    assert_eq!(trace.error_text(), None);
    assert_eq!(native_stored(&chain, &key), Some(two.clone()));
    assert_eq!(
        usage,
        StorageUsage {
            objectiveAdded: storage_cost(11, 92) - storage_cost(11, 54),
            ..none.clone()
        }
    );
    // Another hash under a kind: the row is as long as it was.
    let other = entries_row("alice", &[(psibase::SITE_KIND, 0xef), (2, 0xcd)]);
    let (trace, usage) = chain.run_usage(native_put(&key, &other));
    assert_eq!(trace.error_text(), None);
    assert_eq!(native_stored(&chain, &key), Some(other));
    assert_eq!(usage, none);
    // A ROW WITH A MEMBER THIS NODE DOES NOT KNOW IS NOT WRITTEN, though
    // a reader that skips such members reads a row from it: the check is
    // of the exact bytes. What was there stays.
    let there = native_stored(&chain, &key);
    for (name, wider) in rows_with_a_member_more() {
        let (trace, usage) = chain.run_usage(native_put(&key, &wider));
        assert_eq!(
            trace.error_text().as_deref(),
            Some("CodeEntriesRow has invalid format"),
            "{name}"
        );
        assert_eq!(usage, none, "{name}");
        assert_eq!(native_stored(&chain, &key), there, "{name}");
    }
    // One entry fewer: the difference, as removed.
    let (trace, usage) = chain.run_usage(native_put(&key, &one));
    assert_eq!(trace.error_text(), None);
    assert_eq!(
        usage,
        StorageUsage {
            objectiveRemoved: storage_cost(11, 92) - storage_cost(11, 54),
            ..none.clone()
        }
    );
    // Another account's row is another row.
    let bob = entries_key("bob");
    let bobs = entries_row("bob", &[(7, 1)]);
    assert_eq!(chain.run(native_put(&bob, &bobs)).error_text(), None);
    assert_eq!(native_stored(&chain, &bob), Some(bobs.clone()));
    assert_eq!(native_stored(&chain, &key), Some(one.clone()));
    // The row removed: an account with no entry has no row.
    let (trace, usage) = chain.run_usage(native_remove(&key));
    assert_eq!(trace.error_text(), None);
    assert_eq!(native_stored(&chain, &key), None);
    assert_eq!(
        usage,
        StorageUsage {
            objectiveRemoved: storage_cost(11, 54),
            ..none.clone()
        }
    );
    assert_eq!(native_stored(&chain, &bob), Some(bobs.clone()));

    // A service without the privilege opens no write handle to `native`:
    // it neither puts a row nor removes one.
    chain.set_privileged(false);
    const NO_DATABASE: &str = "service may not open databases";
    let error = chain.run(native_put(&key, &one)).error_text();
    assert_eq!(error.as_deref(), Some(NO_DATABASE));
    assert_eq!(native_stored(&chain, &key), None);
    let error = chain.run(native_remove(&bob)).error_text();
    assert_eq!(error.as_deref(), Some(NO_DATABASE));
    assert_eq!(native_stored(&chain, &bob), Some(bobs));
}

/// Every put of a row of table 34 is held to the canonical form, whoever
/// makes it: a row that breaks a rule is refused in that rule's own words
/// (the library's, `psibase::NotCodeEntries`), fails its transaction, and
/// leaves what was there. Where there was no row, and where there was one.
#[test]
fn a_code_entries_row_that_breaks_a_rule_is_refused_in_the_rules_own_words() {
    const FORMAT: &str = "CodeEntriesRow has invalid format";
    const KEY: &str = "CodeEntriesRow has incorrect key";
    const NO_ACCOUNT: &str =
        "CodeEntriesRow is of an account whose primary is 0, which is no account";
    const NO_ENTRY: &str = "CodeEntriesRow has no entry: an account with no entry has no row";
    const KIND_ZERO: &str =
        "CodeEntriesRow has an entry of kind 0: an account's own program is in its code row";
    const ZERO_HASH: &str = "CodeEntriesRow has an entry whose hash is all zeros";
    const NOT_RISING: &str = "CodeEntriesRow's kinds do not strictly rise";
    const NUMBER_255: &str = "#aaaaaaaaaaaaa+255";
    assert_eq!(entries_key(NUMBER_255)[3..], [0, 0, 0, 0, 0, 0, 0, 255]);
    let key = entries_key("alice");
    let good = entries_row("alice", &[(1, 0xab), (2, 0xcd)]);
    let mut longer = good.clone();
    longer.push(0);
    let mut longer_key = key.clone();
    longer_key.push(0);
    let cases: Vec<(&str, Vec<u8>, Vec<u8>, &str)> = vec![
        ("other bytes", key.clone(), b"junk".to_vec(), FORMAT),
        ("no bytes", key.clone(), Vec::new(), FORMAT),
        ("one byte more", key.clone(), longer, FORMAT),
        (
            "one byte short",
            key.clone(),
            good[..good.len() - 1].to_vec(),
            FORMAT,
        ),
        (
            "another account's key",
            entries_key("bob"),
            good.clone(),
            KEY,
        ),
        ("a key that goes on", longer_key, good.clone(), KEY),
        // (account 0, whose name is the empty one, is no account; nor is
        // a number whose primary is 0: the last of them, 255, is written
        // as the primary 0 in 13 letters and its last byte)
        (
            "account 0",
            entries_key(""),
            entries_row("", &[(1, 0xab), (2, 0xcd)]),
            NO_ACCOUNT,
        ),
        (
            "account 0 with no entry",
            entries_key(""),
            entries_row("", &[]),
            NO_ACCOUNT,
        ),
        (
            "the account numbered 255",
            entries_key(NUMBER_255),
            entries_row(NUMBER_255, &[(1, 0xab), (2, 0xcd)]),
            NO_ACCOUNT,
        ),
        ("no entry", key.clone(), entries_row("alice", &[]), NO_ENTRY),
        (
            "kind 0",
            key.clone(),
            entries_row("alice", &[(0, 0xab), (1, 0xcd)]),
            KIND_ZERO,
        ),
        (
            "a hash of zeros",
            key.clone(),
            entries_row("alice", &[(1, 0xab), (2, 0)]),
            ZERO_HASH,
        ),
        (
            "a kind twice",
            key.clone(),
            entries_row("alice", &[(1, 0xab), (1, 0xcd)]),
            NOT_RISING,
        ),
        (
            "kinds falling",
            key.clone(),
            entries_row("alice", &[(2, 0xab), (1, 0xcd)]),
            NOT_RISING,
        ),
    ];
    let texts: std::collections::BTreeSet<&str> = cases.iter().map(|case| case.3).collect();
    assert_eq!(texts.len(), 7, "a text for each rule");

    // THE CAUSE of each refusal is the node's cause for an argument (8,
    // `causes` of host-api.json; the vector file states it), never the
    // service's own abort (0).
    let file = code_entries_vectors();
    let cause = file["put"]["cause"].as_u64().map(|cause| cause as u32);
    assert_eq!(cause, Some(psinode_native::error::Cause::Argument as u32));
    assert_eq!(cause, Some(8));

    // Where the account has no row.
    let mut chain = Chain::new("code-entries-rules");
    chain.set_privileged(true);
    for (name, at, value, text) in &cases {
        let error = chain.run(native_put(at, value)).error_text();
        assert_eq!(error.as_deref(), Some(*text), "{name}");
        assert_eq!(chain.last_cause, cause, "{name}");
        assert_eq!(native_stored(&chain, at), None, "{name}");
    }
    // The row in canonical form is taken: only the rows were at fault.
    assert_eq!(chain.run(native_put(&key, &good)).error_text(), None);
    assert_eq!(native_stored(&chain, &key), Some(good.clone()));
    // Where it has one: the row stays as it was.
    for (name, at, value, text) in &cases {
        let error = chain.run(native_put(at, value)).error_text();
        assert_eq!(error.as_deref(), Some(*text), "{name}, over a row");
        assert_eq!(chain.last_cause, cause, "{name}, over a row");
        assert_eq!(native_stored(&chain, &key), Some(good.clone()), "{name}");
    }
    // A row with a member this node does not know, over the row: refused
    // for its format, as any bytes that are not exactly a packed row.
    for (name, wider) in rows_with_a_member_more() {
        let error = chain.run(native_put(&key, &wider)).error_text();
        assert_eq!(error.as_deref(), Some(FORMAT), "{name}");
        assert_eq!(chain.last_cause, cause, "{name}");
        assert_eq!(native_stored(&chain, &key), Some(good.clone()), "{name}");
    }

    // THE VECTOR FILE, row by row, each as a put where its key has no
    // row: taken and stored as it is, or refused in the file's words with
    // that cause, nothing stored. The table is the key's first two bytes,
    // and every key of table 34 reaches this check whatever follows them
    // (another index, a longer key). A key that is not of table 34 does
    // not: such a put ends with another table's refusal, and the case is
    // the library's alone.
    let mut chain = Chain::new("code-entries-vectors");
    chain.set_privileged(true);
    let (mut taken, mut refused, mut elsewhere) = (0, 0, 0);
    let mut texts = std::collections::BTreeSet::new();
    for case in file["rows"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let at = unhex(case["key"].as_str().unwrap());
        let value = unhex(case["value"].as_str().unwrap());
        let error = chain.run(native_put(&at, &value)).error_text();
        if !at.starts_with(&[0, 34]) {
            assert!(error.is_some(), "{name}");
            assert_ne!(error.as_deref(), case["why"].as_str(), "{name}");
            elsewhere += 1;
            continue;
        }
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                assert_eq!(error, None, "{name}");
                assert_eq!(native_stored(&chain, &at), Some(value), "{name}");
                assert_eq!(chain.run(native_remove(&at)).error_text(), None);
                taken += 1;
            }
            "refused" => {
                assert_eq!(error.as_deref(), case["why"].as_str(), "{name}");
                assert_eq!(chain.last_cause, cause, "{name}");
                texts.insert(error.unwrap());
                refused += 1;
            }
            other => panic!("{name}: outcome {other}"),
        }
        assert_eq!(native_stored(&chain, &at), None, "{name}");
    }
    assert_eq!(texts.len(), 7, "a case for each rule: {texts:?}");
    assert!(taken >= 9 && refused >= 43 && elsewhere == 3);
}

/// `serviceWrites` of doc/consensus/vectors/delta-attest-rules.json: what
/// a service's put and remove in the two tables of attesting delta sets end
/// with, and the row after. The outcomes are the file's, written by hand in
/// its model; this holds the node to them.
#[test]
fn a_services_writes_to_the_rows_of_attesting_are_as_the_vectors_say() {
    use psibase::DbId;
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/delta-attest-rules.json"
    ))
    .unwrap();
    let cases = vectors["serviceWrites"].as_array().unwrap();
    assert!(cases.len() >= 9);
    let mut chain = Chain::new("delta-attest-service-writes");
    chain.set_privileged(true);
    let word = |data: &mut Vec<u8>, n: u32| data.extend_from_slice(&n.to_le_bytes());
    let bytes = |data: &mut Vec<u8>, b: &[u8]| {
        data.extend_from_slice(&(b.len() as u32).to_le_bytes());
        data.extend_from_slice(b);
    };
    let optional = |v: &serde_json::Value| v.as_str().map(unhex);
    let mut failures = Vec::new();
    let (mut refused, mut nothing) = (0, 0);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let key = unhex(case["key"].as_str().unwrap());
        let before = optional(&case["rowBefore"]);
        // The state before: the row as the node wrote it, or none
        let bc = chain.block();
        match &before {
            Some(row) => bc.db.kv_put_raw(DbId::Native, &key, row).unwrap(),
            None => bc.db.kv_remove_raw(DbId::Native, &key).unwrap(),
        }
        chain.finish(bc);
        // kvOpen native (2) for reading and writing, then the one call
        let mut data = MAGIC.to_vec();
        word(&mut data, 11);
        word(&mut data, 2);
        bytes(&mut data, &[]);
        word(&mut data, 3);
        match case["op"].as_str().unwrap() {
            "put" => {
                word(&mut data, 16);
                word(&mut data, 2);
                bytes(&mut data, &key);
                bytes(&mut data, &optional(&case["value"]).unwrap());
                word(&mut data, 0);
            }
            "remove" => {
                assert!(case["value"].is_null());
                word(&mut data, 17);
                word(&mut data, 2);
                bytes(&mut data, &key);
            }
            other => panic!("{other}"),
        }
        let error = chain.run(data).error_text();
        let after = chain.block().db.kv_get_raw(DbId::Native, &key).unwrap();
        let expected = match case["outcome"].as_str().unwrap() {
            "refused" => {
                refused += 1;
                Some(case["why"].as_str().unwrap().to_string())
            }
            "nothing" => {
                nothing += 1;
                assert!(case["why"].is_null());
                None
            }
            other => panic!("{other}"),
        };
        if error != expected {
            failures.push(format!(
                "{name}: ended with {error:?}, the file: {expected:?}"
            ));
        }
        if after != optional(&case["rowAfter"]) {
            failures.push(format!(
                "{name}: the row after is {:?}",
                after.map(|r| hex(&r))
            ));
        }
    }
    println!(
        "{} cases: {refused} refused, {nothing} that change nothing",
        cases.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// L4 of doc/consensus/header-v2.md, for a transaction: a claim that
/// names no service is refused whatever its proof, the empty one too. A
/// transaction's claim is checked by calling the service it names, and
/// there is none (doc/consensus/vectors/claim-without-service.json).
#[test]
fn a_transactions_claim_that_names_no_service_is_refused() {
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/claim-without-service.json"
    ))
    .unwrap();
    let chain = Chain::new("claim-without-service");
    let mut cases = 0;
    for case in vectors["cases"].as_array().unwrap() {
        if case["where"] != "a transaction's claim" {
            continue;
        }
        cases += 1;
        assert_eq!(case["outcome"], "refused");
        let transaction = Transaction {
            tapos: psibase::Tapos {
                refBlockIndex: chain.head_slot(),
                claimBudget: one_claim_budget(),
                ..Default::default()
            },
            actions: vec![Action {
                sender: conf(),
                service: conf(),
                ..Default::default()
            }],
            claims: vec![Claim::default()],
        };
        let trx = SignedTransaction {
            transaction: psio::pssz::Nested::new(&transaction).unwrap(),
            proofs: vec![unhex(case["proof"].as_str().unwrap())],
            subjectiveData: None,
        };
        // (with the budget of a claim, so that it is the claim that is
        // refused)
        assert_eq!(
            chain.check_proofs(&trx).err().as_deref(),
            Some("a transaction's claim names no code"),
            "a proof of {:?}",
            case["proof"]
        );
    }
    assert_eq!(cases, 2);
}

/// A service that calls `getSequence` once.
const SEQUENCE_WAT: &str = r#"
(module
  (import "env" "getSequence" (func $getSequence (result i64)))
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (drop (call $getSequence))))
"#;

/// `getSequence` (gofractally/psibase#2580) by the kind of run: a
/// transaction and a trial run may call it, a query, a callback and proof
/// verification may not; and the call that would pass 2^24 - 1 for a
/// block fails.
#[test]
fn get_sequence_is_a_transactions_and_a_block_has_2_to_the_24() {
    use psinode_native::native_functions::MAX_SEQUENCE_COUNT;
    let mut chain = Chain::with("sequence", None, &wat::parse_str(SEQUENCE_WAT).unwrap())
        .unwrap_or_else(|e| panic!("genesis: {e}"));
    // (a verify service, so that it runs in proof verification at all;
    // in a transaction it may call like any other)
    chain.set_privileged(true);
    // (the code a claim names is the same module, named by its hash)
    let by_hash = conf_hash(&chain);
    let run = |bc: &Rc<BlockContext>, mode: DbMode| -> Option<String> {
        let (tc, action) = conf_run(bc, mode, &by_hash, Vec::new());
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        tc.exec_non_trx_action(0, action).err().map(|e| e.what())
    };
    const REFUSED: &str = "getSequence can only be called by a transaction";
    let bc = chain.block();
    for (name, mode, expected) in [
        ("transaction", DbMode::transaction(), None),
        ("speculative", DbMode::speculative(), None),
        ("rpc", DbMode::rpc(), Some(REFUSED)),
        ("callback", DbMode::callback(), Some(REFUSED)),
        ("verify", DbMode::verify_listed(), Some(REFUSED)),
        ("the code a claim names", DbMode::verify(), Some(REFUSED)),
    ] {
        assert_eq!(run(&bc, mode).as_deref(), expected, "{name}");
    }
    // Only the two calls that were answered counted
    assert_eq!(bc.sequence_count.get(), 2);
    // The last number of a block, and the call after it
    bc.sequence_count.set(MAX_SEQUENCE_COUNT);
    assert_eq!(run(&bc, DbMode::transaction()), None);
    assert_eq!(
        run(&bc, DbMode::transaction()).as_deref(),
        Some("getSequence: the block has no more sequence numbers")
    );
    // A new block counts from 0
    assert_eq!(chain.block().sequence_count.get(), 0);
}

/// A transaction has a share of a block's sequence numbers
/// (gofractally/psibase#2655): the call after its 1,024th fails that
/// transaction alone, the next transaction of the block is answered as
/// before, and a trial run counts as the real one does. So a block's
/// 2^24 numbers are not one transaction's to take: that takes
/// 2^24 / 1,024 = 16,384 transactions in one block.
#[test]
fn a_transaction_takes_no_more_than_its_share_of_sequence_numbers() {
    use psinode_native::native_functions::{MAX_SEQUENCE_COUNT, SEQUENCE_SHARE};
    assert_eq!(SEQUENCE_SHARE, 1024);
    assert_eq!((MAX_SEQUENCE_COUNT + 1) / SEQUENCE_SHARE, 16_384);
    // A service that calls `getSequence` as many times as it is built for.
    let looping = |times: u32| {
        wat::parse_str(format!(
            r#"(module
  (import "env" "getSequence" (func $getSequence (result i64)))
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (local $i i32)
    (local.set $i (i32.const {times}))
    (loop $l
      (drop (call $getSequence))
      (local.set $i (i32.sub (local.get $i) (i32.const 1)))
      (br_if $l (local.get $i)))))"#
        ))
        .unwrap()
    };
    const PAST: &str = "getSequence: this transaction has no more sequence numbers";
    for (times, mode, expected) in [
        (SEQUENCE_SHARE, DbMode::transaction(), None),
        (SEQUENCE_SHARE + 1, DbMode::transaction(), Some(PAST)),
        (SEQUENCE_SHARE, DbMode::speculative(), None),
        (SEQUENCE_SHARE + 1, DbMode::speculative(), Some(PAST)),
    ] {
        let mut chain = Chain::with("sequence", None, &looping(times))
            .unwrap_or_else(|e| panic!("genesis: {e}"));
        chain.set_privileged(true);
        let bc = chain.block();
        let run = || -> Option<String> {
            let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), mode);
            let _session = bc.db.start_write(chain.writer.clone()).unwrap();
            tc.exec_non_trx_action(
                0,
                Action {
                    sender: conf(),
                    service: conf(),
                    method: MethodNumber::from("run"),
                    rawData: Vec::new(),
                },
            )
            .err()
            .map(|e| e.what())
        };
        assert_eq!(run().as_deref(), expected, "{times} calls");
        // The next transaction of the block has a share of its own: it is
        // answered or refused as the first was, whatever the first took.
        let before = bc.sequence_count.get();
        assert_eq!(run().as_deref(), expected, "{times} calls, again");
        // (what a run took before it failed is put back by whoever runs
        // the transaction, `push_transaction`; here the count shows that
        // no run was answered more than its share)
        assert!(bc.sequence_count.get() - before <= SEQUENCE_SHARE);
        assert!(bc.sequence_count.get() <= 2 * SEQUENCE_SHARE);
    }
}

/// The time of a block (gofractally/psibase#2580, gofractally/psibase#2581):
/// later than its parent's, so no two blocks have the same second, which
/// is what `getSequence` numbers by, and at most 2^32 - 2 seconds since
/// 1970.
#[test]
fn a_blocks_time_is_later_than_its_parents_and_within_range() {
    let mut chain = Chain::new("block-time");
    // (a block's time is a whole number of seconds from 0, so the chain is
    // taken on until its head has a second before it: a time earlier than
    // the parent's has to be one a block can be given)
    while chain.block().current.borrow().header.time.ticks() < 3 {
        let bc = chain.block();
        chain.finish(bc);
    }
    // (a block without a time is one second after its parent)
    let next = chain.block().current.borrow().header.time;
    assert!(next.ticks() >= 3);
    let start_at = |time: psibase::BlockTime| -> Option<String> {
        let bc = BlockContext::new(
            &chain.system_context,
            chain.revision.clone(),
            chain.writer.clone(),
            true,
        )
        .unwrap();
        bc.start(Some(time), AccountNumber::default(), 0, 0)
            .err()
            .map(|e| e.what())
    };
    let start = |seconds_offset: i64| -> Option<String> {
        start_at(
            psibase::block_time_from_seconds(i64::from(next.ticks()) + seconds_offset).unwrap(),
        )
    };
    assert_eq!(start(0), None);
    assert_eq!(start(5), None);
    // In its parent's second, and before it
    assert_eq!(start(-1).as_deref(), Some("block is in the past"));
    assert_eq!(start(-2).as_deref(), Some("block is in the past"));
    // The last time a block can have is 2^32 - 2 seconds
    assert_eq!(
        start_at(psibase::BlockTime::from_ticks(u32::MAX)).as_deref(),
        Some("a block's time must be within 1970 to 2106")
    );
    assert_eq!(start_at(psibase::BlockTime::from_ticks(u32::MAX - 1)), None);
}

// ---------------------------------------------------------------------
// A SERVICE HAS A CLAIM CHECKED: `call` IN THE RUN MODE `verify`
// (doc/consensus/claims-build.md, 3.5). The value 3 of `call`'s `flags`:
// `service` is then the id of stored code, and the node runs that code as
// it runs the code a transaction's claim names (3.2), for whoever asks.

/// `call`'s flag value for the run mode `verify`. The number is the rule:
/// these tests do not read it from the node.
const RUN_MODE_VERIFY: u64 = 3;

/// A script of the conformance service (`rust/node/conformance`), op by
/// op.
struct Ops(Vec<u8>);

impl Ops {
    fn new() -> Ops {
        Ops(MAGIC.to_vec())
    }
    fn word(mut self, value: u32) -> Ops {
        self.0.extend_from_slice(&value.to_le_bytes());
        self
    }
    /// The number of an operation: what follows are its arguments
    fn op(self, number: u32) -> Ops {
        self.word(number)
    }
    fn wide(self, value: u64) -> Ops {
        self.word(value as u32).word((value >> 32) as u32)
    }
    fn bytes(self, bytes: &[u8]) -> Ops {
        let mut ops = self.word(bytes.len() as u32);
        ops.0.extend_from_slice(bytes);
        ops
    }
    /// Op 9, `call`: what it appends to the output is the call's result
    /// (8 bytes) and the `dest` bytes of its destination, which hold EE
    /// where nothing was written.
    fn call(
        self,
        sender: u64,
        service: u64,
        method: u64,
        args: &[u8],
        flags: u64,
        dest: u32,
    ) -> Ops {
        self.op(9)
            .wide(sender)
            .wide(service)
            .wide(method)
            .bytes(args)
            .wide(flags)
            .word(dest)
    }
    /// Op 9 of an action by hash (doc/consensus/claims-build.md, H.5):
    /// `service` 0, and as data the 32 bytes of `code` before `args`.
    fn call_code(
        self,
        sender: u64,
        code: &psibase::Checksum256,
        method: u64,
        args: &[u8],
        flags: u64,
        dest: u32,
    ) -> Ops {
        self.call(sender, 0, method, &[&code[..], args].concat(), flags, dest)
    }
    /// Op 10, `setRetval`: the script's output is then not what the
    /// service returns.
    fn returns(self, value: &[u8]) -> Ops {
        self.op(10).bytes(value)
    }
    fn done(self) -> Vec<u8> {
        self.0
    }
}

/// What one `call` of a script appended to its output at `at`: the call's
/// result and the `dest` bytes of its destination.
fn call_answer(output: &[u8], at: usize, dest: usize) -> (i64, Vec<u8>) {
    (
        i64::from_le_bytes(output[at..at + 8].try_into().unwrap()),
        output[at + 8..at + 8 + dest].to_vec(),
    )
}

/// The errors of the calls an action made, in their order, as its trace
/// has them: `None` for a call that did not fail.
fn errors_of_calls(action: &psibase::ActionTrace) -> Vec<Option<String>> {
    action
        .inner_traces
        .iter()
        .filter_map(|inner| match &inner.inner {
            psibase::InnerTraceEnum::ActionTrace(trace) => Some(trace.error_text()),
            _ => None,
        })
        .collect()
}

/// One action in this mode, in a block that is not kept: what the action
/// returned, or the text it failed with.
fn act_in(chain: &Chain, mode: DbMode, action: Action) -> Result<Vec<u8>, String> {
    let bc = chain.block();
    let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), mode);
    let _session = bc.db.start_write(chain.writer.clone()).unwrap();
    count_by_hash(&tc);
    let result = tc.exec_non_trx_action(0, action);
    let trace = tc.take_trace();
    match result {
        Ok(()) => Ok(trace.action_traces[0].raw_retval.clone()),
        Err(e) => {
            tc.set_failed();
            Err(e.what())
        }
    }
}

/// A script run by the conformance service under its account, in this
/// mode: [`act_in`].
fn script_in(chain: &Chain, mode: DbMode, script: Vec<u8>) -> Result<Vec<u8>, String> {
    act_in(
        chain,
        mode,
        Action {
            sender: conf(),
            service: conf(),
            method: MethodNumber::from("run"),
            rawData: script,
        },
    )
}

/// Stores a module as code the chain runs, under a version: its row. (The
/// conformance service writes the row, so it has the privilege here.)
fn store_code(chain: &mut Chain, module: &[u8], vm_version: u8) -> psibase::CodeByHashRow {
    let row = psibase::CodeByHashRow::of_module(module, 0, vm_version);
    let put = native_put(&psio::to_key(&row.key()), &psio::to_pssz(&row));
    assert_eq!(chain.run(put).error_text(), None);
    row
}

/// What names a row's code: its hash
fn hash_of(row: &psibase::CodeByHashRow) -> psibase::Checksum256 {
    row.codeHash
}

/// A checker that reads its proof: the last byte of its arguments, which
/// is the last byte of the proof of a packed `VerifyArgs`. `y`: it returns
/// 01. `n`: 00. `2`: the two bytes 01 00. `a`: it aborts with "no".
/// Anything else, and no arguments: it returns nothing.
fn reads_proof() -> Vec<u8> {
    wat::parse_str(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01\00no")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64) (param $args i32) (param $len i32)
    (local $last i32)
    (if (i32.eqz (local.get $len)) (then (return)))
    (local.set $last
      (i32.load8_u (i32.sub (i32.add (local.get $args) (local.get $len)) (i32.const 1))))
    (if (i32.eq (local.get $last) (i32.const 121))
      (then (call $setRetval (i32.const 0) (i32.const 1))))
    (if (i32.eq (local.get $last) (i32.const 110))
      (then (call $setRetval (i32.const 1) (i32.const 1))))
    (if (i32.eq (local.get $last) (i32.const 50))
      (then (call $setRetval (i32.const 0) (i32.const 2))))
    (if (i32.eq (local.get $last) (i32.const 97))
      (then (call $abort (i32.const 2) (i32.const 2))))))"#,
    )
    .unwrap()
}

/// The arguments of a claim's check for `code`, with this proof
fn verify_args(code: psibase::Checksum256, proof: &[u8]) -> Vec<u8> {
    let args = psio::to_pssz(&psibase::VerifyArgs {
        transactionHash: [0x5a; 32].into(),
        claim: Claim {
            verifier: code,
            rawData: b"a key".to_vec(),
        },
        proof: proof.to_vec(),
    });
    // (what `reads_proof` reads)
    assert_eq!(args.last(), proof.last());
    args
}

/// A service that asks: the first 32 bytes of its arguments are the hash
/// of the code it has asked, the rest are the arguments for that code, and
/// the method is passed on: its own arguments are the data of an action by
/// hash as they are. It returns exactly what it was answered. Told
/// of an abort it aborts in its turn with "told " and the bytes it was
/// given, unless its method is 1: then it goes on and returns nothing.
fn asker() -> Vec<u8> {
    wat::parse_str(
        r#"(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "told ")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64) (param $args i32) (param $len i32)
    (local $answer i64)
    (local.set $answer
      (call $call (local.get $service) (i64.const 0) (local.get $method)
        (local.get $args) (local.get $len)
        (i64.const 3) (i32.const 5) (i32.const 64)))
    (if (i64.ge_s (local.get $answer) (i64.const 0))
      (then
        (call $setRetval (i32.const 5) (i32.wrap_i64 (local.get $answer)))
        (return)))
    (if (i64.eq (local.get $method) (i64.const 1)) (then (return)))
    ;; -size - 1: the abort's bytes are at the destination, after "told "
    (call $abort (i32.const 0)
      (i32.add (i32.const 5) (i32.wrap_i64 (i64.sub (i64.const -1) (local.get $answer)))))))"#,
    )
    .unwrap()
}

/// Test 1 of 3.5. A SERVICE ASKS, AND IS GIVEN WHAT THE CHECKER RETURNED:
/// `call` with the flag value 3 answers as any call does. The node decides
/// nothing: 01 is the checker's yes and the caller reads it. A checker's
/// abort reaches the caller as an answer, and the caller goes on.
#[test]
fn a_service_has_code_asked_by_its_hash() {
    let mut chain = Chain::new("verify-call");
    chain.set_privileged(true);
    let code = hash_of(&store_code(&mut chain, &reads_proof(), 0));
    let asking = store_code(&mut chain, &asker(), 0);
    // (the service that asks needs no privilege)
    chain.set_privileged(false);
    let verify_sys = MethodNumber::from("verifySys").value;
    // What the conformance service, under its account, is answered: the
    // result of `call` and the 8 bytes of its destination
    let ask = |chain: &mut Chain, proof: &[u8]| -> Result<(i64, Vec<u8>), String> {
        let script = Ops::new()
            .call_code(
                conf().value,
                &code,
                verify_sys,
                &verify_args(code, proof),
                RUN_MODE_VERIFY,
                8,
            )
            .done();
        let trace = chain.run(script);
        match trace.error_text() {
            Some(error) => Err(error),
            None => Ok(call_answer(&trace.action_traces[0].raw_retval, 0, 8)),
        }
    };
    let untouched = 0xEE;
    // A GOOD PROOF: the one byte 01, as the checker returned it
    assert_eq!(
        ask(&mut chain, b"a proof: y"),
        Ok((1, [vec![1], vec![untouched; 7]].concat()))
    );
    // A BAD PROOF, by a checker that returns 00: the caller is given 00.
    // The node does not refuse for it: the caller's run goes on.
    assert_eq!(
        ask(&mut chain, b"a proof: n"),
        Ok((1, [vec![0], vec![untouched; 7]].concat()))
    );
    // Two bytes, and nothing: given as they are
    assert_eq!(
        ask(&mut chain, b"a proof: 2"),
        Ok((2, [vec![1, 0], vec![untouched; 6]].concat()))
    );
    assert_eq!(ask(&mut chain, b"a proof: ?"), Ok((0, vec![untouched; 8])));

    // THE CHECKER'S ABORT IS AN ANSWER TOO: the caller is told as any
    // caller is told of an abort (`-size - 1`, the bytes at the
    // destination), and its run goes on. (The rule has a test of its own
    // below.)
    assert_eq!(
        ask(&mut chain, b"a proof: a"),
        Ok((-3, [b"no".to_vec(), vec![untouched; 6]].concat()))
    );

    // The same through a service that says what it was told. Its account
    // is given the code by the node's own hand, as `set_privileged` writes
    // a code row.
    let asker_account: AccountNumber = "asker".parse().unwrap();
    {
        let bc = chain.block();
        let row = CodeRow {
            codeNum: asker_account,
            flags: 0,
            codeHash: asking.codeHash,
            vmType: 0,
            vmVersion: 0,
        };
        bc.db.kv_put(CodeRow::DB, &row.key(), &row).unwrap();
        chain.finish(bc);
    }
    let through = |chain: &Chain, method: u64, proof: &[u8]| -> Result<Vec<u8>, String> {
        let mut data = code.to_vec();
        data.extend_from_slice(&verify_args(code, proof));
        act_in(
            chain,
            DbMode::transaction(),
            Action {
                sender: asker_account,
                service: asker_account,
                method: MethodNumber::new(method),
                rawData: data,
            },
        )
    };
    assert_eq!(through(&chain, verify_sys, b"y"), Ok(vec![1]));
    assert_eq!(through(&chain, verify_sys, b"n"), Ok(vec![0]));
    assert_eq!(through(&chain, verify_sys, b"2"), Ok(vec![1, 0]));
    assert_eq!(through(&chain, verify_sys, b"?"), Ok(vec![]));
    // Told of the checker's abort, this caller aborts in its turn. The
    // abort is its own and the first of its run: the text is what `call`
    // gave it (the size as `-size - 1`, the checker's bytes at the
    // destination), not the checker's.
    assert_eq!(
        through(&chain, verify_sys, b"a"),
        Err("told no".to_string())
    );
    // (and one that goes on and returns is not stopped for it)
    assert_eq!(through(&chain, 1, b"a"), Ok(vec![]));
    // The same on a node that does not show where an abort began (a node
    // as it runs for users)
    let mut context = SystemContext::new(
        chain.system_context.shared_database.clone(),
        WasmCache::new(16, None).unwrap(),
    );
    context.trace = false;
    chain.system_context = Rc::new(context);
    assert_eq!(through(&chain, verify_sys, b"y"), Ok(vec![1]));
    assert_eq!(
        through(&chain, verify_sys, b"a"),
        Err("told no".to_string())
    );
    assert_eq!(through(&chain, 1, b"a"), Ok(vec![]));
}

/// Test 2 of 3.5. THE CALLEE IS ENTERED AS A CLAIM'S CODE IS: no sender
/// and no name, whoever asked and as whomever (doc/consensus/
/// claims-build.md, H.5: code named by its hash is told 0 and 0). The
/// method and the arguments are the caller's: the 32 bytes of the hash,
/// which ride before them in the action, are not handed on.
#[test]
fn the_code_a_service_asks_sees_no_sender_and_no_name() {
    let mut chain = Chain::new("verify-call-entry");
    admit_the_conformance_module_as_verify_code(&mut chain);
    // The conformance module asks its own code, by the hash of that code:
    // another instance, with no account.
    let code = conf_hash(&chain);
    let method = MethodNumber::from("anything").value;
    // (op 8: the callee returns the three words it was entered with and
    // the size of its arguments)
    let inner = Ops::new().op(8).done();
    let asks = |sender: u64| {
        Ops::new()
            .call_code(sender, &code, method, &inner, RUN_MODE_VERIFY, 28)
            .done()
    };
    let entered = |output: &[u8]| -> (i64, u64, u64, u64, u32) {
        let (result, words) = call_answer(output, 0, 28);
        let word = |at: usize| u64::from_le_bytes(words[at..at + 8].try_into().unwrap());
        (
            result,
            word(0),
            word(8),
            word(16),
            u32::from_le_bytes(words[24..28].try_into().unwrap()),
        )
    };
    let expected = (28, 0, 0, method, inner.len() as u32);

    // An account without the privilege, as itself
    let trace = chain.run(asks(conf().value));
    assert_eq!(trace.error_text(), None);
    let root = &trace.action_traces[0];
    assert_eq!(entered(&root.raw_retval), expected);
    // The trace has the callee's action in the caller's, as it was
    // entered: the action by hash, with no sender
    let called: Vec<&psibase::ActionTrace> = root
        .inner_traces
        .iter()
        .filter_map(|inner| match &inner.inner {
            psibase::InnerTraceEnum::ActionTrace(trace) => Some(trace),
            _ => None,
        })
        .collect();
    assert_eq!(called.len(), 1);
    assert_eq!(
        called[0].action,
        psibase::action_by_hash(&code, MethodNumber::new(method), &inner)
    );
    // As another sender, without the privilege: the rule of any call
    assert_eq!(
        chain.run(asks(7)).error_text().as_deref(),
        Some("service is not authorized to call as another sender")
    );
    // With the privilege, as another sender: the callee is told of none
    chain.set_privileged(true);
    assert_eq!(conf_hash(&chain), code);
    let trace = chain.run(asks(7));
    assert_eq!(trace.error_text(), None);
    assert_eq!(entered(&trace.action_traces[0].raw_retval), expected);
    // In a node's own runs (a query, a callback) and a trial run
    for mode in [DbMode::rpc(), DbMode::callback(), DbMode::speculative()] {
        let output = script_in(&chain, mode, asks(conf().value));
        assert_eq!(output.as_deref().map(entered), Ok(expected), "{mode:?}");
    }
}

/// A module that tells what it was entered with: the three words of
/// `called`, the word its `start` was handed, the size of its arguments,
/// and the arguments themselves.
fn tells_its_entry() -> Vec<u8> {
    wat::parse_str(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (global $started (mut i64) (i64.const -1))
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "start") (param $service i64) (global.set $started (local.get $service)))
  (func (export "called") (param $sender i64) (param $service i64) (param $method i64)
        (param $args i32) (param $len i32)
    (local $i i32)
    (i64.store (i32.const 0) (local.get $sender))
    (i64.store (i32.const 8) (local.get $service))
    (i64.store (i32.const 16) (local.get $method))
    (i64.store (i32.const 24) (global.get $started))
    (i32.store (i32.const 32) (local.get $len))
    (block $done
      (loop $next
        (br_if $done (i32.ge_u (local.get $i) (local.get $len)))
        (i32.store8 (i32.add (i32.const 36) (local.get $i))
          (i32.load8_u (i32.add (local.get $args) (local.get $i))))
        (local.set $i (i32.add (local.get $i) (i32.const 1)))
        (br $next)))
    (call $setRetval (i32.const 0) (i32.add (i32.const 36) (local.get $len)))))"#,
    )
    .unwrap()
}

/// Test 7 of H.8 (doc/consensus/claims-build.md). CODE NAMED BY ITS HASH IS
/// TOLD NO NAME AND NO CALLER. It is handed the three words 0, 0 and the
/// method, its `start` was handed 0, and its arguments are the bytes after
/// the 32 of the hash: the same answer where it is entered at the root of
/// a verify run, where verify code calls it, and where a service asks it
/// and names itself as sender. The trace keeps the action as it was
/// entered: no sender, no service, and the hash before the arguments.
///
/// THE ROOT'S RULE: an action at the root of a verify run with a service
/// other than 0, with a sender other than 0, or with less than a hash as
/// its data is refused in its own words before anything runs. The code
/// those actions name aborts where it starts, so an answer in the rule's
/// words shows that nothing ran.
#[test]
fn code_named_by_its_hash_is_told_no_name_and_no_caller() {
    let mut chain = Chain::new("by-hash-told-nothing");
    admit_the_conformance_module_as_verify_code(&mut chain);
    chain.set_privileged(true);
    let told = hash_of(&store_code(&mut chain, &tells_its_entry(), 0));
    let aborts_where_it_starts = hash_of(&store_code(
        &mut chain,
        &wat::parse_str(
            r#"(module
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "ran")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "start") (param i64) (call $abort (i32.const 0) (i32.const 3)))
  (func (export "called") (param i64 i64 i64) (param i32 i32)))"#,
        )
        .unwrap(),
        0,
    ));
    // (the service that asks needs no privilege)
    chain.set_privileged(false);
    let verify_code = conf_hash(&chain);
    let run = MethodNumber::from("run");
    let method = MethodNumber::from("anything");
    let args = b"the arguments".to_vec();
    // What code that was told nothing answers
    let expected: Vec<u8> = [
        &0u64.to_le_bytes()[..],         // no caller
        &0u64.to_le_bytes()[..],         // no name of its own
        &method.value.to_le_bytes()[..], // the method
        &0u64.to_le_bytes()[..],         // what `start` was handed
        &(args.len() as u32).to_le_bytes()[..],
        &args[..],
    ]
    .concat();
    let size = expected.len();
    let entry = psibase::action_by_hash(&told, method, &args);
    assert_eq!((entry.sender.value, entry.service.value), (0, 0));
    assert_eq!(entry.rawData[..32], told[..]);
    assert_eq!(entry.rawData[32..], args[..]);
    // One action at the root of a verify run: what the run ended with,
    // and its trace. The root of such a run is the code of a claim and
    // accepts by the one byte 01; code that answers anything else ends
    // the run as a claim not accepted, and what it returned is in the
    // trace all the same.
    const NOT_ACCEPTED: &str = "the claim's code did not accept the proof";
    let at_root = |chain: &Chain, action: Action| -> (Option<String>, TransactionTrace) {
        let bc = chain.block();
        let tc =
            TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), DbMode::verify());
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        count_by_hash(&tc);
        let result = tc.exec_non_trx_action(0, action);
        let trace = tc.take_trace();
        if result.is_err() {
            tc.set_failed();
        }
        (result.err().map(|e| e.what()), trace)
    };
    let calls_of = |action: &psibase::ActionTrace| -> Vec<Action> {
        action
            .inner_traces
            .iter()
            .filter_map(|inner| match &inner.inner {
                psibase::InnerTraceEnum::ActionTrace(trace) => Some(trace.action.clone()),
                _ => None,
            })
            .collect()
    };

    // 1. Entered at the root, as a claim's code is
    let (ended, trace) = at_root(&chain, entry.clone());
    assert_eq!(ended.as_deref(), Some(NOT_ACCEPTED), "at the root");
    assert_eq!(trace.action_traces[0].raw_retval, expected, "at the root");
    assert_eq!(trace.action_traces[0].action, entry, "at the root");

    // 2. Called by verify code: the conformance module, itself entered by
    // its hash, calls with no flag
    let calls = Ops::new()
        .call_code(0, &told, method.value, &args, 0, size as u32)
        .done();
    let (ended, trace) = at_root(&chain, psibase::action_by_hash(&verify_code, run, &calls));
    assert_eq!(
        ended.as_deref(),
        Some(NOT_ACCEPTED),
        "called by verify code"
    );
    let root = &trace.action_traces[0];
    assert_eq!(
        call_answer(&root.raw_retval, 0, size),
        (size as i64, expected.clone()),
        "called by verify code"
    );
    assert_eq!(calls_of(root), [entry.clone()], "called by verify code");

    // 3. Asked by a service that names itself as sender
    let asks = Ops::new()
        .call_code(
            conf().value,
            &told,
            method.value,
            &args,
            RUN_MODE_VERIFY,
            size as u32,
        )
        .done();
    let trace = chain.run(asks);
    assert_eq!(trace.error_text(), None);
    let root = &trace.action_traces[0];
    assert_eq!(
        call_answer(&root.raw_retval, 0, size),
        (size as i64, expected.clone()),
        "asked by a service"
    );
    // (the caller wrote its own account as sender: the node hands on none
    // of it and records none of it)
    assert_eq!(calls_of(root), [entry.clone()], "asked by a service");

    // THE ROOT'S RULE. Rightly formed, the code runs and says so
    let rightly = psibase::action_by_hash(&aborts_where_it_starts, method, &args);
    assert_eq!(at_root(&chain, rightly.clone()).0.as_deref(), Some("ran"));
    for (what, action, words) in [
        (
            "a service other than 0",
            Action {
                service: conf(),
                ..rightly.clone()
            },
            psibase::BY_HASH_HAS_SERVICE_0,
        ),
        (
            "a sender other than 0",
            Action {
                sender: conf(),
                ..rightly.clone()
            },
            psibase::VERIFY_RUN_HAS_SENDER_0,
        ),
        (
            "31 bytes of data",
            Action {
                rawData: aborts_where_it_starts[..31].to_vec(),
                ..rightly.clone()
            },
            psibase::BY_HASH_HAS_THE_HASH,
        ),
        (
            "a service other than 0 and a sender other than 0",
            Action {
                sender: conf(),
                service: conf(),
                ..rightly.clone()
            },
            psibase::BY_HASH_HAS_SERVICE_0,
        ),
    ] {
        assert_eq!(at_root(&chain, action).0.as_deref(), Some(words), "{what}");
    }
}

/// A data segment for a module that calls code by its hash: the hash of
/// `callee` at 2048, where [`CALLS_THE_HASH`] reads it.
fn hash_at_2048(callee: &psibase::Checksum256) -> String {
    format!(r#"(data (i32.const 2048) "{}")"#, wat_bytes(&callee[..]))
}

/// A call by verify code of the code whose hash the module holds at 2048
/// ([`hash_at_2048`]): an action by hash with no arguments and the
/// caller's method. The expression is `call`'s result.
const CALLS_THE_HASH: &str = "(call $call (i64.const 0) (i64.const 0) (local.get $method) \
     (i32.const 2048) (i32.const 32) (i64.const 0) (i32.const 512) (i32.const 16))";

/// A checker that calls the code of another hash, with no arguments, and
/// returns what it got.
fn calls_code(callee: psibase::Checksum256) -> Vec<u8> {
    checker_with(
        &hash_at_2048(&callee),
        &format!("(call $setRetval (i32.const 512) (i32.wrap_i64 {CALLS_THE_HASH}))"),
    )
}

/// What a run of the code `code` names ends with, entered at the root of a
/// verify run as the code of a claim is, with `arguments`: `None` where
/// the code answered the one byte 01.
fn claims_code_ends(
    chain: &Chain,
    code: &psibase::Checksum256,
    arguments: &[u8],
) -> Option<String> {
    act_in(
        chain,
        DbMode::verify(),
        psibase::action_by_hash(code, MethodNumber::from("verifySys"), arguments),
    )
    .err()
}

/// Test 8 of H.8 (doc/consensus/claims-build.md). VERIFY CODE CALLS CODE BY
/// ITS HASH (H.5, place 2): an action with sender 0 and service 0 whose
/// data begins with the callee's 32 bytes. The caller here returns what
/// its callee returned, so the claim is taken where the callee answers 01
/// and not where it answers 00. All 32 bytes name the callee: a hash that
/// begins as held code's does names nothing. Every other form of the call
/// is refused in its own words. Code handed its own hash calls it, until
/// the chain's limit of open calls ends the run.
///
/// The count of a call (32 units more than a call by id was, H.5) is not
/// pinned here: the pinned counts of `claim_gas_checkers` are the stored
/// checkers', and show it when those modules are made again.
#[test]
fn verify_code_calls_code_by_its_hash() {
    const NOT_ACCEPTED: &str = "the claim's code did not accept the proof";
    const NOT_HELD: &str = "verify code calls code this chain does not hold";
    const OTHER_SENDER: &str = "service is not authorized to call as another sender";
    let mut chain = Chain::new("verify-code-calls");
    chain.set_privileged(true);
    let yes = store_code(
        &mut chain,
        &checker("(call $setRetval (i32.const 0) (i32.const 1))"),
        0,
    );
    // (the byte at 1 of a checker's memory is 00)
    let no = store_code(
        &mut chain,
        &checker("(call $setRetval (i32.const 1) (i32.const 1))"),
        0,
    );
    assert_eq!(claims_code_ends(&chain, &hash_of(&yes), &[]), None);
    assert_eq!(
        claims_code_ends(&chain, &hash_of(&no), &[]).as_deref(),
        Some(NOT_ACCEPTED)
    );
    // A caller: one call of the code whose hash it holds, as `sender`, of
    // `service`, with the first `len` bytes of the hash as data; it
    // returns what the call left.
    let caller = |callee: &psibase::Checksum256, sender: u64, service: u64, len: u32| {
        checker_with(
            &hash_at_2048(callee),
            &format!(
                "(call $setRetval (i32.const 512) (i32.wrap_i64 \
                 (call $call (i64.const {sender}) (i64.const {service}) (local.get $method) \
                 (i32.const 2048) (i32.const {len}) (i64.const 0) (i32.const 512) (i32.const 16))))"
            ),
        )
    };
    let ends = |chain: &mut Chain, module: Vec<u8>| -> Option<String> {
        let row = store_code(chain, &module, 0);
        claims_code_ends(chain, &hash_of(&row), &[])
    };
    // Taken, and refused where the callee returns 00
    assert_eq!(ends(&mut chain, caller(&hash_of(&yes), 0, 0, 32)), None);
    assert_eq!(
        ends(&mut chain, caller(&hash_of(&no), 0, 0, 32)).as_deref(),
        Some(NOT_ACCEPTED)
    );
    // A hash the chain does not hold; and one that begins as held code's
    // does, in its first 8 bytes and in its first 31
    assert_eq!(
        ends(&mut chain, caller(&[9; 32].into(), 0, 0, 32)).as_deref(),
        Some(NOT_HELD)
    );
    let held = hash_of(&yes);
    let mut first_8 = [0xEE; 32];
    first_8[..8].copy_from_slice(&held[..8]);
    let mut first_31 = held;
    first_31[31] ^= 1;
    for look_alike in [first_8, first_31.into()] {
        assert_eq!(
            ends(&mut chain, caller(&look_alike.into(), 0, 0, 32)).as_deref(),
            Some(NOT_HELD),
            "{look_alike:?}"
        );
    }
    // A service other than 0, and data of 31 bytes: each in its own words
    assert_eq!(
        ends(&mut chain, caller(&held, 0, conf().value, 32)).as_deref(),
        Some(psibase::BY_HASH_HAS_SERVICE_0)
    );
    assert_eq!(
        ends(&mut chain, caller(&held, 0, 0, 31)).as_deref(),
        Some(psibase::BY_HASH_HAS_THE_HASH)
    );
    // A sender other than 0: verify code has no account to call as
    assert_eq!(
        ends(&mut chain, caller(&held, conf().value, 0, 32)).as_deref(),
        Some(OTHER_SENDER)
    );
    // Code handed its own hash calls it, handing the hash on: the data of
    // its call is the hash twice, the callee's name and its arguments.
    let copies: String = (0..4)
        .map(|word| {
            let at = word * 8;
            format!(
                "(i64.store (i32.const {}) (i64.load (i32.add (local.get 3) (i32.const {at})))) \
                 (i64.store (i32.const {}) (i64.load (i32.add (local.get 3) (i32.const {at})))) ",
                2048 + at,
                2080 + at
            )
        })
        .collect();
    let itself = store_code(
        &mut chain,
        &checker(&format!(
            "{copies} (call $setRetval (i32.const 512) (i32.wrap_i64 \
             (call $call (i64.const 0) (i64.const 0) (local.get $method) \
             (i32.const 2048) (i32.const 64) (i64.const 0) (i32.const 512) (i32.const 16))))"
        )),
        0,
    );
    let ended = claims_code_ends(&chain, &hash_of(&itself), &hash_of(&itself)[..])
        .expect("a run that never ends is ended");
    assert!(
        ended.starts_with("call depth exceeded: at most "),
        "{ended}"
    );
}

/// Test 8a of H.8 (doc/consensus/claims-build.md). TWO CODES NAMED BY THEIR
/// HASHES SHARE NO INSTANCE, and code named by its hash shares none with
/// an account that holds the same code. Every action by hash has service
/// 0: a node that kept a run's instances by the action's service would
/// hand the second code the first one's instance.
///
/// A, entered by its hash, leaves a mark in its memory and calls B by B's
/// hash. B tells what it finds where A left the mark, and what its own
/// module starts with, and leaves a mark of its own. A calls B again in
/// the same run: B finds its own mark, one instance for each code of a
/// run. Back in A, A's mark and A's own data are as A left them.
#[test]
fn two_codes_named_by_their_hashes_share_no_instance() {
    let mut chain = Chain::new("by-hash-instances");
    chain.set_privileged(true);
    let b = store_code(
        &mut chain,
        &checker_with(
            r#"(data (i32.const 3000) "B")"#,
            "(i32.store8 (i32.const 512) (i32.load8_u (i32.const 3100))) \
             (i32.store8 (i32.const 513) (i32.load8_u (i32.const 3000))) \
             (i32.store8 (i32.const 3100) (i32.const 98)) \
             (call $setRetval (i32.const 512) (i32.const 2))",
        ),
        0,
    );
    let a = store_code(
        &mut chain,
        &checker_with(
            &format!(
                r#"(data (i32.const 3000) "A") {}"#,
                hash_at_2048(&hash_of(&b))
            ),
            &format!(
                "(i32.store8 (i32.const 3100) (i32.const 97)) \
                 (drop {CALLS_THE_HASH}) \
                 (i32.store16 (i32.const 600) (i32.load16_u (i32.const 512))) \
                 (drop {CALLS_THE_HASH}) \
                 (i32.store16 (i32.const 602) (i32.load16_u (i32.const 512))) \
                 (i32.store8 (i32.const 604) (i32.load8_u (i32.const 3100))) \
                 (i32.store8 (i32.const 605) (i32.load8_u (i32.const 3000))) \
                 (call $setRetval (i32.const 600) (i32.const 6))"
            ),
        ),
        0,
    );
    // (A answers six bytes and not 01: the run ends as a claim not
    // accepted, and what A returned is in its trace)
    let bc = chain.block();
    let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), DbMode::verify());
    {
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        count_by_hash(&tc);
        let ended = tc.exec_non_trx_action(
            0,
            psibase::action_by_hash(&hash_of(&a), MethodNumber::from("verifySys"), &[]),
        );
        let trace = tc.take_trace();
        tc.set_failed();
        assert_eq!(
            ended.err().map(|e| e.what()).as_deref(),
            Some("the claim's code did not accept the proof")
        );
        assert_eq!(
            trace.action_traces[0].raw_retval,
            [0, b'B', b'b', b'B', b'a', b'A'],
            "what B found the first time (nothing, and its own data), what it found the \
             second time (its own mark), and what A has after (its own mark and data)"
        );
    }
    drop(tc);
    drop(bc);

    // CODE NAMED BY ITS HASH AND AN ACCOUNT'S INSTANCE OF THE SAME CODE. The
    // account `holder` holds code H. Its service, handed H's hash, leaves a
    // mark in its memory and asks H by that hash (flags 3), naming itself
    // as sender. The code asked is handed no arguments, and tells what it
    // finds where the mark is: nothing of the service's memory.
    let holder: AccountNumber = "holder".parse().unwrap();
    let h = store_code(
        &mut chain,
        &checker(
            "(if (i32.eqz (local.get 4)) \
               (then \
                 (i32.store8 (i32.const 512) (i32.load8_u (i32.const 3100))) \
                 (call $setRetval (i32.const 512) (i32.const 1))) \
               (else \
                 (i32.store8 (i32.const 3100) (i32.const 109)) \
                 (drop (call $call (local.get $service) (i64.const 0) (local.get $method) \
                   (local.get 3) (i32.const 32) (i64.const 3) (i32.const 512) (i32.const 16))) \
                 (i32.store8 (i32.const 513) (i32.load8_u (i32.const 3100))) \
                 (call $setRetval (i32.const 512) (i32.const 2))))",
        ),
        0,
    );
    give_code(&mut chain, &[holder], &h);
    assert_eq!(
        act_in(
            &chain,
            DbMode::transaction(),
            Action {
                sender: holder,
                service: holder,
                method: MethodNumber::from("ask"),
                rawData: hash_of(&h).to_vec(),
            },
        ),
        Ok(vec![0, b'm']),
        "what the code asked found (nothing), and the service's own mark after"
    );
}

/// Test 11a of H.8 (doc/consensus/claims-build.md, 5.3, "Which profile").
/// LISTED CODE IS COMPILED UNDER VERSION 0, THE STRICT PROFILE, WHATEVER
/// `vmVersion` ITS ENTRY CARRIES and whatever version its row is stored
/// under: it is found by the one lookup of code named by its hash. The
/// checker answers 01 only where (a * b) + c of a relaxed multiply-add is
/// computed in two steps, as the strict profile does (a = b = 1 + 2^-12
/// and c = -(1 + 2^-11) give exactly 0 in two steps and 2^-24 fused). So
/// under its entry's version 1 the product would be fused, the checker
/// would not answer 01, and the producer's signature would be refused.
///
/// The same code under a transaction's claim is run the same way
/// (`a_transactions_claim_is_checked_by_the_code_its_hash_names`).
#[test]
fn listed_code_is_compiled_under_version_0_whatever_its_entry_says() {
    let mut chain = Chain::new("listed-version-0");
    chain.set_privileged(true);
    let strict_only = checker(
        "(if (i32.eqz (i32x4.extract_lane 0 (f32x4.relaxed_madd \
         (v128.const i32x4 0x3f800800 0 0 0) (v128.const i32x4 0x3f800800 0 0 0) \
         (v128.const i32x4 0xbf801000 0 0 0)))) \
         (then (call $setRetval (i32.const 0) (i32.const 1))))",
    );
    // The check of a producer's claim that names `code`, where the
    // consensus lists that code in an entry of this version: the node's
    // own entry to it (`VerifyProver`).
    let listed = |chain: &Chain, code: &psibase::CodeByHashRow, entry_version: u8| {
        let bc = chain.block();
        let list: Rc<[psibase::BlockHeaderAuthAccount]> =
            Rc::from(vec![psibase::BlockHeaderAuthAccount {
                codeNum: conf(),
                codeHash: code.codeHash,
                vmType: 0,
                vmVersion: entry_version,
            }]);
        let tc = TransactionContext::listed(&bc, list);
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        let result = tc.exec_verify_proof(
            &[0u8; 32].into(),
            Claim {
                verifier: code.codeHash,
                rawData: b"a key".to_vec(),
            },
            b"a proof".to_vec(),
        );
        tc.set_failed();
        result.err().map(|e| e.what())
    };
    // Stored under version 1 alone, as a checker built for that version is
    let stored_under_1 = store_code(&mut chain, &strict_only, 1);
    for entry_version in [1, 0] {
        assert_eq!(
            listed(&chain, &stored_under_1, entry_version),
            None,
            "stored under 1, an entry of version {entry_version}"
        );
    }
    // Stored under version 0 as well: the same
    let stored_under_0 = store_code(&mut chain, &strict_only, 0);
    assert_eq!(stored_under_0.codeHash, stored_under_1.codeHash);
    for entry_version in [1, 0] {
        assert_eq!(
            listed(&chain, &stored_under_0, entry_version),
            None,
            "stored under 0 and 1, an entry of version {entry_version}"
        );
    }
}

/// Test 3 of 3.5. V1 TO V4 AND THE COUNT ARE THE NODE'S REFUSALS: each
/// ends the run of the service that asked, with the text 3.2 has for it,
/// and is no abort that the caller could answer. They are made on the
/// state as it is at the call.
#[test]
fn the_checks_of_a_claims_code_end_the_run_of_the_service_that_asks() {
    use psibase::{CodeByHashRow, WasmConfigRow};
    const NO_CODE: &str = "a transaction's claim names no code";
    const NOT_HELD: &str = "the claim names code this chain does not hold";
    const CALLS_NOT_HELD: &str = "verify code calls code this chain does not hold";
    const COUNT: &str = "exceeded maximum number of running services";
    const NOT_ADMITTED_FOR_PROOFS: &str = "native WASM exceeds max_pages: 2 is more than 1";
    let mut chain = Chain::new("verify-call-checks");
    chain.set_privileged(true);
    let verify_sys = MethodNumber::from("verifySys").value;
    // The service asks, and then returns `true` whatever it was told. Where
    // the node refuses, the text is the node's and its cause is not a
    // service's abort (0): the caller was not told and did not go on.
    let ask = |chain: &mut Chain, code: psibase::Checksum256| -> Option<String> {
        let script = Ops::new()
            .call_code(conf().value, &code, verify_sys, &[], RUN_MODE_VERIFY, 8)
            .returns(&[1])
            .done();
        let error = chain.run(script).error_text();
        assert_eq!(
            error.is_some(),
            chain.last_cause.is_some_and(|cause| cause != 0),
            "{error:?} with the cause {:?}",
            chain.last_cause
        );
        error
    };
    let returns_true = "(call $setRetval (i32.const 0) (i32.const 1))";

    // Taken: stored code that returns
    let accepts = store_code(&mut chain, &checker(returns_true), 0);
    assert_eq!(ask(&mut chain, hash_of(&accepts)), None);
    // V1: 32 zero bytes. V3: no row of that hash that the chain runs (a
    // hash no code was stored under; a row with `vmType` 1 only; a row
    // that was removed, though this node holds its module compiled).
    assert_eq!(ask(&mut chain, [0; 32].into()).as_deref(), Some(NO_CODE));
    assert_eq!(ask(&mut chain, [7; 32].into()).as_deref(), Some(NOT_HELD));
    let other_kind = CodeByHashRow::of_module(&checker("(nop)"), 1, 0);
    let put = native_put(
        &psio::to_key(&other_kind.key()),
        &psio::to_pssz(&other_kind),
    );
    assert_eq!(chain.run(put).error_text(), None);
    assert_eq!(
        ask(&mut chain, hash_of(&other_kind)).as_deref(),
        Some(NOT_HELD)
    );
    let accepts_key = psio::to_key(&accepts.key());
    assert_eq!(chain.run(native_remove(&accepts_key)).error_text(), None);
    assert_eq!(
        ask(&mut chain, hash_of(&accepts)).as_deref(),
        Some(NOT_HELD)
    );
    let again = store_code(&mut chain, &checker(returns_true), 1);
    assert_eq!(again.codeHash, accepts.codeHash);
    assert_eq!(ask(&mut chain, hash_of(&accepts)), None);

    // Code the callee calls and the chain does not hold
    let through = store_code(&mut chain, &calls_code(hash_of(&again)), 0);
    assert_eq!(ask(&mut chain, hash_of(&through)), None);
    let to_nothing = store_code(&mut chain, &calls_code([9; 32].into()), 0);
    assert_eq!(
        ask(&mut chain, hash_of(&to_nothing)).as_deref(),
        Some(CALLS_NOT_HELD)
    );

    // THE COUNT is of the limits for proofs, for this call, and the caller
    // is not one of the codes counted: with room for one, the code that is
    // asked runs, and a second code it calls does not (a hash is counted
    // before it is looked for).
    let limits_key = psio::to_key(&WasmConfigRow::key(psibase::PROOF_WASM_CONFIG_TABLE));
    let put_limits = |chain: &mut Chain, limits: &WasmConfigRow| {
        let put = native_put(&limits_key, &psio::to_pssz(limits));
        assert_eq!(chain.run(put).error_text(), None);
    };
    let mut limits = WasmConfigRow::default();
    limits.numExecutionMemories = 1;
    put_limits(&mut chain, &limits);
    assert_eq!(ask(&mut chain, hash_of(&again)), None);
    assert_eq!(ask(&mut chain, hash_of(&through)).as_deref(), Some(COUNT));
    assert_eq!(
        ask(&mut chain, hash_of(&to_nothing)).as_deref(),
        Some(COUNT)
    );
    limits.numExecutionMemories = 2;
    put_limits(&mut chain, &limits);
    assert_eq!(ask(&mut chain, hash_of(&through)), None);
    assert_eq!(
        ask(&mut chain, hash_of(&to_nothing)).as_deref(),
        Some(CALLS_NOT_HELD)
    );

    // V4: a module the limits for proofs do not admit, though the chain
    // holds it (it was stored under the limits for transactions)
    let two_pages = wat::parse_str(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 2)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $setRetval (i32.const 0) (i32.const 1))))"#,
    )
    .unwrap();
    let large = store_code(&mut chain, &two_pages, 0);
    assert_eq!(ask(&mut chain, hash_of(&large)), None);
    let mut one_page = limits.clone();
    one_page.vmOptions.max_pages = 1;
    put_limits(&mut chain, &one_page);
    assert_eq!(
        ask(&mut chain, hash_of(&large)).as_deref(),
        Some(NOT_ADMITTED_FOR_PROOFS)
    );
    assert_eq!(ask(&mut chain, hash_of(&again)), None);
    put_limits(&mut chain, &limits);
    assert_eq!(ask(&mut chain, hash_of(&large)), None);

    // ON THE STATE AS IT IS AT THE CALL, the run's own writes included.
    // Each of these is one run that writes and then asks; the run is not
    // kept, so what it wrote is gone after it.
    // Code stored in the run is found and run.
    let fresh = CodeByHashRow::of_module(&checker(&format!("{returns_true} (nop)")), 0, 0);
    let stores_and_asks = Ops(native_put(
        &psio::to_key(&fresh.key()),
        &psio::to_pssz(&fresh),
    ))
    .call_code(
        conf().value,
        &hash_of(&fresh),
        verify_sys,
        &[],
        RUN_MODE_VERIFY,
        8,
    )
    .done();
    let output = script_in(&chain, DbMode::transaction(), stores_and_asks).unwrap();
    // (after what the open and the put appended: 4 and 8 bytes)
    assert_eq!(
        call_answer(&output, 12, 8),
        (1, [vec![1], vec![0xEE; 7]].concat())
    );
    assert_eq!(ask(&mut chain, hash_of(&fresh)).as_deref(), Some(NOT_HELD));
    // Code removed in the run is not held.
    let again_key = psio::to_key(&again.key());
    let removes_and_asks = Ops(native_remove(&again_key))
        .call_code(
            conf().value,
            &hash_of(&again),
            verify_sys,
            &[],
            RUN_MODE_VERIFY,
            8,
        )
        .done();
    assert_eq!(
        script_in(&chain, DbMode::transaction(), removes_and_asks),
        Err(NOT_HELD.to_string())
    );
    assert_eq!(ask(&mut chain, hash_of(&again)), None);
    // Limits for proofs written in the run are the limits of its call.
    let limits_and_asks = Ops(native_put(&limits_key, &psio::to_pssz(&one_page)))
        .call_code(
            conf().value,
            &hash_of(&large),
            verify_sys,
            &[],
            RUN_MODE_VERIFY,
            8,
        )
        .done();
    assert_eq!(
        script_in(&chain, DbMode::transaction(), limits_and_asks),
        Err(NOT_ADMITTED_FOR_PROOFS.to_string())
    );
    let mut one_code = limits.clone();
    one_code.numExecutionMemories = 1;
    let count_and_asks = Ops(native_put(&limits_key, &psio::to_pssz(&one_code)))
        .call_code(
            conf().value,
            &hash_of(&through),
            verify_sys,
            &[],
            RUN_MODE_VERIFY,
            8,
        )
        .done();
    assert_eq!(
        script_in(&chain, DbMode::transaction(), count_and_asks),
        Err(COUNT.to_string())
    );
    assert_eq!(ask(&mut chain, hash_of(&large)), None);
    assert_eq!(ask(&mut chain, hash_of(&through)), None);
}

/// Test 4 of 3.5. THE CALLEE IS VERIFY CODE, WHOEVER ASKED: a caller with
/// the privilege, in a transaction or in a node's own run, gives it
/// nothing of its own. It opens no database, is refused each call of the
/// table of 3.2, and is handed no handle. After the call the caller is
/// what it was.
#[test]
fn the_code_a_service_asks_is_held_to_what_verify_code_may_ask() {
    const NO_DATABASE: &str = "service may not open databases";
    const NO_SECTIONS: &str = "subjective sections are disabled during proof verification";
    const NOT_SUBJECTIVE: &str = "Sockets are only available during subjective execution";
    const NO_HANDLE: &str = "Invalid bucket";
    const RUN_MODE: &str = "Can only change run mode in a transaction";
    let mut chain = Chain::new("verify-call-table");
    admit_the_conformance_module_as_verify_code(&mut chain);
    chain.set_privileged(true);
    // (the conformance module has no operation for `getCalledServices`:
    // the probe of that call is asked for that row)
    let probe = hash_of(&store_code(&mut chain, &called_services_probe(), 0));
    // The callee is the conformance module, named by the hash of its code
    let code = conf_hash(&chain);
    let run = MethodNumber::from("run").value;
    let o = Ops::new;
    // The data of an action by hash that hands the callee `inner`
    let by_hash = |inner: &[u8]| [&code[..], inner].concat();
    // The service asks the callee to run `inner`, and then returns `true`
    let asks = |inner: &[u8]| {
        o().call_code(conf().value, &code, run, inner, RUN_MODE_VERIFY, 16)
            .returns(&[1])
            .done()
    };
    let returns_true = o().returns(&[1]).done();
    let no_handles = psio::to_pssz(&Vec::<u32>::new());
    let one_handle = psio::to_pssz(&vec![0u32]);
    // (what the callee does, the error or None): the rows of 3.2's table
    // that the conformance module can make, and what verify code may do
    let table: Vec<(&str, Vec<u8>, Option<&str>)> = vec![
        (
            "kvOpen native",
            o().op(11).word(2).bytes(&[]).word(1).done(),
            Some(NO_DATABASE),
        ),
        (
            "kvOpen service",
            o().op(11).word(0).bytes(&[]).word(1).done(),
            Some(NO_DATABASE),
        ),
        (
            "kvOpen subjective",
            o().op(11).word(64).bytes(&[]).word(1).done(),
            Some(NO_DATABASE),
        ),
        (
            "clockTimeGet",
            o().op(5).word(0).done(),
            Some("clockGetTime cannot be called in a deterministic context"),
        ),
        (
            "getRandom",
            o().op(6).word(8).done(),
            Some("getRandom cannot be called in a deterministic context"),
        ),
        (
            "setMaxCpuTime",
            o().op(7).wide(1).done(),
            Some("setMaxCpuTime requires privileges"),
        ),
        ("checkoutSubjective", o().op(22).done(), Some(NO_SECTIONS)),
        ("commitSubjective", o().op(23).done(), Some(NO_SECTIONS)),
        ("abortSubjective", o().op(24).done(), Some(NO_SECTIONS)),
        (
            "socketOpen",
            o().op(25).bytes(&[]).done(),
            Some(NOT_SUBJECTIVE),
        ),
        (
            "socketSend",
            o().op(26).word(0).bytes(&[]).word(0).done(),
            Some(NOT_SUBJECTIVE),
        ),
        (
            "socketSetFlags",
            o().op(27).word(0).word(0).word(0).done(),
            Some(NOT_SUBJECTIVE),
        ),
        (
            "readFile",
            o().op(28).bytes(b"x").word(0).done(),
            Some("Files are only available during subjective execution"),
        ),
        (
            "emitEvent",
            o().op(29).word(0).bytes(&[1]).done(),
            Some("events can only be emitted by a transaction"),
        ),
        (
            "kvOpenAt",
            o().op(12).word(0).bytes(&[]).word(1).done(),
            Some(NO_HANDLE),
        ),
        ("kvClose", o().op(13).word(0).done(), Some(NO_HANDLE)),
        (
            "kvPut",
            o().op(16).word(0).bytes(b"k").bytes(b"v").word(0).done(),
            Some(NO_HANDLE),
        ),
        (
            "kvRemove",
            o().op(17).word(0).bytes(b"k").done(),
            Some(NO_HANDLE),
        ),
        (
            "kvGet",
            o().op(18).word(0).bytes(b"k").word(8).word(0).done(),
            Some(NO_HANDLE),
        ),
        (
            "kvRemoveRange",
            o().op(19)
                .word(0)
                .bytes(&[])
                .bytes(&[])
                .word(0)
                .word(1)
                .done(),
            Some(NO_HANDLE),
        ),
        (
            "kvScan",
            o().op(2)
                .word(0)
                .bytes(&[])
                .bytes(&[])
                .word(0)
                .word(64)
                .word(1)
                .word(8)
                .done(),
            Some(NO_HANDLE),
        ),
        (
            "exportHandles, a handle",
            o().op(14).bytes(&one_handle).done(),
            Some(NO_HANDLE),
        ),
        (
            "exportHandles, none",
            o().op(14).bytes(&no_handles).done(),
            None,
        ),
        ("importHandles", o().op(15).word(16).done(), None),
        (
            "importHandles gives no handle",
            o().op(15).word(16).op(13).word(0).done(),
            Some(NO_HANDLE),
        ),
        (
            "kvGetStorageUsage",
            o().op(20).word(16).done(),
            Some("kvGetStorageUsage requires privileges"),
        ),
        // What it may call: verify code by its hash, as nobody (it has
        // no number of its own), with no flag
        (
            "calls its own code",
            o().call_code(0, &code, run, &returns_true, 0, 16).done(),
            None,
        ),
        (
            "calls as another sender",
            o().call_code(7, &code, run, &o().done(), 0, 16).done(),
            Some("service is not authorized to call as another sender"),
        ),
        (
            "calls as the account that asked",
            o().call_code(conf().value, &code, run, &o().done(), 0, 16)
                .done(),
            Some("service is not authorized to call as another sender"),
        ),
        (
            "calls an account",
            o().call(0, conf().value, run, &by_hash(&o().done()), 0, 16)
                .done(),
            Some(psibase::BY_HASH_HAS_SERVICE_0),
        ),
        (
            "calls with less than a hash",
            o().call(0, 0, run, &code[..31], 0, 16).done(),
            Some(psibase::BY_HASH_HAS_THE_HASH),
        ),
        (
            "calls code the chain does not hold",
            o().call_code(0, &[9; 32].into(), run, &o().done(), 0, 16)
                .done(),
            Some("verify code calls code this chain does not hold"),
        ),
        (
            "a call in another run mode",
            o().call_code(0, &code, run, &o().done(), 1, 16).done(),
            Some(RUN_MODE),
        ),
        (
            "a call with a flag that is none",
            o().call_code(0, &code, run, &o().done(), 99, 16).done(),
            Some("Invalid call flags: 99"),
        ),
        // The two handles a service starts with are not made for it
        // (gofractally/psibase#3406, rule 6): number 1 is no handle
        // either, for each call that names one
        (
            "kvOpenAt of handle 1",
            o().open_at(1, &[], 1).done(),
            Some(NO_HANDLE),
        ),
        ("kvClose of handle 1", o().close(1).done(), Some(NO_HANDLE)),
        (
            "kvPut of handle 1",
            o().put(1, b"k", b"v").done(),
            Some(NO_HANDLE),
        ),
        (
            "kvRemove of handle 1",
            o().remove(1, b"k").done(),
            Some(NO_HANDLE),
        ),
        (
            "kvGet of handle 1",
            o().get(1, b"k").done(),
            Some(NO_HANDLE),
        ),
        (
            "kvRemoveRange of handle 1",
            o().remove_range(1, &[], &[]).done(),
            Some(NO_HANDLE),
        ),
        ("kvScan of handle 1", o().scan(1, 0).done(), Some(NO_HANDLE)),
        (
            "exportHandles, handle 1",
            o().export(&[1]).done(),
            Some(NO_HANDLE),
        ),
    ];
    let mut failures = Vec::new();
    for mode in [DbMode::transaction(), DbMode::rpc(), DbMode::callback()] {
        for (name, inner, expected) in &table {
            let error = script_in(&chain, mode, asks(inner)).err();
            if error.as_deref() != *expected {
                failures.push(format!(
                    "{name} ({mode:?}): expected {expected:?}, got {error:?}"
                ));
            }
        }
        // One row more, of a module of its own
        let asks_the_probe = o()
            .call_code(conf().value, &probe, PROBE_ASKS, &[], RUN_MODE_VERIFY, 16)
            .returns(&[1])
            .done();
        let error = script_in(&chain, mode, asks_the_probe).err();
        if error.as_deref() != Some("getCalledServices requires privileges") {
            failures.push(format!("getCalledServices ({mode:?}): got {error:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));

    // NO HANDLE OF THE CALLER'S. The caller opens a database and exports
    // the handle for its next call (number 2: the first after the two it
    // starts with). Called with no flag under its account, the callee
    // imports one handle. Asked by its hash it imports none, and a close
    // of handle 0 finds no handle.
    let imports = o().op(15).word(16).done();
    let imports_and_closes = o().op(15).word(16).op(13).word(0).done();
    let opened_handle = psio::to_pssz(&vec![2u32]);
    let exports_and_calls = |service: u64, flags: u64, inner: &[u8]| {
        o().op(11)
            .word(2)
            .bytes(&[])
            .word(1)
            .op(14)
            .bytes(&opened_handle)
            .call(conf().value, service, run, inner, flags, 24)
            .done()
    };
    // What the callee imported: after the caller's open (4 bytes), the
    // call's result and the callee's output, which is the size of the
    // list `importHandles` gave it and the list
    let imported = |output: &[u8]| -> Vec<u32> {
        let (result, callee) = call_answer(output, 4, 24);
        assert_eq!(result, 24);
        let size = u64::from_le_bytes(callee[..8].try_into().unwrap()) as usize;
        psio::from_pssz(&callee[8..8 + size]).unwrap()
    };
    for mode in [DbMode::transaction(), DbMode::rpc()] {
        let output = script_in(&chain, mode, exports_and_calls(conf().value, 0, &imports));
        assert_eq!(imported(&output.unwrap()).len(), 1, "{mode:?}");
        let output = script_in(
            &chain,
            mode,
            exports_and_calls(0, RUN_MODE_VERIFY, &by_hash(&imports)),
        );
        assert_eq!(imported(&output.unwrap()), Vec::<u32>::new(), "{mode:?}");
        assert_eq!(
            script_in(
                &chain,
                mode,
                exports_and_calls(0, RUN_MODE_VERIFY, &by_hash(&imports_and_closes))
            ),
            Err(NO_HANDLE.to_string()),
            "{mode:?}"
        );
    }

    // NOR ONE OF THE TWO THE CALLER STARTED WITH (gofractally/psibase#3406,
    // rule 6). The caller exports its handle 0, its own rows, for its next
    // call. Called with no flag under its account, the callee imports the
    // copy. Asked by its hash it imports none, and it has no handle 0 of
    // its own to close.
    let exports_its_own = |service: u64, flags: u64, inner: &[u8]| {
        o().export(&[0])
            .call(conf().value, service, run, inner, flags, 24)
            .done()
    };
    let imported_first = |output: &[u8]| -> Vec<u32> {
        let (result, callee) = call_answer(output, 0, 24);
        assert_eq!(result, 24);
        let size = u64::from_le_bytes(callee[..8].try_into().unwrap()) as usize;
        psio::from_pssz(&callee[8..8 + size]).unwrap()
    };
    for mode in [DbMode::transaction(), DbMode::rpc()] {
        let output = script_in(&chain, mode, exports_its_own(conf().value, 0, &imports));
        assert_eq!(imported_first(&output.unwrap()), [2], "{mode:?}");
        let output = script_in(
            &chain,
            mode,
            exports_its_own(0, RUN_MODE_VERIFY, &by_hash(&imports)),
        );
        assert_eq!(
            imported_first(&output.unwrap()),
            Vec::<u32>::new(),
            "{mode:?}"
        );
        assert_eq!(
            script_in(
                &chain,
                mode,
                exports_its_own(0, RUN_MODE_VERIFY, &by_hash(&imports_and_closes))
            ),
            Err(NO_HANDLE.to_string()),
            "{mode:?}"
        );
    }

    // AFTER THE CALL THE CALLER IS WHAT IT WAS. In a transaction it opens
    // its database to write and puts a row (the handle its open gave, 2;
    // no row was there); in a query it reads the clock.
    let asked = o().call_code(conf().value, &code, run, &returns_true, RUN_MODE_VERIFY, 16);
    let output = script_in(
        &chain,
        DbMode::transaction(),
        asked
            .op(11)
            .word(0)
            .bytes(&[])
            .word(3)
            .op(16)
            .word(2)
            .bytes(b"k")
            .bytes(b"v")
            .word(0)
            .done(),
    )
    .unwrap();
    assert_eq!(call_answer(&output, 0, 16).0, 1);
    assert_eq!(output[24..28], 2u32.to_le_bytes());
    assert_eq!(output[28..36], (-1i64).to_le_bytes());
    let asked = o().call_code(conf().value, &code, run, &returns_true, RUN_MODE_VERIFY, 16);
    let output = script_in(&chain, DbMode::rpc(), asked.op(5).word(0).done()).unwrap();
    assert_eq!(output[24..28], 0u32.to_le_bytes());
    // The same where the caller is in another run mode of a transaction
    // (the service called itself there, with the flag value 1 or 2). It
    // opens a database, asks, reads the clock, and has itself close its
    // handle: the clock is not a transaction's to read, and the handle is
    // this instance's, not that of the service in the transaction's own
    // mode.
    let closes = o().op(13).word(2).done();
    for flags in [1, 2] {
        let inner = o()
            .op(11)
            .word(0)
            .bytes(&[])
            .word(1)
            .call_code(conf().value, &code, run, &returns_true, RUN_MODE_VERIFY, 16)
            .op(5)
            .word(0)
            .call(conf().value, conf().value, run, &closes, 0, 8)
            .done();
        let outer = o()
            .call(conf().value, conf().value, run, &inner, flags, 48)
            .done();
        let output = script_in(&chain, DbMode::transaction(), outer).unwrap();
        let (result, inner) = call_answer(&output, 0, 48);
        assert_eq!(result, 48, "{flags}");
        // (its handle, the first after the two it starts with; what it
        // was answered; the clock's result; the result of the call that
        // closed the handle)
        assert_eq!(inner[..4], 2u32.to_le_bytes(), "{flags}");
        assert_eq!(
            call_answer(&inner, 4, 16),
            (1, [vec![1], vec![0xEE; 15]].concat()),
            "{flags}"
        );
        assert_eq!(inner[28..32], 0u32.to_le_bytes(), "{flags}");
        assert_eq!(call_answer(&inner, 32, 8), (0, vec![0xEE; 8]), "{flags}");
    }
    // Its count of services is its own again: with room for one code in
    // the limits for proofs, the caller asks and then calls an account it
    // has not called before.
    let mut limits = psibase::WasmConfigRow::default();
    limits.numExecutionMemories = 1;
    let limits_key = psio::to_key(&psibase::WasmConfigRow::key(
        psibase::PROOF_WASM_CONFIG_TABLE,
    ));
    let put = native_put(&limits_key, &psio::to_pssz(&limits));
    assert_eq!(chain.run(put).error_text(), None);
    let asked = o().call_code(conf().value, &code, run, &returns_true, RUN_MODE_VERIFY, 16);
    let then_calls = asked
        .call(
            conf().value,
            psibase::TRANSACTION_SERVICE.value,
            0,
            &[],
            0,
            16,
        )
        .done();
    let output = script_in(&chain, DbMode::transaction(), then_calls).unwrap();
    assert_eq!(call_answer(&output, 0, 16).0, 1);
    assert_eq!(call_answer(&output, 24, 16).0, 0);
}

/// Test 5 of 3.5. NEW INSTANCES FOR EACH SUCH CALL: nothing a checker
/// keeps in its memory or in a global reaches the next question, in the
/// same run. Inside one call a code has one instance, as in the check of a
/// claim.
#[test]
fn each_call_in_the_run_mode_verify_has_new_instances() {
    let mut chain = Chain::new("verify-call-instances");
    chain.set_privileged(true);
    // Counts its entries, in its memory and in a global, and returns both
    let counter = wat::parse_str(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (global $entries (mut i32) (i32.const 0))
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (global.set $entries (i32.add (global.get $entries) (i32.const 1)))
    (i32.store8 (i32.const 0) (i32.add (i32.load8_u (i32.const 0)) (i32.const 1)))
    (i32.store8 (i32.const 1) (global.get $entries))
    (call $setRetval (i32.const 0) (i32.const 2))))"#,
    )
    .unwrap();
    let counter = hash_of(&store_code(&mut chain, &counter, 0));
    // Calls the counter twice and returns the second answer
    let twice = checker_with(
        &format!(r#"(data (i32.const 2048) "{}")"#, wat_bytes(&counter[..])),
        "(drop (call $call (i64.const 0) (i64.const 0) (i64.const 0) \
         (i32.const 2048) (i32.const 32) (i64.const 0) (i32.const 512) (i32.const 16))) \
         (call $setRetval (i32.const 512) (i32.wrap_i64 (call $call (i64.const 0) \
         (i64.const 0) (i64.const 0) (i32.const 2048) (i32.const 32) (i64.const 0) \
         (i32.const 512) (i32.const 16))))",
    );
    let twice = hash_of(&store_code(&mut chain, &twice, 0));
    chain.set_privileged(false);
    let asks = |ops: Ops, code: psibase::Checksum256| {
        ops.call_code(conf().value, &code, 0, &[], RUN_MODE_VERIFY, 2)
    };
    // One run: the counter, the counter, twice, twice, the counter
    let mut script = Ops::new();
    for code in [counter, counter, twice, twice, counter] {
        script = asks(script, code);
    }
    let trace = chain.run(script.done());
    assert_eq!(trace.error_text(), None);
    let output = &trace.action_traces[0].raw_retval;
    let answers: Vec<(i64, Vec<u8>)> = (0..5).map(|i| call_answer(output, i * 10, 2)).collect();
    let new = (2, vec![1, 1]);
    let second_entry = (2, vec![2, 2]);
    assert_eq!(
        answers,
        [
            new.clone(),
            new.clone(),
            second_entry.clone(),
            second_entry,
            new
        ]
    );
}

/// Test 6 of 3.5. WHERE THE CALL MAY NOT BE MADE: from verify code of
/// either kind, which calls verify code with no flag, and on an index
/// thread, where a service calls no service. (The second was so before
/// this flag value: an index service is refused every call but its one.)
#[test]
fn verify_code_and_an_index_service_cannot_ask() {
    const RUN_MODE: &str = "Can only change run mode in a transaction";
    let mut chain = Chain::new("verify-call-where");
    admit_the_conformance_module_as_verify_code(&mut chain);
    chain.set_privileged(true);
    let by_hash = conf_hash(&chain);
    let run = MethodNumber::from("run");
    let returns_true = Ops::new().returns(&[1]).done();
    // The module asks its own code by its hash, as `sender`, and returns
    // `true`
    let asks = |sender: u64, flags: u64| {
        Ops::new()
            .call_code(sender, &by_hash, run.value, &returns_true, flags, 16)
            .returns(&[1])
            .done()
    };
    let as_claims_code = |script: Vec<u8>| {
        act_in(
            &chain,
            DbMode::verify(),
            psibase::action_by_hash(&by_hash, run, &script),
        )
    };
    // The code a claim names: with no flag it calls verify code; with the
    // flag it is refused
    assert_eq!(as_claims_code(asks(0, 0)), Ok(vec![1]));
    assert_eq!(
        as_claims_code(asks(0, RUN_MODE_VERIFY)),
        Err(RUN_MODE.to_string())
    );
    // Listed code, the same
    let as_listed_code = |script: Vec<u8>| {
        let bc = chain.block();
        let (tc, action) = conf_run(&bc, DbMode::verify_listed(), &by_hash, script);
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        tc.exec_non_trx_action(0, action).err().map(|e| e.what())
    };
    assert_eq!(as_listed_code(asks(0, 0)), None);
    assert_eq!(
        as_listed_code(asks(0, RUN_MODE_VERIFY)).as_deref(),
        Some(RUN_MODE)
    );
    // The code a service asked, when it asks in its turn
    let asks_through = Ops::new()
        .call_code(
            conf().value,
            &by_hash,
            run.value,
            &asks(0, RUN_MODE_VERIFY),
            RUN_MODE_VERIFY,
            16,
        )
        .returns(&[1])
        .done();
    assert_eq!(
        script_in(&chain, DbMode::transaction(), asks_through),
        Err(RUN_MODE.to_string())
    );
    // On an index thread
    assert_eq!(
        script_in(
            &chain,
            DbMode::index(1),
            asks(conf().value, RUN_MODE_VERIFY)
        ),
        Err("an index service cannot call another service".to_string())
    );
}

/// Test 7 of 3.5. NOTHING IS RECORDED, AND EVERY NODE MAKES THE CALL: a
/// block whose transactions ask is applied by a second node to the same
/// block ids and the same state as the node that produced it, and holds no
/// subjective data for them.
#[test]
fn a_block_with_a_call_in_the_run_mode_verify_replays_the_same() {
    use psibase::{Block, Checksum256, DbId, Tapos, TimePointSec};
    let checker_module = reads_proof();
    let code = psibase::CodeByHashRow::of_module(&checker_module, 0, 0).codeHash;
    // A `transact` that asks. A transaction that holds the marker `ASK!`
    // has after it the size of the data of an action by hash (4 bytes)
    // and the data: the hash of the code to ask (32 bytes) and the
    // arguments. What `call` returned (8 bytes) and the first 8 bytes of
    // its destination are put under the key `answer` of the `service`
    // database.
    let transact = wat::parse_str(format!(
        r#"(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (memory (export "memory") 1)
  (data (i32.const 16) "answer")
  ;; (the transaction is placed at 1024 for processTransaction)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32))
  (func (export "processTransaction") (param $at i32) (param $size i32)
    (local $p i32) (local $end i32)
    (local.set $end (i32.add (local.get $at) (local.get $size)))
    (local.set $p (local.get $at))
    (block $found
      (loop $scan
        (if (i32.gt_u (i32.add (local.get $p) (i32.const 16)) (local.get $end))
          (then (return)))
        (br_if $found (i32.eq (i32.load align=1 (local.get $p)) (i32.const 0x214b5341)))
        (local.set $p (i32.add (local.get $p) (i32.const 1)))
        (br $scan)))
    (i64.store (i32.const 512)
      (call $call (i64.const {transact})
        (i64.const 0)
        (i64.const 0)
        (i32.add (local.get $p) (i32.const 8))
        (i32.load align=1 (i32.add (local.get $p) (i32.const 4)))
        (i64.const 3) (i32.const 520) (i32.const 8)))
    (drop (call $kvPut
      (call $kvOpen (i32.const 0) (i32.const 0) (i32.const 0) (i32.const 3))
      (i32.const 16) (i32.const 6) (i32.const 512) (i32.const 16) (i32.const 0)))))"#,
        transact = psibase::TRANSACTION_SERVICE.value as i64
    ))
    .unwrap();
    let signed = |transaction: Transaction| SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    };
    // The first block: the `transact` above, and the checker as the code
    // of an account, which stores it
    let genesis = signed(Transaction {
        tapos: Default::default(),
        actions: vec![Action {
            rawData: psio::to_pssz(&GenesisActionData {
                debug: None,
                memo: String::new(),
                services: vec![
                    GenesisService::of_module(
                        psibase::TRANSACTION_SERVICE,
                        CodeRow::IS_PRIVILEGED,
                        1,
                        &transact,
                    ),
                    GenesisService::of_module("checker".parse().unwrap(), 0, 1, &checker_module),
                ],
            }),
            ..Default::default()
        }],
        claims: Vec::new(),
    });
    // A transaction that has the checker asked about this proof
    let asking = |n: i64, proof: &[u8]| {
        let args = verify_args(code, proof);
        let mut data = b"ASK!".to_vec();
        data.extend_from_slice(&((code.len() + args.len()) as u32).to_le_bytes());
        data.extend_from_slice(&code[..]);
        data.extend_from_slice(&args);
        signed(Transaction {
            tapos: Tapos {
                expiration: TimePointSec::from_ticks(n),
                ..Default::default()
            },
            actions: vec![Action {
                sender: conf(),
                service: conf(),
                rawData: data,
                ..Default::default()
            }],
            claims: Vec::new(),
        })
    };

    struct Node {
        _scratch: Scratch,
        system_context: Rc<SystemContext>,
        writer: WriterPtr,
        revision: ConstRevisionPtr,
    }
    impl Node {
        fn new(name: &str) -> Node {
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
            Node {
                _scratch: scratch,
                system_context,
                writer,
                revision,
            }
        }
        fn context(&self, producing: bool) -> Rc<BlockContext> {
            BlockContext::new(
                &self.system_context,
                self.revision.clone(),
                self.writer.clone(),
                producing,
            )
            .unwrap()
        }
        /// Produces a block of these transactions: the block and its id.
        fn produce(
            &mut self,
            transactions: Vec<SignedTransaction>,
            undo: bool,
        ) -> (Block, Checksum256) {
            let bc = self.context(true);
            bc.start(None, AccountNumber::default(), 0, 0).unwrap();
            for transaction in transactions {
                let (trace, result) = bc.push_transaction(transaction, undo, true);
                result.unwrap_or_else(|e| panic!("{}\n{trace}", e.what()));
            }
            let (revision, id) = bc
                .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
                .unwrap();
            self.revision = revision;
            let block = bc.current.borrow().clone();
            (block, id)
        }
        /// Applies a block another node produced: its id here.
        fn apply(&mut self, block: &Block) -> Result<Checksum256, String> {
            let bc = self.context(false);
            bc.make_state_delta(block.header.previousDelta)
                .map_err(|e| e.what())?;
            bc.start_block(block.clone()).map_err(|e| e.what())?;
            bc.exec_all_in_block(None).map_err(|e| e.what())?;
            let (revision, id) = bc
                .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
                .map_err(|e| e.what())?;
            self.revision = revision;
            Ok(id)
        }
        /// The row the `transact` above keeps, as this node's head has it
        fn answer(&self) -> Option<Vec<u8>> {
            let database = psinode_native::db::Database::new(
                self.system_context.shared_database.clone(),
                self.revision.clone(),
            );
            let _reading = database.start_read().unwrap();
            database
                .kv_get_raw(DbId::Service, b"answer")
                .unwrap()
                .map(|row| row.to_vec())
        }
    }
    let told = |result: i64, first: u8| {
        let mut row = result.to_le_bytes().to_vec();
        row.extend_from_slice(&[first, 0, 0, 0, 0, 0, 0, 0]);
        Some(row)
    };

    let mut producer = Node::new("verify-call-producer");
    let mut follower = Node::new("verify-call-follower");
    let (first, first_id) = producer.produce(vec![genesis], false);
    assert_eq!(follower.apply(&first), Ok(first_id));
    assert_eq!((producer.answer(), follower.answer()), (None, None));

    // A block with one transaction that asks about a good proof
    let (block, id_here) = producer.produce(vec![asking(1, b"a proof: y")], true);
    assert_eq!(block.transactions.len(), 1);
    // Nothing was recorded for the call
    assert_eq!(block.subjectiveData, vec![Vec::<Vec<u8>>::new()]);
    assert_eq!(producer.answer(), told(1, 1));
    // The node that applies it makes the call itself, and agrees
    assert_eq!(follower.apply(&block), Ok(id_here));
    assert_eq!(follower.answer(), told(1, 1));

    // A block with two: a bad proof (the checker's 00), then one for which
    // the checker returns nothing. The row is the second's.
    let (block, id_here) = producer.produce(
        vec![asking(2, b"a proof: n"), asking(3, b"a proof: ?")],
        true,
    );
    assert_eq!(block.subjectiveData, vec![Vec::<Vec<u8>>::new(); 2]);
    assert_eq!(producer.answer(), told(0, 0));
    assert_eq!(follower.apply(&block), Ok(id_here));
    assert_eq!(follower.answer(), told(0, 0));
    let (block, id_here) = producer.produce(vec![asking(4, b"a proof: n")], true);
    assert_eq!(producer.answer(), told(1, 0));
    assert_eq!(follower.apply(&block), Ok(id_here));
    assert_eq!(follower.answer(), told(1, 0));

    // A block whose transaction is answered an ABORT by the checker. The
    // transaction went on and is in the block where it was made, with the
    // abort as its row (`-size - 1`, the checker's "no"); the node that
    // applies the block is answered the same and agrees.
    let (block, id_here) = producer.produce(vec![asking(5, b"a proof: a")], true);
    assert_eq!(block.transactions.len(), 1);
    assert_eq!(block.subjectiveData, vec![Vec::<Vec<u8>>::new()]);
    let told_no = Some([(-3i64).to_le_bytes().to_vec(), b"no\0\0\0\0\0\0".to_vec()].concat());
    assert_eq!(producer.answer(), told_no);
    assert_eq!(follower.apply(&block), Ok(id_here));
    assert_eq!(follower.answer(), told_no);
}

/// A service that does nothing when it is called
const IDLE_WAT: &str = r#"(module
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)))"#;

/// A module of two pages that returns `true`
fn two_pages() -> Vec<u8> {
    wat::parse_str(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 2)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $setRetval (i32.const 0) (i32.const 1))))"#,
    )
    .unwrap()
}

/// Gives accounts stored code by the node's own hand, as `set_privileged`
/// writes a code row: each runs `code`, with no flag.
fn give_code(chain: &mut Chain, accounts: &[AccountNumber], code: &psibase::CodeByHashRow) {
    give_code_with(chain, accounts, code, 0)
}

/// The same with these flags in each row
fn give_code_with(
    chain: &mut Chain,
    accounts: &[AccountNumber],
    code: &psibase::CodeByHashRow,
    flags: u64,
) {
    let bc = chain.block();
    for account in accounts {
        let row = CodeRow {
            codeNum: *account,
            flags,
            codeHash: code.codeHash,
            vmType: code.vmType,
            vmVersion: code.vmVersion,
        };
        bc.db.kv_put(CodeRow::DB, &row.key(), &row).unwrap();
    }
    chain.finish(bc);
}

/// THE CONFORMANCE MODULE IS BUILT WITH 22 PAGES OF MEMORY, and the
/// limits for proofs allow 8 where a chain wrote none
/// (doc/consensus/claims-build.md, 4.1, "Memory": "The limits for
/// proofs"). The tests that run that module as verify code are not about
/// memory: their chains are given limits for proofs that admit it, the
/// 512 pages they ran under before the default came down, by the node's
/// own hand.
fn admit_the_conformance_module_as_verify_code(chain: &mut Chain) {
    let mut proofs = psibase::WasmConfigRow::default_for(psibase::PROOF_WASM_CONFIG_TABLE);
    proofs.vmOptions.max_pages = 512;
    put_limits(chain, psibase::PROOF_WASM_CONFIG_TABLE, &proofs);
}

/// Writes a row of limits by the node's own hand (not `kvPut`: the row is
/// not held to the checks of a write).
fn put_limits(chain: &mut Chain, table: psibase::NativeTable, limits: &psibase::WasmConfigRow) {
    let bc = chain.block();
    bc.db
        .kv_put(
            psibase::WasmConfigRow::DB,
            &psibase::WasmConfigRow::key(table),
            limits,
        )
        .unwrap();
    chain.finish(bc);
}

/// Sets how many services a transaction may enter, by the node's own hand
fn put_services_limit(chain: &mut Chain, limit: u32) {
    let bc = chain.block();
    let mut config: psibase::ConfigRow = bc
        .db
        .kv_get_or_default(psibase::ConfigRow::DB, &psibase::config_key())
        .unwrap();
    config.maxServicesPerTransaction = Some(limit);
    bc.db
        .kv_put(psibase::ConfigRow::DB, &psibase::config_key(), &config)
        .unwrap();
    chain.finish(bc);
}

/// Test 8 of 3.5. AN ABORT MADE BY THE CODE THAT IS ASKED IS AN ANSWER, NOT
/// THE END OF THE ASKING RUN. The caller is told as any caller is told of
/// an abort, and then goes on: it asks again, writes, returns, and its
/// transaction is taken. Everything else that ends the call still ends the
/// run of the service that asked.
#[test]
fn an_abort_by_the_code_a_service_asks_is_an_answer() {
    const WENT_ON: &str = "a service went on after it was told of an abort";
    let mut chain = Chain::new("verify-call-abort");
    chain.set_privileged(true);
    let verify_sys = MethodNumber::from("verifySys").value;
    let run = MethodNumber::from("run").value;
    let id = hash_of(&store_code(&mut chain, &reads_proof(), 0));
    let o = Ops::new;
    let ask = |ops: Ops, code: psibase::Checksum256, proof: &[u8]| {
        ops.call_code(
            conf().value,
            &code,
            verify_sys,
            &verify_args(code, proof),
            RUN_MODE_VERIFY,
            8,
        )
    };
    // The caller opens its database to write (the first handle a run
    // opens, 2: it starts with 0 and 1) and puts a row
    let puts = |ops: Ops, key: &[u8]| {
        ops.op(11)
            .word(0)
            .bytes(&[])
            .word(3)
            .op(16)
            .word(2)
            .bytes(key)
            .bytes(b"v")
            .word(0)
    };
    // What a later run reads under the key: `kvGet`'s result and 8 bytes
    let row = |chain: &mut Chain, key: &[u8]| -> (i64, Vec<u8>) {
        let reads = o()
            .op(11)
            .word(0)
            .bytes(&[])
            .word(3)
            .op(18)
            .word(2)
            .bytes(key)
            .word(8)
            .word(0)
            .done();
        let trace = chain.run(reads);
        assert_eq!(trace.error_text(), None);
        call_answer(&trace.action_traces[0].raw_retval, 4, 8)
    };
    let there = (1, [b"v".to_vec(), vec![0xEE; 7]].concat());
    let told_no = (-3, [b"no".to_vec(), vec![0xEE; 6]].concat());
    let accepted = (1, [vec![1], vec![0xEE; 7]].concat());

    // TOLD OF THE ABORT, THE CALLER WRITES A ROW AND RETURNS. Its run is
    // taken: the row is there.
    let trace = chain.run(puts(ask(o(), id, b"a"), b"after-no").done());
    assert_eq!(trace.error_text(), None);
    assert_eq!(chain.last_cause, None);
    let root = &trace.action_traces[0];
    assert_eq!(call_answer(&root.raw_retval, 0, 8), told_no);
    // (its handle; the put's answer: no row was there)
    assert_eq!(root.raw_retval[16..20], 2u32.to_le_bytes());
    assert_eq!(root.raw_retval[20..28], (-1i64).to_le_bytes());
    assert_eq!(row(&mut chain, b"after-no"), there);
    // The trace of the call keeps the abort's text, in a run that has none
    let errors: Vec<Option<String>> = root
        .inner_traces
        .iter()
        .filter_map(|inner| match &inner.inner {
            psibase::InnerTraceEnum::ActionTrace(trace) => Some(trace.error_text()),
            _ => None,
        })
        .collect();
    assert_eq!(errors, [Some("no".to_string())]);

    // THE SAME WITH A SECOND QUESTION, WHICH IS ACCEPTED, and a third
    // that is refused again
    let asked = ask(ask(ask(o(), id, b"a"), id, b"y"), id, b"a");
    let trace = chain.run(puts(asked, b"after-yes").done());
    assert_eq!(trace.error_text(), None);
    let output = &trace.action_traces[0].raw_retval;
    assert_eq!(call_answer(output, 0, 8), told_no);
    assert_eq!(call_answer(output, 16, 8), accepted);
    assert_eq!(call_answer(output, 32, 8), told_no);
    assert_eq!(row(&mut chain, b"after-yes"), there);

    // An abort with no bytes, and one made in the code's start function
    let silent = store_code(
        &mut chain,
        &checker("(call $abort (i32.const 0) (i32.const 0))"),
        0,
    );
    let at_start = store_code(
        &mut chain,
        &checker_with(
            "(func $init (call $abort (i32.const 2) (i32.const 2))) (start $init)",
            "(call $setRetval (i32.const 0) (i32.const 1))",
        ),
        0,
    );
    let asked = ask(ask(o(), hash_of(&silent), b"-"), hash_of(&at_start), b"-");
    let trace = chain.run(puts(asked, b"after-two").done());
    assert_eq!(trace.error_text(), None);
    let output = &trace.action_traces[0].raw_retval;
    assert_eq!(call_answer(output, 0, 8), (-1, vec![0xEE; 8]));
    assert_eq!(call_answer(output, 16, 8), told_no);
    assert_eq!(row(&mut chain, b"after-two"), there);

    // In a node's own runs the caller goes on as well: it reads the clock
    for mode in [DbMode::rpc(), DbMode::callback()] {
        let output = script_in(&chain, mode, ask(o(), id, b"a").op(5).word(0).done()).unwrap();
        assert_eq!(call_answer(&output, 0, 8), told_no, "{mode:?}");
        assert_eq!(output[16..20], 0u32.to_le_bytes(), "{mode:?}");
    }

    // WHAT WAS ANSWERED IS NOT WHERE A LATER ABORT BEGAN. After it the
    // caller calls itself, with no flag, and that call aborts with "b": of
    // this abort the caller may only say what it tells its own caller. It
    // goes on, and the node ends the run naming "b", not the "no" before.
    let aborts = o().op(4).bytes(b"b").done();
    let then_told = ask(o(), id, b"a")
        .call(conf().value, conf().value, run, &aborts, 0, 8)
        .done();
    assert_eq!(
        chain.run(then_told).error_text(),
        Some(format!("{WENT_ON}: b"))
    );
    // (and its own abort, after an answer, has its own text and cause)
    let then_aborts = ask(o(), id, b"a").op(4).bytes(b"mine").done();
    assert_eq!(chain.run(then_aborts).error_text().as_deref(), Some("mine"));
    assert_eq!(chain.last_cause, Some(0));

    // AN ABORT INSIDE A NESTED CALL BY HASH reaches the code that made the
    // call as it reaches any caller: that code may only say what it tells
    // its own caller. `always_no` aborts with "no".
    let always_no = hash_of(&store_code(
        &mut chain,
        &checker("(call $abort (i32.const 2) (i32.const 2))"),
        0,
    ));
    let (holds_no, calls_no) = (hash_at_2048(&always_no), CALLS_THE_HASH);
    // It aborts in its turn, with "o": the service that asked is told "o"
    // and goes on.
    let passes_on = hash_of(&store_code(
        &mut chain,
        &checker_with(
            &holds_no,
            &format!(
                "(if (i64.lt_s {calls_no} (i64.const 0)) \
                 (then (call $abort (i32.const 3) (i32.const 1)))) \
                 (call $setRetval (i32.const 0) (i32.const 1))"
            ),
        ),
        0,
    ));
    let trace = chain.run(puts(ask(o(), passes_on, b"-"), b"after-nested").done());
    assert_eq!(trace.error_text(), None);
    assert_eq!(
        call_answer(&trace.action_traces[0].raw_retval, 0, 8),
        (-2, [b"o".to_vec(), vec![0xEE; 7]].concat())
    );
    assert_eq!(row(&mut chain, b"after-nested"), there);
    // It goes on instead, by returning or by a host call: the node ends
    // the call as it ends any service that does, and that is no abort of
    // the code's: the run of the service that asked ends with it.
    let returns = store_code(
        &mut chain,
        &checker_with(&holds_no, &format!("(drop {calls_no})")),
        0,
    );
    let sets = store_code(
        &mut chain,
        &checker_with(
            &holds_no,
            &format!("(drop {calls_no}) (call $setRetval (i32.const 0) (i32.const 1))"),
        ),
        0,
    );
    for went_on in [&returns, &sets] {
        let trace = chain.run(puts(ask(o(), hash_of(went_on), b"-"), b"never").done());
        assert_eq!(trace.error_text(), Some(format!("{WENT_ON}: no")));
        assert!(chain.last_cause.is_some_and(|cause| cause != 0));
    }
    assert_eq!(row(&mut chain, b"never").0, -1);
    // THE SAME ONE CALL DOWN. A code UNDER the asked code is told and
    // returns (`returns`, above), and the asked code, which was handed
    // nothing that tells it of an abort, then aborts for itself with "o".
    // The node ends the code that went on where its caller's `call`
    // returns, and with it the run of the service that asked. (Let
    // through, the asked code's abort would be an answer, "o", and the
    // service would go on.)
    let over_one_that_returns = store_code(
        &mut chain,
        &checker_with(
            &hash_at_2048(&hash_of(&returns)),
            &format!("(drop {CALLS_THE_HASH}) (call $abort (i32.const 3) (i32.const 1))"),
        ),
        0,
    );
    let asked = ask(o(), hash_of(&over_one_that_returns), b"-");
    let trace = chain.run(puts(asked, b"never").done());
    assert_eq!(trace.error_text(), Some(format!("{WENT_ON}: no")));
    assert!(chain.last_cause.is_some_and(|cause| cause != 0));
    assert_eq!(row(&mut chain, b"never").0, -1);
    // The third way of going on is an event for the user interface, the
    // one thing beside an abort that a service which was told may ask of
    // the node. Verify code may send no event: the asked code is refused
    // it by its mode, with the mode's text, told or not, and that ends the
    // run of the service that asked. (Were the event let through, this
    // code would abort in its turn and the service would be answered.) An
    // event of another kind is going on, as any other host call is.
    let sends_event = |kind: u32, told: bool| {
        let first = if told {
            format!("(drop {calls_no})")
        } else {
            String::new()
        };
        wat::parse_str(format!(
            r#"(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "emitEvent" (func $emitEvent (param i32 i32 i32)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01\00no")
  {holds_no}
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64) (param i32 i32)
    {first}
    (call $emitEvent (i32.const {kind}) (i32.const 0) (i32.const 4))
    (call $abort (i32.const 2) (i32.const 2))))"#
        ))
        .unwrap()
    };
    const NO_EVENTS: &str = "events can only be emitted by a transaction";
    for (kind, told, text) in [
        (0, true, NO_EVENTS.to_string()),
        (0, false, NO_EVENTS.to_string()),
        (1, true, format!("{WENT_ON}: no")),
    ] {
        let code = store_code(&mut chain, &sends_event(kind, told), 0);
        let trace = chain.run(puts(ask(o(), hash_of(&code), b"-"), b"never").done());
        assert_eq!(trace.error_text(), Some(text), "kind {kind}, told {told}");
        assert!(chain.last_cause.is_some_and(|cause| cause != 0));
    }
    assert_eq!(row(&mut chain, b"never").0, -1);

    // A TRAP IN THE CODE, AND MEMORY IT DOES NOT HAVE, END THE RUN OF THE
    // SERVICE THAT ASKED, as before: neither is an abort made by the code.
    let traps = store_code(&mut chain, &checker("(unreachable)"), 0);
    let trace = chain.run(puts(ask(o(), hash_of(&traps), b"-"), b"never").done());
    assert_eq!(
        trace.error_text().as_deref(),
        Some("wasm trap: wasm `unreachable` instruction executed")
    );
    assert!(chain.last_cause.is_some_and(|cause| cause != 0));
    // (it asks for more memory than any limit gives, is refused it, and
    // writes there)
    let out_of_memory = store_code(
        &mut chain,
        &checker(
            "(if (i32.eq (memory.grow (i32.const 65535)) (i32.const -1)) \
             (then (i32.store (i32.const 0x7fff0000) (i32.const 1)))) \
             (call $setRetval (i32.const 0) (i32.const 1))",
        ),
        0,
    );
    let trace = chain.run(puts(ask(o(), hash_of(&out_of_memory), b"-"), b"never").done());
    let error = trace.error_text().unwrap_or_default();
    assert!(
        error.ends_with("wasm trap: out of bounds memory access"),
        "{error}"
    );
    assert!(chain.last_cause.is_some_and(|cause| cause != 0));
    assert_eq!(row(&mut chain, b"never").0, -1);
}

/// A chain for the tests of the count: three stored codes (`x` and `y`
/// return `true`; the third calls `x`, so asking it runs two codes) and 63
/// accounts that do nothing when called. The conformance service has no
/// privilege.
fn counting_chain(name: &str) -> (Chain, [psibase::Checksum256; 3], Vec<AccountNumber>) {
    let mut chain = Chain::new(name);
    chain.set_privileged(true);
    let returns_true = "(call $setRetval (i32.const 0) (i32.const 1))";
    let x = hash_of(&store_code(&mut chain, &checker(returns_true), 0));
    let y = hash_of(&store_code(
        &mut chain,
        &checker(&format!("{returns_true} (nop)")),
        0,
    ));
    let through = hash_of(&store_code(&mut chain, &calls_code(x), 0));
    let idle_code = store_code(&mut chain, &wat::parse_str(IDLE_WAT).unwrap(), 0);
    chain.set_privileged(false);
    let idle: Vec<AccountNumber> = (0..63)
        .map(|i| format!("idle{i}").parse().unwrap())
        .collect();
    give_code(&mut chain, &idle, &idle_code);
    (chain, [x, y, through], idle)
}

/// The service enters each of these accounts: a call with no flag
fn enters_each(mut ops: Ops, names: &[AccountNumber]) -> Ops {
    for name in names {
        ops = ops.call(conf().value, name.value, 0, &[], 0, 8);
    }
    ops
}

/// The service asks the code of this hash
fn asks_code(ops: Ops, code: psibase::Checksum256) -> Ops {
    ops.call_code(conf().value, &code, 0, &[], RUN_MODE_VERIFY, 8)
}

/// A checker that calls the code of each of these hashes in turn and then
/// returns `true`: asking it runs one code more than `callees`. (It holds
/// the hashes from 2048 on, one after the other.)
fn calls_codes(callees: &[psibase::Checksum256]) -> Vec<u8> {
    let calls: String = (0..callees.len())
        .map(|i| {
            format!(
                "(drop (call $call (i64.const 0) (i64.const 0) (local.get $method) \
                 (i32.const {}) (i32.const 32) (i64.const 0) (i32.const 512) (i32.const 16)))",
                2048 + 32 * i
            )
        })
        .collect();
    checker_with(
        &format!(
            r#"(data (i32.const 2048) "{}")"#,
            wat_bytes(&callees.concat())
        ),
        &format!("{calls} (call $setRetval (i32.const 0) (i32.const 1))"),
    )
}

/// What a transaction's run of the script ended with. A refusal is the
/// node's: no abort of a service.
fn run_counted(chain: &mut Chain, script: Ops) -> Option<String> {
    let error = chain.run(script.done()).error_text();
    assert_eq!(
        error.is_some(),
        chain.last_cause.is_some_and(|cause| cause != 0),
        "{error:?} with the cause {:?}",
        chain.last_cause
    );
    error
}

/// Test 9 of 3.5. THE CODES A SERVICE ASKS ARE COUNTED WITH THE SERVICES
/// ITS RUN ENTERS (doc/consensus/service-count.md): once for each id in
/// one execution, in the group of the service that asks, against that
/// group's limit, and the count is not given back when the call ends. The
/// codes the asked code calls are counted the same way. So services
/// entered and distinct ids run are together at most the group's limit,
/// and no call has more instances than the room that is left.
#[test]
fn the_codes_a_service_asks_are_counted_with_the_services_it_enters() {
    const TRANSACTIONS: &str = "service limit exceeded: at most 16 services in one transaction";
    const NODES: &str = "exceeded maximum number of running services";
    let (mut chain, [x, y, through], idle) = counting_chain("verify-call-count");
    put_services_limit(&mut chain, 16);
    let o = Ops::new;
    let (enters, asks, run) = (enters_each, asks_code, run_counted);

    // A TRANSACTION, WITH ROOM FOR 16. The service that runs is the first;
    // it enters 14 more and asks: the id is the 16th, and is taken. The
    // call has ended, and its instance is gone: the id stays counted, and
    // a service the run has not entered is refused with the words of the
    // transaction's count.
    let fifteen = |ops: Ops| asks(enters(ops, &idle[..14]), x);
    assert_eq!(run(&mut chain, fifteen(o())), None);
    assert_eq!(
        run(&mut chain, enters(fifteen(o()), &idle[14..15])).as_deref(),
        Some(TRANSACTIONS)
    );
    // (one it has entered is called again, and the code is asked again)
    assert_eq!(
        run(&mut chain, asks(enters(fifteen(o()), &idle[..1]), x)),
        None
    );
    // The services entered before the question are still counted after
    // it: 13 and the code leave room for one, not for two.
    let fourteen = |ops: Ops| asks(enters(ops, &idle[..13]), x);
    assert_eq!(run(&mut chain, enters(fourteen(o()), &idle[13..14])), None);
    assert_eq!(
        run(&mut chain, enters(fourteen(o()), &idle[13..15])).as_deref(),
        Some(TRANSACTIONS)
    );
    // A CODE ASKED TWICE COUNTS ONCE; another code counts
    assert_eq!(
        run(&mut chain, enters(asks(fourteen(o()), x), &idle[13..14])),
        None
    );
    assert_eq!(
        run(&mut chain, enters(asks(fourteen(o()), y), &idle[13..14])).as_deref(),
        Some(TRANSACTIONS)
    );
    // THE SERVICES ENTERED COUNT AGAINST A QUESTION: with 16 entered no
    // code is asked, and with 15 entered and one code asked no second is.
    assert_eq!(
        run(&mut chain, asks(enters(o(), &idle[..15]), x)).as_deref(),
        Some(TRANSACTIONS)
    );
    assert_eq!(
        run(&mut chain, asks(fifteen(o()), y)).as_deref(),
        Some(TRANSACTIONS)
    );
    // A CALL THAT NEEDS MORE INSTANCES THAN THE ROOM LEFT IS REFUSED: the
    // code that is asked calls a second code. With room for both it runs,
    // and both stay counted.
    assert_eq!(
        run(&mut chain, asks(enters(o(), &idle[..14]), through)).as_deref(),
        Some(TRANSACTIONS)
    );
    let both = |ops: Ops| asks(enters(ops, &idle[..13]), through);
    assert_eq!(run(&mut chain, asks(both(o()), x)), None);
    assert_eq!(
        run(&mut chain, enters(both(o()), &idle[13..14])).as_deref(),
        Some(TRANSACTIONS)
    );

    // INSIDE ONE CALL NO MORE THAN THE LIMITS FOR PROOFS ALLOW, whatever
    // room the group has: that count is asked first, and its words are
    // those of the check of a transaction's claim (3.2).
    let mut proofs = psibase::WasmConfigRow::default();
    proofs.numExecutionMemories = 1;
    put_limits(&mut chain, psibase::PROOF_WASM_CONFIG_TABLE, &proofs);
    assert_eq!(run(&mut chain, asks(o(), through)).as_deref(), Some(NODES));
    assert_eq!(
        run(&mut chain, asks(enters(o(), &idle[..14]), through)).as_deref(),
        Some(NODES)
    );
    assert_eq!(run(&mut chain, asks(asks(o(), x), y)), None);

    // A NODE'S OWN RUN (a query) has the node's bound, 32 here, and its
    // words.
    let query = |script: Ops| script_in(&chain, DbMode::rpc(), script.done()).err();
    let thirty_two = |ops: Ops| asks(enters(ops, &idle[..30]), x);
    assert_eq!(query(enters(thirty_two(o()), &idle[..1])), None);
    assert_eq!(
        query(enters(thirty_two(o()), &idle[30..31])).as_deref(),
        Some(NODES)
    );
    assert_eq!(
        query(asks(enters(o(), &idle[..31]), x)).as_deref(),
        Some(NODES)
    );
}

/// Test 9, at the largest limits a chain can have: 64 services for a
/// transaction, 64 for its calls in another run mode, 64 codes in the
/// check of a claim. THE SUM NEVER PASSES A GROUP'S LIMIT, so a context,
/// which has room for 128 instances, never has more. (Before the codes
/// asked were counted in their caller's group, a run could have 64 and 64
/// and the 64 of one call: 192.)
#[test]
fn two_groups_and_the_codes_they_ask_have_no_more_than_128_instances() {
    const TRANSACTIONS_64: &str = "service limit exceeded: at most 64 services in one transaction";
    const NODES: &str = "exceeded maximum number of running services";
    let (mut chain, [x, _, through], idle) = counting_chain("verify-call-count-128");
    let o = Ops::new;
    let run_method = MethodNumber::from("run").value;
    let (enters, asks, run) = (enters_each, asks_code, run_counted);
    let mut limits = psibase::WasmConfigRow::default();
    limits.numExecutionMemories = 64;
    put_limits(&mut chain, psibase::PROOF_WASM_CONFIG_TABLE, &limits);
    put_limits(&mut chain, psibase::TRANSACTION_WASM_CONFIG_TABLE, &limits);
    put_services_limit(&mut chain, 64);
    // The service calls itself in the run mode `rpc`, where it runs `inner`
    let in_rpc = |ops: Ops, inner: Ops| {
        ops.call(conf().value, conf().value, run_method, &inner.done(), 1, 8)
    };
    // One call that runs as many codes as the limits for proofs allow: a
    // code that calls 63 others (and one that calls 62 of them).
    chain.set_privileged(true);
    let leaves: Vec<psibase::Checksum256> = (2..65)
        .map(|i| {
            let body = format!(
                "(call $setRetval (i32.const 0) (i32.const 1)) {}",
                "(nop)".repeat(i)
            );
            hash_of(&store_code(&mut chain, &checker(&body), 0))
        })
        .collect();
    let sixty_four_codes = hash_of(&store_code(&mut chain, &calls_codes(&leaves), 0));
    let sixty_three_codes = hash_of(&store_code(&mut chain, &calls_codes(&leaves[..62]), 0));
    chain.set_privileged(false);
    // 64 AND 64 AND 64. 64 services entered by the transaction, 64 in the
    // other run mode, and there a call of 64 codes: 192 instances at once,
    // in a context that has room for 128. Refused at the call's first code,
    // with the words of that group.
    assert_eq!(
        run(
            &mut chain,
            in_rpc(
                enters(o(), &idle[..63]),
                asks(enters(o(), &idle[..63]), sixty_four_codes)
            )
        )
        .as_deref(),
        Some(NODES)
    );
    // The most one call can run for a service: the room its group has
    // left, which is one less than the limit, for the service that asks is
    // counted itself. 63 codes are taken and fill the count; the 64 are
    // refused at the last of them, inside the call, and that ends the run.
    assert_eq!(run(&mut chain, asks(o(), sixty_three_codes)), None);
    assert_eq!(
        run(&mut chain, enters(asks(o(), sixty_three_codes), &idle[..1])).as_deref(),
        Some(TRANSACTIONS_64)
    );
    assert_eq!(
        run(&mut chain, asks(o(), sixty_four_codes)).as_deref(),
        Some(TRANSACTIONS_64)
    );
    // 64 services entered by the transaction, and 64 in the other run mode,
    // where a code is then asked: refused, with the words of that group.
    assert_eq!(
        run(
            &mut chain,
            in_rpc(enters(o(), &idle[..63]), asks(enters(o(), &idle[..63]), x))
        )
        .as_deref(),
        Some(NODES)
    );
    // 64 entered by the transaction; in the other run mode 63 and a code,
    // which is taken. Back in the transaction a code is asked: refused,
    // with the words of the transaction's count.
    let sixty_four_there = |ops: Ops| in_rpc(ops, asks(enters(o(), &idle[..62]), x));
    assert_eq!(
        run(
            &mut chain,
            asks(sixty_four_there(enters(o(), &idle[..63])), x)
        )
        .as_deref(),
        Some(TRANSACTIONS_64)
    );
    // 63 and a code on each side: 64 and 64, and the run is taken. One code
    // more on either side is refused.
    assert_eq!(
        run(
            &mut chain,
            asks(sixty_four_there(enters(o(), &idle[..62])), x)
        ),
        None
    );
    assert_eq!(
        run(
            &mut chain,
            asks(sixty_four_there(enters(o(), &idle[..62])), through)
        )
        .as_deref(),
        Some(TRANSACTIONS_64)
    );
    assert_eq!(
        run(
            &mut chain,
            in_rpc(
                enters(o(), &idle[..62]),
                asks(enters(o(), &idle[..62]), through)
            )
        )
        .as_deref(),
        Some(NODES)
    );
}

/// Test 10 of 3.5. AFTER THE CALL THE CALLER'S RUN IS WHAT IT WAS, however
/// the call ended: the limits it runs under are its own again, and so is
/// what the node keeps of it. And two things of the call itself: the stack
/// is no more than the limits for proofs give, and a value set while the
/// code starts is its answer.
#[test]
fn a_call_in_the_run_mode_verify_leaves_the_callers_run_as_it_was() {
    const TOO_LARGE_FOR_PROOFS: &str = "native WASM exceeds max_pages: 2 is more than 1";
    let mut chain = Chain::new("verify-call-restore");
    chain.set_privileged(true);
    let o = Ops::new;
    let run = MethodNumber::from("run").value;
    let returns_true = "(call $setRetval (i32.const 0) (i32.const 1))";
    let x = hash_of(&store_code(&mut chain, &checker(returns_true), 0));
    let through = hash_of(&store_code(&mut chain, &calls_code(x), 0));
    let large = store_code(&mut chain, &two_pages(), 0);
    let large_account: AccountNumber = "large".parse().unwrap();
    give_code(&mut chain, &[large_account], &large);
    let asks = asks_code;
    let accepted = (1, [vec![1], vec![0xEE; 7]].concat());

    // THE LIMITS. The limits for proofs give a code one page; those for
    // transactions give a service many. The service asks a code of one
    // page and then enters, for the first time in its run, a service of
    // two pages: admitted, under the limits of the transaction.
    let mut one_page = psibase::WasmConfigRow::default();
    one_page.vmOptions.max_pages = 1;
    put_limits(&mut chain, psibase::PROOF_WASM_CONFIG_TABLE, &one_page);
    let enters_large = |ops: Ops| ops.call(conf().value, large_account.value, 0, &[], 0, 8);
    let output = script_in(
        &chain,
        DbMode::transaction(),
        enters_large(asks(o(), x)).done(),
    )
    .unwrap();
    assert_eq!(call_answer(&output, 0, 8), accepted);
    assert_eq!(call_answer(&output, 16, 8), accepted);
    // (asked by its hash, the same module is held to the limits for
    // proofs)
    assert_eq!(
        script_in(
            &chain,
            DbMode::transaction(),
            asks(o(), hash_of(&large)).done()
        ),
        Err(TOO_LARGE_FOR_PROOFS.to_string())
    );

    // AFTER A REFUSAL, WHERE THE RUN GOES ON. A node that applies a block
    // makes a call in the run mode `callback` and drops its failure: the
    // transaction is answered what the block recorded. Here the call asks
    // the code of two pages, which the node refuses inside the question.
    // The transaction then enters the service of two pages, asks a code,
    // and writes a row.
    {
        let bc = BlockContext::new(
            &chain.system_context,
            chain.revision.clone(),
            chain.writer.clone(),
            false,
        )
        .unwrap();
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        let recorded = b"recorded".to_vec();
        let tc = TransactionContext::new(
            &bc,
            Rc::new(SignedTransaction {
                subjectiveData: Some(vec![recorded.clone()]),
                ..Default::default()
            }),
            DbMode::transaction(),
        );
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        let refused = asks(o(), hash_of(&large)).done();
        let script = asks(
            enters_large(o().call(conf().value, conf().value, run, &refused, 2, 16)),
            x,
        )
        .op(11)
        .word(0)
        .bytes(&[])
        .word(3)
        .op(16)
        .word(2)
        .bytes(b"k")
        .bytes(b"v")
        .word(0)
        .done();
        let result = tc.exec_non_trx_action(
            0,
            Action {
                sender: conf(),
                service: conf(),
                method: MethodNumber::new(run),
                rawData: script,
            },
        );
        assert_eq!(result.map_err(|e| e.what()), Ok(()));
        let output = tc.take_trace().action_traces[0].raw_retval.clone();
        assert_eq!(
            call_answer(&output, 0, 16),
            (8, [recorded, vec![0xEE; 8]].concat())
        );
        assert_eq!(call_answer(&output, 24, 8), accepted);
        assert_eq!(call_answer(&output, 40, 8), accepted);
        // (the handle its open gave)
        assert_eq!(output[56..60], 2u32.to_le_bytes());
        assert_eq!(output[60..68], (-1i64).to_le_bytes());
    }

    // WHAT THE NODE KEEPS OF A RUN. That the code of a claim asked for a
    // call is kept of the run that checks a transaction's claim; the code
    // a service asked made a call, and the run of the service has no such
    // mark after it.
    {
        let bc = chain.block();
        let tc = TransactionContext::new(
            &bc,
            Rc::new(SignedTransaction::default()),
            DbMode::transaction(),
        );
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        let result = tc.exec_non_trx_action(
            0,
            Action {
                sender: conf(),
                service: conf(),
                method: MethodNumber::new(run),
                rawData: asks(o(), through).done(),
            },
        );
        assert_eq!(result.map_err(|e| e.what()), Ok(()));
        let output = tc.take_trace().action_traces[0].raw_retval.clone();
        assert_eq!(call_answer(&output, 0, 8), accepted);
        assert!(!tc.verify_made_call.get());
    }

    // THE STACK of the code that is asked is what its caller has left, and
    // no more than the limits for proofs give. A recursion of 1,000 calls
    // has room in 65,536 bytes; one of 10,000 has not, though the caller
    // has that room left and the limits for proofs, as a chain starts with
    // them, give it.
    let recursion = |depth: u32| {
        checker_with(
            "(func $deep (param $n i32) (result i32)
               (if (result i32) (i32.eqz (local.get $n))
                 (then (i32.const 0))
                 (else (i32.add (call $deep (i32.sub (local.get $n) (i32.const 1)))
                   (i32.const 1)))))",
            &format!(
                "(drop (call $deep (i32.const {depth}))) \
                 (call $setRetval (i32.const 0) (i32.const 1))"
            ),
        )
    };
    let shallow = hash_of(&store_code(&mut chain, &recursion(1_000), 0));
    let deep = hash_of(&store_code(&mut chain, &recursion(10_000), 0));
    let answered = |chain: &Chain, code: psibase::Checksum256| {
        script_in(chain, DbMode::transaction(), asks(o(), code).done())
            .map(|output| call_answer(&output, 0, 8))
    };
    put_limits(
        &mut chain,
        psibase::PROOF_WASM_CONFIG_TABLE,
        &psibase::WasmConfigRow::default(),
    );
    assert_eq!(answered(&chain, shallow), Ok(accepted.clone()));
    assert_eq!(answered(&chain, deep), Ok(accepted.clone()));
    let mut small_stack = psibase::WasmConfigRow::default();
    small_stack.vmOptions.max_stack_bytes = 65_536;
    put_limits(&mut chain, psibase::PROOF_WASM_CONFIG_TABLE, &small_stack);
    assert_eq!(answered(&chain, shallow), Ok(accepted.clone()));
    assert_eq!(answered(&chain, deep), Err("stack overflow".to_string()));

    // A VALUE SET WHILE THE CODE STARTS, in its start function or in its
    // export `start`, is its answer where `called` sets none; the last
    // value set counts. As in the check of a transaction's claim (3.2).
    let in_start = "(func $init (call $setRetval (i32.const 0) (i32.const 1))) (start $init)";
    let in_export =
        r#"(func (export "start") (param i64) (call $setRetval (i32.const 0) (i32.const 1)))"#;
    let by_start = hash_of(&store_code(&mut chain, &checker_with(in_start, "(nop)"), 0));
    let by_export = hash_of(&store_code(
        &mut chain,
        &checker_with(in_export, "(nop) (nop)"),
        0,
    ));
    let overruled = hash_of(&store_code(
        &mut chain,
        &checker_with(in_start, "(call $setRetval (i32.const 1) (i32.const 1))"),
        0,
    ));
    assert_eq!(answered(&chain, by_start), Ok(accepted.clone()));
    assert_eq!(answered(&chain, by_export), Ok(accepted));
    assert_eq!(
        answered(&chain, overruled),
        Ok((1, [vec![0], vec![0xEE; 7]].concat()))
    );
}

/// Code that says as many bytes as the number of its method: with `aborts`
/// it aborts with them, without it returns them. The bytes are [`said`].
fn says_as_many(aborts: bool) -> Vec<u8> {
    says_as_many_after(aborts, "")
}

/// [`says_as_many`], after `first`: instructions that write over some of
/// the bytes. They are in the code's memory from address 1024 on.
fn says_as_many_after(aborts: bool, first: &str) -> Vec<u8> {
    let say = if aborts { "abortMessage" } else { "setRetval" };
    wat::parse_str(format!(
        r#"(module
  (import "env" "{say}" (func $say (param i32 i32)))
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 60000))
  (func (export "called") (param i64 i64) (param $method i64) (param i32 i32)
    (local $i i32)
    (loop $fill
      (i32.store8 (i32.add (i32.const 1024) (local.get $i))
        (i32.add (i32.const 97) (i32.rem_u (local.get $i) (i32.const 23))))
      (local.set $i (i32.add (local.get $i) (i32.const 1)))
      (br_if $fill (i32.lt_u (local.get $i) (i32.const 40000))))
    {first}
    (call $say (i32.const 1024) (i32.wrap_i64 (local.get $method)))))"#
    ))
    .unwrap()
}

/// The first `count` bytes of what [`says_as_many`] says: a text that
/// comes round every 23 bytes, so no two stretches of it that begin at
/// neighbouring places are alike.
fn said(count: usize) -> Vec<u8> {
    (0..count).map(|i| b'a' + (i % 23) as u8).collect()
}

/// Test 13 of 3.5. AN ABORT IS ITS FIRST 4,096 BYTES AND NO MORE
/// (doc/consensus/host-api.md, section 4, `MAX_ABORT_BYTES`). The bytes of
/// an abort that is an answer are part of a transaction's outcome, so how
/// many there can be is a number every node has to have. The node keeps
/// the first 4,096 of whatever a service aborts with: the service that
/// asked is told of 4,096 and given those, `getResult` holds those, and
/// the trace shows their words. An abort is not refused for its length.
/// The cut is by bytes, and the range a code states is read before it.
#[test]
fn an_abort_is_its_first_4096_bytes_and_no_more() {
    let mut chain = Chain::new("verify-call-long-abort");
    chain.set_privileged(true);
    let aborts = hash_of(&store_code(&mut chain, &says_as_many(true), 0));
    let returns = hash_of(&store_code(&mut chain, &says_as_many(false), 0));
    // Code that calls the code above by its hash (which it holds at 512),
    // with its own method, and, told of the abort, aborts in its turn with
    // all it was given
    let holds_aborts = format!(r#"(data (i32.const 512) "{}")"#, wat_bytes(&aborts[..]));
    let passes_on = hash_of(&store_code(
        &mut chain,
        &checker_with(
            &holds_aborts,
            "(local $told i64) \
             (local.set $told (call $call (i64.const 0) (i64.const 0) \
               (local.get $method) (i32.const 512) (i32.const 32) (i64.const 0) \
               (i32.const 2048) (i32.const 8192))) \
             (if (i64.lt_s (local.get $told) (i64.const 0)) \
               (then (call $abort (i32.const 2048) \
                 (i32.wrap_i64 (i64.sub (i64.const -1) (local.get $told))))))",
        ),
        0,
    ));
    // Code that calls the first code in the same way and, told of the
    // abort, aborts with a report of 24 bytes: what `call` returned to it,
    // the last 8 of the 4,096 bytes it must have been given, and the 8
    // bytes after them in its destination, which nothing may have written
    let reports = hash_of(&store_code(
        &mut chain,
        &checker_with(
            &holds_aborts,
            "(i64.store (i32.const 1000) (call $call (i64.const 0) (i64.const 0) \
               (local.get $method) (i32.const 512) (i32.const 32) (i64.const 0) \
               (i32.const 2048) (i32.const 8192))) \
             (i64.store (i32.const 1008) (i64.load (i32.const 6136))) \
             (i64.store (i32.const 1016) (i64.load (i32.const 6144))) \
             (call $abort (i32.const 1000) (i32.const 24))",
        ),
        0,
    ));
    // Code that aborts with the same bytes but for two: its bytes 4,096
    // and 4,097 are the two bytes of one character (C3 A9, an e with an
    // acute accent), so the cut falls inside the character
    let across = hash_of(&store_code(
        &mut chain,
        &says_as_many_after(
            true,
            "(i32.store8 (i32.const 5119) (i32.const 0xC3)) \
             (i32.store8 (i32.const 5120) (i32.const 0xA9))",
        ),
        0,
    ));
    // Codes of one page of memory (65,536 bytes) whose abort states the
    // 4,096 bytes that end where the memory ends, and 4,097 from the same
    // place: one byte past it
    let to_the_end = hash_of(&store_code(
        &mut chain,
        &checker("(call $abort (i32.const 61440) (i32.const 4096))"),
        0,
    ));
    let past_the_end = hash_of(&store_code(
        &mut chain,
        &checker("(call $abort (i32.const 61440) (i32.const 4097))"),
        0,
    ));
    chain.set_privileged(false);
    let o = Ops::new;
    // The service asks the code for `count` bytes, with room for `dest`
    let asks = |ops: Ops, code: psibase::Checksum256, count: u64, dest: u32| {
        ops.call_code(conf().value, &code, count, &[], RUN_MODE_VERIFY, dest)
    };
    // (a destination of `dest` bytes that was given these)
    let given =
        |bytes: &[u8], dest: usize| [bytes.to_vec(), vec![0xEE; dest - bytes.len()]].concat();
    // What the service was answered with room for 5,000 bytes; its run is
    // taken
    let answered = |chain: &mut Chain, code: psibase::Checksum256, count: u64| -> (i64, Vec<u8>) {
        let trace = chain.run(asks(o(), code, count, 5000).done());
        assert_eq!(trace.error_text(), None, "{count} bytes");
        call_answer(&trace.action_traces[0].raw_retval, 0, 5000)
    };
    let first_4096 = (-4097, given(&said(4096), 5000));

    // AN ABORT OF 4,097 BYTES: the service is told of 4,096 and has the
    // first 4,096 of them, and nothing after them
    assert_eq!(answered(&mut chain, aborts, 4097), first_4096);
    // OF EXACTLY 4,096, and of one less: all of them
    assert_eq!(answered(&mut chain, aborts, 4096), first_4096);
    assert_eq!(
        answered(&mut chain, aborts, 4095),
        (-4096, given(&said(4095), 5000))
    );
    // (and of far more)
    assert_eq!(answered(&mut chain, aborts, 40_000), first_4096);
    // A VALUE IS NOT HELD TO IT: 4,097 bytes that were returned
    assert_eq!(
        answered(&mut chain, returns, 4097),
        (4097, given(&said(4097), 5000))
    );
    // INSIDE THE CALL the code that called is told the same, and passes on
    // what it was given
    assert_eq!(answered(&mut chain, passes_on, 4097), first_4096);
    // (it was TOLD of 4,096 and given no byte more: its report. What it
    // passes on would be cut to the same bytes whatever it had been told.)
    let report = [
        (-4097i64).to_le_bytes().to_vec(),
        said(4096)[4088..].to_vec(),
        vec![0; 8],
    ]
    .concat();
    assert_eq!(
        answered(&mut chain, reports, 4097),
        (-25, given(&report, 5000))
    );

    // THE CUT IS BY BYTES: the node does not look at what they are. Of the
    // character that lies across byte 4,096 the service has the first
    // byte, and is told of 4,096 bytes, not of the 4,095 that end with a
    // whole character.
    let cut = [said(4095), vec![0xC3]].concat();
    let trace = chain.run(asks(o(), across, 4097, 5000).done());
    assert_eq!(trace.error_text(), None);
    let root = &trace.action_traces[0];
    assert_eq!(
        call_answer(&root.raw_retval, 0, 5000),
        (-4097, given(&cut, 5000))
    );
    // The trace has the WORDS of those bytes, not the bytes: the half of
    // a character is a replacement character there, three bytes for one
    let words = format!("{}\u{fffd}", String::from_utf8(said(4095)).unwrap());
    assert_eq!(words.len(), 4098);
    assert_eq!(errors_of_calls(root), [Some(words)]);

    // THE RANGE IS READ BEFORE THE CUT. An abort whose range ends where
    // the memory ends is an abort, of its first 4,096 bytes (nothing was
    // written there: zeros). One byte longer, the range is not all memory:
    // that is the node's refusal, not an abort of the code's, although the
    // 4,096 bytes the node would keep are the same. It ends the run of
    // the service that asked.
    assert_eq!(
        answered(&mut chain, to_the_end, 0),
        (-4097, given(&[0; 4096], 5000))
    );
    let trace = chain.run(asks(o(), past_the_end, 0, 5000).done());
    assert_eq!(
        trace.error_text().as_deref(),
        Some("host span is outside linear memory")
    );
    assert!(chain.last_cause.is_some_and(|cause| cause != 0));

    // `getResult` HOLDS THE SAME BYTES. The service asks with room for 8
    // and then reads its result, from the start and from near the end.
    let script = asks(o(), aborts, 4097, 8)
        .op(1)
        .word(5000)
        .word(0)
        .op(1)
        .word(16)
        .word(4090)
        .done();
    let trace = chain.run(script);
    assert_eq!(trace.error_text(), None);
    let root = &trace.action_traces[0];
    assert_eq!(call_answer(&root.raw_retval, 0, 8), (-4097, said(8)));
    assert_eq!(
        call_answer(&root.raw_retval, 16, 5000),
        (4096, given(&said(4096), 5000))
    );
    assert_eq!(
        call_answer(&root.raw_retval, 16 + 5008, 16),
        (4096, given(&said(4096)[4090..], 16))
    );
    // THE TRACE of the call has them as the action's error
    let errors: Vec<Option<String>> = root
        .inner_traces
        .iter()
        .filter_map(|inner| match &inner.inner {
            psibase::InnerTraceEnum::ActionTrace(trace) => Some(trace.error_text()),
            _ => None,
        })
        .collect();
    assert_eq!(errors, [Some(String::from_utf8(said(4096)).unwrap())]);

    // AN ANSWERED ABORT THAT IS LONGER THAN THE ROOM GIVEN IT stays the
    // service's result as the value of any call does: 17 bytes into room
    // for 8, and `getResult` has the rest.
    let script = asks(o(), aborts, 17, 8).op(1).word(16).word(8).done();
    let trace = chain.run(script);
    assert_eq!(trace.error_text(), None);
    let output = &trace.action_traces[0].raw_retval;
    assert_eq!(call_answer(output, 0, 8), (-18, said(8)));
    assert_eq!(call_answer(output, 16, 16), (17, given(&said(17)[8..], 16)));

    // EVERY ABORT IS KEPT SO, not only one that is an answer: the
    // service's own abort of 4,097 bytes ends its run with the first 4,096
    // as the error, and it is the service's abort still.
    let trace = chain.run(o().op(4).bytes(&said(4097)).done());
    assert_eq!(
        trace.error_text(),
        Some(String::from_utf8(said(4096)).unwrap())
    );
    assert_eq!(chain.last_cause, Some(0));
}

/// Test 14 of 3.5. A HASH AND AN ACCOUNT ARE COUNTED APART (doc/consensus/
/// claims-build.md, H.5, "The counts"). The count of a group is of the
/// services it entered by their names and of the codes run for it by
/// their hashes; an account named by the number a hash begins with is not
/// that code, an account that holds the code is not the code asked by its
/// hash, and neither stands for the other in the count.
#[test]
fn a_hash_and_an_account_are_counted_apart() {
    const TWO: &str = "service limit exceeded: at most 2 services in one transaction";
    const THREE: &str = "service limit exceeded: at most 3 services in one transaction";
    let (mut chain, [x, _, _], idle) = counting_chain("verify-call-count-apart");
    // An account whose name is the number the hash of `x` begins with. It
    // does nothing when called; `x`, asked by its hash, returns `true`.
    let same = AccountNumber::new(u64::from_le_bytes(x[..8].try_into().unwrap()));
    let idle_code = psibase::CodeByHashRow::of_module(&wat::parse_str(IDLE_WAT).unwrap(), 0, 0);
    give_code(&mut chain, &[same], &idle_code);
    // An account that holds the code of `x`
    let holds_x: AccountNumber = "holds-x".parse().unwrap();
    let code_of_x = psibase::CodeByHashRow::of_module(
        &checker("(call $setRetval (i32.const 0) (i32.const 1))"),
        0,
        0,
    );
    assert_eq!(code_of_x.codeHash, x);
    give_code(&mut chain, &[holds_x], &code_of_x);
    let o = Ops::new;
    let (enters, asks, run) = (enters_each, asks_code, run_counted);
    // The two are told apart by what they answer: the account nothing,
    // the code `01`
    let trace = chain.run(asks(enters(o(), &[same]), x).done());
    assert_eq!(trace.error_text(), None);
    let output = &trace.action_traces[0].raw_retval;
    assert_eq!(call_answer(output, 0, 8), (0, vec![0xEE; 8]));
    assert_eq!(
        call_answer(output, 16, 8),
        (1, [vec![1], vec![0xEE; 7]].concat())
    );

    // WITH ROOM FOR TWO the service that runs is the first. It enters the
    // account: no room is left for the code, in either order.
    put_services_limit(&mut chain, 2);
    assert_eq!(run(&mut chain, enters(o(), &[same, same])), None);
    assert_eq!(run(&mut chain, asks(asks(o(), x), x)), None);
    assert_eq!(
        run(&mut chain, asks(enters(o(), &[same]), x)).as_deref(),
        Some(TWO)
    );
    assert_eq!(
        run(&mut chain, enters(asks(o(), x), &[same])).as_deref(),
        Some(TWO)
    );
    // (the same of the account that holds the code which is asked)
    assert_eq!(run(&mut chain, enters(o(), &[holds_x, holds_x])), None);
    assert_eq!(
        run(&mut chain, asks(enters(o(), &[holds_x]), x)).as_deref(),
        Some(TWO)
    );
    assert_eq!(
        run(&mut chain, enters(asks(o(), x), &[holds_x])).as_deref(),
        Some(TWO)
    );
    // WITH ROOM FOR THREE both are taken, each is then free, and the room
    // is used up: a service the run has not entered is refused.
    put_services_limit(&mut chain, 3);
    let both = |ops: Ops| enters(asks(asks(enters(ops, &[same]), x), x), &[same]);
    assert_eq!(run(&mut chain, both(o())), None);
    assert_eq!(
        run(&mut chain, enters(both(o()), &idle[..1])).as_deref(),
        Some(THREE)
    );
    let both = |ops: Ops| enters(asks(asks(enters(ops, &[holds_x]), x), x), &[holds_x]);
    assert_eq!(run(&mut chain, both(o())), None);
    assert_eq!(
        run(&mut chain, enters(both(o()), &idle[..1])).as_deref(),
        Some(THREE)
    );
}

/// Far more gas than any run of these tests uses.
const AMPLE_GAS: u64 = 1 << 40;

/// A run of the code of a transaction's claim is counted, whoever makes it
/// (4.4): a context of these tests that is in that mode is given ample
/// gas, and the node draws nothing for a code or a page from it.
fn count_by_hash(tc: &TransactionContext) {
    if tc.db_mode.get().verify_by_hash() {
        tc.count_claim(AMPLE_GAS, ClaimDraws::NOTHING);
    }
}

/// The budget the transaction of one claim states in these tests where
/// the budget is not what is tested: room for 100,000,000 units beyond
/// the claim's setup, under the default pair.
fn one_claim_budget() -> u16 {
    psibase::claim_gas::budget(psibase::claim_gas::DEFAULT_PAIR, &[100_000_000]).unwrap()
}

/// What a call to the node costs a counted run, before the call is looked
/// at (doc/consensus/claims-build.md, 4.1, "The node's calls"). The
/// number is the rule: these tests do not read it from the node.
const NODE_CALL: u64 = 500;
/// What the engine counts for the operators of these tests that weigh
/// more than 1 (4.1, "THE WEIGHTS"): `call`, of the node or of a function
/// of the module alike; `if`; `br_if`; a load. The numbers are the rule:
/// these tests do not read them from the engine.
const CALL: u64 = 64;
const IF: u64 = 8;
const BR_IF: u64 = 4;
const LOAD: u64 = 16;
/// How a checker of these tests accepts: `setRetval` with the one byte
/// 01. Its two constants and its `call`; the node's call, and the byte.
const ACCEPTS: u64 = 2 + CALL + NODE_CALL + 1;
/// What `(drop (memory.grow (i32.const n)))` counts, granted or refused:
/// the constant, `memory.grow` at its weight of 32, and `drop`.
const A_GROW: u64 = 1 + 32 + 1;
/// What the operators of [`call_and_drop`] count: eight arguments, `call`,
/// `drop`.
const CALLS: u64 = 8 + CALL + 1;

/// ONE RUN OF THE CODE OF THIS HASH, AS A CLAIM'S CODE IS RUN (the mode of
/// a transaction's claim, a context of its own), handed `args`, given
/// `gas`, the node drawing by `draws`: what it failed with, what the node
/// kept of the run (`None`: it is over what it was given), and the gas
/// left.
fn claim_run_of(
    chain: &Chain,
    code: psibase::Checksum256,
    args: &[u8],
    gas: u64,
    draws: ClaimDraws,
) -> (Result<(), String>, Option<psibase::claim_gas::Run>, u64) {
    let (outcome, run, left, _) = claim_run_held(chain, code, args, gas, draws);
    (outcome, run, left)
}

/// [`claim_run_of`], and how many pages of memory the instances of the
/// run held when it ended, whether or not it was over: the pages they
/// were made with and the pages the node found them grown by.
fn claim_run_held(
    chain: &Chain,
    code: psibase::Checksum256,
    args: &[u8],
    gas: u64,
    draws: ClaimDraws,
) -> (
    Result<(), String>,
    Option<psibase::claim_gas::Run>,
    u64,
    u64,
) {
    let bc = chain.block();
    let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), DbMode::verify());
    let _session = bc.db.start_write(chain.writer.clone()).unwrap();
    tc.count_claim(gas, draws);
    let result = tc.exec_non_trx_action(
        0,
        psibase::action_by_hash(&code, MethodNumber::from("verifySys"), args),
    );
    if result.is_err() {
        tc.set_failed();
    }
    (
        result.map_err(|e| e.what()),
        tc.claim_run(),
        tc.fuel.get().expect("gas is counted"),
        tc.claim_pages.get(),
    )
}

/// [`claim_run_of`] with no arguments and nothing drawn for a code or a
/// page: what the run failed with, and the gas left.
fn counted_outcome(
    chain: &Chain,
    code: psibase::Checksum256,
    gas: u64,
) -> (Result<(), String>, u64) {
    let (outcome, _, left) = claim_run_of(chain, code, &[], gas, ClaimDraws::NOTHING);
    (outcome, left)
}

/// [`counted_outcome`]: whether the run ended, and the gas left.
fn counted_run(chain: &Chain, code: psibase::Checksum256, gas: u64) -> (bool, u64) {
    let (outcome, left) = counted_outcome(chain, code, gas);
    (outcome.is_ok(), left)
}

/// What a run uses, given far more than it needs: the engine's count and
/// what the node takes for its calls.
fn counted(chain: &Chain, code: psibase::Checksum256) -> u64 {
    counted_handed(chain, code, &[])
}

/// [`counted`], of a run that is handed these arguments.
fn counted_handed(chain: &Chain, code: psibase::Checksum256, args: &[u8]) -> u64 {
    let (outcome, _, left) = claim_run_of(chain, code, args, AMPLE_GAS, ClaimDraws::NOTHING);
    assert_eq!(outcome, Ok(()));
    AMPLE_GAS - left
}

/// Stores a checker ([`checker_with`]) as code the chain runs: its hash.
/// Its `called` is `body` and then the three operators by which it accepts
/// (`i32.const`, `i32.const`, the call of `setRetval` with the byte 01).
fn stored_checker(chain: &mut Chain, items: &str, body: &str) -> psibase::Checksum256 {
    let body = format!("{body} (call $setRetval (i32.const 0) (i32.const 1))");
    hash_of(&store_code(chain, &checker_with(items, &body), 0))
}

/// A function body of `n` operators and nothing else.
fn nops(n: usize) -> String {
    "nop ".repeat(n)
}

/// `call` by verify code of the code whose hash the caller's memory holds
/// at `hash_at` (an expression: [`AT_2048`] beside [`hash_at_2048`], or
/// where the caller's own arguments are), with this method and no
/// arguments, the answer dropped: ten operators (eight arguments, `call`,
/// `drop`).
fn call_and_drop(hash_at: &str, method: &str) -> String {
    format!(
        "(drop (call $call (i64.const 0) (i64.const 0) {method} {hash_at} (i32.const 32) \
         (i64.const 0) (i32.const 512) (i32.const 16)))"
    )
}

/// Where a module holds the hash [`hash_at_2048`] gave it.
const AT_2048: &str = "(i32.const 2048)";
/// Where a checker of these tests ([`checker_with`]) finds what it was
/// handed: the fourth of the five words `called` is entered with.
const AT_ARGUMENTS: &str = "(local.get 3)";
/// What the node takes of a counted run for the 32 bytes of a hash that
/// a `call` by hash hands it (4.1, "The node's calls": 1 for each byte
/// copied).
const HASH_BYTES: u64 = 32;
/// What a code of these tests counts where it is handed arguments: its
/// `psibase_alloc` runs, the function and its one operator.
const HANDED: u64 = 2;

/// Stores a checker that calls the code of this hash `times` times, with
/// its own method and no arguments ([`call_and_drop`]), and then accepts:
/// its hash.
fn stored_caller(
    chain: &mut Chain,
    callee: psibase::Checksum256,
    times: usize,
) -> psibase::Checksum256 {
    let body = vec![call_and_drop(AT_2048, "(local.get $method)"); times].join(" ");
    stored_checker(chain, &hash_at_2048(&callee), &body)
}

/// EVERYTHING A CLAIM'S CODE ITSELF RUNS IS COUNTED, FROM ITS FIRST
/// OPERATOR (doc/consensus/claims-build.md, 4.4, "The order of calls").
/// The gas is given after the instance is made and before anything of the
/// module runs: the function its start section names, its export `start`,
/// then `called`. So what the code does while it starts is the run's, and
/// code that never ends stops when the gas is used, wherever it loops.
/// What is done to make the instance (an active data segment: every
/// module here has one) is in no count.
///
/// The counts are by hand: one for each operator but those that weigh
/// more ([`CALL`]), one for each function of the module that begins to
/// run. Every `called` here is 3 with two `nop`, the function and the
/// two, and then it accepts ([`ACCEPTS`]: two constants, the `call` at
/// its weight, and what a call to the node costs; 4.1, "The node's
/// calls").
#[test]
fn what_a_claims_code_runs_while_it_starts_is_counted() {
    let mut chain = Chain::new("claim-gas-start");
    chain.set_privileged(true);
    let mut stored = |items: &str, body: &str| stored_checker(&mut chain, items, body);
    let section = format!("(func $begin {}) (start $begin)", nops(4));
    let export = format!(r#"(func (export "start") (param i64) {})"#, nops(3));
    let plain = stored("", &nops(2));
    let with_export = stored(&export, &nops(2));
    let with_section = stored(&section, &nops(2));
    let with_both = stored(&format!("{section} {export}"), &nops(2));
    const FOR_EVER: &str = "(loop $again (br $again))";
    let export_for_ever = stored(
        &format!(r#"(func (export "start") (param i64) {FOR_EVER})"#),
        &nops(2),
    );
    let section_for_ever = stored(
        &format!("(func $begin {FOR_EVER}) (start $begin)"),
        &nops(2),
    );
    let called_for_ever = stored("", FOR_EVER);

    // `called` alone
    assert_eq!(counted(&chain, plain), 3 + ACCEPTS);
    // The export `start` before it: the function, and its three
    assert_eq!(counted(&chain, with_export), 4 + 3 + ACCEPTS);
    // The function of the start section before it: the function, its four
    assert_eq!(counted(&chain, with_section), 5 + 3 + ACCEPTS);
    // Both, the start section's first
    assert_eq!(counted(&chain, with_both), 5 + 4 + 3 + ACCEPTS);

    // A limit is held as for any run (4.4): given one more than the limit,
    // over is nothing left. What `with_both` uses, 12 and its accept, to
    // the unit. (Given one under that, it ends, with nothing left: over.)
    let uses = 12 + ACCEPTS;
    assert_eq!(counted_run(&chain, with_both, uses + 1), (true, 1));
    assert_eq!(counted_run(&chain, with_both, uses), (true, 0));
    // (the last four: the gas ends in the `call` of the accept, the 12 and
    // the two constants before it; and in the call to the node, at its 500
    // and at its byte)
    let operators = 12 + 2 + CALL;
    for limit in [
        0,
        4,
        5,
        8,
        9,
        10,
        13,
        14,
        15,
        operators - 1,
        operators,
        operators + NODE_CALL - 1,
    ] {
        let (ended, left) = counted_run(&chain, with_both, limit + 1);
        assert_eq!((ended, left), (false, 0), "a limit of {limit}");
    }

    // CODE THAT NEVER ENDS: it stops with nothing left, whatever it is
    // given and wherever it loops
    for (name, code) in [
        ("the export start", export_for_ever),
        ("the start section's function", section_for_ever),
        ("called", called_for_ever),
    ] {
        for gas in [1, 2, 1000, 1_000_000] {
            assert_eq!(
                counted_run(&chain, code, gas),
                (false, 0),
                "{name}, given {gas}"
            );
        }
    }
}

/// WHAT THE CODE A CLAIM'S CODE CALLS RUNS IS THE SAME RUN'S: the gas goes
/// with the call and comes back with what is left (4.4, "The order of
/// calls"). One count for the whole check, across every code it enters: a
/// callee is given no gas of its own, what it uses while it starts and in
/// `called` is counted, and a callee that never ends stops the whole run
/// with nothing left.
///
/// What a call to the node costs besides its operator (4.1) is in every
/// count: in [`ACCEPTS`] for each code that accepts, and for each `call`
/// here the 500, the 32 bytes of the callee's hash and the one byte of
/// its answer. The operator itself is [`CALL`], as the `call` of any
/// function is.
#[test]
fn what_a_callee_runs_is_counted_in_the_callers_run() {
    let mut chain = Chain::new("claim-gas-callee");
    chain.set_privileged(true);
    let calls = stored_caller;
    let export = format!(r#"(func (export "start") (param i64) {})"#, nops(3));
    let section = format!("(func $begin {}) (start $begin)", nops(4));
    const FOR_EVER: &str = "(loop $again (br $again))";

    // What the node takes for a `call` by hash with no arguments that is
    // answered one byte (the callee's 01)
    const ANSWERED: u64 = NODE_CALL + HASH_BYTES + 1;
    // A callee by itself: its export `start` (4), `called` (3), its accept
    let callee = stored_checker(&mut chain, &export, &nops(2));
    assert_eq!(counted(&chain, callee), 4 + 3 + ACCEPTS);
    // Called once: the caller's function, the operators of the call, what
    // the node takes for it, and its accept; and the callee's seven and
    // its accept
    let once = calls(&mut chain, callee, 1);
    let once_uses = 1 + CALLS + ANSWERED + ACCEPTS + 7 + ACCEPTS;
    assert_eq!(counted(&chain, once), once_uses);
    // Called twice: the callee has one instance for the whole check, so
    // its `start` runs once
    let twice = calls(&mut chain, callee, 2);
    assert_eq!(
        counted(&chain, twice),
        1 + 2 * (CALLS + ANSWERED) + ACCEPTS + 4 + 2 * (3 + ACCEPTS)
    );
    // A callee with a start section (5), then `called` (3) and its accept
    let with_section = stored_checker(&mut chain, &section, &nops(2));
    let calls_section = calls(&mut chain, with_section, 1);
    assert_eq!(
        counted(&chain, calls_section),
        1 + CALLS + ANSWERED + ACCEPTS + 8 + ACCEPTS
    );
    // Through two codes: each caller's function, call and accept, and the
    // last callee's seven and its accept
    let through = calls(&mut chain, once, 1);
    assert_eq!(
        counted(&chain, through),
        2 * (1 + CALLS + ANSWERED + ACCEPTS) + 7 + ACCEPTS
    );
    // A code that calls itself, by the hash it is handed as its arguments
    // (code cannot know its own hash: claims-build.md, H.5): the same
    // instance is entered again. The first entry: the function, four
    // operators that look at the method (three and the `if`), those of
    // the call, its accept. The second: the function, the four, and `nop
    // nop return`: it returns nothing, so its caller's `call` is answered
    // no byte.
    let own = stored_checker(
        &mut chain,
        "",
        &format!(
            "(if (i64.eq (local.get $method) (i64.const 1)) (then nop nop (return))) {}",
            call_and_drop(AT_ARGUMENTS, "(i64.const 1)")
        ),
    );
    assert_eq!(
        counted_handed(&chain, own, &own[..]),
        HANDED + 2 * (1 + 3 + IF) + CALLS + NODE_CALL + HASH_BYTES + ACCEPTS + 3
    );

    // THE LIMIT IS OF THE WHOLE RUN: of what `once` uses the callee uses
    // its seven and its accept, in the middle. Given one more than a limit
    // under the whole it is over (nothing left), wherever the gas ran out:
    // in the caller, in the call to the node, in the callee, in the
    // callee's call, and after it in the caller again; given one more
    // than the whole it is not. (`entered`: what the run has used where
    // the callee begins, the caller's function, its eight arguments, the
    // `call`, the node's 500 and the 32 bytes of the hash.)
    assert_eq!(counted_run(&chain, once, once_uses + 1), (true, 1));
    let entered = 1 + 8 + CALL + NODE_CALL + HASH_BYTES;
    for limit in [
        9,
        10,
        9 + CALL,
        entered - 1,
        entered + 5,
        entered + 7 + 2 + CALL + 7,
        entered + 7 + ACCEPTS + 1,
        once_uses - ACCEPTS,
        once_uses - 2,
    ] {
        let (ended, left) = counted_run(&chain, once, limit + 1);
        assert_eq!((ended, left), (false, 0), "a limit of {limit}");
    }

    // A CALLEE THAT NEVER ENDS stops the whole run, with nothing left:
    // in its export `start`, in its start section's function, in `called`
    for (name, items, body) in [
        (
            "the export start",
            format!(r#"(func (export "start") (param i64) {FOR_EVER})"#),
            nops(2),
        ),
        (
            "the start section's function",
            format!("(func $begin {FOR_EVER}) (start $begin)"),
            nops(2),
        ),
        ("called", String::new(), FOR_EVER.to_string()),
    ] {
        let endless = stored_checker(&mut chain, &items, &body);
        let calls_it = calls(&mut chain, endless, 1);
        for gas in [15, 1000, 1_000_000] {
            assert_eq!(
                counted_run(&chain, calls_it, gas),
                (false, 0),
                "a callee that loops in {name}, given {gas}"
            );
        }
    }
}

/// A RUN ON THE ENGINES THAT COUNT A CLAIM'S GAS HAS NO GAS UNLESS IT WAS
/// GIVEN SOME (4.4, "The order of calls"). Nothing but a claim's metered
/// run may use those engines; a run on them that states no amount is not
/// run on whatever the engine or an earlier run left in the store: it
/// ends at once, a new instance and one that ran before alike.
#[test]
fn a_run_on_the_claim_engines_that_is_given_no_gas_has_none() {
    let mut chain = Chain::new("claim-gas-none-given");
    chain.set_privileged(true);
    let plain = stored_checker(&mut chain, "", &nops(2));
    let counting = Rc::new(SystemContext::new(
        chain.system_context.shared_database.clone(),
        WasmCache::for_claims(16, None).unwrap(),
    ));
    let bc = BlockContext::new(
        &counting,
        chain.revision.clone(),
        chain.writer.clone(),
        true,
    )
    .unwrap();
    bc.start(None, AccountNumber::default(), 0, 0).unwrap();
    let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), DbMode::verify());
    let _session = bc.db.start_write(chain.writer.clone()).unwrap();
    let action = || psibase::action_by_hash(&plain, MethodNumber::from("verifySys"), &[]);
    // No amount stated: the run ends before the code's first operator.
    assert_eq!(tc.fuel.get(), None);
    let no_gas = tc.exec_non_trx_action(0, action()).map_err(|e| e.what());
    println!("given no gas: {no_gas:?}");
    assert!(no_gas.is_err());
    drop(tc);
    // Given what it uses and ten more, it runs and leaves the ten...
    let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), DbMode::verify());
    tc.fuel.set(Some(3 + ACCEPTS + 10));
    assert_eq!(
        tc.exec_non_trx_action(0, action()).map_err(|e| e.what()),
        Ok(())
    );
    assert_eq!(tc.fuel.get(), Some(10));
    // ...and a second run on the instance it made (the same 3 and its
    // accept: this code has no `start`) leaves what it does not use...
    assert_eq!(
        tc.exec_again(3 + ACCEPTS + 10, action())
            .map_err(|e| e.what()),
        Ok(())
    );
    assert_eq!(tc.fuel.get(), Some(10));
    // ...none of which is there for a run on that instance that states no
    // amount.
    tc.fuel.set(None);
    assert_eq!(
        tc.exec_non_trx_action(0, action()).map_err(|e| e.what()),
        no_gas
    );
}

// ── Step 4: what the node draws from a counted run, and the budget of a
// transaction's proofs (doc/consensus/claims-build.md, 4.1 to 4.5) ──────────

/// The node's refusal of a run that used more than it was given.
const OVER: &str = "a run is over the budget";

/// Stores a module as code the chain runs: its hash.
fn stored(chain: &mut Chain, module: &[u8]) -> psibase::Checksum256 {
    hash_of(&store_code(chain, module, 0))
}

/// What the run of a counted claim's code kept, given far more than it
/// needs: it is accepted.
fn kept(chain: &Chain, code: psibase::Checksum256, draws: ClaimDraws) -> psibase::claim_gas::Run {
    let (outcome, run, _) = claim_run_of(chain, code, &[], AMPLE_GAS, draws);
    assert_eq!(outcome, Ok(()));
    run.expect("not over")
}

/// A CLAIM'S CODE PAYS FOR ITS CALLS TO THE NODE (4.1, "The node's
/// calls"): 500 for each call, taken before the call is looked at, and 1
/// for each byte the node copies out of or into the caller's memory; 20
/// for each byte `sha256` hashes; nothing for an abort. A call the node
/// refuses costs its 500 and no more. The counts are by hand: every
/// `called` here is the function (1), its body, and its accept
/// ([`ACCEPTS`]); in a body a `call` is [`CALL`] and any other operator 1.
#[test]
fn a_claims_code_pays_for_its_calls_to_the_node() {
    let mut chain = Chain::new("claim-gas-node-calls");
    chain.set_privileged(true);
    const FRAME: u64 = 1 + ACCEPTS;
    fn uses(chain: &mut Chain, body: &str) -> u64 {
        uses_with(chain, "", body)
    }
    fn uses_with(chain: &mut Chain, items: &str, body: &str) -> u64 {
        let code = stored_checker(chain, items, body);
        counted(chain, code)
    }
    assert_eq!(uses(&mut chain, ""), FRAME);

    // `setRetval`: the bytes given (two constants and the call)
    assert_eq!(
        uses(&mut chain, "(call $setRetval (i32.const 8) (i32.const 0))"),
        FRAME + 2 + CALL + NODE_CALL
    );
    assert_eq!(
        uses(
            &mut chain,
            "(call $setRetval (i32.const 8) (i32.const 300))"
        ),
        FRAME + 2 + CALL + NODE_CALL + 300
    );
    // `sha256`: 20 for each byte hashed, nothing for the 32 bytes written
    // (three constants and the call)
    assert_eq!(
        uses(
            &mut chain,
            "(call $sha256 (i32.const 0) (i32.const 0) (i32.const 2000))"
        ),
        FRAME + 3 + CALL + NODE_CALL
    );
    assert_eq!(
        uses(
            &mut chain,
            "(call $sha256 (i32.const 0) (i32.const 100) (i32.const 2000))"
        ),
        FRAME + 3 + CALL + NODE_CALL + 20 * 100
    );
    // `importHandles`: the bytes written to the caller, which are the
    // empty list, packed (two constants, the call, the drop).
    // `exportHandles`: the bytes of the list given (here the list the node
    // has just written there; two constants and the call).
    let none = psio::to_pssz(&Vec::<u32>::new()).len() as u64;
    assert_eq!(
        uses(
            &mut chain,
            "(drop (call $importHandles (i32.const 3000) (i32.const 64)))"
        ),
        FRAME + 3 + CALL + NODE_CALL + none
    );
    assert_eq!(
        uses(
            &mut chain,
            &format!(
                "(drop (call $importHandles (i32.const 3000) (i32.const 64))) \
                 (call $exportHandles (i32.const 3000) (i32.const {none}))"
            )
        ),
        FRAME + (3 + CALL) + (2 + CALL) + 2 * NODE_CALL + 2 * none
    );

    // `call`: the bytes of the action's data given (the 32 of the
    // callee's hash and the arguments after them), then the bytes of the
    // answer written to the caller. This callee returns 300 bytes. It is
    // handed 40 bytes of arguments, for which its `psibase_alloc` runs
    // (the function and its one operator); its own count is that, its
    // function, two constants and the `call`, and the node's call with
    // its 300 bytes.
    let long = stored(
        &mut chain,
        &checker("(call $setRetval (i32.const 8) (i32.const 300))"),
    );
    let callee_uses = 2 + 1 + (2 + CALL) + NODE_CALL + 300;
    let holds_long = hash_at_2048(&long);
    let asks = "(drop (call $call (i64.const 0) (i64.const 0) (local.get $method) \
         (i32.const 2048) (i32.const 72) (i64.const 0) (i32.const 512) (i32.const 16)))";
    // (ten operators, as those of `call_and_drop`; of the answer 16 bytes
    // are written: the size of the destination)
    let call_uses = CALLS + NODE_CALL + HASH_BYTES + 40 + callee_uses + 16;
    assert_eq!(uses_with(&mut chain, &holds_long, asks), FRAME + call_uses);
    // `getResult`: the bytes written to the caller (three constants, the
    // call, the drop). 100 of the 300; and from the 250th on, the 50 that
    // are left.
    assert_eq!(
        uses_with(
            &mut chain,
            &holds_long,
            &format!(
                "{asks} (drop (call $getResult (i32.const 3000) (i32.const 100) (i32.const 0)))"
            )
        ),
        FRAME + call_uses + 4 + CALL + NODE_CALL + 100
    );
    assert_eq!(
        uses_with(
            &mut chain,
            &holds_long,
            &format!(
                "{asks} (drop (call $getResult (i32.const 3000) (i32.const 400) (i32.const 250)))"
            )
        ),
        FRAME + call_uses + 4 + CALL + NODE_CALL + 50
    );

    // THE TEXT OF A CALLEE'S ABORT IS AN ANSWER WRITTEN TO THE CALLER LIKE
    // ANY OTHER. This callee aborts with "no" (its function, two constants
    // and the call; the abort itself costs nothing), and its caller, told
    // the two bytes, aborts in its turn (two constants and the call).
    let aborts = stored(
        &mut chain,
        &checker("(call $abort (i32.const 2) (i32.const 2))"),
    );
    let told = stored(
        &mut chain,
        &checker_with(
            &hash_at_2048(&aborts),
            &format!(
                "{} (call $abort (i32.const 2) (i32.const 2))",
                call_and_drop(AT_2048, "(local.get $method)")
            ),
        ),
    );
    let (outcome, run, _) = claim_run_of(&chain, told, &[], AMPLE_GAS, ClaimDraws::NOTHING);
    assert_eq!(outcome, Err("no".to_string()));
    assert_eq!(
        run.map(|run| run.counted),
        Some(1 + CALLS + NODE_CALL + HASH_BYTES + 2 + (3 + CALL) + (2 + CALL))
    );

    // AN ABORT COSTS NOTHING, not the 500 either
    let (outcome, run, _) = claim_run_of(&chain, aborts, &[], AMPLE_GAS, ClaimDraws::NOTHING);
    assert_eq!(
        (outcome, run.map(|run| run.counted)),
        (Err("no".to_string()), Some(3 + CALL))
    );

    // A CALL THE NODE REFUSES IS PAID ALL THE SAME, and nothing more is
    // paid for it: `kvOpen`, also with a prefix it names (four constants
    // and the call; the `drop` is not reached).
    for prefix in [0, 16] {
        let opens = stored(
            &mut chain,
            &checker(&format!(
                "(drop (call $kvOpen (i32.const 0) (i32.const 0) (i32.const {prefix}) \
                 (i32.const 1)))"
            )),
        );
        let (outcome, run, _) = claim_run_of(&chain, opens, &[], AMPLE_GAS, ClaimDraws::NOTHING);
        assert_eq!(outcome, Err("service may not open databases".to_string()));
        assert_eq!(
            run.map(|run| run.counted),
            Some(1 + 4 + CALL + NODE_CALL),
            "a prefix of {prefix}"
        );
    }

    // A CALL THE RUN CANNOT PAY FOR is refused as a run over its budget:
    // before the call is looked at where it is the 500 it cannot pay, and
    // before the bytes are copied where it is they. This code returns 300
    // bytes and then accepts: its function, two constants and the `call`
    // (`first`), the call's 500, its 300, and the accept.
    let returns = stored_checker(
        &mut chain,
        "",
        "(call $setRetval (i32.const 8) (i32.const 300))",
    );
    let first = 1 + 2 + CALL;
    let whole = FRAME + 2 + CALL + NODE_CALL + 300;
    assert_eq!(counted_outcome(&chain, returns, whole + 1), (Ok(()), 1));
    for given in [
        first,
        first + NODE_CALL - 1,
        first + NODE_CALL,
        first + NODE_CALL + 299,
        whole - ACCEPTS,
        whole - 1,
    ] {
        assert_eq!(
            counted_outcome(&chain, returns, given),
            (Err(OVER.to_string()), 0),
            "given {given}"
        );
    }

    // `writeConsole` (a debug chain alone admits code that imports it):
    // the bytes given.
    let mut debug = Chain::with(
        "claim-gas-node-calls-debug",
        Some(true),
        CONFORMANCE_DEBUG_WASM,
    )
    .unwrap();
    debug.set_privileged(true);
    let says = stored(
        &mut debug,
        &wat::parse_str(
            r#"(module
  (import "env" "writeConsole" (func $console (param i32 i32)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $console (i32.const 0) (i32.const 40))
    (call $setRetval (i32.const 0) (i32.const 1))))"#,
        )
        .unwrap(),
    );
    assert_eq!(
        counted(&debug, says),
        1 + (2 + CALL) + NODE_CALL + 40 + ACCEPTS
    );
}

/// A CODE THE RUN CALLS DRAWS THE CHAIN'S `setup` THE FIRST TIME THE CHECK
/// ENTERS IT (4.1, "`setup`"): after the callee is found, before it is
/// loaded, from the gas of the run. A second call to it draws nothing, nor
/// does a call of a code to itself, nor the claim's own code (the
/// budget holds its setup before anything runs: 4.3, B2). Code the chain
/// does not hold draws nothing and is refused as 3.2 says. What the node
/// keeps of a run has the setups apart from the count, by their number.
#[test]
fn a_code_a_claims_code_calls_draws_its_setup_once() {
    use psibase::claim_gas::Run;
    let mut chain = Chain::new("claim-gas-callee-setup");
    chain.set_privileged(true);
    const ANSWERED: u64 = NODE_CALL + HASH_BYTES + 1;
    // (a page costs nothing here: the draws of this test are the setups)
    let draws = ClaimDraws {
        setup: 10_000,
        page: 0,
    };
    let callee = stored_checker(&mut chain, "", &nops(2));
    let once = stored_caller(&mut chain, callee, 1);
    let twice = stored_caller(&mut chain, callee, 2);
    let through = stored_caller(&mut chain, once, 1);
    // (it calls the hash it is handed as its arguments: its own)
    let own = stored_checker(
        &mut chain,
        "",
        &format!(
            "(if (i64.eq (local.get $method) (i64.const 1)) (then nop nop (return))) {}",
            call_and_drop(AT_ARGUMENTS, "(i64.const 1)")
        ),
    );
    // The claim's own code: none
    assert_eq!(
        kept(&chain, callee, draws),
        Run {
            counted: 3 + ACCEPTS,
            called: 0,
            pages: 1
        }
    );
    // One code called: one
    let once_counted = 1 + CALLS + ANSWERED + ACCEPTS + 3 + ACCEPTS;
    assert_eq!(
        kept(&chain, once, draws),
        Run {
            counted: once_counted,
            called: 1,
            pages: 2
        }
    );
    // A second call to it: nothing more
    assert_eq!(
        kept(&chain, twice, draws),
        Run {
            counted: 1 + 2 * (CALLS + ANSWERED) + ACCEPTS + 2 * (3 + ACCEPTS),
            called: 1,
            pages: 2
        }
    );
    // Two codes, one through the other: two
    assert_eq!(
        kept(&chain, through, draws),
        Run {
            counted: 2 * (1 + CALLS + ANSWERED + ACCEPTS) + 3 + ACCEPTS,
            called: 2,
            pages: 3
        }
    );
    // A call of a code to itself: none
    let (outcome, run, _) = claim_run_of(&chain, own, &own[..], AMPLE_GAS, draws);
    assert_eq!(outcome, Ok(()));
    assert_eq!(
        run,
        Some(Run {
            counted: HANDED + 2 * (1 + 3 + IF) + CALLS + NODE_CALL + HASH_BYTES + ACCEPTS + 3,
            called: 0,
            pages: 1
        })
    );

    // IT IS DRAWN FROM THE RUN'S GAS: what `once` uses is its count and
    // one setup, to the unit. Given exactly that, it ends with nothing
    // left, which is over.
    let whole = once_counted + draws.setup;
    let (outcome, run, left) = claim_run_of(&chain, once, &[], whole + 1, draws);
    assert_eq!(
        (outcome, run.map(|run| run.called), left),
        (Ok(()), Some(1), 1)
    );
    assert_eq!(claim_run_of(&chain, once, &[], whole, draws).1, None);
    // WHERE: after the caller's function, its eight arguments, the `call`,
    // the 500 of the node's call and the 32 bytes of the hash it hands. A
    // run that has one unit less than the setup there is over, by the
    // node's refusal.
    let before = 1 + 8 + CALL + NODE_CALL + HASH_BYTES;
    assert_eq!(
        claim_run_of(&chain, once, &[], before + draws.setup - 1, draws),
        (Err(OVER.to_string()), None, 0)
    );

    // CODE THE CHAIN DOES NOT HOLD DRAWS NOTHING and is refused as 3.2
    // says: also for a run that could not have paid a setup.
    let to_nothing = stored_caller(&mut chain, [9; 32].into(), 1);
    for gas in [AMPLE_GAS, before + 1] {
        let (outcome, run, _) = claim_run_of(&chain, to_nothing, &[], gas, draws);
        assert_eq!(
            outcome,
            Err("verify code calls code this chain does not hold".to_string())
        );
        assert_eq!(
            run.map(|run| (run.counted, run.called)),
            Some((before, 0)),
            "given {gas}"
        );
    }
}

/// A GROW A RUN CANNOT PAY FOR ENDS THE RUN AT THE GROW, WITH NOTHING
/// MAPPED (4.1, "Memory", "Where the node draws it"). The node keeps, for
/// every instance of a counted run, what the run had left when it last
/// set or charged the instance's gas, and the engine's limiter is asked
/// with it at each grow: a grow that does not cover ends the run there as
/// over its budget, and `memory.grow` never answers -1 for gas. The pages
/// an instance grew by are drawn at its next call to the node and when
/// its entry ends, so a code it calls is given what is left after them.
///
/// Under the default pair's draws: a setup of 1,000,000, a page of
/// 250,000. What is asserted is the refusal and THE PAGES THE INSTANCES
/// OF THE RUN HELD WHEN IT ENDED, read from their memories: the grow
/// that ended a run added none.
#[test]
fn a_grow_a_run_cannot_pay_ends_it_at_the_grow_with_nothing_mapped() {
    use psibase::claim_gas::{Run, DEFAULT_PAIR};
    let mut chain = Chain::new("claim-gas-grow-gate");
    chain.set_privileged(true);
    let draws = ClaimDraws::of(DEFAULT_PAIR);
    const PAGE: u64 = 250_000;
    const SETUP: u64 = 1_000_000;
    assert_eq!((draws.setup, draws.page), (SETUP, PAGE));
    const FRAME: u64 = 1 + ACCEPTS;
    const GROW: &str = "(drop (memory.grow (i32.const 2)))";
    const ANSWERED: u64 = NODE_CALL + HASH_BYTES + 1;
    const METHOD: &str = "(local.get $method)";
    let over = |pages: u64| (Err(OVER.to_string()), None, 0, pages);

    // ONE CODE, made with one page, that grows by two and accepts
    let grows = stored(&mut chain, &with_memory("1 4", "", GROW));
    let counted = FRAME + A_GROW;
    let held = |gas: u64| claim_run_held(&chain, grows, &[], gas, draws);
    // (all it needs and one more: accepted, three pages)
    assert_eq!(
        held(counted + 3 * PAGE + 1),
        (
            Ok(()),
            Some(Run {
                counted,
                called: 0,
                pages: 3
            }),
            1,
            3
        )
    );
    // ONE UNIT UNDER WHAT THE GROW NEEDS, when its entry begins (the page
    // it is made with is drawn before): the run ends at the grow, over
    // its budget, and its memory is the one page it was made with.
    assert_eq!(held(PAGE + 2 * PAGE - 1), over(1));
    // (with far less too)
    assert_eq!(held(PAGE + 100), over(1));
    // THE KNOWN GAP, PINNED AS IT IS AND NOT AS IT SHOULD BE (4.1, "At
    // the grow itself", "WHAT DOES NOT, OPEN"). What the node knows is
    // what the run had when its gas was last set: given exactly the two
    // pages when the entry begins, the run has 34 units less at the
    // grow (the function, the constant, the operator's 32) and the grow is
    // granted all the same. Three pages are mapped, and the run is over
    // at its next call to the node, where the two pages are drawn. With
    // an engine that hands its limiter the gas of the run this run ends
    // at the grow, and the figure here becomes ONE page.
    assert_eq!(held(PAGE + 2 * PAGE), over(3));

    // A GROW THE LIMITS FOR PROOFS REFUSE IS ASKED NO PRICE, however
    // little the run has: this code, made with one page and with no
    // maximum of its own, asks for 8 more (the limits allow 8 in all,
    // where a chain has written none). The grow answers -1 and the run
    // goes on: given its count, its one page and one unit more, it is
    // accepted with the one page.
    let beyond = stored(
        &mut chain,
        &with_memory("1", "", "(drop (memory.grow (i32.const 8)))"),
    );
    assert_eq!(
        claim_run_held(&chain, beyond, &[], counted + PAGE + 1, draws),
        (
            Ok(()),
            Some(Run {
                counted,
                called: 0,
                pages: 1
            }),
            1,
            1
        )
    );

    // A CODE THE RUN CALLS DRAWS FROM THE SAME RUN: this caller (one
    // page) calls the code above. Short of what it all needs by less
    // than the two pages cost, the callee is entered with less than its
    // grow needs: the run ends at the callee's grow, and the check holds
    // the two pages its instances were made with.
    let calls = stored_caller(&mut chain, grows, 1);
    let counted = 1 + CALLS + ANSWERED + ACCEPTS + FRAME + A_GROW;
    let whole = counted + SETUP + 4 * PAGE;
    let held = |gas: u64| claim_run_held(&chain, calls, &[], gas, draws);
    assert_eq!(
        held(whole + 1),
        (
            Ok(()),
            Some(Run {
                counted,
                called: 1,
                pages: 4
            }),
            1,
            4
        )
    );
    assert_eq!(held(whole - 100_000), over(2));

    // WHAT A CALLER GREW BY IS DRAWN BEFORE ITS CALLEE IS GIVEN THE GAS.
    // This caller grows by two pages itself, then calls the same code:
    // six pages in all. Short by more than one page's cost and less than
    // two, its own grow is granted; at its call the two pages are drawn,
    // and the callee is entered with less than its grow needs. The check
    // holds the caller's three pages and the one the callee was made
    // with, and not six.
    let grows_and_calls = stored(
        &mut chain,
        &with_memory(
            "1 4",
            &hash_at_2048(&grows),
            &format!("{GROW} {}", call_and_drop(AT_2048, METHOD)),
        ),
    );
    let counted = 1 + A_GROW + CALLS + ANSWERED + ACCEPTS + FRAME + A_GROW;
    let whole = counted + SETUP + 6 * PAGE;
    let held = |gas: u64| claim_run_held(&chain, grows_and_calls, &[], gas, draws);
    assert_eq!(
        held(whole + 1),
        (
            Ok(()),
            Some(Run {
                counted,
                called: 1,
                pages: 6
            }),
            1,
            6
        )
    );
    assert_eq!(held(whole - 300_000), over(4));
}

/// A module of these tests whose memory is `memory`: `items`, and a
/// `called` that is `body` and then accepts. At address 0 its memory holds
/// the bytes 01 00 and the text "no".
fn with_memory(memory: &str, items: &str, body: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (memory (export "memory") {memory})
  (data (i32.const 0) "\01\00no")
  {items}
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64) (param i32 i32)
    {body}
    (call $setRetval (i32.const 0) (i32.const 1))))"#
    ))
    .unwrap()
}

/// MEMORY IS PAID BY THE PAGE (4.1, "Memory"). For each 64 KiB page an
/// instance of a check holds, the node draws the chain's page from the
/// run: the pages its memory is made with before anything of it runs, the
/// pages it grows by when the entry that grew it ends. Every instance of
/// the check pays for its own; a second entry of an instance pays nothing
/// for the pages already paid. A run that cannot pay is over its budget.
///
/// The counts are by hand: the function (1), the body, and the accept
/// ([`ACCEPTS`]); a grow is three operators (the constant, `memory.grow`
/// at its weight of 32, `drop`: [`A_GROW`]) and costs nothing by its size
/// in the engine's count.
#[test]
fn the_memory_of_a_claims_code_is_paid_by_the_page() {
    use psibase::claim_gas::Run;
    let mut chain = Chain::new("claim-gas-pages");
    chain.set_privileged(true);
    let draws = ClaimDraws {
        setup: 400,
        page: 100,
    };
    const FRAME: u64 = 1 + ACCEPTS;
    const GROW: &str = "(drop (memory.grow (i32.const 2)))";

    // THE PAGES IT IS MADE WITH: one, and three
    let one = stored(&mut chain, &with_memory("1", "", ""));
    let three = stored(&mut chain, &with_memory("3", "", ""));
    assert_eq!(
        kept(&chain, one, draws),
        Run {
            counted: FRAME,
            called: 0,
            pages: 1
        }
    );
    assert_eq!(
        kept(&chain, three, draws),
        Run {
            counted: FRAME,
            called: 0,
            pages: 3
        }
    );
    // (from the run's gas, to the unit: its count and three pages)
    let whole = FRAME + 3 * draws.page;
    let (outcome, run, left) = claim_run_of(&chain, three, &[], whole + 1, draws);
    assert_eq!(
        (outcome, run.map(|run| run.pages), left),
        (Ok(()), Some(3), 1)
    );
    assert_eq!(claim_run_of(&chain, three, &[], whole, draws).1, None);

    // THEY ARE DRAWN BEFORE ANYTHING OF THE MODULE RUNS. The function the
    // start section of this one names aborts (its function, two constants
    // and the call: 3 and [`CALL`]). A run that cannot pay the three pages
    // is the node's refusal, and the abort is never reached; one that can
    // pay them and those is refused by the abort.
    let aborts_first = stored(
        &mut chain,
        &with_memory(
            "3",
            "(func $begin (call $abort (i32.const 2) (i32.const 2))) (start $begin)",
            "",
        ),
    );
    assert_eq!(
        claim_run_of(&chain, aborts_first, &[], 3 * draws.page - 1, draws),
        (Err(OVER.to_string()), None, 0)
    );
    let (outcome, run, left) = claim_run_of(
        &chain,
        aborts_first,
        &[],
        3 * draws.page + 3 + CALL + 1,
        draws,
    );
    assert_eq!(
        (outcome, run, left),
        (
            Err("no".to_string()),
            Some(Run {
                counted: 3 + CALL,
                called: 0,
                pages: 3
            }),
            1
        )
    );

    // THE PAGES IT GROWS BY: made with one, grown by two. In the count the
    // grow is its three operators (34); the two pages are drawn when the entry
    // ends.
    let grows = stored(&mut chain, &with_memory("1 4", "", GROW));
    let grows_counted = FRAME + A_GROW;
    assert_eq!(
        kept(&chain, grows, draws),
        Run {
            counted: grows_counted,
            called: 0,
            pages: 3
        }
    );
    // A RUN THAT GROWS AND CAN PAY THE COUNT BUT NOT THE PAGES IS REFUSED;
    // ONE UNIT MORE AND IT IS ACCEPTED. A limit is held by giving one more
    // than it (4.4): the run is over where nothing is left.
    let whole = grows_counted + 3 * draws.page;
    let under = |limit: u64| claim_run_of(&chain, grows, &[], limit + 1, draws);
    let (outcome, run, left) = under(whole);
    assert_eq!(
        (outcome, run, left),
        (
            Ok(()),
            Some(Run {
                counted: grows_counted,
                called: 0,
                pages: 3
            }),
            1
        )
    );
    // (one unit under: the pages are paid with the last unit, and nothing
    // is left)
    assert_eq!(under(whole - 1).1, None);
    // (the count and the page it was made with, and all but one unit of
    // the two it grew by: the code ran to its end, and the node refuses)
    assert_eq!(under(whole - 2), (Err(OVER.to_string()), None, 0));
    // (the count and the page it was made with, and no more)
    assert_eq!(
        under(grows_counted + draws.page),
        (Err(OVER.to_string()), None, 0)
    );
    // (grown in the function the start section names: paid the same)
    let grows_first = stored(
        &mut chain,
        &with_memory("1 4", &format!("(func $begin {GROW}) (start $begin)"), ""),
    );
    assert_eq!(
        kept(&chain, grows_first, draws),
        Run {
            counted: 1 + A_GROW + FRAME,
            called: 0,
            pages: 3
        }
    );
    // (a grow the memory's limit refuses adds no page)
    let refused = stored(
        &mut chain,
        &with_memory("1 2", "", "(drop (memory.grow (i32.const 2)))"),
    );
    assert_eq!(kept(&chain, refused, draws).pages, 1);

    // EVERY INSTANCE OF THE CHECK PAYS FOR ITS OWN: this code (one page)
    // calls a code of three pages.
    const ANSWERED: u64 = NODE_CALL + HASH_BYTES + 1;
    let calls_three = stored_caller(&mut chain, three, 1);
    assert_eq!(
        kept(&chain, calls_three, draws),
        Run {
            counted: 1 + CALLS + ANSWERED + ACCEPTS + FRAME,
            called: 1,
            pages: 4
        }
    );
    // (what it draws: its count, the callee's setup, and the four pages)
    let whole = 1 + CALLS + ANSWERED + ACCEPTS + FRAME + draws.setup + 4 * draws.page;
    let (outcome, _, left) = claim_run_of(&chain, calls_three, &[], whole + 1, draws);
    assert_eq!((outcome, left), (Ok(()), 1));
    assert_eq!(claim_run_of(&chain, calls_three, &[], whole, draws).1, None);

    // A SECOND ENTRY OF AN INSTANCE PAYS NOTHING FOR THE PAGES ALREADY
    // PAID, and pays for what it grows by. This callee is made with one
    // page and grows by one each time it is entered: called twice, it
    // holds three, and with the caller's one the check holds four.
    let grows_each = stored(
        &mut chain,
        &with_memory("1 4", "", "(drop (memory.grow (i32.const 1)))"),
    );
    let calls_twice = stored_caller(&mut chain, grows_each, 2);
    assert_eq!(
        kept(&chain, calls_twice, draws),
        Run {
            counted: 1 + 2 * (CALLS + ANSWERED) + ACCEPTS + 2 * (FRAME + A_GROW),
            called: 1,
            pages: 4
        }
    );
    // An instance entered again while its first entry waits (a code that
    // calls itself, by the hash it is handed as its arguments) pays for
    // what that entry grew by: the first entry is the function, four
    // operators that look at the method (three and the `if`), those of
    // the call and the accept; the second the function, the four, the
    // three operators of the grow (34) and `return`.
    let grows_inside = stored(
        &mut chain,
        &with_memory(
            "1 4",
            r#"(func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))"#,
            &format!(
                "(if (i64.eq (local.get $method) (i64.const 1)) \
                 (then (drop (memory.grow (i32.const 1))) (return))) {}",
                call_and_drop(AT_ARGUMENTS, "(i64.const 1)")
            ),
        ),
    );
    let (outcome, run, _) = claim_run_of(&chain, grows_inside, &grows_inside[..], AMPLE_GAS, draws);
    assert_eq!(outcome, Ok(()));
    assert_eq!(
        run,
        Some(Run {
            counted: HANDED
                + 2 * (1 + 3 + IF)
                + CALLS
                + NODE_CALL
                + HASH_BYTES
                + ACCEPTS
                + A_GROW
                + 1,
            called: 0,
            pages: 2
        })
    );

    // A PAGE IS A QUARTER OF THE SETUP, ROUNDED DOWN: under a setup of 3
    // it costs nothing, and the pages are counted all the same.
    let free = ClaimDraws::of(psibase::claim_gas::Pair {
        limit: 1 << 20,
        setup: 3,
    });
    assert_eq!(free, ClaimDraws { setup: 3, page: 0 });
    let (outcome, run, left) = claim_run_of(&chain, grows, &[], grows_counted + 1, free);
    assert_eq!(
        (outcome, run.map(|run| run.pages), left),
        (Ok(()), Some(3), 1)
    );
    // (and the default pair's page: 250,000)
    assert_eq!(
        ClaimDraws::of(psibase::claim_gas::DEFAULT_PAIR),
        ClaimDraws {
            setup: 1_000_000,
            page: 250_000
        }
    );
}

/// A CLAIM'S CODE THAT CALLS THE CODE ITS CLAIM'S DATA NAMES, for the test
/// below. The data is 56 bytes: the hash of the code to call (32), a
/// number to hand it (8), and the 16 bytes it must answer. The code is
/// handed the packed arguments of a check, in which the claim's data
/// begins at byte 84 (the test holds that place to the library's
/// packing); with data of 56 bytes and the empty proof they are 140 bytes.
/// It calls the code by its hash, giving the hash and the number as they
/// lie in the data, and accepts where the answer is 16 bytes and they are
/// the last 16 of the data. Otherwise it returns nothing. Its memory is
/// one page.
fn calls_the_code_its_data_names() -> Vec<u8> {
    wat::parse_str(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64)
    (param $args i32) (param $len i32)
    (local $data i32)
    (if (i32.ne (local.get $len) (i32.const 140)) (then (return)))
    (local.set $data (i32.add (local.get $args) (i32.const 84)))
    (if (i64.ne
          (call $call (i64.const 0) (i64.const 0) (local.get $method)
            (local.get $data) (i32.const 40) (i64.const 0) (i32.const 512) (i32.const 16))
          (i64.const 16))
      (then (return)))
    (if (i64.ne (i64.load (i32.const 512))
          (i64.load align=1 (i32.add (local.get $data) (i32.const 40))))
      (then (return)))
    (if (i64.ne (i64.load (i32.const 520))
          (i64.load align=1 (i32.add (local.get $data) (i32.const 48))))
      (then (return)))
    (call $setRetval (i32.const 0) (i32.const 1))))"#,
    )
    .unwrap()
}

/// THE CODE THAT CLAIM'S CODE IS MADE TO CALL: handed one `u64`,
/// it answers 16 bytes, the number plus 1 and the number times 3. `first`
/// is run before that. Its memory is two pages.
fn answers_16_bytes(first: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 2)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64) (param $args i32) (param $len i32)
    (local $n i64)
    {first}
    (local.set $n (i64.load align=1 (local.get $args)))
    (i64.store (i32.const 512) (i64.add (local.get $n) (i64.const 1)))
    (i64.store (i32.const 520) (i64.mul (local.get $n) (i64.const 3)))
    (call $setRetval (i32.const 512) (i32.const 16))))"#
    ))
    .unwrap()
}

/// A CLAIM'S CODE CALLS THE CODE ITS DATA NAMES, AND BOTH DRAW A SETUP
/// (doc/consensus/claims.md, section 6: verify code may call other verify
/// code by its hash, and "which hash it calls is its own matter: a
/// constant in its code, or part of the claim's data"; section 7 has what
/// a check costs). The claim's code here reads the hash of other stored
/// code out of its claim's data, calls that code, and accepts where it
/// answers the 16 bytes the data says
/// ([`calls_the_code_its_data_names`], [`answers_16_bytes`]).
///
/// * WHAT THE CHECK COSTS, AS ONE TOTAL, under the default pair (a setup
///   of 1,000,000, so a page of 250,000): the setup of the claim's code,
///   the setup of the code it calls, a page for each 64 KiB of the two
///   memories (one page and two), and the count of what the two ran. That
///   is 2,751,956. The count is made by hand from the table of section 7.
///   The claim's own setup is the budget's, before anything runs; the rest
///   is drawn from the run, and is held here to the unit. A transaction
///   that states the smallest budget which covers the total is accepted,
///   and one that states the next budget under it is refused.
/// * THE ANSWER DECIDES: the same claim with another answer in its data is
///   not accepted.
/// * A CALLED CODE MAY HOLD A FLOAT OPERATOR, as the claim's own code
///   may: it is run, and the claim is accepted where it answers as the
///   data says.
///
/// THE FAULT THIS FAILS FOR: a node that draws no setup for the code a
/// claim's code calls.
#[test]
fn a_claims_code_calls_the_code_its_data_names_and_both_draw_setup() {
    use psibase::claim_gas::{self, Run, DEFAULT_PAIR};
    const NOT_ACCEPTED: &str = "the claim's code did not accept the proof";
    let mut chain = Chain::new("claim-calls-named-code");
    chain.set_privileged(true);
    let caller = stored(&mut chain, &calls_the_code_its_data_names());
    let callee = stored(&mut chain, &answers_16_bytes(""));
    let with_a_float = stored(
        &mut chain,
        &answers_16_bytes("(drop (f64.sqrt (f64.const 4)))"),
    );
    // A claim's data: the hash of the code to call, the number to hand it,
    // and the 16 bytes it must answer
    const NUMBER: u64 = 0x0123_4567_89ab_cdef;
    let answer = [NUMBER.wrapping_add(1), NUMBER.wrapping_mul(3)];
    let data = |names: &psibase::Checksum256, answer: [u64; 2]| -> Vec<u8> {
        let mut data = names.to_vec();
        for word in [NUMBER, answer[0], answer[1]] {
            data.extend_from_slice(&word.to_le_bytes());
        }
        data
    };
    let good = data(&callee, answer);
    // WHAT THE CLAIM'S CODE IS HANDED: the packed arguments of a check.
    // Where the proof is empty, the claim's data is their bytes from 84 to
    // the end, which is where the claim's code reads it.
    let arguments = psio::to_pssz(&psibase::VerifyArgs {
        transactionHash: [0x5a; 32].into(),
        claim: Claim {
            verifier: caller,
            rawData: good.clone(),
        },
        proof: Vec::new(),
    });
    assert_eq!((arguments.len(), &arguments[84..]), (140, &good[..]));

    // THE COUNT, by hand (section 7: 1 for an operator, but 16 for a load
    // or a store, 64 for `call` and 8 for `if`; 1 for a function that
    // begins to run; 500 for a call to the node and 1 for each byte it
    // copies).
    // The claim's code: its `psibase_alloc` makes room for its arguments
    // ([`HANDED`]); its function; the test of their size (three operators
    // and the `if`); where the data begins (4); the call (its eight
    // arguments and `call`, the node's 500, the 40 bytes of the hash and
    // the number, and the 16 bytes of the answer); the test of the
    // answer's size (two operators and the `if`); the two comparisons
    // (each a constant and a load, three operators and a load, `i64.ne`
    // and the `if`); and its accept.
    let callers = HANDED
        + 1
        + (3 + IF)
        + 4
        + (8 + CALL + NODE_CALL + 40 + 16)
        + (2 + IF)
        + 2 * ((1 + LOAD) + (3 + LOAD) + 1 + IF)
        + ACCEPTS;
    // The code it calls: its `psibase_alloc` makes room for the number;
    // its function; reading the number (two operators and the load); two
    // stores (four operators and the store each); and its answer (two
    // constants, `call`, the node's 500 and the 16 bytes).
    let callees = HANDED + 1 + (2 + LOAD) + 2 * (4 + STORE) + (2 + CALL + NODE_CALL + 16);
    let counted = callers + callees;
    let kept = Run {
        counted,
        called: 1,
        pages: 3,
    };

    // WHAT THE RUN OF THE CLAIM'S CODE DRAWS, TO THE UNIT: the setup of the
    // code it calls, three pages, and the count. (The claim's own setup is
    // not the run's: the budget holds it before anything runs.)
    let draws = ClaimDraws::of(DEFAULT_PAIR);
    let run_draws = draws.setup + 3 * draws.page + counted;
    let (outcome, run, left) = claim_run_of(&chain, caller, &arguments, AMPLE_GAS, draws);
    println!(
        "a claim's code that calls the code its data names: its run drew {} ({run:?})",
        AMPLE_GAS - left
    );
    assert_eq!(
        (outcome, run, AMPLE_GAS - left),
        (Ok(()), Some(kept), run_draws)
    );

    // THE CHECK OF A TRANSACTION WITH THAT CLAIM costs, as one total, the
    // claim's own setup and what its run draws: 2,751,956. Where it states
    // the smallest budget that covers the total it is accepted, and the
    // check kept that same run. The next budget under that one states
    // 2,748,583, less than two setups and three pages alone: refused.
    let total = DEFAULT_PAIR.setup + run_draws;
    assert_eq!(total, 2_751_956);
    let slot = chain.head_slot();
    let check = |budget: u16, data: &[u8]| {
        let transaction = Transaction {
            tapos: psibase::Tapos {
                refBlockIndex: slot,
                claimBudget: budget,
                ..Default::default()
            },
            actions: vec![Action {
                sender: conf(),
                service: conf(),
                ..Default::default()
            }],
            claims: vec![Claim {
                verifier: caller,
                rawData: data.to_vec(),
            }],
        };
        chain.check_proofs(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&transaction).unwrap(),
            proofs: vec![Vec::new()],
            subjectiveData: None,
        })
    };
    let covers = claim_gas::smallest(DEFAULT_PAIR.limit, total).unwrap();
    let checked = check(covers, &good).expect("within its budget");
    assert_eq!(checked.runs, [kept]);
    assert_eq!(check(covers - 1, &good).err().as_deref(), Some(OVER));

    // THE ANSWER DECIDES: the same claim, with another answer in its data
    let ample = one_claim_budget();
    let other = data(&callee, [answer[0], answer[1] ^ 1]);
    assert_eq!(check(ample, &other).err().as_deref(), Some(NOT_ACCEPTED));

    // A CALLED CODE THAT HOLDS A FLOAT OPERATOR answers as the data says,
    // and the claim is accepted.
    let float = data(&with_a_float, answer);
    assert_eq!(check(ample, &float).err(), None);
}

/// What [`burner`] uses besides what its proof asks for, where it is
/// handed arguments and accepts: its `psibase_alloc` (2), its function
/// (1), reading the number (6 operators at 1 and the load), `block` and
/// `loop` (2), the test that ends the loop (3 operators at 1 and the
/// `br_if`), the last fill's operators (4 at 1 and the fill at 128), and
/// the accept.
const BURNER_FIXED: u64 = 2 + 1 + (6 + LOAD) + 1 + 1 + (3 + BR_IF) + (4 + 128) + ACCEPTS;
/// The same for one that aborts in place of accepting: its two constants
/// and its `call` are counted as those of the accept are, and the abort
/// costs nothing at the node, neither the 500 nor the byte.
const BURNER_ABORTS: u64 = BURNER_FIXED - (NODE_CALL + 1);

/// A CHECKER THAT USES WHAT ITS PROOF SAYS: the last 8 bytes of its
/// arguments (of a packed `VerifyArgs`, the last 8 bytes of the proof) are
/// a number `n`, and its run counts [`BURNER_FIXED`] and exactly `n` more
/// before it accepts (or aborts with "no": `accepts` false). A whole turn
/// of its loop is 32,768 units: 11 operators at 1, the `br_if` at 4, a
/// fill at 128 and its 32,625 bytes; what is left under a turn is one
/// fill of that many bytes. `grows`: it first grows its memory, made with
/// one page, by so many ([`A_GROW`] more).
fn burner_with(grows: u32, accepts: bool) -> Vec<u8> {
    let grow = if grows == 0 {
        String::new()
    } else {
        format!("(drop (memory.grow (i32.const {grows})))")
    };
    let ends = if accepts {
        "(call $setRetval (i32.const 0) (i32.const 1))"
    } else {
        "(call $abort (i32.const 2) (i32.const 2))"
    };
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (memory (export "memory") 1 8)
  (data (i32.const 0) "\01\00no")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64) (param $args i32) (param $len i32)
    (local $n i64)
    {grow}
    (local.set $n
      (i64.load align=1
        (i32.sub (i32.add (local.get $args) (local.get $len)) (i32.const 8))))
    (block $done
      (loop $more
        (br_if $done (i64.lt_u (local.get $n) (i64.const 32768)))
        (memory.fill (i32.const 4096) (i32.const 0) (i32.const 32625))
        (local.set $n (i64.sub (local.get $n) (i64.const 32768)))
        (br $more)))
    (memory.fill (i32.const 4096) (i32.const 0) (i32.wrap_i64 (local.get $n)))
    {ends}))"#
    ))
    .unwrap()
}

fn burner() -> Vec<u8> {
    burner_with(0, true)
}

/// The transaction of these claims (the hash of each claim's code, and
/// its proof), which names the block of `slot` and states `budget`. Its one
/// action holds `script` for a chain whose `transact` runs it
/// ([`Chain::running`]).
fn claims_trx(
    slot: u8,
    budget: u16,
    claims: &[(psibase::Checksum256, Vec<u8>)],
    script: Option<Vec<u8>>,
) -> SignedTransaction {
    let mut data = Vec::new();
    if let Some(script) = script {
        data.extend_from_slice(b"RUN!");
        data.extend_from_slice(&(script.len() as u32).to_le_bytes());
        data.extend_from_slice(&script);
    }
    let transaction = Transaction {
        tapos: psibase::Tapos {
            refBlockIndex: slot,
            claimBudget: budget,
            ..Default::default()
        },
        actions: vec![Action {
            sender: conf(),
            service: conf(),
            rawData: data,
            ..Default::default()
        }],
        claims: claims
            .iter()
            .map(|(code, _)| Claim {
                verifier: *code,
                rawData: b"a key".to_vec(),
            })
            .collect(),
    };
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: claims.iter().map(|(_, proof)| proof.clone()).collect(),
        subjectiveData: None,
    }
}

/// The claim of [`burner`]'s code whose run counts `counted`.
fn burns(code: psibase::Checksum256, counted: u64) -> (psibase::Checksum256, Vec<u8>) {
    (code, (counted - BURNER_FIXED).to_le_bytes().to_vec())
}

/// THE BURNER COUNTS WHAT IT SAYS, to the unit, whatever its proof asks
/// for: under a turn of its loop, a whole turn, many. (The tests of the
/// budget below stand on it.)
#[test]
fn the_checker_of_the_budget_tests_counts_what_its_proof_says() {
    let mut chain = Chain::new("claim-gas-burner");
    chain.set_privileged(true);
    let id = stored(&mut chain, &burner());
    let aborting = stored(&mut chain, &burner_with(0, false));
    let growing = stored(&mut chain, &burner_with(2, true));
    for more in [
        0u64,
        1,
        5,
        32_767,
        32_768,
        32_769,
        65_536,
        1_000_000,
        123_456_789,
    ] {
        let args = verify_args(id, &more.to_le_bytes());
        let (outcome, run, _) = claim_run_of(&chain, id, &args, AMPLE_GAS, ClaimDraws::NOTHING);
        assert_eq!(outcome, Ok(()), "{more}");
        assert_eq!(
            run,
            Some(psibase::claim_gas::Run {
                counted: BURNER_FIXED + more,
                called: 0,
                pages: 1
            }),
            "{more}"
        );
        let (outcome, run, _) =
            claim_run_of(&chain, aborting, &args, AMPLE_GAS, ClaimDraws::NOTHING);
        assert_eq!(outcome, Err("no".to_string()), "{more}");
        assert_eq!(
            run.map(|run| run.counted),
            Some(BURNER_ABORTS + more),
            "{more}"
        );
        let (outcome, run, _) =
            claim_run_of(&chain, growing, &args, AMPLE_GAS, ClaimDraws::NOTHING);
        assert_eq!(outcome, Ok(()), "{more}");
        assert_eq!(
            run,
            Some(psibase::claim_gas::Run {
                counted: BURNER_FIXED + A_GROW + more,
                called: 0,
                pages: 3
            }),
            "{more}"
        );
    }
    assert_eq!(BURNER_FIXED, 733);
}

/// A chain whose conformance service has the privilege, which holds the
/// code of [`burner`] and whose claim gas pair is `pair` (changed once, by
/// the service's put): the chain and the burner's hash.
fn chain_under(name: &str, pair: psibase::claim_gas::Pair) -> (Chain, psibase::Checksum256) {
    use psibase::claim_gas::{changed, DEFAULT_RECORD};
    let mut chain = Chain::new(name);
    chain.set_privileged(true);
    let id = stored(&mut chain, &burner());
    let error = put_claim_gas(&mut chain, |block| changed(&DEFAULT_RECORD, block, pair));
    assert_eq!(error, None, "the pair of this chain");
    (chain, id)
}

/// The same on a chain whose `transact` runs the script a transaction
/// holds ([`Chain::running`]).
fn running_chain_under(
    name: &str,
    pair: psibase::claim_gas::Pair,
) -> (Chain, psibase::Checksum256) {
    use psibase::claim_gas::{changed, DEFAULT_RECORD};
    let mut chain = Chain::running(name);
    let id = stored(&mut chain, &burner());
    let error = put_claim_gas(&mut chain, |block| changed(&DEFAULT_RECORD, block, pair));
    assert_eq!(error, None, "the pair of this chain");
    (chain, id)
}

/// THE BUDGET OF A TRANSACTION'S PROOFS, BY THE VECTOR FILE'S CASES
/// (`budget` of `claim-gas.json`, which the native node program written in
/// C++ is to read too), through the check a node makes of every
/// transaction (`BlockContext::verify_proofs`; 4.3): on a chain whose pair
/// is the case's, a transaction that states the case's budget and has a
/// claim for each run of the case, whose code uses exactly what the case
/// says the run used (its count and the page of its instance). What the
/// check answers is the file's outcome, with the file's text; accepted, it
/// says what the sender is billed.
///
/// A run of code uses at least its page and what it takes to accept: the
/// three cases with a run of nothing or of one unit are of the library's
/// arithmetic and cannot be made with code. They are counted here.
#[test]
fn a_transactions_proofs_are_held_to_its_budget_as_the_vectors_say() {
    use psibase::claim_gas::{self, Pair};
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/claim-gas.json"
    ))
    .unwrap();
    let n64 = |v: &serde_json::Value| v.as_str().unwrap().parse::<u64>().unwrap();
    let mut chains: Vec<(Pair, Chain, psibase::Checksum256)> = Vec::new();
    let (mut made, mut not_made) = (0, Vec::new());
    let mut outcomes = std::collections::BTreeSet::new();
    for case in file["budget"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let pair = Pair {
            limit: n64(&case["limit"]),
            setup: n64(&case["setup"]),
        };
        let pattern = u16::try_from(case["claimBudget"].as_u64().unwrap()).unwrap();
        let used: Vec<u64> = case["used"].as_array().unwrap().iter().map(n64).collect();
        let outcome = case["outcome"].as_str().unwrap();
        // What a run of the burner uses at least under this pair
        let least = BURNER_FIXED + claim_gas::page(pair.setup);
        // (a transaction refused for its budget alone has no run)
        let runs = !matches!(
            outcome,
            "refused: the budget is under the setup of its claims"
                | "refused: a transaction with no claim states the budget 0"
        );
        if runs && used.iter().any(|used| *used < least) {
            not_made.push(name);
            continue;
        }
        if !chains.iter().any(|(of, _, _)| *of == pair) {
            let (chain, id) = chain_under(&format!("claim-budget-vectors-{}", chains.len()), pair);
            chains.push((pair, chain, id));
        }
        let (_, chain, id) = chains.iter().find(|(of, _, _)| *of == pair).unwrap();
        let claims: Vec<(psibase::Checksum256, Vec<u8>)> = used
            .iter()
            .map(|used| (*id, used.saturating_sub(least).to_le_bytes().to_vec()))
            .collect();
        let trx = claims_trx(chain.head_slot(), pattern, &claims, None);
        let result = chain.check_proofs(&trx);
        match outcome.strip_prefix("refused: ") {
            None => {
                assert_eq!(outcome, "accepted", "{name}");
                let checked = result.unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(checked.gas, n64(&case["billed"]), "{name}: billed");
                assert_eq!(checked.budget, pattern, "{name}");
                assert_eq!(
                    checked.id,
                    psibase::sha256(trx.transaction.bytes()),
                    "{name}"
                );
                let ran: Vec<u128> = checked.runs.iter().map(|run| run.used(pair)).collect();
                let said: Vec<u128> = used.iter().map(|used| u128::from(*used)).collect();
                assert_eq!(ran, said, "{name}: what each run used");
            }
            Some(why) => assert_eq!(result.err().as_deref(), Some(why), "{name}"),
        }
        outcomes.insert(outcome);
        made += 1;
    }
    assert_eq!(
        not_made,
        [
            "two claims, exactly two setups, runs of nothing",
            "exactly the setups of two claims, runs of nothing",
            "exactly the setups of two claims, a run of one unit",
        ]
    );
    assert_eq!(made, 12);
    assert_eq!(
        outcomes.len(),
        5,
        "accepted and each of the four refusals: {outcomes:?}"
    );
}

/// THE CHECKS OF 4.3 IN THEIR ORDER, AND WHAT A RUN IS HELD TO, on a chain
/// under the default pair (a limit of 2^32, a setup of 1,000,000, so a
/// page of 250,000): B0, the block the transaction names is held; B0a, as
/// many proofs as claims; B1, no claim states the budget 0; B2, the budget
/// covers a setup for each claim; B3, each claim's run, held to what the
/// budget leaves after the setups, to the unit, by its count AND the
/// pages of its instance; B4, the runs together. A run that ends with
/// nothing left is over whatever else it did.
#[test]
fn the_checks_of_a_transactions_budget_are_made_in_their_order() {
    use psibase::claim_gas::{self, Run, DEFAULT_PAIR};
    const NAMES_NO_BLOCK: &str = "the transaction names a block this chain does not hold";
    const SIZES: &str = "proofs and claims must have same size";
    const NO_CLAIM: &str = "a transaction with no claim states the budget 0";
    const UNDER_SETUP: &str = "the budget is under the setup of its claims";
    const TOGETHER: &str = "the runs together are over the budget";
    const NOT_ACCEPTED: &str = "the claim's code did not accept the proof";
    const PAGE: u64 = 250_000;
    let mut chain = Chain::new("claim-budget-order");
    chain.set_privileged(true);
    let id = stored(&mut chain, &burner());
    let aborting = stored(&mut chain, &burner_with(0, false));
    let growing = stored(&mut chain, &burner_with(2, true));
    let refusing = stored(
        &mut chain,
        &checker("(call $setRetval (i32.const 1) (i32.const 1))"),
    );
    let slot = chain.head_slot();
    let check = |budget: u16, claims: &[(psibase::Checksum256, Vec<u8>)]| {
        chain.check_proofs(&claims_trx(slot, budget, claims, None))
    };
    let refused =
        |budget: u16, claims: &[(psibase::Checksum256, Vec<u8>)]| check(budget, claims).err();
    // What a budget leaves one run after the setups of `claims` claims
    let left = |budget: u16, claims: u64| {
        claim_gas::gas(DEFAULT_PAIR.limit, budget) - claims * DEFAULT_PAIR.setup
    };
    // The budget of one claim that needs 300,000 beyond its setup, and of
    // two
    let one = claim_gas::budget(DEFAULT_PAIR, &[300_000]).unwrap();
    let two = claim_gas::budget(DEFAULT_PAIR, &[300_000, 300_000]).unwrap();
    assert_eq!((left(one, 1), left(two, 2)), (302_607, 601_118));
    let least = BURNER_FIXED + PAGE;

    // B0 before all: a slot of the record that holds no block
    let unheld = claims_trx(100, one, &[burns(id, 800)], None);
    assert_eq!(
        chain.check_proofs(&unheld).err().as_deref(),
        Some(NAMES_NO_BLOCK)
    );
    let mut no_proof = unheld.clone();
    no_proof.proofs.clear();
    assert_eq!(
        chain.check_proofs(&no_proof).err().as_deref(),
        Some(NAMES_NO_BLOCK)
    );
    // (a proof and no claim: the same)
    let mut stray = claims_trx(100, 0, &[], None);
    stray.proofs.push(b"a proof".to_vec());
    assert_eq!(
        chain.check_proofs(&stray).err().as_deref(),
        Some(NAMES_NO_BLOCK)
    );
    // A TRANSACTION WITH NO CLAIM AND NO PROOF IS NOT ASKED WHICH BLOCK IT
    // NAMES: no key signed it for a block, and no run of it is held to a
    // pair. That it names one is the rule of the service that runs it
    // (2.4), and the first transactions of a chain name none. It states
    // the budget 0 all the same (B1).
    let checked = chain.check_proofs(&claims_trx(100, 0, &[], None)).unwrap();
    assert_eq!((checked.gas, checked.budget, checked.runs.len()), (0, 0, 0));
    assert_eq!(
        chain
            .check_proofs(&claims_trx(100, 1, &[], None))
            .err()
            .as_deref(),
        Some(NO_CLAIM)
    );
    // B0a before the budget: a claim with no proof, and a proof with no
    // claim, under a budget that is refused too
    let mut no_proof = claims_trx(slot, 0, &[burns(id, 800)], None);
    no_proof.proofs.clear();
    assert_eq!(chain.check_proofs(&no_proof).err().as_deref(), Some(SIZES));
    let mut no_claim = claims_trx(slot, one, &[], None);
    no_claim.proofs.push(b"a proof".to_vec());
    assert_eq!(chain.check_proofs(&no_claim).err().as_deref(), Some(SIZES));
    // B1: no claim. The budget 0 is accepted, with nothing run and nothing
    // billed; any other is refused.
    let checked = check(0, &[]).unwrap();
    assert_eq!((checked.gas, checked.budget, checked.runs.len()), (0, 0, 0));
    assert_eq!(refused(1, &[]).as_deref(), Some(NO_CLAIM));
    assert_eq!(refused(0xffff, &[]).as_deref(), Some(NO_CLAIM));
    // B2: under a setup for each claim, before any claim is looked at (a
    // claim that names no code is not refused as that)
    let under = claim_gas::smallest(DEFAULT_PAIR.limit, DEFAULT_PAIR.setup).unwrap() - 1;
    assert_eq!(refused(0, &[burns(id, 800)]).as_deref(), Some(UNDER_SETUP));
    assert_eq!(
        refused(under, &[burns(id, 800)]).as_deref(),
        Some(UNDER_SETUP)
    );
    assert_eq!(
        refused(under, &[([0; 32].into(), Vec::new())]).as_deref(),
        Some(UNDER_SETUP)
    );
    assert_eq!(
        refused(one, &[burns(id, 800), burns(id, 800)]).as_deref(),
        Some(UNDER_SETUP)
    );
    assert_eq!(
        refused(under + 1, &[([0; 32].into(), Vec::new())]).as_deref(),
        Some("a transaction's claim names no code")
    );

    // B3: ONE RUN, TO THE UNIT. What the budget leaves is 302,607: a run
    // that uses exactly that (its count and its one page) is accepted,
    // and one unit more is over.
    let most = left(one, 1);
    let checked = check(one, &[burns(id, most - PAGE)]).unwrap();
    assert_eq!(
        (checked.gas, checked.runs.clone()),
        (
            claim_gas::gas(DEFAULT_PAIR.limit, one),
            vec![Run {
                counted: most - PAGE,
                called: 0,
                pages: 1
            }]
        )
    );
    assert_eq!(
        refused(one, &[burns(id, most - PAGE + 1)]).as_deref(),
        Some(OVER)
    );
    assert_eq!(
        check(one, &[burns(id, BURNER_FIXED)]).unwrap().runs[0].used(DEFAULT_PAIR),
        u128::from(least)
    );
    // THE PAGES ARE IN IT. This code grows by two pages: it holds three.
    // A run whose count the budget covers but not its pages is over, and
    // one that fits with its pages to the unit is accepted.
    let wide = claim_gas::budget(DEFAULT_PAIR, &[800_000]).unwrap();
    let most = left(wide, 1);
    assert_eq!(most, 802_350);
    let grown = |counted: u64| {
        (
            growing,
            (counted - BURNER_FIXED - A_GROW).to_le_bytes().to_vec(),
        )
    };
    assert_eq!(
        check(wide, &[grown(most - 3 * PAGE)]).unwrap().runs,
        vec![Run {
            counted: most - 3 * PAGE,
            called: 0,
            pages: 3
        }]
    );
    assert_eq!(
        refused(wide, &[grown(most - 3 * PAGE + 1)]).as_deref(),
        Some(OVER)
    );
    // (the same count fits the budget by far where the code does not grow)
    assert!(check(wide, &[burns(id, most - 3 * PAGE + 1)]).is_ok());
    // (under the budget of one page its count alone would fit: over)
    assert_eq!(refused(one, &[grown(800)]).as_deref(), Some(OVER));
    // NOTHING LEFT IS OVER, WHATEVER ELSE THE RUN DID. This code aborts
    // when it has used what its proof says: within the budget the claim
    // is refused by its abort; where the run has used the budget and one
    // unit, by the node.
    let most = left(one, 1);
    let aborts = |counted: u64| (aborting, (counted - BURNER_ABORTS).to_le_bytes().to_vec());
    assert_eq!(refused(one, &[aborts(most - PAGE)]).as_deref(), Some("no"));
    assert_eq!(
        refused(one, &[aborts(most - PAGE + 1)]).as_deref(),
        Some(OVER)
    );
    // CODE THAT NEVER ENDS is over, wherever it loops (4.4)
    const FOR_EVER: &str = "(loop $again (br $again))";
    for (place, items, body) in [
        (
            "the start section's function",
            format!("(func $begin {FOR_EVER}) (start $begin)"),
            "",
        ),
        (
            "the export start",
            format!(r#"(func (export "start") (param i64) {FOR_EVER})"#),
            "",
        ),
        ("called", String::new(), FOR_EVER),
    ] {
        let endless = stored_checker(&mut chain, &items, body);
        let trx = claims_trx(slot, one, &[(endless, b"a proof".to_vec())], None);
        assert_eq!(
            chain.check_proofs(&trx).err().as_deref(),
            Some(OVER),
            "{place}"
        );
    }
    let check = |budget: u16, claims: &[(psibase::Checksum256, Vec<u8>)]| {
        chain.check_proofs(&claims_trx(slot, budget, claims, None))
    };
    let refused =
        |budget: u16, claims: &[(psibase::Checksum256, Vec<u8>)]| check(budget, claims).err();

    // B4: THE RUNS TOGETHER. Two claims under a budget that leaves
    // 601,118: each run may use that, and the two together no more.
    let most = left(two, 2);
    let half = most / 2;
    let checked = check(
        two,
        &[burns(id, half - PAGE), burns(id, most - half - PAGE)],
    )
    .unwrap();
    assert_eq!(
        checked
            .runs
            .iter()
            .map(|run| run.used(DEFAULT_PAIR))
            .sum::<u128>(),
        u128::from(most)
    );
    assert_eq!(
        refused(
            two,
            &[burns(id, half - PAGE), burns(id, most - half - PAGE + 1)]
        )
        .as_deref(),
        Some(TOGETHER)
    );
    // (in either order of the claims)
    assert_eq!(
        refused(
            two,
            &[burns(id, most - half - PAGE + 1), burns(id, half - PAGE)]
        )
        .as_deref(),
        Some(TOGETHER)
    );
    // One run alone may use all of it where the other could: here the
    // other uses its least, and the first all that is left; a unit more,
    // and the two together are over.
    assert!(check(
        two,
        &[burns(id, most - least - PAGE), burns(id, BURNER_FIXED)]
    )
    .is_ok());
    assert_eq!(
        refused(
            two,
            &[burns(id, most - least - PAGE + 1), burns(id, BURNER_FIXED)]
        )
        .as_deref(),
        Some(TOGETHER)
    );
    // A RUN THAT IS OVER BY ITSELF is refused as that, also where the
    // runs together are over too: where it had the whole of what the
    // budget leaves, which is the first claim's run.
    assert_eq!(
        refused(two, &[burns(id, most - PAGE + 1), burns(id, BURNER_FIXED)]).as_deref(),
        Some(OVER)
    );
    // After a run that used some of it the same run is given what is
    // left and no more: the node does not run it on to learn whether it
    // is over by itself too, and says what it knows, that the runs
    // together are over. (The verdict is the rule; which of the two texts
    // a node gives is not: 4.3.)
    assert_eq!(
        refused(two, &[burns(id, BURNER_FIXED), burns(id, most - PAGE + 1)]).as_deref(),
        Some(TOGETHER)
    );
    // A CLAIM ITS CODE REFUSES is refused as that, within its budget; the
    // claims after it are not run (one trace: the first claim's)
    assert_eq!(
        refused(two, &[(refusing, b"a proof".to_vec()), burns(id, 800)]).as_deref(),
        Some(NOT_ACCEPTED)
    );
    let trx = claims_trx(
        slot,
        two,
        &[(refusing, b"a proof".to_vec()), burns(id, 800)],
        None,
    );
    let (traces, _) = chain.proofs_block().verify_proofs(
        trx.transaction.bytes(),
        &trx.proofs,
        None,
        None,
        &[],
        StatedGas::Held,
    );
    assert_eq!(traces.len(), 1);
    // (accepted: a trace for each claim that was run)
    let trx = claims_trx(slot, two, &[burns(id, 800), burns(id, 900)], None);
    let (traces, checked) = chain.proofs_block().verify_proofs(
        trx.transaction.bytes(),
        &trx.proofs,
        None,
        None,
        &[],
        StatedGas::Held,
    );
    assert_eq!((traces.len(), checked.unwrap().runs.len()), (2, 2));
}

/// THE WORK A NODE DOES FOR THE PROOFS OF ONE TRANSACTION IS WITHIN THE
/// BUDGET THE TRANSACTION STATES (4.3, "What a check costs a node"). A run
/// is given what the runs before it left of `R` and one unit more, and the
/// first run that cannot end in that ends the check. So a transaction of
/// many claims, each within `R` by itself and together far over it, costs
/// a node `R` and one unit whatever the number of its claims, and not that
/// number of times `R`. Counted, not timed: the runs the node made
/// (a trace for each) and the units they used (`claim_work`).
///
/// The verdict is that of running every claim and adding up afterwards:
/// accepted exactly where the runs together are within `R`.
#[test]
fn the_work_for_a_transactions_proofs_is_within_the_budget_it_states() {
    use psibase::claim_gas::{self, DEFAULT_PAIR};
    use psinode_native::block_context::claim_work;
    const TOGETHER: &str = "the runs together are over the budget";
    const PAGE: u64 = 250_000;
    const CLAIMS: usize = 8;
    let mut chain = Chain::new("claim-budget-work");
    chain.set_privileged(true);
    let id = stored(&mut chain, &burner());
    let aborting = stored(&mut chain, &burner_with(0, false));
    let endless = stored_checker(&mut chain, "", "(loop $again (br $again))");
    let slot = chain.head_slot();
    // Eight claims, under a budget that leaves their runs `r`
    let budget = claim_gas::budget(DEFAULT_PAIR, &[1_000_000; CLAIMS]).unwrap();
    let r = claim_gas::gas(DEFAULT_PAIR.limit, budget) - CLAIMS as u64 * DEFAULT_PAIR.setup;
    assert_eq!(r, 8_004_048);
    // What the check of these claims answers, how many traces it leaves,
    // and what it cost: the runs made and the units they used
    let work = |claims: &[(psibase::Checksum256, Vec<u8>)]| {
        assert_eq!(claims.len(), CLAIMS);
        let trx = claims_trx(slot, budget, claims, None);
        let before = claim_work();
        let (traces, checked) = chain.proofs_block().verify_proofs(
            trx.transaction.bytes(),
            &trx.proofs,
            None,
            None,
            &[],
            StatedGas::Held,
        );
        let after = claim_work();
        (
            checked
                .map(|checked| checked.runs.len())
                .map_err(|e| e.what()),
            traces.len(),
            after.runs - before.runs,
            after.units - before.units,
        )
    };
    // A run of the burner that uses `used` in all, its page with it
    let uses = |used: u64| burns(id, used - PAGE);
    let filled = |first: &[(psibase::Checksum256, Vec<u8>)],
                  rest: (psibase::Checksum256, Vec<u8>)| {
        let mut claims = first.to_vec();
        claims.resize(CLAIMS, rest);
        claims
    };

    // EACH WITHIN `r`, TOGETHER OVER: every run uses three eighths of
    // `r`. The third cannot end in what the first two left, and ends the
    // check: three runs and `r + 1` units, not eight runs and three times
    // `r`.
    let each = r / 8 * 3;
    assert_eq!(
        work(&filled(&[], uses(each))),
        (Err(TOGETHER.to_string()), 3, 3, r + 1)
    );
    // Code that never ends is given what is left too, and not `r` again
    assert_eq!(
        work(&filled(
            &[uses(each), uses(each), (endless, b"a proof".to_vec())],
            uses(each)
        )),
        (Err(TOGETHER.to_string()), 3, 3, r + 1)
    );
    // (as the first claim it has the whole of `r`, and is over by itself)
    assert_eq!(
        work(&filled(&[(endless, b"a proof".to_vec())], uses(each))),
        (Err(OVER.to_string()), 1, 1, r + 1)
    );
    // THE LAST UNIT: eight runs that use `r` between them are accepted,
    // and with one unit more in the last the runs together are over
    let eighth = r / 8;
    assert_eq!(eighth * 8, r);
    assert_eq!(
        work(&filled(&[], uses(eighth))),
        (Ok(CLAIMS), CLAIMS, CLAIMS as u64, r)
    );
    let mut one_more = filled(&[], uses(eighth));
    one_more[CLAIMS - 1] = uses(eighth + 1);
    assert_eq!(
        work(&one_more),
        (Err(TOGETHER.to_string()), CLAIMS, CLAIMS as u64, r + 1)
    );
    // A CLAIM ITS CODE REFUSES within what is left is refused as that,
    // and the claims after it are not run. Code that would refuse after
    // more than is left does not get that far.
    let aborts = |used: u64| {
        (
            aborting,
            (used - PAGE - BURNER_ABORTS).to_le_bytes().to_vec(),
        )
    };
    assert_eq!(
        work(&filled(&[uses(each), aborts(each)], uses(each))),
        (Err("no".to_string()), 2, 2, 2 * each)
    );
    assert_eq!(
        work(&filled(&[uses(each), uses(each), aborts(each)], uses(each))),
        (Err(TOGETHER.to_string()), 3, 3, r + 1)
    );
}

/// A PUSHED TRANSACTION'S PRE-CHECK IS HELD TO THE BUDGET IT STATES (4.3,
/// "What a check costs a node"; 4.5). A node that is pushed a transaction
/// checks its proofs before it queues it, off the thread that applies
/// blocks: `x-run` writes one row for the transaction, in the mode of a
/// transaction's check, whose action holds the signed transaction, and a
/// worker of the run queue runs it (`run_queue::run_action`). Nobody has
/// paid for that work yet, so it is held to what the transaction itself
/// states, by the rule of a block's door and in its words:
///
/// * a transaction with more claims than its budget pays setups for is
///   refused before the code of any claim is run, whatever it states: the
///   whole limit pays 4,294 setups under the default pair, and no more;
/// * the claims are run in their order, and after one that fails no later
///   claim is run;
/// * a run is given what the runs before it left and one unit more, so
///   the runs together draw the budget and one unit at the most, however
///   many claims there are.
///
/// A check that accepted leaves the token of each claim's run, and a
/// block's door that is handed them takes those runs and makes none. They
/// reach that door as one token: the service that posted the check keeps
/// what its continuation was handed and answers the node's
/// `preverifyTransaction` with it, and the node reads each claim's token
/// out of the one entry (`BlockContext::call_preverify`).
///
/// Counted, not timed: the runs made and the units they drew
/// (`claim_work`, which is this thread's).
///
/// THE FAULTS THIS FAILS FOR: a pre-check that runs each claim by itself
/// under the chain's limit, as it did (claims that each fit and together
/// do not are then all run); one that goes on after a claim that failed;
/// one that runs anything for a transaction whose budget is under its
/// setups; one that leaves no token, so that a block's door runs every
/// claim again; and a reading of the callback's answer that takes an
/// entry for one claim's token only.
#[test]
fn a_pushed_transactions_pre_check_is_held_to_the_budget_it_states() {
    use psibase::claim_gas::{self, DEFAULT_PAIR};
    use psinode_native::block_context::claim_work;
    const UNDER_SETUP: &str = "the budget is under the setup of its claims";
    const TOGETHER: &str = "the runs together are over the budget";
    const PAGE: u64 = 250_000;
    const CLAIMS: usize = 8;
    let _tokens = token_tests();
    let mut chain = Chain::new("pre-check-budget");
    chain.set_privileged(true);
    let id = stored(&mut chain, &burner());
    let aborting = stored(&mut chain, &burner_with(0, false));
    let endless = stored_checker(&mut chain, "", "(loop $again (br $again))");
    let slot = chain.head_slot();
    // Eight claims, under a budget that leaves their runs `r`
    let budget = claim_gas::budget(DEFAULT_PAIR, &[1_000_000; CLAIMS]).unwrap();
    let stated = claim_gas::gas(DEFAULT_PAIR.limit, budget);
    let r = stated - CLAIMS as u64 * DEFAULT_PAIR.setup;
    assert_eq!((stated, r), (16_004_048, 8_004_048));

    // THE PRE-CHECK OF A PUSHED TRANSACTION, as the node makes it: the row
    // of its check, run as the run queue runs a row. What the check ended
    // with, the runs of claims' code it made, the units they drew, and
    // the token its continuation is handed.
    let pre_check = |trx: &SignedTransaction| -> (Option<String>, u64, u64, Vec<u8>) {
        let bc = chain.block();
        let row = psibase::RunRow {
            id: 1,
            mode: psibase::RunMode::VERIFY_TRANSACTION,
            maxTime: psibase::MicroSeconds::from_ticks(5_000_000),
            action: Action {
                rawData: psio::to_pssz(trx),
                ..Default::default()
            },
            continuation: psibase::ServiceMethod::new(conf(), MethodNumber::from("done")),
        };
        let before = claim_work();
        let done = psinode_native::run_queue::run_action(&bc, &row, None, None);
        let after = claim_work();
        (
            done.trace.error.map(|e| e.to_string()),
            after.runs - before.runs,
            after.units - before.units,
            done.token.map_err(|e| e.what()).expect("a token"),
        )
    };
    // A run of the burner that uses `used` in all, its page with it
    let uses = |used: u64| burns(id, used - PAGE);
    let filled = |first: &[(psibase::Checksum256, Vec<u8>)],
                  rest: (psibase::Checksum256, Vec<u8>),
                  claims: usize| {
        let mut all = first.to_vec();
        all.resize(claims, rest);
        claims_trx(slot, budget, &all, None)
    };
    let each = r / 8 * 3;

    // MORE CLAIMS THAN THE BUDGET PAYS SETUPS FOR: refused before the code
    // of any claim is run. The budget states 16,004,048, which pays the
    // setups of sixteen claims and not of seventeen.
    assert_eq!(
        pre_check(&filled(&[], uses(each), 17)),
        (Some(UNDER_SETUP.to_string()), 0, 0, Vec::new())
    );
    // (sixteen are paid for, with 4,048 left for their runs: the first is
    // run and cannot end in that)
    assert_eq!(
        pre_check(&filled(&[], uses(each), 16)),
        (Some(OVER.to_string()), 1, 4_048 + 1, Vec::new())
    );
    // WHATEVER A TRANSACTION STATES: the whole limit, 4,294,967,296, pays
    // 4,294 setups of 1,000,000. With 4,295 claims nothing is run.
    assert_eq!(
        claim_gas::gas(DEFAULT_PAIR.limit, 0xffff),
        DEFAULT_PAIR.limit
    );
    assert_eq!(DEFAULT_PAIR.limit / DEFAULT_PAIR.setup, 4_294);
    let most = claims_trx(slot, 0xffff, &vec![uses(each); 4_295], None);
    assert_eq!(
        pre_check(&most),
        (Some(UNDER_SETUP.to_string()), 0, 0, Vec::new())
    );

    // AFTER A CLAIM THAT FAILS NO LATER CLAIM IS RUN: the second of eight
    // refuses its proof. Two runs, and what the two drew.
    let aborts = |used: u64| {
        (
            aborting,
            (used - PAGE - BURNER_ABORTS).to_le_bytes().to_vec(),
        )
    };
    assert_eq!(
        pre_check(&filled(&[uses(each), aborts(each)], uses(each), CLAIMS)),
        (Some("no".to_string()), 2, 2 * each, Vec::new())
    );

    // THE RUNS TOGETHER DRAW THE BUDGET AND ONE UNIT AT THE MOST. Eight
    // claims that each use three eighths of `r`: each fits by itself, and
    // the third cannot end in what the first two left. Three runs and
    // `r + 1` units, not eight runs and three times `r`.
    assert_eq!(
        pre_check(&filled(&[], uses(each), CLAIMS)),
        (Some(TOGETHER.to_string()), 3, r + 1, Vec::new())
    );
    // Code that never ends is given what is left, and not the chain's
    // limit: as the third claim, and as the first
    assert_eq!(
        pre_check(&filled(
            &[uses(each), uses(each), (endless, b"a proof".to_vec())],
            uses(each),
            CLAIMS
        )),
        (Some(TOGETHER.to_string()), 3, r + 1, Vec::new())
    );
    assert_eq!(
        pre_check(&filled(
            &[(endless, b"a proof".to_vec())],
            uses(each),
            CLAIMS
        )),
        (Some(OVER.to_string()), 1, r + 1, Vec::new())
    );

    // WITHIN THE BUDGET, TO THE LAST UNIT: eight runs that use `r` between
    // them are accepted, and the check leaves the token of each run, 32
    // bytes a claim. With one unit more in the last the runs together are
    // over.
    let eighth = r / 8;
    assert_eq!(eighth * 8, r);
    let within = filled(&[], uses(eighth), CLAIMS);
    let (error, runs, units, token) = pre_check(&within);
    assert_eq!((error, runs, units), (None, CLAIMS as u64, r));
    assert_eq!(token.len(), CLAIMS * 32);
    let mut one_more = vec![uses(eighth); CLAIMS];
    one_more[CLAIMS - 1] = uses(eighth + 1);
    assert_eq!(
        pre_check(&claims_trx(slot, budget, &one_more, None)),
        (Some(TOGETHER.to_string()), CLAIMS as u64, r + 1, Vec::new())
    );

    // A BLOCK'S DOOR THAT IS HANDED THOSE TOKENS takes the eight runs and
    // makes none; with no token it makes all eight. Both leave the same.
    let tokens: Vec<psibase::Checksum256> = token
        .chunks_exact(32)
        .map(|token| token.try_into().unwrap())
        .collect();
    let door = |tokens: &[psibase::Checksum256]| {
        let before = claim_work();
        let (traces, checked) = chain.proofs_block().verify_proofs(
            within.transaction.bytes(),
            &within.proofs,
            None,
            None,
            tokens,
            StatedGas::Held,
        );
        (
            checked.map_err(|e| e.what()).expect("within its budget"),
            traces.len(),
            claim_work().runs - before.runs,
        )
    };
    let (taken, traces, runs) = door(&tokens);
    assert_eq!((taken.runs.len(), traces, runs), (CLAIMS, 0, 0));
    assert_eq!(door(&[]), (taken, CLAIMS, CLAIMS as u64));

    // HOW THE TOKENS REACH THAT DOOR: a service of the node answers
    // `preverifyTransaction` with what the continuations of the node's
    // own runs were handed, as it got them. `answer`: what it answers.
    // The token of each claim, as the node reads the answer.
    let handed = |answer: Vec<Option<psibase::RunToken>>| -> Vec<psibase::Checksum256> {
        use psibase::{CodeByHashRow, DbId, NotifyRow};
        let answer = psio::to_pssz(&Some(answer));
        let data: String = answer.iter().map(|byte| format!("\\{byte:02x}")).collect();
        let module = wat::parse_str(format!(
            r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "{data}")
  ;; (the transaction it is asked about is placed at 4096)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 4096))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $setRetval (i32.const 0) (i32.const {size}))))"#,
            size = answer.len()
        ))
        .unwrap();
        let service: AccountNumber = "x-tokens".parse().unwrap();
        let by_hash = CodeByHashRow::of_module(&module, 0, 0);
        let code = CodeRow {
            codeNum: service,
            flags: 0,
            codeHash: by_hash.codeHash,
            vmType: 0,
            vmVersion: 0,
        };
        let asked = NotifyRow {
            type_: psibase::notify_type::PREVERIFY_TRANSACTION,
            actions: vec![Action {
                service,
                method: MethodNumber::from("tokens"),
                ..Default::default()
            }],
        };
        for (key, value) in [
            (psio::to_key(&code.key()), psio::to_pssz(&code)),
            (psio::to_key(&by_hash.key()), psio::to_pssz(&by_hash)),
            (psio::to_key(&asked.key()), psio::to_pssz(&asked)),
        ] {
            chain
                .system_context
                .shared_database
                .kv_put_subjective(&chain.writer, DbId::NativeSubjective, &key, &value)
                .unwrap();
        }
        chain
            .block()
            .call_preverify(&within.transaction, &within.proofs)
            .map_err(|e| e.what())
            .expect("the callback's answer")
    };
    // The one token of the transaction's check, in one entry: the eight
    assert_eq!(handed(vec![Some(token.clone())]), tokens);
    // An entry is the tokens of the claims it holds, and the entries
    // follow each other; one that is none, or whose bytes are no tokens,
    // stands for one claim with no token (zeros)
    let mut some = tokens.clone();
    (some[3], some[5]) = ([0u8; 32].into(), [0u8; 32].into());
    assert_eq!(
        handed(vec![
            Some(token[..3 * 32].to_vec()),
            None,
            Some(token[4 * 32..5 * 32].to_vec()),
            Some(token[5 * 32..5 * 32 + 31].to_vec()),
            Some(token[6 * 32..].to_vec()),
        ]),
        some
    );
    let (with_some, traces, runs) = door(&some);
    assert_eq!((with_some.runs.len(), traces, runs), (CLAIMS, 2, 2));
}

/// THE PAIR A TRANSACTION IS HELD TO IS THE ONE IN FORCE AT THE BLOCK IT
/// NAMES (4.2, 4.3; `inForce` of `claim-gas.json` has the rule's cases,
/// which the library is held to). A chain changes its pair; a transaction
/// that names a block before the change is held to the pair before, and
/// the same transaction naming a block from the change on to the new one.
/// Each way round: a budget and a run the old pair takes and the new one
/// does not, and a budget the new pair takes and the old one does not.
#[test]
fn a_transaction_is_held_to_the_pair_in_force_at_the_block_it_names() {
    use psibase::claim_gas::{changed, gas, Pair, DEFAULT_PAIR, DEFAULT_RECORD};
    let mut chain = Chain::new("claim-budget-in-force");
    chain.set_privileged(true);
    let id = stored(&mut chain, &burner());
    let before = chain.head_slot();
    let to = Pair {
        limit: 1_000_000_000,
        setup: 50_000,
    };
    assert_eq!(
        put_claim_gas(&mut chain, |block| changed(&DEFAULT_RECORD, block, to)),
        None
    );
    let after = chain.head_slot();
    assert_ne!(before, after);
    let check = |slot: u8, budget: u16, counted: u64| {
        chain
            .check_proofs(&claims_trx(slot, budget, &[burns(id, counted)], None))
            .map(|checked| checked.gas)
    };
    // The budget 420 states 1,720,425 under the old pair, which leaves
    // 720,425 after the setup, and 400,567 under the new, which leaves
    // 350,567. A count of 400,000 is 650,000 with the old pair's page and
    // 412,500 with the new one's.
    assert_eq!(
        (gas(DEFAULT_PAIR.limit, 420), gas(to.limit, 420)),
        (1_720_425, 400_567)
    );
    assert_eq!(check(before, 420, 400_000), Ok(1_720_425));
    assert_eq!(check(after, 420, 400_000), Err(OVER.to_string()));
    // The budget 105 states 430,106 under the old pair, which is under
    // its setup, and 100,141 under the new, which covers its setup and a
    // run of 1,000 with its page (13,500).
    assert_eq!(
        check(before, 105, 1_000),
        Err("the budget is under the setup of its claims".to_string())
    );
    assert_eq!(check(after, 105, 1_000), Ok(100_141));
}

/// What a node remembers of its pre-checks is the process's, and one test
/// here has a node forget it: the tests that hand a token to a check hold
/// this while they do.
fn token_tests() -> std::sync::MutexGuard<'static, ()> {
    static TOKENS: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TOKENS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A node's own pre-check of a claim, as the first test of this file has
/// it: the token it leaves, and what the run ended with.
fn pre_check_of(chain: &Chain, trx: &SignedTransaction) -> (psibase::Checksum256, Option<String>) {
    let bc = chain.block();
    let id = psibase::sha256(trx.transaction.bytes());
    let signed = bc.signed_hash_of(trx.transaction.bytes(), &id).unwrap();
    let row = psibase::RunRow {
        id: 1,
        mode: psibase::RunMode::VERIFY,
        maxTime: psibase::MicroSeconds::from_ticks(5_000_000),
        action: psibase::make_verify_for(trx, &signed, 0).unwrap(),
        continuation: psibase::ServiceMethod::new(conf(), MethodNumber::from("done")),
    };
    let done = psinode_native::run_queue::run_action(&bc, &row, None, None);
    (
        done.token
            .map_err(|e| e.what())
            .expect("a token")
            .try_into()
            .expect("a token of 32 bytes"),
        done.trace.error.map(|e| e.to_string()),
    )
}

/// A CLAIM TAKEN BY A NODE'S OWN SHORTCUT IS HELD TO THE BUDGET ALL THE
/// SAME (4.5). A pre-check has no transaction and so no budget: it is
/// counted, and the node remembers what the run used. Where the claim's
/// transaction is checked and the token stands for the run, the claim is
/// not run again, and the budget rules take what the remembered run used
/// under the pair the transaction is held to: the same verdict, the same
/// text and the same runs as a node that has no token.
#[test]
fn a_claim_taken_by_a_token_is_held_to_its_budget_by_what_its_run_used() {
    use psibase::claim_gas::{self, Run, DEFAULT_PAIR};
    const PAGE: u64 = 250_000;
    let _tokens = token_tests();
    let mut chain = Chain::new("claim-budget-token");
    chain.set_privileged(true);
    let id = stored(&mut chain, &burner());
    let endless = stored_checker(&mut chain, "", "(loop $again (br $again))");
    let slot = chain.head_slot();
    let one = claim_gas::budget(DEFAULT_PAIR, &[300_000]).unwrap();
    let most = claim_gas::gas(DEFAULT_PAIR.limit, one) - DEFAULT_PAIR.setup;
    // The check with these tokens: what it answers, and how many claims
    // it ran
    let check = |trx: &SignedTransaction, tokens: &[psibase::Checksum256]| {
        let (traces, result) = chain.proofs_block().verify_proofs(
            trx.transaction.bytes(),
            &trx.proofs,
            None,
            None,
            tokens,
            StatedGas::Held,
        );
        (
            result.map(|checked| checked.runs).map_err(|e| e.what()),
            traces
                .iter()
                .filter(|trace| !trace.action_traces.is_empty())
                .count(),
        )
    };
    // Exactly within the budget: taken by the token without a run, and
    // the run the check keeps is the one a node without the token makes
    let fits = claims_trx(slot, one, &[burns(id, most - PAGE)], None);
    let run = Run {
        counted: most - PAGE,
        called: 0,
        pages: 1,
    };
    let (token, ended) = pre_check_of(&chain, &fits);
    assert_eq!(ended, None);
    assert_eq!(check(&fits, &[token]), (Ok(vec![run]), 0));
    assert_eq!(check(&fits, &[]), (Ok(vec![run]), 1));
    // One unit over the budget. The pre-check accepts (the code returned
    // true, within the chain's limit); the check of the transaction
    // refuses it by the token as it does by the run.
    let over = claims_trx(slot, one, &[burns(id, most - PAGE + 1)], None);
    let (token, ended) = pre_check_of(&chain, &over);
    assert_eq!(ended, None);
    assert_eq!(check(&over, &[token]), (Err(OVER.to_string()), 0));
    assert_eq!(check(&over, &[]).0, Err(OVER.to_string()));
    // Two claims, the first by its token and the second by its run: the
    // two together are held to the budget (B4)
    let two = claim_gas::budget(DEFAULT_PAIR, &[300_000, 300_000]).unwrap();
    let most = claim_gas::gas(DEFAULT_PAIR.limit, two) - 2 * DEFAULT_PAIR.setup;
    let half = most / 2;
    let pair_of = |second: u64| {
        claims_trx(
            slot,
            two,
            &[burns(id, half - PAGE), burns(id, second)],
            None,
        )
    };
    let together = pair_of(most - half - PAGE);
    let (token, ended) = pre_check_of(&chain, &together);
    assert_eq!(ended, None);
    let (runs, ran) = check(&together, &[token, [0; 32].into()]);
    assert_eq!((runs.map(|runs| runs.len()), ran), (Ok(2), 1));
    let together_over = pair_of(most - half - PAGE + 1);
    let (token, ended) = pre_check_of(&chain, &together_over);
    assert_eq!(ended, None);
    assert_eq!(
        check(&together_over, &[token, [0; 32].into()]),
        (Err("the runs together are over the budget".to_string()), 1)
    );
    // A PRE-CHECK IS COUNTED TOO: code that never ends stops at the
    // chain's limit, by the node's refusal, and leaves a token that stands
    // for a failed run.
    let never = claims_trx(slot, one, &[(endless, b"a proof".to_vec())], None);
    let (token, ended) = pre_check_of(&chain, &never);
    assert_eq!(ended.as_deref(), Some(OVER));
    assert_eq!(check(&never, &[token]), (Err(OVER.to_string()), 1));
}

/// G6 (4.2) BY THE VECTOR FILE'S CASES (`table.changedBy` of
/// `claim-gas.json`), through the function a put of the row asks
/// (`claim_gas_changed_by`): a put that changes the pair is held to the
/// proofs of the transaction that makes it, by what the check of its
/// proofs left: its budget, and of each claim's run the count, the codes
/// it called and the pages it held. A run that is no transaction whose
/// proofs were checked changes no pair; a node that ran no code of the
/// transaction's claims (one that takes the producers' word for proofs)
/// asks the two parts of the rule that need no run; of a trial run
/// nothing is asked.
#[test]
fn a_change_of_the_claim_gas_pair_by_a_transaction_is_as_the_vectors_say() {
    use psibase::claim_gas::{Pair, Run};
    use psinode_native::block_context::ProofsChecked;
    use psinode_native::native_functions::claim_gas_changed_by;
    const NO_CLAIM: &str = "a transaction with no claim does not change the claim gas pair";
    const UNDER_SETUP: &str = ": the budget is under the setup of its claims";
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/claim-gas.json"
    ))
    .unwrap();
    let n64 = |v: &serde_json::Value| v.as_str().unwrap().parse::<u64>().unwrap();
    let mut texts = std::collections::BTreeMap::new();
    let mut without_a_run = std::collections::BTreeMap::new();
    let cases = file["table"]["changedBy"].as_array().unwrap();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let written = Pair {
            limit: n64(&case["written"]["limit"]),
            setup: n64(&case["written"]["setup"]),
        };
        let list = |member: &str| case[member].as_array().unwrap().clone();
        let runs: Vec<Run> = list("counted")
            .iter()
            .zip(list("called"))
            .zip(list("pages"))
            .map(|((counted, called), pages)| Run {
                counted: n64(counted),
                called: called.as_u64().unwrap(),
                pages: pages.as_u64().unwrap(),
            })
            .collect();
        let budget = u16::try_from(case["claimBudget"].as_u64().unwrap()).unwrap();
        let claims = runs.len();
        let checked = ProofsOf::Checked(Rc::new(ProofsChecked {
            id: [0; 32].into(),
            gas: 0,
            budget,
            runs,
        }));
        let result = claim_gas_changed_by(written, &checked).map_err(|e| e.what());
        let expected = match case["outcome"].as_str().unwrap() {
            "accepted" => Ok(()),
            "refused" => Err(case["why"].as_str().unwrap().to_string()),
            other => panic!("{name}: outcome {other}"),
        };
        assert_eq!(result, expected, "{name}");
        *texts
            .entry(expected.clone().err().unwrap_or_default())
            .or_insert(0) += 1;
        // The same put on a node that ran no code of the transaction's
        // claims: refused where the rule needs no run (no claim; the
        // setups not covered under the pair written), in the same words;
        // where it needs what the runs left, not refused
        let no_run = match &expected {
            Err(why) if why == NO_CLAIM || why.ends_with(UNDER_SETUP) => expected.clone(),
            _ => Ok(()),
        };
        assert_eq!(
            claim_gas_changed_by(written, &ProofsOf::NotRun { budget, claims })
                .map_err(|e| e.what()),
            no_run,
            "{name}"
        );
        *without_a_run
            .entry(no_run.err().unwrap_or_default())
            .or_insert(0) += 1;
        // The same put by a run that is no transaction whose proofs were
        // checked, and by one the rule is not asked of
        assert_eq!(
            claim_gas_changed_by(written, &ProofsOf::Unchecked)
                .map_err(|e| e.what())
                .err()
                .as_deref(),
            Some(NO_CLAIM),
            "{name}"
        );
        assert!(
            claim_gas_changed_by(written, &ProofsOf::NotJudged).is_ok(),
            "{name}"
        );
    }
    assert!(cases.len() >= 16);
    assert_eq!(
        texts.len(),
        5,
        "accepted, no claim and the three refusals of a budget: {texts:?}"
    );
    // (with no run: the cases a run refuses are among those not refused)
    assert_eq!(without_a_run.len(), 3, "{without_a_run:?}");
    assert!(without_a_run[""] > texts[""], "{without_a_run:?}");
}

/// A chain for [`claims_trx`]'s scripts that holds the code of the
/// checkers G6 is tested with: the burner, one that grows by two pages,
/// and one that calls a third code.
struct Changing {
    chain: Chain,
    burner: psibase::Checksum256,
    growing: psibase::Checksum256,
    calling: psibase::Checksum256,
}

impl Changing {
    fn new(name: &str) -> Changing {
        let mut chain = Chain::running(name);
        let burner = stored(&mut chain, &burner());
        let growing = stored(&mut chain, &burner_with(2, true));
        let callee = stored_checker(&mut chain, "", &nops(2));
        let calling = stored_caller(&mut chain, callee, 1);
        Changing {
            chain,
            burner,
            growing,
            calling,
        }
    }

    /// The transaction of these claims, stating a budget that covers
    /// `needs` under the default pair, whose action puts the claim gas
    /// row of the record changed to `to` in the next block, under the
    /// condition `flags` of the put.
    fn changes(
        &self,
        to: psibase::claim_gas::Pair,
        needs: &[u64],
        claims: &[(psibase::Checksum256, Vec<u8>)],
        flags: u32,
    ) -> SignedTransaction {
        use psibase::claim_gas::{budget, changed, DEFAULT_PAIR, DEFAULT_RECORD};
        let row = claim_gas_row(&changed(&DEFAULT_RECORD, next_block(&self.chain), to));
        claims_trx(
            self.chain.head_slot(),
            budget(DEFAULT_PAIR, needs).unwrap(),
            claims,
            Some(native_puts(&[(&claim_gas_key(), &row, flags)])),
        )
    }
}

/// G6 IN THE NODE (4.2): A TRANSACTION THAT CHANGES THE CLAIM GAS PAIR IS
/// HELD TO THE PAIR IT WRITES, by what the check of its own proofs left
/// when a producer took it (handed to its run with it). The
/// transaction of each case here is taken by a chain under the default
/// pair (a limit of 2^32, a setup of 1,000,000, a page of 250,000): its
/// proofs are accepted under that pair every time, and its action puts
/// the row of a new pair. The put is refused where the same proofs would
/// not be accepted under the pair written: the transaction fails, and the
/// row is not written.
///
/// A transaction can so fail for a change it asked for and could not
/// have made (under a condition that does not hold the put writes
/// nothing): the rule is asked of every put of the row whose pair differs
/// from the record there, before the condition is looked at, as G4 and G5
/// are.
#[test]
fn a_change_of_the_claim_gas_pair_is_held_to_the_proofs_of_its_transaction() {
    use psibase::claim_gas::{changed, Pair, DEFAULT_PAIR, DEFAULT_RECORD};
    const NO_CLAIM: &str = "a transaction with no claim does not change the claim gas pair";
    const NOT_ACCEPTED: &str =
        "this transaction's proofs are not accepted under the claim gas pair it writes: ";
    const UNDER_SETUP: &str = "the budget is under the setup of its claims";
    const TOGETHER: &str = "the runs together are over the budget";
    let not_accepted = |why: &str| Some(format!("{NOT_ACCEPTED}{why}"));
    let larger = Pair {
        limit: 2_000_000_000,
        setup: 60_000,
    };
    // A new chain for each case (a pair changes once within its reach):
    // what the transaction ended with, and the row the chain then holds
    let mut cases = 0;
    let mut case = |to: Pair,
                    needs: &[u64],
                    claims: &dyn Fn(&Changing) -> Vec<(psibase::Checksum256, Vec<u8>)>|
     -> (Option<String>, Option<psibase::claim_gas::Record>) {
        cases += 1;
        let mut on = Changing::new(&format!("claim-gas-changed-by-{cases}"));
        let row = changed(&DEFAULT_RECORD, next_block(&on.chain), to);
        let trx = on.changes(to, needs, &claims(&on), 0);
        let error = on.chain.take(trx).err();
        let stored = claim_gas_stored(&on.chain);
        assert_eq!(
            stored,
            error.is_none().then(|| claim_gas_row(&row)),
            "the row is written where the transaction was taken, and only there"
        );
        (error, stored.map(|_| row))
    };
    let least = |on: &Changing| vec![burns(on.burner, BURNER_FIXED)];

    // ACCEPTED: one claim whose run fits the budget under both pairs
    assert_eq!(case(larger, &[300_000], &least).0, None);
    // A SETUP THE BUDGET DOES NOT COVER under the pair written
    let to = Pair {
        limit: DEFAULT_PAIR.limit,
        setup: 2_000_000,
    };
    assert_eq!(case(to, &[300_000], &least).0, not_accepted(UNDER_SETUP));
    // A LIMIT UNDER THE TRANSACTION'S OWN RUN, TO THE UNIT. The budget
    // (318 of 1,048,512) states 1,272 under a limit of 4 * 1,048,512; the
    // setup written is 0, so a page costs nothing and the run may use
    // 1,272: a run that counted 1,272 is within it, one of 1,273 is over.
    let to = Pair {
        limit: 4 * 1_048_512,
        setup: 0,
    };
    assert_eq!(
        psibase::claim_gas::budget(DEFAULT_PAIR, &[300_000]),
        Some(318)
    );
    assert_eq!(
        case(to, &[300_000], &|on: &Changing| vec![burns(
            on.burner, 1_272
        )])
        .0,
        None
    );
    assert_eq!(
        case(to, &[300_000], &|on: &Changing| vec![burns(
            on.burner, 1_273
        )])
        .0,
        not_accepted(OVER)
    );
    // TWO CLAIMS, EACH RUN WITHIN THE PAIR WRITTEN AND THE TWO TOGETHER
    // OVER. The budget (635) states 1,270 under a limit of 2,097,024; two
    // setups of 4 leave 1,262, a page is 1, and each run used 734.
    let to = Pair {
        limit: 2 * 1_048_512,
        setup: 4,
    };
    let two = |on: &Changing| {
        vec![
            burns(on.burner, BURNER_FIXED),
            burns(on.burner, BURNER_FIXED),
        ]
    };
    assert_eq!(
        case(to, &[300_000, 300_000], &two).0,
        not_accepted(TOGETHER)
    );
    // (one of them alone is within it)
    assert_eq!(case(to, &[300_000, 300_000], &least).0, None);
    let to = Pair {
        limit: 4 * 1_048_512,
        setup: 4,
    };
    assert_eq!(case(to, &[300_000, 300_000], &two).0, None);

    // A RUN THAT CALLED A CODE is counted with the setup written for the
    // code and the page written for each of its two instances. Its budget
    // (635) leaves 1,601,118 under the default pair, where the run used
    // its count and 1,500,000. Under a setup of 1,040,000 it leaves
    // 1,561,118, and the run used its count and 1,560,000: over by its
    // count. A run that called nothing fits by far.
    let to = Pair {
        limit: DEFAULT_PAIR.limit,
        setup: 1_040_000,
    };
    let calls = |on: &Changing| vec![(on.calling, b"a proof".to_vec())];
    assert_eq!(case(to, &[1_600_000], &calls).0, not_accepted(OVER));
    assert_eq!(case(to, &[1_600_000], &least).0, None);
    // (and it fits a setup under which the code and the pages cost less
    // than the budget leaves: 1,030,000 leaves 1,571,118 for 1,545,000
    // and the count)
    let to = Pair {
        limit: DEFAULT_PAIR.limit,
        setup: 1_030_000,
    };
    assert_eq!(case(to, &[1_600_000], &calls).0, None);
    // THE PAGES A RUN HELD are counted with the page written. This code
    // grew to three pages. Its budget (440) leaves 802,350 under the
    // default pair, where the pages are 750,000; under a setup of
    // 1,100,000 it leaves 702,350, and three pages are 825,000.
    let to = Pair {
        limit: DEFAULT_PAIR.limit,
        setup: 1_100_000,
    };
    let grew = |on: &Changing| vec![(on.growing, 0u64.to_le_bytes().to_vec())];
    assert_eq!(case(to, &[800_000], &grew).0, not_accepted(OVER));
    assert_eq!(case(to, &[800_000], &least).0, None);

    // NO CLAIM: a transaction that shows nothing changes no pair
    assert_eq!(
        case(larger, &[], &|_: &Changing| Vec::new()).0.as_deref(),
        Some(NO_CLAIM)
    );

    // A TRANSACTION OF WHOSE PROOFS NOTHING WAS SAID to the block that
    // runs it changes no pair, whatever its claims
    let mut on = Changing::new("claim-gas-changed-by-unchecked");
    let trx = on.changes(larger, &[300_000], &least(&on), 0);
    assert_eq!(
        on.chain.take_unchecked(trx.clone()).err().as_deref(),
        Some(NO_CLAIM)
    );
    assert_eq!(claim_gas_stored(&on.chain), None);
    // (the same transaction, its proofs checked: taken)
    assert_eq!(on.chain.take(trx), Ok(()));
    let record = claim_gas_read(&on.chain).unwrap();
    assert_eq!(record.current, larger);
    // THE RECORD THAT IS THERE, PUT AGAIN, changes no pair: the rule is
    // not asked, and a transaction with no claim makes the put
    let again = claims_trx(
        on.chain.head_slot(),
        0,
        &[],
        Some(native_puts(&[(
            &claim_gas_key(),
            &claim_gas_row(&record),
            0,
        )])),
    );
    assert_eq!(on.chain.take(again), Ok(()));
    assert_eq!(claim_gas_read(&on.chain), Ok(record));

    // A PUT THAT WRITES NOTHING IS HELD TO THE RULE ALL THE SAME: the rule
    // is asked before the put's condition is looked at.
    // No row is there, and the condition is "where there is one" (2):
    for (claims, expected) in [(true, None), (false, Some(NO_CLAIM))] {
        let mut on = Changing::new(&format!("claim-gas-changed-by-absent-{claims}"));
        let trx = if claims {
            on.changes(larger, &[300_000], &least(&on), 2)
        } else {
            on.changes(larger, &[], &[], 2)
        };
        assert_eq!(
            on.chain.take(trx).err().as_deref(),
            expected,
            "claims: {claims}"
        );
        assert_eq!(claim_gas_stored(&on.chain), None);
    }
    // A row is there (the default record, written out: its pair may
    // change), and the condition is "where there is none" (1):
    for (claims, expected) in [(true, None), (false, Some(NO_CLAIM))] {
        let mut on = Changing::new(&format!("claim-gas-changed-by-present-{claims}"));
        let default_row = claim_gas_row(&DEFAULT_RECORD);
        let writes = claims_trx(
            on.chain.head_slot(),
            0,
            &[],
            Some(native_puts(&[(&claim_gas_key(), &default_row, 0)])),
        );
        assert_eq!(on.chain.take(writes), Ok(()));
        assert_eq!(claim_gas_stored(&on.chain), Some(default_row.clone()));
        let trx = if claims {
            on.changes(larger, &[300_000], &least(&on), 1)
        } else {
            on.changes(larger, &[], &[], 1)
        };
        assert_eq!(
            on.chain.take(trx).err().as_deref(),
            expected,
            "claims: {claims}"
        );
        assert_eq!(claim_gas_stored(&on.chain), Some(default_row));
    }
}

/// A BLOCK IS APPLIED BY THE STATED NUMBERS AND THE CHECKERS' ANSWERS, AND
/// BY NO COUNT (4.3, 4.6; `claims.md`, section 7): a node that applies a
/// block checks all the proofs of each of its transactions on the state
/// the block starts from (`fork_db::validate_transaction_signatures`),
/// runs each claim's code to its answer and holds no run to the gas the
/// transaction states. What that check left is the transaction's when the
/// block's transactions are run, for G6.
///
/// Two chains are built alike, block for block; one makes a block and the
/// other applies it.
#[test]
fn a_node_that_applies_a_block_holds_it_to_what_it_states_and_no_run_to_a_count() {
    use psibase::claim_gas::{self, Pair, DEFAULT_PAIR};
    const NO_CLAIM: &str = "a transaction with no claim does not change the claim gas pair";
    let larger = Pair {
        limit: 2_000_000_000,
        setup: 60_000,
    };
    let least = |on: &Changing| vec![burns(on.burner, BURNER_FIXED)];
    let one = claim_gas::budget(DEFAULT_PAIR, &[300_000]).unwrap();

    // A BLOCK WHOSE TRANSACTION CHANGES THE PAIR, made by a producer that
    // checked its proofs
    let mut producer = Changing::new("claim-budget-apply-producer");
    let changing = producer.changes(larger, &[300_000], &least(&producer), 0);
    assert_eq!(producer.chain.take(changing), Ok(()));
    let block = producer.chain.last.clone().expect("the block");
    assert_eq!(block.transactions.len(), 1);
    let record = claim_gas_read(&producer.chain).unwrap();
    assert_eq!(record.current, larger);
    // A node that applies it checks the proofs and takes the change
    let mut follower = Changing::new("claim-budget-apply-follower");
    assert_eq!(follower.chain.apply(&block, true), Ok(()));
    assert_eq!(claim_gas_read(&follower.chain), Ok(record));
    // A node that runs the block's transactions with nothing said of
    // their proofs refuses the block: the change is made by no
    // transaction whose proofs it checked
    let mut unchecked = Changing::new("claim-budget-apply-unchecked");
    assert_eq!(
        unchecked.chain.apply(&block, false).err().as_deref(),
        Some(NO_CLAIM)
    );
    // A node that takes the producers' word for the proofs of the blocks
    // it executes made no run, and takes the change too: the transaction
    // has a claim and its budget covers its setups under the pair
    // written, which is what the rule asks without a run
    let mut trusting = Changing::new("claim-budget-apply-trusting");
    trusting
        .chain
        .system_context
        .trust_producers_for_transaction_proofs();
    assert_eq!(trusting.chain.apply(&block, true), Ok(()));
    assert_eq!(claim_gas_read(&trusting.chain), Ok(record));

    // What a node that applies it answers the block of one transaction
    // that a producer made without checking its proofs (`None`: applied)
    let applied = |name: &str, trx: &dyn Fn(&Changing) -> SignedTransaction| -> Option<String> {
        let mut producer = Changing::new(&format!("claim-budget-apply-{name}-producer"));
        let trx = trx(&producer);
        assert_eq!(producer.chain.take_unchecked(trx), Ok(()), "{name}");
        let block = producer.chain.last.clone().expect("the block");
        let mut follower = Changing::new(&format!("claim-budget-apply-{name}-follower"));
        let head = follower.chain.head_slot();
        let error = follower.chain.apply(&block, true).err();
        assert_eq!(
            follower.chain.head_slot() == head,
            error.is_some(),
            "{name}: a block refused is not applied"
        );
        error
    };

    // A RUN OVER WHAT THE TRANSACTION STATES IS THE PRODUCER'S TO DECLINE
    // AND NO BLOCK'S FAULT. A producer that holds runs to the stated gas
    // declines this transaction, by one unit of its own count; a node
    // that applies a block which holds it runs the claim's code to its
    // answer, and takes the block.
    let most = claim_gas::gas(DEFAULT_PAIR.limit, one) - DEFAULT_PAIR.setup;
    let over = |on: &Changing| {
        claims_trx(
            on.chain.head_slot(),
            one,
            &[burns(on.burner, most - 250_000 + 1)],
            None,
        )
    };
    let mut declines = Changing::new("claim-budget-apply-over-declined");
    let trx = over(&declines);
    assert_eq!(declines.chain.take(trx).err().as_deref(), Some(OVER));
    assert_eq!(applied("over", &over), None);
    // (and a run that uses many times what the transaction states)
    assert_eq!(
        applied("far-over", &|on: &Changing| claims_trx(
            on.chain.head_slot(),
            one,
            &[burns(on.burner, 8 * most)],
            None
        )),
        None
    );

    // WHAT A TRANSACTION STATES IS HELD ON EVERY NODE: a budget under the
    // setup of its claims, and a transaction with no claim that states a
    // budget, are a block's fault
    assert_eq!(
        applied("under", &|on: &Changing| {
            claims_trx(on.chain.head_slot(), 0, &least(on), None)
        })
        .as_deref(),
        Some("the budget is under the setup of its claims")
    );
    assert_eq!(
        applied("no-claim", &|on: &Changing| claims_trx(
            on.chain.head_slot(),
            1,
            &[],
            None
        ))
        .as_deref(),
        Some("a transaction with no claim states the budget 0")
    );
    // (and a transaction within its budget is taken by both)
    let mut producer = Changing::new("claim-budget-apply-within-producer");
    let within = claims_trx(
        producer.chain.head_slot(),
        one,
        &[burns(producer.burner, most - 250_000)],
        None,
    );
    assert_eq!(producer.chain.take(within), Ok(()));
    let block = producer.chain.last.clone().expect("the block");
    let mut follower = Changing::new("claim-budget-apply-within-follower");
    assert_eq!(follower.chain.apply(&block, true), Ok(()));
}

/// A NODE THAT TAKES THE PRODUCERS' WORD FOR THE PROOFS LOADS AND RUNS NO
/// CODE OF A CLAIM (4.3, "A node that runs no code of a claim"; 4.6), AND
/// ASKS EVERY RULE THAT READS ONLY THE TRANSACTION AND THE CHAIN'S ROWS,
/// as every node does:
///
/// * B1: no claim and no proof states the budget 0;
/// * for every other, B0: the block it names is held; B0a: as many proofs
///   as claims, where the block came with its proofs section; B2: the
///   budget covers a setup for each claim; B2a to B2d: the chain's limits
///   for proofs hold a stack the engine allows, room for the code a claim
///   names, no more pages than a memory has, and the stack the entry of a
///   claim's code costs at least (which only limits held by hand fail,
///   `Chain::hold_proofs_limits_by_hand`: twenty-five of the last
///   thirty-three blocks);
/// * V1 to V3 of each claim, in the order of the claims (3.2): the claim
///   names code, and code this chain holds;
/// * of G6 (4.2), the two parts that need no run: a transaction that
///   changes the claim gas pair has a claim, and its budget covers its
///   setups under the pair it writes.
///
/// A block that breaks one is refused by such a node, with its proofs
/// section and without, IN THE WORDS OF A NODE THAT CHECKS. What a run
/// answers it does not ask: a block whose claim's code does not accept
/// is executed there, and refused by a node that checks. NOR WHAT LOADING
/// A CODE SAYS, with nothing of the code run: a block whose claim names
/// bytes with a tail call in them (stored under code version 2; code
/// named by its hash is judged by the rules of version 0) is executed
/// there and refused by a node that checks. WHAT A RUN USED IS ASKED BY
/// NEITHER (`claims.md`, section 7): a block whose claim's code is made
/// with more pages than its budget leaves, and one whose change of the
/// pair its own run is over by a producer's count, are executed by both.
/// So is a block with
/// a claim on a chain whose limits for proofs give a run the stack its
/// entry costs at the least and no more, which a block may write: what
/// refuses there is a function of the claim's own code that costs more,
/// and a claim whose code costs no more is accepted by both (two of the
/// last blocks). AND SO IS A BLOCK WITH A CLAIM ON A CHAIN WHOSE LIMITS
/// FOR PROOFS GIVE A MEMORY NO PAGE, WHICH A BLOCK MAY WRITE TOO, and
/// there whatever the claim's code is: admission refuses every module a
/// claim can name under them, and admission reads the module. That is
/// OPEN, and pinned here as it is (4.3, "Limits a block may write under
/// which no claim is accepted": one of seventeen members of the limits
/// that have such values; the last four blocks). So the two kinds differ
/// in the blocks that loading a code or running it refuses, and in the
/// words for a block that a run refuses BEFORE the rule the other node
/// stops at is reached (one case below: the first claim's code does not
/// accept and the second names no code).
///
/// Each block is made by a producer that checked none of its transactions
/// (`Chain::take_block_unchecked`), on a chain built like the ones that
/// apply it. The fault is also put in the SECOND transaction of a block,
/// and in the second claim of a transaction.
#[test]
fn a_node_that_runs_no_code_of_a_claim_holds_a_block_to_the_rules_that_need_no_run() {
    use psibase::claim_gas::{self, Pair, DEFAULT_PAIR};
    const NAMES_NO_BLOCK: &str = "the transaction names a block this chain does not hold";
    const SIZES: &str = "proofs and claims must have same size";
    const NO_CLAIM: &str = "a transaction with no claim states the budget 0";
    const UNDER_SETUP: &str = "the budget is under the setup of its claims";
    const NOT_ACCEPTED: &str = "the claim's code did not accept the proof";
    const NO_CODE: &str = "a transaction's claim names no code";
    const NOT_HELD: &str = "the claim names code this chain does not hold";
    const CHANGE_NO_CLAIM: &str = "a transaction with no claim does not change the claim gas pair";
    const CHANGE_UNDER_SETUP: &str = "this transaction's proofs are not accepted under the claim \
        gas pair it writes: the budget is under the setup of its claims";
    // A slot of the record of recent blocks that holds none
    const UNHELD: u8 = 100;
    // A hash no code was ever stored under
    const NEVER_STORED: psibase::Checksum256 = psibase::Checksum256([7; 32]);
    const TAIL_CALL: &str = "code named by its hash has a tail call: \
        it is run by the rules of code version 0, which have none";
    const STACK: &str = "max_stack_bytes is larger than the wasmtime engine's native stack allows";
    const NO_ROOM: &str = "exceeded maximum number of running services";
    const PAGES: &str = "native WASM policy exceeds memory32 page limit";
    const OVERFLOW: &str = "stack overflow";
    const NO_PAGES: &str = "native WASM exceeds max_pages: 1 is more than 0";
    const NO_MEMORY: &str = "host span is outside linear memory";
    // The chains, alike: each holds the burner, a code
    // that does not accept, the hash of a code it held and holds no more
    // (its row removed), bytes with a tail call in
    // them (stored under code version 2, which admits them), a code
    // made with three pages that accepts; and a code that costs the least stack
    // an accepted code can: it accepts in the function its start section
    // names, and its `called` has nothing but its parameters; and that
    // same code with a memory of no page
    struct Twin {
        on: Changing,
        refusing: psibase::Checksum256,
        gone: psibase::Checksum256,
        tail: psibase::Checksum256,
        wide: psibase::Checksum256,
        least: psibase::Checksum256,
        flat: psibase::Checksum256,
    }
    let twin_with = |name: &str, proofs_limits: Option<&psibase::WasmConfigRow>| -> Twin {
        let mut on = Changing::new(name);
        if let Some(limits) = proofs_limits {
            // Limits a block could have written are written, by the
            // node's own hand, as a block's write leaves them. Others a
            // node holds in no state: they are held by hand around each
            // block (`Chain::hold_proofs_limits_by_hand`).
            let table = psibase::PROOF_WASM_CONFIG_TABLE;
            if psinode_native::native_functions::check_limits(table, limits).is_ok() {
                put_limits(&mut on.chain, table, limits);
            } else {
                on.chain.hold_proofs_limits_by_hand(limits);
            }
        }
        let refusing = stored(
            &mut on.chain,
            &checker("(call $setRetval (i32.const 1) (i32.const 1))"),
        );
        let row = store_code(&mut on.chain, &checker("(nop) (nop)"), 0);
        let removed = on.chain.run(native_remove(&psio::to_key(&row.key())));
        assert_eq!(removed.error_text(), None);
        let tail = wat::parse_str(
            r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func $accept (call $setRetval (i32.const 0) (i32.const 1)))
  (func (export "called") (param i64 i64 i64 i32 i32) (return_call $accept)))"#,
        )
        .unwrap();
        let tail = hash_of(&store_code(&mut on.chain, &tail, 2));
        let wide = stored(
            &mut on.chain,
            &with_memory(
                "3",
                r#"(func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))"#,
                "",
            ),
        );
        let least = wat::parse_str(
            r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func $begin (call $setRetval (i32.const 0) (i32.const 1)))
  (start $begin)
  (func (export "called") (param i64 i64 i64 i32 i32)))"#,
        )
        .unwrap();
        let least = stored(&mut on.chain, &least);
        let flat = wat::parse_str(
            r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 0)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 0))
  (func $begin (call $setRetval (i32.const 0) (i32.const 1)))
  (start $begin)
  (func (export "called") (param i64 i64 i64 i32 i32)))"#,
        )
        .unwrap();
        let flat = stored(&mut on.chain, &flat);
        Twin {
            on,
            refusing,
            gone: hash_of(&row),
            tail,
            wide,
            least,
            flat,
        }
    };
    let one = claim_gas::budget(DEFAULT_PAIR, &[300_000]).unwrap();
    let two = claim_gas::budget(DEFAULT_PAIR, &[300_000, 300_000]).unwrap();
    let proof = || b"a proof".to_vec();
    // The transaction of one claim of the burner, within its budget
    let within = |at: &Twin| {
        claims_trx(
            at.on.chain.head_slot(),
            one,
            &[burns(at.on.burner, BURNER_FIXED)],
            None,
        )
    };
    // The transaction of one claim of the burner with no proof
    let no_proof = |slot: u8, code: psibase::Checksum256| {
        let mut trx = claims_trx(slot, one, &[(code, proof())], None);
        trx.proofs.clear();
        trx
    };
    // The transaction with no claim and one proof
    let stray_proof = |slot: u8| {
        let mut trx = claims_trx(slot, 0, &[], None);
        trx.proofs.push(b"a proof".to_vec());
        trx
    };
    // Pairs a transaction writes: one its budget covers; one whose setup
    // its budget does not cover; and one under which a run that counted
    // 1,273 is over by one (the budget states 1,272 there, the setup is 0)
    let larger = Pair {
        limit: 2_000_000_000,
        setup: 60_000,
    };
    let dear = Pair {
        limit: DEFAULT_PAIR.limit,
        setup: 2_000_000,
    };
    let tight = Pair {
        limit: 4 * 1_048_512,
        setup: 0,
    };
    type Made<'a> = &'a dyn Fn(&Twin) -> Vec<SignedTransaction>;
    // What three nodes answer the block of these transactions: one that
    // takes the producers' word, given the block with its proofs section;
    // the same, given it without; and a node that checks. (`None`:
    // applied.)
    let answers = |name: &str,
                   proofs_limits: Option<&psibase::WasmConfigRow>,
                   transactions: Made|
     -> [Option<String>; 3] {
        let twin = |name: &str| twin_with(name, proofs_limits);
        let mut producer = twin(&format!("claim-budget-norun-{name}-made"));
        let transactions = transactions(&producer);
        let count = transactions.len();
        assert_eq!(
            producer.on.chain.take_block_unchecked(transactions),
            Ok(()),
            "{name}"
        );
        let block = producer.on.chain.last.clone().expect("the block");
        assert_eq!(block.transactions.len(), count, "{name}");
        let answer = |node: &str, block: &psibase::Block, trusts: bool| {
            let mut follower = twin(&format!("claim-budget-norun-{name}-{node}")).on;
            if trusts {
                follower
                    .chain
                    .system_context
                    .trust_producers_for_transaction_proofs();
            }
            let head = follower.chain.head_slot();
            let error = follower.chain.apply_as_the_door_sees_it(block, true).err();
            assert_eq!(
                follower.chain.head_slot() == head,
                error.is_some(),
                "{name}, {node}: a block refused is not applied"
            );
            // THE CLASS OF THE REFUSAL, on every row. Each
            // of these blocks breaks a rule, so its refusal is the
            // BLOCK'S OWN: the kind the block's door marks a block
            // invalid for. The same words in the kind of a failure of the
            // node's own would leave the block untaken, to be tried
            // again, and every comparison of words below would pass.
            if let Some(error) = &error {
                assert!(
                    matches!(error, psinode_native::Error::Other(_)),
                    "{name}, {node}: a rule's refusal is the block's own, not the node's: \
                     {error:?}"
                );
            }
            error.map(|e| e.what())
        };
        [
            answer("with", &block, true),
            answer("without", &block.clone().without_proofs(), true),
            answer("checks", &block, false),
        ]
    };
    let cases: [(&str, Made, [Option<&str>; 3]); 31] = [
        // B1
        (
            "a budget and no claim",
            &|at| vec![claims_trx(at.on.chain.head_slot(), 1, &[], None)],
            [Some(NO_CLAIM); 3],
        ),
        // (and nothing else is asked of a transaction with no claim: not
        // which block it names)
        (
            "no claim, the budget 0, a block not held",
            &|_| vec![claims_trx(UNHELD, 0, &[], None)],
            [None; 3],
        ),
        // B2
        (
            "a claim and the budget 0",
            &|at| {
                vec![claims_trx(
                    at.on.chain.head_slot(),
                    0,
                    &[burns(at.on.burner, BURNER_FIXED)],
                    None,
                )]
            },
            [Some(UNDER_SETUP); 3],
        ),
        // B0, and B0 before B2
        (
            "a claim and a block not held",
            &|at| {
                vec![claims_trx(
                    UNHELD,
                    one,
                    &[burns(at.on.burner, BURNER_FIXED)],
                    None,
                )]
            },
            [Some(NAMES_NO_BLOCK); 3],
        ),
        (
            "a claim, a block not held and the budget 0",
            &|at| {
                vec![claims_trx(
                    UNHELD,
                    0,
                    &[burns(at.on.burner, BURNER_FIXED)],
                    None,
                )]
            },
            [Some(NAMES_NO_BLOCK); 3],
        ),
        // B0a where there is a section to count: without it the claims
        // are all a node has, and the block is the producers' word
        (
            "a claim and no proof",
            &|at| vec![no_proof(at.on.chain.head_slot(), at.on.burner)],
            [Some(SIZES), None, Some(SIZES)],
        ),
        (
            "a proof and no claim",
            &|at| vec![stray_proof(at.on.chain.head_slot())],
            [Some(SIZES), None, Some(SIZES)],
        ),
        // B0 BEFORE B0a, AT THE DOOR OF A BLOCK. One place decides the
        // order of the checks and their words (`before_runs`): the door
        // asks nothing of a transaction before it. So a transaction
        // whose proofs are not as many as its claims AND that names a
        // block not held is refused for the block, by every kind of
        // node. (With no claim and no section there is nothing to ask:
        // B1.)
        (
            "a claim, no proof and a block not held",
            &|at| vec![no_proof(UNHELD, at.on.burner)],
            [Some(NAMES_NO_BLOCK); 3],
        ),
        (
            "a proof, no claim and a block not held",
            &|_| vec![stray_proof(UNHELD)],
            [Some(NAMES_NO_BLOCK), None, Some(NAMES_NO_BLOCK)],
        ),
        // V1 TO V3: the claim names code, and code this chain holds
        (
            "a claim that names no code",
            &|at| {
                vec![claims_trx(
                    at.on.chain.head_slot(),
                    one,
                    &[([0; 32].into(), proof())],
                    None,
                )]
            },
            [Some(NO_CODE); 3],
        ),
        (
            "a claim that names code the chain never held",
            &|at| {
                vec![claims_trx(
                    at.on.chain.head_slot(),
                    one,
                    &[(NEVER_STORED, proof())],
                    None,
                )]
            },
            [Some(NOT_HELD); 3],
        ),
        (
            "a claim that names code the chain held and holds no more",
            &|at| {
                vec![claims_trx(
                    at.on.chain.head_slot(),
                    one,
                    &[(at.gone, proof())],
                    None,
                )]
            },
            [Some(NOT_HELD); 3],
        ),
        // (of each claim: the second)
        (
            "two claims, the second names no code",
            &|at| {
                vec![claims_trx(
                    at.on.chain.head_slot(),
                    two,
                    &[burns(at.on.burner, BURNER_FIXED), ([0; 32].into(), proof())],
                    None,
                )]
            },
            [Some(NO_CODE); 3],
        ),
        // (asked where the full check asks them: after B0, B0a, B2 and
        // B2a to B2d)
        (
            "a claim that names no code and the budget 0",
            &|at| {
                vec![claims_trx(
                    at.on.chain.head_slot(),
                    0,
                    &[([0; 32].into(), proof())],
                    None,
                )]
            },
            [Some(UNDER_SETUP); 3],
        ),
        (
            "a claim that names no code and a block not held",
            &|_| vec![claims_trx(UNHELD, one, &[([0; 32].into(), proof())], None)],
            [Some(NAMES_NO_BLOCK); 3],
        ),
        (
            "a claim that names no code and no proof",
            &|at| vec![no_proof(at.on.chain.head_slot(), [0; 32].into())],
            [Some(SIZES), Some(NO_CODE), Some(SIZES)],
        ),
        // WHAT A RUN ANSWERS is not asked by the node that runs none
        (
            "a claim whose code does not accept",
            &|at| {
                vec![claims_trx(
                    at.on.chain.head_slot(),
                    one,
                    &[(at.refusing, proof())],
                    None,
                )]
            },
            [None, None, Some(NOT_ACCEPTED)],
        ),
        // NOR WHAT LOADING A CODE SAYS, which a node that checks finds
        // with nothing of the code run: bytes with a tail call in them
        // are refused where they are admitted for a claim
        (
            "a claim whose code has a tail call in it",
            &|at| {
                vec![claims_trx(
                    at.on.chain.head_slot(),
                    one,
                    &[(at.tail, proof())],
                    None,
                )]
            },
            [None, None, Some(TAIL_CALL)],
        ),
        // WHAT A RUN USED IS NO BLOCK'S FAULT: the three pages this code
        // is made with cost more than the budget leaves by a producer's
        // count, and the node that checks runs it to its answer
        (
            "a claim whose code is made with more pages than its budget leaves",
            &|at| {
                vec![claims_trx(
                    at.on.chain.head_slot(),
                    one,
                    &[(at.wide, proof())],
                    None,
                )]
            },
            [None; 3],
        ),
        // THE ONE PLACE THE WORDS DIFFER FOR A BLOCK BOTH REFUSE: a run
        // refuses it before the node that checks reaches the rule the
        // other stops at
        (
            "two claims: the first's code does not accept, the second names no code",
            &|at| {
                vec![claims_trx(
                    at.on.chain.head_slot(),
                    two,
                    &[(at.refusing, proof()), ([0; 32].into(), proof())],
                    None,
                )]
            },
            [Some(NO_CODE), Some(NO_CODE), Some(NOT_ACCEPTED)],
        ),
        // (and a transaction within the rules is applied by all three,
        // with one claim and with two)
        (
            "a claim within its budget",
            &|at| vec![within(at)],
            [None, None, None],
        ),
        (
            "two claims within their budget",
            &|at| {
                vec![claims_trx(
                    at.on.chain.head_slot(),
                    two,
                    &[
                        burns(at.on.burner, BURNER_FIXED),
                        burns(at.on.burner, BURNER_FIXED + 1),
                    ],
                    None,
                )]
            },
            [None, None, None],
        ),
        // G6, THE TWO PARTS THAT NEED NO RUN: a transaction that changes
        // the pair has a claim, and its budget covers its setups under the
        // pair it writes
        (
            "no claim, and it changes the pair",
            &|at| vec![at.on.changes(larger, &[], &[], 0)],
            [Some(CHANGE_NO_CLAIM); 3],
        ),
        (
            "a claim, and it changes the pair to one whose setup its budget does not cover",
            &|at| {
                vec![at
                    .on
                    .changes(dear, &[300_000], &[burns(at.on.burner, BURNER_FIXED)], 0)]
            },
            [Some(CHANGE_UNDER_SETUP); 3],
        ),
        // (the two parts that need what the runs used are a producer's,
        // by its own count, and no block is held to them)
        (
            "a claim, and it changes the pair to one its own run is over",
            &|at| {
                vec![at
                    .on
                    .changes(tight, &[300_000], &[burns(at.on.burner, 1_273)], 0)]
            },
            [None; 3],
        ),
        (
            "a claim, and it changes the pair to one its run is within",
            &|at| {
                vec![at
                    .on
                    .changes(tight, &[300_000], &[burns(at.on.burner, 1_272)], 0)]
            },
            [None; 3],
        ),
        // THE SECOND TRANSACTION OF A BLOCK is held as the first is
        (
            "two transactions, the second a budget and no claim",
            &|at| {
                vec![
                    within(at),
                    claims_trx(at.on.chain.head_slot(), 1, &[], None),
                ]
            },
            [Some(NO_CLAIM); 3],
        ),
        (
            "two transactions, the second's claim names no code",
            &|at| {
                vec![
                    within(at),
                    claims_trx(
                        at.on.chain.head_slot(),
                        one,
                        &[([0; 32].into(), proof())],
                        None,
                    ),
                ]
            },
            [Some(NO_CODE); 3],
        ),
        // (what is known of the first transaction's claims is not the
        // second's: the second has none, and changes no pair)
        (
            "two transactions, the second has no claim and changes the pair",
            &|at| vec![within(at), at.on.changes(larger, &[], &[], 0)],
            [Some(CHANGE_NO_CLAIM); 3],
        ),
        (
            "two transactions, the second has a claim and changes the pair",
            &|at| {
                vec![
                    claims_trx(at.on.chain.head_slot(), 0, &[], None),
                    at.on
                        .changes(larger, &[300_000], &[burns(at.on.burner, BURNER_FIXED)], 0),
                ]
            },
            [None; 3],
        ),
        (
            "two transactions within the rules",
            &|at| {
                vec![
                    within(at),
                    claims_trx(
                        at.on.chain.head_slot(),
                        one,
                        &[burns(at.on.burner, BURNER_FIXED + 1)],
                        None,
                    ),
                ]
            },
            [None; 3],
        ),
    ];
    // UNDER OTHER LIMITS FOR PROOFS. First ON A STATE THAT CAME IN
    // UNCHECKED (the row is held by the node's own hand around each
    // block, `Chain::hold_proofs_limits_by_hand`, which says why no state
    // a node holds has it: a block's write of it is held to the ceiling
    // and the floor, and so is every other way in), whose limits for
    // proofs hold a stack the engine's
    // native stack does not allow (B2a), or room for no running code at
    // all (B2b), or more pages than a memory of 32-bit addresses has
    // (B2c), or more than one of these, or less stack than the entry of
    // a claim's code costs (B2d). Each is one row of the chain and constants of
    // the node, no byte of a claim's code: every kind of node asks them
    // of a transaction with claims, after B2 and before V1, and of one
    // with no claim nobody does.
    let mut over_the_ceiling = psibase::WasmConfigRow::default();
    over_the_ceiling.vmOptions.max_stack_bytes = (16 << 20) + 16;
    let mut no_room = psibase::WasmConfigRow::default();
    no_room.numExecutionMemories = 0;
    let mut too_many_pages = psibase::WasmConfigRow::default();
    too_many_pages.vmOptions.max_pages = 65_537;
    let mut all_three = over_the_ceiling.clone();
    all_three.numExecutionMemories = 0;
    all_three.vmOptions.max_pages = 65_537;
    let mut the_last_two = no_room.clone();
    the_last_two.vmOptions.max_pages = 65_537;
    // LESS STACK THAN THE ENTRY OF A CLAIM'S CODE COSTS AT THE LEAST
    // (B2d). The node enters the code a claim names by `called`, whose
    // five parameters it fixes: 32 bytes of the stack, and 16 more as
    // every function costs. Under a stack of less than those 48 no code
    // is entered there, so no claim is accepted, whatever its code: no
    // stack at all, and one byte short. Every kind of node refuses a
    // transaction with claims there, in the words a run would end with,
    // before a claim is looked at (so a claim that names no code is not
    // told so). Asked after B2c.
    let mut no_stack = psibase::WasmConfigRow::default();
    no_stack.vmOptions.max_stack_bytes = 0;
    let mut a_byte_short = psibase::WasmConfigRow::default();
    a_byte_short.vmOptions.max_stack_bytes = 47;
    let mut too_many_pages_and_no_stack = too_many_pages.clone();
    too_many_pages_and_no_stack.vmOptions.max_stack_bytes = 0;
    // Then limits a block MAY write: the 48 and no more. B2d passes, and
    // WHAT A CLAIM COMES TO THERE IS ITS CODE'S: one whose functions cost
    // no more is accepted by every kind of node; the burner, whose
    // `called` has operands, is refused where that function is entered,
    // with the function's cost: a refusal of the run, so the two kinds of
    // node differ, as declared.
    let mut the_floor = psibase::WasmConfigRow::default();
    the_floor.vmOptions.max_stack_bytes = 48;
    // And limits a block may write UNDER WHICH NO CLAIM IS ACCEPTED,
    // WHATEVER ITS CODE, AS IT IS TODAY: a memory of no page. Nothing
    // that reads only the limits refuses there. What refuses reads the
    // code or runs it: admission, of a module whose memory declares a
    // page; and of one that declares none the run, which cannot hand the
    // node the one byte of its memory that accepts. So a node that
    // checks refuses every transaction with a claim whose code the chain
    // holds, and a node that loads no code executes the block. OPEN
    // (4.3, "Limits a block may write under which no claim is
    // accepted"): the rule that closes it turns these rows.
    let mut no_pages = psibase::WasmConfigRow::default();
    no_pages.vmOptions.max_pages = 0;
    let with_a_claim: Made = &|at| vec![within(at)];
    let with_a_claim_and_the_budget_0: Made = &|at| {
        vec![claims_trx(
            at.on.chain.head_slot(),
            0,
            &[burns(at.on.burner, BURNER_FIXED)],
            None,
        )]
    };
    let with_a_claim_that_names_no_code: Made = &|at| {
        vec![claims_trx(
            at.on.chain.head_slot(),
            one,
            &[([0; 32].into(), proof())],
            None,
        )]
    };
    // (the code the chain held and holds no more)
    let with_a_claim_of_code_not_held: Made = &|at| {
        vec![claims_trx(
            at.on.chain.head_slot(),
            one,
            &[(at.gone, proof())],
            None,
        )]
    };
    // (the code admission refuses, for the tail call in it: V4)
    let with_a_claim_of_code_not_admitted: Made = &|at| {
        vec![claims_trx(
            at.on.chain.head_slot(),
            one,
            &[(at.tail, proof())],
            None,
        )]
    };
    let with_no_claim: Made = &|at| vec![claims_trx(at.on.chain.head_slot(), 0, &[], None)];
    let with_a_claim_of_the_least_code: Made = &|at| {
        vec![claims_trx(
            at.on.chain.head_slot(),
            one,
            &[(at.least, proof())],
            None,
        )]
    };
    let with_a_claim_of_code_with_no_page: Made = &|at| {
        vec![claims_trx(
            at.on.chain.head_slot(),
            one,
            &[(at.flat, proof())],
            None,
        )]
    };
    type Limited<'a> = (
        &'a psibase::WasmConfigRow,
        &'a str,
        Made<'a>,
        [Option<&'a str>; 3],
    );
    let under_other_limits: [Limited; 33] = [
        (
            &over_the_ceiling,
            "a stack over the ceiling: a claim within its budget",
            with_a_claim,
            [Some(STACK); 3],
        ),
        (
            &over_the_ceiling,
            "a stack over the ceiling: a claim and the budget 0",
            with_a_claim_and_the_budget_0,
            [Some(UNDER_SETUP); 3],
        ),
        (
            &over_the_ceiling,
            "a stack over the ceiling: a claim that names no code",
            with_a_claim_that_names_no_code,
            [Some(STACK); 3],
        ),
        (
            &over_the_ceiling,
            "a stack over the ceiling: a claim that names code the chain does not hold",
            with_a_claim_of_code_not_held,
            [Some(STACK); 3],
        ),
        (
            &over_the_ceiling,
            "a stack over the ceiling: no claim",
            with_no_claim,
            [None; 3],
        ),
        (
            &no_room,
            "room for no code: a claim within its budget",
            with_a_claim,
            [Some(NO_ROOM); 3],
        ),
        (
            &no_room,
            "room for no code: a claim and the budget 0",
            with_a_claim_and_the_budget_0,
            [Some(UNDER_SETUP); 3],
        ),
        (
            &no_room,
            "room for no code: a claim that names no code",
            with_a_claim_that_names_no_code,
            [Some(NO_ROOM); 3],
        ),
        (
            &no_room,
            "room for no code: a claim that names code the chain does not hold",
            with_a_claim_of_code_not_held,
            [Some(NO_ROOM); 3],
        ),
        (
            &no_room,
            "room for no code: no claim",
            with_no_claim,
            [None; 3],
        ),
        (
            &too_many_pages,
            "more pages than a memory has: a claim within its budget",
            with_a_claim,
            [Some(PAGES); 3],
        ),
        (
            &too_many_pages,
            "more pages than a memory has: a claim that names no code",
            with_a_claim_that_names_no_code,
            [Some(PAGES); 3],
        ),
        (
            &too_many_pages,
            "more pages than a memory has: a claim that names code the chain does not hold",
            with_a_claim_of_code_not_held,
            [Some(PAGES); 3],
        ),
        // (B2a is asked before B2b, and B2b before B2c)
        (
            &all_three,
            "all three: a claim within its budget",
            with_a_claim,
            [Some(STACK); 3],
        ),
        (
            &the_last_two,
            "room for no code and more pages than a memory has: a claim within its budget",
            with_a_claim,
            [Some(NO_ROOM); 3],
        ),
        (
            &no_stack,
            "no stack: a claim within its budget",
            with_a_claim,
            [Some(OVERFLOW); 3],
        ),
        (
            &no_stack,
            "no stack: a claim and the budget 0",
            with_a_claim_and_the_budget_0,
            [Some(UNDER_SETUP); 3],
        ),
        (
            &no_stack,
            "no stack: a claim that names no code",
            with_a_claim_that_names_no_code,
            [Some(OVERFLOW); 3],
        ),
        (
            &no_stack,
            "no stack: a claim that names code the chain does not hold",
            with_a_claim_of_code_not_held,
            [Some(OVERFLOW); 3],
        ),
        (&no_stack, "no stack: no claim", with_no_claim, [None; 3]),
        (
            &a_byte_short,
            "a stack one byte short of the entry: a claim within its budget",
            with_a_claim,
            [Some(OVERFLOW); 3],
        ),
        (
            &a_byte_short,
            "a stack one byte short of the entry: a claim of the least code",
            with_a_claim_of_the_least_code,
            [Some(OVERFLOW); 3],
        ),
        (
            &a_byte_short,
            "a stack one byte short of the entry: a claim that names no code",
            with_a_claim_that_names_no_code,
            [Some(OVERFLOW); 3],
        ),
        // (nor is a claim told that admission refuses its code: under
        // the default limits the node that checks says so, the case `a
        // claim whose code has a tail call in it` above)
        (
            &a_byte_short,
            "a stack one byte short of the entry: a claim whose code admission refuses",
            with_a_claim_of_code_not_admitted,
            [Some(OVERFLOW); 3],
        ),
        // (B2c is asked before B2d)
        (
            &too_many_pages_and_no_stack,
            "more pages than a memory has and no stack: a claim within its budget",
            with_a_claim,
            [Some(PAGES); 3],
        ),
        (
            &the_floor,
            "the stack of the entry and no more: a claim within its budget",
            with_a_claim,
            [None, None, Some(OVERFLOW)],
        ),
        (
            &the_floor,
            "the stack of the entry and no more: a claim of the least code",
            with_a_claim_of_the_least_code,
            [None; 3],
        ),
        (
            &the_floor,
            "the stack of the entry and no more: a claim that names no code",
            with_a_claim_that_names_no_code,
            [Some(NO_CODE); 3],
        ),
        (
            &the_floor,
            "the stack of the entry and no more: a claim that names code the chain does not hold",
            with_a_claim_of_code_not_held,
            [Some(NOT_HELD); 3],
        ),
        // (limits a block may write, under which no claim is accepted:
        // OPEN, pinned as it is)
        (
            &no_pages,
            "no pages: a claim within its budget",
            with_a_claim,
            [None, None, Some(NO_PAGES)],
        ),
        (
            &no_pages,
            "no pages: a claim of the least code",
            with_a_claim_of_the_least_code,
            [None, None, Some(NO_PAGES)],
        ),
        (
            &no_pages,
            "no pages: a claim whose code has a memory of no page",
            with_a_claim_of_code_with_no_page,
            [None, None, Some(NO_MEMORY)],
        ),
        (
            &no_pages,
            "no pages: a claim that names code the chain does not hold",
            with_a_claim_of_code_not_held,
            [Some(NOT_HELD); 3],
        ),
    ];
    let rows = cases
        .iter()
        .map(|(name, transactions, expected)| (None, name, transactions, expected))
        .chain(
            under_other_limits
                .iter()
                .map(|(limits, name, transactions, expected)| {
                    (Some(*limits), name, transactions, expected)
                }),
        )
        .enumerate();
    // Every case is asked before any is judged, so that a node that skips
    // a rule shows every block it then takes
    let mut differs = Vec::new();
    for (number, (proofs_limits, name, transactions, expected)) in rows {
        let answered = answers(&number.to_string(), proofs_limits, *transactions);
        let answered = answered.each_ref().map(|answer| answer.as_deref());
        if answered != *expected {
            differs.push(format!("{name}: {answered:?}, expected {expected:?}"));
        }
    }
    assert!(
        differs.is_empty(),
        "with the proofs section, without it, a node that checks:\n{}",
        differs.join("\n")
    );
}

/// LIMITS ARE NOT WRITTEN WITH LESS STACK THAN AN ENTRY UNDER THEM COSTS
/// AT THE LEAST (4.3, B2d). A function costs 16 bytes of `max_stack_bytes`
/// and what its parameters, locals and operands take, and the node enters
/// code by functions whose parameters it fixes. Under the limits for
/// proofs that is `called`, with five parameters of 32 bytes together: 48
/// at the least. Under the limits for services a transaction is entered
/// by `processTransaction`, with two of 4 bytes: 24 at the least (`serve`,
/// `recv` and `close` have the same type, and `called` costs more). Under
/// a stack of less no entry is entered, whatever the code is: no claim is
/// accepted, and no transaction runs, not the one that would mend the
/// limits. A put of either row with less is refused in words of its own,
/// and the row stays as it was. With exactly its floor it is written:
/// what a code's own functions cost above that is the code's, and a run
/// says it. So this chain's next run, which enters a service by `called`,
/// ends there.
///
/// A ROW WITH TWO FAULTS IS REFUSED IN THE WORDS OF THE ONE ASKED FIRST,
/// and the order is the rule's, since every node has to give the same
/// words: the count of execution memories, then each member's ceiling,
/// then for proofs the ceiling of their pages and that of their table,
/// then the floor of the stack. So no stack with 65,537 pages is refused
/// for its pages, no stack with no execution memory for its memories,
/// and for proofs no stack with 513 pages for the pages and no stack
/// with a table of 8,193 elements for the table.
#[test]
fn limits_are_not_written_with_less_stack_than_an_entry_costs() {
    let mut chain = Chain::new("limits-stack-floor");
    chain.set_privileged(true);
    let held = |chain: &Chain, table: psibase::NativeTable| {
        chain
            .block()
            .db
            .kv_get::<psibase::WasmConfigRow, _>(
                psibase::WasmConfigRow::DB,
                &psibase::WasmConfigRow::key(table),
            )
            .unwrap()
    };
    let put = |chain: &mut Chain, table: psibase::NativeTable, stack: u32| {
        let mut limits = psibase::WasmConfigRow::default();
        limits.vmOptions.max_stack_bytes = stack;
        let key = psio::to_key(&psibase::WasmConfigRow::key(table));
        let answer = chain.run(native_put(&key, &psio::to_pssz(&limits)));
        (answer.error_text(), limits)
    };
    // (the limits for services last: under them this chain runs nothing
    // more)
    for (table, floor) in [
        (psibase::PROOF_WASM_CONFIG_TABLE, 48),
        (psibase::TRANSACTION_WASM_CONFIG_TABLE, 24),
    ] {
        let before = held(&chain, table);
        for stack in [0, 1, floor - 1] {
            assert_eq!(
                put(&mut chain, table, stack).0,
                Some(format!(
                    "wasm configuration: max_stack_bytes is {stack}, under its floor of {floor}"
                )),
                "table {table}"
            );
            assert_eq!(held(&chain, table), before, "table {table}: {stack}");
        }
        // TWO FAULTS IN ONE ROW, the second of them no stack: which
        // words win
        let no_stack_and = |change: &dyn Fn(&mut psibase::WasmConfigRow)| {
            let mut limits = psibase::WasmConfigRow::default();
            limits.vmOptions.max_stack_bytes = 0;
            change(&mut limits);
            limits
        };
        let mut two_faults = vec![
            (
                no_stack_and(&|limits| limits.vmOptions.max_pages = 65_537),
                "wasm configuration: max_pages is 65537, above its ceiling of 65536",
            ),
            (
                no_stack_and(&|limits| limits.numExecutionMemories = 0),
                "numExecutionMemories too small for a service to run",
            ),
        ];
        if table == psibase::PROOF_WASM_CONFIG_TABLE {
            two_faults.push((
                no_stack_and(&|limits| limits.vmOptions.max_pages = 513),
                "wasm configuration for proofs: max_pages is 513, above its ceiling of 512",
            ));
            two_faults.push((
                no_stack_and(&|limits| limits.vmOptions.max_table_elements = 8_193),
                "wasm configuration for proofs: max_table_elements is 8193, above its ceiling \
                 of 8192",
            ));
        }
        for (limits, words) in two_faults {
            let key = psio::to_key(&psibase::WasmConfigRow::key(table));
            let answer = chain.run(native_put(&key, &psio::to_pssz(&limits)));
            assert_eq!(answer.error_text().as_deref(), Some(words), "table {table}");
            assert_eq!(held(&chain, table), before, "table {table}: {words}");
        }
        let (answer, limits) = put(&mut chain, table, floor);
        assert_eq!(answer, None, "table {table}");
        assert_eq!(held(&chain, table), Some(limits), "table {table}");
    }
    let (answer, _) = put(&mut chain, psibase::TRANSACTION_WASM_CONFIG_TABLE, 65_536);
    assert_eq!(answer.as_deref(), Some("stack overflow"));
}

/// LIMITS FOR PROOFS THAT DO NOT DECODE REFUSE A TRANSACTION WITH A CLAIM
/// ON EVERY KIND OF NODE, IN THE SAME WORDS (4.3, "What a node that checks
/// can refuse before a claim's code runs"). Preparing the run of a claim's
/// code reads that row before anything of a code is looked for
/// (`TransactionContext::prepare`), so a node that checks refuses there
/// at the latest; B2a to B2d are asked of the row as the same read gives
/// it, before any run, and so a node that loads no code of a claim
/// refuses too. No block writes such a row: it is put here by the node's
/// own hand. A transaction with no claim is not asked.
#[test]
fn limits_for_proofs_that_do_not_decode_refuse_a_claim_on_every_kind_of_node() {
    use psibase::claim_gas::{self, DEFAULT_PAIR};
    let one = claim_gas::budget(DEFAULT_PAIR, &[300_000]).unwrap();
    let mut chain = Chain::running("claim-budget-limits-undecoded");
    let burner = stored(&mut chain, &burner());
    let trx = claims_trx(chain.head_slot(), one, &[burns(burner, BURNER_FIXED)], None);
    let none = claims_trx(chain.head_slot(), 0, &[], None);
    // What the two kinds of node answer a transaction: a node that checks,
    // and one that loads no code of a claim
    let answers = |chain: &Chain, trx: &SignedTransaction| {
        let checks = chain.check_proofs(trx).map(|_| ());
        let loads_none = chain
            .proofs_block()
            .check_before_runs(trx.transaction.bytes(), Some(trx.proofs.len()))
            .map_err(|e| e.what());
        (checks, loads_none)
    };
    assert_eq!(answers(&chain, &trx), (Ok(()), Ok(())));
    // The row, by the node's own hand, on the state of the head
    let bc = chain.block();
    let key = psibase::WasmConfigRow::key(psibase::PROOF_WASM_CONFIG_TABLE);
    bc.db
        .kv_put_raw(psibase::WasmConfigRow::DB, &psio::to_key(&key), &[0xff])
        .unwrap();
    let status: psibase::StatusRow = bc
        .db
        .kv_get(psibase::StatusRow::DB, &psibase::status_key())
        .unwrap()
        .unwrap();
    let head = status.head.expect("a head").blockId;
    chain.revision = bc.write_session_revision(&head).unwrap();
    let (checks, loads_none) = answers(&chain, &trx);
    assert!(
        matches!(&checks, Err(why) if why.starts_with("row does not decode")),
        "{checks:?}"
    );
    assert_eq!(loads_none, checks);
    assert_eq!(answers(&chain, &none), (Ok(()), Ok(())));
}

/// A NODE THAT RUNS NO CODE OF A CLAIM HOLDS A BUDGET TO THE PAIR IN FORCE
/// AT THE BLOCK THE TRANSACTION NAMES, as every node does (4.3, B2; 4.2).
/// On chains whose pair a block changed, one budget covers a claim's setup
/// under the pair written and none under the pair before it. The
/// transaction that names the block of the change is applied by all three
/// nodes; the same transaction naming the block before it is refused by
/// all three, by B2.
#[test]
fn a_node_that_runs_no_code_of_a_claim_holds_a_budget_to_the_pair_at_the_block_named() {
    use psibase::claim_gas::{self, Pair, DEFAULT_PAIR};
    const UNDER_SETUP: &str = "the budget is under the setup of its claims";
    let written = Pair {
        limit: 2_000_000_000,
        setup: 60_000,
    };
    // The chains, alike: each one's last block changed the pair. With the
    // chain, the slot of the block before that one.
    let twin = |name: &str| -> (Changing, u8) {
        let mut on = Changing::new(name);
        let before = on.chain.head_slot();
        let changing = on.changes(written, &[300_000], &[burns(on.burner, BURNER_FIXED)], 0);
        assert_eq!(on.chain.take(changing), Ok(()));
        assert_eq!(claim_gas_read(&on.chain).unwrap().current, written);
        (on, before)
    };
    // What covers one setup and 300,000 more under the pair written states
    // less than one setup of the pair before
    let budget = claim_gas::budget(written, &[300_000]).unwrap();
    assert!(claim_gas::gas(DEFAULT_PAIR.limit, budget) < DEFAULT_PAIR.setup);
    for (names, expected) in [("the change", None), ("before", Some(UNDER_SETUP))] {
        let (mut producer, before) = twin(&format!("claim-budget-pair-named-{names}-made"));
        let slot = match names {
            "before" => before,
            _ => producer.chain.head_slot(),
        };
        assert_ne!(before, producer.chain.head_slot());
        let trx = claims_trx(slot, budget, &[burns(producer.burner, BURNER_FIXED)], None);
        assert_eq!(producer.chain.take_block_unchecked(vec![trx]), Ok(()));
        let block = producer.chain.last.clone().expect("the block");
        for (node, trusts, section) in [
            ("with", true, true),
            ("without", true, false),
            ("checks", false, true),
        ] {
            let (mut follower, _) = twin(&format!("claim-budget-pair-named-{names}-{node}"));
            if trusts {
                follower
                    .chain
                    .system_context
                    .trust_producers_for_transaction_proofs();
            }
            let block = if section {
                block.clone()
            } else {
                block.clone().without_proofs()
            };
            assert_eq!(
                follower.chain.apply(&block, true).err().as_deref(),
                expected,
                "naming {names}, {node}"
            );
        }
    }
}

/// The account of [`counts_calls`] on a node that has it.
fn counter() -> AccountNumber {
    "x-count".parse().unwrap()
}

/// A SERVICE OF A NODE THAT COUNTS ITS CALLS, for a node's callbacks
/// ([`Node::with_pre_check`]). It answers nothing. Each call leaves a row
/// of the node's own `subjective` database:
///
/// * called by the method `refused`, the row `refusal` holds what the
///   call was given (the last one);
/// * called by any other method, the row `calls` is one byte longer, so
///   it is as many bytes long as there were calls. (A put that writes
///   only where there is no row answers the size of the row there is.)
fn counts_calls() -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "checkoutSubjective" (func $checkout))
  (import "env" "commitSubjective" (func $commit (result i32)))
  (memory (export "memory") 2)
  (data (i32.const 16) "calls")
  (data (i32.const 32) "refusal")
  ;; (what a call is given is placed in the second page)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 65536))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64) (param $at i32) (param $size i32)
    (local $rows i32) (local $was i64)
    (call $checkout)
    (local.set $rows
      (call $kvOpen (i32.const {subjective}) (i32.const 0) (i32.const 0) (i32.const 3)))
    (if (i64.eq (local.get $method) (i64.const {refused}))
      (then
        (drop (call $kvPut (local.get $rows) (i32.const 32) (i32.const 7)
          (local.get $at) (local.get $size) (i32.const 0))))
      (else
        (local.set $was (call $kvPut (local.get $rows) (i32.const 16) (i32.const 5)
          (i32.const 1024) (i32.const 0) (i32.const 1)))
        (if (i64.lt_s (local.get $was) (i64.const 0))
          (then (local.set $was (i64.const 0))))
        (drop (call $kvPut (local.get $rows) (i32.const 16) (i32.const 5)
          (i32.const 1024)
          (i32.add (i32.wrap_i64 (local.get $was)) (i32.const 1))
          (i32.const 0)))))
    (if (i32.eqz (call $commit)) (then unreachable))))"#,
        subjective = psibase::DbId::Subjective as u32,
        refused = MethodNumber::from("refused").value as i64,
    ))
    .unwrap()
}

/// The transaction that names [`counter`] as the service a node tells of
/// a transaction it refused (the chain's row: every node of the chain has
/// it, and a node without that service tells nobody).
fn tells_of_refusals() -> SignedTransaction {
    let told = psibase::NotifyRow {
        type_: psibase::notify_type::REJECT_TRANSACTION,
        actions: vec![Action {
            service: counter(),
            method: MethodNumber::from("refused"),
            ..Default::default()
        }],
    };
    claims_trx(
        0,
        0,
        &[],
        Some(native_put(
            &psio::to_key(&told.key()),
            &psio::to_pssz(&told),
        )),
    )
}

/// A NODE AS IT RUNS: a store and the fork database over it (`ForkDb`),
/// the path every block a node makes or is given takes. Its chain's first
/// block has the `transact` that runs the script a transaction holds
/// ([`runs_transact`]) and the conformance service with the privilege, so
/// a transaction of [`claims_trx`] does on it what it does on a chain of
/// [`Chain::running`].
struct Node {
    system_context: Rc<SystemContext>,
    db: psinode_native::fork_db::ForkDb,
    /// The last field: the folder is removed once the database in it is
    /// closed.
    _scratch: Scratch,
}

impl Node {
    /// A node with nothing: it makes the chain's first block
    /// ([`produce`](Self::produce)) or is given it.
    fn new(name: &str) -> Node {
        Node::with_cache(name, WasmCache::new(16, None).unwrap())
    }

    /// The same, with this cache of modules.
    fn with_cache(name: &str, wasm_cache: WasmCache) -> Node {
        let scratch = Scratch::new(name);
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::CreateNew,
        )
        .unwrap();
        let system_context = Rc::new(SystemContext::new(shared, wasm_cache));
        let mut db = psinode_native::fork_db::ForkDb::new(system_context.clone()).unwrap();
        db.set_term(1);
        Node {
            system_context,
            db,
            _scratch: scratch,
        }
    }

    /// THIS NODE WITH A PRE-CHECK OF ITS OWN: [`counts_calls`] as a
    /// service of the node (not of the chain), named by the node's row
    /// as its `preverifyTransaction` callback, which
    /// `BlockContext::call_preverify` asks for what a pre-check left of
    /// a transaction's proofs. It answers that it left nothing, and
    /// counts that it was asked ([`pre_checks`](Self::pre_checks)).
    fn with_pre_check(self) -> Node {
        use psibase::{CodeByHashRow, DbId, NotifyRow};
        let by_hash = CodeByHashRow::of_module(&counts_calls(), 0, 0);
        let code = CodeRow {
            codeNum: counter(),
            flags: CodeRow::IS_PRIVILEGED,
            codeHash: by_hash.codeHash,
            vmType: 0,
            vmVersion: 0,
        };
        let asked = NotifyRow {
            type_: psibase::notify_type::PREVERIFY_TRANSACTION,
            actions: vec![Action {
                service: counter(),
                method: MethodNumber::from("precheck"),
                ..Default::default()
            }],
        };
        for (key, value) in [
            (psio::to_key(&code.key()), psio::to_pssz(&code)),
            (psio::to_key(&by_hash.key()), psio::to_pssz(&by_hash)),
            (psio::to_key(&asked.key()), psio::to_pssz(&asked)),
        ] {
            self.system_context
                .shared_database
                .kv_put_subjective(self.db.writer(), DbId::NativeSubjective, &key, &value)
                .unwrap();
        }
        self
    }

    /// A row [`counts_calls`] left on this node.
    fn counted(&self, key: &[u8]) -> Option<Vec<u8>> {
        self.system_context
            .shared_database
            .kv_get_subjective(self.db.writer(), psibase::DbId::Subjective, key)
            .unwrap()
    }

    /// How many times this node's pre-check was asked.
    fn pre_checks(&self) -> usize {
        self.counted(b"calls").map_or(0, |row| row.len())
    }

    /// What the last transaction this node told [`counter`] it refused
    /// was refused with ([`tells_of_refusals`]).
    fn last_refusal(&self) -> Option<String> {
        let told = self.counted(b"refusal")?;
        let (_id, trace): (psibase::Checksum256, TransactionTrace) =
            psio::from_pssz(&told).expect("an id and a trace");
        Some(trace.error_text().expect("a refusal has its words"))
    }

    /// The `refBlockIndex` that names this node's head.
    fn head_slot(&self) -> u8 {
        psibase::recent_block_slots(self.db.get_head_state().block_num()).0
    }

    /// THE NEXT BLOCK, MADE BY THIS NODE AS ITS PRODUCER (the chain's
    /// first block where it has none). `queued` are taken as a producer
    /// takes a transaction from its queue (`ForkDb::push_transaction`: the
    /// check of all its proofs under its budget, then its run), and one
    /// the check refuses is not in the block. `unchecked` are then run in
    /// the block with no check, as a producer that does not hold to the
    /// rules could (what is said of each: `Chain::take_block_unchecked`).
    fn produce(
        &mut self,
        queued: Vec<SignedTransaction>,
        unchecked: Vec<SignedTransaction>,
    ) -> psibase::SignedBlock {
        use psinode_native::block_context::ProofsChecked;
        let head = self.db.get_head_state().block_num();
        let time = psibase::block_time_from_seconds(1_800_000_000 + i64::from(head)).unwrap();
        self.db
            .start_block(
                time,
                "prod".parse().unwrap(),
                1,
                if head < 2 { 0 } else { head },
            )
            .unwrap();
        let bc = self.db.get_block_context().expect("a block").clone();
        if head < 2 {
            let run_modes = CodeRow::ALLOW_SUBJECTIVE_MODE | CodeRow::ALLOW_CALLBACK_MODE;
            let data = GenesisActionData {
                debug: None,
                memo: String::new(),
                services: vec![
                    GenesisService::of_module(
                        psibase::TRANSACTION_SERVICE,
                        CodeRow::IS_PRIVILEGED,
                        1,
                        &runs_transact(),
                    ),
                    GenesisService::of_module(
                        conf(),
                        CodeRow::IS_PRIVILEGED | CodeRow::IS_VERIFY | run_modes,
                        1,
                        CONFORMANCE_WASM,
                    ),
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
            let genesis = SignedTransaction {
                transaction: psio::pssz::Nested::new(&transaction).unwrap(),
                proofs: Vec::new(),
                subjectiveData: None,
            };
            let (trace, result) = bc.push_transaction(genesis, true, true);
            result.unwrap_or_else(|e| panic!("genesis: {e}\n{trace}"));
        }
        for trx in queued {
            self.db.push_transaction(trx).unwrap();
        }
        for trx in unchecked {
            let claims = psio::from_pssz::<Transaction>(trx.transaction.bytes())
                .map_or(0, |t| t.claims.len());
            let said = ProofsChecked {
                id: psibase::sha256(trx.transaction.bytes()),
                gas: 0,
                budget: 0xffff,
                runs: vec![psibase::claim_gas::Run::default(); claims.max(1)],
            };
            let (trace, result) = bc.push_transaction_checked(trx, said, true, true);
            result.unwrap_or_else(|e| panic!("a transaction run unchecked: {e}\n{trace}"));
        }
        drop(bc);
        let state = self.db.finish_block().expect("a block");
        let stored = self.db.get(state.block_id()).unwrap().expect("the block");
        (*stored.block).clone()
    }

    /// THIS NODE IS GIVEN A BLOCK ANOTHER NODE MADE, by the way a node
    /// takes every block (`ForkDb::insert_block`, then the switch to the
    /// best block it holds, which executes it). With how many runs of a
    /// claim were begun for it (`claim_work` of this thread): `None`, the
    /// block is its head.
    ///
    /// Otherwise the block is refused. WHAT THE NODE'S OWN TWO CALLS
    /// ANSWER FOR A REFUSED BLOCK HAS NO WORDS IN IT: the block is taken
    /// in, the switch executes it, marks it invalid, stays on the head it
    /// had and answers as for any switch; the reason goes to the log.
    /// That much is asserted of them here. The WORDS are had by executing
    /// the block once more on that head by the function the switch ran
    /// for it (`fork_db::execute_block`), after the runs were counted.
    fn given(&mut self, block: &psibase::SignedBlock) -> (Option<String>, u64) {
        use psinode_native::block_context::claim_work;
        let head = *self.db.get_head_state().block_id();
        let id = psibase::block_id(&block.block.header);
        let before = claim_work().runs;
        let inserted = self.db.insert_block(block.clone()).map(|_| ());
        let switched = self.db.async_switch_fork(&mut |_, _| Ok(())).map(|_| ());
        let runs = claim_work().runs - before;
        if *self.db.get_head_state().block_id() == id {
            assert_eq!(inserted.map_err(|e| e.to_string()), Ok(()));
            assert_eq!(switched.map_err(|e| e.to_string()), Ok(()));
            return (None, runs);
        }
        assert_eq!(*self.db.get_head_state().block_id(), head);
        assert_eq!(inserted.map_err(|e| e.to_string()), Ok(()));
        assert_eq!(
            switched.map_err(|e| e.to_string()),
            Ok(()),
            "the switch goes on with the head it had"
        );
        assert!(
            self.db.get_state(&id).is_some_and(|state| state.invalid),
            "the switch marked the block invalid"
        );
        let prev = self.db.get_head_state().clone();
        let failure = psinode_native::fork_db::execute_block(
            &self.system_context,
            self.db.writer(),
            &prev,
            block,
        )
        .err()
        .expect("a block that did not become the head is refused");
        (Some(failure.error.to_string()), runs)
    }
}

/// A NODE THAT CANNOT MAKE ITS ENGINES FOR CLAIMS LEAVES A BLOCK WITH A
/// CLAIM UNTAKEN: IT DOES NOT CALL THE BLOCK INVALID (4.3, line 14 of
/// "What a node that checks can refuse before a claim's code runs"). The
/// failure is the node's own and says nothing of the block. A node that
/// marked such a block invalid would refuse a good block with everything
/// built on it, and every block with a claim after it the same way, since
/// the failure is kept for the process: it would leave its chain for a
/// fault of its own.
///
/// One good block with a claim, made by a producer that checked it, is
/// given on the path a node takes every block by (`ForkDb`) to three
/// nodes that hold the chain before it:
///
/// * a node that checks, with its engines: the block is its head;
/// * a node that takes the producers' word, without the engines for
///   claims: its head too (it loads no code of a claim and asks for no
///   engine for one);
/// * a node that checks, without them: the block is not its head, IS NOT
///   MARKED INVALID, and is the block the node holds as one it could not
///   take (`ForkDb::untaken`, to be tried again), with what making the
///   engines said.
///
/// COMPILED WITH THE FEATURE `test-faults` ONLY, as the other tests of a
/// planted failure are: the cache whose engines for claims cannot be made
/// (`WasmCache::new_without_claim_engines_for_test`) is behind it, so
/// that a node as it is built has no way to make one. A run of this
/// crate's tests without the feature does not have it; a run of the
/// workspace with `psinode`'s `crash-points` has it, and so has
/// `cargo test -p psinode-native --features test-faults`.
///
/// NOT A TEST OF ITS OWN: `every_block_a_node_is_given_is_held_to_the_rules_that_need_no_run`
/// runs it first, on its own thread, before it opens a store. A store
/// reserves a great range of addresses for as long as it is open, the
/// tests of this file run side by side in one process, and a process
/// that has no addresses left for an instance's memory ends
/// (`node_failure` in psizam/src/engine/cache.rs). As a test of its own
/// this one held a store while the first tests of the file all opened
/// theirs, and the program ended so in three runs of five; without it,
/// in none of five. Run from a test that is there in every build it
/// adds no thread that holds a store.
///
/// THIS IS A STOPGAP. The cure is that a store a test opens does not
/// reserve what a node's store reserves
/// (https://github.com/gofractally/psibase/issues/3375); with it this
/// is a test of its own again.
#[cfg(feature = "test-faults")]
fn a_node_that_cannot_make_its_engines_for_claims_leaves_a_block_untaken() {
    use psibase::claim_gas::{self, DEFAULT_PAIR};
    const WHY: &str = "the system has no room for the engines for claims";
    let one = claim_gas::budget(DEFAULT_PAIR, &[300_000]).unwrap();
    let burner_row = psibase::CodeByHashRow::of_module(&burner(), 0, 0);
    let stores = claims_trx(
        0,
        0,
        &[],
        Some(native_put(
            &psio::to_key(&burner_row.key()),
            &psio::to_pssz(&burner_row),
        )),
    );
    // ONE NODE AT A TIME, for the same cause as this is no test of its
    // own: the producer's store is closed once its blocks are made, and
    // each node's before the next is opened.
    let (first, second, third) = {
        let mut producer = Node::new("claim-engines-unmade-made");
        let first = producer.produce(Vec::new(), Vec::new());
        let second = producer.produce(vec![stores], Vec::new());
        // (taken from the producer's queue: checked, its claim's code run)
        let with_a_claim = claims_trx(
            producer.head_slot(),
            one,
            &[burns(hash_of(&burner_row), BURNER_FIXED)],
            None,
        );
        let third = producer.produce(vec![with_a_claim], Vec::new());
        (first, second, third)
    };
    assert_eq!(third.block.transactions.len(), 1 + 1);
    let id = psibase::block_id(&third.block.header);
    // A node that holds the chain before the block, and is given it
    let given = |name: &str, engines: bool, trusts: bool| -> Node {
        let cache = if engines {
            WasmCache::new(16, None)
        } else {
            WasmCache::new_without_claim_engines_for_test(16, WHY)
        };
        let mut node = Node::with_cache(name, cache.unwrap());
        if trusts {
            node.system_context.trust_producers_for_transaction_proofs();
        }
        for block in [&first, &second] {
            assert_eq!(node.given(block), (None, 0), "{name}");
        }
        assert_eq!(
            node.db
                .insert_block(third.clone())
                .map(|_| ())
                .map_err(|e| e.to_string()),
            Ok(()),
            "{name}"
        );
        assert_eq!(
            node.db
                .async_switch_fork(&mut |_, _| Ok(()))
                .map(|_| ())
                .map_err(|e| e.to_string()),
            Ok(()),
            "{name}"
        );
        node
    };
    for (name, engines, trusts) in [
        ("claim-engines-unmade-whole", true, false),
        ("claim-engines-unmade-trusts", false, true),
    ] {
        let node = given(name, engines, trusts);
        assert_eq!(*node.db.get_head_state().block_id(), id, "{name}");
        assert!(node.db.untaken().is_none(), "{name}");
    }
    let node = given("claim-engines-unmade-checks", false, false);
    assert_eq!(
        *node.db.get_head_state().block_id(),
        psibase::block_id(&second.block.header),
        "a block the node could not check is not its head"
    );
    assert!(
        !node.db.get_state(&id).expect("the block is held").invalid,
        "a block the node could not check is not an invalid block"
    );
    let untaken = node.db.untaken().expect("the block is one to try again");
    assert_eq!(untaken.id, id);
    assert!(untaken.error.contains(WHY), "{}", untaken.error);
}

/// THE RULES THAT NEED NO RUN, ON THE PATH A NODE TAKES EVERY BLOCK BY
/// (4.3, "A node that runs no code of a claim"; `ForkDb`, which runs
/// `fork_db::validate_transaction_signatures` for a block it is given and
/// `ForkDb::push_transaction` for one it makes). The test above holds the
/// rules themselves, by its own copy of that sequence; this holds that the
/// node's own sequence asks them, of a node that checks and of one that
/// takes the producers' word, and that the second RUNS NO CODE OF A CLAIM
/// (`claim_work`, which counts the runs of this thread). A refused block
/// is seen refused by what the node's own calls did with it (not its
/// head, marked invalid); the words are from a second execution
/// (`Node::given`).
#[test]
fn every_block_a_node_is_given_is_held_to_the_rules_that_need_no_run() {
    use psibase::claim_gas::{self, Pair, DEFAULT_PAIR};
    use psinode_native::block_context::claim_work;
    // The other side of the question, on the same path: a failure that is
    // the node's own refuses no block. (Run here and not as a test of its
    // own: see there. Its stores are closed before this test opens one.)
    #[cfg(feature = "test-faults")]
    a_node_that_cannot_make_its_engines_for_claims_leaves_a_block_untaken();
    const NO_CLAIM: &str = "a transaction with no claim states the budget 0";
    const NO_CODE: &str = "a transaction's claim names no code";
    const NOT_HELD: &str = "the claim names code this chain does not hold";
    const CHANGE_NO_CLAIM: &str = "a transaction with no claim does not change the claim gas pair";
    const NOT_ACCEPTED: &str = "the claim's code did not accept the proof";
    let one = claim_gas::budget(DEFAULT_PAIR, &[300_000]).unwrap();
    let burner_row = psibase::CodeByHashRow::of_module(&burner(), 0, 0);
    let refusing_row = psibase::CodeByHashRow::of_module(
        &checker("(call $setRetval (i32.const 1) (i32.const 1))"),
        0,
        0,
    );
    let (burner_id, refusing_id) = (hash_of(&burner_row), hash_of(&refusing_row));
    // The chain so far, as its producer made it: the first block, and one
    // whose transactions store the code of the two checkers (taken from
    // the producer's queue: neither has a claim). The first transaction of
    // every block a producer makes after the first is the node's own, for
    // the start of the block: what a test gives is the second and on.
    let stores = |row: &psibase::CodeByHashRow| {
        claims_trx(
            0,
            0,
            &[],
            Some(native_put(&psio::to_key(&row.key()), &psio::to_pssz(row))),
        )
    };
    let chain = |name: &str| -> (Node, Vec<psibase::SignedBlock>) {
        let mut producer = Node::new(name);
        let first = producer.produce(Vec::new(), Vec::new());
        let second = producer.produce(vec![stores(&burner_row), stores(&refusing_row)], Vec::new());
        assert_eq!(second.block.transactions.len(), 1 + 2);
        (producer, vec![first, second])
    };
    // A node that is given that chain: one that checks, or one that takes
    // the producers' word
    let follower = |name: &str, blocks: &[psibase::SignedBlock], trusts: bool| -> Node {
        let mut node = Node::new(name);
        if trusts {
            node.system_context.trust_producers_for_transaction_proofs();
        }
        for block in blocks {
            assert_eq!(node.given(block), (None, 0), "{name}");
        }
        node
    };
    type Made<'a> = &'a dyn Fn(&Node) -> Vec<SignedTransaction>;
    // The next block, of these transactions run unchecked by its producer:
    // what a node that takes the producers' word answers it, and a node
    // that checks, each with the runs of a claim it began for it (a run is
    // begun where the check comes to a claim: V1 to V3 are asked in it,
    // before any code)
    let answers = |name: &str, transactions: Made| -> [(Option<String>, u64); 2] {
        let (mut producer, blocks) = chain(&format!("claim-budget-given-{name}-made"));
        let transactions = transactions(&producer);
        let count = transactions.len();
        let block = producer.produce(Vec::new(), transactions);
        assert_eq!(block.block.transactions.len(), 1 + count, "{name}");
        [("trusts", true), ("checks", false)].map(|(node, trusts)| {
            follower(
                &format!("claim-budget-given-{name}-{node}"),
                &blocks,
                trusts,
            )
            .given(&block)
        })
    };
    let within =
        |on: &Node| claims_trx(on.head_slot(), one, &[burns(burner_id, BURNER_FIXED)], None);
    let refused = |text: &str, runs: u64| (Some(text.to_string()), runs);

    // A BLOCK WITHIN THE RULES is the head of both: the node that checks
    // ran the claim's code once, the other never
    assert_eq!(
        answers("within", &|on| vec![within(on)]),
        [(None, 0), (None, 1)]
    );
    // A CLAIM THAT NAMES NO CODE (V1): refused by both, in the same words
    assert_eq!(
        answers("no-code", &|on| vec![claims_trx(
            on.head_slot(),
            one,
            &[([0; 32].into(), b"a proof".to_vec())],
            None
        )]),
        [refused(NO_CODE, 0), refused(NO_CODE, 1)]
    );
    // A CLAIM THAT NAMES CODE NO CHAIN HOLDS (V3): refused by both. (A
    // node that takes the producers' word once TOOK such a block: it
    // asked nothing of a claim.)
    assert_eq!(
        answers("not-held", &|on| vec![claims_trx(
            on.head_slot(),
            one,
            &[([7; 32].into(), b"a proof".to_vec())],
            None
        )]),
        [refused(NOT_HELD, 0), refused(NOT_HELD, 1)]
    );
    // A LATER TRANSACTION OF THE BLOCK states a budget and has no claim
    // (B1): refused by both. The node that checks ran the claim of the one
    // before it.
    assert_eq!(
        answers("second", &|on| vec![
            within(on),
            claims_trx(on.head_slot(), 1, &[], None)
        ]),
        [refused(NO_CLAIM, 0), refused(NO_CLAIM, 1)]
    );
    // A TRANSACTION WITH NO CLAIM CHANGES THE CLAIM GAS PAIR (G6): refused
    // by both when its put is made
    let larger = Pair {
        limit: 2_000_000_000,
        setup: 60_000,
    };
    let changes = |on: &Node| {
        let block = on.db.get_head_state().block_num() + 1;
        let row = claim_gas_row(&claim_gas::changed(
            &claim_gas::DEFAULT_RECORD,
            block,
            larger,
        ));
        claims_trx(
            on.head_slot(),
            0,
            &[],
            Some(native_puts(&[(&claim_gas_key(), &row, 0)])),
        )
    };
    assert_eq!(
        answers("change", &|on| vec![changes(on)]),
        [refused(CHANGE_NO_CLAIM, 0), refused(CHANGE_NO_CLAIM, 0)]
    );
    // A CLAIM WHOSE CODE DOES NOT ACCEPT is what only a run can say: the
    // node that takes the producers' word makes the block its head and has
    // run nothing; the node that checks refuses it by the one run it made
    assert_eq!(
        answers("refusing", &|on| vec![claims_trx(
            on.head_slot(),
            one,
            &[(refusing_id, b"a proof".to_vec())],
            None
        )]),
        [(None, 0), refused(NOT_ACCEPTED, 1)]
    );
    // A CLAIM WHOSE RUN USES MORE THAN ITS TRANSACTION STATES is no
    // block's fault (`claims.md`, section 7): the block is the head of
    // both, and the node that checks ran the claim's code to its answer
    let most = claim_gas::gas(DEFAULT_PAIR.limit, one) - DEFAULT_PAIR.setup;
    assert_eq!(
        answers("over", &|on| vec![claims_trx(
            on.head_slot(),
            one,
            &[burns(burner_id, 8 * most)],
            None
        )]),
        [(None, 0), (None, 1)]
    );

    // A PRODUCER TAKES FROM ITS QUEUE ONLY WHAT THE CHECK ACCEPTS: of
    // these six the block holds the one within the rules. (Two runs
    // were begun: its claim's, and that of the claim that names no code.)
    //
    // THE LAST THREE ARE REFUSED BY THE CHECK TOO, AS TRANSACTIONS: a
    // claim with no proof, a proof with no claim, and a claim with no
    // proof that names a block not held. The queue's door asks nothing
    // of a transaction before the check (`ForkDb::push_transaction`):
    // each is answered as a transaction that was not taken, like the
    // first and the third, and not as a failure of the producer.
    let (mut producer, _) = chain("claim-budget-given-queue");
    let good = within(&producer);
    let no_proof = |slot: u8| {
        let mut trx = claims_trx(slot, one, &[(burner_id, b"a proof".to_vec())], None);
        trx.proofs.clear();
        trx
    };
    let mut stray_proof = claims_trx(producer.head_slot(), 0, &[], None);
    stray_proof.proofs.push(b"a proof".to_vec());
    let queued = vec![
        claims_trx(producer.head_slot(), 1, &[], None),
        good.clone(),
        claims_trx(
            producer.head_slot(),
            one,
            &[([0; 32].into(), b"a proof".to_vec())],
            None,
        ),
        no_proof(producer.head_slot()),
        stray_proof,
        no_proof(100),
    ];
    let before = claim_work().runs;
    let block = producer.produce(queued, Vec::new());
    assert_eq!(claim_work().runs - before, 2);
    assert_eq!(block.block.transactions.len(), 1 + 1);
    assert_eq!(
        block.block.transactions[1].bytes(),
        good.transaction.bytes()
    );
}

/// THE NODE'S OWN PRE-CHECK IS ASKED ONLY OF A TRANSACTION THAT THE CHECKS
/// BEFORE ANY RUN LET BY (4.3, "Where a node's pre-check is asked"), at
/// the two doors that ask it: a block the node is given
/// (`fork_db::validate_transaction_signatures`) and a producer's queue
/// (`ForkDb::push_transaction`). A pre-check is a service of the node
/// that is run for the transaction; nothing is run for a transaction
/// that a count refuses, and what the pre-check does with a transaction
/// is the node's own affair, which junk must not reach.
///
/// The node here has a pre-check that counts its calls
/// ([`Node::with_pre_check`]). Of four transactions with a claim, each at
/// both doors:
///
/// * one within the rules: the pre-check is asked ONCE (which says the
///   count below can be other than 0), by the node that checks; a node
///   that takes the producers' word asks none;
/// * one that names a block not held (B0), one with a proof more than
///   it has claims (B0a), one whose budget is under the setup of its
///   claim (B2): the pre-check is asked NOT ONCE, and the transaction is
///   refused in the words of that check. At the door of a block the
///   words are the block's refusal; at the queue they are what the node
///   tells of the transaction it did not take ([`tells_of_refusals`]),
///   and the block made holds only the node's own transaction.
///
/// And of the function the two doors ask by
/// (`BlockContext::verify_proofs_asking`): a question that FAILS is the
/// function's own error and no verdict on the transaction, with nobody
/// told that the transaction was refused; a transaction the check refuses
/// before any run gets the check's verdict whatever the question would
/// have done.
#[test]
fn the_pre_check_is_asked_only_of_a_transaction_the_checks_before_any_run_let_by() {
    use psibase::claim_gas::{self, DEFAULT_PAIR};
    const NAMES_NO_BLOCK: &str = "the transaction names a block this chain does not hold";
    const SIZES: &str = "proofs and claims must have same size";
    const UNDER_SETUP: &str = "the budget is under the setup of its claims";
    let one = claim_gas::budget(DEFAULT_PAIR, &[300_000]).unwrap();
    let burner_row = psibase::CodeByHashRow::of_module(&burner(), 0, 0);
    let burner_id = hash_of(&burner_row);
    // The chain so far, as a producer with the pre-check made it: the
    // first block, and one whose transactions store the checker's code
    // and name the service told of refusals. (Neither has a proof: no
    // pre-check was asked.)
    let chain = |name: &str| -> (Node, Vec<psibase::SignedBlock>) {
        let mut producer = Node::new(name).with_pre_check();
        let first = producer.produce(Vec::new(), Vec::new());
        let stores = claims_trx(
            0,
            0,
            &[],
            Some(native_put(
                &psio::to_key(&burner_row.key()),
                &psio::to_pssz(&burner_row),
            )),
        );
        let second = producer.produce(vec![stores, tells_of_refusals()], Vec::new());
        assert_eq!(second.block.transactions.len(), 1 + 2);
        assert_eq!((producer.pre_checks(), producer.last_refusal()), (0, None));
        (producer, vec![first, second])
    };
    let follower = |name: &str, blocks: &[psibase::SignedBlock], trusts: bool| -> Node {
        let mut node = Node::new(name).with_pre_check();
        if trusts {
            node.system_context.trust_producers_for_transaction_proofs();
        }
        for block in blocks {
            assert_eq!(node.given(block), (None, 0), "{name}");
        }
        assert_eq!(node.pre_checks(), 0, "{name}");
        node
    };
    type Made<'a> = &'a dyn Fn(&Node) -> SignedTransaction;
    let within =
        |on: &Node| claims_trx(on.head_slot(), one, &[burns(burner_id, BURNER_FIXED)], None);
    let cases: [(&str, Made, Option<&str>); 4] = [
        ("within", &within, None),
        // B0 (a slot of the record of recent blocks that holds none)
        (
            "no-block",
            &|_| claims_trx(100, one, &[burns(burner_id, BURNER_FIXED)], None),
            Some(NAMES_NO_BLOCK),
        ),
        // B0a
        (
            "count",
            &|on| {
                let mut trx = within(on);
                trx.proofs.push(b"one more".to_vec());
                trx
            },
            Some(SIZES),
        ),
        // B2
        (
            "under",
            &|on| claims_trx(on.head_slot(), 0, &[burns(burner_id, BURNER_FIXED)], None),
            Some(UNDER_SETUP),
        ),
    ];
    let asked = |refusal: Option<&str>| usize::from(refusal.is_none());

    // THE DOOR OF A BLOCK: a block with the transaction, run unchecked by
    // its producer, given to a node that checks
    for (name, made, refusal) in cases {
        let (mut producer, blocks) = chain(&format!("pre-check-{name}-made"));
        let trx = made(&producer);
        let block = producer.produce(Vec::new(), vec![trx]);
        assert_eq!(block.block.transactions.len(), 1 + 1, "{name}");
        let mut node = follower(&format!("pre-check-{name}-checks"), &blocks, false);
        let (answer, _runs) = node.given(&block);
        assert_eq!(answer.as_deref(), refusal, "{name}");
        assert_eq!(node.pre_checks(), asked(refusal), "{name}: a block given");
        if refusal.is_none() {
            let mut node = follower(&format!("pre-check-{name}-trusts"), &blocks, true);
            assert_eq!(node.given(&block), (None, 0), "{name}");
            assert_eq!(node.pre_checks(), 0, "{name}: a block given, on trust");
        }
    }

    // THE PRODUCER'S QUEUE: each in a block of its own, the one within
    // the rules first (so that a refusal told is that of the transaction)
    let (mut producer, _) = chain("pre-check-queue");
    for (name, made, refusal) in cases {
        let before = producer.pre_checks();
        let trx = made(&producer);
        let block = producer.produce(vec![trx], Vec::new());
        assert_eq!(block.block.transactions.len(), 1 + asked(refusal), "{name}");
        assert_eq!(producer.last_refusal().as_deref(), refusal, "{name}");
        assert_eq!(
            producer.pre_checks() - before,
            asked(refusal),
            "{name}: from the queue"
        );
    }

    // A FAILURE OF THE QUESTION IS THE CHECK'S OWN ERROR AND NO VERDICT ON
    // THE TRANSACTION (`BlockContext::verify_proofs_asking`, by which the
    // two doors ask), and nobody is told that the transaction was
    // refused. The check as the queue makes it, on that producer's head,
    // with a question that fails and a context that tells of refusals.
    let failing = |trx: &SignedTransaction| -> Result<Result<(), String>, String> {
        let revision = producer.db.get_head_revision();
        let check = BlockContext::new_read_only(&producer.system_context, revision.clone());
        let check = check.unwrap();
        check.start(None, AccountNumber::default(), 0, 0).unwrap();
        let writer = producer.db.writer().clone();
        let tells = BlockContext::new(&producer.system_context, revision, writer, true).unwrap();
        tells.start(None, AccountNumber::default(), 0, 0).unwrap();
        let question = || Err(psinode_native::error::Error::msg("the question failed"));
        check
            .verify_proofs_asking(
                trx.transaction.bytes(),
                &trx.proofs,
                None,
                Some(&tells),
                question,
                StatedGas::Held,
            )
            .map(|(_traces, verdict)| verdict.map(|_| ()).map_err(|e| e.what()))
            .map_err(|e| e.what())
    };
    // (the last refusal told so far is that of the queue's last case)
    assert_eq!(producer.last_refusal().as_deref(), Some(UNDER_SETUP));
    // Of a transaction within the rules the question is asked: its
    // failure is the error, and no refusal was told
    assert_eq!(
        failing(&within(&producer)),
        Err("the question failed".to_string())
    );
    assert_eq!(producer.last_refusal().as_deref(), Some(UNDER_SETUP));
    // A transaction the check refuses before any run does not reach that
    // failure: the answer is the check's verdict, and it is told
    let (_, names_no_block, _) = cases[1];
    assert_eq!(
        failing(&names_no_block(&producer)),
        Ok(Err(NAMES_NO_BLOCK.to_string()))
    );
    assert_eq!(producer.last_refusal().as_deref(), Some(NAMES_NO_BLOCK));
}

/// WHAT THE CHECK OF A TRANSACTION'S PROOFS LEFT IS HANDED TO THE RUN OF
/// THAT TRANSACTION AND TO NO OTHER (4.2, G6). A transaction's id is the
/// hash of its body. Its proofs are not in it, so the same body with
/// another proof is another transaction of the same id.
///
/// A producer is given one body twice for one block
/// (`ForkDb::push_transaction`), each time with a proof of its own for
/// the body's one claim: first carrying subjective data, which only a
/// producer sets, so that its proofs are checked and it is then not run;
/// then as a transaction is sent. The body puts a claim gas pair under
/// which a run that counted 1,272 is within the budget and one that
/// counted 1,273 is over it (the figures of
/// `a_change_of_the_claim_gas_pair_is_held_to_the_proofs_of_its_transaction`).
/// The second is held to the run of the proof IT came with: with the
/// proof whose run is over, it is refused and the row is not written,
/// whatever the first came with; with the proof whose run is within, it
/// is in the block and the row is written.
///
/// (A block kept what a check left in a list under the transaction's
/// id, and a run took the first entry of its id. What the first of the
/// two left stayed in the list, the second was judged by it, and this
/// test failed both ways.)
#[test]
fn a_transaction_pushed_again_is_held_to_the_proof_it_is_pushed_with() {
    use psibase::claim_gas::{self, changed, Pair, DEFAULT_PAIR, DEFAULT_RECORD};
    const WITHIN: u64 = 1_272;
    const OVER: u64 = 1_273;
    let burner_row = psibase::CodeByHashRow::of_module(&burner(), 0, 0);
    let burner_id = hash_of(&burner_row);
    let one = claim_gas::budget(DEFAULT_PAIR, &[300_000]).unwrap();
    let to = Pair {
        limit: 4 * 1_048_512,
        setup: 0,
    };
    // How many of the two the block holds, and whether the chain then
    // holds the row the body puts. ONE NODE AT A TIME: its store is closed
    // before the next is opened.
    let case = |name: &str, first: u64, then: u64| -> (usize, bool) {
        let mut producer = Node::new(&format!("pushed-again-{name}"));
        producer.produce(Vec::new(), Vec::new());
        let stores = claims_trx(
            0,
            0,
            &[],
            Some(native_put(
                &psio::to_key(&burner_row.key()),
                &psio::to_pssz(&burner_row),
            )),
        );
        let stored = producer.produce(vec![stores], Vec::new());
        assert_eq!(stored.block.transactions.len(), 1 + 1, "{name}");
        let next = producer.db.get_head_state().block_num() + 1;
        let row = claim_gas_row(&changed(&DEFAULT_RECORD, next, to));
        let changes = |counted: u64| {
            claims_trx(
                producer.head_slot(),
                one,
                &[burns(burner_id, counted)],
                Some(native_puts(&[(&claim_gas_key(), &row, 0)])),
            )
        };
        let mut checked_and_not_run = changes(first);
        checked_and_not_run.subjectiveData = Some(Vec::new());
        let sent = changes(then);
        assert_eq!(
            psibase::sha256(checked_and_not_run.transaction.bytes()),
            psibase::sha256(sent.transaction.bytes()),
            "{name}: one body, one id"
        );
        let made = producer.produce(vec![checked_and_not_run, sent], Vec::new());
        let head =
            BlockContext::new_read_only(&producer.system_context, producer.db.get_head_revision())
                .unwrap();
        head.start(None, AccountNumber::default(), 0, 0).unwrap();
        let holds = head
            .db
            .kv_get_raw(psibase::DbId::Native, &claim_gas_key())
            .unwrap();
        assert!(
            holds.is_none() || holds.as_ref() == Some(&row),
            "{name}: no other row"
        );
        (made.block.transactions.len() - 1, holds.is_some())
    };
    assert_eq!(
        [
            // (the door itself: the one that carries subjective data is
            // never in the block, and the one sent is judged by its run)
            ("within-within", case("within-within", WITHIN, WITHIN)),
            ("over-over", case("over-over", OVER, OVER)),
            // THE TWO THAT DIFFER
            ("within-over", case("within-over", WITHIN, OVER)),
            ("over-within", case("over-within", OVER, WITHIN)),
        ],
        [
            ("within-within", (1, true)),
            ("over-over", (0, false)),
            ("within-over", (0, false)),
            ("over-within", (1, true)),
        ]
    );
}

/// A CLAIM NAMES CODE FROM THE BLOCK AFTER THE ONE THAT STORED IT
/// (doc/consensus/claims.md, section 5, "Uploading verify code";
/// doc/consensus/claims-build.md, H.3: the check of a transaction's claim
/// asks the chain's state at the start of the block). Code is stored by a
/// transaction: by the put of the code's row, which is the put `setCode`
/// of `setcode` makes. A claim that a later transaction of THE SAME BLOCK
/// has, and that names that code, is refused as one that names code the
/// chain does not hold. In the next block the same transaction is taken.
///
/// On the path a node makes every block by and takes every block by
/// (`ForkDb`):
///
/// * a producer is given the transaction that stores the code and then
///   the one whose claim names it (`ForkDb::push_transaction`). Its block
///   holds the first and not the second, and the node tells of the second
///   that it was refused, in those words. Its next block takes that same
///   transaction. A node that is given this chain makes each block its
///   head, and ran the claim's code once, for the last block;
/// * a block that holds both transactions, made by a producer that ran
///   the second without checking its proofs, is refused in the same words
///   by a node that is given it.
///
/// THE FAULT THIS FAILS FOR: a node that checks a claim on the state as
/// the transactions before it in the block left it, where the rule is the
/// state the block starts from. Its producer takes the claim in the block
/// that stored the code, and makes a block that other nodes refuse.
#[test]
fn a_claim_names_code_from_the_block_after_the_one_that_stored_it() {
    use psibase::claim_gas::{self, DEFAULT_PAIR};
    const NOT_HELD: &str = "the claim names code this chain does not hold";
    let one = claim_gas::budget(DEFAULT_PAIR, &[300_000]).unwrap();
    // The code: a checker that accepts. No chain here holds it at first.
    let row = psibase::CodeByHashRow::of_module(
        &checker("(call $setRetval (i32.const 0) (i32.const 1))"),
        0,
        0,
    );
    let code = hash_of(&row);
    // The transaction that stores the code (it has no claim), and the one
    // whose one claim names the code, made for the head of a node
    let stores = || {
        claims_trx(
            0,
            0,
            &[],
            Some(native_put(&psio::to_key(&row.key()), &psio::to_pssz(&row))),
        )
    };
    let names = |on: &Node| claims_trx(on.head_slot(), one, &[(code, b"a proof".to_vec())], None);

    // A PRODUCER. Its chain so far: the first block, and one whose
    // transaction names the service a node tells of a transaction it
    // refused. (The first transaction of every block a producer makes
    // after the first is the node's own: what a test gives is the second
    // and on.)
    let mut producer = Node::new("claim-next-block-made").with_pre_check();
    let first = producer.produce(Vec::new(), Vec::new());
    let second = producer.produce(vec![tells_of_refusals()], Vec::new());
    assert_eq!(second.block.transactions.len(), 1 + 1);
    assert_eq!(producer.last_refusal(), None);
    // THE BLOCK THAT STORES THE CODE holds the transaction that stores it
    // and not the one whose claim names it
    let naming = names(&producer);
    let storing = producer.produce(vec![stores(), naming.clone()], Vec::new());
    assert_eq!(
        (
            storing.block.transactions.len(),
            producer.last_refusal().as_deref()
        ),
        (1 + 1, Some(NOT_HELD)),
        "a claim that names code a transaction before it in the same block stored"
    );
    // THE BLOCK AFTER IT takes that same transaction
    let after = producer.produce(vec![naming.clone()], Vec::new());
    assert_eq!(after.block.transactions.len(), 1 + 1);
    assert_eq!(
        after.block.transactions[1].bytes(),
        naming.transaction.bytes()
    );
    // A node that is given this chain makes each block its head. It ran
    // the code of a claim once: for the last block.
    let mut node = Node::new("claim-next-block-given");
    for block in [&first, &second, &storing] {
        assert_eq!(node.given(block), (None, 0));
    }
    assert_eq!(node.given(&after), (None, 1));
    drop((producer, node));

    // A BLOCK THAT HOLDS BOTH, by a producer that ran the second without
    // checking its proofs: a node that is given it refuses it, in the same
    // words. (The one run it began is the claim's: whether the chain holds
    // the code is asked in that run, before any code is loaded.)
    let mut producer = Node::new("claim-next-block-both-made");
    let first = producer.produce(Vec::new(), Vec::new());
    let naming = names(&producer);
    let both = producer.produce(vec![stores()], vec![naming]);
    assert_eq!(both.block.transactions.len(), 1 + 2);
    let mut node = Node::new("claim-next-block-both-given");
    assert_eq!(node.given(&first), (None, 0));
    assert_eq!(node.given(&both), (Some(NOT_HELD.to_string()), 1));
}

/// THE CODE A SERVICE ASKS IS HELD TO THE BUDGET OF ONE CLAIM (3.5, "What
/// it costs"; 4.3, "A service's question"): `call` with the flag value 3
/// runs the code counted, by the same table and with the same draws as a
/// transaction's claim, under the pair in force where the call is made.
/// It may use what the one claim of a transaction that states the whole
/// limit may: the limit less one setup. Over that, the node refuses, and
/// the refusal ends the run of the service that asked: it is no answer.
#[test]
fn the_code_a_service_asks_is_held_to_the_budget_of_one_claim() {
    use psibase::claim_gas::Pair;
    // A limit of 10,000 and a setup of 400: a page is 100, and the code a
    // service asks may use 9,600
    let pair = Pair {
        limit: 10_000,
        setup: 400,
    };
    let (mut chain, id) = chain_under("verify-call-budget", pair);
    let aborting = stored(&mut chain, &burner_with(0, false));
    let growing = stored(&mut chain, &burner_with(2, true));
    let callee = stored_checker(&mut chain, "", &nops(2));
    let calling = stored_caller(&mut chain, callee, 1);
    let endless = stored_checker(&mut chain, "", "(loop $again (br $again))");
    // (the service that asks needs no privilege)
    chain.set_privileged(false);
    let verify_sys = MethodNumber::from("verifySys").value;
    // What the conformance service is answered when it asks `code` with
    // this proof: the result of `call` and the 8 bytes of its
    // destination, or the text its run ended with
    let ask = |chain: &mut Chain,
               code: psibase::Checksum256,
               proof: &[u8]|
     -> Result<(i64, Vec<u8>), String> {
        let script = Ops::new()
            .call_code(
                conf().value,
                &code,
                verify_sys,
                &verify_args(code, proof),
                RUN_MODE_VERIFY,
                8,
            )
            .done();
        let trace = chain.run(script);
        match trace.error_text() {
            Some(error) => Err(error),
            None => Ok(call_answer(&trace.action_traces[0].raw_retval, 0, 8)),
        }
    };
    let number = |n: u64| n.to_le_bytes().to_vec();
    let accepted: Result<(i64, Vec<u8>), String> = Ok((1, [vec![1], vec![0xEE; 7]].concat()));
    let most = pair.limit - pair.setup;
    let page = 100;
    // To the unit: the code's count and its one page
    assert_eq!(
        ask(&mut chain, id, &number(most - page - BURNER_FIXED)),
        accepted
    );
    assert_eq!(
        ask(&mut chain, id, &number(most - page - BURNER_FIXED + 1)),
        Err(OVER.to_string())
    );
    // The pages it grows by are in it: this code holds three
    assert_eq!(
        ask(
            &mut chain,
            growing,
            &number(most - 3 * page - BURNER_FIXED - A_GROW)
        ),
        accepted
    );
    assert_eq!(
        ask(
            &mut chain,
            growing,
            &number(most - 3 * page - BURNER_FIXED - A_GROW + 1)
        ),
        Err(OVER.to_string())
    );
    // Code that never ends
    assert_eq!(ask(&mut chain, endless, b"a proof"), Err(OVER.to_string()));
    // AN ABORT WITHIN THE BUDGET IS AN ANSWER (3.5); a run that has used
    // the budget and one unit when it aborts is the node's refusal
    assert_eq!(
        ask(&mut chain, aborting, &number(most - page - BURNER_ABORTS)),
        Ok((-3, [b"no".to_vec(), vec![0xEE; 6]].concat()))
    );
    assert_eq!(
        ask(
            &mut chain,
            aborting,
            &number(most - page - BURNER_ABORTS + 1)
        ),
        Err(OVER.to_string())
    );
    // A code it calls draws its setup and its page from the same budget:
    // answered here, and refused under a pair that leaves less than the
    // two cost. (The asked code is handed arguments: its `psibase_alloc`
    // is 2; then its function and the operators of its call, the callee's
    // 3, the call's 533 (its 500, the 32 bytes of the callee's hash and
    // the byte of its answer) and the two accepts.)
    assert_eq!(ask(&mut chain, calling, b"a proof"), accepted);
    let counted = HANDED + 1 + CALLS + (NODE_CALL + HASH_BYTES + 1) + ACCEPTS + 3 + ACCEPTS;
    let fits = |pair: Pair| pair.limit - pair.setup >= counted + pair.setup + 2 * (pair.setup / 4);
    assert!(fits(pair));
    for (limit, expected) in [
        (3_000 + counted, accepted.clone()),
        (3_000 + counted - 1, Err(OVER.to_string())),
    ] {
        // (a setup of 1,200 and so a page of 300: the asked code may use
        // the limit less 1,200, and uses its count, 1,200 and 600)
        let tight = Pair {
            limit,
            setup: 1_200,
        };
        assert_eq!(fits(tight), expected.is_ok());
        let (mut chain, _) = chain_under(&format!("verify-call-budget-{limit}"), tight);
        let callee = stored_checker(&mut chain, "", &nops(2));
        let calling = stored_caller(&mut chain, callee, 1);
        assert_eq!(
            ask(&mut chain, calling, b"a proof"),
            expected,
            "a limit of {limit}"
        );
    }
    // A PAIR WHOSE SETUP IS ABOVE ITS LIMIT: no code can be asked
    let (mut chain, id) = chain_under(
        "verify-call-budget-none",
        Pair {
            limit: 100,
            setup: 101,
        },
    );
    assert_eq!(
        ask(&mut chain, id, &number(0)),
        Err("the budget is under the setup of its claims".to_string())
    );
}

/// THE BUDGET OF A SERVICE'S QUESTION IS HELD WHERE A BLOCK IS BUILT, AND
/// IN NO BLOCK THAT IS APPLIED (`doc/consensus/claims.md`, section 7): a
/// node's count of a run decides no block. Two chains are built alike,
/// under a pair that lets the code a service asks use 9,600. A
/// transaction's action asks the burner for one unit more.
///
/// * The node that builds a block declines the transaction: a run over
///   the budget.
/// * A block that holds it is applied. No producer of this node program
///   makes that block, so it is made here by a chain that holds, BY THE
///   TEST'S OWN HAND and for the run of that transaction alone, a pair
///   under which the question is within its budget: a producer whose
///   count is another. The row is put back before the block ends, so the
///   block is one on the state both chains have.
#[test]
fn the_budget_of_a_services_question_is_held_where_a_block_is_built_and_in_no_block_applied() {
    use psibase::claim_gas::Pair;
    let pair = Pair {
        limit: 10_000,
        setup: 400,
    };
    let (most, page) = (pair.limit - pair.setup, 100);
    let (mut producer, id) = running_chain_under("verify-call-applied-made", pair);
    let (mut follower, _) = running_chain_under("verify-call-applied-given", pair);
    let proof = (most - page - BURNER_FIXED + 1).to_le_bytes();
    let script = Ops::new()
        .call_code(
            conf().value,
            &id,
            MethodNumber::from("verifySys").value,
            &verify_args(id, &proof),
            RUN_MODE_VERIFY,
            8,
        )
        .done();
    let trx = claims_trx(producer.head_slot(), 0, &[], Some(script));

    // The node that builds a block declines it
    assert_eq!(producer.take(trx.clone()).err().as_deref(), Some(OVER));

    // The block of a producer whose count is another
    let key = claim_gas_key();
    let held = claim_gas_stored(&producer).expect("the chain's pair");
    let mut wide = claim_gas_read(&producer).unwrap();
    wide.current.limit = 2 * pair.limit;
    let bc = producer.block();
    bc.db
        .kv_put_raw(psibase::DbId::Native, &key, &claim_gas_row(&wide))
        .unwrap();
    let (_trace, result) = bc.push_transaction(trx, true, true);
    assert_eq!(result.map_err(|e| e.what()), Ok(()));
    bc.db
        .kv_put_raw(psibase::DbId::Native, &key, &held)
        .unwrap();
    producer.finish(bc);
    let block = producer.last.clone().expect("the block");
    assert_eq!(block.transactions.len(), 1);

    // A node that applies it makes the call to its answer
    assert_eq!(claim_gas_stored(&follower), Some(held));
    assert_eq!(follower.apply(&block, true), Ok(()));
}

/// A BLOCK THAT IS APPLIED DRAWS NOTHING OF THE PAIR IN FORCE
/// (`doc/consensus/claims.md`, section 7): the setup and the page of a pair
/// are part of a node's own count, as the operators are. Under the pair
/// here the three pages of the code's instance are more than a run is
/// given where it is not held to a count, so drawing them would end such
/// a run. The transaction has a claim that states the whole limit, and its
/// action asks the same code as a service asks it. The producer takes it,
/// within its count; the node that applies the block takes the block.
#[test]
fn a_block_that_is_applied_draws_nothing_of_the_pair_in_force() {
    use psibase::claim_gas::Pair;
    let pair = Pair {
        limit: u64::MAX,
        setup: 1 << 63,
    };
    let chain = |name: &str| {
        let (mut chain, _) = running_chain_under(name, pair);
        let growing = stored(&mut chain, &burner_with(2, true));
        (chain, growing)
    };
    let (mut producer, growing) = chain("claim-draws-applied-made");
    let (mut follower, _) = chain("claim-draws-applied-given");
    let nothing_more = 0u64.to_le_bytes();
    let script = Ops::new()
        .call_code(
            conf().value,
            &growing,
            MethodNumber::from("verifySys").value,
            &verify_args(growing, &nothing_more),
            RUN_MODE_VERIFY,
            8,
        )
        .done();
    let trx = claims_trx(
        producer.head_slot(),
        0xffff,
        &[(growing, nothing_more.to_vec())],
        Some(script),
    );
    assert_eq!(producer.take(trx), Ok(()));
    let block = producer.last.clone().expect("the block");
    assert_eq!(block.transactions.len(), 1);
    assert_eq!(follower.apply(&block, true), Ok(()));
}

/// A CODE IS ENTERED BY AN ENTRY POINT OF THE ENGINE AND BY NOTHING ELSE.
/// The floor of the stack a chain's limits are held to is the least cost
/// of an entry, taken over the entries of every run
/// (doc/consensus/claims-build.md, 4.3, B2d;
/// `transaction_context::stack_floor`): that holds only if no run is
/// entered by anything else. `TransactionContext::exec_export` is the
/// function a socket's message and its end are run by (`recv`, `close`).
///
/// It took the NAME of an export as text, and a name that is no entry
/// point was entered as a function that takes nothing, under the limits
/// for services: an entry the floor was not taken over (this test's first
/// form gave it the name `other` of the module below, and the code was
/// entered). IT TAKES AN ENTRY POINT NOW, AS EVERY FUNCTION THAT BEGINS A
/// RUN DOES, so no name can be given to the node at all, and the export
/// `other` is one nothing can enter. Of the entry points it enters the two
/// a socket causes; each of the others has a function of its own and is
/// refused here, before anything is prepared, as the node's own mistake
/// (`Error::Engine`: it says nothing of a code or of a block). Every
/// export of this module traps where it is entered, so "entered" is seen.
#[test]
fn a_code_is_entered_by_an_entry_point_and_by_no_other_name() {
    use psinode_native::transaction_context::NOT_A_SOCKETS_ENTRY;
    use psizam::engine::EntryPoint;
    const ENTERED: &str = "wasm trap: wasm `unreachable` instruction executed";
    let module = wat::parse_str(
        r#"(module
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32))
  (func (export "recv") (param i32 i32) (unreachable))
  (func (export "close") (param i32 i32) (unreachable))
  (func (export "other") (unreachable)))"#,
    )
    .unwrap();
    let chain =
        Chain::with("entered-by-name", None, &module).unwrap_or_else(|e| panic!("genesis: {e}"));
    let enter = |entry: EntryPoint| -> Option<psinode_native::Error> {
        let bc = chain.block();
        let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), DbMode::rpc());
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        tc.exec_export(
            entry,
            Action {
                sender: AccountNumber::default(),
                service: conf(),
                method: MethodNumber::from(entry.name()),
                rawData: Vec::new(),
            },
        )
        .err()
    };
    for entry in EntryPoint::ALL {
        let error = enter(entry).expect("every export traps, and the others are refused");
        if matches!(entry, EntryPoint::Recv | EntryPoint::Close) {
            // The two entries of a run that a socket causes are entered
            assert_eq!(error.what(), ENTERED, "{}", entry.name());
        } else {
            // EVERY OTHER ENTRY POINT is refused here, and nothing of the
            // code is entered: `called`, which this module exports, too
            assert_eq!(
                error.what(),
                format!("{}{NOT_A_SOCKETS_ENTRY}", entry.name())
            );
            assert!(
                matches!(error, psinode_native::Error::Engine(_)),
                "{}: the node's own mistake, of the kind that says nothing of a block: {error:?}",
                entry.name()
            );
        }
    }
}

/// THE LIMITS FOR PROOFS WHERE A CHAIN HAS WRITTEN NONE ALLOW 8 PAGES OF
/// MEMORY (doc/consensus/claims-build.md, 4.1, "Memory": "The limits for
/// proofs"). They are `WasmConfigRow::default_for` of the proofs' table:
/// the type's defaults but for `max_pages`. The limits for transactions
/// where a chain has written none are the type's defaults, 512 pages.
///
/// A missing row has that one meaning for every reader of the node: where
/// a claim's code is admitted, where it grows, where a service asks
/// about code, and in what the chain's headers say of the limits for
/// proofs (the consensus a block writes when the row and the header
/// differ).
#[test]
fn the_limits_for_proofs_allow_8_pages_where_a_chain_wrote_none() {
    use psibase::claim_gas::DEFAULT_PAIR;
    use psibase::{WasmConfigRow, PROOF_WASM_CONFIG_TABLE, TRANSACTION_WASM_CONFIG_TABLE};
    // The library's function
    let plain = WasmConfigRow::default();
    assert_eq!(plain.vmOptions.max_pages, 512);
    let mut for_proofs = plain.clone();
    for_proofs.vmOptions.max_pages = 8;
    assert_eq!(
        WasmConfigRow::default_for(PROOF_WASM_CONFIG_TABLE),
        for_proofs
    );
    assert_eq!(
        WasmConfigRow::default_for(TRANSACTION_WASM_CONFIG_TABLE),
        plain
    );

    let mut chain = Chain::new("proof-limits-default");
    chain.set_privileged(true);
    // (the chain holds neither row)
    for table in [PROOF_WASM_CONFIG_TABLE, TRANSACTION_WASM_CONFIG_TABLE] {
        let row: Option<WasmConfigRow> = chain
            .block()
            .db
            .kv_get(WasmConfigRow::DB, &WasmConfigRow::key(table))
            .unwrap();
        assert_eq!(row, None);
    }
    // A module made with `pages` pages that returns `true`; and one made
    // with one page that grows by `pages`, traps unless the grow answers
    // `answer`, and returns `true`.
    let made_with = |pages: u32| {
        wat::parse_str(format!(
            r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") {pages})
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $setRetval (i32.const 0) (i32.const 1))))"#
        ))
        .unwrap()
    };
    let grows_by = |pages: u32, answer: i32| {
        wat::parse_str(format!(
            r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (if (i32.ne (memory.grow (i32.const {pages})) (i32.const {answer}))
      (then unreachable))
    (call $setRetval (i32.const 0) (i32.const 1))))"#
        ))
        .unwrap()
    };
    let draws = ClaimDraws::of(DEFAULT_PAIR);
    // What a claim's run of the code answers, and the pages its instance
    // held when it ended
    let held = |chain: &Chain, code: psibase::Checksum256| {
        let (outcome, _, _, pages) = claim_run_held(chain, code, &[], AMPLE_GAS, draws);
        (outcome, pages)
    };

    // A CLAIM'S CODE MADE WITH 8 PAGES is admitted and runs; made with 9
    // it is not admitted.
    let eight = store_code(&mut chain, &made_with(8), 0);
    let nine = store_code(&mut chain, &made_with(9), 0);
    assert_eq!(held(&chain, hash_of(&eight)), (Ok(()), 8));
    assert_eq!(
        held(&chain, hash_of(&nine)).0,
        Err("native WASM exceeds max_pages: 9 is more than 8".to_string())
    );
    // ITS GROWS: made with one page, a grow by 7 is granted, 8 pages in
    // all; a grow by 8 answers -1.
    let to_eight = stored(&mut chain, &grows_by(7, 1));
    let to_nine = stored(&mut chain, &grows_by(8, -1));
    assert_eq!(held(&chain, to_eight), (Ok(()), 8));
    assert_eq!(held(&chain, to_nine), (Ok(()), 1));

    // THE CODE A SERVICE ASKS ABOUT (the flag value 3) is held to the
    // same limits, read where the service asks: the code of 8 pages is
    // run for it, and the code of 9 is not admitted.
    let verify_sys = MethodNumber::from("verifySys").value;
    let asks = |chain: &mut Chain, code: psibase::Checksum256| {
        let script = Ops::new()
            .call_code(conf().value, &code, verify_sys, &[], RUN_MODE_VERIFY, 8)
            .returns(&[1])
            .done();
        chain.run(script).error_text()
    };
    assert_eq!(asks(&mut chain, hash_of(&eight)), None);
    assert_eq!(
        asks(&mut chain, hash_of(&nine)).as_deref(),
        Some("native WASM exceeds max_pages: 9 is more than 8")
    );

    // THE SAME BYTES AS A SERVICE OF A TRANSACTION are held to the limits
    // for transactions, which are not changed: the nine pages run.
    let large: AccountNumber = "ninepages".parse().unwrap();
    give_code(&mut chain, &[large], &nine);
    let output = script_in(
        &chain,
        DbMode::transaction(),
        Ops::new()
            .call(conf().value, large.value, 0, &[], 0, 8)
            .done(),
    )
    .unwrap();
    assert_eq!(
        call_answer(&output, 0, 8),
        (1, [vec![1], vec![0xEE; 7]].concat())
    );

    // WHAT THE CHAIN'S HEADERS SAY of the limits for proofs: the
    // consensus its first block wrote, which had none before.
    let status: psibase::StatusRow = chain
        .block()
        .db
        .kv_get(psibase::StatusRow::DB, &psibase::status_key())
        .unwrap()
        .unwrap();
    let said = match status.consensus.next {
        Some(next) => next.consensus.wasmConfig,
        None => status.consensus.current.wasmConfig,
    };
    assert_eq!(
        (said.numExecutionMemories, said.vmOptions),
        (for_proofs.numExecutionMemories, for_proofs.vmOptions)
    );
}

/// THE LIMITS FOR PROOFS ARE HELD TO 512 PAGES WHEREVER A BLOCK WRITES
/// THEM (4.1, "Memory": "The limits for proofs"): a put of the proofs'
/// row with more is refused in words, by a privileged service here (a
/// row of a state delta is held to the same function:
/// `state_deltas.rs`). The limits for transactions keep the ceiling they
/// had, 65,536 pages.
#[test]
fn a_chain_holds_its_limits_for_proofs_to_512_pages() {
    use psibase::{WasmConfigRow, PROOF_WASM_CONFIG_TABLE, TRANSACTION_WASM_CONFIG_TABLE};
    let mut chain = Chain::new("proof-limits-ceiling");
    chain.set_privileged(true);
    let mut put = |table: psibase::NativeTable, pages: u32| {
        let mut row = WasmConfigRow::default_for(table);
        row.vmOptions.max_pages = pages;
        chain
            .run(native_put(
                &psio::to_key(&WasmConfigRow::key(table)),
                &psio::to_pssz(&row),
            ))
            .error_text()
    };
    assert_eq!(put(PROOF_WASM_CONFIG_TABLE, 8), None);
    assert_eq!(put(PROOF_WASM_CONFIG_TABLE, 512), None);
    assert_eq!(
        put(PROOF_WASM_CONFIG_TABLE, 513).as_deref(),
        Some("wasm configuration for proofs: max_pages is 513, above its ceiling of 512")
    );
    assert_eq!(
        put(PROOF_WASM_CONFIG_TABLE, 65_536).as_deref(),
        Some("wasm configuration for proofs: max_pages is 65536, above its ceiling of 512")
    );
    assert_eq!(put(TRANSACTION_WASM_CONFIG_TABLE, 513), None);
    assert_eq!(
        put(TRANSACTION_WASM_CONFIG_TABLE, 65_537).as_deref(),
        Some("wasm configuration: max_pages is 65537, above its ceiling of 65536")
    );
}

/// NO LIMITS ALLOW A TABLE LARGER THAN A SLOT OF THE ENGINE'S INSTANCE POOL
/// HOLDS, 65,536 ELEMENTS (gofractally/psibase#3399; 4.3, "Where limits
/// are held"). In a slot a table grows no further, whatever the limits
/// say, and out of a slot it grows to the limit; which of the two an
/// instance has is the node's own matter. So limits above a slot would
/// have two nodes answer one `table.grow` differently, and no state holds
/// them: a put of either table's row with more is refused in the words of
/// every ceiling, by a privileged service here (a row of a state delta, a
/// header and the state of a snapshot file are held to the same function,
/// each in the test of its own door).
#[test]
fn a_chain_holds_its_limits_to_a_table_that_a_slot_of_the_instance_pool_holds() {
    use psibase::{WasmConfigRow, PROOF_WASM_CONFIG_TABLE, TRANSACTION_WASM_CONFIG_TABLE};
    let mut chain = Chain::new("table-limits-ceiling");
    chain.set_privileged(true);
    let mut put = |table: psibase::NativeTable, elements: u32| {
        let mut row = WasmConfigRow::default_for(table);
        row.vmOptions.max_table_elements = elements;
        chain
            .run(native_put(
                &psio::to_key(&WasmConfigRow::key(table)),
                &psio::to_pssz(&row),
            ))
            .error_text()
    };
    for table in [PROOF_WASM_CONFIG_TABLE, TRANSACTION_WASM_CONFIG_TABLE] {
        assert_eq!(put(table, 8_192), None, "table {table}");
        assert_eq!(
            put(table, 65_537).as_deref(),
            Some("wasm configuration: max_table_elements is 65537, above its ceiling of 65536"),
            "table {table}"
        );
        assert_eq!(
            put(table, 1_048_576).as_deref(),
            Some("wasm configuration: max_table_elements is 1048576, above its ceiling of 65536"),
            "table {table}"
        );
    }
    assert_eq!(put(TRANSACTION_WASM_CONFIG_TABLE, 65_536), None);
}

/// THE LIMITS FOR PROOFS ALLOW A TABLE 8,192 ELEMENTS AT THE MOST, WHEREVER
/// A BLOCK WRITES THEM (4.1, "Tables"). A table's elements are not charged
/// to a claim's budget, so what a run can be granted of them is bounded by
/// a ceiling of the limits for proofs, like their pages: the default of
/// the member. A put of the proofs' row with more is refused in words of
/// its own, by a privileged service here (the row of a state delta, a
/// header and the state of a snapshot file are held to the same function,
/// each in the test of its own door). It is asked after the ceilings every
/// table has and after the proofs' ceiling of the pages. The limits for
/// transactions keep the ceiling of every table, 65,536.
#[test]
fn a_chain_holds_its_limits_for_proofs_to_a_table_of_8192_elements() {
    use psibase::{WasmConfigRow, PROOF_WASM_CONFIG_TABLE, TRANSACTION_WASM_CONFIG_TABLE};
    // The ceiling is the default of the member, in both tables.
    for table in [PROOF_WASM_CONFIG_TABLE, TRANSACTION_WASM_CONFIG_TABLE] {
        assert_eq!(
            WasmConfigRow::default_for(table)
                .vmOptions
                .max_table_elements,
            8_192
        );
    }
    let mut chain = Chain::new("proof-limits-table");
    chain.set_privileged(true);
    let mut put = |table: psibase::NativeTable, pages: u32, elements: u32| {
        let mut row = WasmConfigRow::default_for(table);
        row.vmOptions.max_pages = pages;
        row.vmOptions.max_table_elements = elements;
        chain
            .run(native_put(
                &psio::to_key(&WasmConfigRow::key(table)),
                &psio::to_pssz(&row),
            ))
            .error_text()
    };
    assert_eq!(put(PROOF_WASM_CONFIG_TABLE, 8, 8_192), None);
    assert_eq!(put(PROOF_WASM_CONFIG_TABLE, 8, 8_191), None);
    assert_eq!(
        put(PROOF_WASM_CONFIG_TABLE, 8, 8_193).as_deref(),
        Some(
            "wasm configuration for proofs: max_table_elements is 8193, above its ceiling of 8192"
        )
    );
    assert_eq!(
        put(PROOF_WASM_CONFIG_TABLE, 8, 65_536).as_deref(),
        Some(
            "wasm configuration for proofs: max_table_elements is 65536, above its ceiling of 8192"
        )
    );
    // The ceilings every table has are asked first,
    assert_eq!(
        put(PROOF_WASM_CONFIG_TABLE, 8, 65_537).as_deref(),
        Some("wasm configuration: max_table_elements is 65537, above its ceiling of 65536")
    );
    // and of the two of the limits for proofs, the pages.
    assert_eq!(
        put(PROOF_WASM_CONFIG_TABLE, 513, 8_193).as_deref(),
        Some("wasm configuration for proofs: max_pages is 513, above its ceiling of 512")
    );
    assert_eq!(put(TRANSACTION_WASM_CONFIG_TABLE, 512, 8_193), None);
    assert_eq!(put(TRANSACTION_WASM_CONFIG_TABLE, 512, 65_536), None);
}

/// A BOOTED CHAIN HOLDS THE DEFAULT LIMITS OF EACH TABLE (4.1, "Memory":
/// "The limits for proofs"): `Transact` writes both rows where the boot
/// ends (`finishBoot`), the limits for transactions with 512 pages and
/// the limits for proofs with 8. The rows themselves are read here, after
/// a first block that holds the genesis action and `finishBoot`.
///
/// The `Transact` is the stored module of its Rust build
/// (`tests/data/transact-service.wasm`), or the module the environment
/// names: `PROOF_LIMITS_TRANSACT_WASM=<path>`, for a build that is not
/// stored and for the packaged module of a build tree.
///
/// RED UNTIL THE STORED MODULE IS REBUILT, AND NOT IGNORED. The stored
/// `Transact` was built before the limits for proofs had a default of
/// their own: it writes 512 pages into both tables. The stored modules
/// are rebuilt once, after the branches of this work are joined (the
/// test `what_the_stored_checkers_use` waits for the same rebuild), and
/// until then this test fails with the stored module and passes with a
/// `Transact` built from this tree and named by the variable above. An
/// ignored test is forgotten; a red one is not.
#[test]
fn a_booted_chain_holds_the_default_limits_of_each_table() {
    use psibase::{Tapos, TimePointSec};
    use psibase::{WasmConfigRow, PROOF_WASM_CONFIG_TABLE, TRANSACTION_WASM_CONFIG_TABLE};
    let transact = match std::env::var_os("PROOF_LIMITS_TRANSACT_WASM") {
        Some(path) => std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}")),
        None => include_bytes!("data/transact-service.wasm").to_vec(),
    };
    let chain = Chain::with_boot(
        "proof-limits-boot",
        None,
        &transact,
        vec![
            // (`Transact` keeps its tables through the `db` service)
            GenesisService::of_module(
                "db".parse().unwrap(),
                CodeRow::IS_PRIVILEGED,
                1,
                include_bytes!("data/db-service.wasm"),
            ),
            Chain::conformance_service(CONFORMANCE_WASM),
        ],
        |bc| {
            let transaction = Transaction {
                tapos: Tapos {
                    expiration: TimePointSec::from_ticks(3),
                    ..Default::default()
                },
                actions: vec![Action {
                    sender: psibase::TRANSACTION_SERVICE,
                    service: psibase::TRANSACTION_SERVICE,
                    method: MethodNumber::from("finishBoot"),
                    rawData: psio::to_pssz(&()).into(),
                }],
                claims: Vec::new(),
            };
            let trx = SignedTransaction {
                transaction: psio::pssz::Nested::new(&transaction).unwrap(),
                proofs: Vec::new(),
                subjectiveData: None,
            };
            let (_, result) = bc.push_transaction(trx, true, true);
            result.map_err(|e| e.what())
        },
    )
    .unwrap_or_else(|e| panic!("the boot: {e}"));
    let row = |table: psibase::NativeTable| -> Option<WasmConfigRow> {
        chain
            .block()
            .db
            .kv_get(WasmConfigRow::DB, &WasmConfigRow::key(table))
            .unwrap()
    };
    assert_eq!(
        row(TRANSACTION_WASM_CONFIG_TABLE),
        Some(WasmConfigRow::default_for(TRANSACTION_WASM_CONFIG_TABLE))
    );
    assert_eq!(
        row(PROOF_WASM_CONFIG_TABLE),
        Some(WasmConfigRow::default_for(PROOF_WASM_CONFIG_TABLE)),
        "the limits for proofs after the boot (a `Transact` built before \
         the limits for proofs had a default of their own writes 512 pages)"
    );
}

/// A RUN ON A THREAD THAT DOES NOT LOAD MODULES, of a code that no thread
/// has loaded, fails with `vm_engine::MODULE_ELSEWHERE` and is given to a
/// thread that loads (line 15 of the list in
/// doc/consensus/claims-build.md, 4.3: the node's own, it decides no
/// block). No thread that executes a block has such a cache: that is one
/// guard, by construction. THE KIND OF THE FAILURE IS THE SECOND: it is
/// the kind that says nothing of the code or of a block (`Error::Engine`),
/// which a block's door leaves a block untaken for, and not the kind it
/// marks a block invalid for (`Error::Other`). Same words, and the cause
/// is the node's as before.
#[test]
fn a_module_left_to_another_thread_is_the_nodes_own_failure() {
    use psinode_native::vm_engine::MODULE_ELSEWHERE;
    // (a module of this test's own: the map of what is loaded is the
    // process's, and no other test may have loaded it)
    let module = wat::parse_str(
        r#"(module
  (memory (export "memory") 1)
  (data (i32.const 0) "a module no other test of this program loads")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)))"#,
    )
    .unwrap();
    let chain =
        Chain::with("module-elsewhere", None, &module).unwrap_or_else(|e| panic!("genesis: {e}"));
    let run = |chain: &Chain| {
        let bc = chain.block();
        let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), DbMode::rpc());
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        tc.exec_non_trx_action(
            0,
            Action {
                sender: conf(),
                service: conf(),
                method: MethodNumber::from("run"),
                rawData: Vec::new(),
            },
        )
    };
    let cache = &chain.system_context.wasm_cache;
    cache.set_defer(true);
    let error = run(&chain).expect_err("the module is loaded on no thread");
    assert_eq!(error.what(), MODULE_ELSEWHERE);
    assert!(cache.take_deferred(), "the run is one for another thread");
    assert_eq!(
        error.cause(),
        Some(psinode_native::error::Cause::Node),
        "the cause is the node's"
    );
    assert!(
        matches!(error, psinode_native::Error::Engine(_)),
        "the kind a block is left untaken for, not the kind it is marked invalid for: {error:?}"
    );
    // (a thread that loads runs it)
    cache.set_defer(false);
    assert_eq!(run(&chain).map_err(|e| e.what()), Ok(()));
    assert!(!cache.take_deferred());
}

/// WHAT THE TESTS OF A CALL IN THE CALLBACK MODE ON A NODE THAT APPLIES A
/// BLOCK SHARE (gofractally/psibase#3326): one chain, nodes on it, and the
/// code a node may run in place of the chain's.
///
/// The chain's services. `transact` reads the transaction it is handed.
/// For one that holds the marker `CALL` it calls `cb` in the callback mode
/// (the value 2 of `call`'s flags) and keeps what it was answered: two
/// host calls after the call. For one that holds `GOTO` and an account it
/// calls that account with no flag, and where it is told of an abort
/// there it aborts in its turn with the bytes it was given; what a call
/// that returned was answered it keeps as for `CALL`. `cb` returns
/// "ok". `aborts` aborts with "no" and `denies` with "theirs", whoever
/// calls them. `goeson` and `traps` call `cb` in the callback mode
/// themselves, and then: `goeson` calls `denies`, is told of its abort,
/// and goes on; `traps` traps.
///
/// FOR A CLAIM CHECKED INSIDE SUCH A CALL (`call` with the value 3 of its
/// flags, which names code by its hash and has it run as a claim's checker
/// is: doc/consensus/claims-build.md, 3.5) the chain holds code to ask,
/// each under an account that nothing calls. The code of `accepts` returns
/// the byte 01 and that of `refuses` 00. That of `trapsin` traps. That of
/// `toldturn` calls the code of `aborts` by its hash, is told of its abort,
/// and aborts in its turn with the bytes it was given; that of `toldon`
/// is told the same and returns. And two services more that make the call
/// in the callback mode themselves, and then, in the transaction's own
/// run: `after` has a claim checked by the code of `accepts`, calls `cb`
/// with no flag, has a claim checked by the code of `aborts`, calls `cb`
/// in the callback mode once more, and returns what the four answered
/// (`AFTER`); `asksnone` names, with the value 3, a hash that no code of
/// the chain has.
///
/// AND TO FILL A TRANSACTION'S ROOM FOR SERVICES, which is 32 by the
/// default of a chain (`transact` and the service it calls are two of
/// them): 30 accounts more, `code2` to `code31`, each with code of its
/// own that returns one byte. `asks30` makes the call in the callback
/// mode and then has a claim checked by the code of each of the 30;
/// `calls30` calls each of the 30 accounts with no flag instead. Both
/// fill the room to the one. `asks31` and `calls31` do the same and then
/// one more, with the code and with the account of `accepts`: one too
/// many.
mod callback_mode {
    use super::*;
    use psibase::{Block, Checksum256, DbId, Tapos};
    pub use psinode_native::error::Cause;

    pub fn account(name: &str) -> AccountNumber {
        name.parse().unwrap()
    }

    const CALL_IMPORT: &str = r#"(import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))"#;

    fn transact() -> Vec<u8> {
        wat::parse_str(format!(
            r#"(module
  {CALL_IMPORT}
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 16) "answer")
  ;; (the transaction is placed at 1024 for processTransaction)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32))
  ;; Where these four bytes are in the transaction, or 0
  (func $find (param $p i32) (param $end i32) (param $marker i32) (result i32)
    (loop $scan
      (if (i32.gt_u (i32.add (local.get $p) (i32.const 4)) (local.get $end))
        (then (return (i32.const 0))))
      (if (i32.eq (i32.load align=1 (local.get $p)) (local.get $marker))
        (then (return (local.get $p))))
      (local.set $p (i32.add (local.get $p) (i32.const 1)))
      (br $scan))
    (unreachable))
  (func (export "processTransaction") (param $at i32) (param $size i32)
    (local $end i32) (local $p i32) (local $told i64)
    (local.set $end (i32.add (local.get $at) (local.get $size)))
    ;; CALL: `call`'s result (8 bytes) and the first 8 bytes of its
    ;; destination go under the key `answer` of the `service` database
    (if (call $find (local.get $at) (local.get $end) (i32.const 0x4c4c4143))
      (then
        (i64.store (i32.const 512)
          (call $call (i64.const {transact}) (i64.const {cb}) (i64.const 0)
            (i32.const 0) (i32.const 0) (i64.const 2) (i32.const 520) (i32.const 8)))
        (drop (call $kvPut
          (call $kvOpen (i32.const 0) (i32.const 0) (i32.const 0) (i32.const 3))
          (i32.const 16) (i32.const 6) (i32.const 512) (i32.const 16) (i32.const 0)))
        (return)))
    ;; GOTO, then the 8 bytes of an account
    (local.set $p (call $find (local.get $at) (local.get $end) (i32.const 0x4f544f47)))
    (if (i32.eqz (local.get $p)) (then (return)))
    (local.set $told
      (call $call (i64.const {transact})
        (i64.load align=1 (i32.add (local.get $p) (i32.const 4)))
        (i64.const 0) (i32.const 0) (i32.const 0) (i64.const 0)
        (i32.const 2048) (i32.const 64)))
    ;; -size - 1: the bytes of the abort are at the destination
    (if (i64.lt_s (local.get $told) (i64.const 0))
      (then (call $abort (i32.const 2048)
        (i32.wrap_i64 (i64.sub (i64.const -1) (local.get $told))))))
    ;; It returned: `call`'s result and the first 8 bytes it was given go
    ;; under `answer`, as for CALL
    (i64.store (i32.const 512) (local.get $told))
    (i64.store (i32.const 520) (i64.load (i32.const 2048)))
    (drop (call $kvPut
      (call $kvOpen (i32.const 0) (i32.const 0) (i32.const 0) (i32.const 3))
      (i32.const 16) (i32.const 6) (i32.const 512) (i32.const 16) (i32.const 0)))))"#,
            transact = psibase::TRANSACTION_SERVICE.value as i64,
            cb = account("cb").value as i64
        ))
        .unwrap()
    }

    /// Code that says `text` and nothing else: with the import
    /// `abortMessage` it aborts with it, with `setRetval` it returns it.
    pub fn says(import: &str, text: &str) -> Vec<u8> {
        wat::parse_str(format!(
            r#"(module
  (import "env" "{import}" (func $say (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "{text}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $say (i32.const 0) (i32.const {}))))"#,
            text.len()
        ))
        .unwrap()
    }

    /// Code that calls `callee`, as itself and with this value of `flags`,
    /// and then does `then`. What `call` returned is in `$told`, and the
    /// bytes it was given are at address 64.
    fn calls(callee: &str, flags: u64, then: &str) -> Vec<u8> {
        calls_callee(named(callee), flags, then)
    }

    /// Whom a call of these modules names: an account by its number, or
    /// code the chain holds by its hash (with the value 3 of `flags`, and
    /// with no flag in code that was itself asked so).
    #[derive(Clone, Copy)]
    enum Callee {
        Account(u64),
        Code(psibase::Checksum256),
    }

    /// The account of this name, as a callee.
    fn named(name: &str) -> Callee {
        Callee::Account(account(name).value)
    }

    /// The same for either kind of callee.
    fn calls_callee(callee: Callee, flags: u64, then: &str) -> Vec<u8> {
        wat::parse_str(format!(
            r#"(module
  {CALL_IMPORT}
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64) (param $service i64) (param i64 i32 i32)
    (local $told i64)
    (local.set $told {call})
    {then}))"#,
            call = a_call(callee, flags)
        ))
        .unwrap()
    }

    /// One call of [`calls`]'s code, as wat: of `callee`, as the code
    /// itself, with no arguments and this value of `flags`. What it is
    /// given is written at address 64.
    ///
    /// Code is named by its hash (doc/consensus/claims-build.md, H.5):
    /// `service` 0, and as the action's data the 32 bytes of the hash,
    /// which the caller first writes at address 128. The sender is the
    /// number the caller was entered under, as the rule of every call
    /// asks: its account's where a service asks, and 0 in code that was
    /// itself asked, which is told no name.
    fn a_call(callee: Callee, flags: u64) -> String {
        match callee {
            Callee::Account(account) => format!(
                "(call $call (local.get $service) (i64.const {}) (i64.const 0) \
                 (i32.const 0) (i32.const 0) (i64.const {flags}) (i32.const 64) (i32.const 16))",
                account as i64
            ),
            Callee::Code(hash) => {
                let writes: String = hash
                    .chunks(8)
                    .enumerate()
                    .map(|(i, word)| {
                        format!(
                            "(i64.store (i32.const {}) (i64.const {})) ",
                            128 + 8 * i,
                            i64::from_le_bytes(word.try_into().unwrap())
                        )
                    })
                    .collect();
                format!(
                    "(block (result i64) {writes}(call $call (local.get $service) \
                     (i64.const 0) (i64.const 0) (i32.const 128) (i32.const 32) \
                     (i64.const {flags}) (i32.const 64) (i32.const 16)))"
                )
            }
        }
    }

    /// After a call, in [`calls`]'s code: it aborts with the bytes it was
    /// told of an abort with (-size - 1: they are at the destination).
    const ABORTS_IN_ITS_TURN: &str = "(call $abort (i32.const 64) \
        (i32.wrap_i64 (i64.sub (i64.const -1) (local.get $told))))";

    /// After a call: it returns the bytes it was given, whether they are
    /// what the callee returned or what the callee aborted with.
    const RETURNS_THEM: &str = "(if (i64.lt_s (local.get $told) (i64.const 0)) \
        (then (local.set $told (i64.sub (i64.const -1) (local.get $told))))) \
        (call $setRetval (i32.const 64) (i32.wrap_i64 (local.get $told)))";

    /// After a call: it aborts with `text`.
    fn aborts_with(text: &str) -> String {
        let written: String = text
            .bytes()
            .enumerate()
            .map(|(at, byte)| format!("(i32.store8 (i32.const {at}) (i32.const {byte})) "))
            .collect();
        format!(
            "{written}(call $abort (i32.const 0) (i32.const {}))",
            text.len()
        )
    }

    /// What a node runs in place of the chain's `cb`: code that calls the
    /// chain's `aborts`, is told of its abort, and aborts in its turn with
    /// the bytes it was given (-size - 1: they are at the destination).
    pub fn told_and_aborts() -> Vec<u8> {
        calls("aborts", 0, ABORTS_IN_ITS_TURN)
    }

    /// The same, but told of the abort it returns: it goes on.
    pub fn told_and_returns() -> Vec<u8> {
        calls("aborts", 0, "")
    }

    /// Code that returns this one byte. Asked as a claim's checker, 01 is
    /// its yes and 00 its no; the node reads neither.
    fn answers(byte: u8) -> Vec<u8> {
        wat::parse_str(format!(
            r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\{byte:02x}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $setRetval (i32.const 0) (i32.const 1))))"#
        ))
        .unwrap()
    }

    /// Code that traps.
    fn trapping() -> Vec<u8> {
        wat::parse_str(
            r#"(module
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32) (unreachable)))"#,
        )
        .unwrap()
    }

    /// Code that calls the code of the chain's `aborts` by its hash, with
    /// no flag as code that was asked calls, is told of its abort, and
    /// then does `then`.
    fn told_inside(then: &str) -> Vec<u8> {
        calls_callee(code_of(&says("abortMessage", "no")), 0, then)
    }

    /// A module's code as the chain stores it, as a callee: by its hash.
    fn code_of(module: &[u8]) -> Callee {
        Callee::Code(hash_of(&psibase::CodeByHashRow::of_module(module, 0, 0)))
    }

    pub const TRAP: &str = "wasm trap: wasm `unreachable` instruction executed";
    /// The node's refusal of a service that goes on after `call` told it
    /// of an abort; the abort that began it is named after it.
    pub const WENT_ON: &str = "a service went on after it was told of an abort";

    /// How the run of a node's own `cb` ends.
    pub enum Ends {
        /// It returns these bytes
        Returns(&'static [u8]),
        /// It aborts, with these
        Aborts(&'static str),
        /// The node ends it, with this error
        Fails(String),
    }

    /// Code a node runs in place of the chain's `cb`, which has a claim
    /// checked: it asks code the chain holds, with the value 3 of `call`'s
    /// flags, and then does one more thing.
    pub struct Asks {
        pub name: &'static str,
        pub own: Vec<u8>,
        /// What the call with the value 3 is answered: the bytes the asked
        /// code returned, or the error its run ended with
        pub answered: Result<&'static [u8], String>,
        pub ends: Ends,
    }

    /// EVERY WAY A CHECK INSIDE A CALL IN THE CALLBACK MODE GOES, AND WHAT
    /// THE CODE THAT ASKED DOES NEXT. The asked code accepts, refuses, or
    /// aborts, or is told of an abort of code IT called and aborts in its
    /// turn: each is an answer, after which the code that asked returns
    /// what it was given, or aborts with "mine". Or the asked code traps,
    /// or is told of an abort and returns: the node ends the run there. And
    /// one that has a claim checked, then calls the chain's `aborts`, is
    /// told, and aborts in its turn.
    pub fn checks_in_the_callback() -> Vec<Asks> {
        let asks = |checker: Vec<u8>, then: &str| calls_callee(code_of(&checker), 3, then);
        let no = || says("abortMessage", "no");
        let told_and_aborts = || told_inside(ABORTS_IN_ITS_TURN);
        let mine = aborts_with("mine");
        let went_on = format!("{WENT_ON}: no");
        let aborts_in_the_callback = format!(
            "(local.set $told {}) {ABORTS_IN_ITS_TURN}",
            a_call(named("aborts"), 0)
        );
        let row = |name, own, answered: Result<&'static [u8], &str>, ends| Asks {
            name,
            own,
            answered: answered.map_err(str::to_string),
            ends,
        };
        vec![
            row(
                "accepts-returns",
                asks(answers(1), RETURNS_THEM),
                Ok(&[1]),
                Ends::Returns(&[1]),
            ),
            row(
                "refuses-returns",
                asks(answers(0), RETURNS_THEM),
                Ok(&[0]),
                Ends::Returns(&[0]),
            ),
            row(
                "aborts-returns",
                asks(no(), RETURNS_THEM),
                Err("no"),
                Ends::Returns(b"no"),
            ),
            row(
                "told-returns",
                asks(told_and_aborts(), RETURNS_THEM),
                Err("no"),
                Ends::Returns(b"no"),
            ),
            row(
                "accepts-aborts",
                asks(answers(1), &mine),
                Ok(&[1]),
                Ends::Aborts("mine"),
            ),
            row(
                "refuses-aborts",
                asks(answers(0), &mine),
                Ok(&[0]),
                Ends::Aborts("mine"),
            ),
            row(
                "aborts-aborts",
                asks(no(), &mine),
                Err("no"),
                Ends::Aborts("mine"),
            ),
            row(
                "told-aborts",
                asks(told_and_aborts(), &mine),
                Err("no"),
                Ends::Aborts("mine"),
            ),
            row(
                "accepts-then-told",
                asks(answers(1), &aborts_in_the_callback),
                Ok(&[1]),
                Ends::Aborts("no"),
            ),
            row(
                "traps",
                asks(trapping(), RETURNS_THEM),
                Err(TRAP),
                Ends::Fails(TRAP.to_string()),
            ),
            row(
                "told-goes-on",
                asks(told_inside(""), RETURNS_THEM),
                Err(&went_on),
                Ends::Fails(went_on.clone()),
            ),
        ]
    }

    /// What the chain's `after` returns: for each of the four calls it
    /// makes after its first, the lowest byte of `call`'s result and the
    /// first byte it was given. The check that accepts: one byte, 01. `cb`
    /// with no flag: two bytes, "ok". The check that aborts: -3, which is
    /// an abort of two bytes, "no". `cb` in the callback mode: "ok".
    pub const AFTER: [u8; 8] = [1, 1, 2, b'o', 0xFD, b'n', 2, b'o'];

    pub fn signed(transaction: &Transaction) -> SignedTransaction {
        SignedTransaction {
            transaction: psio::pssz::Nested::new(transaction).unwrap(),
            proofs: Vec::new(),
            subjectiveData: None,
        }
    }

    /// A transaction of the chain after its first block, with these bytes
    /// for `transact` to read: `CALL`, or [`goto`] an account.
    pub fn transaction(data: &[u8]) -> Transaction {
        Transaction {
            tapos: Tapos::default(),
            actions: vec![Action {
                sender: conf(),
                service: conf(),
                rawData: data.to_vec(),
                ..Default::default()
            }],
            claims: Vec::new(),
        }
    }

    pub fn goto(callee: &str) -> Vec<u8> {
        [b"GOTO".as_slice(), &account(callee).value.to_le_bytes()].concat()
    }

    fn genesis() -> SignedTransaction {
        let service = |name: &str, flags: u64, code: Vec<u8>| {
            GenesisService::of_module(account(name), flags, 1, &code)
        };
        let then_told_and_goes_on = format!(
            "(drop (call $call (local.get $service) (i64.const {}) (i64.const 0) \
             (i32.const 0) (i32.const 0) (i64.const 0) (i32.const 64) (i32.const 16))) \
             (call $setRetval (i32.const 0) (i32.const 1))",
            account("denies").value as i64
        );
        // (`call`'s result and the first byte it was given, kept at `at`)
        let keeps = |at: u32, call: String| {
            format!(
                "(i32.store8 (i32.const {at}) (i32.wrap_i64 {call})) \
                 (i32.store8 (i32.const {}) (i32.load8_u (i32.const 64))) ",
                at + 1
            )
        };
        let then_asks_and_calls = [
            keeps(32, a_call(code_of(&answers(1)), 3)),
            keeps(34, a_call(named("cb"), 0)),
            keeps(36, a_call(code_of(&says("abortMessage", "no")), 3)),
            keeps(38, a_call(named("cb"), 2)),
            "(call $setRetval (i32.const 32) (i32.const 8))".to_string(),
        ]
        .concat();
        // (a hash that no code of the chain has)
        let then_asks_none = format!("(drop {})", a_call(Callee::Code([1; 32].into()), 3));
        // The 30 that fill a transaction's room, and what asks or calls
        // each of them in turn, and `accepts` after them where that is
        // one too many: codes by their hashes with the value 3, accounts
        // by their names with no flag.
        let fillers = || (2u8..32).map(|byte| (format!("code{byte}"), answers(byte)));
        let then_each = |flags: u64, and_one_more: bool| {
            let number = |name: &str, code: Vec<u8>| match flags {
                3 => code_of(&code),
                _ => named(name),
            };
            fillers()
                .map(|(name, code)| number(&name, code))
                .chain(and_one_more.then(|| number("accepts", answers(1))))
                .map(|callee| format!("(drop {}) ", a_call(callee, flags)))
                .collect::<String>()
        };
        signed(&Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                rawData: psio::to_pssz(&GenesisActionData {
                    debug: None,
                    memo: String::new(),
                    services: [
                        GenesisService::of_module(
                            psibase::TRANSACTION_SERVICE,
                            CodeRow::IS_PRIVILEGED,
                            1,
                            &transact(),
                        ),
                        service("cb", CodeRow::ALLOW_CALLBACK_MODE, says("setRetval", "ok")),
                        service("aborts", 0, says("abortMessage", "no")),
                        service("denies", 0, says("abortMessage", "theirs")),
                        service("goeson", 0, calls("cb", 2, &then_told_and_goes_on)),
                        service("traps", 0, calls("cb", 2, "(unreachable)")),
                        service("accepts", 0, answers(1)),
                        service("refuses", 0, answers(0)),
                        service("trapsin", 0, trapping()),
                        service("toldturn", 0, told_inside(ABORTS_IN_ITS_TURN)),
                        service("toldon", 0, told_inside("")),
                        service("after", 0, calls("cb", 2, &then_asks_and_calls)),
                        service("asksnone", 0, calls("cb", 2, &then_asks_none)),
                        service("asks30", 0, calls("cb", 2, &then_each(3, false))),
                        service("asks31", 0, calls("cb", 2, &then_each(3, true))),
                        service("calls30", 0, calls("cb", 2, &then_each(0, false))),
                        service("calls31", 0, calls("cb", 2, &then_each(0, true))),
                    ]
                    .into_iter()
                    .chain(fillers().map(|(name, code)| service(&name, 0, code)))
                    .collect(),
                }),
                ..Default::default()
            }],
            claims: Vec::new(),
        })
    }

    pub struct Node {
        _scratch: Scratch,
        system_context: Rc<SystemContext>,
        writer: WriterPtr,
        revision: ConstRevisionPtr,
        /// The traces of the transactions of the last block this node
        /// applied, or began to apply
        pub traces: Vec<TransactionTrace>,
    }

    impl Node {
        fn new(name: &str) -> Node {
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
            Node {
                _scratch: scratch,
                system_context,
                writer,
                revision,
                traces: Vec::new(),
            }
        }
        fn context(&self, producing: bool) -> Rc<BlockContext> {
            BlockContext::new(
                &self.system_context,
                self.revision.clone(),
                self.writer.clone(),
                producing,
            )
            .unwrap()
        }
        /// This node runs `module` in place of the chain's code of
        /// `account` wherever a node may run its own (a call in the
        /// callback mode): a node-local service that stands for a
        /// chain's, as the node's own packages are stored.
        fn runs_its_own(&self, account: AccountNumber, module: &[u8]) {
            // (stored as the chain stores code: known by the hash of
            // what is kept)
            let by_hash = psibase::CodeByHashRow::of_module(module, 0, 0);
            let row = CodeRow {
                codeNum: account,
                flags: CodeRow::IS_REPLACEMENT,
                codeHash: by_hash.codeHash.clone(),
                vmType: 0,
                vmVersion: 0,
            };
            let shared = &self.system_context.shared_database;
            shared
                .kv_put_subjective(
                    &self.writer,
                    DbId::NativeSubjective,
                    &psio::to_key(&row.key()),
                    &psio::to_pssz(&row),
                )
                .unwrap();
            shared
                .kv_put_subjective(
                    &self.writer,
                    DbId::NativeSubjective,
                    &psio::to_key(&by_hash.key()),
                    &psio::to_pssz(&by_hash),
                )
                .unwrap();
        }
        /// Produces a block of these transactions, or says why the first
        /// that was refused was refused.
        pub fn produce(
            &mut self,
            transactions: Vec<SignedTransaction>,
            undo: bool,
        ) -> Result<(Block, Checksum256), String> {
            let bc = self.context(true);
            bc.start(None, AccountNumber::default(), 0, 0).unwrap();
            for transaction in transactions {
                let (_trace, result) = bc.push_transaction(transaction, undo, true);
                result.map_err(|e| e.what())?;
            }
            let (revision, id) = bc
                .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
                .unwrap();
            self.revision = revision;
            let block = bc.current.borrow().clone();
            Ok((block, id))
        }
        /// Applies a block another node produced: its id here.
        pub fn apply(&mut self, block: &Block) -> Result<Checksum256, String> {
            let bc = self.context(false);
            bc.make_state_delta(block.header.previousDelta)
                .map_err(|e| e.what())?;
            bc.start_block(block.clone()).map_err(|e| e.what())?;
            let executed = bc.exec_all_in_block(None);
            self.traces = bc.transaction_traces.borrow().clone();
            executed.map_err(|e| e.what())?;
            let (revision, id) = bc
                .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
                .map_err(|e| e.what())?;
            self.revision = revision;
            Ok(id)
        }
        /// What this node refuses a block with that no node could have
        /// produced: `like`, a block this node could apply, with
        /// `transaction` for its transactions and these answers recorded
        /// for it. The text, and the cause in the transaction's trace.
        /// Nothing of the block is kept.
        pub fn refuses(
            &mut self,
            like: &Block,
            transaction: &Transaction,
            recorded: &[&[u8]],
        ) -> Result<(), (String, Option<u8>)> {
            let mut block = like.clone();
            block.transactions = vec![psio::pssz::Nested::new(transaction).unwrap()];
            block.subjectiveData = vec![recorded.iter().map(|answer| answer.to_vec()).collect()];
            block.proofs = block.proofs.map(|_| vec![Vec::new()]);
            let bc = self.context(false);
            bc.make_state_delta(block.header.previousDelta).unwrap();
            bc.start_block(block).unwrap();
            let executed = bc.exec_all_in_block(None);
            self.traces = bc.transaction_traces.borrow().clone();
            let cause = self.traces.last().and_then(|trace| trace.cause);
            executed.map_err(|e| (e.what(), cause))
        }
        /// The row the chain's `transact` keeps, as this node's head has it
        pub fn answer(&self) -> Option<Vec<u8>> {
            let database = psinode_native::db::Database::new(
                self.system_context.shared_database.clone(),
                self.revision.clone(),
            );
            let _reading = database.start_read().unwrap();
            database
                .kv_get_raw(DbId::Service, b"answer")
                .unwrap()
                .map(|row| row.to_vec())
        }
        /// The error the trace of the last block's first transaction has
        /// at the first call its first action made: for a transaction
        /// with `CALL`, at the call in the callback mode.
        pub fn error_at_the_call(&self) -> Option<String> {
            self.traces[0].action_traces[0]
                .inner_traces
                .iter()
                .find_map(|inner| match &inner.inner {
                    psibase::InnerTraceEnum::ActionTrace(trace) => Some(trace.error_text()),
                    _ => None,
                })
                .expect("the action made a call")
        }
        /// What the same trace has of the first call that the service
        /// called there made in its turn: what it returned, or the error
        /// its run ended with. For a node whose own `cb` has a claim
        /// checked, that is the check.
        pub fn check_at_the_call(&self) -> Option<Result<Vec<u8>, String>> {
            let first_call = |trace: &psibase::ActionTrace| {
                trace
                    .inner_traces
                    .iter()
                    .find_map(|inner| match &inner.inner {
                        psibase::InnerTraceEnum::ActionTrace(trace) => Some(trace.clone()),
                        _ => None,
                    })
            };
            let check = first_call(&first_call(&self.traces[0].action_traces[0])?)?;
            Some(match check.error_text() {
                Some(error) => Err(error),
                None => Ok(check.raw_retval),
            })
        }
    }

    /// The chain: its first block, and the node that produced it.
    pub struct CallbackChain {
        name: String,
        pub producer: Node,
        first: Block,
        first_id: Checksum256,
    }

    impl CallbackChain {
        pub fn new(name: &str) -> CallbackChain {
            let mut producer = Node::new(&format!("{name}-producer"));
            let (first, first_id) = producer.produce(vec![genesis()], false).unwrap();
            CallbackChain {
                name: name.to_string(),
                producer,
                first,
                first_id,
            }
        }
        /// One more node, which has applied the first block. `own`: what
        /// it runs in place of the chain's `cb`.
        pub fn node(&self, name: &str, own: Option<&[u8]>) -> Node {
            let mut node = Node::new(&format!("{}-{name}", self.name));
            assert_eq!(node.apply(&self.first), Ok(self.first_id));
            if let Some(own) = own {
                node.runs_its_own(account("cb"), own);
            }
            node
        }
    }

    /// What `transact` keeps of a call that was answered "ok": the size 2,
    /// and the bytes in a destination of 8.
    pub fn told_ok() -> Option<Vec<u8>> {
        Some([2i64.to_le_bytes().to_vec(), b"ok\0\0\0\0\0\0".to_vec()].concat())
    }

    /// The same of a call that was answered these bytes, which are at
    /// most 8.
    pub fn told(answer: &[u8]) -> Option<Vec<u8>> {
        let mut given = [0u8; 8];
        given[..answer.len()].copy_from_slice(answer);
        Some([(answer.len() as i64).to_le_bytes(), given].concat())
    }
}

/// A NODE THAT APPLIES A BLOCK DROPS THE FAILURE OF A CALL IN THE CALLBACK
/// MODE, WHATEVER THE FAILURE WAS. What a service does in the callback mode
/// is a node's own business: a node may run code of its own in place of
/// the chain's there, and what the call answers a transaction is what the
/// block recorded. So the node that produced the block ran the call, it
/// returned, and the transaction is in the block; a node that applies the
/// block runs the call for itself, and where it fails there the failure is
/// dropped and the transaction goes on with the recorded answer.
///
/// Here the call fails on the applying node in two ways. The service
/// called aborts: dropped, and the node agrees with the block. The service
/// called is told of the abort of a service IT called, and aborts in its
/// turn: that has to be dropped the same way. (As the node was, the second
/// left the transaction aborting on that node, which then refused a block
/// the producer had made: gofractally/psibase#3326.)
#[test]
fn a_node_that_applies_a_block_drops_a_callbacks_failure_that_began_in_its_callee() {
    use callback_mode::*;
    // What a node runs in place of the chain's `cb`. One aborts with
    // "mine". The other calls the chain's `aborts`, is told of its abort,
    // and aborts in its turn with the bytes it was given.
    let aborts_itself = says("abortMessage", "mine");
    let told_and_aborts = told_and_aborts();
    // A transaction for which `transact` makes the call
    let calling = signed(&transaction(b"CALL"));

    // Four nodes on one chain. Two run the chain's `cb`; the two others
    // run code of their own in its place.
    let mut chain = CallbackChain::new("callback-abort");
    let mut plain = chain.node("plain", None);
    let mut direct = chain.node("direct", Some(&aborts_itself));
    let mut nested = chain.node("nested", Some(&told_and_aborts));

    // THE NODE THAT PRODUCES runs the chain's `cb`: the call returns "ok",
    // the transaction is in the block, and the block records the answer.
    let (block, id_here) = chain.producer.produce(vec![calling.clone()], true).unwrap();
    assert_eq!(block.transactions.len(), 1);
    assert_eq!(block.subjectiveData, vec![vec![b"ok".to_vec()]]);
    assert_eq!(chain.producer.answer(), told_ok());
    // A node that applies it and runs the chain's `cb` too agrees
    assert_eq!(plain.apply(&block), Ok(id_here));
    assert_eq!(plain.answer(), told_ok());

    // WHERE A NODE THAT RUNS SUCH CODE OF ITS OWN PRODUCES, the failure is
    // not dropped: the caller of the call is told of the abort as of any
    // callee's, so the transaction fails on that node and is in no block
    // of its making. With either code.
    for (name, own) in [
        ("produces-1", &aborts_itself),
        ("produces-2", &told_and_aborts),
    ] {
        let mut node = chain.node(name, Some(own));
        let refused = node.produce(vec![calling.clone()], true).err();
        assert!(
            refused.as_deref().is_some_and(
                |text| text.starts_with("a service went on after it was told of an abort")
            ),
            "{refused:?}"
        );
    }

    // A NODE WHOSE OWN `cb` ABORTS. The failure is dropped: the
    // transaction is answered what the block recorded, and the node
    // agrees with the block. THAT THE NODE RAN ITS OWN CODE FOR THE CALL,
    // AND THAT THE RUN FAILED, is in the node's own trace: the error at
    // the call is that code's abort, beside the recorded answer. (A node
    // that did not run the call at all would agree with the block too.)
    assert_eq!(direct.apply(&block), Ok(id_here));
    assert_eq!(direct.answer(), told_ok());
    assert_eq!(direct.error_at_the_call().as_deref(), Some("mine"));

    // A NODE WHOSE OWN `cb` IS TOLD OF AN ABORT AND ABORTS IN ITS TURN.
    // The same: the failure of the call is this node's own business. The
    // error at the call is "no": the node's code aborted with the bytes
    // it was told, which are those of the abort of the chain's `aborts`.
    assert_eq!(nested.apply(&block), Ok(id_here));
    assert_eq!(nested.answer(), told_ok());
    assert_eq!(nested.error_at_the_call().as_deref(), Some("no"));
}

/// THE SAME WHERE THE SERVICE CALLED IS TOLD OF AN ABORT AND RETURNS. A
/// service that was told of an abort and goes on has failed, by the node's
/// rule; in the callback mode on a node that applies a block that failure
/// is dropped as every other is. The node's own trace shows it at the
/// call, beside the answer the block recorded.
#[test]
fn a_callback_that_was_told_of_an_abort_and_returned_is_dropped_as_one_that_failed() {
    use callback_mode::*;
    let mut chain = CallbackChain::new("callback-returns");
    let mut plain = chain.node("plain", None);
    let mut returns = chain.node("returns", Some(&told_and_returns()));
    let (block, id_here) = chain
        .producer
        .produce(vec![signed(&transaction(b"CALL"))], true)
        .unwrap();

    assert_eq!(plain.apply(&block), Ok(id_here));
    assert_eq!(plain.error_at_the_call(), None);

    assert_eq!(returns.apply(&block), Ok(id_here));
    assert_eq!(returns.answer(), told_ok());
    assert_eq!(
        returns.error_at_the_call().as_deref(),
        Some("a service went on after it was told of an abort: no")
    );
}

/// AN ABORT THAT IS THE TRANSACTION'S OWN STILL ENDS IT, after a failure
/// of a call in the callback mode that the node dropped. The chain's
/// `goeson` makes the call in the callback mode, then calls `denies`, is
/// told of its abort ("theirs"), and goes on. No node takes that
/// transaction: not one that produces, and not one that applies a block
/// with it, whatever the node ran for the call before and however that
/// failed. And the abort that is named is the transaction's own, not one
/// that was dropped with the call.
#[test]
fn an_abort_of_the_transactions_own_still_ends_it_after_a_dropped_callback_failure() {
    use callback_mode::*;
    const WENT_ON: &str = "a service went on after it was told of an abort: theirs";
    let told_and_goes_on = transaction(&goto("goeson"));
    let mut chain = CallbackChain::new("callback-then-told");
    let own: [(&str, Option<Vec<u8>>); 4] = [
        ("plain", None),
        ("direct", Some(says("abortMessage", "mine"))),
        ("nested", Some(told_and_aborts())),
        ("returns", Some(told_and_returns())),
    ];
    let mut nodes: Vec<Node> = own
        .iter()
        .map(|(name, own)| chain.node(name, own.as_deref()))
        .collect();

    // The node that produces refuses the transaction
    assert_eq!(
        chain
            .producer
            .produce(vec![signed(&told_and_goes_on)], true)
            .err()
            .as_deref(),
        Some(WENT_ON)
    );
    // A block the chain can have next, for its header
    let (like, _) = chain
        .producer
        .produce(vec![signed(&transaction(b"CALL"))], true)
        .unwrap();
    // Every node that applies a block with it refuses the block, for the
    // same reason
    for ((name, _), node) in own.iter().zip(&mut nodes) {
        assert_eq!(
            node.refuses(&like, &told_and_goes_on, &[b"ok"]),
            Err((WENT_ON.to_string(), Some(Cause::Refused as u8))),
            "{name}"
        );
    }
}

/// NOTHING OF A DROPPED FAILURE IS TOLD TO THE TRANSACTION LATER. Where a
/// node's own code aborted in the callback mode and the failure was
/// dropped, what the node raises afterwards is the node's failure still: a
/// trap of the transaction's own code is a trap, and its caller is not
/// told of an abort, with the bytes of the dropped one, to run on with. The
/// chain's `traps` makes the call in the callback mode and traps; and a
/// block that records no answer for the call is refused for that.
#[test]
fn a_trap_after_a_dropped_callback_abort_is_a_trap_and_no_abort() {
    use callback_mode::*;
    const TRAP: &str = "wasm trap: wasm `unreachable` instruction executed";
    const NO_ANSWER: &str = "missing subjective data";
    let then_traps = transaction(&goto("traps"));
    let calling = transaction(b"CALL");
    let mut chain = CallbackChain::new("callback-then-trap");
    let own: [(&str, Option<Vec<u8>>); 3] = [
        ("plain", None),
        ("direct", Some(says("abortMessage", "mine"))),
        ("nested", Some(told_and_aborts())),
    ];
    let mut nodes: Vec<Node> = own
        .iter()
        .map(|(name, own)| chain.node(name, own.as_deref()))
        .collect();

    assert_eq!(
        chain
            .producer
            .produce(vec![signed(&then_traps)], true)
            .err()
            .as_deref(),
        Some(TRAP)
    );
    let (like, _) = chain
        .producer
        .produce(vec![signed(&calling)], true)
        .unwrap();
    for ((name, _), node) in own.iter().zip(&mut nodes) {
        // The trap of the transaction's own code, after the call
        assert_eq!(
            node.refuses(&like, &then_traps, &[b"ok"]),
            Err((TRAP.to_string(), Some(Cause::Trap as u8))),
            "{name}"
        );
        // No answer recorded for the call: the node's refusal, raised
        // where the call would be answered
        assert_eq!(
            node.refuses(&like, &calling, &[]),
            Err((NO_ANSWER.to_string(), Some(Cause::Node as u8))),
            "{name}"
        );
    }
}

/// A CLAIM CHECKED INSIDE A CALL IN THE CALLBACK MODE, ON A NODE THAT
/// APPLIES A BLOCK, IS THAT NODE'S OWN BUSINESS LIKE THE REST OF THE RUN.
/// The node that produced the block ran the chain's `cb`, which asks
/// nothing. Each node here runs code of its own in its place, which has a
/// claim checked (a call with the value 3 of `call`'s flags) and then
/// returns or aborts: every way of [`callback_mode::checks_in_the_callback`].
///
/// Each of them agrees with the block and keeps the answer the block
/// recorded. And each made the check: its own trace has, under the call
/// in the callback mode, what the check was answered, and at the call how
/// the run ended. That is where the two things the node puts back meet.
/// What a check was told of aborts ends with the check: code that asked,
/// and whose check was told of an abort inside, is told of none itself,
/// and returns. What the run in the callback mode knows of aborts ends
/// with that run: the transaction goes on and is in the block.
#[test]
fn a_check_asked_in_the_callback_mode_is_an_applying_nodes_own_business() {
    use callback_mode::*;
    let mut chain = CallbackChain::new("callback-check");
    let (block, id_here) = chain
        .producer
        .produce(vec![signed(&transaction(b"CALL"))], true)
        .unwrap();
    assert_eq!(block.subjectiveData, vec![vec![b"ok".to_vec()]]);

    for asks in checks_in_the_callback() {
        let name = asks.name;
        let mut node = chain.node(name, Some(&asks.own));
        assert_eq!(node.apply(&block), Ok(id_here), "{name}");
        assert_eq!(node.answer(), told_ok(), "{name}");
        // The check, as this node ran it
        assert_eq!(
            node.check_at_the_call(),
            Some(asks.answered.map(|bytes| bytes.to_vec())),
            "{name}"
        );
        // and how the run of the node's own code ended
        let failure = match asks.ends {
            Ends::Returns(_) => None,
            Ends::Aborts(text) => Some(text.to_string()),
            Ends::Fails(text) => Some(text),
        };
        assert_eq!(node.error_at_the_call(), failure, "{name}");
    }
}

/// THE SAME CODE WHERE A BLOCK IS PRODUCED. A node that produces runs the
/// call in the callback mode for the block: what its own code returns is
/// the answer the block records, and a failure is not dropped there.
///
/// Where the code returns after its check, the block records what it
/// returned, which is what the check was answered: and a node that
/// applies the block with the same code, and one with the chain's, agree
/// with it and keep the same answer. The node with the same code ran the
/// check too, and its run ended as the producer's did: with no error.
///
/// Where the code aborts after its check, the caller is told and goes on:
/// the node's refusal, which names the abort of the code that asked and
/// not an abort its check was told of. Where the node ended the check,
/// the transaction ends with that. Neither is in a block of that node.
#[test]
fn a_check_asked_in_the_callback_mode_answers_alike_where_a_block_is_made_and_applied() {
    use callback_mode::*;
    let chain = CallbackChain::new("callback-check-made");
    let calling = signed(&transaction(b"CALL"));

    for asks in checks_in_the_callback() {
        let name = asks.name;
        let mut produces = chain.node(&format!("{name}-produces"), Some(&asks.own));
        let produced = produces.produce(vec![calling.clone()], true);
        let answer = match asks.ends {
            Ends::Returns(answer) => answer,
            Ends::Aborts(text) => {
                assert_eq!(produced.err(), Some(format!("{WENT_ON}: {text}")), "{name}");
                continue;
            }
            Ends::Fails(text) => {
                assert_eq!(produced.err(), Some(text), "{name}");
                continue;
            }
        };
        let (block, id_here) = produced.unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(block.subjectiveData, vec![vec![answer.to_vec()]], "{name}");
        assert_eq!(produces.answer(), told(answer), "{name}");

        let mut same = chain.node(&format!("{name}-applies"), Some(&asks.own));
        assert_eq!(same.apply(&block), Ok(id_here), "{name}");
        assert_eq!(same.answer(), told(answer), "{name}");
        assert_eq!(
            same.check_at_the_call(),
            Some(asks.answered.map(|bytes| bytes.to_vec())),
            "{name}"
        );
        assert_eq!(same.error_at_the_call(), None, "{name}");

        let mut plain = chain.node(&format!("{name}-plain"), None);
        assert_eq!(plain.apply(&block), Ok(id_here), "{name}");
        assert_eq!(plain.answer(), told(answer), "{name}");
    }
}

/// WHAT A TRANSACTION DOES AFTER A CALL IN THE CALLBACK MODE GOES ON A
/// NODE THAT APPLIES THE BLOCK AS IT WENT WHERE THE BLOCK WAS MADE,
/// whatever that node's own code asked inside the call, and however the
/// check and the run around it ended. Nothing of the check is left on
/// the transaction. The nodes: one that runs the chain's `cb`, and one
/// for each way of [`callback_mode::checks_in_the_callback`].
///
/// One block of three transactions, each of which makes the call first.
///
/// THE ROOM FOR SERVICES. A check asked inside the call is counted with
/// the call's own services, which are the node's business, and takes
/// none of the transaction's room. `asks30` then has claims checked by 30
/// codes and `calls30` calls 30 accounts: with `transact` and the service
/// itself that is the 32 a transaction of this chain may have, to the
/// one. A node that had counted its own check among them would refuse
/// the block.
///
/// THE TRANSACTION'S OWN CHECKS AND CALLS (`after`). A claim checked
/// after the call is answered as on the producer, by code that returns
/// and by code that aborts; a call with no flag reaches the account it
/// names, and is not taken for a call inside a check, where code is
/// named by its hash; and a second call in the callback mode is
/// answered what the block recorded. What `after` was answered is in the
/// chain's state, the same on every node.
#[test]
fn what_follows_a_check_asked_in_the_callback_mode_goes_as_where_the_block_was_made() {
    use callback_mode::*;
    let mut chain = CallbackChain::new("callback-check-then");
    let mut nodes = vec![("plain", chain.node("plain", None))];
    for asks in checks_in_the_callback() {
        nodes.push((asks.name, chain.node(asks.name, Some(&asks.own))));
    }

    let (block, id_here) = chain
        .producer
        .produce(
            ["asks30", "calls30", "after"]
                .map(|service| signed(&transaction(&goto(service))))
                .to_vec(),
            true,
        )
        .unwrap();
    // (the answers recorded: of one call in the callback mode each, and
    // of two for `after`)
    let ok = || b"ok".to_vec();
    assert_eq!(
        block.subjectiveData,
        vec![vec![ok()], vec![ok()], vec![ok(), ok()]]
    );
    assert_eq!(chain.producer.answer(), told(&AFTER));

    for (name, node) in &mut nodes {
        assert_eq!(node.apply(&block), Ok(id_here), "{name}");
        assert_eq!(node.answer(), told(&AFTER), "{name}");
    }
}

/// AND WHAT NO NODE TAKES AFTER SUCH A CALL, NO NODE TAKES, for the same
/// reason and with the same cause: the node that produces, a node that
/// applies with the chain's `cb`, and one for each way of
/// [`callback_mode::checks_in_the_callback`].
///
/// NO ABORT INSIDE THE CALL IS THE TRANSACTION'S. An abort of the
/// transaction's own of which a service was told and went on (`goeson`)
/// is named by itself: not by an abort the check was told of, and not by
/// the abort of the code that asked. A trap of the transaction's own
/// (`traps`) is a trap, and no abort handed to a caller with the bytes of
/// one that was dropped.
///
/// A CHECK THAT IS REFUSED IS REFUSED ALIKE: one that names code the
/// chain does not hold (`asksnone`), and one that is one more than the
/// transaction has room for (`asks31`).
///
/// A CALL THAT IS REFUSED IS REFUSED ALIKE, and as a call of the
/// transaction's: `calls31` calls one account more than the transaction
/// has room for, and is refused with the chain's limit. (A node on which
/// something of its check were still open would count those calls with
/// the check, and not refuse them so.)
#[test]
fn what_no_node_takes_after_a_check_asked_in_the_callback_mode_no_node_takes() {
    use callback_mode::*;
    const NOT_HELD: &str = "the claim names code this chain does not hold";
    const NO_ROOM: &str = "service limit exceeded: at most 32 services in one transaction";
    let went_on = format!("{WENT_ON}: theirs");
    let no_node_takes: Vec<(Transaction, &str, u8)> = [
        ("goeson", went_on.as_str(), Cause::Refused),
        ("traps", TRAP, Cause::Trap),
        ("asksnone", NOT_HELD, Cause::Code),
        ("asks31", NO_ROOM, Cause::Limit),
        ("calls31", NO_ROOM, Cause::Limit),
    ]
    .into_iter()
    .map(|(service, why, cause)| (transaction(&goto(service)), why, cause as u8))
    .collect();

    let mut chain = CallbackChain::new("callback-check-refused");
    let mut nodes = vec![("plain", chain.node("plain", None))];
    for asks in checks_in_the_callback() {
        nodes.push((asks.name, chain.node(asks.name, Some(&asks.own))));
    }

    // The node that produces refuses each
    for (refused, why, _) in &no_node_takes {
        assert_eq!(
            chain
                .producer
                .produce(vec![signed(refused)], true)
                .err()
                .as_deref(),
            Some(*why)
        );
    }
    // A block the chain can have next, for its header
    let (like, _) = chain
        .producer
        .produce(vec![signed(&transaction(b"CALL"))], true)
        .unwrap();
    // Every node that applies a block with one of them refuses the block
    // (the answer recorded is for its one call in the callback mode)
    for (name, node) in &mut nodes {
        for (refused, why, cause) in &no_node_takes {
            assert_eq!(
                node.refuses(&like, refused, &[b"ok"]),
                Err((why.to_string(), Some(*cause))),
                "{name}: {why}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// AN INQUIRY, AND NO RULE: CODE THAT ADMISSION ADMITS AND WHAT THE NODE THEN
// DOES WITH IT (the engine's side of each case is
// `rust/node/psizam/tests/sections_the_engine_reads.rs`). Each test states
// what is seen in the node as it is. Nothing here mends anything.
// ---------------------------------------------------------------------------

/// A module with a custom section after everything it holds.
fn with_custom_section(wasm: &[u8], name: &str, content: &[u8]) -> Vec<u8> {
    fn leb(mut number: usize, out: &mut Vec<u8>) {
        loop {
            let byte = (number & 0x7f) as u8;
            number >>= 7;
            if number == 0 {
                out.push(byte);
                return;
            }
            out.push(byte | 0x80);
        }
    }
    let mut body = Vec::new();
    leb(name.len(), &mut body);
    body.extend_from_slice(name.as_bytes());
    body.extend_from_slice(content);
    let mut out = wasm.to_vec();
    out.push(0);
    leb(body.len(), &mut out);
    out.extend_from_slice(&body);
    out
}

/// The names of the custom sections of a module, in the order it holds
/// them.
fn custom_sections(wasm: &[u8]) -> Vec<String> {
    fn leb(wasm: &[u8], at: &mut usize) -> usize {
        let (mut number, mut shift) = (0, 0);
        loop {
            let byte = wasm[*at];
            *at += 1;
            number |= ((byte & 0x7f) as usize) << shift;
            shift += 7;
            if byte & 0x80 == 0 {
                return number;
            }
        }
    }
    let mut names = Vec::new();
    let mut at = 8;
    while at < wasm.len() {
        let id = wasm[at];
        at += 1;
        let size = leb(wasm, &mut at);
        if id == 0 {
            let mut name = at;
            let length = leb(wasm, &mut name);
            names.push(String::from_utf8_lossy(&wasm[name..name + length]).into_owned());
        }
        at += size;
    }
    names
}

/// The smallest code that can check a claim or be a service: a memory,
/// `psibase_alloc`, and `called`, which runs `body`. Two functions, and
/// the node's `setRetval`, which is the function 0 ([`SET_RETVAL`]).
///
/// NO CUSTOM SECTION: the text names nothing (a function, a global and a
/// data segment are written by their numbers), because the assembler
/// writes a custom section `name` for a module whose text names anything.
/// So "code of no custom section" is that, and code with a section a test
/// gives it holds that one alone.
fn small_code(memory: &str, items: &str, body: &str) -> Vec<u8> {
    let wasm = wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func (param i32 i32)))
  (memory (export "memory") {memory})
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  {items}
  (func (export "called") (param i64 i64 i64 i32 i32) {body}))"#
    ))
    .unwrap();
    assert_eq!(custom_sections(&wasm), Vec::<String>::new());
    wasm
}

/// The node's `setRetval` in [`small_code`]: its one import, the function
/// 0.
const SET_RETVAL: &str = "call 0";

/// `called` returns the one byte 01: a claim's code accepts so.
const RETURNS_ONE: &str = "(call 0 (i32.const 0) (i32.const 1))";

/// A start function of [`small_code`] that accepts: it is written after
/// `psibase_alloc`, so it is the function 2.
const START_ACCEPTS: &str = "(func (call 0 (i32.const 0) (i32.const 1))) (start 2)";

/// What the check of a transaction's one claim, which names the code of
/// `row`, answers on the chain's head: what its run left, or the failure
/// as the node holds it (its kind, its cause and its words).
fn claim_checked(
    chain: &Chain,
    row: &psibase::CodeByHashRow,
) -> Result<psibase::claim_gas::Run, psinode_native::Error> {
    let trx = claims_trx(
        chain.head_slot(),
        one_claim_budget(),
        &[(hash_of(row), b"a proof".to_vec())],
        None,
    );
    let (_, checked) = chain.proofs_block().verify_proofs(
        trx.transaction.bytes(),
        &trx.proofs,
        None,
        None,
        &[],
        StatedGas::Held,
    );
    checked.map(|checked| {
        assert_eq!(checked.runs.len(), 1);
        checked.runs[0]
    })
}

/// What a call of the account `name`, which is given the code of `row`,
/// ends with where the conformance service makes it in a transaction: the
/// words and the cause's number, or `None` where it returned.
fn service_called(
    chain: &mut Chain,
    name: &str,
    row: &psibase::CodeByHashRow,
) -> Option<(String, Option<u32>)> {
    let account: AccountNumber = name.parse().unwrap();
    give_code(chain, &[account], row);
    let script = Ops::new()
        .call(conf().value, account.value, 0, &[], 0, 8)
        .done();
    let trace = chain.run(script);
    trace
        .error_text()
        .map(|text| (text.to_string(), chain.last_cause))
}

/// [`with_custom_section`], with the section before everything the module
/// holds, right after the 8 bytes of its header.
fn with_custom_section_first(wasm: &[u8], name: &str, content: &[u8]) -> Vec<u8> {
    let section = with_custom_section(&[], name, content);
    [&wasm[..8], &section[..], &wasm[8..]].concat()
}

/// One run case of `doc/consensus/vectors/claim-code-run.json`: code, and
/// what the check of a claim that names it comes to. `Ok`: the claim is
/// accepted, and this is what its run counted. `Err`: the check fails, in
/// these words.
struct RunCase {
    name: String,
    wasm: Vec<u8>,
    outcome: Result<u64, &'static str>,
}

/// What a claim's code of [`small_code`] counts where it accepts and does
/// nothing else, by the rule's numbers: `psibase_alloc` is entered for the
/// proof and gives its constant (1 for the function that begins, 1 for the
/// constant), and `called` is entered and accepts.
const SMALL_ACCEPTS: u64 = (1 + 1) + (1 + ACCEPTS);

/// `called` ends its run at once (`unreachable`) unless the i32 that
/// `value` leaves is `expected`.
fn holds(value: &str, expected: i32) -> String {
    format!("(if (i32.ne {value} (i32.const {expected})) (then (unreachable)))")
}

/// What [`holds`] counts over what `value` counts: the constant, the
/// comparison, `if`.
const HOLDS: u64 = 1 + 1 + IF;
/// What a store counts. The number is the rule (4.1, "THE WEIGHTS").
const STORE: u64 = 16;

/// What the check of a claim comes to: accepted, and what its run
/// counted; or failed, in these words.
type Outcome = Result<u64, &'static str>;

/// The Rust node program's words where a data segment does not lie in the
/// memory and no instance is made.
const SEGMENT_OUTSIDE: &str = "wasm trap: out of bounds memory access";

/// The two forms of the one-page profile as a module declares it in a
/// section `psizam.execution` (pointers of 16 bits, and of 32), and no
/// section.
const FORMS: [(&str, Option<[u8; 4]>); 3] = [
    (
        "that declares the one-page profile, pointers of 16 bits,",
        Some([0x01, 0x10, 0x10, 0x00]),
    ),
    (
        "that declares the one-page profile, pointers of 32 bits,",
        Some([0x01, 0x10, 0x20, 0x00]),
    ),
    ("that declares no profile", None),
];

/// THE RUN CASES OF THE ONE-PAGE PROFILE (`doc/consensus/claims.md`,
/// section 7, "WHAT DIFFERS IN THE RUN"): what the code does, the body of
/// its `called`, what the check of a claim that names it comes to where
/// the module declares the profile (either form), and where it declares
/// none (`None`: no such case). Every module has one page that may never
/// be more, and the byte 01 at the address 0.
fn one_page_cases() -> Vec<(&'static str, String, Outcome, Option<Outcome>)> {
    const OUTSIDE: &str = "wasm trap: out of bounds memory access";
    const AT_65536: &str = "memory fault at wasm address 0x10000 in linear memory of size \
        0x10000: wasm trap: out of bounds memory access";
    const AT_THE_LAST: &str = "memory fault at wasm address 0xffffffff in linear memory of size \
        0x10000: wasm trap: out of bounds memory access";
    const AT_131070: &str = "memory fault at wasm address 0x1fffe in linear memory of size \
        0x10000: wasm trap: out of bounds memory access";
    const NO_SPAN: &str = "host span is outside linear memory";
    // The byte at 65,535 + 65,535 = 131,070, above the page: the largest
    // address in 16 bits, and the largest offset such a module may write.
    const ABOVE: &str = "offset=65535 (i32.const 65535)";
    const EIGHT: &str = "(i64.const 0x0807060504030201)";
    // An empty span handed to the node: its two constants, the `call`,
    // the node's call, and no byte.
    const EMPTY_SPAN: u64 = 2 + CALL + NODE_CALL;
    vec![
        (
            "accepts if the byte at the address 65,536 is 01, which the byte at the address 0 is",
            holds("(i32.load8_u (i32.const 65536))", 1) + RETURNS_ONE,
            Ok(SMALL_ACCEPTS + (1 + LOAD) + HOLDS),
            Some(Err(AT_65536)),
        ),
        (
            "writes a byte at the address 4,294,967,295 and accepts if the byte at 65,535 is it",
            format!(
                "(i32.store8 (i32.const -1) (i32.const 7)) {} {RETURNS_ONE}",
                holds("(i32.load8_u (i32.const 65535))", 7)
            ),
            Ok(SMALL_ACCEPTS + (2 + STORE) + (1 + LOAD) + HOLDS),
            Some(Err(AT_THE_LAST)),
        ),
        (
            "writes a byte at the address 65,535 with the offset 65,535, which is the byte \
             131,070, and accepts if it reads it back there and the bytes at 65,534 and at \
             65,535 are still 00",
            // (the byte 65,534 is the one a sum cut to 16 bits would write,
            // and the byte 65,535 the one a store that added no offset
            // would)
            format!(
                "(i32.store8 {ABOVE} (i32.const 9)) {} {} {} {RETURNS_ONE}",
                holds(&format!("(i32.load8_u {ABOVE})"), 9),
                holds("(i32.load8_u (i32.const 65534))", 0),
                holds("(i32.load8_u (i32.const 65535))", 0)
            ),
            Ok(SMALL_ACCEPTS + (2 + STORE) + 3 * ((1 + LOAD) + HOLDS)),
            Some(Err(AT_131070)),
        ),
        (
            "writes eight bytes at the bytes 131,070 to 131,077, the last a claim's code \
             reaches, and accepts if it reads them back",
            format!(
                "(i64.store {ABOVE} {EIGHT}) \
                 (if (i64.ne (i64.load {ABOVE}) {EIGHT}) (then (unreachable))) {RETURNS_ONE}"
            ),
            Ok(SMALL_ACCEPTS + (2 + STORE) + (1 + LOAD) + HOLDS),
            Some(Err(OUTSIDE)),
        ),
        (
            "accepts if the byte 131,070 is 00 as its run begins, and then writes it",
            format!(
                "{} (i32.store8 {ABOVE} (i32.const 9)) {RETURNS_ONE}",
                holds(&format!("(i32.load8_u {ABOVE})"), 0)
            ),
            Ok(SMALL_ACCEPTS + (1 + LOAD) + HOLDS + (2 + STORE)),
            None,
        ),
        (
            "writes 01 at the byte 131,070 and hands the node that one byte as what it returns",
            format!(
                "(i32.store8 {ABOVE} (i32.const 1)) \
                 ({SET_RETVAL} (i32.const 131070) (i32.const 1))"
            ),
            Err(NO_SPAN),
            None,
        ),
        (
            "hands the node the one byte at the address 65,536 as what it returns",
            format!("({SET_RETVAL} (i32.const 65536) (i32.const 1))"),
            Err(NO_SPAN),
            Some(Err(NO_SPAN)),
        ),
        (
            "hands the node no bytes at the address 65,537, and then accepts",
            format!("({SET_RETVAL} (i32.const 65537) (i32.const 0)) {RETURNS_ONE}"),
            Err(NO_SPAN),
            Some(Ok(SMALL_ACCEPTS + EMPTY_SPAN)),
        ),
        (
            "hands the node no bytes at the address 65,536, and then accepts",
            format!("({SET_RETVAL} (i32.const 65536) (i32.const 0)) {RETURNS_ONE}"),
            Ok(SMALL_ACCEPTS + EMPTY_SPAN),
            Some(Ok(SMALL_ACCEPTS + EMPTY_SPAN)),
        ),
        (
            "accepts if `memory.grow` answers -1 for one page and 1 for none, and \
             `memory.size` 1",
            format!(
                "{} {} {} {RETURNS_ONE}",
                holds("(memory.grow (i32.const 1))", -1),
                holds("(memory.grow (i32.const 0))", 1),
                holds("(memory.size)", 1)
            ),
            Ok(SMALL_ACCEPTS + 2 * (1 + 32 + HOLDS) + (1 + HOLDS)),
            Some(Ok(SMALL_ACCEPTS + 2 * (1 + 32 + HOLDS) + (1 + HOLDS))),
        ),
        (
            "fills one byte at the address 65,536 (`memory.fill`), and then accepts",
            format!("(memory.fill (i32.const 65536) (i32.const 1) (i32.const 1)) {RETURNS_ONE}"),
            Err(OUTSIDE),
            Some(Err(OUTSIDE)),
        ),
        (
            "writes the byte 131,070 and copies it to the address 16 (`memory.copy`), and \
             then accepts",
            format!(
                "(i32.store8 {ABOVE} (i32.const 9)) \
                 (memory.copy (i32.const 16) (i32.const 131070) (i32.const 1)) {RETURNS_ONE}"
            ),
            Err(OUTSIDE),
            None,
        ),
        (
            "fills no bytes at the address 65,536 (`memory.fill`), and then accepts",
            format!("(memory.fill (i32.const 65536) (i32.const 1) (i32.const 0)) {RETURNS_ONE}"),
            Ok(SMALL_ACCEPTS + 3 + 128),
            Some(Ok(SMALL_ACCEPTS + 3 + 128)),
        ),
        (
            "fills no bytes at the address 65,537 (`memory.fill`), and then accepts",
            format!("(memory.fill (i32.const 65537) (i32.const 1) (i32.const 0)) {RETURNS_ONE}"),
            Err(OUTSIDE),
            Some(Err(OUTSIDE)),
        ),
    ]
}

/// MORE RUN CASES OF THE ONE-PAGE PROFILE, OF THE TWO OTHER OPERATORS THAT
/// TAKE AN ADDRESS WHOLE: `memory.init`, and where `memory.copy` writes.
/// One byte at the address 65,536 ends the run and no bytes there do not,
/// with the section in either form and without it. What the code does,
/// what its module holds besides, the body of its `called`, and what the
/// check of a claim that names it comes to. The data segment that
/// `memory.init` reads is written after the module's own, so it is the
/// segment 1.
fn one_page_cases_of_init_and_copy() -> Vec<(&'static str, &'static str, String, Outcome)> {
    const OUTSIDE: &str = "wasm trap: out of bounds memory access";
    const SEGMENT: &str = r#"(data "\01")"#;
    // What each weighs. The numbers are the rule (4.1, "THE WEIGHTS").
    const MEMORY_INIT: u64 = 8;
    const MEMORY_COPY: u64 = 32;
    vec![
        (
            "writes one byte of a data segment at the address 65,536 (`memory.init`), and \
             then accepts",
            SEGMENT,
            format!("(memory.init 1 (i32.const 65536) (i32.const 0) (i32.const 1)) {RETURNS_ONE}"),
            Err(OUTSIDE),
        ),
        (
            "writes no bytes of a data segment at the address 65,536 (`memory.init`), and \
             then accepts",
            SEGMENT,
            format!("(memory.init 1 (i32.const 65536) (i32.const 0) (i32.const 0)) {RETURNS_ONE}"),
            Ok(SMALL_ACCEPTS + 3 + MEMORY_INIT),
        ),
        (
            "copies the byte at the address 0 to the address 65,536 (`memory.copy`), and \
             then accepts",
            "",
            format!("(memory.copy (i32.const 65536) (i32.const 0) (i32.const 1)) {RETURNS_ONE}"),
            Err(OUTSIDE),
        ),
        (
            "copies no bytes from the address 0 to the address 65,536 (`memory.copy`), and \
             then accepts",
            "",
            format!("(memory.copy (i32.const 65536) (i32.const 0) (i32.const 0)) {RETURNS_ONE}"),
            Ok(SMALL_ACCEPTS + 3 + MEMORY_COPY),
        ),
    ]
}

/// THE RUN CASES (`doc/consensus/claims.md`, section 7).
///
/// NOTHING AN AUTHOR WRITES IN A CUSTOM SECTION REACHES THE COMPILER
/// (gofractally/psibase#3420), so code with such a section is run as the
/// code without it, and counts the same: a section of which the compiler
/// refuses a module (`webidl-bindings`, `wasm-interface-types`); an
/// author's own `psizam.stack-costs`, of a length the compiler refuses
/// and of the right one, and an author's own `psizam.defer-start`, the two
/// the node writes itself; the sections a compiler reads (`name` always,
/// `.debug_info` and `metadata.code.branch_hint` where it is set to); and
/// two it reads nowhere. After everything the module holds, and before
/// it. And code whose start function is what accepts, which the node's own
/// `psizam.defer-start` holds back until the run has its gas.
///
/// WHAT EACH OF THESE HOLDS. Ten hold that the section IS LEFT OUT: handed
/// the section, the compiler refuses the module (`webidl-bindings`,
/// `wasm-interface-types`, costs of no byte, one cost for two functions).
/// Fifteen hold that the section CHANGES NOTHING, and would pass on this
/// engine with the section handed on as well (`name`, `.debug_info`, the
/// branch hints, `target_features`, an author's `psizam.defer-start`,
/// costs of the right length).
fn run_cases() -> Vec<RunCase> {
    let mut cases = Vec::new();
    let plain = small_code("1", "", RETURNS_ONE);
    cases.push(RunCase {
        name: "code of no custom section, which accepts".to_string(),
        wasm: plain.clone(),
        outcome: Ok(SMALL_ACCEPTS),
    });
    let sections: [(&str, &str, Vec<u8>); 11] = [
        ("webidl-bindings", "empty", vec![]),
        (
            "wasm-interface-types",
            "of eight bytes",
            b"anything".to_vec(),
        ),
        ("psizam.stack-costs", "of no cost", vec![]),
        (
            "psizam.stack-costs",
            "of one cost for its two functions",
            vec![0; 4],
        ),
        (
            "psizam.stack-costs",
            "of 2^30 bytes for each of its two functions",
            [0x00, 0x00, 0x00, 0x40].repeat(2),
        ),
        ("psizam.defer-start", "empty", vec![]),
        ("psizam.defer-start", "of one byte", b"x".to_vec()),
        ("name", "that is no list of names", b"no names".to_vec()),
        (
            ".debug_info",
            "that is no debugging information",
            b"nothing".to_vec(),
        ),
        (
            "metadata.code.branch_hint",
            "of hints for no function",
            vec![0],
        ),
        ("target_features", "of no feature", vec![0]),
    ];
    for (section, what, content) in &sections {
        cases.push(RunCase {
            name: format!(
                "the same code with a custom section `{section}` {what} after everything it holds"
            ),
            wasm: with_custom_section(&plain, section, content),
            outcome: Ok(SMALL_ACCEPTS),
        });
        cases.push(RunCase {
            name: format!(
                "the same code with a custom section `{section}` {what} before everything it holds"
            ),
            wasm: with_custom_section_first(&plain, section, content),
            outcome: Ok(SMALL_ACCEPTS),
        });
    }
    // Code whose start function accepts, and whose `called` does nothing:
    // the start function begins (1) and accepts, `psibase_alloc` as above,
    // and `called` begins (1) and runs its `nop` (1).
    const STARTS: u64 = (1 + ACCEPTS) + (1 + 1) + (1 + 1);
    let starts = small_code("1", START_ACCEPTS, "(nop)");
    cases.push(RunCase {
        name: "code of no custom section whose start function accepts".to_string(),
        wasm: starts.clone(),
        outcome: Ok(STARTS),
    });
    for (section, what, content) in [
        ("psizam.defer-start", "empty", vec![]),
        (
            "psizam.stack-costs",
            "of no cost for its three functions",
            vec![],
        ),
        ("webidl-bindings", "empty", vec![]),
    ] {
        cases.push(RunCase {
            name: format!(
                "the code whose start function accepts, with a custom section `{section}` {what} after everything it holds"
            ),
            wasm: with_custom_section(&starts, section, &content),
            outcome: Ok(STARTS),
        });
    }
    // The one-page profile: each code in its two forms, and with no
    // section where that is a case.
    let of_loads_and_more = one_page_cases()
        .into_iter()
        .map(|(what, body, declared, plain)| (what, "", body, declared, plain));
    let of_init_and_copy = one_page_cases_of_init_and_copy()
        .into_iter()
        .map(|(what, items, body, outcome)| (what, items, body, outcome, Some(outcome)));
    for (what, items, body, declared, plain) in of_loads_and_more.chain(of_init_and_copy) {
        let code = small_code("1 1", items, &body);
        for (form, profile) in FORMS {
            let (wasm, outcome) = match profile {
                Some(profile) => (
                    with_custom_section(&code, "psizam.execution", &profile),
                    declared,
                ),
                None => match plain {
                    Some(outcome) => (code.clone(), outcome),
                    None => continue,
                },
            };
            cases.push(RunCase {
                name: format!("code of one page that may never be more, {form} and {what}"),
                wasm,
                outcome,
            });
        }
    }
    // A data segment is placed by its address whole as well: one byte at
    // the address 65,536 is outside the memory, with the section and
    // without it, and no instance is made.
    let segment = small_code("1 1", r#"(data (i32.const 65536) "\01")"#, RETURNS_ONE);
    for (form, profile) in FORMS {
        let wasm = match profile {
            Some(profile) => with_custom_section(&segment, "psizam.execution", &profile),
            None => segment.clone(),
        };
        cases.push(RunCase {
            name: format!(
                "code of one page that may never be more, {form} and has a data segment of \
                 one byte at the address 65,536, and accepts"
            ),
            wasm,
            outcome: Err(SEGMENT_OUTSIDE),
        });
    }
    cases
}

/// A CLAIM'S CODE IS RUN AS THE RUN VECTORS SAY
/// (`doc/consensus/vectors/claim-code-run.json`, which the native node
/// program written in C++ is to be held to as well). Each case's code is
/// stored; a transaction with one claim that names it is checked, and the
/// claim is accepted with the count the case states, having called no code
/// and held one page, or the check fails in the case's words; and the
/// check is made a second time, and comes to the same. And the same code
/// is given to an account and called as a service: it returns where the
/// claim is accepted, and fails in the same words where the check fails.
///
/// The file is what the table of [`run_cases`] makes, and this test holds
/// it to that (`PSIBASE_WRITE_CLAIM_RUN_VECTORS=1` writes it): a count is
/// stated by the rule's numbers in the table, and is not read from a run.
#[test]
fn a_claims_code_is_run_as_the_run_vectors_say() {
    let cases = run_cases();
    let mut chain = Chain::running("claim-code-run");
    let mut listed = Vec::new();
    let lower = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };
    for (at, case) in cases.iter().enumerate() {
        let name = &case.name;
        let row = store_code(&mut chain, &case.wasm, 0);
        let checked = claim_checked(&chain, &row).map_err(|e| e.what());
        // (the same again: no check leaves the next one another answer)
        assert_eq!(
            claim_checked(&chain, &row).map_err(|e| e.what()),
            checked,
            "{name}"
        );
        let as_a_service = service_called(&mut chain, &format!("run{at}"), &row);
        match case.outcome {
            Ok(counted) => {
                let run = checked.unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(
                    (run.counted, run.called, run.pages),
                    (counted, 0, 1),
                    "{name}"
                );
                assert_eq!(as_a_service, None, "{name}");
                listed.push(serde_json::json!({
                    "name": name,
                    "wasm": lower(&case.wasm),
                    "verdict": "accept",
                    "counted": counted,
                }));
            }
            Err(words) => {
                assert_eq!(checked, Err(words.to_string()), "{name}");
                // (a call of it as a service fails as the check does)
                assert_eq!(
                    as_a_service.map(|(text, _)| text),
                    Some(words.to_string()),
                    "{name}"
                );
                listed.push(serde_json::json!({
                    "name": name,
                    "wasm": lower(&case.wasm),
                    "verdict": "refuse",
                    "text": words,
                }));
            }
        }
    }
    // (a file of one verdict alone would hold a node to half of it)
    assert!(cases.iter().any(|case| case.outcome.is_ok()));
    assert!(cases.iter().any(|case| case.outcome.is_err()));
    let text = serde_json::to_string_pretty(&serde_json::json!({
        "what": "gofractally/psibase#3420: what a node does with code a claim names where the code holds what admission does not judge, or declares the one-page profile (doc/consensus/claims.md, section 7). cases: `wasm` is a module, as its bytes in lower-case hex. It is stored as code of code version 0 on a chain with the default limits, and a transaction with one claim that names it by its hash, whose proof is the 7 bytes `a proof`, has its proofs checked under the default pair. `verdict` accept: the claim is accepted; the run called no other code and its instance held one page; `counted` is what the run used but for what hangs on the pair, that is the engine's count and the node's charges for its calls (claims-build.md, 4.1). `verdict` refuse: the check fails; `text` is the Rust node program's words for it, which are no rule between nodes: the refusal is. THE RULE OF THE FIRST CASES: nothing an author writes in a custom section reaches the compiler, but `psizam.execution`, so code with such a section is accepted as the code without it is and counts the same. THE RULE OF THE CASES OF THE ONE-PAGE PROFILE (their names begin `code of one page`): a module that declares the profile in a section `psizam.execution` (two forms: pointers of 16 bits, the content 01 10 10 00, and of 32, 01 10 20 00) is run as the same module without the section but for this. The address of a load or a store is the address from the stack cut to its low 16 bits, plus the operator's offset, which is not cut: no load and no store ends a run for where it points. The instance's memory is 131,086 bytes: the 65,536 of the page, and 65,550 above it, zero when a run begins, which loads and stores reach and nothing else does. `memory.size` answers 1; `memory.fill`, `memory.copy`, `memory.init`, a data segment and a call to the node take an address whole and hold it to the 65,536 bytes of the page. `memory.grow` answers -1 for a page or more and 1 for none. And a span of no bytes handed to the node at an address above 65,536 fails the call for such a module, and is taken for a module without the section. The check of every case is made twice and comes to the same. Written by the Rust node program's test a_claims_code_is_run_as_the_run_vectors_say from its own table (PSIBASE_WRITE_CLAIM_RUN_VECTORS=1), which states each count by the rule's numbers.",
        "cases": listed,
    }))
    .unwrap()
        + "\n";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/claim-code-run.json");
    if std::env::var_os("PSIBASE_WRITE_CLAIM_RUN_VECTORS").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let recorded = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        recorded == text,
        "doc/consensus/vectors/claim-code-run.json is not what the table of this test makes \
         (PSIBASE_WRITE_CLAIM_RUN_VECTORS=1 writes it)"
    );
}

/// A TRANSACTION WHOSE CLAIM NAMES CODE WITH A SECTION OF WHICH THE
/// COMPILER REFUSES A MODULE IS TAKEN, AND A BLOCK THAT HOLDS IT IS
/// APPLIED (gofractally/psibase#3420). The compiler is handed the module
/// without the section, so no answer of a node is the compiler's word on
/// what an author wrote there: a producer takes the transaction, and a
/// node that checks a block which holds it applies the block.
#[test]
fn a_block_whose_claim_names_code_with_an_authors_section_is_applied() {
    let plain = small_code("1", "", RETURNS_ONE);
    for (at, module) in [
        with_custom_section(&plain, "webidl-bindings", b""),
        with_custom_section(&plain, "psizam.stack-costs", b""),
    ]
    .iter()
    .enumerate()
    {
        // A producer takes the transaction
        let mut chain = Chain::running(&format!("authors-section-taken{at}"));
        let row = store_code(&mut chain, module, 0);
        let trx = claims_trx(
            chain.head_slot(),
            one_claim_budget(),
            &[(hash_of(&row), b"a proof".to_vec())],
            None,
        );
        assert_eq!(chain.take(trx), Ok(()), "{at}");

        // A block that holds such a claim, made by a producer that checks
        // nothing and says it checked, on a chain built like this one: the
        // node that checks applies it.
        let twin = |name: String| -> (Chain, psibase::Checksum256) {
            let mut chain = Chain::running(&name);
            let code = hash_of(&store_code(&mut chain, module, 0));
            (chain, code)
        };
        let (mut producer, code) = twin(format!("authors-section-made{at}"));
        let trx = claims_trx(
            producer.head_slot(),
            one_claim_budget(),
            &[(code, b"a proof".to_vec())],
            None,
        );
        assert_eq!(producer.take_block_unchecked(vec![trx]), Ok(()), "{at}");
        let block = producer.last.clone().expect("the block");
        let (mut follower, _) = twin(format!("authors-section-applied{at}"));
        let head = follower.head_slot();
        follower
            .apply_as_the_door_sees_it(&block, true)
            .unwrap_or_else(|e| panic!("{at}: {e:?}"));
        assert_ne!(follower.head_slot(), head, "{at}: the block is applied");
    }
}

/// AN AUTHOR'S OWN `psizam.stack-costs` OF THE RIGHT LENGTH AND AN AUTHOR'S
/// OWN `psizam.defer-start` CHANGE NOTHING OF A RUN IN THE NODE: the code
/// is run with the NODE's stack costs, and its start function under the
/// node's budget. As a claim's code each is accepted and its run leaves
/// what the run of the same code without the section leaves, to the unit;
/// as a service's code each returns. Costs of 2^30 bytes a function, were
/// they the author's to state, would end every run at its first frame.
#[test]
fn an_authors_stack_costs_and_defer_start_change_nothing_of_a_run_in_the_node() {
    let mut chain = Chain::new("inquiry-authors-sections");
    chain.set_privileged(true);
    for (code, name, plain) in [
        ("a", "no start function", small_code("1", "", RETURNS_ONE)),
        (
            "b",
            "a start function",
            small_code("1", START_ACCEPTS, "(nop)"),
        ),
    ] {
        // (two functions, or three with the start function)
        let functions = if code == "a" { 2 } else { 3 };
        let row = store_code(&mut chain, &plain, 0);
        let run = claim_checked(&chain, &row).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!((run.called, run.pages), (0, 1), "{name}");
        assert_eq!(
            service_called(&mut chain, &format!("plain{code}"), &row),
            None,
            "{name}"
        );
        for (at, (section, content)) in [
            ("psizam.stack-costs", vec![0; 4 * functions]),
            (
                "psizam.stack-costs",
                [0x00, 0x00, 0x00, 0x40].repeat(functions),
            ),
            ("psizam.defer-start", vec![]),
            ("psizam.defer-start", b"x".to_vec()),
        ]
        .iter()
        .enumerate()
        {
            let module = with_custom_section(&plain, section, content);
            let row = store_code(&mut chain, &module, 0);
            assert_eq!(
                claim_checked(&chain, &row).map_err(|e| e.what()),
                Ok(run),
                "{name}, {section} {at}"
            );
            assert_eq!(
                service_called(&mut chain, &format!("sect{code}{at}"), &row),
                None,
                "{name}, {section} {at}"
            );
        }
    }
}

/// `psizam.execution` DECLARED BY THE AUTHOR OF A CLAIM'S CODE: THE CODE IS
/// STORED, ACCEPTED AS A CLAIM'S CODE, AND RUN BY OTHER RULES THAN THE SAME
/// CODE WITHOUT THE SECTION. Code that reads the byte one past its one
/// page and then accepts: without the section the read ends the run (out
/// of bounds), the claim is refused and a call of it as a service fails;
/// with the section the read is of address 0 (the profile takes every
/// address in 16 bits), the claim is ACCEPTED and the call returns. Code
/// that stays in its page is taken both ways and counts the same.
#[test]
fn code_that_declares_memory16_is_run_by_other_rules_as_a_claims_code_and_as_a_services() {
    use psinode_native::error::Cause;
    const OUT_OF_BOUNDS: &str = "memory fault at wasm address 0x10000 in linear memory of size \
        0x10000: wasm trap: out of bounds memory access";
    let profile = [0x01u8, 0x10, 0x10, 0x00];
    let mut chain = Chain::new("inquiry-memory16");
    chain.set_privileged(true);
    // Code that stays in its page
    let stays = small_code("1 1", "", RETURNS_ONE);
    let row = store_code(&mut chain, &stays, 0);
    let run = claim_checked(&chain, &row).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(service_called(&mut chain, "stays", &row), None);
    let declared = with_custom_section(&stays, "psizam.execution", &profile);
    let row = store_code(&mut chain, &declared, 0);
    assert_eq!(claim_checked(&chain, &row).map_err(|e| e.what()), Ok(run));
    assert_eq!(service_called(&mut chain, "stays16", &row), None);
    // Code that reads one past its page
    let past = small_code(
        "1 1",
        "",
        &format!("(drop (i32.load8_u (i32.const 65536))) {RETURNS_ONE}"),
    );
    let row = store_code(&mut chain, &past, 0);
    let refused = claim_checked(&chain, &row).expect_err("out of bounds");
    assert_eq!(
        (refused.what().as_str(), refused.cause()),
        (OUT_OF_BOUNDS, Some(Cause::Trap))
    );
    assert_eq!(
        service_called(&mut chain, "past", &row),
        Some((OUT_OF_BOUNDS.to_string(), Some(Cause::Trap as u32)))
    );
    let declared = with_custom_section(&past, "psizam.execution", &profile);
    let row = store_code(&mut chain, &declared, 0);
    let run = claim_checked(&chain, &row).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!((run.called, run.pages), (0, 1));
    assert_eq!(service_called(&mut chain, "past16", &row), None);
}

/// CODE THAT HOLDS `externref` IS NOT STORED (gofractally/psibase#3420):
/// admission refuses it where the code row is written, for every code, so
/// no claim names it and no service has it. An `externref` global that is
/// read, one that is not, an `externref` local, `ref.null extern`: each
/// write ends in admission's words and as the code's fault, and leaves no
/// row.
///
/// CODE OF `funcref` IS STORED AND RUN as before, as a claim's code and as
/// a service's: a funcref global that is read, a funcref local, `ref.null
/// func`, `table.get` of a funcref. What the node answers is the code's
/// own outcome, the same check after check.
#[test]
fn code_that_holds_externref_is_not_stored_and_code_of_funcref_is_run() {
    use psinode_native::error::Cause;
    const NO_EXTERNREF: &str = "externref not enabled: externref not enabled";
    let accepts_if_null =
        |reference: &str| format!("(if (ref.is_null {reference}) (then {RETURNS_ONE}))");
    let mut chain = Chain::new("inquiry-references");
    chain.set_privileged(true);
    let plain = store_code(&mut chain, &small_code("1", "", RETURNS_ONE), 0);
    let plain_run = claim_checked(&chain, &plain).unwrap_or_else(|e| panic!("{e:?}"));

    for (name, items, body) in [
        (
            "an externref global that is read",
            "(global externref (ref.null extern))",
            accepts_if_null("(global.get 0)"),
        ),
        (
            "an externref global that is not read",
            "(global externref (ref.null extern))",
            RETURNS_ONE.to_string(),
        ),
        (
            "an externref local",
            "",
            format!("(local externref) {}", accepts_if_null("(local.get 5)")),
        ),
        ("ref.null extern", "", accepts_if_null("(ref.null extern)")),
    ] {
        let row = psibase::CodeByHashRow::of_module(&small_code("1", items, &body), 0, 0);
        let key = psio::to_key(&row.key());
        let put = native_put(&key, &psio::to_pssz(&row));
        assert_eq!(
            chain.run(put).error_text().as_deref(),
            Some(NO_EXTERNREF),
            "{name}"
        );
        assert_eq!(chain.last_cause, Some(Cause::Code as u32), "{name}");
        assert_eq!(
            chain
                .block()
                .db
                .kv_get_raw(psibase::DbId::Native, &key)
                .unwrap(),
            None,
            "{name}"
        );
    }

    for (at, (name, items, body)) in [
        (
            "a funcref global that is read",
            "(global funcref (ref.null func))",
            accepts_if_null("(global.get 0)"),
        ),
        (
            "a funcref local",
            "",
            format!("(local funcref) {}", accepts_if_null("(local.get 5)")),
        ),
        ("ref.null func", "", accepts_if_null("(ref.null func)")),
        (
            "table.get of a funcref",
            "(table 1 funcref)",
            accepts_if_null("(table.get (i32.const 0))"),
        ),
    ]
    .iter()
    .enumerate()
    {
        let row = store_code(&mut chain, &small_code("1", items, body), 0);
        let run = claim_checked(&chain, &row).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!((run.called, run.pages), (0, 1), "{name}");
        assert!(run.counted > plain_run.counted, "{name}");
        // (the same again: no check leaves the next one another answer)
        assert_eq!(
            claim_checked(&chain, &row).map_err(|e| e.what()),
            Ok(run),
            "{name}"
        );
        assert_eq!(
            service_called(&mut chain, &format!("refs{at}"), &row),
            None,
            "{name}"
        );
    }
}

// ---------------------------------------------------------------------
// THE TWO HANDLES A SERVICE STARTS WITH (gofractally/psibase#3406). Every
// instance of a service has two open handles before any of its code runs:
// number 0, the service's own rows of the service database (the 8 bytes
// of its account), to read and write; number 1, its family's rows (the
// first 7 of those bytes), to read. Nothing is asked to make them. The
// chain of these tests has no `db` service, so what passes here made no
// call to it.

const STARTING_HANDLES_STAY: &str = "the handles a service starts with cannot be closed";
const TOO_MANY_HANDLES: &str = "Too many database handles";
const NOT_WRITTEN_HERE: &str = "database cannot be written in subjective context";
/// The node's causes `refused` and `limit` (`causes` of host-api.json).
const REFUSED: u32 = 7;
const LIMIT: u32 = 11;
/// The bytes a script gives `kvScan` and `importHandles` to answer into.
const ANSWER: u32 = 512;

/// The key of the conformance service's account: its 8 bytes.
fn own_key() -> Vec<u8> {
    conf().value.to_be_bytes().to_vec()
}

/// The row the chain holds under a key of the service database.
fn service_stored(chain: &Chain, key: &[u8]) -> Option<Vec<u8>> {
    chain
        .block()
        .db
        .kv_get_raw(psibase::DbId::Service, key)
        .unwrap()
}

/// Every row the chain holds in the service database.
fn service_rows(chain: &Chain) -> Vec<(Vec<u8>, Vec<u8>)> {
    let bc = chain.block();
    let mut rows = Vec::new();
    let mut from = Vec::new();
    while let Some(row) = bc
        .db
        .kv_greater_equal_raw(psibase::DbId::Service, &from, 0)
        .unwrap()
    {
        from = row.key.clone();
        from.push(0);
        rows.push((row.key, row.value));
    }
    rows
}

/// The operations of these tests, each with what it appends to a script's
/// output ([`Output`] reads it).
impl Ops {
    /// `kvPut`, any row: the size of the value that was there (8 bytes)
    fn put(self, handle: u32, key: &[u8], value: &[u8]) -> Ops {
        self.op(16).word(handle).bytes(key).bytes(value).word(0)
    }
    /// `kvGet` into 8 bytes: the value's size and those bytes
    fn get(self, handle: u32, key: &[u8]) -> Ops {
        self.op(18).word(handle).bytes(key).word(8).word(0)
    }
    /// `kvRemove`: nothing
    fn remove(self, handle: u32, key: &[u8]) -> Ops {
        self.op(17).word(handle).bytes(key)
    }
    /// `kvRemoveRange` of `[lower, upper)`, up to 16 rows: its result
    fn remove_range(self, handle: u32, lower: &[u8], upper: &[u8]) -> Ops {
        self.op(19)
            .word(handle)
            .bytes(lower)
            .bytes(upper)
            .word(0)
            .word(16)
    }
    /// `kvOpenAt`: the new handle (4 bytes)
    fn open_at(self, handle: u32, prefix: &[u8], mode: u32) -> Ops {
        self.op(12).word(handle).bytes(prefix).word(mode)
    }
    /// `kvOpen` of the service database: the new handle (4 bytes)
    fn open(self, prefix: &[u8], mode: u32) -> Ops {
        self.op(11).word(0).bytes(prefix).word(mode)
    }
    /// `kvClose`: nothing
    fn close(self, handle: u32) -> Ops {
        self.op(13).word(handle)
    }
    /// `kvScan` of every row of the handle, up to 64, with these flags:
    /// the size of the result and [`ANSWER`] bytes
    fn scan(self, handle: u32, flags: u32) -> Ops {
        self.op(2)
            .word(handle)
            .bytes(&[])
            .bytes(&[])
            .word(flags)
            .word(ANSWER)
            .word(64)
            .word(8)
    }
    /// `exportHandles`: nothing
    fn export(self, handles: &[u32]) -> Ops {
        self.op(14).bytes(&psio::to_pssz(&handles.to_vec()))
    }
    /// `importHandles`: the size of the list and [`ANSWER`] bytes
    fn import(self) -> Ops {
        self.op(15).word(ANSWER)
    }
    /// Op 34: the next operation is run this many times
    fn repeat(self, count: u32) -> Ops {
        self.op(34).word(count)
    }
    /// The service calls itself with no flag, and its callee runs `inner`:
    /// the call's result and `dest` bytes of what the callee returned
    fn calls_itself(self, inner: Ops, flags: u64, dest: u32) -> Ops {
        let run = MethodNumber::from("run").value;
        self.call(conf().value, conf().value, run, &inner.done(), flags, dest)
    }
}

/// What a script's operations appended to its output, read in their order.
struct Output<'a>(&'a [u8]);

impl Output<'_> {
    fn take(&mut self, count: usize) -> Vec<u8> {
        let (taken, rest) = self.0.split_at(count);
        self.0 = rest;
        taken.to_vec()
    }
    /// A handle, as `kvOpen` and `kvOpenAt` answer
    fn word(&mut self) -> u32 {
        u32::from_le_bytes(self.take(4).try_into().unwrap())
    }
    /// The result of `kvPut` and of `kvRemoveRange`
    fn wide(&mut self) -> i64 {
        i64::from_le_bytes(self.take(8).try_into().unwrap())
    }
    /// [`Ops::get`]: the row's value (of at most 8 bytes), or none
    fn got(&mut self) -> Option<Vec<u8>> {
        let size = self.wide();
        let mut value = self.take(8);
        (size >= 0).then(|| {
            value.truncate(size as usize);
            value
        })
    }
    /// [`Ops::scan`]: the keys of the rows, and that the range was done
    fn scanned(&mut self) -> Vec<Vec<u8>> {
        let size = self.wide() as usize;
        let answer = self.take(ANSWER as usize);
        let result: psibase::ScanResult = psio::from_pssz(&answer[..size]).unwrap();
        assert!(!result.more);
        result.keys.0.into_iter().map(|key| key.0).collect()
    }
    /// [`Ops::import`]: the handles
    fn imported(&mut self) -> Vec<u32> {
        let size = self.wide() as usize;
        let answer = self.take(ANSWER as usize);
        psio::from_pssz(&answer[..size]).unwrap()
    }
    /// [`Ops::calls_itself`]: what the callee returned, `dest` bytes of it
    fn called(&mut self, dest: usize) -> Vec<u8> {
        let size = self.wide();
        let mut answer = self.take(dest);
        assert!(
            size >= 0 && size as usize <= dest,
            "the call answered {size}"
        );
        answer.truncate(size as usize);
        answer
    }
    fn end(&self) {
        assert!(self.0.is_empty(), "{} bytes more", self.0.len());
    }
}

/// A script as a transaction of the chain, kept where it ended well: what
/// it left as its output, or the words and the cause it was refused with.
fn ran(chain: &mut Chain, script: Ops) -> Result<Vec<u8>, (String, Option<u32>)> {
    let trace = chain.run(script.done());
    match trace.error_text() {
        None => Ok(trace.action_traces[0].raw_retval.clone()),
        Some(text) => Err((text, chain.last_cause)),
    }
}

fn refusal(text: &str, cause: u32) -> Result<Vec<u8>, (String, Option<u32>)> {
    Err((text.to_string(), Some(cause)))
}

/// Test 1 (rules 1 to 4 and 7). A SERVICE WITHOUT THE PRIVILEGE HAS BOTH
/// HANDLES, AND NOBODY WAS ASKED FOR THEM: a row put through handle 0 is
/// read through handle 0, and through handle 1 under the account's last
/// byte. In the store it is in the service database, at the account's 8
/// bytes followed by the key.
#[test]
fn a_service_starts_with_its_own_rows_open_and_its_familys() {
    let mut chain = Chain::new("starting-handles");
    let own = own_key();
    // (what handle 1 gives a key is the 7 bytes; the account's last byte
    // is the key's first)
    let through_family = [&own[7..], b"k"].concat();
    let output = ran(
        &mut chain,
        Ops::new()
            .put(0, b"k", b"value")
            .get(0, b"k")
            .get(1, &through_family),
    )
    .unwrap();
    let mut output = Output(&output);
    assert_eq!(output.wide(), -1, "no row was there");
    assert_eq!(output.got().as_deref(), Some(&b"value"[..]));
    assert_eq!(output.got().as_deref(), Some(&b"value"[..]));
    output.end();
    assert_eq!(
        service_rows(&chain),
        [([&own[..], b"k"].concat(), b"value".to_vec())],
        "the one row of the service database"
    );
}

/// Test 2 (rules 3, 8 and 9). HANDLE 1 IS TO READ: a put, a removal and a
/// removal of a range that holds a row are refused in the words every
/// handle to read is refused in, and the row is as it was. No handle to
/// write is derived from it.
#[test]
fn the_handle_of_a_services_family_is_read_only() {
    let mut chain = Chain::new("family-handle");
    let own = own_key();
    let stored = [&own[..], b"k"].concat();
    let row = [&own[7..], b"k"].concat();
    let after = [&own[7..], b"l"].concat();
    let last = [&own[7..], b"m"].concat();
    assert!(ran(&mut chain, Ops::new().put(0, b"k", b"value")).is_ok());
    let words = format!(
        "Cannot write to this db handle db=0 prefix={} mode=1",
        hex(&own[..7])
    );
    for (what, script) in [
        ("kvPut", Ops::new().put(1, &row, b"other")),
        ("kvRemove", Ops::new().remove(1, &row)),
        ("kvRemoveRange", Ops::new().remove_range(1, &row, &after)),
    ] {
        assert_eq!(ran(&mut chain, script), refusal(&words, REFUSED), "{what}");
        assert_eq!(
            service_stored(&chain, &stored).as_deref(),
            Some(&b"value"[..]),
            "{what}"
        );
    }
    // A range with no row: there is nothing to refuse, and 0 rows went
    let output = ran(&mut chain, Ops::new().remove_range(1, &after, &last)).unwrap();
    assert_eq!(Output(&output).wide(), 0);
    for mode in [2, 3] {
        assert_eq!(
            ran(&mut chain, Ops::new().open_at(1, &[], mode)),
            refusal("Cannot increase permissions", REFUSED),
            "mode {mode}"
        );
    }
    // (a handle to read is)
    let output = ran(&mut chain, Ops::new().open_at(1, &[], 1).get(2, &row)).unwrap();
    let mut output = Output(&output);
    assert_eq!(output.word(), 2);
    assert_eq!(output.got().as_deref(), Some(&b"value"[..]));
}

/// Test 3 (rules 2 and 3). NEITHER HANDLE REACHES A KEY OUTSIDE ITS
/// PREFIX. The store holds rows of the service, of the account beside it,
/// of the last account of its family, of the family above and of the one
/// below. A scan of all of handle 0 returns the service's own rows and no
/// other, from either end; of handle 1, the family's and no other. A
/// handle derived with an empty prefix reaches what its source reaches.
#[test]
fn neither_starting_handle_reaches_a_key_outside_its_prefix() {
    let mut chain = Chain::new("starting-handles-reach");
    let own = own_key();
    let family = own[..7].to_vec();
    assert!(own[7] == 0 && (1..0xff).contains(&family[6]));
    let under = |prefix: &[u8], rest: &[u8]| [prefix, rest].concat();
    let mut above = family.clone();
    above[6] += 1;
    let mut below = family.clone();
    below[6] -= 1;
    // (key, what handle 0 names it, what handle 1 names it), in the
    // store's order
    type Row = (Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>);
    let rows: Vec<Row> = vec![
        // the last keys below the family
        (family[..6].to_vec(), None, None),
        (under(&below, &[0xff; 24]), None, None),
        // the family's own 7 bytes, and the service's own 8
        (family.clone(), None, Some(vec![])),
        (own.clone(), Some(vec![]), Some(vec![0])),
        (
            under(&own, b"a"),
            Some(b"a".to_vec()),
            Some(b"\0a".to_vec()),
        ),
        (
            under(&own, &[0xff, 0xff]),
            Some(vec![0xff, 0xff]),
            Some(vec![0, 0xff, 0xff]),
        ),
        // the account beside it, and the last of the family
        (under(&family, &[1]), None, Some(vec![1])),
        (under(&family, b"\x01s"), None, Some(b"\x01s".to_vec())),
        (under(&family, b"\xffz"), None, Some(b"\xffz".to_vec())),
        // the first keys above the family
        (above.clone(), None, None),
        (under(&above, b"\0n"), None, None),
    ];
    let bc = chain.block();
    for (key, _, _) in &rows {
        bc.db
            .kv_put_raw(psibase::DbId::Service, key, b"row")
            .unwrap();
    }
    chain.finish(bc);
    assert_eq!(service_rows(&chain).len(), rows.len());
    let own_rows: Vec<Vec<u8>> = rows.iter().filter_map(|row| row.1.clone()).collect();
    let family_rows: Vec<Vec<u8>> = rows.iter().filter_map(|row| row.2.clone()).collect();
    assert_eq!((own_rows.len(), family_rows.len()), (3, 7));
    let reversed = |rows: &[Vec<u8>]| rows.iter().rev().cloned().collect::<Vec<_>>();
    let output = ran(
        &mut chain,
        Ops::new()
            .scan(0, 0)
            .scan(0, 1)
            .scan(1, 0)
            .scan(1, 1)
            .open_at(0, &[], 1)
            .open_at(1, &[], 1)
            .scan(2, 0)
            .scan(2, 1)
            .scan(3, 0)
            .scan(3, 1),
    )
    .unwrap();
    let mut output = Output(&output);
    assert_eq!(output.scanned(), own_rows, "handle 0");
    assert_eq!(output.scanned(), reversed(&own_rows), "handle 0, reverse");
    assert_eq!(output.scanned(), family_rows, "handle 1");
    assert_eq!(
        output.scanned(),
        reversed(&family_rows),
        "handle 1, reverse"
    );
    assert_eq!((output.word(), output.word()), (2, 3));
    assert_eq!(output.scanned(), own_rows, "beneath handle 0");
    assert_eq!(output.scanned(), reversed(&own_rows));
    assert_eq!(output.scanned(), family_rows, "beneath handle 1");
    assert_eq!(output.scanned(), reversed(&family_rows));
    output.end();
}

/// Test 4 (rule 10). CLOSING EITHER IS REFUSED, and the refusal ends the
/// transaction: a row it put before is not there. The next transaction
/// has both handles.
#[test]
fn the_handles_a_service_starts_with_are_not_closed() {
    let mut chain = Chain::new("starting-handles-stay");
    let own = own_key();
    for (handle, key) in [(0, b"c"), (1, b"d")] {
        assert_eq!(
            ran(&mut chain, Ops::new().put(0, key, b"1").close(handle)),
            refusal(STARTING_HANDLES_STAY, REFUSED),
            "kvClose({handle})"
        );
        assert_eq!(service_stored(&chain, &[&own[..], key].concat()), None);
    }
    let output = ran(
        &mut chain,
        Ops::new()
            .put(0, b"e", b"1")
            .get(1, &[&own[7..], b"e"].concat()),
    )
    .unwrap();
    let mut output = Output(&output);
    assert_eq!(output.wide(), -1);
    assert_eq!(output.got().as_deref(), Some(&b"1"[..]));
    assert_eq!(service_rows(&chain).len(), 1);
}

/// Test 5 (rules 1 and 11). A NEW HANDLE TAKES THE LOWEST FREE NUMBER,
/// AND 0 AND 1 ARE NEVER FREE: the first is 2, whichever call makes it
/// (`kvOpenAt`, a privileged service's `kvOpen`, `importHandles`).
#[test]
fn a_services_own_handles_are_numbered_from_2() {
    let mut chain = Chain::new("handle-numbers");
    let output = ran(
        &mut chain,
        Ops::new()
            .open_at(0, b"a", 3)
            .open_at(0, b"b", 1)
            .close(2)
            .open_at(1, &[], 1),
    )
    .unwrap();
    let mut output = Output(&output);
    assert_eq!((output.word(), output.word(), output.word()), (2, 3, 2));
    output.end();
    // What it imports first: its own handle 0, which it exported for the
    // call (the callee is this instance: the copy is beside the two)
    let output = ran(
        &mut chain,
        Ops::new()
            .export(&[0])
            .calls_itself(Ops::new().import(), 0, 8 + ANSWER),
    )
    .unwrap();
    let callee = Output(&output).called(8 + ANSWER as usize);
    assert_eq!(Output(&callee).imported(), [2]);
    // A privileged service's first open
    chain.set_privileged(true);
    let output = ran(&mut chain, Ops::new().open(&[], 1).open(b"x", 3)).unwrap();
    let mut output = Output(&output);
    assert_eq!((output.word(), output.word()), (2, 3));
}

/// Test 6 (rule 12). THE TWO COUNT AGAINST THE LIMIT of 64: a service has
/// 62 handles of its own, numbers 2 to 63, and the open or the import
/// that would make a 65th entry is refused.
#[test]
fn the_two_starting_handles_count_against_the_limit_of_64() {
    assert_eq!(psibase::WasmConfigRow::MAX_HANDLES, 64);
    let mut chain = Chain::new("handle-limit");
    // A privileged service's opens of a database
    chain.set_privileged(true);
    assert_eq!(
        ran(&mut chain, Ops::new().repeat(63).open(&[], 1)),
        refusal(TOO_MANY_HANDLES, LIMIT),
        "the 63rd open of a database"
    );
    let numbers = |output: &[u8]| -> Vec<u32> {
        output
            .chunks(4)
            .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
            .collect()
    };
    let output = ran(&mut chain, Ops::new().repeat(62).open(&[], 1)).unwrap();
    assert_eq!(numbers(&output), (2..64).collect::<Vec<u32>>());
    // The opens beneath a handle, by a service without the privilege
    chain.set_privileged(false);
    let output = ran(&mut chain, Ops::new().repeat(62).open_at(0, &[], 1)).unwrap();
    assert_eq!(numbers(&output), (2..64).collect::<Vec<u32>>());
    assert_eq!(
        ran(&mut chain, Ops::new().repeat(63).open_at(0, &[], 1)),
        refusal(TOO_MANY_HANDLES, LIMIT),
        "the 63rd open beneath a handle"
    );
    // After one close, one open: it takes the number that was closed
    let full_less_one = || Ops::new().repeat(62).open_at(0, &[], 1).close(10);
    let output = ran(&mut chain, full_less_one().open_at(1, &[], 1)).unwrap();
    assert_eq!(numbers(&output)[62], 10);
    assert_eq!(
        ran(
            &mut chain,
            full_less_one().open_at(1, &[], 1).open_at(1, &[], 1)
        ),
        refusal(TOO_MANY_HANDLES, LIMIT),
        "one open more than was closed"
    );
    // An import: with 60 of its own the service has room for two more.
    // Two are taken; three are refused, all of them
    let sixty = || Ops::new().repeat(60).open_at(0, &[], 1);
    let dest = 8 + ANSWER;
    let output = ran(
        &mut chain,
        sixty()
            .export(&[0, 1])
            .calls_itself(Ops::new().import(), 0, dest),
    )
    .unwrap();
    let callee = Output(&output[60 * 4..]).called(dest as usize);
    assert_eq!(Output(&callee).imported(), [62, 63]);
    assert_eq!(
        ran(
            &mut chain,
            sixty()
                .export(&[0, 1, 2])
                .calls_itself(Ops::new().import(), 0, dest)
        ),
        refusal(TOO_MANY_HANDLES, LIMIT),
        "an import of three with room for two"
    );
}

/// Test 8 (rule 8). THE TWO ARE HELD TO THE RUN MODE AT EACH USE, as
/// every handle is, by the one check there is. In a query and in a
/// callback, and where the service is called in either mode from a
/// transaction, a read through 0 and through 1 is answered and a put
/// through 0 is refused. A handle opened beneath 0 to write is given
/// there, and its put is refused in the same words. A speculative run
/// takes the put.
#[test]
fn the_starting_handles_are_held_to_the_run_mode_at_each_use() {
    let mut chain = Chain::new("starting-handles-modes");
    let own = own_key();
    let through_family = [&own[7..], b"k"].concat();
    assert!(ran(&mut chain, Ops::new().put(0, b"k", b"value")).is_ok());
    let reads = || Ops::new().get(0, b"k").get(1, &through_family);
    let read = |output: &[u8]| {
        let mut output = Output(output);
        assert_eq!(output.got().as_deref(), Some(&b"value"[..]));
        assert_eq!(output.got().as_deref(), Some(&b"value"[..]));
        output.end();
    };
    let puts = || Ops::new().put(0, b"k", b"other");
    let opens_and_puts = || Ops::new().open_at(0, &[], 3).put(2, b"k", b"other");
    // The service run as a query and as a callback
    for mode in [DbMode::rpc(), DbMode::callback()] {
        read(&script_in(&chain, mode, reads().done()).unwrap());
        assert_eq!(
            script_in(&chain, mode, puts().done()),
            Err(NOT_WRITTEN_HERE.to_string()),
            "{mode:?}"
        );
        // (the open is given: the handle is 2)
        let opened = script_in(&chain, mode, Ops::new().open_at(0, &[], 3).done()).unwrap();
        assert_eq!(Output(&opened).word(), 2, "{mode:?}");
        assert_eq!(
            script_in(&chain, mode, opens_and_puts().done()),
            Err(NOT_WRITTEN_HERE.to_string()),
            "{mode:?}"
        );
    }
    // Called with the flag of either mode from a transaction: another
    // instance of the service, with two handles of its own
    for flags in [1, 2] {
        let output = ran(&mut chain, Ops::new().calls_itself(reads(), flags, 32)).unwrap();
        read(&Output(&output).called(32));
        for inner in [puts(), opens_and_puts()] {
            assert_eq!(
                ran(&mut chain, Ops::new().calls_itself(inner, flags, 32)),
                refusal(NOT_WRITTEN_HERE, REFUSED),
                "flag {flags}"
            );
        }
    }
    assert_eq!(
        service_stored(&chain, &[&own[..], b"k"].concat()).as_deref(),
        Some(&b"value"[..])
    );
    // A speculative run: the put is taken and read back. (The helper
    // keeps no run of any mode, so the store says nothing of this one.)
    let output = script_in(&chain, DbMode::speculative(), puts().get(0, b"k").done()).unwrap();
    let mut output = Output(&output);
    assert_eq!(output.wide(), 5, "the row that was there");
    assert_eq!(output.got().as_deref(), Some(&b"other"[..]));
}

/// Rule 1, "its start function included". THE TWO HANDLES ARE THERE
/// BEFORE ANYTHING OF THE MODULE RUNS: a service whose start function
/// puts a row through handle 0, and whose `start` export puts another,
/// has both rows after its first call, under its own 8 bytes. (An
/// instance is given its table where it is made, and only then does the
/// node run the function the module's start section names.)
#[test]
fn the_starting_handles_are_there_while_a_module_starts() {
    let starter: AccountNumber = "starter".parse().unwrap();
    // The key is one byte, `s` in the start function and `e` in the
    // export; the value is `v`
    let module = wat::parse_str(
        r#"(module
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (memory (export "memory") 1)
  (data (i32.const 0) "sev")
  (func $init
    (drop (call $kvPut (i32.const 0) (i32.const 0) (i32.const 1)
      (i32.const 2) (i32.const 1) (i32.const 0))))
  (start $init)
  (func (export "start") (param i64)
    (drop (call $kvPut (i32.const 0) (i32.const 1) (i32.const 1)
      (i32.const 2) (i32.const 1) (i32.const 0))))
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)))"#,
    )
    .unwrap();
    let mut chain = Chain::with_boot(
        "starting-handles-at-start",
        None,
        &wat::parse_str(TRANSACT_WAT).unwrap(),
        vec![
            Chain::conformance_service(CONFORMANCE_WASM),
            GenesisService::of_module(starter, 0, 1, &module),
        ],
        |_| Ok(()),
    )
    .unwrap_or_else(|e| panic!("genesis: {e}"));
    assert!(service_rows(&chain).is_empty(), "nothing of it ran yet");
    // Its first call: the instance is made, started, and entered
    ran(
        &mut chain,
        Ops::new().call(conf().value, starter.value, 0, &[], 0, 8),
    )
    .unwrap();
    let own = starter.value.to_be_bytes();
    assert_eq!(
        service_rows(&chain),
        [
            ([&own[..], b"e"].concat(), b"v".to_vec()),
            ([&own[..], b"s"].concat(), b"v".to_vec()),
        ]
    );
}
