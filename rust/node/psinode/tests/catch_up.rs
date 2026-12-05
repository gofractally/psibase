//! Catch-up (`ForkDb::execute_fork`, `blocknet::recv_block`): a node that is
//! given blocks of the past keeps no state per block below the irreversible
//! point. What it is left with must be what a node that stores every block
//! has: the same head, the same state (by its checksum, which is over every
//! row of the consensus databases), the same checksums computed and verified
//! for the blocks with a scheduled snapshot, at any height it is stopped at,
//! and after it is killed in the middle.
//!
//! The blocks are those of C++ nodes, recorded by `capture_chain.py`. Needs a
//! full capture: `PSINODE_DIFFTEST_CORPUS=<dir>` (see
//! `../psinode-difftest/NOTES.md`). Without it the tests print SKIPPED; with
//! `PSINODE_REQUIRE=1` they fail.

mod common;

use common::{open, Harness};
use psibase::StateChecksum;
use psibase::Checksum256;
use psinode_difftest::capture::{self, Dir};
use psinode_native::fork_db::{build_state_checksum, ForkDb};
use psinode_native::system_context::SystemContext;
use psinode_storage::OpenMode;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn corpus() -> Option<PathBuf> {
    let corpus = psinode_difftest::corpus::full_corpus();
    if corpus.is_none() {
        eprintln!("SKIPPED: PSINODE_DIFFTEST_CORPUS is not set");
    }
    corpus
}

/// The frames of recordings, each once: the blocks (with their numbers), in
/// the order they were sent, and everything else.
struct Frames {
    blocks: Vec<(u32, Vec<u8>)>,
    rest: Vec<Vec<u8>>,
}

fn frames(corpus: &Path, files: &[&str], both_directions: bool) -> Frames {
    let mut seen = BTreeSet::new();
    let mut out = Frames { blocks: Vec::new(), rest: Vec::new() };
    for file in files {
        for record in capture::read(&corpus.join(file)).unwrap() {
            if !record.is_frame() || !(both_directions || record.dir == Dir::ToClient) {
                continue;
            }
            let Ok(psinode_net::Frame::Native(message)) = psinode_net::decode_frame(&record.payload) else {
                continue;
            };
            if let psinode_net::Message::Block(m) = &message {
                if seen.insert(record.payload.clone()) {
                    let num = m.block.decode().unwrap().block.header.blockNum;
                    out.blocks.push((num, record.payload));
                }
            } else {
                out.rest.push(record.payload);
            }
        }
    }
    out
}

