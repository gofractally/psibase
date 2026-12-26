//! `runAction` of the tester in the run mode `verify` (`psitest/src/host.rs`):
//! a check's action run by itself. A test of a verify service runs it so,
//! and the C++ tester library runs each claim of a transaction it pushes
//! that way before it pushes.
//!
//! In that mode the action names code by its id, and a run of such code
//! has the gas it was told and no other (doc/consensus/claims-build.md,
//! 4.4). There is a claim's action and no transaction, so no budget and no
//! pair: what a node's own pre-check of a claim has. The tester counts the
//! run as the node counts that one (`TransactionContext::count_pre_check`,
//! 4.5).
//!
//! The chain is made by the test module from three modules written here as
//! text: no package is needed.

#[path = "../../psinode-native/tests/common/index_services.rs"]
mod index_services;

use index_services::{account, escaped, requesting};
use psibase::{
    AccountNumber, Action, CodeByHashRow, CodeRow, GenesisActionData, GenesisService, MethodNumber,
    RunMode, SignedTransaction, Transaction, TransactionTrace,
};
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Where the test module reads a result to, and where its data begins.
const RESULT: usize = 1 << 20;
const DATA: usize = 2 << 20;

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
/// A checker that ends and returns nothing.
const ANSWERS_NOTHING: &str = "";
/// A checker that never ends.
const NEVER_ENDS: &str = "(loop $again (br $again))";

/// The action that asks the code the chain's first block stored for
/// `module`, by its id, as a claim's code is asked.
fn asks(module: &[u8]) -> Action {
    let id = psibase::code_id(&CodeByHashRow::of_module(module, 0, 1).codeHash);
    Action {
        sender: AccountNumber::default(),
        service: AccountNumber::new(u64::from_le_bytes(id)),
        method: MethodNumber::from("verifySys"),
        rawData: Vec::<u8>::new().into(),
    }
}

/// The transaction that boots a chain with a `transact` that does nothing
/// and these modules, each the code of an account.
fn genesis(modules: &[(&str, &[u8])]) -> SignedTransaction {
    let mut services = vec![GenesisService::of_module(
        psibase::TRANSACTION_SERVICE,
        CodeRow::IS_PRIVILEGED,
        1,
        &requesting(&[], None),
    )];
    services.extend(
        modules
            .iter()
            .map(|(name, module)| GenesisService::of_module(account(name), 0, 1, module)),
    );
    let data = GenesisActionData {
        memo: String::new(),
        services,
        debug: None,
    };
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                rawData: psio::to_pssz(&data).into(),
                ..Default::default()
            }],
            claims: Vec::new(),
        })
        .unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    }
}

/// A test module: it makes a chain, boots it with `boot` in a block of
/// its own, runs each action by `runAction` and writes every trace to its
/// standard output, a size in four bytes and then as many bytes.
fn module(boot: &SignedTransaction, runs: &[(RunMode, bool, Action)]) -> String {
    let mut data = String::new();
    let mut next = DATA;
    let mut place = |bytes: &[u8]| {
        let (text, len) = escaped(bytes);
        let at = next;
        data += &format!("  (data (i32.const {at}) \"{text}\")\n");
        next += len + 8;
        (at, len)
    };
    let (at, len) = place(&psio::to_pssz(boot));
    let mut body = format!(
        "    (call $startBlock (local.get $c) (i32.const 1700000001) (i64.const 0) (i32.const 0) (i32.const 0))\n    \
         (call $trace (call $pushTransaction (local.get $c) (i32.const {at}) (i32.const {len})))\n    \
         (call $finishBlock (local.get $c))\n"
    );
    for (mode, head, action) in runs {
        let (at, len) = place(&psio::to_pssz(action));
        body += &format!(
            "    (call $trace (call $runAction (local.get $c) (i32.const {}) (i32.const {}) (i32.const {at}) (i32.const {len})))\n",
            mode.0,
            u32::from(*head)
        );
    }
    format!(
        r#"(module
  (import "psibase" "createChain" (func $createChain (param i64 i64 i64 i64) (result i32)))
  (import "psibase" "startBlock" (func $startBlock (param i32 i32 i64 i32 i32)))
  (import "psibase" "finishBlock" (func $finishBlock (param i32)))
  (import "psibase" "pushTransaction" (func $pushTransaction (param i32 i32 i32) (result i32)))
  (import "psibase" "runAction" (func $runAction (param i32 i32 i32 i32 i32) (result i32)))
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
{body}    (call $exit (i32.const 0))))
"#
    )
}

/// Runs the module in the tester, with a time limit of this test's own:
/// the trace of the boot, then of each run.
fn traces(name: &str, text: &str, count: usize) -> Vec<TransactionTrace> {
    let path = std::env::temp_dir().join(format!(
        "psitest-run-action-{}-{name}.wat",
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
    let traces: Vec<TransactionTrace> = (0..count)
        .map(|_| {
            let len = u32::from_le_bytes(out[at..at + 4].try_into().unwrap()) as usize;
            at += 4 + len;
            psio::from_pssz(&out[at - len..at]).expect("a packed trace")
        })
        .collect();
    assert_eq!(at, out.len(), "the module wrote more than its traces");
    traces
}

/// A CHECK'S ACTION RUN BY ITSELF IS COUNTED. A checker that accepts is
/// answered, on the head's state and on the state a test reads; one that
/// answers nothing is refused with the node's text for that; one that
/// never ends is ended, as a run over what it was given.
///
/// Uncounted, a run of code named by its id has no gas: every one of
/// these ended at its first operator with the engine's text for that.
#[test]
fn a_check_run_by_itself_is_counted_as_a_nodes_own_pre_check_is() {
    let (accepts, nothing, never) = (
        checker(ACCEPTS),
        checker(ANSWERS_NOTHING),
        checker(NEVER_ENDS),
    );
    let boot = genesis(&[
        ("accepts", &accepts),
        ("nothing", &nothing),
        ("never", &never),
    ]);
    let runs = [
        (RunMode::VERIFY, true, asks(&accepts)),
        (RunMode::VERIFY, false, asks(&accepts)),
        (RunMode::VERIFY, true, asks(&nothing)),
        (RunMode::VERIFY, true, asks(&never)),
    ];
    let traces = traces("verify", &module(&boot, &runs), 1 + runs.len());
    assert_eq!(traces[0].error_text(), None, "the boot");
    for (place, trace) in [("the head", &traces[1]), ("the state read", &traces[2])] {
        assert_eq!(trace.error_text(), None, "{place}");
        assert_eq!(trace.action_traces[0].raw_retval, [1], "{place}");
    }
    assert_eq!(
        traces[3].error_text().as_deref(),
        Some("the claim's code did not accept the proof")
    );
    assert_eq!(
        traces[4].error_text().as_deref(),
        Some("a run is over the budget")
    );
}
