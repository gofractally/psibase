//! Marked UI events leave a node only when their block is irreversible
//! (gofractally/psibase#2856), on real nodes under the real consensus
//! code: a chain with a marked event in every block
//! ([`mock_transact_marked`]), every node with an event hub whose
//! hand-off is on and an outlet that keeps what it is handed
//! ([`Sim::new_marked`]).
//!
//! * What every node hands over is its irreversible chain and nothing
//!   else, each block once and in order, whatever the network does: the
//!   blocks of a fork that loses never leave a node.
//! * How long a marked event waits for final, in blocks, with CFT and
//!   with BFT, one producer and four: `how_long_a_marked_event_waits_*`
//!   state it and print the count of every wait (`--nocapture`).
//!
//! What is not handed over, and not claimed here: the blocks a node did
//! not execute one at a time as its head (a node that catches up, a fork
//! switch over more than one block), and the blocks that waited for final
//! in a node that stopped.

use crate::harness::*;
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

const ABCD: [&str; 4] = ["a", "b", "c", "d"];

/// What must hold of what node `index` handed over, at any time: every
/// block is the irreversible block of its height, the numbers only rise
/// (so no block twice), and nothing above the node's own commit point.
/// Returns how many blocks it was.
fn assert_handed_is_the_irreversible_chain(sim: &Sim, index: usize) -> usize {
    let name = sim.nodes[index].name;
    let taken = sim.marked_taken(index);
    let mut last = 0;
    for (num, id, _) in &taken {
        assert!(
            *num > last,
            "{name} handed block {num} over after block {last}\n{}",
            sim.describe()
        );
        last = *num;
        assert_eq!(
            sim.irreversible_id(*num),
            Some(*id),
            "{name} handed over a block {num} that is not the irreversible one\n{}",
            sim.describe()
        );
    }
    if sim.nodes[index].up() {
        assert!(
            last <= sim.nodes[index].commit_index(),
            "{name} handed block {last} over and has block {} irreversible\n{}",
            sim.nodes[index].commit_index(),
            sim.describe()
        );
    }
    taken.len()
}

/// The waits of what node `index` handed over: how many blocks waited so
/// many blocks.
fn waits(sim: &Sim, index: usize) -> BTreeMap<u64, usize> {
    let mut waits = BTreeMap::new();
    for (_, _, lag) in sim.marked_taken(index) {
        *waits.entry(lag).or_insert(0) += 1;
    }
    waits
}

/// A chain of `producers` that runs undisturbed for `time` over links of
/// `latency`: every node hands over every block from the one after the
/// boot block to its commit point, and each waited at most `most` blocks.
/// Returns the waits of all nodes together.
fn steady(
    what: &str,
    consensus: &psibase::ConsensusData,
    latency: std::time::Duration,
    time: std::time::Duration,
    most: u64,
) -> BTreeMap<u64, usize> {
    let mut sim = Sim::new_marked(seed_or(41));
    sim.default_latency = latency;
    sim.setup(consensus);
    sim.run_for(time);
    let mut all = BTreeMap::new();
    for i in 0..sim.nodes.len() {
        let handed = assert_handed_is_the_irreversible_chain(&sim, i);
        let taken = sim.marked_taken(i);
        let commit = sim.nodes[i].commit_index();
        // Nothing is missing: a block for every height from the first
        // one handed over to the commit point
        let first = taken.first().expect("blocks were handed over").0;
        assert_eq!(
            taken.iter().map(|(num, ..)| *num).collect::<Vec<_>>(),
            (first..=commit).collect::<Vec<_>>(),
            "{what}: {}\n{}",
            sim.nodes[i].name,
            sim.describe()
        );
        // (the boot block is block 2; block 3 is the first with the
        // chain's own `transact`)
        assert!(first <= 4, "{what}: the first block handed over is {first}");
        assert!(handed > 20, "{what}: {handed} blocks in {time:?}");
        let counters = sim.marked_counters(i);
        assert_eq!(counters.marked_taken_back.load(Ordering::Relaxed), 0);
        assert_eq!(counters.marked_dropped.load(Ordering::Relaxed), 0);
        for (lag, count) in waits(&sim, i) {
            *all.entry(lag).or_insert(0) += count;
        }
    }
    eprintln!("{what}, links of {latency:?}: blocks that waited n blocks for final: {all:?}");
    let worst = *all.keys().last().unwrap();
    assert!(worst <= most, "{what}: a block waited {worst} blocks");
    all
}