thread_local! {
    /// The nodes this test thread makes cut a run after every block (a
    /// slice of zero time), which publishes each block and comes back for
    /// the next.
    static SLICE_PER_BLOCK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct Node {
    harness: Harness,
    system_context: Rc<SystemContext>,
}

fn node(dir: &Path, mode: OpenMode, catch_up: bool) -> Node {
    let (system_context, _shared) = open(dir, mode);
    let mut chain = ForkDb::new(system_context.clone()).unwrap();
    chain.catch_up = catch_up;
    if SLICE_PER_BLOCK.with(|slice| slice.get()) {
        chain.slice_time = std::time::Duration::ZERO;
        chain.commit_time = std::time::Duration::ZERO;
    }
    let mut harness = Harness::with(chain);
    harness.connect(0).unwrap();
    Node { harness, system_context }
}

impl Node {
    fn feed(&mut self, frame: &[u8]) {
        self.harness.recv_frame(0, frame).unwrap();
    }

    /// What the node's timer does when no more blocks come: the blocks that
    /// waited are executed.
    fn settle(&mut self) {
        while let Some(at) = self.harness.node.catch_up_deadline() {
            std::thread::sleep(at.saturating_duration_since(std::time::Instant::now()));
            self.harness.node.on_deadline().unwrap();
            self.harness.drain().unwrap();
        }
    }

    fn what(&self) -> What {
        let chain = &self.harness.node.chain;
        assert!(
            self.harness.disconnected.is_empty(),
            "the node disconnected its peer: {:?}",
            self.harness.node.stats.last_peer_error
        );
        What {
            head: *chain.get_head_state().block_id(),
            head_num: chain.get_head().blockNum,
            state: build_state_checksum(&self.system_context, &chain.get_head_revision()).unwrap(),
            committed: chain.commit_index(),
            checksums_computed: chain.checksums_computed,
            checksums_verified: chain.checksums_verified,
        }
    }
}

/// What must not depend on catch-up.
#[derive(Debug, PartialEq)]
struct What {
    head: Checksum256,
    head_num: u32,
    state: StateChecksum,
    committed: u32,
    checksums_computed: u64,
    checksums_verified: u64,
}

/// A node given the first `blocks` blocks and then, if `rest`, everything
/// else that was recorded (the signatures of state checksums are in it).
fn sync(frames: &Frames, blocks: usize, rest: bool, catch_up: bool) -> (What, u64) {
    let dir = tempfile::tempdir().unwrap();
    let mut node = node(dir.path(), OpenMode::CreateNew, catch_up);
    for (_, frame) in &frames.blocks[..blocks] {
        node.feed(frame);
    }
    node.settle();
    if rest {
        for frame in &frames.rest {
            node.feed(frame);
        }
        node.settle();
    }
    (node.what(), node.harness.node.chain.blocks_not_stored)
}

/// `exact`: whether the commit point must be the same too. Under BFT it can
/// be one block behind after a run (see `ForkDb::commit`), and with it the
/// checksum of that block, until the next block comes.
fn same_with_and_without(frames: &Frames, what: &str, rest: bool, exact: bool) {
    let all = frames.blocks.len();
    let mut not_stored_most = 0;
    // (The signatures are of blocks up to the last: a node that has fewer
    // blocks refuses them, with or without catch-up.)
    let heights = if rest { vec![all] } else { vec![all / 10, all / 3, all / 2, all - 1, all] };
    for blocks in heights {
        let (plain, none) = sync(frames, blocks, rest, false);
        let (mut caught_up, not_stored) = sync(frames, blocks, rest, true);
        assert_eq!(none, 0, "a node without catch-up stores every block");
        if !exact && caught_up.committed + 1 == plain.committed {
            assert!(plain.checksums_computed - caught_up.checksums_computed <= 1);
            eprintln!("{what}: {blocks} blocks: the commit point is one behind ({})", caught_up.committed);
            caught_up.committed = plain.committed;
            caught_up.checksums_computed = plain.checksums_computed;
        }
        assert_eq!(caught_up, plain, "{what}: after {blocks} blocks");
        eprintln!(
            "{what}: {blocks} blocks: head {}, committed {}, {} checksums computed, {} verified; {not_stored} blocks not stored",
            plain.head_num, plain.committed, plain.checksums_computed, plain.checksums_verified
        );
        not_stored_most = not_stored_most.max(not_stored);
    }
    assert!(not_stored_most > 0, "{what}: catch-up was not exercised");
}

/// One producer; from block 13 on nearly every block has a scheduled
/// snapshot, so this is mostly the blocks that are stored after all.
#[test]
fn a_single_producers_chain_ends_the_same() {
    let Some(corpus) = corpus() else { return };
    let frames = frames(&corpus, &["single/tap-a.p2pcap"], false);
    same_with_and_without(&frames, "single, blocks only", false, true);
    same_with_and_without(&frames, "single, then the signatures", true, true);
}

/// Four producers: CFT, BFT (irreversibility proofs in the blocks), view
/// changes, back to CFT. Few scheduled snapshots.
#[test]
fn a_clusters_chain_ends_the_same() {
    let Some(corpus) = corpus() else { return };
    let frames = frames(&corpus, &["cluster/relay-c-b.p2pcap", "cluster/relay-c-a.p2pcap"], true);
    same_with_and_without(&frames, "cluster, blocks only", false, false);
}

/// A node that is stopped without warning (what is in memory is lost: the
/// blocks that wait, and the state of every block since the head was last
/// published) starts from a head it has the state of, and what it is sent
/// from there on takes it to where the node that was never stopped is.
#[test]
fn a_node_killed_in_catch_up_resumes_from_a_published_head() {
    let Some(corpus) = corpus() else { return };
    for (what, files, both) in [
        ("single", &["single/tap-a.p2pcap"][..], false),
        ("cluster", &["cluster/relay-c-b.p2pcap", "cluster/relay-c-a.p2pcap"][..], true),
    ] {
        let frames = frames(&corpus, files, both);
        let all = frames.blocks.len();
        let (expected, _) = sync(&frames, all, false, false);
        // Killed with blocks waiting (nothing of the run was executed), and
        // killed after a run (the head is a block whose predecessors'
        // states were never stored).
        for settle_before_kill in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let mut at = 0;
            let mut restarts = 0;
            for stop in [all / 4, all / 2, all * 3 / 4, all] {
                let mode = if restarts == 0 { OpenMode::CreateNew } else { OpenMode::ReadWrite };
                let mut node = node(dir.path(), mode, true);
                // A peer sends what follows the head the node names.
                let head = node.harness.node.chain.get_head().blockNum;
                assert!(restarts == 0 || head >= 2, "{what}: a node that had a chain has a head");
                at = frames.blocks.iter().position(|(num, _)| *num > head).unwrap_or(all);
                while at < stop {
                    node.feed(&frames.blocks[at].1);
                    at += 1;
                }
                if settle_before_kill || stop == all {
                    node.settle();
                }
                if stop == all {
                    // (The counters are the process's.)
                    let mut got = node.what();
                    got.checksums_computed = expected.checksums_computed;
                    got.checksums_verified = expected.checksums_verified;
                    if both && got.committed + 1 == expected.committed {
                        got.committed = expected.committed;
                    }
                    assert_eq!(got, expected, "{what}: after {restarts} restarts");
                    eprintln!(
                        "{what}: {restarts} restarts (settled before each: {settle_before_kill}), head {}",
                        expected.head_num
                    );
                }
                restarts += 1;
                // Dropped here: the process is gone.
            }
        }
    }
}

