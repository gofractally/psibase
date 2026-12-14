//! The differential test: every case of the corpus run on this crate, and
//! the result compared, line for line, with what the C++ reference printed
//! for the same case (`cpp-reference/vm-reference`: the C++ node's admission,
//! psizam's wasmtime backend header, and the shim the C++ node links).
//!
//! `cargo test` compares with recorded reference output
//! (`tests/engine-data/recorded/<group>.txt`). The `live_reference` test runs the
//! reference itself:
//!
//! ```text
//! cpp-reference/build.sh
//! PSINODE_VM_REFERENCE=$PWD/cpp-reference/build/vm-reference \
//!   cargo test --test differential -- --ignored live_reference --nocapture
//! ```
//!
//! With `PSINODE_VM_RECORD=1` it also rewrites the recorded output from what
//! the reference says. `PSINODE_VM_MODULES=dir[:dir...]` adds the group
//! `services`: every `.wasm` directly in those directories (a psibase build
//! tree), admitted as a service, compiled and instantiated, never called.
//! Under `PSINODE_REQUIRE=1` (CI) `recorded_services` fails when the variable
//! names no module.

use psizam::engine::testing::{fnv, run_scenario};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

struct Case {
    group: String,
    /// The line as written, which is also its name in the recorded output.
    line: String,
    options: Vec<String>,
    module: String,
    steps: Vec<String>,
}

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

// Nothing here may hang: a scenario that is not interrupted would never
// return. The whole test process ends after this long, loudly.
fn watchdog() {
    static START: Once = Once::new();
    START.call_once(|| {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(900));
            eprintln!("psinode-vm differential test: still running after 900 s; aborting");
            std::process::abort();
        });
    });
}

fn parse_cases(text: &str, cases: &mut Vec<Case>) {
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split(" | ").collect();
        assert_eq!(parts.len(), 4, "bad case: {line}");
        let words = |text: &str| text.split_whitespace().map(str::to_string).collect();
        cases.push(Case {
            group: parts[0].to_string(),
            line: line.to_string(),
            options: words(parts[1]),
            module: parts[2].to_string(),
            steps: words(parts[3]),
        });
    }
}

fn corpus_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for file in ["cases.txt", "generated-cases.txt"] {
        let text = std::fs::read_to_string(crate_dir().join("tests/corpus").join(file)).unwrap();
        parse_cases(&text, &mut cases);
    }
    cases
}

/// The service modules of a build tree: one case each, named by the file's
/// name and the hash of its bytes, so that a recorded result is only ever
/// compared with the module it was recorded for.
fn service_cases() -> Vec<(Case, PathBuf)> {
    let Ok(dirs) = std::env::var("PSINODE_VM_MODULES") else {
        return Vec::new();
    };
    let mut files = BTreeMap::new();
    for dir in dirs.split(':').filter(|d| !d.is_empty()) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "wasm") {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                files.entry(name).or_insert(path);
            }
        }
    }
    files
        .into_iter()
        .map(|(name, path)| {
            let bytes = std::fs::read(&path).unwrap();
            let line = format!(
                "services | --mode service | {name}@{} | memory init-budget",
                fnv(bytes)
            );
            let mut cases = Vec::new();
            parse_cases(&line, &mut cases);
            (cases.pop().unwrap(), path)
        })
        .collect()
}

/// The module of a case as a file of binary wasm.
fn module_file(module: &str) -> PathBuf {
    static ASSEMBLED: Mutex<BTreeMap<String, PathBuf>> = Mutex::new(BTreeMap::new());
    let mut assembled = ASSEMBLED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(path) = assembled.get(module) {
        return path.clone();
    }
    let source = crate_dir().join("tests/corpus").join(module);
    let wasm = wat::parse_file(&source).unwrap_or_else(|e| panic!("{module}: {e}"));
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("psinode-vm-corpus");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(Path::new(module).with_extension("wasm"));
    // Written beside its place and moved there: test binaries run at once.
    let temporary = dir.join(format!("{module}.{}.tmp", std::process::id()));
    std::fs::write(&temporary, wasm).unwrap();
    std::fs::rename(&temporary, &path).unwrap();
    assembled.insert(module.to_string(), path.clone());
    path
}

