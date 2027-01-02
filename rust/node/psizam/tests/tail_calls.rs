//! Tail calls, which code version 2 has and versions 0 and 1 do not
//! (`doc/consensus/tail-calls.md`).
//!
//! The cases are stated here, by hand. `doc/consensus/vectors/tail-calls.json`
//! is this file's cases with the modules' bytes, for a second implementation:
//! the first test holds the file to what the cases say
//! (`PSIBASE_WRITE_VECTORS=1` writes it), and the tests of admission and of
//! the runs read the file and nothing else, so the file is enough.
//!
//! Below the vectors: what the corpora say about version 2 against the
//! WebAssembly validator, and what can only be asked of this engine (the
//! native stack, the engine configuration, fuel).

mod support;

use psizam::admission::{admit_with, Scope, VmOptions};
use psizam::engine::testing::{run_scenario, Double};
use psizam::engine::{
    admits_tail_calls, artifact_key, host_imports, stack_meter, ArtifactCache, CodeKey,
    EngineHandle, EngineOptions, FloatProfile, Host, HostContext, HostError, HostResult, Instance,
    InstanceLimits, Module, ModuleCache, ObtainError, Ptr, Runtime, Runtimes, Span, Value,
    STACK_USAGE_FOR_CALL,
};
use std::path::PathBuf;
use support::{mutate, read_pack, Case};
use wasmparser::{Validator, WasmFeatures};

const NOT_ENABLED: &str = "tail calls not enabled: tail calls not enabled";
/// What a call ends with where its fuel is used up.
const OUT_OF_FUEL: &str = "wasm trap: all fuel consumed by WebAssembly";
const OVERFLOW: &str = "trap:stack_overflow\tstack overflow";
/// `psibase_alloc` itself did not fit in what the host function left it.
const ALLOC_OVERFLOW: &str = "host\tpsibase_alloc: stack overflow";
/// a = b = 1 + 2^-30, c = -(1 + 2^-29)
const MADD: &str = "call:madd:f64:3ff0000000400000,f64:3ff0000000400000,f64:bff0000000800000";

fn vectors_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../doc/consensus/vectors")
}

/// The modules of the vectors, in the file's order: `tail-calls/NAME.wat`.
const MODULES: [&str; 34] = [
    "recursion",
    "frames",
    "indirect",
    "signatures",
    "results",
    "traps",
    "host",
    "dead-code",
    "plain",
    "bad-function-index",
    "bad-result",
    "bad-result-type",
    "bad-argument",
    "missing-argument",
    "indirect-bad-type-index",
    "indirect-bad-result",
    "indirect-no-table",
    "indirect-missing-index",
    "indirect-bad-table-index",
    "indirect-externref-table",
    "nested",
    "madd",
    "blocks",
    "start",
    "sixteen-results",
    "indirect-order",
    "host-table",
    "host-alloc",
    "order-result-argument",
    "order-no-table-missing-index",
    "order-missing-index-table-index",
    "return-call-ref",
    "call-ref",
    "types",
];

fn assemble(name: &str) -> Vec<u8> {
    let path = vectors_dir().join("tail-calls").join(format!("{name}.wat"));
    wat::parse_file(&path).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// What admission says of a module under a code version: the stack cost of
/// each function it defines, or the refusal's text.
type Verdict = Result<&'static [u32], &'static str>;

/// Admitted under version 2, with these costs (each is derived in the
/// module's `.wat`); refused under versions 0 and 1.
const ADMITTED: [(&str, &[u32]); 16] = [
    ("recursion", &[28, 28]),
    ("frames", &[280, 28, 24, 24, 284]),
    ("indirect", &[28, 280, 32, 32, 32]),
    ("signatures", &[120, 128]),
    ("results", &[48, 80]),
    ("traps", &[24, 32, 28, 32, 40, 20]),
    ("host", &[56, 20, 128, 128, 112]),
    ("dead-code", &[48, 16]),
    ("nested", &[28, 40, 28, 264, 24, 20]),
    ("blocks", &[20, 28, 32, 32, 28, 40]),
    ("start", &[20, 16, 20]),
    ("sixteen-results", &[144, 272]),
    ("indirect-order", &[284, 32]),
    ("host-table", &[48, 28, 24]),
    ("host-alloc", &[48, 60, 20, 40, 104, 104, 64]),
    ("types", &[280, 28, 32, 28, 32, 28]),
];

/// Refused under version 2 with this text, said twice as every refusal of
/// the parser is; refused under versions 0 and 1 for the tail call itself.
const REFUSED: [(&str, &str); 13] = [
    (
        "bad-function-index",
        "return_call function index out of range",
    ),
    ("bad-result", "return_call type mismatch"),
    ("bad-result-type", "return_call type mismatch"),
    ("bad-argument", "wrong type"),
    ("missing-argument", "wrong type"),
    (
        "indirect-bad-type-index",
        "return_call_indirect type index out of range",
    ),
    ("indirect-bad-result", "return_call_indirect type mismatch"),
    ("indirect-no-table", "return_call_indirect requires a table"),
    ("indirect-missing-index", "wrong type"),
    (
        "indirect-bad-table-index",
        "return_call_indirect table index out of range",
    ),
    // Where two checks fail, the first of the rule's order gives the text.
    ("order-result-argument", "return_call type mismatch"),
    (
        "order-no-table-missing-index",
        "return_call_indirect requires a table",
    ),
    ("order-missing-index-table-index", "wrong type"),
];

/// A table that does not hold `funcref` is refused under every version by
/// the first pass over the declarations, before the parser reads a function:
/// the parser's own `return_call_indirect requires funcref table` (and
/// `call_indirect requires funcref table`) is never the text.
const NO_FUNCREF_TABLE: &str = "native WASM requires a funcref table";

/// No tail call in these: the same under every version. (`madd` is the
/// float profile's, which the runs tell apart.)
const ALIKE: [(&str, &[u32]); 2] = [("plain", &[32, 28]), ("madd", &[88])];

/// The instructions of the typed-reference proposal are no version's:
/// `call_ref` (0x14) and `return_call_ref` (0x15) are not instructions.
const NO_INSTRUCTION: &str = "Illegal instruction: Illegal instruction";

/// A version above 2 is none: nothing of the module is read.
const NO_VERSION: &str = "vmVersion is not supported";

fn twice(text: &'static str) -> &'static str {
    Box::leak(format!("{text}: {text}").into_boxed_str())
}

fn admission_cases() -> Vec<(&'static str, u8, Verdict)> {
    let mut cases = Vec::new();
    for (module, costs) in ADMITTED {
        cases.push((module, 0, Err(NOT_ENABLED)));
        cases.push((module, 1, Err(NOT_ENABLED)));
        cases.push((module, 2, Ok(costs)));
    }
    for (module, text) in REFUSED {
        cases.push((module, 0, Err(NOT_ENABLED)));
        cases.push((module, 1, Err(NOT_ENABLED)));
        cases.push((module, 2, Err(twice(text))));
    }
    for version in [0, 1, 2] {
        cases.push(("indirect-externref-table", version, Err(NO_FUNCREF_TABLE)));
    }
    for (module, costs) in ALIKE {
        for version in [0, 1, 2] {
            cases.push((module, version, Ok(costs)));
        }
    }
    for module in ["return-call-ref", "call-ref"] {
        for version in [0, 1, 2] {
            cases.push((module, version, Err(NO_INSTRUCTION)));
        }
    }
    for module in ["recursion", "plain"] {
        cases.push((module, 3, Err(NO_VERSION)));
    }
    cases
}

struct Run {
    module: &'static str,
    version: u8,
    /// `module`, or `service`: admitted as a service and run with the test
    /// double of the host functions.
    mode: &'static str,
    steps: &'static [&'static str],
    /// What each call prints after ` -> `, in order.
    outcomes: &'static [&'static str],
}

const fn run(
    module: &'static str,
    steps: &'static [&'static str],
    outcomes: &'static [&'static str],
) -> Run {
    Run {
        module,
        version: 2,
        mode: "module",
        steps,
        outcomes,
    }
}

