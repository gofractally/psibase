//! Admission has no dependency, and this is what holds it to that.
//!
//! The admission decision is consensus: it must not change because a crate
//! was upgraded, so it is written against the standard library alone
//! (`NOTES-admission.md`, "Why not wasmparser in the decision"). Two things
//! are checked:
//!
//! * the crate built without features, which is `psizam::admission` and
//!   nothing else, has no normal dependency: `cargo tree` of it lists the
//!   crate itself and no other line;
//! * no file of `src/admission` names a crate: every `use`, `extern crate`
//!   and path begins in `core`, `alloc`, `std`, `crate`, `self`, `super`, or
//!   in something the module itself declares. This is what stops the engine's
//!   dependencies, which are there when the feature `engine` is on, from
//!   being used by admission.
//!
//! `#![forbid(unsafe_code)]` in `src/admission/mod.rs` is the third part and
//! needs no test: the module does not compile with an `unsafe` in it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn without_features_the_crate_has_no_dependency() {
    // The cargo that runs this test; `cargo` on the path when the test
    // binary is run by hand.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .args(["tree", "--offline", "--locked", "-p", "psizam"])
        .args(["--no-default-features", "-e", "normal", "--prefix", "none"])
        .arg("--manifest-path")
        .arg(crate_dir().join("Cargo.toml"))
        .output()
        .expect("cargo tree could not be started");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "cargo tree failed:\n{}{}",
        stdout,
        String::from_utf8_lossy(&output.stderr)
    );
    let lines: Vec<&str> = stdout.lines().filter(|l| !l.trim().is_empty()).collect();
    assert!(
        lines.len() == 1 && lines[0].starts_with("psizam v"),
        "psizam without features must depend on nothing; cargo tree lists:\n{stdout}"
    );
}

/// THE NODE IS BUILT WITHOUT THE ENGINE'S FEATURE `testing`. Behind that
/// feature are the engine's test double and scenario runner
/// (`engine::testing`) and its four functions that enter an export by a
/// name the caller gives (`Instance::call_void`, `Instance::call_dynamic`,
/// and the two of `HostContext`). The node enters a module by an entry
/// point that admission has checked and by nothing else, and the floor of
/// the stack is taken over those entry points
/// (doc/consensus/claims-build.md, 4.3): a by-name function in the node's
/// build would be a way in that the floor does not count.
///
/// Two things are checked: the crate has the feature, and no crate of the
/// node's workspace turns it on in a build of its own (`cargo tree` over
/// the normal and build dependencies of every member: the tests and
/// examples of this crate are the only users, and they are not in such a
/// build). A crate of the node that used one of those functions would
/// then not compile.
#[test]
fn no_build_of_the_node_has_the_engines_test_feature() {
    let manifest = std::fs::read_to_string(crate_dir().join("Cargo.toml")).unwrap();
    let features: Vec<&str> = manifest
        .lines()
        .skip_while(|line| line.trim() != "[features]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('=').map(|(name, _)| name.trim()))
        .collect();
    assert!(
        features.contains(&"engine") && features.contains(&"testing"),
        "the crate's features: {features:?}"
    );

    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .args(["tree", "--offline", "--locked", "--workspace"])
        .args(["-e", "normal,build", "--prefix", "none"])
        .args(["-f", "{p} [{f}]"])
        .arg("--manifest-path")
        .arg(crate_dir().join("../Cargo.toml"))
        .output()
        .expect("cargo tree could not be started");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "cargo tree failed:\n{}{}",
        stdout,
        String::from_utf8_lossy(&output.stderr)
    );
    // A line of this crate: `psizam v0.29.0 (<path>) [<features>]`, with
    // ` (*)` after it where the crate was listed before.
    let mut seen = BTreeSet::new();
    for line in stdout.lines().filter(|line| line.starts_with("psizam v")) {
        let (_, rest) = line.rsplit_once('[').unwrap_or_else(|| panic!("{line}"));
        let (list, _) = rest.split_once(']').unwrap_or_else(|| panic!("{line}"));
        for feature in list.split(',').filter(|feature| !feature.is_empty()) {
            seen.insert(feature.to_string());
        }
    }
    assert_eq!(
        seen.into_iter().collect::<Vec<_>>(),
        ["default", "engine"],
        "the features of psizam in the builds of the node's workspace"
    );
}

