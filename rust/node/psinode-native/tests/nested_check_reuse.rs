//! A NODE'S OWN PRE-CHECK OF A CLAIM WHOSE CODE CALLS OTHER CODE, TAKEN IN
//! PLACE OF A SECOND RUN (gofractally/psibase#3275;
//! doc/consensus/claims-build.md, 3.2 and 4.5).
//!
//! WHAT THE NODE DOES. A pre-check that accepted is remembered, whether
//! the claim's code called other code or called nothing. The token of an
//! accepted run that made a call commits to the codes the run called, each
//! as its id and the hash it was loaded with, and to the chain's limit of
//! calls open one inside another, beside the claim's code and the chain's
//! limits for proofs; the process remembers those codes with the run
//! (`psinode_native::claim_memory`); and the check for a block looks each
//! id up on the block's own state, makes the token again from what it
//! finds there, and takes the remembered run only where that is the token
//! it was handed. Anything else (a called code the chain no longer holds,
//! other code under the id, another limit, a node started again, a run the
//! memory dropped) and the claim is RUN. Nothing is ever accepted or
//! refused from memory against the state. The token of a run that made no
//! call is the bytes it always was.
//!
//! It is the node's own matter, so the one thing every test here asks is
//! that TWO NODES ON THE SAME BLOCKS, one that made the pre-check and is
//! handed its token and one that holds nothing, say the same of every
//! block in the same words (`nested_reuse::Pair`). Where the remembered
//! run is to be taken, they are also asked how many runs each made.
//!
//! The tests (a) to (k) were written before the thing was built. Above
//! each test: THE ONE CHANGE TO THE CODE THAT WOULD MAKE IT FAIL. Three
//! failed until it was built, the node with the token running the claim
//! again: (e), (f), and the test of what a pre-check remembers of a run.
//! The others hold what must not change, and passed before as after.
//!
//! The three counts and the bound in bytes of what is remembered are read
//! through the doors of the memory: their tests are
//! `nested_check_reuse_doors.rs`.

mod common;
mod nested_reuse;

use nested_reuse::*;
use psibase::claim_gas::{self, Run, DEFAULT_PAIR};
use psibase::{AccountNumber, Action, CodeByHashRow};
use psinode_native::block_context::{claim_work, forget_claim_runs, remember_claim_run};
use psinode_native::claim_memory::{self, Called, Remembered};

/// (a) THE LIMIT OF CALLS OPEN ONE INSIDE ANOTHER CHANGED BETWEEN THE
/// PRE-CHECK AND THE BLOCK. A check that goes nine calls deep is accepted
/// by the pre-check under the limit a chain starts with (14); a block then
/// sets the limit to 8; in the next block both nodes refuse the claim, in
/// the node's words for the ninth call. In two shapes: ten codes of which
/// each calls the next, and ONE code that calls its own id nine deep. The
/// second calls no OTHER code: its run draws the setup of none
/// (`Run::called` is 0), and all the same it hangs on the limit.
///
/// WOULD FAIL IF the limit of the state the run read were left out of what
/// the token commits to; and, by its second shape, if "this run called
/// nothing, its token keeps the bytes it always had" were decided by
/// `Run::called == 0` in place of whether the run made a call at all: the
/// node with the token would take the remembered run and accept what the
/// other refuses.
fn the_depth_limit_changed(path: Path) {
    let _one = one_at_a_time();
    for own_id in [false, true] {
        let name = format!(
            "nested-depth-{}-{path:?}",
            if own_id { "own" } else { "ten" }
        );
        let mut pair = Pair::new(&name, path);
        let top = if own_id {
            let row = row_of(&calls_itself(1, 9));
            pair.block(vec![stores(&row)]);
            id_of(&row)
        } else {
            // The last accepts; each of the nine before it answers what
            // the next answered.
            let mut rows = vec![row_of(&checker(1, ACCEPT))];
            for mark in 2..=10 {
                let callee = id_of(rows.last().expect("the code before"));
                rows.push(row_of(&relays(mark, callee)));
            }
            pair.block(rows.iter().map(stores).collect());
            id_of(rows.last().expect("ten codes"))
        };
        let trx = claims_trx(pair.slot(), ample(), &[(top, b"a proof".to_vec())], None);
        let (token, ended) = pair.pre_check(&trx);
        assert_eq!(ended, None, "{name}: nine calls open are within 14");
        pair.block(vec![sets_depth(8)]);
        let [with, without] = pair.claim(&trx, token);
        let refused = Err(DEPTH_8.to_string());
        assert_eq!(
            (&with.checked, &without.checked),
            (&refused, &refused),
            "{name}"
        );
        assert_eq!(
            (with.refused.as_deref(), without.refused.as_deref()),
            (Some(DEPTH_8), Some(DEPTH_8)),
            "{name}"
        );
        assert_eq!((with.runs, without.runs), (1, 1), "{name}");
    }
}

#[test]
fn a_changed_depth_limit_refuses_on_both_nodes_in_a_block_they_make() {
    the_depth_limit_changed(Path::Produced);
}

#[test]
fn a_changed_depth_limit_refuses_on_both_nodes_in_a_block_they_are_given() {
    the_depth_limit_changed(Path::Received);
}

