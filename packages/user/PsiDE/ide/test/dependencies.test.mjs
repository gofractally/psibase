import test from "node:test";
import assert from "node:assert/strict";
import { readTree } from "../host.mjs";
import { fileURLToPath } from "node:url";
import { projectInfo } from "../app-view.mjs";
import { apiCatalog, linkedAccounts } from "../account-api.mjs";
import { dependencyPicker } from "../dependencies.mjs";
import { createProject } from "../project.mjs";
import { sourceLayout } from "../layout.mjs";
import { validateCargo } from "../cargo.mjs";
import { buildWithArtifacts, verifyBundle, withSource } from "../verify.mjs";

const encode = (s) => new TextEncoder().encode(s);
const read = (files, path = "psibase.json") =>
  JSON.parse(new TextDecoder().decode(files.get(path)));
const catalog = await apiCatalog();
const picker = (files) =>
  dependencyPicker({ files, ...catalog, parts: projectInfo(files).parts });
const single = (text, path = "psibase.json") => new Map([[path, encode(text)]]);

test("Tickets edits are restricted to the runtime manifest for both implementations", async () => {
  const files = await readTree(
    fileURLToPath(new URL("../examples/tickets", import.meta.url)),
  );
  const before = new Map(files),
    m = picker(files);
  for (const account of ["tickets", "tickets+1", "verify-tkt"])
    assert.throws(() => m.apply(account, "remove"), /external/);
  assert.throws(() => m.apply("appstore", "remove"), /required/);
  assert.throws(() => m.apply("tokens", "add"), /already/);
  assert.throws(() => m.apply("chat", "add", "X".repeat(161)), /160/);
  assert.deepEqual(files, before);
  m.apply("chat", "add", "  Help attendees find a seat  ");
  const after = read(files);
  assert.equal(after.dependencies.chat.reason, "Help attendees find a seat");
  assert.deepEqual(
    after.dependencies["verify-tkt"],
    read(before).dependencies["verify-tkt"],
  );
  assert.throws(() => m.apply("chat", "remove"), /changed/);
  picker(files).apply("tokens", "remove");
  const linked = linkedAccounts(files, projectInfo(files).parts, catalog.index);
  assert(
    linked.some(
      (d) => d.name === "tokens" && !d.sources.includes("psibase.json"),
    ),
  );
  picker(files).apply("chat", "remove");
  assert(!Object.hasOwn(read(files).dependencies, "chat"));
  for (const [path, data] of before)
    if (path !== "psibase.json") assert.equal(files.get(path), data, path);
  for (const implementation of ["rust", "cpp"]) {
    const inputs = sourceLayout(files);
    validateCargo(
      inputs,
      { ...read(files, "pside.json"), implementation },
      read(inputs, "release/psibase.json"),
    );
  }
});

test("legacy arrays convert on save, unrelated manifest text and schema pins survive", () => {
  const path = "release/psibase.json";
  const files = single(
    '{"account":"hall","dependencies":["@nft","ipfs"],"x":9007199254740999}\n',
    path,
  );
  assert.equal(picker(files).apply("tokens", "add"), path);
  assert.deepEqual(read(files, path).dependencies, {
    nft: {},
    ipfs: {},
    tokens: {},
  });
  assert.match(new TextDecoder().decode(files.get(path)), /9007199254740999/);
  const pinned = { tokens: { schema: "a".repeat(64), reason: "Payments" } };
  const copy = single(
    JSON.stringify({ account: "hall", dependencies: pinned }),
  );
  picker(copy).apply("pside", "add", "Edit source");
  picker(copy).apply("pside", "remove");
  assert.deepEqual(read(copy).dependencies, pinned);
});

test("refuse invalid, ambiguous and stale edits without mutating the project", () => {
  for (const text of [
    "{}",
    "bad",
    '{"account":"hall","dependencies":null}',
    '{"account":"hall","dependencies":["nft","@nft"]}',
    '{"account":"hall","dependencies":{"nft":{},"\\u006eft":{}}}',
    '{"account":"hall","dependencies":{"tokens":{"reason":4}}}',
    '{"account":"hall","dependencies":{"__proto__":{}}}',
  ]) {
    const files = single(text);
    assert.throws(() => picker(files));
    assert.deepEqual(files, single(text));
  }
  const files = single('{"account":"hall"}');
  const m = picker(files);
  assert.throws(() => m.apply("no-such-sdk-account", "add"));
  files.set("release/psibase.json", files.get("psibase.json"));
  assert.throws(() => picker(files), /two/);
  assert.throws(() => m.apply("tokens", "add"), /changed/);
});

test("a starter with a new dependency builds and verifies with the same SDK", async () => {
  const files = await createProject("hall", "react");
  picker(files).apply("tokens", "add", "Show balances");
  const built = await buildWithArtifacts(files);
  assert.equal(read(built.files).dependencies.tokens.reason, "Show balances");
  const report = await verifyBundle(withSource(files, built.files));
  assert(report.ok, report.summary);
});
