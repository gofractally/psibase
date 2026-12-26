// Run after the integration builds. Require a successful native CLI report,
// a genuine rebuild for each output, and the same results from both engines.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import { schemaPaths } from "../cargo-schema.mjs";
import { extractSchemas } from "../schema.mjs";
import { readTree, home } from "../host.mjs";
import { unpack } from "../archive.mjs";
import { fingerprint } from "../files.mjs";
import { sha } from "../cargo-driver.mjs";
const root = resolve(process.argv[2]);
const load = (name) => readFile(resolve(root, name));
const json = async (name) => JSON.parse(await load(name + ".json"));
const report = await json("clpsi");
assert(report.ok && report.locked);
assert.equal(report.status, "verified");
const expected = await readTree(resolve(root, "release"));
const hashes = await fingerprint(expected);
assert.equal(report.bundle, hashes);
for (const engine of ["chromium", "webkit"]) {
  assert.deepEqual(await json(engine), report);
  assert.equal(
    await fingerprint(await unpack(await load(engine + ".zip"))),
    hashes,
  );
}
const docs = JSON.parse(
  new TextDecoder().decode(expected.get("schema/tickets.docs.json")),
);
assert.equal(docs.schemaSha256, await sha(expected.get("schema/tickets.json")));
assert.equal(Object.keys(docs.actions).length, 9);
assert.equal(
  report.files.find((r) => r.path === "schema/tickets.docs.json").kind,
  "generated",
);
const modules = [...expected.keys()].filter((k) => k.endsWith(".wasm"));
assert.equal(modules.length, 5);
const schemas = new Set();
for (const module of modules) {
  const data = expected.get(module);
  assert(WebAssembly.validate(data));
  for (const [, payload] of extractSchemas(data))
    schemas.add(await sha(payload));
}
for (const key of schemaPaths) {
  const data = expected.get(key);
  assert(schemas.has(await sha(data)), key);
  assert.deepEqual(
    Buffer.from(data),
    await readFile(resolve(home, "test/native-ticket-reference", key)),
  );
}
for (const key of [...modules, ...schemaPaths]) {
  assert(!expected.has("source/" + key));
  const row = report.files.find((r) => r.path === key);
  assert.equal(row.kind, "generated");
  assert.equal(row.status, "match");
  assert.equal(row.expected, await sha(expected.get(key)));
}
console.log("Full browser and clpsi parity", report.summary, hashes);

// A service edit must be observable in Home and independently reflected in the
// release. Inserting one line shifts subsequent documentation links.
if (
  JSON.parse(new TextDecoder().decode(expected.get("source/pside.json")))
    .implementation === "rust"
) {
  const edited = await unpack(await load("chromium-edit.zip"));
  assert.deepEqual([...edited.keys()].sort(), [...expected.keys()].sort());
  const delta = [...edited].filter(
    ([path, value]) =>
      !Buffer.from(value).equals(Buffer.from(expected.get(path))),
  );
  assert.deepEqual(delta.map(([path]) => path).sort(), [
    "schema/tickets.docs.json",
    "server/tickets.wasm",
    "source/services/tickets.rs",
  ]);

  const source = new TextDecoder()
    .decode(edited.get("source/services/tickets.rs"))
    .split("\n");
  const after = JSON.parse(
    new TextDecoder().decode(edited.get("schema/tickets.docs.json")),
  );
  const inserted = source.findIndex((line) =>
    line.includes('let title = format!("Local Rust'),
  );
  assert(inserted >= 0);
  for (const [name, entry] of Object.entries(docs.actions)) {
    const original = Number(entry.origin.split("#L")[1]);
    const shifted = original > inserted ? original + 1 : original;
    assert.equal(source[shifted - 1].trim(), "/// @action " + name);
    entry.origin = "services/tickets.rs#L" + shifted;
  }
  assert.deepEqual(after, docs);
  console.log(
    "The Rust edit changed its source, service and the expected documentation line numbers.",
  );
}
assert.deepEqual(await load("chromium.zip"), await load("webkit.zip"));