/// (b) THE SAME ID NAMES OTHER CODE ON ANOTHER FORK. The claim's code
/// answers what the code it calls answers. On the fork the pre-check ran
/// on, the id it calls names code that accepts. On another fork the same
/// id names code that answers no. (A binding of an id is for good on one
/// chain, so no transaction makes the second state: it is written by the
/// node's own hand, `Node::hand`. Two codes with one id are cheap to
/// make, and two forks may each have stored one of them first.) Handed the
/// token, the check on the second fork runs the claim and refuses it, as
/// the node that holds nothing does; on the first fork both accept.
///
/// WOULD FAIL IF the token committed to the IDS of the called codes
/// without the hash each was loaded with, or took the hash from what the
/// process remembers in place of the state the check is made on: the node
/// with the token would accept on the second fork.
#[test]
fn the_same_id_naming_other_code_on_another_fork_is_run_and_judged_afresh() {
    let _one = one_at_a_time();
    let mut pair = Pair::new("nested-fork", Path::Produced);
    let accepts = row_of(&checker(1, ACCEPT));
    let says_no = row_of(&checker(2, REFUSE));
    let top = row_of(&relays(3, id_of(&accepts)));
    pair.block(vec![stores(&accepts), stores(&says_no), stores(&top)]);
    let trx = claims_trx(
        pair.slot(),
        ample(),
        &[(id_of(&top), b"a proof".to_vec())],
        None,
    );
    let (token, ended) = pair.pre_check(&trx);
    assert_eq!(ended, None);
    // The other fork: the id of the code that accepts is bound to the
    // code that answers no (which this chain holds, under its own id too).
    let other = psibase::CodeIdRow {
        codeId: psibase::code_id(&accepts.codeHash),
        codeHash: says_no.codeHash,
    };
    let write = vec![(psio::to_key(&other.key()), Some(psio::to_pssz(&other)))];
    let on = |node: &Node, tokens: &[[u8; 32]]| {
        let first = node.head();
        let second = node.hand(&first, &write);
        [
            node.check_at(&first, &trx, tokens),
            node.check_at(&second, &trx, tokens),
        ]
    };
    let [with_first, with_second] = on(&pair.with, &[token]);
    let [without_first, without_second] = on(&pair.without, &[]);
    // The fork of the pre-check: accepted by both, and charged the same
    assert!(without_first.result.is_ok(), "{:?}", without_first.result);
    assert_eq!(with_first.result, without_first.result);
    // The other fork: run by both, refused by both
    let refused = Checked {
        result: Err(NOT_ACCEPTED.to_string()),
        runs: 1,
    };
    assert_eq!(without_second, refused);
    assert_eq!(with_second, refused);
}

/// (c) THE CODE THE CHECKER CALLS IS NOT HELD AT THE PRE-CHECK AND IS HELD
/// AT THE BLOCK. The pre-check fails, in the node's words for a call of
/// code the chain does not hold, and what it leaves is the token of a
/// failure. A block then stores the code. In the next block the claim is
/// run by both nodes and accepted by both. And a pre-check that ran to its
/// end and did not accept (the code it calls answers no): its claim is run
/// at the block by both nodes too, and refused by both. Of neither
/// pre-check does the memory hold anything.
///
/// WOULD FAIL IF a pre-check that did not accept were remembered (it would
/// take the place of a run that can be taken), or its token taken for a
/// verdict: the node with the token would refuse, from memory, a claim the
/// state accepts.
#[test]
fn a_pre_check_that_did_not_accept_is_remembered_nowhere_and_its_claim_is_run() {
    let _one = one_at_a_time();
    let mut pair = Pair::new("nested-callee-later", Path::Produced);
    let leaf = row_of(&checker(1, ACCEPT));
    let top = row_of(&calls(2, id_of(&leaf)));
    pair.block(vec![stores(&top)]);
    let trx = claims_trx(
        pair.slot(),
        ample(),
        &[(id_of(&top), b"a proof".to_vec())],
        None,
    );
    let held = claim_memory::holds();
    let (token, ended) = pair.pre_check(&trx);
    assert_eq!(ended.as_deref(), Some(CALLS_NOT_HELD));
    assert_eq!(claim_memory::holds(), held, "nothing is remembered of it");
    pair.block(vec![stores(&leaf)]);
    let [with, without] = pair.claim(&trx, token);
    assert!(without.checked.is_ok(), "{:?}", without.checked);
    assert_eq!(with.checked, without.checked);
    assert_eq!((&with.refused, &without.refused), (&None, &None));
    assert_eq!((with.runs, without.runs), (1, 1));

    // The code it calls is held, and answers no
    let says_no = row_of(&checker(3, REFUSE));
    let relays_no = row_of(&relays(4, id_of(&says_no)));
    pair.block(vec![stores(&says_no), stores(&relays_no)]);
    let trx = claims_trx(
        pair.slot(),
        ample(),
        &[(id_of(&relays_no), b"a proof".to_vec())],
        None,
    );
    let held = claim_memory::holds();
    let (token, ended) = pair.pre_check(&trx);
    assert_eq!(ended.as_deref(), Some(NOT_ACCEPTED));
    assert_eq!(claim_memory::holds(), held, "nothing is remembered of it");
    let [with, without] = pair.claim(&trx, token);
    let refused = Err(NOT_ACCEPTED.to_string());
    assert_eq!((&with.checked, &without.checked), (&refused, &refused));
    assert_eq!(
        (with.refused.as_deref(), without.refused.as_deref()),
        (Some(NOT_ACCEPTED), Some(NOT_ACCEPTED))
    );
    assert_eq!((with.runs, without.runs), (1, 1));
}

/// (d) THE LAST COPY OF A CALLED CODE IS REMOVED BETWEEN THE PRE-CHECK AND
/// THE BLOCK. The called code is stored twice, under two versions (one
/// code, one hash, one id). Two claims are pre-checked and accepted while
/// both copies are held. One copy is removed: the first claim is still
/// accepted by both nodes. The other copy is removed: both nodes run the
/// second claim and refuse it, in the node's words for a call of code the
/// chain does not hold. THE BINDING OF THE ID IS STILL THERE, with the
/// same hash (table 31 is for good): what is gone is the code.
///
/// WOULD FAIL IF the check at the block found the hash of a called code by
/// the binding of its id alone, and did not ask whether the chain still
/// HOLDS a copy of that code: the binding is unchanged, so the node with
/// the token would take the remembered run and accept what the other
/// refuses. (And it would fail if a called code that is not held made the
/// check refuse by itself, in words of its own, in place of running the
/// claim.)
fn the_last_copy_of_a_called_code_removed(path: Path) {
    let _one = one_at_a_time();
    let mut pair = Pair::new(&format!("nested-removed-{path:?}"), path);
    let module = checker(1, ACCEPT);
    let copy_0 = CodeByHashRow::of_module(&module, 0, 0);
    let copy_1 = CodeByHashRow::of_module(&module, 0, 1);
    assert_eq!(copy_0.codeHash, copy_1.codeHash);
    let top = row_of(&calls(2, id_of(&copy_0)));
    pair.block(vec![stores(&copy_0), stores(&copy_1), stores(&top)]);
    let claim = |pair: &Pair, proof: &[u8]| {
        claims_trx(pair.slot(), ample(), &[(id_of(&top), proof.to_vec())], None)
    };
    let (first, second) = (claim(&pair, b"the first"), claim(&pair, b"the second"));
    let (first_token, ended) = pair.pre_check(&first);
    assert_eq!(ended, None);
    let (second_token, ended) = pair.pre_check(&second);
    assert_eq!(ended, None);
    // One copy is left: accepted by both, charged the same. (How many
    // runs the node with the token makes here is the next test's matter.)
    pair.block(vec![removes(&copy_0)]);
    let [with, without] = pair.claim(&first, first_token);
    assert!(without.checked.is_ok(), "{:?}", without.checked);
    assert_eq!(with.checked, without.checked);
    assert_eq!((&with.refused, &without.refused), (&None, &None));
    // No copy is left
    pair.block(vec![removes(&copy_1)]);
    let [with, without] = pair.claim(&second, second_token);
    let refused = Err(CALLS_NOT_HELD.to_string());
    assert_eq!((&with.checked, &without.checked), (&refused, &refused));
    assert_eq!(
        (with.refused.as_deref(), without.refused.as_deref()),
        (Some(CALLS_NOT_HELD), Some(CALLS_NOT_HELD))
    );
    assert_eq!((with.runs, without.runs), (1, 1));
}

