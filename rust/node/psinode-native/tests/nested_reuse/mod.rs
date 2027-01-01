#![allow(dead_code)]
//! Shared by the two test files of the reuse of a calling checker's
//! pre-check (`nested_check_reuse.rs` and `nested_check_reuse_doors.rs`;
//! gofractally/psibase#3275): a node as it runs, the checkers, and two
//! nodes compared on the same blocks.
//!
//! WHAT IS COMPARED. A node pre-checks a claim before the claim's
//! transaction is in a block: it runs the claim's code on a worker, and the
//! run leaves a token. Where the transaction is checked for a block, the
//! node's own callback hands the token back, and a token that stands for
//! the run lets the node take what it remembers of the run in place of
//! running the code again. That is the node's own matter: no block may be
//! judged otherwise for it. So every test here has TWO NODES ON THE SAME
//! BLOCKS, one that made the pre-check and is handed its token
//! ([`Pair::with`]), one that holds nothing ([`Pair::without`]: no callback,
//! so no token ever reaches its checks and it runs every claim), and asks
//! that they say the same of every block, in the same words.
//!
//! What a node remembers of its pre-checks is the process's
//! (`psinode_native::claim_memory`), and both nodes of a pair are in this
//! process. The node that holds nothing is the one whose check is handed
//! no token: a check that is handed none looks nothing up.
//!
//! The helpers that are the neighbouring file's (`native_functions.rs`:
//! the node over a fork database, the transaction of claims, the scripts
//! of the conformance service) are copied here in the form that file has
//! them, since each test file is a program of its own.

use crate::common::Scratch;
use psibase::{
    AccountNumber, Action, Checksum256, Claim, CodeByHashRow, CodeRow, DbId, GenesisActionData,
    GenesisService, MethodNumber, SignedTransaction, Transaction,
};
use psinode_native::block_context::{claim_work, BlockContext, ProofsChecked, StatedGas};
use psinode_native::db::{ConstRevisionPtr, SharedDatabase};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::rc::Rc;

const CONFORMANCE_WASM: &[u8] = include_bytes!("../../../conformance/native-conformance.wasm");
const MAGIC: &[u8] = b"PSICONF\x02";

/// The node's refusal of a call that would be the ninth open, on a chain
/// whose limit is 8.
pub const DEPTH_8: &str = "call depth exceeded: at most 8 nested calls";
pub const CALLS_NOT_HELD: &str = "verify code calls code this chain does not hold";
pub const NOT_ACCEPTED: &str = "the claim's code did not accept the proof";
pub const OVER: &str = "a run is over the budget";
/// The node's refusal of a claim whose run is over what the runs of the
/// claims before it left of the budget.
pub const TOGETHER: &str = "the runs together are over the budget";
/// The node's refusal of a code a check would enter beyond the count the
/// chain's limits for proofs allow.
pub const NO_ROOM: &str = "exceeded maximum number of running services";

/// ONE TEST AT A TIME, in each of the two files. What a node remembers of
/// its pre-checks is the process's, and tests here fill it and have a node
/// forget it. And every node of these tests opens a store, which reserves a
/// large range of addresses: too many open at once end the test program
/// (gofractally/psibase#3375).
pub fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn conf() -> AccountNumber {
    "conformcap".parse().unwrap()
}

/// A `transact` that runs what a transaction asks for: a transaction that
/// holds the marker `RUN!` has after it the size of a script (4 bytes) and
/// the script, and the conformance service is called with it, as itself.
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

fn word(data: &mut Vec<u8>, n: u32) {
    data.extend_from_slice(&n.to_le_bytes());
}

fn bytes(data: &mut Vec<u8>, b: &[u8]) {
    data.extend_from_slice(&(b.len() as u32).to_le_bytes());
    data.extend_from_slice(b);
}

