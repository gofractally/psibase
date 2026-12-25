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
