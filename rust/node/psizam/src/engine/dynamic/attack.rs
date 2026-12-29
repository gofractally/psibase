//! Audit probes: what a hostile caller of `verifyWasm` can make a node do.
//! Each prints what it measured; run with `--nocapture --test-threads=1`.
//! Not part of the hand-off: written for the review of it.

use super::*;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn leb(mut n: u32, out: &mut Vec<u8>) {
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn section(id: u8, body: &[u8], out: &mut Vec<u8>) {
    out.push(id);
    leb(body.len() as u32, out);
    out.extend_from_slice(body);
}

/// A module of the shape `verifyWasm` asks for (memory, `start`, `called`)
/// with `fillers` more functions of type `() -> ()`, each with `body`
/// (locals declarations, instructions and the final `end`).
fn filled(fillers: usize, body: &[u8], called: &[u8], table: Option<u32>) -> Vec<u8> {
    let mut wasm = b"\0asm\x01\0\0\0".to_vec();
    section(1, &[3, 0x60, 0, 0, 0x60, 1, 0x7e, 0, 0x60, 2, 0x7e, 0x7e, 0], &mut wasm);
    let mut functions = Vec::new();
    leb(fillers as u32 + 2, &mut functions);
    functions.extend_from_slice(&[1, 2]);
    functions.resize(functions.len() + fillers, 0);
    section(3, &functions, &mut wasm);
    if let Some(elements) = table {
        let mut t = vec![1, 0x70, 0];
        leb(elements, &mut t);
        section(4, &t, &mut wasm);
    }
    section(5, &[1, 0, 1], &mut wasm);
    let mut exports = vec![2];
    for (name, index) in [("start", 0u8), ("called", 1)] {
        exports.push(name.len() as u8);
        exports.extend_from_slice(name.as_bytes());
        exports.extend_from_slice(&[0, index]);
    }
    section(7, &exports, &mut wasm);
    let mut code = Vec::new();
    leb(fillers as u32 + 2, &mut code);
    code.extend_from_slice(&[2, 0, 0x0b]);
    leb(called.len() as u32, &mut code);
    code.extend_from_slice(called);
    let mut one = Vec::new();
    leb(body.len() as u32, &mut one);
    one.extend_from_slice(body);
    for _ in 0..fillers {
        code.extend_from_slice(&one);
    }
    section(10, &code, &mut wasm);
    wasm
}

/// As many fillers of `body` as fit in the 65,536 bytes a caller may send.
fn packed(body: &[u8], table: Option<u32>) -> (usize, Vec<u8>) {
    let each = body.len() + 2 + usize::from(body.len() >= 127);
    let mut fillers = MAX_CODE / each;
    loop {
        let wasm = filled(fillers, body, &[0, 0x0b], table);
        if wasm.len() <= MAX_CODE {
            return (fillers, wasm);
        }
        fillers -= 1 + (wasm.len() - MAX_CODE) / each;
    }
}

/// One function body: `locals`, then `unit` as often as fits in `bytes`.
fn long_body(locals: &[u8], unit: &[u8], bytes: usize) -> Vec<u8> {
    let mut body = locals.to_vec();
    while body.len() + unit.len() + 1 <= bytes {
        body.extend_from_slice(unit);
    }
    body.push(0x0b);
    body
}

fn cpu_seconds() -> f64 {
    // SAFETY: getrusage fills the struct it is given.
    let usage = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut usage);
        usage
    };
    let seconds = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    seconds(usage.ru_utime) + seconds(usage.ru_stime)
}

fn peak_rss_mib() -> f64 {
    // SAFETY: as above.
    let usage = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut usage);
        usage
    };
    // Bytes on macOS, kilobytes on Linux.
    let unit = if cfg!(target_os = "macos") { 1.0 } else { 1024.0 };
    usage.ru_maxrss as f64 * unit / (1 << 20) as f64
}