/// The data of a run of the conformance service that opens the native
/// database to read and write and puts one row.
fn native_put(key: &[u8], value: &[u8]) -> Vec<u8> {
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

/// The same, removing one row.
fn native_remove(key: &[u8]) -> Vec<u8> {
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

/// The transaction of these claims (the hash of each claim's code, and
/// its proof), which names the block of `slot` and states `budget`. Its one
/// action holds `script` for the chain's `transact` to run.
pub fn claims_trx(
    slot: u8,
    budget: u16,
    claims: &[(Checksum256, Vec<u8>)],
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

/// A transaction of ONE claim whose own bytes are `key` (what a key
/// checker reads the public key from), with `proof` beside it: it names
/// the block of `slot` and states `budget`, and its one action does
/// nothing. What is signed for it does not hang on the proof
/// ([`Node::signed_hash`]), so it is made once with no proof, to have the
/// hash, and once more with the signature.
pub fn keyed_claim_trx(
    slot: u8,
    budget: u16,
    code: Checksum256,
    key: &[u8],
    proof: Vec<u8>,
) -> SignedTransaction {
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
            verifier: code,
            rawData: key.to_vec(),
        }],
    };
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: vec![proof],
        subjectiveData: None,
    }
}

/// The row of a module stored as code the chain runs, under version 0.
pub fn row_of(module: &[u8]) -> CodeByHashRow {
    CodeByHashRow::of_module(module, 0, 0)
}

/// The hash of a row's code: what a claim names its code by, and what
/// code calls other code by.
pub fn hash_of(row: &CodeByHashRow) -> Checksum256 {
    row.codeHash
}

/// A transaction with no claim that stores this row of code.
pub fn stores(row: &CodeByHashRow) -> SignedTransaction {
    let put = native_put(&psio::to_key(&row.key()), &psio::to_pssz(row));
    claims_trx(0, 0, &[], Some(put))
}

/// A transaction with no claim that removes this row of code.
pub fn removes(row: &CodeByHashRow) -> SignedTransaction {
    claims_trx(0, 0, &[], Some(native_remove(&psio::to_key(&row.key()))))
}

/// A transaction with no claim that sets the chain's limit of calls open
/// one inside another.
pub fn sets_depth(limit: u32) -> SignedTransaction {
    let row = psibase::ConfigRow {
        maxCallDepth: Some(limit),
        ..Default::default()
    };
    let put = native_put(&psio::to_key(&psibase::config_key()), &psio::to_pssz(&row));
    claims_trx(0, 0, &[], Some(put))
}

/// A transaction with no claim that writes the chain's limits for proofs.
pub fn sets_proof_limits(limits: &psibase::WasmConfigRow) -> SignedTransaction {
    let key = psio::to_key(&psibase::WasmConfigRow::key(
        psibase::PROOF_WASM_CONFIG_TABLE,
    ));
    claims_trx(0, 0, &[], Some(native_put(&key, &psio::to_pssz(limits))))
}

/// A transaction that puts this record of the chain's pair for the gas of
/// claims (native table 32). It has ONE CLAIM, of the code `signer` names:
/// a chain's pair is changed only by a transaction that has a claim and
/// whose proofs are accepted under the pair in force and under the pair it
/// writes (doc/consensus/claims-build.md, 4.2).
pub fn sets_pair(
    slot: u8,
    budget: u16,
    signer: Checksum256,
    record: &psibase::claim_gas::Record,
) -> SignedTransaction {
    let row = psibase::ClaimGasRow::of_record(record);
    let put = native_put(
        &psio::to_key(&psibase::claim_gas_key()),
        &psio::to_pssz(&row),
    );
    claims_trx(slot, budget, &[(signer, b"the pair's".to_vec())], Some(put))
}

/// The budget a claim's transaction states where the budget is not what
/// is tested: room for 100,000,000 units beyond the claim's setup, under
/// the default pair. (A check through ten codes draws nine setups and ten
/// pages, 11,500,000.)
pub fn ample() -> u16 {
    psibase::claim_gas::budget(psibase::claim_gas::DEFAULT_PAIR, &[100_000_000]).unwrap()
}

/// A CHECKER: a module whose `called` is `body`. `mark` is in its bytes
/// and nowhere in what it does: two checkers with one body and two marks
/// are two codes, with two hashes. At address 0 its memory holds the byte
/// 01, then 00. Its arguments are placed at 1024.
pub fn checker(mark: u32, body: &str) -> Vec<u8> {
    checker_that_calls(mark, None, body)
}

