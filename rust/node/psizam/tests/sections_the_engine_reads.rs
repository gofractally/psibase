//! MODULES THAT ADMISSION ADMITS, AND WHAT THE ENGINE THEN SAYS OF THEM: AN
//! INQUIRY, AND WHAT WAS MENDED AFTER IT (gofractally/psibase#3420).
//!
//! Admission judges a module before a compiler is given it. The engine
//! reads four custom sections by their names when it compiles, and
//! admission reads none of the four:
//!
//! * `webidl-bindings` and `wasm-interface-types`;
//! * `psizam.stack-costs`, in which the node itself hands the compiler the
//!   stack cost of each function, appended after everything the module
//!   holds;
//! * `psizam.defer-start`, which the node appends too.
//!
//! And both read `psizam.execution`. Each test of those builds the smallest
//! module with one of them and states what is seen, in the engine as it
//! is: whether admission admits the module, for a service and for a claim,
//! and whether the engines of a service's run and those of a claim's run
//! then compile it, with the words where they do not. Those tests mend
//! nothing.
//!
//! The two tests of `externref` hold what was mended: no code writes the
//! type, and the engine without a pool stands in for a full pool and for
//! nothing else.

use psizam::admission::{admit_for_a_claim, admit_with, Scope, VmOptions};
use psizam::engine::testing::Double;
use psizam::engine::{
    host_imports, CallError, CodeKey, Compiled, EngineOptions, FloatProfile, InstanceLimits,
    ModuleCache, ObtainError, Runtime, Runtimes, TrapKind, Value,
};

fn leb(mut number: usize, out: &mut Vec<u8>) {
    loop {
        let byte = (number & 0x7f) as u8;
        number >>= 7;
        if number == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

/// A custom section: its name and its content.
fn section(name: &str, content: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    leb(name.len(), &mut body);
    body.extend_from_slice(name.as_bytes());
    body.extend_from_slice(content);
    let mut out = vec![0];
    leb(body.len(), &mut out);
    out.extend_from_slice(&body);
    out
}

/// The module with the custom section after everything it holds, where a
/// toolchain or an author's tool puts one.
fn with_section(wasm: &[u8], name: &str, content: &[u8]) -> Vec<u8> {
    let mut out = wasm.to_vec();
    out.extend_from_slice(&section(name, content));
    out
}

/// The module with the custom section before everything it holds, right
/// after the 8 bytes of the header.
fn with_section_first(wasm: &[u8], name: &str, content: &[u8]) -> Vec<u8> {
    let mut out = wasm[..8].to_vec();
    out.extend_from_slice(&section(name, content));
    out.extend_from_slice(&wasm[8..]);
    out
}

/// The smallest module the chain's rule admits as a service and the node
/// can enter: a memory, and `called` with its five parameters. Two
/// functions more, for what the tests ask of a run: `deep` calls itself
/// and counts its frames in a global, until the stack budget ends or it
/// has 5,000 frames (so a run whose frames cost nothing ends too), and
/// `depth` reads the count. And `peek`, which loads the byte at an
/// address; the byte at 0 is 0x5A.
fn service(memory: &str, more: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module (memory (export "memory") {memory})
             (data (i32.const 0) "\5a")
             (global $depth (mut i32) (i32.const 0))
             (func (export "called") (param i64 i64 i64 i32 i32))
             (func $deep (export "deep")
               (global.set $depth (i32.add (global.get $depth) (i32.const 1)))
               (if (i32.lt_u (global.get $depth) (i32.const 5000)) (then (call $deep))))
             (func (export "depth") (result i32) (global.get $depth))
             (func (export "peek") (param i32) (result i32) (i32.load8_u (local.get 0)))
             {more})"#
    ))
    .unwrap()
}

/// How many functions [`service`] defines where `more` has none.
const FUNCTIONS: usize = 4;

fn key_of(wasm: &[u8], options: &VmOptions) -> CodeKey {
    // The node's key is the SHA-256 of the code; any 32 bytes do here.
    let mut hash = [0u8; 32];
    for (i, byte) in wasm.iter().enumerate() {
        hash[i % 32] = hash[i % 32].wrapping_mul(31).wrapping_add(*byte);
    }
    CodeKey::new(hash, options, 0)
}

