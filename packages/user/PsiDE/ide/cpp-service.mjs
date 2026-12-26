// Native PSIDK service builds use the same WASI filesystem, tool binaries and
// command lines in the worker and clpsi. No host headers, compiler or linker.
import { buildThreads, compilerTask, isolatedJob } from "./build-jobs.mjs";
import { MemFS } from "./sdk/cpp/fs.mjs";
import { WASI, ExitError } from "./sdk/cpp/wasi.mjs";
import { bytes } from "./sdk/input.mjs";
import { fingerprint, safePath } from "./files.mjs";

const enc = new TextEncoder();
const dec = new TextDecoder("utf-8", { fatal: true });
const epoch = 946684800000000000n;

async function loadSdk(lock, name) {
  const input = await bytes("cpp/" + name);
  const hash = Array.from(
    new Uint8Array(await crypto.subtle.digest("SHA-256", input)),
    (b) => b.toString(16).padStart(2, "0"),
  ).join("");
  if (hash !== lock[name]) throw Error("C++ SDK hash mismatch for " + name);
  return input;
}

async function mountSdk(fs, pack) {
  const stream = new Blob([pack])
    .stream()
    .pipeThrough(new DecompressionStream("gzip"));
  const data = new Uint8Array(await new Response(stream).arrayBuffer());
  const view = new DataView(data.buffer);
  for (let pos = 0; pos < data.length; ) {
    const len = view.getUint32(pos, true),
      size = view.getUint32(pos + 4, true);
    pos += 8;
    if (pos + len + size > data.length) throw Error("Truncated PSIDK archive");
    const path = dec.decode(data.subarray(pos, pos + len));
    if (!path || path.split("/").some((p) => !p || p === "." || p === ".."))
      throw Error("Invalid PSIDK archive path");
    pos += len;
    fs.writeFile("/sdk/" + path, data.subarray(pos, pos + size));
    pos += size;
  }
}

async function run(fs, tool, args, binary, log, debug) {
  let out = "";
  const print = (text) => {
    if (out.length < 16384) out += text;
  };
  const Host = debug ? (await import("./cargo-driver.mjs")).bufferedWasi(WASI) : WASI;
  const wasi = new Host({
    args: [tool, ...args],
    env: ["LANG=C", "PWD=/work", "TMPDIR=/tmp", "SOURCE_DATE_EPOCH=946684800"],
    preopens: ["/", "/work", "/sdk", "/bindings", "/tmp"],
    fs,
    stdout: print,
    stderr: print,
  });
  const imports = wasi.imports();
  const api = imports.wasi_snapshot_preview1;
  api.random_get = (p, n) => {
    new Uint8Array(wasi.memory.buffer, p >>> 0, n >>> 0).fill(0);
    return 0;
  };
  let ticks = 0n;
  api.clock_time_get = (_clock, _precision, p) => {
    wasi._writeU64(p, epoch + ++ticks * 1000000n);
    return 0;
  };
  const { instance } = await WebAssembly.instantiate(binary, imports);
  wasi.bind(instance);
  let failure;
  try {
    instance.exports._start();
  } catch (e) {
    if (!(e instanceof ExitError && e.code === 0)) failure = e;
  } finally {
    wasi._flush();
  }
  if (failure)
    throw Error(tool + " failed. " + (out.trim() || failure.message), {
      cause: failure,
    });
  if (out.trim()) log(out.trim());
}

