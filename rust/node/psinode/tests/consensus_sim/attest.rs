//! Attesting delta sets (doc/consensus/delta-set-attestation.md, sections
//! 3 and 4) on several nodes: the commits a producer makes and sends, the
//! leader that puts them in its block and reveals, and what every node
//! holds a block to.
//!
//! No node here has state deltas or a merge thread (`SystemContext::new`
//! leaves them out): a test tells a node that it finished a checkpoint
//! with [`finish`], which is what `run.rs` does with the merge thread's
//! slot. The rules of a block know nothing of the merge schedule, so any
//! irreversible block stands for a checkpoint, and an id is 32 bytes the
//! test makes up; producers that "have the same state" are given the same
//! id.

use crate::harness::*;
use psibase::{Checksum256, DeltaSetRef};
use std::time::Duration;

const SEVEN: [&str; 7] = ["a", "b", "c", "d", "e", "f", "g"];

fn id_of(through: u32) -> Checksum256 {
    psibase::sha256(&through.to_le_bytes())
}

/// Node `index` finished the set at `through`.
fn finish(sim: &mut Sim, index: usize, through: u32, id: Checksum256) {
    sim.with_node(index, |node| node.delta_set_finished(through, id));
}

fn finish_all(sim: &mut Sim, who: &[usize], through: u32) {
    for &index in who {
        finish(sim, index, through, id_of(through));
    }
}

/// The set revealed last in the head of node `index`.
fn revealed(sim: &Sim, index: usize) -> Option<DeltaSetRef> {
    sim.node(index).chain.delta_attest_at_head().expect("the rows").0
}

/// The (checkpoint, producer) of the commits in the head of node `index`.
fn open_commits(sim: &Sim, index: usize) -> Vec<(u32, String)> {
    let (_, commits) = sim.node(index).chain.delta_attest_at_head().expect("the rows");
    commits.iter().map(|c| (c.through, c.producer.to_string())).collect()
}

fn attested(sim: &Sim, index: usize) -> Option<u32> {
    sim.node(index).delta_set_attested().map(|(_, set)| set.through)
}

/// Runs until every node that is up has `through` attested.
fn wait_attested(sim: &mut Sim, through: u32, limit: Duration) -> bool {
    sim.run_until(limit, millis(500), |sim| {
        (0..sim.nodes.len()).all(|i| !sim.nodes[i].up() || attested(sim, i).is_some_and(|t| t >= through))
    })
}

/// An irreversible block of every node, a few blocks into the chain.
fn a_checkpoint(sim: &mut Sim) -> u32 {
    sim.assert_progress(secs(60), 3);
    sim.min_commit()
}

fn headers_with_a_reveal(sim: &Sim, index: usize) -> Vec<(u32, u32)> {
    let node = sim.node(index);
    let mut out = Vec::new();
    let head = node.chain.get_head().blockNum;
    for num in 2..=head {
        if let Ok(Some(block)) = node.chain.get_block_by_num(num) {
            if let Some(set) = block.block.block.header.deltaSet {
                out.push((num, set.through));
            }
        }
    }
    out
}

#[test]
fn one_producer_commits_and_reveals_in_one_block() {
    let mut sim = Sim::new(seed_or(301));
    sim.setup(&cft(&["a"]));
    sim.run_for(secs(5));
    let through = sim.min_commit();
    finish(&mut sim, 0, through, id_of(through));
    assert!(wait_attested(&mut sim, through, secs(10)), "{}", sim.describe());
    assert_eq!(revealed(&sim, 0), Some(DeltaSetRef { through, id: id_of(through) }));
    assert!(open_commits(&sim, 0).is_empty());
    // the block that reveals holds the commit too
    let reveals = headers_with_a_reveal(&sim, 0);
    assert_eq!(reveals.len(), 1, "{reveals:?}");
    let block = sim.node(0).chain.get_block_by_num(reveals[0].0).unwrap().unwrap();
    assert_eq!(block.block.block.deltaCommits.as_ref().map(Vec::len), Some(1));
    // the next checkpoint
    sim.run_for(secs(5));
    let next = sim.min_commit();
    assert!(next > through);
    finish(&mut sim, 0, next, id_of(next));
    assert!(wait_attested(&mut sim, next, secs(10)), "{}", sim.describe());
}

