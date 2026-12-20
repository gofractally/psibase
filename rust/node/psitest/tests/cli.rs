//! The tool as a process: the modules of `programs/psitest/tests` (what the
//! C++ build's CTest runs: `psitest-engine`, `psitest-module-runs`,
//! `psitest-runaway-module-is-stopped`, `psitest-module-trap`,
//! `psitest-module-unknown-import`,
//! `psitest-module-remove-is-refused`), with the C++ tool's exit status and
//! words, and modules of this crate for the tester's own host functions.
//!
//! The differential run against the C++ tool is `compare.py`; it needs a
//! C++ build and is not a `cargo test`.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn cpp_module(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../programs/psitest/tests")
        .join(name)
}

fn module(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/modules")
        .join(name)
}

struct Outcome {
    status: i32,
    stdout: String,
    stderr: String,
}

/// Runs the tool with a time limit of its own: no test leaves a process.
fn psitest(args: &[&str], env: &[(&str, &str)]) -> Outcome {
    let mut command = Command::new(env!("CARGO_BIN_EXE_psitest-rs"));
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove("PSITEST_TIMEOUT")
        .env_remove("PSITEST_DEBUG_MODULE");
    for (name, value) in env {
        command.env(name, value);
    }
    let mut child = command.spawn().expect("psitest-rs starts");
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().expect("wait") {
            break status;
        }
        if start.elapsed() > Duration::from_secs(120) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("psitest-rs {args:?} did not end in 120 s");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut stdout = String::new();
    let mut stderr = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut stdout)
        .unwrap();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    Outcome {
        status: status.code().unwrap_or(-1),
        stdout,
        stderr,
    }
}