fn hostile_modules() -> Vec<(&'static str, Vec<u8>)> {
    let mut all = Vec::new();
    let (n, wasm) = packed(&[0, 0x0b], None);
    println!("many-functions: {n} empty functions");
    all.push(("many-functions", wasm));

    // One group of 2,048 locals (the default limit) in each function.
    for (name, ty) in [("wide-locals-i64", 0x7eu8), ("wide-locals-v128", 0x7b)] {
        let (n, wasm) = packed(&[1, 0x80, 0x10, ty, 0x0b], None);
        println!("{name}: {n} functions of 2,048 locals");
        all.push((name, wasm));
    }

    // One function as long as the request allows, of one costly operator.
    let i64_local = [1u8, 1, 0x7e];
    let f64_local = [1u8, 1, 0x7c];
    let room = MAX_CODE - 200;
    for (name, locals, unit, table) in [
        // local.get 0; i64.const 3; i64.div_u; local.set 0
        ("long-div", &i64_local[..], &[0x20u8, 0, 0x42, 3, 0x80, 0x21, 0][..], None),
        // local.get 2; i64.trunc_f64_s; drop
        ("long-trunc", &f64_local[..], &[0x20, 2, 0xb0, 0x1a][..], None),
        // local.get 0; i64.eqz; if; end
        ("long-if", &[0u8][..], &[0x20, 0, 0x50, 0x04, 0x40, 0x0b][..], None),
        // i64.const 0; call 0
        ("long-call", &[0u8][..], &[0x42, 0, 0x10, 0][..], None),
        // i32.const 0; table.get 0; drop
        ("long-table-get", &[0u8][..], &[0x41, 0, 0x25, 0, 0x1a][..], Some(1)),
        // i32.const 0; memory.grow; drop
        ("long-memory-grow", &[0u8][..], &[0x41, 0, 0x40, 0, 0x1a][..], None),
        // i32.const 0; i64.const 0 x2; i64.atomic.rmw.cmpxchg; drop
        ("long-cmpxchg", &[0u8][..], &[0x41, 0, 0x42, 0, 0x42, 0, 0xfe, 0x49, 3, 0, 0x1a][..], None),
        // i32.const 0; call_indirect (type 0) (table 0)
        ("long-call-indirect", &[0u8][..], &[0x41, 0, 0x11, 0, 0][..], Some(1)),
        // i32.const 0 x3; memory.fill
        ("long-memory-fill", &[0u8][..], &[0x41, 0, 0x41, 0, 0x41, 0, 0xfc, 0x0b, 0][..], None),
        // i32.const 0; i32.load; drop
        ("long-load", &[0u8][..], &[0x41, 0, 0x28, 2, 0, 0x1a][..], None),
    ] {
        let body = long_body(locals, unit, room);
        let wasm = filled(0, &[0, 0x0b], &body_as_called(&body), table);
        all.push((name, wasm));
    }
    // The same call through the table at a half and a quarter of the size:
    // how the time grows with the length of one function.
    for (name, part) in [("call-indirect, 1/2", 2), ("call-indirect, 1/4", 4)] {
        let body = long_body(&[0], &[0x41, 0, 0x11, 0, 0], room / part);
        all.push((name, filled(0, &[0, 0x0b], &body, Some(1))));
    }

    // Many small functions each with something to compile: a call through
    // the table and a division.
    let (n, wasm) = packed(&[0, 0x41, 0, 0x11, 0, 0, 0x0b], Some(1));
    println!("many-call-indirect: {n} functions");
    all.push(("many-call-indirect", wasm));

    // Branch tables: blocks of 4,096 targets over 120 enclosing blocks.
    let mut body = vec![0u8];
    for _ in 0..120 {
        body.extend_from_slice(&[0x02, 0x40]);
    }
    let mut unit = vec![0x02, 0x40, 0x41, 0, 0x0e];
    leb(4095, &mut unit);
    for i in 0..4096u32 {
        unit.push((i % 120) as u8);
    }
    unit.push(0x0b);
    let mut tables = 0;
    while body.len() + unit.len() + 121 <= room {
        body.extend_from_slice(&unit);
        tables += 1;
    }
    body.extend(std::iter::repeat(0x0b).take(121));
    println!("br-table: {tables} tables of 4,096 targets");
    all.push(("br-table", filled(0, &[0, 0x0b], &body_as_called(&body), None)));

    // Every local written inside a loop that many branches enter: what
    // max_branch_local_pairs bounds (edges x locals written).
    let mut one = vec![1u8, 120, 0x7e, 0x03, 0x40];
    for local in 0..120u8 {
        one.extend_from_slice(&[0x42, 0, 0x21, local]);
    }
    one.extend_from_slice(&[0x41, 0, 0x0e]);
    leb(4000, &mut one);
    one.extend(std::iter::repeat(0).take(4001));
    one.extend_from_slice(&[0x0b, 0x0b]);
    let (n, wasm) = packed(&one, None);
    println!("loop-phis: {n} functions of 4,001 edges x 120 locals");
    all.push(("loop-phis", wasm));
    all
}