#[test]
fn a_called_code_no_longer_held_refuses_on_both_nodes_in_a_block_they_make() {
    the_last_copy_of_a_called_code_removed(Path::Produced);
}

#[test]
fn a_called_code_no_longer_held_refuses_on_both_nodes_in_a_block_they_are_given() {
    the_last_copy_of_a_called_code_removed(Path::Received);
}

/// (e) CODE IS ADDED, AND CODE THE CHECK NEVER ENTERS IS REMOVED, BETWEEN
/// THE PRE-CHECK AND THE BLOCK. Nothing the run hangs on has changed: the
/// node with the token TAKES THE REMEMBERED RUN and makes no run at the
/// block; the other makes one. Both accept, and the check leaves the same
/// on both: the gas the sender is charged, and the run priced with the
/// code it called and the pages of both instances.
///
/// FAILED UNTIL IT WAS BUILT, in its last assertion: the node with the
/// token ran the claim again (`(1, 1)` where `(0, 1)` is asked).
///
/// WOULD FAIL IF what the token commits to took in anything of the chain's
/// state besides the claim's code, the limits for proofs, the called
/// codes' hashes and the limit of open calls (the count of codes the chain
/// holds, say, or the state as a whole): the run would be made again for
/// a change that has nothing to do with it.
fn unrelated_code_added_and_removed(path: Path) {
    let _one = one_at_a_time();
    let mut pair = Pair::new(&format!("nested-unrelated-{path:?}"), path);
    let leaf = row_of(&checker(1, ACCEPT));
    let top = row_of(&calls(2, id_of(&leaf)));
    let unrelated = row_of(&checker(3, ACCEPT));
    let added = row_of(&checker(4, ACCEPT));
    pair.block(vec![stores(&leaf), stores(&top), stores(&unrelated)]);
    let trx = claims_trx(
        pair.slot(),
        ample(),
        &[(id_of(&top), b"a proof".to_vec())],
        None,
    );
    let (token, ended) = pair.pre_check(&trx);
    assert_eq!(ended, None);
    pair.block(vec![stores(&added), removes(&unrelated)]);
    let [with, without] = pair.claim(&trx, token);
    // The verdict, and what is charged: the run with the one code it
    // called and the page of each of the two instances
    let run = &without.checked.as_ref().expect("accepted").runs[0];
    assert_eq!((run.called, run.pages), (1, 2));
    assert_eq!(with.checked, without.checked);
    assert_eq!((&with.refused, &without.refused), (&None, &None));
    // The remembered run is taken: no run at the block
    assert_eq!((with.runs, without.runs), (0, 1));
}

#[test]
fn a_calling_checkers_remembered_run_is_taken_in_a_block_a_node_makes() {
    unrelated_code_added_and_removed(Path::Produced);
}

#[test]
fn a_calling_checkers_remembered_run_is_taken_in_a_block_a_node_is_given() {
    unrelated_code_added_and_removed(Path::Received);
}

/// (f) THE REMEMBERED RUN OF A CALLING CHECK IS PRICED EXACTLY AS A FRESH
/// RUN. The claim's code calls the code that uses what its proof says
/// (`burner`), directly (`through` 1) or through one more code (2). The
/// proof is set so that the run's price (what it counted, a setup for each
/// code it called, a page for each instance) is the whole of what the
/// transaction's budget leaves, to the unit: accepted by both nodes, and
/// the check leaves the same on both. With one unit more in the proof the
/// pre-check still accepts (it has no budget), and at the block both
/// refuse, as a run over the budget. The node with the token makes NO run
/// at the block in either case: the one run was the pre-check's, on a
/// worker's thread.
///
/// FAILED UNTIL IT WAS BUILT, in its last assertions: the node with the
/// token ran each claim again (`(1, 1)` where `(0, 1)` is asked).
///
/// WOULD FAIL IF what is remembered of a calling run left out the codes it
/// called or the pages (priced as a run that called nothing, it is under
/// the budget by a setup and a page for each called code, and the node
/// with the token accepts the claim that is one unit over); or if a run
/// were remembered only where it is within some budget.
fn priced_as_a_fresh_run(path: Path, through: u64) {
    let _one = one_at_a_time();
    let mut pair = Pair::new(&format!("nested-priced-{through}-{path:?}"), path);
    let leaf = row_of(&burner());
    let mut rows = vec![leaf];
    for mark in 0..through {
        let callee = id_of(rows.last().expect("the code before"));
        rows.push(row_of(&calls(mark as u32 + 1, callee)));
    }
    let top = id_of(rows.last().expect("the claim's code"));
    pair.block(rows.iter().map(stores).collect());
    let budget = claim_gas::budget(DEFAULT_PAIR, &[20_000_000]).unwrap();
    // What the budget leaves the one claim's run after its setup
    let limit = claim_gas::gas(DEFAULT_PAIR.limit, budget) - DEFAULT_PAIR.setup;
    let claim = |pair: &Pair, more: u64| {
        claims_trx(
            pair.slot(),
            budget,
            &[(top, more.to_le_bytes().to_vec())],
            None,
        )
    };
    // What a fresh run uses where the proof asks for nothing more
    let least = pair
        .without
        .check_at(&pair.without.head(), &claim(&pair, 0), &[])
        .result
        .expect("accepted")
        .runs[0];
    assert_eq!((least.called, least.pages), (through, through + 1));
    let room = limit - u64::try_from(least.used(DEFAULT_PAIR)).unwrap();

    // TO THE UNIT WITHIN THE BUDGET
    let fits = claim(&pair, room);
    let (token, ended) = pair.pre_check(&fits);
    assert_eq!(ended, None);
    let [fits_with, fits_without] = pair.claim(&fits, token);
    let run = Run {
        counted: least.counted + room,
        ..least
    };
    assert_eq!(u64::try_from(run.used(DEFAULT_PAIR)), Ok(limit));
    assert_eq!(
        fits_without.checked.as_ref().map(|checked| &checked.runs),
        Ok(&vec![run])
    );
    assert_eq!(fits_with.checked, fits_without.checked);
    assert_eq!((&fits_with.refused, &fits_without.refused), (&None, &None));

    // ONE UNIT OVER IT
    let over = claim(&pair, room + 1);
    let (token, ended) = pair.pre_check(&over);
    assert_eq!(ended, None, "a pre-check has no budget");
    let [over_with, over_without] = pair.claim(&over, token);
    let refused = Err(OVER.to_string());
    assert_eq!(
        (&over_with.checked, &over_without.checked),
        (&refused, &refused)
    );
    assert_eq!(
        (
            over_with.refused.as_deref(),
            over_without.refused.as_deref()
        ),
        (Some(OVER), Some(OVER))
    );

    // Neither claim was run at the block by the node that pre-checked it
    assert_eq!((fits_with.runs, fits_without.runs), (0, 1));
    assert_eq!((over_with.runs, over_without.runs), (0, 1));
}

