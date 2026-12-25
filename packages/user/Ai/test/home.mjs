// Run after deploying PsiDE to the disposable network. Use only an existing
// local smoke-test login. The copy is removed on exit. The only simulated
// component is the provider response from /ai/infer. Never send a real prompt.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cp, mkdtemp, rm, mkdir } from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";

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
let toolCalls = 0;
const debug = process.argv.includes("--debug");
const panel = debug || process.argv.includes("--panel");
const allowAdd = process.argv.includes("--add-to-test-account");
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
    filter: (f) => !path.basename(f).startsWith("Singleton"),
  });
  context = await chromium.launchPersistentContext(copy, {
    executablePath: CHROME,
    headless: true,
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

  await context.route("**/*", (route) => {
    const url = new URL(route.request().url());
    if (!["http:", "https:"].includes(url.protocol)) return route.continue();
    if (url.host === "bridge.tix31.localhost:9667") {
      if (
        ["/ai/session", "/ai/refresh", "/ai/disconnect"].includes(url.pathname)
      )
        return route.continue();
      if (url.pathname === "/ai/infer") {
        const h = route.request().headers();
        const headers = {
          "access-control-allow-origin": network("ai"),
          "access-control-allow-headers": "Content-Type, X-PsiDE-AI",
          "access-control-allow-methods": "POST",
          "access-control-allow-private-network": "true",
        };
        if (route.request().method() === "OPTIONS")
          return route.fulfill({ headers, status: 204 });
        assert.equal(h.origin, network("ai"));
        const request = route.request().postDataJSON();
        assert.equal(request.provider, "local");
        assert.equal(request.format, "chat");
        assert.ok(request.input.messages.length);
        console.log("Companion infer intercepted at @ai only.");
        if (panel) {
          const tools = request.input.tools.map((x) => x.function.name);
          assert.ok(tools.includes("exec_command") && tools.includes("finish"));
          assert.ok(tools.includes("debug"));
          const first = ++toolCalls === 1;
          let name = first ? "exec_command" : "finish";
          let args = first
            ? { cmd: "ls" }
            : { message: "The workspace listing is complete." };
          if (debug) {
            const prompt = request.input.messages.at(-1).content;
            const path = "services/examples.cpp";
            const actions = [
              {
                action: "launch",
                path,
                method: "tables",
                args: "[13,6]",
                breakpoints: [{ path, line: 4 }],
              },
              { action: "inspect", frame: 0, name: "guests" },
              { action: "stepOver" },
              { action: "continue" },
            ];
            const command = actions[toolCalls - 1];
            name = command ? "debug" : "finish";
            args = command ?? { message: "The debugger returned 3." };
            if (toolCalls > 1) {
              const context = JSON.parse(prompt.split("\n").at(-1));
              const reply = JSON.parse(context.toolResults.at(-1).result);
              if (toolCalls === 2) assert.equal(reply.reason, "breakpoint");
              if (toolCalls === 3) assert.equal(reply.locals[0].value, "13");
              if (toolCalls === 4) assert.equal(reply.reason, "step");
              if (toolCalls === 5) assert.equal(reply.result, 3);
            }
          } else if (!first) {
            const prompt = request.input.messages.at(-1).content;
            assert.match(prompt, /index\.html/);
            assert.match(prompt, /exec_command/);
          }
          console.log("Returning native tool", toolCalls, name);
          if (toolCalls > (debug ? 5 : 3)) return route.abort();
          return route.fulfill({
            headers,
            json: {
              reply: JSON.stringify({
                choices: [
                  {
                    finish_reason: "tool_calls",
                    message: {
                      role: "assistant",
                      content: null,
                      tool_calls: [
                        {
                          id: "test-" + toolCalls,
                          type: "function",
                          function: { name, arguments: JSON.stringify(args) },
                        },
                      ],
                    },
                  },
                ],
              }),
              remaining: 72 - toolCalls,
            },
          });
        }
        return route.fulfill({
          headers,
          json: {
            reply: JSON.stringify({
              choices: [{ message: { role: "assistant", content: "ok" } }],
            }),
            remaining: 71,
          },
        });
      }
      return route.abort();
    }
    if (
      (url.host !== root && !url.host.endsWith("." + root)) ||
      url.pathname === "/ai/propose" ||
      url.pathname === "/publish"
    ) {
      return route.abort();
    }
    return route.continue();
  });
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
  await page.goto(network("home") + "/@ai/", { waitUntil: "domcontentloaded" });
  await page.waitForFunction(
    (name) => window.__home?.account === name,
    WALK_NAME,
    { timeout: 16000 },
  );
  console.log("Home test login ready");
  app = page.frameLocator('iframe[data-app="ai"]');
  const store = page.frameLocator('iframe[data-app="appstore"]');
  const add = store
    .getByRole("button", { name: "Add app", exact: true })
    .first();

  for (let i = 0; i < 45; i++) {
    if (
      (await page.locator('iframe[data-app="ai"]').count()) &&
      (await app
        .locator("#connect-local")
        .isVisible()
        .catch(() => false))
    )
      break;
    if (
      (await page.locator('iframe[data-app="appstore"]').count()) &&
      (await add.isVisible().catch(() => false))
    ) {
      if (!allowAdd) throw Error("Account has not yet added AI.");
      assert.equal(
        await page.evaluate(() => window.__home?.account),
        WALK_NAME,
      );
      await store
        .locator('img[src*="/listing/ai/icon"]')
        .first()
        .waitFor({ state: "attached" });
      await add.click();
      console.log("Added AI to the disposable account");
      break;
    }
    await page.waitForTimeout(180);
  }
  await app.locator("#connect-local:enabled").waitFor();
  await app.locator("#connect-local").click();
  await app.locator("#disconnect").waitFor();
  await app.locator("#budget:not(:empty)").waitFor();
  console.log("Connected", await app.locator("#budget").textContent());
  await app.locator("body").evaluate(async () => {
    const { dock } = await import("/common/common-lib.js");
    dock.open("pside", "/");
  });
  const ide = page.frameLocator('iframe[data-app="pside"]');
  await ide.locator("#state.ok").waitFor({ timeout: 30000 });
  const ask = page.frameLocator("#ask-body iframe");
  if (panel) {
    if (debug) {
      await ide.locator("#new-project").click();
      await ide.locator("#starter-type").selectOption("cpp");
      await ide.locator("#app-name").fill("examples");
      await ide.locator("#app-name").press("Enter");
      await ide.locator("#starter").waitFor({ state: "hidden" });
      await ide.locator("#state.ok").waitFor({ timeout: 90000 });
    }
    await ide.locator("#ai-open").click();
    await ide.locator("#ai-ask:enabled").waitFor();
    console.log("Assistant options", await ide.locator("#ai-mode").innerText());
    await ide.locator("#ai-mode").selectOption("shared");
    await ide
      .locator("#ai-task")
      .fill(
        debug
          ? "Debug the tables example with 13 guests and 6 seats. Inspect guests, step, and return the result."
          : "Use ls to inspect this project and then finish without editing.",
      );
    await ide.locator("#ai-ask").click();
    await ide.locator("#ai-submit:enabled").click();
    await ask.locator("#allow").waitFor({ timeout: 18000 });
    assert.match(await ask.locator("#title").textContent(), /@pside/);
    assert.match(await ask.locator("#purpose").textContent(), /PsiDE/);
    assert.match(await ask.locator("#scope").textContent(), /function/);
    await ask.locator("#calls").selectOption("12");
    await ask.locator("#seconds").selectOption("300");
    await page.waitForTimeout(650);
    await page.screenshot({ path: path.join(out, "panel-approval.png") });
    await ask.locator("#allow").click();
    await ide.locator("#ai-ask:enabled").waitFor({ timeout: 45000 });
    const text = await ide.locator("#ai-thread").innerText();
    console.log("Activity", text.slice(-600));
    console.log(
      "Assistant status",
      await ide.locator("#ai-status").textContent(),
    );
    assert.equal(toolCalls, debug ? 5 : 2);
    assert.match(
      text,
      debug ? /debugger returned 3/ : /workspace listing is complete/,
    );
    await page.screenshot({ path: path.join(out, "panel-reply.png") });
    await page.keyboard.press("Escape");
  } else {
    const req = {
      provider: "local",
      format: "chat",
      purpose: "Play one turn",
      input: { messages: [{ role: "user", content: "Choose a move." }] },
    };
    const agent = (method, args = {}) =>
      ide.locator("body").evaluate(
        async (_, [method, args]) => {
          const { clientPlugin } = await import("./sdk/deps/common-lib.js");
          return clientPlugin().call(method, args);
        },
        [method, args],
      );
    console.log("Status", await agent("ai_status"));
    const job = agent("ai_submit", { request: JSON.stringify(req) }).catch(
      (e) => {
        console.warn(e.message.slice(0, 300));
        return false;
      },
    );
    await ask.locator("#allow").waitFor();
    assert.match(await ask.locator("#title").textContent(), /@pside/);
    assert.equal(await ask.locator("#purpose").textContent(), req.purpose);
    await ask.locator("#calls").selectOption("12");
    await ask.locator("#seconds").selectOption("300");
    await page.waitForTimeout(650);
    await page.screenshot({ path: path.join(out, "approved.png") });
    await ask.locator("#allow").click();
    const id = await job;
    assert.ok(id);
    for (let i = 0; i < 40; i++) {
      const result = JSON.parse(await agent("ai_poll", { id }));
      console.log("result", result);
      if (result.state === "done") {
        assert.equal(JSON.parse(result.reply).choices[0].message.content, "ok");
        break;
      }
      assert.notEqual(result.state, "failed");
      assert.ok(i < 39);
      await page.waitForTimeout(200);
    }
    console.log("Test direct synchronous call");
    const result = await agent("ai", { request: JSON.stringify(req) });
    assert.equal(JSON.parse(result).choices[0].message.content, "ok");
    console.log("Test cancellation and mismatched models");
    const cancelled = await agent("ai_submit", {
      request: JSON.stringify(req),
    });
    await agent("ai_cancel", { id: cancelled });
    await assert.rejects(
      () => agent("ai_poll", { id: cancelled }),
      /unavailable/,
    );
    await assert.rejects(
      () =>
        agent("ai_submit", {
          request: JSON.stringify({ ...req, model: "wrong-model" }),
        }),
      /model/,
    );
    console.log("Test separate permission on new scope");
    const rejected = agent("ai_submit", {
      request: JSON.stringify({ ...req, purpose: "Try another move" }),
    }).then(
      () => false,
      (e) => e.message,
    );
    await ask.locator("#decline").click();
    const reason = await rejected;
    console.log("declined", reason);
    assert.match(reason, /declin/i);
  }
  await ide.locator("body").evaluate(async () => {
    const { dock } = await import("./sdk/deps/common-lib.js");
    dock.open("ai", "/");
  });
  await app.locator("#grants button").first().waitFor();
  await page.waitForTimeout(800);
  await page.screenshot({ path: path.join(out, "permissions.png") });
  await app
    .locator("#active")
    .screenshot({ path: path.join(out, "access.png") });
  await app.locator("#grants button").first().click();
  await app.locator("#grants button").first().waitFor({ state: "detached" });
  await app.locator("#disconnect").click();
  await app.locator("#retry").waitFor();
  const disconnected = await ide.locator("body").evaluate(async () => {
    const { clientPlugin } = await import("./sdk/deps/common-lib.js");
    return JSON.parse(await clientPlugin().call("ai_status", {}));
  });
  assert.equal(disconnected.ready, false);
  console.log("AI E2E PASS");
} catch (e) {
  console.log(
    "state",
    await page
      .evaluate(() => [window.__home?.open, window.__home?.active])
      .catch(() => []),
  );
  console.log(
    page
      .frames()
      .map((f) => {
        try {
          const u = new URL(f.url());
          return u.origin + u.pathname;
        } catch {
          return "?";
        }
      })
      .slice(0, 15),
  );
  console.log(
    "Assistant status",
    await page
      .frameLocator('iframe[data-app="pside"]')
      .locator("#ai-status")
      .textContent({ timeout: 700 })
      .catch(() => "-"),
  );
  if (app)
    console.log(
      "app",
      await app
        .locator("#message")
        .innerText({ timeout: 900 })
        .catch(() => "-"),
    );

  throw e;
} finally {
  await context?.close();
  await rm(tmp, { recursive: true, force: true });
}
