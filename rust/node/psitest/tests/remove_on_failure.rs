//! `removeOnFailure` of the tester (`psitest-chain/src/host.rs`): what a program
//! made at a path it named is removed when the program does not end with
//! success, and kept when it does.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn data(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("\\{b:02x}")).collect()
}

/// How the program ends once it has made its chains.
#[derive(Clone, Copy, Debug)]
enum End {
    Returns,
    Exits(i32),
    Traps,
}

/// A program that names each path and then makes a chain at it (the last
/// path only when `open_last`), and ends as told.
fn module(paths: &[&Path], open_last: bool, end: End) -> String {
    let mut wat = String::from(
        r#"(module
  (import "psibase" "removeOnFailure" (func $remove (param i32 i32)))
  (import "psibase" "openChain" (func $open (param i32 i32 i32 i64 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") 2)
  ;; 64: the four sizes of a new database
  (data (i32.const 64) "\00\00\00\08\00\00\00\00\00\00\00\08\00\00\00\00\00\00\00\08\00\00\00\00\00\00\00\08\00\00\00\00")
"#,
    );
    let mut at = 1024usize;
    let mut places = Vec::new();
    for path in paths {
        let bytes = path.to_str().unwrap().as_bytes();
        wat.push_str(&format!("  (data (i32.const {at}) \"{}\")\n", data(bytes)));
        places.push((at, bytes.len()));
        at += bytes.len() + 16;
    }
    assert!(at < 2 * 65536);
    wat.push_str("  (func (export \"_start\")\n");
    for (at, len) in &places {
        wat.push_str(&format!(
            "    (call $remove (i32.const {at}) (i32.const {len}))\n"
        ));
    }
    for (i, (at, len)) in places.iter().enumerate() {
        if i + 1 == places.len() && !open_last {
            continue;
        }
        // create, read and write
        wat.push_str(&format!(
            "    (drop (call $open (i32.const {at}) (i32.const {len}) (i32.const 1) (i64.const 66) (i32.const 64)))\n"
        ));
    }
    match end {
        End::Returns => {}
        End::Exits(code) => wat.push_str(&format!("    (call $exit (i32.const {code}))\n")),
        End::Traps => wat.push_str("    (unreachable)\n"),
    }
    wat.push_str("  )\n)\n");
    wat
}

fn psitest(module: &Path) -> (i32, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_psitestr"))
        .arg(module)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .env_remove("PSITEST_TIMEOUT")
        .env_remove("PSITEST_DEBUG_MODULE")
        .spawn()
        .expect("psitestr starts");
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    (child.wait().unwrap().code().unwrap_or(-1), stderr)
}

/// A new directory of this test; removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir =
            std::env::temp_dir().join(format!("psitest-remove-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

struct Places {
    _scratch: Scratch,
    /// Not there before the program.
    absent: PathBuf,
    /// There before, with the file `kept` and the directory `kept-too`.
    there: PathBuf,
    /// Not there before, and the program makes nothing at it.
    unused: PathBuf,
    wat: PathBuf,
}

fn run(end: End) -> (i32, Places) {
    let scratch = Scratch::new(&format!("{end:?}").replace(['(', ')'], "-"));
    let absent = scratch.path().join("absent");
    let there = scratch.path().join("there");
    let unused = scratch.path().join("unused");
    std::fs::create_dir(&there).unwrap();
    std::fs::write(there.join("kept"), b"as it was").unwrap();
    std::fs::create_dir(there.join("kept-too")).unwrap();
    std::fs::write(there.join("kept-too").join("inside"), b"x").unwrap();
    let wat = scratch.path().join("program.wat");
    std::fs::write(&wat, module(&[&absent, &there, &unused], false, end)).unwrap();
    let (status, stderr) = psitest(&wat);
    eprintln!("{end:?}: status {status}: {stderr}");
    (
        status,
        Places {
            _scratch: scratch,
            absent,
            there,
            unused,
            wat,
        },
    )
}

fn assert_removed(what: &str, places: &Places) {
    assert!(
        !places.absent.exists(),
        "{what}: the path that was not there is there"
    );
    assert!(!places.unused.exists(), "{what}");
    assert_eq!(names(&places.there), ["kept", "kept-too"], "{what}");
    assert_eq!(
        std::fs::read(places.there.join("kept")).unwrap(),
        b"as it was",
        "{what}"
    );
    assert_eq!(names(&places.there.join("kept-too")), ["inside"], "{what}");
    assert!(
        places.wat.exists(),
        "{what}: a path that was not asked for is gone"
    );
}

fn assert_kept(what: &str, places: &Places) {
    assert!(
        !names(&places.absent).is_empty(),
        "{what}: no chain at the path that was not there"
    );
    let there = names(&places.there);
    assert!(
        there.len() > 2 && there.contains(&"kept".to_string()),
        "{what}: {there:?}"
    );
    assert!(!places.unused.exists(), "{what}");
}

#[test]
fn what_a_program_made_is_removed_when_it_does_not_end_with_success() {
    let (status, places) = run(End::Exits(1));
    assert_eq!(status, 1);
    assert_removed("exit 1", &places);
    let (status, places) = run(End::Exits(3));
    assert_eq!(status, 3);
    assert_removed("exit 3", &places);
    let (status, places) = run(End::Traps);
    assert_ne!(status, 0);
    assert_removed("a trap", &places);
}

#[test]
fn what_a_program_made_is_kept_when_it_ends_with_success() {
    let (status, places) = run(End::Returns);
    assert_eq!(status, 0);
    assert_kept("the start function returned", &places);
    let (status, places) = run(End::Exits(0));
    assert_eq!(status, 0);
    assert_kept("exit 0", &places);
}

/// The control: without the call, a program that fails leaves its chain.
#[test]
fn a_path_that_was_not_named_is_left() {
    let scratch = Scratch::new("control");
    let named = scratch.path().join("named");
    let other = scratch.path().join("other");
    let wat = scratch.path().join("program.wat");
    // `other` is opened by a second program that names nothing.
    std::fs::write(&wat, module(&[&named], true, End::Exits(1))).unwrap();
    assert_eq!(psitest(&wat).0, 1);
    assert!(!named.exists());
    let text = module(&[&other], true, End::Exits(1)).replace("(call $remove", "(call $none");
    let text = text.replace("  (memory", "  (func $none (param i32 i32))\n  (memory");
    std::fs::write(&wat, text).unwrap();
    assert_eq!(psitest(&wat).0, 1);
    assert!(
        !names(&other).is_empty(),
        "a chain at a path that was not named is gone"
    );
}