/// One token of a source file: an identifier or one punctuation character
/// (`::` is one token). Comments, string and character literals are gone.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Ident(String),
    PathSep,
    Punct(char),
}

fn tokens(source: &str) -> Vec<Token> {
    let c: Vec<char> = source.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let ident_start = |ch: char| ch.is_alphabetic() || ch == '_';
    let ident_part = |ch: char| ch.is_alphanumeric() || ch == '_';
    while i < c.len() {
        let ch = c[i];
        let next = c.get(i + 1).copied();
        if ch.is_whitespace() {
            i += 1;
        } else if ch == '/' && next == Some('/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if ch == '/' && next == Some('*') {
            let mut depth = 1;
            i += 2;
            while i < c.len() && depth > 0 {
                if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                    depth += 1;
                    i += 2;
                } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
        } else if ch == '"' {
            i = skip_string(&c, i);
            out.push(Token::Punct('"'));
        } else if (ch == 'r' || ch == 'b') && raw_or_byte_string(&c, i).is_some() {
            i = raw_or_byte_string(&c, i).unwrap();
            out.push(Token::Punct('"'));
        } else if ch == '\'' {
            // A character literal ('a', '\n', '\u{1f}') or a lifetime ('a).
            if next == Some('\\') {
                i += 2;
                while i < c.len() && c[i] != '\'' {
                    i += 1;
                }
                i += 1;
            } else if c.get(i + 2) == Some(&'\'') {
                i += 3;
            } else {
                i += 1;
            }
            out.push(Token::Punct('\''));
        } else if ident_start(ch) {
            let start = i;
            while i < c.len() && ident_part(c[i]) {
                i += 1;
            }
            out.push(Token::Ident(c[start..i].iter().collect()));
        } else if ch.is_ascii_digit() {
            // A number with its suffix (1u8, 0x7f, 1_000): not an identifier.
            while i < c.len() && ident_part(c[i]) {
                i += 1;
            }
            out.push(Token::Punct('0'));
        } else if ch == ':' && next == Some(':') {
            out.push(Token::PathSep);
            i += 2;
        } else {
            out.push(Token::Punct(ch));
            i += 1;
        }
    }
    out
}

/// The index after the string literal that starts at `c[i] == '"'`.
fn skip_string(c: &[char], mut i: usize) -> usize {
    i += 1;
    while i < c.len() && c[i] != '"' {
        i += if c[i] == '\\' { 2 } else { 1 };
    }
    i + 1
}

/// The index after a `b"..."`, `r"..."`, `r#"..."#`, `br#"..."#` or `b'.'`
/// literal starting at `i`, if there is one.
fn raw_or_byte_string(c: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    if c[j] == 'b' {
        j += 1;
        if c.get(j) == Some(&'"') {
            return Some(skip_string(c, j));
        }
        if c.get(j) == Some(&'\'') {
            j += 1;
            while j < c.len() && c[j] != '\'' {
                j += if c[j] == '\\' { 2 } else { 1 };
            }
            return Some(j + 1);
        }
    }
    if c.get(j) != Some(&'r') {
        return None;
    }
    j += 1;
    let mut hashes = 0;
    while c.get(j) == Some(&'#') {
        hashes += 1;
        j += 1;
    }
    if c.get(j) != Some(&'"') {
        return None;
    }
    j += 1;
    loop {
        if j >= c.len() {
            return Some(j);
        }
        if c[j] == '"' && (1..=hashes).all(|k| c.get(j + k) == Some(&'#')) {
            return Some(j + 1 + hashes);
        }
        j += 1;
    }
}