fn runs() -> Vec<Run> {
    vec![
        // A million tail calls in the budget of one function (28), to the
        // byte; the same recursion by `call` needs 28 a level.
        run(
            "recursion",
            &[
                "stack=28",
                "call:down:i32:1000000",
                "stack=27",
                "call:down:i32:0",
            ],
            &["ok i32:7", OVERFLOW],
        ),
        run(
            "recursion",
            &[
                "stack=55",
                "call:down_call:i32:1",
                "stack=56",
                "call:down_call:i32:1",
                "stack=1048576",
                "call:down_call:i32:1000000",
            ],
            &[OVERFLOW, "ok i32:7", OVERFLOW],
        ),
        // Into a larger frame: the caller's own cost (28) must fit, then
        // the callee's (280), and not their sum. By `call` it is the sum.
        run(
            "frames",
            &[
                "stack=27",
                "call:small_to_big:i32:5",
                "stack=279",
                "call:small_to_big:i32:5",
                "stack=280",
                "call:small_to_big:i32:5",
            ],
            &[OVERFLOW, OVERFLOW, "ok i32:5"],
        ),
        run(
            "frames",
            &[
                "stack=303",
                "call:small_calls_big:i32:5",
                "stack=304",
                "call:small_calls_big:i32:5",
            ],
            &[OVERFLOW, "ok i32:5"],
        ),
        // Out of a larger frame: its cost (284) is the whole of it.
        run(
            "frames",
            &[
                "stack=283",
                "call:big_to_small:i32:5",
                "stack=284",
                "call:big_to_small:i32:5",
            ],
            &[OVERFLOW, "ok i32:5"],
        ),
        // return_call_indirect to a type that is not the calling
        // function's: a call and a return. via costs 32 and $inc 28: 32 +
        // 28, as by call_indirect.
        run(
            "indirect",
            &[
                "stack=31",
                "call:via:i32:0,i32:41",
                "stack=59",
                "call:via:i32:0,i32:41",
                "stack=60",
                "call:via:i32:0,i32:41",
                "stack=59",
                "call:via_call:i32:0,i32:41",
                "stack=60",
                "call:via_call:i32:0,i32:41",
            ],
            &[OVERFLOW, OVERFLOW, "ok i32:42", OVERFLOW, "ok i32:42"],
        ),
        // To the function with the larger frame (280), through the table:
        // 32 + 280.
        run(
            "indirect",
            &[
                "stack=311",
                "call:via:i32:1,i32:41",
                "stack=312",
                "call:via:i32:1,i32:41",
            ],
            &[OVERFLOW, "ok i32:41"],
        ),
        // A function of another type, an empty slot, past the table's end;
        // the instance goes on afterwards.
        run(
            "indirect",
            &[
                "call:via:i32:2,i32:41",
                "call:via:i32:3,i32:41",
                "call:via:i32:4,i32:41",
                "call:via:i32:0,i32:1",
            ],
            &[
                "trap:bad_signature\twasm trap: indirect call type mismatch",
                "trap:indirect_call_to_null\twasm trap: uninitialized element",
                "trap:table_out_of_bounds\twasm trap: undefined element: out of bounds table access",
                "ok i32:2",
            ],
        ),
        // Functions with different parameter lists tail-calling each
        // other: each tail call is a call and a return, and every level
        // stays charged, $narrow 120 and $wide 128 in turn.
        run(
            "signatures",
            &[
                "stack=119",
                "call:narrow:i64:0",
                "stack=120",
                "call:narrow:i64:0",
                "stack=247",
                "call:narrow:i64:1",
                "stack=248",
                "call:narrow:i64:1",
                "stack=367",
                "call:narrow:i64:2",
                "stack=368",
                "call:narrow:i64:2",
            ],
            &[
                OVERFLOW, "ok i64:0", OVERFLOW, "ok i64:66", OVERFLOW, "ok i64:0",
            ],
        ),
        // Under the default budget, 1,048,576: 4,228 pairs of 248 are
        // 1,048,544, and one more $narrow does not fit.
        run(
            "signatures",
            &["call:narrow:i64:8455", "call:narrow:i64:8456"],
            &["ok i64:66", OVERFLOW],
        ),
        run(
            "results",
            &["stack=79", "call:four_tail", "stack=80", "call:four_tail"],
            &[OVERFLOW, "ok i64:1 i64:2 i64:3 i64:4"],
        ),
        // Traps in code reached by a tail call.
        run(
            "traps",
            &[
                "call:tail_unreachable:i32:1",
                "call:seven",
                "call:tail_div:i32:7,i32:0",
                "call:tail_div:i32:7,i32:2",
            ],
            &[
                "trap:unreachable\twasm trap: wasm `unreachable` instruction executed",
                "ok i32:7",
                "trap:integer_division_by_zero\twasm trap: integer divide by zero",
                "ok i32:3",
            ],
        ),
        // An endless chain of tail calls in the budget of one function:
        // only the time limit ends it.
        run(
            "traps",
            &["stack=40", "interrupt=50", "call:spin:i64:0"],
            &["timeout\ttrap:interrupt\twasm trap: interrupt"],
        ),
        // The host function `call` needs 4,096 of what remains and the
        // service it enters (`called`, 56) gets the rest. Reached by a
        // tail call from a function of its own type it sees the whole
        // budget of the function that made it; by a call, that budget less
        // the function's cost (128), and so by a tail call from a function
        // of another type.
        Run {
            mode: "service",
            ..run(
                "host",
                &[
                    "stack=4095",
                    "call:of_its_type:i64:0,i64:0,i64:0,i32:0,i32:0,i64:0,i32:256,i32:8",
                    "call:entered",
                    "stack=4151",
                    "call:of_its_type:i64:0,i64:0,i64:0,i32:0,i32:0,i64:0,i32:256,i32:8",
                    "call:entered",
                    "stack=4152",
                    "call:of_its_type:i64:0,i64:0,i64:0,i32:0,i32:0,i64:0,i32:256,i32:8",
                    "call:entered",
                ],
                &[
                    "host\tstack overflow",
                    "ok i32:0",
                    OVERFLOW,
                    "ok i32:0",
                    "ok i64:0",
                    "ok i32:1",
                ],
            )
        },
        Run {
            mode: "service",
            ..run(
                "host",
                &[
                    "stack=4223",
                    "call:by_call",
                    "call:entered",
                    "stack=4279",
                    "call:by_call",
                    "call:entered",
                    "stack=4280",
                    "call:by_call",
                    "call:entered",
                ],
                &[
                    "host\tstack overflow",
                    "ok i32:0",
                    OVERFLOW,
                    "ok i32:0",
                    "ok i64:0",
                    "ok i32:1",
                ],
            )
        },
        Run {
            mode: "service",
            ..run(
                "host",
                &[
                    "stack=4223",
                    "call:by_tail_call",
                    "call:entered",
                    "stack=4279",
                    "call:by_tail_call",
                    "call:entered",
                    "stack=4280",
                    "call:by_tail_call",
                    "call:entered",
                ],
                &[
                    "host\tstack overflow",
                    "ok i32:0",
                    OVERFLOW,
                    "ok i32:0",
                    "ok i64:0",
                    "ok i32:1",
                ],
            )
        },
        run(
            "dead-code",
            &["call:never"],
            &["trap:unreachable\twasm trap: wasm `unreachable` instruction executed"],
        ),
        // No tail call: the same under every version.
        Run {
            version: 0,
            ..run("plain", &["call:twice:i32:21"], &["ok i32:42"])
        },
        Run {
            version: 1,
            ..run("plain", &["call:twice:i32:21"], &["ok i32:42"])
        },
        run("plain", &["call:twice:i32:21"], &["ok i32:42"]),
        // The budget through calls and a tail call together (`nested.wat`
        // says the arithmetic). `stage` says how far a run came: 1 outer,
        // 2 f, 3 g, 4 leaf, 5 outer after f returned, 6 big. What an
        // implementation with another rule would print, and where:
        //
        // | another rule | differs after |
        // |---|---|
        // | a tail call charged as a call (g entered with r - 24 - 28) | `stack=64`: stage 2, here 3 |
        // | no check when a function is entered by a tail call | `stack=52`: stage 3, here 2 |
        // | the function that makes the tail call not checked itself | `stack=24`: stage 2, here 1 |
        // | g entered with the budget of the outermost call (r) | `stack=52`: stage 3, here 2 |
        // | g checked but not charged (leaf entered with r - 24) | `stack=64`: stage 5, here 3 |
        // | outer's budget wrong after f returned: too little | `stack=288`: a stack overflow, here `ok` |
        // | the same, too much | `stack=287`: `ok`, here a stack overflow |
        run(
            "nested",
            &[
                "stack=23",
                "call:outer:i32:5",
                "call:stage",
                "stack=24",
                "call:outer:i32:5",
                "call:stage",
                "stack=51",
                "call:outer:i32:5",
                "call:stage",
                "stack=52",
                "call:outer:i32:5",
                "call:stage",
                "stack=63",
                "call:outer:i32:5",
                "call:stage",
                "stack=64",
                "call:outer:i32:5",
                "call:stage",
                "stack=91",
                "call:outer:i32:5",
                "call:stage",
                "stack=92",
                "call:outer:i32:5",
                "call:stage",
                "stack=287",
                "call:outer:i32:5",
                "call:stage",
                "stack=288",
                "call:outer:i32:5",
                "call:stage",
            ],
            &[
                OVERFLOW, "ok i32:0", OVERFLOW, "ok i32:1", OVERFLOW, "ok i32:1", OVERFLOW,
                "ok i32:2", OVERFLOW, "ok i32:2", OVERFLOW, "ok i32:3", OVERFLOW, "ok i32:3",
                OVERFLOW, "ok i32:5", OVERFLOW, "ok i32:5", "ok i32:5", "ok i32:6",
            ],
        ),
        // The float profile of a version: (1 + 2^-30)^2 - (1 + 2^-29) is 0
        // where the product is rounded before the sum (version 0, strict)
        // and 2^-60 where it is not (versions 1 and 2, performance).
        Run {
            version: 0,
            ..run("madd", &[MADD], &["ok f64:0000000000000000"])
        },
        Run {
            version: 1,
            ..run("madd", &[MADD], &["ok f64:3c30000000000000"])
        },
        run("madd", &[MADD], &["ok f64:3c30000000000000"]),
        // Tail calls inside a block and a loop of another type, code after
        // a tail call, two tail calls in one block: what each returns, and
        // the budget each needs. `in_block` and `in_loop` (32) call a
        // function of another type (20): their cost and its. `after` and
        // `two` call one of their own type that costs less: their cost and
        // no more.
        run(
            "blocks",
            &[
                "stack=31",
                "call:in_block:i32:9",
                "stack=51",
                "call:in_block:i32:9",
                "call:in_loop:i32:9",
                "stack=52",
                "call:in_block:i32:9",
                "call:in_loop:i32:9",
                "stack=27",
                "call:after:i32:4",
                "stack=28",
                "call:after:i32:4",
                "stack=39",
                "call:two",
                "stack=40",
                "call:two",
            ],
            &[
                OVERFLOW, OVERFLOW, OVERFLOW, "ok i32:1", "ok i32:1", OVERFLOW, "ok i32:5",
                OVERFLOW, "ok i32:1",
            ],
        ),
        // The start function ran, tail call and all, before `get`.
        run("start", &["call:get"], &["ok i32:7"]),
        run(
            "sixteen-results",
            &["stack=271", "call:tail16", "stack=272", "call:tail16"],
            &[
                OVERFLOW,
                "ok i64:1 i64:2 i64:3 i64:4 i64:5 i64:6 i64:7 i64:8 i64:9 i64:10 i64:11 i64:12 \
                 i64:13 i64:14 i64:15 i64:16",
            ],
        ),
        // The traps of return_call_indirect are taken in the function that
        // holds the instruction, which must itself fit (32); the function
        // in slot 0 costs 284 and is of another type: a type mismatch, not
        // a stack overflow.
        run(
            "indirect-order",
            &[
                "stack=31",
                "call:via:i32:0,i32:1",
                "stack=32",
                "call:via:i32:0,i32:1",
                "call:via:i32:1,i32:1",
                "call:via:i32:2,i32:1",
            ],
            &[
                OVERFLOW,
                "trap:bad_signature\twasm trap: indirect call type mismatch",
                "trap:indirect_call_to_null\twasm trap: uninitialized element",
                "trap:table_out_of_bounds\twasm trap: undefined element: out of bounds table access",
            ],
        ),
        // A host function in a table, reached by return_call_indirect.
        Run {
            mode: "service",
            ..run(
                "host-table",
                &["call:by_table", "call:time"],
                &["ok i32:0", "ok i64:81985529216486897"],
            )
        },
        // A host function that runs `psibase_alloc` (60) for its answer:
        // 4,096 of what remains, then the export. By a tail call from a
        // function of its own type it is asked of the whole budget; by a
        // call from a function of 104, of the budget less 104, and so by a
        // tail call from a function of another type.
        Run {
            mode: "service",
            ..run(
                "host-alloc",
                &[
                    "call:put",
                    "stack=4095",
                    "call:get_of_its_type:i32:0,i32:16,i32:1,i32:0,i32:0,i32:0",
                    "call:allocs",
                    "stack=4155",
                    "call:get_of_its_type:i32:0,i32:16,i32:1,i32:0,i32:0,i32:0",
                    "call:allocs",
                    "stack=4156",
                    "call:get_of_its_type:i32:0,i32:16,i32:1,i32:0,i32:0,i32:0",
                    "call:allocs",
                ],
                &[
                    "ok i64:-1",
                    "host\tstack overflow",
                    "ok i32:0",
                    ALLOC_OVERFLOW,
                    "ok i32:0",
                    "ok i64:21474837504",
                    "ok i32:1",
                ],
            )
        },
        Run {
            mode: "service",
            ..run(
                "host-alloc",
                &[
                    "call:put",
                    "stack=4199",
                    "call:get_by_call",
                    "call:allocs",
                    "stack=4259",
                    "call:get_by_call",
                    "call:allocs",
                    "stack=4260",
                    "call:get_by_call",
                    "call:allocs",
                ],
                &[
                    "ok i64:-1",
                    "host\tstack overflow",
                    "ok i32:0",
                    ALLOC_OVERFLOW,
                    "ok i32:0",
                    "ok i64:21474837504",
                    "ok i32:1",
                ],
            )
        },
        Run {
            mode: "service",
            ..run(
                "host-alloc",
                &[
                    "call:put",
                    "stack=4199",
                    "call:get_by_tail_call",
                    "call:allocs",
                    "stack=4259",
                    "call:get_by_tail_call",
                    "call:allocs",
                    "stack=4260",
                    "call:get_by_tail_call",
                    "call:allocs",
                ],
                &[
                    "ok i64:-1",
                    "host\tstack overflow",
                    "ok i32:0",
                    ALLOC_OVERFLOW,
                    "ok i32:0",
                    "ok i64:21474837504",
                    "ok i32:1",
                ],
            )
        },
        // A TAIL CALL TAKES THE PLACE OF THE FUNCTION THAT MAKES IT ONLY
        // WHERE THE FUNCTION CALLED HAS THAT FUNCTION'S OWN TYPE
        // (`types.wat` says the arithmetic). `$big` costs 280. Of its own
        // type, named, through the table, and under another index of the
        // same type: entered with the whole budget. Of another type,
        // named and through the table: a call and a return, entered with
        // the budget less the calling function's 32. What an
        // implementation with another rule would print, and where:
        //
        // | another rule | differs after |
        // |---|---|
        // | a tail call to another type takes its place too | `stack=311`: `ok`, here a stack overflow |
        // | no tail call takes a place | `stack=280`: a stack overflow, here `ok` |
        // | a type is the same only under the same index | `stack=280`, `under_another_index`: a stack overflow, here `ok` |
        run(
            "types",
            &[
                "stack=279",
                "call:same:i32:5",
                "call:same_through_the_table:i32:5",
                "call:under_another_index:i32:5",
                "stack=280",
                "call:same:i32:5",
                "call:same_through_the_table:i32:5",
                "call:under_another_index:i32:5",
                "stack=311",
                "call:another:i32:9,i32:5",
                "call:another_through_the_table:i32:0,i32:5",
                "stack=312",
                "call:another:i32:9,i32:5",
                "call:another_through_the_table:i32:0,i32:5",
            ],
            &[
                OVERFLOW, OVERFLOW, OVERFLOW, "ok i32:5", "ok i32:5", "ok i32:5", OVERFLOW,
                OVERFLOW, "ok i32:5", "ok i32:5",
            ],
        ),
    ]
}