#[test]
fn seven_producers_of_which_two_never_commit_still_attest() {
    let mut sim = Sim::new(seed_or(302));
    sim.setup(&bft(&SEVEN));
    for round in 0..3 {
        let through = a_checkpoint(&mut sim);
        finish_all(&mut sim, &[0, 1, 2, 3, 4], through);
        assert!(wait_attested(&mut sim, through, secs(30)), "round {round}\n{}", sim.describe());
        for i in 0..7 {
            assert_eq!(revealed(&sim, i), Some(DeltaSetRef { through, id: id_of(through) }), "node {i}");
        }
    }
    sim.assert_one_head();
}

#[test]
fn seven_producers_of_which_three_never_commit_never_attest_and_the_chain_runs() {
    let mut sim = Sim::new(seed_or(303));
    sim.setup(&bft(&SEVEN));
    let mut made = Vec::new();
    for _ in 0..3 {
        let through = a_checkpoint(&mut sim);
        finish_all(&mut sim, &[0, 1, 2, 3], through);
        made.push(through);
        sim.run_for(secs(20));
    }
    for i in 0..7 {
        assert_eq!(attested(&sim, i), None, "node {i}\n{}", sim.describe());
        assert_eq!(revealed(&sim, i), None);
        assert!(headers_with_a_reveal(&sim, i).is_empty());
    }
    // nothing is removed: every commit is still a row
    let open = open_commits(&sim, 6);
    assert_eq!(open.len(), 4 * made.len(), "{open:?}");
    // and the chain runs
    sim.assert_progress(secs(30), 5);
    sim.assert_one_head();
    // the three catch up at the newest checkpoint: it is attested and closes the older ones
    let newest = *made.last().unwrap();
    finish_all(&mut sim, &[4, 5, 6], newest);
    assert!(wait_attested(&mut sim, newest, secs(30)), "{}", sim.describe());
    assert!(open_commits(&sim, 0).is_empty());
}

#[test]
fn a_producer_that_commits_garbage_is_on_record_and_the_rest_attest() {
    let mut sim = Sim::new(seed_or(304));
    sim.setup(&bft(&SEVEN));
    let through = a_checkpoint(&mut sim);
    // g commits to another id, first
    finish(&mut sim, 6, through, [0xee; 32]);
    sim.run_for(secs(5));
    assert!(open_commits(&sim, 0).contains(&(through, "g".to_string())), "{}", sim.describe());
    finish_all(&mut sim, &[0, 1, 2, 3], through);
    sim.run_for(secs(10));
    // four that match and one that does not: not attested
    assert_eq!(attested(&sim, 0), None, "{}", sim.describe());
    finish_all(&mut sim, &[4], through);
    assert!(wait_attested(&mut sim, through, secs(30)), "{}", sim.describe());
    for i in 0..7 {
        assert_eq!(revealed(&sim, i), Some(DeltaSetRef { through, id: id_of(through) }), "node {i}");
    }
    // the evidence: a block of the chain holds g's commit, which is not the hash of the attested id
    let node = sim.node(0);
    let mut evidence = None;
    for num in 2..=node.chain.get_head().blockNum {
        if let Ok(Some(block)) = node.chain.get_block_by_num(num) {
            for commit in block.block.block.deltaCommits.iter().flatten() {
                if commit.producer == account("g") {
                    evidence = Some(commit.clone());
                }
            }
        }
    }
    let evidence = evidence.expect("g's commit in a block");
    assert_ne!(evidence.commit, psibase::delta_commit_hash(&id_of(through), account("g"), through));
}

