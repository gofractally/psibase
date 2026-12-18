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
    for view_change in &sent {
        // Term 0 with no prepares claims nothing (`make_view_change`).
        if view_change.best_prepared_term == 0 && view_change.prepares.is_empty() {
            continue;
        }
        let state = node
            .node()
            .chain
            .get_state(&view_change.best_prepared)
            .unwrap_or_else(|| {
                panic!("the joiner named a block it does not have: {view_change:?}")
            });
        let signers: BTreeSet<_> = view_change
            .prepares
            .iter()
            .map(|confirm| confirm.producer)
            .filter(|producer| state.producers.get_claim(*producer).is_some())
            .collect();
        assert!(
            signers.len() >= state.producers.threshold(),
            "the joiner's view change for view {} names block {} as prepared in view {} with the prepares of {} of its producers ({:?}); a quorum is {} of {}",
            view_change.term,
            state.block_num(),
            view_change.best_prepared_term,
            signers.len(),
            signers,
            state.producers.threshold(),
            state.producers
        );
    }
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
