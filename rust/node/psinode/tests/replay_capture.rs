//! The peer traffic of C++ nodes, recorded by `capture_chain.py`, fed to the
//! Rust node through a link that is a queue (plan T14 and T16 acceptance).
//!
//! Needs a full capture: `PSINODE_DIFFTEST_CORPUS=<dir>` (see
//! `../psinode-difftest/NOTES.md`). Without it the tests print SKIPPED;
//! with `PSINODE_REQUIRE=1` they fail.
//!
//! What is compared with the C++ node that received the same frames:
//! the head after the last frame, every "Committing block N" it logged, in
//! order, the frames it sent back (by type), and its state.

mod common;

use common::{committed_logged, open, record_log, Harness};
use psibase::Checksum256;
use psinode_difftest::capture::{self, Dir};
use psinode_difftest::snapshot_file::SnapshotFile;
use psinode_native::fork_db::ForkDb;
use psinode_storage::OpenMode;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn corpus() -> Option<PathBuf> {
    // Panics under PSINODE_REQUIRE=1 when there is no capture.
    let corpus = psinode_difftest::corpus::full_corpus();
    if corpus.is_none() {
        eprintln!("SKIPPED: PSINODE_DIFFTEST_CORPUS is not set");
    }
    corpus
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// The block ids a C++ node logged with `phrase`, in order.
fn logged_ids(log: &Path, phrase: &str) -> Vec<String> {
    std::fs::read_to_string(log)
        .expect("log")
        .lines()
        .filter_map(|line| {
            line.split_once(phrase)
                .map(|(_, rest)| rest.trim().to_string())
        })
        .collect()
}

fn logged_commits(log: &Path) -> Vec<u32> {
    std::fs::read_to_string(log)
        .expect("log")
        .lines()
        .filter_map(|line| line.split_once("Committing block ")?.1.trim().parse().ok())
        .collect()
}

/// Frames by message name.
fn by_type<'a>(frames: impl Iterator<Item = &'a [u8]>) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for frame in frames {
        if let Ok(psinode_net::Frame::Native(message)) = psinode_net::decode_frame(frame) {
            *counts.entry(message.name().to_string()).or_default() += 1;
        }
    }
    counts
}

