//! `testerCutRuns` (`psitest/src/host.rs`): a limit that a service arms for
//! a run (the host function `setMaxCpuTime`) ends no run of a test chain
//! until its test asks for that, and ends it once the test has asked.
//!
//! Such a limit is on the clock. `transact` arms one for every transaction
//! (its default run limit, gofractally/psibase#3471), so with it every test
//! on every test chain would fail whenever its machine is busy enough.
//!
//! The chain of each test is made by its test module from a module written
//! here as text: no package is needed. Its `transact` arms a limit of one
//! millisecond for every transaction it is given and then runs a loop of
//! 2^30 turns, some thousand times that limit or more, and ends. Nothing
//! here measures a time: a run is cut or it ends by itself.

#[path = "../../psinode-native/tests/common/index_services.rs"]
mod index_services;

use index_services::{assemble, escaped, IMPORTS};
use psibase::{
    Action, CodeRow, GenesisActionData, GenesisService, SignedTransaction, Tapos, Transaction,
    TransactionTrace,
};
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Where the test module reads a result to, and where its data begins.
const RESULT: usize = 1 << 20;
const DATA: usize = 2 << 20;

/// A `transact` that arms a limit of one millisecond for the run of every
/// transaction it is given, then runs a loop of 2^30 turns, and ends.
fn arms_a_millisecond_and_runs_long() -> Vec<u8> {
    assemble(format!(
        r#"
(module
  {IMPORTS}
  (memory (export "memory") 1)
  (func $called (param $self i64) (param $sender i64) (param $size i32))
  (func (export "processTransaction") (param i32 i32)
    (local $left i64)
    (call $setMaxCpuTime (i64.const 1000000))
    (local.set $left (i64.const 1073741824))
    (loop $again
      (local.set $left (i64.sub (local.get $left) (i64.const 1)))
      (br_if $again (i64.ne (local.get $left) (i64.const 0))))))
"#
    ))
}

fn signed(transaction: Transaction) -> SignedTransaction {
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    }
}

/// The transaction that boots a chain with that `transact` and nothing
/// else. (A chain's first transaction is the node's own work: `transact`
/// is not asked.)
fn genesis() -> SignedTransaction {
    let data = GenesisActionData {
        memo: String::new(),
        services: vec![GenesisService::of_module(
            psibase::TRANSACTION_SERVICE,
            CodeRow::IS_PRIVILEGED,
            1,
            &arms_a_millisecond_and_runs_long(),
        )],
        debug: None,
    };
    signed(Transaction {
        tapos: Default::default(),
        actions: vec![Action {
            rawData: psio::to_pssz(&data).into(),
            ..Default::default()
        }],
        claims: Vec::new(),
    })
}

/// A transaction with no action.
fn nothing() -> SignedTransaction {
    signed(Transaction {
        tapos: Tapos {
            expiration: psibase::TimePointSec::from_ticks(1),
            ..Default::default()
        },
        actions: Vec::new(),
        claims: Vec::new(),
    })
}

