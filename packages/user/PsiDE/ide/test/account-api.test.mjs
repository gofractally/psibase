import test from "node:test";
import assert from "node:assert/strict";
import {
  linkedAccounts,
  apiCatalog,
  apiSections,
  builtAccounts,
} from "../account-api.mjs";
import { projectInfo } from "../app-view.mjs";
import { readTree } from "../host.mjs";
import { fileURLToPath } from "node:url";
const enc = (s) => new TextEncoder().encode(s);
test("one project API per service even when exporting schema copies", () => {
  const schema = enc('{"schema":{"service":"tickets"}}');
  const docs = enc("checked project docs");
  const exported = enc("exported docs");
  const entries = [
    ["source/extra/service.schema.json", enc('{"schema":{"service":"extra"}}')],
    ["interfaces/tickets/service.schema.json", schema],
    ["interfaces/tickets/service.docs.json", exported],
  ];
  assert.equal(builtAccounts(new Map(entries))[0].docs, exported);
  entries.push(
    ["schema/tickets.json", schema],
    ["schema/tickets.docs.json", docs],
  );
  for (const rows of [entries, [...entries].reverse()]) {
    const result = builtAccounts(new Map(rows));
    assert.equal(result.length, 1);
    assert.equal(result[0].path, "schema/tickets.json");
    assert.equal(result[0].docs, docs);
  }
});
test("Tickets combines component, policy and Cargo dependencies, excluding local implementations", async () => {
  const files = await readTree(
    fileURLToPath(new URL("../examples/tickets", import.meta.url)),
  );
  const { index, clients } = await apiCatalog();
  const rows = linkedAccounts(files, projectInfo(files).parts, index);
  assert.deepEqual(rows.map((r) => r.name).sort(), [
    "accounts",
    "appstore",
    "home",
    "http",
    "ipfs",
    "nft",
    "tokens",
    "transact",
    "verify-r1",
  ]);
  for (const name of ["tokens", "nft", "appstore"]) {
    const row = rows.find((r) => r.name === name);
    assert(row.sources.includes("Cargo.toml"));
    const api = new Map(
      apiSections(index.accounts[name], clients.accounts[name]),
    );
    assert(api.get("Actions")?.length, name);
    assert(api.get("Client")?.length, name);
    assert(api.get("Queries")?.length, name);
  }
  assert(
    rows.find((r) => r.name === "nft").sources.includes("services/tickets.cpp"),
  );
  assert(rows.find((r) => r.name === "tokens").reason.includes("Wallet"));
  assert.deepEqual(rows.find((r) => r.name === "appstore").methods, [
    "listIfReady",
  ]);
  assert(
    index.accounts.tokens.actions.some(
      (entry) =>
        entry.name === "transfer" && entry.signature.includes("token_id"),
    ),
  );
});
test("new and imported projects follow edited account declarations, without matching ordinary Rust crates", () => {
  const f = new Map([
    [
      "release/psibase.json",
      enc(
        JSON.stringify({
          account: "day",
          dependencies: {
            "new-account": { reason: "Read events" },
            "../bad": {},
            day: {},
          },
        }),
      ),
    ],
    [
      "Cargo.toml",
      enc(
        '[dependencies]\nserde = "1"\n[package.metadata.psibase.dependencies]\nNft = "0.29.0"',
      ),
    ],
  ]);
  assert.deepEqual(
    linkedAccounts(f)
      .map((d) => d.name)
      .sort(),
    ["new-account", "nft"],
  );
  f.set("release/psibase.json", enc("{"));
  assert.deepEqual(
    linkedAccounts(f)
      .map((d) => d.name)
      .sort(),
    ["nft"],
  );
  assert.deepEqual(apiSections(undefined, undefined), []);
});
