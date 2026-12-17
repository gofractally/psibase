//! `libraries/net/test/test_cft_consensus.cpp`.

use crate::harness::*;

fn names(n: usize) -> Vec<&'static str> {
    ["a", "b", "c", "d", "e", "f", "g"][..n].to_vec()
}

/// What the C++ cases check of the chain at their end: one head, of now,
/// with irreversibility two blocks behind (or closer).
fn assert_final(sim: &Sim, exact: bool) {
    sim.assert_one_head();
    sim.assert_head_is_current(0, secs(0));
    let head = sim.nodes[0].head().header;
    if exact {
        assert_eq!(head.commitNum, head.blockNum - 2, "{}", sim.describe());
    } else {
        assert!(head.commitNum >= head.blockNum - 2, "{}", sim.describe());
    }
}

/// C++ "cft crash".
#[test]
fn cft_crash() {
    let mut sim = Sim::new(seed_or(11));
    sim.setup(&cft(&["a", "b", "c"]));
    // This should result in a steady stream of empty blocks
    for _ in 0..30 {
        sim.run_for(secs(10));
        sim.partition_subset(0.5);
    }
    note("Final sync");
    sim.connect_all();
    sim.run_for(secs(30));
    assert_final(&sim, true);
}

/// C++ "cft quorum", every row of its table.
#[test]
fn cft_quorum() {
    for (producers, count) in [(1, 1), (2, 2), (3, 2), (4, 3), (5, 3), (6, 4), (7, 4)] {
        let all = names(producers);
        let mut sim = Sim::new(seed_or(12));
        sim.setup(&cft(&all));
        sim.partition_names(&all[..count]);
        sim.run_for(secs(20));
        let expected = sim.nodes[0].head_id();
        for i in 0..sim.nodes.len() {
            if count == 1 || sim.has_peers(i) {
                assert_eq!(
                    sim.nodes[i].head_id(),
                    expected,
                    "{producers} producers\n{}",
                    sim.describe()
                );
            } else {
                assert_eq!(
                    sim.nodes[i].head_id(),
                    psibase::Checksum256::default(),
                    "{producers} producers\n{}",
                    sim.describe()
                );
            }
        }
        sim.assert_head_is_current(0, secs(0));
        let head = sim.nodes[0].head().header;
        assert!(
            head.commitNum >= head.blockNum - 2,
            "{producers} producers\n{}",
            sim.describe()
        );
    }
}

/// C++ "cft partition".
#[test]
fn cft_partition() {
    let mut sim = Sim::new(seed_or(13));
    sim.setup(&cft(&["a", "b", "c", "d"]));
    // This may advance the chain, because some information is propagated
    // between nodes as the network is repartitioned, but since a quorum is
    // never simultaneously connected, the chain should not be expected
    // to advance.
    for _ in 0..30 {
        sim.run_for(secs(20));
        sim.partition_split();
    }
    note("Final sync");
    sim.connect_all();
    sim.run_for(secs(20));
    assert_final(&sim, false);
}

/// C++ "cft sole producer survives a stall": a node that is the only
/// producer cannot be replaced, so however long its thread is kept busy it
/// goes on with the block it is building instead of standing down for an
/// election that only it can win.
#[test]
fn cft_sole_producer_survives_a_stall() {
    let mut sim = Sim::new(seed_or(14));
    sim.setup(&cft(&["a"]));
    sim.run_for(secs(20));
    let before = sim.nodes[0].head().header;
    for _ in 0..200 {
        // What is due next runs behind something that takes longer than
        // any election timeout
        sim.stall_at_next_due(secs(3600), secs(15));
    }
    sim.run_for(secs(5));
    let after = sim.nodes[0].head().header;
    assert_eq!(after.term, before.term);
    assert!(
        after.blockNum > before.blockNum + 20,
        "{} -> {}",
        before.blockNum,
        after.blockNum
    );
    assert!(
        psinode_native::block_context::block_micros(after.time) >= sim.now_micros() - 2_000_000
    );
}

