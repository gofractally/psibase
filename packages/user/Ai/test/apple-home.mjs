// Real installed Home apps and real local inference. In headless Chromium,
// substitute only the Safari messaging boundary. Reuse both extension scripts
// and launch the sandboxed NSExtensionRequestHandling harness on stdin.
// This does not establish installation or activation in Safari itself.
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { cp, mkdir, mkdtemp, rm } from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { softPasskeys } from "../../Vault/e2e/soft-passkey.mjs";

const {
  PROFILE,
  WALK_NAME,
  CHROME,
  PLAYWRIGHT_CORE,
  PSIBASE_HOST: host,
  PORT,
  PSIBASE_CA,
} = process.env;
assert.equal(host, "tix31.localhost");
assert.equal(PORT, "9657");
const root = host + ":" + PORT;
const network = (app) => "https://" + app + "." + root;
assert.equal(WALK_NAME, "marina42");
assert.equal(PROFILE, path.resolve(PSIBASE_CA, "..", "profile"));
const { chromium } = createRequire(path.join(PLAYWRIGHT_CORE, "package.json"))(
  "playwright-core",
);
const pub = execFileSync("openssl", [
  "x509",
  "-in",
  path.join(PSIBASE_CA, host + ".pem"),
  "-pubkey",
  "-noout",
]);
const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], {
  input: pub,
});
const pin = createHash("sha256").update(der).digest("base64");
const tmp = await mkdtemp(path.join(tmpdir(), "pside-home-check-"));
const out = process.env.AI_TEST_OUTPUT || tmp;
await mkdir(out, { recursive: true });
let context, page, app;
try {
  const copy = path.join(tmp, "device");
  await cp(PROFILE, copy, {
    recursive: true,
    filter: (f) =>
      !path.basename(f).startsWith("Singleton") &&
      path.basename(f) !== "Service Worker",
  });
  context = await chromium.launchPersistentContext(copy, {
    executablePath: CHROME,
    headless: true,
    reducedMotion: "reduce",
    viewport: { width: 1550, height: 970 },
    args: [
      "--ignore-certificate-errors-spki-list=" + pin,
      "--host-resolver-rules=MAP " +
        host +
        " 127.0.0.1, MAP *." +
        host +
        " 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
    ],
  });
  await softPasskeys(context, { prf: true });

  const runner = process.env.APPLE_NATIVE_HARNESS;
  assert(runner && path.isAbsolute(runner));
  const model = "apple-on-device";
  const target = process.argv.includes("--game") ? "cryptopoly" : "pside";
  let approved = false,
    calls = 0;
  const native = (request) =>
    new Promise((resolve, reject) => {
      const child = execFile(runner, [], { timeout: 65000 }, (error, text) =>
        error ? reject(error) : resolve(JSON.parse(text)),
      );
      child.stdin.end(JSON.stringify(request));
    });
  await context.exposeBinding("nativeForTest", async ({ frame }, request) => {
    assert.equal(new URL(frame.url()).origin, network("supervisor"));
    const infer = request.action === "infer";
    if (infer) {
      assert(approved);
      assert.equal(await frame.evaluate(() => navigator.onLine), false);
      assert.equal(request.input.model, model);
      assert(!request.input.tools);
    } else assert.equal(request.action, "status");
    const answer = await native(request);
    if (infer) {
      const content = answer.reply?.choices?.[0]?.message?.content;
      assert(content, answer.error);
      const result = JSON.parse(content);
      if (target === "cryptopoly") {
        const board = JSON.parse(request.input.messages.at(-1).content);
        assert.match(board.rules, /Shortfalls/);
        assert.match(board.history, /1\/0:roll[1-6][1-6]/);
        console.log("Rulebook and history", board.rules.length, board.history.length);
        assert(Number.isInteger(result.index) && board.moves[result.index]);
        console.log(
          "Legal choice",
          result.index,
          JSON.stringify(board.moves[result.index]).slice(0, 88),
        );
      } else
        assert(
          typeof result.message === "string" && Array.isArray(result.edits),
        );
      calls++;
    } else assert(answer.available);
    console.log("Apple native", request.action, calls);
    return answer;
  });
  const resource = (name) =>
    readFileSync(
      fileURLToPath(
        new URL("../apple/Extension/Resources/" + name, import.meta.url),
      ),
      "utf8",
    );
  const missing = process.argv.includes("--absent");
  if (!missing)
    await context.addInitScript({
      content: `(() => {
    if(location.origin!==${JSON.stringify(network("supervisor"))}||location.pathname!=="/host.html")return;
    let receive;
    const runtime = {id:'test-extension',
      onMessage:{addListener:f=>receive=f},
      sendMessage:message=>receive(message,{id:runtime.id,url:location.href,frameId:1,tab:{url:location.ancestorOrigins[0]}}),
      sendNativeMessage:(id,request)=>window.nativeForTest(request)};
    const browser={runtime};
    ${resource("background.js")}
    ${resource("supervisor.js")}
  })();`,
    });
  context.on("request", (req) => {
    const url = new URL(req.url());
    if (url.protocol === "https:" || url.protocol === "http:")
      assert(url.hostname.endsWith("." + host) || url.hostname === host);
  });
  async function openHome(target) {
    await page?.close();
    page = await context.newPage();
    page.on("pageerror", (e) => console.warn("error", e.message.slice(0, 280)));
    page.on("requestfailed", (r) => {
      if (r.url().includes("bridge.")) console.log(r.failure());
    });
    page.on("console", (m) => {
      if (
        /error|denied|failed|bridge\.|Access-Control-Allow|Content-Security-Policy/i.test(
          m.text(),
        )
      )
        console.warn(m.text().slice(0, 220));
    });
    page.on("response", (r) => {
      const u = new URL(r.url());
      if (
        u.origin === network("ai") &&
        (u.pathname === "/app.js" || r.status() >= 400)
      )
        console.warn(r.status(), u.pathname);
    });
    context.setDefaultTimeout(9500);
    await page.goto(network("home") + "/@" + target + "/", {
      waitUntil: "domcontentloaded",
    });
    await page.waitForFunction(
      (name) => window.__home?.account === name,
      WALK_NAME,
      { timeout: 16000 },
    );
    app = page.frameLocator('iframe[data-app="ai"]');
    return page.frameLocator("dialog.http-credential iframe");
  }

  const shot = (name) =>
    page.screenshot({ path: path.join(out, name + ".png") });
  await openHome("ai");
  await app.locator("#cloud-provider").selectOption("apple");
  await shot("setup");
  await app.locator("#connect-apple").click();
  if (missing) {
    await app
      .locator("#apple-status")
      .filter({ hasText: /extension/i })
      .waitFor({ timeout: 16000 });
    assert(await app.locator("#apple-download").isHidden());
    assert(await app.locator("#discovery").isHidden());
    assert(!calls);
    await shot("unavailable");
    console.log("PASS extension missing without cloud fallback");
  } else {
    await app
      .locator(
        '#discovery-list input, #discovery input[type="checkbox"][value="apple-on-device"]',
      )
      .last()
      .check({ timeout: 16000 });
    await shot("ready");
    await app.locator("#discovery-add").click();
    await app.locator("#title").waitFor();
    await saveShare(target, [model]);
    await openHome(target);
    const active = page.frameLocator('iframe[data-app="' + target + '"]');
    const ask = page.frameLocator("#ask-body iframe");
    async function grant() {
      await ask.locator("#allow:enabled").waitFor({ timeout: 18000 });
      assert.match(
        await ask.locator("#title").innerText(),
        new RegExp("@" + target),
      );
      assert(await ask.locator("#tokens").isHidden());
      assert.equal(calls, 0);
      await ask.locator("#calls").selectOption("12");
      await ask.locator("#seconds").selectOption("300");
      await shot("approval");
      await context.setOffline(true);
      assert.equal(await page.evaluate(() => navigator.onLine), false);
      approved = true;
      await ask.locator("#allow").click();
    }
    async function select(id) {
      const field = active.locator(id);
      const name = id === "#ai-mode" ? "Apple Intelligence" : model;
      await field
        .locator("option")
        .filter({ hasText: name })
        .first()
        .waitFor({ state: "attached", timeout: 10000 });
      const label = (await field.locator("option").allTextContents()).find(
        (n) => n.includes(name),
      );
      await field.selectOption({ label });
    }
    if (target === "pside") {
      await active.locator("#state.ok").waitFor({ timeout: 60000 });
      await active.locator("#ai-open").click();
      await active.locator("#ai-ask:enabled").waitFor();
      console.log(await active.locator("#ai-mode").innerText());
      await select("#ai-mode");
      await active
        .locator("#ai-task")
        .fill("Reply with exactly ORCHARD in the message. No edits.");
      await active.locator("#ai-ask").click();
      await grant();
      await active.locator("#ai-ask:enabled").waitFor({ timeout: 80000 });
      console.log("PsiDE", await active.locator("#ai-status").textContent());
      const text = await active.locator("#ai-thread").innerText();
      console.log(text.slice(-220));
      assert.match(text, /Apple Intelligence[\s\S]*ORCHARD/i);
      assert.equal(calls, 1);
      await shot("reply");
      // The second request, from drafting to receiving, starts offline.
      await active
        .locator("#ai-task")
        .fill(
          'In src/main.tsx replace the text "+ Admit" with "+ Enter". Return just that one edit.',
        );
      await active.locator("#ai-ask").click();
      await active.locator("#ai-ask:enabled").waitFor({ timeout: 80000 });
      const updated = await active.locator("#ai-thread").innerText();
      console.log(
        "Second offline request",
        updated.slice(-260),
        await active.locator("#ai-status").textContent(),
      );
      assert.equal(calls, 2);
      assert.match(
        await active.locator(".a-diff").last().innerText(),
        /\+ Enter/,
      );
      assert.equal(await page.locator("#ask-body iframe").count(), 0);
      await shot("edit");
    } else {
      await active.locator("[data-do=new]").click({ timeout: 20000 });
      await active.locator("#count").selectOption("2");
      await active.locator("#opponent").selectOption("watch");
      await active.locator("#ai-refresh").click();
      await select("#ai-model-0");
      await active.locator("#ai-model").selectOption({ index: 0 });
      await shot("table");
      await active.locator("[data-do=start]:enabled").click();
      const run = active.locator("#decision [data-do=ai-round]");
      for (let round = 0; round < 6 && !calls; round++) {
        await run.click();
        for (let i = 0; i < 600; i++) {
          if ((await page.locator("#ask-body iframe").count()) && !approved)
            await grant();
          if ((await run.isVisible()) && (await run.isEnabled())) break;
          await page.waitForTimeout(175);
        }
      }
      console.log(
        "Game",
        (await active.locator("#feed").innerText()).slice(0, 300),
      );
      assert(calls > 0);
      assert(
        !/AI unavailable/i.test(await active.locator("#toast").textContent()),
      );
      await shot("round");
    }
    assert.equal(await page.evaluate(() => navigator.onLine), false);
    console.log("PASS browser offline", target, calls);
  }
} catch (e) {
  console.log("ERROR", e.message);
  for (const f of page?.frames() || [])
    console.log(
      new URL(f.url()).hostname,
      (
        await f
          .locator("body")
          .innerText({ timeout: 500 })
          .catch(() => "")
      ).slice(-620),
    );
  await page?.screenshot({ path: path.join(out, "error.png") }).catch(() => {});
  throw e;
} finally {
  await context?.close();
  await rm(tmp, { recursive: true, force: true });
}
async function saveShare(account, models) {
  await app.locator("#share-" + account).click();
  if (await app.locator("#share-none").isEnabled())
    await app.locator("#share-none").click();
  for (const name of models)
    await app.locator('#share-models input[data-model="' + name + '"]').check();
  await app.locator("#share-save:enabled").click();
  await app.locator("#share-status").filter({ hasText: "Saved" }).waitFor();
  await page.screenshot({ path: path.join(out, "sharing.png") });
}