/// Where a path may begin without naming another crate.
const ROOTS: [&str; 7] = ["core", "alloc", "std", "crate", "self", "super", "Self"];
const PRIMITIVES: [&str; 17] = [
    "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "f32",
    "f64", "bool", "char", "str",
];

/// Keywords that can stand before a path: a `::` after one of them begins a
/// path, it does not continue one (`use ::psm`, `return ::libc::EINVAL`).
const KEYWORDS: [&str; 18] = [
    "use", "return", "in", "as", "let", "if", "else", "match", "mut", "ref", "dyn", "impl",
    "where", "for", "pub", "break", "while", "unsafe",
];

/// Every place in `source` where a path begins in something that is neither
/// the standard library, this crate, a module in `modules`, a name one of the
/// file's own `use` declarations brought in (each of which is checked at its
/// own head: `use std::fmt;` then `fmt::Display`), nor a type (an upper-case
/// name, which only a checked `use` or the file itself can have brought into
/// scope).
fn foreign_paths(source: &str, modules: &BTreeSet<String>) -> Vec<String> {
    let t = tokens(source);
    let mut found = Vec::new();
    // Every name inside a `use ...;` except its head.
    let mut imported = BTreeSet::new();
    let mut i = 0;
    while i < t.len() {
        if t[i] == Token::Ident("use".into()) {
            let mut j = i + 2;
            while j < t.len() && t[j] != Token::Punct(';') {
                if let Token::Ident(name) = &t[j] {
                    imported.insert(name.clone());
                }
                j += 1;
            }
            i = j;
        }
        i += 1;
    }
    let allowed = |name: &str| {
        ROOTS.contains(&name)
            || PRIMITIVES.contains(&name)
            || modules.contains(name)
            || imported.contains(name)
            || name.chars().next().is_some_and(|c| c.is_uppercase())
    };
    for i in 0..t.len() {
        match &t[i] {
            Token::Ident(word) if word == "extern" => {
                if t.get(i + 1) == Some(&Token::Ident("crate".into())) {
                    found.push("extern crate".to_string());
                }
            }
            // `use wasmparser;`: the head of a path with no `::` after it.
            // (With one, it is found below like any other path.)
            Token::Ident(word) if word == "use" => {
                if let (Some(Token::Ident(head)), Some(Token::Punct(';'))) =
                    (t.get(i + 1), t.get(i + 2))
                {
                    if !ROOTS.contains(&head.as_str()) && !modules.contains(head) {
                        found.push(format!("use {head}"));
                    }
                }
            }
            Token::PathSep => {
                // A `>` ends a segment (`Vec<u8>::new`) unless it is the end
                // of `->` or `=>`.
                let arrow = i > 1 && matches!(&t[i - 2], Token::Punct('-') | Token::Punct('='));
                let after_segment = i > 0
                    && match &t[i - 1] {
                        Token::Ident(word) => !KEYWORDS.contains(&word.as_str()),
                        Token::Punct('>') => !arrow,
                        _ => false,
                    };
                if !after_segment {
                    // `::name`: a path from the list of crates. (`<T>::f`
                    // and `Vec::<u8>::new` have a segment before the `::`.)
                    if !matches!(t.get(i.wrapping_sub(1)), Some(Token::Punct('<'))) {
                        found.push("a path that begins with ::".to_string());
                    }
                    continue;
                }
                // The head of a path is an identifier before `::` that no
                // `::` or `.` precedes.
                if let Token::Ident(head) = &t[i - 1] {
                    let continues =
                        i > 1 && matches!(&t[i - 2], Token::PathSep | Token::Punct('.'));
                    // The head of a `use` is never excused by an import.
                    let in_use = i > 1 && t[i - 2] == Token::Ident("use".into());
                    let excused = if in_use {
                        ROOTS.contains(&head.as_str()) || modules.contains(head)
                    } else {
                        allowed(head)
                    };
                    if !continues && !excused {
                        found.push(format!("{head}::"));
                    }
                }
            }
            _ => {}
        }
    }
    found
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn admission_names_no_crate_but_the_standard_library() {
    let dir = crate_dir().join("src").join("admission");
    let mut files = Vec::new();
    rust_files(&dir, &mut files);
    assert!(
        files.len() >= 9,
        "src/admission is not where it was: {files:?}"
    );

    // What the module itself declares: `mod name` anywhere in it.
    let mut modules = BTreeSet::new();
    let sources: Vec<(PathBuf, String)> = files
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path).unwrap();
            (path, text)
        })
        .collect();
    for (_, text) in &sources {
        let t = tokens(text);
        for pair in t.windows(2) {
            if let [Token::Ident(word), Token::Ident(name)] = pair {
                if word == "mod" {
                    modules.insert(name.clone());
                }
            }
        }
    }
    for root in ROOTS {
        assert!(!modules.contains(root));
    }

    let mut problems = Vec::new();
    for (path, text) in &sources {
        for what in foreign_paths(text, &modules) {
            problems.push(format!(
                "{}: {what}",
                path.strip_prefix(crate_dir()).unwrap().display()
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "src/admission may name only core, alloc, std, crate, self and super:\n{}",
        problems.join("\n")
    );
}

/// The scan finds what it is there to find, and leaves alone what admission
/// is written with.
#[test]
fn the_scan_can_fail() {
    let modules: BTreeSet<String> = ["reader".to_string(), "tables".to_string()].into();
    let flagged = |source: &str| foreign_paths(source, &modules);

    assert_eq!(flagged("use wasmparser::Parser;"), ["wasmparser::"]);
    // An import does not excuse itself, nor a later one.
    assert_eq!(
        flagged("use std::fmt; use fmt::Write; use wasmparser::fmt;"),
        ["fmt::", "wasmparser::"]
    );
    assert_eq!(
        flagged("use std::fmt; fn f(_: &dyn fmt::Debug) {}"),
        Vec::<String>::new()
    );
    assert_eq!(flagged("use wasmparser;"), ["use wasmparser"]);
    assert_eq!(
        flagged("pub(crate) use sha2::{Digest, Sha256};"),
        ["sha2::"]
    );
    assert_eq!(flagged("extern crate libc;"), ["extern crate"]);
    assert_eq!(
        flagged("fn f() { let e = wasmtime::Engine::default(); }"),
        ["wasmtime::"]
    );
    assert_eq!(
        flagged("fn f() -> ::libc::c_int { 0 }"),
        ["a path that begins with ::"]
    );
    assert_eq!(
        flagged("use ::psm::on_stack;"),
        ["a path that begins with ::"]
    );
    assert_eq!(flagged("fn f() { wat::parse_str!(\"x\"); }"), ["wat::"]);
    // The engine is another module of this crate, and admission may not use
    // it either: `crate::` is allowed by the rule as given, so that is for
    // review to see, but a bare `engine::` is not a module of admission.
    assert_eq!(flagged("fn f() { engine::run(); }"), ["engine::"]);

    let fine = r##"
        use std::fmt;
        use core::mem::size_of;
        use alloc::vec::Vec;
        use crate::admission::reader::{check, Fail};
        use self::tables::Scalar::*;
        use super::options::VmOptions;
        // use wasmparser::Parser;
        /* wasmtime::Engine /* nested */ sha2::Sha256 */
        const A: &str = "wasmparser::Parser \" libc::c_int";
        const B: &[u8] = b"psm::on_stack";
        const C: &str = r#"wat::parse "quoted" "#;
        const D: char = ':';
        fn f<'a>(x: &'a [u8]) -> u32 {
            let n = u32::from(x[0]) + <u32>::MAX.min(1) + Vec::<u8>::new().len() as u32;
            let s = String::from_utf8_lossy(x);
            reader::check(n > 0, "wasmtime::Engine")?;
            tables::scalar(x[0]).map(Self::cost).unwrap_or(n) + s.len() as u32 + 1u8 as u32
        }
    "##;
    assert_eq!(flagged(fine), Vec::<String>::new());
}
