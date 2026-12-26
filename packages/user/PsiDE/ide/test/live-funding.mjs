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
let deskId;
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
  deskId = ++next;
  await send({ type: "live", id: deskId, query: live.request });
  const page = await answer();
  assert.equal(page.user, user);
  assert.equal(page.precision, 4);
  return page;
}
async function answer(predicate = () => true) {
  const frame = await take("live", (m) => m.id === deskId && predicate(m));
  const result = JSON.parse(readAnswer(schema, live, frame.answer));
  assert(!result.errors?.length, JSON.stringify(result.errors));
  return result.data.desk;
}
async function watch(selection) {
  const id = ++next;
  const prepared = compileQuery(schema, selection);
  await send({ type: "live", id, query: prepared.request });
  return {
    id,
    read: async (predicate = () => true) => {
      const frame = await take("live", (m) => m.id === id && predicate(m));
      const answer = JSON.parse(readAnswer(schema, prepared, frame.answer));
      assert(!answer.errors?.length, JSON.stringify(answer.errors));
      return answer.data;
    },
    stop: () => send({ type: "stop", id }),
  };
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
  const mine = await watch("{desk(mine:true){campaigns{id title}}}");
  assert.deepEqual((await mine.read()).desk.campaigns, []);
  const publication = await committed(await create(), [account + ".create"]);
  const created = await answer((m) => m.block === publication.block);
  assert.equal(created.campaigns[0].title, "Orchard");
  assert.equal(created.campaigns[0].owner, "alice");
  assert.deepEqual(
    (await mine.read((m) => m.block === publication.block)).desk.campaigns,
    [{ id: 1, title: "Orchard" }],
  );
  await mine.stop();
  // A refused payment must leave all chain state unchanged. Reads and rejected
  // attempts still contribute to the session’s efficiency measurements.
  const { efficiency: startMeter, ...beforeGift } = lab.snapshot();
  function checkUnpaid() {
    const { efficiency, ...ledger } = lab.snapshot();
    assert.deepEqual(ledger, beforeGift);
    assert(efficiency.totals.queries > startMeter.totals.queries);
  }
  assert.equal((await enter("bob")).campaigns[0].raised, 0);

  const story = await watch("{story(id:1)}");
  assert.equal((await story.read()).story, "Plant trees");
  const owned = await watch("{desk(mine:true){campaigns{id owner}}}");
  assert.deepEqual((await owned.read()).desk.campaigns, []);
  const contributions = await watch("{desk(mine:true){receipts{id amount}}}");
  assert.deepEqual((await contributions.read()).desk.receipts, []);
  const title = await watch("{desk(id:1){campaigns{title}}}");
  assert.deepEqual((await title.read()).desk.campaigns, [{ title: "Orchard" }]);
  const single = await watch("{desk(id:1){campaigns{id raised}}}");
  assert.deepEqual((await single.read()).desk.campaigns, [
    { id: 1, raised: 0 },
  ]);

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
  checkUnpaid();

  // A real Wallet approval can still fail service validation. Both actions
  // must roll back and no confirmed gift may reach the live stream.
  const wrong = donate("carol");
  const second = await wallet("carol");
  assert.notEqual(second, first);
  assert.equal(await decide(first, true), false);
  assert.equal(await decide(second, true), true);
  assert.match((await wrong).error, /missing matching/i);
  checkUnpaid();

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

  assert.deepEqual(
    (await contributions.read((m) => m.block === gift.block)).desk.receipts,
    [{ id: 1, amount: 1000 }],
  );
  assert.deepEqual(
    (await single.read((m) => m.block === gift.block)).desk.campaigns,
    [{ id: 1, raised: 1000 }],
  );
  assert(
    !messages.some(
      (m) =>
        m.type === "live" &&
        m.block === gift.block &&
        [story.id, owned.id, title.id].includes(m.id),
    ),
    "An unrelated donation republished a story or an owner page",
  );
  for (const reader of [story, owned, contributions, single, title])
    await reader.stop();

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
  // Displace Alice's campaign beyond the default window and open Bob's receipt link.
  // These exercise the service indexes, not a mock of the application.
  await enter("bob");
  for (let i = 2; i <= 65; i++) {
    const row = await committed(
      await call("create", {
        title: "Community garden " + i,
        story: "x".repeat(2000),
        goal: "5000",
      }),
      [account + ".create"],
    );
    const inserted = await answer((m) => m.block === row.block);
    assert.equal(inserted.campaigns[0].id, i);
    assert(inserted.campaigns.length <= 64);
  }
  const firstPage = await enter("alice");
  assert.equal(firstPage.campaigns.length, 64);
  assert.equal(firstPage.campaigns.at(-1).id, 2);
  const secondPage = await watch("{desk(before:2){campaigns{id}}}");
  assert.deepEqual((await secondPage.read()).desk.campaigns, [{ id: 1 }]);
  const ownPage = await watch("{desk(mine:true){campaigns{id owner}}}");
  assert.deepEqual((await ownPage.read()).desk.campaigns, [
    { id: 1, owner: "alice" },
  ]);
  const oldReceiptLink = await watch("{desk(id:1){campaigns{id title}}}");
  assert.deepEqual((await oldReceiptLink.read()).desk.campaigns, [
    { id: 1, title: "Orchard" },
  ]);
  const originalStory = await watch("{story(id:1)}");
  assert.equal((await originalStory.read()).story, "Plant trees");
  // Alice's newer gifts must never hide Bob's sole older receipt from him.
  for (const reader of [secondPage, ownPage, oldReceiptLink, originalStory])
    await reader.stop();
  for (let i = 2; i <= 65; ++i) {
    const pending = call("donate", { campaign: 2, owner: "bob", amount: "10" });
    const approval = await take("approval");
    assert.equal(approval.app, "tokens");
    assert.equal(approval.row.user, "alice");
    assert.equal(approval.row.to.trustee, "bob");
    assert.equal(approval.row.memo, "Campaign 2");
    assert.equal(await decide(approval.id, true), true);
    const row = await committed(await pending, [
      "tokens.transfer",
      account + ".donate",
    ]);
    const latest = await answer((m) => m.block === row.block);
    assert.equal(latest.receipts[0].id, i);
    assert(latest.receipts.length <= 64);
  }
  const recent = await enter("bob");
  assert.equal(recent.receipts.length, 64);
  assert.equal(recent.receipts.at(-1).id, 2);
  const previousReceipts = await watch("{desk(before:2){receipts{id}}}");
  assert.deepEqual((await previousReceipts.read()).desk.receipts, [{ id: 1 }]);
  const myReceipts = await watch(
    "{desk(mine:true){receipts{id campaign amount donor}}}",
  );
  assert.deepEqual((await myReceipts.read()).desk.receipts, [
    { id: 1, campaign: 1, amount: 1000, donor: "bob" },
  ]);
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
