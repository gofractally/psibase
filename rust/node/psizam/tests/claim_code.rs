//! THE CODE A CLAIM NAMES HOLDS NO FLOAT AND NO VECTOR, AND NO ATOMIC
//! OPERATOR (`doc/consensus/claims.md`, section 7).
//!
//! The count of a claim's run weighs none of them, so code that is run
//! counted holds none. Where code is admitted for a claim
//! ([`admit_for_a_claim`]), what admission admits is refused if it holds
//!
//! * the value type f32, f64 or v128, wherever a value type is written: in
//!   a function type, a global, a group of locals (whatever its count, the
//!   count 0 among them), the type of a block, a loop or an if, a `select`
//!   with a type;
//! * an operator of floats: the one-byte operators 0x2A, 0x2B, 0x38, 0x39,
//!   0x43, 0x44, 0x5B to 0x66, 0x8B to 0xA6, 0xA8 to 0xAB and 0xAE to 0xBF,
//!   and 0xFC 0 to 7;
//! * any operator of the prefix 0xFD (vectors) or of the prefix 0xFE
//!   (atomic).
//!
//! A shared memory is in no code at all: admission refuses it for every
//! code, which the last test here holds it to.
//!
//! Every case is a module that admission admits as code, and each test asks
//! that first: a refusal for a claim is this rule's and no other's.

use psizam::admission::{admit_for_a_claim, admit_with, Scope, Stage, VmOptions};
use std::collections::BTreeSet;
use std::path::Path;

/// What every refusal of the rule ends with.
const NONE: &str = ": a claim's code may hold none";

