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
use psibase::Checksum256;
use psibase::StateChecksum;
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
    let mut out = Frames {
        blocks: Vec::new(),
        rest: Vec::new(),
    };
    for file in files {
        for record in capture::read(&corpus.join(file)).unwrap() {
            if !record.is_frame() || !(both_directions || record.dir == Dir::ToClient) {
                continue;
            }
            let Ok(psinode_net::Frame::Native(message)) =
                psinode_net::decode_frame(&record.payload)
            else {
                continue;
            };
            // A block sent in parts (block-sections.md, section 12) is
            // the same block: the tests below take a block's frame apart
            // and change it, so it is held as the plain message.
            let (message, payload) = match message {
                psinode_net::Message::BlockParts(m) => {
                    let signed = psibase::SignedBlock {
                        block: psibase::from_stored(&m.block)
                            .expect("the block of a BlockPartsMessage"),
                        signature: m.signature,
                        auxConsensusData: m.auxConsensusData,
                    };
                    let message = psinode_net::Message::Block(psinode_net::BlockMessage {
                        block: psio::pssz::Nested::unchecked(psio::to_pssz(&signed)),
                    });
                    let payload = message.encode();
                    (message, payload)
                }
                message => (message, record.payload),
            };
            if let psinode_net::Message::Block(m) = &message {
                if seen.insert(payload.clone()) {
                    let num = m.block.decode().unwrap().block.header.blockNum;
                    out.blocks.push((num, payload));
                }
            } else {
                out.rest.push(payload);
            }
        }
    }
    assert!(
        !out.blocks.is_empty(),
        "no block was recorded in {files:?} of {} (neither a BlockMessage nor a BlockPartsMessage{}): the tests of catch-up need the blocks of a chain",
        corpus.display(),
        if both_directions { "" } else { ", to the client" }
    );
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
    Node {
        harness,
        system_context,
    }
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
    let heights = if rest {
        vec![all]
    } else {
        vec![all / 10, all / 3, all / 2, all - 1, all]
    };
    for blocks in heights {
        let (plain, none) = sync(frames, blocks, rest, false);
        let (mut caught_up, not_stored) = sync(frames, blocks, rest, true);
        assert_eq!(none, 0, "a node without catch-up stores every block");
        if !exact && caught_up.committed + 1 == plain.committed {
            assert!(plain.checksums_computed - caught_up.checksums_computed <= 1);
            eprintln!(
                "{what}: {blocks} blocks: the commit point is one behind ({})",
                caught_up.committed
            );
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
    let frames = frames(
        &corpus,
        &["cluster/relay-c-b.p2pcap", "cluster/relay-c-a.p2pcap"],
        true,
    );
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
        (
            "cluster",
            &["cluster/relay-c-b.p2pcap", "cluster/relay-c-a.p2pcap"][..],
            true,
        ),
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
                let mode = if restarts == 0 {
                    OpenMode::CreateNew
                } else {
                    OpenMode::ReadWrite
                };
                let mut node = node(dir.path(), mode, true);
                // A peer sends what follows the head the node names.
                let head = node.harness.node.chain.get_head().blockNum;
                assert!(
                    restarts == 0 || head >= 2,
                    "{what}: a node that had a chain has a head"
                );
                at = frames
                    .blocks
                    .iter()
                    .position(|(num, _)| *num > head)
                    .unwrap_or(all);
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
    let Ok(psinode_net::Frame::Native(psinode_net::Message::Block(m))) =
        psinode_net::decode_frame(block5)
    else {
        panic!("a block");
    };
    let id = psibase::block_id(&m.block.decode().unwrap().block.header);
    assert!(
        node.harness.node.chain.get_revision(&id).unwrap().is_none(),
        "the state of block 5 was not kept"
    );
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
    node.harness
        .recv(0, psinode_net::Message::StateChecksum(message))
        .unwrap();
    assert!(
        node.harness.disconnected.is_empty(),
        "{:?}",
        node.harness.node.stats.last_peer_error
    );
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
        assert!(
            chain.should_make_snapshot(&head).unwrap(),
            "the head has a scheduled snapshot"
        );
        assert!(
            chain.commit_index() < head.block_num(),
            "and is not committed"
        );
        assert!(chain
            .get_snapshot_info(head.block_id())
            .unwrap()
            .state
            .is_none());
        *head.block_id()
        // Dropped here: the process is gone.
    };
    let mut node = node(dir.path(), OpenMode::ReadWrite, true);
    assert_eq!(
        *node.harness.node.chain.get_head_state().block_id(),
        snapshot_block,
        "the node starts from the block"
    );
    for (_, frame) in &frames.blocks[stop..] {
        node.feed(frame);
    }
    node.settle();
    let mut got = node.what();
    let computed_here = got.checksums_computed;
    got.checksums_computed = expected.checksums_computed;
    got.checksums_verified = expected.checksums_verified;
    assert_eq!(got, expected);
    let row = node
        .harness
        .node
        .chain
        .get_snapshot_info(&snapshot_block)
        .unwrap();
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
        (
            "cluster",
            &["cluster/relay-c-b.p2pcap", "cluster/relay-c-a.p2pcap"][..],
            true,
        ),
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
        assert!(
            sliced.committed == whole.committed
                || (both && sliced.committed + 1 >= whole.committed),
            "{what}: commit point {} / {}",
            sliced.committed,
            whole.committed
        );
        // Killed between slices, at three places.
        let dir = tempfile::tempdir().unwrap();
        let mut restarts = 0;
        for stop in [all / 4, all / 2, all] {
            let mode = if restarts == 0 {
                OpenMode::CreateNew
            } else {
                OpenMode::ReadWrite
            };
            let mut node = node(dir.path(), mode, true);
            let head = node.harness.node.chain.get_head().blockNum;
            let from = frames
                .blocks
                .iter()
                .position(|(num, _)| *num > head)
                .unwrap_or(all);
            for (_, frame) in &frames.blocks[from..stop] {
                node.feed(frame);
            }
            if stop == all {
                node.settle();
                let got = node.what();
                assert_eq!(
                    (got.head, &got.state),
                    (whole.head, &whole.state),
                    "{what}: after {restarts} kills between slices"
                );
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
        eprintln!(
            "{what}: sliced per block and whole: head {}, committed {} / {}",
            whole.head_num, sliced.committed, whole.committed
        );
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
        let Ok(psinode_net::Frame::Native(psinode_net::Message::Block(m))) =
            psinode_net::decode_frame(frame)
        else {
            panic!("a block");
        };
        chain.insert(m.block.bytes()).unwrap();
    }
    // (The node sets the term from the headers it accepts.)
    chain.set_term(1000);
    // (The accept callback asks for the commit each header names, as the
    // node's does under CFT.)
    chain
        .async_switch_fork(&mut |chain, state| {
            chain.commit(state.info.header.commitNum).map(|_| ())
        })
        .unwrap();
    assert_eq!(
        chain.get_head().blockNum,
        frames.blocks[blocks - 1].0,
        "the tip, with no further block and no deadline"
    );
    assert!(!chain.more_waits);
    // And its commits are made in the call: none deferred, none owed.
    assert_eq!(chain.commits_deferred, 0);
    assert_eq!(chain.checkpoints_owed(), 0);
    assert!(
        chain.commit_index() + 2 >= chain.get_head().blockNum,
        "commit point {} of head {}",
        chain.commit_index(),
        chain.get_head().blockNum
    );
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
        let Ok(psinode_net::Frame::Native(psinode_net::Message::Block(m))) =
            psinode_net::decode_frame(frame)
        else {
            panic!("a block");
        };
        chain.insert(m.block.bytes()).unwrap();
    }
    chain.set_term(1000);
    let mut switch = |chain: &mut ForkDb| {
        chain.more_waits = false;
        chain
            .async_switch_fork(&mut |chain, state| {
                chain.commit(state.info.header.commitNum).map(|_| ())
            })
            .unwrap();
    };
    switch(chain);
    let head = *chain.get_head_state().block_id();
    assert_eq!(
        chain.get_head().blockNum,
        frames.blocks[blocks - 1].0,
        "the whole path was executed in the first call"
    );
    assert!(
        chain.more_waits && chain.commits_deferred == 1,
        "and its commits were cut"
    );
    let after_first = chain.commit_index();
    assert!(
        after_first + 10 < chain.get_head().blockNum,
        "most commits are owed (commit point {after_first})"
    );
    let owed_checkpoints = chain.checkpoints_owed();
    assert!(
        owed_checkpoints > 0,
        "among them blocks with a scheduled snapshot"
    );
    let computed = chain.checksums_computed;
    let mut calls = 0;
    while chain.more_waits {
        let before = chain.commit_index();
        switch(chain);
        calls += 1;
        assert_eq!(
            *chain.get_head_state().block_id(),
            head,
            "the head is where it was"
        );
        assert_eq!(chain.commit_index(), before + 1, "one commit a call");
        assert!(calls < 1000);
    }
    assert!(calls > 10);
    assert_eq!(chain.checkpoints_owed(), 0);
    assert_eq!(
        chain.checksums_computed,
        computed + owed_checkpoints,
        "every checkpoint that was owed was computed"
    );
    assert!(chain.commit_index() + 2 >= chain.get_head().blockNum);
    eprintln!("{calls} calls paid the commits of {blocks} blocks, {owed_checkpoints} checkpoints among them");
}