/// `single`: C++ node `b` (not a producer) synced from producer `a` through
/// a relay and followed it. The Rust node gets what `a` sent to `b`.
#[test]
fn follower_of_a_single_producer() {
    let Some(corpus) = corpus() else { return };
    record_log();
    let dir = tempfile::tempdir().unwrap();
    let (system_context, shared) = open(dir.path(), OpenMode::CreateNew);
    let mut harness = Harness::new(ForkDb::new(system_context).unwrap());
    let records = capture::read(&corpus.join("single/relay-b-a.p2pcap")).unwrap();
    let cpp_log = corpus.join("single/logs/node-1.log");

    harness.connect(0).unwrap();
    let mut heads = Vec::new();
    let mut blocks = 0;
    for record in records
        .iter()
        .filter(|r| r.is_frame() && r.dir == Dir::ToClient)
    {
        let before = *harness.node.chain.get_head_state().block_id();
        harness.recv_frame(0, &record.payload).unwrap();
        let after = *harness.node.chain.get_head_state().block_id();
        if after != before {
            heads.push(hex(&after[..]));
            blocks += 1;
        }
    }
    assert!(
        harness.disconnected.is_empty(),
        "the node disconnected its peer: {:?}",
        harness.node.stats.last_peer_error
    );

    // The head after each block, and the commits, as the C++ follower logged them.
    // (The node that was recorded switched its head once for the blocks
    // one read of its connection gave it; here each frame is given by
    // itself. So its heads are among these, in order, and the last is the
    // same.)
    let cpp_heads = logged_ids(&cpp_log, "New head block ");
    assert_eq!(heads.last(), cpp_heads.last(), "the last head differs");
    let mut ours = heads.iter();
    for head in &cpp_heads {
        assert!(
            ours.any(|h| h == head),
            "the recorded node had the head {head}, which is not among the heads here, in order"
        );
    }
    let cpp_commits = logged_commits(&cpp_log);
    assert_eq!(
        committed_logged(),
        cpp_commits,
        "the sequence of commits differs"
    );

    // What the node sent back, by type, against what `b` sent `a`.
    let cpp_sent = by_type(
        records
            .iter()
            .filter(|r| r.is_frame() && r.dir == Dir::ToServer)
            .map(|r| r.payload.as_slice()),
    );
    let mut rust_sent = by_type(harness.sent.iter().map(|(_, frame)| frame.as_slice()));
    // The link sends the InitMessage (psinode_net::RoutingBase).
    *rust_sent.entry("InitMessage".to_string()).or_default() += 1;
    eprintln!("C++ node b sent:  {cpp_sent:?}");
    eprintln!("the node sent:    {rust_sent:?}");
    assert_eq!(rust_sent, cpp_sent, "the frames sent differ by type");

    // The state checksums: computed for every block the C++ computed one for.
    let cpp_checksums = logged_ids(&cpp_log, "Calculating state checksum ").len() as u64;
    assert_eq!(harness.node.chain.checksums_computed, cpp_checksums);
    let cpp_verified = logged_ids(&cpp_log, "Verified state checksum ").len() as u64;
    assert_eq!(harness.node.chain.checksums_verified, cpp_verified);

    // The state at the head against the dump of the C++ node `b`.
    let dump = SnapshotFile::read(&corpus.join("single/b.statedump")).unwrap();
    let out = dir.path().join("rs.statedump");
    let revision = harness.node.chain.get_head_revision();
    psinode::status::dump_state(&shared, &revision, &[2, 5], &out).unwrap();
    let ours = SnapshotFile::read(&out).unwrap();
    let rows = |file: &SnapshotFile, db: u32| -> Vec<(Vec<u8>, Vec<u8>)> {
        file.rows
            .iter()
            .filter(|r| r.db == db)
            .map(|r| (r.key.clone(), r.value.clone()))
            .collect()
    };
    for db in [2u32, 5] {
        let (cpp, rust) = (rows(&dump, db), rows(&ours, db));
        assert_eq!(cpp.len(), rust.len(), "database {db}: number of rows");
        for (c, r) in cpp.iter().zip(&rust) {
            assert!(c == r, "database {db}: key {} differs", hex(&c.0));
        }
        eprintln!("database {db}: {} rows equal", cpp.len());
    }
    eprintln!(
        "{blocks} blocks, head {}, {} commits, {} checksums computed, {} verified, {} signatures",
        harness.node.chain.get_head().blockNum,
        cpp_commits.len(),
        cpp_checksums,
        cpp_verified,
        harness.node.chain.state_signatures
    );
}

/// The store reopened at several points of a sync: the head, the block set
/// and what follows are the same as without the restart (T14 acceptance b).
#[test]
fn restart_resumes_from_the_stored_head() {
    let Some(corpus) = corpus() else { return };
    record_log();
    let dir = tempfile::tempdir().unwrap();
    let records = capture::read(&corpus.join("single/tap-a.p2pcap")).unwrap();
    let frames: Vec<&[u8]> = records
        .iter()
        .filter(|r| r.is_frame() && r.dir == Dir::ToClient)
        .map(|r| r.payload.as_slice())
        .collect();
    let stops = [
        frames.len() / 5,
        frames.len() / 2,
        frames.len() * 4 / 5,
        frames.len(),
    ];
    let mut at = 0;
    let mut expected_head: Option<Checksum256> = None;
    let mut restarts = 0;
    for (round, stop) in stops.iter().enumerate() {
        let mode = if round == 0 {
            OpenMode::CreateNew
        } else {
            OpenMode::ReadWrite
        };
        let (system_context, _shared) = open(dir.path(), mode);
        let chain = ForkDb::new(system_context).unwrap();
        if let Some(expected) = expected_head {
            assert_eq!(
                *chain.get_head_state().block_id(),
                expected,
                "the head after a restart"
            );
            restarts += 1;
        }
        let mut harness = Harness::new(chain);
        harness.connect(round as i32).unwrap();
        // The hello after a restart names the stored head.
        let hello = harness
            .sent
            .iter()
            .find_map(|(_, frame)| match psinode_net::decode_native(frame) {
                Ok(Some(psinode_net::Message::Hello(hello))) => Some(hello),
                _ => None,
            })
            .expect("a hello");
        assert_eq!(hello.xid._id, expected_head.unwrap_or_default());
        while at < *stop {
            harness.recv_frame(round as i32, frames[at]).unwrap();
            at += 1;
        }
        assert!(
            harness.disconnected.is_empty(),
            "{:?}",
            harness.node.stats.last_peer_error
        );
        expected_head = Some(*harness.node.chain.get_head_state().block_id());
        eprintln!(
            "round {round}: {} frames, head {}, irreversible {}",
            at,
            harness.node.chain.get_head().blockNum,
            harness.node.chain.commit_index()
        );
    }
    assert_eq!(restarts, 3);
    let ids = std::fs::read_to_string(corpus.join("single/block-ids.txt")).unwrap();
    let last = ids
        .lines()
        .last()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .to_string();
    assert_eq!(hex(&expected_head.unwrap()[..]), last, "the final head");
}