/// A filler-style body (no parameters used) as the body of `called`.
fn body_as_called(body: &[u8]) -> Vec<u8> {
    body.to_vec()
}

/// Point 2: the compile as the attack. Time, processor time and compiled
/// size of the costliest 64 KiB modules found, admitted with the default
/// limits. The compile is outside every budget of the call.
#[test]
fn compile_cost_of_hostile_modules() {
    let options = VmOptions::default();
    let runtime = runtime(FloatProfile::Performance).unwrap();
    // The engine and the thread pool exist before anything is timed.
    let warm = filled(0, &[0, 0x0b], &[0, 0x0b], None);
    let admitted = crate::admission::admit_restricted(&warm, &options, 1, IMPORTS).unwrap();
    runtime.engine().compile_metered(&warm, &admitted.costs, None).unwrap();
    println!(
        "{:<22} {:>7} {:>10} {:>10} {:>10} {:>10}",
        "module", "bytes", "admit ms", "wall ms", "cpu ms", "image KiB"
    );
    for (name, wasm) in hostile_modules() {
        assert!(wasm.len() <= MAX_CODE, "{name}: {}", wasm.len());
        let began = Instant::now();
        let admitted = match crate::admission::admit_restricted(&wasm, &options, 1, IMPORTS) {
            Ok(admitted) => admitted,
            Err(e) => {
                println!("{name:<22} {:>7} refused at admission: {e}", wasm.len());
                continue;
            }
        };
        let admit = began.elapsed();
        let mut best: Option<(Duration, f64, usize)> = None;
        for _ in 0..3 {
            let cpu = cpu_seconds();
            let began = Instant::now();
            match runtime.engine().compile_metered(&wasm, &admitted.costs, None) {
                Ok(module) => {
                    let wall = began.elapsed();
                    let cpu = cpu_seconds() - cpu;
                    if best.map_or(true, |b| wall < b.0) {
                        best = Some((wall, cpu, module.image_bytes()));
                    }
                }
                Err(e) => {
                    println!("{name:<22} {:>7} refused by the compiler: {e}", wasm.len());
                    break;
                }
            }
        }
        if let Some((wall, cpu, image)) = best {
            println!(
                "{name:<22} {:>7} {:>10.2} {:>10.1} {:>10.1} {:>10}",
                wasm.len(),
                admit.as_secs_f64() * 1e3,
                wall.as_secs_f64() * 1e3,
                cpu * 1e3,
                image >> 10
            );
        }
    }
    println!("peak resident memory of the test process: {:.0} MiB", peak_rss_mib());
}

fn looping(top: &str, locals: &str, setup: &str, turn: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
        {top}
        (func (export "start") (param i64))
        (func (export "called") (param i64 i64) {locals}
          {setup}
          (loop $turn {turn} (br $turn)))
    )"#
    ))
    .unwrap()
}

fn repeat(unit: &str, times: usize) -> String {
    unit.repeat(times)
}