// The vectors file: one JSON value, every entry of an array on a line of
// its own, so that the reader below is a line scanner and the crate needs
// no JSON library.

#[derive(Debug, Clone, PartialEq)]
enum Field {
    Text(String),
    Number(u64),
    Texts(Vec<String>),
    Numbers(Vec<u64>),
}

type Entry = Vec<(&'static str, Field)>;

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            '\t' => out += "\\t",
            '\n' => out += "\\n",
            c => {
                assert!(c >= ' ', "a control character in the vectors");
                out.push(c)
            }
        }
    }
    out.push('"');
    out
}

fn entry_line(entry: &Entry) -> String {
    let members: Vec<String> = entry
        .iter()
        .map(|(name, field)| {
            let value = match field {
                Field::Text(text) => quoted(text),
                Field::Number(n) => n.to_string(),
                Field::Texts(texts) => {
                    let items: Vec<String> = texts.iter().map(|t| quoted(t)).collect();
                    format!("[{}]", items.join(", "))
                }
                Field::Numbers(numbers) => {
                    let items: Vec<String> = numbers.iter().map(u64::to_string).collect();
                    format!("[{}]", items.join(", "))
                }
            };
            format!("{}: {value}", quoted(name))
        })
        .collect();
    format!("{{{}}}", members.join(", "))
}

const WHAT: &str = "Tail calls under code version 2 (doc/consensus/tail-calls.md, which says how \
to read this file). Written by rust/node/psizam/tests/tail_calls.rs with PSIBASE_WRITE_VECTORS=1 \
from the cases stated there and the modules in tail-calls/*.wat: do not edit. modules: the bytes \
of each module in lower-case hex. admission: what admission without the rules for a service says \
of a module under a code version: accept with the stack cost of each function it defines, or \
refuse with the text. runs: the steps of the engine's scenario runner on a new instance of the \
module under the version, and the line each call prints.";

/// The file as the cases of this source say it.
fn vectors_text() -> String {
    let text = |t: &str| Field::Text(t.to_string());
    let mut out = format!("{{\n \"what\": {},\n \"modules\": [\n", quoted(WHAT));
    let section = |out: &mut String, entries: Vec<Entry>, last: bool| {
        let lines: Vec<String> = entries
            .iter()
            .map(|e| format!("  {}", entry_line(e)))
            .collect();
        *out += &lines.join(",\n");
        *out += if last { "\n ]\n" } else { "\n ],\n" };
    };
    let modules = MODULES
        .iter()
        .map(|name| {
            let hex: String = assemble(name).iter().map(|b| format!("{b:02x}")).collect();
            vec![("name", text(name)), ("wasm", Field::Text(hex))]
        })
        .collect();
    section(&mut out, modules, false);
    out += " \"admission\": [\n";
    let admission = admission_cases()
        .into_iter()
        .map(|(module, version, verdict)| {
            let mut entry = vec![
                ("module", text(module)),
                ("version", Field::Number(version.into())),
            ];
            match verdict {
                Ok(costs) => {
                    entry.push(("verdict", text("accept")));
                    entry.push((
                        "costs",
                        Field::Numbers(costs.iter().map(|&c| c.into()).collect()),
                    ));
                }
                Err(refusal) => {
                    entry.push(("verdict", text("refuse")));
                    entry.push(("text", text(refusal)));
                }
            }
            entry
        })
        .collect();
    section(&mut out, admission, false);
    out += " \"runs\": [\n";
    let runs = runs()
        .into_iter()
        .map(|run| {
            let calls: Vec<&str> = run
                .steps
                .iter()
                .copied()
                .filter(|step| step.starts_with("call:"))
                .collect();
            assert_eq!(calls.len(), run.outcomes.len(), "{}", run.module);
            let expect = calls
                .iter()
                .zip(run.outcomes)
                .map(|(call, outcome)| format!("{call} -> {outcome}"))
                .collect();
            vec![
                ("module", text(run.module)),
                ("version", Field::Number(run.version.into())),
                ("mode", text(run.mode)),
                (
                    "steps",
                    Field::Texts(run.steps.iter().map(|s| s.to_string()).collect()),
                ),
                ("expect", Field::Texts(expect)),
            ]
        })
        .collect();
    section(&mut out, runs, true);
    out += "}\n";
    out
}

/// One entry of the file: `{"name": value, ...}` where a value is a string,
/// a number, or an array of strings or of numbers.
struct Scanner<'a> {
    rest: &'a str,
}

impl<'a> Scanner<'a> {
    fn skip(&mut self, what: &str) -> bool {
        self.rest = self.rest.trim_start();
        match self.rest.strip_prefix(what) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn expect(&mut self, what: &str) {
        assert!(self.skip(what), "expected {what} before: {}", self.rest);
    }

    fn string(&mut self) -> String {
        self.expect("\"");
        let mut out = String::new();
        let mut chars = self.rest.char_indices();
        loop {
            let (at, c) = chars.next().expect("the end of a string");
            match c {
                '"' => {
                    self.rest = &self.rest[at + 1..];
                    return out;
                }
                '\\' => match chars.next().expect("an escape").1 {
                    't' => out.push('\t'),
                    'n' => out.push('\n'),
                    c @ ('"' | '\\') => out.push(c),
                    c => panic!("escape \\{c}"),
                },
                c => out.push(c),
            }
        }
    }

    fn number(&mut self) -> u64 {
        self.rest = self.rest.trim_start();
        let digits = self.rest.len()
            - self
                .rest
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .len();
        let (number, rest) = self.rest.split_at(digits);
        self.rest = rest;
        number.parse().expect("a number")
    }

    fn value(&mut self) -> Field {
        self.rest = self.rest.trim_start();
        if self.rest.starts_with('"') {
            return Field::Text(self.string());
        }
        if !self.skip("[") {
            return Field::Number(self.number());
        }
        let (mut texts, mut numbers) = (Vec::new(), Vec::new());
        while !self.skip("]") {
            if self.rest.trim_start().starts_with('"') {
                texts.push(self.string());
            } else {
                numbers.push(self.number());
            }
            self.skip(",");
        }
        assert!(texts.is_empty() || numbers.is_empty());
        if numbers.is_empty() {
            Field::Texts(texts)
        } else {
            Field::Numbers(numbers)
        }
    }

    fn entry(line: &'a str) -> Vec<(String, Field)> {
        let mut scanner = Scanner { rest: line };
        scanner.expect("{");
        let mut entry = Vec::new();
        while !scanner.skip("}") {
            let name = scanner.string();
            scanner.expect(":");
            entry.push((name, scanner.value()));
            scanner.skip(",");
        }
        entry
    }
}

struct Vectors {
    modules: Vec<(String, Vec<u8>)>,
    admission: Vec<Vec<(String, Field)>>,
    runs: Vec<Vec<(String, Field)>>,
}

fn member<'e>(entry: &'e [(String, Field)], name: &str) -> &'e Field {
    &entry
        .iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("no member {name}"))
        .1
}

fn text_of<'e>(entry: &'e [(String, Field)], name: &str) -> &'e str {
    match member(entry, name) {
        Field::Text(text) => text,
        other => panic!("{name} is {other:?}"),
    }
}

fn number_of(entry: &[(String, Field)], name: &str) -> u64 {
    match member(entry, name) {
        Field::Number(n) => *n,
        other => panic!("{name} is {other:?}"),
    }
}

fn texts_of<'e>(entry: &'e [(String, Field)], name: &str) -> &'e [String] {
    match member(entry, name) {
        Field::Texts(texts) => texts,
        other => panic!("{name} is {other:?}"),
    }
}

/// The file itself, read as a second implementation reads it.
fn read_vectors() -> Vectors {
    let path = vectors_dir().join("tail-calls.json");
    let file = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut vectors = Vectors {
        modules: Vec::new(),
        admission: Vec::new(),
        runs: Vec::new(),
    };
    let mut section = "";
    for line in file.lines() {
        if let Some(name) = line
            .strip_prefix(" \"")
            .and_then(|l| l.strip_suffix("\": ["))
        {
            section = name;
        } else if line.starts_with("  {") {
            let entry = Scanner::entry(line.trim_end_matches(','));
            match section {
                "modules" => {
                    let hex = text_of(&entry, "wasm");
                    let bytes = (0..hex.len() / 2)
                        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex"))
                        .collect();
                    vectors
                        .modules
                        .push((text_of(&entry, "name").to_string(), bytes));
                }
                "admission" => vectors.admission.push(entry),
                "runs" => vectors.runs.push(entry),
                other => panic!("an entry in section {other:?}"),
            }
        }
    }
    vectors
}

impl Vectors {
    fn wasm(&self, name: &str) -> &[u8] {
        &self
            .modules
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("no module {name}"))
            .1
    }
}

#[test]
fn the_vectors_file_is_what_the_cases_say() {
    let text = vectors_text();
    let path = vectors_dir().join("tail-calls.json");
    if std::env::var_os("PSIBASE_WRITE_VECTORS").is_some() {
        std::fs::write(&path, &text).expect("written");
    }
    let file = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        file == text,
        "{} is not what the cases of this test say: PSIBASE_WRITE_VECTORS=1 writes it",
        path.display()
    );
    // And the reader reads all of it.
    let vectors = read_vectors();
    assert_eq!(vectors.modules.len(), MODULES.len());
    assert_eq!(vectors.admission.len(), admission_cases().len());
    assert_eq!(vectors.runs.len(), runs().len());
    // (admitted and refused under 2, each under three versions; the table of
    // externref; those alike under every version; the two that are not
    // instructions; version 3)
    assert_eq!(
        vectors.admission.len(),
        16 * 3 + 13 * 3 + 3 + 2 * 3 + 2 * 3 + 2
    );
    assert_eq!((vectors.modules.len(), vectors.runs.len()), (34, 33));
}

/// Versions 0 and 1 refuse a tail call with the text they had; version 2
/// admits it, with the costs the rule gives, or refuses it with the text of
/// the first check that fails. A refusal says of itself whether it is of a
/// tail-call instruction under a version that has none
/// (`Refusal::is_for_a_tail_call`, which a node asks where code is named by
/// its id): the refusals with that text in the vectors, and no other.
#[test]
fn admission_follows_the_vectors() {
    let vectors = read_vectors();
    assert!(!vectors.admission.is_empty());
    // (every entry is looked at; all that differ are named)
    let mut differing = Vec::new();
    for entry in &vectors.admission {
        let (module, version) = (text_of(entry, "module"), number_of(entry, "version") as u8);
        let outcome = admit_with(
            vectors.wasm(module),
            &VmOptions::default(),
            version,
            Scope::Module,
        );
        let name = format!("{module} under version {version}");
        let stated = match text_of(entry, "verdict") {
            "accept" => {
                let Field::Numbers(costs) = member(entry, "costs") else {
                    panic!("{name}: costs");
                };
                format!("costs {costs:?}")
            }
            "refuse" => format!("refused: {}", text_of(entry, "text")),
            other => panic!("{name}: verdict {other}"),
        };
        let of_a_tail_call = outcome
            .as_ref()
            .is_err_and(|refusal| refusal.is_for_a_tail_call());
        if of_a_tail_call != (stated == format!("refused: {NOT_ENABLED}")) {
            differing.push(format!(
                "{name}: of a tail call: {of_a_tail_call}; the vectors say: {stated}"
            ));
        }
        let found = match outcome {
            Ok(admitted) => format!("costs {:?}", admitted.costs),
            Err(refusal) => format!("refused: {}", refusal.reason),
        };
        if found != stated {
            differing.push(format!("{name}: {found}; the vectors say: {stated}"));
        }
    }
    assert!(differing.is_empty(), "\n{}", differing.join("\n"));
}