#[test]
fn a_run_through_one_called_code_is_priced_as_a_fresh_run_in_a_block_a_node_makes() {
    priced_as_a_fresh_run(Path::Produced, 1);
}

#[test]
fn a_run_through_one_called_code_is_priced_as_a_fresh_run_in_a_block_a_node_is_given() {
    priced_as_a_fresh_run(Path::Received, 1);
}

#[test]
fn a_run_through_two_called_codes_is_priced_as_a_fresh_run_in_a_block_a_node_makes() {
    priced_as_a_fresh_run(Path::Produced, 2);
}

#[test]
fn a_run_through_two_called_codes_is_priced_as_a_fresh_run_in_a_block_a_node_is_given() {
    priced_as_a_fresh_run(Path::Received, 2);
}

/// WHAT A PRE-CHECK REMEMBERS OF A RUN IS WHAT A RUN OF THE SAME CLAIM AT A
/// BLOCK LEAVES: the same count, the same number of called codes and the
/// same pages, to the unit; and with them whether the run made a call, and
/// each code it called with the hash its id names. A pre-check draws
/// nothing for a called code or for a page (it has no transaction, so no
/// pair to price them by) and a run at a block draws both. What each
/// leaves apart from the pair has to be the same all the same, because a
/// remembered run is priced in place of a run at the block. This asks the
/// memory alone: no check takes anything here.
///
/// Five shapes: through one called code; through two, one inside the
/// other; ONE code called three times (the shape of the packaged checker
/// that calls: one call to a key checker for each signature); a code that
/// calls only its own id, which made a call and called no code; and a
/// code that makes no call.
///
/// FAILED UNTIL IT WAS BUILT: the node remembered nothing of a run that
/// made a call, where each run is asked for.
///
/// WOULD FAIL IF a pre-check kept another count for a calling run than a
/// run at a block leaves (the setups and pages it does not draw taken out
/// of the count all the same, or a called code entered a second time
/// counted again); if it left out a called code, or took the claim's own
/// code for one; or if a run that called only its own id were kept as one
/// that made no call.
#[test]
fn what_a_pre_check_remembers_of_a_run_is_what_a_run_at_a_block_leaves() {
    let _one = one_at_a_time();
    let mut pair = Pair::new("nested-pre-check-run", Path::Produced);
    let leaf = row_of(&burner());
    let one = row_of(&calls(1, id_of(&leaf)));
    let two = row_of(&calls(2, id_of(&one)));
    let thrice = row_of(&calls_often(3, id_of(&leaf), 3));
    let own = row_of(&calls_itself(4, 9));
    let direct = row_of(&checker(5, ACCEPT));
    let rows = [&leaf, &one, &two, &thrice, &own, &direct];
    pair.block(rows.map(stores).to_vec());
    // A code as a run is to remember it: its id, and the hash the id names
    let code = |row: &CodeByHashRow| -> Called { (psibase::code_id(&row.codeHash), row.codeHash) };
    let set = |rows: &[&CodeByHashRow]| {
        let mut set: Vec<Called> = rows.iter().map(|row| code(row)).collect();
        set.sort_unstable();
        set
    };
    // What the chain holds, for the codes a remembered run names
    let held = |id: psibase::CodeId| {
        let held = rows.map(code).into_iter().find(|(held, _)| *held == id);
        Ok::<_, psinode_native::Error>(held.map(|(_, hash)| hash))
    };
    // (the claim's code; what its run called; the pages its instances held)
    let shapes = [
        ("through one called code", &one, Some(set(&[&leaf])), 2),
        ("through two", &two, Some(set(&[&one, &leaf])), 3),
        (
            "one code called three times",
            &thrice,
            Some(set(&[&leaf])),
            2,
        ),
        ("its own id only", &own, Some(Vec::new()), 1),
        ("no call", &direct, None, 1),
    ];
    for (shape, row, called, pages) in shapes {
        // (the code at the end of each chain uses what the proof says)
        let proof = 70_000u64.to_le_bytes().to_vec();
        let trx = claims_trx(pair.slot(), ample(), &[(id_of(row), proof)], None);
        let (token, ended) = pair.pre_check(&trx);
        assert_eq!(ended, None, "{shape}");
        let at_a_block = pair
            .without
            .check_at(&pair.without.head(), &trx, &[])
            .result
            .expect("accepted")
            .runs[0];
        let codes = called.as_ref().map_or(0, |called| called.len() as u64);
        assert_eq!(
            (at_a_block.called, at_a_block.pages),
            (codes, pages),
            "{shape}"
        );
        assert_eq!(
            claim_memory::recall(&token, held).unwrap(),
            Some(Remembered {
                run: at_a_block,
                called
            }),
            "{shape}"
        );
    }
}

