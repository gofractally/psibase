//! Making a snapshot file, and truncating the block log (gap 12;
//! `SNAPSHOT-AND-BLOCKLOG.md`), offline.
//!
//! * `psinode::create_snapshot` on the directory of a stopped C++ node,
//!   against the file the C++ `psibase create-snapshot` wrote from the same
//!   directory when the capture was made, and against the C++ program run
//!   again here: byte for byte, with and without `--blocks`;
//! * the Rust-made file loaded by the Rust loader and by the C++
//!   `psibase load-snapshot`;
//! * a snapshot file of a capture loaded and made again: the same file;
//! * `psinode::truncate_block_log` on the same directory: what the log
//!   holds before and after, the snapshot file before and after (by both
//!   programs), and both nodes' tools reading the truncated store;
//! * the command lines of `psinode-rs-create-snapshot` and
//!   `psinode-rs-truncate-block-log`.
//!
//! Needs `PSINODE_STORAGE_CPP_CAPTURE=<dir>` (a capture that kept its node
//! directories: `ci/rust_node_ci.py kept`), `PSINODE_DIFFTEST_CORPUS=<dir>`
//! and, for the C++ programs, `PSINODE_CPP_BUILD=<the C++ build directory>`.
//! Without them the tests print SKIPPED; with `PSINODE_REQUIRE=1` they fail.
//!
//! The capture's directories are never opened: each test works on a copy.

mod common;

use common::open;
use psibase::{BlockInfo, DbId, LogTruncateRow, StatusRow};
use psinode::create_snapshot::{create_snapshot, Options};
use psinode::load_snapshot::{load_snapshot, read_input};
use psinode::truncate_block_log::{self, truncate_block_log_dir};
use psinode_difftest::snapshot_file::SnapshotFile;
use psinode_native::db::SharedDatabase;
use psinode_native::fork_db::ForkDb;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::path::{Path, PathBuf};
use std::process::Command;

const BLOCK_LOG: u32 = DbId::BlockLog as u32;
const BLOCK_PROOF: u32 = DbId::BlockProof as u32;
const FOOTER: u32 = 0xffff_ffff;

fn required() -> bool {
    psinode_difftest::corpus::required()
}

fn missing(what: &str) {
    if required() {
        panic!("PSINODE_REQUIRE=1: {what}");
    }
    eprintln!("SKIPPED: {what}");
}

/// The capture that kept its node directories.
fn kept() -> Option<PathBuf> {
    let kept = std::env::var_os("PSINODE_STORAGE_CPP_CAPTURE")
        .map(PathBuf::from)
        .filter(|p| p.join("work/single/a/state").is_dir());
    if kept.is_none() {
        missing("PSINODE_STORAGE_CPP_CAPTURE does not name a capture that kept its node directories");
    }
    kept
}

fn corpus() -> Option<PathBuf> {
    let corpus = psinode_difftest::corpus::full_corpus();
    if corpus.is_none() {
        eprintln!("SKIPPED: PSINODE_DIFFTEST_CORPUS is not set");
    }
    corpus
}

/// The C++ programs of the build: `psitest` and the two wasm tools.
struct Cpp {
    psitest: PathBuf,
    create: PathBuf,
    load: PathBuf,
}

fn cpp() -> Option<Cpp> {
    let Some(build) = std::env::var_os("PSINODE_CPP_BUILD").map(PathBuf::from) else {
        missing("PSINODE_CPP_BUILD is not set: it names the C++ build directory (psitest, share/psibase/wasm)");
        return None;
    };
    let cpp = Cpp {
        psitest: build.join("psitest"),
        create: build.join("share/psibase/wasm/psibase-create-snapshot.wasm"),
        load: build.join("share/psibase/wasm/psibase-load-snapshot.wasm"),
    };
    for path in [&cpp.psitest, &cpp.create, &cpp.load] {
        assert!(path.exists(), "{} is missing from the C++ build", path.display());
    }
    Some(cpp)
}