#[test]
fn a_slow_producer_commits_to_a_checkpoint_the_others_left_behind() {
    let mut sim = Sim::new(seed_or(305));
    sim.setup(&bft(&["a", "b", "c", "d"]));
    // three are needed; a and b are fast, c and d slow
    let c0 = a_checkpoint(&mut sim);
    finish_all(&mut sim, &[0, 1], c0);
    let c1 = a_checkpoint(&mut sim);
    finish_all(&mut sim, &[0, 1], c1);
    let c2 = a_checkpoint(&mut sim);
    finish_all(&mut sim, &[0, 1], c2);
    assert!(c0 < c1 && c1 < c2);
    sim.run_for(secs(5));
    assert_eq!(attested(&sim, 0), None);
    // c reaches c2 before it commits to c0: c2 is revealed and closes c0 and c1
    finish_all(&mut sim, &[2], c2);
    assert!(wait_attested(&mut sim, c2, secs(30)), "{}", sim.describe());
    assert_eq!(revealed(&sim, 3), Some(DeltaSetRef { through: c2, id: id_of(c2) }));
    assert!(open_commits(&sim, 3).is_empty());
    // c's late commit to c0 is in no block, and nothing goes back
    finish_all(&mut sim, &[2, 3], c0);
    sim.run_for(secs(10));
    assert!(open_commits(&sim, 0).is_empty(), "{:?}", open_commits(&sim, 0));
    assert_eq!(headers_with_a_reveal(&sim, 0).iter().map(|(_, through)| *through).collect::<Vec<_>>(), vec![c2]);
    sim.assert_one_head();
}

#[test]
fn a_leader_that_leaves_the_commits_out_delays_only_until_the_next_leader() {
    let mut sim = Sim::new(seed_or(306));
    sim.setup(&bft(&["a", "b", "c", "d"]));
    let through = a_checkpoint(&mut sim);
    let leader = sim.producing().expect("a leader");
    // every producer commits; the leader leaves what it holds out of its
    // blocks (the producers offer their commits again and again: it has
    // them)
    let all: Vec<usize> = (0..4).collect();
    sim.with_node(leader, |node| node.chain.delta_attest_left_out = true);
    finish_all(&mut sim, &all, through);
    sim.run_for(secs(10));
    assert_eq!(sim.producing(), Some(leader), "{}", sim.describe());
    assert_eq!(attested(&sim, 0), None, "{}", sim.describe());
    assert!(open_commits(&sim, 0).is_empty());
    // the leader goes; the next one has the commits the producers sent it
    sim.shutdown(leader);
    assert!(wait_attested(&mut sim, through, secs(120)), "{}", sim.describe());
    let other = (leader + 1) % 4;
    assert_eq!(revealed(&sim, other), Some(DeltaSetRef { through, id: id_of(through) }));
}

/// Message 48 is not signed and comes from any peer. A commit somebody
/// made up in a producer's name for its next checkpoint, arriving before
/// the producer's own, is not held (it does not verify at the head), so
/// the real one is not a duplicate of it: the set is attested.
#[test]
fn a_made_up_commit_that_comes_first_does_not_shut_out_the_real_one() {
    let mut sim = Sim::new(seed_or(311));
    sim.setup(&cft(&["a"]));
    sim.run_for(secs(5));
    let through = sim.min_commit();
    let producer = sim.node(0).self_;
    sim.with_node(0, |node| {
        node.recv_delta_commit(psibase::DeltaCommit {
            producer,
            through,
            commit: Checksum256::from([7; 32]),
            proof: vec![1, 2, 3],
        })
    });
    assert_eq!(sim.node(0).delta_attest.commits_refused, 1);
    assert!(sim.node(0).chain.delta_commits_held.is_empty());
    finish(&mut sim, 0, through, id_of(through));
    assert_eq!(sim.node(0).chain.delta_commits_held.len(), 1);
    assert!(wait_attested(&mut sim, through, secs(10)), "{}", sim.describe());
    assert_eq!(revealed(&sim, 0), Some(DeltaSetRef { through, id: id_of(through) }));
}

/// The same from the other side: among four producers, every node is
/// given made-up commits of every producer for the checkpoint before the
/// producers finish it. (The producers of this harness have no key:
/// the one proof that verifies for them is the empty one, L4, so a
/// made-up commit has another.)
#[test]
fn made_up_commits_of_every_producer_do_not_stop_four_producers() {
    let mut sim = Sim::new(seed_or(312));
    sim.setup(&bft(&["a", "b", "c", "d"]));
    let through = a_checkpoint(&mut sim);
    let names: Vec<_> = (0..4).map(|i| sim.node(i).self_).collect();
    for index in 0..4 {
        for producer in &names {
            let producer = *producer;
            sim.with_node(index, |node| {
                node.recv_delta_commit(psibase::DeltaCommit { producer, through, commit: Checksum256::from([9; 32]), proof: vec![4, 5, 6] })
            });
        }
        assert_eq!(sim.node(index).delta_attest.commits_refused, 4);
    }
    finish_all(&mut sim, &[0, 1, 2, 3], through);
    assert!(wait_attested(&mut sim, through, secs(30)), "{}", sim.describe());
}