fn arguments(case: &Case, file: &Path) -> Vec<String> {
    let mut args = case.options.clone();
    args.push(file.to_string_lossy().into_owned());
    args.extend(case.steps.iter().cloned());
    args
}

fn run_rust(case: &Case, file: &Path) -> String {
    match run_scenario(&arguments(case, file)) {
        Ok(text) => text,
        Err(e) => format!("RUNNER ERROR {e}\n"),
    }
}

fn run_reference(reference: &Path, case: &Case, file: &Path) -> String {
    let mut child = Command::new(reference)
        .args(arguments(case, file))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{}: {e}", reference.display()));
    // Read on other threads, so that a full pipe cannot stall the child.
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let out = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = std::io::Read::read_to_string(&mut stdout, &mut text);
        text
    });
    let err = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = std::io::Read::read_to_string(&mut stderr, &mut text);
        text
    });
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if started.elapsed() > Duration::from_secs(120) {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    let mut text = out.join().unwrap();
    let errors = err.join().unwrap();
    match status {
        None => text += "REFERENCE TIMED OUT\n",
        Some(status) if !status.success() => {
            text += &format!("REFERENCE FAILED {status} {}\n", errors.trim());
        }
        Some(_) => {}
    }
    text
}

fn recorded_path(group: &str) -> PathBuf {
    crate_dir().join(format!("tests/engine-data/recorded/{group}.txt"))
}

/// The recorded reference output of a group: case line to output.
fn recorded(group: &str) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(recorded_path(group))
        .unwrap_or_else(|e| panic!("no recorded reference output for {group}: {e}"));
    let mut blocks = BTreeMap::new();
    let mut current: Option<(String, String)> = None;
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("### ") {
            if let Some((name, output)) = current.take() {
                blocks.insert(name, output);
            }
            current = Some((name.to_string(), String::new()));
        } else if let Some((_, output)) = current.as_mut() {
            output.push_str(line);
            output.push('\n');
        }
    }
    if let Some((name, output)) = current {
        blocks.insert(name, output);
    }
    blocks
}

/// In the group `native-stack` the native stack, not the stack budget, ends
/// the recursion (the undercounted function shape of psizam::admission's
/// NOTES.md 5.1). How deep it gets then depends on native frame sizes, down
/// to how each build of the engine was compiled; the C++ reference and this
/// crate were seen one frame apart. Everything but the depth is compared.
const NATIVE_STACK: &str = "native-stack";

fn depths(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| line.strip_prefix("call:depth -> ok i32:"))
        .map(str::to_string)
        .collect()
}

