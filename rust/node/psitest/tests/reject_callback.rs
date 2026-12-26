//! A TRANSACTION A TEST CHAIN REFUSES IS TOLD TO THE CHAIN, WHICHEVER
//! CHECK REFUSED IT (gofractally/psibase#3275).
//!
//! A chain names the services that are told of every transaction it
//! refuses: the notify row `rejectTransaction`, whose actions the node
//! runs with the transaction's id and its trace
//! (`BlockContext::call_on_transaction`). A node that builds a block tells
//! them of a transaction its run refused, and of one that the check of its
//! proofs refused before anything of it ran: that check is given the block
//! being built to tell through (`ForkDb::push_transaction_deferring`). A
//! service that waits to hear what became of a transaction, to answer who
//! pushed it, hears of both on a node. So a test chain tells both: a test
//! of such a service is otherwise never answered for a transaction whose
//! claim the chain cannot check.
//!
//! The chain is made by the test module from modules written here as
//! text: no package is needed.

#[path = "../../psinode-native/tests/common/index_services.rs"]
mod index_services;

use index_services::{account, assemble, escaped, IMPORTS};
use psibase::{
    claim_gas, AccountNumber, Action, Checksum256, Claim, CodeByHashRow, CodeRow, DbId,
    GenesisActionData, GenesisService, MethodNumber, NotifyRow, SignedTransaction, Tapos,
    Transaction, TransactionTrace,
};
use std::collections::BTreeMap;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

type Map = BTreeMap<Vec<u8>, Vec<u8>>;

/// The account that is told, and the action it is told by.
const TOLD: &str = "told";
const TOLD_BY: &str = "rejected";
/// What the rows of [`recorder`] begin with.
const PREFIX: &str = "told/";
/// What [`refusing`] refuses every transaction with.
const RUNS_NOTHING: &str = "this chain runs no transaction";
/// What the node refuses a claim with whose code the chain does not hold.
const NOT_HELD: &str = "the claim names code this chain does not hold";

/// The service that is told: it stores every action it is given, under
/// `e` and the count of the actions before it, and keeps that count in
/// row `n`. A second call for one transaction is a second row.
///
/// The rows are in `writeOnly`: a callback writes no objective database.
/// The service opens it by its number, which a privileged service may.
fn recorder() -> Vec<u8> {
    let (prefix, prefix_len) = escaped(PREFIX.as_bytes());
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 2)
  (data (i32.const 8) "{prefix}")
  (data (i32.const 16) "n")
  (func $called (param $self i64) (param $sender i64) (param $size i32)
    (local $h i32)
    (local.set $h (call $kvOpen (i32.const {db}) (i32.const 8) (i32.const {prefix_len}) (i32.const 3)))
    (i32.store (i32.const 24) (i32.const 0))
    (drop (call $kvGet (local.get $h) (i32.const 16) (i32.const 1) (i32.const 24) (i32.const 4) (i32.const 0)))
    (i32.store8 (i32.const 23) (i32.const 101))
    (call $kvPut (local.get $h) (i32.const 23) (i32.const 5) (i32.const 1024) (local.get $size))
    (i32.store (i32.const 24) (i32.add (i32.load (i32.const 24)) (i32.const 1)))
    (call $kvPut (local.get $h) (i32.const 16) (i32.const 1) (i32.const 24) (i32.const 4))))
"#,
        db = DbId::WriteOnly as u32,
    ))
}

/// A `transact` that refuses every transaction it is given to run. (The
/// transaction that boots a chain is not given to it.)
fn refusing() -> Vec<u8> {
    let (text, len) = escaped(RUNS_NOTHING.as_bytes());
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (data (i32.const 32) "{text}")
  (func $called (param $self i64) (param $sender i64) (param $size i32))
  (func (export "processTransaction") (param i32 i32)
    (call $abortMessage (i32.const 32) (i32.const {len}))))
"#
    ))
}

