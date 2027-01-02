//! Acceptance 1: state captured from C++ chains, loaded into a Rust store
//! through the database layer, read back through every read operation, and
//! (for complete files) hashed to the checksum the C++ producers signed.
//!
//! The stored fixtures of `psinode-difftest` are reduced (no `service` rows,
//! no row over 64 KiB), so on them only the reads are compared. With
//! `PSINODE_DIFFTEST_CORPUS` naming a full capture the complete files are
//! loaded too and their state checksum is required:
//!
//! ```text
//! PSINODE_DIFFTEST_CORPUS=/tmp/psinoder-fixtures-full cargo test -p psinode-native --test fixture_state -- --nocapture
//! ```

mod common;
use common::*;
use psibase::{DbId, KvMerkle, StateChecksum, StatusRow};
use psinode_difftest::{corpus, snapshot_file::SnapshotFile};
use psinode_native::db::{Database, SharedDatabase};
use psinode_storage::{DatabaseConfig, OpenMode};
use std::collections::BTreeMap;
use std::path::Path;

const CHAIN: [DbId; 6] = [
    DbId::Service,
    DbId::WriteOnly,
    DbId::Native,
    DbId::BlockLog,
    DbId::BlockProof,
    DbId::PrevAuthServices,
];

fn config() -> DatabaseConfig {
    DatabaseConfig::with_sizes(1 << 27)
}

/// `BuildStateChecksum::hash` (ForkDb.hpp:283-297).
fn hash(database: &Database, db: DbId) -> psibase::Checksum256 {
    let mut merkle = KvMerkle::new();
    let mut key = Vec::new();
    while let Some(kv) = database.kv_greater_equal_raw(db, &key, 0).unwrap() {
        merkle.push(&kv.key, &kv.value).unwrap();
        key = kv.key;
        key.push(0);
    }
    merkle.root()
}

fn state_checksum(database: &Database) -> StateChecksum {
    StateChecksum {
        serviceRoot: hash(database, DbId::Service),
        nativeRoot: hash(database, DbId::Native),
        stateRoot: [0; 20],
        eventsRoots: None,
        headDelta: None,
    }
}

#[derive(Default)]
struct Totals {
    files: u32,
    rows: u64,
    reads: u64,
    checksums: u32,
}

