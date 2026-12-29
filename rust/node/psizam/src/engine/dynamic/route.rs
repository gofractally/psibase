//! Measurements for the route by `call`: what it costs to make a round's
//! program inside wasm, to compile it, and to check a share with it.
//! Reads the programs the scratch tool wrote (LB_MODS) and the generator
//! built for wasm (LB_GEN). Run with `--nocapture --test-threads=1`.
//! Not part of the hand-off: written for the review of it.

use super::*;
use crate::admission::{admit_with, Scope};
use crate::engine::Value;
use std::time::{Duration, Instant};

fn mods() -> String {
    std::env::var("LB_MODS").unwrap_or_else(|_| "/tmp/psi-mut/lb/mods".into())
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

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn int(values: Vec<Value>) -> usize {
    match values[..] {
        [Value::I32(n)] => n as u32 as usize,
        _ => panic!("expected one i32"),
    }
}

/// (a) The generator, built for wasm, run in the node's engine: admitted as
/// an ordinary module, compiled, and asked for a round's program.
#[test]
fn generating_a_round_inside_wasm() {
    let path = std::env::var("LB_GEN").expect("LB_GEN: the generator built for wasm");
    let wasm = std::fs::read(path).unwrap();
    let mut options = VmOptions::default();
    let began = Instant::now();
    let admitted = match admit_with(&wasm, &options, 1, Scope::Module) {
        Ok(admitted) => admitted,
        Err(e) => {
            println!("the generator, {} bytes: refused with the default limits: {e}", wasm.len());
            options = VmOptions::at_ceiling();
            admit_with(&wasm, &options, 1, Scope::Module).unwrap()
        }
    };
    println!("the generator: {} bytes, admitted in {:.2} ms", wasm.len(), ms(began.elapsed()));
    for metered in [true, false] {
        let engine = EngineOptions::unpooled(FloatProfile::Performance, false);
        let engine = if metered { engine.metered() } else { engine };
        let runtime = Runtime::<()>::new(engine, &[]).unwrap();
        let began = Instant::now();
        let module = runtime.engine().compile_metered(&wasm, &admitted.costs, None).unwrap();
        let compile = began.elapsed();
        let (mut least, mut most, mut total) = (Duration::MAX, Duration::ZERO, Duration::ZERO);
        let (mut least_fuel, mut most_fuel) = (u64::MAX, 0u64);
        let mut same = 0;
        let seeds = [0u32, 1, 15, 29, 314, 500, 700, 900, 1000, 1023];
        for seed in seeds {
            let bytes = std::fs::read(format!("{}/seed-{seed:04}.bin", mods())).unwrap();
            let native = std::fs::read(format!("{}/browser-{seed:04}.wasm", mods())).unwrap();
            // A new instance each time, as a call in a new transaction is.
            let mut instance = runtime
                .instantiate(&module, (), InstanceLimits::of(&options))
                .unwrap();
            instance.init_without_start(options.max_stack_bytes).unwrap();
            let at = int(instance.call_dynamic("seed_ptr", &[]).unwrap());
            instance.memory_mut()[at..at + 32].copy_from_slice(&bytes);
            instance.set_fuel(1 << 40);
            let began = Instant::now();
            let length = int(instance.call_dynamic("generate", &[]).unwrap());
            let wall = began.elapsed();
            if let Some(left) = instance.fuel() {
                let used = (1u64 << 40) - left;
                least_fuel = least_fuel.min(used);
                most_fuel = most_fuel.max(used);
            }
            let at = int(instance.call_dynamic("module_ptr", &[]).unwrap());
            if instance.memory()[at..at + length] == native[..] {
                same += 1;
            }
            least = least.min(wall);
            most = most.max(wall);
            total += wall;
        }
        println!(
            "{}: compiled in {:.1} ms ({} KiB of image); a round's program made in {:.2} to {:.2} ms, mean {:.2}; {}; {same} of {} the same bytes as made natively",
            if metered { "counting fuel" } else { "as a service runs" },
            ms(compile),
            module.image_bytes() >> 10,
            ms(least),
            ms(most),
            ms(total) / seeds.len() as f64,
            if metered { format!("fuel {least_fuel} to {most_fuel}") } else { "no fuel counted".into() },
            seeds.len()
        );
    }
}

/// (b) and (d): every round program of the sample through admission and
/// the compiler, in the form a proof would carry and in the service form.
#[test]
fn compiling_round_programs() {
    let options = VmOptions::default();
    let plain = Runtime::<()>::new(EngineOptions::unpooled(FloatProfile::Performance, false), &[]).unwrap();
    let metered = runtime(FloatProfile::Performance).unwrap();
    // Engines and the compiler's threads exist before anything is timed.
    let warm = std::fs::read(format!("{}/batch-0000.wasm", mods())).unwrap();
    let costs = crate::admission::admit_restricted(&warm, &options, 1, IMPORTS).unwrap().costs;
    metered.engine().compile_metered(&warm, &costs, None).unwrap();
    plain.engine().compile_metered(&warm, &costs, None).unwrap();
    for form in ["batch", "service"] {
        let mut sizes = (usize::MAX, 0usize);
        let mut images = (usize::MAX, 0usize);
        let (mut admit, mut admit_most) = (Duration::ZERO, Duration::ZERO);
        let (mut wall, mut cpu) = (Duration::ZERO, 0f64);
        let mut slowest = (Duration::ZERO, 0u32, 0usize);
        let mut fastest = Duration::MAX;
        let mut refused = Vec::new();
        let mut count = 0u32;
        for seed in 0..4096u32 {
            let Ok(wasm) = std::fs::read(format!("{}/{form}-{seed:04}.wasm", mods())) else {
                break;
            };
            let began = Instant::now();
            let admitted = if form == "batch" {
                crate::admission::admit_restricted(&wasm, &options, 1, IMPORTS)
            } else {
                admit_with(&wasm, &options, 1, Scope::Chain)
            };
            let took = began.elapsed();
            let admitted = match admitted {
                Ok(admitted) => admitted,
                Err(e) => {
                    refused.push((seed, e.to_string()));
                    continue;
                }
            };
            admit += took;
            admit_most = admit_most.max(took);
            let engine = if form == "batch" { metered.engine() } else { plain.engine() };
            let before = cpu_seconds();
            let began = Instant::now();
            let module = engine.compile_metered(&wasm, &admitted.costs, None).unwrap();
            let took = began.elapsed();
            cpu += cpu_seconds() - before;
            wall += took;
            fastest = fastest.min(took);
            if took > slowest.0 {
                slowest = (took, seed, wasm.len());
            }
            sizes = (sizes.0.min(wasm.len()), sizes.1.max(wasm.len()));
            let image = module.image_bytes();
            images = (images.0.min(image), images.1.max(image));
            count += 1;
        }
        println!(
            "{form}: {count} programs of {} to {} bytes; admission mean {:.2} ms, most {:.2}; compile {:.1} to {:.1} ms, mean {:.1} (slowest: seed {}, {} bytes); processor time mean {:.1} ms; image {} to {} KiB; refused {}{}",
            sizes.0,
            sizes.1,
            ms(admit) / f64::from(count.max(1)),
            ms(admit_most),
            ms(fastest),
            ms(slowest.0),
            ms(wall) / f64::from(count.max(1)),
            slowest.1,
            slowest.2,
            cpu * 1e3 / f64::from(count.max(1)),
            images.0 >> 10,
            images.1 >> 10,
            refused.len(),
            refused.first().map_or(String::new(), |(seed, e)| format!(" (seed {seed}: {e})")),
        );
    }
}

/// (c) One share's check, and a batch's, by the program the hand-off's
/// service would pin; and the same answers under both float profiles.
#[test]
fn checking_shares() {
    let code = std::fs::read(format!("{}/batch-0001.wasm", mods())).unwrap();
    let seed = std::fs::read(format!("{}/seed-0001.bin", mods())).unwrap();
    // seed, difficulty 4, owner 1, sequence 7: the hand-off's own fixture.
    let mut ticket = seed.clone();
    ticket.push(4);
    ticket.extend_from_slice(&1u64.to_le_bytes());
    ticket.extend_from_slice(&7u64.to_le_bytes());
    let options = VmOptions::default();
    let run = |version: u8, nonces: &[u64], fuel: u64| {
        let mut input = ticket.clone();
        for nonce in nonces {
            input.extend_from_slice(&nonce.to_le_bytes());
        }
        execute(&code, &input, &options, version, options.max_stack_bytes, fuel, |_| {})
    };
    let began = Instant::now();
    let first = run(1, &[0], 4_000_000);
    println!(
        "the first call, with admission and the compile: {:.1} ms ({} bytes of program)",
        ms(began.elapsed()),
        code.len()
    );
    drop(first);

    let mut winners = Vec::new();
    let mut outputs = Vec::new();
    let mut refusal = String::new();
    let mut tried = 0u64;
    let began = Instant::now();
    while winners.len() < 100 && tried < 40_000 {
        match run(1, &[tried], 4_000_000) {
            Ok(output) => {
                winners.push(tried);
                outputs.push(output);
            }
            Err(e) if refusal.is_empty() => refusal = format!("{e:?}").chars().take(70).collect(),
            Err(_) => {}
        }
        tried += 1;
    }
    let each = began.elapsed() / tried as u32;
    println!(
        "{} winners in {tried} nonces; one nonce checked in {:.3} ms on average; a loser ends as {refusal}",
        winners.len(),
        ms(each)
    );
    assert_eq!(winners.len(), 100);

    // The other float profile: the same winners and the same bytes out.
    let began = Instant::now();
    let mut differ = 0;
    for nonce in 0..tried {
        let strict = run(0, &[nonce], 4_000_000).ok();
        let at = winners.iter().position(|w| *w == nonce);
        if strict.as_ref() != at.map(|i| &outputs[i]) {
            differ += 1;
        }
    }
    println!(
        "strict floats against the performance profile over the same {tried} nonces: {differ} differ ({:.3} ms a nonce)",
        ms(began.elapsed()) / tried as f64
    );

    let mut one = (Duration::MAX, Duration::ZERO);
    for round in 0..3 {
        for nonce in &winners {
            let began = Instant::now();
            run(1, &[*nonce], 4_000_000).unwrap();
            let took = began.elapsed();
            if round > 0 {
                one = (one.0.min(took), one.1 + took);
            }
        }
    }
    println!(
        "one winning share, warm: least {:.3} ms, mean {:.3} ms",
        ms(one.0),
        ms(one.1) / 200.0
    );
    for size in [1usize, 10, 100] {
        let mut best = Duration::MAX;
        let mut total = Duration::ZERO;
        for _ in 0..10 {
            let began = Instant::now();
            let output = run(1, &winners[..size], 4_000_000 * size as u64).unwrap();
            let took = began.elapsed();
            assert_eq!(output.len(), outputs[0].len());
            best = best.min(took);
            total += took;
        }
        println!(
            "a batch of {size}: least {:.2} ms, mean {:.2} ms",
            ms(best),
            ms(total) / 10.0
        );
    }

    // What the two whole-page hashes of a share cost in this build.
    let page = vec![7u8; 65_536];
    let began = Instant::now();
    for _ in 0..200 {
        std::hint::black_box(Sha256::digest(std::hint::black_box(&page)));
    }
    println!("SHA-256 of one 64 KiB page in this build: {:.1} us", ms(began.elapsed()) * 1e3 / 200.0);
}

/// SHA-256 of one 64 KiB page done in wasm (the generator's own helper,
/// RustCrypto compiled for wasm), as the round's program would have to do
/// it if it may import no hashing from the node.
#[test]
fn hashing_a_page_in_wasm() {
    let path = std::env::var("LB_GEN").expect("LB_GEN: the generator built for wasm");
    let wasm = std::fs::read(path).unwrap();
    let options = VmOptions::default();
    let admitted = admit_with(&wasm, &options, 1, Scope::Module).unwrap();
    for metered in [false, true] {
        let engine = EngineOptions::unpooled(FloatProfile::Performance, false);
        let engine = if metered { engine.metered() } else { engine };
        let runtime = Runtime::<()>::new(engine, &[]).unwrap();
        let module = runtime.engine().compile_metered(&wasm, &admitted.costs, None).unwrap();
        let mut instance = runtime
            .instantiate(&module, (), InstanceLimits::of(&options))
            .unwrap();
        instance.init_without_start(options.max_stack_bytes).unwrap();
        let at = int(instance.call_dynamic("checkpoint_ptr", &[]).unwrap());
        let page: Vec<u8> = (0..65_536u32).map(|i| (i * 31 + 7) as u8).collect();
        let expected: [u8; 32] = Sha256::digest(&page).into();
        let mut best = Duration::MAX;
        let mut total = Duration::ZERO;
        let mut fuel = 0;
        for _ in 0..50 {
            instance.memory_mut()[at..at + 65_536].copy_from_slice(&page);
            instance.set_fuel(1 << 40);
            let began = Instant::now();
            instance.call_dynamic("checkpoint_hash", &[]).unwrap();
            let took = began.elapsed();
            fuel = instance.fuel().map_or(0, |left| (1u64 << 40) - left);
            assert_eq!(instance.memory()[at..at + 32], expected);
            best = best.min(took);
            total += took;
        }
        println!(
            "SHA-256 of a 64 KiB page in wasm, {}: least {:.0} us, mean {:.0} us{}",
            if metered { "counting fuel" } else { "as a service runs" },
            ms(best) * 1e3,
            ms(total) * 1e3 / 50.0,
            if metered { format!(", {fuel} fuel") } else { String::new() }
        );
    }
}

/// Whether `root` is the square root of `x` rounded to nearest, shown with
/// whole numbers only: `mantissa * 2^(exponent - bits)` is the candidate,
/// and `x` must lie strictly between the squares of the two half-way
/// points beside it (or be its exact square).
fn rounded_root(x: u32, mantissa: u128, exponent: u32, bits: u32) -> bool {
    // root = mantissa / 2^(bits - exponent); compare (2m -+ 1)^2 with 4 x 2^(2 (bits - exponent)).
    let scaled = u128::from(x) << (2 * (bits - exponent) + 2);
    let low = (2 * mantissa - 1) * (2 * mantissa - 1);
    let high = (2 * mantissa + 1) * (2 * mantissa + 1);
    4 * mantissa * mantissa == scaled || (low < scaled && scaled < high)
}

/// The only floating point the round's program has is the square root of a
/// whole number from 0 to 65,535, as f32 and as f64, taken into the state
/// as bits. All 131,072 cases: the engine's answers under both float
/// profiles, against answers proven rounded-to-nearest with whole numbers.
#[test]
fn every_square_root_the_program_can_take() {
    let mut expected = 0u64;
    for x in 0..65_536u32 {
        let wide = f64::from(x).sqrt().to_bits();
        let narrow = (x as f32).sqrt().to_bits();
        if x == 0 {
            assert_eq!((wide, narrow), (0, 0));
        } else {
            let exponent = ((wide >> 52) & 0x7ff) as u32 - 1023;
            let mantissa = u128::from(wide & ((1 << 52) - 1)) | 1 << 52;
            assert!(rounded_root(x, mantissa, exponent, 52), "f64 {x}");
            let exponent = ((narrow >> 23) & 0xff) - 127;
            let mantissa = u128::from(narrow & ((1 << 23) - 1)) | 1 << 23;
            assert!(rounded_root(x, mantissa, exponent, 23), "f32 {x}");
        }
        expected = (expected.wrapping_mul(0x100_0000_01b3)) ^ wide;
        expected = (expected.wrapping_mul(0x100_0000_01b3)) ^ u64::from(narrow);
    }
    let wasm = wat::parse_str(
        r#"(module (memory (export "memory") 1)
            (func (export "roots") (param $unused i32) (result i64) (local $x i32) (local $acc i64)
              (loop $next
                (local.set $acc (i64.xor (i64.mul (local.get $acc) (i64.const 0x100000001b3))
                  (i64.reinterpret_f64 (f64.sqrt (f64.convert_i32_u (local.get $x))))))
                (local.set $acc (i64.xor (i64.mul (local.get $acc) (i64.const 0x100000001b3))
                  (i64.extend_i32_u (i32.reinterpret_f32 (f32.sqrt (f32.convert_i32_u (local.get $x)))))))
                (local.set $x (i32.add (local.get $x) (i32.const 1)))
                (br_if $next (i32.lt_u (local.get $x) (i32.const 65536))))
              (local.get $acc)))"#,
    )
    .unwrap();
    let options = VmOptions::default();
    for (name, profile, version) in [
        ("strict", FloatProfile::Strict, 0u8),
        ("performance", FloatProfile::Performance, 1),
    ] {
        let admitted = admit_with(&wasm, &options, version, Scope::Module).unwrap();
        let runtime = Runtime::<()>::new(EngineOptions::unpooled(profile, false), &[]).unwrap();
        let module = runtime.engine().compile_metered(&wasm, &admitted.costs, None).unwrap();
        let mut instance = runtime.instantiate(&module, (), InstanceLimits::of(&options)).unwrap();
        instance.init_without_start(options.max_stack_bytes).unwrap();
        let got = match instance.call_dynamic("roots", &[Value::I32(0)]).unwrap()[..] {
            [Value::I64(n)] => n as u64,
            _ => panic!("expected one i64"),
        };
        println!("{name}: all 131,072 square roots fold to {got:016x}; proven rounded to nearest: {expected:016x}");
        assert_eq!(got, expected);
    }
}
