//! gofractally/psibase#2679: the view change of a producer that joins a BFT
//! set.
//!
//! A node that is not a producer is sent no prepares of its own: the
//! producers send them to each other. What it holds of a block's prepares
//! is what the peer that sent it the block held at that moment
//! (`post_send_block`), from the leader its own and no more. It learns that
//! a block is irreversible from the proof a later block carries (the
//! commits of a quorum), and `validate_aux_consensus_data` then makes that
//! block its `best_prepared`. When a block puts the node in the next set it
//! announces its view at once, and the view change names that block as
//! prepared. A view change that names a block must carry the prepares of a
//! quorum of the block's producers (`validate_view_change` at every peer).

use crate::harness::*;
use psibase::Checksum256;
use psinode_native::fork_db::ConsensusAlgorithm;
use psinode_net::{Message, ViewChangeMessage};
use std::collections::BTreeSet;

/// The producers before and after, in the order of their account numbers:
/// the joiner (`b`) is the second of the new set, and the one that leaves
/// (`e`) is the last of the old one and the leader of view 3, as `rc` and
/// `cb` are in the run of the issue (`[ra,rb,ca,cb]` to `[ra,rc,rb,ca]`).
const BEFORE: [&str; 4] = ["a", "c", "d", "e"];
const AFTER: [&str; 4] = ["a", "b", "c", "d"];
const JOINER: &str = "b";

fn invalid_view_changes() -> Vec<String> {
    warnings("invalid view change")
}

/// The view changes that `producer` sent the scripted peer.
fn view_changes_of(node: &SingleNode, producer: &str) -> Vec<ViewChangeMessage> {
    node.sim.puppets[0]
        .received
        .iter()
        .filter_map(|(_, message)| match message {
            Message::ViewChange(signed) => signed.unpack().ok(),
            _ => None,
        })
        .filter(|view_change| view_change.producer == account(producer))
        .collect()
}

/// Every view change either names no block or carries the prepares of a
/// quorum of the producers of the block it names.
fn assert_proven(node: &SingleNode, sent: &[ViewChangeMessage]) {
    for view_change in sent {
        // No block, term 0, no prepares: claims nothing.
        if view_change.best_prepared == Checksum256::default()
            && view_change.best_prepared_term == 0
            && view_change.prepares.is_empty()
        {
            continue;
        }
        let state = node
            .node()
            .chain
            .get_state(&view_change.best_prepared)
            .unwrap_or_else(|| {
                panic!("a view change names a block the node does not have: {view_change:?}")
            });
        let signers: BTreeSet<_> = view_change
            .prepares
            .iter()
            .map(|confirm| confirm.producer)
            .filter(|producer| state.producers.get_claim(*producer).is_some())
            .collect();
        assert!(
            signers.len() >= state.producers.threshold(),
            "the view change of {} for view {} names block {} as prepared in view {} with the prepares of {} of its producers; a quorum is {} of {}",
            view_change.producer,
            view_change.term,
            state.block_num(),
            view_change.best_prepared_term,
            signers.len(),
            state.producers.threshold(),
            state.producers
        );
        // The second list, where the block has a BFT next set: the peers
        // ask it too (`validate_view_change`).
        let next_bft = state
            .next_producers
            .as_ref()
            .filter(|next| next.algorithm == ConsensusAlgorithm::Bft);
        match (next_bft, &view_change.nextPrepares) {
            (Some(next), Some(next_prepares)) => {
                let signers: BTreeSet<_> = next_prepares
                    .iter()
                    .map(|confirm| confirm.producer)
                    .filter(|producer| next.get_claim(*producer).is_some())
                    .collect();
                assert!(
                    signers.len() >= next.threshold(),
                    "the view change of {} for view {} names block {} as prepared with the prepares of {} of the next producers; a quorum is {} of {}",
                    view_change.producer,
                    view_change.term,
                    state.block_num(),
                    signers.len(),
                    next.threshold(),
                    next
                );
            }
            (None, None) => {}
            _ => panic!("the second list of prepares is there or not as the block has a BFT next set or not: {view_change:?}"),
        }
    }
}

