// node test/live-funding.mjs RELEASE [ACCOUNT]
// The release must implement the funding contract. Run once for Give and once
// for a newly named service built with the general Rust profile.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { setTimeout as wait } from "node:timers/promises";
import { compileQuery, loadSchema, readAnswer } from "../sdk/pql/pql.js";
import { createLab } from "../live.mjs";
import { testFunding } from "../test-funding.mjs";

const [, , root, account = "give"] = process.argv;
assert(root, "Pass the directory of a compiled release.");
const read = (path) => readFile(join(root, path));
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
const plugin = await read("client/client-plugin.wasm");
const services = {
  [account]: await read("server/" + account + ".wasm"),
  [account + "+1"]: await read("server/" + account + "+1.wasm"),
};
const schema = loadSchema(await read("client-plugin/api/schema.bin"));
const live = compileQuery(
  schema,
  "{ desk { user precision campaigns { id title owner raised goal closed } receipts { id donor amount campaign } } }",
);
const node = await read("client-plugin/api/node.bin");
const ledger = loadSchema(node);
const query = compileQuery(
  ledger,
  "{ desk { campaigns { id raised closed } receipts { id amount } } }",
);
const messages = [];
const lab = await createLab(
  (m) => messages.push(m),
  plugin,
  false,
  services,
  account,
);
let session = 0;
let next = 0;
const send = (m) => lab.handle({ session, ...m });
async function take(type, match = () => true) {
  const expires = Date.now() + 10000;
  while (Date.now() < expires) {
    const index = messages.findIndex(
      (m) => m.type === type && (m.session ?? session) === session && match(m),
    );
    if (index >= 0) return messages.splice(index, 1)[0];
    const fault = messages.find((m) => ["fault", "live-end"].includes(m.type));
    if (fault) assert.fail(fault.message);
    await wait(5);
  }
  assert.fail(
    "No " +
      type +
      " in session " +
      session +
      ". " +
      JSON.stringify(messages.slice(-4)).slice(0, 1000),
  );
}
async function enter(user) {
  lab.start(user, ++session);
  await send({ type: "live", id: ++next, query: live.request });
  const page = await answer();
  assert.equal(page.user, user);
  assert.equal(page.precision, 4);
  return page;
}
async function answer(predicate = () => true) {
  const frame = await take("live", predicate);
  const result = JSON.parse(readAnswer(schema, live, frame.answer));
  assert(!result.errors?.length, JSON.stringify(result.errors));
  return result.data.desk;
}
const call = async (method, args) => {
  const id = ++next;
  await send({ type: "call", id, method, args });
  return take("reply", (m) => m.id === id);
};
const decide = (id, allow) => send({ type: "decision", id, allow });
const create = () =>
  call("create", { title: "Orchard", story: "Plant trees", goal: "5000" });
const donate = (owner = "alice") =>
  call("donate", { campaign: 1, owner, amount: "1000" });
async function wallet(to = "alice") {
  const { app, id, row } = await take("approval");
  assert.equal(app, "tokens");
  assert.equal(row.id, id);
  assert.equal(row.user, "bob");
  assert.equal(row.asker, account);
  assert.equal(row.sender, account);
  assert.equal(row.state, "pending");
  assert.equal(row.what, "payment");
  assert.equal(row.token, 1);
  assert.equal(row.units, "1000");
  assert.equal(row.amount, "0.1000");
  assert.equal(row.from.trustee, "bob");
  assert.equal(row.to.beneficiary, to);
  assert.equal(row.memo, "Campaign 1");
  return id;
}
async function committed(reply, methods) {
  assert(!reply.error, reply.error);
  const receipt = await take("receipt");
  assert.equal(reply.value, receipt.id);
  assert.deepEqual(receipt.methods, methods);
  assert(receipt.trace.includes("transact.processTransaction"));
  assert.deepEqual(receipt.balances, lab.snapshot().balances);
  return receipt;
}