/// A checker: a module whose `called` is `body`. At address 0 its memory
/// holds the byte 01.
fn checker(body: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    {body}))"#
    ))
    .unwrap()
}

/// How a checker accepts: it returns the one byte 01.
const ACCEPTS: &str = "(call $setRetval (i32.const 0) (i32.const 1))";

/// The id the chain's first block binds to `module` when it stores it,
/// which is the id of `module` whether or not a chain stores it.
fn id_of(module: &[u8]) -> psibase::CodeId {
    psibase::code_id(&CodeByHashRow::of_module(module, 0, 1).codeHash)
}

fn signed(transaction: Transaction, proofs: Vec<Vec<u8>>) -> SignedTransaction {
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs,
        subjectiveData: None,
    }
}

/// The transaction that boots a chain with [`refusing`] as its
/// `transact`, [`recorder`] as the privileged account [`TOLD`], and
/// `stored` as the code of an account of its own.
fn genesis(stored: &[u8]) -> SignedTransaction {
    let data = GenesisActionData {
        memo: String::new(),
        services: vec![
            GenesisService::of_module(
                psibase::TRANSACTION_SERVICE,
                CodeRow::IS_PRIVILEGED,
                1,
                &refusing(),
            ),
            GenesisService::of_module(account(TOLD), CodeRow::IS_PRIVILEGED, 1, &recorder()),
            GenesisService::of_module(account("accepts"), 0, 1, stored),
        ],
        debug: None,
    };
    signed(
        Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                rawData: psio::to_pssz(&data).into(),
                ..Default::default()
            }],
            claims: Vec::new(),
        },
        Vec::new(),
    )
}

/// A transaction with no action and one claim, which names the code `id`.
/// It names the chain's first block, and states what covers one check.
fn claiming(id: psibase::CodeId) -> SignedTransaction {
    signed(
        Transaction {
            tapos: Tapos {
                expiration: psibase::TimePointSec::from_ticks(1_700_000_100),
                flags: 0,
                refBlockIndex: 0x80,
                claimBudget: claim_gas::budget(
                    claim_gas::DEFAULT_PAIR,
                    &[claim_gas::SIGNATURE_CHECK],
                )
                .expect("a pattern that covers one check"),
            },
            actions: Vec::new(),
            claims: vec![Claim {
                service: AccountNumber::new(u64::from_le_bytes(id)),
                rawData: Vec::new(),
            }],
        },
        vec![vec![1]],
    )
}

/// The chain's row of who is told of a refused transaction: [`TOLD`].
fn reject_row() -> NotifyRow {
    NotifyRow {
        type_: psibase::notify_type::REJECT_TRANSACTION,
        actions: vec![Action {
            sender: AccountNumber::default(),
            service: account(TOLD),
            method: MethodNumber::from(TOLD_BY),
            rawData: Vec::<u8>::new().into(),
        }],
    }
}

/// What a step of a module wrote.
#[derive(Debug)]
enum Said {
    Trace(TransactionTrace),
    Rows(Map),
}