/// A producer offers its commit again until an irreversible block has
/// it. The leader lost what the producers sent it (once, before this
/// rule, and for good); it stays the leader, and the set is attested.
#[test]
fn a_commit_the_leader_lost_is_offered_again() {
    let mut sim = Sim::new(seed_or(313));
    sim.setup(&bft(&["a", "b", "c", "d"]));
    let through = a_checkpoint(&mut sim);
    let leader = sim.producing().expect("a leader");
    let others: Vec<usize> = (0..4).filter(|i| *i != leader).collect();
    // the leader leaves everything out while the commits come, then
    // loses them
    sim.with_node(leader, |node| node.chain.delta_attest_left_out = true);
    finish_all(&mut sim, &[0, 1, 2, 3], through);
    sim.run_for(secs(2));
    sim.with_node(leader, |node| {
        node.chain.delta_commits_held.clear();
        node.chain.delta_attest_left_out = false;
    });
    assert_eq!(attested(&sim, 0), None, "{}", sim.describe());
    assert!(wait_attested(&mut sim, through, secs(40)), "{}", sim.describe());
    assert_eq!(sim.producing(), Some(leader), "{}", sim.describe());
    assert!(others.iter().any(|i| sim.node(*i).delta_attest.commits_offered_again >= 1));
    // and once it is irreversible nobody offers it any more
    sim.run_for(secs(10));
    let offered: Vec<u64> = (0..4).map(|i| sim.node(i).delta_attest.commits_offered_again).collect();
    sim.run_for(secs(10));
    assert_eq!(offered, (0..4).map(|i| sim.node(i).delta_attest.commits_offered_again).collect::<Vec<_>>());
}

#[test]
fn a_leader_that_did_not_merge_is_told_the_id() {
    let mut sim = Sim::new(seed_or(307));
    sim.setup(&bft(&["a", "b", "c", "d"]));
    let through = a_checkpoint(&mut sim);
    let leader = sim.producing().expect("a leader");
    let others: Vec<usize> = (0..4).filter(|i| *i != leader).collect();
    finish_all(&mut sim, &others, through);
    assert!(wait_attested(&mut sim, through, secs(30)), "{}", sim.describe());
    assert_eq!(sim.producing(), Some(leader));
    assert!(sim.node(leader).delta_attest.reveals_received >= 1);
    assert_eq!(sim.node(leader).delta_attest.commits_made, 0);
}

// C9
#[test]
fn a_block_within_a_change_of_the_producers_is_not_attested_and_the_next_checkpoint_is() {
    let mut sim = Sim::new(seed_or(308));
    sim.setup(&bft(&["a", "b", "c", "d"]));
    sim.add_all(&["e", "f", "g"]);
    sim.connect_all();
    sim.assert_progress(secs(60), 3);
    let leader = sim.producing().expect("a leader");
    sim.set_producers(leader, &bft(&SEVEN));
    // a block that leaves the change pending
    let pending = |sim: &Sim| sim.node(0).chain.head_state_pending_producers();
    assert!(sim.run_until(secs(30), millis(100), |sim| pending(sim)), "{}", sim.describe());
    let within = sim.nodes[0].head().header.blockNum;
    assert!(sim.run_until(secs(120), millis(500), |sim| !pending(sim) && sim.min_commit() > within + 2), "{}", sim.describe());
    let all: Vec<usize> = (0..7).collect();
    finish_all(&mut sim, &all, within);
    sim.run_for(secs(10));
    for i in 0..7 {
        assert_eq!(attested(&sim, i), None, "node {i}\n{}", sim.describe());
        assert!(open_commits(&sim, i).is_empty(), "node {i}: {:?}", open_commits(&sim, i));
    }
    // the next one, under the seven
    let through = a_checkpoint(&mut sim);
    assert!(through > within);
    finish_all(&mut sim, &[0, 1, 2, 3, 4], through);
    assert!(wait_attested(&mut sim, through, secs(60)), "{}", sim.describe());
    sim.assert_one_head();
}