fn assemble(text: &str) -> Vec<u8> {
    wat::parse_str(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// What the rule says of a module that admission admits as code: nothing,
/// or what it found.
fn found_in(name: &str, wasm: &[u8]) -> Option<String> {
    let options = VmOptions::default();
    if let Err(refusal) = admit_with(wasm, &options, 0, Scope::Module) {
        panic!("{name}: not admitted as code: {refusal}");
    }
    match admit_for_a_claim(wasm, &options, 0, Scope::Module) {
        Ok(_) => None,
        Err(refusal) => {
            assert_eq!(refusal.stage, Stage::Claim, "{name}: {refusal}");
            let found = refusal
                .reason
                .strip_suffix(NONE)
                .unwrap_or_else(|| panic!("{name}: {refusal}"));
            Some(found.to_string())
        }
    }
}

/// A module with a memory and one function: `unreachable`, the operator,
/// `unreachable`, `end`. Sound for every numeric operator, every load and
/// every store, whatever it takes and gives: the operator cannot be
/// reached, and nor can what follows it.
fn around(operator: &[u8]) -> Vec<u8> {
    let mut body = vec![0x00, 0x00];
    body.extend_from_slice(operator);
    body.extend_from_slice(&[0x00, 0x0b]);
    let mut wasm = vec![0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];
    // one type, of no parameter and no result; one function of it; a
    // memory of one page
    wasm.extend_from_slice(&[1, 4, 1, 0x60, 0, 0]);
    wasm.extend_from_slice(&[3, 2, 1, 0]);
    wasm.extend_from_slice(&[5, 3, 1, 0, 1]);
    wasm.extend_from_slice(&[10, body.len() as u8 + 2, 1, body.len() as u8]);
    wasm.extend_from_slice(&body);
    wasm
}

/// The name the engine's validator gives the operator of [`around`].
fn name_of(wasm: &[u8]) -> String {
    for payload in wasmparser::Parser::new(0).parse_all(wasm) {
        if let wasmparser::Payload::CodeSectionEntry(body) = payload.unwrap() {
            let operators: Vec<String> = body
                .get_operators_reader()
                .unwrap()
                .into_iter()
                .map(|operator| {
                    let text = format!("{:?}", operator.unwrap());
                    let name = text.split(|c: char| !c.is_ascii_alphanumeric()).next();
                    name.unwrap().to_string()
                })
                .collect();
            assert_eq!(operators.len(), 4, "{operators:?}");
            assert_eq!(
                (&*operators[0], &*operators[2], &*operators[3]),
                ("Unreachable", "Unreachable", "End")
            );
            return operators[1].clone();
        }
    }
    panic!("no function");
}

fn of_floats(name: &str) -> bool {
    name.contains("F32") || name.contains("F64")
}

/// Every operator the engine's validator has a name for, with the proposal
/// it belongs to: the engine's own list of them.
macro_rules! listed {
    ($( @$proposal:ident $op:ident $({ $($arg:ident: $argty:ty),* })? => $visit:ident ($($ann:tt)*))*) => {
        &[ $( (stringify!($proposal), stringify!($op)) ),* ]
    };
}
const ENGINE_OPERATORS: &[(&str, &str)] = wasmparser::for_each_operator!(listed);

/// EVERY OPERATOR OF FLOATS IS REFUSED, AND NO OTHER NUMERIC OPERATOR IS.
/// Every load and store, every constant, every one-byte numeric operator
/// and the eight saturating truncations are each put in a module by their
/// bytes. One whose name, as the engine's validator names it, is of floats
/// is refused for a claim in words that give its bytes; every other is
/// admitted for a claim. And no operator of floats is left out: every name
/// of the engine's own list that is of floats, the vectors apart (they are
/// refused by their prefix, below), is one of those refused here, so an
/// operator of floats the engine gains is a failure of this test until the
/// rule has it.
#[test]
fn every_operator_of_floats_is_refused_and_no_other_numeric_operator() {
    let mut encodings: Vec<(Vec<u8>, String)> = Vec::new();
    for op in 0x28..=0x3eu8 {
        // (a load or a store: its alignment and its offset)
        encodings.push((vec![op, 0, 0], format!("{op:#04x}")));
    }
    encodings.push((vec![0x41, 0], "0x41".into()));
    encodings.push((vec![0x42, 0], "0x42".into()));
    encodings.push((vec![0x43, 0, 0, 0, 0], "0x43".into()));
    encodings.push((vec![0x44, 0, 0, 0, 0, 0, 0, 0, 0], "0x44".into()));
    for op in 0x45..=0xc4u8 {
        encodings.push((vec![op], format!("{op:#04x}")));
    }
    for sub in 0..=7u8 {
        encodings.push((vec![0xfc, sub], format!("0xfc {sub}")));
    }

    let mut refused = BTreeSet::new();
    let mut admitted = BTreeSet::new();
    for (bytes, written) in &encodings {
        let wasm = around(bytes);
        let name = name_of(&wasm);
        let found = found_in(&name, &wasm);
        if of_floats(&name) {
            assert_eq!(
                found,
                Some(format!("the float operator {written}")),
                "{name}"
            );
            refused.insert(name);
        } else {
            assert_eq!(found, None, "{name} ({written})");
            admitted.insert(name);
        }
    }
    // (the rule's own numbers: 2 loads, 2 stores, 2 constants, 12
    // comparisons, 28 of arithmetic, 4 + 18 conversions, 8 truncations)
    assert_eq!(refused.len(), 2 + 2 + 2 + 12 + 28 + 4 + 18 + 8);
    assert_eq!(refused.len() + admitted.len(), encodings.len());

    // The engine's own list: nothing of floats is left out above.
    let mut vectors = 0;
    for &(proposal, name) in ENGINE_OPERATORS {
        if proposal == "simd" || proposal == "relaxed_simd" {
            vectors += 1;
            continue;
        }
        assert_eq!(
            of_floats(name),
            refused.contains(name),
            "{name} ({proposal}): of floats by its name, or refused above, and not both"
        );
    }
    assert!(vectors > 200, "the engine's list has its vector operators");
    assert!(ENGINE_OPERATORS.contains(&("mvp", "F64Mul")));
    assert!(ENGINE_OPERATORS.contains(&("saturating_float_to_int", "I64TruncSatF64U")));
}

/// THE TYPES f32, f64 AND v128 ARE REFUSED WHEREVER A VALUE TYPE IS
/// WRITTEN, in a module with no operator of floats or of vectors that
/// could be what is found: a function type's parameter and its result, a
/// type no function has, a local, a global (the type is written before the
/// value), the type of a block, of a loop and of an if, and a `select`
/// with a type.
#[test]
fn the_types_of_floats_and_vectors_are_refused_wherever_a_type_is_written() {
    let cases: [(&str, &str, &str); 16] = [
        ("a parameter", "(module (func (param f32)))", "f32"),
        ("a parameter", "(module (func (param i32 f64 i64)))", "f64"),
        (
            "a result",
            "(module (func (result f64) unreachable))",
            "f64",
        ),
        (
            "a result",
            "(module (func (result i32 v128) unreachable))",
            "v128",
        ),
        (
            "a type no function has",
            "(module (type (func (param v128))) (func))",
            "v128",
        ),
        ("a local", "(module (func (local f32)))", "f32"),
        ("a local", "(module (func (local i32 i64 v128)))", "v128"),
        (
            "a local of the second function",
            "(module (func) (func (local i64) (local f64)))",
            "f64",
        ),
        ("a global", "(module (global f32 (f32.const 0)))", "f32"),
        (
            "a global that changes",
            "(module (global (mut f64) (f64.const 0)))",
            "f64",
        ),
        (
            "a global",
            "(module (global v128 (v128.const i64x2 0 0)))",
            "v128",
        ),
        (
            "the type of a block",
            "(module (func unreachable (block (result f32) unreachable) drop))",
            "f32",
        ),
        (
            "the type of a loop",
            "(module (func unreachable (loop (result f64) unreachable) drop))",
            "f64",
        ),
        (
            "the type of an if",
            "(module (func unreachable (if (result v128) (then unreachable) (else unreachable)) drop))",
            "v128",
        ),
        (
            "a select with a type",
            "(module (func unreachable select (result f64) drop))",
            "f64",
        ),
        (
            "a select with a type",
            "(module (func unreachable select (result v128) drop))",
            "v128",
        ),
    ];
    for (place, text, ty) in cases {
        assert_eq!(
            found_in(text, &assemble(text)),
            Some(format!("the type {ty}")),
            "{place}: {text}"
        );
    }
}

/// EVERY OPERATOR OF THE PREFIX 0xFD IS REFUSED, AND EVERY ONE OF THE
/// PREFIX 0xFE: one of each form the two families have (a constant, a
/// shuffle, a load, a store, a lane read and written and loaded and
/// stored, arithmetic of integers and of floats, a test, two of the
/// relaxed ones; a notify, the two waits, the fence, a load, a store, a
/// change and an exchange), each unreachable in a module that has no type
/// of vectors written anywhere.
#[test]
fn every_vector_operator_and_every_atomic_operator_is_refused() {
    let cases: [(&str, &str); 22] = [
        ("v128.const i32x4 0 0 0 0", "the vector operator 0xfd 12"),
        (
            "i8x16.shuffle 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15",
            "the vector operator 0xfd 13",
        ),
        ("v128.load", "the vector operator 0xfd 0"),
        ("v128.store", "the vector operator 0xfd 11"),
        ("i8x16.splat", "the vector operator 0xfd 15"),
        ("i8x16.extract_lane_s 0", "the vector operator 0xfd 21"),
        ("i32x4.replace_lane 0", "the vector operator 0xfd 28"),
        ("v128.load8_lane 0", "the vector operator 0xfd 84"),
        ("v128.store8_lane 0", "the vector operator 0xfd 88"),
        ("v128.any_true", "the vector operator 0xfd 83"),
        ("i32x4.add", "the vector operator 0xfd 174"),
        ("f32x4.add", "the vector operator 0xfd 228"),
        ("i8x16.relaxed_swizzle", "the vector operator 0xfd 256"),
        ("f32x4.relaxed_madd", "the vector operator 0xfd 261"),
        ("memory.atomic.notify", "the atomic operator 0xfe 0"),
        ("memory.atomic.wait32", "the atomic operator 0xfe 1"),
        ("memory.atomic.wait64", "the atomic operator 0xfe 2"),
        ("atomic.fence", "the atomic operator 0xfe 3"),
        ("i32.atomic.load", "the atomic operator 0xfe 16"),
        ("i64.atomic.store", "the atomic operator 0xfe 24"),
        ("i32.atomic.rmw.add", "the atomic operator 0xfe 30"),
        ("i64.atomic.rmw32.cmpxchg_u", "the atomic operator 0xfe 78"),
    ];
    for (operator, found) in cases {
        let text = format!("(module (memory 1) (func unreachable {operator} unreachable))");
        assert_eq!(
            found_in(&text, &assemble(&text)).as_deref(),
            Some(found),
            "{operator}"
        );
    }
}

/// WHAT IS FOUND FIRST IS WHAT IS SAID, in the order admission reads a
/// module: its types, its globals, the locals of every function, then the
/// operators of every function. (The words are no rule between nodes: the
/// refusal is.) And code with none of it is admitted for a claim: the
/// operators of integers that came after the first version of the format
/// among them (the sign extensions, the bulk operators of memory and of
/// tables, the references).
#[test]
fn the_first_found_is_said_and_code_with_none_is_admitted() {
    let cases: [(&str, &str); 5] = [
        (
            "(module (type (func (param f64))) (global f32 (f32.const 0)) (func (local v128)))",
            "the type f64",
        ),
        (
            "(module (global f32 (f32.const 0)) (func (local v128) unreachable f64.neg drop))",
            "the type f32",
        ),
        (
            "(module (func unreachable f64.neg drop) (func (local v128)))",
            "the type v128",
        ),
        (
            "(module (func unreachable f64.neg drop) (func unreachable i8x16.splat drop))",
            "the float operator 0x9a",
        ),
        (
            "(module (memory 1) (func (local f32) unreachable i32.atomic.load drop))",
            "the type f32",
        ),
    ];
    for (text, found) in cases {
        assert_eq!(
            found_in(text, &assemble(text)).as_deref(),
            Some(found),
            "{text}"
        );
    }

    let plain = r#"(module
  (type $binary (func (param i32 i32) (result i32)))
  (memory 1)
  (table 4 funcref)
  (global $g (mut i64) (i64.const 0))
  (elem $later func $add)
  (data $bytes "\01\02\03\04")
  (func $add (type $binary) (i32.add (local.get 0) (local.get 1)))
  (func (export "run") (param $n i32) (result i32) (local $wide i64)
    (table.init $later (i32.const 0) (i32.const 0) (i32.const 1))
    (elem.drop $later)
    (memory.init $bytes (i32.const 0) (i32.const 0) (i32.const 4))
    (data.drop $bytes)
    (memory.copy (i32.const 8) (i32.const 0) (i32.const 4))
    (memory.fill (i32.const 16) (i32.const 7) (i32.const 4))
    (table.copy (i32.const 1) (i32.const 0) (i32.const 1))
    (table.fill (i32.const 2) (ref.null func) (i32.const 1))
    (drop (table.grow (ref.null func) (i32.const 0)))
    (drop (table.size))
    (drop (ref.is_null (table.get (i32.const 0))))
    (table.set (i32.const 3) (ref.func $add))
    (local.set $wide (i64.extend32_s (i64.extend_i32_u (i32.extend8_s (local.get $n)))))
    (global.set $g (i64.popcnt (i64.div_u (local.get $wide) (i64.const 3))))
    (drop (memory.grow (i32.const 0)))
    (block $out (result i32)
      (br_table $out $out
        (select (result i32) (i32.load (i32.const 0)) (memory.size) (local.get $n))
        (i32.wrap_i64 (global.get $g))))
    (call_indirect (type $binary) (i32.const 1) (i32.const 0))))"#;
    assert_eq!(found_in("plain", &assemble(plain)), None);
}

/// A SHARED MEMORY, AND A FLOAT THAT IS NOT THE MODULE'S OWN, ARE IN NO
/// CODE AT ALL: admission refuses a shared memory of the module, and
/// everything a module imports but a function (a memory, a global), for
/// every code and under every rule it is asked with. So the rule for a
/// claim's code need not say them, and this test is what holds it to that:
/// had admission admitted one, it would fail.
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
            for refusal in [
                admit_with(&wasm, &options, 0, scope).unwrap_err(),
                admit_for_a_claim(&wasm, &options, 0, scope).unwrap_err(),
            ] {
                assert_eq!(
                    (refusal.stage, &*refusal.reason),
                    (Stage::Declarations, words),
                    "{text}"
                );
            }
        }
    }
}

