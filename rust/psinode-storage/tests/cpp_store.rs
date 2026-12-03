//! On-disk compatibility with a store written by the C++ `psinode`.
//!
//! Needs a capture that kept its node directories and a dump of every
//! database made with the C++ `psitest` (see NOTES.md, "Compatibility with a
//! C++-written database", for the commands):
//!
//! ```text
//! PSINODE_STORAGE_CPP_CAPTURE=/tmp/psinode-rs-storage-cap1 cargo test -p psinode-storage --test cpp_store
//! ```
//!
//! with `<capture>/work/single/<node>/state` the store of a cleanly stopped
//! node and `<capture>/out/single/<node>.db<N>.statedump` the rows of
//! database `N` as the C++ read them. Without the variable the test prints
//! SKIPPED and passes; under `PSINODE_REQUIRE=1` it fails.

mod common;
use common::{copy_tree, read_rows, Scratch};
use psinode_storage::*;
use std::path::Path;

fn rows_of(session: &ReadSession, root: &SharedRoot) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut rows = Vec::new();
    let (mut key, mut value) = (Vec::new(), Vec::new());
    let mut from = Vec::new();
    while session
        .get_greater_equal(root, &from, Some(&mut key), Some(&mut value), None)
        .unwrap()
    {
        rows.push((key.clone(), value.clone()));
        from.clone_from(&key);
        from.push(0);
    }
    rows
}

fn dumped(capture: &Path, node: &str, db: u32) -> Vec<(Vec<u8>, Vec<u8>)> {
    read_rows(&capture.join(format!("out/single/{node}.db{db}.statedump")))
        .into_iter()
        .map(|(d, k, v)| {
            assert_eq!(d, db);
            (k, v)
        })
        .collect()
}

fn check(capture: &Path, node: &str, mode: OpenMode) {
    let scratch = Scratch::new("cpp-store");
    let state = scratch.join("state");
    copy_tree(&capture.join(format!("work/single/{node}/state")), &state);
    let db = Database::open(&state, &DatabaseConfig::with_sizes(1 << 27), mode)
        .unwrap_or_else(|e| panic!("node {node}: the C++ store did not open ({mode:?}): {e}"));
    let session = db.start_write_session();
    let top = session.get_top_root();
    assert_eq!(
        session.get(&top, IDENTITY_KEY).unwrap().as_deref(),
        Some(IDENTITY)
    );

    // usePsitri.cpp: key 00 of the top root is the head revision's root list.
    let mut head = Vec::new();
    assert!(
        session.get_into(&top, &[0], None, Some(&mut head)).unwrap(),
        "no head revision"
    );
    assert_eq!(head.len(), 6, "a revision is six roots");
    let mut total = 0;
    for (index, root) in head.iter().enumerate() {
        let expected = dumped(capture, node, index as u32);
        let found = rows_of(&session, root);
        assert_eq!(
            found.len(),
            expected.len(),
            "node {node} db {index}: row count"
        );
        assert!(found == expected, "node {node} db {index}: rows differ");
        total += found.len();
    }
    // key 02 of the local root: the two persistent node-local databases.
    let mut subjective = Vec::new();
    assert!(session
        .get_into(&session.get_local_root(), &[2], None, Some(&mut subjective))
        .unwrap());
    assert_eq!(subjective.len(), 2);
    for (index, root) in subjective.iter().enumerate() {
        let expected = dumped(capture, node, 64 + index as u32);
        let found = rows_of(&session, root);
        assert!(
            found == expected,
            "node {node} db {}: rows differ",
            64 + index
        );
        total += found.len();
    }
    // every revision by block id is a list of six roots
    let mut revisions = 0;
    let (mut key, mut roots) = (Vec::new(), Vec::new());
    let mut from = vec![1u8];
    while session
        .get_greater_equal(&top, &from, Some(&mut key), None, Some(&mut roots))
        .unwrap()
        && key.first() == Some(&1)
    {
        assert_eq!(key.len(), 33);
        assert_eq!(roots.len(), 6);
        revisions += 1;
        from.clone_from(&key);
        from.push(0);
    }
    eprintln!(
        "node {node} ({mode:?}): {total} rows of 8 databases equal to the C++ dump; {revisions} revisions by block id"
    );
}

#[test]
fn a_store_written_by_cpp_psinode_reads_the_same() {
    let Some(capture) = std::env::var_os("PSINODE_STORAGE_CPP_CAPTURE") else {
        let what = "PSINODE_STORAGE_CPP_CAPTURE is not set: it names a capture that kept its C++ node directories (see tests/cpp_store.rs)";
        if std::env::var_os("PSINODE_REQUIRE").is_some_and(|v| v == "1") {
            panic!("PSINODE_REQUIRE=1: {what}");
        }
        eprintln!("SKIPPED: {what}");
        return;
    };
    let capture = Path::new(&capture);
    for node in ["a", "1"] {
        check(capture, node, OpenMode::ReadOnly);
        check(capture, node, OpenMode::ReadWrite);
    }
}