/// What a cache of these engines says of a module, as a node asks it where
/// it loads code to run it: `compiled`, `compiled without a pool`,
/// `admission: <words>` or `the compiler: <words>`.
fn obtained(engines: &Runtimes<Double>, wasm: &[u8]) -> String {
    let options = VmOptions::default();
    let cache = ModuleCache::new(engines, 8, None);
    match cache.obtain(
        &key_of(wasm, &options),
        &options,
        Scope::Local,
        || Ok::<_, String>(wasm.to_vec()),
        None,
    ) {
        Ok(compiled) if compiled.poolless => "compiled without a pool".to_string(),
        Ok(_) => "compiled".to_string(),
        Err(ObtainError::Refused(refusal)) => format!("admission: {}", refusal.reason),
        Err(ObtainError::Compile(e)) => format!("the compiler: {e}"),
        Err(other) => format!("other: {other}"),
    }
}

/// What is seen of a module: admission as a chain stores a service's code,
/// admission for a claim, the engines of a service's run, the engines of a
/// claim's run.
fn seen(wasm: &[u8]) -> [String; 4] {
    let options = VmOptions::default();
    let imports = host_imports::<Double>().unwrap();
    let said = |result: Result<_, psizam::admission::Refusal>| match result {
        Ok(_) => "admitted".to_string(),
        Err(refusal) => format!("refused: {}", refusal.reason),
    };
    [
        said(admit_with(wasm, &options, 0, Scope::Chain).map(|_| ())),
        said(admit_for_a_claim(wasm, &options, 0, Scope::Chain).map(|_| ())),
        obtained(&Runtimes::new(false, 4, &imports).unwrap(), wasm),
        obtained(
            &Runtimes::metered_every_operator(false, 4, &imports).unwrap(),
            wasm,
        ),
    ]
}

/// How many frames of `deep` a run of the module has entered when it ends
/// under a stack budget, on an engine of a service's run, and whether it
/// ended because the budget did. The stack costs the compiler is handed
/// are admission's, as where a node loads code.
fn frames_under(wasm: &[u8], budget: u32) -> (i32, bool) {
    let costs = admit_with(wasm, &VmOptions::default(), 0, Scope::Chain)
        .unwrap()
        .costs;
    let runtime =
        Runtime::<()>::new(EngineOptions::unpooled(FloatProfile::Strict, false), &[]).unwrap();
    let module = runtime
        .engine()
        .compile_metered(wasm, &costs, None)
        .unwrap();
    let mut instance = runtime
        .instantiate(&module, (), InstanceLimits::of(&VmOptions::default()))
        .unwrap();
    instance.init_without_start(budget).unwrap();
    let overflowed = match instance.call_dynamic("deep", &[]) {
        Ok(_) => false,
        Err(ended) => {
            assert_eq!(ended.trap_kind(), Some(TrapKind::StackOverflow), "{ended}");
            true
        }
    };
    // (`depth` has a frame of its own to pay)
    instance.set_stack_remaining(1 << 16);
    match instance.call_dynamic("depth", &[]).unwrap()[..] {
        [Value::I32(depth)] => (depth, overflowed),
        ref other => panic!("{other:?}"),
    }
}

const ADMITTED: &str = "admitted";
const COMPILED: &str = "compiled";
const WITHOUT_A_POOL: &str = "compiled without a pool";
/// The first line of what the compiler says of a section of interface
/// types. Its words, and more lines of them, with two addresses.
const INTERFACE_TYPES: &str = "the compiler: failed to parse WebAssembly module: \
    Support for interface types has temporarily been removed from `wasmtime`.\n";
const NOT_ONE_COST: &str = "the compiler: failed to parse WebAssembly module: \
    psizam.stack-costs does not have one cost per defined function";

/// THE MODULE OF THESE TESTS, WITH NO SECTION MORE, IS ADMITTED AND
/// COMPILED: what every other test here differs from.
#[test]
fn the_module_of_these_tests_is_admitted_and_compiled() {
    assert_eq!(
        seen(&service("1", "")),
        [ADMITTED, ADMITTED, COMPILED, COMPILED]
    );
    assert_eq!(
        seen(&service("1 1", "")),
        [ADMITTED, ADMITTED, COMPILED, COMPILED]
    );
}