/// The block of a frame with one bit of its producer's signature changed
/// (the block's id is the same). `None`: the chain's blocks are not signed.
fn with_changed_signature(frame: &[u8]) -> Option<psinode_net::Message> {
    let Ok(psinode_net::Frame::Native(psinode_net::Message::Block(m))) =
        psinode_net::decode_frame(frame)
    else {
        panic!("a block");
    };
    let mut signed = m.block.decode().unwrap();
    let last = signed.signature.len().checked_sub(1)?;
    signed.signature[last] ^= 1;
    Some(psinode_net::Message::Block(psinode_net::BlockMessage {
        block: psio::pssz::Nested::unchecked(psio::to_pssz(&signed)),
    }))
}

/// Which signatures a node in catch-up verifies: as a light client, the
/// blocks where the producers change, and the last block it has, which
/// stands for the blocks it builds on. A changed signature on a block
/// between is not noticed (the block is the same block: its id is over the
/// header, and the header is what the next block links to); on the last
/// block it is, before anything is executed.
#[test]
fn signatures_are_verified_where_the_producers_change_and_at_the_end() {
    let Some(corpus) = corpus() else { return };
    let frames = frames(&corpus, &["single/tap-a.p2pcap"], false);
    let all = frames.blocks.len();
    let (expected, _) = sync(&frames, all, false, false);
    let run = |bad: usize, catch_up: bool| {
        let dir = tempfile::tempdir().unwrap();
        let mut node = node(dir.path(), OpenMode::CreateNew, catch_up);
        for (i, (_, frame)) in frames.blocks.iter().enumerate() {
            if i == bad {
                let Some(message) = with_changed_signature(frame) else {
                    return None;
                };
                node.harness.recv(0, message).unwrap();
            } else {
                node.feed(frame);
            }
        }
        node.settle();
        let chain = &node.harness.node.chain;
        Some((
            chain.get_head().blockNum,
            *chain.get_head_state().block_id(),
            chain.signatures_verified,
            chain.signatures_by_link,
            node.harness.disconnected.len(),
        ))
    };
    if !signed(&frames) {
        return;
    }
    // A block between: taken on its link, unless the node's run happened
    // to end with it (runs are sized by time), in which case it is the
    // block that is verified and it is refused. On a machine that is busy
    // a run can be a block or two, so several blocks in a row are tried,
    // until one is taken on its link.
    let mut unnoticed = 0;
    for at in all / 2..all / 2 + 12 {
        if unnoticed > 0 {
            break;
        }
        let middle = run(at, true).unwrap();
        let num = frames.blocks[at].0;
        eprintln!(
            "a changed signature on block {num}: head {}, {} signatures verified, {} by link",
            middle.0, middle.2, middle.3
        );
        if middle.1 == expected.head {
            unnoticed += 1;
            assert!(middle.3 > 0, "blocks are taken on their links");
        } else {
            assert_eq!(
                middle.0,
                num - 1,
                "a block that ended a run is refused, what it builds on is not"
            );
        }
    }
    assert!(unnoticed > 0, "a changed signature between is not noticed");
    let last = run(all - 1, true).unwrap();
    eprintln!(
        "a changed signature on the last block: head {}, {} verified, {} by link",
        last.0, last.2, last.3
    );
    assert_eq!(
        last.0,
        frames.blocks[all - 1].0 - 1,
        "the last block is refused, what it builds on is not"
    );
    // The node that verifies every block refuses both when they come.
    let plain = run(all / 2, false).unwrap();
    assert_eq!(plain.0, frames.blocks[all / 2].0 - 1);
    assert_eq!(plain.4, 1, "and disconnects who sent it");
}

