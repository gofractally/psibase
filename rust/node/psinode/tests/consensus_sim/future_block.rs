//! A node waits for a block dated ahead of its clock
//! (gofractally/psibase#2591): it does not build on, confirm or vote for a
//! block whose time is more than `blocknet::FUTURE_BLOCK_BOUND` (30 s)
//! ahead of its own clock, and a producer does not date its own block
//! ahead of its own clock.
//!
//! The node under test is producer `a` of the BFT set `{a, b, c, d}`; the
//! test speaks for the others (`SingleNode`). View 5 is `b`'s, view 8 is
//! `a`'s.

use crate::harness::*;
use psibase::{BlockTime, Checksum256};
use psinode::blocknet::{ProducerState, FUTURE_BLOCK_NOT_HELD, HELD_MAX};
use psinode_net::BlockConfirm;

const ABCD: [&str; 4] = ["a", "b", "c", "d"];

/// The clock of the simulation in whole seconds, as a block's time is.
fn clock_seconds() -> u32 {
    psinode::clock::mock::since_epoch().as_secs() as u32
}

/// The same block with another time.
fn dated(mut block: TestBlock, time: u32) -> TestBlock {
    block.block.block.header.time = BlockTime::from_ticks(time);
    block
}

/// Node `a` in view 5, where `b` leads, with the boot block as its head.
fn at_view_5() -> (SingleNode, BlockArg) {
    let mut node = SingleNode::new(&ABCD);
    let root = node.head_arg();
    node.send(make_view_change("b", 5));
    node.send(make_view_change("c", 5));
    (node, root)
}

/// Whether `a` signed a prepare for the block. (The scripted peer
/// announces no route, so nothing for the producers goes to it on the
/// wire: what the node signed is what it holds as its own.)
fn prepared(node: &SingleNode, id: &Checksum256) -> bool {
    node.node().bft.confirmations.get(id).is_some_and(|info| {
        info.prepares
            .iter()
            .any(|m| m.unpack().is_ok_and(|p| p.producer == account("a")))
    })
}

/// The node's name for the connection of a link.
fn peer_of(node: &SingleNode, link: usize) -> psinode_net::PeerId {
    node.sim.links[link]
        .ends
        .iter()
        .find(|(end, _)| matches!(end, End::Node(_)))
        .expect("a link of the node")
        .1
}

/// Another scripted peer of the node.
fn second_peer(node: &mut SingleNode) -> usize {
    let link = node.sim.connect_puppet(0, 0);
    node.sim.settle();
    link
}

fn send_on(node: &mut SingleNode, link: usize, message: psinode_net::Message) {
    node.sim.puppet_send_on(link, &message);
    node.sim.settle();
}

fn knows(node: &SingleNode, id: &Checksum256) -> bool {
    node.node().chain.get_state(id).is_some()
}

#[test]
fn a_block_dated_past_the_bound_is_held_until_its_time() {
    let (mut node, root) = at_view_5();
    // A block of now: taken, the head, prepared.
    let block1 = make_block(&root, "b", 5);
    node.send_block(&block1);
    assert_eq!(node.head_id(), block1.id());
    assert!(prepared(&node, &block1.id()));
    let commit = node.node().chain.commit_index();
    assert!(commit < block1.num());

    // A block dated 35 s ahead, with a proof that block1 is irreversible.
    let now = clock_seconds();
    let proof = BlockConfirm {
        blockNum: block1.num(),
        commits: confirms_of(&["b", "c", "d"]),
        nextCommits: None,
        aggregate: None,
        nextAggregate: None,
    };
    let block2 = dated(make_block_confirming(&block1, "b", 5, proof), now + 35);
    node.send_block(&block2);
    let held = |node: &SingleNode| {
        assert_eq!(node.node().blocks_held(), 1);
        assert!(!knows(node, &block2.id()), "the block is not inserted");
        assert_eq!(node.head_id(), block1.id(), "the block is not the head");
        assert!(!prepared(node, &block2.id()), "nothing is signed for it");
        assert_eq!(
            node.node().chain.commit_index(),
            commit,
            "the proof that came with the block waits with it"
        );
        assert!(node.sim.links[node.link].up, "the peer is not dropped");
        assert_eq!(node.node().stats.peers_disconnected_for_error, 0);
    };
    held(&node);

    // 31 s ahead: still held.
    node.sim.run_for(secs(4));
    assert_eq!(clock_seconds(), now + 4);
    held(&node);

    // 30 s ahead: taken by the node's own timer.
    node.sim.run_for(secs(1));
    assert_eq!(node.node().blocks_held(), 0);
    assert_eq!(node.head_id(), block2.id());
    assert!(prepared(&node, &block2.id()));
    assert_eq!(node.node().chain.commit_index(), block1.num());
    assert!(!node.failed());
}

