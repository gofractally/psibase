//! THE REUSE OF A CALLING CHECKER'S PRE-CHECK (gofractally/psibase#3275):
//! the tests of what can be read only through the DOORS OF THE MEMORY,
//! `psinode_native::claim_memory`: the three counts (`counts`,
//! `counts_summed`), how much is remembered (`holds`) and its two bounds
//! (`MAX_RUNS`, `MAX_BYTES`), and `remember` for a run with the codes it
//! called. The tests that need none of them are `nested_check_reuse.rs`.
//!
//! THE DOORS ARE THERE AND THE NODE DOES NOT GO THROUGH THEM YET: it
//! still remembers in `block_context`, runs that called nothing only, and
//! counts nothing here. So both tests fail today on what the node does,
//! at their first question of it: no run is counted, and the pre-check of
//! a calling checker is not remembered. (`forget_claim_runs` is the door
//! of the node the other file empties the memory by: a node has ONE
//! memory, and that door empties it.)

mod common;
mod nested_reuse;

use nested_reuse::*;
use psibase::claim_gas::Run;
use psinode_native::block_context::{claim_work, forget_claim_runs};
use psinode_native::claim_memory::{
    counts, counts_summed, holds, remember, Called, Counts, Holds, MAX_BYTES, MAX_RUNS, MOST_CALLED,
};

/// What was counted since `before`.
fn since(before: Counts, now: Counts) -> Counts {
    Counts {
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
/// FAILS TODAY: the node counts nothing here, so the first sum is
/// nothing where the one run on a worker is asked.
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
    let (here, all, work) = (counts(), counts_summed(), claim_work());
    let counted = |on_workers, at_blocks, taken| Counts {
        on_workers,
        at_blocks,
        taken,
    };

    // THROUGH TWO CALLED CODES: one run on a worker, none at the block
    let (calling_token, ended) = pair.pre_check(&calling);
    assert_eq!(ended, None);
    assert_eq!(counts(), here, "a worker's run is the worker's");
    assert_eq!(since(all, counts_summed()), counted(1, 0, 0));
    let with = pair.with.check_at(&head, &calling, &[calling_token]);
    assert!(with.result.is_ok(), "{:?}", with.result);
    assert_eq!(with.runs, 0);
    assert_eq!(since(here, counts()), counted(0, 0, 1));
    assert_eq!(since(all, counts_summed()), counted(1, 0, 1));

    // One that calls nothing, and one whose pre-check did not accept
    let (direct_token, ended) = pair.pre_check(&calls_nothing);
    assert_eq!(ended, None);
    let (refused_token, ended) = pair.pre_check(&refused);
    assert_eq!(ended.as_deref(), Some(NOT_ACCEPTED));
    assert_eq!(since(here, counts()), counted(0, 0, 1));
    assert_eq!(since(all, counts_summed()), counted(3, 0, 1));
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
    assert_eq!(since(here, counts()), counted(0, 1, 2));

    // The same claims, checked by the node that holds nothing
    let without = pair.without.head();
    for trx in [&calling, &calls_nothing] {
        assert_eq!(pair.without.check_at(&without, trx, &[]).runs, 1);
    }
    assert_eq!(since(here, counts()), counted(0, 3, 2));
    assert_eq!(claim_work().runs - work.runs, 3, "one count, read two ways");
    assert_eq!(since(all, counts_summed()), counted(3, 3, 2));
}

/// (g) WHAT IS REMEMBERED IS BOUNDED IN BYTES AS WELL AS IN COUNT. A run
/// that called other code is remembered with the codes it called, each
/// as its id and the hash the id named, so runs are not all of one size.
/// A check may enter 64 codes at the most
/// (`WasmConfigRow::MAX_EXECUTION_MEMORIES`), the claim's own and 63 it
/// calls: the memory is filled with runs of that size. At no moment does
/// it hold more runs than its bound in count or more bytes than its bound
/// in bytes; each run it takes in is counted with its token and its
/// called codes at the least; it STARTS OVER by the bound in bytes, before
/// the bound in count is reached; and the claim whose remembered run was
/// taken with no run before that is, after it, simply run again, with the
/// same left as on the node that holds nothing.
///
/// FAILS TODAY: the node does not remember the pre-check of a calling
/// checker here, so nothing is held where its one run is asked.
///
/// WOULD FAIL IF the bytes counted left out the called codes (the count of
/// runs would be the only bound, and it allows 65,536 runs of 63 codes
/// each); if the bound in bytes were set at or over what that many of the
/// largest runs come to (it would then bound nothing); or if starting
/// over kept the dropped run's token good for a verdict.
#[test]
fn what_is_remembered_is_bounded_in_bytes_as_well_as_in_count() {
    const CALLED: usize = MOST_CALLED;
    const AT_LEAST: usize = 32 + 40 * CALLED;
    let _one = one_at_a_time();
    let mut pair = Pair::new("nested-bytes", Path::Produced);
    forget_claim_runs();
    assert_eq!(holds(), Holds { runs: 0, bytes: 0 });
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
    let mut held = holds();
    assert_eq!(held.runs, 1);
    assert!(
        held.bytes >= 32 + 40,
        "its token and the one code it called"
    );
    let [with, without] = pair.checks(&trx, token);
    assert_eq!((with.runs, without.runs), (0, 1));
    assert_eq!(with.result, without.result);

    // THE LARGEST RUNS, more of them than the bound in count
    let called: Vec<Called> = (1..=CALLED as u64)
        .map(|n| (n.to_le_bytes(), [n as u8; 32]))
        .collect();
    let mut started_over = None;
    for n in 0..=MAX_RUNS {
        remember(&no_runs_token(n as u64), Run::default(), Some(&called));
        let now = holds();
        assert!(now.runs <= MAX_RUNS, "{now:?} after {n}");
        assert!(now.bytes <= MAX_BYTES, "{now:?} after {n}");
        if now.runs <= held.runs {
            started_over = Some(n);
            break;
        }
        assert!(
            now.bytes >= held.bytes + AT_LEAST,
            "{now:?} after {held:?}: a run is counted with its token and its called codes"
        );
        held = now;
    }
    let at = started_over.expect("more than the memory holds makes it start over");
    assert!(
        at + 1 < MAX_RUNS,
        "it started over after {at} of the largest runs: by the bound in bytes, \
         before the bound in count ({MAX_RUNS})"
    );

    // WHAT WAS DROPPED IS RUN AGAIN
    let [with, without] = pair.checks(&trx, token);
    assert!(without.result.is_ok(), "{:?}", without.result);
    assert_eq!(with, without, "run once by each, with the same left");
    assert_eq!(with.runs, 1);
}