/// THE BOUND ON REFERENCES IS ADMISSION'S, FOR EVERY CODE. The rule for a
/// claim's code finds nothing in a reference type. Admission, by rules of
/// its own that are asked of a service's code too, refuses the type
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
/// admission's words under each of its four rules, as code and for a claim
/// alike (`claims.md`, section 7).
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
            for refusal in [
                admit_with(&wasm, &options, 0, scope).unwrap_err(),
                admit_for_a_claim(&wasm, &options, 0, scope).unwrap_err(),
            ] {
                assert_eq!((refusal.stage, &*refusal.reason), (stage, words), "{text}");
            }
        }
    }
    // (and what each is beside: the table of funcref, the same segment of
    // funcref, the same global with the null of its own type, the same
    // `select` with its type stated, each admitted as code and for a
    // claim)
    for text in [
        "(module (table 1 funcref))",
        "(module (global funcref (ref.null func)))",
        "(module (table 1 funcref) (elem (table 0) (i32.const 0) funcref (ref.null func)))",
        "(module (func (drop (select (result funcref) (ref.null func) (ref.null func) (i32.const 0)))))",
    ] {
        assert_eq!(found_in(text, &assemble(text)), None, "{text}");
    }
}

/// ADMISSION'S OWN REFUSAL COMES FIRST: the rule is asked of what admission
/// admitted, so code that admission refuses is refused in admission's
/// words for a claim too, whatever else it holds.
#[test]
fn what_admission_refuses_is_refused_in_its_own_words() {
    let options = VmOptions::default();
    // (a float, and an import that is no host function)
    let text = r#"(module
  (import "env" "nothing" (func))
  (func (param f32) unreachable f64.neg drop))"#;
    let wasm = assemble(text);
    let as_code = admit_with(&wasm, &options, 0, Scope::Chain).unwrap_err();
    assert_eq!(as_code.stage, Stage::Service);
    assert_eq!(
        admit_for_a_claim(&wasm, &options, 0, Scope::Chain).unwrap_err(),
        as_code
    );
    // (the same module where imports are not asked: the float is what is
    // left to refuse)
    assert_eq!(
        found_in(text, &wasm).as_deref(),
        Some("the type f32"),
        "{text}"
    );
}