#[test]
fn a_block_dated_inside_the_bound_is_taken_at_once() {
    let (mut node, root) = at_view_5();
    let now = clock_seconds();
    let block1 = dated(make_block(&root, "b", 5), now + 25);
    node.send_block(&block1);
    assert_eq!(node.node().blocks_held(), 0);
    assert_eq!(node.head_id(), block1.id());
    assert!(prepared(&node, &block1.id()));

    // Exactly the bound ahead is not ahead.
    let block2 = dated(make_block(&block1, "b", 5), now + 30);
    assert_eq!(clock_seconds(), now);
    node.send_block(&block2);
    assert_eq!(node.node().blocks_held(), 0);
    assert_eq!(node.head_id(), block2.id());
    assert!(prepared(&node, &block2.id()));
}

#[test]
fn held_blocks_are_taken_in_the_order_they_came_each_once() {
    let (mut node, root) = at_view_5();
    let now = clock_seconds();
    let block1 = dated(make_block(&root, "b", 5), now + 35);
    let block2 = dated(make_block(&block1, "b", 5), now + 36);
    node.send_block(&block1);
    node.send_block(&block2);
    assert_eq!(node.node().blocks_held(), 2);
    // The same block again on the connection: it waits once.
    node.send_block(&block1);
    assert_eq!(node.node().blocks_held(), 2);
    // From another peer: it waits on that connection too.
    let other = second_peer(&mut node);
    send_on(&mut node, other, block1.message());
    send_on(&mut node, other, block1.message());
    assert_eq!(node.node().held_on(peer_of(&node, other)), 1);
    assert_eq!(node.node().held_on(peer_of(&node, node.link)), 2);
    assert_eq!(node.head_id(), root.info.blockId);
    let received = node.node().stats.blocks_received;

    node.sim.run_for(secs(5));
    assert_eq!(node.node().blocks_held(), 1);
    assert_eq!(node.head_id(), block1.id());
    assert!(!knows(&node, &block2.id()));
    // (the other peer's copy is taken as a block the node has)
    assert_eq!(node.node().stats.blocks_received, received + 2);

    node.sim.run_for(secs(1));
    assert_eq!(node.node().blocks_held(), 0);
    assert_eq!(node.head_id(), block2.id());
    assert_eq!(node.node().stats.blocks_received, received + 3);
    assert_eq!(node.node().stats.peers_disconnected_for_error, 0);
}

/// The block that ends the wait of a held one comes behind it: a block
/// that arrives when the clock has reached a held block's time, before
/// the node's timer ran, does not overtake the block it builds on.
#[test]
fn a_block_that_arrives_when_a_held_ones_time_has_come_is_taken_after_it() {
    let (mut node, root) = at_view_5();
    let now = clock_seconds();
    let block1 = dated(make_block(&root, "b", 5), now + 35);
    node.send_block(&block1);
    assert_eq!(node.node().blocks_held(), 1);
    // The clock moves and nothing runs; the next thing is the child.
    psinode::clock::mock::advance(secs(6));
    let block2 = dated(make_block(&block1, "b", 5), now + 36);
    node.send_block(&block2);
    assert_eq!(node.node().blocks_held(), 0);
    assert_eq!(node.head_id(), block2.id());
}

/// Peer A sends a block dated far ahead; the chain goes on with the
/// blocks of peer B, which are not ahead, and the node follows B.
#[test]
fn a_fork_that_is_not_ahead_is_followed_while_another_peers_block_is_held() {
    let (mut node, root) = at_view_5();
    let (a, b) = (node.link, second_peer(&mut node));
    let now = clock_seconds();
    // (a date that never comes while the test runs)
    let ahead = dated(make_block(&root, "b", 5), u32::MAX);
    send_on(&mut node, a, ahead.message());
    assert_eq!(node.node().held_on(peer_of(&node, a)), 1);

    let mut head = root.clone();
    for i in 1..=5 {
        let block = dated(make_block(&head, "b", 5), now + i);
        send_on(&mut node, b, block.message());
        assert_eq!(
            node.head_id(),
            block.id(),
            "block {i} of B is taken at once"
        );
        assert!(prepared(&node, &block.id()));
        head = block.arg();
        node.sim.run_for(secs(1));
    }
    assert_eq!(node.node().held_on(peer_of(&node, b)), 0);
    assert_eq!(node.node().held_on(peer_of(&node, a)), 1);
    assert!(!knows(&node, &ahead.id()));

    // What A sends after its held block waits behind it, on A only.
    let behind = dated(make_block(&head, "b", 5), now + 6);
    send_on(&mut node, a, behind.message());
    assert_eq!(node.node().held_on(peer_of(&node, a)), 2);
    assert!(!knows(&node, &behind.id()));
    send_on(&mut node, b, behind.message());
    assert_eq!(node.head_id(), behind.id());
    assert_eq!(node.node().stats.peers_disconnected_for_error, 0);
    assert!(!node.failed());
}