impl Said {
    fn error(&self) -> Option<String> {
        match self {
            Said::Trace(trace) => trace.error_text(),
            other => panic!("not a trace: {other:?}"),
        }
    }
    fn rows(&self) -> &Map {
        match self {
            Said::Rows(rows) => rows,
            other => panic!("not rows: {other:?}"),
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Trace,
    Rows,
}

/// A test module, step by step.
struct Script {
    body: String,
    data: String,
    next: usize,
    time: u32,
    kinds: Vec<Kind>,
}

const RESULT: usize = 1 << 20;
const DATA: usize = 8 << 20;

impl Script {
    /// A module that makes a chain, boots it with `boot` in a block of
    /// its own and then names [`TOLD`] in the chain's row.
    fn new(boot: &SignedTransaction) -> (Script, usize) {
        let mut script = Script {
            body: String::new(),
            data: String::new(),
            next: DATA,
            time: 1_700_000_000,
            kinds: Vec::new(),
        };
        script.start();
        let booted = script.push(boot);
        script.finish();
        let row = reject_row();
        script.put(
            NotifyRow::DB,
            &psio::to_key(&row.key()),
            &psio::to_pssz(&row),
        );
        (script, booted)
    }

    fn bytes(&mut self, bytes: &[u8]) -> (usize, usize) {
        let at = self.next;
        let (text, len) = escaped(bytes);
        self.data += &format!("  (data (i32.const {at}) \"{text}\")\n");
        self.next += len + 8;
        (at, len)
    }

    /// `startBlock`, a second after the block before.
    fn start(&mut self) {
        self.time += 1;
        self.body += &format!(
            "    (call $startBlock (local.get $c) (i32.const {}) (i64.const 0) (i32.const 0) (i32.const 0))\n",
            self.time
        );
    }

    /// `finishBlock`
    fn finish(&mut self) {
        self.body += "    (call $finishBlock (local.get $c))\n";
    }

    /// `pushTransaction`; the module writes the trace. Returns the number
    /// of the step.
    fn push(&mut self, transaction: &SignedTransaction) -> usize {
        let (at, len) = self.bytes(&psio::to_pssz(transaction));
        self.body += &format!(
            "    (call $result (call $pushTransaction (local.get $c) (i32.const {at}) (i32.const {len})))\n"
        );
        self.said(Kind::Trace)
    }

    /// `kvPut` and `commitState` (not while a block is built).
    fn put(&mut self, db: DbId, key: &[u8], value: &[u8]) {
        let (key, key_len) = self.bytes(key);
        let (value, value_len) = self.bytes(value);
        self.body += &format!(
            "    (call $kvPut (local.get $c) (i32.const {}) (i32.const {key}) (i32.const {key_len}) (i32.const {value}) (i32.const {value_len}))\n    (call $commitState (local.get $c))\n",
            db as u32
        );
    }

    /// Every row of `writeOnly`, read with `kvGreaterEqual`.
    fn told(&mut self) -> usize {
        self.body += &format!(
            "    (call $dump (local.get $c) (i32.const {}))\n",
            DbId::WriteOnly as u32
        );
        self.said(Kind::Rows)
    }

    fn said(&mut self, kind: Kind) -> usize {
        self.kinds.push(kind);
        self.kinds.len() - 1
    }

    fn text(&self) -> String {
        format!(
            r#"(module
  (import "psibase" "createChain" (func $createChain (param i64 i64 i64 i64) (result i32)))
  (import "psibase" "startBlock" (func $startBlock (param i32 i32 i64 i32 i32)))
  (import "psibase" "finishBlock" (func $finishBlock (param i32)))
  (import "psibase" "commitState" (func $commitState (param i32)))
  (import "psibase" "pushTransaction" (func $pushTransaction (param i32 i32 i32) (result i32)))
  (import "psibase" "kvGreaterEqual" (func $kvGreaterEqual (param i32 i32 i32 i32 i32) (result i32)))
  (import "psibase" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32)))
  (import "psibase" "getResult" (func $getResult (param i32 i32 i32) (result i32)))
  (import "psibase" "getKey" (func $getKey (param i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_write" (func $fd_write (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") 512)
{data}
  ;; Writes all of it to the standard output
  (func $write (param $p i32) (param $n i32)
    (block $done
      (loop $more
        (br_if $done (i32.eqz (local.get $n)))
        (i32.store (i32.const 64) (local.get $p))
        (i32.store (i32.const 68) (local.get $n))
        (if (call $fd_write (i32.const 1) (i32.const 64) (i32.const 1) (i32.const 96)) (then (call $exit (i32.const 3))))
        (local.set $p (i32.add (local.get $p) (i32.load (i32.const 96))))
        (local.set $n (i32.sub (local.get $n) (i32.load (i32.const 96))))
        (br $more))))
  ;; A size in four bytes and then as many bytes; the size -1 for nothing
  (func $out (param $p i32) (param $n i32)
    (i32.store (i32.const 80) (local.get $n))
    (call $write (i32.const 80) (i32.const 4))
    (if (i32.ne (local.get $n) (i32.const -1)) (then (call $write (local.get $p) (local.get $n)))))
  ;; What the call before left for getResult
  (func $result (param $n i32)
    (if (i32.eq (local.get $n) (i32.const -1))
      (then (call $out (i32.const 0) (i32.const -1)))
      (else
        (drop (call $getResult (i32.const {RESULT}) (local.get $n) (i32.const 0)))
        (call $out (i32.const {RESULT}) (local.get $n)))))
  ;; Every row: its key and its value, then nothing
  (func $dump (param $c i32) (param $db i32)
    (local $len i32) (local $n i32)
    (block $done
      (loop $next
        (local.set $n (call $kvGreaterEqual (local.get $c) (local.get $db) (i32.const 4096) (local.get $len) (i32.const 0)))
        (br_if $done (i32.eq (local.get $n) (i32.const -1)))
        (local.set $len (call $getKey (i32.const 4096) (i32.const 1024)))
        (call $out (i32.const 4096) (local.get $len))
        (call $result (local.get $n))
        ;; (the next key in order: this one and a zero byte)
        (i32.store8 (i32.add (i32.const 4096) (local.get $len)) (i32.const 0))
        (local.set $len (i32.add (local.get $len) (i32.const 1)))
        (br $next)))
    (call $out (i32.const 0) (i32.const -1)))
  (func (export "_start") (local $c i32)
    (local.set $c (call $createChain (i64.const 134217728) (i64.const 134217728)
                                     (i64.const 134217728) (i64.const 134217728)))
{body}    (call $exit (i32.const 0))))
"#,
            data = self.data,
            body = self.body,
        )
    }