/// The stored checker of secp256k1 signatures, as the chain's packages
/// have it (`packages/system/VerifyK1/service-rs`).
const VERIFY_K1_WASM: &[u8] = include_bytes!("data/verify-k1-service.wasm");
/// What that checker ends a run with where the signature is not the key's.
const INVALID: &str = "signature invalid";

/// A public key on secp256k1 as that checker reads it from a claim: the
/// DER SubjectPublicKeyInfo of the point (the neighbouring file's `spki`,
/// `claim_gas_checkers.rs`).
fn k1_public_key(point: &[u8]) -> Vec<u8> {
    const ALGORITHM: &[u8] = &[
        0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81,
        0x04, 0x00, 0x0a,
    ];
    let mut key = vec![0x30, (ALGORITHM.len() + 3 + point.len()) as u8];
    key.extend_from_slice(ALGORITHM);
    key.extend_from_slice(&[0x03, (point.len() + 1) as u8, 0x00]);
    key.extend_from_slice(point);
    key
}

/// THE SHAPE OF THE PACKAGED CHECKER THAT CALLS, WITH THE STORED KEY
/// CHECKER BEHIND IT: what the reuse is for. The relay's checker
/// (`packages/user/Relay/verify`) has a key checker look at each signature
/// of the other chain: one call for each signature, all of them to ONE
/// other code, and a signature that is not the key's ends the run. Its own
/// module is not among the stored modules a test can load here, so the
/// claim's code is a checker written here that makes those calls and does
/// nothing else: it calls the stored checker of secp256k1 signatures once
/// for each of 3 signatures, and of 15, with what it was handed, which is
/// the hash the node hands a claim's code, a key, and that key's signature
/// of the hash. Every call is a whole check of a signature.
///
/// The node that made the pre-check makes NO run where the transaction is
/// checked for a block: it enters neither code there and counts no unit.
/// The other makes the one run, through both codes, and checks every
/// signature again. Both accept and leave the same: the run priced with
/// the ONE code it called, however often, and the page of each of the two
/// instances. Summed over the threads: one run on a worker, and then a
/// remembered run taken at each of the four checks of the first node
/// (three asked of it directly, one for the block) and a run made at each
/// of the four of the other. And a signature that is not the key's is
/// refused by the pre-check and, with a run each, by both nodes.
///
/// It prints what was counted and how long each check took (run with
/// `--nocapture`; the times are of one machine and are asserted nowhere).
///
/// WOULD FAIL IF the remembered run of a checker that calls were not taken
/// (the node with the token would check the signatures again); if a code
/// called more than once were remembered or priced once for each call; or
/// if the node with the token took a run for a proof no run accepted.
fn the_relays_shape(path: Path) {
    use k256::ecdsa::signature::hazmat::PrehashSigner;
    use k256::ecdsa::{Signature, SigningKey};
    let _one = one_at_a_time();
    let mut pair = Pair::new(&format!("nested-relay-{path:?}"), path);
    let key_checker = row_of(VERIFY_K1_WASM);
    let sizes = [3usize, 15];
    let checkers =
        sizes.map(|times| row_of(&calls_often(times as u32, id_of(&key_checker), times)));
    pair.block(vec![stores(&key_checker)]);
    pair.block(checkers.iter().map(stores).collect());
    let key = SigningKey::from_slice(&[7u8; 32]).unwrap();
    let public = k1_public_key(key.verifying_key().to_encoded_point(true).as_bytes());
    let signed = |hash: &[u8; 32]| {
        let signature: Signature = key.sign_prehash(hash).unwrap();
        let signature = signature.normalize_s().unwrap_or(signature);
        signature.to_bytes().to_vec()
    };
    let called: Called = (
        psibase::code_id(&key_checker.codeHash),
        key_checker.codeHash,
    );
    // ONE SIGNATURE CHECKED BY THE KEY CHECKER ITSELF, as the code of a
    // claim of its own: what one whole check counts
    let alone = {
        let claim = |proof: Vec<u8>| {
            keyed_claim_trx(pair.slot(), ample(), id_of(&key_checker), &public, proof)
        };
        let hash = pair.with.signed_hash(&pair.with.head(), &claim(Vec::new()));
        let checked = pair
            .without
            .check_at(&pair.without.head(), &claim(signed(&hash)), &[]);
        checked.result.expect("accepted").runs[0]
    };
    assert_eq!((alone.called, alone.pages), (0, 1));
    println!("one signature checked by the key checker itself: {alone:?}");
    for (signatures, row) in sizes.into_iter().zip(&checkers) {
        // (a whole check of a signature counted some 5,850,000 when this
        // was written; the called code's setup and the two pages are
        // 1,500,000 more under the default pair)
        let needs = signatures as u64 * 6_000_000 + 2_000_000;
        let budget = claim_gas::budget(DEFAULT_PAIR, &[needs]).unwrap();
        let claim =
            |proof: Vec<u8>| keyed_claim_trx(pair.slot(), budget, id_of(row), &public, proof);
        let hash = pair.with.signed_hash(&pair.with.head(), &claim(Vec::new()));

        // A SIGNATURE THAT IS NOT THE KEY'S OF THIS HASH: the key's, of
        // another
        let bad = claim(signed(&[0x5a; 32]));
        let (bad_token, ended) = pair.pre_check(&bad);
        assert!(
            ended
                .as_deref()
                .is_some_and(|ended| ended.contains(INVALID)),
            "{ended:?}"
        );
        let [with, without] = pair.checks(&bad, bad_token);
        assert!(
            matches!(&without.result, Err(words) if words.contains(INVALID)),
            "{:?}",
            without.result
        );
        assert_eq!(with, without);
        assert_eq!(with.runs, 1);

        // THE KEY'S SIGNATURE: one run, on a worker
        let trx = claim(signed(&hash));
        let before = claim_memory::counts_summed();
        let (token, ended) = pair.pre_check(&trx);
        assert_eq!(ended, None, "{signatures} signatures");
        // The check on a node's head, asked twice so that the second has
        // no loading of a module in it: what it answered, the units its
        // runs drew on this thread, and how long it took
        let twice = |node: &Node, tokens: &[[u8; 32]]| {
            let head = node.head();
            let first = node.check_at(&head, &trx, tokens);
            let units = claim_work().units;
            let began = std::time::Instant::now();
            let again = node.check_at(&head, &trx, tokens);
            let took = began.elapsed();
            assert_eq!(first, again);
            (again, claim_work().units - units, took)
        };
        let (with, with_units, with_took) = twice(&pair.with, &[token]);
        let (without, without_units, without_took) = twice(&pair.without, &[]);
        let run = without.result.as_ref().expect("accepted").runs[0];
        assert_eq!(
            (run.called, run.pages),
            (1, 2),
            "one other code, however often it is called"
        );
        // (what a check counts moves a little with the hash that was
        // signed: within a twentieth of the one above)
        assert!(
            run.counted >= signatures as u64 * (alone.counted - alone.counted / 20),
            "{run:?}: every call is a whole check of a signature, as {alone:?}"
        );
        assert_eq!(with.result, without.result);
        assert_eq!((with.runs, with_units), (0, 0));
        assert_eq!(without.runs, 1);
        assert!(without_units >= run.counted, "{without_units} of {run:?}");
        // What the pre-check left to be taken
        assert_eq!(
            claim_memory::recall(&token, |_| Ok::<_, psinode_native::Error>(Some(called.1)))
                .unwrap(),
            Some(Remembered {
                run,
                called: Some(vec![called]),
            })
        );

        // THE BLOCK
        let [in_with, in_without] = pair.claim(&trx, token);
        assert_eq!(in_with.checked, in_without.checked);
        assert_eq!((&in_with.refused, &in_without.refused), (&None, &None));
        assert_eq!((in_with.runs, in_without.runs), (0, 1));
        let now = claim_memory::counts_summed();
        let counted = [
            now.on_workers - before.on_workers,
            now.at_blocks - before.at_blocks,
            now.taken - before.taken,
        ];
        assert_eq!(counted, [1, 4, 4], "on workers, at blocks, taken");
        println!(
            "the relay's shape, {signatures} signatures, {path:?}: the run counted {} units, \
             called {} code, held {} pages; checked for a block WITH the memory: {} runs, \
             {with_units} units, {with_took:?}; WITHOUT: {} runs, {without_units} units, \
             {without_took:?}; summed over the threads: {} run on a worker, {} at blocks, \
             {} remembered runs taken",
            run.counted,
            run.called,
            run.pages,
            with.runs,
            without.runs,
            counted[0],
            counted[1],
            counted[2],
        );
    }
}

