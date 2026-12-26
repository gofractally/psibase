// Maintainer integration test. Build from the four source crates only. The
// checked-in publication files below are read solely for final comparison.
import assert from "node:assert/strict";
import { readdir, readFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { buildAppStoreRust } from "../appstore-rust.mjs";
import { sha } from "../cargo-driver.mjs";
import { pluginSchema } from "../client-schema.mjs";

const root =
  process.argv[2] ??
  fileURLToPath(new URL("../../../AppStore/", import.meta.url));
const source = new Map();
for (const dir of [
  "service",
  "query-service",
  "client-plugin",
  "client-plugin/api",
]) {
  const names = await readdir(join(root, dir, "src"), { recursive: true });
  for (const rel of [
    "Cargo.toml",
    ...names.filter((n) => n.endsWith(".rs")).map((n) => "src/" + n),
  ]) {
    const key = dir + "/" + rel.replaceAll("\\", "/");
    source.set(key, new Uint8Array(await readFile(join(root, key))));
  }
}
const invalid = (key) =>
  buildAppStoreRust(new Map(source).set(key, new Uint8Array()));
await assert.rejects(
  buildAppStoreRust(source, () => {}, "other"),
  /requires the appstore/,
);
await assert.rejects(
  invalid("service/build.rs"),
  /Unexpected App Store Rust input/,
);
await assert.rejects(
  invalid("client-plugin/api/schema.bin"),
  /Unexpected App Store Rust input/,
);
await assert.rejects(
  invalid("service/Cargo.toml"),
  /Incorrect App Store dependency profile/,
);
const built = await buildAppStoreRust(source, console.log);
const text = (key) => new TextDecoder().decode(built.get(key));
for (const role of ["service", "query"]) {
  assert(WebAssembly.validate(built.get("server/" + role + ".wasm")));
  const schema = JSON.parse(text("server/" + role + ".schema.json"));
  assert.deepEqual(
    schema,
    JSON.parse(text("schema/" + schema.service + ".json")),
  );
}
assert(WebAssembly.validate(built.get("client/client-plugin.wasm")));
const api = await pluginSchema(built.get("client/client-plugin.wasm"));
assert(api.types.length);
for (const ext of ["bin", "graphql"]) {
  const ref = await readFile(join(root, "client-plugin/api/schema." + ext));
  const data = built.get("schema/live." + ext);
  if (ext === "bin") assert(ref.equals(data));
  else
    assert.equal(
      ref.toString().trimEnd(),
      text("schema/live.graphql").trimEnd(),
    );
}
for (const [name, data] of built) console.log(await sha(data), name);
