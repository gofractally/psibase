import assert from "node:assert/strict";
import test from "node:test";
import { fingerprint } from "../files.mjs";
import { homePublisher, listing, publishWithHome } from "../publish.mjs";
import { upgradeExample } from "../example-upgrade.mjs";
import { localInput } from "../project.mjs";
import { accountName, accountNumber } from "../sdk/account-codec.mjs";
const encode = (x) => new TextEncoder().encode(x);
const json = (x) => encode(JSON.stringify(x));
const parse = (b) => JSON.parse(new TextDecoder().decode(b));
const card = { name: "May Fair", category: "social", summary: "Find an event" };
async function setup() {
  const files = new Map([
    ["psibase.json", json({ account: "fair" })],
    ["profile.json", json(card)],
    ["source/app.tsx", encode("app")],
    ["site/app.js", encode("site")],
  ]);
  const calls = [];
  const session = { user: "fair" };
  const plugin = {
    state: () => session,
    async callAs(...args) {
      calls.push(args);
      if (args[1] === "publishListing") return "cid";
    },
  };
  return {
    r: { files, account: "fair", hash: await fingerprint(files) },
    session,
    calls,
    plugin,
  };
}
test("Home stages one reviewed snapshot, then publishes the listing with that account", async () => {
  const { r, plugin, calls } = await setup();
  const receipt = await publishWithHome(plugin, r, { current: () => true });
  assert.equal(receipt.cid, "cid");
  assert.deepEqual(
    calls.slice(0, -1).map((c) => c[2].path),
    [...r.files.keys()],
  );
  assert.deepEqual(calls.at(-1), [
    "fair",
    "publishListing",
    {
      account: "fair",
      name: "r-" + r.hash,
      title: card.name,
      summary: card.summary,
      category: card.category,
    },
  ]);
});
test("Home uses Invite for primary signup and never stages or releases as a role", async () => {
  const { r, plugin, calls } = await setup();
  const opened = [];
  let acting = false;
  plugin.onState = () => {};
  plugin.accounts = async () => ["fair"];
  const bridge = homePublisher({
    plugin,
    dock: { open: (...args) => opened.push(args) },
    inRole: () => acting,
    onChange() {},
  });
  assert.equal((await bridge.state()).canCreate, true);
  await bridge.create();
  acting = true;
  assert.equal((await bridge.state()).canCreate, false);
  await assert.rejects(bridge.create(), /own sign-in/);
  assert.deepEqual(opened, [["invite", "/"]]);
  await assert.rejects(
    bridge.publish(r, { current: () => true }),
    /own sign-in/,
  );
  assert.equal(calls.length, 0);
  acting = false;
  const stage = plugin.callAs;
  plugin.callAs = async (...args) => {
    await stage(...args);
    acting = true;
  };
  await assert.rejects(bridge.publish(r, { current: () => true }), /changed/);
  assert.deepEqual(
    calls.map((c) => c[1]),
    ["stage"],
  );
});
test("no release after source or identity changes during upload or cancelled storage", async () => {
  for (const cause of ["edit", "switch", "refusal"]) {
    const { r, plugin, session, calls } = await setup();
    let current = true;
    const stage = plugin.callAs;
    plugin.callAs = async (...args) => {
      await stage(...args);
      if (cause === "edit") current = false;
      else if (cause === "switch") session.user = "other";
      else throw Error("Declined");
    };
    await assert.rejects(
      publishWithHome(plugin, r, { current: () => current }),
      /changed|Declined/,
    );
    assert.equal(calls.length, 1);
    assert.equal(calls[0][1], "stage");
  }
});
test("reject an unsupported release before staging any bytes", async () => {
  const { r, plugin, calls } = await setup();
  assert.throws(() => listing(r.files, "elsewhere"), /selected account/);
  for (const [path, data] of [
    ["server/a.wasm", encode("x")],
    ["profile.json", json({ ...card, name: "too long".repeat(10) })],
    ["site/app.js", encode("changed")],
  ]) {
    const files = new Map(r.files).set(path, data);
    await assert.rejects(
      publishWithHome(plugin, { ...r, files }, { current: () => true }),
    );
  }
  assert.equal(calls.length, 0);
});
test("a tagged development handle retains its exact canonical wire name", () => {
  assert.equal(accountName(accountNumber("tda471af705")), "#kt5betwp5itia");
  assert.notEqual(accountName(accountNumber("tda471af706")), "#kt5betwp5itia");
});
test("cached Tickets v1 moves edits, custom files and new filenames atomically", async () => {
  const item = parse(await localInput("examples/index.json")).find(
    (x) => x.folder === "tickets",
  );
  const previous = json({ name: "Tickets", entry: "src/main.tsx" });
  const manifest = encode(
    JSON.stringify(
      {
        ...parse(previous),
        queries: "src/queries",
        schema: "schema/schema.bin",
        sdl: "schema/schema.graphql",
        generated: "src/generated",
        cargo: "tickets-v1",
      },
      null,
      2,
    ) + "\n",
  );
  const old = new Map([
    ["pside.json", manifest],
    ["release/psibase.json", json({ account: "tickets" })],
    ["service/src/lib.rs", encode("// edited")],
    ["notes.md", encode("custom")],
  ]);
  const conflict = new Map(old).set("services/tickets.rs", encode("existing"));
  assert.equal(await upgradeExample(item, conflict), 0);
  assert(conflict.has("service/src/lib.rs"));
  assert((await upgradeExample(item, old)) > 0);
  assert.deepEqual(old.get("services/tickets.rs"), encode("// edited"));
  assert.deepEqual(old.get("notes.md"), encode("custom"));
  assert(!old.has("service/src/lib.rs"));
  assert.equal(parse(old.get("pside.json")).implementation, "rust");
});

test("Home stages a canonical service and query and rejects foreign or incomplete modules", async () => {
  const {r, calls, plugin} = await setup();
  const files = r.files;
  files.set("psibase.json", json({account:"fair",code:{"server/service.wasm":"","server/query.wasm":"+1"}}));
  for (const role of ["service","query"]) {
    files.set("server/" + role + ".wasm", Uint8Array.of(0,97,115,109,1,0,0,0));
    files.set("server/" + role + ".schema.json", json({service:role==="service"?"fair":"fair+1",types:{},actions:{serveSys:{}}}));
  }
  for (const [path,bytes] of [
    ["server/query.schema.json", json({service:"other+1",types:{},actions:{serveSys:{}}})],
    ["server/query.wasm",encode("not wasm")],
    ["server/verify-tkt.wasm",files.get("server/service.wasm")],
  ]) {
    const invalid = new Map(files).set(path, bytes);
    await assert.rejects(publishWithHome(plugin,{...r, files:invalid,hash:await fingerprint(invalid)},{current:()=>true}));
  }
  assert.equal(calls.length,0);
  const receipt=await publishWithHome(plugin,{...r,hash:await fingerprint(files)},{current:()=>true});
  assert.equal(receipt.cid,"cid");
  assert.equal(calls.length,files.size + 1);
});