/// [`checker`], with the hash of the code it calls in its memory: the 32
/// bytes at 992, which end where its arguments begin. So the bytes from
/// 992 on are an action's data that names `callee` and hands it what this
/// code was handed ([`call_of`]).
fn checker_that_calls(mark: u32, callee: Option<&Checksum256>, body: &str) -> Vec<u8> {
    let callee = callee.map_or(String::new(), |hash| {
        let bytes: String = hash.iter().map(|byte| format!("\\{byte:02x}")).collect();
        format!("(data (i32.const 992) \"{bytes}\")")
    });
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01\00")
  (data (i32.const 64) "mark {mark}")
  {callee}
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64)
    (param $args i32) (param $len i32)
    {body}))"#
    ))
    .unwrap()
}

/// How a checker accepts: it returns the one byte 01.
pub const ACCEPT: &str = "(call $setRetval (i32.const 0) (i32.const 1))";
/// How a checker answers no: it returns the one byte 00.
pub const REFUSE: &str = "(call $setRetval (i32.const 1) (i32.const 1))";

/// `call` of the code whose hash a checker has at 992
/// ([`checker_that_calls`]), as verify code calls code: an action with no
/// sender and no service, the caller's own method, and as its data the
/// callee's hash and then the caller's own arguments. The size of the
/// answer, of which up to 16 bytes are at 512.
const CALL: &str = "(call $call (i64.const 0) (i64.const 0) (local.get $method) \
     (i32.const 992) (i32.add (local.get $len) (i32.const 32)) \
     (i64.const 0) (i32.const 512) (i32.const 16))";

/// A checker that calls `callee` with what it was handed and then accepts,
/// whatever the callee answered.
pub fn calls(mark: u32, callee: Checksum256) -> Vec<u8> {
    checker_that_calls(mark, Some(&callee), &format!("(drop {CALL}) {ACCEPT}"))
}

/// A checker that calls `callee` `times` times with what it was handed,
/// one call after the other, and then accepts: the shape of a checker that
/// has one key checker look at each of several signatures. It calls ONE
/// other code, however often.
pub fn calls_often(mark: u32, callee: Checksum256, times: usize) -> Vec<u8> {
    let calls = format!("(drop {CALL})").repeat(times);
    checker_that_calls(mark, Some(&callee), &format!("{calls} {ACCEPT}"))
}

/// A checker that calls `callee` with what it was handed and answers what
/// the callee answered: it accepts exactly where the callee returns 01.
pub fn relays(mark: u32, callee: Checksum256) -> Vec<u8> {
    checker_that_calls(
        mark,
        Some(&callee),
        &format!("(call $setRetval (i32.const 512) (i32.wrap_i64 {CALL}))"),
    )
}

/// A checker that calls ITS OWN HASH until `depth` calls are open one
/// inside another, and accepts. CODE CANNOT KNOW ITS OWN HASH: this one is
/// handed it, as the last 32 bytes of its arguments (of a packed
/// `VerifyArgs`, the last 32 bytes of the proof: [`proof_of_own_hash`]),
/// and hands it on, as the callee's hash and once more as the callee's
/// arguments. It is one code and one instance: the count of the calls it
/// has made is in its memory, at 600. Its run calls no OTHER code, and
/// draws the setup of none.
pub fn calls_itself(mark: u32, depth: u32) -> Vec<u8> {
    checker(
        mark,
        &format!(
            "(if (i32.lt_u (i32.load (i32.const 600)) (i32.const {depth}))
               (then
                 (i32.store (i32.const 600)
                   (i32.add (i32.load (i32.const 600)) (i32.const 1)))
                 (memory.copy (i32.const 700)
                   (i32.sub (i32.add (local.get $args) (local.get $len)) (i32.const 32))
                   (i32.const 32))
                 (memory.copy (i32.const 732) (i32.const 700) (i32.const 32))
                 (drop (call $call (i64.const 0) (i64.const 0)
                   (local.get $method) (i32.const 700) (i32.const 64)
                   (i64.const 0) (i32.const 512) (i32.const 16)))))
             {ACCEPT}"
        ),
    )
}

