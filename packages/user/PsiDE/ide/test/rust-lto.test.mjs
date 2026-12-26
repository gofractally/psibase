import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import test from "node:test";

const options = {
  skip: !existsSync(new URL("../sdk/rust/rustc.wasm", import.meta.url)) &&
    "Optional Rust compiler pack unavailable",
};

test("Rust release libraries feed LLVM bitcode to a single-threaded final link", options, async () => {
  const { rustReleaseFlags } = await import("../rust.mjs");
  for (const type of ["rlib", "cdylib"]) {
    const flags = rustReleaseFlags(type);
    assert(flags.includes("-Clinker-plugin-lto"));
    assert(!flags.includes("-Cembed-bitcode=no"));
    const linkerFlags = flags.filter(f => f.startsWith("-Clink-arg="));
    assert.deepEqual(linkerFlags, type === "rlib" ? [] :
      ["-Clink-arg=--lto-O2", "-Clink-arg=--threads=1"]);
  }
});

test("freestanding Rust links local libraries in release and preserves DWARF in debug", options, async () => {
  const { compileRust } = await import("../rust.mjs");
  const app = `#![no_std]
    #[panic_handler] fn panic(_: &core::panic::PanicInfo<'_>) -> ! { loop {} }
    #[no_mangle] pub extern "C" fn price(n: u32) -> u32 { rates::charge(n) }
  `;
  const plan = new Map([["rates", {rust:true, dependencies:[], features:[]}]]);
  const lib = `#![no_std]
    pub fn charge(n: u32) -> u32 { n.wrapping_mul(7) }
  `;
  const sources = new Map([["rates", new Map([["src/lib.rs", new TextEncoder().encode(lib)]])]]);
  const release = await compileRust(app, plan, sources);
  const debug = await compileRust(app, plan, sources, "src/prices.rs");
  for (const bytes of [release, debug]) {
    const { module, instance } = await WebAssembly.instantiate(bytes);
    assert.equal(instance.exports.price(6), 42);
    assert.equal(WebAssembly.Module.customSections(module, ".debug_info").length,
      bytes === debug ? 1 : 0);
  }
});

// An rlib has WebAssembly metadata members even in a bitcode build. Check
// the actual object members so keeping an unused LLVM section is insufficient.
function inspectArchive(data, path) {
  assert.equal(data.toString("ascii", 0, 8), "!<arch>\n", path);
  let objects = 0;
  for (let i = 8; i < data.length;) {
    assert.equal(data.toString("ascii", i + 58, i + 60), "`\n", path);
    const name = data.toString("ascii", i, i + 16).trim();
    const size = Number(data.toString("ascii", i + 48, i + 58));
    const start = i + 60;
    assert(Number.isSafeInteger(size) && size >= 0 && start + size <= data.length, path);
    i = start + size + (size % 2);
    if (["/", "//", "lib.rmeta/", "lib.rmeta-link/"].includes(name)) continue;
    assert.equal(data.readUInt32BE(start), 0x4243c0de, path + " · " + name);
    objects++;
  }
  assert(objects > 0, path);
}

const manifest = new URL("../sdk/cargo/manifest.json", import.meta.url);
test("the pinned platform rlibs contain LLVM IR for the final linker", {
  skip: !existsSync(manifest) && "Optional Cargo pack unavailable",
}, async () => {
  const { readFile } = await import("node:fs/promises");
  const { files, libraryProfiles } = JSON.parse(await readFile(manifest));
  for (const name of ["psio", "psibase", "psibase_service", "psibase_client_plugin"])
    assert(libraryProfiles[name], name);
  for (const lib of Object.values(libraryProfiles)) {
    assert.equal(lib.linkerPluginLto, true);
    const row = files.find(f => f.path === "/deps/" + lib.filename);
    assert(row, lib.filename);
    inspectArchive(await readFile(new URL("files/" + row.sha256, manifest)), row.path);
  }
});
