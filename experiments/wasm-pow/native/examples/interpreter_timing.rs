//! Times trusted generated Wasm without a machine code JIT. Accepts paths to
//! the same module bytes used by the JavaScript crossover benchmark.

use psibase_wasm_pow_native::instantiate_workload;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::error::Error;
use std::path::Path;
use std::time::Instant;
use wasmi::{CompilationMode, Config, Engine, Module, Store, TypedFunc};

const COLD_SAMPLES: usize = 7;
const WARMUP_CALLS: i64 = 100;
const TIMED_CALLS: i64 = 256;

type BenchResult<T> = Result<T, Box<dyn Error>>;

struct Runner {
    store: Store<()>,
    run: TypedFunc<(i64, i32), i64>,
    output_hi: TypedFunc<(), i64>,
    gas_used: TypedFunc<(), i32>,
    completed: TypedFunc<(), i32>,
    limit: i32,
}

impl Runner {
    fn new(module: &Module, engine: &Engine) -> BenchResult<Self> {
        let mut store = Store::new(engine, ());
        let instance = instantiate_workload(&mut store, module)?;
        let limit = instance
            .get_typed_func::<(), i32>(&store, "gas_limit")?
            .call(&mut store, ())?;
        Ok(Self {
            run: instance.get_typed_func(&store, "run")?,
            output_hi: instance.get_typed_func(&store, "output_hi")?,
            gas_used: instance.get_typed_func(&store, "gas_used")?,
            completed: instance.get_typed_func(&store, "completed")?,
            store,
            limit,
        })
    }

    fn invoke(&mut self, nonce: i64) -> BenchResult<i64> {
        Ok(self.run.call(&mut self.store, (nonce, self.limit))?)
    }

    fn output_line(&mut self, nonce: i64, low: i64) -> BenchResult<String> {
        let high = self.output_hi.call(&mut self.store, ())?;
        let gas = self.gas_used.call(&mut self.store, ())?;
        let completed = self.completed.call(&mut self.store, ())?;
        if completed != 1 || !(1..=self.limit).contains(&gas) {
            return Err("invalid candidate output".into());
        }
        Ok(format!(
            "{nonce},{},{},{gas},{completed}\n",
            low as u64, high as u64
        ))
    }
}

fn measure<T>(work: impl FnOnce() -> BenchResult<T>) -> BenchResult<(T, f64)> {
    let start = Instant::now();
    let result = work()?;
    Ok((result, start.elapsed().as_secs_f64() * 1_000.0))
}

fn percentile(samples: &[f64], p: f64) -> f64 {
    let mut ordered = samples.to_vec();
    ordered.sort_by(f64::total_cmp);
    ordered[(ordered.len() as f64 * p).ceil() as usize - 1]
}

fn benchmark(path: &Path, mode: CompilationMode) -> BenchResult<()> {
    let bytes = std::fs::read(path)?;
    let mut config = Config::default();
    config.compilation_mode(mode);
    let mut module_times = Vec::new();
    let mut instance_times = Vec::new();
    let mut first_times = Vec::new();
    let mut cold_times = Vec::new();
    let mut time_to_eight = Vec::new();
    let mut time_to_sixty_four = Vec::new();
    let mut warmed_times = Vec::new();
    let mut checksum = None;
    for sample in 0..COLD_SAMPLES {
        let engine = Engine::new(&config);
        let (module, translate_ms) = measure(|| Ok(Module::new(&engine, &bytes[..])?))?;
        let (mut runner, instantiate_ms) = measure(|| Runner::new(&module, &engine))?;
        let (first, first_ms) = measure(|| runner.invoke(0))?;
        let first_line = runner.output_line(0, first)?;
        module_times.push(translate_ms);
        instance_times.push(instantiate_ms);
        first_times.push(first_ms);
        let cold_ms = translate_ms + instantiate_ms + first_ms;
        cold_times.push(cold_ms);
        let mut elapsed_ms = cold_ms;
        for nonce in 1..64 {
            let (_, elapsed) = measure(|| runner.invoke(nonce))?;
            elapsed_ms += elapsed;
            if nonce == 7 {
                time_to_eight.push(elapsed_ms);
            }
        }
        time_to_sixty_four.push(elapsed_ms);

        if sample + 1 == COLD_SAMPLES {
            for nonce in 0..WARMUP_CALLS {
                runner.invoke(nonce)?;
            }
            let mut digest = Sha256::new();
            for nonce in 0..TIMED_CALLS {
                let (low, elapsed) = measure(|| runner.invoke(nonce))?;
                let output = runner.output_line(nonce, low)?;
                if nonce == 0 && output != first_line {
                    return Err("warm run changed the cold result".into());
                }
                digest.update(output);
                warmed_times.push(elapsed);
            }
            checksum = Some(format!("{:x}", digest.finalize()));
        }
    }

    println!(
        "{}",
        json!({
            "module": path,
            "bytes": bytes.len(),
            "compilation_mode": format!("{mode:?}"),
            "translation_median_ms": percentile(&module_times, 0.5),
            "instantiate_median_ms": percentile(&instance_times, 0.5),
            "first_median_ms": percentile(&first_times, 0.5),
            "cold_total_median_ms": percentile(&cold_times, 0.5),
            "time_to_eight_median_ms": percentile(&time_to_eight, 0.5),
            "time_to_sixty_four_median_ms": percentile(&time_to_sixty_four, 0.5),
            "warm_mean_ms": warmed_times.iter().sum::<f64>() / warmed_times.len() as f64,
            "warm_median_ms": percentile(&warmed_times, 0.5),
            "warm_p95_ms": percentile(&warmed_times, 0.95),
            "sha256": checksum.expect("last sample produces a checksum"),
        })
    );
    Ok(())
}

fn main() -> BenchResult<()> {
    let paths: Vec<_> = std::env::args_os().skip(1).collect();
    if paths.is_empty() {
        return Err("pass one or more paths to generated workload .wasm modules".into());
    }
    for path in paths {
        for mode in [CompilationMode::LazyTranslation, CompilationMode::Eager] {
            benchmark(Path::new(&path), mode)?;
        }
    }
    Ok(())
}