/// The proof of a claim that names the code of `row`, where that code is
/// to call itself ([`calls_itself`]): the code's own hash.
pub fn proof_of_own_hash(row: &CodeByHashRow) -> Vec<u8> {
    row.codeHash.to_vec()
}

/// A CHECKER THAT GROWS ITS MEMORY: by `before` pages, then (where
/// `callee` is one) a call of it with what it was handed, then by `after`
/// pages, and it accepts. A grow of 0 pages is left out. Its memory is made
/// with one page. NOTHING IN IT LOOKS AT WHAT A GROW ANSWERED, nor at what
/// the call answered: on a node that answered a grow with -1 where another
/// node ended the run, this checker would go on and accept.
pub fn grows(mark: u32, before: u32, callee: Option<Checksum256>, after: u32) -> Vec<u8> {
    let grow = |pages: u32| match pages {
        0 => String::new(),
        pages => format!("(drop (memory.grow (i32.const {pages})))"),
    };
    let call = callee.map_or(String::new(), |_| format!("(drop {CALL})"));
    checker_that_calls(
        mark,
        callee.as_ref(),
        &format!("{} {call} {} {ACCEPT}", grow(before), grow(after)),
    )
}

/// A CHECKER THAT USES WHAT ITS PROOF SAYS: the last 8 bytes of its
/// arguments (of a packed `VerifyArgs`, the last 8 bytes of the proof) are
/// a number `n`, and its run counts exactly `n` more than with the number
/// 0 before it accepts. A whole turn of its loop is 32,768 units (11
/// operators at 1, the `br_if` at 4, a fill at 128 and its 32,625 bytes);
/// what is left under a turn is one fill of that many bytes. (The
/// neighbouring file's `burner`, which has a test of its own there: the
/// weights of the count are the engine's, `claim_weights`, and a weight
/// that changes changes the bytes of the fill, there and here.)
pub fn burner() -> Vec<u8> {
    wat::parse_str(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1 8)
  (data (i32.const 0) "\01\00")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64) (param $args i32) (param $len i32)
    (local $n i64)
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
    (call $setRetval (i32.const 0) (i32.const 1))))"#,
    )
    .unwrap()
}

/// A token no run left: the number, and a byte that is in no hash by
/// chance.
pub fn no_runs_token(n: u64) -> [u8; 32] {
    let mut token = [0xa5u8; 32];
    token[..8].copy_from_slice(&n.to_le_bytes());
    token
}

/// What one check of a transaction's proofs answered
/// (`BlockContext::verify_proofs`): what it left of a transaction it
/// accepted, or the words it refused it with; and how many runs of a
/// claim's code it made on this thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub result: Result<ProofsChecked, String>,
    pub runs: u64,
}

/// A NODE AS IT RUNS: a store and the fork database over it (`ForkDb`),
/// the path every block a node makes or is given takes. Its chain's first
/// block has the `transact` that runs the script a transaction holds and
/// the conformance service with the privilege.
pub struct Node {
    pub system_context: Rc<SystemContext>,
    pub db: psinode_native::fork_db::ForkDb,
    /// The last field: the folder is removed once the database in it is
    /// closed.
    _scratch: Scratch,
}