/// (a) A CUSTOM SECTION NAMED `webidl-bindings` OR `wasm-interface-types`:
/// ADMISSION ADMITS THE MODULE, FOR A SERVICE AND FOR A CLAIM, AND NO
/// ENGINE COMPILES IT. Wherever the section stands and whatever it holds.
/// The refusal is the compiler's, in its words; admission reads the
/// section's name and passes over the rest.
#[test]
fn a_section_of_interface_types_is_admitted_and_no_engine_compiles_the_module() {
    let plain = service("1", "");
    for name in ["webidl-bindings", "wasm-interface-types"] {
        for (place, wasm) in [
            ("last, empty", with_section(&plain, name, b"")),
            ("last", with_section(&plain, name, b"anything")),
            ("first, empty", with_section_first(&plain, name, b"")),
            ("first", with_section_first(&plain, name, b"anything")),
        ] {
            let [stored, claim, service_engines, claim_engines] = seen(&wasm);
            assert_eq!((&*stored, &*claim), (ADMITTED, ADMITTED), "{name}, {place}");
            for said in [service_engines, claim_engines] {
                assert!(said.starts_with(INTERFACE_TYPES), "{name}, {place}: {said}");
            }
        }
    }
    // (a name that only begins so is no such section)
    assert_eq!(
        seen(&with_section(&plain, "webidl-bindings2", b"")),
        [ADMITTED, ADMITTED, COMPILED, COMPILED]
    );
}

/// (b) AN AUTHOR'S OWN `psizam.stack-costs` THAT DOES NOT HOLD ONE COST OF
/// FOUR BYTES FOR EACH FUNCTION THE MODULE DEFINES: ADMISSION ADMITS THE
/// MODULE AND NO ENGINE COMPILES IT. The node appends its own section of
/// that name after everything the module holds, and the compiler takes the
/// costs of the last one; but it holds EVERY section of the name to the
/// length, the author's with the node's.
#[test]
fn an_authors_stack_costs_of_another_length_are_admitted_and_no_engine_compiles_the_module() {
    let plain = service("1", "");
    for (what, content) in [
        ("nothing", vec![]),
        ("three bytes", vec![0; 3]),
        ("one cost too few", vec![0; 4 * (FUNCTIONS - 1)]),
        ("one cost too many", vec![0; 4 * (FUNCTIONS + 1)]),
        ("one byte too many", vec![0; 4 * FUNCTIONS + 1]),
    ] {
        for (place, wasm) in [
            ("last", with_section(&plain, "psizam.stack-costs", &content)),
            (
                "first",
                with_section_first(&plain, "psizam.stack-costs", &content),
            ),
        ] {
            assert_eq!(
                seen(&wasm),
                [ADMITTED, ADMITTED, NOT_ONE_COST, NOT_ONE_COST],
                "{what}, {place}"
            );
        }
    }
}

/// (b) AN AUTHOR'S OWN `psizam.stack-costs` OF THE RIGHT LENGTH CHANGES
/// NOTHING: THE MODULE RUNS WITH THE NODE'S COSTS. Under a stack budget of
/// 4,096 bytes a run enters 170 frames of `deep` and ends for the budget,
/// under 65,536 bytes 2,730: the same with no section of the author's,
/// with one that says each function costs nothing (under which the run
/// would reach its 5,000 frames and end by itself), and with one that
/// says each costs 2^30 bytes (under which not one frame would be
/// entered).
#[test]
fn an_authors_stack_costs_of_the_right_length_change_nothing() {
    let plain = service("1", "");
    let dear = with_section(
        &plain,
        "psizam.stack-costs",
        &[0x00, 0x00, 0x00, 0x40].repeat(FUNCTIONS),
    );
    let free = with_section(&plain, "psizam.stack-costs", &vec![0; 4 * FUNCTIONS]);
    for (what, wasm) in [("none", &plain), ("2^30 each", &dear), ("0 each", &free)] {
        assert_eq!(
            seen(wasm),
            [ADMITTED, ADMITTED, COMPILED, COMPILED],
            "{what}"
        );
        assert_eq!(frames_under(wasm, 4096), (170, true), "{what}");
        assert_eq!(frames_under(wasm, 65536), (2730, true), "{what}");
    }
    // (and with room for them all the run ends by itself)
    assert_eq!(frames_under(&plain, 1 << 20), (5000, false));
}

