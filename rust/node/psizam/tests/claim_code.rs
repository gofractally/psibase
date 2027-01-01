//! THE CODE A CLAIM NAMES MAY HOLD WHAT A SERVICE'S CODE MAY
//! (`doc/consensus/claims.md`, section 7): a float, a vector, an atomic
//! operator. It is admitted by the admission of every code
//! ([`admit_with`]), and what that refuses for every code it refuses for
//! a claim's: a shared memory, an import that is no function, the type
//! externref.

use psizam::admission::{admit_with, Scope, Stage, VmOptions};
use std::path::Path;

fn assemble(text: &str) -> Vec<u8> {
    wat::parse_str(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// A SHARED MEMORY AND AN IMPORTED GLOBAL ARE IN NO CODE AT ALL: admission
/// refuses a shared memory of the module, and everything a module imports
/// but a function (a memory, a global), under every rule it is asked with.
#[test]
fn a_shared_memory_and_an_imported_global_are_in_no_code_at_all() {
    let cases: [(&str, &str); 3] = [
        (
            "(module (memory 1 1 shared))",
            "native WASM does not support shared or memory64 resources",
        ),
        (
            r#"(module (import "env" "memory" (memory 1 1 shared)))"#,
            "native WASM permits function imports only",
        ),
        (
            r#"(module (import "env" "global" (global f64)))"#,
            "native WASM permits function imports only",
        ),
    ];
    let options = VmOptions::default();
    for (text, words) in cases {
        let wasm = assemble(text);
        for scope in [Scope::Chain, Scope::DebugChain, Scope::Local, Scope::Module] {
            let refusal = admit_with(&wasm, &options, 0, scope).unwrap_err();
            assert_eq!(
                (refusal.stage, &*refusal.reason),
                (Stage::Declarations, words),
                "{text}"
            );
        }
    }
}

/// THE BOUND ON REFERENCES IS ADMISSION'S, FOR EVERY CODE. Admission
/// refuses the type
/// externref wherever a module writes it (the vector file has it in the
/// nine places of a value type, as a segment's type and as what `ref.null`
/// is the null of), and of funcref a `select` that states no type and is
/// given references. Here: a table of externref, which is refused where
/// admission reads what a module declares, as any table that is not of
/// funcref; an element segment of externref that is put into a table of
/// funcref, refused for its type before the two types are compared; the
/// null of externref as the value of a global of funcref and as an item of
/// a segment of funcref, each refused for the null's type before that is
/// compared with the other; and that `select`. Each is refused in
/// admission's words under each of its four rules.
///
/// THE WORDS HELD HERE ARE THIS NODE PROGRAM'S OWN, and no rule between
/// nodes: what two node programs must agree on is whether code is taken or
/// refused. That is why the two modules with the null of externref are in
/// no vector file. A module that holds one is refused with the bound and
/// without it, the null of one reference type being no value of the other;
/// the bound is asked first, and decides the words alone.
#[test]
fn a_table_of_externref_and_a_select_of_references_without_a_type_are_in_no_code_at_all() {
    let cases: [(&str, Stage, &str); 5] = [
        (
            "(module (table 1 externref))",
            Stage::Declarations,
            "native WASM requires a funcref table",
        ),
        (
            "(module (table 1 funcref) (elem (table 0) (i32.const 0) externref (ref.null extern)))",
            Stage::Parser,
            "externref not enabled: externref not enabled",
        ),
        (
            "(module (global funcref (ref.null extern)))",
            Stage::Parser,
            "externref not enabled: externref not enabled",
        ),
        (
            "(module (table 1 funcref) (elem (table 0) (i32.const 0) funcref (ref.null extern)))",
            Stage::Parser,
            "externref not enabled: externref not enabled",
        ),
        (
            "(module (func (drop (select (ref.null func) (ref.null func) (i32.const 0)))))",
            Stage::Parser,
            "type mismatch: type mismatch",
        ),
    ];
    let options = VmOptions::default();
    for (text, stage, words) in cases {
        let wasm = assemble(text);
        for scope in [Scope::Chain, Scope::DebugChain, Scope::Local, Scope::Module] {
            let refusal = admit_with(&wasm, &options, 0, scope).unwrap_err();
            assert_eq!((refusal.stage, &*refusal.reason), (stage, words), "{text}");
        }
    }
    // (and what each is beside: the table of funcref, the same segment of
    // funcref, the same global with the null of its own type, the same
    // `select` with its type stated, each admitted)
    for text in [
        "(module (table 1 funcref))",
        "(module (global funcref (ref.null func)))",
        "(module (table 1 funcref) (elem (table 0) (i32.const 0) funcref (ref.null func)))",
        "(module (func (drop (select (result funcref) (ref.null func) (ref.null func) (i32.const 0)))))",
    ] {
        admit_with(&assemble(text), &options, 0, Scope::Module)
            .unwrap_or_else(|refusal| panic!("{text}: {refusal}"));
    }
}

// THE VECTORS (`doc/consensus/vectors/claim-code.json`): one JSON value
// with every case on a line of its own, so that the reader here is a line
// scanner and the crate needs no JSON library. The file is not made here:
// `claim_code_vectors.py`, beside it, puts each module together byte by
// byte and takes each verdict from numbers of its own, so the file is a
// reading of the rule that is not this crate's.

/// One case of the file: a module, and the words admission refuses it
/// with, or `None` where it is accepted.
struct Case {
    name: String,
    wasm: Vec<u8>,
    refused: Option<String>,
}

/// The string `rest` begins with, and what follows it. The file's strings
/// have no escape but that of a quote and of a backslash.
fn string(rest: &str) -> (String, &str) {
    let rest = rest
        .strip_prefix('"')
        .unwrap_or_else(|| panic!("a string is expected before: {rest}"));
    let mut out = String::new();
    let mut chars = rest.char_indices();
    loop {
        let (at, c) = chars.next().expect("the end of a string");
        match c {
            '"' => return (out, &rest[at + 1..]),
            '\\' => match chars.next().expect("an escape").1 {
                c @ ('"' | '\\') => out.push(c),
                c => panic!("the escape \\{c}"),
            },
            c => out.push(c),
        }
    }
}

/// The members of one case as the file writes it:
/// `{"name": "text", "name": "text"}`.
fn members(line: &str) -> Vec<(String, String)> {
    let mut rest = line
        .strip_prefix('{')
        .unwrap_or_else(|| panic!("no case: {line}"));
    let mut out = Vec::new();
    loop {
        let (name, after) = string(rest);
        let after = after
            .strip_prefix(": ")
            .unwrap_or_else(|| panic!("no value of {name}: {line}"));
        let (value, after) = string(after);
        out.push((name, value));
        if after == "}" {
            return out;
        }
        rest = after
            .strip_prefix(", ")
            .unwrap_or_else(|| panic!("no member follows: {line}"));
    }
}

fn bytes_of(hex: &str) -> Vec<u8> {
    assert!(
        hex.len() % 2 == 0 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "no bytes in lower-case hex: {hex}"
    );
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect()
}

/// Every case of the file, in its order. A line the reader does not know
/// is a failure, not a line passed over.
fn vector_cases() -> Vec<Case> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/claim-code.json");
    let file = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut lines = file.lines();
    assert_eq!(lines.next(), Some("{"));
    let what = lines.next().expect("the member `what`");
    assert!(what.starts_with(" \"what\": \"") && what.ends_with("\","));
    assert_eq!(lines.next(), Some(" \"cases\": ["));
    let mut cases = Vec::new();
    loop {
        let line = lines.next().expect("the end of the cases");
        if line == " ]" {
            break;
        }
        let line = line
            .strip_prefix("  ")
            .unwrap_or_else(|| panic!("no case: {line}"));
        let line = line.strip_suffix(',').unwrap_or(line);
        let case = match &members(line)[..] {
            [(n, name), (w, wasm), (v, verdict)]
                if (&**n, &**w, &**v, &**verdict) == ("name", "wasm", "verdict", "accept") =>
            {
                Case {
                    name: name.clone(),
                    wasm: bytes_of(wasm),
                    refused: None,
                }
            }
            [(n, name), (w, wasm), (v, verdict), (t, text), (b, by)]
                if (&**n, &**w, &**v, &**verdict, &**t, &**b, &**by)
                    == (
                        "name",
                        "wasm",
                        "verdict",
                        "refuse",
                        "text",
                        "refused_by",
                        "admission",
                    ) =>
            {
                Case {
                    name: name.clone(),
                    wasm: bytes_of(wasm),
                    refused: Some(text.clone()),
                }
            }
            other => panic!("no case: {other:?}"),
        };
        cases.push(case);
    }
    assert_eq!(lines.next(), Some("}"));
    assert_eq!(lines.next(), None);
    cases
}

/// THE CODE A CLAIM NAMES IS ADMITTED AS THE VECTORS SAY. A module of
/// `doc/consensus/vectors/claim-code.json` is admitted where the file
/// says accept, and refused in the file's words where it says refuse. The
/// cases: each of the types f32, f64 and v128 in each of the nine places a
/// value type is written and as the type of a group of no locals; the
/// operators of floats at each end of each range of their numbers and the
/// operator just outside each end; two operators of the prefix 0xFD and
/// two of the prefix 0xFE; modules of integers alone; funcref in each of
/// the nine places and where a reference type alone is written, and the
/// operators of references and of tables: all accepted. Externref in each
/// of those places, a table of it, an element segment that writes it and
/// `ref.null` of it: refused, as for every code. And a module whose custom
/// section `target_features` names `simd128`, accepted. Every case that
/// differs is named, not the first alone.
#[test]
fn admission_follows_the_vectors() {
    let cases = vector_cases();
    let mut differ = Vec::new();
    let options = VmOptions::default();
    for case in &cases {
        let said = admit_with(&case.wasm, &options, 0, Scope::Module)
            .err()
            .map(|refusal| refusal.reason);
        if said != case.refused {
            differ.push(format!(
                "{}: the file has {:?} and admission says {said:?}",
                case.name, case.refused
            ));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
    // (a file of one verdict alone would hold admission to half of this)
    let refused = cases.iter().filter(|case| case.refused.is_some()).count();
    assert!(0 < refused && refused < cases.len(), "{refused}");
    // (and it has the three families a claim's code was once refused for)
    for held in ["the type f32", "the type v128", "0xfd", "0xfe"] {
        assert!(
            cases
                .iter()
                .any(|case| case.name.contains(held) && case.refused.is_none()),
            "{held}"
        );
    }
}