/// Point 1 and 2: what a unit of fuel can cost in time. Every program here
/// is a loop that never ends; it is given a fixed fuel and runs until that
/// is used. The slowest sets what MAX_FUEL means in seconds.
#[test]
fn time_bought_by_a_unit_of_fuel() {
    const MEMORY: &str = "(memory 16)";
    let table = "(memory 16) (table 8192 funcref)";
    let data = format!("(memory 16) (data $d \"{}\")", "\\00".repeat(32768));
    let elem = format!(
        "(memory 16) (table 8192 funcref) (func $f) (elem $e func {})",
        "$f ".repeat(8000)
    );
    let chase_setup = r#"
        ;; word i holds 4 * ((5 i + 1) mod 2^18): one cycle through 1 MiB
        (loop $fill
          (i32.store (i32.shl (local.get 2) (i32.const 2))
            (i32.shl (i32.and (i32.add (i32.mul (local.get 2) (i32.const 5)) (i32.const 1)) (i32.const 0x3ffff)) (i32.const 2)))
          (local.set 2 (i32.add (local.get 2) (i32.const 1)))
          (br_if $fill (i32.lt_u (local.get 2) (i32.const 0x40000))))
        (local.set 2 (i32.const 0))"#;
    let cases: Vec<(&str, Vec<u8>, u64)> = vec![
        ("empty loop", looping(MEMORY, "", "", ""), 20_000_000),
        (
            "i64.div_u chain",
            looping(
                MEMORY,
                "(local i64 i64)",
                // A divisor the compiler cannot know: 1 from the arguments.
                "(local.set 2 (i64.const -1)) (local.set 3 (i64.add (local.get 0) (i64.const 1)))",
                &format!("(local.get 2) {} (local.set 2)", repeat("(local.get 3) (i64.div_u)", 500)),
            ),
            20_000_000,
        ),
        (
            "i64.rem_s chain",
            looping(
                MEMORY,
                "(local i64 i64)",
                "(local.set 2 (i64.const -1)) (local.set 3 (i64.const 0x7fffffffffffffff))",
                &format!("(local.get 2) {} (local.set 2)", repeat("(local.get 3) (i64.rem_s)", 500)),
            ),
            20_000_000,
        ),
        (
            "f64.sqrt chain",
            looping(
                MEMORY,
                "(local f64)",
                "(local.set 2 (f64.const 1e300))",
                &format!("(local.get 2) {} (local.set 2)", repeat("(f64.sqrt)", 1000)),
            ),
            20_000_000,
        ),
        (
            "f64.div chain",
            looping(
                MEMORY,
                "(local f64 f64)",
                "(local.set 2 (f64.const 1e300)) (local.set 3 (f64.const 1.0000001))",
                &format!("(local.get 2) {} (local.set 2)", repeat("(local.get 3) (f64.div)", 500)),
            ),
            20_000_000,
        ),
        (
            "f64.nearest chain",
            looping(
                MEMORY,
                "(local f64)",
                "(local.set 2 (f64.const 1.5))",
                &format!("(local.get 2) {} (local.set 2)", repeat("(f64.nearest)", 1000)),
            ),
            20_000_000,
        ),
        (
            "f64x2.sqrt chain",
            looping(
                MEMORY,
                "(local v128)",
                "(local.set 2 (v128.const f64x2 1e300 1e300))",
                &format!("(local.get 2) {} (local.set 2)", repeat("(f64x2.sqrt)", 1000)),
            ),
            20_000_000,
        ),
        (
            "load chain over 1 MiB",
            looping(
                MEMORY,
                "(local i32)",
                chase_setup,
                &format!("(local.get 2) {} (local.set 2)", repeat("(i32.load)", 1000)),
            ),
            40_000_000,
        ),
        (
            "memory.grow refused",
            looping(MEMORY, "", "", &repeat("(drop (memory.grow (i32.const 1)))", 200)),
            4_000_000,
        ),
        (
            "memory.fill of nothing",
            looping(
                MEMORY,
                "",
                "",
                &repeat("(memory.fill (i32.const 0) (i32.const 0) (i32.const 0))", 200),
            ),
            4_000_000,
        ),
        (
            "memory.fill of 1 MiB",
            looping(
                MEMORY,
                "",
                "",
                "(memory.fill (i32.const 0) (i32.const 7) (i32.const 0x100000))",
            ),
            40_000_000,
        ),
        (
            "memory.copy of 512 KiB",
            looping(
                MEMORY,
                "",
                "",
                "(memory.copy (i32.const 0) (i32.const 0x80000) (i32.const 0x80000))",
            ),
            40_000_000,
        ),
        (
            "memory.init of 32 KiB",
            looping(
                &data,
                "",
                "",
                &repeat("(memory.init $d (i32.const 0) (i32.const 0) (i32.const 32768))", 50),
            ),
            400_000,
        ),
        (
            "table.fill of 8,192",
            looping(
                table,
                "",
                "",
                &repeat("(table.fill (i32.const 0) (ref.null func) (i32.const 8192))", 50),
            ),
            400_000,
        ),
        (
            "table.copy of 4,096",
            looping(
                table,
                "",
                "",
                &repeat("(table.copy (i32.const 4096) (i32.const 0) (i32.const 4096))", 50),
            ),
            400_000,
        ),
        (
            "table.init of 8,000",
            looping(
                &elem,
                "",
                "",
                &repeat("(table.init $e (i32.const 0) (i32.const 0) (i32.const 8000))", 50),
            ),
            400_000,
        ),
        (
            "table.grow refused",
            looping(
                table,
                "",
                "",
                &repeat("(drop (table.grow (ref.null func) (i32.const 1)))", 200),
            ),
            4_000_000,
        ),
        (
            "table.get",
            looping(table, "", "", &repeat("(drop (table.get (i32.const 5)))", 500)),
            4_000_000,
        ),
        (
            "ref.func",
            looping(
                "(memory 16) (func $f) (elem declare func $f)",
                "",
                "",
                &repeat("(drop (ref.func $f))", 500),
            ),
            4_000_000,
        ),
        (
            "call_indirect",
            looping(
                "(memory 16) (table 8 funcref) (type $t (func)) (func $f) (elem (i32.const 0) $f)",
                "",
                "",
                &repeat("(call_indirect (type $t) (i32.const 0))", 500),
            ),
            20_000_000,
        ),
        (
            "atomic notify",
            looping(
                MEMORY,
                "",
                "",
                &repeat("(drop (memory.atomic.notify (i32.const 0) (i32.const 1)))", 200),
            ),
            4_000_000,
        ),
        (
            "atomic rmw",
            looping(
                MEMORY,
                "",
                "",
                &repeat("(drop (i64.atomic.rmw.add (i32.const 0) (i64.const 1)))", 500),
            ),
            20_000_000,
        ),
        (
            "host: getResult of nothing",
            looping(
                "(import \"env\" \"getResult\" (func $get (param i32 i32 i32) (result i32))) (memory 16)",
                "",
                "",
                &repeat("(drop (call $get (i32.const 0) (i32.const 0) (i32.const 0)))", 100),
            ),
            20_000_000,
        ),
        (
            "host: sha256 of 64 KiB",
            looping(
                "(import \"env\" \"sha256\" (func $hash (param i32 i32 i32))) (memory 16)",
                "",
                "",
                "(call $hash (i32.const 0) (i32.const 65536) (i32.const 0))",
            ),
            40_000_000,
        ),
    ];
    println!(
        "{:<28} {:>11} {:>9} {:>9} {:>12}  ended with",
        "loop of", "fuel", "ms", "ns/fuel", "s at 400M"
    );
    let options = VmOptions::default();
    for (name, wasm, fuel) in cases {
        assert!(wasm.len() <= MAX_CODE, "{name}: {}", wasm.len());
        // Compiled and cached before the clock starts.
        let first = execute(&wasm, &[], &options, 1, options.max_stack_bytes, 1, |_| {});
        if let Err(CallError::Engine(e)) = &first {
            println!("{name:<28} refused: {e}");
            continue;
        }
        let mut best = Duration::MAX;
        let mut ended = String::new();
        for _ in 0..3 {
            let began = Instant::now();
            let result = execute(&wasm, &[], &options, 1, options.max_stack_bytes, fuel, |_| {});
            best = best.min(began.elapsed());
            ended = match result {
                Ok(_) => "a result".into(),
                Err(e) => format!("{e:?}").chars().take(48).collect(),
            };
        }
        let each = best.as_secs_f64() * 1e9 / fuel as f64;
        println!(
            "{name:<28} {fuel:>11} {:>9.1} {each:>9.2} {:>12.2}  {ended}",
            best.as_secs_f64() * 1e3,
            each * MAX_FUEL as f64 / 1e9
        );
    }
}

