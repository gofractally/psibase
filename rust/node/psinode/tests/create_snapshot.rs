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
//! `PSINODE_NO_CPP_PROGRAMS=1` says that the build holds no program written
//! in C++ (CMake: `PSIBASE_BUILD_CPP_NODE` is OFF): neither `psitest` nor
//! the two wasm snapshot tools it runs. The parts of these tests that run
//! them are then not run, and each writes one line that says so; every
//! other part runs as before.
//!
//! The capture's directories are never opened: each test works on a copy.
//!
//! THE ROWS OF THE WRITE-ONLY DATABASE (gofractally/psibase#3522). The Rust
//! program writes, between `service` and `native`, the bytes of every chunk
//! the state names in the file store's replicated tier, and the Rust loader
//! takes no file without them. The C++ programs do not write or take those
//! rows yet. Until they do, wherever a file of the C++ program is compared
//! with the Rust program's of the same directory, the Rust program's is
//! compared WITHOUT those rows ([`without_write_only`]), and the C++ loader
//! is given the file without them. THE ALLOWANCE ENDS ITSELF: a file the
//! C++ program made that holds such a row fails the test that compares it
//! ([`assert_same_as_the_cpp_programs`]), which then says what to take out.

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

const WRITE_ONLY: u32 = DbId::WriteOnly as u32;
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
        missing(
            "PSINODE_STORAGE_CPP_CAPTURE does not name a capture that kept its node directories",
        );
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
    if psinode_difftest::corpus::no_cpp_programs(
        "the same work by the C++ psitest and its snapshot tools, compared",
    ) {
        return None;
    }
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
        assert!(
            path.exists(),
            "{} is missing from the C++ build",
            path.display()
        );
    }
    Some(cpp)
}

