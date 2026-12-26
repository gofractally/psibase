// Run from a prepared SDK with an optional funding-compatible service project.
// Uses a real compiler worker, chain worker, Wallet and sandboxed application.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { readTree, serve } from "../host.mjs";
import { createProject } from "../project.mjs";

const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const tree = process.argv[2]
  ? await readTree(process.argv[2])
  : await createProject("give", "funding");
const account = JSON.parse(
  new TextDecoder().decode(tree.get("psibase.json")),
).account;
const endpoint = await serve({ port: 0 });
const origin = "http://127.0.0.1:" + endpoint.address().port;
const engine = process.env.PSIDE_TEST_ENGINE || "chromium";
try {
  const browser = await pw[engine].launch({
    executablePath:
      engine === "webkit" ? process.env.WEBKIT : process.env.CHROME,
  });
  try {
    const p = await browser.newPage({
      acceptDownloads: false,
    });
    // Playwright's built-in block script reads navigator.serviceWorker in
    // every frame. That getter throws in the opaque preview. Block registration
    // without touching the getter or swallowing errors from the app.
    await p.addInitScript(() => {
      if (typeof ServiceWorkerContainer !== "undefined")
        ServiceWorkerContainer.prototype.register = async () => undefined;
    });
    const outside = [];
    await p.route("**/*", (route) => {
      const req = route.request();
      if (new URL(req.url()).origin === origin && req.method() === "GET")
        return route.continue();
      outside.push(req.url());
      return route.abort();
    });
    await p.route(origin + "/chain-agent", (route) =>
      route.fulfill({
        contentType: "text/html",
        body: "<!doctype html><body></body>",
      }),
    );
    p.on("pageerror", (e) => console.error(e.message.slice(0, 180)));
    p.on("console", (m) => console.log(engine, m.text().slice(0, 180)));
    await p.goto(origin + "/chain-agent");
    await p.evaluate(
      async (files) => {
        const { createAgentChain } = await import("./ai-chain.mjs");
        const { createPreview } = await import("./ai-preview.mjs");
        window.tree = new Map(
          files.map(([name, encoded]) => [
            name,
            Uint8Array.from(atob(encoded), (c) => c.charCodeAt(0)),
          ]),
        );
        window.lab = createAgentChain();
        window.preview = createPreview(lab);
      },
      [...tree].map(([name, bytes]) => [
        name,
        Buffer.from(bytes).toString("base64"),
      ]),
    );
    const run = (action, params = {}) =>
      p.evaluate((input) => lab.run(tree, input), { action, ...params });
    const gui = (action, params = {}) =>
      p.evaluate((input) => preview.run(tree, input), { action, ...params });
    const query =
      "{desk{precision campaigns{id owner title raised goal} receipts{id donor amount}}}";
    const live =
      "{desk{user campaigns{id title raised} receipts{id donor amount}}}";
    const start = await run("start", { user: "alice" });
    assert.equal(start.account, account);
    assert.equal(start.user, "alice");
    assert.deepEqual(start.services.map((s) => s.account).sort(), [
      account,
      account + "+1",
    ]);
    assert.equal(start.precision, 4);
    assert.equal(start.balances.alice, 1000000);
    assert.equal(start.balances.bob, 1000000);
    assert.match(start.pluginSha256, /^[0-9a-f]{64}$/);
    const created = await run("call", {
      method: "create",
      args: {
        title: "Library garden",
        story: "A quiet garden for readers",
        goal: "20000",
      },
    });
    assert.deepEqual(created.receipt.methods, [account + ".create"]);
    assert.equal(created.receipt.id, created.reply.value);
    const published = await run("query", { query });
    assert.equal(published.data.data.desk.campaigns[0].title, "Library garden");
    const alice = await gui("open");
    assert.equal(alice.user, "alice");
    assert.match(alice.text, /Library garden/);
    const bob = await run("switch", { user: "bob" });
    assert.equal(bob.user, "bob");
    const first = await gui("inspect");
    assert.equal(first.user, "bob");
    assert.doesNotMatch(first.text, /Signed in as|Common Good/);
    assert.match(first.text, /By @alice/);
    assert.deepEqual(first.errors, []);
    assert.doesNotMatch(first.text, /Local preview/);
    const button = first.controls.find((item) => item.label === "Donate");
    assert.ok(button);
    const donate = () =>
      run("call", {
        method: "donate",
        args: { campaign: 1, owner: "alice", amount: "1000" },
      });
    const request = await donate();
    assert.equal(request.pending.app, "tokens");
    assert.equal(request.pending.row.what, "payment");
    assert.equal(request.pending.row.user, "bob");
    assert.equal(request.pending.row.to.trustee, "alice");
    assert.equal(request.pending.row.units, "1000");
    const id = request.pending.id;
    await assert.rejects(run("approve", { id: "forged" }), /exact current/);
    assert.equal((await run("status")).pending.id, id);
    const declined = await run("decline", { id });
    assert.match(declined.reply.error, /declined/i);
    assert.deepEqual(declined.balances, start.balances);
    assert.equal(declined.block, created.block);
    // Start the second transfer through the app. Only the controller can
    // approve Wallet's presentation. The confirmed reply must reach the UI.
    // Give reopens its query after a transfer. The host throttles identical
    // subscriptions that were released within their first second.
    await p.waitForTimeout(1050);
    await gui("open", {
      steps: [
        { action: "click", target: button.target },
        { action: "fill", target: "#amount", value: "0.1" },
        { action: "click", target: "#review" },
        { action: "click", target: "#confirm" },
      ],
    });
    let second = await run("status");
    for (let i = 0; !second.pending && i < 40; i++) {
      await p.waitForTimeout(50);
      second = await run("status");
    }
    assert.equal(second.pending?.row.what, "payment");
    assert.equal(second.pending.row.units, "1000");
    assert.notEqual(second.pending.id, id);
    await assert.rejects(run("approve", { id }), /exact current/);
    const paid = await run("approve", { id: second.pending.id });
    assert.equal(paid.pending, null);
    assert.deepEqual(paid.receipt.methods, [
      "tokens.transfer",
      account + ".donate",
    ]);
    assert.equal(paid.balances.alice, start.balances.alice + 1000);
    assert.equal(paid.balances.bob, start.balances.bob - 1000);
    await assert.rejects(
      run("approve", { id: second.pending.id }),
      /exact current/,
    );
    assert.match((await gui("inspect")).text, /Donation submitted/);
    await gui("click", { target: "#done" });
    let receipts = await gui("click", { target: "#receipts" });
    for (let i = 0; !receipts.text.includes("Library garden") && i < 30; i++)
      receipts = await gui("inspect");
    assert.match(receipts.text, /Receipt #1/);
    assert.match(receipts.text, /Library garden/);
    const current = await run("live", { query: live });
    assert.equal(current.data.data.desk.user, "bob");
    assert.equal(current.data.data.desk.campaigns[0].raised, 1000);
    assert.equal(current.data.data.desk.receipts[0].donor, "bob");
    const measured=(await run("efficiency")).efficiency;
    assert.equal(measured.source,"Interactive preview");
    assert(measured.methods.some(m=>m.name===account+".donate" && m.peakBytes===13));
    assert(measured.totals.transactions >= 2);
    assert(measured.totals.responseBytes > 0);
    assert(measured.totals.liveBytes > 0);
    assert(measured.totals.deliveryBytes > 0);
    assert.equal(current.efficiency.totals.transactionBytes,measured.totals.transactionBytes);
    const abandoned = await donate();
    assert.ok(abandoned.pending?.id);
    const guest = await run("switch", { user: "" });
    assert.equal(guest.pending, null);
    await assert.rejects(
      run("approve", { id: abandoned.pending.id }),
      /exact current/,
    );
    assert.deepEqual((await run("status")).balances, paid.balances);
    const reset = await run("reset");
    assert.deepEqual(reset.balances, start.balances);
    assert.equal(reset.pending, null);
    assert.equal(reset.user, "alice");
    assert.equal(reset.receipt, undefined);
    assert.equal(reset.efficiency.totals.transactions,0);
    assert.deepEqual(
      (await run("query", { query })).data.data.desk.campaigns,
      [],
    );
    assert.doesNotMatch((await gui("inspect")).text, /Library garden/);
    await p.evaluate(() => {
      preview.dispose();
      lab.dispose();
    });
    assert.equal(await p.locator("iframe").count(), 0);
    assert.deepEqual(outside, []);
    console.log(engine, account, "agent chain checks passed");
  } finally {
    await browser.close();
  }
} finally {
  endpoint.close();
}
