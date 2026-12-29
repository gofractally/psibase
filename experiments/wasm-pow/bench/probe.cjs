// Run unchanged in Node (V8) and macOS's JavaScriptCore shell (jsc).
// Usage: probe.cjs GENERATOR_WASM [DUMP_DIR_OR_DASH] [REPETITIONS] [WARMUP]
(function () {
  const node = typeof process !== "undefined" && !!process.versions?.node;
  const args = node ? process.argv.slice(2) : Array.from(globalThis.arguments);
  const fs = node ? require("node:fs") : null;
  const generatorPath = args[0];
  const dumpDir = args[1] && args[1] !== "-" ? args[1] : null;
  const repetitions = Number(args[2] || 100);
  const warmup = Number(args[3] || 100);
  const gasSampleCount = 64;
  const log = node ? (s) => process.stdout.write(s + "\n") : print;

  function check(condition, message) {
    if (!condition) throw new Error(message);
  }

  // Share this host with crossover_probe.cjs. Capture memory per instance,
  // including the fresh ones used for exact and insufficient gas checks.
  function workloadFactory(compiled, generator) {
    const imports = WebAssembly.Module.imports(compiled);
    if (!imports.length) return () => new WebAssembly.Instance(compiled);
    check(imports.length === 1 && imports[0].module === "env" &&
          imports[0].name === "sha256" && imports[0].kind === "function",
          "unsupported workload imports");
    const createHash = node && require("node:crypto").createHash;
    if (!node) {
      check(generator && typeof generator.checkpoint_hash === "function" &&
            typeof generator.checkpoint_ptr === "function", "missing generator SHA-256 fallback");
    }
    return () => {
      let memory;
      function sha256(ptr, length, out) {
        check(ptr === 0 && length === 65536 && Number.isInteger(out) &&
              out >= 0 && out <= 65504 && out % 32 === 0, "invalid SHA-256 checkpoint range");
        const page = new Uint8Array(memory.buffer);
        check(page.length === length, "checkpoint memory must be exactly one page");
        // The digest destination overlaps the input. Finish hashing first.
        if (node) {
          const digest = createHash("sha256").update(page).digest();
          page.set(digest, out);
        } else {
          const staging = generator.checkpoint_ptr();
          new Uint8Array(generator.memory.buffer, staging, length).set(page);
          generator.checkpoint_hash();
          page.set(new Uint8Array(generator.memory.buffer, staging, 32), out);
        }
      }
      const instance = new WebAssembly.Instance(compiled, { env: { sha256 } });
      memory = instance.exports.memory;
      check(memory instanceof WebAssembly.Memory, "checkpoint workload must export memory");
      return instance;
    };
  }
  if (node && require.main !== module) {
    module.exports = workloadFactory;
    return;
  }
  if (!node && args[0] === "--crossover") {
    globalThis.workloadFactory = workloadFactory;
    return;
  }

  function now() { return performance.now(); }
  function measure(fn) {
    const start = now();
    const value = fn();
    return { value, ms: now() - start };
  }
  function bytesEqual(a, b) {
    if (a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
    return true;
  }
  function hex(bytes) {
    let result = "";
    for (const byte of bytes) result += byte.toString(16).padStart(2, "0");
    return result;
  }
  function readBytes(path) {
    return node ? new Uint8Array(fs.readFileSync(path)) : readFile(path, "binary");
  }
  function codeSectionPayloadBytes(bytes) {
    check(bytes.length >= 8 && bytes[0] === 0 && bytes[1] === 97 &&
          bytes[2] === 115 && bytes[3] === 109 && bytes[4] === 1 &&
          bytes[5] === 0 && bytes[6] === 0 && bytes[7] === 0,
          "invalid core Wasm header");
    let offset = 8;
    let codeBytes = null;
    function readU32() {
      let value = 0;
      for (let i = 0; i < 5; i++) {
        check(offset < bytes.length, "truncated section length");
        const byte = bytes[offset++];
        value += (byte & 127) * 2 ** (7 * i);
        if (byte < 128) {
          check(value <= 0xffffffff, "section length exceeds u32");
          return value;
        }
      }
      throw new Error("invalid section length LEB128");
    }
    while (offset < bytes.length) {
      const id = bytes[offset++];
      const length = readU32();
      check(offset + length <= bytes.length, "section runs past module end");
      if (id === 10) {
        check(codeBytes === null, "duplicate code section");
        codeBytes = length;
      }
      offset += length;
    }
    check(codeBytes !== null, "generated module has no code section");
    return codeBytes;
  }
  function generate(instance, seed) {
    const e = instance.exports;
    check(e.memory instanceof WebAssembly.Memory, "generator must export memory");
    for (const name of ["seed_ptr", "generate", "module_ptr"]) {
      check(typeof e[name] === "function", "generator is missing " + name);
    }
    const seedPtr = e.seed_ptr();
    check(Number.isInteger(seedPtr) && seedPtr >= 0 &&
          seedPtr + seed.length <= e.memory.buffer.byteLength, "seed pointer out of bounds");
    new Uint8Array(e.memory.buffer, seedPtr, seed.length).set(seed);
    const generated = measure(() => e.generate());
    const length = generated.value;
    const pointer = e.module_ptr();
    check(Number.isInteger(length) && length > 8 && length <= 34 * 1024,
          "generated module length outside benchmark bound: " + length);
    check(Number.isInteger(pointer) && pointer >= 0 &&
          pointer + length <= e.memory.buffer.byteLength, "module pointer out of bounds");
    return { bytes: new Uint8Array(e.memory.buffer, pointer, length).slice(), ms: generated.ms };
  }
  function run(instance, nonce, fuel) {
    const e = instance.exports;
    const measured = measure(() => e.run(nonce, fuel));
    return {
      nonce: nonce.toString(),
      fuel,
      output: measured.value.toString(),
      output_hi: e.output_hi().toString(),
      gas_used: e.gas_used(),
      completed: e.completed(),
      ms: measured.ms,
    };
  }
  function sameRun(a, b, label) {
    for (const field of ["output", "output_hi", "gas_used", "completed"]) {
      check(a[field] === b[field], label + " differs in " + field);
    }
  }
  function percentile(values, fraction) {
    const sorted = values.slice().sort((a, b) => a - b);
    return sorted[Math.ceil(fraction * sorted.length) - 1];
  }

  try {
    check(generatorPath, "usage: probe.cjs GENERATOR_WASM [DUMP_DIR_OR_DASH] [REPETITIONS] [WARMUP]");
    check(Number.isInteger(repetitions) && repetitions >= 20 && repetitions <= 10000,
          "repetitions must be 20..10000 for p95");
    check(Number.isInteger(warmup) && warmup >= 0 && warmup <= 10000,
          "warmup must be 0..10000");
    check(!dumpDir || node, "only the Node probe can dump generated modules");

    const generatorBytes = readBytes(generatorPath);
    const compiledGenerator = measure(() => new WebAssembly.Module(generatorBytes));
    const instantiatedGenerator = measure(() => new WebAssembly.Instance(compiledGenerator.value));
    const generator = instantiatedGenerator.value;
    const engine = node ? "Node/V8 " + process.versions.node : "JavaScriptCore";
    const cases = [];
    const fixtures = [
      ["zero", () => 0],
      ["ascending", (i) => i],
      ["ones", () => 255],
      ["mixed", (i) => (i * 73 + 19) & 255],
      ["low-code", (i) => i === 0 ? 0x1d : 0],
      ["high-code", (i) => i === 0 ? 0x15 : 0],
    ];

    for (const [name, seedByte] of fixtures) {
      const seed = Uint8Array.from({ length: 32 }, (_, i) => seedByte(i));
      const first = generate(generator, seed);
      const repeated = generate(generator, seed);
      const freshGenerator = new WebAssembly.Instance(compiledGenerator.value);
      const fresh = generate(freshGenerator, seed);
      check(bytesEqual(first.bytes, repeated.bytes), name + ": same-instance generation changed bytes");
      check(bytesEqual(first.bytes, fresh.bytes), name + ": fresh-instance generation changed bytes");
      const codeBytes = codeSectionPayloadBytes(first.bytes);
      check(codeBytes >= 16 * 1024 && codeBytes <= 32 * 1024,
            name + ": generated code section outside 16–32 KiB");

      if (dumpDir) fs.writeFileSync(dumpDir + "/" + name + ".wasm", first.bytes);
      const compiled = measure(() => new WebAssembly.Module(first.bytes));
      const instantiate = workloadFactory(compiled.value, generator.exports);
      const instantiated = measure(instantiate);
      const e = instantiated.value.exports;
      for (const exportName of ["run", "output_hi", "gas_used", "completed", "gas_limit"]) {
        check(typeof e[exportName] === "function", name + ": module missing " + exportName);
      }
      const limit = e.gas_limit();
      check(Number.isInteger(limit) && limit > 0 && limit <= 2_000_000,
            name + ": invalid gas_limit " + limit);

      const nonces = [0n, 1n, 2n, 0x0123456789abcdefn, 0x7fffffffffffffffn];
      const results = [];
      for (const nonce of nonces) {
        const full = run(instantiated.value, nonce, limit);
        check(full.completed === 1, name + ": gas_limit did not complete nonce " + nonce);
        check(full.gas_used > 0 && full.gas_used <= limit,
              name + ": gas outside bound for nonce " + nonce);

        const exact = run(instantiate(), nonce, full.gas_used);
        check(exact.completed === 1, name + ": exact gas budget failed for nonce " + nonce);
        sameRun(full, exact, name + ": exact gas budget");

        const less = run(instantiate(), nonce, full.gas_used - 1);
        check(less.completed === 0, name + ": insufficient gas completed nonce " + nonce);
        check(less.gas_used >= 0 && less.gas_used <= full.gas_used - 1,
              name + ": insufficient gas overspent for nonce " + nonce);

        for (let i = 0; i < warmup; i++) {
          sameRun(full, run(instantiated.value, nonce, limit), name + ": warmup");
        }
        const repeatTimes = [];
        for (let i = 0; i < repetitions; i++) {
          const again = run(instantiated.value, nonce, limit);
          sameRun(full, again, name + ": reused instance");
          repeatTimes.push(again.ms);
        }
        results.push({
          nonce: full.nonce,
          output: full.output,
          output_hi: full.output_hi,
          gas_used: full.gas_used,
          completed: full.completed,
          exact_budget_completed: exact.completed,
          insufficient_budget_completed: less.completed,
          insufficient_output: less.output,
          insufficient_output_hi: less.output_hi,
          first_run_ms: full.ms,
          median_reused_run_ms: percentile(repeatTimes, 0.5),
          p95_reused_run_ms: percentile(repeatTimes, 0.95),
        });
      }

      // Re-running the first nonce after the others also checks for leaked state.
      sameRun(results[0], run(instantiated.value, nonces[0], limit),
              name + ": state after other nonces");
      // Independent gas sweep: no warmup, repetition, or exact-budget checks.
      // Multiplication by an odd constant spreads sequential sample indices
      // across the full i64 bit pattern while keeping the input set reproducible.
      const gasNonces = Array.from({ length: gasSampleCount }, (_, i) =>
        BigInt.asUintN(64, BigInt(i) * 0x9e3779b97f4a7c15n));
      check(new Set(gasNonces.map(String)).size === gasSampleCount,
            name + ": gas sample nonces are not distinct");
      const gasSamples = gasNonces.map((nonce) => {
        const sample = run(instantiated.value, nonce, limit);
        check(sample.completed === 1 && sample.gas_used > 0 && sample.gas_used <= limit,
              name + ": gas sweep did not complete nonce " + nonce);
        return {
          nonce: sample.nonce,
          output: sample.output,
          output_hi: sample.output_hi,
          gas_used: sample.gas_used,
        };
      });
      check(gasSamples.length === gasSampleCount, name + ": gas sample count mismatch");
      const gasValues = gasSamples.map((sample) => sample.gas_used);
      const gasMin = Math.min(...gasValues);
      const gasMax = Math.max(...gasValues);
      check(gasMin < gasMax, name + ": full-run gas did not vary across sampled nonces");
      cases.push({
        name,
        seed_hex: hex(seed),
        module_hex: hex(first.bytes),
        module_bytes: first.bytes.length,
        checkpoint: WebAssembly.Module.imports(compiled.value).length === 1,
        code_section_payload_bytes: codeBytes,
        gas_limit: limit,
        gas_stats: {
          sample_size: gasSamples.length,
          average: gasValues.reduce((total, gas) => total + gas, 0) / gasValues.length,
          min: gasMin,
          max: gasMax,
          flat: gasMin === gasMax,
        },
        gas_samples: gasSamples,
        generation_ms: first.ms,
        regeneration_ms: repeated.ms,
        compilation_ms: compiled.ms,
        instantiation_ms: instantiated.ms,
        results,
      });
    }

    log(JSON.stringify({
      engine,
      generator_bytes: generatorBytes.length,
      generator_compilation_ms: compiledGenerator.ms,
      generator_instantiation_ms: instantiatedGenerator.ms,
      repetitions,
      warmup,
      cases,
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
