//! Acceptance 2: the database directory of a C++ `psinodec`, read (and
//! written) by the Rust database layer, and a Rust-written directory read by
//! the C++.
//!
//! ```text
//! PSINODE_STORAGE_CPP_CAPTURE=/tmp/psinoder-storage-cap1 \
//! PSINODE_CPP_BUILD=<the C++ build directory> \
//!   cargo test -p psinode-native --test cpp_database -- --nocapture
//! ```
//!
//! `PSINODE_STORAGE_CPP_CAPTURE` names a capture that kept its node
//! directories (`capture_chain.py --keep`): `work/single/{a,1}` are the
//! directories of two cleanly stopped C++ nodes, `out/single/{a,b}.snapshot`
//! their `create-snapshot --blocks` files and
//! `out/single/{a,1}.db<N>.statedump` every database as the C++ `psitestc`
//! read it. `PSINODE_CPP_BUILD` names a C++ build tree whose `psitest` then
//! reads what the Rust wrote (it is only run, under a time limit, on
//! directories of this test's own). NOTES.md of `psinode-storage` has the
//! commands that make the capture. Without the variables the tests print
//! SKIPPED and pass; under `PSINODE_REQUIRE=1` they fail.
//!
//! `PSINODE_NO_CPP_PROGRAMS=1` says that the build holds no program written
//! in C++ (CMake: `PSIBASE_BUILD_CPP_NODE` is OFF). The two tests that run
//! the C++ `psitestc` are then not run, and each writes one line that says
//! so; the test that reads the capture's dumps runs as before.

mod common;
use common::*;
use psibase::{DbId, KvMerkle, StateChecksum, StatusRow};
use psinode_difftest::snapshot_file::SnapshotFile;
use psinode_native::db::{Database, SharedDatabase};
use psinode_storage::{DatabaseConfig, OpenMode};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const DUMPED: [DbId; 8] = [
    DbId::Service,
    DbId::WriteOnly,
    DbId::Native,
    DbId::BlockLog,
    DbId::BlockProof,
    DbId::PrevAuthServices,
    DbId::Subjective,
    DbId::NativeSubjective,
];

fn config() -> DatabaseConfig {
    DatabaseConfig::with_sizes(1 << 27)
}

/// An input this test needs is not there. The test passes without it,
/// except under `PSINODE_REQUIRE=1` (CI), where it fails.
fn missing(what: &str) {
    if std::env::var_os("PSINODE_REQUIRE").is_some_and(|v| v == "1") {
        panic!("PSINODE_REQUIRE=1: {what}");
    }
    eprintln!("SKIPPED: {what}");
}

fn capture() -> Option<PathBuf> {
    let found = std::env::var_os("PSINODE_STORAGE_CPP_CAPTURE").map(PathBuf::from);
    if found.is_none() {
        missing("PSINODE_STORAGE_CPP_CAPTURE is not set: it names a capture that kept its C++ node directories (see tests/cpp_database.rs)");
    }
    found
}

fn rows_by_db(path: &Path) -> BTreeMap<u32, Map> {
    let mut result: BTreeMap<u32, Map> = BTreeMap::new();
    for row in SnapshotFile::read(path).unwrap().rows {
        if row.db != psibase::snapshot::SNAPSHOT_FOOTER_ID {
            result.entry(row.db).or_default().insert(row.key, row.value);
        }
    }
    result
}

/// Every database of a node as the C++ `psitestc` read it at the head.
fn cpp_dump(capture: &Path, node: &str) -> BTreeMap<u32, Map> {
    let mut result = BTreeMap::new();
    for db in DUMPED {
        let path = capture.join(format!("out/single/{node}.db{}.statedump", db as u32));
        let rows = rows_by_db(&path).remove(&(db as u32)).unwrap_or_default();
        result.insert(db as u32, rows);
    }
    result
}

fn state_checksum(database: &Database) -> StateChecksum {
    let hash = |db| {
        let mut merkle = KvMerkle::new();
        for (key, value) in scan(database, db) {
            merkle.push(&key, &value).unwrap();
        }
        merkle.root()
    };
    StateChecksum {
        serviceRoot: hash(DbId::Service),
        nativeRoot: hash(DbId::Native),
        stateRoot: [0; 20],
        eventsRoots: None,
        headDelta: None,
    }
}

