//! Snapshots (plan T26), offline.
//!
//! * a snapshot file of a capture, loaded by `psinode::load_snapshot` (the
//!   port of `psibase load-snapshot`);
//! * corrupted files, refused with the reason the program written in C++
//!   gives, the database left as it was;
//! * the rows of the write-only database a file carries (the bytes of the
//!   file store's replicated chunks, gofractally/psibase#3522): loaded,
//!   and refused when they are not exactly those the file's state names
//!   (the same on a state made by hand, where no capture is needed:
//!   `light_records.rs`, `a_file_gives_the_bytes_…` and the test after
//!   it);
//! * the snapshot transfer recorded between two nodes of a capture
//!   (`cluster/relay-g-e.p2pcap`: `e`, loaded from a snapshot file, serves
//!   the new node `g`), replayed into the Rust node as the receiver, and
//!   compared frame by frame with the Rust node as the sender;
//! * the same transfer with a part, a header or the signatures changed.
//!
//! WHOSE CAPTURE. `capture_chain.py` of `../psinode-difftest` makes it from
//! running nodes. The build's own test entries make it from the Rust node
//! of the same build (`rust-node-capture-corpus` in `rust/CMakeLists.txt`,
//! with `--psinoder`): its files, and both ends of its transfer, are
//! then a Rust node's, and every header in them has a `deploymentRoot`.
//! A capture of a node that makes no root has headers no node takes
//! (gofractally/psibase#3374): these tests cannot load it. That is every
//! capture older than the rule, and any made by the node program written
//! in C++ until it has the rule.
//!
//! Most tests need a full capture: `PSINODE_DIFFTEST_CORPUS=<dir>` (see
//! `../psinode-difftest/NOTES.md`); without it they print SKIPPED (with
//! `PSINODE_REQUIRE=1` they fail). The
//! stored fixtures are reduced (no `service` rows), so with them only the
//! refusal of a file whose rows do not match its checksum is tested.

mod common;

use common::{logged, open, record_log, Harness};
use psibase::{BlockInfo, Checksum256, DbId, StatusRow};
use psinode::load_snapshot::{load_snapshot, read_input, Refused};
use psinode_difftest::capture::{self, Dir};
use psinode_difftest::snapshot_file::{Row, SnapshotFile};
use psinode_native::db::SharedDatabase;
use psinode_native::fork_db::ForkDb;
use psinode_native::system_context::SystemContext;
use psinode_net::{Frame, Message};
use psinode_storage::OpenMode;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const SERVICE: u32 = 0;
const WRITE_ONLY: u32 = DbId::WriteOnly as u32;
const NATIVE: u32 = 2;
const BLOCK_LOG: u32 = DbId::BlockLog as u32;
const BLOCK_PROOF: u32 = DbId::BlockProof as u32;
const FOOTER: u32 = 0xffff_ffff;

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

/// The head a snapshot file's state names.
fn file_head(file: &SnapshotFile) -> BlockInfo {
    let key = psio::to_key(&psibase::status_key());
    let row = file
        .rows
        .iter()
        .find(|r| r.db == NATIVE && r.key == key)
        .expect("status row");
    psio::from_pssz::<StatusRow>(&row.value)
        .unwrap()
        .head
        .expect("head")
}

fn rows_of(file: &SnapshotFile, db: u32) -> Vec<(Vec<u8>, Vec<u8>)> {
    file.rows
        .iter()
        .filter(|r| r.db == db)
        .map(|r| (r.key.clone(), r.value.clone()))
        .collect()
}

/// The rows of `dbs` at the store's head.
fn dump(shared: &SharedDatabase, dir: &Path, dbs: &[u32]) -> SnapshotFile {
    let out = dir.join("rs.statedump");
    psinode::status::dump_state(shared, &shared.get_head(), dbs, &out).unwrap();
    SnapshotFile::read(&out).unwrap()
}

fn assert_rows_equal(what: &str, ours: &SnapshotFile, theirs: &SnapshotFile, db: u32) -> usize {
    let (a, b) = (rows_of(ours, db), rows_of(theirs, db));
    assert_eq!(a.len(), b.len(), "{what}: database {db}: number of rows");
    for (x, y) in a.iter().zip(&b) {
        assert!(x == y, "{what}: database {db}: key {} differs", hex(&y.0));
    }
    a.len()
}

/// Node-local rows whose key starts with `prefix`.
fn subjective_rows(chain: &ForkDb, prefix: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut rows = Vec::new();
    chain
        .system_context()
        .shared_database
        .kv_scan_subjective(chain.writer(), DbId::NativeSubjective, prefix, |k, v| {
            rows.push((k.to_vec(), v.to_vec()))
        })
        .unwrap();
    rows
}

