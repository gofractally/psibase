import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { resolve } from "node:path";
import { localInput } from "../project.mjs";
import { home, readTree } from "../host.mjs";
import { textFile } from "../files.mjs";
import { build } from "../engine.mjs";
import { upgradeExample, ticketsBuildNote } from "../example-upgrade.mjs";

const text = (bytes) => new TextDecoder().decode(bytes);
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
const root = "test/native-ticket-reference";
const files = await readTree(resolve(home, root));
const catalog = JSON.parse(text(await localInput("examples/index.json")));
const item = catalog.find((p) => p.folder === "tickets");
const lock = JSON.parse(text(files.get("tickets.lock")));

test("prior native fixture records the imported package and shipped binaries", async () => {
  assert.deepEqual(
    item.files,
    [...(await readTree(resolve(home, "examples/tickets"))).keys()].sort(),
  );
  for (const path of [
    "service/src/lib.rs",
    "service/src/audit.rs",
    "query-service/src/lib.rs",
    "core/src/query.rs",
    "client-plugin/src/picture.rs",
    "client-plugin/api/src/live.rs",
    "client-plugin/tests/live.rs",
    "verify/src/lib.rs",
    "cli-view/src/lib.rs",
    "Cargo.toml",
  ])
    assert.ok(lock.sources[path] && textFile(path), path);
  for (const [path, hash] of Object.entries({
    ...lock.sources,
    ...lock.binaries,
  }))
    assert.equal(digest(files.get(path)), hash, path);
  assert.match(text(files.get("service/src/lib.rs")), /fn buy\(/);
  assert.match(text(files.get("client-plugin/src/lib.rs")), /impl ApiHandler/);
  assert.match(text(files.get("query-service/src/lib.rs")), /fn serveSys/);
  for (const path of ["schema.graphql", "schema.bin"])
    assert.deepEqual(
      files.get("schema/" + path),
      files.get("client-plugin/api/" + path),
    );
  const service = lock.services.find((s) => s.account === "tickets");
  assert.equal(digest(files.get("schema/tickets.json")), service.schema);
  assert.deepEqual(
    lock.services.map((s) => s.account),
    ["tickets", "tickets+1", "verify-tkt"],
  );
});

function legacyCopy() {
  const legacy = new Map(files);
  for (const path of Object.keys(lock.sources)) legacy.delete(path);
  for (const path of [
    "README.md",
    "tickets.lock",
    "test/chain.json",
    "schema/node.graphql",
    "src/markdown.tsx",
    "release/profile.json",
  ])
    legacy.delete(path);
  return legacy;
}

test("upgrade the built-in example to Cargo without replacing edits or imported projects", async () => {
  const old = legacyCopy(),
    edited = new TextEncoder().encode("// edit");
  old.set("service/src/lib.rs", edited);
  old.set("src/app.tsx", edited);
  assert.equal(await upgradeExample(undefined, old), 0);
  assert.equal(await upgradeExample({ ...item, folder: "gate" }, old), 0);
  assert.ok(await upgradeExample(item, old));
  assert.equal(old.get("ui/Tickets.tsx"), edited);
  assert.equal(old.get("services/tickets.rs"), edited);
  assert.equal(JSON.parse(text(old.get("pside.json"))).cargo, "tickets-v2");
  assert.ok(old.has("pside.lock") && old.has("client/tickets_plugin.rs"));
  assert.ok(!old.has("src/markdown.tsx") && !old.has("release/profile.json"));
  assert.ok(
    !old.has("schema/schema.bin") &&
      !old.has("release/client/client-plugin.wasm"),
  );
  old.delete("client/tickets_plugin.rs");
  assert.equal(await upgradeExample(item, old), 0);
  assert.ok(!old.has("client/tickets_plugin.rs"));
  const current = new Map(files);
  current.set("release/client/client-plugin.wasm", edited);
  assert.equal(await upgradeExample(item, current), 0);
  assert.equal(current.get("release/client/client-plugin.wasm"), edited);
});

test("an interrupted source upgrade is atomic and can retry", async () => {
  const old = legacyCopy(),
    before = new Map(old);
  await assert.rejects(
    upgradeExample(item, old, async (path) => {
      if (path.endsWith("/services/tickets_query.rs"))
        throw Error("missing file");
      return localInput(path);
    }),
    /missing file/,
  );
  assert.deepEqual(old, before);
  assert.ok((await upgradeExample(item, old)) > 0);
});

test("label the legacy and Cargo projects accurately", async () => {
  assert.match(await ticketsBuildNote(files), /Legacy/);
  const current = await readTree(resolve(home, "examples/tickets"));
  assert.match(await ticketsBuildNote(current), /three locally built services/);
  for (const name of current.keys())
    assert.doesNotMatch(name, /\.wasm$|\.bin$|^schema\//);
});

test("the browser release keeps Rust, script and source metadata out of public files", async () => {
  const result = await build(files);
  assert.equal(result.queries, 4);
  assert.equal(result.account, "tickets");
  for (const path of result.files.keys()) {
    assert.ok(!/\.(?:rs|toml|lock)$|^test\/|^schema\//.test(path), path);
  }
  assert.equal(
    digest(result.files.get("client/client-plugin.wasm")),
    lock.binaries["release/client/client-plugin.wasm"],
  );
});