fn status_of(native: &Map) -> StatusRow {
    psio::from_pssz(&native[&psio::to_key(&psibase::status_key())]).unwrap()
}

/// What a dump has for a row of the block log: the PSSZ of its block.
fn block_of(row: &[u8]) -> Vec<u8> {
    psio::to_pssz(&psibase::from_stored(row).expect("a row of the block log is a stored block"))
}

fn check_node(capture: &Path, node: &str, snapshot: &str, mode: OpenMode) {
    let scratch = Scratch::new("cpp-node");
    let dir = scratch.join("node");
    copy_tree(
        &capture.join(format!("work/single/{node}/state")),
        &dir.join("state"),
    );
    let shared = SharedDatabase::open(&dir, &config(), mode)
        .unwrap_or_else(|e| panic!("node {node}: the C++ database did not open ({mode:?}): {e}"));
    let writer = shared.create_writer();
    let mut reads = 0;
    let mut rows = 0;

    // The head, against what the C++ psitestc read from the same directory.
    let dump = cpp_dump(capture, node);
    let head_id = status_of(&dump[&(DbId::Native as u32)])
        .head
        .unwrap()
        .blockId;
    {
        let database = Database::new(shared.clone(), shared.get_head());
        let session = database.start_read().unwrap();
        for db in DUMPED {
            let expected = &dump[&(db as u32)];
            if db == DbId::BlockLog {
                // The dump of a block log row is the PSSZ of its block
                // (psinode-difftest/state-dump): rows are not compared
                // as bytes.
                let blocks: Map = scan(&database, db)
                    .into_iter()
                    .map(|(k, v)| (k, block_of(&v)))
                    .collect();
                assert!(
                    &blocks == expected,
                    "node {node} head: the blocks of the block log"
                );
                reads += blocks.len() as u64;
            } else {
                reads += check_everything(&database, db, expected, &format!("node {node} head"));
            }
            rows += expected.len();
        }
        session.commit().unwrap();
        // session databases start empty
        let session = database.start_read().unwrap();
        assert!(
            scan(&database, DbId::Session).is_empty()
                && scan(&database, DbId::NativeSession).is_empty()
        );
        drop(session);
    }
    // The head is also stored under its block id, with the same trees.
    {
        let by_id = shared
            .get_revision(&writer, &head_id)
            .unwrap()
            .expect("the head's revision by id");
        let database = Database::new(shared.clone(), by_id);
        let _session = database.start_read().unwrap();
        for db in [DbId::Service, DbId::Native] {
            reads += check_scan(
                &database,
                db,
                &dump[&(db as u32)],
                &format!("node {node} head by id"),
            );
        }
    }

    // The state the node's producers signed: the revision of the snapshot's
    // block, against the snapshot file the C++ made of this directory.
    let file =
        SnapshotFile::read(&capture.join(format!("out/single/{snapshot}.snapshot"))).unwrap();
    let signed = file.footer().unwrap().hash.expect("a signed checksum");
    let snapshot_rows = rows_by_db(&capture.join(format!("out/single/{snapshot}.snapshot")));
    let snapshot_id = status_of(&snapshot_rows[&(DbId::Native as u32)])
        .head
        .unwrap()
        .blockId;
    let revision = shared
        .get_revision(&writer, &snapshot_id)
        .unwrap()
        .expect("the snapshot block's revision is kept (removeRevisions keeps saved snapshots)");
    let database = Database::new(shared.clone(), revision);
    let session = database.start_read().unwrap();
    for db in [DbId::Service, DbId::Native] {
        let expected = &snapshot_rows[&(db as u32)];
        reads += check_everything(
            &database,
            db,
            expected,
            &format!("node {node} snapshot block"),
        );
        rows += expected.len();
    }
    assert_eq!(
        // (The roots are of the rows; what names the state delta of
        // the block is the signed checksum's own word.)
        state_checksum(&database).with_head_delta(signed.headDelta),
        signed,
        "node {node}: state checksum of the snapshot block"
    );
    // what the file carries of the block log is in the revision
    for db in [DbId::BlockLog, DbId::BlockProof] {
        for (key, value) in snapshot_rows.get(&(db as u32)).into_iter().flatten() {
            let row = database.kv_get_raw(db, key).unwrap();
            // (The file has the PSSZ of a block; the log has its stored
            // form: block-sections.md, S7.)
            let found = if db == DbId::BlockLog {
                row.map(|row| block_of(&row))
            } else {
                row
            };
            assert_eq!(found.as_ref(), Some(value), "node {node} {db:?}");
            reads += 1;
        }
    }
    session.commit().unwrap();
    eprintln!(
        "node {node} ({mode:?}): head {} and snapshot block {}: {rows} rows equal, {reads} reads compared, state checksum equal to the signed one",
        u32::from_be_bytes(head_id[..4].try_into().unwrap()),
        u32::from_be_bytes(snapshot_id[..4].try_into().unwrap()),
    );
}