/// A block of the same peer that is not ahead, after one that is: taken
/// when the held one's time has come, and the held one is then a block
/// the node has.
#[test]
fn a_held_block_is_a_block_the_node_has_when_its_time_has_come() {
    let (mut node, root) = at_view_5();
    let other = second_peer(&mut node);
    let now = clock_seconds();
    let ahead = dated(make_block(&root, "b", 5), now + 40);
    node.send_block(&ahead);
    let fork1 = make_block(&root, "b", 5);
    let fork2 = make_block(&fork1, "b", 5);
    send_on(&mut node, other, fork1.message());
    send_on(&mut node, other, fork2.message());
    assert_eq!(node.head_id(), fork2.id());
    assert!(!knows(&node, &ahead.id()));
    node.sim.run_for(secs(10));
    assert_eq!(node.node().blocks_held(), 0);
    assert!(knows(&node, &ahead.id()));
    assert_eq!(node.head_id(), fork2.id());
    assert!(!node.failed());
}

/// The cap is the connection's: A is refused, B is not.
#[test]
fn more_than_a_connection_may_have_waiting_refuses_that_connection_only() {
    let (mut node, root) = at_view_5();
    let (a, b) = (node.link, second_peer(&mut node));
    let now = clock_seconds();
    let far = dated(make_block(&root, "b", 5), now + 50);
    send_on(&mut node, b, far.message());
    for i in 0..HELD_MAX as u32 {
        node.sim.puppet_send_on(
            a,
            &dated(make_block(&root, "b", 5), now + 100 + i).message(),
        );
    }
    node.sim.settle();
    assert_eq!(node.node().held_on(peer_of(&node, a)), HELD_MAX);
    assert_eq!(node.node().stats.peers_disconnected_for_error, 0);
    assert!(node.sim.links[a].up);

    send_on(
        &mut node,
        a,
        dated(make_block(&root, "b", 5), now + 1000).message(),
    );
    assert_eq!(node.node().stats.peers_disconnected_for_error, 1);
    assert_eq!(
        node.node().stats.last_peer_error.as_deref(),
        Some(FUTURE_BLOCK_NOT_HELD)
    );
    assert!(!node.sim.links[a].up, "A is dropped");
    // What waited on A went with it; B and what waits on it stay.
    assert_eq!(node.node().held_on(peer_of(&node, a)), 0);
    assert!(node.sim.links[b].up);
    assert_eq!(node.node().held_on(peer_of(&node, b)), 1);
    assert_eq!(node.node().blocks_held(), 1);
    // A third peer's block that is not ahead is taken at once.
    let c = second_peer(&mut node);
    let block1 = make_block(&root, "b", 5);
    send_on(&mut node, c, block1.message());
    assert_eq!(node.head_id(), block1.id());
}

#[test]
fn a_connection_that_closes_takes_what_waited_on_it() {
    let (mut node, root) = at_view_5();
    let (a, b) = (node.link, second_peer(&mut node));
    let now = clock_seconds();
    let block1 = dated(make_block(&root, "b", 5), now + 35);
    send_on(&mut node, a, block1.message());
    send_on(&mut node, a, make_prepare(&block1, "b"));
    assert_eq!(node.node().held_on(peer_of(&node, a)), 2);
    node.sim.cut(a);
    node.sim.settle();
    assert_eq!(node.node().held_on(peer_of(&node, a)), 0);
    assert_eq!(node.node().blocks_held(), 0);
    // Its time comes: nothing is taken, the node does not have the block.
    node.sim.run_for(secs(10));
    assert!(!knows(&node, &block1.id()));
    assert_eq!(node.head_id(), root.info.blockId);
    assert!(node.sim.links[b].up);
    assert_eq!(node.node().stats.peers_disconnected_for_error, 0);
}

