//! Scenarios that are not cases of the C++ suites: gofractally/psibase#2450
//! with blocks that are executed, and producers that are killed and started
//! again.
//!
//! (#2462, a pending change replaced by a change of the verify services, is
//! a C++ case: `joint.rs`.)

use crate::harness::*;
use psibase::Checksum256;

/// Whether producer `who` has signed a prepare / a commit for the block, as
/// node 0 knows it.
fn prepared_by(node: &SingleNode, id: &Checksum256, who: &str) -> bool {
    node.node().bft.confirmations.get(id).is_some_and(|info| {
        info.prepares
            .iter()
            .any(|m| m.unpack().is_ok_and(|p| p.producer == account(who)))
    })
}

fn committed_by(node: &SingleNode, id: &Checksum256, who: &str) -> bool {
    node.node().bft.confirmations.get(id).is_some_and(|info| {
        info.commits
            .iter()
            .any(|m| m.unpack().is_ok_and(|p| p.producer == account(who)))
    })
}

/// gofractally/psibase#2450. What node `a` signs for a block `B` of the
/// leader of view 7 (`d`) that is a sibling of a block `E` of view 5 which
/// `a` has committed, after `d`'s view change named `forged` with no
/// prepares: (prepared, committed).
///
/// `E` is `committed` blocks above the root: the blocks between are made
/// irreversible first.
///
/// The rule: a view change that proves nothing (no prepares) is taken only
/// with a `best_prepared_term` at or below the term of the block at the
/// node's commit index. Anything above would outrank the view changes that
/// carry real prepares and root the view below a block a quorum committed.
fn signs_for_a_sibling_of_its_committed_block(
    committed: u32,
    forged: impl Fn(&SingleNode, &BlockArg, &[TestBlock]) -> (Checksum256, u32),
) -> (bool, bool) {
    let mut node = SingleNode::new(&["a", "b", "c", "d"]);
    let root = node.head_arg();
    // View 5 is b's.
    node.send(make_view_change("b", 5));
    node.send(make_view_change("c", 5));
    assert_eq!(node.node().current_term, 5);
    // Blocks of view 5 that a quorum commits: irreversible.
    let mut chain: Vec<TestBlock> = Vec::new();
    let mut parent = root.clone();
    for _ in 0..committed {
        let block = make_block(&parent, "b", 5);
        node.send_block(&block);
        for producer in ["b", "c"] {
            node.send(make_prepare(&block, producer));
        }
        for producer in ["b", "c"] {
            node.send(make_commit(&block, producer));
        }
        assert_eq!(node.node().chain.commit_index(), block.num(), "{}", node.sim.describe());
        parent = block.arg();
        chain.push(block);
    }
    let last_irreversible = node.node().chain.commit_index();

    // E is prepared by a quorum (a, b, c). The node sees it and signs its
    // commit. The commits of the others do not arrive: E is not
    // irreversible for the node.
    let e = make_block(&parent, "b", 5);
    node.send_block(&e);
    assert!(prepared_by(&node, &e.id(), "a"));
    node.send(make_prepare(&e, "b"));
    node.send(make_prepare(&e, "c"));
    assert!(committed_by(&node, &e.id(), "a"));
    assert_eq!(node.node().chain.commit_index(), last_irreversible);

    // View 7, leader d. The honest producers name E with its prepares.
    for producer in ["b", "c"] {
        node.send(make_view_change_prepared(producer, 7, &e.info(), &["a", "b", "c"]));
    }
    assert_eq!(node.node().current_term, 7);
    // d names something it proves nothing about.
    let (best_prepared, best_prepared_term) = forged(&node, &root, &chain);
    let mut lie = view_change("d", 7);
    lie.best_prepared = best_prepared;
    lie.best_prepared_term = best_prepared_term;
    node.send(signed_view_change(&lie));

    // d's block B of view 7, beside E.
    let b = make_block(&parent, "d", 7);
    assert_ne!(b.id(), e.id());
    node.send_block(&b);
    let prepared = prepared_by(&node, &b.id(), "a");
    // The others prepare B (b and c as they would if they were treated as
    // this node was).
    for producer in ["b", "c", "d"] {
        node.send(make_prepare(&b, producer));
    }
    let result = (prepared || prepared_by(&node, &b.id(), "a"), committed_by(&node, &b.id(), "a"));
    // What the node signed for E stands whatever it did for B.
    assert!(committed_by(&node, &e.id(), "a"));
    if result == (false, false) {
        // The view is not ready, and stays on the block the node saw
        // prepared.
        assert_eq!(node.head_id(), e.id(), "{}", node.sim.describe());
    }
    assert!(!node.failed());
    result
}