fn id_of(frame: &[u8]) -> Checksum256 {
    let Ok(psinode_net::Frame::Native(psinode_net::Message::Block(m))) =
        psinode_net::decode_frame(frame)
    else {
        panic!("a block");
    };
    psibase::block_id(&m.block.decode().unwrap().block.header)
}

/// A block P taken on its hash link whose signature turns out wrong, and a
/// block C that builds on it and was verified when it came (it changes the
/// consensus): both go, the node stays on the block before P, and when the
/// genuine P and C come the node goes on.
#[test]
fn what_builds_on_a_refused_block_goes_with_it() {
    let Some(corpus) = corpus() else { return };
    let frames = frames(&corpus, &["single/tap-a.p2pcap"], false);
    if !signed(&frames) {
        return;
    }
    // A P whose header changes nothing, followed by a C whose header does
    // (so C is verified when it comes, and does not stand for P).
    let when = changes_the_consensus(&frames);
    let p = (1..when.len() - 1)
        .find(|&i| !when[i] && when[i + 1] && with_changed_signature(&frames.blocks[i].1).is_some())
        .expect("a signed block that changes nothing before one that changes the consensus");
    let dir = tempfile::tempdir().unwrap();
    let mut node = node(dir.path(), OpenMode::CreateNew, true);
    for (_, frame) in &frames.blocks[..p] {
        node.feed(frame);
    }
    node.harness
        .recv(0, with_changed_signature(&frames.blocks[p].1).unwrap())
        .unwrap();
    node.feed(&frames.blocks[p + 1].1);
    node.settle();
    let (p_id, c_id) = (id_of(&frames.blocks[p].1), id_of(&frames.blocks[p + 1].1));
    {
        let chain = &node.harness.node.chain;
        assert_eq!(
            chain.get_head().blockNum,
            frames.blocks[p].0 - 1,
            "the head is the block before P"
        );
        assert!(
            chain.get_state(&p_id).is_none() && chain.get_state(&c_id).is_none(),
            "P and C are gone"
        );
    }
    // The genuine blocks, and the rest.
    for (_, frame) in &frames.blocks[p..] {
        node.feed(frame);
    }
    node.settle();
    let (expected, _) = sync(&frames, frames.blocks.len(), false, false);
    assert_eq!(
        *node.harness.node.chain.get_head_state().block_id(),
        expected.head
    );
    eprintln!(
        "P is block {}, C is block {}: both refused, then accepted",
        frames.blocks[p].0,
        frames.blocks[p + 1].0
    );
}