try {
  const { type, ...boot } = await take("boot");
  assert.deepEqual(boot, lab.snapshot());
  assert.equal(boot.account, account);
  assert.equal(boot.pluginSha256, sha(plugin));
  for (const [name, code] of Object.entries(services)) {
    const active = boot.services.find((s) => s.account === name);
    assert.equal(active.source, "project");
    assert.equal(active.sha256, sha(code));
  }
  assert.equal(boot.symbol, "psi");
  assert.equal(boot.balances.alice, 1000000);
  assert.equal(boot.balances.bob, 1000000);
  assert.throws(() => lab.start("tokens", 1), /Unknown test account/);
  assert.equal((await enter("")).campaigns.length, 0);
  assert.match((await create()).error, /sign in/i);
  await enter("alice");
  // This plugin drops and re-opens its service subscription after creation.
  // Real ClientHost holds an identical query dropped in its first second.
  // Keep it open through that interval to test the automatic refresh. A
  // separate pql call below checks a fresh read independently of live events.
  await wait(1050);
  const publication = await committed(await create(), [account + ".create"]);
  const created = await answer((m) => m.block === publication.block);
  assert.equal(created.campaigns[0].title, "Orchard");
  assert.equal(created.campaigns[0].owner, "alice");
  const beforeGift = lab.snapshot();
  assert.equal((await enter("bob")).campaigns[0].raised, 0);

  // Only the owning plugin's presentation can start a decision. A channel
  // cannot send its own Wallet answer by choosing an app or method.
  const declined = donate();
  const first = await wallet();
  assert.throws(() => lab.start("alice", session), /fresh test session/);
  const probe = ++next;
  await send({
    type: "call",
    id: probe,
    app: "tokens",
    method: "decide",
    args: { id: first, allow: true },
  });
  assert.ok((await take("reply", (m) => m.id === probe)).error);
  assert.equal(await decide("wrong", true), false);
  await send({
    type: "decision",
    session: session - 1,
    id: first,
    allow: true,
  });
  assert.equal(await decide(first, false), true);
  assert.match((await declined).error, /declined/i);
  assert.deepEqual(lab.snapshot(), beforeGift);

  // A real Wallet approval can still fail service validation. Both actions
  // must roll back and no confirmed gift may reach the live stream.
  const wrong = donate("carol");
  const second = await wallet("carol");
  assert.notEqual(second, first);
  assert.equal(await decide(first, true), false);
  assert.equal(await decide(second, true), true);
  assert.match((await wrong).error, /missing matching/i);
  assert.deepEqual(lab.snapshot(), beforeGift);

  const approved = donate();
  const third = await wallet();
  assert.equal(await decide(third, true), true);
  assert.equal(await decide(third, true), false);
  const gift = await committed(await approved, [
    "tokens.transfer",
    account + ".donate",
  ]);
  assert.equal(gift.balances.alice, 1001000);
  assert.equal(gift.balances.bob, 999000);
  const page = await answer((m) => m.block === gift.block && m.followed);
  assert.equal(page.campaigns[0].raised, 1000);
  assert.equal(page.receipts.length, 1);
  assert.equal(page.receipts[0].donor, "bob");
  assert.equal(page.receipts[0].amount, 1000);

  // A switch abandons the pending invocation and replaces every channel.
  const old = session;
  const id = ++next;
  await send({
    type: "call",
    method: "donate",
    id,
    args: { campaign: 1, owner: "alice", amount: "1000" },
  });
  const stale = await wallet();
  assert.equal((await enter("alice")).receipts.length, 1);
  await send({ type: "decision", session: old, id: stale, allow: true });
  assert.equal(await decide(stale, true), false);
  assert.equal(lab.snapshot().block, gift.block);

  const close = await committed(await call("close", { campaign: 1 }), [
    account + ".close",
  ]);
  const closed = await answer((m) => m.block === close.block && m.followed);
  assert.equal(closed.campaigns[0].closed, true);
  const fresh = await call("pql", { query: query.request });
  assert(!fresh.error, fresh.error);
  const result = JSON.parse(readAnswer(ledger, query, fresh.value));
  assert.deepEqual(result.data.desk, {
    campaigns: [{ id: 1, raised: 1000, closed: true }],
    receipts: [{ id: 1, amount: 1000 }],
  });
  assert(!messages.some((m) => m.type === "reply" && m.id === id));
  assert(
    !messages.some((m) => ["receipt", "fault", "approval"].includes(m.type)),
  );
  console.log(
    account,
    "· real broker, Wallet, rollback, live subscriptions and PQL passed",
  );
} finally {
  lab.close();
}

if (account === "give") {
  const report = await testFunding(
    new Map([
      ["server/give.wasm", services.give],
      ["server/give+1.wasm", services["give+1"]],
      ["client-plugin/api/node.bin", node],
    ]),
    console.log,
  );
  assert.equal(report.checks, 36);
  assert.equal(report.refused, 19);
}