/// The joiner follows a chain whose leader, `e`, sends it three blocks of
/// view 3 and its own prepare of the first, as a leader does. The third
/// block proves the first irreversible (the commits of `a`, `c` and `d`)
/// and starts the change that makes the joiner a producer.
///
/// Fails if the joiner signs a view change that its peers refuse: one
/// that names a block as prepared in a view without the prepares of a
/// quorum of that block's producers. A real node that follows the joiner
/// is the peer here, and what it says of the view change is read too.
#[test]
fn the_view_change_of_a_joining_producer_is_valid_at_its_peers() {
    let mut node = SingleNode::named(JOINER, &BEFORE);
    node.add_client();
    let boot = node.head_arg();
    let block1 = make_block(&boot, "e", 3);
    let block2 = make_block(&block1, "e", 3);
    let block3 = make_block_with(
        &block2,
        "e",
        3,
        BlockOptions {
            transactions: vec![set_producers_trx(&bft(&AFTER))],
            commit_num: Some(block1.num()),
            confirm: Some(make_block_confirm(&block1, &["a", "c", "d"], None)),
            ..Default::default()
        },
    );
    node.send_block(&block1);
    node.send(make_prepare(&block1, "e"));
    node.send_block(&block2);
    assert!(
        view_changes_of(&node, JOINER).is_empty(),
        "the joiner is not a producer yet"
    );
    node.send_block(&block3);
    node.sim.run_for(secs(1));
    assert_eq!(node.head_id(), block3.id(), "{}", node.sim.describe());
    assert_eq!(
        node.client_head_id(),
        block3.id(),
        "{}",
        node.sim.describe()
    );

    let sent = view_changes_of(&node, JOINER);
    assert!(
        !sent.is_empty(),
        "the joiner did not announce its view when block 3 made it a producer\n{}",
        node.sim.describe()
    );
    assert_proven(&node, &sent);
    let refused = invalid_view_changes();
    assert!(
        refused.is_empty(),
        "a peer refused the joiner's view change:\n{}",
        refused.join("\n")
    );
}

/// The same change among real nodes, nothing scripted: four producers and
/// a node that follows them and joins. The joiner's one peer is the leader
/// (`a`, view 0), so the prepares it is sent with a block are the leader's
/// own. (With all five connected to each other every peer sends it the
/// block with the prepares it holds by then, they add up to a quorum, and
/// its view change names a block it can prove: that run has no fault.)
///
/// Fails if any node logs a view change as invalid during the change.
#[test]
fn no_view_change_is_refused_while_a_producer_joins() {
    let mut sim = Sim::new(seed_or(2679));
    sim.add_all(&BEFORE);
    sim.connect_all();
    let joiner = sim.add(JOINER);
    sim.connect(0, joiner);
    sim.boot(0, &bft(&BEFORE));
    sim.run_for(secs(15));
    sim.assert_progress(secs(10), 2);
    let before = invalid_view_changes();
    assert!(
        before.is_empty(),
        "before the change:\n{}",
        before.join("\n")
    );

    sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
    let leader = sim.producing().expect("a block is being built");
    sim.set_producers(leader, &bft(&AFTER));
    let ended = sim.run_until(secs(60), millis(500), |sim| {
        let state = sim.node(joiner).chain.get_head_state();
        state.next_producers.is_none() && state.producers.get_claim(account(JOINER)).is_some()
    });
    assert!(ended, "the change did not end:\n{}", sim.describe());
    sim.assert_progress(secs(10), 2);

    let refused = invalid_view_changes();
    assert!(
        refused.is_empty(),
        "a view change was refused during the change:\n{}",
        refused.join("\n")
    );
}

