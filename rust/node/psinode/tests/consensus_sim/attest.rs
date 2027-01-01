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
    sim.node(index)
        .chain
        .delta_attest_at_head()
        .expect("the rows")
        .0
}

/// The (checkpoint, producer) of the commits in the head of node `index`.
fn open_commits(sim: &Sim, index: usize) -> Vec<(u32, String)> {
    let (_, commits) = sim
        .node(index)
        .chain
        .delta_attest_at_head()
        .expect("the rows");
    commits
        .iter()
        .map(|c| (c.through, c.producer.to_string()))
        .collect()
}

fn attested(sim: &Sim, index: usize) -> Option<u32> {
    sim.node(index)
        .delta_set_attested()
        .map(|(_, set)| set.through)
}

/// Runs until every node that is up has `through` attested.
fn wait_attested(sim: &mut Sim, through: u32, limit: Duration) -> bool {
    sim.run_until(limit, millis(500), |sim| {
        (0..sim.nodes.len())
            .all(|i| !sim.nodes[i].up() || attested(sim, i).is_some_and(|t| t >= through))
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
    assert!(
        wait_attested(&mut sim, through, secs(10)),
        "{}",
        sim.describe()
    );
    assert_eq!(
        revealed(&sim, 0),
        Some(DeltaSetRef {
            through,
            id: id_of(through)
        })
    );
    assert!(open_commits(&sim, 0).is_empty());
    // the block that reveals holds the commit too
    let reveals = headers_with_a_reveal(&sim, 0);
    assert_eq!(reveals.len(), 1, "{reveals:?}");
    let block = sim
        .node(0)
        .chain
        .get_block_by_num(reveals[0].0)
        .unwrap()
        .unwrap();
    assert_eq!(
        block.block.block.deltaCommits.as_ref().map(Vec::len),
        Some(1)
    );
    // the next checkpoint
    sim.run_for(secs(5));
    let next = sim.min_commit();
    assert!(next > through);
    finish(&mut sim, 0, next, id_of(next));
    assert!(
        wait_attested(&mut sim, next, secs(10)),
        "{}",
        sim.describe()
    );
}

#[test]
fn seven_producers_of_which_two_never_commit_still_attest() {
    let mut sim = Sim::new(seed_or(302));
    sim.setup(&bft(&SEVEN));
    for round in 0..3 {
        let through = a_checkpoint(&mut sim);
        finish_all(&mut sim, &[0, 1, 2, 3, 4], through);
        assert!(
            wait_attested(&mut sim, through, secs(30)),
            "round {round}\n{}",
            sim.describe()
        );
        for i in 0..7 {
            assert_eq!(
                revealed(&sim, i),
                Some(DeltaSetRef {
                    through,
                    id: id_of(through)
                }),
                "node {i}"
            );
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
    assert!(
        wait_attested(&mut sim, newest, secs(30)),
        "{}",
        sim.describe()
    );
    assert!(open_commits(&sim, 0).is_empty());
}

#[test]
fn a_producer_that_commits_garbage_is_on_record_and_the_rest_attest() {
    let mut sim = Sim::new(seed_or(304));
    sim.setup(&bft(&SEVEN));
    let through = a_checkpoint(&mut sim);
    // g commits to another id, first
    finish(&mut sim, 6, through, [0xee; 32].into());
    sim.run_for(secs(5));
    assert!(
        open_commits(&sim, 0).contains(&(through, "g".to_string())),
        "{}",
        sim.describe()
    );
    finish_all(&mut sim, &[0, 1, 2, 3], through);
    sim.run_for(secs(10));
    // four that match and one that does not: not attested
    assert_eq!(attested(&sim, 0), None, "{}", sim.describe());
    finish_all(&mut sim, &[4], through);
    assert!(
        wait_attested(&mut sim, through, secs(30)),
        "{}",
        sim.describe()
    );
    for i in 0..7 {
        assert_eq!(
            revealed(&sim, i),
            Some(DeltaSetRef {
                through,
                id: id_of(through)
            }),
            "node {i}"
        );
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
    assert_ne!(
        evidence.commit,
        psibase::delta_commit_hash(&id_of(through), account("g"), through)
    );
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
    assert_eq!(
        revealed(&sim, 3),
        Some(DeltaSetRef {
            through: c2,
            id: id_of(c2)
        })
    );
    assert!(open_commits(&sim, 3).is_empty());
    // c's late commit to c0 is in no block, and nothing goes back
    finish_all(&mut sim, &[2, 3], c0);
    sim.run_for(secs(10));
    assert!(
        open_commits(&sim, 0).is_empty(),
        "{:?}",
        open_commits(&sim, 0)
    );
    assert_eq!(
        headers_with_a_reveal(&sim, 0)
            .iter()
            .map(|(_, through)| *through)
            .collect::<Vec<_>>(),
        vec![c2]
    );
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
    assert!(
        wait_attested(&mut sim, through, secs(120)),
        "{}",
        sim.describe()
    );
    let other = (leader + 1) % 4;
    assert_eq!(
        revealed(&sim, other),
        Some(DeltaSetRef {
            through,
            id: id_of(through)
        })
    );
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
    assert!(
        wait_attested(&mut sim, through, secs(10)),
        "{}",
        sim.describe()
    );
    assert_eq!(
        revealed(&sim, 0),
        Some(DeltaSetRef {
            through,
            id: id_of(through)
        })
    );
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
                node.recv_delta_commit(psibase::DeltaCommit {
                    producer,
                    through,
                    commit: Checksum256::from([9; 32]),
                    proof: vec![4, 5, 6],
                })
            });
        }
        assert_eq!(sim.node(index).delta_attest.commits_refused, 4);
    }
    finish_all(&mut sim, &[0, 1, 2, 3], through);
    assert!(
        wait_attested(&mut sim, through, secs(30)),
        "{}",
        sim.describe()
    );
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
    assert!(
        wait_attested(&mut sim, through, secs(40)),
        "{}",
        sim.describe()
    );
    assert_eq!(sim.producing(), Some(leader), "{}", sim.describe());
    assert!(others
        .iter()
        .any(|i| sim.node(*i).delta_attest.commits_offered_again >= 1));
    // and once it is irreversible nobody offers it any more
    sim.run_for(secs(10));
    let offered: Vec<u64> = (0..4)
        .map(|i| sim.node(i).delta_attest.commits_offered_again)
        .collect();
    sim.run_for(secs(10));
    assert_eq!(
        offered,
        (0..4)
            .map(|i| sim.node(i).delta_attest.commits_offered_again)
            .collect::<Vec<_>>()
    );
}

/// What a node holds is bounded whether it makes blocks or not. A node
/// that follows is sent 5000 commits of accounts that are no producers,
/// 5000 ids of checkpoints nobody committed to, and commits in each
/// producer's name: nothing of it is held. What it holds of the real
/// commits and ids is forgotten when a block reveals the set, on the
/// node that makes no block too; and a set is attested all the while.
#[test]
fn what_a_node_that_makes_no_block_holds_is_bounded() {
    let mut sim = Sim::new(seed_or(314));
    sim.setup(&bft(&["a", "b", "c", "d"]));
    let through = a_checkpoint(&mut sim);
    let leader = sim.producing().expect("a leader");
    let follower = (leader + 1) % 4;
    let names: Vec<_> = (0..4).map(|i| sim.node(i).self_).collect();
    let head = sim.node(follower).chain.get_head().blockNum;
    sim.with_node(follower, |node| {
        for n in 0..5000u32 {
            node.recv_delta_commit(psibase::DeltaCommit {
                producer: psibase::AccountNumber::from(0x1000_0000u64 + n as u64),
                through: through.min(head),
                commit: Checksum256::from([3; 32]),
                proof: vec![1, 2, 3],
            });
            node.recv_delta_reveal(DeltaSetRef {
                through: head + 1 + n,
                id: Checksum256::from([4; 32]),
            });
        }
        for producer in &names {
            for n in 0..20u8 {
                node.recv_delta_commit(psibase::DeltaCommit {
                    producer: *producer,
                    through,
                    commit: Checksum256::from([n; 32]),
                    proof: vec![n, 1],
                });
            }
        }
    });
    {
        let node = sim.node(follower);
        assert_eq!(node.chain.delta_commits_held.len(), 0);
        assert_eq!(node.chain.delta_sets_known.len(), 0);
        assert_eq!(node.delta_attest.commits_refused, 5000 + 80);
        assert_eq!(node.delta_attest.reveals_refused, 5000);
    }
    // the real ones: held, the set attested, and then forgotten by the
    // node that made no block as well
    finish_all(&mut sim, &[0, 1, 2, 3], through);
    assert!(
        wait_attested(&mut sim, through, secs(40)),
        "{}",
        sim.describe()
    );
    sim.run_for(secs(3));
    assert_eq!(sim.producing(), Some(leader), "{}", sim.describe());
    for index in 0..4 {
        let node = sim.node(index);
        assert!(
            node.chain.delta_commits_held.is_empty(),
            "node {index} holds {:?}",
            node.chain.delta_commits_held
        );
        assert!(
            node.chain.delta_sets_known.is_empty(),
            "node {index} knows {:?}",
            node.chain.delta_sets_known
        );
    }
    // a commit and an id for the checkpoint a reveal has closed
    sim.with_node(follower, |node| {
        let before = (
            node.delta_attest.commits_refused,
            node.delta_attest.reveals_refused,
        );
        node.recv_delta_reveal(DeltaSetRef {
            through,
            id: id_of(through),
        });
        node.delta_set_finished(through, id_of(through));
        assert_eq!(node.delta_attest.reveals_refused, before.1 + 1);
    });
    sim.run_for(secs(2));
    assert!(sim.node(follower).chain.delta_commits_held.is_empty());
    assert!(sim.node(follower).chain.delta_sets_known.is_empty());

    // The sets a node made itself: the newest 16 checkpoints.
    let from = sim.node(follower).chain.get_head().blockNum;
    sim.with_node(follower, |node| {
        for n in 1..=40u32 {
            node.chain.know_delta_set(DeltaSetRef {
                through: from + n,
                id: id_of(from + n),
            });
        }
    });
    let known = &sim.node(follower).chain.delta_sets_known;
    assert_eq!(known.len(), 16);
    assert_eq!(known.iter().map(|s| s.through).min(), Some(from + 25));
}

/// Message 49 is not signed. An id is kept only if a commit the node has
/// is to it: a made-up id for the very checkpoint the producers
/// committed to is not kept, and does not take the place of the right
/// one, which the leader that did not merge then reveals.
#[test]
fn a_made_up_id_is_not_kept_and_does_not_shut_out_the_right_one() {
    let mut sim = Sim::new(seed_or(315));
    sim.setup(&bft(&["a", "b", "c", "d"]));
    let through = a_checkpoint(&mut sim);
    let leader = sim.producing().expect("a leader");
    let others: Vec<usize> = (0..4).filter(|i| *i != leader).collect();
    sim.with_node(leader, |node| {
        node.recv_delta_reveal(DeltaSetRef {
            through,
            id: Checksum256::from([5; 32]),
        });
        assert_eq!(node.delta_attest.reveals_refused, 1);
        assert!(node.chain.delta_sets_known.is_empty());
    });
    finish_all(&mut sim, &others, through);
    // (again while the commits are there)
    sim.run_for(millis(300));
    sim.with_node(leader, |node| {
        node.recv_delta_reveal(DeltaSetRef {
            through,
            id: Checksum256::from([5; 32]),
        })
    });
    assert!(
        wait_attested(&mut sim, through, secs(40)),
        "{}",
        sim.describe()
    );
    assert_eq!(sim.producing(), Some(leader));
    assert_eq!(
        revealed(&sim, leader),
        Some(DeltaSetRef {
            through,
            id: id_of(through)
        })
    );
    assert!(sim.node(leader).delta_attest.reveals_refused >= 2);
}

#[test]
fn a_leader_that_did_not_merge_is_told_the_id() {
    let mut sim = Sim::new(seed_or(307));
    sim.setup(&bft(&["a", "b", "c", "d"]));
    let through = a_checkpoint(&mut sim);
    let leader = sim.producing().expect("a leader");
    let others: Vec<usize> = (0..4).filter(|i| *i != leader).collect();
    finish_all(&mut sim, &others, through);
    assert!(
        wait_attested(&mut sim, through, secs(30)),
        "{}",
        sim.describe()
    );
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
    assert!(
        sim.run_until(secs(30), millis(100), |sim| pending(sim)),
        "{}",
        sim.describe()
    );
    let within = sim.nodes[0].head().header.blockNum;
    assert!(
        sim.run_until(secs(120), millis(500), |sim| !pending(sim)
            && sim.min_commit() > within + 2),
        "{}",
        sim.describe()
    );
    let all: Vec<usize> = (0..7).collect();
    finish_all(&mut sim, &all, within);
    sim.run_for(secs(10));
    for i in 0..7 {
        assert_eq!(attested(&sim, i), None, "node {i}\n{}", sim.describe());
        assert!(
            open_commits(&sim, i).is_empty(),
            "node {i}: {:?}",
            open_commits(&sim, i)
        );
    }
    // the next one, under the seven
    let through = a_checkpoint(&mut sim);
    assert!(through > within);
    finish_all(&mut sim, &[0, 1, 2, 3, 4], through);
    assert!(
        wait_attested(&mut sim, through, secs(60)),
        "{}",
        sim.describe()
    );
    sim.assert_one_head();
}

/// A node told of its own set at a checkpoint again with another id
/// stays committed to the first, and says so.
#[test]
fn a_node_told_of_its_own_set_with_another_id_stays_committed_to_the_first() {
    let mut sim = Sim::new(seed_or(331));
    sim.setup(&cft(&["a"]));
    sim.run_for(secs(5));
    let through = sim.min_commit();
    finish(&mut sim, 0, through, id_of(through));
    finish(&mut sim, 0, through, id_of(through));
    assert_eq!(
        sim.node(0).delta_attest.own_sets_changed,
        0,
        "the same id again is nothing"
    );
    finish(&mut sim, 0, through, id_of(through + 1000));
    assert_eq!(sim.node(0).delta_attest.own_sets_changed, 1);
    assert_eq!(sim.node(0).delta_attest.commits_made, 1);
    assert!(
        wait_attested(&mut sim, through, secs(10)),
        "{}",
        sim.describe()
    );
    assert_eq!(
        revealed(&sim, 0),
        Some(DeltaSetRef {
            through,
            id: id_of(through)
        }),
        "the first id is the one revealed"
    );
}

// ---- a producer's key changes before its commit is in the chain ----
// (https://github.com/gofractally/psibase/issues/2496)

/// A verify service that tells keys apart. A claim holds four bytes
/// 0xB1 (the first key) or four bytes 0xB2 (the second); the proof of
/// the first key is bytes 0xA1 and of the second 0xA2. The service traps
/// unless the proof is the one of the claim's key, and then accepts by
/// answering `true`, the one byte 01.
const VERIFY_KEYS: &str = r#"
(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  ;; (the arguments are placed at 1024)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64) (param $at i32) (param $n i32)
    (local $i i32) (local $w i32) (local $proof i32) (local $claim i32)
    (if (i32.gt_u (local.get $n) (i32.const 60000)) (then unreachable))
    (block $done
      (loop $next
        (br_if $done (i32.gt_u (i32.add (local.get $i) (i32.const 4)) (local.get $n)))
        (local.set $w (i32.load align=1 (i32.add (local.get $at) (local.get $i))))
        (if (i32.eq (local.get $w) (i32.const 0xA1A1A1A1)) (then (local.set $proof (i32.or (local.get $proof) (i32.const 1)))))
        (if (i32.eq (local.get $w) (i32.const 0xA2A2A2A2)) (then (local.set $proof (i32.or (local.get $proof) (i32.const 2)))))
        (if (i32.eq (local.get $w) (i32.const 0xB1B1B1B1)) (then (local.set $claim (i32.or (local.get $claim) (i32.const 1)))))
        (if (i32.eq (local.get $w) (i32.const 0xB2B2B2B2)) (then (local.set $claim (i32.or (local.get $claim) (i32.const 2)))))
        (local.set $i (i32.add (local.get $i) (i32.const 1)))
        (br $next)))
    (if (i32.eqz (local.get $proof)) (then unreachable))
    (if (i32.ne (local.get $proof) (local.get $claim)) (then unreachable))
    (call $setRetval (i32.const 0) (i32.const 1))))
