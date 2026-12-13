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

/// The capture of a follower of one producer, replayed with `faults`
/// armed, each for one visit of its place (the fifth, of a block that
/// arrives). Returns the node, its head after each frame, and whether it
/// had at any time a block it could not take.
fn replay(faults: &[(&str, u64)]) -> Option<(tempfile::TempDir, Harness, Vec<Checksum256>, bool)> {
    let corpus = match std::env::var_os("PSINODE_DIFFTEST_CORPUS") {
        Some(dir) if !dir.is_empty() => std::path::PathBuf::from(dir),
        _ => {
            assert!(
                std::env::var_os("PSINODE_REQUIRE").is_none(),
                "PSINODE_DIFFTEST_CORPUS is not set"
            );
            eprintln!("SKIPPED: PSINODE_DIFFTEST_CORPUS is not set");
            return None;
        }
    };
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    let mut harness = Harness::new(ForkDb::new(system_context).unwrap());
    let records = capture::read(&corpus.join("single/relay-b-a.p2pcap")).unwrap();
    harness.connect(0).unwrap();
    for (i, (fault, n)) in faults.iter().enumerate() {
        if i == 0 {
            store_fault::arm(fault, *n);
        } else {
            store_fault::arm_also(fault, *n);
        }
    }
    // (The clock stands still but where this moves it: a block the node
    // could not take is tried again when its wait has passed.)
    let _clock = psinode::clock::mock::install(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap(),
        1,
    );
    let mut heads = Vec::new();
    let mut untaken = false;
    for record in records
        .iter()
        .filter(|r| r.is_frame() && r.dir == Dir::ToClient)
    {
        if harness.node.chain.untaken().is_some() {
            untaken = true;
            psinode::clock::mock::advance(std::time::Duration::from_secs(2));
            harness.node.on_deadline().unwrap();
        }
        harness.recv_frame(0, &record.payload).unwrap();
        heads.push(*harness.node.chain.get_head_state().block_id());
        untaken |= harness.node.chain.untaken().is_some();
        if !harness.disconnected.is_empty() {
            break;
        }
    }
    Some((dir, harness, heads, untaken))
}

#[test]
fn a_failure_of_the_nodes_own_under_the_signature_check_of_a_block_that_arrives() {
    record_log();
    let Some((_dir, clean, heads, _)) = replay(&[]) else {
        return;
    };
    assert!(clean.disconnected.is_empty());
    assert_eq!(clean.node.chain.signature_checks_put_off, 0);

    // The node could not run the check (the engine, a timeout, work put
    // off): the block is taken on its hash link, its signature is settled
    // before the block is executed, the peer stays, and the node ends
    // where it ends without the failure.
    for kind in ["engine", "timeout", "deferred"] {
        let (_dir, node, with_fault, _) =
            replay(&[(&format!("signature-arrival!{kind}"), 5)]).unwrap();
        assert!(
            node.disconnected.is_empty(),
            "{kind}: the peer was dropped: {:?}",
            node.node.stats.last_peer_error
        );
        assert_eq!(node.node.chain.signature_checks_put_off, 1, "{kind}");
        assert_eq!(with_fault, heads, "{kind}: the head after each frame");
        assert_eq!(node.node.chain.last_rejected, None, "{kind}");

        // And the node cannot run it the second time either, where the
        // signatures of blocks taken on their links are settled: the
        // block stays, as a block the node could not take; nobody is
        // dropped, nothing is rejected, and the node ends at the same
        // head.
        let (_dir, node, with_fault, untaken) = replay(&[
            (&format!("signature-arrival!{kind}"), 5),
            (&format!("signature-settle!{kind}"), 1),
        ])
        .unwrap();
        assert!(
            node.disconnected.is_empty(),
            "{kind}: the peer was dropped: {:?}",
            node.node.stats.last_peer_error
        );
        assert_eq!(node.node.chain.signature_checks_put_off, 2, "{kind}");
        assert!(
            untaken,
            "{kind}: the block was not one the node could not take"
        );
        assert_eq!(node.node.chain.last_rejected, None, "{kind}");
        // (tried again a wait later, before the next frame: the head is
        // behind after the one frame, and nowhere else)
        assert_eq!(with_fault.len(), heads.len(), "{kind}");
        let behind = with_fault
            .iter()
            .zip(&heads)
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(behind, 1, "{kind}: frames after which the head is another");
        assert_eq!(with_fault.last(), heads.last(), "{kind}");
        assert_eq!(node.node.chain.untaken(), None, "{kind}");
    }

    // The store had no room: the node is told so (it stops as it does
    // when a block's execution finds no room); the block is not kept and
    // not rejected.
    let (_dir, full, with_full, _) = replay(&[("signature-arrival!full", 5)]).unwrap();
    let (_, why) = full
        .node
        .chain
        .refused_for_space()
        .cloned()
        .expect("the node was not told that it has no room");
    assert!(why.contains("no room"), "{why}");
    assert_eq!(full.node.chain.last_rejected, None);
    assert!(with_full.len() < heads.len());
}