fn path(p: &std::path::Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn version_names_the_engine() {
    let o = psitest(&["--version"], &[]);
    assert_eq!(o.status, 0);
    assert!(
        o.stderr.contains("test module engine: wasmtime ("),
        "{}",
        o.stderr
    );
    assert!(
        o.stderr.contains("service engine: wasmtime"),
        "{}",
        o.stderr
    );
}

#[test]
fn a_module_runs_and_exits() {
    let o = psitest(&[path(&cpp_module("exit.wat"))], &[]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert_eq!(o.stdout, "hello from the test module\n");
    assert_eq!(o.stderr, "");
}

#[test]
fn a_runaway_module_is_stopped() {
    let o = psitest(&["--timeout", "1", path(&cpp_module("runaway.wat"))], &[]);
    assert_eq!(o.status, 124);
    assert_eq!(
        o.stderr,
        "psitest: the test module was stopped: it ran longer than the 1 s it was given (--timeout)\n"
    );
    // And by the environment variable, with a fraction.
    let o = psitest(
        &[path(&cpp_module("runaway.wat"))],
        &[("PSITEST_TIMEOUT", "0.25")],
    );
    assert_eq!(o.status, 124);
    assert!(o.stderr.contains("longer than the 0.25 s"), "{}", o.stderr);
    let o = psitest(
        &[path(&cpp_module("exit.wat"))],
        &[("PSITEST_TIMEOUT", "soon")],
    );
    assert_eq!(o.status, 1);
    assert_eq!(
        o.stderr,
        "PSITEST_TIMEOUT is not a number of seconds: soon\n"
    );
}

#[test]
fn a_trap_is_reported_with_its_frames() {
    let o = psitest(&[path(&cpp_module("trap.wat"))], &[]);
    assert_eq!(o.status, 1);
    assert_eq!(
        o.stderr,
        "Generating backtrace...\n\
         <wasm offset 0x00000031>: inner\n\
         <wasm offset 0x00000036>\n\
         test module trapped: wasm trap: wasm `unreachable` instruction executed\n"
    );
}

#[test]
fn an_unknown_import_is_the_engines_error() {
    let o = psitest(&[path(&cpp_module("unknown-import.wat"))], &[]);
    assert_eq!(o.status, 1);
    assert_eq!(
        o.stderr,
        "test module failed on wasmtime: unknown import: `env::notATesterFunction` has not been defined\n"
    );
}

#[test]
fn removing_is_refused_and_nothing_is_removed() {
    // (Under the build's own folder: nothing is written elsewhere.)
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("remove-is-refused");
    let (file, empty) = (folder.join("file"), folder.join("empty"));
    std::fs::create_dir_all(&empty).expect("the folder is made");
    std::fs::write(&file, "kept\n").expect("the file is written");
    let o = psitest(
        &[path(&cpp_module("remove.wat")), path(&file), path(&empty)],
        &[],
    );
    // 0: both removals were answered "not supported" and the module still finds both.
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert_eq!(std::fs::read_to_string(&file).expect("the file"), "kept\n");
    assert!(empty.is_dir());
}

#[test]
fn the_command_line() {
    let usage = "USAGE: psitest [OPTIONS] file.wasm [args for wasm]...\n";
    let o = psitest(&[], &[]);
    assert_eq!((o.status, o.stderr.as_str()), (1, usage));
    let o = psitest(&["--bogus", "x.wasm"], &[]);
    assert_eq!(o.status, 1);
    assert_eq!(o.stderr, format!("unknown option: --bogus\n{usage}"));
    let o = psitest(&["--timeout"], &[]);
    assert_eq!(
        o.stderr,
        format!("--timeout needs a number of seconds\n{usage}")
    );
    let o = psitest(&["--log-filter"], &[]);
    assert_eq!(
        o.stderr,
        format!("Missing argument for --log-filter\n{usage}")
    );
    // The C++ tool's help describes --subst and its parser does not take it.
    let o = psitest(&["-s", "a.wasm", "b.wasm", "x.wasm"], &[]);
    assert_eq!(o.stderr, format!("unknown option: -s\n{usage}"));
    let o = psitest(&["-h", "x.wasm"], &[]);
    assert_eq!(o.status, 0);
    assert!(o.stderr.starts_with(usage) && o.stderr.contains("--debug-services"));
    let o = psitest(&["/nonexistent/module.wasm"], &[]);
    assert_eq!(
        (o.status, o.stderr.as_str()),
        (1, "std::exception: wasm file not found\n")
    );
    let o = psitest(
        &["--log-filter", "Severity >", path(&cpp_module("exit.wat"))],
        &[],
    );
    assert_eq!(o.status, 1);
    assert!(o.stderr.starts_with("std::exception: "), "{}", o.stderr);
}

#[test]
fn arguments_reach_the_module() {
    // Everything from the module's name on is the module's.
    let o = psitest(&[path(&module("args.wat")), "-s", "--timeout"], &[]);
    assert_eq!(o.status, 3, "{}", o.stderr);
    assert_eq!(o.stdout, "-s");
}

#[test]
fn abort_message_says_where_and_what() {
    let o = psitest(&[path(&module("abort.wat"))], &[]);
    assert_eq!(o.status, 1);
    let lines: Vec<&str> = o.stderr.lines().collect();
    assert_eq!(lines[0], "Generating backtrace...");
    assert!(lines[1].ends_with(": inner"), "{}", o.stderr);
    assert_eq!(
        *lines.last().unwrap(),
        "tester wasm asserted: the test said no"
    );
}

#[test]
fn memory_a_module_does_not_have() {
    let o = psitest(&[path(&module("bad-pointer.wat"))], &[]);
    assert_eq!(o.status, 1);
    assert_eq!(
        o.stderr,
        "test module passed a host function memory it does not have: host span is outside linear memory\n"
    );
}

#[test]
fn a_chain_and_its_databases() {
    let o = psitest(&[path(&module("chain.wat"))], &[]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert_eq!(o.stderr, "");
}

#[test]
fn a_chain_that_is_not_there() {
    let o = psitest(&[path(&module("no-chain.wat"))], &[]);
    assert_eq!(o.status, 1);
    assert_eq!(
        o.stderr,
        "std::exception: chain does not exist or was destroyed\n"
    );
}