// THE VECTORS (`doc/consensus/vectors/claim-code.json`): one JSON value
// with every case on a line of its own, so that the reader here is a line
// scanner and the crate needs no JSON library. The file is not made here:
// `claim_code_vectors.py`, beside it, puts each module together byte by
// byte and takes each verdict from the rule's numbers as the document
// states them, so the file is a reading of the rule that is not this
// crate's.

/// One case of the file: a module, and the words it is refused with for a
/// claim, or `None` where it is accepted; and whether the refusal is
/// admission's, for every code, and not the rule's.
struct Case {
    name: String,
    wasm: Vec<u8>,
    refused: Option<String>,
    by_admission: bool,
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
                    by_admission: false,
                }
            }
            [(n, name), (w, wasm), (v, verdict), (t, text)]
                if (&**n, &**w, &**v, &**verdict, &**t)
                    == ("name", "wasm", "verdict", "refuse", "text") =>
            {
                Case {
                    name: name.clone(),
                    wasm: bytes_of(wasm),
                    refused: Some(text.clone()),
                    by_admission: false,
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
                    by_admission: true,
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

/// ADMISSION FOR A CLAIM IS AS THE VECTORS SAY. A module of
/// `doc/consensus/vectors/claim-code.json` that the file does not say
/// admission refuses is admitted as code, and for a claim it is accepted
/// where the file says so and refused in the file's words where the file
/// says that. A module that the file says ADMISSION refuses is refused as
/// code, in the file's words, and for a claim in the same words and as the
/// same refusal: it is no refusal of the rule's. The cases: each of the
/// three types as a parameter,
/// a result, a local, a global, the result of a block, of a loop and of an
/// `if`, the type of a `select` that states one, and a parameter of a
/// function type that no function has; each of the three as the type of a
/// group of NO locals, refused, so the rule goes by the type a body writes
/// and not by the locals a function has; the operators at each end of each
/// range of the rule's numbers, and the operator just outside each end
/// (0xA7 among them); two operators of the prefix 0xFD and two of the
/// prefix 0xFE; a module of integers alone, with an integer type as a
/// parameter, a result, a local, a global and the result of a block; each
/// of i32 and i64 in each of the other four places, accepted, so what is
/// refused there is the type and not the place; funcref in each of the
/// nine places, accepted, so the types that code named by its hash may write
/// are not the two integer types alone; externref in each of the nine,
/// refused by admission, and where a reference type and no other is
/// written (a table of externref, an element segment that writes the type,
/// `ref.null` of it), refused by admission too; funcref
/// where no value type is written (a table of funcref, an element segment
/// that writes that type, with the flags 5, 6 and 7) and the operators of
/// references (`ref.null` of funcref, `ref.is_null`, `ref.func`,
/// `table.get`, `table.set`, each alone and all reached in one module),
/// accepted; the other operators of tables (`table.init`, `elem.drop`,
/// `table.copy`, `table.grow`, `table.size`, `table.fill` and
/// `call_indirect`, each alone and all reached in one module), accepted;
/// and a
/// module whose custom section `target_features` names `simd128` and that
/// holds no vector operator and no vector type, which is accepted: the rule
/// goes by what a module holds and takes nothing from a custom section,
/// and of that section admission reads the name alone. Every case that
/// differs is named, not the first alone.
#[test]
fn admission_for_a_claim_follows_the_vectors() {
    let cases = vector_cases();
    let mut differ = Vec::new();
    let options = VmOptions::default();
    for case in &cases {
        let said = if case.by_admission {
            // Refused as code, and for a claim as the same refusal.
            let as_code = admit_with(&case.wasm, &options, 0, Scope::Module).err();
            let for_a_claim = admit_for_a_claim(&case.wasm, &options, 0, Scope::Module).err();
            if as_code != for_a_claim {
                differ.push(format!(
                    "{}: as code {as_code:?} and for a claim {for_a_claim:?}",
                    case.name
                ));
            }
            as_code.map(|refusal| refusal.reason)
        } else {
            found_in(&case.name, &case.wasm).map(|found| format!("{found}{NONE}"))
        };
        if said != case.refused {
            differ.push(format!(
                "{}: the file has {:?} and admission says {said:?}",
                case.name, case.refused
            ));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
    // (a file of one verdict alone would hold admission to half of the
    // rule, and one with no refusal of admission's to none of the bound on
    // references)
    let refused = cases.iter().filter(|case| case.refused.is_some()).count();
    assert!(0 < refused && refused < cases.len(), "{refused}");
    let by_admission = cases.iter().filter(|case| case.by_admission).count();
    assert!(0 < by_admission && by_admission < refused, "{by_admission}");
}
