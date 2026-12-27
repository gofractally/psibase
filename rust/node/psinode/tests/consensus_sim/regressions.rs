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
        assert_eq!(
            node.node().chain.commit_index(),
            block.num(),
            "{}",
            node.sim.describe()
        );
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
        node.send(make_view_change_prepared(
            producer,
            7,
            &e.info(),
            &["a", "b", "c"],
        ));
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
    let result = (
        prepared || prepared_by(&node, &b.id(), "a"),
        committed_by(&node, &b.id(), "a"),
    );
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
fn issue_2450_a_leader_that_names_a_pruned_block_does_not_take_a_producer_off_its_committed_block()
{
    for term in [6, u32::MAX] {
        let result = signs_for_a_sibling_of_its_committed_block(2, |node, _, chain| {
            // The first block of view 5 is behind the irreversible block:
            // the node knows its id and has dropped its state.
            let pruned = &chain[0];
            let known = &node.node().chain;
            assert!(
                known.get_state(&pruned.id()).is_none(),
                "the state of the block is still held"
            );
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
    assert!(
        prepared_by(&node, &block.id(), "a"),
        "{}",
        node.sim.describe()
    );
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
        let victim = if round % 2 == 0 {
            leader
        } else {
            (leader + 1) % 4
        };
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
    assert!(
        sim.run_until(secs(900), secs(1), |sim| sim.node(victim).may_sign_now()),
        "{}",
        sim.describe()
    );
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
// A node on a fork that the producers left: gofractally/psibase#2468 (found
// by the fuzzer: `SIM_FUZZ_SEED=1135 SIM_FUZZ_KIND=joint`).
//
// The producers are BFT `{b, c, d, e}`; the node under test, `a`, is in
// the set `{a, .., g}` that a block proposes. No more than one producer is
// faulty (`d`, which only stops), and nobody signs anything it may not:
//
// * `b` leads view 4: block 1, then block 2, which changes the producers.
//   `b`, `c` and `d` prepare block 1, and only `a` sees all three prepares
//   (`d` stops; `b` and `c` each see their own).
// * View 5 is `c`'s. `b`, `c` and `e` have seen no block prepared and say
//   so; that is a quorum, and `c` rightly builds on the root. `b`, `c`
//   and `e` prepare and commit `c`'s block: it is irreversible.
//
// `a` holds block 1 as prepared and is on block 2, where the new set is
// pending. For it, view 5 needs five of the seven new producers as well;
// but there is no new set on the chain that won, so those never speak, and
// its own view change (block 1) is above what the leader named. The view
// never becomes ready for `a`, and `c`'s blocks are "outside current tree"
// (`ForkDb::insert`): stored, and not candidates for the head. `a` is sent
// no commit messages: a producer sends those to the producers, and on the
// chain that won `a` is not one. The blocks are all it gets.
//
// Before, the proof of irreversibility in those blocks was verified and
// then had no effect (`validate_aux_consensus_data` did not move the
// subtree as `on_commit` does): the node stayed on its fork, in the
// fuzzer's run for 1200 s of a network without faults, connected to every
// producer.
// ---------------------------------------------------------------------------

struct LeftFork {
    node: SingleNode,
    /// `b`'s blocks of view 4, the second of which changes the producers.
    block1: TestBlock,
    block2: TestBlock,
    /// `c`'s block of view 5 on the root, prepared by `b`, `c` and `e`.
    other1: TestBlock,
}

fn left_fork() -> LeftFork {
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
    let block2 = make_block_trx(
        &block1,
        "b",
        4,
        set_producers_trx(&bft(&["a", "b", "c", "d", "e", "f", "g"])),
    );
    node.send_block(&block2);
    assert_eq!(
        node.head_id(),
        block2.id(),
        "the test's premise: a is on the block that changes the producers"
    );

    // View 5: nobody of the quorum has seen a block prepared.
    for producer in ["b", "c", "e"] {
        node.send(make_view_change(producer, 5));
    }
    let other1 = make_block(&root, "c", 5);
    node.send_block(&other1);
    for producer in ["b", "c", "e"] {
        node.send(make_prepare(&other1, producer));
    }
    assert_eq!(
        node.head_id(),
        block2.id(),
        "the test's premise: the view is not ready for a"
    );
    assert!(
        node.node().chain.get_state(&other1.id()).is_some(),
        "c's block is kept"
    );
    LeftFork {
        node,
        block1,
        block2,
        other1,
    }
}

/// A block that a quorum of the producers in force at that block
/// committed is irreversible for a node that is sent the proof in a later
/// block, whatever the node has prepared and whatever set is pending on
/// its fork: it leaves its fork for it.
#[test]
fn a_node_on_a_fork_the_producers_left_follows_the_proof_of_irreversibility_in_a_block() {
    let LeftFork {
        mut node,
        block1,
        block2,
        other1,
    } = left_fork();
    let irreversible = node.sim.nodes[0].commit_index();
    // (a is not sent the commits themselves)
    let other2 = make_block_confirming(
        &other1,
        "c",
        5,
        make_block_confirm(&other1, &["b", "c", "e"], None),
    );
    node.send_block(&other2);
    assert!(!node.failed());
    assert_eq!(
        node.sim.nodes[0].commit_index(),
        other1.num(),
        "{}",
        node.sim.describe()
    );
    assert!(node.sim.nodes[0].commit_index() > irreversible);
    assert_eq!(node.head_id(), other2.id());
    // The fork it left is dropped.
    for gone in [&block1, &block2] {
        assert!(
            node.node().chain.get_state(&gone.id()).is_none(),
            "block {} of the fork is kept",
            gone.num()
        );
    }
    // It goes on with the chain.
    let other3 = make_block_committing(&other2, "c", 5, &other1);
    node.send_block(&other3);
    assert_eq!(node.head_id(), other3.id());
    node.sim.run_for(secs(60));
    assert!(!node.failed());
}

/// What does not move it: blocks on the other fork that only say that a
/// block is irreversible (a BFT header's `commitNum` proves nothing), and
/// proofs that are not a quorum's.
///
/// The block that then moves it is one more block of c's, of view 5 on
/// the same block, with a proof of a quorum. The blocks before it that
/// only said so, or came with a proof that is none, are blocks like any
/// other once what they build on is irreversible: the head is then one of
/// the blocks of that view the node holds on the irreversible block.
/// Which one is by their ids (`BlockHeaderState::order`), and the ids are
/// not the same everywhere (the chain's first block holds
/// `MockTransact.wasm`, which is the C++ build's where
/// `PSINODE_CPP_BUILD` names one): what is held to is the property, not
/// an order of ids.
#[test]
fn a_node_on_a_fork_the_producers_left_is_not_moved_without_a_proof_of_a_quorum() {
    let LeftFork {
        mut node,
        block2,
        other1,
        ..
    } = left_fork();
    let irreversible = node.sim.nodes[0].commit_index();
    // What the node holds on `other1` in view 5.
    let mut children: Vec<Checksum256> = Vec::new();
    let stays = |node: &mut SingleNode, children: &[Checksum256], what: &str| {
        node.sim.run_for(secs(1));
        assert!(!node.failed(), "{what}");
        assert_eq!(
            node.head_id(),
            block2.id(),
            "{what}: {}",
            node.sim.describe()
        );
        assert_eq!(node.sim.nodes[0].commit_index(), irreversible, "{what}");
        for id in children {
            assert_eq!(
                node.node().chain.get_block_data(id).unwrap(),
                None,
                "{what}: consensus data is stored"
            );
        }
    };

    // The header alone.
    let claims = make_block_committing(&other1, "c", 5, &other1);
    node.send_block(&claims);
    children.push(claims.id());
    stays(&mut node, &children, "a header that says so");

    // Two of four producers; one producer three times; the producer that
    // stopped is not one of them, and neither are producers of the set
    // that is pending on a's own fork only.
    // (The proof is not part of a block's id: each block here is another
    // one, by its time. No more than 30 s later, or the node would wait
    // for the block's time before it takes it: gofractally/psibase#2591.)
    let later = |block: &TestBlock, by: u32| {
        let mut block = block.clone();
        block.block.block.header.time =
            psibase::BlockTime::from_ticks(block.block.block.header.time.ticks() + by);
        block
    };
    let mut n = 0;
    for (signers, what) in [
        (&["b", "c"][..], "two commits"),
        (&["c", "c", "c"][..], "one producer three times"),
        (&["b", "b", "c"][..], "two producers, one twice"),
        (&["a", "f", "g"][..], "the producers that a's fork proposes"),
        (&["b", "c", "x"][..], "an account that is no producer"),
    ] {
        // (Each is kept, without its proof, so each is one more block of
        // this view and height.)
        n += 1;
        let fake = later(
            &make_block_confirming(&other1, "c", 5, make_block_confirm(&other1, signers, None)),
            n,
        );
        node.send_block(&fake);
        children.push(fake.id());
        stays(&mut node, &children, what);
        // (The block is taken without the proof, gofractally/psibase#2504;
        // until that rule it was refused.)
        let held = node
            .node()
            .chain
            .get(&fake.id())
            .unwrap()
            .map(|stored| stored.block.auxConsensusData.clone());
        assert_eq!(
            held,
            Some(None),
            "{what}: the block is not held, or held with the proof"
        );
    }

    // A proof of a quorum for a block that a does not have.
    let unknown = later(&make_block(&other1, "c", 5), 10);
    let child = make_block_confirming(
        &unknown,
        "c",
        5,
        make_block_confirm(&unknown, &["b", "c", "e"], None),
    );
    node.send_block(&child);
    stays(&mut node, &children, "a block on a block it does not have");
    assert!(node.node().chain.get_state(&child.id()).is_none());

    // And then the real one moves it.
    let real = later(
        &make_block_confirming(
            &other1,
            "c",
            5,
            make_block_confirm(&other1, &["b", "c", "e"], None),
        ),
        20,
    );
    node.send_block(&real);
    children.push(real.id());
    assert!(!node.failed());
    assert_eq!(
        node.sim.nodes[0].commit_index(),
        other1.num(),
        "{}",
        node.sim.describe()
    );
    // The blocks on the irreversible one are kept, none with consensus
    // data but the one that proved it, and the head is one of them.
    for kept in &children {
        assert!(
            node.node().chain.get_state(kept).is_some(),
            "{}",
            node.sim.describe()
        );
        if *kept != real.id() {
            assert_eq!(
                node.node().chain.get_block_data(kept).unwrap(),
                None,
                "{}",
                node.sim.describe()
            );
        }
    }
    assert!(
        children.contains(&node.head_id()),
        "the head is none of the blocks held on the irreversible one: {}",
        node.sim.describe()
    );
}

/// What a node keeps of forks it is not on. A block is kept only if it is
/// on a block the node has, at or above its irreversible block, and is by
/// the leader of its view; and all of them go when a block of their height
/// is irreversible. (Between two irreversible blocks their number is not
/// limited, on the node's own fork or off it, and this was so before: each
/// one takes the signature of the producer that leads the block's view.)
#[test]
fn blocks_outside_the_tree_are_dropped_when_the_chain_passes_them() {
    let LeftFork {
        mut node,
        block1,
        block2,
        other1,
    } = left_fork();
    // Blocks of the other fork: `c`'s, of its view.
    let mut kept = vec![other1.clone()];
    let mut tip = other1.clone();
    for _ in 0..20 {
        tip = make_block(&tip, "c", 5);
        node.send_block(&tip);
        assert!(node.node().chain.get_state(&tip.id()).is_some());
        kept.push(tip.clone());
    }
    assert_eq!(node.head_id(), block2.id());
    // Not kept: a block by a producer that does not lead its view.
    let not_the_leader = make_block(&other1, "e", 5);
    node.send_block(&not_the_leader);
    assert!(
        node.node().chain.get_state(&not_the_leader.id()).is_none(),
        "a block that is not by the leader of its view is kept"
    );
    // Kept, and no head: a block of a view that nobody has entered.
    let far_view = make_block(&other1, "c", 4_000_001);
    node.send_block(&far_view);
    assert_eq!(node.head_id(), block2.id());
    kept.push(far_view);

    // The node's own fork becomes irreversible (`e` prepares too, and
    // three commit): everything on the other one goes.
    node.send(make_prepare(&block1, "e"));
    for producer in ["b", "d", "e"] {
        node.send(make_commit(&block1, producer));
    }
    assert!(!node.failed());
    assert_eq!(
        node.sim.nodes[0].commit_index(),
        block1.num(),
        "{}",
        node.sim.describe()
    );
    // (they are let go at the next change of the head)
    let block3 = make_block(&block2, "b", 4);
    node.send_block(&block3);
    assert_eq!(node.head_id(), block3.id());
    for block in &kept {
        assert!(
            node.node().chain.get_state(&block.id()).is_none(),
            "block {} of the other fork is kept",
            block.num()
        );
    }
}

// ---------------------------------------------------------------------------
// A proof of irreversibility stays with its block: gofractally/psibase#2469
// (found by the fuzzer: `SIM_FUZZ_SEED=1131 SIM_FUZZ_KIND=joint`).
// ---------------------------------------------------------------------------

/// The block that ends a change of the producers must carry the proof that
/// the block that began it is irreversible (`needs_irreversible_signature`;
/// a node that is sent it without refuses it, "Missing irreversibility
/// proof", and closes the connection). A node that has verified the proof,
/// or made it, keeps it in its database with the block from that moment
/// (`ForkDb::keep_block_proof`) and reads it back when it starts
/// (`ForkDb::new`): what it has sent with a proof it never sends without.
///
/// Here every producer that has the block is stopped while the block is
/// not yet irreversible, and started again (nobody is byzantine). `e`, a
/// producer of the new set that was not connected, and `z`, a node that
/// joins later still, take the chain from them past that block.
///
/// Before, the proof was written when the block became irreversible, from
/// the copy in memory, which a node that had been stopped in between did
/// not have: it sent the block without its proof for good.
#[test]
fn a_block_that_ends_a_producer_change_keeps_its_proof_when_every_node_that_has_it_is_restarted() {
    let mut sim = Sim::new(seed_or(41));
    sim.default_latency = millis(200);
    sim.setup(&bft(&["a", "b", "c", "d"]));
    sim.run_for(secs(3));
    let producing = sim.producing().expect("a leader");
    sim.set_producers(producing, &bft(&["a", "b", "c", "e"]));
    // Until every node is on the block that ends the change and none has
    // it irreversible.
    let old = 4;
    let caught = sim.run_until(secs(30), millis(50), |sim| {
        (0..old).all(|i| {
            let chain = &sim.node(i).chain;
            let head = chain.get_head_state();
            head.needs_irreversible_signature() && chain.commit_index() < head.block_num()
        })
    });
    assert!(caught, "the test's premise: {}", sim.describe());
    let ends = sim.nodes[0].head();
    for i in 0..old {
        sim.crash(i);
    }
    for i in 0..old {
        sim.restart(i, Record::Kept);
        // It has the block, with its proof.
        assert_eq!(
            sim.node(i).chain.held_block_has_proof(&ends.blockId),
            Some(true),
            "{}",
            sim.nodes[i].name
        );
    }
    let e = sim.add("e");
    sim.connect_all();
    sim.run_for(secs(60));
    let follows = |sim: &Sim, index: usize| {
        let head = sim.nodes[0].head().header.blockNum;
        assert!(
            sim.nodes[index].head().header.blockNum + 5 >= head
                && sim.has_peers(index)
                && head > ends.header.blockNum + 20,
            "{} does not follow the chain: {}",
            sim.nodes[index].name,
            sim.describe()
        );
    };
    follows(&sim, e);
    // The block is irreversible and out of memory by now: a node that
    // joins is sent it from the block log, with a proof still.
    assert!(sim.nodes[0].commit_index() > ends.header.blockNum);
    for i in 0..old {
        sim.crash(i);
        sim.restart(i, Record::Kept);
    }
    let z = sim.add("z");
    sim.connect_all();
    sim.run_for(secs(60));
    follows(&sim, z);
    follows(&sim, e);
}

/// A block's id does not cover its proof of irreversibility: the same
/// block is sent with one and without. A node that holds a block without
/// takes the proof from a copy that has it, verifies it and acts on it as
/// if it had come with the block; a proof that does not verify changes
/// nothing; and a copy without a proof takes nothing from a block that the
/// node holds with one.
#[test]
fn a_proof_that_comes_with_a_later_copy_of_a_block_is_taken() {
    let LeftFork {
        mut node,
        block2,
        other1,
        ..
    } = left_fork();
    let irreversible = node.sim.nodes[0].commit_index();
    // c's next block, which says that other1 is irreversible: without the
    // proof, with a proof of two producers, with the proof.
    let without = make_block_committing(&other1, "c", 5, &other1);
    let forged = make_block_confirming(
        &other1,
        "c",
        5,
        make_block_confirm(&other1, &["b", "c"], None),
    );
    let with = make_block_confirming(
        &other1,
        "c",
        5,
        make_block_confirm(&other1, &["b", "c", "e"], None),
    );
    assert_eq!(without.id(), with.id(), "the test's premise: one block");
    assert_eq!(without.id(), forged.id());
    let id = with.id();

    node.send_block(&without);
    assert_eq!(node.node().chain.held_block_has_proof(&id), Some(false));
    assert_eq!(node.head_id(), block2.id());

    node.send_block(&forged);
    assert!(!node.failed());
    assert_eq!(
        node.node().chain.held_block_has_proof(&id),
        Some(false),
        "a proof that does not verify was kept"
    );
    assert_eq!(node.head_id(), block2.id());
    assert_eq!(node.sim.nodes[0].commit_index(), irreversible);

    node.send_block(&with);
    assert!(!node.failed());
    assert_eq!(
        node.sim.nodes[0].commit_index(),
        other1.num(),
        "{}",
        node.sim.describe()
    );
    assert_eq!(node.head_id(), id);
    assert_eq!(node.node().chain.held_block_has_proof(&id), Some(true));

    // The reverse: the copy without, and the forged one, again.
    node.send_block(&without);
    node.send_block(&forged);
    assert!(!node.failed());
    assert_eq!(
        node.node().chain.held_block_has_proof(&id),
        Some(true),
        "the proof was replaced"
    );
    assert_eq!(node.head_id(), id);
}

/// THE FIRST BLOCK'S OWN DOOR ASKS WHAT EVERY BLOCK IS ASKED OF A
/// TRANSACTION WITH NO CLAIM (doc/consensus/claims-build.md, 4.3, B1): it
/// states the budget 0. A boot transaction has no proof, and the door
/// asked nothing more: one that stated a budget went into the first block,
/// which every node that executes it refuses by that rule. The boot is
/// refused with the rule's text, and no block is made.
#[test]
fn a_boot_transaction_with_no_claim_states_the_budget_0() {
    let producers = cft(&["a"]);
    // The boot with its last transaction stating `budget`: why it was
    // refused, and how many blocks the node made
    let boot = |budget: u16| {
        let mut sim = Sim::new(seed_or(43));
        sim.add_producers(&producers);
        let before = sim.nodes[0].head().header.blockNum;
        let mut transactions = make_boot(&producers);
        let last = transactions.len() - 1;
        transactions[last] = stating(&transactions[last], budget);
        let refused = sim.try_boot_of(0, transactions);
        (refused, sim.nodes[0].head().header.blockNum - before)
    };
    assert_eq!(
        boot(1),
        (
            Some("a transaction with no claim states the budget 0".to_string()),
            0
        )
    );
    assert_eq!(boot(0), (None, 1));
}

/// A node whose vault an admin unlocked boots only a chain whose producers
/// each sign with a key: a chain whose producers have no key is a test
/// chain. A test node (`--insecure-test-mode`) boots any chain, and a node
/// that never made a vault is not asked (every other test here).
#[test]
fn a_keyless_chain_is_booted_by_a_test_node_only() {
    let producers = cft(&["a"]);
    let boot = |development: bool| {
        let mut sim = Sim::new(seed_or(41));
        sim.add_producers(&producers);
        let directory = tempfile::tempdir().unwrap();
        let mut vault = psinode_vault::NodeVault::open(directory.path()).unwrap();
        if development {
            vault
                .unlock_for_development(&psinode_vault::INSECURE_TEST_SECRET)
                .unwrap();
        } else {
            vault
                .unlock_with_secret(b"an admin's passkey", "admin", &[7; 32])
                .unwrap();
        }
        *sim.node(0).chain.system_context().vault.borrow_mut() =
            Some(std::sync::Arc::new(std::sync::Mutex::new(vault)));
        sim.try_boot(0, &producers)
    };
    assert_eq!(
        boot(false).as_deref(),
        Some("the boot gives producer a no block signing key: only a test node (--insecure-test-mode) boots such a chain")
    );
    assert_eq!(boot(true), None);
}