impl Node {
    /// A node with nothing: it makes the chain's first block
    /// ([`produce`](Self::produce)) or is given it.
    pub fn new(name: &str) -> Node {
        let scratch = Scratch::new(name);
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::CreateNew,
        )
        .unwrap();
        let system_context = Rc::new(SystemContext::new(
            shared,
            WasmCache::new(16, None).unwrap(),
        ));
        let mut db = psinode_native::fork_db::ForkDb::new(system_context.clone()).unwrap();
        db.set_term(1);
        Node {
            system_context,
            db,
            _scratch: scratch,
        }
    }

    /// The `refBlockIndex` that names this node's head.
    pub fn head_slot(&self) -> u8 {
        psibase::recent_block_slots(self.db.get_head_state().block_num()).0
    }

    /// The state of this node's head: what its next block starts from.
    pub fn head(&self) -> ConstRevisionPtr {
        self.db.get_head_revision()
    }

    /// THE NEXT BLOCK, MADE BY THIS NODE AS ITS PRODUCER (the chain's
    /// first block where it has none). `queued` are taken as a producer
    /// takes a transaction from its queue (`ForkDb::push_transaction`: the
    /// node's callback is asked for tokens, then the check of all its
    /// proofs under its budget, then its run), and one the check refuses
    /// is not in the block. `unchecked` are then run in the block with no
    /// check, as a producer that does not hold to the rules could.
    pub fn produce(
        &mut self,
        queued: Vec<SignedTransaction>,
        unchecked: Vec<SignedTransaction>,
    ) -> psibase::SignedBlock {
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
    /// best block it holds, which executes it; the node's callback is
    /// asked for tokens there too). With how many runs of a claim were
    /// begun for it on this thread: `None`, the block is its head.
    ///
    /// Otherwise the block is refused. What the node's own two calls
    /// answer for a refused block has no words in it: the block is taken
    /// in, the switch executes it, marks it invalid and stays on the head
    /// it had. That much is asserted here. The WORDS are had by executing
    /// the block once more on that head by the function the switch ran
    /// for it (`fork_db::execute_block`), after the runs were counted.
    pub fn given(&mut self, block: &psibase::SignedBlock) -> (Option<String>, u64) {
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

    /// The hash a node hands the code of every claim of `trx` on this
    /// state: what a key signs. No proof of the transaction is in it.
    pub fn signed_hash(&self, revision: &ConstRevisionPtr, trx: &SignedTransaction) -> [u8; 32] {
        let bc = BlockContext::new_read_only(&self.system_context, revision.clone()).unwrap();
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        let id = psibase::sha256(trx.transaction.bytes());
        bc.signed_hash_of(trx.transaction.bytes(), &id)
            .unwrap()
            .into()
    }

    /// The action a node runs for claim `claim` of `trx` on this state:
    /// what a pre-check is posted with, and what the check of the
    /// transaction makes for the claim again.
    pub fn verify_action_of(
        &self,
        revision: &ConstRevisionPtr,
        trx: &SignedTransaction,
        claim: usize,
    ) -> Action {
        let signed = self.signed_hash(revision, trx);
        psibase::make_verify_for(trx, &signed.into(), claim).unwrap()
    }

    /// [`verify_action_of`](Self::verify_action_of) the first claim.
    pub fn verify_action(&self, revision: &ConstRevisionPtr, trx: &SignedTransaction) -> Action {
        self.verify_action_of(revision, trx, 0)
    }

    /// THE NODE'S OWN PRE-CHECK: `action` posted as a verify run on this
    /// state (`run_queue::run_action`), made ON ANOTHER THREAD with a
    /// context of its own over this node's store, as a worker makes it.
    /// The token the run left, and what the run ended with.
    pub fn run_verify(
        &self,
        revision: &ConstRevisionPtr,
        action: Action,
    ) -> ([u8; 32], Option<String>) {
        let store = self.system_context.shared_database.share();
        let revision = revision.clone();
        std::thread::spawn(move || {
            let system_context = Rc::new(SystemContext::new(
                store.attach().unwrap(),
                WasmCache::new(16, None).unwrap(),
            ));
            let writer = system_context.shared_database.create_writer();
            let bc = BlockContext::new(&system_context, revision, writer, true).unwrap();
            bc.start(None, AccountNumber::default(), 0, 0).unwrap();
            let row = psibase::RunRow {
                id: 1,
                mode: psibase::RunMode::VERIFY,
                // (far more than any run here takes: no test hangs on it)
                maxTime: psibase::MicroSeconds::from_ticks(120_000_000),
                action,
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
        })
        .join()
        .expect("the pre-check's thread")
    }

    /// The pre-check of the first claim of `trx` on this state.
    pub fn pre_check_at(
        &self,
        revision: &ConstRevisionPtr,
        trx: &SignedTransaction,
    ) -> ([u8; 32], Option<String>) {
        self.run_verify(revision, self.verify_action(revision, trx))
    }

    /// THE CHECK OF ALL THE PROOFS OF `trx` UNDER ITS BUDGET, on this
    /// state, handed these tokens (`BlockContext::verify_proofs`, the one
    /// function both of a node's paths ask), on a context that writes
    /// nothing, as both make it.
    pub fn check_at(
        &self,
        revision: &ConstRevisionPtr,
        trx: &SignedTransaction,
        tokens: &[[u8; 32]],
    ) -> Checked {
        let bc = BlockContext::new_read_only(&self.system_context, revision.clone()).unwrap();
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        let before = claim_work().runs;
        let tokens: Vec<psibase::Checksum256> = tokens.iter().copied().map(Into::into).collect();
        let (_traces, result) = bc.verify_proofs(
            trx.transaction.bytes(),
            &trx.proofs,
            None,
            None,
            &tokens,
            StatedGas::Held,
        );
        Checked {
            result: result.map_err(|e| e.what()),
            runs: claim_work().runs - before,
        }
    }

    /// The row of the native database under `key` on this state, as it is
    /// stored: `None`, the state has no such row.
    pub fn native_row(&self, revision: &ConstRevisionPtr, key: &[u8]) -> Option<Vec<u8>> {
        let bc = BlockContext::new_read_only(&self.system_context, revision.clone()).unwrap();
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        bc.db
            .kv_get_raw(DbId::Native, key)
            .unwrap()
            .map(|row| row.to_vec())
    }

    /// THIS NODE'S CALLBACK HANDS THESE TOKENS TO ITS CHECKS: the first to
    /// the first claim of every transaction it checks, and so on. A
    /// node-local service that answers `preverifyTransaction` with them is
    /// stored as a node stores its local services, and named in the row
    /// the node reads the callback from (`BlockContext::call_preverify`).
    /// It is how a token reaches the check on both of a node's paths, and
    /// the only way.
    pub fn hold(&self, tokens: &[[u8; 32]]) {
        let answer: Option<Vec<Option<psibase::RunToken>>> =
            Some(tokens.iter().map(|token| Some(token.to_vec())).collect());
        let answer = psio::to_pssz(&answer);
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
        let asked = psibase::NotifyRow {
            type_: psibase::notify_type::PREVERIFY_TRANSACTION,
            actions: vec![Action {
                service,
                method: MethodNumber::from("tokens"),
                ..Default::default()
            }],
        };
        let shared = &self.system_context.shared_database;
        for (key, value) in [
            (psio::to_key(&code.key()), psio::to_pssz(&code)),
            (psio::to_key(&by_hash.key()), psio::to_pssz(&by_hash)),
            (psio::to_key(&asked.key()), psio::to_pssz(&asked)),
        ] {
            shared
                .kv_put_subjective(self.db.writer(), DbId::NativeSubjective, &key, &value)
                .unwrap();
        }
    }
}

/// Which of a node's two paths the blocks of a [`Pair`] take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Path {
    /// Each of the two nodes MAKES every block, as its producer, from the
    /// same transactions (`ForkDb::push_transaction`).
    Produced,
    /// A third node makes every block, and each of the two is GIVEN it
    /// (`fork_db::validate_transaction_signatures`). A block that is given
    /// is held to no count of a run (doc/consensus/claims.md, section 7).
    Received,
}

/// What one node of a [`Pair`] said of a claim's transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    /// The check of the transaction's proofs on the state the block starts
    /// from, handed what the node's callback hands it, asked directly
    /// ([`Node::check_at`]) before the block, AS A NODE THAT DECIDES WHAT
    /// IT TAKES ASKS IT, the runs held to the stated gas: what it left,
    /// which is what its runs are priced at, or the words it refused with.
    pub checked: Result<ProofsChecked, String>,
    /// What the node's own path did with it. `None`: taken (it is in the
    /// block the node made, or the block it is in became the node's head).
    /// Otherwise the words it was refused with.
    pub refused: Option<String>,
    /// How many runs of a claim's code the node made for the block, on
    /// the thread that makes or takes blocks.
    pub runs: u64,
}