#[test]
fn the_relays_shape_is_checked_once_on_a_worker_in_a_block_a_node_makes() {
    the_relays_shape(Path::Produced);
}

#[test]
fn the_relays_shape_is_checked_once_on_a_worker_in_a_block_a_node_is_given() {
    the_relays_shape(Path::Received);
}

/// (g) A NODE STARTED AGAIN REMEMBERS NOTHING (`forget_claim_runs` is what
/// stands for the new process's empty memory here; a test cannot end the
/// process it runs in). A token of a pre-check it made before may still
/// come back from its callback, whose service keeps the tokens in a table
/// of its own. Each then stands for nothing: the claim of a checker that
/// calls nothing, and the claim of one that calls, are run and accepted as
/// on the node that holds nothing, and the check leaves the same. And
/// where the called code's last copy was removed as well, both refuse.
///
/// WOULD FAIL IF a token that is the one the state makes were taken for
/// the verdict by itself, where the process remembers no run under it
/// (with a run of nothing, say): the check would leave another run than
/// the other node's, and would accept, from a token alone, a claim that
/// no run of this process stands behind.
#[test]
fn a_node_started_again_runs_every_claim_whatever_token_it_is_handed() {
    let _one = one_at_a_time();
    let mut pair = Pair::new("nested-restart", Path::Produced);
    let direct = row_of(&checker(1, ACCEPT));
    let leaf = row_of(&checker(2, ACCEPT));
    let top = row_of(&calls(3, id_of(&leaf)));
    pair.block(vec![stores(&direct), stores(&leaf), stores(&top)]);
    let claim = |pair: &Pair, id: u64, proof: &[u8]| {
        claims_trx(pair.slot(), ample(), &[(id, proof.to_vec())], None)
    };
    let calls_nothing = claim(&pair, id_of(&direct), b"a proof");
    let calling = claim(&pair, id_of(&top), b"a proof");
    let stale = claim(&pair, id_of(&top), b"another proof");
    let tokens = [&calls_nothing, &calling, &stale].map(|trx| {
        let (token, ended) = pair.pre_check(trx);
        assert_eq!(ended, None);
        token
    });

    forget_claim_runs();
    for (trx, token) in [(&calls_nothing, tokens[0]), (&calling, tokens[1])] {
        let [with, without] = pair.checks(trx, token);
        assert!(without.result.is_ok(), "{:?}", without.result);
        assert_eq!(with, without, "run once by each, with the same left");
        assert_eq!(with.runs, 1);
    }

    // The called code's one copy is removed too
    pair.block(vec![removes(&leaf)]);
    let [with, without] = pair.checks(&stale, tokens[2]);
    assert_eq!(
        without,
        Checked {
            result: Err(CALLS_NOT_HELD.to_string()),
            runs: 1
        }
    );
    assert_eq!(with, without);
}