fn key(n: u8) -> CodeKey {
    CodeKey::new([n; 32], &VmOptions::default(), 1)
}

/// Point 3: a compile that panics never gives its place back. After two,
/// no program that is not already compiled can ever be verified.
#[test]
fn a_compile_that_panics_keeps_its_place() {
    let cache = Arc::new(Cache::default());
    for n in 1..=MAX_COMPILATIONS as u8 {
        let cache = cache.clone();
        let died = std::thread::spawn(move || {
            let _ = cache.obtain(key(n), || panic!("a fault in the compiler"));
        })
        .join();
        assert!(died.is_err());
    }
    let held = cache.entries.lock().unwrap().pending.len();
    let (sent, got) = mpsc::channel();
    let waiting = cache.clone();
    std::thread::spawn(move || {
        let _ = sent.send(waiting.obtain(key(9), || Err("it compiled".into())));
    });
    let answer = got.recv_timeout(Duration::from_secs(3));
    println!(
        "places held after {MAX_COMPILATIONS} panics: {held}; a third program after 3 s: {}",
        match &answer {
            Ok(_) => "was compiled",
            Err(_) => "still waiting",
        }
    );
    assert_eq!(held, MAX_COMPILATIONS);
    assert!(answer.is_err());
}

/// Point 3: how many requests of one sender empty the cache of everybody
/// else's programs.
#[test]
fn what_it_takes_to_evict_everyone() {
    let options = VmOptions::default();
    let runtime = runtime(FloatProfile::Performance).unwrap();
    let compile = |wasm: &[u8]| {
        let admitted = crate::admission::admit_restricted(wasm, &options, 1, IMPORTS).unwrap();
        runtime.engine().compile_metered(wasm, &admitted.costs, None).unwrap()
    };
    let honest = compile(&filled(0, &[0, 0x0b], &[0, 0x0b], None));
    for (name, wasm) in hostile_modules() {
        if !matches!(name, "many-functions" | "many-call-indirect" | "long-call-indirect") {
            continue;
        }
        let hostile = compile(&wasm);
        let mut entries = Entries::default();
        entries.insert(key(0), honest.clone(), CACHE_BYTES);
        let mut sent = 0u32;
        while entries.ready.iter().any(|(k, _)| *k == key(0)) {
            sent += 1;
            let digest: [u8; 32] = Sha256::digest(sent.to_le_bytes()).into();
            entries.insert(CodeKey::new(digest, &options, 1), hostile.clone(), CACHE_BYTES);
        }
        println!(
            "{name}: image {} KiB (the honest one {} bytes); {sent} requests evict it",
            hostile.image_bytes() >> 10,
            honest.image_bytes()
        );
    }
}