export async function compileCppService(
  project,
  source,
  log = () => {},
  cache,
  bindings = new Map(),
  debug = false,
) {
  const inputs = new Map();
  const roots = new Set();
  const addBinding = (name, data) => {
    const path = "bindings/generated/" + safePath(name);
    if (inputs.has(path)) throw Error("Duplicate generated header " + path);
    inputs.set(path, data);
  };
  for (const [name, data] of project) {
    const root = name.match(
      /^(deps\/[^/]+\/cpp\/include|libraries\/[^/]+\/include)\//,
    )?.[1];
    if (root) roots.add("/work/" + root);
    else if (!/^(services|shared)\/.*\.(cpp|hpp|hh|h|inc|tpp)$/.test(name))
      continue;
    inputs.set("work/" + safePath(name), data);
    if (root?.startsWith("deps/"))
      addBinding(name.slice(root.length + 1), data);
  }
  safePath(source);
  if (!inputs.has("work/" + source))
    throw Error("Missing C++ service source " + source);
  const prefix = "cpp/include/";
  for (const [name, data] of bindings)
    if (name.startsWith(prefix)) addBinding(name.slice(prefix.length), data);
  const pin = await bytes("cargo/psidk.json");
  const lock = JSON.parse(dec.decode(pin));
  const clang = [
    "--target=wasm32-wasip1",
    "-std=c++23",
    "-fno-exceptions",
    "-fno-stack-protector",
    ...(debug ? ["-O0", "-g", "-gdwarf-4"] : ["-Os", "-flto=full"]),
    "-DPSIO_CODEC_ABORT_HANDLER=psibase_psio_codec_abort",
    "-DCOMPILING_WASM",
    "-DCOMPILING_SERVICE",
    "-msimd128",
    "-mbulk-memory",
    "-mthread-model",
    "single",
    "-Werror=date-time",
    "-nostdinc",
    // Native SDK headers take priority over third-party libraries. Bindings
    // also have a distinct generated/ prefix for comparing native wrappers.
    ...[
      "/sdk/include/wasm32-wasip1/c++/v1",
      "/sdk/clang",
      "/sdk/include/wasm32-wasip1",
      "/sdk/include",
      "/bindings",
      ...[...roots].sort(),
    ].flatMap((path) => ["-isystem", path]),
    "-c",
    "/work/" + source,
    "-o",
    "/tmp/service.o",
  ];
  const ld = [
    "--stack-first",
    "--threads=1",
    "--lto-O2",
    "--entry=start",
    "--export=called",
    "-z",
    "stack-size=65536",
    "--no-merge-data-segments",
    ...(debug ? [] : ["--strip-all"]),
    "/tmp/service.o",
    "-L/sdk/lib",
    "-lpsibase-service-base",
    "-lpsibase",
    "-lpsibase-service-verbose-abort",
    "-lcrypto",
    "-lc++",
    "-lc++abi-replacements",
    "-lc-simple-malloc",
    "-lpsibase-service-wasi-polyfill",
    "/sdk/lib/rt.a",
    "-o",
    "/tmp/service.wasm",
  ];
  const compile = () => compilerTask(async () => {
    const job = {kind:"cpp", inputs, lock, source, clang, ld, debug};
    if (!debug && globalThis.process?.versions?.node && buildThreads() > 1) {
      const result = await isolatedJob(job);
      if (result?.error) throw Error(result.error);
      if (result) {
        for (const line of result.messages) log(line);
        return result.data;
      }
    }
    return runCppService(job, log);
  });
  if (debug || !cache) return compile();
  const key = new Map(inputs);
  key.set("psidk.json", pin);
  return cache.run(
    "clang " + source,
    ["cpp-service", ...clang, ...ld],
    enc.encode(await fingerprint(key)),
    compile,
  );
}

// The parent owns the cache, while Clang and LLD share a private MemFS.
export async function runCppService({inputs, lock, source, clang, ld, debug}, log) {
  const fs = new MemFS();
  for (const path of ["/work", "/bindings", "/tmp"]) fs.mkdir(path);
  for (const [path, data] of inputs) fs.writeFile("/" + path, data);
  await mountSdk(fs, await loadSdk(lock, "service.pack"));
  for (const entry of fs.entries.values())
    if (entry.kind === "file") entry.mtime_ns = epoch;
  log("Clang  " + source + " · C++23 PSIDK");
  await run(fs, "clang++", clang, await loadSdk(lock, "clang.wasm"), log, debug);
  log("wasm-ld  " + source + (debug ? " · debug" : " · full LTO"));
  await run(fs, "wasm-ld", ld, await loadSdk(lock, "wasm-ld.wasm"), log, debug);
  const output = fs.readFile("/tmp/service.wasm");
  if (!output?.length || !WebAssembly.validate(output))
    throw Error("wasm-ld did not produce a valid service module");
  return output;
}