/// The block of a frame, changed by `change` (anything in the header makes
/// it another block, with another id, that the signature is not of).
fn changed(
    frame: &[u8],
    change: impl FnOnce(&mut psibase::SignedBlock),
) -> (Checksum256, psinode_net::Message) {
    let Ok(psinode_net::Frame::Native(psinode_net::Message::Block(m))) =
        psinode_net::decode_frame(frame)
    else {
        panic!("a block");
    };
    let mut signed = m.block.decode().unwrap();
    change(&mut signed);
    let id = psibase::block_id(&signed.block.header);
    let message = psinode_net::Message::Block(psinode_net::BlockMessage {
        block: psio::pssz::Nested::unchecked(psio::to_pssz(&signed)),
    });
    (id, message)
}

/// For each block, whether its header changes something of the consensus
/// (true: it announces new producers, or its consensus state is not the
/// block before's). Such a block is always verified itself, and so is the
/// block before it; which of the others are taken on their links depends
/// on how the node's runs fall. (The first block counts as a change.)
fn changes_the_consensus(frames: &Frames) -> Vec<bool> {
    let headers: Vec<psibase::BlockHeader> = frames
        .blocks
        .iter()
        .map(|(_, frame)| {
            let Ok(psinode_net::Frame::Native(psinode_net::Message::Block(m))) =
                psinode_net::decode_frame(frame)
            else {
                panic!("a block");
            };
            m.block.decode().unwrap().block.header
        })
        .collect();
    (0..headers.len())
        .map(|i| {
            i == 0
                || headers[i].newConsensus.is_some()
                || headers[i].consensusState != headers[i - 1].consensusState
        })
        .collect()
}