/// The leader's case. Producer `a` of `[a,b,c,d]` has the first block's
/// irreversibility from the proof in the third and holds no prepare of it
/// but its own; then the others go to view 8, which `a` leads, and their
/// view changes name the first block with its prepares.
///
/// Fails if `a` signs a view change it cannot prove, if a view change is
/// refused, or if `a` does not go on to lead the view on top of the blocks
/// it has (a leader that named nothing and took no proof from the others
/// would never have a view that is ready).
#[test]
fn a_leader_that_learned_of_a_commit_from_a_block_names_what_it_can_prove() {
    let mut node = SingleNode::new(&["a", "b", "c", "d"]);
    let boot = node.head_arg();
    let block1 = make_block(&boot, "b", 5);
    let block2 = make_block(&block1, "b", 5);
    let block3 = make_block_confirming(
        &block2,
        "b",
        5,
        make_block_confirm(&block1, &["b", "c", "d"], None),
    );
    // (view 5, which b leads, is ready at a: a executes the blocks as
    // they come and signs its own prepares)
    for producer in ["b", "c"] {
        node.send(make_view_change(producer, 5));
    }
    node.send_block(&block1);
    node.send_block(&block2);
    node.send_block(&block3);
    assert_eq!(node.head_id(), block3.id(), "{}", node.sim.describe());
    assert_eq!(
        node.sim.nodes[0].commit_index(),
        block1.num(),
        "{}",
        node.sim.describe()
    );

    for producer in ["b", "c", "d"] {
        node.send(make_view_change_prepared(
            producer,
            8,
            &block1.info(),
            &["b", "c", "d"],
        ));
    }
    node.sim.run_for(secs(6));

    let sent: Vec<_> = view_changes_of(&node, "a")
        .into_iter()
        .filter(|view_change| view_change.term == 8)
        .collect();
    assert!(
        !sent.is_empty(),
        "a did not announce view 8\n{}",
        node.sim.describe()
    );
    assert_proven(&node, &sent);
    let refused = invalid_view_changes();
    assert!(
        refused.is_empty(),
        "a view change was refused:\n{}",
        refused.join("\n")
    );
    let last = sent.last().expect("not empty");
    assert_eq!(
        last.best_prepared,
        block1.id(),
        "with the others' prepares a names the block: {last:?}"
    );
    let head = node.head();
    assert!(
        head.header.blockNum > block3.num()
            && head.header.producer == account("a")
            && head.header.term == 8
            && node.node().chain.get_block_id(block3.num()).unwrap() == block3.id(),
        "a does not lead view 8 on top of block {}: its head is block {} of {} in view {}\n{}",
        block3.num(),
        head.header.blockNum,
        head.header.producer,
        head.header.term,
        node.sim.describe()
    );
}

/// During the change the peers ask two lists of prepares for a block: its
/// producers' and the next set's. The joiner is sent a block of the joint
/// phase with the prepares of `c`, `d` and `e`: a quorum of `[a,c,d,e]`,
/// and two of `[a,b,c,d]`. The block after it proves that one
/// irreversible, and the joiner announces its view again.
///
/// Fails if the joiner tests the first list alone: it would name the
/// block, and its peers refuse the view change for the second list.
#[test]
fn a_joining_producer_tests_both_lists_of_prepares() {
    let mut node = SingleNode::named(JOINER, &BEFORE);
    node.add_client();
    let boot = node.head_arg();
    let block1 = make_block(&boot, "e", 3);
    let block2 = make_block(&block1, "e", 3);
    let start = make_block_with(
        &block2,
        "e",
        3,
        BlockOptions {
            transactions: vec![set_producers_trx(&bft(&AFTER))],
            commit_num: Some(block1.num()),
            confirm: Some(make_block_confirm(&block1, &["a", "c", "d"], None)),
            ..Default::default()
        },
    );
    let joint = make_block(&start, "e", 3);
    let proving = make_block_confirming(
        &joint,
        "e",
        3,
        make_block_confirm(&joint, &["a", "c", "d"], Some(&["a", "c", "d"])),
    );
    for block in [&block1, &block2, &start, &joint] {
        node.send_block(block);
    }
    for producer in ["c", "d", "e"] {
        node.send(make_prepare(&joint, producer));
    }
    let before = view_changes_of(&node, JOINER).len();
    node.send_block(&proving);
    node.sim.run_for(secs(1));
    assert_eq!(node.head_id(), proving.id(), "{}", node.sim.describe());

    // What the case rests on: the joiner knows the joint block is
    // irreversible and holds a quorum of the first list only.
    let state = node
        .node()
        .chain
        .get_state(&joint.id())
        .expect("the joint block")
        .clone();
    assert!(state.next_producers.is_some(), "a block of the joint phase");
    assert_eq!(node.node().bft.best_prepared, state.order());
    let held: BTreeSet<_> = node.node().bft.confirmations[&joint.id()]
        .prepares
        .iter()
        .map(|prepare| prepare.unpack().expect("a prepare").producer)
        .collect();
    assert_eq!(held, accounts(&["c", "d", "e"]).into_iter().collect());

    let sent = view_changes_of(&node, JOINER);
    assert!(
        sent.len() > before,
        "the joiner did not announce its view again at the block\n{}",
        node.sim.describe()
    );
    assert_proven(&node, &sent);
    let refused = invalid_view_changes();
    assert!(
        refused.is_empty(),
        "a peer refused the joiner's view change:\n{}",
        refused.join("\n")
    );
}