/// #2450, the counterexample of the issue: the leader names no block and
/// the highest term there is.
#[test]
fn issue_2450_a_leader_that_names_no_block_does_not_take_a_producer_off_its_committed_block() {
    assert_eq!(
        signs_for_a_sibling_of_its_committed_block(0, |_, _, _| (Checksum256::default(), u32::MAX)),
        (false, false)
    );
    // (any term above the irreversible block's)
    assert_eq!(
        signs_for_a_sibling_of_its_committed_block(0, |_, _, _| (Checksum256::default(), 6)),
        (false, false)
    );
}

/// #2450, the other branch: the leader names an irreversible block the
/// node holds no state for, and a term.
#[test]
fn issue_2450_a_leader_that_names_a_pruned_block_does_not_take_a_producer_off_its_committed_block() {
    for term in [6, u32::MAX] {
        let result = signs_for_a_sibling_of_its_committed_block(2, |node, _, chain| {
            // The first block of view 5 is behind the irreversible block:
            // the node knows its id and has dropped its state.
            let pruned = &chain[0];
            let known = &node.node().chain;
            assert!(known.get_state(&pruned.id()).is_none(), "the state of the block is still held");
            assert_eq!(known.get_block_id(pruned.num()).unwrap(), pruned.id());
            (pruned.id(), term)
        });
        assert_eq!(result, (false, false), "term {term}");
    }
}

/// #2450, the other side of the rule: an honest leader that has prepared
/// nothing in the views since the last irreversible block names that block
/// (or no block) and a term that is not above it. Its view is taken: the
/// node prepares its block.
#[test]
fn issue_2450_an_honest_leader_that_names_no_newer_block_has_its_view() {
    let mut node = SingleNode::new(&["a", "b", "c", "d"]);
    let root = node.head_arg();
    for producer in ["b", "c"] {
        node.send(make_view_change(producer, 7));
    }
    assert_eq!(node.node().current_term, 7);
    // d names no block, in no term.
    node.send(make_view_change("d", 7));
    let block = make_block(&root, "d", 7);
    node.send_block(&block);
    assert!(prepared_by(&node, &block.id(), "a"), "{}", node.sim.describe());
    assert_eq!(node.head_id(), block.id());
}

// ---------------------------------------------------------------------------
// Producers that are killed
// ---------------------------------------------------------------------------

const ABCD: [&str; 4] = ["a", "b", "c", "d"];

/// A BFT producer is killed and started again with its consensus record,
/// the leader included: the three others go on, it catches up, and nothing
/// irreversible is undone (`Sim::check_invariants`).
#[test]
fn bft_a_producer_is_killed_and_restarted_with_its_record() {
    let mut sim = Sim::new(seed_or(41));
    sim.setup(&bft(&ABCD));
    sim.run_for(secs(10));
    for round in 0..4 {
        // the leader in the even rounds, another producer in the odd ones
        let leader = (0..4).find(|&i| sim.is_leader(i)).expect("a leader");
        let victim = if round % 2 == 0 { leader } else { (leader + 1) % 4 };
        sim.crash(victim);
        // three of four are a quorum (after the view change, if it led)
        sim.assert_progress(secs(60), 3);
        sim.restart(victim, Record::Kept);
        sim.connect_all();
        sim.assert_progress(secs(60), 3);
        sim.run_for(secs(5));
        sim.assert_one_head();
    }
}

/// A BFT producer loses its consensus record and waits, as a producer
/// without a record does: it signs nothing until the wait is over and its
/// peers have told it what they hold of it, and the chain goes on without
/// it and then with it.
#[test]
fn bft_a_producer_that_lost_its_record_waits_and_rejoins() {
    let mut sim = Sim::new(seed_or(42));
    sim.setup(&bft(&ABCD));
    sim.run_for(secs(10));
    let victim = 2;
    sim.crash(victim);
    sim.assert_progress(secs(60), 3);
    sim.restart(victim, Record::LostWaits);
    sim.connect_all();
    assert!(sim.node(victim).record_waiting());
    assert!(!sim.node(victim).may_sign_now());
    sim.assert_progress(secs(60), 3);
    assert!(sim.run_until(secs(900), secs(1), |sim| sim.node(victim).may_sign_now()), "{}", sim.describe());
    // With it back, another producer can go: the three that are left are a
    // quorum only if it signs.
    let other = 0;
    sim.crash(other);
    sim.assert_progress(secs(120), 3);
}