    /// Runs the module in the tester, with a time limit of this test's
    /// own, and reads what each step wrote.
    fn run(&self, name: &str) -> Vec<Said> {
        let path = std::env::temp_dir().join(format!(
            "psitest-reject-callback-{}-{name}.wat",
            std::process::id()
        ));
        std::fs::write(&path, self.text()).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_psitest-rs"))
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env_remove("PSITEST_TIMEOUT")
            .env_remove("PSITEST_DEBUG_MODULE")
            .spawn()
            .expect("psitest-rs starts");
        let mut out = child.stdout.take().unwrap();
        let mut err = child.stderr.take().unwrap();
        let out = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            out.read_to_end(&mut bytes).unwrap();
            bytes
        });
        let err = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = err.read_to_string(&mut text);
            text
        });
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().expect("wait") {
                break status;
            }
            if start.elapsed() > Duration::from_secs(300) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&path);
                panic!("psitest-rs did not end in 300 s");
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let (out, err) = (out.join().unwrap(), err.join().unwrap());
        let _ = std::fs::remove_file(&path);
        assert_eq!(status.code(), Some(0), "{err}");
        let mut at = 0;
        let mut frame = || -> Option<Vec<u8>> {
            let len = u32::from_le_bytes(out[at..at + 4].try_into().unwrap());
            at += 4;
            if len == u32::MAX {
                return None;
            }
            at += len as usize;
            Some(out[at - len as usize..at].to_vec())
        };
        let said: Vec<Said> = self
            .kinds
            .iter()
            .map(|kind| match kind {
                Kind::Trace => Said::Trace(
                    psio::from_pssz(&frame().expect("a trace")).expect("a packed trace"),
                ),
                Kind::Rows => {
                    let mut rows = Map::new();
                    while let Some(key) = frame() {
                        rows.insert(key, frame().expect("a value"));
                    }
                    Said::Rows(rows)
                }
            })
            .collect();
        assert_eq!(at, out.len(), "the module wrote more than its steps");
        said
    }
}

