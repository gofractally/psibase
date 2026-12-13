//! A node run for a program that links it (`run::Embedding`, the feature
//! `embedding`) follows and nothing else: what would make a producer of it
//! is refused, and the null account, which is the name of a node that has
//! none, is no producer in any node.

mod common;

use psibase::{AccountNumber, CftConsensus, Claim, ConsensusData, Producer};
use psinode::blocknet::ProducerState;
use psinode::node::Node;
use psinode_native::fork_db::{ForkDb, ProducerSet};
use psinode_storage::OpenMode;
use std::rc::Rc;

fn node(_name: &str) -> (tempfile::TempDir, Node) {
    let scratch = tempfile::tempdir().expect("a directory");
    let (context, _shared) = common::open(&scratch.path().join("db"), OpenMode::CreateNew);
    let node = Node::new(ForkDb::new(context).expect("fork database")).expect("node");
    (scratch, node)
}

/// A producer set that names the null account, as no chain's does.
fn a_set_that_names_nobody() -> Rc<ProducerSet> {
    Rc::new(ProducerSet::new(&ConsensusData::CftConsensus(
        CftConsensus {
            producers: vec![Producer {
                name: AccountNumber::default(),
                auth: Claim::default(),
                ..Default::default()
            }],
        },
    )))
}

/// The reviewer's case: a node with no name on a chain whose producer set
/// names account 0. It is not a producer: it stays out of the producers'
/// states, whether or not it is an embedded follower.
#[test]
fn a_node_without_a_name_is_not_a_producer_even_if_a_set_names_the_null_account() {
    let (_scratch, mut node) = node("nobody");
    assert_eq!(node.self_, AccountNumber::default());
    let set = a_set_that_names_nobody();
    assert!(
        set.is_producer(AccountNumber::default()),
        "the set itself has the name"
    );
    node.set_producers((set, None)).expect("set_producers");
    assert!(!node.is_producer(AccountNumber::default()));
    assert!(
        !matches!(
            node.state,
            ProducerState::Leader | ProducerState::Follower | ProducerState::Candidate
        ),
        "{:?}",
        node.state
    );
    assert!(!node.is_sole_producer());
}

#[cfg(feature = "embedding")]
#[test]
fn an_embedded_follower_takes_no_producers_name_and_is_caught_in_a_producers_state() {
    let (_scratch, mut node) = node("follower");
    node.follow_only();
    // No name later either.
    let refused = node.set_producer_id("prod".parse().unwrap());
    assert!(refused.is_err(), "a producer's name is refused");
    assert_eq!(node.self_, AccountNumber::default());
    assert!(
        node.set_producer_id(AccountNumber::default()).is_ok(),
        "having none is what it has"
    );
    // On a chain whose set names the null account it still follows only.
    node.set_producers((a_set_that_names_nobody(), None))
        .expect("set_producers");
    assert!(!node.embedded_follower_became_producer());
    // Nothing leads to a producer's state; if something ever did, the run
    // loop's check sees it (and stops the node).
    for state in [
        ProducerState::Follower,
        ProducerState::Candidate,
        ProducerState::Leader,
    ] {
        node.state = state;
        assert!(node.embedded_follower_became_producer());
    }
    node.state = ProducerState::Nonvoting;
    assert!(!node.embedded_follower_became_producer());
}

/// In `psinode` (no feature) no node is an embedded follower, so the check
/// never fires on a producer.
#[test]
fn a_node_that_is_not_embedded_is_never_caught() {
    let (_scratch, mut node) = node("ordinary");
    for state in [
        ProducerState::Follower,
        ProducerState::Candidate,
        ProducerState::Leader,
    ] {
        node.state = state;
        assert!(!node.embedded_follower_became_producer());
    }
}