fn check_file(path: &Path, totals: &mut Totals) {
    let name = path.file_name().unwrap().to_str().unwrap().to_string();
    let reduced = name.contains(".reduced.");
    let file = SnapshotFile::read(path).unwrap();
    let mut model: BTreeMap<u32, Map> = BTreeMap::new();
    for row in &file.rows {
        if row.db != psibase::snapshot::SNAPSHOT_FOOTER_ID {
            model
                .entry(row.db)
                .or_default()
                .insert(row.key.clone(), row.value.clone());
        }
    }
    // The store reads the code of the auth services back when it writes the
    // revision, and its words for a row it cannot read name no row. A file
    // whose code rows are of another form is told here, by table and type.
    if let Some(native) = model.get(&(DbId::Native as u32)) {
        for (key, value) in native {
            if key.starts_with(&psibase::CODE_BY_HASH_TABLE.to_be_bytes()) {
                if let Err(e) = psio::from_pssz::<psibase::CodeByHashRow>(value) {
                    panic!(
                        "{name}: a row of native table {} is no CodeByHashRow: {e}",
                        psibase::CODE_BY_HASH_TABLE
                    );
                }
            }
        }
    }
    // A reduced file lacks rows, and may lack the code of the auth services
    // its status row names. The block's light tree holds a copy of that code
    // (v2 layout), so a state cannot be stored without it: rows with no code
    // stand in for the ones that are missing.
    if reduced {
        let native = model.entry(DbId::Native as u32).or_default();
        let status = native
            .get(&psio::to_key(&psibase::status_key()))
            .and_then(|bytes| psio::from_pssz::<StatusRow>(bytes).ok());
        if let Some(status) = status {
            let newest = match &status.consensus.next {
                Some(next) => &next.consensus,
                None => &status.consensus.current,
            };
            for key in psibase::get_code_keys(&newest.services) {
                native.entry(psio::to_key(&key)).or_insert_with(|| {
                    psio::to_pssz(&psibase::CodeByHashRow {
                        codeHash: key.2,
                        vmType: key.3,
                        vmVersion: key.4,
                        inflatedSize: 0,
                        code: Vec::new(),
                    })
                });
            }
        }
    }
    let rows: u64 = model.values().map(|m| m.len() as u64).sum();
    let empty = Map::new();
    let of = |db: DbId| model.get(&(db as u32)).unwrap_or(&empty);
    for db in model.keys() {
        assert!(
            CHAIN.iter().any(|c| *c as u32 == *db) || *db == DbId::NativeSubjective as u32,
            "{name}: rows of database {db}"
        );
    }
    // The block the state is of, if the file says.
    let block_id = of(DbId::Native)
        .get(&psio::to_key(&psibase::status_key()))
        .and_then(|bytes| psio::from_pssz::<StatusRow>(bytes).ok())
        .and_then(|status| status.head)
        .map_or([7u8; 32], |head| head.blockId.into());

    let scratch = Scratch::new("fixture");
    let node = scratch.join("node");
    let mut reads = 0;
    // The checksum the C++ producers signed, when the file holds every row.
    let signed = if reduced {
        None
    } else {
        file.footer().unwrap().hash
    };
    {
        let shared = SharedDatabase::open(&node, &config(), OpenMode::CreateNew).unwrap();
        let writer = shared.create_writer();
        let database = Database::new(shared.clone(), shared.get_head());
        let session = database.start_write(writer.clone()).unwrap();
        for db in CHAIN {
            // Half directly, half in a nested session that is kept.
            let all: Vec<_> = of(db).iter().collect();
            let (first, second) = all.split_at(all.len() / 2);
            for (k, v) in second {
                database.kv_put_raw(db, k, v).unwrap();
            }
            let nested = database.start_write(writer.clone()).unwrap();
            for (k, v) in first {
                database.kv_put_raw(db, k, v).unwrap();
            }
            nested.commit().unwrap();
        }
        // The node-local rows a snapshot file carries (block data) or a state
        // dump holds: written in a section, as a service writes them.
        database.checkout_subjective().unwrap();
        for (k, v) in of(DbId::NativeSubjective) {
            database.kv_put_raw(DbId::NativeSubjective, k, v).unwrap();
        }
        assert!(database.commit_subjective().unwrap());
        // Read through the changes kept aside (nothing is a tree yet).
        for db in CHAIN {
            reads += check_scan(&database, db, of(db), &format!("{name} (pending)"));
        }
        if let Some(expected) = &signed {
            assert_eq!(
                &state_checksum(&database).with_head_delta(expected.headDelta),
                expected,
                "{name}: state checksum through pending changes"
            );
        }
        let revision = session.write_revision(&block_id.into()).unwrap();
        shared.set_head(&writer, revision).unwrap();
    }
    // Reopened: what reached the store.
    let shared = SharedDatabase::open(&node, &config(), OpenMode::ReadOnly).unwrap();
    let writer = shared.create_writer();
    let by_id = shared
        .get_revision(&writer, &block_id.into())
        .unwrap()
        .expect("the revision by block id");
    for revision in [shared.get_head(), by_id] {
        let database = Database::new(shared.clone(), revision);
        let session = database.start_read().unwrap();
        for db in CHAIN {
            reads += check_everything(&database, db, of(db), &name);
        }
        reads += check_everything(
            &database,
            DbId::NativeSubjective,
            of(DbId::NativeSubjective),
            &name,
        );
        if let Some(expected) = &signed {
            assert_eq!(
                &state_checksum(&database).with_head_delta(expected.headDelta),
                expected,
                "{name}: state checksum"
            );
            totals.checksums += 1;
        }
        session.commit().unwrap();
    }
    totals.files += 1;
    totals.rows += rows;
    totals.reads += reads;
    eprintln!(
        "{name}: {rows} rows, {reads} reads compared{}",
        if signed.is_some() {
            ", state checksum equal to the signed one"
        } else {
            ""
        }
    );
}

#[test]
// Waits for the stored fixtures of psinode-difftest to be captured again: their code rows
// are of the form before a row stated its code's size (gofractally/psibase#3275).
// Remove this mark when the test passes: a pass is red.
#[should_panic(
    expected = "a row of native table 3 is no CodeByHashRow: pssz: required record field missing"
)]
fn captured_state_reads_back_and_hashes_to_the_signed_checksum() {
    let mut totals = Totals::default();
    let mut complete_snapshots = 0;
    for root in corpus::roots() {
        let mut files = corpus::snapshot_files(&root);
        files.extend(corpus::state_dumps(&root));
        for path in files {
            let name = path.file_name().unwrap().to_str().unwrap();
            if !name.contains(".reduced.") && name.contains(".snapshot") {
                complete_snapshots += 1;
            }
            check_file(&path, &mut totals);
        }
    }
    assert!(totals.files > 0, "no fixtures");
    // Under PSINODE_REQUIRE=1 corpus::roots() above already failed without a
    // full capture.
    if corpus::full_corpus().is_some() {
        assert!(
            complete_snapshots > 0,
            "the full capture holds no complete snapshot file"
        );
        assert_eq!(
            totals.checksums,
            2 * complete_snapshots,
            "a complete file without a checksum"
        );
    } else {
        eprintln!("SKIPPED: the state checksum (PSINODE_DIFFTEST_CORPUS is not set; the stored fixtures are reduced)");
    }
    eprintln!(
        "{} files, {} rows loaded, {} reads compared, {} state checksums equal to the C++-signed one ({} complete snapshot files, head and by-id revision each)",
        totals.files, totals.rows, totals.reads, totals.checksums, complete_snapshots
    );
}