/// What [`TOLD`] was told, in the order it was told: the id of each
/// transaction and the error of the trace it came with. The service's
/// rows of `writeOnly` are its count and one row for each call.
fn told(rows: &Map) -> Vec<(Checksum256, Option<String>)> {
    let key = |name: &[u8]| [PREFIX.as_bytes(), name].concat();
    let own = rows
        .keys()
        .filter(|key| key.starts_with(PREFIX.as_bytes()))
        .count();
    let Some(count) = rows.get(&key(b"n")) else {
        assert_eq!(own, 0, "rows and no count: {rows:?}");
        return Vec::new();
    };
    let count = u32::from_le_bytes(count[..].try_into().expect("a count"));
    assert_eq!(own as u32, 1 + count, "a row for each call");
    (0..count)
        .map(|n| {
            let action: Action =
                psio::from_pssz(&rows[&key(&[&b"e"[..], &n.to_le_bytes()[..]].concat())])
                    .expect("the action it was called with");
            assert_eq!(
                (action.sender, action.service, action.method),
                (
                    AccountNumber::default(),
                    account(TOLD),
                    MethodNumber::from(TOLD_BY)
                )
            );
            let (id, trace): (Checksum256, TransactionTrace) =
                psio::from_pssz(&action.rawData).expect("an id and a trace");
            (id, trace.error_text())
        })
        .collect()
}

/// THE PROOF CHECK REFUSES, AND THE CHAIN IS TOLD. The transaction's one
/// claim names code no account of the chain has, so the check of its
/// proofs refuses it and nothing of it runs. The service the chain names
/// is told once, with the transaction's id and that error, in the block
/// being built; what it wrote is the block's when the block is finished.
///
/// Before the tester told it: the test had the trace and the chain heard
/// nothing, so the service's rows were not there.
#[test]
fn a_transaction_the_proof_check_refuses_is_told_to_the_chain() {
    let accepts = checker(ACCEPTS);
    // (a module the chain is not given)
    let unheld = id_of(&checker("unreachable"));
    assert_ne!(unheld, id_of(&accepts));
    let transaction = claiming(unheld);
    let id = psibase::sha256(transaction.transaction.bytes());

    let (mut script, booted) = Script::new(&genesis(&accepts));
    let before = script.told();
    script.start();
    let pushed = script.push(&transaction);
    let building = script.told();
    script.finish();
    let finished = script.told();
    let said = script.run("proof");

    assert_eq!(said[booted].error(), None, "the boot");
    assert!(
        told(said[before].rows()).is_empty(),
        "nothing was refused yet"
    );
    assert_eq!(said[pushed].error().as_deref(), Some(NOT_HELD));
    let once = [(id, Some(NOT_HELD.to_string()))];
    assert_eq!(
        told(said[building].rows()),
        once,
        "in the block being built"
    );
    assert_eq!(told(said[finished].rows()), once, "in the finished block");
}

/// THE RUN REFUSES, AND THE CHAIN IS TOLD ONCE. The transaction's claim
/// names code the chain holds, which accepts, so the check of its proofs
/// passes; the chain's `transact` then refuses it. The service is told of
/// that one refusal and of nothing else.
#[test]
fn a_transaction_its_run_refuses_is_told_to_the_chain_once() {
    let accepts = checker(ACCEPTS);
    let transaction = claiming(id_of(&accepts));
    let id = psibase::sha256(transaction.transaction.bytes());

    let (mut script, booted) = Script::new(&genesis(&accepts));
    script.start();
    let pushed = script.push(&transaction);
    let building = script.told();
    script.finish();
    let finished = script.told();
    let said = script.run("run");

    assert_eq!(said[booted].error(), None, "the boot");
    assert_eq!(said[pushed].error().as_deref(), Some(RUNS_NOTHING));
    let once = [(id, Some(RUNS_NOTHING.to_string()))];
    assert_eq!(
        told(said[building].rows()),
        once,
        "in the block being built"
    );
    assert_eq!(told(said[finished].rows()), once, "in the finished block");
}