"#;

/// A prover that holds both keys of every producer.
struct BothKeys;

impl psinode_prover::Prover for BothKeys {
    fn prove(
        &self,
        _data: &[u8],
        claim: &psibase::Claim,
    ) -> Result<Vec<u8>, psinode_prover::Error> {
        let has = |tag: u8| claim.rawData.windows(4).any(|w| w == [tag; 4]);
        Ok(if claim.verifier != verify_keys() {
            Vec::new()
        } else if has(0xB1) {
            vec![0xA1; 8]
        } else if has(0xB2) {
            vec![0xA2; 8]
        } else {
            Vec::new()
        })
    }
    fn remove(&self, _claim: &psibase::Claim) -> bool {
        false
    }
    fn get_keys(&self, _out: &mut Vec<psinode_prover::HeldKey>) {}
    fn get_claim_keys(&self, _out: &mut Vec<psibase::ClaimKey>) {}
}

/// The hash a claim names to be checked by [`VERIFY_KEYS`].
fn verify_keys() -> psibase::Checksum256 {
    verify_hash(&wat::parse_str(VERIFY_KEYS).unwrap())
}

const KEYED: [&str; 3] = ["a", "b", "c"];

fn key_of(name: &str, tag: u8) -> psibase::Claim {
    let mut raw = vec![tag; 4];
    raw.extend_from_slice(name.as_bytes());
    psibase::Claim {
        verifier: verify_keys(),
        rawData: raw,
    }
}