/// `cluster`: four C++ producers in a line `a-b-c-d`; CFT with three, BFT
/// with four (prepares, commits, irreversibility proofs in blocks, view
/// changes after `d` is stopped), back to CFT, an election. The Rust node
/// is given both directions of one link in the order they were recorded,
/// as if it were connected to both of its ends: every block of the chain
/// crosses that link, and so do the view changes (which are flooded) and
/// the prepares and commits each end holds when it passes a block on.
fn follow_cluster(links: &[&str], nodes: [&str; 2]) {
    let link = links.join("+");
    let link = link.as_str();
    let Some(corpus) = corpus() else { return };
    record_log();
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    let mut harness = Harness::new(ForkDb::new(system_context).unwrap());
    // One recording after the other; the connections of each are numbered
    // apart.
    let mut records = Vec::new();
    for (n, name) in links.iter().enumerate() {
        let mut part = capture::read(&corpus.join(format!("cluster/{name}.p2pcap"))).unwrap();
        for record in &mut part {
            record.link += 16 * n as u8;
        }
        records.extend(part);
    }
    let ids: BTreeMap<u32, String> = std::fs::read_to_string(corpus.join("cluster/block-ids.txt"))
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut parts = l.split(' ');
            Some((parts.next()?.parse().ok()?, parts.next()?.to_string()))
        })
        .collect();

    // A peer per connection and direction of the recording.
    let mut peers: BTreeMap<(u8, bool), i32> = BTreeMap::new();
    let mut heads: Vec<(u32, String)> = Vec::new();
    let mut commits_seen = vec![harness.node.chain.commit_index()];
    let mut terms = vec![harness.node.current_term];
    let mut algorithms: Vec<String> = Vec::new();
    for record in records.iter().filter(|r| r.is_frame()) {
        let key = (record.link, record.dir == Dir::ToClient);
        let next = peers.len() as i32;
        let peer = *peers.entry(key).or_insert(next);
        if peer == next {
            harness.connect(peer).unwrap();
        }
        let before = *harness.node.chain.get_head_state().block_id();
        harness.recv_frame(peer, &record.payload).unwrap();
        let head = harness.node.chain.get_head_state();
        if *head.block_id() != before {
            heads.push((head.block_num(), hex(&head.block_id()[..])));
        }
        if commits_seen.last() != Some(&harness.node.chain.commit_index()) {
            commits_seen.push(harness.node.chain.commit_index());
        }
        if terms.last() != Some(&harness.node.current_term) {
            terms.push(harness.node.current_term);
        }
        let algorithm = harness.node.active_producers[0]
            .as_ref()
            .map(|p| p.to_string())
            .unwrap_or_default();
        if algorithms.last() != Some(&algorithm) {
            algorithms.push(algorithm);
        }
    }
    eprintln!("{link}: producers followed: {algorithms:?}");
    eprintln!("{link}: terms: {terms:?}");
    eprintln!("{link}: commit index: {commits_seen:?}");
    eprintln!("{link}: sent {:?}", harness.sent_by_type());
    eprintln!("{link}: stats {:?}", harness.node.stats);
    assert!(
        harness.disconnected.is_empty(),
        "the node disconnected peers {:?}: {:?}",
        harness.disconnected,
        harness.node.stats.last_peer_error
    );
    // Every head is a block of the C++ chain, and the last one is the head
    // the C++ nodes ended on (as far as this link carried it).
    for (num, id) in &heads {
        assert_eq!(
            ids.get(num),
            Some(id),
            "head {num} is not a block the C++ nodes logged"
        );
    }
    let (last_num, last_id) = heads.last().expect("a head");
    let last_on_link = records
        .iter()
        .filter(|r| r.is_frame())
        .filter_map(|r| match psinode_net::decode_frame(&r.payload) {
            Ok(psinode_net::Frame::Native(psinode_net::Message::Block(m))) => {
                m.block.decode().ok().map(|b| b.block.header.blockNum)
            }
            // (the same block, sent in parts)
            Ok(psinode_net::Frame::Native(psinode_net::Message::BlockParts(m))) => {
                psibase::stored_header(&m.block)
                    .ok()
                    .map(|header| header.blockNum)
            }
            _ => None,
        })
        .max()
        .unwrap();
    assert_eq!(
        *last_num, last_on_link,
        "the head is the last block the link carried"
    );
    assert_eq!(ids.get(last_num), Some(last_id));
    // Irreversibility advanced through every phase: it never went back, and
    // it ends where the C++ ends of the link ended.
    assert!(commits_seen.windows(2).all(|w| w[0] < w[1]));
    let cpp_commit = nodes
        .iter()
        .map(|n| {
            logged_commits(&corpus.join(format!("cluster/logs/node-{n}.log")))
                .last()
                .copied()
                .unwrap_or(0)
        })
        .max()
        .unwrap();
    let ours = harness.node.chain.commit_index();
    eprintln!("{link}: head {last_num}, irreversible {ours}; C++ ends of the link: irreversible {cpp_commit}");
    // The C++ ends are producers and count confirmations themselves; a
    // node that does not vote learns of a commit from the next block.
    assert!(
        ours <= cpp_commit.max(*last_num),
        "irreversible {ours}, C++ {cpp_commit}"
    );
    assert!(
        ours + 2 >= *last_num,
        "irreversible {ours} at head {last_num}"
    );
    // All three consensus phases were followed.
    assert!(algorithms.iter().any(|a| a.starts_with("BFT:")));
    assert!(algorithms.iter().filter(|a| a.starts_with("CFT:")).count() >= 2);
}