/// One producer: its block is irreversible as it is made, so a marked
/// event waits for no further block.
#[test]
fn how_long_a_marked_event_waits_with_one_producer() {
    for (what, consensus) in [
        ("CFT, 1 producer", cft(&["a"])),
        ("BFT, 1 producer", bft(&["a"])),
    ] {
        let waits = steady(what, &consensus, millis(0), secs(120), 0);
        assert_eq!(waits.keys().copied().collect::<Vec<_>>(), [0], "{what}");
    }
}

/// Four producers, CFT: the leader has a block irreversible when a
/// majority has confirmed it, one round trip after it was made; the
/// others learn of it from the next block's header. On links far faster
/// than a block that is no block for the leader and one for the others;
/// on links of 900 ms (a round trip is nearly two blocks) one and two.
#[test]
fn how_long_a_marked_event_waits_with_four_producers_cft() {
    let fast = steady("CFT, 4 producers", &cft(&ABCD), millis(30), secs(120), 1);
    assert_eq!(fast.keys().copied().collect::<Vec<_>>(), [0, 1]);
    let slow = steady("CFT, 4 producers", &cft(&ABCD), millis(900), secs(300), 2);
    assert_eq!(slow.keys().copied().collect::<Vec<_>>(), [1, 2]);
}

/// Four producers, BFT: every producer has a block irreversible by its
/// own count, after the block's prepares and commits have gone round,
/// three link times after it was made. On links far faster than a block
/// that is before the next block; on links of 900 ms one or two blocks.
#[test]
fn how_long_a_marked_event_waits_with_four_producers_bft() {
    let fast = steady("BFT, 4 producers", &bft(&ABCD), millis(30), secs(120), 0);
    assert_eq!(fast.keys().copied().collect::<Vec<_>>(), [0]);
    let slow = steady("BFT, 4 producers", &bft(&ABCD), millis(900), secs(300), 2);
    assert_eq!(slow.keys().copied().collect::<Vec<_>>(), [1, 2]);
}

/// The network is cut into random halves again and again: leaders make
/// blocks that never become irreversible. No node hands one of them
/// over; what each hands over is the irreversible chain, once.
fn through_partitions(what: &str, consensus: &psibase::ConsensusData, seed: u64) {
    let mut sim = Sim::new_marked(seed_or(seed));
    sim.setup(consensus);
    let mut handed = 0;
    for _ in 0..30 {
        sim.run_for(secs(10));
        for i in 0..sim.nodes.len() {
            assert_handed_is_the_irreversible_chain(&sim, i);
        }
        sim.partition_subset(0.5);
    }
    sim.connect_all();
    sim.run_for(secs(30));
    sim.assert_one_head();
    let mut taken_back = 0;
    for i in 0..sim.nodes.len() {
        handed += assert_handed_is_the_irreversible_chain(&sim, i);
        taken_back += sim
            .marked_counters(i)
            .marked_taken_back
            .load(Ordering::Relaxed);
    }
    eprintln!(
        "{what}, 30 partitions: {handed} blocks handed over by {} nodes, the marked events of {taken_back} blocks taken back",
        sim.nodes.len()
    );
    assert!(handed > 0, "{what}: nothing was handed over");
    // The run has what it is for: blocks that were a node's head and did
    // not stay. (With the test's own seed. Another seed may cut the
    // network so that no leader is ever left alone with a block.)
    if std::env::var_os("SIM_SEED").is_none() {
        assert!(taken_back > 0, "{what}: no block was forked away");
    }
}

#[test]
fn a_block_that_is_forked_away_is_never_handed_over_cft() {
    through_partitions("CFT, 4 producers", &cft(&ABCD), 42);
}

#[test]
fn a_block_that_is_forked_away_is_never_handed_over_bft() {
    through_partitions("BFT, 4 producers", &bft(&ABCD), 43);
}

/// A leader is killed and started again, three times: what it hands over
/// in all its lives together is still the irreversible chain, no block
/// twice.
#[test]
fn a_node_that_starts_again_hands_no_block_over_twice() {
    let mut sim = Sim::new_marked(seed_or(44));
    sim.setup(&cft(&["a", "b", "c"]));
    sim.run_for(secs(10));
    for _ in 0..3 {
        let leader = (0..3).find(|&i| sim.is_leader(i)).expect("a leader");
        let before = sim.marked_taken(leader).len();
        sim.crash(leader);
        sim.assert_progress(secs(30), 3);
        sim.restart(leader, Record::Kept);
        sim.connect_all();
        sim.assert_progress(secs(30), 3);
        sim.run_for(secs(5));
        sim.assert_one_head();
        for i in 0..3 {
            assert_handed_is_the_irreversible_chain(&sim, i);
        }
        // It hands blocks over again once it follows the chain
        assert!(
            sim.marked_taken(leader).len() > before,
            "{}",
            sim.describe()
        );
    }
}