/// (c) AN AUTHOR'S OWN `psizam.defer-start` CHANGES NOTHING. The node
/// appends one to every module it compiles, so the start function of
/// every module is held back until the node has set a stack budget, and
/// runs under it: with nothing of the budget the start function ends for
/// the budget and has not run, with a budget it runs. The same with the
/// author's section, empty or not, and without it.
#[test]
fn an_authors_defer_start_changes_nothing() {
    let starts = service(
        "1",
        r#"(global $started (mut i32) (i32.const 0))
           (func $init (global.set $started (i32.const 1)))
           (start $init)
           (func (export "started") (result i32) (global.get $started))"#,
    );
    for (what, wasm) in [
        ("none", starts.clone()),
        ("empty", with_section(&starts, "psizam.defer-start", b"")),
        (
            "not empty",
            with_section(&starts, "psizam.defer-start", b"x"),
        ),
        (
            "first",
            with_section_first(&starts, "psizam.defer-start", b""),
        ),
    ] {
        assert_eq!(
            seen(&wasm),
            [ADMITTED, ADMITTED, COMPILED, COMPILED],
            "{what}"
        );
        let costs = admit_with(&wasm, &VmOptions::default(), 0, Scope::Chain)
            .unwrap()
            .costs;
        let runtime =
            Runtime::<()>::new(EngineOptions::unpooled(FloatProfile::Strict, false), &[]).unwrap();
        let module = runtime
            .engine()
            .compile_metered(&wasm, &costs, None)
            .unwrap();
        let started = |budget: u32| -> (Option<TrapKind>, i32) {
            let mut instance = runtime
                .instantiate(&module, (), InstanceLimits::of(&VmOptions::default()))
                .unwrap();
            let ended = instance
                .init_without_start(budget)
                .err()
                .map(|e| e.trap_kind().unwrap());
            instance.set_stack_remaining(1 << 16);
            match instance.call_dynamic("started", &[]).unwrap()[..] {
                [Value::I32(started)] => (ended, started),
                ref other => panic!("{other:?}"),
            }
        };
        assert_eq!(started(0), (Some(TrapKind::StackOverflow), 0), "{what}");
        assert_eq!(started(1 << 16), (None, 1), "{what}");
    }
}

/// The module with the section `psizam.execution` that names the profile
/// of one 64 KiB page and 16-bit addresses (its two forms: pointers of 16
/// bits, and of 32).
fn memory16(wasm: &[u8], pointer_bits: u8) -> Vec<u8> {
    with_section(wasm, "psizam.execution", &[0x01, 0x10, pointer_bits, 0x00])
}

/// `psizam.execution` DECLARED BY THE AUTHOR OF A CLAIM'S CODE IS A ROAD OF
/// ITS OWN, AND IT IS OPEN. A module that declares the profile and has the
/// one fixed page the profile asks for is admitted for a claim as for a
/// service, and the engines of a claim's run compile it as those of a
/// service's run do: WITHOUT A POOL, which the module without the section
/// is not. (Where the memory may grow, admission refuses it for both, in
/// its own words: that much is judged before a compiler.)
#[test]
fn code_that_declares_memory16_is_admitted_for_a_claim_and_compiled_without_a_pool() {
    let fixed = service("1 1", "");
    let grows = service("1", "");
    const NOT_FIXED: &str = "memory16-v1 requires one fixed 64 KiB wasm32 memory: \
        memory16-v1 requires one fixed 64 KiB wasm32 memory";
    for pointer_bits in [16, 32] {
        assert_eq!(
            seen(&memory16(&fixed, pointer_bits)),
            [ADMITTED, ADMITTED, WITHOUT_A_POOL, WITHOUT_A_POOL],
            "{pointer_bits}"
        );
        assert_eq!(
            seen(&memory16(&grows, pointer_bits)),
            [
                format!("refused: {NOT_FIXED}"),
                format!("refused: {NOT_FIXED}"),
                format!("admission: {NOT_FIXED}"),
                format!("admission: {NOT_FIXED}"),
            ],
            "{pointer_bits}"
        );
    }
}