/// The link `b-c`, then the link `c-a` that was added before `b` (the CFT
/// leader) was stopped: the election and the blocks of the new term.
#[test]
fn follower_of_a_cluster_on_links_c_b_and_c_a() {
    follow_cluster(&["relay-c-b", "relay-c-a"], ["a", "c"]);
}

#[test]
fn follower_of_a_cluster_on_link_b_a() {
    follow_cluster(&["relay-b-a"], ["a", "b"]);
}

/// A block sent in parts (`BlockPartsMessage`, block-sections.md, section
/// 12) as the plain message of the same block: the two tests below take a
/// block's message apart and change it. Nodes that both ask for parts
/// send no `BlockMessage`, so a capture of them has only these.
fn plain_block(message: psinode_net::Message) -> psinode_net::Message {
    match message {
        psinode_net::Message::BlockParts(m) => {
            let signed = psibase::SignedBlock {
                block: psibase::from_stored(&m.block).expect("the block of a BlockPartsMessage"),
                signature: m.signature,
                auxConsensusData: m.auxConsensusData,
            };
            psinode_net::Message::Block(psinode_net::BlockMessage {
                block: psio::pssz::Nested::unchecked(psio::to_pssz(&signed)),
            })
        }
        message => message,
    }
}

/// One producer's commit, repeated, is not a proof of irreversibility
/// (gofractally/psibase#2389, review notes item 0; `bft.rs` `verify_msig`,
/// the same rule as the C++ `verifyMsig`). Every `BlockConfirm` of the BFT
/// phase is rewritten here to hold its first commit as many times as it
/// held commits, and the bare prepares and commits are withheld, so the
/// proofs are the node's only source of commits. Each rewritten proof is
/// refused for its order, the peer that sent it is dropped, and
/// irreversibility does not advance on any of them.
///
/// Until 2026-12-02 both nodes took such a proof (the order check compared
/// with a variable that was never advanced) and this test asserted that.
#[test]
fn a_proof_of_one_producer_repeated_does_not_advance_irreversibility() {
    let Some(corpus) = corpus() else { return };
    record_log();
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    let mut harness = Harness::new(ForkDb::new(system_context).unwrap());
    let records = capture::read(&corpus.join("cluster/relay-c-b.p2pcap")).unwrap();
    let mut peers: BTreeMap<(u8, bool), i32> = BTreeMap::new();
    let mut rewritten = 0;
    let mut withheld = 0;
    let mut advanced_on_a_rewritten_proof = Vec::new();
    let mut refusals = Vec::new();
    for record in records.iter().filter(|r| r.is_frame()) {
        let mut carries_rewritten_proof = false;
        let key = (record.link, record.dir == Dir::ToClient);
        let next = peers.len() as i32;
        let peer = *peers.entry(key).or_insert(next);
        if peer == next {
            harness.connect(peer).unwrap();
        }
        let Ok(psinode_net::Frame::Native(message)) = psinode_net::decode_frame(&record.payload)
        else {
            continue;
        };
        let message = match plain_block(message) {
            psinode_net::Message::Prepare(_) | psinode_net::Message::Commit(_) => {
                withheld += 1;
                continue;
            }
            psinode_net::Message::Block(m) => {
                let mut signed = m.block.decode().unwrap();
                if let Some(aux) = &signed.auxConsensusData {
                    let mut confirm: psinode_net::BlockConfirm = psio::from_pssz(aux).unwrap();
                    let first = confirm.commits[0].clone();
                    assert!(confirm.commits.len() >= 3);
                    for commit in &mut confirm.commits {
                        *commit = first.clone();
                    }
                    if let Some(next) = &mut confirm.nextCommits {
                        let first = next[0].clone();
                        for commit in next.iter_mut() {
                            *commit = first.clone();
                        }
                    }
                    signed.auxConsensusData = Some(psio::to_pssz(&confirm));
                    rewritten += 1;
                    carries_rewritten_proof = true;
                }
                psinode_net::Message::Block(psinode_net::BlockMessage {
                    block: psio::pssz::Nested::unchecked(psio::to_pssz(&signed)),
                })
            }
            other => other,
        };
        let before = harness.node.chain.commit_index();
        let errors = harness.node.stats.peers_disconnected_for_error;
        // A refused message drops the peer; the replay goes on with the
        // frames of that link as a peer that reconnected would send them.
        let _ = harness.recv(peer, message);
        if carries_rewritten_proof {
            if harness.node.chain.commit_index() != before {
                advanced_on_a_rewritten_proof.push(harness.node.chain.commit_index());
            }
            if harness.node.stats.peers_disconnected_for_error != errors {
                refusals.push(harness.node.stats.last_peer_error.clone());
            }
        }
    }
    eprintln!(
        "{rewritten} proofs rewritten to one producer's commit, {withheld} prepares and commits withheld; refusals: {refusals:?}"
    );
    assert!(rewritten >= 5);
    assert!(
        advanced_on_a_rewritten_proof.is_empty(),
        "irreversibility advanced on one producer's commit repeated: {advanced_on_a_rewritten_proof:?}"
    );
    assert!(!refusals.is_empty(), "no rewritten proof was refused");
    // A block whose proof does not hold is taken without it
    // (gofractally/psibase#2504), so no single one is refused; the peer
    // is dropped when it has sent such data more than 16 times. (Until
    // that rule each such block was refused: "Confirmations must be
    // ordered by producer".)
    for refusal in &refusals {
        assert_eq!(
            refusal.as_deref(),
            Some("this peer sent consensus data that does not verify too many times")
        );
    }
}