/// A signature of the state of a block that this node is past and did not
/// keep the state of (catch-up) is not taken, and whoever sent it is not
/// disconnected for it: it did nothing wrong.
#[test]
fn a_state_signature_of_a_block_whose_state_was_not_kept_is_not_taken() {
    let Some(corpus) = corpus() else { return };
    let frames = frames(&corpus, &["single/tap-a.p2pcap"], false);
    let dir = tempfile::tempdir().unwrap();
    let mut node = node(dir.path(), OpenMode::CreateNew, true);
    for (_, frame) in &frames.blocks {
        node.feed(frame);
    }
    node.settle();
    assert!(node.harness.node.chain.blocks_not_stored > 0);
    // Block 5: executed in the run, no scheduled snapshot, not stored.
    let (_, block5) = frames.blocks.iter().find(|(num, _)| *num == 5).unwrap();
    let Ok(psinode_net::Frame::Native(psinode_net::Message::Block(m))) = psinode_net::decode_frame(block5) else {
        panic!("a block");
    };
    let id = psibase::block_id(&m.block.decode().unwrap().block.header);
    assert!(node.harness.node.chain.get_revision(&id).unwrap().is_none(), "the state of block 5 was not kept");
    // A recorded signature of another block's state, said to be of block 5.
    let mut message = frames
        .rest
        .iter()
        .find_map(|frame| match psinode_net::decode_frame(frame) {
            Ok(psinode_net::Frame::Native(psinode_net::Message::StateChecksum(m))) => Some(m),
            _ => None,
        })
        .expect("a recorded state signature");
    message.blockId = id;
    node.harness.recv(0, psinode_net::Message::StateChecksum(message)).unwrap();
    assert!(node.harness.disconnected.is_empty(), "{:?}", node.harness.node.stats.last_peer_error);
    assert_eq!(node.harness.node.chain.state_signatures_not_taken, 1);
}