fn with_keys(tag: u8) -> psibase::ConsensusData {
    psibase::ConsensusData::CftConsensus(psibase::CftConsensus {
        producers: KEYED
            .iter()
            .map(|name| psibase::Producer {
                name: account(name),
                auth: key_of(name, tag),
                finality: None,
            })
            .collect(),
    })
}

/// Asks for the producers to take the keys `tag`, and runs until every
/// node has them with no change pending. The block that announces it.
fn change_keys(sim: &mut Sim, tag: u8) -> u32 {
    sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
    let leader = sim.producing().expect("a block is being built");
    sim.set_producers(leader, &with_keys(tag));
    let announced = sim.nodes[leader].head().header.blockNum + 1;
    let expected = key_of("a", tag);
    let ended = sim.run_until(secs(120), millis(200), |sim| {
        (0..KEYED.len()).all(|index| {
            let state = sim.node(index).chain.get_head_state();
            state.next_producers.is_none()
                && state.producers.get_claim(account("a")).as_ref() == Some(&expected)
        })
    });
    assert!(
        ended,
        "the change to the keys {tag:#x} did not end:\n{}",
        sim.describe()
    );
    announced
}

/// Three CFT producers with their first keys under a verify service that
/// tells keys apart, and no leader that puts commits in its blocks.
fn three_with_first_keys(seed: u64) -> Sim {
    let mut sim = Sim::new(seed_or(seed));
    sim.add_all(&KEYED);
    sim.connect_all();
    sim.boot(0, &cft(&KEYED));
    for index in 0..KEYED.len() {
        sim.with_node(index, |node| {
            let prover = psinode_prover::CompoundProver::new();
            prover.add(std::sync::Arc::new(BothKeys));
            node.set_prover(std::sync::Arc::new(prover));
            node.chain.delta_attest_left_out = true;
        });
    }
    sim.run_for(secs(5));
    sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
    let leader = sim.producing().expect("a block is being built");
    sim.set_verify(leader, "verify-k", wat::parse_str(VERIFY_KEYS).unwrap());
    let there = sim.run_until(secs(60), millis(100), |sim| {
        (0..KEYED.len()).all(|index| {
            let state = sim.node(index).chain.get_head_state();
            state.next_producers.is_none()
                && state
                    .producers
                    .consensus
                    .services
                    .iter()
                    .any(|s| s.codeNum == account("verify-k"))
        })
    });
    assert!(
        there,
        "the verify service did not become one of the consensus:\n{}",
        sim.describe()
    );
    change_keys(&mut sim, 0xB1);
    sim
}

