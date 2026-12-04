//! Where admission (psizam's parser, as ported) and the WebAssembly validator
//! differ, over the packed corpora, the limit probes and the mutations.
//!
//! This is a report held still, not a rule: admission never asks wasmparser.
//! The validator is the `wasmparser` crate at the version the node's engine
//! validates with, under the proposals the node enables in wasmtime
//! (`WasmtimeHost.hpp` `wasmFeatures`; the mapping to wasmparser's flags
//! below is this crate's reading of it, not taken from the engine).
//!
//! Two files in `tests/admission-data/recorded` are compared:
//!
//! `wasmparser-refuses.txt`: every input admission admits (as a module, no
//! service rules) and the validator refuses, with the validator's reason.
//! Each is a module the chain would store and the wasmtime engine would then
//! fail to compile. `NOTES.md` explains each kind.
//!
//! `wasmparser-accepts.txt`: how many inputs the validator accepts and
//! admission refuses, by admission's reason. These are the limits and the
//! proposals that are off, and psizam's stricter readings.
//!
//! `PSINODE_ADMISSION_RECORD=1 cargo test --test wasmparser_differences`
//! rewrites both (no C++ needed) after a deliberate change, and
//! `PSINODE_ADMISSION_SHOW=<part of a reason> cargo test ... -- --nocapture`
//! names the inputs behind a line of the second file.

mod support;

use psizam::admission::{admit_with, Scope};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use support::*;
use wasmparser::{Validator, WasmFeatures};

const MUTATIONS_PER_SEED: u32 = 14;

fn node_features() -> WasmFeatures {
    WasmFeatures::MUTABLE_GLOBAL
        | WasmFeatures::SATURATING_FLOAT_TO_INT
        | WasmFeatures::SIGN_EXTENSION
        | WasmFeatures::REFERENCE_TYPES
        // Not the GC proposal: wasmparser's switch for any reference type
        // being usable at all.
        | WasmFeatures::GC_TYPES
        | WasmFeatures::CALL_INDIRECT_OVERLONG
        | WasmFeatures::MULTI_VALUE
        | WasmFeatures::BULK_MEMORY
        | WasmFeatures::BULK_MEMORY_OPT
        | WasmFeatures::SIMD
        | WasmFeatures::RELAXED_SIMD
        | WasmFeatures::THREADS
        | WasmFeatures::FLOATS
        | WasmFeatures::WIDE_ARITHMETIC
}

/// A reason without what varies from module to module: numbers and quoted
/// names.
fn class(reason: &str) -> String {
    let mut out = String::new();
    let mut digits = false;
    for c in reason.chars() {
        if c.is_ascii_digit() {
            if !digits {
                out.push('N');
            }
            digits = true;
        } else {
            digits = false;
            out.push(c);
        }
    }
    out
}

#[test]
fn differences_with_the_webassembly_validator() {
    let mut seeds = read_pack("structured.pack");
    seeds.extend(read_pack("spec.pack"));
    seeds.extend(repo_modules());
    seeds.extend(
        probes()
            .into_iter()
            .filter(|p| p.settings.is_empty() && p.bytes.len() < 100_000),
    );
    let mut inputs = 0usize;
    let mut both = 0usize;
    let mut neither = 0usize;
    let mut refuses = String::new();
    let mut refused = 0usize;
    let mut accepts: BTreeMap<String, usize> = BTreeMap::new();
    let features = node_features();
    let mut look = |case: &Case| {
        inputs += 1;
        let admitted = admit_with(&case.bytes, &case.options(), 0, Scope::Module);
        let valid = Validator::new_with_features(features).validate_all(&case.bytes);
        match (admitted, valid) {
            (Ok(_), Ok(_)) => both += 1,
            (Err(_), Err(_)) => neither += 1,
            (Ok(_), Err(error)) => {
                refused += 1;
                let _ = writeln!(refuses, "{}\t{}", case.id, error.message());
            }
            (Err(refusal), Ok(_)) => {
                if std::env::var_os("PSINODE_ADMISSION_SHOW")
                    .is_some_and(|show| refusal.reason.contains(show.to_str().unwrap_or("\0")))
                {
                    println!("{}\t{}", case.id, refusal.reason);
                }
                *accepts.entry(class(&refusal.reason)).or_default() += 1
            }
        }
    };
    for seed in &seeds {
        look(seed);
        for i in 0..MUTATIONS_PER_SEED {
            look(&Case::new(
                format!("{}#{i}", seed.id),
                mutate(&seed.bytes, i),
            ));
        }
    }
    // (The limit probes with a setting are left out: the validator has no
    // limits to set.)
    let mut accepts_text = String::new();
    for (reason, count) in &accepts {
        let _ = writeln!(accepts_text, "{count}\t{reason}");
    }
    println!(
        "{inputs} inputs: {both} admitted and valid, {neither} refused and invalid, {refused} \
         admitted and invalid, {} refused and valid",
        accepts.values().sum::<usize>()
    );
    let dir = data_dir().join("recorded");
    if std::env::var_os("PSINODE_ADMISSION_RECORD").is_some() {
        std::fs::write(dir.join("wasmparser-refuses.txt"), &refuses).expect("written");
        std::fs::write(dir.join("wasmparser-accepts.txt"), &accepts_text).expect("written");
    }
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).expect("a recorded file");
    assert_eq!(
        refuses,
        read("wasmparser-refuses.txt"),
        "admitted, and refused by the validator"
    );
    assert_eq!(
        accepts_text,
        read("wasmparser-accepts.txt"),
        "refused, and accepted by the validator"
    );
}
