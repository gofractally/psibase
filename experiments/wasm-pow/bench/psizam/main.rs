//! Run via ../verify-batches.mjs. Measure the native verifyWasm computation
//! directly, with a fresh child for the complete batch on every invocation.
use psizam::engine::{
    dynamic, CallError, FloatProfile, Scope, TrapKind, VmOptions, WASMTIME_REVISION,
};
use std::{collections::BTreeSet, fs, time::Instant};

const FUEL_PER_SHARE: u64 = 4_000_000;
// See the derivation in bench/README.md. Keep the conservative bound
// separate from the actual fuel passed by the application.
const UPPER_BOUND: u64 = 8_192 * 117 + 96 * 63 * 200 + 1_315_280 + 50_000;
const TICKET: usize = 49;
const RESULT: usize = 94;

// Find headroom without giving the guest access to fuel counters. Check that
// every successful call still returns the full independently computed result.
fn minimum_fuel(
    run: impl Fn(u64) -> Result<Vec<u8>, CallError>,
    expected: &[u8],
    mut pass: u64,
) -> u64 {
    assert_eq!(run(pass).unwrap(), expected);
    let mut fail = 0;
    while pass - fail > 1 {
        let fuel = (fail + pass) / 2;
        match run(fuel) {
            Ok(result) => {
                assert_eq!(result, expected);
                pass = fuel;
            }
            Err(err) => {
                assert!(err.to_string().contains("fuel"), "{err}");
                fail = fuel;
            }
        }
    }
    pass
}

fn cpu_ms() -> f64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: t is writable for the duration of clock_gettime.
    let result = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    assert_eq!(result, 0, "cannot read thread CPU clock");
    t.tv_sec as f64 * 1000.0 + t.tv_nsec as f64 / 1e6
}