/// Every producer commits to a checkpoint with its first key, and the
/// keys change before any block has the commits. Each producer signs its
/// commit again with its second key, and the checkpoint is attested.
#[test]
fn a_commit_is_signed_again_when_the_key_of_its_producer_changes() {
    let mut sim = three_with_first_keys(311);
    let through = a_checkpoint(&mut sim);
    finish_all(&mut sim, &[0, 1, 2], through);
    for index in 0..3 {
        assert_eq!(sim.node(index).delta_attest.commits_made, 1, "node {index}");
    }
    let announced = change_keys(&mut sim, 0xB2);
    assert!(through < announced);
    sim.run_for(secs(3));
    for index in 0..3 {
        assert_eq!(
            sim.node(index).delta_attest.commits_signed_again,
            1,
            "node {index}\n{}",
            sim.describe()
        );
        // each node holds the three, signed with the second keys
        let held = &sim.node(index).chain.delta_commits_held;
        assert_eq!(held.len(), 3, "node {index}: {held:?}");
        assert!(
            held.iter()
                .all(|c| c.through == through && c.proof == vec![0xA2; 8]),
            "node {index}: {held:?}"
        );
    }
    for index in 0..3 {
        sim.with_node(index, |node| node.chain.delta_attest_left_out = false);
    }
    assert!(
        wait_attested(&mut sim, through, secs(30)),
        "{}",
        sim.describe()
    );
    for index in 0..3 {
        assert_eq!(
            revealed(&sim, index),
            Some(DeltaSetRef {
                through,
                id: id_of(through)
            }),
            "node {index}"
        );
        // signed again once, and not again when nothing changes
        assert_eq!(
            sim.node(index).delta_attest.commits_signed_again,
            1,
            "node {index}"
        );
    }
    sim.assert_one_head();
}

