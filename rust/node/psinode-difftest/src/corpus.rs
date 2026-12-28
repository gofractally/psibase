//! Where the fixtures are.
//!
//! Two places hold the same kinds of file:
//!
//! * `rust/node/psinode-difftest/fixtures/`: small, stored in the repository. A
//!   reduction of one capture: large rows and large messages are left out
//!   (see `capture/capture_chain.py --reduce` and `NOTES.md`).
//! * a full capture, in a directory named by the environment variable
//!   `PSINODE_DIFFTEST_CORPUS`, made on demand by `capture/capture_chain.py`.
//!   Tens to hundreds of megabytes; never stored.
//!
//! A directory holds any number of `*.snapshot[.gz]` (snapshot files,
//! fixture F1), `*.p2pcap[.gz]` (peer recordings, fixture F2) and
//! `*.statedump[.gz]` (the native databases of a stopped node), in
//! subdirectories by scenario.

use std::path::{Path, PathBuf};

pub fn stored_fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

/// `PSINODE_REQUIRE=1` (CI): a test whose input is missing fails instead
/// of passing without it.
pub fn required() -> bool {
    std::env::var_os("PSINODE_REQUIRE").is_some_and(|v| v == "1")
}

/// `PSINODE_NO_CPP_PROGRAMS=1`: the build holds no program written in C++
/// (CMake: `PSIBASE_BUILD_CPP_NODE` is OFF, and the test entry sets the
/// variable). The part of a test that runs such a program is then not run,
/// under `PSINODE_REQUIRE=1` too, and it is not passed over in silence:
/// this writes one line that names the test and `what` it leaves out. The
/// line goes straight to standard error, which the test harness does not
/// keep back as it keeps back the `eprintln!` of a test that passes.
pub fn no_cpp_programs(what: &str) -> bool {
    if !std::env::var_os("PSINODE_NO_CPP_PROGRAMS").is_some_and(|v| v == "1") {
        return false;
    }
    use std::io::Write;
    let line = format!(
        "NOT RUN in {}: {what}: the programs written in C++ are not built \
         (PSINODE_NO_CPP_PROGRAMS=1; CMake: PSIBASE_BUILD_CPP_NODE is OFF)\n",
        std::thread::current().name().unwrap_or("a test"),
    );
    let _ = std::io::stderr().write_all(line.as_bytes());
    true
}

/// The full capture, if the environment names one. Under
/// `PSINODE_REQUIRE=1` there must be one: every test that would run on the
/// stored fixtures alone panics here instead.
pub fn full_corpus() -> Option<PathBuf> {
    let corpus = std::env::var_os("PSINODE_DIFFTEST_CORPUS")
        .map(PathBuf::from)
        .filter(|p| p.is_dir());
    if corpus.is_none() && required() {
        panic!(
            "PSINODE_REQUIRE=1: the full capture is missing; PSINODE_DIFFTEST_CORPUS must name the directory \
             capture_chain.py wrote (it is {:?})",
            std::env::var_os("PSINODE_DIFFTEST_CORPUS")
        );
    }
    corpus
}

/// The directories to test against: the stored fixtures, and the full
/// capture when there is one.
pub fn roots() -> Vec<PathBuf> {
    let mut roots = vec![stored_fixtures()];
    roots.extend(full_corpus());
    roots
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn with_suffix(root: &Path, suffixes: &[&str]) -> Vec<PathBuf> {
    let mut all = Vec::new();
    walk(root, &mut all);
    all.retain(|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        suffixes.iter().any(|s| name.ends_with(s))
    });
    all
}

pub fn snapshot_files(root: &Path) -> Vec<PathBuf> {
    with_suffix(root, &[".snapshot", ".snapshot.gz"])
}

/// Dumps of a node's native databases made by `state-dump` under the C++
/// `psitest`: `native`, `prevAuthServices` and `nativeSubjective` rows in
/// the row format of a snapshot file, without a footer.
pub fn state_dumps(root: &Path) -> Vec<PathBuf> {
    with_suffix(root, &[".statedump", ".statedump.gz"])
}

pub fn p2p_recordings(root: &Path) -> Vec<PathBuf> {
    with_suffix(root, &[".p2pcap", ".p2pcap.gz"])
}