/// The other side of the rule: a block this producer has itself seen
/// prepared is named, with its prepares, also when they are in its record
/// and not in memory. `a` sees the first block prepared by `a`, `b` and
/// `c`, signs its commit, and is restarted with its record. Then the
/// others go to view 6.
///
/// Fails if `a`'s view change for view 6 does not name the block with
/// the prepares of a quorum: a producer that named nothing after a
/// restart would let a view start below a block it has signed a commit
/// for (a rule that tests the prepares in memory alone does that).
#[test]
fn a_restarted_producer_names_the_block_it_committed() {
    let mut node = SingleNode::new(&["a", "b", "c", "d"]);
    let boot = node.head_arg();
    let block1 = make_block(&boot, "b", 5);
    for producer in ["b", "c"] {
        node.send(make_view_change(producer, 5));
    }
    node.send_block(&block1);
    for producer in ["b", "c"] {
        node.send(make_prepare(&block1, producer));
    }
    let signed_commit = node
        .node()
        .bft
        .confirmations
        .get(&block1.id())
        .is_some_and(|info| {
            info.commits
                .iter()
                .any(|commit| commit.unpack().is_ok_and(|c| c.producer == account("a")))
        });
    assert!(
        signed_commit,
        "a has not signed a commit for block 1\n{}",
        node.sim.describe()
    );

    node.sim.crash(0);
    node.sim.restart(0, Record::Kept);
    node.sim.settle();
    assert!(
        !node.node().bft.confirmations.contains_key(&block1.id()),
        "the prepares are in the record only"
    );
    for producer in ["b", "c", "d"] {
        node.send(make_view_change(producer, 6));
    }
    node.sim.run_for(secs(1));

    let sent: Vec<_> = view_changes_of(&node, "a")
        .into_iter()
        .filter(|view_change| view_change.term == 6)
        .collect();
    assert!(
        !sent.is_empty(),
        "a did not announce view 6\n{}",
        node.sim.describe()
    );
    for view_change in &sent {
        assert_eq!(
            view_change.best_prepared,
            block1.id(),
            "a signed a commit for block {} and names it afterwards: {view_change:?}",
            block1.num()
        );
    }
    assert_proven(&node, &sent);
}

fn producers_of(confirms: &[psinode_net::ProducerConfirm]) -> Vec<psibase::AccountNumber> {
    confirms.iter().map(|confirm| confirm.producer).collect()
}