#[test]
fn a_cpp_nodes_database_reads_the_same_through_the_database_layer() {
    let Some(capture) = capture() else { return };
    for (node, snapshot) in [("a", "a"), ("1", "b")] {
        check_node(&capture, node, snapshot, OpenMode::ReadOnly);
        check_node(&capture, node, snapshot, OpenMode::ReadWrite);
    }
}

// ---- the other direction ----------------------------------------------------

struct Cpp {
    psitest: PathBuf,
    state_dump: PathBuf,
}

fn cpp() -> Option<Cpp> {
    if psinode_difftest::corpus::no_cpp_programs(
        "the C++ psitestc reading a directory the Rust wrote",
    ) {
        return None;
    }
    let Some(build) = std::env::var_os("PSINODE_CPP_BUILD") else {
        missing("PSINODE_CPP_BUILD is not set: it names the C++ build directory, whose psitest reads what the Rust wrote (see tests/cpp_database.rs)");
        return None;
    };
    let state_dump = std::env::var_os("PSINODE_STATE_DUMP_WASM").map_or_else(
        || {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../psinode-difftest/state-dump/target/wasm32-wasip1/release/state-dump.wasm")
        },
        PathBuf::from,
    );
    assert!(
        state_dump.exists(),
        "{} is not built (cargo build --manifest-path psinode-difftest/state-dump/Cargo.toml --target wasm32-wasip1 --release)",
        state_dump.display()
    );
    Some(Cpp {
        psitest: Path::new(&build).join("psitestc"),
        state_dump,
    })
}

impl Cpp {
    /// One database of a node directory at its head, as the C++ reads it.
    fn dump(&self, node: &Path, scratch: &Scratch, db: DbId) -> Map {
        let out = scratch.join(&format!("cpp-read-{}.statedump", db as u32));
        // Under a time limit; psitest opens the directory read-only.
        let status = std::process::Command::new("perl")
            .args(["-e", "alarm 120; exec @ARGV"])
            .arg(&self.psitest)
            .arg(&self.state_dump)
            .arg(node)
            .arg(&out)
            .arg((db as u32).to_string())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(
            status.success(),
            "the C++ psitestc could not read {} (database {db:?})",
            node.display()
        );
        rows_by_db(&out).remove(&(db as u32)).unwrap_or_default()
    }
}

#[test]
fn cpp_reads_a_database_the_rust_wrote() {
    let (Some(capture), Some(cpp)) = (capture(), cpp()) else {
        return;
    };
    let rows = rows_by_db(&capture.join("out/single/a.snapshot"));
    let empty = Map::new();
    let of = |db: DbId| rows.get(&(db as u32)).unwrap_or(&empty);
    let scratch = Scratch::new("rust-written");
    let dir = scratch.join("node");
    let block_id = status_of(of(DbId::Native)).head.unwrap().blockId;
    {
        let shared = SharedDatabase::open(&dir, &config(), OpenMode::CreateNew).unwrap();
        let writer = shared.create_writer();
        let database = Database::new(shared.clone(), shared.get_head());
        let session = database.start_write(writer.clone()).unwrap();
        for db in [
            DbId::Service,
            DbId::Native,
            DbId::BlockLog,
            DbId::BlockProof,
        ] {
            for (k, v) in of(db) {
                if db == DbId::BlockLog {
                    // (The file has the PSSZ of the block; the log has
                    // its stored form, and the dump the PSSZ again.)
                    let block: psibase::Block = psibase::exact_pssz(v).unwrap();
                    assert_eq!(psio::to_key(&block.header.blockNum), *k);
                    database.put_block(&block).unwrap();
                } else {
                    database.kv_put_raw(db, k, v).unwrap();
                }
            }
        }
        database.checkout_subjective().unwrap();
        for (k, v) in of(DbId::NativeSubjective) {
            database.kv_put_raw(DbId::NativeSubjective, k, v).unwrap();
        }
        database
            .kv_put_raw(DbId::Subjective, b"rust", b"wrote this")
            .unwrap();
        assert!(database.commit_subjective().unwrap());
        let revision = session.write_revision(&block_id).unwrap();
        shared.set_head(&writer, revision).unwrap();
    }
    let mut total = 0;
    for db in [
        DbId::Service,
        DbId::Native,
        DbId::BlockLog,
        DbId::BlockProof,
        DbId::NativeSubjective,
    ] {
        let read = cpp.dump(&dir, &scratch, db);
        assert!(
            &read == of(db),
            "{db:?}: the C++ read something else than the Rust wrote"
        );
        total += read.len();
    }
    for db in [DbId::WriteOnly, DbId::PrevAuthServices] {
        assert!(cpp.dump(&dir, &scratch, db).is_empty(), "{db:?}");
    }
    let subjective = cpp.dump(&dir, &scratch, DbId::Subjective);
    assert_eq!(
        subjective.get(&b"rust"[..]).map(|v| &v[..]),
        Some(&b"wrote this"[..])
    );
    eprintln!(
        "the C++ psitestc read {total} rows of 5 databases from a Rust-written directory: equal"
    );
}