/// What a node holds of a producer for a checkpoint gives way to another
/// commit only when the held one was taken under a key the producer no
/// longer has and the new one verifies.
#[test]
fn a_held_commit_gives_way_only_when_its_key_is_gone_and_the_new_one_verifies() {
    let mut sim = three_with_first_keys(312);
    let through = a_checkpoint(&mut sim);
    let b = account("b");
    let make = |sim: &Sim, tag: u8, id: u8| {
        sim.node(1)
            .chain
            .make_delta_commit(b, &key_of("b", tag), through, &psibase::sha256(&[id]))
            .expect("signed")
    };
    let held_of_b = |sim: &Sim| -> Vec<psibase::DeltaCommit> {
        sim.node(0)
            .chain
            .delta_commits_held
            .iter()
            .filter(|c| c.producer == b)
            .cloned()
            .collect()
    };
    let hold = |sim: &mut Sim, commit: &psibase::DeltaCommit| -> Result<bool, String> {
        let mut out = None;
        sim.with_node(0, |node| {
            out = Some(
                node.chain
                    .hold_delta_commit(commit.clone())
                    .map_err(|e| e.to_string()),
            )
        });
        out.unwrap()
    };
    let first = make(&sim, 0xB1, 1);
    let first_other = make(&sim, 0xB1, 2);
    assert!(hold(&mut sim, &first).unwrap());
    // the same again, and another that verifies: the held one stays
    assert!(!hold(&mut sim, &first).unwrap());
    assert!(!hold(&mut sim, &first_other).unwrap());
    assert_eq!(held_of_b(&sim), vec![first.clone()]);

    change_keys(&mut sim, 0xB2);
    sim.run_for(secs(2));
    // one that does not verify under the key b has now is refused, and
    // the held one stays
    assert!(hold(&mut sim, &first_other).is_err());
    assert_eq!(held_of_b(&sim), vec![first.clone()]);
    // one that does takes its place
    let second = make(&sim, 0xB2, 1);
    assert!(hold(&mut sim, &second).unwrap());
    assert_eq!(held_of_b(&sim), vec![second.clone()]);
    // and is not replaced in its turn while it verifies
    let second_other = make(&sim, 0xB2, 2);
    assert!(!hold(&mut sim, &second_other).unwrap());
    assert!(!hold(&mut sim, &first).unwrap());
    assert_eq!(held_of_b(&sim), vec![second]);
}