/// A producer's own certificate for a block of the joint phase, after a
/// restart. `d` of `[a,c,d,e]` (next set `[a,b,c,d]`) sees the joint block
/// prepared by `a`, `c` and itself, a quorum of both sets, records that
/// and signs its commit. It is restarted, and a peer that holds the
/// prepares of `a`, `c` and `e` sends it those: in memory `d` now has
/// three of the first set and two of the next. Then the others go to
/// view 4.
///
/// Fails if `d`'s view change does not name the block (a producer that
/// has signed a commit for a block and names nothing lets a view start
/// below it), if it does not carry the recorded prepares (the ones in
/// memory do not prove the block to the next set), or if the record no
/// longer holds the quorum afterwards (it must never be replaced by
/// less).
#[test]
fn a_restarted_producer_keeps_its_proof_of_a_joint_block() {
    let mut node = SingleNode::named("d", &BEFORE);
    let boot = node.head_arg();
    let enter = |node: &mut SingleNode, view| {
        for producer in ["e", "a", "c"] {
            node.send(make_view_change(producer, view));
        }
    };
    enter(&mut node, 3);
    let block1 = make_block(&boot, "e", 3);
    let start = make_block_trx(&block1, "e", 3, set_producers_trx(&bft(&AFTER)));
    let joint = make_block(&start, "e", 3);
    node.send_block(&block1);
    node.send_block(&start);
    enter(&mut node, 3);
    node.send_block(&joint);
    enter(&mut node, 3);
    for producer in ["a", "c"] {
        node.send(make_prepare(&joint, producer));
    }
    assert_eq!(node.head_id(), joint.id(), "{}", node.sim.describe());
    assert!(
        node.node()
            .chain
            .get_state(&joint.id())
            .expect("the joint block")
            .next_producers
            .is_some(),
        "a block of the joint phase"
    );
    let signed_commit = node
        .node()
        .bft
        .confirmations
        .get(&joint.id())
        .is_some_and(|info| {
            info.commits
                .iter()
                .any(|commit| commit.unpack().is_ok_and(|c| c.producer == account("d")))
        });
    assert!(
        signed_commit,
        "d has not signed a commit for the joint block\n{}",
        node.sim.describe()
    );
    assert!(
        node.sim.nodes[0].commit_index() < joint.num(),
        "d does not know the block irreversible"
    );
    let quorum = accounts(&["a", "c", "d"]);
    assert_eq!(producers_of(&node.node().cft.record.proof_prepares), quorum);

    node.sim.crash(0);
    node.sim.restart(0, Record::Kept);
    node.sim.settle();
    for producer in ["a", "c", "e"] {
        node.send(make_prepare(&joint, producer));
    }
    let held: BTreeSet<_> = node.node().bft.confirmations[&joint.id()]
        .prepares
        .iter()
        .map(|prepare| prepare.unpack().expect("a prepare").producer)
        .collect();
    assert_eq!(held, accounts(&["a", "c", "e"]).into_iter().collect());

    enter(&mut node, 4);
    node.sim.run_for(secs(1));
    let sent: Vec<_> = view_changes_of(&node, "d")
        .into_iter()
        .filter(|view_change| view_change.term == 4)
        .collect();
    assert!(
        !sent.is_empty(),
        "d did not announce view 4\n{}",
        node.sim.describe()
    );
    for view_change in &sent {
        assert_eq!(
            view_change.best_prepared,
            joint.id(),
            "d signed a commit for block {} and names it afterwards: {view_change:?}",
            joint.num()
        );
        assert_eq!(
            (
                producers_of(&view_change.prepares),
                view_change.nextPrepares.as_deref().map(producers_of)
            ),
            (quorum.clone(), Some(quorum.clone())),
            "the view change carries the recorded prepares"
        );
    }
    assert_proven(&node, &sent);

    // The record as it is on disk: read back by another restart.
    node.sim.crash(0);
    node.sim.restart(0, Record::Kept);
    node.sim.settle();
    let record = &node.node().cft.record;
    assert_eq!(record.proof_id, joint.id());
    assert_eq!(
        (
            producers_of(&record.proof_prepares),
            record.proof_next_prepares.as_deref().map(producers_of)
        ),
        (quorum.clone(), Some(quorum)),
        "the record still holds the quorum"
    );
}