/// C++ "cft a leader that leaves is replaced at once"
/// (doc/consensus/leaving.md): a leader that stops cleanly says so, and
/// the others choose the next leader then, not when their timers end.
#[test]
fn cft_a_leader_that_leaves_is_replaced_at_once() {
    let mut sim = Sim::new(seed_or(15));
    sim.setup(&cft(&["a", "b", "c"]));
    sim.run_for(secs(30));
    let head = sim.nodes[0].head().header;
    let leaving = sim.index_of(head.producer).unwrap();
    let staying = (0..3).find(|&i| i != leaving).unwrap();
    assert!(sim.is_leader(leaving));
    sim.shutdown(leaving);
    // Less than any timeout that would notice a leader that is gone
    sim.run_for(secs(2));
    let after = sim.nodes[staying].head().header;
    assert!(after.term > head.term, "{}", sim.describe());
    assert_ne!(after.producer, head.producer);
    assert!(after.blockNum > head.blockNum);
}

/// Not in the C++ suite: the leader is killed and started again on its
/// database: with its consensus record; without it, when it waits as a
/// producer without a record does and signs nothing until the wait is over;
/// and without it and without the wait (a forgetful producer, the one
/// fault a set of three tolerates). The chain goes on each time and
/// nothing irreversible is undone.
#[test]
fn cft_the_leader_is_killed_and_restarted() {
    let mut sim = Sim::new(seed_or(16));
    sim.setup(&cft(&["a", "b", "c"]));
    sim.run_for(secs(10));
    for record in [Record::Kept, Record::LostWaits, Record::LostSkipsWait] {
        let leader = (0..3).find(|&i| sim.is_leader(i)).expect("a leader");
        sim.crash(leader);
        // the two others are a quorum
        sim.assert_progress(secs(30), 3);
        sim.restart(leader, record);
        sim.connect_all();
        assert_eq!(
            sim.node(leader).record_waiting(),
            record == Record::LostWaits
        );
        sim.assert_progress(secs(30), 3);
        if record == Record::LostWaits {
            // Until its wait is over it is no voter: the next leader is
            // killed only after that.
            assert!(
                sim.run_until(secs(700), secs(1), |sim| !sim.node(leader).record_waiting()),
                "{}",
                sim.describe()
            );
        }
        sim.run_for(secs(5));
        sim.assert_one_head();
    }
}

/// A leader that cannot start a block makes none, stays up and tries
/// again at each block time, whatever the error. It says so at the first
/// failure and then after 1, 2, 4 ... seconds (60 at most), and in its
/// status; and once more when a block starts again.
#[test]
fn a_leader_that_cannot_start_a_block_tries_again_and_says_so_less_and_less() {
    use psinode::producer::StartFailure;
    let mut sim = Sim::new(seed_or(61));
    sim.setup(&cft(&["a"]));
    sim.run_for(secs(5));
    let status = |sim: &Sim| psinode::status::Status::of(sim.node(0)).json();
    assert!(
        status(&sim).contains("\"blockStartFailure\":null"),
        "{}",
        status(&sim)
    );
    sim.with_node(0, |node| {
        node.chain.start_block_fails = Some(psinode_native::Error::msg("the service said \"no\""))
    });
    let head = sim.nodes[0].head().header.blockNum;
    sim.run_for(secs(20));
    // (the block that was open when the failure began is finished)
    let stopped_at = sim.nodes[0].head().header.blockNum;
    assert!(stopped_at <= head + 1, "{}", sim.describe());
    assert!(sim.nodes[0].up(), "{}", sim.describe());
    let failure = sim
        .node(0)
        .production
        .start_failure
        .clone()
        .expect("the failure is noted");
    // an attempt at each block time
    assert!((17..=21).contains(&failure.attempts), "{failure:?}");
    // lines at 0, 1, 3, 7 and 15 s
    assert_eq!(failure.logged, 5, "{failure:?}");
    let text = status(&sim);
    let since = failure
        .since
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let expected = format!(
        "\"blockStartFailure\":{{\"error\":\"the service said \\\"no\\\"\",\"since\":{since},\"attempts\":{}}}",
        failure.attempts
    );
    assert!(text.contains(&expected), "{text}\n{expected}");
    // much later a line a minute
    sim.run_for(secs(300));
    let later = sim
        .node(0)
        .production
        .start_failure
        .clone()
        .expect("still failing");
    assert_eq!(later.since, failure.since);
    assert!(later.attempts >= failure.attempts + 290, "{later:?}");
    // 0, 1, 3, 7, 15, 31, 63, 123, 183, 243, 303
    assert_eq!(later.logged, 11, "{later:?}");
    assert_eq!(sim.nodes[0].head().header.blockNum, stopped_at);
    // the cause goes: blocks again, and nothing is left of the failure
    sim.with_node(0, |node| node.chain.start_block_fails = None);
    sim.run_for(secs(3));
    assert!(
        sim.nodes[0].head().header.blockNum > stopped_at,
        "{}",
        sim.describe()
    );
    assert_eq!(sim.node(0).production.start_failure, None);
    assert!(status(&sim).contains("\"blockStartFailure\":null"));
    let _ = StartFailure::FIRST_WAIT;
}