fn has_from(node: &SingleNode, id: &Checksum256, commit: bool, producer: &str) -> bool {
    node.node().bft.confirmations.get(id).is_some_and(|info| {
        if commit {
            info.commits
                .iter()
                .any(|m| m.unpack().is_ok_and(|p| p.producer == account(producer)))
        } else {
            info.prepares
                .iter()
                .any(|m| m.unpack().is_ok_and(|p| p.producer == account(producer)))
        }
    })
}

/// A peer sends a block and right after it the prepares and commits for
/// it, once. While the block is held they wait behind it, and they count
/// when it is taken: the node commits, and the block is irreversible.
#[test]
fn the_prepares_and_commits_for_a_held_block_wait_behind_it_and_count() {
    let (mut node, root) = at_view_5();
    let now = clock_seconds();
    let block1 = dated(make_block(&root, "b", 5), now + 35);
    node.send_block(&block1);
    for producer in ["b", "c"] {
        node.send(make_prepare(&block1, producer));
    }
    for producer in ["b", "c", "d"] {
        node.send(make_commit(&block1, producer));
    }
    let peer = peer_of(&node, node.link);
    assert_eq!(node.node().held_on(peer), 6);
    assert!(!node.node().bft.confirmations.contains_key(&block1.id()));
    // A view change is never held, nor a prepare for another block.
    node.send(make_view_change("d", 5));
    node.send(make_prepare_id(&Checksum256::from([7u8; 32]), "b"));
    assert_eq!(node.node().held_on(peer), 6);
    let commit = node.node().chain.commit_index();
    assert!(commit < block1.num());

    node.sim.run_for(secs(5));
    assert_eq!(node.node().held_on(peer), 0);
    assert_eq!(node.head_id(), block1.id());
    for producer in ["a", "b", "c"] {
        assert!(
            has_from(&node, &block1.id(), false, producer),
            "prepare of {producer}"
        );
    }
    assert!(has_from(&node, &block1.id(), true, "a"), "the node commits");
    assert_eq!(node.node().chain.commit_index(), block1.num());
    assert_eq!(node.node().stats.peers_disconnected_for_error, 0);
    assert!(!node.failed());
}

fn enveloped(destination: &str, message: &psinode_net::Message) -> psinode_net::Message {
    psinode_net::Message::RoutingEnvelope(psinode_net::RoutingEnvelope {
        destination: account(destination),
        data: message.encode(),
    })
}

/// The same for votes that come in routing envelopes, as a producer's
/// votes do when it is not this node's neighbour. One for this node: its
/// signature is verified in the block's state, which the node does not
/// have while the block is held. One for another producer: this node
/// verifies what it carries on in the same state. Both wait behind the
/// block; neither is dropped as a message about an unknown block is.
#[test]
fn votes_in_envelopes_for_a_held_block_wait_behind_it() {
    let (mut node, root) = at_view_5();
    let now = clock_seconds();
    let block1 = dated(make_block(&root, "b", 5), now + 35);
    node.send_block(&block1);
    let peer = peer_of(&node, node.link);
    let dropped = node.node().stats.signed_dropped;
    let verified = node.node().stats.signed_verified;
    for producer in ["b", "c"] {
        node.send(enveloped("a", &make_prepare(&block1, producer)));
    }
    for producer in ["b", "c", "d"] {
        node.send(enveloped("a", &make_commit(&block1, producer)));
    }
    assert_eq!(node.node().held_on(peer), 6);
    // What this node carries for `c`.
    node.send(enveloped("c", &make_prepare(&block1, "d")));
    assert_eq!(node.node().held_on(peer), 7);
    assert_eq!(
        node.node().stats.signed_dropped,
        dropped,
        "nothing is dropped"
    );
    assert_eq!(node.node().stats.signed_verified, verified);
    // An envelope with a vote for another block does not wait: it is
    // dropped now, as it was (the node does not have that block).
    node.send(enveloped(
        "a",
        &make_prepare_id(&Checksum256::from([7u8; 32]), "b"),
    ));
    assert_eq!(node.node().held_on(peer), 7);
    assert_eq!(node.node().stats.signed_dropped, dropped + 1);

    node.sim.run_for(secs(5));
    assert_eq!(node.node().held_on(peer), 0);
    assert_eq!(node.head_id(), block1.id());
    for producer in ["a", "b", "c"] {
        assert!(
            has_from(&node, &block1.id(), false, producer),
            "prepare of {producer}"
        );
    }
    assert_eq!(node.node().chain.commit_index(), block1.num());
    // The five for this node and the one it carries were verified.
    assert_eq!(node.node().stats.signed_dropped, dropped + 1);
    assert!(node.node().stats.signed_verified >= verified + 6);
    assert_eq!(node.node().stats.peers_disconnected_for_error, 0);
    assert!(!node.failed());
}

