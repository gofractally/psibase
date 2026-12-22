// Cross-engine correctness and timing check for the generated PoW module.
// node experiments/wasm-pow/bench/run.mjs [generator.wasm]
import { createHash } from 'node:crypto';
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { performance } from 'node:perf_hooks';

const benchDir = dirname(fileURLToPath(import.meta.url));
const root = resolve(benchDir, '..');
const generator = resolve(process.argv[2] || join(root, 'target/wasm32-unknown-unknown/release/pow.wasm'));
const repetitions = Number(process.env.POW_BENCH_REPETITIONS || 100);
const warmup = Number(process.env.POW_BENCH_WARMUP || 100);
const jsc = process.env.JSC || '/System/Library/Frameworks/JavaScriptCore.framework/Versions/A/Helpers/jsc';
const temporary = mkdtempSync(join(tmpdir(), 'wasm-pow-bench-'));

function check(condition, message) {
  if (!condition) throw new Error(message);
}
function call(command, args, timeout = 120000) {
  const start = performance.now();
  const result = spawnSync(command, args, {
    encoding: 'utf8',
    maxBuffer: 32 * 1024 * 1024,
    timeout,
  });
  const ms = performance.now() - start;
  if (result.error) throw new Error(`${command}: ${result.error.message}`);
  if (result.status !== 0) {
    throw new Error(`${command} exited ${result.status}\n${result.stderr || result.stdout}`);
  }
  return { stdout: result.stdout.trim(), stderr: result.stderr.trim(), ms };
}
function commandAvailable(command) {
  return spawnSync('/usr/bin/env', ['which', command], { encoding: 'utf8' }).status === 0;
}
function parseProbe(result, engine) {
  try { return JSON.parse(result.stdout); }
  catch (error) { throw new Error(`${engine} did not return JSON: ${error.message}\n${result.stdout.slice(0, 500)}`); }
}
function sameValue(a, b, context) {
  check(a === b, `${context}: Node=${JSON.stringify(a)} JSC=${JSON.stringify(b)}`);
}
function verifyGasSamples(fixture) {
  const samples = fixture.gas_samples;
  const stats = fixture.gas_stats;
  check(stats.sample_size === samples.length && samples.length >= 32,
        `${fixture.name}: gas sample size does not match queried nonces`);
  check(new Set(samples.map((sample) => sample.nonce)).size === samples.length,
        `${fixture.name}: gas sample nonces are not distinct`);
  const values = samples.map((sample) => sample.gas_used);
  check(stats.min === Math.min(...values) && stats.max === Math.max(...values) &&
        stats.average === values.reduce((sum, gas) => sum + gas, 0) / values.length &&
        stats.flat === (stats.min === stats.max),
        `${fixture.name}: gas summary does not match sampled values`);
  check(!stats.flat, `${fixture.name}: expected variable gas across sampled nonces`);
}
function compareEngines(node, safari) {
  sameValue(node.generator_bytes, safari.generator_bytes, 'generator size');
  sameValue(node.cases.length, safari.cases.length, 'fixture count');
  for (let i = 0; i < node.cases.length; i++) {
    const a = node.cases[i];
    const b = safari.cases[i];
    for (const field of ['name', 'seed_hex', 'module_hex', 'module_bytes', 'code_section_payload_bytes', 'gas_limit', 'checkpoint']) {
      sameValue(a[field], b[field], `${a.name}.${field}`);
    }
    for (const field of ['sample_size', 'average', 'min', 'max', 'flat']) {
      sameValue(a.gas_stats[field], b.gas_stats[field], `${a.name}.gas_stats.${field}`);
    }
    sameValue(a.gas_stats.sample_size, a.gas_samples.length, `${a.name}.Node gas sample count`);
    sameValue(b.gas_stats.sample_size, b.gas_samples.length, `${a.name}.JSC gas sample count`);
    sameValue(a.gas_samples.length, b.gas_samples.length, `${a.name}.gas sample count`);
    for (let j = 0; j < a.gas_samples.length; j++) {
      for (const field of ['nonce', 'output', 'output_hi', 'gas_used']) {
        sameValue(a.gas_samples[j][field], b.gas_samples[j][field], `${a.name}.gas sample ${j}.${field}`);
      }
    }
    sameValue(a.results.length, b.results.length, `${a.name}.nonce count`);
    for (let j = 0; j < a.results.length; j++) {
      for (const field of [
        'nonce', 'output', 'output_hi', 'gas_used', 'completed',
        'exact_budget_completed', 'insufficient_budget_completed',
        'insufficient_output', 'insufficient_output_hi',
      ]) {
        sameValue(a.results[j][field], b.results[j][field], `${a.name}.${j}.${field}`);
      }
    }
  }
}
function parseI64Output(stdout) {
  const match = stdout.match(/(-?\d+)\s*$/);
  check(match, `could not parse Wasmtime i64 result: ${stdout}`);
  return match[1];
}
function sha256Hex(bytes) {
  return createHash('sha256').update(bytes).digest('hex');
}
function rounded(n) { return n.toFixed(3); }
function timingLine(label, fixture) {
  const run = fixture.results[0];
  const ratio = run.median_reused_run_ms / fixture.compilation_ms;
  return `${label}: generate ${rounded(fixture.generation_ms)}, compile ${rounded(fixture.compilation_ms)}, ` +
         `first run ${rounded(run.first_run_ms)}, warm median ${rounded(run.median_reused_run_ms)}, ` +
         `p95 ${rounded(run.p95_reused_run_ms)} ms; warm/compile ${ratio.toFixed(2)}x`;
}