/// A stretch of blocks with wrong signatures and no validly signed block
/// on top: nothing of it is executed, published or kept.
#[test]
fn a_forged_stretch_with_no_valid_block_on_top_is_not_executed() {
    let Some(corpus) = corpus() else { return };
    let frames = frames(&corpus, &["single/tap-a.p2pcap"], false);
    if !signed(&frames) {
        return;
    }
    let when = changes_the_consensus(&frames);
    // Twenty blocks in a row whose headers change nothing, each of them
    // signed: the blocks from before the chain's producer had a key carry
    // no signature to change, and where the first quiet stretch of a
    // capture falls depends on the capture (as at the other uses of
    // `with_changed_signature` in this file).
    let start = (1..frames.blocks.len() - 20)
        .find(|&i| {
            when[i..i + 20].iter().all(|v| !v)
                && frames.blocks[i..i + 20]
                    .iter()
                    .all(|(_, frame)| with_changed_signature(frame).is_some())
        })
        .expect("twenty signed blocks in a row that change nothing of the consensus");
    let dir = tempfile::tempdir().unwrap();
    let mut node = node(dir.path(), OpenMode::CreateNew, true);
    for (_, frame) in &frames.blocks[..start] {
        node.feed(frame);
    }
    node.settle();
    let before = node.what();
    assert_eq!(before.head_num, frames.blocks[start].0 - 1);
    let executed = node.harness.node.chain.blocks_executed;
    for (_, frame) in &frames.blocks[start..start + 20] {
        node.harness
            .recv(0, with_changed_signature(frame).unwrap())
            .unwrap();
    }
    node.settle();
    assert_eq!(
        node.what(),
        before,
        "the head, the state and the commit point are where they were"
    );
    assert_eq!(
        node.harness.node.chain.blocks_executed, executed,
        "nothing was executed"
    );
    for (_, frame) in &frames.blocks[start..start + 20] {
        assert!(
            node.harness.node.chain.get_state(&id_of(frame)).is_none(),
            "none of the stretch is kept"
        );
    }
    // The genuine blocks are taken afterwards.
    for (_, frame) in &frames.blocks[start..] {
        node.feed(frame);
    }
    node.settle();
    let (expected, _) = sync(&frames, frames.blocks.len(), false, false);
    assert_eq!(
        *node.harness.node.chain.get_head_state().block_id(),
        expected.head
    );
}