/// AND IT RUNS BY OTHER RULES THAN THE SAME CODE WITHOUT THE SECTION, on
/// the engine of a claim's run (no pool, every operator counted). A load
/// at address 65,536, one past the page: the module without the section
/// ends there (out of bounds); the module with it reads the byte at 0, for
/// its addresses are taken in 16 bits. What a load in bounds counts is the
/// same in both.
#[test]
fn code_that_declares_memory16_never_ends_on_an_address_in_a_claims_run() {
    let fixed = service("1 1", "");
    let options = EngineOptions::unpooled(FloatProfile::Strict, false).metered_every_operator();
    let runtime = Runtime::<()>::new(options, &[]).unwrap();
    // What `peek` of an address gives or ends with, and what it counted
    let peek = |wasm: &[u8], address: i32| -> (Result<i32, Option<TrapKind>>, u64) {
        let costs = admit_for_a_claim(wasm, &VmOptions::default(), 0, Scope::Chain)
            .unwrap()
            .costs;
        let module = runtime
            .engine()
            .compile_metered(wasm, &costs, None)
            .unwrap();
        let mut instance = runtime
            .instantiate(&module, (), InstanceLimits::of(&VmOptions::default()))
            .unwrap();
        instance.set_fuel(1_000_000);
        instance.init_without_start(1 << 16).unwrap();
        let before = instance.fuel().unwrap();
        let result = match instance.call_dynamic("peek", &[Value::I32(address)]) {
            Ok(values) => match values[..] {
                [Value::I32(byte)] => Ok(byte),
                ref other => panic!("{other:?}"),
            },
            Err(ended) => Err(ended.trap_kind()),
        };
        (result, before - instance.fuel().unwrap())
    };
    let (in_bounds, counted) = peek(&fixed, 0);
    assert_eq!(in_bounds, Ok(0x5a));
    assert_eq!(
        peek(&fixed, 65536).0,
        Err(Some(TrapKind::MemoryOutOfBounds))
    );
    for pointer_bits in [16, 32] {
        let declared = memory16(&fixed, pointer_bits);
        assert_eq!(peek(&declared, 0), (Ok(0x5a), counted), "{pointer_bits}");
        assert_eq!(
            peek(&declared, 65536),
            (Ok(0x5a), counted),
            "{pointer_bits}"
        );
        assert_eq!(
            peek(&declared, -65536),
            (Ok(0x5a), counted),
            "{pointer_bits}"
        );
    }
    // The engine of a claim's run that has a pool does not take such a
    // module, and says why: the cache then compiles it without a pool.
    let pooled = EngineOptions::pooled(FloatProfile::Strict, false, 4).metered_every_operator();
    let pooled = Runtime::<()>::new(pooled, &[]).unwrap();
    let declared = memory16(&fixed, 16);
    let costs = admit_for_a_claim(&declared, &VmOptions::default(), 0, Scope::Chain)
        .unwrap()
        .costs;
    let refused = pooled
        .engine()
        .compile_metered(&declared, &costs, None)
        .err()
        .expect("no pool takes it");
    assert!(refused.exceeds_pool(), "{refused}");
}

/// What `run` gives on an engine of these options, or where the module
/// got no further: `instantiate: <words>`.
fn run_on(options: EngineOptions, fuel: bool, wasm: &[u8]) -> Result<i32, String> {
    let runtime = Runtime::<()>::new(options, &[]).unwrap();
    let costs = admit_with(wasm, &VmOptions::default(), 0, Scope::Chain)
        .unwrap()
        .costs;
    let module = runtime
        .engine()
        .compile_metered(wasm, &costs, None)
        .unwrap();
    let mut instance = runtime
        .instantiate(&module, (), InstanceLimits::of(&VmOptions::default()))
        .map_err(|e| format!("instantiate: {e}"))?;
    if fuel {
        instance.set_fuel(1_000_000);
    }
    instance.init_without_start(1 << 16).unwrap();
    match instance.call_dynamic("run", &[]).unwrap()[..] {
        [Value::I32(value)] => Ok(value),
        ref other => panic!("{other:?}"),
    }
}