/// A test module: it makes a chain and boots it in a block of its own,
/// starts a second block (the node's own transaction at its start is given
/// to `transact` like any other: it arms the millisecond and runs long,
/// and a chain has not been told to cut then), tells the tester `cuts` if
/// there is one, and pushes a transaction with no action. It writes the
/// trace of the boot and of that transaction to its standard output, a
/// size in four bytes and then as many bytes.
fn module(cuts: Option<u32>) -> String {
    let mut data = String::new();
    let mut next = DATA;
    let mut place = |bytes: &[u8]| {
        let (text, len) = escaped(bytes);
        let at = next;
        data += &format!("  (data (i32.const {at}) \"{text}\")\n");
        next += len + 8;
        (at, len)
    };
    let (boot, boot_len) = place(&psio::to_pssz(&genesis()));
    let (pushed, pushed_len) = place(&psio::to_pssz(&nothing()));
    let cuts = cuts.map_or(String::new(), |on| {
        format!("    (call $testerCutRuns (local.get $c) (i32.const {on}))\n")
    });
    format!(
        r#"(module
  (import "psibase" "createChain" (func $createChain (param i64 i64 i64 i64) (result i32)))
  (import "psibase" "startBlock" (func $startBlock (param i32 i32 i64 i32 i32)))
  (import "psibase" "finishBlock" (func $finishBlock (param i32)))
  (import "psibase" "pushTransaction" (func $pushTransaction (param i32 i32 i32) (result i32)))
  (import "psibase" "testerCutRuns" (func $testerCutRuns (param i32 i32)))
  (import "psibase" "getResult" (func $getResult (param i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_write" (func $fd_write (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") 64)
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
  ;; The trace the call before left for getResult: its size, then it
  (func $trace (param $n i32)
    (drop (call $getResult (i32.const {RESULT}) (local.get $n) (i32.const 0)))
    (i32.store (i32.const 80) (local.get $n))
    (call $write (i32.const 80) (i32.const 4))
    (call $write (i32.const {RESULT}) (local.get $n)))
  (func (export "_start") (local $c i32)
    (local.set $c (call $createChain (i64.const 134217728) (i64.const 134217728)
                                     (i64.const 134217728) (i64.const 134217728)))
    (call $startBlock (local.get $c) (i32.const 1700000001) (i64.const 0) (i32.const 0) (i32.const 0))
    (call $trace (call $pushTransaction (local.get $c) (i32.const {boot}) (i32.const {boot_len})))
    (call $finishBlock (local.get $c))
    (call $startBlock (local.get $c) (i32.const 1700000002) (i64.const 0) (i32.const 0) (i32.const 0))
{cuts}    (call $trace (call $pushTransaction (local.get $c) (i32.const {pushed}) (i32.const {pushed_len})))
    (call $finishBlock (local.get $c))
    (call $exit (i32.const 0))))
"#
    )
}

/// Runs the module in the tester, with a time limit of this test's own:
/// the trace of the boot, and of the transaction pushed after it.
fn traces(name: &str, text: &str) -> [TransactionTrace; 2] {
    let path = std::env::temp_dir().join(format!(
        "psitest-run-limit-{}-{name}.wat",
        std::process::id()
    ));
    std::fs::write(&path, text).unwrap();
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
        if start.elapsed() > Duration::from_secs(600) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&path);
            panic!("psitest-rs did not end in 600 s");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let (out, err) = (out.join().unwrap(), err.join().unwrap());
    let _ = std::fs::remove_file(&path);
    assert_eq!(status.code(), Some(0), "{err}");
    let mut at = 0;
    let traces = [(); 2].map(|_| {
        let len = u32::from_le_bytes(out[at..at + 4].try_into().unwrap()) as usize;
        at += 4 + len;
        psio::from_pssz(&out[at - len..at]).expect("a packed trace")
    });
    assert_eq!(at, out.len(), "the module wrote more than its traces");
    traces
}

/// A TEST CHAIN ENDS NO RUN AT A LIMIT A SERVICE ARMED, UNLESS ITS TEST
/// ASKED. Two runs under a limit of one millisecond, each of a loop of
/// 2^30 turns, end by themselves: the node's own transaction at the start
/// of the second block (or that block would not have started and the test
/// module would have ended there), and the transaction pushed after it.
/// The same where the test said no in so many words.
///
/// FAULT this fails from: a tester that cuts as a node that produces does.
/// Every test of every package then runs each of its transactions under
/// 200 ms of the clock, `transact`'s default.
#[test]
fn a_test_chain_ends_no_run_at_an_armed_limit_unless_its_test_asked() {
    for (name, cuts) in [("unasked", None), ("no", Some(0))] {
        let [boot, pushed] = traces(name, &module(cuts));
        assert_eq!(boot.error_text(), None, "{name}: the boot");
        assert_eq!(pushed.error_text(), None, "{name}");
    }
}

/// A TEST THAT ASKS HAS THE RUNS OF ITS CHAIN CUT, as a node that produces
/// cuts them: the same transaction, with the same limit and the same loop,
/// is ended with the node's words and cause.
///
/// FAULT this fails from: a tester that can no longer cut, so that no test
/// can show a cut.
#[test]
fn a_test_that_asks_has_the_runs_of_its_chain_cut() {
    let [boot, pushed] = traces("asked", &module(Some(1)));
    assert_eq!(boot.error_text(), None, "the boot");
    assert_eq!(
        (pushed.error_text().as_deref(), pushed.cause),
        (Some("transaction timed out"), Some(1))
    );
}