/// The budget at a tail call, at the exact byte: deep recursion in the
/// budget of one function, a callee with a larger frame, through a table,
/// into a host function; traps and the time limit in code reached by a
/// tail call.
///
/// Every run of version 2 is made twice: on the engine a node has, and on
/// the engine of a node that debugs services (`--debug`), which compiles
/// other code and must print the same lines.
#[test]
fn runs_follow_the_vectors() {
    let vectors = read_vectors();
    assert!(!vectors.runs.is_empty());
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("tail-calls");
    std::fs::create_dir_all(&dir).expect("a directory for the modules");
    for (name, wasm) in &vectors.modules {
        std::fs::write(dir.join(format!("{name}.wasm")), wasm).expect("written");
    }
    let (mut debugged, mut differing) = (0, Vec::new());
    for entry in &vectors.runs {
        let module = text_of(entry, "module");
        let mut args = vec![
            "--version".to_string(),
            number_of(entry, "version").to_string(),
            "--mode".to_string(),
            text_of(entry, "mode").to_string(),
            dir.join(format!("{module}.wasm")).display().to_string(),
        ];
        args.extend(texts_of(entry, "steps").iter().cloned());
        let debugging = [vec!["--debug".to_string()], args.clone()].concat();
        let engines = if number_of(entry, "version") == 2 {
            vec![args, debugging]
        } else {
            vec![args]
        };
        debugged += engines.len() - 1;
        for args in engines {
            let name = args.join(" ");
            let output = run_scenario(&args).unwrap_or_else(|e| panic!("{name}: {e}"));
            let calls: Vec<&str> = output.lines().filter(|l| l.contains(" -> ")).collect();
            if calls != texts_of(entry, "expect") {
                differing.push(format!(
                    "{name}\n  prints {calls:?}\n  the vectors say {:?}",
                    texts_of(entry, "expect")
                ));
            }
        }
    }
    assert!(differing.is_empty(), "\n{}", differing.join("\n"));
    assert!(debugged >= 20, "{debugged}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Not in the vectors, which are admitted under the default limits: the
/// results a tail call pushes are counted as every push is, and meet the
/// limit of every push (`max_func_local_bytes`) with its text.
#[test]
fn the_results_of_a_tail_call_meet_the_limit_of_every_push() {
    let wasm = wat::parse_str(
        r#"(module
             (func $two (result i64 i64) i64.const 1 i64.const 2)
             (func (result i64 i64) (local i64 i64) return_call $two))"#,
    )
    .unwrap();
    let admit = |limit: u32| {
        let options = VmOptions {
            max_func_local_bytes: limit,
            ..VmOptions::default()
        };
        admit_with(&wasm, &options, 2, Scope::Module)
    };
    // The second function: 16 of locals, the two results the tail call
    // leaves (16), and its own two results pushed at its end (16).
    assert_eq!(admit(48).unwrap().costs, [32, 64]);
    // (the parser's text twice, after the name of the limit)
    const LIMIT: &str = "native WASM exceeds max_func_local_bytes: \
                         local variable limit exceeded: local variable limit exceeded";
    // One byte short at the function's end; and short at the tail call's
    // own second result (16 + 8 + 8 is more than 31).
    assert_eq!(admit(47).unwrap_err().reason, LIMIT);
    assert_eq!(admit(31).unwrap_err().reason, LIMIT);
    // With one result the same function fits in 32, its last byte the
    // result pushed at its end: what is refused above is a push.
    let one = wat::parse_str(
        r#"(module
             (func $one (result i64) i64.const 1)
             (func (result i64) (local i64 i64) return_call $one))"#,
    )
    .unwrap();
    let options = VmOptions {
        max_func_local_bytes: 32,
        ..VmOptions::default()
    };
    assert_eq!(
        admit_with(&one, &options, 2, Scope::Module).unwrap().costs,
        [24, 48]
    );
}