thread_local! {
    /// The lines the last load wrote on the way.
    static NOTES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn load_bytes(
    system_context: &Rc<SystemContext>,
    bytes: &[u8],
) -> Result<psinode::load_snapshot::Loaded, Refused> {
    let mut notes = Vec::new();
    let result = load_snapshot(system_context, bytes, &mut notes);
    NOTES.with(|n| *n.borrow_mut() = notes);
    result
}

fn notes() -> Vec<String> {
    NOTES.with(|n| n.borrow().clone())
}

/// The database is as a new one: no head, no state, no snapshot row.
fn assert_empty(
    dir: &Path,
    system_context: Rc<SystemContext>,
    shared: &SharedDatabase,
    what: &str,
) {
    let rows = dump(shared, dir, &[0, 1, 2, 3, 4, 5]);
    assert!(
        rows.rows.is_empty(),
        "{what}: {} rows were left in the database",
        rows.rows.len()
    );
    let chain = ForkDb::new(system_context).unwrap();
    assert_eq!(
        chain.get_head().blockNum,
        1,
        "{what}: the database has a head"
    );
    assert_eq!(
        chain.get_log_start(),
        0,
        "{what}: a LogTruncateRow was written"
    );
    assert!(
        subjective_rows(&chain, &[]).is_empty(),
        "{what}: node-local rows were written"
    );
}

/// Every snapshot file of the capture, loaded into a new database: the
/// state is the file's, row for row, with the bytes of every chunk it
/// names in the file store's replicated tier; the fork database starts at
/// the file's head with the block log starting where the C++ program puts
/// it; the snapshot can be served (`get_last_snapshot_id`); and loading
/// the same file again over the result is accepted.
///
/// The files are those of a chain with pages, made by a program that
/// writes the rows of the write-only database (the Rust program; the
/// build's capture is made with it). A file without those rows, as the
/// program written in C++ makes of such a chain, is refused, and this
/// test fails on it: it does not pass on a file that shows nothing.
///
/// `cluster/g.light.snapshot` is not among them: `g` joined by a peer's
/// snapshot and makes no file today
/// (`a_node_that_joined_by_a_peers_snapshot_makes_no_file_…` below).
#[test]
fn snapshot_files_with_their_replicated_chunks_load_into_an_empty_database() {
    let Some(corpus) = corpus() else { return };
    record_log();
    for (name, log_start_is_head) in [
        ("single/a.light.snapshot", true),
        ("single/a.snapshot", false),
        ("cluster/c.light.snapshot", true),
        // The whole block log of a chain that left BFT: the file has the
        // block data row (the `BlockConfirm`) of the block that ends that
        // change, which is what proves the change to a new database. Both
        // `create-snapshot` programs write it with `--blocks` too
        // (gofractally/psibase#2505); checked below.
        ("cluster/c.snapshot", false),
    ] {
        let path = corpus.join(name);
        let file = SnapshotFile::read(&path).unwrap();
        let head = file_head(&file);
        let dir = tempfile::tempdir().unwrap();
        let (system_context, shared) = open(dir.path(), OpenMode::CreateNew);
        let bytes = read_input(name, std::fs::File::open(&path).unwrap()).unwrap();
        let loaded =
            load_bytes(&system_context, &bytes).unwrap_or_else(|e| panic!("{name}: refused: {e}"));
        assert_eq!(loaded.head, head, "{name}: head");
        assert_eq!(notes(), vec!["Verified signature".to_string()], "{name}");

        let ours = dump(&shared, dir.path(), &[SERVICE, WRITE_ONLY, NATIVE]);
        let service = assert_rows_equal(name, &ours, &file, SERVICE);
        let native = assert_rows_equal(name, &ours, &file, NATIVE);
        // The node's write-only database is the file's rows of it: the
        // bytes of every chunk the state names in the file store's
        // replicated tier. A chain with pages has such chunks, and this
        // must not pass on a file that shows nothing.
        let write_only = assert_rows_equal(name, &ours, &file, WRITE_ONLY);
        assert_eq!(
            write_only,
            replicated_chunks(&file).len(),
            "{name}: the chunks its state names in the replicated tier"
        );
        assert!(
            write_only > 0,
            "{name}: the capture's chain keeps no file in the store's replicated tier: nothing is shown"
        );

        let chain = ForkDb::new(system_context.clone()).unwrap();
        assert_eq!(
            *chain.get_head_state().block_id(),
            head.blockId,
            "{name}: fork database head"
        );
        assert_eq!(
            chain.commit_index(),
            head.header.blockNum,
            "{name}: irreversible"
        );
        let blocks: Vec<u32> = rows_of(&file, BLOCK_LOG)
            .iter()
            .map(|(k, _)| u32::from_be_bytes(k[..].try_into().unwrap()))
            .collect();
        if log_start_is_head {
            assert_eq!(
                chain.get_log_start(),
                head.header.blockNum,
                "{name}: log start"
            );
        } else {
            assert_eq!(chain.get_log_start(), blocks[0], "{name}: log start");
        }
        assert_eq!(
            chain.get_last_snapshot_id().unwrap(),
            head.blockId,
            "{name}: last snapshot"
        );
        let row = chain.get_snapshot_info(&head.blockId).unwrap();
        let footer = file.footer().unwrap();
        let state = row.state.expect("snapshot row state");
        assert_eq!(
            Some(state.state),
            footer.hash,
            "{name}: snapshot row checksum"
        );
        assert_eq!(
            state.signatures, footer.signatures,
            "{name}: snapshot row signatures"
        );
        // The checksum of what was loaded is the signed one: the roots
        // of the rows, and what the store names as the state delta of
        // the head (as whoever makes a file of this database reads it).
        let head_delta = shared
            .get_delta_reference(&shared.create_writer(), &head.blockId)
            .unwrap();
        assert!(
            head_delta.is_some(),
            "{name}: the head's entry names no state delta"
        );
        let checksum = psinode_native::fork_db::build_state_checksum(
            &system_context,
            &chain.get_head_revision(),
        )
        .unwrap()
        .with_head_delta(head_delta);
        assert_eq!(Some(checksum), footer.hash, "{name}: state checksum");
        // What the C++ `load-snapshot` left in its directory for the same
        // file (the capture's node `e`, dumped after it had served `g`):
        // the node-local rows the two programs write (the snapshot row,
        // the consensus changes, the block data, the block log start).
        if name == "cluster/c.light.snapshot" {
            let cpp_dump = SnapshotFile::read(&corpus.join("cluster/node-e.statedump")).unwrap();
            assert_eq!(file_head(&cpp_dump), head, "node e is not at the snapshot");
            let cpp_subjective = rows_of(&cpp_dump, DbId::NativeSubjective as u32);
            let ours_subjective = subjective_rows(&chain, &[]);
            let mut compared = 0;
            for prefix in [
                psio::to_key(&psibase::snapshot_prefix()),
                psio::to_key(&psibase::consensus_change_prefix()),
                psio::to_key(&psibase::block_data_prefix()),
                psio::to_key(&psibase::log_truncate_key()),
            ] {
                let table = |rows: &[(Vec<u8>, Vec<u8>)]| -> Vec<(Vec<u8>, Vec<u8>)> {
                    rows.iter()
                        .filter(|(k, _)| k.starts_with(&prefix))
                        .cloned()
                        .collect()
                };
                let (a, b) = (table(&ours_subjective), table(&cpp_subjective));
                assert!(!b.is_empty(), "e has no rows with prefix {}", hex(&prefix));
                assert!(
                    a == b,
                    "node-local rows with prefix {} differ from the C++ tool's",
                    hex(&prefix)
                );
                compared += a.len();
            }
            assert_eq!(
                compared,
                ours_subjective.len(),
                "{name}: rows the C++ tool does not write"
            );
            assert_rows_equal("e's dump", &ours, &cpp_dump, NATIVE);
            eprintln!("{name}: {compared} node-local rows equal to those the C++ load-snapshot wrote (node e)");
        }
        // The file with the whole block log has what proves each change
        // of the producers under BFT: rows of the node's own database,
        // each the data of a block of the file's log, with the
        // `BlockConfirm`. The loader keeps such a row only when it has
        // verified the data, so finding them stored says they proved it.
        if name == "cluster/c.snapshot" {
            let data = rows_of(&file, DbId::NativeSubjective as u32);
            assert!(
                !data.is_empty(),
                "{name}: no block data row in a file of a chain that left BFT"
            );
            let stored = subjective_rows(&chain, &psio::to_key(&psibase::block_data_prefix()));
            for (key, value) in &data {
                let row: psibase::BlockDataRow = psibase::exact_pssz(value).unwrap();
                assert!(
                    row.auxConsensusData.is_some(),
                    "{name}: a block data row without consensus data"
                );
                let number = u32::from_be_bytes(row.blockId[..4].try_into().unwrap());
                assert!(
                    blocks.contains(&number),
                    "{name}: block data of block {number}, which the file's log has not"
                );
                assert!(
                    stored.contains(&(key.clone(), value.clone())),
                    "{name}: the data of block {number} was not kept"
                );
            }
            eprintln!("{name}: {} block data rows, verified and kept", data.len());
        }
        drop(chain);

        // Again, over itself (the path with an existing status row).
        load_bytes(&system_context, &bytes)
            .unwrap_or_else(|e| panic!("{name}: refused the second time: {e}"));
        let again = dump(&shared, dir.path(), &[SERVICE, WRITE_ONLY, NATIVE]);
        assert_rows_equal(name, &again, &file, SERVICE);
        assert_rows_equal(name, &again, &file, WRITE_ONLY);
        assert_rows_equal(name, &again, &file, NATIVE);
        eprintln!(
            "{name}: head {} {}, {service} service rows, {write_only} rows of the write-only database and {native} native rows equal, log start {}, {} block log rows",
            head.header.blockNum,
            hex(&head.blockId[..]),
            loaded.log_start,
            blocks.len()
        );
    }
}

/// What is done to a file, and the reason for refusing the result.
/// (`live/sync_live.py --phase snapshot` makes the same kinds of files
/// from a new chain, gives each to the C++ `psibase load-snapshot` and to
/// this port, and compares what the two write.)
struct Corruption {
    name: &'static str,
    apply: fn(&mut SnapshotFile) -> Option<Vec<u8>>,
    reason: &'static str,
}

fn last_row(file: &mut SnapshotFile, db: u32) -> &mut Row {
    file.rows
        .iter_mut()
        .rev()
        .find(|r| r.db == db)
        .expect("row")
}

fn corruptions() -> Vec<Corruption> {
    vec![
        Corruption {
            name: "one bit of a state signature",
            apply: |file| {
                // The signature is the last field of the last footer row.
                let row = last_row(file, FOOTER);
                let at = row.value.len() - 5;
                row.value[at] ^= 1;
                None
            },
            // after the line "Signature verification failed: service
            // 'verify-k1' aborted with message: signature invalid"
            reason: "Snapshot is not signed by the block producers",
        },
        Corruption {
            name: "one bit of a service row",
            apply: |file| {
                let row = file
                    .rows
                    .iter_mut()
                    .find(|r| r.db == SERVICE && r.value.len() > 8)
                    .unwrap();
                let at = row.value.len() - 1;
                row.value[at] ^= 0x40;
                None
            },
            reason: "Snapshot checksum failed",
        },
        Corruption {
            name: "one bit of a native row",
            apply: |file| {
                let row = last_row(file, NATIVE);
                let at = row.value.len() - 1;
                row.value[at] ^= 0x40;
                None
            },
            reason: "Snapshot checksum failed",
        },
        Corruption {
            name: "the tail cut inside the last row",
            apply: |file| {
                let mut bytes = file.to_bytes();
                bytes.truncate(bytes.len() - 20);
                Some(bytes)
            },
            reason: "read",
        },
        Corruption {
            name: "the tail cut inside a service row",
            apply: |file| {
                let mut bytes = file.to_bytes();
                bytes.truncate(1_000_003);
                Some(bytes)
            },
            reason: "read",
        },
        Corruption {
            name: "the tail cut before the signatures",
            apply: |file| {
                let checksum = psibase::StateChecksum {
                    serviceRoot: [0; 32].into(),
                    nativeRoot: [0; 32].into(),
                    eventsRoots: None,
                    headDelta: None,
                }
                .key();
                file.rows.retain(|r| r.db != FOOTER || r.key == checksum);
                None
            },
            reason: "Snapshot is not signed",
        },
        Corruption {
            name: "the tail cut before the footer",
            apply: |file| {
                file.rows.retain(|r| r.db != FOOTER);
                None
            },
            // (No checksum is the reason; "not signed" is a checksum
            // without the signatures.)
            reason: "Snapshot does not include a checksum",
        },
        Corruption {
            name: "the header that starts the last consensus change removed",
            apply: |file| {
                // The block log of a file without `--blocks` holds, for
                // each consensus change, the header that announces it, the
                // one it commits at and the one that ends it. Without the
                // announcing header the producers do not chain.
                let announcing = file
                    .rows
                    .iter()
                    .filter(|r| r.db == BLOCK_LOG)
                    .filter(|r| {
                        psio::from_pssz::<psibase::Block>(&r.value)
                            .unwrap()
                            .header
                            .newConsensus
                            .is_some()
                    })
                    .map(|r| r.key.clone())
                    .next_back()
                    .expect("a header with newConsensus");
                file.rows
                    .retain(|r| !(r.db == BLOCK_LOG && r.key == announcing));
                None
            },
            reason: "consensus state does not match",
        },
        Corruption {
            name: "one bit of the signature of the header that ends the last consensus change",
            apply: |file| {
                let row = last_row(file, BLOCK_PROOF);
                let at = row.value.len() - 1;
                row.value[at] ^= 1;
                None
            },
            reason: "Signature verification failed: signature invalid",
        },
        Corruption {
            name: "every header of the block log removed",
            apply: |file| {
                file.rows.retain(|r| r.db != BLOCK_LOG);
                None
            },
            reason: "Snapshot cannot be loaded in a new database",
        },
        Corruption {
            name: "the first header removed",
            apply: |file| {
                let first = file.rows.iter().position(|r| r.db == BLOCK_LOG).unwrap();
                file.rows.remove(first);
                None
            },
            reason: "Snapshot cannot be loaded in a new database",
        },
        Corruption {
            name: "the magic",
            apply: |file| {
                let mut bytes = file.to_bytes();
                bytes[1] ^= 1;
                Some(bytes)
            },
            reason: "Not a snapshot file",
        },
        Corruption {
            name: "a row of a database that is not part of a snapshot",
            apply: |file| {
                let at = file.rows.iter().position(|r| r.db > 5).unwrap();
                file.rows.insert(
                    at,
                    Row {
                        db: 5,
                        key: vec![1],
                        value: vec![2],
                    },
                );
                None
            },
            reason: "Unexpected database id: 5",
        },
        Corruption {
            name: "a row of the write-only database that is not a chunk's bytes",
            apply: |file| {
                // (the first row of that database: the keys ascend)
                let at = file.rows.iter().position(|r| r.db != SERVICE).unwrap();
                file.rows.insert(
                    at,
                    Row {
                        db: WRITE_ONLY,
                        key: vec![1],
                        value: vec![2],
                    },
                );
                None
            },
            reason: "the snapshot holds a row of the write-only database that is not the bytes of a chunk its state names: key 01",
        },
        Corruption {
            name: "the rows of the write-only database after those of native",
            apply: |file| {
                let moved: Vec<Row> = file
                    .rows
                    .iter()
                    .filter(|r| r.db == WRITE_ONLY)
                    .cloned()
                    .collect();
                assert!(!moved.is_empty(), "the file has no such row");
                file.rows.retain(|r| r.db != WRITE_ONLY);
                let at = file.rows.iter().position(|r| r.db > NATIVE).unwrap();
                file.rows.splice(at..at, moved);
                None
            },
            reason: "Databases are in the wrong order",
        },
        Corruption {
            name: "the databases out of order",
            apply: |file| {
                let row = file.rows.iter().find(|r| r.db == SERVICE).unwrap().clone();
                let at = file.rows.iter().position(|r| r.db == BLOCK_LOG).unwrap();
                file.rows.insert(at, row);
                None
            },
            reason: "Databases are in the wrong order",
        },
    ]
}

/// Each corruption, loaded into a new database and over a good one.
#[test]
fn corrupted_snapshot_files_are_refused_and_leave_the_database_as_it_was() {
    let Some(corpus) = corpus() else { return };
    record_log();
    let original = SnapshotFile::read(&corpus.join("single/a.light.snapshot")).unwrap();

    // A database that already holds the good snapshot: a refused file must
    // leave it exactly so.
    let good_dir = tempfile::tempdir().unwrap();
    let (good_context, good_shared) = open(good_dir.path(), OpenMode::CreateNew);
    load_bytes(&good_context, &original.to_bytes()).unwrap();
    let good_state = dump(&good_shared, good_dir.path(), &[0, 1, 2, 3, 4, 5]);
    let good_subjective = {
        let chain = ForkDb::new(good_context.clone()).unwrap();
        subjective_rows(&chain, &[])
    };

    for corruption in &corruptions() {
        let mut file = original.clone();
        let bytes = (corruption.apply)(&mut file).unwrap_or_else(|| file.to_bytes());
        assert!(
            bytes != original.to_bytes(),
            "{}: nothing changed",
            corruption.name
        );

        // into a new database
        let dir = tempfile::tempdir().unwrap();
        let (system_context, shared) = open(dir.path(), OpenMode::CreateNew);
        let refused = match load_bytes(&system_context, &bytes) {
            Ok(_) => panic!("{}: the file was accepted", corruption.name),
            Err(refused) => refused,
        };
        assert_eq!(refused.0, corruption.reason, "{}", corruption.name);
        if corruption.name == "one bit of a state signature" {
            assert_eq!(
                notes(),
                vec!["Signature verification failed: signature invalid".to_string()]
            );
        }
        assert_empty(dir.path(), system_context, &shared, corruption.name);

        // over the good one. A database that is already at the file's
        // head has verified the producers up to there, so (as in the C++
        // program: headers at or below the old head are skipped, and block
        // log rows are only added) a file whose only fault is in its block
        // log is accepted; the state must then be the good one all the
        // same. Anything else is refused. Either way the database ends as
        // it was.
        let in_block_log = corruption.name.contains("header");
        match load_bytes(&good_context, &bytes) {
            Ok(_) => assert!(
                in_block_log,
                "{}: accepted over an existing database",
                corruption.name
            ),
            Err(_) => assert!(
                !in_block_log,
                "{}: refused over an existing database",
                corruption.name
            ),
        }
        let state = dump(&good_shared, good_dir.path(), &[0, 1, 2, 3, 4, 5]);
        assert!(
            state == good_state,
            "{}: the existing state changed",
            corruption.name
        );
        let chain = ForkDb::new(good_context.clone()).unwrap();
        assert!(
            subjective_rows(&chain, &[]) == good_subjective,
            "{}: the existing node-local rows changed",
            corruption.name
        );
        drop(chain);
        eprintln!(
            "{}: refused: {}",
            corruption.name,
            refused.0.replace('\n', " / ")
        );
    }
}

/// The chunks a file's own rows of `service` name in the file store's
/// replicated tier, in the order of their keys.
fn replicated_chunks(file: &SnapshotFile) -> Vec<psibase::files_format::stored_chunk::Row> {
    use psibase::files_format::{stored_chunk, REPLICATED};
    let prefix = stored_chunk::row_prefix(psibase::services::ipfs::SERVICE.value);
    rows_of(file, SERVICE)
        .iter()
        .filter(|(key, _)| key.starts_with(&prefix))
        .map(|(_, value)| stored_chunk::read_row(value).expect("a chunk's small row"))
        .filter(|row| row.tier == REPLICATED)
        .collect()
}

/// A FILE'S ROWS OF THE WRITE-ONLY DATABASE ARE HELD TO ITS OWN STATE
/// (gofractally/psibase#3522), on the file of a chain a node ran: a row
/// is taken only as the bytes of a chunk the state names in the file
/// store's replicated tier, with the hash that names them, and every
/// such chunk must come. Each change below is refused in its own words,
/// into a new database and over one that holds the good file, and the
/// database is left as it was. (The same, with more cases, on a state
/// made by hand: `light_records.rs`.)
#[test]
fn a_file_whose_write_only_rows_are_not_those_its_state_names_is_refused() {
    use psibase::files_format::{sha256, stored_chunk, Cid, OBJECTIVE};
    let Some(corpus) = corpus() else { return };
    record_log();
    let original = SnapshotFile::read(&corpus.join("single/a.light.snapshot")).unwrap();
    let store = psibase::services::ipfs::SERVICE.value;
    let named = replicated_chunks(&original);
    let held = rows_of(&original, WRITE_ONLY);
    assert!(
        held.len() >= 2 && held.len() == named.len(),
        "the capture's file holds {} rows of the write-only database and its state names {} chunks",
        held.len(),
        named.len()
    );
    let id = |hash: &Checksum256| Cid::raw((*hash).into()).to_string();
    let not_named =
        |key: &[u8]| format!("{}{}", psinode::load_snapshot::NOT_A_NAMED_CHUNK, hex(key));
    let first_at = original
        .rows
        .iter()
        .position(|row| row.db == WRITE_ONLY)
        .unwrap();
    // A row put among the file's rows of that database, where its key
    // belongs.
    let with_row = |key: Vec<u8>, value: Vec<u8>| {
        let mut file = original.clone();
        let at = file
            .rows
            .iter()
            .position(|row| row.db > WRITE_ONLY || (row.db == WRITE_ONLY && row.key > key))
            .unwrap();
        file.rows.insert(
            at,
            Row {
                db: WRITE_ONLY,
                key,
                value,
            },
        );
        file
    };
    let mut cases: Vec<(&str, SnapshotFile, String)> = Vec::new();
    {
        let mut file = original.clone();
        let at = file.rows[first_at + 1].value.len() - 1;
        file.rows[first_at + 1].value[at] ^= 1;
        cases.push((
            "one bit of a chunk's bytes",
            file,
            format!(
                "the snapshot's bytes for chunk {} are not that chunk's: {}",
                id(&named[1].hash.into()),
                stored_chunk::WRONG_HASH
            ),
        ));
    }
    {
        let mut file = original.clone();
        file.rows.remove(first_at + 1);
        cases.push((
            "a chunk's bytes taken out",
            file,
            format!(
                "the snapshot leaves out the bytes of 1 of the chunks its state names; the first is {}",
                id(&named[1].hash.into())
            ),
        ));
    }
    {
        // (the file a program that writes no such row makes of this
        // state)
        let mut file = original.clone();
        file.rows.retain(|row| row.db != WRITE_ONLY);
        cases.push((
            "every row of the write-only database taken out",
            file,
            format!(
                "the snapshot leaves out the bytes of {} of the chunks its state names; the first is {}",
                named.len(),
                id(&named[0].hash.into())
            ),
        ));
    }
    {
        let never = b"bytes the store never kept".to_vec();
        let key = stored_chunk::data_key(store, &sha256(&never));
        cases.push((
            "bytes with the hash of their key that the state does not name",
            with_row(key.clone(), never),
            not_named(&key),
        ));
    }
    {
        let key = stored_chunk::data_key(store + 1, &named[0].hash);
        cases.push((
            "a chunk's bytes under another service's key",
            with_row(key.clone(), held[0].1.clone()),
            not_named(&key),
        ));
    }
    // The bytes of a chunk a transaction can read, where the chain has
    // one (service code is kept so).
    let prefix = stored_chunk::row_prefix(store);
    let objective = rows_of(&original, SERVICE)
        .iter()
        .filter(|(key, _)| key.starts_with(&prefix))
        .map(|(_, value)| stored_chunk::read_row(value).expect("a chunk's small row"))
        .find(|row| row.tier == OBJECTIVE);
    if let Some(objective) = objective {
        let key = stored_chunk::data_key(store, &objective.hash);
        let bytes = rows_of(&original, SERVICE)
            .into_iter()
            .find(|(k, _)| *k == key)
            .expect("the bytes of an objective chunk are a row of service")
            .1;
        cases.push((
            "the bytes of a chunk a transaction can read",
            with_row(key.clone(), bytes),
            not_named(&key),
        ));
    } else {
        // (Not a fault of the capture: its chain may keep no such chunk.
        // The case is held on a state made by hand, which has one:
        // `light_records.rs`, `a_file_that_does_not_give_exactly_…`.)
        eprintln!(
            "SKIPPED: the bytes of a chunk a transaction can read, given as a row of the write-only \
             database: the capture's state names no chunk in that tier, so the case was not run here"
        );
    }

    // A database that holds the good file already.
    let good_dir = tempfile::tempdir().unwrap();
    let (good_context, good_shared) = open(good_dir.path(), OpenMode::CreateNew);
    load_bytes(&good_context, &original.to_bytes()).unwrap();
    let good_state = dump(&good_shared, good_dir.path(), &[0, 1, 2, 3, 4, 5]);
    assert_eq!(rows_of(&good_state, WRITE_ONLY), held);

    for (name, file, reason) in &cases {
        let bytes = file.to_bytes();
        let dir = tempfile::tempdir().unwrap();
        let (system_context, shared) = open(dir.path(), OpenMode::CreateNew);
        let refused = match load_bytes(&system_context, &bytes) {
            Ok(_) => panic!("{name}: the file was accepted"),
            Err(refused) => refused,
        };
        assert_eq!(&refused.0, reason, "{name}");
        assert_empty(dir.path(), system_context, &shared, name);

        let refused = match load_bytes(&good_context, &bytes) {
            Ok(_) => panic!("{name}: the file was accepted over an existing database"),
            Err(refused) => refused,
        };
        assert_eq!(&refused.0, reason, "{name}, over an existing database");
        let state = dump(&good_shared, good_dir.path(), &[0, 1, 2, 3, 4, 5]);
        assert!(state == good_state, "{name}: the existing state changed");
        eprintln!("{name}: refused: {reason}");
    }
}

const OWN: u32 = DbId::NativeSubjective as u32;

/// What the loader says of a row of the node's own database that is not
/// the data of one of the file's blocks.
fn not_block_data(key: &[u8]) -> String {
    format!("the snapshot holds a row of the node's own database that is not the data of one of its blocks: key {}", hex(key))
}

/// A snapshot file carries rows of the node's own database (65) for one
/// purpose: the data of blocks of its own block log (`BlockDataRow`,
/// keyed by the block's id). Nothing signed covers that database, so the
/// loader takes no other row of it: a file with any other is refused
/// whole and leaves nothing (gofractally/psibase#2284).
#[test]
fn a_file_takes_into_the_nodes_own_database_only_the_data_of_its_blocks() {
    use psibase as nt;
    let Some(corpus) = corpus() else { return };
    record_log();
    let original = SnapshotFile::read(&corpus.join("cluster/c.light.snapshot")).unwrap();
    let own = rows_of(&original, OWN);
    assert_eq!(
        own.len(),
        1,
        "the capture's file has one row of the node's own database"
    );
    let (true_key, true_value) = own[0].clone();
    let true_row: nt::BlockDataRow = psibase::exact_pssz(&true_value).unwrap();
    assert_eq!(
        true_key,
        psio::to_key(&nt::block_data_key(&true_row.blockId))
    );
    let log_ids: Vec<Checksum256> = rows_of(&original, BLOCK_LOG)
        .iter()
        .map(|(_, value)| {
            BlockInfo::new(psibase::exact_pssz::<psibase::Block>(value).unwrap().header).blockId
        })
        .collect();
    assert!(
        log_ids.contains(&true_row.blockId),
        "the row is of a block of the file's log"
    );

    // The true file is taken, with its row.
    {
        let dir = tempfile::tempdir().unwrap();
        let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
        load_bytes(&system_context, &original.to_bytes()).unwrap();
        let chain = ForkDb::new(system_context).unwrap();
        let stored = subjective_rows(&chain, &psio::to_key(&nt::block_data_prefix()));
        assert_eq!(stored, vec![(true_key.clone(), true_value.clone())]);
    }

    let code = b"\0asm\x01\0\0\0".to_vec();
    let code_hash: Checksum256 = psibase::sha256(&code);
    let service = psibase::AccountNumber::new(0x1234_5678);
    let absent: Checksum256 = {
        let mut id = true_row.blockId;
        id[31] ^= 1;
        id
    };
    let another = *log_ids
        .iter()
        .find(|id| **id != true_row.blockId)
        .expect("another block of the log");
    let rows: Vec<(&str, Vec<u8>, Vec<u8>)> = vec![
        (
            "a CodeRow",
            psio::to_key(&nt::code_key(service)),
            psio::to_pssz(&nt::CodeRow {
                codeNum: service,
                flags: nt::CodeRow::IS_PRIVILEGED,
                codeHash: code_hash,
                vmType: 0,
                vmVersion: 0,
            }),
        ),
        (
            "a CodeByHashRow",
            psio::to_key(&nt::code_by_hash_key(&code_hash, 0, 0)),
            psio::to_pssz(&nt::CodeByHashRow {
                codeHash: code_hash,
                vmType: 0,
                vmVersion: 0,
                inflatedSize: 0,
                code: code.clone(),
            }),
        ),
        ("a RunRow", psio::to_key(&nt::run_key(1)), vec![1, 2, 3, 4]),
        (
            "the BlockDataRow of a block that is not in the file's log",
            psio::to_key(&nt::block_data_key(&absent)),
            psio::to_pssz(&nt::BlockDataRow {
                blockId: absent,
                auxConsensusData: None,
            }),
        ),
        (
            "a BlockDataRow under the key of a block of the log whose value is of another id",
            psio::to_key(&nt::block_data_key(&another)),
            psio::to_pssz(&nt::BlockDataRow {
                blockId: true_row.blockId,
                auxConsensusData: None,
            }),
        ),
        (
            "bytes after a BlockDataRow of a block of the log",
            psio::to_key(&nt::block_data_key(&another)),
            [
                psio::to_pssz(&nt::BlockDataRow {
                    blockId: another,
                    auxConsensusData: None,
                }),
                vec![0],
            ]
            .concat(),
        ),
        (
            "a key that the key of a block's data begins",
            [true_key.clone(), vec![0]].concat(),
            true_value.clone(),
        ),
    ];
    let mut accepted = Vec::new();
    for (name, key, value) in &rows {
        // (after the file's own row, before the footer; and as the only
        // row of that database)
        for alone in [false, true] {
            let mut file = original.clone();
            if alone {
                file.rows.retain(|row| row.db != OWN);
            }
            let at = file
                .rows
                .iter()
                .position(|row| row.db == FOOTER)
                .expect("the footer");
            file.rows.insert(
                at,
                Row {
                    db: OWN,
                    key: key.clone(),
                    value: value.clone(),
                },
            );
            let dir = tempfile::tempdir().unwrap();
            let (system_context, shared) = open(dir.path(), OpenMode::CreateNew);
            let refused = match load_bytes(&system_context, &file.to_bytes()) {
                Ok(_) => {
                    accepted.push(format!("{name}{}", if alone { " (alone)" } else { "" }));
                    continue;
                }
                Err(refused) => refused,
            };
            assert_eq!(refused.0, not_block_data(key), "{name}");
            assert_empty(dir.path(), system_context, &shared, name);
        }
    }
    assert!(
        accepted.is_empty(),
        "files that were accepted: {accepted:#?}"
    );
}

/// "The block that counts": the ids a row of the node's own database is
/// held to are those of the blocks the block log has once the file's rows
/// of the log are handled, and the log keeps a block it had. So in a
/// directory that has ANOTHER block at a number the file names, the
/// directory's block counts, and the file's row for the data of its own
/// block of that number is refused; the directory is left as it was.
#[test]
fn a_files_block_data_is_refused_where_the_directory_has_another_block_of_that_number() {
    use psibase as nt;
    let Some(corpus) = corpus() else { return };
    record_log();
    let original = SnapshotFile::read(&corpus.join("cluster/c.light.snapshot")).unwrap();
    let own = rows_of(&original, OWN);
    assert_eq!(
        own.len(),
        1,
        "the capture's file has one row of the node's own database"
    );
    let (true_key, true_value) = own[0].clone();
    let true_row: nt::BlockDataRow = psibase::exact_pssz(&true_value).unwrap();
    let (log_key, files_block) = rows_of(&original, BLOCK_LOG)
        .into_iter()
        .map(|(key, value)| (key, psibase::exact_pssz::<psibase::Block>(&value).unwrap()))
        .find(|(_, block)| BlockInfo::new(block.header.clone()).blockId == true_row.blockId)
        .expect("the block of the row is in the file's log");
    let num = files_block.header.blockNum;
    // Another block of that number: the same block before it, another
    // time (a fork of the file's chain at that block).
    let mut forked = files_block.clone();
    forked.header.time = psibase::BlockTime::from_ticks(forked.header.time.ticks() + 1);
    let forked_id = BlockInfo::new(forked.header.clone()).blockId;
    assert_ne!(forked_id, true_row.blockId);

    for directory_has_the_fork in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (system_context, shared) = open(dir.path(), OpenMode::CreateNew);
        if directory_has_the_fork {
            let writer = shared.create_writer();
            let database = psinode_native::db::Database::new(shared.clone(), shared.get_head());
            let session = database.start_write(writer.clone()).unwrap();
            database.put_block(&forked).unwrap();
            let revision = session.write_revision(&forked_id).unwrap();
            shared.set_head(&writer, revision).unwrap();
        }
        let result = load_bytes(&system_context, &original.to_bytes());
        let database = psinode_native::db::Database::new(shared.clone(), shared.get_head());
        let stored = {
            let _session = database.start_read().unwrap();
            database
                .get_block(num)
                .unwrap()
                .map(|block| BlockInfo::new(block.header).blockId)
        };
        let chain = ForkDb::new(system_context).unwrap();
        let data = subjective_rows(&chain, &[]);
        if directory_has_the_fork {
            assert_eq!(
                result.err().map(|refused| refused.0),
                Some(not_block_data(&true_key))
            );
            assert_eq!(
                stored,
                Some(forked_id),
                "the directory's block of number {num} (key {})",
                hex(&log_key)
            );
            assert!(
                data.is_empty(),
                "rows of the node's own database were written: {}",
                data.len()
            );
        } else {
            result.unwrap();
            assert_eq!(stored, Some(true_row.blockId));
            assert!(data.contains(&(true_key.clone(), true_value.clone())));
        }
    }
}

