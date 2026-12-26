// Run with PLAYWRIGHT_CORE and CHROME as for home.mjs or pass --webkit.
// Uses the actual app, provider picker and dock. Substitutes the outer
// Home frame and client plugin. All requests are fulfilled in memory.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const { PLAYWRIGHT_CORE, CHROME } = process.env;
const { chromium, webkit } = createRequire(
  PLAYWRIGHT_CORE ? resolve(PLAYWRIGHT_CORE, "package.json") : import.meta.url,
)("playwright-core");
const browser = process.argv.includes("--webkit")
  ? await webkit.launch({ executablePath: process.env.WEBKIT })
  : await chromium.launch({ executablePath: CHROME });
const home = "https://home.pside-fixture.test";
const app = "https://ai.pside-fixture.test";
const site = new URL("../site/", import.meta.url);
const deps = new URL("../../PsiDE/ide/sdk/deps/", import.meta.url);

function fixture() {
  const user = { status: "live", user: "alice", session: 1 };
  let changed, onState;
  const test = window.test = {
    calls: [],
    settings: { models: [], discovery: {} },
    reload: () => onState(user),
    source: (model, connection, apps = []) => ({
      model, provider: "openai", connection, id: connection, apps,
      origin: "https://api.openai.com", ready: true, connected: true,
    }),
    switchUser() {
      user.session++;
      user.user = "bob";
      this.settings = { models: [] };
      changed(user);
      onState(user);
    },
  };
  test.settings.models.push(test.source("alpha", "a"), test.source("beta", "b"));
  test.plugin = {
    state: () => user,
    onSession(fn) { changed = fn; },
    onState(fn) { onState = fn; fn(user); },
    async call(method, args) {
      const { settings } = test;
      if (method === "settings") return JSON.stringify(settings);
      if (method === "usage" || method === "grants") return "[]";
      test.calls.push({ method, args });
      if (method === "share") {
        if (test.fail) throw Error("Could not save.");
        if (test.suspend) await new Promise((ok) => { test.resume = ok; });
        if (test.stale) return;
        for (const item of settings.models) {
          item.apps = item.apps.filter((app) => app !== args.app);
          if (JSON.parse(args.connections).includes(item.connection)) item.apps.push(args.app);
        }
      } else if (method === "connect") {
        if (test.fail) throw Error("Enable Apple Intelligence on this Mac.");
        settings.discovery.apple = { origin: "on-device", version: "1" };
      } else if (method === "list_models") {
        return JSON.stringify({ version: "1", models: [{ id: "apple-on-device" }] });
      } else if (method === "add_models") {
        const { provider, origin, models } = JSON.parse(args.config);
        for (const id of models) settings.models.push({
          ...test.source(id, "new"), provider, origin,
        });
      } else throw Error("Unexpected call to " + method);
    },
  };
}