/// Every kind of error of this node's own but the store's is tried again
/// like any other; the store's (not for lack of room) is not: the leader
/// names what the store failed under, for the stop, and reports no
/// failure to start a block.
#[test]
fn a_leader_whose_store_fails_at_the_start_of_a_block_names_it_for_the_stop() {
    use psinode_native::Error;
    for retried in [
        Error::Engine("no instance".into()),
        Error::Timeout,
        Error::Deferred("later".into()),
        Error::StorageFull("no room".into()),
    ] {
        let mut sim = Sim::new(seed_or(66));
        sim.setup(&cft(&["a"]));
        sim.run_for(secs(5));
        sim.with_node(0, |node| {
            node.chain.start_block_fails = Some(retried.clone())
        });
        sim.run_for(secs(5));
        let failure = sim
            .node(0)
            .production
            .start_failure
            .clone()
            .expect("the failure is noted");
        assert!(failure.attempts >= 3, "{retried:?}: {failure:?}");
        assert_eq!(sim.node(0).chain.store_failed(), None, "{retried:?}");
    }
    let mut sim = Sim::new(seed_or(66));
    sim.setup(&cft(&["a"]));
    sim.run_for(secs(5));
    sim.with_node(0, |node| {
        node.chain.start_block_fails = Some(Error::Storage("data file: input/output error".into()))
    });
    sim.run_for(secs(3));
    let head = sim.nodes[0].head().header.blockNum;
    let (what, why) = sim
        .node(0)
        .chain
        .store_failed()
        .cloned()
        .expect("what the store failed under");
    assert_eq!(what, format!("block {}: not started", head + 1));
    assert_eq!(why, "data file: input/output error");
    assert_eq!(
        sim.node(0).production.start_failure,
        None,
        "{}",
        sim.describe()
    );
    assert!(psinode::status::Status::of(sim.node(0))
        .json()
        .contains("\"blockStartFailure\":null"));
}

/// The failure to start a block is the leader's to report: a node that
/// stops leading reports none, though the cause is still there.
#[test]
fn a_node_that_stops_leading_reports_no_block_start_failure() {
    let mut sim = Sim::new(seed_or(62));
    sim.setup(&cft(&["a", "b", "c"]));
    sim.run_for(secs(5));
    let leader = (0..3).find(|&i| sim.is_leader(i)).expect("a leader");
    let status = |sim: &Sim| psinode::status::Status::of(sim.node(leader)).json();
    sim.with_node(leader, |node| {
        node.chain.start_block_fails = Some(psinode_native::Error::msg("no"))
    });
    sim.run_for(secs(3));
    if sim.is_leader(leader) {
        assert!(
            sim.node(leader).production.start_failure.is_some(),
            "{}",
            sim.describe()
        );
        assert!(
            !status(&sim).contains("\"blockStartFailure\":null"),
            "{}",
            status(&sim)
        );
    }
    // It makes no block, so another is elected and it follows
    sim.run_until(secs(120), std::time::Duration::from_millis(100), |sim| {
        !sim.is_leader(leader) && (0..3).any(|i| sim.is_leader(i))
    });
    assert!(!sim.is_leader(leader), "{}", sim.describe());
    assert!(sim.node(leader).chain.start_block_fails.is_some());
    assert_eq!(
        sim.node(leader).production.start_failure,
        None,
        "{}",
        sim.describe()
    );
    assert!(
        status(&sim).contains("\"blockStartFailure\":null"),
        "{}",
        status(&sim)
    );
}