fn does_not_link(num: u32) -> String {
    format!("a header of the snapshot does not link to the block after it: block {num}")
}

/// The blocks a file gives that are neighbours are a chain, up to the
/// block the file's state is the state of: a block between two changes of
/// the producers that is replaced by a made-up one (the right number, the
/// right consensus state, no signature anybody checks) refuses the file
/// (gofractally/psibase#2502).
#[test]
fn a_file_with_a_block_that_does_not_link_to_the_next_is_refused() {
    let Some(corpus) = corpus() else { return };
    record_log();
    let original = SnapshotFile::read(&corpus.join("single/a.snapshot")).unwrap();
    let head = file_head(&original);
    let nums: Vec<u32> = rows_of(&original, BLOCK_LOG)
        .iter()
        .map(|(key, _)| u32::from_be_bytes(key[..].try_into().unwrap()))
        .collect();
    assert!(
        nums.windows(2).all(|pair| pair[1] == pair[0] + 1),
        "the file has every block"
    );
    // a block in the middle that changes nothing, and the last one
    let quiet = |num: u32| {
        let (_, value) = &rows_of(&original, BLOCK_LOG)[(num - nums[0]) as usize];
        psibase::exact_pssz::<psibase::Block>(value)
            .unwrap()
            .header
            .newConsensus
            .is_none()
    };
    let middle = (70..90)
        .find(|&num| (num - 1..=num + 1).all(quiet))
        .expect("a quiet block");
    let last = *nums.last().unwrap();
    assert!(last == head.header.blockNum || last + 1 == head.header.blockNum);
    for num in [middle, last] {
        let mut file = original.clone();
        let row = file
            .rows
            .iter_mut()
            .find(|row| row.db == BLOCK_LOG && row.key == num.to_be_bytes())
            .expect("the block");
        let mut block: psibase::Block = psibase::exact_pssz(&row.value).unwrap();
        block.header.eventMerkleRoot[0] ^= 1;
        row.value = psio::to_pssz(&block);
        let dir = tempfile::tempdir().unwrap();
        let (system_context, shared) = open(dir.path(), OpenMode::CreateNew);
        let refused = match load_bytes(&system_context, &file.to_bytes()) {
            Ok(_) => panic!("block {num} made up: the file was accepted"),
            Err(refused) => refused,
        };
        assert_eq!(refused.0, does_not_link(num), "block {num} made up");
        assert_empty(dir.path(), system_context, &shared, "a made-up block");
    }
}