/// A block whose header and signature are genuine and whose body was
/// changed on the way. The header's `trxHash` covers the body
/// (doc/consensus/block-sections.md), so the node refuses the block when
/// it arrives ("block body does not match trxHash"): it drops the peer
/// that sent it, keeps nothing under the block's id, rejects no block and
/// stays on the block before. The genuine block is therefore not "already
/// known" when it comes: the node takes it and follows the chain.
///
/// Before the header had `trxHash` the changed block was kept, failed
/// when it was executed, and ended in a consensus failure once a later
/// header made it irreversible; this test asserted that.
#[test]
fn a_block_with_a_changed_transaction_is_refused_when_it_arrives() {
    let Some(corpus) = corpus() else { return };
    record_log();
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    let mut harness = Harness::new(ForkDb::new(system_context).unwrap());
    let records = capture::read(&corpus.join("cluster/relay-c-b.p2pcap")).unwrap();
    let mut peers: BTreeMap<(u8, bool), i32> = BTreeMap::new();
    let mut next_peer = 0;
    let mut bad: Option<(u32, Checksum256)> = None;
    let mut last_on_link = 0;
    for record in records.iter().filter(|r| r.is_frame()) {
        let key = (record.link, record.dir == Dir::ToClient);
        let peer = match peers.get(&key) {
            Some(peer) => *peer,
            None => {
                next_peer += 1;
                peers.insert(key, next_peer);
                harness.connect(next_peer).unwrap();
                next_peer
            }
        };
        let Ok(psinode_net::Frame::Native(message)) = psinode_net::decode_frame(&record.payload)
        else {
            continue;
        };
        let message = plain_block(message);
        if let psinode_net::Message::Block(m) = &message {
            let mut signed = m.block.decode().unwrap();
            let id = psibase::block_id(&signed.block.header);
            let num = signed.block.header.blockNum;
            last_on_link = last_on_link.max(num);
            let three = harness.node.active_producers[0]
                .as_ref()
                .is_some_and(|p| p.to_string() == common::script_producers("CFT", "abc"));
            if bad.is_none() && three && signed.block.transactions.len() >= 2 {
                let trx = signed.block.transactions.last_mut().unwrap();
                let mut inner: psibase::Transaction = trx.decode().unwrap();
                let data = &mut inner.actions.last_mut().unwrap().rawData;
                let last = data.len() - 1;
                data[last] ^= 1;
                *trx = psio::pssz::Nested::unchecked(psio::to_pssz(&inner));
                bad = Some((num, id));
                let changed = psinode_net::Message::Block(psinode_net::BlockMessage {
                    block: psio::pssz::Nested::unchecked(psio::to_pssz(&signed)),
                });
                let errors = harness.node.stats.peers_disconnected_for_error;
                harness.recv(peer, changed).unwrap();
                // Refused where it arrived: the peer is dropped, nothing
                // is held under the block's id, nothing was executed
                assert_eq!(harness.node.stats.peers_disconnected_for_error, errors + 1);
                let refusal = harness
                    .node
                    .stats
                    .last_peer_error
                    .clone()
                    .unwrap_or_default();
                assert!(
                    refusal.contains("block body does not match trxHash"),
                    "{refusal}"
                );
                assert_eq!(harness.disconnected, [peer]);
                assert!(
                    harness.node.chain.get_state(&id).is_none(),
                    "the changed block is not held"
                );
                assert!(
                    harness.node.chain.last_rejected.is_none(),
                    "it was not executed"
                );
                assert_eq!(
                    harness.node.chain.get_head().blockNum,
                    num - 1,
                    "the head stays on the block before"
                );
                // The link again, as a peer that connects again: the
                // genuine block first
                next_peer += 1;
                peers.insert(key, next_peer);
                harness.connect(next_peer).unwrap();
                harness.recv(next_peer, message).unwrap();
                let state = harness
                    .node
                    .chain
                    .get_state(&id)
                    .expect("the genuine block is held");
                assert!(!state.invalid, "the genuine block is not a bad block");
                continue;
            }
        }
        harness.recv(peer, message).unwrap();
    }
    let (num, id) = bad.expect("a block of the three-producer phase with a user transaction");
    let head = harness.node.chain.get_head().blockNum;
    eprintln!(
        "block {num} changed and refused; the genuine block was taken; head {head} of {last_on_link} on the link; disconnected {:?}; last peer error {:?}",
        harness.disconnected, harness.node.stats.last_peer_error
    );
    assert!(
        head > num,
        "the genuine block {} was executed",
        hex(&id[..])
    );
    assert!(
        harness.node.chain.last_rejected.is_none(),
        "{:?}",
        harness.node.chain.last_rejected
    );
    assert_eq!(
        harness.disconnected.len(),
        1,
        "nobody else was disconnected: {:?}",
        harness.node.stats.last_peer_error
    );
    assert_eq!(head, last_on_link, "the node followed the chain to its end");
}