/// TWO NODES ON THE SAME BLOCKS: one that makes pre-checks and is handed
/// their tokens by its own callback, one that holds nothing.
pub struct Pair {
    pub path: Path,
    /// `Received`: the node that makes the blocks.
    maker: Option<Node>,
    /// The node that makes the pre-checks and is handed their tokens.
    pub with: Node,
    /// The node that holds nothing: it has no callback, so every check it
    /// makes is handed no token and runs every claim.
    pub without: Node,
    /// A block was refused (`Received`): the node that made it has gone on
    /// alone, and the pair takes no more blocks.
    ended: bool,
}

impl Pair {
    /// The two nodes with the chain's first block, by this path. And the
    /// pair's own proof that a token REACHES the check on this path: a
    /// claim of a checker that calls nothing, pre-checked by the first
    /// node, is taken by it with no run and by the other with one. Without
    /// that, a test below that expects both nodes to run a claim would
    /// pass with a callback that hands over nothing.
    pub fn new(name: &str, path: Path) -> Pair {
        let mut pair = Pair {
            path,
            maker: (path == Path::Received).then(|| Node::new(&format!("{name}-maker"))),
            with: Node::new(&format!("{name}-with")),
            without: Node::new(&format!("{name}-without")),
            ended: false,
        };
        match &mut pair.maker {
            None => {
                let one = pair.with.produce(Vec::new(), Vec::new());
                let other = pair.without.produce(Vec::new(), Vec::new());
                assert_eq!(
                    psibase::block_id(&one.block.header),
                    psibase::block_id(&other.block.header)
                );
            }
            Some(maker) => {
                let first = maker.produce(Vec::new(), Vec::new());
                assert_eq!(pair.with.given(&first), (None, 0));
                assert_eq!(pair.without.given(&first), (None, 0));
            }
        }
        let direct = row_of(&checker(0, ACCEPT));
        pair.block(vec![stores(&direct)]);
        let trx = claims_trx(
            pair.slot(),
            ample(),
            &[(hash_of(&direct), b"the pair's own".to_vec())],
            None,
        );
        let (token, ended) = pair.pre_check(&trx);
        assert_eq!(ended, None);
        let [with, without] = pair.claim(&trx, token);
        assert_eq!(
            (&with.refused, with.runs),
            (&None, 0),
            "the node's callback hands the token to its check, which takes the remembered run"
        );
        assert_eq!((&without.refused, without.runs), (&None, 1));
        assert_eq!(with.checked, without.checked);
        pair
    }