/// The proposals the node's engines have for every version (the list of
/// `tests/admission_wasmparser_differences.rs`), as wasmparser names them.
fn node_features() -> WasmFeatures {
    WasmFeatures::MUTABLE_GLOBAL
        | WasmFeatures::SATURATING_FLOAT_TO_INT
        | WasmFeatures::SIGN_EXTENSION
        | WasmFeatures::REFERENCE_TYPES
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

/// Over the corpora (the specification's tests, its tail-call tests among
/// them, and mutations of every module):
///
/// 1. Where version 1 does not stop at a tail call, version 2 says exactly
///    what version 1 says: the same costs or the same refusal.
/// 2. Where version 1 stops at a tail call, version 2 admits nothing that
///    the WebAssembly validator, with the tail-call proposal on, refuses:
///    such a module would be stored and then fail to compile.
///
/// What it does not show: the COSTS of the modules with a tail call are
/// compared with nothing here (the validator has none). The vectors hold
/// costs, each derived by hand in its module's text.
#[test]
fn over_the_corpora_version_2_admits_what_version_1_does_and_no_invalid_tail_call() {
    const MUTATIONS_PER_SEED: u32 = 14;
    let mut seeds = read_pack("structured.pack");
    seeds.extend(read_pack("spec.pack"));
    let features = node_features() | WasmFeatures::TAIL_CALL;
    let (mut same, mut both, mut neither) = (0usize, 0usize, 0usize);
    let mut admitted_and_invalid = Vec::new();
    let mut refused_and_valid = Vec::new();
    let mut look = |case: &Case| {
        let options = case.options();
        let one = admit_with(&case.bytes, &options, 1, Scope::Module);
        let two = admit_with(&case.bytes, &options, 2, Scope::Module);
        if !matches!(&one, Err(refusal) if refusal.reason == NOT_ENABLED) {
            assert_eq!(two, one, "{}", case.id);
            same += 1;
            return;
        }
        let valid = Validator::new_with_features(features).validate_all(&case.bytes);
        match (two, valid) {
            (Ok(_), Ok(_)) => both += 1,
            (Err(_), Err(_)) => neither += 1,
            (Ok(_), Err(error)) => {
                admitted_and_invalid.push(format!("{}\t{}", case.id, error.message()))
            }
            (Err(refusal), Ok(_)) => {
                refused_and_valid.push(format!("{}\t{}", case.id, refusal.reason))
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
    println!(
        "{same} inputs without a tail call first; with one: {both} admitted and valid, \
         {neither} refused and invalid, {} admitted and invalid, {} refused and valid",
        admitted_and_invalid.len(),
        refused_and_valid.len()
    );
    for line in admitted_and_invalid.iter().chain(&refused_and_valid) {
        println!("{line}");
    }
    assert!(
        admitted_and_invalid.is_empty(),
        "admitted under version 2 and refused by the validator:\n{}",
        admitted_and_invalid.join("\n")
    );
    assert!(
        refused_and_valid.is_empty(),
        "refused under version 2 and accepted by the validator:\n{}",
        refused_and_valid.join("\n")
    );
    // (not vacuous: the specification's tail-call tests are in the corpus)
    assert!(both >= 20 && neither >= 20, "{both} {neither}");
}

// What can only be asked of this engine: the machine's stack, the engine
// configuration, the module cache, fuel.

/// A host whose `getSequence` notes where the machine's stack is and what
/// budget remains. Two notes taken at the same depth of host code differ by
/// what the wasm between them put on the stack.
#[derive(Default)]
struct Probe {
    notes: Vec<(usize, u32)>,
}

macro_rules! refuse {
    ($( $rust:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty; )*) => {
        $( fn $rust(_: &mut HostContext<'_, Self>, $($arg: $ty),*) -> HostResult<$ret> {
            $( let _ = $arg; )*
            Err(HostError::msg("not a function of this test"))
        } )*
    };
}

/// Every host function but `getSequence`, refused.
macro_rules! refuse_all_but_get_sequence {
    () => {
        refuse! {
            call(sender: u64, service: u64, method: u64, args: Span, flags: u64, dest: u32, dest_size: i32) -> i64;
        }
        refuse_all_but_get_sequence_and_call!();
    };
}

/// Every host function but `getSequence` and `call`, refused.
macro_rules! refuse_all_but_get_sequence_and_call {
    () => {
        refuse! {
            abort_message(text: Span) -> ();
            get_result(dest: u32, dest_size: i32, offset: u32) -> i64;
            write_console(text: Span) -> ();
            clock_time_get(id: u32, time: Ptr<u64>) -> i32;
            get_random(dest: Span) -> ();
            set_max_cpu_time(nanoseconds: u64) -> ();
            set_retval(data: Span) -> ();
            kv_open(db: u32, prefix: Span, mode: u32) -> u32;
            kv_open_at(handle: u32, prefix: Span, mode: u32) -> u32;
            kv_close(handle: u32) -> ();
            export_handles(data: Span) -> ();
            import_handles(dest: u32, dest_size: i32) -> i64;
            kv_put(handle: u32, key: Span, value: Span, flags: u32) -> i64;
            kv_remove(handle: u32, key: Span) -> ();
            kv_remove_range(handle: u32, lower: Span, upper: Span, flags: u32, max_rows: u32) -> i64;
            kv_get(handle: u32, key: Span, dest: u32, dest_size: i32, offset: u32) -> i64;
            kv_scan(handle: u32, lower: Span, upper: Span, flags: u32, dest: u32, dest_size: i32, max_rows: u32, max_value: u32) -> i64;
            kv_get_storage_usage(dest: u32, dest_size: i32) -> i64;
            checkout_subjective() -> ();
            commit_subjective() -> bool;
            abort_subjective() -> ();
            socket_open(args: Span) -> i32;
            socket_send(fd: i32, message: Span, flags: u32) -> i32;
            socket_set_flags(fd: i32, mask: u32, value: u32) -> i32;
            read_file(path: Span, dest: u32, dest_size: i32) -> i64;
            emit_event(kind: u32, event: Span) -> ();
            file_append(name: Span, data: Span) -> i32;
            file_commit(pending: Span, name: Span) -> i32;
            file_remove(name: Span, pending: u32) -> i32;
            file_size(name: Span, pending: u32) -> i64;
            file_read(name: Span, offset: u64, dest: u32, dest_size: i32) -> i64;
            socket_subscribe(fd: i32, subscription: Span) -> i32;
            events_region(region: Span) -> u32;
            events_wait(region: Span, consumed: u32) -> u32;
            vault(request: Span) -> u32;
            index_event(gas: u64, thread: u32, service: u64, key: Span, value: Span, flags: u32) -> u32;
            merkle_set(key: Span, value: u32, value_len: u32) -> ();
            merkle_event(emitter: u64, key: Span, value: Span) -> u32;
            merkle_count() -> u32;
            merkle_prove(key: Span, value: u32, value_len: u32, dest: u32, dest_size: i32) -> i64;
            index_gas_stated() -> u64;
            get_called_services(dest: u32, dest_size: i32) -> i64;
            sha256(data: Span, out: Ptr<[u8; 32]>) -> ();
        }
    };
}

impl Host for Probe {
    #[inline(never)]
    fn get_sequence(cx: &mut HostContext<'_, Self>) -> HostResult<u64> {
        let here = 0u8;
        let address = std::hint::black_box(&here) as *const u8 as usize;
        let remaining = cx.stack_remaining();
        cx.host_mut().notes.push((address, remaining));
        Ok(0)
    }

    refuse_all_but_get_sequence!();
}

fn i64s(count: usize, what: &str) -> String {
    vec![what; count].join(" ")
}

/// Every export notes the stack (`$note`), then reaches a function that
/// notes it again: through tail calls, or through calls for comparison.
fn probe_wat() -> String {
    format!(
        r#"(module
  (import "env" "getSequence" (func $note (result i64)))

  ;; Counts down by a tail call, by a call; notes at the bottom.
  (func $down (param $n i64) (result i64)
    (if (result i64) (i64.eqz (local.get $n))
      (then (call $note))
      (else (return_call $down (i64.sub (local.get $n) (i64.const 1))))))
  (func $down_call (param $n i64) (result i64)
    (if (result i64) (i64.eqz (local.get $n))
      (then (call $note))
      (else (call $down_call (i64.sub (local.get $n) (i64.const 1))))))
  (func (export "tail") (param $n i64) (result i64)
    (drop (call $note))
    (call $down (local.get $n)))
  (func (export "calls") (param $n i64) (result i64)
    (drop (call $note))
    (call $down_call (local.get $n)))

  ;; The same by two functions with different parameter lists: neither is
  ;; of the other's type, so each tail call is a call and a return.
  (func $narrow (param $n i64) (result i64)
    (if (result i64) (i64.eqz (local.get $n))
      (then (call $note))
      (else (return_call $wide (i64.sub (local.get $n) (i64.const 1)) {eleven}))))
  (func $wide (param $n i64) (param {eleven_params}) (result i64)
    (if (result i64) (i64.eqz (local.get $n))
      (then (call $note))
      (else (return_call $narrow (i64.sub (local.get $n) (i64.const 1))))))
  (func (export "alternate") (param $n i64) (result i64)
    (drop (call $note))
    (call $narrow (local.get $n)))

  ;; A value the compiler cannot know.
  (global $seed (mut i64) (i64.const 3))
  (func $opaque (result i64) (global.get $seed))
{shapes})"#,
        eleven = i64s(11, "(i64.const 1)"),
        eleven_params = i64s(11, "i64"),
        shapes = SHAPES.iter().map(shape_wat).collect::<String>(),
    )
}

/// A function that is reached below by a tail call: its parameter list,
/// and how many i64 it returns.
struct Shape {
    name: &'static str,
    params: &'static [(&'static str, usize)],
    results: usize,
}

/// The shapes:
/// - `forty`: forty i64, more than any machine passes in registers;
/// - `mixed`: every type, with the vectors where a slot has to be aligned;
/// - `words`: i32 alone: 64 of them, the most a function has under the
///   default limits (`max_function_params`);
/// - `table`: forty i64 again, reached through the table;
/// - `four`: four i32;
/// - `results`: forty-one i64 and sixteen results, more than registers
///   return;
/// - `three`: three i32 and sixteen results.
///
/// The first parameter of each is an integer: it carries the sum of what
/// the calling function holds.
const SHAPES: [Shape; 7] = [
    Shape {
        name: "forty",
        params: &[("i64", 40)],
        results: 1,
    },
    Shape {
        name: "mixed",
        params: &[
            ("i64", 1),
            ("i32", 12),
            ("v128", 1),
            ("i32", 12),
            ("f32", 12),
            ("v128", 1),
            ("f32", 12),
            ("f64", 4),
        ],
        results: 1,
    },
    Shape {
        name: "words",
        params: &[("i32", 64)],
        results: 1,
    },
    Shape {
        name: "table",
        params: &[("i64", 40)],
        results: 1,
    },
    Shape {
        name: "four",
        params: &[("i32", 4)],
        results: 1,
    },
    Shape {
        name: "results",
        params: &[("i64", 41)],
        results: 16,
    },
    Shape {
        name: "three",
        params: &[("i32", 3)],
        results: 16,
    },
];

/// How many values the functions that reach a shape hold, each from a call
/// and all alive until the last call is made: a frame of theirs that is
/// left on the machine's stack is seen there.
const HELD: usize = 150;

/// The functions the probe module defines before those of the shapes, and
/// how many it defines for each shape: `$wide_S`, the four that reach it
/// and the five exports.
const BEFORE_SHAPES: usize = 8;
const PER_SHAPE: usize = 10;

/// A parameter list, type by type.
fn types_of(params: &[(&'static str, usize)]) -> Vec<&'static str> {
    params
        .iter()
        .flat_map(|&(ty, count)| std::iter::repeat(ty).take(count))
        .collect()
}

/// The bytes the stack cost counts for a parameter list.
fn counted_bytes(types: &[&str]) -> u64 {
    types
        .iter()
        .map(|&ty| match ty {
            "i32" | "f32" => 4,
            "i64" | "f64" => 8,
            "v128" => 16,
            other => panic!("{other}"),
        })
        .sum()
}

/// For one shape: `$wide_S` notes the stack, and `direct_S` calls it. Four
/// functions hold `HELD` values and then reach it: `$same_tail_S`, of its
/// own type, by a tail call; `$same_call_S`, of its own type, by a call;
/// `$other_tail_S`, of one parameter, by a tail call, which is a call and a
/// return; `$other_call_S`, of one parameter, by a call. The export of the
/// same name calls each. Every one returns what `$wide_S` returns.
fn shape_wat(shape: &Shape) -> String {
    let name = shape.name;
    let types = types_of(shape.params);
    let results = i64s(shape.results, "i64");
    // (what `$wide_S` returns after its note)
    let zeros = i64s(shape.results - 1, "(i64.const 0)");
    // (every argument but the first)
    let rest: String = types[1..]
        .iter()
        .map(|&ty| match ty {
            "v128" => "v128.const i64x2 1 1\n".to_string(),
            ty => format!("{ty}.const 1\n"),
        })
        .collect();
    // (the values held, in the locals after `parameters` parameters, and
    // their sum as the first argument)
    let hold = |parameters: usize| {
        let mut hold = String::new();
        for local in parameters..parameters + HELD {
            hold += &format!("call $opaque local.set {local}\n");
        }
        hold += &format!("local.get {parameters}\n");
        for local in parameters + 1..parameters + HELD {
            hold += &format!("local.get {local} i64.add\n");
        }
        if types[0] == "i32" {
            hold += "i32.wrap_i64\n";
        }
        hold
    };
    let through_table = name == "table";
    let (tail, call, table) = if through_table {
        (
            format!("i32.const 0 return_call_indirect (type $t_{name})"),
            format!("i32.const 0 call_indirect (type $t_{name})"),
            format!("(table 1 funcref) (elem (i32.const 0) $wide_{name})"),
        )
    } else {
        (
            format!("return_call $wide_{name}"),
            format!("call $wide_{name}"),
            String::new(),
        )
    };
    format!(
        r#"
  (type $t_{name} (func (param {list}) (result {results})))
  {table}
  (func $wide_{name} (type $t_{name})
    (call $note) {zeros})
  (func $same_tail_{name} (type $t_{name}) (local {held})
    {hold_same} {rest} {tail})
  (func $same_call_{name} (type $t_{name}) (local {held})
    {hold_same} {rest} {call})
  (func $other_tail_{name} (param i64) (result {results}) (local {held})
    {hold_other} {rest} {tail})
  (func $other_call_{name} (param i64) (result {results}) (local {held})
    {hold_other} {rest} {call})
  (func (export "direct_{name}") (result {results})
    (drop (call $note))
    {first}.const 1 {rest} call $wide_{name})
  (func (export "same_tail_{name}") (result {results})
    (drop (call $note))
    {first}.const 1 {rest} call $same_tail_{name})
  (func (export "same_call_{name}") (result {results})
    (drop (call $note))
    {first}.const 1 {rest} call $same_call_{name})
  (func (export "other_tail_{name}") (result {results})
    (drop (call $note))
    (call $other_tail_{name} (i64.const 0)))
  (func (export "other_call_{name}") (result {results})
    (drop (call $note))
    (call $other_call_{name} (i64.const 0)))"#,
        list = types.join(" "),
        first = types[0],
        held = i64s(HELD, "i64"),
        hold_same = hold(types.len()),
        hold_other = hold(1),
    )
}

/// The engine of code version 2 without a pool.
fn version_2_engine() -> EngineOptions {
    EngineOptions::unpooled(FloatProfile::Performance, false).with_tail_calls()
}

struct Measured {
    /// Bytes of the machine's stack between the two notes.
    native: u64,
    /// Bytes of the stack budget between them.
    budget: u64,
}

/// Calls an export of the probe module on a new instance and says what lay
/// between its two notes.
fn measure(runtime: &Runtime<Probe>, module: &Module, export: &str, args: &[Value]) -> Measured {
    let options = VmOptions::default();
    let mut instance = runtime
        .instantiate(module, Probe::default(), InstanceLimits::of(&options))
        .unwrap();
    instance
        .init_without_start(options.max_stack_bytes)
        .unwrap();
    instance
        .run(options.max_stack_bytes, |i| i.call_dynamic(export, args))
        .unwrap_or_else(|e| panic!("{export}: {e}"));
    let notes = &instance.host().notes;
    assert_eq!(notes.len(), 2, "{export}");
    // The stack grows down, and the budget only goes down.
    assert!(
        notes[0].0 >= notes[1].0 && notes[0].1 >= notes[1].1,
        "{export}"
    );
    let measured = Measured {
        native: (notes[0].0 - notes[1].0) as u64,
        budget: u64::from(notes[0].1 - notes[1].1),
    };
    println!(
        "{export}{args:?}: {} bytes of the machine's stack, {} of the budget",
        measured.native, measured.budget
    );
    measured
}

fn probe() -> (Runtime<Probe>, Module, Vec<u32>) {
    let wasm = wat::parse_str(probe_wat()).unwrap();
    let costs = admit_with(&wasm, &VmOptions::default(), 2, Scope::Module)
        .unwrap()
        .costs;
    let runtime = Runtime::new(version_2_engine(), &host_imports::<Probe>().unwrap()).unwrap();
    let module = runtime
        .engine()
        .compile_metered(&wasm, &costs, None)
        .unwrap();
    (runtime, module, costs)
}

/// (N1) of the rule: a tail call to a function of the calling function's
/// own type leaves no frame behind. The machine's stack below a million
/// such tail calls is where it is below one; below a thousand calls it is
/// lower by a frame for each, and so it is below a thousand tail calls
/// between functions of two types, each of which is a call and a return.
#[test]
fn a_chain_of_tail_calls_uses_the_native_stack_of_one_function() {
    let (runtime, module, costs) = probe();
    // $down: 16, the parameter (8), and 16 of operands.
    let (down, down_call) = (u64::from(costs[0]), u64::from(costs[1]));
    assert_eq!((down, down_call), (40, 40));
    let tail = |n: i64| measure(&runtime, &module, "tail", &[Value::I64(n)]);
    let (one, million) = (tail(1), tail(1_000_000));
    assert_eq!(one.native, million.native);
    assert_eq!((one.budget, million.budget), (down, down));

    // The measure sees a frame where there is one: by `call`, both the
    // budget and the machine's stack grow with the depth.
    let calls = |n: i64| measure(&runtime, &module, "calls", &[Value::I64(n)]);
    let (shallow, deep) = (calls(1), calls(1000));
    assert_eq!(deep.budget, 1001 * down_call);
    assert!(deep.native >= shallow.native + 999 * 16, "{}", deep.native);

    // Two functions with different parameter lists, in turn: a call and a
    // return each time. The budget and the machine's stack grow with the
    // depth, as by `call`.
    let (narrow, wide) = (u64::from(costs[4]), u64::from(costs[5]));
    assert_eq!((narrow, wide), (120, 128));
    let alternate = |n: i64| measure(&runtime, &module, "alternate", &[Value::I64(n)]);
    let (two, deep) = (alternate(2), alternate(1000));
    assert_eq!(two.budget, 2 * narrow + wide);
    assert_eq!(deep.budget, 501 * narrow + 500 * wide);
    assert!(deep.native >= two.native + 998 * 16, "{}", deep.native);
}

/// (N2) of the rule, on each shape: A TAIL CALL TO A FUNCTION OF THE
/// CALLING FUNCTION'S OWN TYPE ADDS NOTHING TO THE MACHINE'S STACK AND
/// LEAVES NOTHING ON IT. The function reached runs exactly where it runs
/// when it is called directly: its arguments went where the calling
/// function's own were. The measure would see a frame or room for
/// arguments: the same function reaching it by a call runs lower by its
/// frame, which holds `HELD` values.
///
/// A TAIL CALL TO A FUNCTION OF ANOTHER TYPE IS A CALL AND A RETURN: the
/// function reached runs exactly where it runs below the same function
/// making a call, and the cost of the calling function stays charged.
#[test]
fn a_tail_call_to_a_function_of_its_own_type_adds_nothing_and_any_other_is_a_call() {
    let (runtime, module, costs) = probe();
    let mut failed = Vec::new();
    for (index, shape) in SHAPES.iter().enumerate() {
        let name = shape.name;
        let cost = |function: usize| u64::from(costs[BEFORE_SHAPES + PER_SHAPE * index + function]);
        let (wide, same_tail_cost, same_call_cost) = (cost(0), cost(1), cost(2));
        let (other_tail_cost, other_call_cost) = (cost(3), cost(4));
        let arguments = counted_bytes(&types_of(shape.params));
        let of = |export: &str| measure(&runtime, &module, &format!("{export}_{name}"), &[]);
        let direct = of("direct");
        let (same_tail, same_call) = (of("same_tail"), of("same_call"));
        let (other_tail, other_call) = (of("other_tail"), of("other_call"));
        // (a frame that holds `HELD` values of 8 bytes)
        let frame = 8 * HELD as u64;
        let held = [
            // $wide: 16, its parameters, and its results as operands (the
            // result of `$note` and the constants).
            (
                "the cost of $wide",
                wide == 16 + arguments + 8 * shape.results as u64,
            ),
            // The budget: the cost of a function of the same type that
            // made the tail call is given back; every other stays.
            ("the budget, called directly", direct.budget == wide),
            (
                "the budget, by a tail call of its own type",
                same_tail_cost >= 16 + arguments && same_tail.budget == wide,
            ),
            (
                "the budget, by a call",
                same_call.budget == same_call_cost + wide,
            ),
            (
                "the budget, by a tail call of another type",
                other_tail.budget == other_tail_cost + wide,
            ),
            (
                "the budget, by a call from that function",
                other_call.budget == other_call_cost + wide,
            ),
            (
                "by a tail call of its own type: where it runs called directly",
                same_tail.native == direct.native,
            ),
            (
                "the measure sees the frame of a function that calls",
                same_call.native >= direct.native + frame,
            ),
            (
                "by a tail call of another type: where it runs below a call",
                other_tail.native == other_call.native,
            ),
            (
                "and that is below the frame of the calling function",
                other_tail.native >= direct.native + frame,
            ),
        ];
        for (what, holds) in held {
            if !holds {
                failed.push(format!(
                    "{name}: {what}: costs {wide} {same_tail_cost} {same_call_cost} \
                     {other_tail_cost} {other_call_cost}; native {} {} {} {} {}; budget {} {} {} \
                     {} {}",
                    direct.native,
                    same_tail.native,
                    same_call.native,
                    other_tail.native,
                    other_call.native,
                    direct.budget,
                    same_tail.budget,
                    same_call.budget,
                    other_tail.budget,
                    other_call.budget
                ));
            }
        }
    }
    assert!(failed.is_empty(), "\n{}", failed.join("\n"));
}

/// A host of two instances that call each other. `getSequence` notes where
/// the machine's stack is and what budget remains; `call` enters the other
/// instance: with `sender` 1 the peer this instance holds (its `reached`),
/// with 0 the instance that entered this one and waits in its own `call`
/// (its `again`).
struct Pair {
    notes: Vec<(usize, u32)>,
    peer: Option<Box<Instance<Pair>>>,
    /// In the peer: the context of the first instance's `call`, for as
    /// long as that call is on the stack.
    first: *mut HostContext<'static, Pair>,
    /// In the peer: what the call back ended with.
    back: Option<Result<(), String>>,
}

impl Pair {
    fn new(peer: Option<Box<Instance<Pair>>>) -> Pair {
        Pair {
            notes: Vec::new(),
            peer,
            first: std::ptr::null_mut(),
            back: None,
        }
    }
}

impl Host for Pair {
    #[inline(never)]
    fn get_sequence(cx: &mut HostContext<'_, Self>) -> HostResult<u64> {
        let here = 0u8;
        let address = std::hint::black_box(&here) as *const u8 as usize;
        let remaining = cx.stack_remaining();
        cx.host_mut().notes.push((address, remaining));
        Ok(0)
    }

    fn call(
        cx: &mut HostContext<'_, Self>,
        sender: u64,
        _service: u64,
        _method: u64,
        _args: Span,
        _flags: u64,
        _dest: u32,
        _dest_size: i32,
    ) -> HostResult<i64> {
        // As the node's `call`: the service entered has what is left
        // less 4,096.
        let stack = cx.stack_remaining() - STACK_USAGE_FOR_CALL;
        if sender == 1 {
            let mut peer = cx.host_mut().peer.take().expect("a peer");
            // (the lifetime is erased: the pointer is used only while
            // this call is on the stack, below)
            peer.host_mut().first = (cx as *mut HostContext<'_, Self>).cast();
            let outcome = peer.run(stack, |peer| peer.call_dynamic("reached", &[]));
            peer.host_mut().first = std::ptr::null_mut();
            cx.host_mut().peer = Some(peer);
            outcome.map_err(|e| HostError::msg(e.to_string()))?;
        } else {
            // SAFETY: set by the `call` of the first instance, which is
            // further up this thread's stack, waits for the call that led
            // here to return and does not touch its context until then.
            let first = unsafe { &mut *cx.host().first };
            let outcome = first.run(stack, |first| first.call_dynamic("again", &[]));
            cx.host_mut().back = Some(outcome.map(|_| ()).map_err(|e| e.to_string()));
        }
        Ok(0)
    }

    refuse_all_but_get_sequence_and_call!();
}

/// The limit of the native stack is of one entry, and an instance that is
/// called back runs on under the limit of its FIRST entry: what lies
/// between the two entries, the frames of a service of another version
/// among it, is under that one limit. The engines of every version have
/// the same limit, 8 native bytes for a byte of budget (tail-calls.md,
/// section 5, ONE ENTRY).
///
/// On engines given a stack of 16 parts of 256 KiB, with a budget that does
/// not run out: the first instance notes the stack, goes down 1,000 calls
/// and calls the peer; the peer goes down 1,000 calls and reaches a
/// function of forty parameters (by a tail call where it is of version 2:
/// to a function of another type, a call and a return), which notes the
/// stack and calls back; the first instance, called back, goes down noting
/// the stack at every level until the engine stops it. Its lowest note is
/// 8 parts below its first, to within what lies between where the engine
/// counts from and the first frame, whichever version it is of and
/// whichever the peer.
#[test]
fn a_call_back_runs_under_the_limit_of_its_first_entry_the_same_for_every_version() {
    const PART: u64 = 256 << 10;
    const BUDGET: u32 = 16 << 20;
    let forty = i64s(40, "(i64.const 1)");
    let first_wat = r#"(module
  (import "env" "getSequence" (func $note (result i64)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (memory (export "memory") 1)
  (func $down (param $n i64) (result i64)
    (if (result i64) (i64.eqz (local.get $n))
      (then (call $call (i64.const 1) (i64.const 0) (i64.const 0)
        (i32.const 0) (i32.const 0) (i64.const 0) (i32.const 0) (i32.const 0)))
      (else (i64.add (i64.const 1)
        (call $down (i64.sub (local.get $n) (i64.const 1)))))))
  (func (export "first") (result i64)
    (drop (call $note))
    (call $down (i64.const 1000)))
  (func $endless (result i64)
    (drop (call $note))
    (i64.add (i64.const 1) (call $endless)))
  (func (export "again") (result i64)
    (call $endless)))"#;
    // `{reach}`: how `$wide` is reached, by a tail call or by a call.
    let peer_wat = |reach: &str| {
        format!(
            r#"(module
  (import "env" "getSequence" (func $note (result i64)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (memory (export "memory") 1)
  (func $wide (param {forty_params}) (result i64)
    (drop (call $note))
    (call $call (i64.const 0) (i64.const 0) (i64.const 0)
      (i32.const 0) (i32.const 0) (i64.const 0) (i32.const 0) (i32.const 0)))
  (func $down (param $n i64) (result i64)
    (if (result i64) (i64.eqz (local.get $n))
      (then ({reach} $wide {forty}))
      (else (i64.add (i64.const 1)
        (call $down (i64.sub (local.get $n) (i64.const 1)))))))
  (func (export "reached") (result i64)
    (call $down (i64.const 1000))))"#,
            forty_params = i64s(40, "i64"),
        )
    };
    // The engine of a code version as the node makes it (`Runtimes::new`),
    // given the small stack.
    let engine_of = |version: u8| {
        let options = EngineOptions {
            native_stack: 16 * PART,
            ..EngineOptions::unpooled(FloatProfile::of_vm_version(version).unwrap(), false)
        };
        if admits_tail_calls(version) {
            options.with_tail_calls()
        } else {
            options
        }
    };
    let limits = InstanceLimits::of(&VmOptions::default());
    let instance_of = |version: u8, text: &str, host: Pair| {
        let wasm = wat::parse_str(text).unwrap();
        let costs = admit_with(&wasm, &VmOptions::default(), version, Scope::Module)
            .unwrap()
            .costs;
        let runtime = Runtime::new(engine_of(version), &host_imports::<Pair>().unwrap()).unwrap();
        let module = runtime
            .engine()
            .compile_metered(&wasm, &costs, None)
            .unwrap();
        let mut instance = runtime.instantiate(&module, host, limits).unwrap();
        instance.init_without_start(BUDGET).unwrap();
        instance
    };
    for (first_version, peer_version) in [(0u8, 2u8), (1, 2), (2, 1), (2, 0)] {
        let reach = if admits_tail_calls(peer_version) {
            "return_call"
        } else {
            "call"
        };
        let peer = instance_of(peer_version, &peer_wat(reach), Pair::new(None));
        let mut first = instance_of(first_version, first_wat, Pair::new(Some(Box::new(peer))));
        first
            .run(BUDGET, |first| first.call_dynamic("first", &[]))
            .unwrap_or_else(|e| panic!("{first_version} {peer_version}: {e}"));
        let what = format!("version {first_version} called back by version {peer_version}");
        let peer = first.host().peer.as_ref().unwrap().host();
        // The call back ended where the engine stopped it, not the budget:
        // more than half of the budget was left at the lowest note.
        assert!(
            matches!(&peer.back, Some(Err(error)) if error.contains("stack overflow")),
            "{what}: {:?}",
            peer.back
        );
        let notes = &first.host().notes;
        let (top, lowest) = (notes[0], notes[notes.len() - 1]);
        assert!(lowest.1 > BUDGET / 2, "{what}: {} left", lowest.1);
        // The frames of the peer lie between the two entries of the first
        // instance: below where the first entry went down from, above
        // where the call back began.
        assert_eq!(peer.notes.len(), 1, "{what}");
        assert!(
            top.0 > peer.notes[0].0 && peer.notes[0].0 > notes[1].0,
            "{what}"
        );
        // And the call back went down to the limit of the first entry: 8
        // parts below it, and less than a quarter of a part short.
        let reached = (top.0 - lowest.0) as u64;
        // (Not held, printed: between the peer's note and the first note
        // of the call back lie the host's own frames of one entry, this
        // test's `call` and the engine's way in, and two small frames of
        // wasm. Section 5, NOT SHOWN, says what that figure matters for.)
        println!(
            "{what}: the peer noted {} bytes below the first note, the call back began {} below \
             the peer's note and reached {reached} below the first",
            top.0 - peer.notes[0].0,
            peer.notes[0].0 - notes[1].0
        );
        assert!(
            reached <= 8 * PART && reached > 8 * PART - PART / 4,
            "{what}: {reached} of {}",
            8 * PART
        );
    }
}

/// The engines of versions 0 and 1 are configured without the proposal:
/// they do not compile a tail call even where admission is not asked.
#[test]
fn only_the_engine_of_version_2_compiles_a_tail_call() {
    let wasm = assemble("recursion");
    let costs = [28, 28];
    for profile in [FloatProfile::Strict, FloatProfile::Performance] {
        for options in [
            EngineOptions::unpooled(profile, false),
            EngineOptions::unpooled(profile, true),
            EngineOptions::unpooled(profile, false).metered(),
            EngineOptions::pooled(profile, false, 2),
        ] {
            assert!(!options.tail_calls);
            let engine = EngineHandle::new(options).unwrap();
            let error = match engine.compile_metered(&wasm, &costs, None) {
                Err(error) => error.to_string(),
                Ok(_) => panic!("compiled by {options:?}"),
            };
            assert!(
                error.contains("tail calls support is not enabled"),
                "{error}"
            );
        }
    }
    let engine = EngineHandle::new(version_2_engine()).unwrap();
    assert!(engine.compile_metered(&wasm, &costs, None).is_ok());
}

/// Not a rule, a measurement (tail-calls.md, section 7): a module that
/// makes no tail call compiles to the same machine code with the proposal
/// on as with it off, under either float profile, for the modules of the
/// engine's corpus. (The performance profile with the proposal on is the
/// engine of version 2; the strict profile with it on is no version's.)
/// And to the same machine code on an engine given another native stack,
/// so another limit of one entry: the limit is no part of what is compiled
/// (section 5: the engines of versions 0 and 1 have a new one).
#[test]
fn a_module_without_tail_calls_compiles_alike_with_the_proposal_on_and_off() {
    let corpus = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let mut modules: Vec<(String, Vec<u8>)> = [
        "stack.wat",
        "float.wat",
        "simd.wat",
        "relaxed.wat",
        "table.wat",
        "loops.wat",
        "traps.wat",
        "host.wat",
    ]
    .iter()
    .map(|name| {
        (
            name.to_string(),
            wat::parse_file(corpus.join(name)).unwrap(),
        )
    })
    .collect();
    modules.push(("plain".into(), assemble("plain")));
    for (version, profile) in [(0, FloatProfile::Strict), (1, FloatProfile::Performance)] {
        let off = EngineHandle::new(EngineOptions::unpooled(profile, false)).unwrap();
        let on =
            EngineHandle::new(EngineOptions::unpooled(profile, false).with_tail_calls()).unwrap();
        let other_limit = EngineHandle::new(EngineOptions {
            native_stack: 36 << 20,
            ..EngineOptions::unpooled(profile, false)
        })
        .unwrap();
        assert_ne!(
            other_limit.options().max_wasm_stack(),
            off.options().max_wasm_stack()
        );
        for (name, wasm) in &modules {
            let options = VmOptions::default();
            let costs = admit_with(wasm, &options, version, Scope::Module)
                .unwrap()
                .costs;
            assert_eq!(
                admit_with(wasm, &options, 2, Scope::Module).unwrap().costs,
                costs,
                "{name}"
            );
            let metered = stack_meter::with_costs(wasm, &costs).unwrap();
            let text = |engine: &EngineHandle| {
                wasmtime::Module::new(engine.engine(), &metered)
                    .unwrap_or_else(|e| panic!("{name}: {e:#}"))
                    .text()
                    .to_vec()
            };
            let (off, on, other_limit) = (text(&off), text(&on), text(&other_limit));
            assert!(!off.is_empty());
            assert!(
                off == on,
                "{name} under {profile:?}: the machine code differs"
            );
            assert!(
                off == other_limit,
                "{name} under {profile:?}: the machine code differs with the limit of an entry"
            );
        }
    }
}

/// The node's engines and its cache of compiled modules: version 2 has
/// engines of its own, made from version 1's options with the proposal on;
/// the engines of versions 0 and 1 are made from the plain options, and
/// their keys hash the proposal set without the tail-call bit. (That the
/// plain options compile what they compiled is not this test's to show: it
/// has no earlier build to compare with.) An artifact of version 2 is
/// stored under its key and found again by a second cache.
#[test]
fn the_module_cache_keeps_version_2_on_engines_of_its_own() {
    let runtimes = Runtimes::new(false, 4, &host_imports::<Double>().unwrap()).unwrap();
    let options = VmOptions::default();
    let engine_of = |version: u8| *runtimes.pooled(version).unwrap().engine().options();
    assert_eq!(
        engine_of(0),
        EngineOptions::pooled(FloatProfile::Strict, false, 4)
    );
    assert_eq!(
        engine_of(1),
        EngineOptions::pooled(FloatProfile::Performance, false, 4)
    );
    assert_eq!(engine_of(2), engine_of(1).with_tail_calls());
    // What each is given of the native stack, in MiB, the same for every
    // version: 16 bytes for a byte of the largest budget, and of them 8
    // for one entry into a service, wasmtime's own limit (tail-calls.md,
    // section 5).
    assert_eq!(
        [0, 1, 2].map(|version| engine_of(version).max_wasm_stack() >> 20),
        [128, 128, 128]
    );
    assert_eq!(
        [0, 1, 2].map(|version| engine_of(version).native_stack >> 20),
        [256, 256, 256]
    );
    for version in [0, 1, 2] {
        let unpooled = *runtimes.unpooled(version).unwrap().engine().options();
        assert_eq!(
            EngineOptions {
                pool_instances: 4,
                pool_table_elements: engine_of(version).pool_table_elements,
                ..unpooled
            },
            engine_of(version)
        );
    }
    assert!(runtimes.pooled(3).is_none() && runtimes.unpooled(3).is_none());
    let metered = Runtimes::metered(false, 2, &host_imports::<Double>().unwrap()).unwrap();
    let fuel = *metered.pooled(2).unwrap().engine().options();
    assert!(fuel.fuel && fuel.tail_calls);
    assert!(!metered.pooled(1).unwrap().engine().options().tail_calls);

    // The proposal set in the key of a stored artifact.
    assert_eq!(engine_of(0).feature_bits(), EngineOptions::FEATURE_BITS);
    assert_eq!(engine_of(1).feature_bits(), EngineOptions::FEATURE_BITS);
    assert_eq!(
        engine_of(2).feature_bits(),
        EngineOptions::FEATURE_BITS | 1 << 6
    );
    let key = |version: u8| CodeKey::new([2; 32], &options, version);
    assert_ne!(
        artifact_key(&key(2), &engine_of(2)),
        artifact_key(&key(2), &engine_of(1))
    );
    assert_ne!(
        artifact_key(&key(2), &engine_of(2)),
        artifact_key(&key(1), &engine_of(2))
    );

    // A service with a tail call: compiled and run under version 2, and
    // refused under versions 0 and 1 before any engine sees it.
    let directory = std::env::temp_dir().join(format!(
        "psizam-tail-calls-artifacts-{}",
        std::process::id()
    ));
    let cache = ModuleCache::new(&runtimes, 4, Some(ArtifactCache::in_directory(&directory)));
    let wasm = assemble("host");
    let obtain = |version: u8| {
        cache.obtain(
            &key(version),
            &options,
            Scope::DebugChain,
            || Ok::<_, String>(wasm.clone()),
            None,
        )
    };
    let compiled = match obtain(2) {
        Ok(compiled) => compiled,
        Err(error) => panic!("version 2: {error}"),
    };
    assert_eq!(cache.stats().compiled, 1);
    let mut instance = cache
        .instantiate(
            &key(2),
            &compiled,
            Double::default,
            InstanceLimits::of(&options),
        )
        .unwrap();
    instance.init_without_start(1 << 20).unwrap();
    let returned = instance
        .run(4280, |i| i.call_dynamic("by_tail_call", &[]))
        .unwrap();
    assert!(matches!(returned[..], [Value::I64(0)]));
    assert_eq!(instance.host().calls, 1);
    for version in [0, 1] {
        match obtain(version) {
            Err(ObtainError::Refused(refusal)) => assert_eq!(refusal.reason, NOT_ENABLED),
            Err(other) => panic!("version {version}: {other}"),
            Ok(_) => panic!("version {version}: compiled"),
        }
    }
    assert_eq!(cache.stats().compiled, 1);
    assert!(matches!(obtain(3), Err(ObtainError::UnsupportedVersion)));

    // A second cache over the same store finds version 2's artifact under
    // its key and compiles nothing.
    let second = ModuleCache::new(&runtimes, 4, Some(ArtifactCache::in_directory(&directory)));
    let found = second.obtain(
        &key(2),
        &options,
        Scope::DebugChain,
        || Ok::<_, String>(wasm.clone()),
        None,
    );
    assert!(found.is_ok());
    let stats = second.stats();
    assert_eq!((stats.compiled, stats.loaded), (0, 1));
    drop((cache, second));
    std::fs::remove_dir_all(&directory).unwrap();
}

/// Where fuel is counted, a tail call counts one as a call does, entering
/// the function called counts one as entering any function does, and the
/// count is compared with what was given where it always is: when a
/// function is entered, however it is entered, and at the head of every
/// turn of a loop. A function's own one is counted first: it runs if the
/// count is then less than what was given, and runs to the next such place.
#[test]
fn fuel_is_counted_through_tail_calls() {
    let runtime = Runtime::<()>::new(version_2_engine().metered(), &[]).unwrap();
    let limits = InstanceLimits::of(&VmOptions::default());
    let compile = |wasm: &[u8]| {
        let costs = admit_with(wasm, &VmOptions::default(), 2, Scope::Module)
            .unwrap()
            .costs;
        runtime
            .engine()
            .compile_metered(wasm, &costs, None)
            .unwrap()
    };
    let recursion = compile(&assemble("recursion"));
    const AMPLE: u64 = 1 << 40;
    let used = |export: &str, n: i32| {
        let mut instance = runtime.instantiate(&recursion, (), limits).unwrap();
        instance.init_without_start(1 << 20).unwrap();
        instance.set_fuel(AMPLE);
        instance.call_dynamic(export, &[Value::I32(n)]).unwrap();
        AMPLE - instance.fuel().unwrap()
    };
    // A level: one for entering the function (the engine counts one for
    // every function entered, however it is entered) and seven
    // instructions (local.get, i32.eqz, if, local.get, i32.const, i32.sub,
    // and the call or tail call). The bottom: one and four (local.get,
    // i32.eqz, if, i32.const). `else` and `end` count nothing.
    assert_eq!(used("down", 1000), 8 * 1000 + 5);
    assert_eq!(used("down_call", 1000), 8 * 1000 + 5);

    // A chain of tail calls without end: each link notes that it began
    // and counts 9 (one for entering it, global.get, i64.const, i64.add,
    // global.set, local.get, i64.const, i64.add, return_call). With g
    // given, link k (from 0) runs if the count with its own one, 9 k + 1,
    // is less than g, and it then runs whole: with 1 there is no link,
    // with 2 to 10 one, with 11 two.
    let spin = compile(
        &wat::parse_str(
            r#"(module
                 (global $links (mut i64) (i64.const 0))
                 (func $spin (export "spin") (param $n i64) (result i64)
                   (global.set $links (i64.add (global.get $links) (i64.const 1)))
                   (return_call $spin (i64.add (local.get $n) (i64.const 1))))
                 (func (export "links") (result i64)
                   (global.get $links)))"#,
        )
        .unwrap(),
    );
    for given in [0u64, 1, 2, 9, 10, 11, 19, 20, 1_000_000] {
        let mut instance = runtime.instantiate(&spin, (), limits).unwrap();
        instance.init_without_start(1 << 20).unwrap();
        instance.set_fuel(given);
        let error = instance.call_dynamic("spin", &[Value::I64(0)]).unwrap_err();
        assert_eq!(error.to_string(), OUT_OF_FUEL, "{given}");
        assert_eq!(instance.fuel(), Some(0), "{given}");
        instance.set_fuel(AMPLE);
        let links = instance.call_dynamic("links", &[]).unwrap();
        assert!(
            matches!(links[..], [Value::I64(links)]
                if links as u64 == given.saturating_sub(1).div_ceil(9)),
            "{given}: {links:?}"
        );
    }
}

/// An engine counts fuel whichever way its options were asked: for fuel
/// and then for tail calls, or for tail calls and then for fuel, as the
/// node asks (`Runtimes::new`) and as every other test here does. An
/// engine made the first way counts the 805 of `down` from 100. (With
/// `with_tail_calls()` made to turn the count of fuel off, every other
/// test passed: `metered()`, asked after, turned it on again.)
#[test]
fn an_engine_counts_fuel_whichever_way_its_options_are_asked() {
    let plain = EngineOptions::unpooled(FloatProfile::Performance, false);
    let fuel_first = plain.metered().with_tail_calls();
    assert!(fuel_first.fuel && fuel_first.tail_calls);
    assert_eq!(fuel_first, version_2_engine().metered());

    let runtime = Runtime::<()>::new(fuel_first, &[]).unwrap();
    let wasm = assemble("recursion");
    let costs = admit_with(&wasm, &VmOptions::default(), 2, Scope::Module)
        .unwrap()
        .costs;
    let module = runtime
        .engine()
        .compile_metered(&wasm, &costs, None)
        .unwrap();
    let limits = InstanceLimits::of(&VmOptions::default());
    let mut instance = runtime.instantiate(&module, (), limits).unwrap();
    instance.init_without_start(1 << 20).unwrap();
    const AMPLE: u64 = 1 << 40;
    instance.set_fuel(AMPLE);
    instance.call_dynamic("down", &[Value::I32(100)]).unwrap();
    assert_eq!(instance.fuel(), Some(AMPLE - (8 * 100 + 5)));
}

/// A host function that takes gas (`HostContext::charge_gas`) is charged
/// alike by a call and by a tail call: what the instructions before it
/// counted, the tail call itself among them, is in what it sees left.
#[test]
fn a_host_function_reached_by_a_tail_call_takes_gas_from_what_is_left() {
    /// `getSequence` takes 1,000 of the gas and says what it took.
    #[derive(Default)]
    struct Taker {
        taken: Vec<bool>,
    }
    impl Host for Taker {
        fn get_sequence(cx: &mut HostContext<'_, Self>) -> HostResult<u64> {
            let taken = cx.charge_gas(1000);
            cx.host_mut().taken.push(taken);
            if taken {
                Ok(7)
            } else {
                Err(HostError::msg("out of gas"))
            }
        }
        refuse_all_but_get_sequence!();
    }
    let runtime = Runtime::new(
        version_2_engine().metered(),
        &host_imports::<Taker>().unwrap(),
    )
    .unwrap();
    let wasm = wat::parse_str(
        r#"(module
             (import "env" "getSequence" (func $take (result i64)))
             (func (export "by_call") (result i64)
               (call $take))
             (func (export "by_tail_call") (result i64)
               (return_call $take))
             (func $hop (param $n i32) (result i64)
               (if (result i64) (i32.eqz (local.get $n))
                 (then (return_call $take))
                 (else (return_call $hop (i32.sub (local.get $n) (i32.const 1))))))
             (func (export "by_three") (result i64)
               (return_call $hop (i32.const 2))))"#,
    )
    .unwrap();
    let costs = admit_with(&wasm, &VmOptions::default(), 2, Scope::Module)
        .unwrap()
        .costs;
    let module = runtime
        .engine()
        .compile_metered(&wasm, &costs, None)
        .unwrap();
    let limits = InstanceLimits::of(&VmOptions::default());
    // What a call ends with, given so much: the gas left, or the failure;
    // and what the host function said each time it was reached.
    let run = |export: &str, given: u64| {
        let mut instance = runtime
            .instantiate(&module, Taker::default(), limits)
            .unwrap();
        instance.init_without_start(1 << 20).unwrap();
        instance.set_fuel(given);
        let outcome = instance
            .call_dynamic(export, &[])
            .map(|_| ())
            .map_err(|e| e.to_string());
        (
            outcome,
            instance.fuel().unwrap(),
            instance.host().taken.clone(),
        )
    };
    // One for entering the function, one for the call or the tail call,
    // and the 1,000 the host function takes. Through `$hop` three times:
    // by_three 1 + 2 (i32.const, return_call); two links of 1 + 7; the
    // last of 1 + 4 (local.get, i32.eqz, if, return_call).
    for (export, counted) in [
        ("by_call", 2),
        ("by_tail_call", 2),
        ("by_three", 3 + 8 + 8 + 5),
    ] {
        let exact = counted + 1000;
        assert_eq!(run(export, exact + 5), (Ok(()), 5, vec![true]), "{export}");
        assert_eq!(run(export, exact), (Ok(()), 0, vec![true]), "{export}");
        // One short: the host function is reached and finds too little.
        let (outcome, left, taken) = run(export, exact - 1);
        assert!(
            outcome.as_ref().is_err_and(|e| e.contains("out of gas")),
            "{export}: {outcome:?}"
        );
        assert_eq!((left, taken), (0, vec![false]), "{export}");
    }
}

/// The vectors of gas for code version 2: a module, a call, the gas it is
/// given, and whether it ends and with how much left, on an engine of
/// version 2 that counts fuel. They pin where along a chain of tail calls
/// the engine compares the count with what is left: where a function is
/// entered, as for a call.
///
/// The file is `tests/engine-data/gas-vectors-tail-calls.txt`, in the form
/// of `gas-vectors.txt` beside it: one vector a line, fields separated by a
/// tab: name, the module in hexadecimal, the export called (one i32
/// parameter), its argument, the gas given, `ends` or `fails`, and the gas
/// left when it ends. It is a file of its own because that form has no
/// field for a code version, and the test that reads `gas-vectors.txt` in
/// the node program written in C++ runs every line on an engine without
/// tail calls. Written again with `PSIZAM_WRITE_GAS_VECTORS=1`.
///
/// WHAT IS BY HAND. The lines are what this engine did, so the file alone
/// holds an engine to itself. What holds it to the rule is `BY_HAND`
/// below: for each module that ends, what its call counts and the least
/// gas it ends with, each from a count of the module's instructions by
/// hand. Every line of the file follows from those two numbers (below the
/// second the call fails; from it on it ends, with what was given less
/// the first, or with nothing), and the test holds every line to them.
/// The two modules named `fails-` end with no gas at all, by what they
/// are. (The form has no line that is not a vector, so nothing in the
/// file says this.)
#[test]
fn fuel_follows_the_gas_vectors_of_version_2() {
    // One is counted for a function entered, however it is entered, and
    // one for every instruction but `block`, `loop`, `else` and `end`. The
    // count is compared with what was given where a function is entered,
    // its own one counted first, and at the head of every turn of a loop;
    // the call goes on where the count is less. So the least gas a call
    // ends with is one more than the count at the last such place.
    const BY_HAND: [(&str, u64, u64); 5] = [
        // 100 levels of 1 + 7 (local.get, i32.eqz, if, local.get,
        // i32.const, i32.sub, return_call) and the bottom, 1 + 4
        // (local.get, i32.eqz, if, i32.const). Last compared where the
        // bottom is entered: at 800 + 1.
        ("tail-down", 100 * 8 + 5, 100 * 8 + 1 + 1),
        // A call counts what a tail call counts.
        ("call-down", 100 * 8 + 5, 100 * 8 + 1 + 1),
        // A level has one instruction more: the i32.const of the index
        // into the table.
        ("tail-indirect", 100 * 9 + 5, 100 * 9 + 1 + 1),
        // From 101: `$narrow` at every odd number (51 times, 1 + 10: three
        // i64.const more), `$wide` at every even number above 0 (50
        // times, 1 + 7) and at 0 (1 + 4), where it is last compared.
        (
            "tail-alternate",
            51 * 11 + 50 * 8 + 5,
            51 * 11 + 50 * 8 + 1 + 1,
        ),
        // `run`: 1 + 2 (local.get, return_call). `$loop` entered: 1. 20
        // turns of 9 (local.get, local.get, i32.ge_u, br_if; local.get,
        // i32.const, i32.add, local.set; br); the turn that leaves, 4; and
        // local.get. Last compared at the head of that turn: at 4 + 180.
        ("tail-into-loop", 3 + 1 + 20 * 9 + 4 + 1, 3 + 1 + 20 * 9 + 1),
    ];
    let modules: [(&str, &str, i32); 7] = [
        // Counts down by a tail call: 8 a level and 5 at the bottom
        (
            "tail-down",
            r#"(module (memory (export "memory") 1)
                 (func $down (export "run") (param $n i32) (result i32)
                   (if (result i32) (i32.eqz (local.get $n))
                     (then (i32.const 7))
                     (else (return_call $down (i32.sub (local.get $n) (i32.const 1)))))))"#,
            100,
        ),
        // The same by a call: the same count at every amount
        (
            "call-down",
            r#"(module (memory (export "memory") 1)
                 (func $down (export "run") (param $n i32) (result i32)
                   (if (result i32) (i32.eqz (local.get $n))
                     (then (i32.const 7))
                     (else (call $down (i32.sub (local.get $n) (i32.const 1)))))))"#,
            100,
        ),
        // Through the table
        (
            "tail-indirect",
            r#"(module (memory (export "memory") 1)
                 (type $t (func (param i32) (result i32)))
                 (table 1 funcref)
                 (elem (i32.const 0) $down)
                 (func $down (export "run") (type $t)
                   (if (result i32) (i32.eqz (local.get 0))
                     (then (i32.const 7))
                     (else (return_call_indirect (type $t)
                       (i32.sub (local.get 0) (i32.const 1)) (i32.const 0))))))"#,
            100,
        ),
        // Two functions with different parameter lists, in turn
        (
            "tail-alternate",
            r#"(module (memory (export "memory") 1)
                 (func $narrow (export "run") (param $n i32) (result i32)
                   (if (result i32) (i32.eqz (local.get $n))
                     (then (i32.const 7))
                     (else (return_call $wide (i32.sub (local.get $n) (i32.const 1))
                       (i64.const 1) (i64.const 2) (i64.const 3)))))
                 (func $wide (param $n i32) (param i64 i64 i64) (result i32)
                   (if (result i32) (i32.eqz (local.get $n))
                     (then (i32.const 8))
                     (else (return_call $narrow (i32.sub (local.get $n) (i32.const 1)))))))"#,
            101,
        ),
        // Into a function with a loop: compared when the function is
        // entered, then at the head of each turn
        (
            "tail-into-loop",
            r#"(module (memory (export "memory") 1)
                 (func $loop (param $n i32) (result i32) (local $i i32)
                   (block $done (loop $next
                     (br_if $done (i32.ge_u (local.get $i) (local.get $n)))
                     (local.set $i (i32.add (local.get $i) (i32.const 1)))
                     (br $next)))
                   (local.get $i))
                 (func (export "run") (param $n i32) (result i32)
                   (return_call $loop (local.get $n))))"#,
            20,
        ),
        // A chain without end: it fails with any gas
        (
            "fails-endless-chain",
            r#"(module (memory (export "memory") 1)
                 (func $spin (export "run") (param $n i32) (result i32)
                   (return_call $spin (i32.add (local.get $n) (i32.const 1)))))"#,
            0,
        ),
        // A trap in a function entered by a tail call
        (
            "fails-trap-after-tail-call",
            r#"(module (memory (export "memory") 1)
                 (func $boom (param i32) (result i32) (unreachable))
                 (func (export "run") (param $n i32) (result i32)
                   (return_call $boom (local.get $n))))"#,
            5,
        ),
    ];
    let runtime = Runtime::<()>::new(version_2_engine().metered(), &[]).unwrap();
    let limits = InstanceLimits::of(&VmOptions::default());
    let mut lines = Vec::new();
    let mut edges = 0;
    for (name, text, argument) in modules {
        let wasm = wat::parse_str(text).unwrap();
        let costs = admit_with(&wasm, &VmOptions::default(), 2, Scope::Module)
            .unwrap()
            .costs;
        let module = runtime
            .engine()
            .compile_metered(&wasm, &costs, None)
            .unwrap();
        // (a new instance each time, as for `gas-vectors.txt`)
        let run = |gas: u64| -> Option<u64> {
            let mut instance = runtime.instantiate(&module, (), limits).unwrap();
            instance.init_without_start(1 << 20).unwrap();
            instance.set_fuel(gas);
            instance
                .call_dynamic("run", &[Value::I32(argument)])
                .ok()
                .map(|_| instance.fuel().unwrap())
        };
        let hex: String = wasm.iter().map(|byte| format!("{byte:02x}")).collect();
        // These fail with any gas. (They are not given more than this: a
        // chain without end is ended by nothing else here.)
        if name.starts_with("fails-") {
            for gas in [0u64, 1, 2, 3, 4, 5, 6, 7, 8, 16, 1000, 5000, 1_000_000] {
                assert_eq!(run(gas), None, "{name} {gas}");
                lines.push(format!("{name}\t{hex}\trun\t{argument}\t{gas}\tfails\t"));
            }
            continue;
        }
        let left = run(1 << 40).unwrap_or_else(|| panic!("{name} does not end"));
        let uses = (1u64 << 40) - left;
        let &(_, counted, ends_from) = BY_HAND
            .iter()
            .find(|by_hand| by_hand.0 == name)
            .unwrap_or_else(|| panic!("{name} has no count by hand"));
        assert_eq!(uses, counted, "{name}");
        // From nothing to more than enough, and every amount within 24 of
        // what it uses
        let mut given: Vec<u64> = vec![0, 1, uses / 2, uses + 1, uses + 1000];
        given.extend(uses.saturating_sub(24)..=uses);
        given.sort_unstable();
        given.dedup();
        let mut ended_short = false;
        for gas in given {
            let ended = run(gas);
            // (the line this gas has, by hand)
            assert_eq!(
                ended,
                (gas >= ends_from).then(|| gas.saturating_sub(counted)),
                "{name} {gas}"
            );
            lines.push(match ended {
                Some(left) => {
                    ended_short |= gas < uses;
                    format!("{name}\t{hex}\trun\t{argument}\t{gas}\tends\t{left}")
                }
                None => format!("{name}\t{hex}\trun\t{argument}\t{gas}\tfails\t"),
            });
        }
        // Every one of these ends with a little less than it uses (what
        // follows the last place the count is compared) and fails within
        // 24 of that: the vectors do pin the place.
        assert!(ended_short, "{name}");
        edges += 1;
    }
    assert_eq!(edges, BY_HAND.len());
    let text = lines.join("\n") + "\n";
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/engine-data/gas-vectors-tail-calls.txt");
    if std::env::var_os("PSIZAM_WRITE_GAS_VECTORS").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let recorded = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        recorded == text,
        "the engine's gas under version 2 is not what the vectors say"
    );
}
