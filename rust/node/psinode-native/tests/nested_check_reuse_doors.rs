//! THE REUSE OF A CALLING CHECKER'S PRE-CHECK (gofractally/psibase#3275):
//! the tests of what can be read only through DOORS THAT DO NOT EXIST YET.
//! The tests that need no new door are `nested_check_reuse.rs`.
//!
//! THIS FILE DOES NOT COMPILE UNTIL THE DOORS ARE THERE. It is a file of
//! its own so that the other compiles and runs today. The doors, all in
//! `psinode_native::block_context`, beside `ClaimWork`:
//!
//! ```text
//! /// Runs of claims' code, counted where they are made. Each thread
//! /// counts its own, with no shared counter on the path of a run.
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
//! pub struct ClaimRunCounts {
//!     /// Runs made as pre-checks (a posted verify run).
//!     pub on_workers: u64,
//!     /// Runs made where a transaction's proofs are checked for a block.
//!     pub at_blocks: u64,
//!     /// Remembered runs taken there in place of a run.
//!     pub taken: u64,
//! }
//! /// Of this thread, since it began.
//! pub fn claim_run_counts() -> ClaimRunCounts;
//! /// Of every thread of the process, also of one that has ended.
//! pub fn claim_run_counts_summed() -> ClaimRunCounts;
//!
//! /// The bounds of what is remembered (the first exists, and is private).
//! pub const CLAIM_RUNS_MAX: usize;
//! pub const CLAIM_RUNS_MAX_BYTES: usize;
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
//! pub struct ClaimRunsHeld {
//!     pub runs: usize,
//!     /// At the least a token (32) and each called id (8) of every run.
//!     pub bytes: usize,
//! }
//! pub fn claim_runs_held() -> ClaimRunsHeld;
//! /// Remembers the run of a pre-check that accepted and called these.
//! /// (`remember_claim_run`, for a run that called nothing, stays as it
//! /// is: the other file fills the memory through it.)
//! pub fn remember_calling_claim_run(token: &Checksum256, run: Run, called: &[CodeId]);
//! ```

mod common;
mod nested_reuse;

use nested_reuse::*;
use psibase::claim_gas::Run;
use psinode_native::block_context::{
    claim_run_counts, claim_run_counts_summed, claim_runs_held, claim_work, forget_claim_runs,
    remember_calling_claim_run, ClaimRunCounts, ClaimRunsHeld, CLAIM_RUNS_MAX,
    CLAIM_RUNS_MAX_BYTES,
};

/// What was counted since `before`.
fn since(before: ClaimRunCounts, now: ClaimRunCounts) -> ClaimRunCounts {
    ClaimRunCounts {
        on_workers: now.on_workers - before.on_workers,
        at_blocks: now.at_blocks - before.at_blocks,
        taken: now.taken - before.taken,
    }
}

/// THE THREE COUNTS: runs of a claim's code made as pre-checks, runs made
/// where a transaction is checked for a block, and remembered runs taken
/// there in place of a run. Each is the thread's own, and a reader has
/// the sum over every thread.
///
/// A check through two called codes first, by itself: ONE run, on a
/// worker's thread, and none at the block, where its remembered run is
/// taken. Then a checker that calls nothing (taken), and one whose
/// pre-check did not accept (remembered nowhere: run at the block). And
/// the same claims checked with no token: a run each.
///
/// Does not compile today (the doors).
///
/// WOULD FAIL IF a count were kept in one place for all threads and
/// handed out as this thread's (the pre-checks, made on other threads,
/// would show here); if the sum forgot a thread that ended; if a run that
/// was taken from memory were counted as a run at the block as well; or
/// if the count of runs at blocks parted from `claim_work().runs`, which
/// is the same count.
#[test]
fn the_three_counts_of_claim_runs_are_each_threads_own_and_summed_for_a_reader() {
    let _one = one_at_a_time();
    let mut pair = Pair::new("nested-counts", Path::Produced);
    let direct = row_of(&checker(1, ACCEPT));
    let leaf = row_of(&checker(2, ACCEPT));
    let mid = row_of(&calls(3, id_of(&leaf)));
    let top = row_of(&calls(4, id_of(&mid)));
    let says_no = row_of(&checker(5, REFUSE));
    pair.block([&direct, &leaf, &mid, &top, &says_no].map(stores).to_vec());
    let claim = |row: &psibase::CodeByHashRow| {
        claims_trx(
            pair.slot(),
            ample(),
            &[(id_of(row), b"a proof".to_vec())],
            None,
        )
    };
    let (calling, calls_nothing, refused) = (claim(&top), claim(&direct), claim(&says_no));
    let head = pair.with.head();
    let (here, all, work) = (claim_run_counts(), claim_run_counts_summed(), claim_work());
    let counted = |on_workers, at_blocks, taken| ClaimRunCounts {
        on_workers,
        at_blocks,
        taken,
    };

    // THROUGH TWO CALLED CODES: one run on a worker, none at the block
    let (calling_token, ended) = pair.pre_check(&calling);
    assert_eq!(ended, None);
    assert_eq!(claim_run_counts(), here, "a worker's run is the worker's");
    assert_eq!(since(all, claim_run_counts_summed()), counted(1, 0, 0));
    let with = pair.with.check_at(&head, &calling, &[calling_token]);
    assert!(with.result.is_ok(), "{:?}", with.result);
    assert_eq!(with.runs, 0);
    assert_eq!(since(here, claim_run_counts()), counted(0, 0, 1));
    assert_eq!(since(all, claim_run_counts_summed()), counted(1, 0, 1));

    // One that calls nothing, and one whose pre-check did not accept
    let (direct_token, ended) = pair.pre_check(&calls_nothing);
    assert_eq!(ended, None);
    let (refused_token, ended) = pair.pre_check(&refused);
    assert_eq!(ended.as_deref(), Some(NOT_ACCEPTED));
    assert_eq!(since(here, claim_run_counts()), counted(0, 0, 1));
    assert_eq!(since(all, claim_run_counts_summed()), counted(3, 0, 1));
    assert_eq!(
        pair.with
            .check_at(&head, &calls_nothing, &[direct_token])
            .runs,
        0
    );
    assert_eq!(
        pair.with.check_at(&head, &refused, &[refused_token]),
        Checked {
            result: Err(NOT_ACCEPTED.to_string()),
            runs: 1
        }
    );
    assert_eq!(since(here, claim_run_counts()), counted(0, 1, 2));

    // The same claims, checked by the node that holds nothing
    let without = pair.without.head();
    for trx in [&calling, &calls_nothing] {
        assert_eq!(pair.without.check_at(&without, trx, &[]).runs, 1);
    }
    assert_eq!(since(here, claim_run_counts()), counted(0, 3, 2));
    assert_eq!(claim_work().runs - work.runs, 3, "one count, read two ways");
    assert_eq!(since(all, claim_run_counts_summed()), counted(3, 3, 2));
}

