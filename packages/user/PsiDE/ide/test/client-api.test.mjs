import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { parseGraphqlSchema } from "../sdk/pql/index.js";

const json = async (path) =>
  JSON.parse(await readFile(new URL("../" + path, import.meta.url), "utf8"));
const pins = await json("prepare-client-api.lock.json");
const { format, accounts } = await json("sdk/client-api.json");

test("client API reference is tied to reviewed plugins and only exposes reachable types", () => {
  assert.equal(format, 1);
  assert.deepEqual(Object.keys(accounts), Object.keys(pins));
  for (const [account, entry] of Object.entries(accounts)) {
    assert.equal(entry.account, account);
    assert.deepEqual([entry.package, entry.sha256], pins[account]);
    assert(entry.methods.length, account);
    const keys = entry.methods.map((m) => m.interface + "." + m.name);
    assert.equal(new Set(keys).size, keys.length, account);
    assert(!entry.methods.some((m) => m.name === "login"), account);
    for (const t of entry.types) {
      assert(!t.name.startsWith("table."), t.name);
      assert(t.signature, t.name);
      assert.doesNotMatch(t.signature, /@\d+/);
    }
    if (entry.live.length) {
      const fields = parseGraphqlSchema(entry.sdl).definitions.find(
        (t) => t.name === "Query",
      ).fields;
      assert.deepEqual(
        entry.live.map((f) => f.name),
        fields.map((f) => f.name),
      );
      assert.match(entry.liveSha256, /^[a-f0-9]{64}$/);
      assert(entry.methods.some((m) => m.name === "live"));
    }
  }
});

test("native and component clients preserve arguments, results and live fields", () => {
  const method = (app, name) =>
    accounts[app].methods.find((m) => m.name === name);
  assert.deepEqual(method("tokens", "create").args, [
    { name: "precision", type: "u8" },
    { name: "max_issued", type: "String" },
  ]);
  assert.equal(method("tokens", "create").result, "Receipt");
  assert.match(method("tokens", "create").description, /precision/);
  assert.equal(
    accounts.tokens.live.find((f) => f.name === "balancesOf").args[0].type,
    "[Int!]!",
  );
  assert.equal(method("nft", "offers").result, "Connection<Offer>");
  assert.equal(method("ipfs", "app_request").interface, "ipfs.apps");
  assert.equal(method("accounts", "set_code").result, "Option<String>");
  assert.equal(method("home", "settings_read").result, "Option<Vec<u8>>");
  assert.equal(
    method("appstore", "request_listing").args.at(-1).type,
    "Listing",
  );
  assert.equal(method("pside", "publishListing").result, "String");
  assert.equal(
    method("transact", "add-action-to-transaction").interface,
    "transact:plugin/api",
  );
  assert.equal(accounts.transact.kind, "wit");
});

test("AI contracts distinguish client calls, scoped jobs and the provider's own controls", () => {
  const ai = new Map(accounts.ai.methods.map((m) => [m.name, m]));
  for (const name of ["status", "models", "find_models", "submit", "poll", "cancel", "infer"]) {
    const proxy = accounts.pside.methods.find(
      (m) => m.name === (name === "infer" ? "ai" : "ai_" + name),
    );
    assert.deepEqual(ai.get(name).args, proxy.args);
    assert.equal(ai.get(name).result, proxy.result);
    assert.match(proxy.description, /PsiDE view only/);
    assert.match(ai.get(name).description, /client plugin/);
  }
  assert.match(ai.get("submit").description, /"purpose"/);
  assert.match(ai.get("poll").description, /queued, running, done/);
  for (const name of ["connect", "disconnect", "settings", "forget", "request", "decide", "decide_tokens", "usage", "list_models", "add_models", "remove_model", "share", "decide_share", "forget_provider", "grants", "revoke"])
    assert.match(ai.get(name).description, /AI view only/);
  assert.equal(ai.has("next") || ai.has("complete"), false);
  assert.match(
    accounts.pside.methods.find((m) => m.name === "github_http").description,
    /repository-scoped Vault/,
  );
});
