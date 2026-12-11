//! A failure of the node's own while the signature of a block that
//! arrives is checked (`ForkDb::insert`): the engine could not run the
//! check, or the store had no room. Neither says anything of the block
//! or of the peer that sent it.
//!
//! One test, in a process of its own: the fault (`fork_db::store_fault`,
//! the feature `crash-points`) is armed for the process. Needs the
//! capture (`PSINODE_DIFFTEST_CORPUS`).
#![cfg(feature = "crash-points")]

mod common;

use common::{open, record_log, Harness};
use psibase::Checksum256;
use psinode_difftest::capture::{self, Dir};
use psinode_native::fork_db::{store_fault, ForkDb};
use psinode_storage::OpenMode;

/// The capture of a follower of one producer, replayed with `fault` armed
/// for the fifth signature that is checked as its block arrives. Returns
/// the node, and its head after each frame.
fn replay(fault: Option<&str>) -> Option<(tempfile::TempDir, Harness, Vec<Checksum256>)> {
    let corpus = match std::env::var_os("PSINODE_DIFFTEST_CORPUS") {
        Some(dir) if !dir.is_empty() => std::path::PathBuf::from(dir),
        _ => {
            assert!(std::env::var_os("PSINODE_REQUIRE").is_none(), "PSINODE_DIFFTEST_CORPUS is not set");
            eprintln!("SKIPPED: PSINODE_DIFFTEST_CORPUS is not set");
            return None;
        }
    };
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    let mut harness = Harness::new(ForkDb::new(system_context).unwrap());
    let records = capture::read(&corpus.join("single/relay-b-a.p2pcap")).unwrap();
    harness.connect(0).unwrap();
    if let Some(fault) = fault {
        store_fault::arm(fault, 5);
    }
    let mut heads = Vec::new();
    for record in records.iter().filter(|r| r.is_frame() && r.dir == Dir::ToClient) {
        harness.recv_frame(0, &record.payload).unwrap();
        heads.push(*harness.node.chain.get_head_state().block_id());
        if !harness.disconnected.is_empty() {
            break;
        }
    }
    Some((dir, harness, heads))
}

#[test]
fn a_failure_of_the_nodes_own_under_the_signature_check_of_a_block_that_arrives() {
    record_log();
    let Some((_dir, clean, heads)) = replay(None) else { return };
    assert!(clean.disconnected.is_empty());
    assert_eq!(clean.node.chain.signature_checks_put_off, 0);

    // The engine could not run the check: the block is taken on its hash
    // link, the check is made again before the block is executed, the
    // peer stays, and the node ends where it ends without the failure.
    let (_dir, engine, with_engine) = replay(Some("signature-arrival!engine")).unwrap();
    assert!(engine.disconnected.is_empty(), "the peer was dropped: {:?}", engine.node.stats.last_peer_error);
    assert_eq!(engine.node.chain.signature_checks_put_off, 1);
    assert_eq!(with_engine, heads, "the head after each frame");
    assert_eq!(engine.node.chain.last_rejected, None);

    // The store had no room: the node is told so (it stops as it does
    // when a block's execution finds no room); the block is not kept and
    // not rejected.
    let (_dir, full, with_full) = replay(Some("signature-arrival!full")).unwrap();
    let (_, why) = full.node.chain.refused_for_space().cloned().expect("the node was not told that it has no room");
    assert!(why.contains("no room"), "{why}");
    assert_eq!(full.node.chain.last_rejected, None);
    assert!(with_full.len() < heads.len());
}