impl Cpp {
    /// Runs a tool under `psitest` with a time limit; its status and what
    /// it wrote to standard error.
    fn run(&self, tool: &Path, args: &[&std::ffi::OsStr]) -> (Option<i32>, String) {
        let mut command = Command::new("perl");
        command.args(["-e", "alarm 900; exec @ARGV"]).arg(&self.psitest).arg(tool).args(args);
        // The compiled modules of the tools, beside the capture's.
        if let Some(cache) = std::env::var_os("PSINODE_RS_TEST_ARTIFACTS") {
            command.env("PSIBASE_NATIVE_AOT_CACHE", Path::new(&cache).with_file_name("aot-cache"));
        }
        let output = command.output().expect("psitest");
        (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
    }

    /// `psibase create-snapshot [--blocks] DIR FILE`.
    fn create(&self, dir: &Path, file: &Path, blocks: bool) -> Vec<u8> {
        let mut args: Vec<&std::ffi::OsStr> = Vec::new();
        if blocks {
            args.push("--blocks".as_ref());
        }
        args.push(dir.as_ref());
        args.push(file.as_ref());
        let (status, text) = self.run(&self.create, &args);
        assert_eq!(status, Some(0), "the C++ create-snapshot of {}: {text}", dir.display());
        std::fs::read(file).unwrap()
    }

    /// `psibase load-snapshot DIR FILE`.
    fn load(&self, dir: &Path, file: &Path) -> (Option<i32>, String) {
        self.run(&self.load, &[dir.as_ref(), file.as_ref()])
    }
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            copy_tree(&entry.path(), &target);
        } else if kind.is_file() {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// A copy of the directory of the capture's node `node`, in `scratch`.
fn node_copy(kept: &Path, node: &str, scratch: &Path) -> PathBuf {
    let to = scratch.join(format!("node-{node}"));
    copy_tree(&kept.join("work/single").join(node), &to);
    to
}

/// A store this test has just closed, opened to be read.
///
/// The tests of this file run on threads of one process, and some start
/// child processes (`Cpp::run`). A child that is started while a store is
/// open here inherits copies of its descriptors, and with them its lock,
/// until its exec closes them: a read-only open at that moment finds the
/// store "held by a writer" that no longer exists. The node's own writable
/// open waits for exactly this (`psinode_storage`, "a locked store is waited
/// for"); the read-only one, which the tools use from a process of their
/// own, does not. So a locked store is waited for here, for at most 3 s.
fn open_read_only(dir: &Path) -> SharedDatabase {
    let mut tries = 0;
    loop {
        match SharedDatabase::open(dir, &DatabaseConfig::with_sizes(1 << 27), OpenMode::ReadOnly) {
            Ok(shared) => {
                if tries != 0 {
                    eprintln!("{}: the store was locked for {} ms after it was closed here", dir.display(), tries * 10);
                }
                return shared;
            }
            Err(e) if tries < 300 && e.to_string().contains("is held by a writer") => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(e) => panic!("{}: {e}", dir.display()),
        }
    }
}

/// The Rust program's file of a directory.
fn rs_create(dir: &Path, options: Options) -> Vec<u8> {
    let shared = open_read_only(dir);
    let mut bytes = Vec::new();
    let made = create_snapshot(&shared, options, &mut bytes).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    assert_eq!(made.bytes, bytes.len() as u64);
    assert_eq!(made.rows.values().sum::<u64>() as usize, SnapshotFile::parse(&bytes).unwrap().rows.len());
    bytes
}

/// Where two files first differ, by row.
fn first_difference(ours: &[u8], theirs: &[u8]) -> String {
    let (Ok(a), Ok(b)) = (SnapshotFile::parse(ours), SnapshotFile::parse(theirs)) else {
        return "one of the two is not a snapshot file".to_string();
    };
    for (i, (x, y)) in a.rows.iter().zip(&b.rows).enumerate() {
        if x != y {
            return format!(
                "row {i}: database {} key {:02x?} ({} bytes) against database {} key {:02x?} ({} bytes)",
                x.db,
                x.key,
                x.value.len(),
                y.db,
                y.key,
                y.value.len()
            );
        }
    }
    format!("{} rows against {}", a.rows.len(), b.rows.len())
}

fn assert_same_file(what: &str, ours: &[u8], theirs: &[u8]) {
    assert!(
        ours == theirs,
        "{what}: {} bytes against {}; {}",
        ours.len(),
        theirs.len(),
        first_difference(ours, theirs)
    );
}

fn blocks_of(file: &SnapshotFile, db: u32) -> Vec<u32> {
    file.rows
        .iter()
        .filter(|r| r.db == db)
        .map(|r| u32::from_be_bytes(r.key[..].try_into().unwrap()))
        .collect()
}

fn file_head(file: &SnapshotFile) -> BlockInfo {
    let key = psio::to_key(&psibase::status_key());
    let row = file
        .rows
        .iter()
        .find(|r| r.db == DbId::Native as u32 && r.key == key)
        .expect("status row");
    psio::from_pssz::<StatusRow>(&row.value).unwrap().head.expect("head")
}

#[test]
fn the_file_is_the_one_the_cpp_program_wrote_from_the_same_directory() {
    let Some(kept) = kept() else { return };
    let scratch = tempfile::tempdir().unwrap();
    let out = kept.join("out/single");
    let mut compared = 0;
    // What the capture's `psibase create-snapshot` wrote when the nodes
    // had stopped.
    for (node, file, blocks) in [
        ("a", "a.snapshot", true),
        ("a", "a.light.snapshot", false),
        ("1", "b.snapshot", true),
    ] {
        let path = out.join(file);
        if !path.exists() {
            // (the capture does not require the follower's file)
            assert_ne!(node, "a", "{} is missing from the capture", path.display());
            continue;
        }
        let dir = node_copy(&kept, node, &scratch.path().join(file));
        let ours = rs_create(&dir, Options { blocks, gzip: false });
        let theirs = std::fs::read(&path).unwrap();
        assert_same_file(&format!("node {node}, {file}"), &ours, &theirs);
        eprintln!("node {node}: {file}: {} bytes, identical to the capture's", ours.len());
        compared += 1;
    }
    assert!(compared >= 2);
    // And the C++ program run now, on the same copies (all four forms).
    let Some(cpp) = cpp() else { return };
    for node in ["a", "1"] {
        let dir = node_copy(&kept, node, &scratch.path().join("again"));
        for blocks in [false, true] {
            let theirs = cpp.create(&dir, &scratch.path().join("cpp.snapshot"), blocks);
            let ours = rs_create(&dir, Options { blocks, gzip: false });
            assert_same_file(&format!("node {node}, blocks {blocks}"), &ours, &theirs);
            eprintln!(
                "node {node}: blocks={blocks}: {} bytes, identical to the C++ program's",
                ours.len()
            );
        }
    }
}

#[test]
fn the_rust_made_file_loads_in_both_nodes() {
    let Some(kept) = kept() else { return };
    let scratch = tempfile::tempdir().unwrap();
    let dir = node_copy(&kept, "a", scratch.path());
    for blocks in [false, true] {
        let bytes = rs_create(&dir, Options { blocks, gzip: false });
        let file = SnapshotFile::parse(&bytes).unwrap();
        let head = file_head(&file);
        // the Rust loader, into a new database
        let target = scratch.path().join(format!("rs-loaded-{blocks}"));
        std::fs::create_dir_all(&target).unwrap();
        {
            let (system_context, _shared) = open(&target, OpenMode::CreateNew);
            let mut notes = Vec::new();
            let loaded = load_snapshot(&system_context, &bytes, &mut notes)
                .unwrap_or_else(|e| panic!("blocks {blocks}: the Rust loader refused the Rust-made file: {e}"));
            assert_eq!(loaded.head, head);
            assert_eq!(notes, ["Verified signature"]);
            let chain = ForkDb::new(system_context).unwrap();
            assert_eq!(*chain.get_head_state().block_id(), head.blockId);
            assert_eq!(chain.get_last_snapshot_id().unwrap(), head.blockId);
        }
        // and a snapshot of what was loaded is the file again
        let again = rs_create(&target, Options { blocks, gzip: false });
        assert_same_file(&format!("blocks {blocks}: loaded and made again"), &again, &bytes);
        // the C++ loader, into a new directory
        if let Some(cpp) = cpp() {
            let path = scratch.path().join(format!("rs-{blocks}.snapshot"));
            std::fs::write(&path, &bytes).unwrap();
            let target = scratch.path().join(format!("cpp-loaded-{blocks}"));
            let (status, text) = cpp.load(&target, &path);
            assert_eq!(status, Some(0), "blocks {blocks}: the C++ load-snapshot refused the Rust-made file: {text}");
            assert!(text.contains("Snapshot successfully loaded"), "{text}");
            // The C++ program's snapshot of what it loaded, and the Rust
            // program's of the same directory.
            let theirs = cpp.create(&target, &scratch.path().join("cpp-again.snapshot"), blocks);
            assert_same_file(&format!("blocks {blocks}: loaded by the C++ and made again"), &theirs, &bytes);
            let ours = rs_create(&target, Options { blocks, gzip: false });
            assert_same_file(&format!("blocks {blocks}: the directory the C++ loaded"), &ours, &bytes);
            eprintln!("blocks={blocks}: the Rust-made file loads in both, and both make it again");
        }
    }
}

/// `programs/psinode/tests/test_snapshot.py`: "loading from a snapshot
/// leaves a state that is able to create snapshots". Here it must be the
/// same file, for the capture of a chain that went CFT, BFT, CFT too.
#[test]
fn a_snapshot_file_loaded_and_made_again_is_the_same_file() {
    let Some(corpus) = corpus() else { return };
    let mut compared = 0;
    for (name, blocks) in [
        ("single/a.light.snapshot", false),
        ("single/a.snapshot", true),
        ("cluster/c.light.snapshot", false),
        ("cluster/g.light.snapshot", false),
    ] {
        let path = corpus.join(name);
        if !path.exists() {
            missing(&format!("{} is not in the capture", path.display()));
            continue;
        }
        let bytes = read_input(name, std::fs::File::open(&path).unwrap()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        {
            let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
            let mut notes = Vec::new();
            load_snapshot(&system_context, &bytes, &mut notes).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        let again = rs_create(dir.path(), Options { blocks, gzip: false });
        assert_same_file(name, &again, &bytes);
        let file = SnapshotFile::parse(&bytes).unwrap();
        eprintln!(
            "{name}: {} bytes, {} block log rows, {} signatures: loaded and made again, identical",
            bytes.len(),
            blocks_of(&file, BLOCK_LOG).len(),
            file.footer().unwrap().signatures.len()
        );
        compared += 1;
    }
    assert!(compared >= 1 || !required());
}

fn log_start(dir: &Path) -> Option<u32> {
    let shared = open_read_only(dir);
    let writer = shared.create_writer();
    shared
        .kv_get_subjective(&writer, LogTruncateRow::DB, &psio::to_key(&psibase::log_truncate_key()))
        .unwrap()
        .map(|row| psio::from_pssz::<LogTruncateRow>(&row).unwrap().start)
}

#[test]
fn truncating_the_block_log() {
    let Some(kept) = kept() else { return };
    let scratch = tempfile::tempdir().unwrap();
    let dir = node_copy(&kept, "a", scratch.path());
    let light = Options { blocks: false, gzip: false };
    let whole = Options { blocks: true, gzip: false };

    // before
    let light_before = rs_create(&dir, light);
    let whole_before = SnapshotFile::parse(&rs_create(&dir, whole)).unwrap();
    let snapshot = file_head(&whole_before).header.blockNum;
    let blocks_before = blocks_of(&whole_before, BLOCK_LOG);
    let proofs_before = blocks_of(&whole_before, BLOCK_PROOF);
    let headers = blocks_of(&SnapshotFile::parse(&light_before).unwrap(), BLOCK_LOG);
    let first = blocks_before[0];
    assert_eq!(blocks_before, (first..=snapshot).collect::<Vec<_>>(), "the log is whole before");
    assert_eq!(log_start(&dir), None, "a node that synced from genesis has no LogTruncateRow");
    assert!(snapshot > first + 20, "the capture is long enough to truncate");

    // refused: above the newest signed snapshot; nothing changes
    let refused = truncate_block_log_dir(
        &dir,
        truncate_block_log::Options {
            start: Some(snapshot + 1),
            dry_run: false,
        },
    )
    .unwrap_err();
    assert!(
        refused.0.contains(&format!("above the newest signed snapshot (block {snapshot})")),
        "{refused}"
    );
    assert_eq!(log_start(&dir), None);

    // a dry run says what would be done and changes nothing
    let start = snapshot - 10;
    let options = truncate_block_log::Options {
        start: Some(start),
        dry_run: false,
    };
    let planned = truncate_block_log_dir(&dir, truncate_block_log::Options { dry_run: true, ..options }).unwrap();
    assert!(planned.changed() && planned.dry_run);
    assert_eq!(log_start(&dir), None);
    assert_same_file("after a dry run", &rs_create(&dir, light), &light_before);
    assert_eq!(blocks_of(&SnapshotFile::parse(&rs_create(&dir, whole)).unwrap(), BLOCK_LOG), blocks_before);

    // truncated
    let done = truncate_block_log_dir(&dir, options).unwrap();
    eprintln!("{}", done.summary());
    assert_eq!((done.old_start, done.new_start, done.snapshot), (first, start, snapshot));
    assert_eq!(
        truncate_block_log::Truncated {
            dry_run: true,
            ..done.clone()
        },
        planned,
        "the dry run said what was done"
    );
    assert_eq!(log_start(&dir), Some(start));
    // Kept below the start: the headers the newest snapshot needs, and
    // those a snapshot of any other stored state needs (a state stored
    // while a change of producers was pending needs every block of it).
    let kept_headers = done.headers_kept.clone();
    assert!(kept_headers.windows(2).all(|w| w[0] < w[1]) && kept_headers.iter().all(|n| *n < start));
    for num in headers.iter().filter(|n| **n < start) {
        assert!(kept_headers.contains(num), "block {num}, which the snapshot file holds, is kept");
    }
    assert!(kept_headers.len() < (start - first) as usize / 2, "most of the log below the start is removed");
    assert_eq!(
        done.blocks_removed as usize,
        (first..start).filter(|n| !kept_headers.contains(n)).count()
    );

    // the block log after: the headers a snapshot needs, then every block
    // from `start`
    let whole_after = SnapshotFile::parse(&rs_create(&dir, whole)).unwrap();
    let expected: Vec<u32> = kept_headers.iter().copied().chain(start..=snapshot).collect();
    assert_eq!(blocks_of(&whole_after, BLOCK_LOG), expected);
    for row in whole_after.rows.iter().filter(|r| r.db == BLOCK_LOG) {
        let num = u32::from_be_bytes(row.key[..].try_into().unwrap());
        let before = whole_before.rows.iter().find(|r| r.db == BLOCK_LOG && r.key == row.key).unwrap();
        if num >= start {
            assert!(row.value == before.value, "block {num} is whole");
        } else {
            let block: psibase::Block = psio::from_pssz(&row.value).unwrap();
            let was: psibase::Block = psio::from_pssz(&before.value).unwrap();
            assert!(block.transactions.is_empty(), "block {num} is a header");
            assert_eq!(block.header, was.header, "block {num}");
        }
    }
    let proofs_after = blocks_of(&whole_after, BLOCK_PROOF);
    assert!(proofs_after.iter().all(|n| proofs_before.contains(n)));
    assert!(
        (start..=snapshot)
            .filter(|n| proofs_before.contains(n))
            .all(|n| proofs_after.contains(&n)),
        "every proof from block {start} is kept"
    );
    // nothing else of the file moved: the state and the footer
    for db in [DbId::Service as u32, DbId::Native as u32, FOOTER] {
        let rows = |file: &SnapshotFile| file.rows.iter().filter(|r| r.db == db).cloned().collect::<Vec<_>>();
        assert!(rows(&whole_after) == rows(&whole_before), "database {db} is as it was");
    }

    // guarantee 2: the snapshot without the block log is the same file
    assert_same_file("the snapshot after truncation", &rs_create(&dir, light), &light_before);

    // the node opens the store and knows where its log starts
    {
        let (system_context, _shared) = open(&dir, OpenMode::ReadWrite);
        let chain = ForkDb::new(system_context).unwrap();
        assert_eq!(chain.get_log_start(), start);
        // (the head is past the snapshot: the capture ran on)
        assert_eq!(chain.get_head_state().block_num(), done.head);
        assert!(done.head >= snapshot);
        assert_eq!(psibase::get_block_num(&chain.get_last_snapshot_id().unwrap()), snapshot);
    }

    // again: nothing to do; lower: nothing to do; the log never grows back
    for again in [Some(start), Some(first), None] {
        let again = truncate_block_log_dir(
            &dir,
            truncate_block_log::Options {
                start: again.filter(|n| *n <= start),
                dry_run: false,
            },
        );
        match again {
            Ok(result) if result.new_start == start => assert!(!result.changed()),
            // (no `--start`: up to the snapshot block)
            Ok(result) => assert_eq!((result.old_start, result.new_start), (start, snapshot)),
            Err(refused) => panic!("{refused}"),
        }
    }
    assert_eq!(log_start(&dir), Some(snapshot));
    assert_same_file("the snapshot after the second truncation", &rs_create(&dir, light), &light_before);
    let verified = psinode::verify_store::verify_store(&dir).unwrap();
    eprintln!("{}", verified.summary());
    assert_eq!(verified.head, done.head);

    // The C++ programs on the truncated directory: the same snapshot as
    // before, and `--blocks` as the Rust program writes it; that file
    // loads into a new C++ directory.
    if let Some(cpp) = cpp() {
        let theirs = cpp.create(&dir, &scratch.path().join("cpp-light.snapshot"), false);
        assert_same_file("the C++ create-snapshot of the truncated directory", &theirs, &light_before);
        let path = scratch.path().join("cpp-whole.snapshot");
        let theirs = cpp.create(&dir, &path, true);
        assert_same_file(
            "the C++ create-snapshot --blocks of the truncated directory",
            &theirs,
            &rs_create(&dir, whole),
        );
        let (status, text) = cpp.load(&scratch.path().join("cpp-loaded"), &path);
        assert_eq!(status, Some(0), "the C++ load-snapshot of the truncated node's file: {text}");
        eprintln!("the C++ programs read the truncated directory: the same files");
    }
    // The Rust loader on the truncated node's `--blocks` file: the loaded
    // node's log starts where the truncated one's does.
    {
        let bytes = rs_create(&dir, whole);
        let target = scratch.path().join("rs-loaded");
        std::fs::create_dir_all(&target).unwrap();
        let (system_context, _shared) = open(&target, OpenMode::CreateNew);
        let mut notes = Vec::new();
        let loaded = load_snapshot(&system_context, &bytes, &mut notes).unwrap();
        assert_eq!(loaded.log_start, snapshot);
    }
}

#[test]
fn without_a_signed_snapshot_no_file_is_made_and_nothing_is_truncated() {
    let Some(kept) = kept() else { return };
    let scratch = tempfile::tempdir().unwrap();
    let dir = node_copy(&kept, "a", scratch.path());
    // Take the node's snapshot rows away.
    {
        let shared = SharedDatabase::open(&dir, &DatabaseConfig::with_sizes(1 << 27), OpenMode::ReadWrite).unwrap();
        let writer = shared.create_writer();
        let mut keys = Vec::new();
        shared
            .kv_scan_subjective(
                &writer,
                DbId::NativeSubjective,
                &psio::to_key(&psibase::snapshot_prefix()),
                |key, _| keys.push(key.to_vec()),
            )
            .unwrap();
        assert!(!keys.is_empty());
        for key in keys {
            shared.kv_remove_subjective(&writer, DbId::NativeSubjective, &key).unwrap();
        }
    }
    let shared = open_read_only(&dir);
    let mut bytes = Vec::new();
    let failed = create_snapshot(&shared, Options::default(), &mut bytes).unwrap_err();
    assert_eq!(failed.0, "No verified snapshot available");
    assert!(bytes.is_empty(), "nothing was written");
    drop(shared);
    let refused = truncate_block_log_dir(&dir, truncate_block_log::Options::default()).unwrap_err();
    assert!(refused.0.starts_with("No verified snapshot available"), "{refused}");
    assert_eq!(log_start(&dir), None);

    // The program: status 1, the C++ program's line, and the file that was
    // there is as it was.
    let target = scratch.path().join("old.snapshot");
    std::fs::write(&target, b"what was there").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_psinode-rs-create-snapshot"))
        .arg(&dir)
        .arg(&target)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&output.stderr).trim(), "No verified snapshot available");
    assert_eq!(std::fs::read(&target).unwrap(), b"what was there");
    assert_eq!(std::fs::read_dir(scratch.path()).unwrap().count(), 2, "no partial file is left");
    if let Some(cpp) = cpp() {
        let (status, text) = cpp.run(&cpp.create, &[dir.as_ref(), scratch.path().join("cpp.snapshot").as_ref()]);
        assert_eq!(status, Some(1), "{text}");
        assert!(text.contains("No verified snapshot available"), "{text}");
    }
    let output = Command::new(env!("CARGO_BIN_EXE_psinode-rs-truncate-block-log"))
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("No verified snapshot available"));
}

#[test]
fn the_programs_command_lines() {
    let create = env!("CARGO_BIN_EXE_psinode-rs-create-snapshot");
    let run = |program: &str, args: &[&str]| {
        let output = Command::new(program).args(args).output().unwrap();
        assert!(output.stdout.is_empty(), "{args:?}: nothing goes to standard output");
        (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
    };
    let usage = "Usage: psinode-rs-create-snapshot [-b] [-z] DATABASE SNAPSHOT-FILE\n";
    assert_eq!(run(create, &[]), (Some(2), usage.to_string()));
    assert_eq!(run(create, &["only-one"]), (Some(2), usage.to_string()));
    assert_eq!(run(create, &["--nonsense", "a", "b"]), (Some(2), usage.to_string()));
    let (status, text) = run(create, &["--help"]);
    assert_eq!(status, Some(2));
    assert!(text.starts_with(usage) && text.contains("--blocks") && text.contains("--gzip"));
    assert!(!text.contains("--sign"), "the option that is not ported is not offered");
    // -s in each of its forms is refused, with the reason, before anything
    // is opened
    for args in [
        &["-s", "key.pem", "db", "out"][..],
        &["--sign", "key.pem", "db", "out"],
        &["--sign=key.pem", "db", "out"],
        &["-bskey.pem", "db", "out"],
    ] {
        let (status, text) = run(create, args);
        assert_eq!(status, Some(2), "{args:?}");
        assert!(text.contains("does not sign") && text.contains("private key"), "{args:?}: {text}");
    }
    // a directory that is not a database: status 1, and no file
    let scratch = tempfile::tempdir().unwrap();
    let target = scratch.path().join("out.snapshot");
    let (status, text) = run(
        create,
        &[scratch.path().join("no-such-node").to_str().unwrap(), target.to_str().unwrap()],
    );
    assert_eq!(status, Some(1), "{text}");
    assert!(!target.exists());

    let truncate = env!("CARGO_BIN_EXE_psinode-rs-truncate-block-log");
    let (status, text) = run(truncate, &[]);
    assert_eq!(status, Some(2));
    assert!(text.starts_with("Usage: psinode-rs-truncate-block-log [--start BLOCK] [--dry-run] DATABASE\n"));
    assert_eq!(run(truncate, &["--start", "x", "db"]).0, Some(2));
    assert_eq!(run(truncate, &["--start"]).0, Some(2));
    assert_eq!(run(truncate, &["--force", "db"]).0, Some(2));
    assert_eq!(
        run(truncate, &["--dry-run", scratch.path().join("no-such-node").to_str().unwrap()]).0,
        Some(1)
    );

    let verify = env!("CARGO_BIN_EXE_psinode-rs-verify-store");
    assert_eq!(run(verify, &[]).0, Some(2));
    assert_eq!(run(verify, &[scratch.path().join("no-such-node").to_str().unwrap()]).0, Some(1));
}

#[test]
fn the_program_writes_the_file_and_gzip_inflates_to_it() {
    let Some(kept) = kept() else { return };
    let scratch = tempfile::tempdir().unwrap();
    let dir = node_copy(&kept, "a", scratch.path());
    let expected = rs_create(&dir, Options::default());
    let create = env!("CARGO_BIN_EXE_psinode-rs-create-snapshot");
    let plain = scratch.path().join("plain.snapshot");
    let output = Command::new(create).arg(&dir).arg(&plain).output().unwrap();
    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(text.starts_with("Snapshot of block "), "{text}");
    assert!(!text.contains("Warning"), "{text}");
    assert_same_file("the program's file", &std::fs::read(&plain).unwrap(), &expected);

    let zipped = scratch.path().join("zipped.snapshot");
    let output = Command::new(create).args(["-z"]).arg(&dir).arg(&zipped).output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    let compressed = std::fs::read(&zipped).unwrap();
    assert_eq!(&compressed[..4], &[0x1f, 0x8b, 8, 0]);
    assert!(compressed.len() < expected.len());
    let inflated = read_input("zipped", &compressed[..]).unwrap();
    assert_same_file("the gzip file, inflated", &inflated, &expected);

    // to standard output
    let output = Command::new(create).arg(&dir).arg("-").output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert_same_file("standard output", &output.stdout, &expected);

    // `-bz` together
    let both = scratch.path().join("both.snapshot");
    let output = Command::new(create).arg("-bz").arg(&dir).arg(&both).output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    let inflated = read_input("both", &std::fs::read(&both).unwrap()[..]).unwrap();
    assert_same_file(
        "-bz",
        &inflated,
        &rs_create(&dir, Options { blocks: true, gzip: false }),
    );
    // nothing else was left beside the files
    let mut names: Vec<String> = std::fs::read_dir(scratch.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["both.snapshot", "node-a", "plain.snapshot", "zipped.snapshot"]);

    // The C++ program's gzip of the same directory inflates to the same
    // bytes (the compressed bytes are another deflate's).
    if let Some(cpp) = cpp() {
        let path = scratch.path().join("cpp.snapshot.gz");
        let (status, text) = cpp.run(&cpp.create, &["--gzip".as_ref(), dir.as_ref(), path.as_ref()]);
        assert_eq!(status, Some(0), "{text}");
        let theirs = std::fs::read(&path).unwrap();
        assert_eq!(&theirs[..10], &compressed[..10], "the gzip header");
        assert_same_file("the C++ gzip, inflated", &read_input("cpp", &theirs[..]).unwrap(), &expected);
    }
}