fn without_depths(output: &str) -> String {
    output
        .lines()
        .map(|line| {
            if line.starts_with("call:depth -> ok i32:") {
                "call:depth -> ok i32:(native)"
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether this crate's output is the reference's, for a case of `group`.
fn agrees(group: &str, reference: &str, rust: &str) -> bool {
    if group == NATIVE_STACK {
        let (a, b) = (depths(reference), depths(rust));
        if a != b {
            println!("  {NATIVE_STACK}: depths differ: reference {a:?}, rust {b:?}");
        }
        without_depths(reference) == without_depths(rust)
    } else {
        reference == rust
    }
}

/// The first line on which two outputs differ.
fn first_difference(reference: &str, rust: &str) -> String {
    let mut a = reference.lines();
    let mut b = rust.lines();
    loop {
        match (a.next(), b.next()) {
            (None, None) => return "(equal)".into(),
            (x, y) if x == y => continue,
            (x, y) => {
                let cut = |line: Option<&str>| match line {
                    Some(line) => line.chars().take(300).collect::<String>(),
                    None => "(nothing)".into(),
                };
                return format!("reference: {}\n       rust: {}", cut(x), cut(y));
            }
        }
    }
}

struct Tally {
    cases: usize,
    lines: usize,
    differing: Vec<String>,
}

fn compare_recorded(group: &str) {
    watchdog();
    let reference = if std::env::var_os("PSINODE_VM_RECORD_RUST").is_some() {
        BTreeMap::new()
    } else {
        recorded(group)
    };
    let mut tally = Tally {
        cases: 0,
        lines: 0,
        differing: Vec::new(),
    };
    // Rust leads on a change of the host API: with PSINODE_VM_RECORD_RUST=1
    // the group's file is written from this crate's output, for the C++
    // reference to be run against (`live_reference`) afterwards.
    if std::env::var_os("PSINODE_VM_RECORD_RUST").is_some() {
        let mut text = String::new();
        for case in corpus_cases().iter().filter(|c| c.group == group) {
            let rust = run_rust(case, &module_file(&case.module));
            text += &format!("### {}\n{rust}", case.line);
        }
        std::fs::write(recorded_path(group), text).unwrap();
        return;
    }
    for case in corpus_cases().iter().filter(|c| c.group == group) {
        let file = module_file(&case.module);
        let rust = run_rust(case, &file);
        let Some(expected) = reference.get(&case.line) else {
            panic!("no recorded reference output for the case: {}", case.line);
        };
        tally.cases += 1;
        tally.lines += expected.lines().count();
        if !agrees(group, expected, &rust) {
            tally.differing.push(format!(
                "{}\n  {}",
                case.line.chars().take(160).collect::<String>(),
                first_difference(expected, &rust)
            ));
        }
    }
    println!(
        "{group}: {} cases, {} lines, {} cases differ",
        tally.cases,
        tally.lines,
        tally.differing.len()
    );
    assert!(tally.cases > 0, "the group {group} has no cases");
    assert!(
        tally.differing.is_empty(),
        "{group}: {} of {} cases differ from the recorded C++ reference:\n{}",
        tally.differing.len(),
        tally.cases,
        tally.differing.join("\n")
    );
}

macro_rules! recorded_groups {
    ($($test:ident => $group:literal,)*) => {
        const GROUPS: &[&str] = &[$($group),*];
        $( #[test] fn $test() { compare_recorded($group); } )*
    };
}

recorded_groups! {
    recorded_arith => "arith",
    recorded_alloc => "alloc",
    recorded_float => "float",
    recorded_simd => "simd",
    recorded_relaxed => "relaxed",
    recorded_stack => "stack",
    recorded_undercount => "undercount",
    recorded_native_stack => "native-stack",
    recorded_memory => "memory",
    recorded_table => "table",
    recorded_pool => "pool",
    recorded_traps => "traps",
    recorded_timeout => "timeout",
    recorded_start => "start",
    recorded_host => "host",
    recorded_compile => "compile",
    recorded_reentry => "reentry",
}

#[test]
fn every_case_belongs_to_a_group_that_is_tested() {
    for case in corpus_cases() {
        assert!(
            GROUPS.contains(&case.group.as_str()),
            "the group of this case has no test: {}",
            case.line
        );
    }
}

/// The service modules of a build tree against their recorded results.
/// Skipped, with a line saying so, unless `PSINODE_VM_MODULES` is set: the
/// modules are not in the repository.
#[test]
fn recorded_services() {
    watchdog();
    let cases = service_cases();
    if cases.is_empty() {
        if std::env::var_os("PSINODE_REQUIRE").is_some_and(|v| v == "1") {
            panic!(
                "PSINODE_REQUIRE=1: no service module; PSINODE_VM_MODULES must name the C++ build directory (its *.wasm): {:?}",
                std::env::var_os("PSINODE_VM_MODULES")
            );
        }
        println!("services: skipped (PSINODE_VM_MODULES is not set)");
        return;
    }
    let reference = recorded("services");
    let (mut compared, mut unknown, mut differing) = (0, 0, Vec::new());
    for (case, path) in &cases {
        let Some(expected) = reference.get(&case.line) else {
            unknown += 1;
            continue;
        };
        compared += 1;
        let rust = run_rust(case, path);
        if &rust != expected {
            differing.push(format!(
                "{}\n  {}",
                case.line,
                first_difference(expected, &rust)
            ));
        }
    }
    println!(
        "services: {compared} modules compared, {unknown} without a recorded result, {} differ",
        differing.len()
    );
    assert!(differing.is_empty(), "{}", differing.join("\n"));
}

/// Reruns the C++ reference over every case and compares it with this crate.
#[test]
#[ignore = "needs PSINODE_VM_REFERENCE, the C++ tool built by cpp-reference/build.sh"]
fn live_reference() {
    watchdog();
    let reference = PathBuf::from(
        std::env::var("PSINODE_VM_REFERENCE").expect("PSINODE_VM_REFERENCE is not set"),
    );
    let record = std::env::var("PSINODE_VM_RECORD").is_ok_and(|v| v == "1");
    let mut all: Vec<(Case, PathBuf)> = corpus_cases()
        .into_iter()
        .map(|case| {
            let file = module_file(&case.module);
            (case, file)
        })
        .collect();
    all.extend(service_cases());

    // Cases run side by side, a few at a time; each is two processes' worth
    // of work (the reference, and this crate in a thread).
    let next = Mutex::new(0usize);
    let results: Mutex<Vec<Option<(String, String)>>> =
        Mutex::new((0..all.len()).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| loop {
                let index = {
                    let mut next = next.lock().unwrap();
                    let index = *next;
                    *next += 1;
                    index
                };
                let Some((case, file)) = all.get(index) else {
                    return;
                };
                let cpp = run_reference(&reference, case, file);
                let rust = run_rust(case, file);
                results.lock().unwrap()[index] = Some((cpp, rust));
            });
        }
    });
    let results = results.into_inner().unwrap();

    let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
    let mut outputs: BTreeMap<String, String> = BTreeMap::new();
    for ((case, _), result) in all.iter().zip(results) {
        let (cpp, rust) = result.unwrap();
        let tally = tallies.entry(case.group.clone()).or_insert(Tally {
            cases: 0,
            lines: 0,
            differing: Vec::new(),
        });
        tally.cases += 1;
        tally.lines += cpp.lines().count();
        if !agrees(&case.group, &cpp, &rust) {
            tally.differing.push(format!(
                "{}\n  {}",
                case.line.chars().take(160).collect::<String>(),
                first_difference(&cpp, &rust)
            ));
        }
        let block = outputs.entry(case.group.clone()).or_default();
        block.push_str(&format!("### {}\n{cpp}", case.line));
    }
    let mut failed = 0;
    for (group, tally) in &tallies {
        println!(
            "{group}: {} cases, {} lines, {} cases differ",
            tally.cases,
            tally.lines,
            tally.differing.len()
        );
        for difference in &tally.differing {
            println!("  DIFFERENT {difference}");
        }
        failed += tally.differing.len();
    }
    if record {
        for (group, text) in &outputs {
            std::fs::write(recorded_path(group), text).unwrap();
        }
        println!("recorded {} groups", outputs.len());
    } else {
        // What is recorded must be what the reference says now.
        for (group, text) in &outputs {
            if group == "services" {
                continue;
            }
            let stored = std::fs::read_to_string(recorded_path(group)).unwrap_or_default();
            assert!(
                &stored == text,
                "tests/engine-data/recorded/{group}.txt is not what the reference prints now"
            );
        }
    }
    assert_eq!(failed, 0, "{failed} cases differ");
}