/// Killed when a block with a scheduled snapshot is the published head and
/// is not committed yet (its commit comes with the next block): the node
/// starts from it, is sent the rest, and ends with the head and the state
/// of the node that was never stopped.
#[test]
fn a_node_killed_between_the_publish_and_the_commit_of_a_snapshot_block() {
    let Some(corpus) = corpus() else { return };
    let frames = frames(&corpus, &["single/tap-a.p2pcap"], false);
    let all = frames.blocks.len();
    let (expected, _) = sync(&frames, all, false, false);
    let dir = tempfile::tempdir().unwrap();
    let stop = all / 2;
    let snapshot_block = {
        let mut node = node(dir.path(), OpenMode::CreateNew, true);
        for (_, frame) in &frames.blocks[..stop] {
            node.feed(frame);
        }
        node.settle();
        let chain = &node.harness.node.chain;
        let head = chain.get_head_state().clone();
        assert!(chain.should_make_snapshot(&head).unwrap(), "the head has a scheduled snapshot");
        assert!(chain.commit_index() < head.block_num(), "and is not committed");
        assert!(chain.get_snapshot_info(head.block_id()).unwrap().state.is_none());
        *head.block_id()
        // Dropped here: the process is gone.
    };
    let mut node = node(dir.path(), OpenMode::ReadWrite, true);
    assert_eq!(*node.harness.node.chain.get_head_state().block_id(), snapshot_block, "the node starts from the block");
    for (_, frame) in &frames.blocks[stop..] {
        node.feed(frame);
    }
    node.settle();
    let mut got = node.what();
    let computed_here = got.checksums_computed;
    got.checksums_computed = expected.checksums_computed;
    got.checksums_verified = expected.checksums_verified;
    assert_eq!(got, expected);
    let row = node.harness.node.chain.get_snapshot_info(&snapshot_block).unwrap();
    eprintln!(
        "killed at block {}: after the restart {computed_here} checksums computed; the block's own: {}",
        psinode_native::fork_db::get_block_num(&snapshot_block),
        if row.state.is_some() { "computed" } else { "not computed" }
    );
}

/// A run cut after every block (the node comes back for the rest each
/// time) ends where a run executed in one piece ends: the same head, state
/// checksum, commit point and checksums, on both chains; and a node killed
/// between two slices resumes from the block it had published.
#[test]
fn a_run_executed_a_slice_at_a_time_ends_the_same() {
    let Some(corpus) = corpus() else { return };
    for (what, files, both) in [
        ("single", &["single/tap-a.p2pcap"][..], false),
        ("cluster", &["cluster/relay-c-b.p2pcap", "cluster/relay-c-a.p2pcap"][..], true),
    ] {
        let frames = frames(&corpus, files, both);
        let all = frames.blocks.len();
        let (whole, _) = sync(&frames, all, false, true);
        SLICE_PER_BLOCK.with(|slice| slice.set(true));
        let (sliced, _) = sync(&frames, all, false, true);
        assert_eq!(sliced.head, whole.head, "{what}");
        assert_eq!(sliced.state, whole.state, "{what}");
        // (Under BFT the commit point of a run can be a block behind:
        // `ForkDb::commit`.)
        assert!(sliced.committed == whole.committed || (both && sliced.committed + 1 >= whole.committed), "{what}: commit point {} / {}", sliced.committed, whole.committed);
        // Killed between slices, at three places.
        let dir = tempfile::tempdir().unwrap();
        let mut restarts = 0;
        for stop in [all / 4, all / 2, all] {
            let mode = if restarts == 0 { OpenMode::CreateNew } else { OpenMode::ReadWrite };
            let mut node = node(dir.path(), mode, true);
            let head = node.harness.node.chain.get_head().blockNum;
            let from = frames.blocks.iter().position(|(num, _)| *num > head).unwrap_or(all);
            for (_, frame) in &frames.blocks[from..stop] {
                node.feed(frame);
            }
            if stop == all {
                node.settle();
                let got = node.what();
                assert_eq!((got.head, &got.state), (whole.head, &whole.state), "{what}: after {restarts} kills between slices");
                // A node that was stopped with commits owed does not make
                // them (NOTES.md, "Catch-up"): it computes no checkpoint
                // it should not, and none is left owed.
                assert!(got.checksums_computed <= whole.checksums_computed);
                assert_eq!(node.harness.node.chain.checkpoints_owed(), 0);
                eprintln!("{what}: after {restarts} stops between slices: {} of {} checkpoints computed since the last start", got.checksums_computed, whole.checksums_computed);
            } else {
                // Some slices, not all: one deadline's worth.
                if node.harness.node.catch_up_deadline().is_some() {
                    node.harness.node.on_deadline().unwrap();
                }
            }
            restarts += 1;
        }
        SLICE_PER_BLOCK.with(|slice| slice.set(false));
        eprintln!("{what}: sliced per block and whole: head {}, committed {} / {}", whole.head_num, sliced.committed, whole.committed);
    }
}