    /// What each node's own path says of a transaction that the direct
    /// check refuses in `words` FOR WHAT ITS RUNS USED
    /// (doc/consensus/claims.md, section 7). `Produced`: a producer
    /// declines it, in those words. `Received`: the block that holds it is
    /// taken, for no block is refused by a node's count of a run.
    pub fn over(&self, words: &'static str) -> Option<&'static str> {
        match self.path {
            Path::Produced => Some(words),
            Path::Received => None,
        }
    }

    /// The `refBlockIndex` that names the head of both nodes.
    pub fn slot(&self) -> u8 {
        assert_eq!(self.with.head_slot(), self.without.head_slot());
        self.with.head_slot()
    }

    /// THE NEXT BLOCK, of these transactions, which have no claim: every
    /// one of them is in it, and it is the head of both nodes.
    pub fn block(&mut self, transactions: Vec<SignedTransaction>) {
        assert!(!self.ended, "a refused block is the last of a pair");
        // (the first transaction of every block after the first is the
        // node's own, for the start of the block)
        let count = 1 + transactions.len();
        match &mut self.maker {
            None => {
                let one = self.with.produce(transactions.clone(), Vec::new());
                let other = self.without.produce(transactions, Vec::new());
                assert_eq!(one.block.transactions.len(), count);
                assert_eq!(
                    psibase::block_id(&one.block.header),
                    psibase::block_id(&other.block.header),
                    "the two nodes made the same block"
                );
            }
            Some(maker) => {
                let block = maker.produce(transactions, Vec::new());
                assert_eq!(block.block.transactions.len(), count);
                assert_eq!(self.with.given(&block), (None, 0));
                assert_eq!(self.without.given(&block), (None, 0));
            }
        }
    }

    /// The first node's own pre-check of the first claim of `trx`, on its
    /// head, on a worker's thread: the token, and what the run ended with.
    pub fn pre_check(&self, trx: &SignedTransaction) -> ([u8; 32], Option<String>) {
        self.pre_check_of(trx, 0)
    }

    /// The same of claim `claim` of `trx`. A pre-check is of ONE claim: it
    /// has the claim's action and knows of no other claim, nor of a budget.
    pub fn pre_check_of(
        &self,
        trx: &SignedTransaction,
        claim: usize,
    ) -> ([u8; 32], Option<String>) {
        let head = self.with.head();
        let action = self.with.verify_action_of(&head, trx, claim);
        self.with.run_verify(&head, action)
    }

    /// The check of `trx` on the head of each node, asked directly: the
    /// first node handed `token`, the other nothing.
    pub fn checks(&self, trx: &SignedTransaction, token: [u8; 32]) -> [Checked; 2] {
        self.checks_of(trx, &[token])
    }

    /// The same of a transaction of several claims: the first node handed
    /// `tokens`, the first for its first claim and so on (zeros: none for
    /// that claim).
    pub fn checks_of(&self, trx: &SignedTransaction, tokens: &[[u8; 32]]) -> [Checked; 2] {
        [
            self.with.check_at(&self.with.head(), trx, tokens),
            self.without.check_at(&self.without.head(), trx, &[]),
        ]
    }

    /// THE NEXT BLOCK HAS THE CLAIM'S TRANSACTION, and the first node's
    /// callback hands its checks `token`: what each of the two said, the
    /// first node first.
    ///
    /// `Produced`: each node takes the transaction from its queue into the
    /// block it makes. A producer's refusal has no words on that path (the
    /// transaction is not in the block), so the words are those of the
    /// same check asked directly on the same state with the same tokens,
    /// and that the block agrees with that check is asserted.
    ///
    /// `Received`: the third node puts the transaction in its block with
    /// no check, and each of the two is given the block, which they hold
    /// to what the claims' code answers and to no count of a run. A block
    /// they refuse is the last of the pair.
    pub fn claim(&mut self, trx: &SignedTransaction, token: [u8; 32]) -> [Said; 2] {
        self.claims(trx, &[token])
    }

    /// [`claim`](Self::claim) of a transaction of several claims: the
    /// first node's callback hands its checks `tokens`, the first for the
    /// transaction's first claim and so on (zeros: none for that claim).
    pub fn claims(&mut self, trx: &SignedTransaction, tokens: &[[u8; 32]]) -> [Said; 2] {
        assert!(!self.ended, "a refused block is the last of a pair");
        self.with.hold(tokens);
        let [with, without] = self.checks_of(trx, tokens);
        let block = self
            .maker
            .as_mut()
            .map(|maker| maker.produce(Vec::new(), vec![trx.clone()]));
        let mut said = Vec::new();
        for (node, checked) in [(&mut self.with, with), (&mut self.without, without)] {
            let (refused, runs) = match &block {
                Some(block) => node.given(block),
                None => {
                    let before = claim_work().runs;
                    let made = node.produce(vec![trx.clone()], Vec::new());
                    let runs = claim_work().runs - before;
                    let taken = made.block.transactions.len() == 2;
                    if taken {
                        assert_eq!(made.block.transactions[1].bytes(), trx.transaction.bytes());
                    } else {
                        assert_eq!(made.block.transactions.len(), 1);
                    }
                    assert_eq!(
                        taken,
                        checked.result.is_ok(),
                        "the producer took into its block what the check accepts: {:?}",
                        checked.result
                    );
                    (checked.result.clone().err(), runs)
                }
            };
            said.push(Said {
                checked: checked.result,
                refused,
                runs,
            });
        }
        let other = said.pop().expect("two nodes");
        let one = said.pop().expect("two nodes");
        self.ended = block.is_some() && (one.refused.is_some() || other.refused.is_some());
        [one, other]
    }
}
