// Runs unchanged in Node/V8 and the macOS JavaScriptCore shell.
// node crossover_probe.cjs GENERATED_MODULE_WASM
// jsc -f probe.cjs -f crossover_probe.cjs -- --crossover GENERATED_MODULE_WASM GENERATOR_WASM
(function () {
  const node = typeof process !== "undefined" && !!process.versions?.node;
  const args = node ? process.argv.slice(2) : Array.from(globalThis.arguments);
  const log = node ? (s) => process.stdout.write(s + "\n") : print;

  function check(condition, message) {
    if (!condition) throw new Error(message);
  }
  function now() { return performance.now(); }
  function measure(fn) {
    const start = now();
    const value = fn();
    return { value, ms: now() - start };
  }
  function percentile(values, p) {
    const sorted = values.slice().sort((a, b) => a - b);
    return sorted[Math.ceil(p * sorted.length) - 1];
  }
  function readBytes(path) {
    return node ? new Uint8Array(require("node:fs").readFileSync(path)) : readFile(path, "binary");
  }

  try {
    if (!node && args[0] === "--crossover") args.shift();
    const modulePath = args[0];
    check(modulePath, "usage: crossover_probe.cjs GENERATED_MODULE_WASM");
    const bytes = readBytes(modulePath);
    const compiled = measure(() => new WebAssembly.Module(bytes));
    const checkpoint = WebAssembly.Module.imports(compiled.value).length === 1;
    // Set up the fallback once outside the measured workload setup.
    let generator;
    if (checkpoint && !node) {
      check(args[1] && globalThis.workloadFactory, "use the JSC command in crossover_probe.cjs");
      generator = new WebAssembly.Instance(new WebAssembly.Module(readBytes(args[1]))).exports;
    }
    const factory = node ? require("./probe.cjs") : globalThis.workloadFactory;
    const instantiate = factory ? factory(compiled.value, generator) : () => new WebAssembly.Instance(compiled.value);
    const instantiated = measure(instantiate);
    const e = instantiated.value.exports;
    for (const name of ["run", "gas_used", "completed", "gas_limit", "output_hi"]) {
      check(typeof e[name] === "function", "generated module missing " + name);
    }
    const fuel = e.gas_limit();
    check(Number.isInteger(fuel) && fuel > 0 && fuel <= 2_000_000, "invalid gas limit");

    function candidate(nonce) {
      const timed = measure(() => e.run(BigInt(nonce), fuel));
      const result = {
        nonce: String(nonce),
        low: BigInt.asUintN(64, timed.value).toString(),
        high: BigInt.asUintN(64, e.output_hi()).toString(),
        gas: e.gas_used() >>> 0,
        completed: e.completed() >>> 0,
        run_ms: timed.ms,
      };
      check(result.completed === 1 && result.gas > 0 && result.gas <= fuel,
            "candidate did not finish: " + nonce);
      return result;
    }

    const first = candidate(0);
    const prefix = [first];
    for (let nonce = 1; nonce < 64; nonce++) prefix.push(candidate(nonce));
    const setupMs = compiled.ms + instantiated.ms;
    const first8RunMs = prefix.slice(0, 8).reduce((sum, result) => sum + result.run_ms, 0);
    const first64RunMs = prefix.reduce((sum, result) => sum + result.run_ms, 0);
    for (let nonce = 0; nonce < 100; nonce++) candidate(nonce);
    const warm = [];
    for (let nonce = 0; nonce < 256; nonce++) warm.push(candidate(nonce));
    for (const field of ["low", "high", "gas", "completed"]) {
      check(first[field] === warm[0][field], "nonce 0 changed after warmup: " + field);
    }
    const times = warm.map((result) => result.run_ms);
    log(JSON.stringify({
      engine: node ? "Node/V8 " + process.versions.node : "JavaScriptCore",
      module_path: modulePath,
      module_bytes: bytes.length,
      checkpoint,
      gas_limit: fuel,
      compile_ms: compiled.ms,
      instantiate_ms: instantiated.ms,
      compile_instantiate_ms: compiled.ms + instantiated.ms,
      first_candidate: first,
      first_8_run_ms: first8RunMs,
      first_64_run_ms: first64RunMs,
      setup_plus_8_ms: setupMs + first8RunMs,
      setup_plus_64_ms: setupMs + first64RunMs,
      prefix_results: prefix,
      warmup_nonces: "0..99",
      warm_nonce_count: warm.length,
      warm_run_ms: {
        total: times.reduce((sum, time) => sum + time, 0),
        mean: times.reduce((sum, time) => sum + time, 0) / times.length,
        median: percentile(times, 0.5),
        p95: percentile(times, 0.95),
        min: Math.min(...times),
        max: Math.max(...times),
      },
      warm_results: warm,
    }));
  } catch (error) {
    if (node) {
      process.stderr.write(String(error.stack || error) + "\n");
      process.exitCode = 1;
    } else {
      print(String(error.stack || error));
      quit(1);
    }
  }
})();