/// (g) WHAT THE MEMORY DROPS IS RUN AGAIN. A node remembers at most 65,536
/// runs; one more and it starts over. A claim whose remembered run was
/// taken with no run before that is, after it, run where it is checked,
/// with the same left as on the node that holds nothing; so is the claim
/// of a checker that calls.
///
/// (The bound in BYTES, and that the memory started over, are asked in
/// `nested_check_reuse_doors.rs`.)
///
/// WOULD FAIL IF starting over left something behind that a check still
/// answers from (the list of called ids kept apart from the runs and not
/// cleared with them, say, or the token taken for the verdict where its
/// run is gone).
#[test]
fn a_run_the_memory_dropped_is_run_again_where_it_is_checked() {
    let _one = one_at_a_time();
    forget_claim_runs();
    let mut pair = Pair::new("nested-dropped", Path::Produced);
    let direct = row_of(&checker(1, ACCEPT));
    let leaf = row_of(&checker(2, ACCEPT));
    let top = row_of(&calls(3, id_of(&leaf)));
    pair.block(vec![stores(&direct), stores(&leaf), stores(&top)]);
    let claim =
        |pair: &Pair, id: u64| claims_trx(pair.slot(), ample(), &[(id, b"a proof".to_vec())], None);
    let calls_nothing = claim(&pair, id_of(&direct));
    let calling = claim(&pair, id_of(&top));
    let (direct_token, ended) = pair.pre_check(&calls_nothing);
    assert_eq!(ended, None);
    let (calling_token, ended) = pair.pre_check(&calling);
    assert_eq!(ended, None);
    // Remembered: taken with no run
    let [with, without] = pair.checks(&calls_nothing, direct_token);
    assert_eq!((with.runs, without.runs), (0, 1));
    assert_eq!(with.result, without.result);

    // More runs than the memory holds, of pre-checks of other claims
    for n in 0..=(1u64 << 16) {
        remember_claim_run(&no_runs_token(n), Run::default());
    }
    for (trx, token) in [(&calls_nothing, direct_token), (&calling, calling_token)] {
        let [with, without] = pair.checks(trx, token);
        assert!(without.result.is_ok(), "{:?}", without.result);
        assert_eq!(with, without, "run once by each, with the same left");
        assert_eq!(with.runs, 1);
    }
}

/// (j) THE CALLED ID IS BOUND TO NOTHING ON THE BLOCK'S FORK. The third
/// state the lookup of a called id can find, beside other code under the
/// id (b) and the binding with no copy held (d): no binding at all. The
/// claim's code is stored where both forks still are one chain. On one
/// fork the next block stores the code it calls, and the pre-check runs
/// there and accepts. The other fork is another block on the same parent,
/// in which that code was never stored: table 31 has no row for its id
/// there. Handed the token, the check on that fork runs the claim and
/// refuses it in the node's words for a call of code the chain does not
/// hold, as the node that holds nothing does.
///
/// WOULD FAIL IF an id the state does not bind were passed over where the
/// token is made again from the state (left out of the list, or given the
/// hash the process remembers for it) in place of ending the lookup with
/// "no remembered run": the node with the token would accept.
#[test]
fn a_called_id_bound_to_nothing_on_the_blocks_fork_is_run_and_refused_by_both_nodes() {
    let _one = one_at_a_time();
    let mut pair = Pair::new("nested-unbound", Path::Produced);
    let leaf = row_of(&checker(1, ACCEPT));
    let top = row_of(&calls(2, id_of(&leaf)));
    pair.block(vec![stores(&top)]);
    // (the transaction names the last block the two forks share)
    let trx = claims_trx(
        pair.slot(),
        ample(),
        &[(id_of(&top), b"a proof".to_vec())],
        None,
    );
    let shared = [pair.with.head(), pair.without.head()];
    let binding = psio::to_key(&psibase::code_id_key(psibase::code_id(&leaf.codeHash)));

    // The fork of the pre-check: its next block stores the called code
    pair.block(vec![stores(&leaf)]);
    assert!(pair.with.native_row(&pair.with.head(), &binding).is_some());
    let (token, ended) = pair.pre_check(&trx);
    assert_eq!(ended, None);
    let [with, without] = pair.checks(&trx, token);
    assert!(without.result.is_ok(), "{:?}", without.result);
    assert_eq!(with.result, without.result);

    // The other fork: another block on the same parent, by the node's own
    // hand, with nothing in it
    let other = [
        pair.with.hand(&shared[0], &[]),
        pair.without.hand(&shared[1], &[]),
    ];
    assert_eq!(pair.with.native_row(&other[0], &binding), None);
    assert_eq!(pair.without.native_row(&other[1], &binding), None);
    let refused = Checked {
        result: Err(CALLS_NOT_HELD.to_string()),
        runs: 1,
    };
    assert_eq!(pair.without.check_at(&other[1], &trx, &[]), refused);
    assert_eq!(pair.with.check_at(&other[0], &trx, &[token]), refused);
}

