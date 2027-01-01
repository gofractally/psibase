//! `testerCodeInflatedSize` (`psitest-chain/src/host.rs`): what a tester program
//! is told about a code's stream is what the one decoder says of it, for
//! every stream of the vector file and for one that inflates past the
//! limit. A program that forms a code row and links no decoder (the
//! snapshot tools, from the code a header carried) states the size from
//! this answer.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

const VECTORS: &str = include_str!("../../../../doc/consensus/vectors/stored-code.json");

fn data(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("\\{b:02x}")).collect()
}

/// A program that asks for the size of `code`. Told a size, it ends well
/// only if the size is `expected` and the result buffer is empty. Told -1,
/// it aborts with what the result buffer holds. Any other answer: a trap.
fn module(code: &[u8], expected: u64) -> String {
    format!(
        r#"(module
  (import "psibase" "testerCodeInflatedSize" (func $size (param i32 i32) (result i64)))
  (import "psibase" "getResult" (func $result (param i32 i32 i32) (result i32)))
  (import "psibase" "abortMessage" (func $abort (param i32 i32)))
  (memory (export "memory") 2)
  (data (i32.const 4096) "{}")
  (func (export "_start") (local $answer i64)
    (local.set $answer (call $size (i32.const 4096) (i32.const {})))
    (if (i64.eq (local.get $answer) (i64.const -1))
      (then (call $abort (i32.const 1024)
        (call $result (i32.const 1024) (i32.const 1024) (i32.const 0)))))
    (if (i64.ne (local.get $answer) (i64.const {expected}))
      (then (unreachable)))
    (if (i32.ne (call $result (i32.const 1024) (i32.const 1024) (i32.const 0)) (i32.const 0))
      (then (unreachable)))
  )
)
"#,
        data(code),
        code.len()
    )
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

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// The cases of the vector file's `streams`: the name, the bytes, and the
/// size where the outcome is `accepted`. The file is written one member a
/// line; it is read as such here, so that this crate needs no JSON reader.
fn vector_streams() -> Vec<(String, Vec<u8>, Option<u64>)> {
    let member = |line: &str, key: &str| -> Option<String> {
        let rest = line.trim().strip_prefix(&format!("\"{key}\": "))?;
        Some(rest.trim_end_matches(',').trim_matches('"').to_string())
    };
    let mut cases = Vec::new();
    let mut inside = false;
    let (mut name, mut code, mut outcome, mut size) = (None, None, None, None);
    for line in VECTORS.lines() {
        if line == " \"streams\": [" {
            inside = true;
        } else if inside && line.starts_with(" ]") {
            break;
        } else if inside && line.trim_end_matches(',') == "  }" {
            let outcome: String = outcome.take().expect("a case has an outcome");
            let size: Option<String> = size.take();
            let size = match outcome.as_str() {
                "accepted" => Some(size.expect("an accepted case has a size").parse().unwrap()),
                "refused" => None,
                other => panic!("{other} is no outcome"),
            };
            let code: String = code.take().expect("a case has code");
            cases.push((name.take().expect("a case has a name"), unhex(&code), size));
        } else if inside {
            name = member(line, "name").or(name);
            code = member(line, "code").or(code);
            outcome = member(line, "outcome").or(outcome);
            size = member(line, "inflatedSize").or(size);
        }
    }
    cases
}

#[test]
fn a_tester_program_is_told_the_size_a_code_inflates_to() {
    let scratch = std::env::temp_dir().join(format!("psitest-code-size-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    let limit = u64::from(psibase::MAX_INFLATED_CODE);

    let mut streams = vector_streams();
    assert_eq!(streams.len(), 27, "the vector file's streams");
    // One byte past the limit for a module, and exactly the limit
    let past = vec![0u8; limit as usize + 1];
    streams.push((
        "a stream that inflates to one byte more than the limit".into(),
        psibase::compress_code_quick(&past),
        None,
    ));
    streams.push((
        "a stream that inflates to exactly the limit".into(),
        psibase::compress_code_quick(&past[1..]),
        Some(limit),
    ));

    let mut texts = std::collections::BTreeSet::new();
    for (index, (name, code, size)) in streams.iter().enumerate() {
        // What the decoder says, which the vector file agrees with
        let decoder = psibase::inflated_size(code, limit);
        assert_eq!(decoder.ok(), *size, "{name}");
        let wat = scratch.join(format!("{index}.wat"));
        // (a size no stream has, where none is expected)
        std::fs::write(&wat, module(code, size.unwrap_or(u64::MAX >> 1))).unwrap();
        let (status, stderr) = psitest(&wat);
        match decoder {
            Ok(_) => assert_eq!(status, 0, "{name}: {stderr}"),
            Err(why) => {
                assert_ne!(status, 0, "{name}");
                assert!(stderr.contains(why.text()), "{name}: {stderr}");
                texts.insert(why.text());
            }
        }
    }
    // Each of the three ways bytes are not code was among them
    assert_eq!(
        texts.into_iter().collect::<Vec<_>>(),
        [
            "bytes follow the end of the code's Brotli stream",
            "the code inflates to more than the limit",
            "the code is not one complete Brotli stream",
        ]
    );
    let _ = std::fs::remove_dir_all(&scratch);
}