impl Cpp {
    /// Runs a tool under `psitest` with a time limit; its status and what
    /// it wrote to standard error.
    fn run(&self, tool: &Path, args: &[&std::ffi::OsStr]) -> (Option<i32>, String) {
        let output = run_when_unlocked(|| {
            let mut command = Command::new("perl");
            command
                .args(["-e", "alarm 900; exec @ARGV"])
                .arg(&self.psitest)
                .arg(tool)
                .args(args);
            // The compiled modules of the tools, beside the capture's.
            if let Some(cache) = std::env::var_os("PSINODE_RS_TEST_ARTIFACTS") {
                command.env(
                    "PSIBASE_NATIVE_AOT_CACHE",
                    Path::new(&cache).with_file_name("aot-cache"),
                );
            }
            command
        });
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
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
        assert_eq!(
            status,
            Some(0),
            "the C++ create-snapshot of {}: {text}",
            dir.display()
        );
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

/// Runs `open`, which opens a store that is closed, again for a bounded
/// time while the store is found locked.
///
/// A store that was closed a moment ago can look held by a writer:
///
/// * the lock is the engine's `flock`, and a child process that another
///   thread of this test is starting at that moment (the C++ programs, the
///   node's own tools) has a copy of the writer's descriptor from its fork
///   to its exec; with no child being started the open never fails
///   (measured: 400 of 400, against refusals when two threads start
///   children; before this helper the binary failed 4 of 30 runs, each
///   time on a directory only this process had ever opened);
/// * the kernel gives up an exited writer process's lock an instant after
///   the process is reaped.
///
/// Both pass in milliseconds. psitri has a wait for it from 7d4fe3b3
/// (`big::Database::wait_unlocked`), which the pinned version does not
/// have. A store that stays locked is a fault: this fails then.
fn when_unlocked<T, E: std::fmt::Display>(
    what: &str,
    mut open: impl FnMut() -> Result<T, E>,
) -> Result<T, E> {
    let started = std::time::Instant::now();
    loop {
        match open() {
            Err(e) if e.to_string().contains("is held by a writer") => {
                if started.elapsed() > std::time::Duration::from_secs(2) {
                    panic!("{what}: the store stayed locked for 2 s: {e}");
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            other => return other,
        }
    }
}

/// [`when_unlocked`] for a program run on a store that this process closed
/// a moment ago (the Rust tools say "is held by a writer", the C++ engine
/// fails its `flock` with `EWOULDBLOCK`).
fn run_when_unlocked(mut command: impl FnMut() -> Command) -> std::process::Output {
    let started = std::time::Instant::now();
    loop {
        let output = command().output().expect("the program runs");
        let text = String::from_utf8_lossy(&output.stderr);
        let locked = !output.status.success()
            && (text.contains("is held by a writer")
                || text.contains("Resource temporarily unavailable"));
        if !locked {
            return output;
        }
        if started.elapsed() > std::time::Duration::from_secs(2) {
            panic!("the store stayed locked for 2 s: {text}");
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// `common::open` for a store that exists.
fn open_existing(
    dir: &Path,
    mode: OpenMode,
) -> (
    std::rc::Rc<psinode_native::system_context::SystemContext>,
    SharedDatabase,
) {
    let shared = when_unlocked("open", || {
        SharedDatabase::open(dir, &DatabaseConfig::with_sizes(1 << 30), mode)
    })
    .unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let cache = common::artifacts()
        .as_ref()
        .map(psizam::engine::ArtifactCache::in_directory);
    let wasm_cache = psinode_native::vm_engine::WasmCache::new(128, cache).expect("wasm cache");
    (
        std::rc::Rc::new(psinode_native::system_context::SystemContext::new(
            shared.clone(),
            wasm_cache,
        )),
        shared,
    )
}

/// The programs' library entries, each of which opens the store first.
fn truncate(
    dir: &Path,
    options: truncate_block_log::Options,
) -> Result<truncate_block_log::Truncated, truncate_block_log::Refused> {
    when_unlocked("truncate", || truncate_block_log_dir(dir, options))
}

/// The Rust program's file of a directory.
fn rs_create(dir: &Path, options: Options) -> Vec<u8> {
    rs_try_create(dir, options).unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
}

/// The Rust program's file of a directory, or why it makes none.
fn rs_try_create(dir: &Path, options: Options) -> Result<Vec<u8>, String> {
    let shared = when_unlocked("create", || {
        SharedDatabase::open(
            dir,
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::ReadOnly,
        )
    })
    .unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let mut bytes = Vec::new();
    let made = create_snapshot(&shared, options, &mut bytes).map_err(|failed| failed.0)?;
    assert_eq!(made.bytes, bytes.len() as u64);
    let file = SnapshotFile::parse(&bytes).unwrap();
    assert_eq!(made.rows.values().sum::<u64>() as usize, file.rows.len());
    assert_eq!(
        made.write_only_bytes,
        file.rows
            .iter()
            .filter(|row| row.db == WRITE_ONLY)
            .map(|row| row.value.len() as u64)
            .sum::<u64>()
    );
    assert_write_only_rows_are_the_named_chunks(&dir.display().to_string(), &file);
    Ok(bytes)
}

/// The rows of the write-only database in a file the Rust program made,
/// held to the file's OWN state: one for every chunk its rows of `service`
/// name in the file store's replicated tier and no other, in the order of
/// the keys, each the chunk's bytes (the length its small row gives, the
/// hash that names it), all of them after `service` and before `native`.
///
/// Every file these tests make by the Rust program passes here. So where
/// such a file is compared with one that has no such row (a file of the
/// C++ program, [`without_write_only`]), the rows the comparison leaves
/// out were judged already, against the state and not against the other
/// file, which says nothing of them.
fn assert_write_only_rows_are_the_named_chunks(what: &str, file: &SnapshotFile) {
    use psibase::files_format::{stored_chunk, REPLICATED};
    let store = psibase::services::ipfs::SERVICE.value;
    let prefix = stored_chunk::row_prefix(store);
    let named: Vec<stored_chunk::Row> = file
        .rows
        .iter()
        .filter(|row| row.db == DbId::Service as u32 && row.key.starts_with(&prefix))
        .map(|row| {
            let read = stored_chunk::read_row(&row.value)
                .unwrap_or_else(|| panic!("{what}: a row of the table of chunks is no chunk's"));
            assert_eq!(
                row.key,
                stored_chunk::row_key(store, &read.hash),
                "{what}: a chunk's small row is under the key of another hash"
            );
            read
        })
        .filter(|row| row.tier == REPLICATED)
        .collect();
    let held: Vec<&psinode_difftest::snapshot_file::Row> = file
        .rows
        .iter()
        .filter(|row| row.db == WRITE_ONLY)
        .collect();
    assert_eq!(
        held.iter().map(|row| row.key.clone()).collect::<Vec<_>>(),
        named
            .iter()
            .map(|row| stored_chunk::data_key(store, &row.hash))
            .collect::<Vec<_>>(),
        "{what}: the keys of the file's rows of the write-only database are not those of the chunks its state names, in their order"
    );
    for (row, chunk) in held.iter().zip(&named) {
        assert_eq!(
            (
                row.value.len() as u64,
                stored_chunk::fault(&chunk.hash, &row.value)
            ),
            (u64::from(chunk.size), None),
            "{what}: the bytes under key {} are not that chunk's",
            row.key
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect::<String>()
        );
    }
    // Where they are: after every row of `service`, before every other.
    let mut order: Vec<u32> = file.rows.iter().map(|row| row.db).collect();
    order.dedup();
    assert!(
        order.windows(2).all(|pair| pair[0] < pair[1]),
        "{what}: the file's databases are not each in one run, in the order of their numbers: {order:?}"
    );
}

/// A file without its rows of the write-only database, and how many
/// rows those were (the head of this file: the allowance for the C++
/// programs).
fn without_write_only(bytes: &[u8]) -> (Vec<u8>, usize) {
    let mut file = SnapshotFile::parse(bytes).unwrap();
    let before = file.rows.len();
    file.rows.retain(|row| row.db != WRITE_ONLY);
    let taken = before - file.rows.len();
    (file.to_bytes(), taken)
}

/// The program gives the data of a block only if the node's row under
/// that block's key is that block's data: a file with any other row there
/// would be refused by every loader, so none is made.
#[test]
fn a_row_under_the_key_of_a_blocks_data_that_is_not_its_data_makes_no_file() {
    let Some(corpus) = corpus() else { return };
    let path = corpus.join("cluster/c.light.snapshot");
    let bytes = read_input("c.light.snapshot", std::fs::File::open(&path).unwrap()).unwrap();
    let file = SnapshotFile::parse(&bytes).unwrap();
    let own: Vec<_> = file
        .rows
        .iter()
        .filter(|row| row.db == DbId::NativeSubjective as u32)
        .collect();
    assert_eq!(
        own.len(),
        1,
        "the capture's file has one row of the node's own database"
    );
    let key = own[0].key.clone();
    let row: psibase::BlockDataRow = psibase::exact_pssz(&own[0].value).unwrap();
    let other = {
        let mut id = row.blockId;
        id[31] ^= 1;
        id
    };
    let dir = tempfile::tempdir().unwrap();
    {
        let (system_context, shared) = open(dir.path(), OpenMode::CreateNew);
        let mut notes = Vec::new();
        load_snapshot(&system_context, &bytes, &mut notes).unwrap();
        // as loaded, the directory gives the file again
        let mut again = Vec::new();
        create_snapshot(
            &shared,
            Options {
                blocks: false,
                gzip: false,
            },
            &mut again,
        )
        .unwrap();
        assert_same_file("before the row is changed", &again, &bytes);
        // the row under the key of the block's data becomes the data of
        // another block
        shared
            .kv_put_subjective(
                &shared.create_writer(),
                DbId::NativeSubjective,
                &key,
                &psio::to_pssz(&psibase::BlockDataRow {
                    blockId: other,
                    auxConsensusData: row.auxConsensusData.clone(),
                }),
            )
            .unwrap();
        let mut out = Vec::new();
        let failed = create_snapshot(
            &shared,
            Options {
                blocks: false,
                gzip: false,
            },
            &mut out,
        )
        .unwrap_err();
        assert_eq!(
            failed.0,
            format!(
                "the node's own database has, under the key of a block's data, a row that is not the data of that block: key {}",
                key.iter().map(|b| format!("{b:02X}")).collect::<String>()
            )
        );
    }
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

/// A file the C++ program made NOW against the Rust program's of the same
/// directory: the same file but for the rows of the write-only database,
/// which the C++ program does not write yet. A file of the C++ program
/// that holds such a row fails here: from that day the two are compared
/// whole.
fn assert_same_as_the_cpp_programs(what: &str, ours: &[u8], theirs: &[u8]) {
    let in_theirs = without_write_only(theirs).1;
    assert_eq!(
        in_theirs, 0,
        "{what}: THE C++ PROGRAM'S FILE HOLDS {in_theirs} ROWS OF THE WRITE-ONLY DATABASE: it writes them now. \
         Compare the two files whole (assert_same_file), give the C++ loader the whole file, and take \
         `without_write_only` and the note at the head of this file out"
    );
    assert_same_file(what, &without_write_only(ours).0, theirs);
}

/// A file of the capture against the Rust program's of the same
/// directory. The capture's file is of whichever node the capture was
/// made from: the Rust program's (the same file) or the C++ program's
/// (the same but for the rows of the write-only database, which it has
/// none of). In the second case the comparison cannot see those rows of
/// ours: they are judged where the file was made, against its own state
/// ([`assert_write_only_rows_are_the_named_chunks`], in `rs_try_create`).
fn assert_same_as_the_captures(what: &str, ours: &[u8], theirs: &[u8]) {
    if without_write_only(theirs).1 == 0 {
        assert_same_file(what, &without_write_only(ours).0, theirs);
    } else {
        assert_same_file(what, ours, theirs);
    }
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
    psio::from_pssz::<StatusRow>(&row.value)
        .unwrap()
        .head
        .expect("head")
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
        let ours = rs_create(
            &dir,
            Options {
                blocks,
                gzip: false,
            },
        );
        let theirs = std::fs::read(&path).unwrap();
        assert_same_as_the_captures(&format!("node {node}, {file}"), &ours, &theirs);
        eprintln!(
            "node {node}: {file}: {} bytes, identical to the capture's",
            ours.len()
        );
        compared += 1;
    }
    assert!(compared >= 2);
    // And the C++ program run now, on the same copies (all four forms).
    let Some(cpp) = cpp() else { return };
    for node in ["a", "1"] {
        let dir = node_copy(&kept, node, &scratch.path().join("again"));
        for blocks in [false, true] {
            let theirs = cpp.create(&dir, &scratch.path().join("cpp.snapshot"), blocks);
            let ours = rs_create(
                &dir,
                Options {
                    blocks,
                    gzip: false,
                },
            );
            assert_same_as_the_cpp_programs(
                &format!("node {node}, blocks {blocks}"),
                &ours,
                &theirs,
            );
            eprintln!(
                "node {node}: blocks={blocks}: {} bytes, identical to the C++ program's",
                ours.len()
            );
        }
    }
}

/// The file of a chain that a node ran holds, between its rows of
/// `service` and those of `native`, the bytes of every chunk its own
/// state names in the file store's replicated tier (every app's pages
/// and client plugins are such chunks), in the order of their keys, and
/// no other row of the write-only database: without them a chain started
/// from the file names pages it cannot serve (gofractally/psibase#3522).
/// (The same of a state made by hand, where no capture is needed:
/// `src/create_snapshot.rs`, the tests of the module.)
#[test]
fn the_file_of_a_chain_holds_the_bytes_of_the_replicated_chunks_its_state_names() {
    use psibase::files_format::{stored_chunk, REPLICATED};
    let Some(kept) = kept() else { return };
    let scratch = tempfile::tempdir().unwrap();
    let dir = node_copy(&kept, "a", scratch.path());
    let ipfs = psibase::services::ipfs::SERVICE.value;
    for blocks in [false, true] {
        let bytes = rs_create(
            &dir,
            Options {
                blocks,
                gzip: false,
            },
        );
        let file = SnapshotFile::parse(&bytes).unwrap();
        // The chunks the file's own rows of `service` name in that tier.
        let named: Vec<stored_chunk::Row> = file
            .db(DbId::Service)
            .filter(|row| row.key.starts_with(&stored_chunk::row_prefix(ipfs)))
            .map(|row| stored_chunk::read_row(&row.value).expect("a chunk's small row"))
            .filter(|row| row.tier == REPLICATED)
            .collect();
        assert!(
            !named.is_empty(),
            "the capture's chain keeps no file in the store's replicated tier: nothing is shown"
        );
        // The file's rows of the write-only database are those chunks'
        // bytes, each once, in that order, each of the length its row
        // gives and with the hash that names it.
        let held: Vec<_> = file.db(DbId::WriteOnly).collect();
        assert_eq!(
            held.iter().map(|row| row.key.clone()).collect::<Vec<_>>(),
            named
                .iter()
                .map(|row| stored_chunk::data_key(ipfs, &row.hash))
                .collect::<Vec<_>>(),
            "blocks {blocks}"
        );
        for (row, chunk) in held.iter().zip(&named) {
            assert_eq!(row.value.len(), chunk.size as usize);
            assert_eq!(stored_chunk::fault(&chunk.hash, &row.value), None);
        }
        // Where they are: after every row of `service`, before every row
        // of `native`.
        let first = file.rows.iter().position(|row| row.db == WRITE_ONLY);
        let last = file.rows.iter().rposition(|row| row.db == WRITE_ONLY);
        let (first, last) = (first.unwrap(), last.unwrap());
        assert_eq!(last - first + 1, held.len());
        assert!(file.rows[..first]
            .iter()
            .all(|row| row.db == DbId::Service as u32));
        assert_eq!(file.rows[last + 1].db, DbId::Native as u32);
        eprintln!(
            "blocks={blocks}: {} bytes, of which {} rows of the write-only database with {} bytes",
            bytes.len(),
            held.len(),
            held.iter().map(|row| row.value.len()).sum::<usize>()
        );
    }
}

#[test]
fn the_rust_made_file_loads_in_both_nodes() {
    let Some(kept) = kept() else { return };
    let scratch = tempfile::tempdir().unwrap();
    let dir = node_copy(&kept, "a", scratch.path());
    for blocks in [false, true] {
        let bytes = rs_create(
            &dir,
            Options {
                blocks,
                gzip: false,
            },
        );
        let file = SnapshotFile::parse(&bytes).unwrap();
        let head = file_head(&file);
        // the Rust loader, into a new database
        let target = scratch.path().join(format!("rs-loaded-{blocks}"));
        std::fs::create_dir_all(&target).unwrap();
        {
            let (system_context, _shared) = open(&target, OpenMode::CreateNew);
            let mut notes = Vec::new();
            let loaded = load_snapshot(&system_context, &bytes, &mut notes).unwrap_or_else(|e| {
                panic!("blocks {blocks}: the Rust loader refused the Rust-made file: {e}")
            });
            assert_eq!(loaded.head, head);
            assert_eq!(notes, ["Verified signature"]);
            let chain = ForkDb::new(system_context).unwrap();
            assert_eq!(*chain.get_head_state().block_id(), head.blockId);
            assert_eq!(chain.get_last_snapshot_id().unwrap(), head.blockId);
        }
        // and a snapshot of what was loaded is the file again
        let again = rs_create(
            &target,
            Options {
                blocks,
                gzip: false,
            },
        );
        assert_same_file(
            &format!("blocks {blocks}: loaded and made again"),
            &again,
            &bytes,
        );
        // the C++ loader, into a new directory: the file without its rows
        // of the write-only database, which that loader does not take yet
        // (the head of this file)
        if let Some(cpp) = cpp() {
            let (plain, named) = without_write_only(&bytes);
            let path = scratch.path().join(format!("rs-{blocks}.snapshot"));
            std::fs::write(&path, &plain).unwrap();
            let target = scratch.path().join(format!("cpp-loaded-{blocks}"));
            let (status, text) = cpp.load(&target, &path);
            assert_eq!(
                status,
                Some(0),
                "blocks {blocks}: the C++ load-snapshot refused the Rust-made file: {text}"
            );
            assert!(text.contains("Snapshot successfully loaded"), "{text}");
            // The C++ program's snapshot of what it loaded, and the Rust
            // program's of the same directory.
            let theirs = cpp.create(&target, &scratch.path().join("cpp-again.snapshot"), blocks);
            assert_same_as_the_cpp_programs(
                &format!("blocks {blocks}: loaded by the C++ and made again"),
                &bytes,
                &theirs,
            );
            let ours = rs_try_create(
                &target,
                Options {
                    blocks,
                    gzip: false,
                },
            );
            if named == 0 {
                assert_same_file(
                    &format!("blocks {blocks}: the directory the C++ loaded"),
                    &ours.unwrap(),
                    &bytes,
                );
            } else {
                // What the C++ loader left is a state that names chunks
                // whose bytes the directory does not have: of that the
                // Rust program makes no file, and says which chunk.
                let said = ours.expect_err("a file of a directory without the chunks' bytes");
                assert!(
                    said.starts_with("the state names chunk ")
                        && said.ends_with("and this node does not have its bytes"),
                    "blocks {blocks}: {said}"
                );
            }
            eprintln!("blocks={blocks}: the Rust-made file loads in both, and both make it again");
        }
    }
}

/// With `--blocks` the file has the data of the blocks whose data proves
/// that a change of producers was irreversible, as the file without
/// `--blocks` has: a BFT chain after a change is loaded from either
/// (gofractally/psibase#2505).
#[test]
fn a_file_with_blocks_of_a_bft_chain_after_a_change_has_the_data_of_its_blocks() {
    let Some(corpus) = corpus() else { return };
    let path = corpus.join("cluster/c.light.snapshot");
    let bytes = read_input("c.light.snapshot", std::fs::File::open(&path).unwrap()).unwrap();
    let light = SnapshotFile::parse(&bytes).unwrap();
    let own = |file: &SnapshotFile| -> Vec<(Vec<u8>, Vec<u8>)> {
        file.rows
            .iter()
            .filter(|row| row.db == DbId::NativeSubjective as u32)
            .map(|row| (row.key.clone(), row.value.clone()))
            .collect()
    };
    assert_eq!(
        own(&light).len(),
        1,
        "the capture's file has the data of one block"
    );
    let dir = tempfile::tempdir().unwrap();
    {
        let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
        load_snapshot(&system_context, &bytes, &mut Vec::new()).unwrap();
    }
    let whole = rs_create(
        dir.path(),
        Options {
            blocks: true,
            gzip: false,
        },
    );
    let file = SnapshotFile::parse(&whole).unwrap();
    // And the file loads.
    let again = tempfile::tempdir().unwrap();
    {
        let (system_context, _shared) = open(again.path(), OpenMode::CreateNew);
        load_snapshot(&system_context, &whole, &mut Vec::new())
            .unwrap_or_else(|e| panic!("the file with blocks: {e}"));
    }
    // The same rows of the node's own database, and they are the last
    // rows before the footer, as in the file without `--blocks`.
    assert_eq!(own(&file), own(&light));
    let at = file
        .rows
        .iter()
        .position(|row| row.db == DbId::NativeSubjective as u32)
        .unwrap();
    assert!(
        file.rows[at + 1..]
            .iter()
            .all(|row| row.db == psibase::snapshot::SNAPSHOT_FOOTER_ID),
        "rows after the data of a block"
    );
    // The file without `--blocks` is the capture's, byte for byte.
    assert_same_file(
        "without --blocks",
        &rs_create(
            dir.path(),
            Options {
                blocks: false,
                gzip: false,
            },
        ),
        &bytes,
    );
    assert_same_file(
        "with --blocks, from what the file with blocks left",
        &rs_create(
            again.path(),
            Options {
                blocks: true,
                gzip: false,
            },
        ),
        &whole,
    );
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
        // (not `cluster/g.light.snapshot`: g joined by a peer's snapshot
        // and makes no file while a transfer carries no row of the
        // write-only database; `tests/snapshot.rs` holds its refusal)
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
            load_snapshot(&system_context, &bytes, &mut notes)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        let again = rs_create(
            dir.path(),
            Options {
                blocks,
                gzip: false,
            },
        );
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
    let shared = when_unlocked("log start", || {
        SharedDatabase::open(
            dir,
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::ReadOnly,
        )
    })
    .unwrap();
    let writer = shared.create_writer();
    shared
        .kv_get_subjective(
            &writer,
            LogTruncateRow::DB,
            &psio::to_key(&psibase::log_truncate_key()),
        )
        .unwrap()
        .map(|row| psio::from_pssz::<LogTruncateRow>(&row).unwrap().start)
}

#[test]
fn truncating_the_block_log() {
    let Some(kept) = kept() else { return };
    let scratch = tempfile::tempdir().unwrap();
    let dir = node_copy(&kept, "a", scratch.path());
    let light = Options {
        blocks: false,
        gzip: false,
    };
    let whole = Options {
        blocks: true,
        gzip: false,
    };

    // before
    let light_before = rs_create(&dir, light);
    let whole_before = SnapshotFile::parse(&rs_create(&dir, whole)).unwrap();
    let snapshot = file_head(&whole_before).header.blockNum;
    let blocks_before = blocks_of(&whole_before, BLOCK_LOG);
    let proofs_before = blocks_of(&whole_before, BLOCK_PROOF);
    let headers = blocks_of(&SnapshotFile::parse(&light_before).unwrap(), BLOCK_LOG);
    let first = blocks_before[0];
    assert_eq!(
        blocks_before,
        (first..=snapshot).collect::<Vec<_>>(),
        "the log is whole before"
    );
    assert_eq!(
        log_start(&dir),
        None,
        "a node that synced from genesis has no LogTruncateRow"
    );
    assert!(
        snapshot > first + 20,
        "the capture is long enough to truncate"
    );

    // refused: above the newest signed snapshot; nothing changes
    let refused = truncate(
        &dir,
        truncate_block_log::Options {
            start: Some(snapshot + 1),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(
        refused.0.contains(&format!(
            "above the newest signed snapshot (block {snapshot})"
        )),
        "{refused}"
    );
    assert_eq!(log_start(&dir), None);

    // a dry run says what would be done and changes nothing
    let start = snapshot - 10;
    let options = truncate_block_log::Options {
        start: Some(start),
        ..Default::default()
    };
    let planned = truncate(
        &dir,
        truncate_block_log::Options {
            dry_run: true,
            ..options
        },
    )
    .unwrap();
    assert!(planned.changed() && planned.dry_run);
    assert_eq!(log_start(&dir), None);
    assert_same_file("after a dry run", &rs_create(&dir, light), &light_before);
    assert_eq!(
        blocks_of(
            &SnapshotFile::parse(&rs_create(&dir, whole)).unwrap(),
            BLOCK_LOG
        ),
        blocks_before
    );

    // truncated
    let done = truncate(&dir, options).unwrap();
    eprintln!("{}", done.summary());
    assert_eq!(
        (done.old_start, done.new_start, done.snapshot),
        (first, start, snapshot)
    );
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
    assert!(
        kept_headers.windows(2).all(|w| w[0] < w[1]) && kept_headers.iter().all(|n| *n < start)
    );
    for num in headers.iter().filter(|n| **n < start) {
        assert!(
            kept_headers.contains(num),
            "block {num}, which the snapshot file holds, is kept"
        );
    }
    assert!(
        kept_headers.len() < (start - first) as usize / 2,
        "most of the log below the start is removed"
    );
    assert_eq!(
        done.blocks_removed as usize,
        (first..start).filter(|n| !kept_headers.contains(n)).count()
    );

    // the block log after: the headers a snapshot needs, then every block
    // from `start`
    let whole_after = SnapshotFile::parse(&rs_create(&dir, whole)).unwrap();
    let expected: Vec<u32> = kept_headers
        .iter()
        .copied()
        .chain(start..=snapshot)
        .collect();
    assert_eq!(blocks_of(&whole_after, BLOCK_LOG), expected);
    for row in whole_after.rows.iter().filter(|r| r.db == BLOCK_LOG) {
        let num = u32::from_be_bytes(row.key[..].try_into().unwrap());
        let before = whole_before
            .rows
            .iter()
            .find(|r| r.db == BLOCK_LOG && r.key == row.key)
            .unwrap();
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
        let rows = |file: &SnapshotFile| {
            file.rows
                .iter()
                .filter(|r| r.db == db)
                .cloned()
                .collect::<Vec<_>>()
        };
        assert!(
            rows(&whole_after) == rows(&whole_before),
            "database {db} is as it was"
        );
    }

    // guarantee 2: the snapshot without the block log is the same file
    assert_same_file(
        "the snapshot after truncation",
        &rs_create(&dir, light),
        &light_before,
    );

    // the node opens the store and knows where its log starts
    {
        let (system_context, _shared) = open_existing(&dir, OpenMode::ReadWrite);
        let chain = ForkDb::new(system_context).unwrap();
        assert_eq!(chain.get_log_start(), start);
        // The bound the tool took for the last irreversible block is not
        // above the block the node walks back to when it starts, and the
        // log holds every block from there.
        assert!(done.new_start <= done.irreversible, "{done:?}");
        assert!(
            done.irreversible <= chain.commit_index(),
            "{done:?}: the node starts at {}",
            chain.commit_index()
        );
        // (the head is past the snapshot: the capture ran on)
        assert_eq!(chain.get_head_state().block_num(), done.head);
        assert!(done.head >= snapshot);
        assert_eq!(
            psibase::get_block_num(&chain.get_last_snapshot_id().unwrap()),
            snapshot
        );
    }

    // again: nothing to do; lower: nothing to do; the log never grows back
    for again in [Some(start), Some(first), None] {
        let again = truncate(
            &dir,
            truncate_block_log::Options {
                start: again.filter(|n| *n <= start),
                ..Default::default()
            },
        );
        match again {
            Ok(result) if result.new_start == start => assert!(!result.changed()),
            // (no `--start`: up to the snapshot block, which is
            // irreversible in this capture)
            Ok(result) => {
                assert!(result.irreversible >= snapshot, "{result:?}");
                assert_eq!((result.old_start, result.new_start), (start, snapshot))
            }
            Err(refused) => panic!("{refused}"),
        }
    }
    assert_eq!(log_start(&dir), Some(snapshot));
    assert_same_file(
        "the snapshot after the second truncation",
        &rs_create(&dir, light),
        &light_before,
    );
    let verified = when_unlocked("verify", || psinode::verify_store::verify_store(&dir)).unwrap();
    eprintln!("{}", verified.summary());
    assert_eq!(verified.head, done.head);

    // The C++ programs on the truncated directory: the same snapshot as
    // before, and `--blocks` as the Rust program writes it; that file
    // loads into a new C++ directory.
    if let Some(cpp) = cpp() {
        let theirs = cpp.create(&dir, &scratch.path().join("cpp-light.snapshot"), false);
        assert_same_as_the_cpp_programs(
            "the C++ create-snapshot of the truncated directory",
            &light_before,
            &theirs,
        );
        let path = scratch.path().join("cpp-whole.snapshot");
        let theirs = cpp.create(&dir, &path, true);
        assert_same_as_the_cpp_programs(
            "the C++ create-snapshot --blocks of the truncated directory",
            &rs_create(&dir, whole),
            &theirs,
        );
        let (status, text) = cpp.load(&scratch.path().join("cpp-loaded"), &path);
        assert_eq!(
            status,
            Some(0),
            "the C++ load-snapshot of the truncated node's file: {text}"
        );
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
        let shared = when_unlocked("open", || {
            SharedDatabase::open(
                &dir,
                &DatabaseConfig::with_sizes(1 << 27),
                OpenMode::ReadWrite,
            )
        })
        .unwrap();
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
            shared
                .kv_remove_subjective(&writer, DbId::NativeSubjective, &key)
                .unwrap();
        }
    }
    let shared = when_unlocked("open", || {
        SharedDatabase::open(
            &dir,
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::ReadOnly,
        )
    })
    .unwrap();
    let mut bytes = Vec::new();
    let failed = create_snapshot(&shared, Options::default(), &mut bytes).unwrap_err();
    assert_eq!(failed.0, "No verified snapshot available");
    assert!(bytes.is_empty(), "nothing was written");
    drop(shared);
    let refused = truncate(&dir, truncate_block_log::Options::default()).unwrap_err();
    assert!(
        refused.0.starts_with("No verified snapshot available"),
        "{refused}"
    );
    assert_eq!(log_start(&dir), None);

    // The program: status 1, the C++ program's line, and the file that was
    // there is as it was.
    let target = scratch.path().join("old.snapshot");
    std::fs::write(&target, b"what was there").unwrap();
    let output = run_when_unlocked(|| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_psinode-rs-create-snapshot"));
        command.arg(&dir).arg(&target);
        command
    });
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr).trim(),
        "No verified snapshot available"
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"what was there");
    assert_eq!(
        std::fs::read_dir(scratch.path()).unwrap().count(),
        2,
        "no partial file is left"
    );
    if let Some(cpp) = cpp() {
        let (status, text) = cpp.run(
            &cpp.create,
            &[dir.as_ref(), scratch.path().join("cpp.snapshot").as_ref()],
        );
        assert_eq!(status, Some(1), "{text}");
        assert!(text.contains("No verified snapshot available"), "{text}");
    }
    let output = run_when_unlocked(|| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_psinode-rs-truncate-block-log"));
        command.arg(&dir);
        command
    });
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("No verified snapshot available"));
}

#[test]
fn the_programs_command_lines() {
    let create = env!("CARGO_BIN_EXE_psinode-rs-create-snapshot");
    let run = |program: &str, args: &[&str]| {
        let output = Command::new(program).args(args).output().unwrap();
        assert!(
            output.stdout.is_empty(),
            "{args:?}: nothing goes to standard output"
        );
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    let usage = "Usage: psinode-rs-create-snapshot [-b] [-z] DATABASE SNAPSHOT-FILE\n";
    assert_eq!(run(create, &[]), (Some(2), usage.to_string()));
    assert_eq!(run(create, &["only-one"]), (Some(2), usage.to_string()));
    assert_eq!(
        run(create, &["--nonsense", "a", "b"]),
        (Some(2), usage.to_string())
    );
    let (status, text) = run(create, &["--help"]);
    assert_eq!(status, Some(2));
    assert!(text.starts_with(usage) && text.contains("--blocks") && text.contains("--gzip"));
    assert!(
        !text.contains("--sign"),
        "the option that is not ported is not offered"
    );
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
        assert!(
            text.contains("does not sign") && text.contains("private key"),
            "{args:?}: {text}"
        );
    }
    // a directory that is not a database: status 1, and no file
    let scratch = tempfile::tempdir().unwrap();
    let target = scratch.path().join("out.snapshot");
    let (status, text) = run(
        create,
        &[
            scratch.path().join("no-such-node").to_str().unwrap(),
            target.to_str().unwrap(),
        ],
    );
    assert_eq!(status, Some(1), "{text}");
    assert!(!target.exists());

    let truncate = env!("CARGO_BIN_EXE_psinode-rs-truncate-block-log");
    let (status, text) = run(truncate, &[]);
    assert_eq!(status, Some(2));
    assert!(text.starts_with(
        "Usage: psinode-rs-truncate-block-log [--start BLOCK] [--dry-run] DATABASE\n"
    ));
    assert_eq!(run(truncate, &["--start", "x", "db"]).0, Some(2));
    assert_eq!(run(truncate, &["--start"]).0, Some(2));
    assert_eq!(run(truncate, &["--force", "db"]).0, Some(2));
    assert_eq!(
        run(
            truncate,
            &[
                "--dry-run",
                scratch.path().join("no-such-node").to_str().unwrap()
            ]
        )
        .0,
        Some(1)
    );

    let verify = env!("CARGO_BIN_EXE_psinode-rs-verify-store");
    assert_eq!(run(verify, &[]).0, Some(2));
    assert_eq!(
        run(
            verify,
            &[scratch.path().join("no-such-node").to_str().unwrap()]
        )
        .0,
        Some(1)
    );
}

#[test]
fn the_program_writes_the_file_and_gzip_inflates_to_it() {
    let Some(kept) = kept() else { return };
    let scratch = tempfile::tempdir().unwrap();
    let dir = node_copy(&kept, "a", scratch.path());
    let expected = rs_create(&dir, Options::default());
    let create = env!("CARGO_BIN_EXE_psinode-rs-create-snapshot");
    let plain = scratch.path().join("plain.snapshot");
    let output = run_when_unlocked(|| {
        let mut command = Command::new(create);
        command.arg(&dir).arg(&plain);
        command
    });
    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(text.starts_with("Snapshot of block "), "{text}");
    assert!(!text.contains("Warning"), "{text}");
    assert_same_file(
        "the program's file",
        &std::fs::read(&plain).unwrap(),
        &expected,
    );

    let zipped = scratch.path().join("zipped.snapshot");
    let output = run_when_unlocked(|| {
        let mut command = Command::new(create);
        command.args(["-z"]).arg(&dir).arg(&zipped);
        command
    });
    assert_eq!(output.status.code(), Some(0));
    let compressed = std::fs::read(&zipped).unwrap();
    assert_eq!(&compressed[..4], &[0x1f, 0x8b, 8, 0]);
    assert!(compressed.len() < expected.len());
    let inflated = read_input("zipped", &compressed[..]).unwrap();
    assert_same_file("the gzip file, inflated", &inflated, &expected);

    // to standard output
    let output = run_when_unlocked(|| {
        let mut command = Command::new(create);
        command.arg(&dir).arg("-");
        command
    });
    assert_eq!(output.status.code(), Some(0));
    assert_same_file("standard output", &output.stdout, &expected);

    // `-bz` together
    let both = scratch.path().join("both.snapshot");
    let output = run_when_unlocked(|| {
        let mut command = Command::new(create);
        command.arg("-bz").arg(&dir).arg(&both);
        command
    });
    assert_eq!(output.status.code(), Some(0));
    let inflated = read_input("both", &std::fs::read(&both).unwrap()[..]).unwrap();
    assert_same_file(
        "-bz",
        &inflated,
        &rs_create(
            &dir,
            Options {
                blocks: true,
                gzip: false,
            },
        ),
    );
    // nothing else was left beside the files
    let mut names: Vec<String> = std::fs::read_dir(scratch.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "both.snapshot",
            "node-a",
            "plain.snapshot",
            "zipped.snapshot"
        ]
    );

    // The C++ program's gzip of the same directory inflates to the same
    // bytes (the compressed bytes are another deflate's).
    if let Some(cpp) = cpp() {
        let path = scratch.path().join("cpp.snapshot.gz");
        let (status, text) = cpp.run(
            &cpp.create,
            &["--gzip".as_ref(), dir.as_ref(), path.as_ref()],
        );
        assert_eq!(status, Some(0), "{text}");
        let theirs = std::fs::read(&path).unwrap();
        assert_eq!(&theirs[..10], &compressed[..10], "the gzip header");
        assert_same_as_the_cpp_programs(
            "the C++ gzip, inflated",
            &expected,
            &read_input("cpp", &theirs[..]).unwrap(),
        );
    }
}

/// The program killed in the middle (it aborts itself at a named point, as
/// a `kill -9` there would end it): after the row is written, after the
/// first stored state is rewritten, and after the head's state is stored
/// but before the head is published. The store was not closed, so the
/// program refuses it until a node has opened (and so recovered) it; the
/// node then knows where its log starts, the snapshot file is the same
/// file, and the program run again finishes the truncation.
#[test]
fn a_truncation_killed_in_the_middle_is_finished_by_the_next_run() {
    let Some(kept) = kept() else { return };
    let program = env!("CARGO_BIN_EXE_psinode-rs-truncate-block-log");
    for point in ["row", "state:1", "head"] {
        let scratch = tempfile::tempdir().unwrap();
        let dir = node_copy(&kept, "a", scratch.path());
        let light = Options {
            blocks: false,
            gzip: false,
        };
        let whole = Options {
            blocks: true,
            gzip: false,
        };
        let light_before = rs_create(&dir, light);
        let before = SnapshotFile::parse(&rs_create(&dir, whole)).unwrap();
        let snapshot = file_head(&before).header.blockNum;
        let blocks_before = blocks_of(&before, BLOCK_LOG);
        let start = snapshot - 10;

        let killed = run_when_unlocked(|| {
            let mut command = Command::new(program);
            command
                .args(["--start", &start.to_string()])
                .arg(&dir)
                .env("PSINODE_RS_TRUNCATE_ABORT_AFTER", point);
            command
        });
        assert!(
            killed.status.code().is_none(),
            "{point}: the program was ended by a signal: {:?}",
            killed.status
        );
        // Not closed: refused, with what to do.
        let refused = Command::new(program).arg(&dir).output().unwrap();
        assert_eq!(refused.status.code(), Some(1), "{point}");
        assert!(
            String::from_utf8_lossy(&refused.stderr).contains("was not shut down cleanly"),
            "{point}: {}",
            String::from_utf8_lossy(&refused.stderr)
        );
        // A node opens it: recovered, and it knows where its log starts.
        let head = {
            let (system_context, _shared) = open_existing(&dir, OpenMode::Resize);
            let chain = ForkDb::new(system_context).unwrap();
            assert_eq!(
                chain.get_log_start(),
                start,
                "{point}: the row was written first"
            );
            assert_eq!(
                psibase::get_block_num(&chain.get_last_snapshot_id().unwrap()),
                snapshot
            );
            chain.get_head_state().block_num()
        };
        // What a snapshot needs is all there, whichever states were
        // rewritten: the same file.
        assert_same_file(
            &format!("{point}: the snapshot after the kill"),
            &rs_create(&dir, light),
            &light_before,
        );
        let between = blocks_of(
            &SnapshotFile::parse(&rs_create(&dir, whole)).unwrap(),
            BLOCK_LOG,
        );
        assert!(
            between == blocks_before
                || between.iter().filter(|n| **n >= start).count()
                    == (snapshot - start + 1) as usize,
            "{point}: every block from the start is in the log"
        );
        // The next run finishes.
        let finished = run_when_unlocked(|| {
            let mut command = Command::new(program);
            command.args(["--start", &start.to_string()]).arg(&dir);
            command
        });
        let text = String::from_utf8_lossy(&finished.stderr).into_owned();
        assert_eq!(finished.status.code(), Some(0), "{point}: {text}");
        // In the v2 store layout the head is its entry in the fork database:
        // a run that was ended after it stored the head's state (the last
        // one) had nothing left to do but name the same block the head
        // again, so the next run finds the log already where it was asked
        // to start.
        if point == "head" {
            assert!(
                text.starts_with("Nothing to truncate: the block log starts at block"),
                "{point}: {text}"
            );
        } else {
            assert!(
                text.starts_with("Truncated the block log: it starts at block"),
                "{point}: {text}"
            );
        }
        let after = SnapshotFile::parse(&rs_create(&dir, whole)).unwrap();
        let log = blocks_of(&after, BLOCK_LOG);
        assert_eq!(
            log.iter()
                .copied()
                .filter(|n| *n >= start)
                .collect::<Vec<_>>(),
            (start..=snapshot).collect::<Vec<_>>(),
            "{point}"
        );
        assert!(
            log.iter().filter(|n| **n < start).count() < 20,
            "{point}: {log:?}"
        );
        assert_same_file(
            &format!("{point}: the snapshot after the second run"),
            &rs_create(&dir, light),
            &light_before,
        );
        let again = run_when_unlocked(|| {
            let mut command = Command::new(program);
            command.args(["--start", &start.to_string()]).arg(&dir);
            command
        });
        assert!(
            String::from_utf8_lossy(&again.stderr).starts_with("Nothing to truncate"),
            "{point}"
        );
        let verified =
            when_unlocked("verify", || psinode::verify_store::verify_store(&dir)).unwrap();
        assert_eq!(verified.head, head, "{point}");
        eprintln!(
            "{point}: killed, recovered by an open, finished by the next run; {}",
            verified.summary()
        );
    }
}