/// Point 4 and 6: a span of no bytes whose pointer is outside the memory,
/// and a destination that straddles its end.
#[test]
fn spans_at_and_past_the_end() {
    let imports = r#"
        (import "env" "getResult" (func $get (param i32 i32 i32) (result i32)))
        (import "env" "setRetval" (func $put (param i32 i32)))
        (import "env" "sha256" (func $hash (param i32 i32 i32)))
        (memory 1)"#;
    for (name, body) in [
        ("getResult(dest past the end, 0 bytes)", "(drop (call $get (i32.const 0x7ffffff0) (i32.const 0) (i32.const 0)))"),
        ("getResult(dest at the end, 0 bytes)", "(drop (call $get (i32.const 65536) (i32.const 0) (i32.const 0)))"),
        ("getResult(dest one past the end, 0 bytes)", "(drop (call $get (i32.const 65537) (i32.const 0) (i32.const 0)))"),
        ("getResult(dest straddles the end)", "(drop (call $get (i32.const 65535) (i32.const 2) (i32.const 0)))"),
        ("getResult(offset past the input)", "(drop (call $get (i32.const 0) (i32.const 8) (i32.const 0x7fffffff)))"),
        ("setRetval(past the end, 0 bytes)", "(call $put (i32.const 0x7ffffff0) (i32.const 0))"),
        ("setRetval(at the end, 0 bytes)", "(call $put (i32.const 65536) (i32.const 0))"),
        ("setRetval(4,097 bytes)", "(call $put (i32.const 0) (i32.const 4097))"),
        ("setRetval twice", "(call $put (i32.const 0) (i32.const 1)) (call $put (i32.const 0) (i32.const 1))"),
        ("sha256(past the end, 0 bytes)", "(call $hash (i32.const 0x7ffffff0) (i32.const 0) (i32.const 0))"),
        ("sha256(dest one byte short)", "(call $hash (i32.const 0) (i32.const 0) (i32.const 65505))"),
        ("sha256(dest fits exactly)", "(call $hash (i32.const 0) (i32.const 0) (i32.const 65504))"),
        ("sha256(negative length)", "(call $hash (i32.const 0) (i32.const -1) (i32.const 0))"),
    ] {
        let wasm = wat::parse_str(format!(
            r#"(module {imports}
                (func (export "start") (param i64))
                (func (export "called") (param i64 i64) {body}))"#
        ))
        .unwrap();
        let options = VmOptions::default();
        let result = execute(&wasm, b"ab", &options, 1, options.max_stack_bytes, 1_000_000, |_| {});
        println!(
            "{name:<44} {}",
            match result {
                Ok(out) => format!("ends, {} bytes out", out.len()),
                Err(e) => format!("{e:?}").chars().take(90).collect(),
            }
        );
    }
}