try {
  check(existsSync(generator), `generator missing: ${generator}\nBuild with cargo build --release --target wasm32-unknown-unknown --lib in ${root}`);
  check(Number.isInteger(repetitions) && repetitions >= 20 && repetitions <= 10000,
        'POW_BENCH_REPETITIONS must be 20..10000 for p95');
  check(Number.isInteger(warmup) && warmup >= 0 && warmup <= 10000,
        'POW_BENCH_WARMUP must be 0..10000');

  const nodeRun = call(process.execPath, [join(benchDir, 'probe.cjs'), generator, temporary, String(repetitions), String(warmup)]);
  const node = parseProbe(nodeRun, 'Node');
  node.cases.forEach(verifyGasSamples);
  let safari = null;
  if (existsSync(jsc)) {
    const jscRun = call(jsc, [join(benchDir, 'probe.cjs'), '--', generator, '-', String(repetitions), String(warmup)]);
    safari = parseProbe(jscRun, 'JavaScriptCore');
    safari.cases.forEach(verifyGasSamples);
    compareEngines(node, safari);
  }

  const haveWabt = commandAvailable('wasm-validate');
  const haveWasmtime = commandAvailable('wasmtime');
  const checkpoints = node.cases.some(fixture => fixture.checkpoint);
  const wasmtimeResults = [];
  for (const fixture of node.cases) {
    const wasmPath = join(temporary, fixture.name + '.wasm');
    const wasmBytes = readFileSync(wasmPath);
    check(sha256Hex(wasmBytes) === sha256Hex(Buffer.from(fixture.module_hex, 'hex')),
          `${fixture.name}: dumped module differs from probe bytes`);
    const sha256 = sha256Hex(wasmBytes);
    if (haveWabt) call('wasm-validate', [wasmPath]);

    let compileMs = null;
    let runMs = null;
    const compiledPath = join(temporary, fixture.name + '.cwasm');
    if (haveWasmtime) compileMs = call('wasmtime', ['compile', '-o', compiledPath, wasmPath]).ms;
    // The CLI can compile an import, but cannot bind a host callback to
    // the invoking module's own memory. Keep running import-free workloads.
    if (haveWasmtime && !fixture.checkpoint) {
      const first = fixture.results[0];
      // Precompiled input avoids charging compilation again, but each CLI call
      // still pays process startup and instantiation. These are not engine-only
      // execution times and are not comparable to in-process JS timings.
      const invoked = call('wasmtime', [
        'run', '--allow-precompiled', '--invoke', 'run', compiledPath,
        first.nonce, String(fixture.gas_limit),
      ]);
      runMs = invoked.ms;
      check(parseI64Output(invoked.stdout) === first.output,
            `${fixture.name}: Wasmtime output differs from Node/JSC`);
      const insufficient = call('wasmtime', [
        'run', '--allow-precompiled', '--invoke', 'run', compiledPath,
        first.nonce, String(first.gas_used - 1),
      ]);
      check(parseI64Output(insufficient.stdout) === first.insufficient_output,
            `${fixture.name}: Wasmtime insufficient-budget output differs`);
    }
    wasmtimeResults.push({ name: fixture.name, sha256, compileMs, runMs });
  }

  console.log('Cross-engine Wasm PoW benchmark');
  console.log(`Generator: ${generator} (${node.generator_bytes} bytes)`);
  console.log(`Engines: ${node.engine}${safari ? ', system JavaScriptCore' : ' (JavaScriptCore unavailable)'}` +
              `${haveWasmtime ? ', Wasmtime CLI' : ''}${haveWabt ? ', wabt validation' : ''}`);
  console.log('Correctness: deterministic bytes, repeated instances, exact/insufficient fuel' +
              `${safari ? ', Node↔JavaScriptCore agreement' : ''}` +
              `${haveWasmtime && !checkpoints ? ', Wasmtime output agreement' : ''} PASS`);
  if (checkpoints) {
    console.log('SHA-256 checkpoints use Node crypto' + (safari ? ' and the generator fallback on JavaScriptCore.' : '.'));
    if (haveWasmtime) console.log('Wasmtime CLI compiles checkpoint modules. Execution skipped because env.sha256 requires a host callback.');
  }
  console.log(`Generator compile/instantiate ms: Node ${rounded(node.generator_compilation_ms)}/${rounded(node.generator_instantiation_ms)}` +
              (safari ? `; JSC ${rounded(safari.generator_compilation_ms)}/${rounded(safari.generator_instantiation_ms)}` : ''));
  console.log(`Timing: ${warmup} warmup calls, ${repetitions} measured reused-instance calls per nonce; values below use nonce 0.`);
  for (let i = 0; i < node.cases.length; i++) {
    const n = node.cases[i];
    const s = safari?.cases[i];
    const w = wasmtimeResults[i];
    const gas = n.gas_stats;
    console.log(`${n.name}: code payload ${n.code_section_payload_bytes} B, full module ${n.module_bytes} B; ` +
                `full-run gas n=${gas.sample_size} avg/min/max ${gas.average.toFixed(1)}/${gas.min}/${gas.max}` +
                `${gas.flat ? ' (UNEXPECTED flat)' : ' (variable)'}; SHA-256 ${w.sha256.slice(0, 16)}…`);
    console.log('  ' + timingLine('Node', n));
    if (s) console.log('  ' + timingLine('JSC ', s));
    if (haveWasmtime) console.log(`  Wasmtime CLI compile ${rounded(w.compileMs)} ms` +
                                 (w.runMs === null ? '' : `, run ${rounded(w.runMs)} ms`));
  }
  console.log('Timing note: first call may include lazy compilation; warm runs may change speed as JIT tiers up. Wasmtime CLI includes process startup and instantiation.');
} finally {
  rmSync(temporary, { recursive: true, force: true });
}
