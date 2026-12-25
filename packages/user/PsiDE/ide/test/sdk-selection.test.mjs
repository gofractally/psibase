import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { checkSDK, clangDigest } from "../provenance.mjs";
import { fingerprint } from "../files.mjs";

const clang = "sdk/cpp/clang.wasm";
const rustc = "sdk/rust/rustc.wasm";
const json = value => new TextEncoder().encode(JSON.stringify(value));
const lock = sdk => json({
  format: 1, profile: "pside-cargo", algorithm: "sha256-file-list-v1", sdk,
});

test("a Rust-only install reconstructs the published Cargo lock without Clang", async () => {
  // Use reviewed file digests so this regression test also works without a kit.
  const source = JSON.parse(await readFile(new URL("../source-setup.json", import.meta.url)));
  assert.equal(clangDigest, source.files[clang].sha256);
  const { createHash } = await import("node:crypto");
  const rust = json("compiler");
  const sdk = createHash("sha256").update(JSON.stringify([
    [clang, source.files[clang].sha256],
    [rustc, createHash("sha256").update(rust).digest("hex")],
  ])).digest("hex");
  const project = new Map([
    ["pside.json", json({ cargo: "tickets-v2", implementation: "rust" })],
    ["pside.lock", lock(sdk)],
  ]);
  const input = new Map([
    ["sdk/cargo-inputs.json", json([rustc, clang])],
    [rustc, rust],
  ]);
  const read = async path => {
    if (!input.has(path)) throw Error("Missing " + path);
    return input.get(path);
  };
  assert.equal(await checkSDK(project, read), sdk);
  input.set(rustc, json("changed"));
  await assert.rejects(checkSDK(project, read), /differs/);
  input.set(rustc, rust);
  project.set("pside.json", json({ cargo: "tickets-v2", implementation: "cpp" }));
  await assert.rejects(checkSDK(project, read), /Missing sdk\/cpp\/clang/);
  input.set(clang, json("changed"));
  await assert.rejects(checkSDK(project, read), /differs/);
  const cppSdk = await fingerprint(new Map([[clang, input.get(clang)], [rustc, rust]]));
  project.set("pside.lock", lock(cppSdk));
  assert.equal(await checkSDK(project, read), cppSdk);
});