/// Which blocks are within a change (C9), block by block: the change is
/// announced by block A and ended by the header of block E (the first
/// whose `commitNum` is at or above A). The state after each of A..E
/// has the change pending, E included: the block after E is the one
/// that promotes. `changes` is A..E. A checkpoint at E is not attested;
/// one at E + 1 is.
#[test]
fn the_block_whose_header_ends_a_change_is_within_it_and_the_next_is_not() {
    let mut sim = three_with_first_keys(313);
    for index in 0..3 {
        sim.with_node(index, |node| node.chain.delta_attest_left_out = false);
    }
    sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
    let leader = sim.producing().expect("a block is being built");
    sim.set_producers(leader, &with_keys(0xB2));
    // (block, commitNum of its header, the header state has a next set,
    // the state after the block has consensus.next)
    let mut seen: Vec<(u32, u32, bool, bool)> = Vec::new();
    let mut after = 0;
    while after < 4 {
        sim.run_for(millis(50));
        let node = sim.node(0);
        let head = node.chain.get_head().clone();
        if seen.last().is_some_and(|row| row.0 == head.blockNum) {
            continue;
        }
        assert!(
            seen.last().is_none_or(|row| row.0 + 1 == head.blockNum),
            "a block was not seen: {seen:?} then {}",
            head.blockNum
        );
        let (pending, _) = node
            .chain
            .delta_attest_changes_at_head()
            .expect("the state");
        seen.push((
            head.blockNum,
            head.commitNum,
            node.chain.head_state_pending_producers(),
            pending,
        ));
        if seen.iter().any(|row| row.3) && !pending {
            after += 1;
        }
        assert!(seen.len() < 60, "the change did not end: {seen:?}");
    }
    let (_, changes) = sim
        .node(0)
        .chain
        .delta_attest_changes_at_head()
        .expect("the state");
    let announced = seen
        .iter()
        .find(|row| row.3)
        .expect("a block with the change pending")
        .0;
    let ended = seen
        .iter()
        .rev()
        .find(|row| row.3)
        .expect("a block with the change pending")
        .0;
    let in_changes = |num: u32| changes.iter().any(|c| c.first <= num && num <= c.last);
    for (num, commit_num, header_next, pending) in &seen {
        println!(
            "block {num}: commitNum {commit_num}{}; the header state {} a next set; the state after it {} consensus.next; {} `changes`",
            if *num == announced { " (announces)" } else if *num == ended { " (its header ends the change)" } else { "" },
            if *header_next { "has" } else { "has not" },
            if *pending { "has" } else { "has not" },
            if in_changes(*num) { "in" } else { "not in" },
        );
    }
    println!(
        "changes: {:?}",
        changes
            .iter()
            .map(|c| (c.first, c.last))
            .collect::<Vec<_>>()
    );
    // the header of `ended` is the first whose commitNum reaches the announcing block
    let commit_num = |num: u32| seen.iter().find(|row| row.0 == num).expect("seen").1;
    assert!(commit_num(ended) >= announced, "{seen:?}");
    assert!(
        (announced + 1..ended).all(|num| commit_num(num) < announced),
        "{seen:?}"
    );
    // the header state and the status row agree on every block
    assert!(seen.iter().all(|row| row.2 == row.3), "{seen:?}");
    // `changes` has exactly the blocks announced..=ended of this change
    assert!(
        changes
            .iter()
            .any(|c| c.first == announced && c.last == ended),
        "{announced}..{ended}: {changes:?}"
    );
    assert!(!in_changes(announced - 1) && !in_changes(ended + 1));

    // a checkpoint at the block whose header ends the change: its
    // commits are held and never enter a block
    assert!(
        sim.run_until(secs(30), millis(200), |sim| sim.min_commit() > ended + 1),
        "{}",
        sim.describe()
    );
    finish_all(&mut sim, &[0, 1, 2], ended);
    sim.run_for(secs(8));
    for index in 0..3 {
        assert_eq!(
            attested(&sim, index),
            None,
            "node {index}\n{}",
            sim.describe()
        );
        assert!(
            open_commits(&sim, index).is_empty(),
            "node {index}: {:?}",
            open_commits(&sim, index)
        );
    }
    // one at the block after it is attested
    finish_all(&mut sim, &[0, 1, 2], ended + 1);
    assert!(
        wait_attested(&mut sim, ended + 1, secs(30)),
        "{}",
        sim.describe()
    );
    for index in 0..3 {
        assert_eq!(
            revealed(&sim, index),
            Some(DeltaSetRef {
                through: ended + 1,
                id: id_of(ended + 1)
            }),
            "node {index}"
        );
    }
    sim.assert_one_head();
}
