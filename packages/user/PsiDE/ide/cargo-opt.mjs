// The version and feature list follow cargo-psibase's optimize() in
// rust/cargo-psibase/src/main.rs. Changing optimizers changes service bytes.
import { buildThreads, compilerTask, isolatedJob } from "./build-jobs.mjs";
import { MemFS } from "./sdk/rust/fs.mjs";
import { WASI, ExitError } from "./sdk/rust/wasi.mjs";
import { bytes } from "./sdk/input.mjs";

export const optimizerVersion = "133";
export const optimizationFlags = Object.freeze([
  "-O2",
  "--shrink-level=1",
  "--enable-bulk-memory",
  "--enable-nontrapping-float-to-int",
  "--enable-sign-ext",
  "--enable-simd",
  "--enable-wide-arithmetic",
  "--enable-multivalue",
]);

async function invoke(module, args, input) {
  const fs = new MemFS();
  if (input) fs.writeFile("/input.wasm", input);
  let out = "",
    err = "";
  const wasi = new WASI({
    args: ["wasm-opt", ...args],
    env: ["BINARYEN_CORES=1", "LANG=C"],
    fs,
    preopens: ["/"],
    stdout: (s) => {
      if (out.length < 16384) out += s;
    },
    stderr: (s) => {
      if (err.length < 16384) err += s;
    },
  });
  const imports = wasi.imports();
  const api = imports.wasi_snapshot_preview1;
  api.random_get = (ptr, len) => {
    new Uint8Array(wasi.memory.buffer, ptr >>> 0, len >>> 0).fill(0);
    return 0;
  };
  let ticks = 0n;
  api.clock_time_get = (_clock, _precision, p) => {
    wasi._writeU64(p, 946684800000000000n + ++ticks * 1000000n);
    return 0;
  };
  const task = await WebAssembly.instantiate(module, imports);
  wasi.bind(task);
  let failure;
  try {
    task.exports._start();
  } catch (e) {
    if (!(e instanceof ExitError && e.code === 0)) failure = e;
  } finally {
    wasi._flush();
  }
  if (failure)
    throw Error(
      "wasm-opt failed. " + (err.trim() || out.trim() || failure.message),
      { cause: failure },
    );
  return { version: out.trim(), output: fs.readFile("/output.wasm") };
}

let optimizer;
async function tool() {
  const compiler = await WebAssembly.compile(
    await bytes("cargo/wasm-opt.wasm"),
  );
  const { version } = await invoke(compiler, ["--version"]);
  if (version !== "wasm-opt version " + optimizerVersion)
    throw Error(
      "Expected Binaryen " + optimizerVersion + ", got " + version.slice(0, 80),
    );
  return compiler;
}

export function optimizeService(input) {
  return compilerTask(async () => {
    // The worker receives no parent environment or thread budget. It
    // invokes the single-core Binaryen pass locally and cannot spawn.
    if (globalThis.process?.versions?.node && buildThreads() > 1) {
      const result = await isolatedJob({kind:"optimize", input});
      if (result?.error) throw Error(result.error);
      if (result) return result.data;
    }
    return optimizeHere(input);
  });
}

async function optimizeHere(input) {
  if (!(input instanceof Uint8Array) || input.length < 8)
    throw Error("Expected a linked service module.");
  optimizer ??= tool().catch((error) => {
    optimizer = undefined;
    throw error;
  });
  const { output } = await invoke(
    await optimizer,
    ["/input.wasm", ...optimizationFlags, "-o", "/output.wasm"],
    input,
  );
  if (!output?.length) throw Error("Binaryen produced no service module.");
  return output;
}
