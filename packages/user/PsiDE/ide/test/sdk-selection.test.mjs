import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { MemFS } from "../sdk/rust/fs.mjs";
import { checkSDK } from "../provenance.mjs";
import { localInput } from "../project.mjs";
import { loadClang, mountInput, sha, withCargoInputs } from "../cargo-driver.mjs";

test("Rust Cargo builds authenticate the SDK without loading either C++ binary", async () => {
  const project = new Map();
  for (const name of ["pside.json", "pside.lock"])
    project.set(name, await localInput("examples/tickets/" + name));
  const seen = new Set();
  const read = path => {
    assert.doesNotMatch(path, /^sdk\/cpp\/.*\.wasm$/);
    seen.add(path);
    return localInput(path);
  };
  assert.equal(await checkSDK(project, read), JSON.parse(new TextDecoder().decode(project.get("pside.lock"))).sdk);
  assert.ok(seen.has("sdk/cargo/manifest.json"));
  assert.ok(seen.has("sdk/cargo/clang.sha256"));
  await assert.rejects(
    checkSDK(project, path => path === "sdk/cargo/clang.sha256" ? new Uint8Array(64) : read(path)),
    /differs from pside.lock/,
  );
});

test("mixed builds check the actual Clang bytes against the SDK before compilation", async () => {
  const inputs = JSON.parse(await readFile(new URL("../source-setup.json", import.meta.url)));
  const clang = await loadClang();
  assert.equal(await sha(clang), inputs.files["sdk/cpp/clang.wasm"].sha256);
  await assert.rejects(
    loadClang(path => path === "cpp/clang.wasm" ? new Uint8Array([0]) : localInput("sdk/" + path)),
    /Incorrect clang.wasm/,
  );
});

test("the full Cargo catalog includes files outside the prefetch list", async () => {
  const inputs = JSON.parse(await readFile(new URL("../source-setup.json", import.meta.url)));
  const graph = JSON.parse(new TextDecoder().decode(await localInput("sdk/cargo/manifest.json")));
  const hints = new Set(JSON.parse(new TextDecoder().decode(await localInput("sdk/cargo/prefetch.json"))));
  assert.equal(graph.files.length, 300);
  assert.ok(hints.size > 0 && hints.size < graph.files.length);
  const catalog = new Set(graph.files.map(f => f.sha256));
  for (const hash of hints) assert.ok(catalog.has(hash));
  assert.equal(graph.compilerSha256, inputs.files["sdk/rust/rustc.wasm"].sha256);
  const actual = Object.keys(inputs.files).filter(path => path.startsWith("sdk/cargo/files/"));
  const extra = JSON.parse(new TextDecoder().decode(await localInput("sdk/cargo/app-rust.json")));
  assert.equal(extra.manifest, inputs.files["sdk/cargo/manifest.json"].sha256);
  const platform = JSON.parse(new TextDecoder().decode(await localInput("sdk/cargo/network-rust.json")));
  assert.equal(platform.base, inputs.files["sdk/cargo/app-rust.json"].sha256);
  for (const f of [...extra.files,...platform.files,...platform.cpp]) {
    assert.equal(inputs.files["sdk/cargo/files/" + f.sha256]?.bytes, f.size, f.path);
    catalog.add(f.sha256);
  }
  assert.deepEqual(actual.sort(), [...catalog].map(hash => "sdk/cargo/files/" + hash).sort());
});

const hints = async () => new TextEncoder().encode(JSON.stringify(["hot"]));
test("a cold input has metadata, and a real read retries once in a clean volume", async () => {
  const attempts = [];
  const path = "/deps/optional.rlib";
  const file = { path, sha256: "optional", size: 3 };
  const bytes = new Uint8Array([1, 2, 3]);
  const result = await withCargoInputs(async attempt => {
    const fs = new MemFS();
    attempts.push(fs);
    mountInput(fs, file, attempt.prefetch ? null : bytes, attempt);
    assert.ok(fs.get("/deps").children.has("optional.rlib"));
    if (attempt.prefetch) {
      const entry = fs.get(path);
      entry.statOnly = true;
      assert.equal(entry.data.byteLength, bytes.length);
      delete entry.statOnly;
      assert.equal(attempt.missing, undefined);
      fs.writeFile("/partial", bytes);
      // Even a macro catching an input error cannot publish partial results.
      assert.throws(() => fs.readFile(path), /Deferred SDK input/);
      return "partial result";
    }
    assert.equal(fs.readFile("/partial"), null);
    return fs.readFile(path);
  }, () => {}, null, hints);
  assert.deepEqual(result, bytes);
  assert.equal(attempts.length, 2);
});

test("missing hints load the full SDK and real compiler failures are never masked", async () => {
  const absent = async () => { throw Error("no hints"); };
  await withCargoInputs(async attempt => {
    assert.equal(attempt.prefetch, undefined);
  }, () => {}, null, absent);
  let count = 0;
  await assert.rejects(withCargoInputs(async () => {
    count++;
    throw Error("real compilation failure");
  }, () => {}, null, hints), /real compilation failure/);
  assert.equal(count, 1);
});