/// A vote is held only for a block the node does not have. A block that
/// is not ahead waits behind one of its connection that is, and comes
/// by another connection meanwhile: the votes for it on the first
/// connection are handled as they come, and do not fill it.
#[test]
fn a_vote_for_a_block_the_node_has_does_not_wait() {
    let (mut node, root) = at_view_5();
    let now = clock_seconds();
    let far = dated(make_block(&root, "b", 5), now + 3600);
    let block1 = make_block(&root, "b", 5);
    node.send_block(&far);
    node.send_block(&block1);
    let peer = peer_of(&node, node.link);
    assert_eq!(node.node().held_on(peer), 2);
    assert!(!knows(&node, &block1.id()));
    // While the node does not have it, a vote for it waits.
    node.send(make_prepare(&block1, "c"));
    assert_eq!(node.node().held_on(peer), 3);
    let other = second_peer(&mut node);
    send_on(&mut node, other, block1.message());
    assert!(knows(&node, &block1.id()));
    // (the vote that waited goes when its block's copy does)
    let held = node.node().held_on(peer);
    node.send(make_commit(&block1, "c"));
    node.send(make_commit(&block1, "d"));
    assert_eq!(node.node().held_on(peer), held, "they do not wait");
    assert!(has_from(&node, &block1.id(), true, "c"));
    assert!(has_from(&node, &block1.id(), true, "d"));
    assert_eq!(node.node().stats.peers_disconnected_for_error, 0);
    assert!(!node.failed());
}

/// The same bytes again on a connection wait once; other bytes under
/// the same header (a later copy can carry what shows the block
/// irreversible) wait as well.
#[test]
fn another_copy_of_a_held_block_waits_only_if_its_bytes_are_others() {
    let (mut node, root) = at_view_5();
    let now = clock_seconds();
    let block1 = dated(make_block(&root, "b", 5), now + 35);
    node.send_block(&block1);
    node.send_block(&block1);
    let peer = peer_of(&node, node.link);
    assert_eq!(node.node().held_on(peer), 1);
    let mut with_more = dated(make_block(&root, "b", 5), now + 35);
    with_more.block.auxConsensusData = Some(vec![1, 2, 3].into());
    assert_eq!(with_more.id(), block1.id());
    node.send_block(&with_more);
    assert_eq!(node.node().held_on(peer), 2);
    node.sim.run_for(secs(5));
    assert_eq!(node.node().held_on(peer), 0);
    assert_eq!(node.head_id(), block1.id());
    assert!(!node.failed());
}

/// The producer's side: `a` leads view 8 on a head that `b` dated 5 s
/// ahead of `a`'s clock. (Not further: `a` would give up the view after
/// 10 s without a block.)
#[test]
fn a_producer_waits_for_a_parent_dated_ahead() {
    let (mut node, root) = at_view_5();
    let now = clock_seconds();
    let block1 = dated(make_block(&root, "b", 5), now + 5);
    node.send_block(&block1);
    assert_eq!(node.head_id(), block1.id());
    node.send(make_view_change("b", 8));
    node.send(make_view_change("c", 8));
    assert_eq!(node.node().state, ProducerState::Leader);
    assert_eq!(node.node().current_term, 8);

    // No block is started, and that is not a failure to start one.
    let waiting = |node: &SingleNode| {
        assert_eq!(node.node().state, ProducerState::Leader);
        assert!(!node.node().chain.is_producing(), "no block is open");
        assert_eq!(node.head_id(), block1.id());
        assert!(node.node().production.start_failure.is_none());
    };
    waiting(&node);
    // Until the clock reaches the head's time and one second.
    let wait =
        std::time::Duration::from_secs(u64::from(now + 6)) - psinode::clock::mock::since_epoch();
    node.sim.run_for(wait - millis(1));
    waiting(&node);
    node.sim.run_for(millis(1));
    assert!(node.node().chain.is_producing(), "the block is started");
    assert_eq!(node.head_id(), block1.id());
    // The block made then is dated the head's time and one second.
    node.sim.run_for(secs(1));
    let head = node.head();
    assert_eq!(head.header.previous, block1.id());
    assert_eq!(head.header.producer, account("a"));
    assert_eq!(head.header.time.ticks(), now + 6);
    assert_eq!(clock_seconds(), now + 7);
    // And the one after it is of the clock, as ever.
    node.sim.run_for(secs(1));
    let next = node.head();
    assert_eq!(next.header.previous, head.blockId);
    assert_eq!(next.header.time.ticks(), now + 7);
    assert!(!node.failed());
}