/// CODE THAT HOLDS `externref` IS REFUSED BY ADMISSION, FOR A SERVICE AND
/// FOR A CLAIM, AND NO ENGINE IS GIVEN IT (gofractally/psibase#3420).
/// Wherever a module writes the type: a global (read or not, changed or
/// not), a local, a parameter, a result, the result of a block, a `select`
/// that states it, an element segment, and `ref.null extern`. A table of
/// it is refused as every table that is not of funcref is, where admission
/// reads what a module declares. No host function gives a module an
/// external reference and the engines run with no collector, so a null is
/// all that there could be; and a pool of the node has no heap for a
/// module that holds such a global.
///
/// `funcref` STAYS: a global of it, a local, `ref.null func`, `table.get`
/// of one. Each is admitted, compiled, and run from a pool, on the engines
/// of a service's run and on those of a claim's.
#[test]
fn code_that_holds_externref_is_refused_by_admission_for_a_service_and_for_a_claim() {
    const NO_EXTERNREF: &str = "externref not enabled: externref not enabled";
    const NO_SUCH_TABLE: &str = "native WASM requires a funcref table";
    let is_null = |reference: &str| {
        format!(r#"(func (export "run") (result i32) (ref.is_null {reference}))"#)
    };
    for (what, more, words) in [
        (
            "a global that is read",
            format!(
                "(global $g externref (ref.null extern)) {}",
                is_null("(global.get $g)")
            ),
            NO_EXTERNREF,
        ),
        (
            "a global that is not read",
            "(global $g externref (ref.null extern))".to_string(),
            NO_EXTERNREF,
        ),
        (
            "a global that changes",
            "(global $g (mut externref) (ref.null extern))".to_string(),
            NO_EXTERNREF,
        ),
        (
            "a local",
            "(func (local externref))".to_string(),
            NO_EXTERNREF,
        ),
        (
            "a group of no locals",
            // (one function more, of no parameter and no result, whose
            // body states a group of 0 locals of the type: 01 00 6f)
            String::new(),
            NO_EXTERNREF,
        ),
        (
            "a parameter",
            "(func (param externref))".to_string(),
            NO_EXTERNREF,
        ),
        (
            "a result",
            "(func (result externref) unreachable)".to_string(),
            NO_EXTERNREF,
        ),
        (
            "the result of a block",
            "(func unreachable (block (result externref) unreachable) drop)".to_string(),
            NO_EXTERNREF,
        ),
        (
            "a select that states the type",
            "(func unreachable (select (result externref)) drop)".to_string(),
            NO_EXTERNREF,
        ),
        (
            "an element segment",
            "(elem externref)".to_string(),
            NO_EXTERNREF,
        ),
        (
            "ref.null extern",
            "(func unreachable (ref.null extern) drop)".to_string(),
            NO_EXTERNREF,
        ),
        ("a table", "(table 1 externref)".to_string(), NO_SUCH_TABLE),
    ] {
        let wasm = if what == "a group of no locals" {
            no_locals_of(0x6f)
        } else {
            service("1", &more)
        };
        assert_eq!(
            seen(&wasm),
            [
                format!("refused: {words}"),
                format!("refused: {words}"),
                format!("admission: {words}"),
                format!("admission: {words}"),
            ],
            "{what}"
        );
    }
    // (the module with a group of no locals is one admission admits where
    // the type is another)
    assert_eq!(
        seen(&no_locals_of(0x70)),
        [ADMITTED, ADMITTED, COMPILED, COMPILED]
    );

    let pooled = || EngineOptions::pooled(FloatProfile::Strict, false, 4);
    for (what, more) in [
        (
            "a funcref global",
            format!(
                "(global $g funcref (ref.null func)) {}",
                is_null("(global.get $g)")
            ),
        ),
        (
            "a funcref local",
            r#"(func (export "run") (result i32) (local funcref) (ref.is_null (local.get 0)))"#
                .to_string(),
        ),
        ("ref.null func", is_null("(ref.null func)")),
        (
            "a select of funcref",
            is_null("(select (result funcref) (ref.null func) (ref.null func) (i32.const 1))"),
        ),
        (
            "table.get of a funcref",
            format!("(table 1 funcref) {}", is_null("(table.get (i32.const 0))")),
        ),
    ] {
        let wasm = service("1", &more);
        assert_eq!(
            seen(&wasm),
            [ADMITTED, ADMITTED, COMPILED, COMPILED],
            "{what}"
        );
        assert_eq!(run_on(pooled(), false, &wasm), Ok(1), "{what}");
        assert_eq!(
            run_on(pooled().metered_every_operator(), true, &wasm),
            Ok(1),
            "{what}"
        );
    }
}

/// [`service`] with one function more, of no parameter and no result,
/// whose body states three groups of locals: 0 of this type, one i32 and
/// one i64.
fn no_locals_of(value_type: u8) -> Vec<u8> {
    let marked = service("1", "(func (local i64) (local i32) (local i64))");
    // (three groups of one local each, i64, i32 and i64, are the bytes
    // 03 01 7e 01 7f 01 7e, which stand once in the module; the first
    // group made one of 0 locals of the type is as long)
    let groups = [3, 1, 0x7e, 1, 0x7f, 1, 0x7e];
    let found: Vec<usize> = (0..marked.len().saturating_sub(groups.len()))
        .filter(|at| marked[*at..*at + groups.len()] == groups)
        .collect();
    assert_eq!(found.len(), 1, "the groups");
    let mut wasm = marked;
    wasm[found[0] + 1] = 0;
    wasm[found[0] + 2] = value_type;
    wasm
}

/// THE ENGINE WITHOUT A POOL STANDS IN FOR A FULL POOL, AND FOR NOTHING
/// ELSE. A node's pool has a fixed number of slots; where every one is in
/// use the pool says so, and the cache makes the instance on the engine
/// without a pool, which makes the same instance: how many slots a node
/// has never decides whether code runs. ANY OTHER reason a pool gives for
/// making no instance of admitted code is the node's own failure, and the
/// cache hands it on: it is not gone round, so it is seen.
///
/// The other reason here is the one the inquiry found: a module with an
/// `externref` global, for which a pool of the node has no heap. Admission
/// refuses such a module now; it is compiled here past admission, as code
/// that admission had wrongly let through would be.
#[test]
fn the_engine_without_a_pool_stands_in_for_a_full_pool_and_for_nothing_else() {
    let imports = host_imports::<Double>().unwrap();
    let options = VmOptions::default();
    let plain = service("1", "");
    for (kind, engines) in [
        ("a service's", Runtimes::new(false, 4, &imports).unwrap()),
        (
            "a claim's",
            Runtimes::metered_every_operator(false, 4, &imports).unwrap(),
        ),
    ] {
        let cache = ModuleCache::new(&engines, 8, None);
        let pooled = engines.pooled(0).expect("the engine with a pool");
        let key = key_of(&plain, &options);
        let compiled = cache
            .obtain(
                &key,
                &options,
                Scope::Local,
                || Ok::<_, String>(plain.clone()),
                None,
            )
            .unwrap_or_else(|e| panic!("{kind}: {e}"));
        assert!(!compiled.poolless, "{kind}");
        cache.add(&key, &compiled);

        // A FULL POOL: its four slots are in use, and it has no fifth
        let held: Vec<_> = (0..4)
            .map(|_| {
                pooled
                    .instantiate(
                        &compiled.module,
                        Double::default(),
                        InstanceLimits::of(&options),
                    )
                    .unwrap_or_else(|e| panic!("{kind}: {e}"))
            })
            .collect();
        let full = pooled
            .instantiate(
                &compiled.module,
                Double::default(),
                InstanceLimits::of(&options),
            )
            .err()
            .expect("a fifth instance from a pool of four");
        assert!(matches!(full, CallError::PoolFull(_)), "{kind}: {full:?}");
        assert_eq!(
            full.to_string(),
            "maximum concurrent limit of 4 for core instances reached",
            "{kind}"
        );
        // The cache has the fifth, and the code runs in it
        let mut fifth = cache
            .instantiate(
                &key,
                &compiled,
                Double::default,
                InstanceLimits::of(&options),
            )
            .unwrap_or_else(|e| panic!("{kind}: {e}"));
        fifth.set_fuel(1_000_000);
        fifth.init_without_start(1 << 16).unwrap();
        assert_eq!(
            fifth.call_dynamic("peek", &[Value::I32(0)]).unwrap(),
            [Value::I32(0x5a)],
            "{kind}"
        );
        drop(fifth);
        drop(held);

        // ANOTHER REASON: no heap for a module with an externref global.
        // (the module has the four functions of the plain one, so the
        // plain one's stack costs are its own)
        let holds = service("1", "(global $g externref (ref.null extern))");
        let costs = admit_with(&plain, &options, 0, Scope::Chain).unwrap().costs;
        let module = pooled
            .engine()
            .compile_metered(&holds, &costs, None)
            .unwrap_or_else(|e| panic!("{kind}: {e}"));
        let compiled = Compiled {
            module,
            poolless: false,
        };
        let key = key_of(&holds, &options);
        cache.add(&key, &compiled);
        let refused = cache
            .instantiate(
                &key,
                &compiled,
                Double::default,
                InstanceLimits::of(&options),
            )
            .err()
            .unwrap_or_else(|| panic!("{kind}: an instance was made, and not by the pool"));
        assert!(
            matches!(refused, CallError::Instantiation(_)),
            "{kind}: {refused:?}"
        );
        assert_eq!(
            refused.to_string(),
            "maximum concurrent limit of 0 for GC heaps reached",
            "{kind}"
        );
    }
}