/// A forgetful producer: it loses its record and its operator skips the
/// wait. It may sign against what it signed before, so it is the one
/// faulty producer a set of four tolerates: the others stay consistent
/// with each other, and the chain goes on. Many times over, at different
/// moments, the leader included.
#[test]
fn bft_one_forgetful_producer_is_tolerated() {
    let mut sim = Sim::new(seed_or(43));
    sim.setup(&bft(&ABCD));
    sim.run_for(secs(10));
    // Always the same producer: one fault.
    let victim = 1;
    for round in 0..12 {
        // at a random moment of a block, and with some frames on their way
        let when = millis(200 + sim.rng.below(3000));
        sim.run_for(when);
        sim.crash(victim);
        let down = millis(sim.rng.below(4000));
        sim.run_for(down);
        sim.restart(victim, Record::LostSkipsWait);
        sim.connect_all();
        sim.assert_progress(secs(120), 2);
        note(format!("round {round} done"));
    }
    sim.run_for(secs(30));
    sim.assert_one_head();
}

// ---------------------------------------------------------------------------
// A DEFECT THAT THE FUZZER FOUND (`SIM_FUZZ_SEED=1135 SIM_FUZZ_KIND=joint`).
// This test fails, and is kept failing until the node is fixed.
// ---------------------------------------------------------------------------

/// A node is left for good on a fork that the chain has abandoned, though
/// it is sent the blocks that are irreversible and the proof that they are.
///
/// The producers are BFT `{b, c, d, e}`; the node under test, `a`, is in
/// the set `{a, .., g}` that a block proposes. No more than one producer is
/// faulty (`d`, which only stops), and nobody signs anything it may not:
///
/// * `b` leads view 4: block 1, then block 2, which changes the producers.
///   `b`, `c` and `d` prepare block 1, and only `a` sees all three prepares
///   (`d` stops; `b` and `c` each see their own).
/// * View 5 is `c`'s. `b`, `c` and `e` have seen no block prepared and say
///   so; that is a quorum, and `c` rightly builds on the root. `b`, `c`
///   and `e` prepare and commit `c`'s block: it is irreversible.
///
/// `a` holds block 1 as prepared and is on block 2, where the new set is
/// pending. For it, view 5 needs five of the seven new producers as well;
/// but there is no new set on the chain that won, so those never speak, and
/// its own view change (block 1) is above what the leader named. The view
/// never becomes ready for `a`, and `c`'s blocks are "outside current
/// tree" (`ForkDb::insert`): they are stored and never looked at, so the
/// proof of irreversibility that they carry (`commitNum`, and the commits
/// in `auxConsensusData`) is never read.
///
/// The commit messages themselves would move it (with them this test
/// passes: "Setting subtree committed by a quorum of producers"). But a
/// producer sends its commits to the producers (`multicast_producers_after_block`),
/// and on the chain that won `a` is not one: the blocks are all it gets.
/// In the fuzzer's run the node stayed on its fork for 1200 s of a network
/// without faults, connected to every producer, while they made 1200
/// blocks.
///
/// What should hold: a block that a quorum of the producers in force at
/// that block committed is irreversible for every node that is sent the
/// proof, whatever the node has prepared and whatever set is pending on
/// its fork.
///
/// (The C++ `ForkDb::insert` has the same branch; whether the C++ node
/// behaves the same has not been run.)
#[test]
fn defect_a_node_on_an_abandoned_fork_with_a_pending_producer_change_does_not_follow_the_irreversible_chain() {
    let mut node = SingleNode::new(&["b", "c", "d", "e"]);
    let root = node.head_arg();
    for producer in ["b", "c", "d"] {
        node.send(make_view_change(producer, 4));
    }
    let block1 = make_block(&root, "b", 4);
    node.send_block(&block1);
    for producer in ["b", "c", "d"] {
        node.send(make_prepare(&block1, producer));
    }
    let block2 = make_block_trx(&block1, "b", 4, set_producers_trx(&bft(&["a", "b", "c", "d", "e", "f", "g"])));
    node.send_block(&block2);
    assert_eq!(node.head_id(), block2.id(), "the test's premise: a is on the block that changes the producers");

    // View 5: nobody of the quorum has seen a block prepared.
    for producer in ["b", "c", "e"] {
        node.send(make_view_change(producer, 5));
    }
    let other1 = make_block(&root, "c", 5);
    node.send_block(&other1);
    for producer in ["b", "c", "e"] {
        node.send(make_prepare(&other1, producer));
    }
    // (a is not sent the commits themselves)
    // ... and the next blocks say so, the first with the proof.
    let other2 = make_block_confirming(&other1, "c", 5, make_block_confirm(&other1, &["b", "c", "e"], None));
    node.send_block(&other2);
    let other3 = make_block_committing(&other2, "c", 5, &other1);
    node.send_block(&other3);
    node.sim.run_for(secs(60));

    assert!(!node.failed());
    assert_eq!(
        node.sim.nodes[0].commit_index(),
        other1.num(),
        "a has not taken the irreversible block {}: {}",
        other1.num(),
        node.sim.describe()
    );
    assert!(node.node().chain.in_best_chain_id(&other1.id()), "{}", node.sim.describe());
}