/// Two blocks on the same block inside a stretch, one of them forged (a
/// changed header under the genuine block's signature): the forged one is
/// refused when the run is settled, the genuine branch is executed.
#[test]
fn a_forged_branch_inside_a_stretch_is_refused_and_the_other_is_taken() {
    let Some(corpus) = corpus() else { return };
    let frames = frames(&corpus, &["single/tap-a.p2pcap"], false);
    if !signed(&frames) {
        return;
    }
    let when = changes_the_consensus(&frames);
    let at = (1..frames.blocks.len() - 4)
        .find(|&i| when[i..i + 4].iter().all(|v| !v))
        .expect("blocks in a row that change nothing of the consensus");
    let (expected, _) = sync(&frames, frames.blocks.len(), false, false);
    // The forged sibling comes before the genuine block, and after it.
    for forged_first in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let mut node = node(dir.path(), OpenMode::CreateNew, true);
        let mut forged_id = None;
        for (i, (_, frame)) in frames.blocks.iter().enumerate() {
            let forge = |node: &mut Node| {
                let (id, message) = changed(frame, |b| {
                    b.block.header.time =
                        psibase::TimePointUSec::from_ticks(b.block.header.time.ticks() + 1)
                });
                node.harness.recv(0, message).unwrap();
                id
            };
            if i == at && forged_first {
                forged_id = Some(forge(&mut node));
            }
            node.feed(frame);
            if i == at && !forged_first {
                forged_id = Some(forge(&mut node));
            }
        }
        node.settle();
        let forged_id = forged_id.unwrap();
        assert_ne!(forged_id, id_of(&frames.blocks[at].1));
        let chain = &node.harness.node.chain;
        assert_eq!(
            *chain.get_head_state().block_id(),
            expected.head,
            "the genuine chain is the head"
        );
        assert!(
            chain.get_state(&forged_id).is_none_or(|s| s.invalid),
            "the forged block is refused"
        );
        assert!(node.harness.disconnected.is_empty());
    }
}

/// Around every change of the consensus (a producer's key, the set of
/// producers, CFT to BFT and back) the blocks are verified themselves: a
/// wrong signature on a block that is verified when it comes, or on the
/// block before one, never gets the node past that block.
#[test]
fn a_wrong_signature_next_to_a_change_of_the_consensus_is_refused() {
    let Some(corpus) = corpus() else { return };
    let frames = frames(
        &corpus,
        &["cluster/relay-c-b.p2pcap", "cluster/relay-c-a.p2pcap"],
        true,
    );
    if !signed(&frames) {
        return;
    }
    let when = changes_the_consensus(&frames);
    let mut tried = 0;
    let mut links = 0;
    for i in 1..frames.blocks.len() {
        // It changes the consensus, or the block after it does.
        let next_to_a_change = when[i] || when.get(i + 1).copied().unwrap_or(true);
        if !next_to_a_change {
            links += 1;
            continue;
        }
        let Some(bad) = with_changed_signature(&frames.blocks[i].1) else {
            continue;
        };
        let dir = tempfile::tempdir().unwrap();
        let mut node = node(dir.path(), OpenMode::CreateNew, true);
        for (_, frame) in &frames.blocks[..i] {
            node.feed(frame);
        }
        // (A block that is refused when it comes is an error of the peer.)
        let _ = node.harness.recv(0, bad);
        for (_, frame) in &frames.blocks[i + 1..] {
            let _ = node.harness.recv_frame(0, frame);
        }
        node.settle();
        let head = node.harness.node.chain.get_head().blockNum;
        assert!(
            head < frames.blocks[i].0,
            "block {} has a wrong signature and the head is {head}",
            frames.blocks[i].0
        );
        tried += 1;
    }
    eprintln!("{tried} blocks at or just before a change of the consensus each refused with a wrong signature; {links} other blocks");
    assert!(tried >= 4 && links > 0);
}

/// Whether the chain's blocks carry signatures (the first block of a chain
/// never does). A chain without them cannot show what these tests are
/// about: SKIPPED, or a failure with `PSINODE_REQUIRE=1`.
fn signed(frames: &Frames) -> bool {
    let signed = with_changed_signature(&frames.blocks.last().unwrap().1).is_some();
    if !signed {
        assert!(
            std::env::var_os("PSINODE_REQUIRE").is_none_or(|v| v != "1"),
            "PSINODE_REQUIRE=1: the blocks of this chain are not signed"
        );
        eprintln!("SKIPPED: the blocks of this chain are not signed");
    }
    signed
}