fn main() {
    let mut args = std::env::args()
        .skip(1)
        .map(|s| s.parse::<usize>().unwrap());
    let samples = args.next().expect("run via verify-batches.mjs");
    assert!((1..=100).contains(&samples));
    let input = fs::read("batch.bin").unwrap();
    let singles = fs::read("singles.bin").unwrap();
    assert_eq!(input.len(), TICKET + 8 * 100);
    assert_eq!(singles.len(), 100 * RESULT);
    let mut batches: Vec<_> = args
        .map(|n| {
            let expected = fs::read(format!("{n}.out")).unwrap();
            assert_eq!(expected.len(), RESULT);
            (n, expected, Vec::new())
        })
        .collect();

    let options = VmOptions::default();
    let version = std::env::var("PSIBASE_VM_VERSION")
        .map_or(1, |s| s.parse().expect("expected VM version 0 or 1"));
    FloatProfile::of_vm_version(version).expect("expected VM version 0 or 1");
    let code = pow::generate_batch(&[1; 32]);
    println!(
        "Psizam Wasmtime {WASMTIME_REVISION}, VM {version}, {} program bytes, {FUEL_PER_SHARE} fuel/share",
        code.len()
    );
    let run = |program: &[u8], bytes: &[u8], fuel| {
        dynamic::execute(
            program,
            bytes,
            &options,
            version,
            options.max_stack_bytes,
            fuel,
            |_| {},
        )
    };
    let time = |n: usize, expected: &[u8]| {
        let bytes = &input[..TICKET + 8 * n];
        let start = Instant::now();
        let t = cpu_ms();
        let result = run(&code, bytes, FUEL_PER_SHARE * n as u64).unwrap();
        let cpu = cpu_ms() - t;
        let wall = start.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(result, expected, "{n}-share output differs from V8");
        (cpu, wall)
    };

    // The first call includes engine creation, cache miss, admission, compilation,
    // instantiation and execution. Program generation and file I/O are excluded.
    let full = fs::read("100.out").unwrap();
    let (cpu, wall) = time(100, &full);
    println!("Cold 100 shares: {cpu:.3} ms thread CPU, {wall:.3} ms wall");

    // Each prefix checks the sum and best proof. Also verify every single
    // digest and individual score, including those hidden by the final sum.
    let mut single = input[..TICKET].to_vec();
    for (nonce, expected) in input[TICKET..]
        .chunks_exact(8)
        .zip(singles.chunks_exact(RESULT))
    {
        single.truncate(TICKET);
        single.extend_from_slice(nonce);
        assert_eq!(run(&code, &single, FUEL_PER_SHARE).unwrap(), expected);
    }
    println!("All 100 individual results matched V8");
    for test in [
        "bad-seed",
        "truncated",
        "duplicate",
        "descending",
        "too-many",
        "empty",
        "bad-owner",
        "bad-difficulty",
        "missed-target",
        "bad-nonce",
    ] {
        let bytes = fs::read(test).unwrap();
        let err = run(&code, &bytes, dynamic::MAX_FUEL).unwrap_err();
        assert_eq!(
            err.trap_kind(),
            Some(TrapKind::Unreachable),
            "{test}: {err}"
        );
    }
    let err = run(&code, &single, 1).unwrap_err();
    assert!(err.to_string().contains("fuel"), "{err}");
    println!("Rejected 10 malformed or losing batches and insufficient fuel");

    let mut sizes = Vec::new();
    let mut largest = BTreeSet::new();
    for seed in (0..=255u8)
        .map(|n| {
            let mut seed = [0; 32];
            seed[0] = n;
            seed
        })
        .chain([[1; 32]])
    {
        let batch = pow::generate_batch(&seed);
        assert!(batch.len() <= dynamic::MAX_CODE);
        let admitted =
            psizam::admission::admit_with(&batch, &options, version, Scope::Chain).unwrap();
        // Besides the helpers, the program defines run, start and called.
        if admitted.costs.len() - 3 == 63 && seed != [1; 32] {
            largest.insert(seed[0]);
        }
        psizam::admission::admit_with(&pow::generate(&seed), &options, version, Scope::Module)
            .unwrap();
        sizes.push(batch.len());
    }
    println!(
        "Admitted {} batch/browser pairs, program sizes {} to {} bytes",
        sizes.len(),
        sizes.iter().min().unwrap(),
        sizes.iter().max().unwrap()
    );

    for pass in 0..samples + 2 {
        for (n, expected, times) in &mut batches {
            let timing = time(*n, expected);
            if pass >= 2 {
                times.push(timing);
            }
        }
        batches.reverse();
    }
    batches.sort_by_key(|b| b.0);
    println!("Warm cache, 2 warmups and {samples} samples per size, in ms");
    println!("Shares   CPU min    median      mean       max   Wall mean");
    for (n, _, mut times) in batches {
        times.sort_by(|a, b| a.0.total_cmp(&b.0));
        let median = (times[(samples - 1) / 2].0 + times[samples / 2].0) / 2.0;
        let mean = times.iter().map(|t| t.0).sum::<f64>() / samples as f64;
        let wall = times.iter().map(|t| t.1).sum::<f64>() / samples as f64;
        println!(
            "{n:6} {:9.3} {median:9.3} {mean:9.3} {:9.3} {wall:11.3}",
            times[0].0,
            times[samples - 1].0
        );
    }
    let pass = minimum_fuel(|fuel| run(&code, &input, fuel), &full, FUEL_PER_SHARE * 100);
    println!("Minimum passing fuel for these 100 shares: {pass}");
    assert!(pass <= UPPER_BOUND * 100);

    // Each record is the input and expected result of one single-share batch.
    const RECORD: usize = TICKET + 8 + RESULT;
    let sweep = fs::read("sweep.bin").unwrap();
    assert_eq!(sweep.len() % RECORD, 0);
    let mut counts = BTreeSet::new();
    let mut maximum = (0, 0);
    let mut checked_largest = BTreeSet::new();
    for record in sweep.chunks_exact(RECORD) {
        let (input, expected) = record.split_at(TICKET + 8);
        let program = pow::generate_batch(input[..32].try_into().unwrap());
        let admitted =
            psizam::admission::admit_with(&program, &options, version, Scope::Chain).unwrap();
        let helpers = admitted.costs.len() - 3;
        counts.insert(helpers);
        if helpers == 63 {
            checked_largest.insert(input[0]);
        }
        let threshold = minimum_fuel(|fuel| run(&program, input, fuel), expected, FUEL_PER_SHARE);
        maximum = maximum.max((threshold, input[0]));
    }
    assert!(counts.iter().copied().eq(33..=63));
    assert_eq!(checked_largest, largest);
    assert!(
        maximum.0 <= UPPER_BOUND,
        "revisit the bound in bench/README.md"
    );
    println!(
        "Checked {} winners (33–63 helpers, {} with 63). Highest minimum fuel {} at seed {:02x} followed by zeros",
        sweep.len() / RECORD, largest.len(), maximum.0, maximum.1
    );
}
