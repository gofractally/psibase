//! `runAction` of the tester in the run mode `verify` (`psitest-chain/src/host.rs`):
//! a check's action run by itself. A test of a verify service runs it so,
//! and the C++ tester library runs each claim of a transaction it pushes
//! that way before it pushes.
//!
//! In that mode the action names code by its hash, and a run of such code
//! has the gas it was told and no other (doc/consensus/claims-build.md,
//! 4.4). There is a claim's action and no transaction, so no budget and no
//! pair: what a node's own pre-check of a claim has. The tester counts the
//! run as the node counts that one (`TransactionContext::count_pre_check`,
//! 4.5): it is given one more than the larger limit of the two pairs of
//! the chain's claim gas record. No other run mode is counted.
//!
//! And in the run mode `verifyTransaction`, which is the mode of the row
//! `x-run::verify` posts for a pushed transaction: no action is run there,
//! the action's data is the transaction, and the tester checks all its
//! claims under the budget it states, by the function the node's run
//! queue asks (`run_queue::check_pushed`; 4.5).
//!
//! The chain of each test is made by its test module from modules written
//! here as text, each test its own set: no package is needed.

#[path = "../../psinode-native/tests/common/index_services.rs"]
mod index_services;

use index_services::{account, escaped, requesting};
use psibase::claim_gas::{self, Pair, Record, DEFAULT_PAIR};
use psibase::{
    AccountNumber, Action, Claim, ClaimGasRow, CodeByHashRow, CodeRow, GenesisActionData,
    GenesisService, MethodNumber, RunMode, SignedTransaction, Tapos, Transaction, TransactionTrace,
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
/// `module`, by its hash, as a claim's code is asked.
fn asks(module: &[u8]) -> Action {
    psibase::action_by_hash(
        &CodeByHashRow::of_module(module, 0, 1).codeHash,
        MethodNumber::from("verifySys"),
        &[],
    )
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

/// The action that asks the account `name` for the same, as any service
/// is asked: what the other run modes take.
fn asks_account(name: &str) -> Action {
    Action {
        sender: AccountNumber::default(),
        service: account(name),
        method: MethodNumber::from("verifySys"),
        rawData: Vec::<u8>::new().into(),
    }
}

/// One thing a test module does after the boot.
enum Step {
    /// Writes the chain's claim gas record between two blocks, as a test
    /// does (`kvPut` of the row, then `commitState`: it is the head's
    /// state from here on).
    Writes(Record),
    /// `runAction` in this run mode, on the head's state or on the state a
    /// test reads; its trace is written.
    Runs(RunMode, bool, Action),
}

/// A record whose pairs have these limits, in this order: the one in
/// force, the one before it.
fn limits(current: u64, previous: u64) -> Step {
    let pair = |limit| Pair {
        limit,
        setup: DEFAULT_PAIR.setup,
    };
    Step::Writes(Record {
        current: pair(current),
        previous: pair(previous),
        change_block: 2,
    })
}

/// A test module: it makes a chain, boots it with `boot` in a block of
/// its own, takes each step and writes every trace to its standard
/// output, a size in four bytes and then as many bytes.
fn module(boot: &SignedTransaction, steps: &[Step]) -> String {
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
    let (key, key_len) = place(&psio::to_key(&psibase::claim_gas_key()));
    for step in steps {
        match step {
            Step::Writes(record) => {
                let (at, len) = place(&psio::to_pssz(&ClaimGasRow::of_record(record)));
                body += &format!(
                    "    (call $kvPut (local.get $c) (i32.const {}) (i32.const {key}) (i32.const {key_len}) (i32.const {at}) (i32.const {len}))\n    \
                     (call $commitState (local.get $c))\n",
                    ClaimGasRow::DB as u32
                );
            }
            Step::Runs(mode, head, action) => {
                let (at, len) = place(&psio::to_pssz(action));
                body += &format!(
                    "    (call $trace (call $runAction (local.get $c) (i32.const {}) (i32.const {}) (i32.const {at}) (i32.const {len})))\n",
                    mode.0,
                    u32::from(*head)
                );
            }
        }
    }
    format!(
        r#"(module
  (import "psibase" "createChain" (func $createChain (param i64 i64 i64 i64) (result i32)))
  (import "psibase" "startBlock" (func $startBlock (param i32 i32 i64 i32 i32)))
  (import "psibase" "finishBlock" (func $finishBlock (param i32)))
  (import "psibase" "pushTransaction" (func $pushTransaction (param i32 i32 i32) (result i32)))
  (import "psibase" "runAction" (func $runAction (param i32 i32 i32 i32 i32) (result i32)))
  (import "psibase" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32)))
  (import "psibase" "commitState" (func $commitState (param i32)))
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
    let mut child = Command::new(env!("CARGO_BIN_EXE_psitestr"))
        .arg(&path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove("PSITEST_TIMEOUT")
        .env_remove("PSITEST_DEBUG_MODULE")
        .spawn()
        .expect("psitestr starts");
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
            panic!("psitestr did not end in 300 s");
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
/// Uncounted, a run of code named by its hash has no gas: every one of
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
        Step::Runs(RunMode::VERIFY, true, asks(&accepts)),
        Step::Runs(RunMode::VERIFY, false, asks(&accepts)),
        Step::Runs(RunMode::VERIFY, true, asks(&nothing)),
        Step::Runs(RunMode::VERIFY, true, asks(&never)),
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

/// NO OTHER RUN MODE IS COUNTED. The chain's record gives a counted run
/// one unit (both limits 0), which no run has left: asked by its hash in
/// the mode `verify`, a checker that accepts is a run over what it was
/// given. Asked by its account in each other mode the host function
/// takes, the same code under the same record runs to its end and is
/// answered, on the head's state and on the state a test reads.
///
/// THE FAULT THIS CATCHES: a tester that counts every run it makes, or
/// that tells the mode by anything but "code by its hash" (each of the six
/// other runs would end as the first two do). SEEN FAILING BY THAT FAULT,
/// planted in the host's `runAction` (`let counted = true`): the first
/// of the six, in mode 1 on the head, was answered "a run is over the
/// budget", and the test stops there.
#[test]
fn a_run_in_any_other_mode_is_not_counted() {
    let accepts = checker(ACCEPTS);
    let boot = genesis(&[("accepts", &accepts)]);
    let others = [RunMode::SPECULATIVE, RunMode::RPC, RunMode::CALLBACK];
    let mut steps = vec![
        limits(0, 0),
        Step::Runs(RunMode::VERIFY, true, asks(&accepts)),
        Step::Runs(RunMode::VERIFY, false, asks(&accepts)),
    ];
    for mode in others {
        for head in [true, false] {
            steps.push(Step::Runs(mode, head, asks_account("accepts")));
        }
    }
    let traces = traces("modes", &module(&boot, &steps), 1 + 2 + 2 * others.len());
    assert_eq!(traces[0].error_text(), None, "the boot");
    for trace in &traces[1..3] {
        assert_eq!(
            trace.error_text().as_deref(),
            Some("a run is over the budget")
        );
    }
    for (at, trace) in traces[3..].iter().enumerate() {
        let place = format!("mode {}, run {}", others[at / 2].0, at % 2);
        assert_eq!(trace.error_text(), None, "{place}");
        assert_eq!(trace.action_traces[0].raw_retval, [1], "{place}");
    }
}

/// A COUNTED RUN IS GIVEN ONE MORE THAN THE LARGER LIMIT OF THE RECORD'S
/// TWO PAIRS (`TransactionContext::count_pre_check`): whichever of the
/// two is the pair in force, and to the unit.
///
/// To the unit, with the smallest run there is: a checker whose `called`
/// is empty counts 1 (a function entered; nothing else is executed, and
/// the node draws nothing for a code or a page here). Given 1 it has
/// nothing left, which is a run over what it was given; given 2 it has 1
/// left, and is refused for what it is: it answered nothing. So the
/// larger limit 0 refuses it as over, and the larger limit 1 does not,
/// whether 1 is the current pair's or the previous pair's.
///
/// And with a run that accepts, between two limits far apart (10 units
/// and 1,048,576; it counts some 500, mostly its one call of the node):
/// it is answered under either order, and is over where both are 10.
///
/// THE FAULT THIS CATCHES: the limit taken from the current pair alone,
/// or the previous one alone, or the smaller (one order, or both, ends
/// over); nothing added to the limit (the run that counts 1 is over under
/// a limit of 1); two added (it is not over under a limit of 0).
#[test]
fn a_counted_run_is_given_one_more_than_the_larger_limit_of_the_two_pairs() {
    const OVER: Option<&str> = Some("a run is over the budget");
    const NO_ANSWER: Option<&str> = Some("the claim's code did not accept the proof");
    const FAR: u64 = 1 << 20;
    let (accepts, nothing) = (checker(ACCEPTS), checker(ANSWERS_NOTHING));
    let boot = genesis(&[("accepts", &accepts), ("nothing", &nothing)]);
    let cases = [
        (0, 0, &nothing, OVER),
        (1, 0, &nothing, NO_ANSWER),
        (0, 1, &nothing, NO_ANSWER),
        (1, 1, &nothing, NO_ANSWER),
        (10, 10, &accepts, OVER),
        (FAR, 10, &accepts, None),
        (10, FAR, &accepts, None),
    ];
    let steps: Vec<Step> = cases
        .iter()
        .flat_map(|(current, previous, code, _)| {
            [
                limits(*current, *previous),
                Step::Runs(RunMode::VERIFY, true, asks(code)),
            ]
        })
        .collect();
    let traces = traces("limits", &module(&boot, &steps), 1 + cases.len());
    assert_eq!(traces[0].error_text(), None, "the boot");
    for ((current, previous, _, outcome), trace) in cases.iter().zip(&traces[1..]) {
        assert_eq!(
            trace.error_text().as_deref(),
            *outcome,
            "limits {current} (in force) and {previous} (before it)"
        );
    }
    assert_eq!(traces[6].action_traces[0].raw_retval, [1]);
    assert_eq!(traces[7].action_traces[0].raw_retval, [1]);
}

/// The action of a row in the mode `verifyTransaction`: its data is a
/// pushed transaction that states `budget` and has a claim for each of
/// `checkers` (the code the chain's first block stored for the module, by
/// its hash), each with an empty proof. It names the chain's first block
/// (slot 128), which the head's state holds.
fn holds_pushed(budget: u16, checkers: &[&[u8]]) -> Action {
    let pushed = SignedTransaction {
        transaction: psio::pssz::Nested::new(&Transaction {
            tapos: Tapos {
                refBlockIndex: 0x80,
                claimBudget: budget,
                ..Default::default()
            },
            actions: Vec::new(),
            claims: checkers
                .iter()
                .map(|module| Claim {
                    verifier: CodeByHashRow::of_module(module, 0, 1).codeHash,
                    rawData: Vec::<u8>::new().into(),
                })
                .collect(),
        })
        .unwrap(),
        proofs: vec![Vec::new(); checkers.len()],
        subjectiveData: None,
    };
    Action {
        rawData: psio::to_pssz(&pushed).into(),
        ..Default::default()
    }
}

/// THE ROW OF A PUSHED TRANSACTION'S CHECK IS RUN AS THE NODE RUNS IT: all
/// the claims, under the budget the transaction states (4.5). A test's
/// chain runs the rows its services post by `runAction` in the row's mode
/// (`TestChain::runQueueItem` of the tester library), so this is the
/// pre-check every pushed transaction of a test gets.
///
/// * Two claims within the budget: both run, both answered.
/// * Two claims under a budget that pays the setup of one: refused in the
///   budget rule's words, and no code of a claim is run (the trace has no
///   action of one).
/// * A claim whose code never ends, first: it is given what the budget
///   leaves and no more, is over it, and the claim after it is not run.
/// * The same claim second: the runs together are over the budget.
///
/// THE FAULTS THIS CATCHES: a tester that does not know the mode (each of
/// the four answers `Unknown RunMode`, and no test that pushes a
/// transaction with a claim gets past its pre-check); one that runs the
/// row's action, which names nobody; and one that runs each claim by
/// itself (the second case runs both and is answered; the third ends as
/// a run over the chain's limit and not over what the budget leaves).
#[test]
fn the_row_of_a_transactions_check_is_run_under_the_budget_it_states() {
    const UNDER_SETUP: Option<&str> = Some("the budget is under the setup of its claims");
    const OVER: Option<&str> = Some("a run is over the budget");
    const TOGETHER: Option<&str> = Some("the runs together are over the budget");
    let (accepts, never) = (checker(ACCEPTS), checker(NEVER_ENDS));
    let boot = genesis(&[("accepts", &accepts), ("never", &never)]);
    // (each claim's run is paid a need of 1,000,000 beyond its setup; a
    // run of `accepts` uses its page, 250,000, and a few hundred more)
    let for_two = claim_gas::budget(DEFAULT_PAIR, &[1_000_000; 2]).unwrap();
    let for_one = claim_gas::budget(DEFAULT_PAIR, &[0]).unwrap();
    let stated = claim_gas::gas(DEFAULT_PAIR.limit, for_one);
    assert!(stated >= DEFAULT_PAIR.setup && stated < 2 * DEFAULT_PAIR.setup);
    let check = RunMode::VERIFY_TRANSACTION;
    let runs = [
        Step::Runs(check, true, holds_pushed(for_two, &[&accepts, &accepts])),
        Step::Runs(check, true, holds_pushed(for_one, &[&accepts, &accepts])),
        Step::Runs(check, true, holds_pushed(for_two, &[&never, &accepts])),
        Step::Runs(check, true, holds_pushed(for_two, &[&accepts, &never])),
    ];
    let traces = traces("check", &module(&boot, &runs), 1 + runs.len());
    assert_eq!(traces[0].error_text(), None, "the boot");
    // What each check ended with, and the actions of claims' code in its
    // trace (an action that was run names its code: 32 bytes and more)
    let ran = |trace: &TransactionTrace| {
        trace
            .action_traces
            .iter()
            .filter(|action| action.action.rawData.len() >= 32)
            .count()
    };
    let ended: Vec<(Option<String>, usize)> = traces[1..]
        .iter()
        .map(|trace| (trace.error_text(), ran(trace)))
        .collect();
    let expected = [(None, 2), (UNDER_SETUP, 0), (OVER, 1), (TOGETHER, 2)]
        .map(|(error, ran)| (error.map(str::to_string), ran));
    assert_eq!(ended, expected);
    for answered in &traces[1].action_traces {
        assert_eq!(answered.raw_retval, [1]);
    }
}