/// (g) WHAT IS REMEMBERED IS BOUNDED IN BYTES AS WELL AS IN COUNT. A run
/// that called other code is remembered with the ids it called, so runs
/// are not all of one size. A check may enter 64 codes at the most
/// (`ConfigRow::SERVICES_PER_TRANSACTION_CEILING`), the claim's own and 63
/// it calls: the memory is filled with runs of that size. At no moment
/// does it hold more runs than its bound in count or more bytes than its
/// bound in bytes; each run it takes in is counted with its token and its
/// called ids at the least; it STARTS OVER by the bound in bytes, before
/// the bound in count is reached; and the claim whose remembered run was
/// taken with no run before that is, after it, simply run again, with the
/// same left as on the node that holds nothing.
///
/// Does not compile today (the doors).
///
/// WOULD FAIL IF the bytes counted left out the called ids (the count of
/// runs would be the only bound, and it allows 65,536 runs of 63 ids
/// each); if the bound in bytes were set at or over what that many of the
/// largest runs come to (it would then bound nothing); or if starting
/// over kept the dropped run's token good for a verdict.
#[test]
fn what_is_remembered_is_bounded_in_bytes_as_well_as_in_count() {
    const CALLED: usize = 63;
    const AT_LEAST: usize = 32 + 8 * CALLED;
    let _one = one_at_a_time();
    let mut pair = Pair::new("nested-bytes", Path::Produced);
    forget_claim_runs();
    assert_eq!(claim_runs_held(), ClaimRunsHeld { runs: 0, bytes: 0 });
    let leaf = row_of(&checker(1, ACCEPT));
    let top = row_of(&calls(2, id_of(&leaf)));
    pair.block(vec![stores(&leaf), stores(&top)]);
    let trx = claims_trx(
        pair.slot(),
        ample(),
        &[(id_of(&top), b"a proof".to_vec())],
        None,
    );
    let (token, ended) = pair.pre_check(&trx);
    assert_eq!(ended, None);
    let mut held = claim_runs_held();
    assert_eq!(held.runs, 1);
    assert!(held.bytes >= 32 + 8, "its token and the one id it called");
    let [with, without] = pair.checks(&trx, token);
    assert_eq!((with.runs, without.runs), (0, 1));
    assert_eq!(with.result, without.result);

    // THE LARGEST RUNS, more of them than the bound in count
    let called: Vec<psibase::CodeId> = (1..=CALLED as u64).map(u64::to_le_bytes).collect();
    let mut started_over = None;
    for n in 0..=CLAIM_RUNS_MAX {
        remember_calling_claim_run(&no_runs_token(n as u64), Run::default(), &called);
        let now = claim_runs_held();
        assert!(now.runs <= CLAIM_RUNS_MAX, "{now:?} after {n}");
        assert!(now.bytes <= CLAIM_RUNS_MAX_BYTES, "{now:?} after {n}");
        if now.runs <= held.runs {
            started_over = Some(n);
            break;
        }
        assert!(
            now.bytes >= held.bytes + AT_LEAST,
            "{now:?} after {held:?}: a run is counted with its token and its called ids"
        );
        held = now;
    }
    let at = started_over.expect("more than the memory holds makes it start over");
    assert!(
        at + 1 < CLAIM_RUNS_MAX,
        "it started over after {at} of the largest runs: by the bound in bytes, \
         before the bound in count ({CLAIM_RUNS_MAX})"
    );

    // WHAT WAS DROPPED IS RUN AGAIN
    let [with, without] = pair.checks(&trx, token);
    assert!(without.result.is_ok(), "{:?}", without.result);
    assert_eq!(with, without, "run once by each, with the same left");
    assert_eq!(with.runs, 1);
}