#[test]
fn cpp_reads_a_block_the_rust_added_to_a_cpp_database() {
    let (Some(capture), Some(cpp)) = (capture(), cpp()) else {
        return;
    };
    let scratch = Scratch::new("rust-continued");
    let dir = scratch.join("node");
    copy_tree(&capture.join("work/single/a/state"), &dir.join("state"));
    let mut expected = cpp_dump(&capture, "a");
    let mut changed = 0;
    {
        let shared = SharedDatabase::open(&dir, &config(), OpenMode::ReadWrite).unwrap();
        let writer = shared.create_writer();
        let database = Database::new(shared.clone(), shared.get_head());
        let session = database.start_write(writer.clone()).unwrap();
        let mut rng = Rng(42);
        for db in [DbId::Service, DbId::WriteOnly, DbId::Native, DbId::BlockLog] {
            let model = expected.get_mut(&(db as u32)).unwrap();
            // remove every third row, rewrite every fifth, add new ones
            let keys: Vec<_> = model.keys().cloned().collect();
            for (i, key) in keys.iter().enumerate() {
                if db == DbId::Native && *key == psio::to_key(&psibase::status_key()) {
                    continue;
                }
                if i % 3 == 0 {
                    database.kv_remove_raw(db, key).unwrap();
                    model.remove(key);
                    changed += 1;
                } else if db == DbId::BlockLog {
                    // (A row of the block log is a stored block: none is
                    // rewritten with other bytes, and none is added.)
                } else if i % 5 == 0 {
                    let value = rng.value();
                    database.kv_put_raw(db, key, &value).unwrap();
                    model.insert(key.clone(), value);
                    changed += 1;
                }
            }
            for _ in 0..(if db == DbId::BlockLog { 0 } else { 200 }) {
                let (mut key, value) = (b"rust/".to_vec(), rng.value());
                key.extend(rng.key());
                database.kv_put_raw(db, &key, &value).unwrap();
                model.insert(key, value);
                changed += 1;
            }
        }
        database.checkout_subjective().unwrap();
        for db in [DbId::Subjective, DbId::NativeSubjective] {
            database.kv_put_raw(db, b"rust/added", b"by rust").unwrap();
            expected
                .get_mut(&(db as u32))
                .unwrap()
                .insert(b"rust/added".to_vec(), b"by rust".to_vec());
        }
        assert!(database.commit_subjective().unwrap());
        // a block after the head
        let head = status_of(&expected[&(DbId::Native as u32)]).head.unwrap();
        let mut id = [0xabu8; 32];
        id[..4].copy_from_slice(&(head.header.blockNum + 1).to_be_bytes());
        let revision = session.write_revision(&id.into()).unwrap();
        shared.set_head(&writer, revision).unwrap();
    }
    let mut total = 0;
    for db in DUMPED {
        let read = cpp.dump(&dir, &scratch, db);
        assert!(
            read == expected[&(db as u32)],
            "{db:?}: the C++ read something else"
        );
        total += read.len();
    }
    eprintln!(
        "the C++ psitestc read {total} rows of 8 databases from a C++ directory the Rust added a block to ({changed} rows changed): equal"
    );
}
