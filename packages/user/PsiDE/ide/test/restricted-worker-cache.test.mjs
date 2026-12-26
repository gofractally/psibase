import test from "node:test";
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { fileURLToPath } from "node:url";

// A small WASI job stands in for rustc. Assemble it here so the test needs
// neither an external compiler nor a precompiled fixture. It copies four
// bytes from one input to the output and stats another without reading it.
function copyJob() {
  const size = n => n < 128 ? [n] : [128 | (n & 127), n >> 7];
  const blob = data => [...size(data.length), ...data];
  const str = s => blob(Buffer.from(s));
  const section = (id, data) => [id, ...blob(data)];
  const constant = n => [0x41, ...size(n)]; // All offsets are <64 or 128..512.
  const load = ptr => [...constant(ptr), 0x28, 2, 0];
  const store = (ptr, n) => [...constant(ptr), ...constant(n), 0x36, 2, 0];
  const check = fn => [0x10, fn, 0x04, 0x40, 0x00, 0x0b]; // Trap on errno.
  const path = (ptr, len) => [3, 0, ptr, len].flatMap(constant);
  const open = (ptr, len, create, fd) => [
    ...path(ptr, len), ...constant(create), 0x42, 0, 0x42, 0,
    ...constant(0), ...constant(fd), ...check(0),
  ];
  const io = (fn, fd) => [...load(fd), ...[200, 1, 220].flatMap(constant), ...check(fn)];
  const body = [
    0, ...open(0, 14, 0, 128), ...open(32, 8, 1, 132),
    ...path(16, 14), ...constant(512), ...check(1),
    ...store(200, 400), ...store(204, 4), ...io(2, 128), ...io(3, 132), 0x0b,
  ];
  const data = (ptr, s) => [0, ...constant(ptr), 0x0b, ...str(s)];
  const type = args => [0x60, args.length, ...[...args].map(c => c === "i" ? 0x7f : 0x7e), 1, 0x7f];
  const wasi = (name, type) => [...str("wasi_snapshot_preview1"), ...str(name), 0, type];
  return new WebAssembly.Module(Uint8Array.from([
    0, 97, 115, 109, 1, 0, 0, 0,
    ...section(1, [4, ...type("iiiiijjii"), ...type("iiiii"), ...type("iiii"), 0x60, 0, 0]),
    ...section(2, [4, ...wasi("path_open", 0), ...wasi("path_filestat_get", 1),
      ...wasi("fd_read", 2), ...wasi("fd_write", 2)]),
    ...section(3, [1, 3]), ...section(5, [1, 0, 1]),
    ...section(7, [2, ...str("memory"), 2, 0, ...str("_start"), 0, 4]),
    ...section(10, [1, ...blob(body)]),
    ...section(11, [3, ...data(0, "/work/app/file"), ...data(16, "/work/app/stat"),
      ...data(32, "/out/out")]),
  ]));
}

async function exercise() {
  const { compilerCache } = await import("../compiler-cache.mjs");
  const { volume, compilerVolume } = await import("../cargo-driver.mjs");
  const { isolatedRustc } = await import("../build-jobs.mjs");
  const module = copyJob();
  const shared = volume();
  for (const name of ["file", "stat", "unused", "lib.rs"])
    shared.writeFile("/work/app/" + name, "abcd");
  const cache = await compilerCache({ sdk: "a".repeat(64) }, () => {}, () => {
    const store = new Map();
    return { get: k => store.get(k), put: (k, v) => store.set(k, v) };
  });
  let misses = 0;
  async function build(name) {
    const fs = compilerVolume(shared, []);
    const entry = "/work/app/lib.rs", output = "/out/out";
    const args = ["rustc", name, entry, "-o", output];
    const step = { fs, root: "/work/app", name, args, env: [], entry, output };
    const result = await cache.rustc(step, async trace => {
      ++misses;
      assert(trace, "Concurrent jobs must have independent input records");
      const data = await isolatedRustc(module, fs, args, [], output, {}, trace);
      assert(data, "Worker must run without a serial fallback");
      return data;
    });
    return new TextDecoder().decode(result);
  }
  assert.deepEqual(await Promise.all([build("one"), build("two")]), ["abcd", "abcd"]);
  shared.writeFile("/work/app/unused", "not read");
  shared.writeFile("/work/app/stat", "same");
  assert.equal(await build("one"), "abcd");
  assert.equal(misses, 2);
  shared.writeFile("/work/app/file", "efgh");
  assert.equal(await build("one"), "efgh");
  shared.writeFile("/work/app/stat", "different length");
  assert.equal(await build("one"), "efgh");
  assert.equal(misses, 4);
}

if (process.argv[2] === "--restricted") {
  await exercise();
} else {
  test("permission-mode Rust workers preserve cache dependencies across concurrent jobs", {
    skip: !process.allowedNodeEnvironmentFlags.has("--permission"),
  }, async () => {
    await promisify(execFile)(process.execPath, [
      "--permission", "--allow-worker",
      "--allow-fs-read=" + fileURLToPath(new URL("../", import.meta.url)),
      fileURLToPath(import.meta.url), "--restricted",
    ], { env: {}, timeout: 30_000 });
  });
}