/// With the stored fixtures alone: a reduced snapshot file has lost rows,
/// so its rows do not hash to its signed checksum.
#[test]
// Waits for the stored fixtures to be captured again by a Rust node whose packages name
// code by its whole hash: the file's block log holds claims of the form before that, so
// the load ends at its reader before the checksum is asked (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "blockLog: pssz: header cuts a known field")]
fn a_file_whose_rows_do_not_match_its_checksum_is_refused() {
    record_log();
    let path =
        psinode_difftest::corpus::stored_fixtures().join("single/a.light.reduced.snapshot.gz");
    let bytes = read_input("fixture", std::fs::File::open(&path).unwrap()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (system_context, shared) = open(dir.path(), OpenMode::CreateNew);
    let refused = load_bytes(&system_context, &bytes).unwrap_err();
    assert_eq!(refused.0, "Snapshot checksum failed");
    assert_empty(dir.path(), system_context, &shared, "reduced fixture");
}

/// The program's load (`load_snapshot_file`): a load that fails leaves
/// nothing of its own in the place it was given.
#[test]
// Waits for the stored fixtures to be captured again by a Rust node whose packages name
// code by its whole hash: the file's block log holds claims of the form before that, so
// the load ends at its reader before the checksum is asked (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "blockLog: pssz: header cuts a known field")]
fn a_failed_load_leaves_the_place_of_the_database_as_it_was_found() {
    use psinode::load_snapshot::load_snapshot_file;
    record_log();
    let path =
        psinode_difftest::corpus::stored_fixtures().join("single/a.light.reduced.snapshot.gz");
    let file = path.to_str().unwrap();
    let scratch = tempfile::tempdir().unwrap();

    // No directory before: none after.
    let absent = scratch.path().join("absent");
    let refused = load_snapshot_file(&absent, file, None, &mut Vec::new()).unwrap_err();
    assert_eq!(refused.0, "Snapshot checksum failed");
    assert!(
        !absent.exists(),
        "the directory the failed load made was left"
    );

    // The same with the artifacts where the program puts them.
    let refused = load_snapshot_file(
        &absent,
        file,
        Some(&absent.join("native-aot-rs")),
        &mut Vec::new(),
    )
    .unwrap_err();
    assert_eq!(refused.0, "Snapshot checksum failed");
    assert!(
        !absent.exists(),
        "the directory the failed load made was left"
    );

    // An empty directory before: there after, and empty.
    let empty = scratch.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    let refused = load_snapshot_file(
        &empty,
        file,
        Some(&empty.join("native-aot-rs")),
        &mut Vec::new(),
    )
    .unwrap_err();
    assert_eq!(refused.0, "Snapshot checksum failed");
    assert!(empty.is_dir());
    let left: Vec<_> = std::fs::read_dir(&empty)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert!(left.is_empty(), "the failed load left {left:?}");

    // A new database before (no head): there after, as a new one.
    let new = scratch.path().join("new");
    drop(open(&new, OpenMode::CreateNew));
    let refused = load_snapshot_file(&new, file, None, &mut Vec::new()).unwrap_err();
    assert_eq!(refused.0, "Snapshot checksum failed");
    let (system_context, shared) = open(&new, OpenMode::Resize);
    assert_empty(
        &new,
        system_context,
        &shared,
        "a new database after a failed load",
    );
}

/// The program's load of a good file makes the directory and the database
/// in it has the file's head.
#[test]
fn a_load_into_a_directory_that_is_not_there_makes_it() {
    use psinode::load_snapshot::load_snapshot_file;
    let Some(corpus) = corpus() else { return };
    record_log();
    let path = corpus.join("single/a.light.snapshot");
    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path().join("made");
    let loaded = load_snapshot_file(&dir, path.to_str().unwrap(), None, &mut Vec::new()).unwrap();
    let (system_context, _shared) = open(&dir, OpenMode::Resize);
    let chain = ForkDb::new(system_context).unwrap();
    assert_eq!(chain.get_head().blockNum, loaded.head.header.blockNum);
}

// ---- the transfer between peers ----

struct Recording {
    /// What `e` (the node that serves) sent.
    from_sender: Vec<Vec<u8>>,
    /// What `g` (the new node) sent.
    from_receiver: Vec<Vec<u8>>,
}

fn recording(corpus: &Path) -> Recording {
    let records = capture::read(&corpus.join("cluster/relay-g-e.p2pcap")).unwrap();
    let frames = |dir: Dir| -> Vec<Vec<u8>> {
        records
            .iter()
            .filter(|r| r.is_frame() && r.dir == dir)
            .map(|r| r.payload.clone())
            .collect()
    };
    Recording {
        from_sender: frames(Dir::ToClient),
        from_receiver: frames(Dir::ToServer),
    }
}

fn is_snapshot_frame(frame: &[u8]) -> bool {
    matches!(
        psinode_net::decode_frame(frame),
        Ok(Frame::Native(
            Message::BlockHeader(_) | Message::SnapshotPart(_) | Message::SnapshotVerify(_)
        ))
    )
}

fn new_node(dir: &Path) -> (Harness, SharedDatabase) {
    let (system_context, shared) = open(dir, OpenMode::CreateNew);
    (Harness::new(ForkDb::new(system_context).unwrap()), shared)
}

/// The Rust node in the place of the capture's node `g`: it gets what `e`
/// sent, loads the snapshot, and ends with `g`'s state.
#[test]
fn the_recorded_transfer_replays_into_the_receiver() {
    let Some(corpus) = corpus() else { return };
    record_log();
    let recording = recording(&corpus);
    let dir = tempfile::tempdir().unwrap();
    let (mut harness, shared) = new_node(dir.path());
    harness.connect(0).unwrap();
    for frame in &recording.from_sender {
        harness.recv_frame(0, frame).unwrap();
    }
    assert!(
        harness.disconnected.is_empty(),
        "the node disconnected its peer: {:?}",
        harness.node.stats.last_peer_error
    );
    let stats = harness.node.snapshot.stats.clone();
    let count = |name: &str| {
        recording
            .from_sender
            .iter()
            .filter(|f| matches!(psinode_net::decode_frame(f), Ok(Frame::Native(m)) if m.name() == name))
            .count() as u64
    };
    assert_eq!(stats.headers_received, count("BlockHeaderMessage"));
    assert_eq!(stats.parts_received, count("SnapshotPartMessage"));
    assert_eq!(stats.snapshots_applied, 1);

    // The head, the irreversible block and the block log start: g's.
    let cpp_dump = SnapshotFile::read(&corpus.join("cluster/node-1.statedump")).unwrap();
    let head = file_head(&cpp_dump);
    let chain = &harness.node.chain;
    assert_eq!(*chain.get_head_state().block_id(), head.blockId);
    assert_eq!(chain.commit_index(), head.header.blockNum);
    assert_eq!(chain.get_log_start(), head.header.blockNum);
    assert_eq!(stats.applied.map(|x| x.id), Some(head.blockId));
    let texts: Vec<String> = logged().into_iter().map(|(_, _, text)| text).collect();
    let producers = format!(
        "Verifying snapshot with producers: {}",
        common::script_producers("CFT", "abc")
    );
    for phrase in ["Receiving snapshot from peer", producers.as_str()] {
        assert!(
            texts.iter().any(|t| t.contains(phrase)),
            "not logged: {phrase}"
        );
    }

    // The state against the dump of g's database: its rows of `service`
    // and of `native`, raw. (They were read from the file g made of its
    // directory while a node that joined by transfer made one; it makes
    // none today, and the capture dumps g's four databases instead:
    // `a_node_that_joined_by_a_peers_snapshot_makes_no_file_…` below.)
    let ours = dump(&shared, dir.path(), &[SERVICE, NATIVE]);
    let native = assert_rows_equal("g's dump", &ours, &cpp_dump, NATIVE);
    let service = assert_rows_equal("g's dump", &ours, &cpp_dump, SERVICE);
    assert!(
        service > 0 && native > 0,
        "g's dump holds {service} rows of `service` and {native} of `native`"
    );

    // The node-local rows a snapshot file is later made from: equal to
    // g's, row for row (snapshot rows, consensus changes, block data, the
    // block log start).
    let cpp_subjective = rows_of(&cpp_dump, DbId::NativeSubjective as u32);
    let table = |rows: &[(Vec<u8>, Vec<u8>)], prefix: &[u8]| -> Vec<(Vec<u8>, Vec<u8>)> {
        rows.iter()
            .filter(|(k, _)| k.starts_with(prefix))
            .cloned()
            .collect()
    };
    let ours_subjective = subjective_rows(chain, &[]);
    let mut compared = 0;
    for prefix in [
        psio::to_key(&psibase::snapshot_prefix()),
        psio::to_key(&psibase::consensus_change_prefix()),
        psio::to_key(&psibase::block_data_prefix()),
        psio::to_key(&psibase::log_truncate_key()),
    ] {
        let (a, b) = (
            table(&ours_subjective, &prefix),
            table(&cpp_subjective, &prefix),
        );
        assert!(!b.is_empty(), "g has no rows with prefix {}", hex(&prefix));
        assert!(
            a == b,
            "node-local rows with prefix {} differ: {} against {}",
            hex(&prefix),
            a.len(),
            b.len()
        );
        compared += a.len();
    }

    // The block log and the proofs: g's own rows of them, raw.
    let logs = dump(&shared, dir.path(), &[BLOCK_LOG, BLOCK_PROOF]);
    let headers = assert_rows_equal("g's dump", &logs, &cpp_dump, BLOCK_LOG);
    let proofs = assert_rows_equal("g's dump", &logs, &cpp_dump, BLOCK_PROOF);
    assert!(headers > 0, "g's dump holds no row of the block log");

    // What the node sent back, by type, against what g sent.
    let by_type = |frames: &mut dyn Iterator<Item = &Vec<u8>>| {
        let mut counts = std::collections::BTreeMap::new();
        for frame in frames {
            if let Ok(Frame::Native(message)) = psinode_net::decode_frame(frame) {
                *counts.entry(message.name().to_string()).or_insert(0usize) += 1;
            }
        }
        counts
    };
    let cpp_sent = by_type(&mut recording.from_receiver.iter());
    let mut rust_sent = by_type(&mut harness.sent.iter().map(|(_, frame)| frame));
    *rust_sent.entry("InitMessage".to_string()).or_default() += 1;
    assert_eq!(rust_sent, cpp_sent, "the frames sent differ by type");
    eprintln!(
        "snapshot {} {} applied: {} headers, {} parts, {} rows; {service} service and {native} native rows equal to g's; {compared} node-local rows, {headers} block log rows and {proofs} proofs equal; sent {rust_sent:?}",
        head.header.blockNum,
        hex(&head.blockId[..]),
        stats.headers_received,
        stats.parts_received,
        stats.rows_received,
    );

    // After a restart the node is where the snapshot put it.
    drop(harness);
    drop(shared);
    let (system_context, _shared) = open(dir.path(), OpenMode::ReadWrite);
    let chain = ForkDb::new(system_context).unwrap();
    assert_eq!(*chain.get_head_state().block_id(), head.blockId);
    assert_eq!(chain.commit_index(), head.header.blockNum);
    assert_eq!(chain.get_log_start(), head.header.blockNum);
    assert_eq!(chain.get_last_snapshot_id().unwrap(), head.blockId);
}

/// A NODE THAT JOINED BY A PEER'S SNAPSHOT MAKES NO FILE, AND NAMES THE
/// CHUNK IT LACKS (gofractally/psibase#3522). A transfer between peers
/// carries no row of the write-only database yet, so the capture's node
/// `g` has every small row of the file store and none of the bytes of
/// its replicated chunks. Held here, on the capture:
///
/// * the capture's chain keeps files in that tier at all: the file of
///   `c`, a node that followed the chain, names at least one such chunk
///   and holds the bytes of each;
/// * the Rust node in g's place, after the recorded transfer, names such
///   chunks in its state and has no row of the write-only database;
/// * the writer, called on that node's database, makes no file, writes
///   nothing, and names the first chunk the state names;
/// * the capture's own `g` was told the same line and no other when
///   `capture_chain.py` ran the program on its directory
///   (`cluster/g.create-snapshot.refused.txt`).
///
/// THIS TEST GOES RED BY DESIGN on the day a transfer carries those
/// bytes: the receiver then has them and the writer makes a file. From
/// that day this test is taken out, the capture makes
/// `cluster/g.light.snapshot` again, and that file goes back into the
/// lists of the two tests that load a file of the capture
/// (`snapshot_files_with_their_replicated_chunks_load_into_an_empty_database`
/// above, and `a_snapshot_file_loaded_and_made_again_is_the_same_file`
/// in `create_snapshot.rs`).
#[test]
fn a_node_that_joined_by_a_peers_snapshot_makes_no_file_and_names_the_chunk_it_lacks() {
    use psibase::files_format::Cid;
    use psinode::create_snapshot::{create_snapshot, Options};
    let Some(corpus) = corpus() else { return };
    record_log();
    let c_file = SnapshotFile::read(&corpus.join("cluster/c.light.snapshot")).unwrap();
    let (named_by_c, held_by_c) = (
        replicated_chunks(&c_file).len(),
        rows_of(&c_file, WRITE_ONLY).len(),
    );
    assert!(
        named_by_c >= 1 && held_by_c == named_by_c,
        "the file of c names {named_by_c} chunks in the replicated tier and holds {held_by_c} rows of the \
         write-only database: this capture shows nothing of a node without those bytes"
    );

    let recording = recording(&corpus);
    let dir = tempfile::tempdir().unwrap();
    let (mut harness, shared) = new_node(dir.path());
    harness.connect(0).unwrap();
    for frame in &recording.from_sender {
        harness.recv_frame(0, frame).unwrap();
    }
    assert_eq!(harness.node.snapshot.stats.snapshots_applied, 1);
    let state = dump(&shared, dir.path(), &[SERVICE, WRITE_ONLY]);
    let named = replicated_chunks(&state);
    assert!(
        !named.is_empty(),
        "the state the transfer gave names no chunk in the replicated tier"
    );
    let held = rows_of(&state, WRITE_ONLY).len();
    assert_eq!(
        held, 0,
        "THE TRANSFER GAVE {held} ROWS OF THE WRITE-ONLY DATABASE: a transfer carries the replicated bytes \
         now. Take this test out and put g's file back (the text above it says where)"
    );
    drop(harness);

    let words = format!(
        "the state names chunk {} in the file store's replicated tier and this node does not have its bytes",
        Cid::raw(named[0].hash)
    );
    let mut written = Vec::new();
    let refused = match create_snapshot(&shared, Options::default(), &mut written) {
        Ok(made) => panic!(
            "a file was made of a node without the bytes its state names: {} bytes, {:?} rows",
            made.bytes, made.rows
        ),
        Err(failed) => failed.0,
    };
    assert_eq!(refused, words);
    assert!(
        written.is_empty(),
        "{} bytes were written before the refusal",
        written.len()
    );
    // What the program said of g's own directory when the capture was
    // made: that line, and nothing else.
    let said =
        std::fs::read_to_string(corpus.join("cluster/g.create-snapshot.refused.txt")).unwrap();
    assert_eq!(said, format!("{words}\n"));
    eprintln!("g makes no file: {words}");
}

// ---- headers nobody asked for (gofractally/psibase#2503) ----

/// A node loaded from the capture's file, with one peer in `Ready`.
fn ready_node(corpus: &Path, dir: &Path) -> (Harness, SharedDatabase) {
    let (system_context, shared) = open(dir, OpenMode::CreateNew);
    let bytes = SnapshotFile::read(&corpus.join("cluster/c.light.snapshot"))
        .unwrap()
        .to_bytes();
    load_bytes(&system_context, &bytes).unwrap();
    let mut harness = Harness::new(ForkDb::new(system_context).unwrap());
    harness.connect(0).unwrap();
    let head = harness.node.chain.get_head_state().info.clone();
    let hello = psinode_net::HelloRequest {
        xid: psinode_net::ExtendedBlockId {
            _id: head.blockId,
            _num: head.header.blockNum,
        },
        committed: true,
    };
    harness.recv(0, Message::Hello(hello)).unwrap();
    assert!(
        matches!(
            harness.node.peers[0].state,
            psinode::blocknet::ConnectionState::Ready { .. }
        ),
        "the peer is not in Ready"
    );
    (harness, shared)
}

fn header_message_of(
    block: psibase::Block,
    signature: Vec<u8>,
    aux: Option<Vec<u8>>,
) -> (Message, Checksum256) {
    let id = BlockInfo::new(block.header.clone()).blockId;
    let signed = psibase::SignedBlock {
        block,
        signature,
        auxConsensusData: aux,
    };
    (
        Message::BlockHeader(psinode_net::BlockHeaderMessage {
            block: psio::pssz::Nested::unchecked(psio::to_pssz(&signed)),
        }),
        id,
    )
}

fn header_message(header: psibase::BlockHeader, aux: Option<Vec<u8>>) -> (Message, Checksum256) {
    header_message_of(psibase::Block::header_only(header), Vec::new(), aux)
}

/// What a peer that sends headers nobody asked for can make a node hold:
/// headers of rising numbers, each building on the one before, each with
/// the consensus state a header of the chain has, to a node whose
/// connection is in `Ready`.
///
/// * `plain`: 10,000 of them, each with 1 MiB of consensus data, then
///   silence;
/// * `pending`: the first announces a change of the producers (nothing
///   can verify it before its end), then the same;
/// * `signatures`: each with a signature of 1 MiB (a signature is held);
/// * headers whose block is more than its header: a section of a body, a
///   hash of proofs that is not zero, a proofs section that is there and
///   empty.
///
/// Each ends with the peer dropped; nothing of the headers is in the
/// node's own database, its block log or its block proofs; data that is
/// not verified is not held at all; and what the validator holds, in
/// memory and on its own revision, never passes what a transfer may hold
/// between two verified changes.
#[test]
fn headers_nobody_asked_for_are_bounded_and_leave_nothing() {
    use psinode_native::fork_db::{
        HEADERS_OVER_BUDGET, HEADER_CARRIES_BODY, MAX_UNVERIFIED_HEADER_BYTES,
    };
    use std::time::Duration;
    let Some(corpus) = corpus() else { return };
    record_log();
    let _clock = psinode::clock::mock::install(Duration::from_secs(1_800_000_000), 1);
    for case in [
        "plain",
        "pending",
        "signatures",
        "a section of a body",
        "a hash of proofs",
        "an empty proofs section",
    ] {
        let started = std::time::Instant::now();
        let dir = tempfile::tempdir().unwrap();
        let (mut harness, shared) = ready_node(&corpus, dir.path());
        let before_own = subjective_rows(&harness.node.chain, &[]);
        let before_logs = dump(&shared, dir.path(), &[BLOCK_LOG, BLOCK_PROOF]).to_bytes();
        let validator = harness.node.chain.light_validate().unwrap();
        let current = validator.state.clone();
        let head = harness.node.chain.get_head_state().info.clone();
        let mut state_hash = validator.state_hash;
        drop(validator);
        let mut previous = [7u8; 32];
        let first = head.header.blockNum + 1000;
        let count: u32 = 10_000;
        let (mut sent, mut most_held, mut most_counted) = (0u32, 0usize, 0u64);
        for i in 0..count {
            let mut header = head.header.clone();
            header.blockNum = first + i;
            header.previous = previous.into();
            header.newConsensus = None;
            header.authCode = None;
            if case == "pending" && i == 0 {
                let mut joint = current.clone();
                joint.next = Some(psibase::PendingConsensus {
                    consensus: current.current.clone(),
                    blockNum: header.blockNum,
                });
                state_hash = psibase::sha256(&psio::to_pssz(&joint));
                header.newConsensus = Some(current.current.clone());
            }
            header.consensusState = state_hash;
            let mut block = psibase::Block::header_only(header);
            let (mut signature, mut aux) = (Vec::new(), None);
            match case {
                "plain" | "pending" => aux = Some(vec![0x5a; 1 << 20]),
                "signatures" => signature = vec![0x5a; 1 << 20],
                "a section of a body" => block.subjectiveData = vec![vec![vec![1, 2, 3]]],
                "a hash of proofs" => block.proofHash = [1; 32].into(),
                _ => block.proofs = Some(Vec::new()),
            }
            let (message, id) = header_message_of(block, signature, aux);
            previous = id.into();
            harness.recv(0, message).unwrap();
            sent += 1;
            if !harness.disconnected.is_empty() {
                break;
            }
            assert!(
                matches!(
                    harness.node.peers[0].state,
                    psinode::blocknet::ConnectionState::ReceiveFastForward
                ),
                "{case}: header {i} did not leave the node receiving"
            );
            let validator = &harness.node.snapshot.validators[&0];
            let held = validator.records.held_bytes() + validator.pending_blocks.len() * 36;
            most_held = most_held.max(held);
            most_counted = most_counted.max(validator.bytes_since_verified);
            // what is held in memory is of the headers counted, and no
            // more than they are (the header, and its id)
            assert!(
                held as u64 <= validator.bytes_since_verified + 36 * (u64::from(i) + 1),
                "{case}: header {i}: {held} bytes held"
            );
            if case == "pending" {
                assert_eq!(validator.pending_blocks.len() as u32, i + 1, "{case}");
            } else {
                assert_eq!(held, 0, "{case}: header {i}");
            }
            assert!(
                validator.records.own_rows.is_empty(),
                "{case}: a row of the node's own database is held for header {i}"
            );
        }
        assert!(
            most_counted <= MAX_UNVERIFIED_HEADER_BYTES,
            "{case}: {most_counted}"
        );
        let expected = match case {
            "plain" | "pending" => {
                // (10,000 headers of some 200 bytes: the megabyte of data
                // each came with is not held and not counted)
                assert_eq!(
                    sent, count,
                    "{case}: {:?}",
                    harness.node.stats.last_peer_error
                );
                assert!(
                    most_counted < 4 << 20,
                    "{case}: {most_counted} bytes counted"
                );
                assert!(most_held < 4 << 20, "{case}: {most_held} bytes held");
                // the time runs from the last header
                psinode::clock::mock::advance(Duration::from_secs(29));
                assert!(harness.node.next_deadline().is_some());
                harness.node.on_deadline().unwrap();
                harness.drain().unwrap();
                assert!(
                    harness.disconnected.is_empty(),
                    "{case}: dropped after 29 s"
                );
                psinode::clock::mock::advance(Duration::from_secs(1));
                assert!(harness
                    .node
                    .next_deadline()
                    .is_some_and(|at| at <= psinode::clock::now()));
                harness.node.on_deadline().unwrap();
                harness.drain().unwrap();
                psinode::snapshot::TRANSFER_STOPPED
            }
            "signatures" => {
                assert!(
                    (31..=33).contains(&sent),
                    "{case}: dropped at header {sent}"
                );
                HEADERS_OVER_BUDGET
            }
            _ => {
                assert_eq!(sent, 1, "{case}");
                HEADER_CARRIES_BODY
            }
        };
        assert_eq!(
            harness.disconnected,
            vec![0],
            "{case}: the peer was not dropped after {sent} headers"
        );
        assert_eq!(
            harness.node.stats.last_peer_error.as_deref(),
            Some(expected),
            "{case}"
        );
        assert!(
            harness.node.snapshot.validators.is_empty()
                && harness.node.snapshot.receiving_since.is_empty(),
            "{case}"
        );
        assert_eq!(
            subjective_rows(&harness.node.chain, &[]),
            before_own,
            "{case}: the node's own database changed"
        );
        assert!(
            dump(&shared, dir.path(), &[BLOCK_LOG, BLOCK_PROOF]).to_bytes() == before_logs,
            "{case}: the block log or the proofs changed"
        );
        assert_eq!(
            harness.node.chain.get_head_state().info.blockId,
            head.blockId,
            "{case}"
        );
        eprintln!(
            "{case}: dropped after {sent} headers ({expected}); most held in memory {most_held} bytes, most counted {most_counted} bytes; {:.1} s",
            started.elapsed().as_secs_f64()
        );
    }
}

/// A true transfer whose sender pauses for less than the limit between
/// any two messages completes, and the time is not running once the
/// snapshot is applied. Another peer that sent a header nobody asked for
/// and then nothing does not stand in its way: the states are each
/// connection's own, and that peer is dropped when its time is over.
#[test]
fn a_true_transfer_with_pauses_under_the_limit_completes() {
    use std::time::Duration;
    let Some(corpus) = corpus() else { return };
    record_log();
    let _clock = psinode::clock::mock::install(Duration::from_secs(1_800_000_000), 1);
    let recording = recording(&corpus);
    let dir = tempfile::tempdir().unwrap();
    let (mut harness, _shared) = new_node(dir.path());
    harness.connect(0).unwrap();
    harness.connect(7).unwrap();
    {
        let validator = harness.node.chain.light_validate().unwrap();
        let mut header = harness.node.chain.get_head_state().info.header.clone();
        header.blockNum += 1000;
        header.previous = [7; 32].into();
        header.consensusState = validator.state_hash;
        // (a header a node takes has a root; which one is not asked here)
        header.deploymentRoot = Some(psibase::deployments::empty());
        harness.recv(7, header_message(header, None).0).unwrap();
        assert!(
            harness.disconnected.is_empty(),
            "{:?}",
            harness.node.stats.last_peer_error
        );
        assert!(harness.node.snapshot.validators.contains_key(&7));
    }
    let mut timed = 0;
    for frame in &recording.from_sender {
        // (the pause is before a header, a part or the verify message:
        // nothing else of the peer is counted)
        if !harness.node.snapshot.receiving_since.is_empty() && is_snapshot_frame(frame) {
            timed += 1;
            psinode::clock::mock::advance(Duration::from_secs(29));
            harness.node.receive_idle_on_deadline_for_test();
            harness.drain().unwrap();
        }
        harness.recv_frame(0, frame).unwrap();
    }
    assert_eq!(
        harness.disconnected,
        vec![7],
        "{:?}",
        harness.node.stats.last_peer_error
    );
    assert_eq!(
        harness.node.stats.last_peer_error.as_deref(),
        Some(psinode::snapshot::TRANSFER_STOPPED)
    );
    assert_eq!(harness.node.snapshot.stats.snapshots_applied, 1);
    assert!(timed > 10, "the time ran before {timed} messages only");
    assert!(
        harness.node.snapshot.receiving_since.is_empty(),
        "the time runs after the snapshot was applied"
    );
    assert_eq!(harness.node.receive_idle_deadline(), None);
}

/// The Rust node in the place of the capture's node `e`: loaded from the
/// snapshot file `e` was loaded from, it gets what `g` sent, and what it
/// sends is what `e` sent: every header, every part and the verify
/// message, byte for byte.
#[test]
fn the_sender_sends_the_frames_the_cpp_sender_sent() {
    let Some(corpus) = corpus() else { return };
    record_log();
    let recording = recording(&corpus);
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    let path = corpus.join("cluster/c.light.snapshot");
    let bytes = read_input("c.light.snapshot", std::fs::File::open(&path).unwrap()).unwrap();
    load_bytes(&system_context, &bytes).unwrap();
    let mut harness = Harness::new(ForkDb::new(system_context).unwrap());
    harness.connect(0).unwrap();
    for frame in &recording.from_receiver {
        harness.recv_frame(0, frame).unwrap();
    }
    assert!(
        harness.disconnected.is_empty(),
        "{:?}",
        harness.node.stats.last_peer_error
    );
    let ours: Vec<&Vec<u8>> = harness
        .sent
        .iter()
        .map(|(_, frame)| frame)
        .filter(|frame| is_snapshot_frame(frame))
        .collect();
    let theirs: Vec<&Vec<u8>> = recording
        .from_sender
        .iter()
        .filter(|f| is_snapshot_frame(f))
        .collect();
    assert_eq!(ours.len(), theirs.len(), "number of snapshot frames");
    let mut bytes = 0;
    for (i, (a, b)) in ours.iter().zip(&theirs).enumerate() {
        assert!(
            a == b,
            "frame {i} differs: {} against {}",
            psinode_net::message_to_string(a),
            psinode_net::message_to_string(b)
        );
        bytes += a.len();
    }
    let stats = &harness.node.snapshot.stats;
    assert_eq!(stats.snapshots_sent, 1);
    assert!(matches!(
        harness.node.peers[0].state,
        psinode::blocknet::ConnectionState::Ready { .. }
    ));
    eprintln!(
        "{} frames ({} headers, {} parts, 1 verify), {bytes} bytes: byte-identical to the C++ sender's",
        ours.len(),
        stats.headers_sent,
        stats.parts_sent
    );
}

/// A Rust node that got its state from a snapshot serves it to another
/// Rust node (the propagation the C++ test `test_snapshot.py` ends with:
/// "nodes can sync with a node that loaded a snapshot").
#[test]
fn a_node_that_received_a_snapshot_serves_it() {
    let Some(corpus) = corpus() else { return };
    record_log();
    let recording = recording(&corpus);
    let dir_a = tempfile::tempdir().unwrap();
    let (mut a, shared_a) = new_node(dir_a.path());
    a.connect(0).unwrap();
    for frame in &recording.from_sender {
        a.recv_frame(0, frame).unwrap();
    }
    assert_eq!(a.node.snapshot.stats.snapshots_applied, 1);

    // b: a new node; peer 7 of a, whose peer 3 is a.
    let dir_b = tempfile::tempdir().unwrap();
    let (mut b, shared_b) = new_node(dir_b.path());
    let (mut a_seen, mut b_seen) = (a.sent.len(), b.sent.len());
    a.connect(7).unwrap();
    b.connect(3).unwrap();
    for _ in 0..1000 {
        let to_b: Vec<Vec<u8>> = a.sent[a_seen..]
            .iter()
            .filter(|(p, _)| *p == 7)
            .map(|(_, f)| f.clone())
            .collect();
        a_seen = a.sent.len();
        let to_a: Vec<Vec<u8>> = b.sent[b_seen..]
            .iter()
            .filter(|(p, _)| *p == 3)
            .map(|(_, f)| f.clone())
            .collect();
        b_seen = b.sent.len();
        if to_a.is_empty() && to_b.is_empty() {
            break;
        }
        for frame in to_b {
            b.recv_frame(3, &frame).unwrap();
        }
        for frame in to_a {
            a.recv_frame(7, &frame).unwrap();
        }
    }
    assert!(a.disconnected.is_empty() && b.disconnected.is_empty());
    assert_eq!(b.node.snapshot.stats.snapshots_applied, 1);
    assert_eq!(
        b.node.chain.get_head_state().block_id(),
        a.node.chain.get_head_state().block_id()
    );
    let (state_a, state_b) = (
        dump(
            &shared_a,
            dir_a.path(),
            &[SERVICE, NATIVE, BLOCK_LOG, BLOCK_PROOF],
        ),
        dump(
            &shared_b,
            dir_b.path(),
            &[SERVICE, NATIVE, BLOCK_LOG, BLOCK_PROOF],
        ),
    );
    assert!(state_a == state_b, "the states differ");
    assert!(subjective_rows(&a.node.chain, &[]) == subjective_rows(&b.node.chain, &[]));
    eprintln!(
        "served {} headers and {} parts; {} rows equal",
        a.node.snapshot.stats.headers_sent,
        a.node.snapshot.stats.parts_sent,
        state_a.rows.len()
    );
}

fn own_code_row() -> (Vec<u8>, Vec<u8>) {
    let service = psibase::AccountNumber::new(0x1234_5678);
    let row = psibase::CodeRow {
        codeNum: service,
        flags: psibase::CodeRow::IS_PRIVILEGED,
        codeHash: psibase::sha256(b"code"),
        vmType: 0,
        vmVersion: 0,
    };
    (
        psio::to_key(&psibase::code_key(service)),
        psio::to_pssz(&row),
    )
}

fn own_code_by_hash_row() -> (Vec<u8>, Vec<u8>) {
    let hash = psibase::sha256(b"code");
    let row = psibase::CodeByHashRow {
        codeHash: hash,
        vmType: 0,
        vmVersion: 0,
        inflatedSize: 0,
        code: b"code".to_vec(),
    };
    (
        psio::to_key(&psibase::code_by_hash_key(&hash, 0, 0)),
        psio::to_pssz(&row),
    )
}

fn own_run_row() -> (Vec<u8>, Vec<u8>) {
    (psio::to_key(&psibase::run_key(1)), vec![1, 2, 3, 4])
}

fn own_block_data_row() -> (Vec<u8>, Vec<u8>) {
    let id = [7u8; 32];
    let row = psibase::BlockDataRow {
        blockId: id.into(),
        auxConsensusData: Some(vec![1, 2, 3]),
    };
    (
        psio::to_key(&psibase::block_data_key(&id.into())),
        psio::to_pssz(&row),
    )
}

/// Puts a made-up header after the first header (above block 2) that
/// announces a change of the producers: the next number, the consensus
/// state a header there has, a `previous` that is no block's. Returns
/// the number of the header it follows.
fn made_up_header(messages: &mut Vec<Message>) -> u32 {
    for at in 0..messages.len() {
        let Message::BlockHeader(given) = &messages[at] else {
            continue;
        };
        let block: psibase::SignedBlock = given.block.decode().unwrap();
        let header = &block.block.header;
        if header.blockNum <= 2 || header.newConsensus.is_none() {
            continue;
        }
        let num = header.blockNum;
        let mut made_up = header.clone();
        made_up.blockNum = num + 1;
        made_up.previous = [9; 32].into();
        made_up.newConsensus = None;
        made_up.authCode = None;
        let signed = psibase::SignedBlock {
            block: psibase::Block::header_only(made_up),
            signature: Vec::new(),
            auxConsensusData: None,
        };
        let message = Message::BlockHeader(psinode_net::BlockHeaderMessage {
            block: psio::pssz::Nested::unchecked(psio::to_pssz(&signed)),
        });
        messages.insert(at + 1, message);
        return num;
    }
    panic!("no header that announces a change");
}

/// A part of the node's own database with one row, after the first part
/// of the transfer.
fn own_part(messages: &mut Vec<Message>, (key, value): (Vec<u8>, Vec<u8>)) {
    let at = messages
        .iter()
        .position(|m| matches!(m, Message::SnapshotPart(_)))
        .unwrap();
    let Message::SnapshotPart(first) = &messages[at] else {
        unreachable!()
    };
    let part = psinode_net::SnapshotPartMessage {
        blockId: first.blockId,
        db: OWN,
        lowKey: Vec::new(),
        highKey: Vec::new(),
        rows: vec![psinode_net::SnapshotItem { key, value }],
    };
    messages.insert(at + 1, Message::SnapshotPart(part));
}

/// What a relay could do to the transfer, and what the node says. In
/// every case the peer is disconnected and the node's chain is untouched.
#[test]
fn a_changed_transfer_is_refused() {
    let Some(corpus) = corpus() else { return };
    record_log();
    let recording = recording(&corpus);
    type Change = fn(&mut Vec<Message>);
    let cases: Vec<(&str, Change, &str)> = vec![
        (
            "one bit of a row of a part",
            |messages| {
                for m in messages.iter_mut() {
                    if let Message::SnapshotPart(p) = m {
                        if p.rows.len() > 3 {
                            let at = p.rows[2].value.len() - 1;
                            p.rows[2].value[at] ^= 1;
                            return;
                        }
                    }
                }
            },
            "State checksum does not match",
        ),
        (
            "a row removed from a part",
            |messages| {
                for m in messages.iter_mut() {
                    if let Message::SnapshotPart(p) = m {
                        if p.rows.len() > 3 {
                            p.rows.remove(1);
                            return;
                        }
                    }
                }
            },
            "State checksum does not match",
        ),
        (
            "a part withheld",
            |messages| {
                let at = messages
                    .iter()
                    .position(|m| matches!(m, Message::SnapshotPart(_)))
                    .unwrap();
                messages.remove(at + 1);
            },
            "Incomplete snapshot",
        ),
        (
            "a part sent twice",
            |messages| {
                let at = messages
                    .iter()
                    .position(|m| matches!(m, Message::SnapshotPart(_)))
                    .unwrap();
                let copy = messages[at].clone();
                messages.insert(at + 1, copy);
            },
            "Snapshot parts overlap",
        ),
        (
            "a part of another database",
            |messages| {
                for m in messages.iter_mut() {
                    if let Message::SnapshotPart(p) = m {
                        p.db = DbId::BlockLog as u32;
                        return;
                    }
                }
            },
            "Wrong database in snapshot",
        ),
        (
            "a part of another snapshot",
            |messages| {
                let at = messages
                    .iter()
                    .position(|m| matches!(m, Message::SnapshotPart(_)))
                    .unwrap();
                if let Message::SnapshotPart(p) = &mut messages[at + 2] {
                    p.blockId[31] ^= 1;
                }
            },
            "Unexpected snapshot blockId",
        ),
        (
            "one bit of a signature of the snapshot",
            |messages| {
                for m in messages.iter_mut() {
                    if let Message::SnapshotVerify(v) = m {
                        v.signatures[0].rawData[5] ^= 1;
                    }
                }
            },
            "signature invalid",
        ),
        (
            "the signatures removed",
            |messages| {
                for m in messages.iter_mut() {
                    if let Message::SnapshotVerify(v) = m {
                        v.signatures.clear();
                    }
                }
            },
            "Not enough signatures on snapshot",
        ),
        (
            "a signature by an account that is not a producer",
            |messages| {
                for m in messages.iter_mut() {
                    if let Message::SnapshotVerify(v) = m {
                        v.signatures[0].account = "mallory".parse().unwrap();
                    }
                }
            },
            "Not a producer mallory",
        ),
        (
            "another checksum under the signatures",
            |messages| {
                for m in messages.iter_mut() {
                    if let Message::SnapshotVerify(v) = m {
                        v.hash.serviceRoot[0] ^= 1;
                    }
                }
            },
            "signature invalid",
        ),
        (
            "the header that announces the first producers withheld",
            |messages| {
                let at = messages
                    .iter()
                    .position(|m| matches!(m, Message::BlockHeader(_)))
                    .unwrap();
                messages.remove(at);
            },
            // The next header changes the verify services again, and its
            // code is the difference to the services of the header that is
            // missing (`BlockAuthState::next`).
            "code must be provided when changing auth services",
        ),
        (
            "the header that announces the last producers withheld",
            |messages| {
                let at = messages
                    .iter()
                    .rposition(|m| match m {
                        Message::BlockHeader(h) => {
                            h.block.decode().is_ok_and(|b: psibase::SignedBlock| {
                                b.block.header.newConsensus.is_some()
                            })
                        }
                        _ => false,
                    })
                    .unwrap();
                messages.remove(at);
            },
            "consensus state does not match",
        ),
        (
            "every header withheld",
            |messages| messages.retain(|m| !matches!(m, Message::BlockHeader(_))),
            "Not a producer",
        ),
        (
            "one bit of a commit of the proof in the header that ends the change from BFT",
            |messages| {
                for m in messages.iter_mut() {
                    if let Message::BlockHeader(h) = m {
                        let mut block: psibase::SignedBlock = h.block.decode().unwrap();
                        if let Some(aux) = &block.auxConsensusData {
                            let mut confirm: psinode_net::BlockConfirm =
                                psio::from_pssz(aux).unwrap();
                            confirm.commits[0].signature[7] ^= 1;
                            block.auxConsensusData = Some(psio::to_pssz(&confirm));
                            h.block = psio::pssz::Nested::unchecked(psio::to_pssz(&block));
                            return;
                        }
                    }
                }
                panic!("no header with a proof");
            },
            "signature invalid",
        ),
    ];
    let mut cases: Vec<(&str, Change, String)> = cases
        .into_iter()
        .map(|(name, change, reason)| (name, change, reason.to_string()))
        .collect();
    // A part of the node's own database (65): nothing signed covers it,
    // and no part of it is a part of a snapshot. Said with the words of
    // the loader of a snapshot file (gofractally/psibase#2284).
    let own_rows: [(&str, Change, fn() -> (Vec<u8>, Vec<u8>)); 4] = [
        ("a part of the node's own database with a CodeRow", |m| own_part(m, own_code_row()), own_code_row),
        ("a part of the node's own database with a CodeByHashRow", |m| own_part(m, own_code_by_hash_row()), own_code_by_hash_row),
        ("a part of the node's own database with a RunRow", |m| own_part(m, own_run_row()), own_run_row),
        (
            "a part of the node's own database with the data of a block that is not one of the snapshot's",
            |m| own_part(m, own_block_data_row()),
            own_block_data_row,
        ),
    ];
    for (name, change, row) in own_rows {
        cases.push((name, change, not_block_data(&row().0)));
    }
    // Headers that are neighbours are a chain (gofractally/psibase#2502):
    // a made-up header after the one that announces a change, with the
    // consensus state a header there has.
    {
        let mut messages: Vec<Message> = recording
            .from_sender
            .iter()
            .filter_map(|frame| match psinode_net::decode_frame(frame) {
                Ok(Frame::Native(message)) => Some(message),
                _ => None,
            })
            .collect();
        let after = made_up_header(&mut messages);
        cases.push((
            "a made-up header after one that was given",
            |m| {
                let _ = made_up_header(m);
            },
            does_not_link(after),
        ));
    }
    for (name, change, reason) in cases {
        let reason = reason.as_str();
        let mut messages: Vec<Message> = recording
            .from_sender
            .iter()
            .filter_map(|frame| match psinode_net::decode_frame(frame) {
                Ok(Frame::Native(message)) => Some(message),
                _ => None,
            })
            .collect();
        let before = messages.clone();
        change(&mut messages);
        assert!(messages != before, "{name}: nothing changed");
        let dir = tempfile::tempdir().unwrap();
        let (mut harness, shared) = new_node(dir.path());
        harness.connect(0).unwrap();
        for message in messages {
            harness.recv(0, message).unwrap();
        }
        assert_eq!(
            harness.disconnected,
            vec![0],
            "{name}: the peer was not disconnected"
        );
        let error = harness
            .node
            .stats
            .last_peer_error
            .clone()
            .unwrap_or_default();
        assert!(error.contains(reason), "{name}: the reason was: {error}");
        assert_eq!(harness.node.snapshot.stats.snapshots_applied, 0, "{name}");
        let chain = &harness.node.chain;
        assert_eq!(chain.get_head().blockNum, 1, "{name}: the head moved");
        assert_eq!(chain.commit_index(), 1, "{name}");
        assert_eq!(chain.get_log_start(), 0, "{name}");
        assert!(
            harness.node.snapshot.loaders.is_empty() && harness.node.snapshot.validators.is_empty()
        );
        // The store's head is still the empty state; nothing of the
        // snapshot is in it, also after a restart.
        let state = dump(&shared, dir.path(), &[SERVICE, NATIVE]);
        assert!(
            state.rows.is_empty(),
            "{name}: {} rows reached the head state",
            state.rows.len()
        );
        drop(harness);
        drop(shared);
        let (system_context, _shared) = open(dir.path(), OpenMode::ReadWrite);
        let chain = ForkDb::new(system_context).unwrap();
        assert_eq!(chain.get_head().blockNum, 1, "{name}: after a restart");
        assert_eq!(
            chain.get_last_snapshot_id().unwrap(),
            Checksum256::default(),
            "{name}"
        );
        // Nothing of the transfer is in the node's own database: no data
        // of a block that came with it, no change of the producers.
        let own = subjective_rows(&chain, &[]);
        assert!(
            own.is_empty(),
            "{name}: {} rows were left in the node's own database: {:?}",
            own.len(),
            own.iter().map(|(k, _)| hex(k)).collect::<Vec<_>>()
        );
        eprintln!("{name}: refused: {error}");
    }
}

/// One bit of the block signature of each header in turn. The light
/// validator checks a header's signature only where the C++ does: on the
/// header that ends a consensus change under CFT with producers
/// (`cft::light_verify`). The other headers are taken as they come (what
/// they announce is committed to by the `consensusState` of the header
/// that ends the change); a changed signature there is stored in the block
/// log. See NOTES.md, "In the C++".
///
/// What holds the headers themselves, without a signature: headers that
/// are neighbours are a chain, to the block the validator starts from and
/// to the snapshot's block (gofractally/psibase#2502;
/// `a_changed_transfer_is_refused`, "a made-up header after one that was
/// given"). A signature is no part of a header's id, so the changes this
/// test makes break no link. Still open: a header with no neighbour among
/// those given (SNAPSHOT-AND-BLOCKLOG.md, the table of what binds each
/// header).
#[test]
fn which_header_signatures_the_light_validator_checks() {
    let Some(corpus) = corpus() else { return };
    record_log();
    let recording = recording(&corpus);
    let original: Vec<Message> = recording
        .from_sender
        .iter()
        .filter_map(|frame| match psinode_net::decode_frame(frame) {
            Ok(Frame::Native(message)) => Some(message),
            _ => None,
        })
        .collect();
    let mut refused = Vec::new();
    let mut accepted = Vec::new();
    for (index, message) in original.iter().enumerate() {
        let Message::BlockHeader(header) = message else {
            continue;
        };
        let mut block: psibase::SignedBlock = header.block.decode().unwrap();
        if block.signature.is_empty() {
            continue;
        }
        block.signature[3] ^= 1;
        let mut messages = original.clone();
        messages[index] = Message::BlockHeader(psinode_net::BlockHeaderMessage {
            block: psio::pssz::Nested::unchecked(psio::to_pssz(&block)),
        });
        let dir = tempfile::tempdir().unwrap();
        let (mut harness, _shared) = new_node(dir.path());
        harness.connect(0).unwrap();
        for message in messages {
            harness.recv(0, message).unwrap();
        }
        let num = block.block.header.blockNum;
        if harness.disconnected.is_empty() {
            assert_eq!(harness.node.snapshot.stats.snapshots_applied, 1);
            accepted.push(num);
        } else {
            let error = harness
                .node
                .stats
                .last_peer_error
                .clone()
                .unwrap_or_default();
            assert!(error.contains("signature invalid"), "block {num}: {error}");
            assert_eq!(harness.node.chain.get_head().blockNum, 1);
            refused.push(num);
        }
    }
    eprintln!("a changed header signature is refused at blocks {refused:?} and not noticed at blocks {accepted:?}");
    assert!(!refused.is_empty(), "no header signature is checked");
}

// ---- a snapshot and a header dated ahead (gofractally/psibase#2591) ----

/// The clock of this thread at `seconds` since 1970, standing still.
fn clock_at(seconds: u64) -> psinode::clock::mock::Guard {
    psinode::clock::mock::install(std::time::Duration::from_secs(seconds), 1)
}

/// A header of a fast-forward that is dated more than 30 s ahead of the
/// node's clock is refused and its connection dropped: nothing of it is
/// held, the node has no validator for the peer, and the head and the
/// irreversible mark are where they were. Dated exactly 30 s ahead it is
/// taken as ever. (A new node and a header that announces a block far
/// above it, as in `a_true_transfer_with_pauses_under_the_limit_completes`.)
#[test]
fn a_fast_forward_header_dated_ahead_is_refused() {
    use psinode::blocknet::FUTURE_BLOCK_REFUSED;
    const NOW: u64 = 1_800_000_000;
    for (ahead, refused) in [(31u32, true), (30, false), (0, false)] {
        let _clock = clock_at(NOW);
        let dir = tempfile::tempdir().unwrap();
        let (mut harness, _shared) = new_node(dir.path());
        harness.connect(0).unwrap();
        let head = *harness.node.chain.get_head_state().block_id();
        let commit = harness.node.chain.commit_index();
        let validator = harness.node.chain.light_validate().unwrap();
        let mut header = harness.node.chain.get_head_state().info.header.clone();
        header.blockNum += 1000;
        header.previous = [7; 32].into();
        header.consensusState = validator.state_hash;
        // (a header a node takes has a root; which one is not asked here)
        header.deploymentRoot = Some(psibase::deployments::empty());
        header.time = psibase::BlockTime::from_ticks(NOW as u32 + ahead);
        harness.recv(0, header_message(header, None).0).unwrap();
        let error = harness.node.stats.last_peer_error.clone();
        if refused {
            assert_eq!(harness.disconnected, vec![0], "{ahead} s ahead: {error:?}");
            let error = error.expect("an error");
            assert!(
                error.starts_with("block header ") && error.ends_with(FUTURE_BLOCK_REFUSED),
                "{error}"
            );
            assert_eq!(harness.node.snapshot.stats.headers_received, 0);
            assert!(!harness.node.snapshot.validators.contains_key(&0));
        } else {
            assert!(
                harness.disconnected.is_empty(),
                "{ahead} s ahead: {error:?}"
            );
            assert_eq!(harness.node.snapshot.stats.headers_received, 1);
            assert!(harness.node.snapshot.validators.contains_key(&0));
        }
        assert_eq!(*harness.node.chain.get_head_state().block_id(), head);
        assert_eq!(harness.node.chain.commit_index(), commit);
        assert_eq!(harness.node.blocks_held(), 0, "a header is never held");
    }
}

/// The recorded transfer (`the_recorded_transfer_replays_into_the_receiver`)
/// to a node whose clock is behind the block the snapshot lands on.
///
/// The headers and the parts are received with the clock exactly 30 s
/// behind that block, so none of them is ahead. Then the message that
/// has the snapshot applied arrives:
///
/// * with the clock 31 s behind the block: refused, the connection
///   dropped, no snapshot applied, the head and the irreversible mark
///   where they were;
/// * with the clock 30 s behind: applied as ever, the head and the
///   irreversible mark at the snapshot's block.
#[test]
fn a_snapshot_whose_block_is_dated_ahead_is_refused() {
    use psinode::blocknet::FUTURE_BLOCK_REFUSED;
    let Some(corpus) = corpus() else { return };
    let recording = recording(&corpus);
    let landing = file_head(&SnapshotFile::read(&corpus.join("cluster/node-1.statedump")).unwrap());
    let time = u64::from(landing.header.time.ticks());
    let is_verify = |frame: &Vec<u8>| {
        matches!(
            psinode_net::decode_frame(frame),
            Ok(Frame::Native(Message::SnapshotVerify(_)))
        )
    };
    let verify_at = recording
        .from_sender
        .iter()
        .position(is_verify)
        .expect("the transfer has a verify message");
    for (behind, refused) in [(31u64, true), (30, false)] {
        let clock = clock_at(time - 30);
        let dir = tempfile::tempdir().unwrap();
        let (mut harness, _shared) = new_node(dir.path());
        harness.connect(0).unwrap();
        let head = *harness.node.chain.get_head_state().block_id();
        let commit = harness.node.chain.commit_index();
        for frame in &recording.from_sender[..verify_at] {
            harness.recv_frame(0, frame).unwrap();
        }
        assert!(
            harness.disconnected.is_empty(),
            "before the verify message: {:?}",
            harness.node.stats.last_peer_error
        );
        assert!(harness.node.snapshot.stats.parts_received > 0);
        assert!(harness.node.snapshot.loaders.contains_key(&0));
        // The block the rows name, before anything is verified: the one
        // the snapshot lands on.
        assert_eq!(
            harness
                .node
                .chain
                .snapshot_head_time(&harness.node.snapshot.loaders[&0]),
            Some(landing.header.time)
        );
        assert_eq!(*harness.node.chain.get_head_state().block_id(), head);

        drop(clock);
        let _clock = clock_at(time - behind);
        harness
            .recv_frame(0, &recording.from_sender[verify_at])
            .unwrap();
        let error = harness.node.stats.last_peer_error.clone();
        if refused {
            assert_eq!(harness.disconnected, vec![0], "{error:?}");
            let error = error.expect("an error");
            assert!(
                error.starts_with("snapshot of block ") && error.ends_with(FUTURE_BLOCK_REFUSED),
                "{error}"
            );
            assert_eq!(harness.node.snapshot.stats.snapshots_applied, 0);
            assert_eq!(*harness.node.chain.get_head_state().block_id(), head);
            assert_eq!(harness.node.chain.commit_index(), commit);
        } else {
            assert!(harness.disconnected.is_empty(), "{error:?}");
            assert_eq!(harness.node.snapshot.stats.snapshots_applied, 1);
            assert_eq!(
                *harness.node.chain.get_head_state().block_id(),
                landing.blockId
            );
            assert_eq!(harness.node.chain.commit_index(), landing.header.blockNum);
        }
    }
}