/// A node that follows and cannot run a block for a cause of its own
/// (gofractally/psibase#2500) does not call the block invalid: it stays
/// up on the block before, says so in its status, tries again when
/// blocks arrive (a second apart at the soonest) and follows the chain
/// when the cause is gone. The others go on without it.
#[test]
fn a_follower_that_cannot_run_a_block_leaves_it_and_takes_it_later() {
    let mut sim = Sim::new(seed_or(63));
    sim.setup(&cft(&["a", "b", "c"]));
    sim.run_for(secs(5));
    let follower = (0..3).find(|&i| !sim.is_leader(i)).expect("a follower");
    let status = |sim: &Sim| psinode::status::Status::of(sim.node(follower)).json();
    assert!(
        status(&sim).contains("\"blockNotExecuted\":null"),
        "{}",
        status(&sim)
    );
    let head = sim.nodes[follower].head().header.blockNum;
    sim.with_node(follower, |node| {
        node.chain.execute_block_fails = Some(psinode_native::Error::Engine(
            "no free instance slot".into(),
        ))
    });
    sim.run_for(secs(20));
    assert!(sim.nodes[follower].up(), "{}", sim.describe());
    assert_eq!(
        sim.nodes[follower].head().header.blockNum,
        head,
        "{}",
        sim.describe()
    );
    let others = (0..3)
        .filter(|&i| i != follower)
        .map(|i| sim.nodes[i].head().header.blockNum)
        .max()
        .unwrap();
    assert!(others >= head + 15, "the others go on: {}", sim.describe());
    let untaken = sim
        .node(follower)
        .chain
        .untaken()
        .cloned()
        .expect("the block is named");
    assert_eq!(untaken.block_num, head + 1);
    // A block a second arrives: an attempt a second at the most
    assert!((5..=21).contains(&untaken.attempts), "{untaken:?}");
    // lines at 0, 1, 3, 7 and 15 s
    assert!((4..=5).contains(&untaken.logged), "{untaken:?}");
    assert!(sim.node(follower).chain.last_rejected.is_none());
    let since = untaken
        .since
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let text = status(&sim);
    let expected = format!(
        "\"blockNotExecuted\":{{\"blockNum\":{},\"id\":\"{}\",\"error\":\"no free instance slot\",\"since\":{since},\"attempts\":{}}}",
        untaken.block_num,
        untaken.id.iter().map(|byte| format!("{byte:02X}")).collect::<String>(),
        untaken.attempts
    );
    assert!(text.contains(&expected), "{text}\n{expected}");
    assert!(text.contains("\"lastRejected\":null"), "{text}");
    // The cause goes: the node follows again
    sim.with_node(follower, |node| node.chain.execute_block_fails = None);
    sim.run_for(secs(5));
    let now = (0..3)
        .filter(|&i| i != follower)
        .map(|i| sim.nodes[i].head().header.blockNum)
        .max()
        .unwrap();
    assert!(
        sim.nodes[follower].head().header.blockNum + 2 >= now,
        "{}",
        sim.describe()
    );
    assert!(sim.node(follower).chain.untaken().is_none());
    assert!(status(&sim).contains("\"blockNotExecuted\":null"));
}

/// The same when it is the store that failed under the block (not for
/// lack of room): the block is not invalid, and the fork database names
/// what failed, which is what the node stops on (`run.rs`).
#[test]
fn a_follower_whose_store_fails_under_a_block_names_it_for_the_stop() {
    let mut sim = Sim::new(seed_or(64));
    sim.setup(&cft(&["a", "b", "c"]));
    sim.run_for(secs(5));
    let follower = (0..3).find(|&i| !sim.is_leader(i)).expect("a follower");
    let head = sim.nodes[follower].head().header.blockNum;
    sim.with_node(follower, |node| {
        node.chain.execute_block_fails = Some(psinode_native::Error::Storage(
            "data file: input/output error".into(),
        ))
    });
    sim.run_for(secs(3));
    assert_eq!(
        sim.nodes[follower].head().header.blockNum,
        head,
        "{}",
        sim.describe()
    );
    let (what, why) = sim
        .node(follower)
        .chain
        .store_failed()
        .cloned()
        .expect("what the store failed under");
    assert!(
        what.starts_with(&format!("block {} ", head + 1)) && what.ends_with(": not executed"),
        "{what}"
    );
    assert_eq!(why, "data file: input/output error");
    assert!(
        sim.node(follower).chain.last_rejected.is_none()
            && sim.node(follower).chain.untaken().is_none()
    );
    assert_eq!(
        psinode::run::store_failed_message(&what, &why),
        format!("The store failed (data file: input/output error); {what}. Stopping: a node whose store fails does not go on.")
    );
}
