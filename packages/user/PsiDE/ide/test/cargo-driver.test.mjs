import test from "node:test";
import assert from "node:assert/strict";
import { resolve } from "node:path";
import { home, readTree } from "../host.mjs";
import { checkSDK, profile } from "../provenance.mjs";
import { localInput } from "../project.mjs";
import {
  sha,
  cargoTools,
  resolveUnits,
  isCargoSource,
  compilerVolume,
  canShareCompiler,
  unsignedWasiArgs,
  volume,
} from "../cargo-driver.mjs";
import { validateCargo } from "../cargo.mjs";
import { schemaPaths } from "../cargo-schema.mjs";
import { buildWithArtifacts } from "../verify.mjs";
const encode = (s) => new TextEncoder().encode(s);
const json = (b) => JSON.parse(new TextDecoder().decode(b));
const files = await readTree(resolve(home, "examples/tickets"));
const graph = json(await localInput("sdk/cargo/manifest.json"));
const tools = await cargoTools();
const desc = json(files.get("pside.json")),
  app = json(files.get("psibase.json"));

test("isolate LLVM jobs on WebKit and unknown hosts", () => {
  const browser = userAgent => canShareCompiler({ navigator: { userAgent } });
  assert.equal(canShareCompiler({}), false);
  assert.equal(browser("AppleWebKit/605.1.15 Version/27.2 Safari/605.1.15"), false);
  assert.equal(browser("AppleWebKit/605.1.15 CriOS/137.0 Mobile/15E148"), false);
  assert.equal(browser("AppleWebKit/537.36 Chrome/159.0.0.0 Safari/537.36"), true);
  assert.equal(canShareCompiler({ process: { versions: { v8: "12" } } }), true);
});

test("WASI preserves addresses above 2 GiB and signed 64-bit offsets", () => {
  // A wasm32 pointer crosses the JS boundary as a signed i32. Verify the
  // directory read without allocating a multi-gigabyte heap in every test.
  const api = {
    fd_readdir(fd, ptr, size, cookie, out) {
      assert.deepEqual([fd, ptr, size, cookie, out], [4, 0x80000020, 64, 5n, 0xfffffff0]);
      return 0;
    },
    fd_seek(fd, offset) { return offset; },
  };
  unsignedWasiArgs(api);
  assert.equal(api.fd_readdir(4, 0x80000020 | 0, 64, 5n, -16), 0);
  assert.equal(api.fd_seek(4, -19n), -19n);
});

test("rustc sees only the selected dependency outputs and its own scratch directory", () => {
  const fs = volume();
  for (const path of ["/work/src.rs", "/out/libused.rlib", "/out/other.wasm", "/tmp/old"])
    fs.writeFile(path, encode(path));
  const job = compilerVolume(fs, ["/out/libused.rlib"]);
  assert.deepEqual(job.readFile("/work/src.rs"), fs.readFile("/work/src.rs"));
  assert.deepEqual([...job.get("/out").children], ["libused.rlib"]);
  assert.equal(job.readFile("/out/other.wasm"), null);
  assert.equal(job.readFile("/tmp/old"), null);
  job.writeFile("/out/new.wasm", encode("new"));
  assert.equal(fs.readFile("/out/new.wasm"), null);
  assert.ok(fs.readFile("/out/other.wasm"));
});

test("the locked Cargo plan has seven local compilation units and no app binaries", async () => {
  assert.equal(profile(files), "cargo");
  assert.equal(await checkSDK(files), json(files.get("pside.lock")).sdk);
  assert.equal(graph.incomplete, undefined);
  const plan = await resolveUnits(files, graph, tools);
  assert.equal(plan.size, 7);
  const ready = new Set();
  for (const [name, unit] of plan) {
    for (const dep of unit.dependencies) assert(ready.has(dep));
    ready.add(name);
  }
  assert(ready.has("tickets"));
  for (const part of graph.files) {
    assert.doesNotMatch(
      part.path,
      /^\/work\/Tickets\/|^\/deps\/(?:lib)?(?:r_)?(?:tickets|verify_tkt)/,
    );
    assert.match(part.sha256, /^[0-9a-f]{64}$/);
  }
  assert.equal(
    await sha(await localInput("sdk/rust/rustc.wasm")),
    graph.compilerSha256,
  );
});
test("TOML, recipe conflicts and attempted build script injection fail before compilation", async () => {
  assert.throws(() => tools.manifests(["[package]\nname='x'\nname='y'"]));
  for (const path of [
    "build.rs",
    "service/build.rs",
    "release/client/client-plugin.wasm",
    "release/server/tickets.wasm",
    ...schemaPaths,
  ]) {
    const altered = new Map(files).set(path, encode("arbitrary input"));
    assert.throws(() => validateCargo(altered, desc, app));
  }
  const changed = new Map(files);
  changed.set(
    "core/Cargo.toml",
    encode(
      new TextDecoder().decode(changed.get("core/Cargo.toml")) +
        '\nother="3"\n',
    ),
  );
  await assert.rejects(resolveUnits(changed, graph, tools), /Manifest changed/);
  const removed = new Map(files);
  removed.delete("services/verify_tkt.rs");
  await assert.rejects(resolveUnits(removed, graph, tools), /Missing Rust/);
  const unsupported = new Map(files).set(
    "pside.json",
    encode(JSON.stringify({ ...desc, cargo: "other" })),
  );
  await assert.rejects(buildWithArtifacts(unsupported), /Unsupported Cargo/);
});
test("the preview cache invalidates on every Rust package input", () => {
  for (const path of files.keys())
    if (
      /\.(rs|hpp|cpp)$/.test(path) ||
      path === "pside.json" ||
      path.endsWith(".toml") ||
      path === "pside.lock"
    )
      assert.ok(isCargoSource(path), path);
  assert(!isCargoSource("ui/Tickets.tsx"));
});