fn least_fuel(wasm: &[u8], options: &VmOptions, version: u8) -> u64 {
    let ends = |fuel| execute(wasm, &[], options, version, options.max_stack_bytes, fuel, |_| {}).is_ok();
    let (mut low, mut high) = (1u64, 10_000_000u64);
    assert!(ends(high));
    while low < high {
        let middle = (low + high) / 2;
        if ends(middle) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    low
}

/// Point 1: the fuel a program needs is a property of the program: the same
/// from a compile made for this call and from one found in the cache, for
/// both float profiles, and whichever fuel was tried first.
#[test]
fn fuel_is_the_same_fresh_and_cached() {
    let wasm = wat::parse_str(
        r#"(module
            (import "env" "setRetval" (func $put (param i32 i32)))
            (import "env" "sha256" (func $hash (param i32 i32 i32)))
            (memory 1)
            (func $leaf (param i32) (result i32) (i32.mul (local.get 0) (i32.const 31)))
            (func (export "start") (param i64))
            (func (export "called") (param i64 i64) (local i32 i32)
              (loop $next
                (local.set 3 (i32.add (call $leaf (local.get 3)) (local.get 2)))
                (memory.fill (i32.const 64) (local.get 3) (i32.const 100))
                (call $hash (i32.const 64) (i32.const 100) (i32.const 0))
                (local.set 2 (i32.add (local.get 2) (i32.const 1)))
                (br_if $next (i32.lt_u (local.get 2) (i32.const 1000))))
              (call $put (i32.const 0) (i32.const 32))))"#,
    )
    .unwrap();
    let options = VmOptions::default();
    let least = least_fuel(&wasm, &options, 1);
    // A different key for the same program: compiled again, never run.
    let mut other = options.clone();
    other.max_table_elements += 1;
    let fresh_at_least = execute(&wasm, &[], &other, 1, other.max_stack_bytes, least, |_| {}).is_ok();
    other.max_table_elements += 1;
    let fresh_below = execute(&wasm, &[], &other, 1, other.max_stack_bytes, least - 1, |_| {}).is_ok();
    let strict = least_fuel(&wasm, &options, 0);
    println!(
        "least fuel, cached: {least}; a fresh compile ends with it: {fresh_at_least}, with one less: {fresh_below}; strict floats: {strict}"
    );
    assert!(fresh_at_least && !fresh_below);
    assert_eq!(strict, least);
}

/// Point 5: recursion to the limit ends as a stack overflow of the meter,
/// for a narrow frame and for the widest one admission lets through.
#[test]
fn recursion_ends_at_the_meter() {
    let narrow = wat::parse_str(
        r#"(module (memory 1)
            (func $r (param i64) (result i64) (i64.add (call $r (local.get 0)) (i64.const 1)))
            (func (export "start") (param i64))
            (func (export "called") (param i64 i64) (drop (call $r (i64.const 0)))))"#,
    )
    .unwrap();
    // 2,047 v128 locals and one parameter: 32 KiB of frame for each call.
    let mut wide_body = vec![1u8];
    leb(2047, &mut wide_body);
    wide_body.extend_from_slice(&[0x7b, 0x10, 2, 0x0b]);
    let wide = filled(1, &wide_body, &[0, 0x10, 2, 0x0b], None);
    let options = VmOptions::default();
    for (name, wasm) in [("narrow frame", narrow), ("widest frame", wide)] {
        for stack in [options.max_stack_bytes, 16 << 20] {
            let mut options = options.clone();
            options.max_stack_bytes = stack;
            let began = Instant::now();
            let result = execute(&wasm, &[], &options, 1, stack, MAX_FUEL, |_| {});
            println!(
                "{name}, stack {stack}: {} in {:.1} ms",
                match result {
                    Ok(_) => "ends".to_string(),
                    Err(e) => format!("{e:?}").chars().take(60).collect(),
                },
                began.elapsed().as_secs_f64() * 1e3
            );
        }
    }
}