/// A block that is erased after others were inserted behind it (its header
/// was refused when its turn in the queue came) takes them with it, and the
/// node goes on when the blocks are sent again.
#[test]
fn a_block_erased_from_the_queue_takes_what_was_inserted_behind_it() {
    let Some(corpus) = corpus() else { return };
    let frames = frames(&corpus, &["single/tap-a.p2pcap"], false);
    let dir = tempfile::tempdir().unwrap();
    let mut node = node(dir.path(), OpenMode::CreateNew, true);
    let at = 30;
    for (_, frame) in &frames.blocks[..at] {
        node.feed(frame);
    }
    node.settle();
    let head = node.harness.node.chain.get_head().blockNum;
    assert_eq!(head, frames.blocks[at - 1].0);
    // Three blocks inserted and not executed; the first is erased.
    let ids: Vec<Checksum256> = frames.blocks[at..at + 3]
        .iter()
        .map(|(_, frame)| id_of(frame))
        .collect();
    {
        let chain = &mut node.harness.node.chain;
        for (_, frame) in &frames.blocks[at..at + 3] {
            let Ok(psinode_net::Frame::Native(psinode_net::Message::Block(m))) =
                psinode_net::decode_frame(frame)
            else {
                panic!("a block");
            };
            assert!(chain.insert(m.block.bytes()).unwrap().1);
        }
        assert_eq!(chain.erase_with_descendants(&ids[0]), 3);
        for id in &ids {
            assert!(chain.get_state(id).is_none());
        }
        // Nothing is left that a fork switch could trip on.
        chain.async_switch_fork(&mut |_, _| Ok(())).unwrap();
        assert_eq!(chain.get_head().blockNum, head);
    }
    for (_, frame) in &frames.blocks[at..] {
        node.feed(frame);
    }
    node.settle();
    let (expected, _) = sync(&frames, frames.blocks.len(), false, false);
    assert_eq!(
        *node.harness.node.chain.get_head_state().block_id(),
        expected.head
    );
}

/// A run whose every block has a wrong signature, cut after every block
/// (slices of no time): the last block is verified before the first is
/// executed, so nothing of it is executed or published, slice or no slice.
#[test]
fn a_forged_run_is_refused_before_its_first_slice() {
    let Some(corpus) = corpus() else { return };
    let frames = frames(&corpus, &["single/tap-a.p2pcap"], false);
    if !signed(&frames) {
        return;
    }
    let when = changes_the_consensus(&frames);
    // (Each of them signed, as in
    // `a_forged_stretch_with_no_valid_block_on_top_is_not_executed`: the
    // blocks from before the chain's producer had a key carry no signature
    // to change, and how many of those a capture has depends on how long
    // its boot took: it can be more than thirty.)
    let start = (30..frames.blocks.len() - 10)
        .find(|&i| {
            when[i..i + 10].iter().all(|v| !v)
                && frames.blocks[i..i + 10]
                    .iter()
                    .all(|(_, frame)| with_changed_signature(frame).is_some())
        })
        .expect("ten signed blocks in a row that change nothing of the consensus");
    let dir = tempfile::tempdir().unwrap();
    let mut node = node(dir.path(), OpenMode::CreateNew, true);
    for (_, frame) in &frames.blocks[..start] {
        node.feed(frame);
    }
    node.settle();
    let before = node.what();
    let chain = &mut node.harness.node.chain;
    let executed = chain.blocks_executed;
    chain.follows = true;
    chain.may_slice = true;
    chain.slice_time = std::time::Duration::ZERO;
    let mut ids = Vec::new();
    for (_, frame) in &frames.blocks[start..start + 10] {
        let Some(psinode_net::Message::Block(m)) = with_changed_signature(frame) else {
            panic!("a signed block")
        };
        let (id, inserted) = chain.insert(m.block.bytes()).unwrap();
        assert!(inserted);
        assert!(
            !chain.signature_settled(&id.unwrap()),
            "taken on its hash link"
        );
        ids.push(id.unwrap());
    }
    chain.async_switch_fork(&mut |_, _| Ok(())).unwrap();
    assert_eq!(chain.blocks_executed, executed, "nothing was executed");
    assert!(!chain.more_waits);
    for id in &ids {
        assert!(chain
            .get_state(id)
            .is_none_or(|state| state.invalid && state.revision.is_none()));
    }
    chain.may_slice = false;
    assert_eq!(
        node.what(),
        before,
        "the head, the state and the commit point are where they were"
    );
}