/// A peer that is behind gets the chain from this node. Blocks that have
/// left memory (they are irreversible and were pruned) come from the block
/// log; what is sent must be a block the peer accepts: the same header (so
/// the same id), the same transactions, the same signature.
#[test]
fn blocks_served_from_the_block_log_are_the_blocks_received() {
    let Some(corpus) = corpus() else { return };
    record_log();
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    let mut node = psinode::node::Node::new(ForkDb::new(system_context).unwrap()).unwrap();
    let records = capture::read(&corpus.join("single/tap-a.p2pcap")).unwrap();
    // Peer 0 is the producer; peer 1 is an empty node whose writes complete
    // late: one block is "written" for every eight the producer sends.
    let mut originals: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    let mut served: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    let mut waiting = false;
    node.connect_peer(0, true).unwrap();
    node.connect_peer(1, true).unwrap();
    let pump = |node: &mut psinode::node::Node,
                served: &mut BTreeMap<u32, Vec<u8>>,
                waiting: &mut bool,
                complete: bool| {
        loop {
            while let Some(action) = node.actions.pop_front() {
                if let psinode::node::Action::Send {
                    peer,
                    frame,
                    notify,
                } = action
                {
                    if peer == 1 {
                        if let Ok(Some(psinode_net::Message::Block(m))) =
                            psinode_net::decode_native(&frame)
                        {
                            let num = m.block.decode().unwrap().block.header.blockNum;
                            served.insert(num, m.block.bytes().to_vec());
                            assert!(notify);
                            *waiting = true;
                            continue;
                        }
                    }
                    if notify {
                        node.on_sent(peer, true).unwrap();
                    }
                }
            }
            if complete && *waiting {
                *waiting = false;
                node.on_sent(1, true).unwrap();
            } else {
                break;
            }
        }
    };
    let hello = psinode_net::Message::Hello(psinode_net::HelloRequest {
        xid: psinode_net::ExtendedBlockId {
            _id: [0; 32].into(),
            _num: 1,
        },
        committed: true,
    });
    node.recv(1, hello).unwrap();
    pump(&mut node, &mut served, &mut waiting, false);
    let mut count = 0;
    for record in records
        .iter()
        .filter(|r| r.is_frame() && r.dir == Dir::ToClient)
    {
        let Ok(psinode_net::Frame::Native(message)) = psinode_net::decode_frame(&record.payload)
        else {
            continue;
        };
        if let psinode_net::Message::Block(m) = &message {
            originals.insert(
                m.block.decode().unwrap().block.header.blockNum,
                m.block.bytes().to_vec(),
            );
            count += 1;
        }
        node.recv(0, message).unwrap();
        // One write to the slow peer completes for every eight blocks.
        if count % 8 == 0 && waiting {
            waiting = false;
            node.on_sent(1, true).unwrap();
        }
        pump(&mut node, &mut served, &mut waiting, false);
    }
    // The producer is done. Blocks of the past that waited for more of
    // them (catch-up) are executed when the node's timer says so.
    while let Some(at) = node.catch_up_deadline() {
        std::thread::sleep(at.saturating_duration_since(std::time::Instant::now()));
        node.on_deadline().unwrap();
    }
    // The slow peer takes the rest.
    pump(&mut node, &mut served, &mut waiting, true);
    assert_eq!(served.len(), originals.len(), "every block was served");
    let mut from_log = 0;
    let mut differing = Vec::new();
    for (num, original) in &originals {
        let sent = &served[num];
        if sent != original {
            let a: psibase::SignedBlock = psio::from_pssz(original).unwrap();
            let b: psibase::SignedBlock = psio::from_pssz(sent).unwrap();
            assert_eq!(
                psibase::block_id(&a.block.header),
                psibase::block_id(&b.block.header),
                "block {num}: id"
            );
            assert_eq!(a.signature, b.signature, "block {num}: signature");
            assert_eq!(
                a.block.transactions, b.block.transactions,
                "block {num}: transactions"
            );
            assert_eq!(a.block.header, b.block.header, "block {num}: header");
            differing.push(*num);
        }
        if *num + 2 < node.chain.commit_index() {
            from_log += 1;
        }
    }
    eprintln!("{} blocks served, about {from_log} of them from the block log; bytes differ from what was received for {differing:?}", served.len());
    assert!(from_log > 100);
    assert!(
        node.stats.peers_disconnected_for_error == 0,
        "{:?}",
        node.stats.last_peer_error
    );
}