/// (k) THE CHAIN'S LIMITS FOR PROOFS CHANGED BETWEEN THE PRE-CHECK AND THE
/// BLOCK, FOR A RUN THAT CALLS. The row of those limits is in what the
/// token of a run that made no call commits to, and the token of a run
/// that made one keeps it beside the list of called codes and the limit
/// of open calls. Twice over. A row that changes no verdict (room for 31
/// codes in one check where a chain starts with 32): the node with the
/// token RUNS the claim again, and both accept with the same left. Then a
/// row under which the check cannot pass (room for ONE code, so none for
/// the code the claim's code calls): both run it and both refuse, in the
/// node's words for a code beyond the count.
///
/// That the change of the row reaches a token at all is shown in the same
/// test by a checker that calls nothing: its remembered run, which would
/// be taken, is not taken once the row has changed.
///
/// Before runs that made a call were remembered this passed for another
/// reason: the token of such a run stood for nothing whatever the row
/// said, so the claim was run again by both nodes in any case. Now only
/// the row in what the token commits to keeps it passing.
///
/// WOULD FAIL IF what a calling run's token commits to were made of the
/// claim's code, the called codes and the limit of open calls WITHOUT the
/// limits for proofs: the node with the token would take the remembered
/// run after the row changed (no run where one is asked), and under the
/// second row would accept what the other refuses.
#[test]
fn changed_limits_for_proofs_have_a_calling_checkers_claim_run_again() {
    let _one = one_at_a_time();
    let mut pair = Pair::new("nested-limits", Path::Produced);
    let direct = row_of(&checker(1, ACCEPT));
    let leaf = row_of(&checker(2, ACCEPT));
    let top = row_of(&calls(3, id_of(&leaf)));
    pair.block(vec![stores(&direct), stores(&leaf), stores(&top)]);
    let claim = |pair: &Pair, id: u64, proof: &[u8]| {
        claims_trx(pair.slot(), ample(), &[(id, proof.to_vec())], None)
    };
    let room_for = |codes: u32| {
        sets_proof_limits(&psibase::WasmConfigRow {
            numExecutionMemories: codes,
            ..Default::default()
        })
    };
    let calls_nothing = claim(&pair, id_of(&direct), b"a proof");
    let calling = claim(&pair, id_of(&top), b"a proof");
    let (direct_token, ended) = pair.pre_check(&calls_nothing);
    assert_eq!(ended, None);
    let (calling_token, ended) = pair.pre_check(&calling);
    assert_eq!(ended, None);
    let [with, _] = pair.checks(&calls_nothing, direct_token);
    assert_eq!(
        with.runs, 0,
        "remembered, and taken while the row is as it was"
    );

    // A ROW THAT CHANGES NO VERDICT
    pair.block(vec![room_for(31)]);
    let [with, without] = pair.checks(&calls_nothing, direct_token);
    assert!(without.result.is_ok(), "{:?}", without.result);
    assert_eq!(with, without, "the row is in what a token commits to");
    assert_eq!(with.runs, 1);
    let [with, without] = pair.claim(&calling, calling_token);
    assert!(without.checked.is_ok(), "{:?}", without.checked);
    assert_eq!(with.checked, without.checked);
    assert_eq!((&with.refused, &without.refused), (&None, &None));
    assert_eq!((with.runs, without.runs), (1, 1));

    // A ROW UNDER WHICH THE CHECK CANNOT PASS
    let second = claim(&pair, id_of(&top), b"another proof");
    let (token, ended) = pair.pre_check(&second);
    assert_eq!(ended, None, "with room for 31 codes");
    pair.block(vec![room_for(1)]);
    let [with, without] = pair.claim(&second, token);
    let refused = Err(NO_ROOM.to_string());
    assert_eq!((&with.checked, &without.checked), (&refused, &refused));
    assert_eq!(
        (with.refused.as_deref(), without.refused.as_deref()),
        (Some(NO_ROOM), Some(NO_ROOM))
    );
    assert_eq!((with.runs, without.runs), (1, 1));
}

/// What a token is the hash of, as the node packs it
/// (`block_context::VerifyTokenData`, which is not public).
#[derive(psio::PsszPack)]
#[allow(dead_code)]
struct TokenData {
    success: bool,
    mode: psibase::RunMode,
    action: Action,
    context: [u8; 32],
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// (h) A CHECKER THAT CALLS NOTHING: ITS TOKEN IS THE BYTES IT WAS BEFORE
/// RUNS THAT MADE A CALL WERE REMEMBERED, AND IT IS TAKEN AS IT WAS. Two
/// pins of the bytes. One is the rule, made here again from its parts:
/// the hash of the run's outcome, its mode, the action, and a context
/// that is the hash of the code's hash, the hash of the chain's limits
/// for proofs as they are stored (none on this chain) and `false`. The
/// other is one token as 32 bytes written here: of a made-up action on
/// code stored in the form that is not compressed, so that nothing of it
/// hangs on a block's id or on a compressor.
///
/// And what such a token does: its claim is taken with no run by the node
/// that holds it, also AFTER the limit of open calls was changed (a run
/// that made no call does not hang on it, and its token does not commit to
/// it), in a block the node makes and in one it is given, with the same
/// left as on the node that holds nothing.
///
/// WOULD FAIL IF the token of EVERY accepted run were given the new
/// content (an empty list of called codes and the limit of open calls
/// beside what it has): another 32 bytes for a checker that calls nothing,
/// and its remembered run no longer taken after the limit changes.
#[test]
fn a_checker_that_calls_nothing_leaves_the_token_it_leaves_today() {
    const PINNED: &str = "a5a96057cb6f8b0d57736184b17a02c1f4ead7f4bda0595c0832fe5e0f2a254f";
    let _one = one_at_a_time();
    for path in [Path::Produced, Path::Received] {
        let mut pair = Pair::new(&format!("nested-direct-{path:?}"), path);
        let direct = row_of(&checker(1, ACCEPT));
        // (the same kind of module, stored as it is: one stream that does
        // not compress, whose bytes the format alone decides)
        let module = checker(77, ACCEPT);
        let plain = CodeByHashRow::of_code(
            psibase::code_not_compressed(&module),
            module.len() as u32,
            0,
            0,
        );
        pair.block(vec![stores(&direct), stores(&plain)]);
        let trx = claims_trx(
            pair.slot(),
            ample(),
            &[(id_of(&direct), b"a proof".to_vec())],
            None,
        );
        let (token, ended) = pair.pre_check(&trx);
        assert_eq!(ended, None);

        // THE RULE
        let limits = psibase::sha256(&psio::to_pssz(&None::<Vec<u8>>));
        let token_of = |action: Action, code_hash: [u8; 32]| {
            psibase::sha256(&psio::to_pssz(&TokenData {
                success: true,
                mode: psibase::RunMode::VERIFY,
                action,
                context: psibase::sha256(&psio::to_pssz(&(code_hash, limits, false))),
            }))
        };
        let action = pair.with.verify_action(&pair.with.head(), &trx);
        assert_eq!(hex(&token), hex(&token_of(action, direct.codeHash)));

        // ONE TOKEN'S BYTES
        let made_up = Action {
            service: AccountNumber::new(id_of(&plain)),
            rawData: b"what a checker is handed".to_vec(),
            ..Default::default()
        };
        let (pinned, ended) = pair.with.run_verify(&pair.with.head(), made_up.clone());
        assert_eq!(ended, None);
        assert_eq!(hex(&pinned), hex(&token_of(made_up, plain.codeHash)));
        assert_eq!(hex(&pinned), PINNED);

        // TAKEN AS BEFORE, the limit of open calls changed in between
        pair.block(vec![sets_depth(8)]);
        let [with, without] = pair.claim(&trx, token);
        assert!(without.checked.is_ok(), "{:?}", without.checked);
        assert_eq!(with.checked, without.checked);
        assert_eq!((&with.refused, &without.refused), (&None, &None));
        assert_eq!((with.runs, without.runs), (0, 1), "{path:?}");
    }
}