/// A caller of the fork switch that does not come back for the rest of a
/// run (everything but the node's catch-up deadline: a commit or a view
/// change under BFT, a leader stepping down, the end of a snapshot load)
/// has the whole path executed in the one call, whatever the slice time.
#[test]
fn a_fork_switch_that_is_not_resumed_executes_the_whole_path() {
    let Some(corpus) = corpus() else { return };
    let frames = frames(&corpus, &["single/tap-a.p2pcap"], false);
    let dir = tempfile::tempdir().unwrap();
    SLICE_PER_BLOCK.with(|slice| slice.set(true));
    let mut node = node(dir.path(), OpenMode::CreateNew, true);
    SLICE_PER_BLOCK.with(|slice| slice.set(false));
    let chain = &mut node.harness.node.chain;
    assert!(chain.slice_time.is_zero() && !chain.may_slice);
    let blocks = 40;
    for (_, frame) in &frames.blocks[..blocks] {
        let Ok(psinode_net::Frame::Native(psinode_net::Message::Block(m))) = psinode_net::decode_frame(frame) else {
            panic!("a block");
        };
        chain.insert(m.block.bytes()).unwrap();
    }
    // (The node sets the term from the headers it accepts.)
    chain.set_term(1000);
    // (The accept callback asks for the commit each header names, as the
    // node's does under CFT.)
    chain
        .async_switch_fork(&mut |chain, state| chain.commit(state.info.header.commitNum).map(|_| ()))
        .unwrap();
    assert_eq!(chain.get_head().blockNum, frames.blocks[blocks - 1].0, "the tip, with no further block and no deadline");
    assert!(!chain.more_waits);
    // And its commits are made in the call: none deferred, none owed.
    assert_eq!(chain.commits_deferred, 0);
    assert_eq!(chain.checkpoints_owed(), 0);
    assert!(chain.commit_index() + 2 >= chain.get_head().blockNum, "commit point {} of head {}", chain.commit_index(), chain.get_head().blockNum);
}

/// The commits of a run are paid over several calls when they cost more
/// than their budget: the first call executes the whole path and commits
/// one block, each call after it commits one more with the head where it
/// is, until nothing is owed. (The fork database alone, so that where the
/// node's runs fall does not come into it: all of the path in one slice,
/// no time for commits.)
#[test]
fn the_commits_of_a_run_are_paid_over_several_calls() {
    let Some(corpus) = corpus() else { return };
    let frames = frames(&corpus, &["single/tap-a.p2pcap"], false);
    let dir = tempfile::tempdir().unwrap();
    let mut node = node(dir.path(), OpenMode::CreateNew, true);
    let chain = &mut node.harness.node.chain;
    chain.may_slice = true;
    chain.slice_time = std::time::Duration::from_secs(3600);
    chain.commit_time = std::time::Duration::ZERO;
    let blocks = 60;
    for (_, frame) in &frames.blocks[..blocks] {
        let Ok(psinode_net::Frame::Native(psinode_net::Message::Block(m))) = psinode_net::decode_frame(frame) else {
            panic!("a block");
        };
        chain.insert(m.block.bytes()).unwrap();
    }
    chain.set_term(1000);
    let mut switch = |chain: &mut ForkDb| {
        chain.more_waits = false;
        chain
            .async_switch_fork(&mut |chain, state| chain.commit(state.info.header.commitNum).map(|_| ()))
            .unwrap();
    };
    switch(chain);
    let head = *chain.get_head_state().block_id();
    assert_eq!(chain.get_head().blockNum, frames.blocks[blocks - 1].0, "the whole path was executed in the first call");
    assert!(chain.more_waits && chain.commits_deferred == 1, "and its commits were cut");
    let after_first = chain.commit_index();
    assert!(after_first + 10 < chain.get_head().blockNum, "most commits are owed (commit point {after_first})");
    let owed_checkpoints = chain.checkpoints_owed();
    assert!(owed_checkpoints > 0, "among them blocks with a scheduled snapshot");
    let computed = chain.checksums_computed;
    let mut calls = 0;
    while chain.more_waits {
        let before = chain.commit_index();
        switch(chain);
        calls += 1;
        assert_eq!(*chain.get_head_state().block_id(), head, "the head is where it was");
        assert_eq!(chain.commit_index(), before + 1, "one commit a call");
        assert!(calls < 1000);
    }
    assert!(calls > 10);
    assert_eq!(chain.checkpoints_owed(), 0);
    assert_eq!(chain.checksums_computed, computed + owed_checkpoints, "every checkpoint that was owed was computed");
    assert!(chain.commit_index() + 2 >= chain.get_head().blockNum);
    eprintln!("{calls} calls paid the commits of {blocks} blocks, {owed_checkpoints} checkpoints among them");
}