try {
  const page = await browser.newPage({ viewport: { width: 412, height: 840 } });
  page.setDefaultTimeout(6000);
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.addInitScript(fixture);
  await page.route("**/*", (route) => {
    const url = new URL(route.request().url());
    if (url.origin === home)
      return route.fulfill({ contentType: "text/html", body: "<!doctype html><body></body>" });
    if (url.origin !== app) return route.abort();
    if (url.pathname === "/common/common-lib.js")
      return route.fulfill({
        contentType: "text/javascript",
        body: 'import { dock } from "/deps/common-lib.js"; export { dock }; export const clientPlugin = () => { void dock.ready; return window.test.plugin; };',
      });
    const sdk = url.pathname.startsWith("/deps/");
    const file = url.pathname.split("/").pop() || "index.html";
    if (!/^[a-zA-Z0-9.-]+\.(js|html|css)$/.test(file)) return route.abort();
    return route.fulfill({ path: fileURLToPath(new URL(file, sdk ? deps : site)) });
  });
  await page.goto(home);
  await page.evaluate((app) => {
    const frame = document.createElement("iframe");
    frame.width = "380";
    frame.height = "800";
    frame.src = app + "/";
    const send = (type, fields) =>
      frame.contentWindow.postMessage({ dock: 1, type, ...fields }, app);
    window.opens = [];
    window.navigate = (path) => send("route", { path });
    addEventListener("message", ({ origin, data }) => {
      if (origin !== app || data.dock !== 1) return;
      if (data.type === "ask-word") send("word", { word: "fixture" });
      if (data.type === "hello") send("hello", { account: "alice", shown: true });
      if (data.type === "go") frame.src = app + data.path;
      if (data.type === "open-app") window.opens.push([data.app, data.path]);
    });
    document.body.append(frame);
  }, app);
  const ai = page.frameLocator("iframe");
  const el = (s) => ai.locator("#" + s);
  const view = (fn) => ai.locator("body").evaluate(fn);
  const opened = () => page.evaluate(() => window.opens);
  const setup = async () => {
    await page.evaluate(() => window.navigate("/?share=pside"));
    await el("pside").waitFor();
    await el("share-models input").first().waitFor();
    assert.ok(await el("recipient").isHidden());
    assert.equal(await view(() => test.calls.length), 0);
  };
  const save = () => el("share-save").click();
  const didReturn = async () => {
    await page.waitForFunction(() => window.opens.length === 1);
    assert.deepEqual(await opened(), [["pside", ""]]);
    await page.evaluate(() => { window.opens.length = 0; });
    await el("overview").waitFor();
  };

  // Normal, unsolicited shares remain in AI. Navigate an already-open frame.
  await el("share-pside").click();
  await el("share-models input").first().check();
  await save();
  await el("share-status").filter({ hasText: "Saved" }).waitFor();
  assert.deepEqual(await opened(), []);
  await setup();
  assert.ok(await el("share-save").isDisabled());
  await el("share-models input").last().check();
  await view(() => { test.fail = true; });
  await save();
  await el("share-status").filter({ hasText: "Could not save" }).waitFor();
  await view(() => { test.fail = false; test.stale = true; });
  await save();
  await el("share-status").filter({ hasText: "access changed" }).waitFor();
  assert.deepEqual(await opened(), []);
  await view(() => { test.stale = false; });
  await save();
  await didReturn();
  assert.deepEqual(await view(() => test.calls.at(-1).args), { app: "pside", connections: '["b"]' });

  // Check and add a new Apple model. Existing private models stay private.
  await setup();
  await el("pside-apple").click();
  await view(() => { test.fail = true; });
  await el("connect-apple").click();
  await el("apple-status").filter({ hasText: "Enable Apple" }).waitFor();
  await view(() => { test.fail = false; });
  await el("connect-apple").click();
  await el("discovery-list input").check();
  await el("discovery-add").click();
  await el("share-models input[data-provider=apple]").waitFor();
  assert.equal(await el("share-models input:checked").count(), 1);
  assert.ok(await el("share-models input[data-provider=apple]").isChecked());
  assert.ok(await view(() => test.calls.every(({method}) => method !== "share")));
  await save();
  await didReturn();
  assert.deepEqual(await view(() => test.calls.at(-1).args), { app: "pside", connections: '["new"]' });

  // First-time setup and cancelling never grant or send a model request.
  await setup();
  await view(() => { test.settings.models = []; test.reload(); });
  await el("setup").waitFor();
  await el("pside-apple").click();
  assert.equal(await el("cloud-provider").inputValue(), "apple");
  await el("connect-apple").click();
  await el("discovery-list input").check();
  await el("discovery-add").click();
  await el("share-models input:checked").waitFor();
  await el("pside-back").click();
  await didReturn();
  assert.deepEqual(await view(() => test.calls.map((c) => c.method)), [
    "connect", "list_models", "add_models",
  ]);

  // The setup guide carries just the destination. No model is selected.
  await setup();
  await el("local-guide").click();
  await el('connect-lmstudio[href*="share=pside"]').waitFor({ state: "attached" });
  await view(async () => (await import("/common/common-lib.js")).dock.ready);
  const link = new URL(await el("connect-lmstudio").getAttribute("href"), app);
  assert.equal(link.searchParams.get("share"), "pside");
  assert.equal(link.searchParams.get("setup"), "lmstudio");

  // Abandon the pending return if the active Home session changes.
  await setup();
  await el("share-models input").first().check();
  await view(() => { test.suspend = true; });
  await save();
  await view(() => { test.switchUser(); test.resume(); });
  await el("overview").waitFor();
  assert.deepEqual(await opened(), []);
  assert.deepEqual(errors, []);
  console.log("PASS · PsiDE model setup, explicit grants, dock return and session change");
} finally {
  await browser.close();
}
