// Run after deploying AI and PsiDE or Cryptopoly to the disposable network. Use only an existing
// local smoke-test login. The copy is removed on exit. The only simulated
// components are the external HTTP endpoints. Never send a real prompt.
// --game runs a two-seat solo game. --panel or --debug exercise PsiDE.
// --provider openai|claude|gemini|grok selects the cloud fixture (default
// openai). --loopback instead runs the keyless local Chat Completions fixture.
// --fallback denies model listing and tests manual entry. --catalog tests
// multi-select. With --switch it uses models from different providers.
// Add --github to also exercise a separate repository credential in PsiDE.
import assert from "node:assert/strict";
import { createServer } from "node:http";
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
// --catalog makes two shared models and one private model on the same key.
const catalog = process.argv.includes("--catalog");
const switching = process.argv.includes("--switch");
const debug = process.argv.includes("--debug");
const panel = debug || process.argv.includes("--panel");
const github = process.argv.includes("--github");
const gameMode = process.argv.includes("--game");
if (gameMode && (panel || github))
  throw Error("Run --game separately from PsiDE tests.");
const loopback = process.argv.includes("--loopback");
const fallback = process.argv.includes("--fallback");
if (fallback && (catalog || switching))
  throw Error("Use --fallback with one provider.");
if (switching && loopback) throw Error("Use --switch with a cloud provider.");
if (loopback && panel)
  throw Error("The local fixture speaks Chat Completions only.");
// --budget exercises a final overshoot, then tests refusal before dispatch.
// --unreported simulates a provider that omits its usage object.
const unreported = process.argv.includes("--unreported");
const budget = unreported || process.argv.includes("--budget");
if (budget && (gameMode || panel || loopback))
  throw Error("Use token tests with direct cloud mode.");
const providerArg = process.argv.indexOf("--provider");
if (loopback && providerArg !== -1)
  throw Error("Select either --provider or --loopback.");
const clouds = {
  openai: ["https://api.openai.com", "gpt-5.4-mini"],
  claude: ["https://api.anthropic.com", "claude-sonnet-5-6"],
  gemini: ["https://generativelanguage.googleapis.com", "gemini-3.8-flash"],
  grok: ["https://api.x.ai", "grok-4.7"],
};
const selected = providerArg < 0 ? "openai" : process.argv[providerArg + 1];
if (!Object.hasOwn(clouds, selected))
  throw Error("--provider requires openai, claude, gemini or grok.");
const provider = loopback ? "local" : selected;
const [origin, model] = loopback ? [null, "local-fixture"] : clouds[provider];
const otherProviders = Object.keys(clouds).filter((p) => p !== provider);
const [otherModel, hiddenModel] = switching
  ? otherProviders.map((p) => clouds[p][1])
  : ["alternate-fixture", "private-fixture"];
const claude = provider === "claude";
const responses = provider === "openai" && panel;
const endpoint = claude
  ? "/v1/messages"
  : provider === "gemini"
    ? "/v1beta/openai/chat/completions"
    : responses
      ? "/v1/responses"
      : "/v1/chat/completions";
const outputLimit = responses
  ? "max_output_tokens"
  : provider === "openai" || provider === "grok"
    ? "max_completion_tokens"
    : "max_tokens";
const usage = claude
  ? {
      input_tokens: 103,
      cache_read_input_tokens: 7,
      cache_creation_input_tokens: 11,
      output_tokens: 23,
    }
  : responses
    ? { input_tokens: 103, output_tokens: 23, total_tokens: 126 }
    : { prompt_tokens: 103, completion_tokens: 23, total_tokens: 126 };
let action,
  authorized = false;
const secrets = Object.fromEntries(
  Object.keys(clouds).map((name) => [name, "sk-test-" + crypto.randomUUID()]),
);
const gitSecret = "github_pat_" + crypto.randomUUID().replaceAll("-", "");
const allSecrets = [...Object.values(secrets), gitSecret];
let discoveryOpen = true;
const discoveries = new Map();
const notAdded = {
  openai: "gpt-4.1-mini",
  claude: "claude-haiku-4-5",
  gemini: "gemini-2.5-flash",
  grok: "grok-4-fast",
  local: "local-fixture-small",
};
function listing(name, url) {
  assert(discoveryOpen, "Discovery is only expected during initial setup.");
  assert(
    page
      .frames()
      .some(
        (f) =>
          f.url().startsWith(network("ai") + "/") &&
          !f.url().includes("/approve.html"),
      ),
  );
  assert.equal(toolCalls, 0);
  assert.equal(
    url.pathname,
    name === "gemini" ? "/v1beta/openai/models" : "/v1/models",
  );
  discoveries.set(name, (discoveries.get(name) ?? 0) + 1);
  if (fallback)
    return { status: 403, json: { error: "provider-private-diagnostic" } };
  const target = name === "local" ? model : clouds[name][1];
  const ids = [target];
  if (catalog && !switching) ids.push(otherModel, hiddenModel);
  if (name === "claude") {
    // A successful test requires fetching the second page. The first
    // page contains only a model the test account won't add.
    if (!url.search) {
      return {
        status: 200,
        json: {
          data: [{ id: notAdded.claude, display_name: "Claude Haiku 4.5" }],
          last_id: notAdded.claude,
          has_more: true,
        },
      };
    }
    assert.deepEqual([...url.searchParams], [["after_id", notAdded.claude]]);
    return {
      status: 200,
      json: {
        data: ids.map((id) => ({
          id,
          display_name: id === target ? "Claude Sonnet 5.6" : id,
        })),
        last_id: ids.at(-1),
        has_more: false,
      },
    };
  }
  assert.equal(url.search, "");
  return {
    status: 200,
    json: {
      object: "list",
      data: [notAdded[name], ...ids].map((id) => ({
        object: "model",
        id: name === "gemini" ? "models/" + id : id,
      })),
    },
  };
}
let gitCalls = 0,
  bridgeCalls = 0;
const noAIView = () =>
  assert.ok(
    page
      .frames()
      .every(
        (f) =>
          !f.url().startsWith(network("ai") + "/") ||
          f.url().includes("/approve.html"),
      ),
    "AI settings must be closed",
  );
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
let context, page, app, server, localOrigin;
try {
  // Exercise an actual Chrome cross-origin connection on a random local
  // port. This fixture returns a fixed reply and never forwards traffic.
  if (loopback) {
    server = createServer(async (req, res) => {
      if (
        req.headers.origin !== network("supervisor") ||
        !["/v1/chat/completions", "/v1/models"].includes(req.url)
      ) {
        res.writeHead(403).end();
        return;
      }
      const headers = {
        "access-control-allow-origin": network("supervisor"),
        "access-control-allow-headers": "content-type",
        "access-control-allow-methods": "GET, POST",
        "access-control-allow-private-network": "true",
        "content-type": "application/json",
      };
      if (req.method === "OPTIONS") return res.writeHead(204, headers).end();
      assert(
        !req.headers.authorization &&
          !req.headers.cookie &&
          !req.headers["x-api-key"],
      );
      if (req.url === "/v1/models") {
        assert.equal(req.method, "GET");
        const result = listing("local", new URL(req.url, localOrigin));
        return res
          .writeHead(result.status, headers)
          .end(JSON.stringify(result.json));
      }
      noAIView();
      assert.equal(req.method, "POST");
      const chunks = [];
      for await (const chunk of req) chunks.push(chunk);
      const request = JSON.parse(Buffer.concat(chunks).toString());
      assert.equal(request.model, model);
      if (gameMode) assert(authorized);
      toolCalls++;
      const reply = gameMode ? gameReply(request) : modelReply("ok");
      res.writeHead(200, headers).end(JSON.stringify(reply));
    });
    await new Promise((resolve, reject) =>
      server.once("error", reject).listen(0, "127.0.0.1", resolve),
    );
    localOrigin = "http://127.0.0.1:" + server.address().port;
  }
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

  await context.route("**/*", (route) => {
    const url = new URL(route.request().url());
    if (!["http:", "https:"].includes(url.protocol)) return route.continue();
    if (loopback && url.origin === localOrigin) return route.continue();
    if (url.hostname.startsWith("bridge.") || url.pathname === "/ai/infer") {
      bridgeCalls++;
      return route.abort();
    }
    const name = Object.keys(clouds).find((k) => clouds[k][0] === url.origin);
    const isGit = url.origin === "https://api.github.com";
    if (name || isGit) {
      if (isGit) assert(github, "Unexpected GitHub request");
      else if (!switching)
        assert.equal(url.origin, origin, "Wrong provider destination");
      const headers = {
        "access-control-allow-origin": network("supervisor"),
        "access-control-allow-headers": isGit
          ? "Authorization, Content-Type, X-GitHub-Api-Version, Accept"
          : name === "claude"
            ? "X-Api-Key, Anthropic-Version, Anthropic-Dangerous-Direct-Browser-Access, Content-Type, Accept"
            : "Authorization, Content-Type, Accept",
        "access-control-allow-methods": "POST, GET",
      };
      if (route.request().method() === "OPTIONS")
        return route.fulfill({ headers, status: 204 });
      const h = route.request().headers();
      assert.equal(h.origin, network("supervisor"));
      assert(!h.cookie);
      for (const key of allSecrets) {
        assert(!url.href.includes(key));
        assert(!route.request().postData()?.includes(key));
        if (key !== (isGit ? gitSecret : secrets[name]))
          assert(!JSON.stringify(h).includes(key));
      }
      if (isGit) {
        noAIView();
        assert(h.authorization === "Bearer " + gitSecret);
        assert.equal(route.request().method(), "GET");
        gitCalls++;
        const commit = "1".repeat(40),
          tree = "2".repeat(40);
        const data = {
          ["/git/ref/heads/main"]: {
            ref: "refs/heads/main",
            object: { type: "commit", sha: commit },
          },
          ["/git/commits/" + commit]: {
            sha: commit,
            parents: [],
            tree: { sha: tree },
          },
          ["/git/trees/" + tree]: { sha: tree, truncated: false, tree: [] },
        }[url.pathname.slice("/repos/sample/demo".length)];
        assert.ok(url.pathname.startsWith("/repos/sample/demo/") && data);
        return route.fulfill({ headers, json: data });
      }
      if (name === "claude") {
        assert(h["x-api-key"] === secrets[name]);
        assert.equal(h["anthropic-version"], "2023-06-01");
        assert.equal(h["anthropic-dangerous-direct-browser-access"], "true");
        assert(!h.authorization);
      } else {
        assert(h.authorization === "Bearer " + secrets[name]);
        assert(!h["x-api-key"] && !h["anthropic-version"]);
        assert(!h["anthropic-dangerous-direct-browser-access"]);
      }
      if (route.request().method() === "GET") {
        assert.equal(route.request().postData(), null);
        return route.fulfill({ headers, ...listing(name, url) });
      }
      noAIView();
      assert.equal(url.href, origin + endpoint);
      const request = route.request().postDataJSON();
      assert.equal(request.model, model);
      if (provider === "openai") assert.equal(request.store, false);
      else assert(!request.store);
      assert.equal(route.request().method(), "POST");
      assert(authorized, "The provider must wait for approval.");
      assert(request[outputLimit] > 0, "Missing " + outputLimit);
      for (const field of [
        "max_output_tokens",
        "max_completion_tokens",
        "max_tokens",
      ]) {
        if (field !== outputLimit) assert.equal(request[field], undefined);
      }
      if (gameMode) {
        toolCalls++;
        return route.fulfill({ headers, json: gameReply(request) });
      }
      if (panel) {
        const prompt = promptText(request);
        const tools = request.tools.map((x) => {
          if (claude) {
            assert.equal(x.input_schema.type, "object");
            return x.name;
          }
          assert.equal(x.type, "function");
          return responses ? x.name : x.function.name;
        });
        assert.ok(tools.includes("exec_command") && tools.includes("finish"));
        assert.ok(tools.includes("debug"));
        const first = ++toolCalls === 1;
        let name = first ? "exec_command" : "finish";
        let args = first
          ? { cmd: "ls" }
          : { message: "The workspace listing is complete." };
        if (debug) {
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
          assert.match(prompt, /index\.html/);
          assert.match(prompt, /exec_command/);
        }
        console.log("Returning native tool", toolCalls, name);
        if (toolCalls > (debug ? 5 : 3)) return route.abort();
        return route.fulfill({ headers, json: modelReply(null, name, args) });
      }
      assert.equal(promptText(request), "Choose a move.");
      toolCalls++;
      if (budget) assert.equal(request[outputLimit], 100);
      const reply = modelReply("ok");
      if (unreported) delete reply.usage;
      return route.fulfill({ headers, json: reply });
    }
    if (
      (url.host !== root && !url.host.endsWith("." + root)) ||
      url.pathname === "/ai/propose" ||
      url.pathname === "/publish"
    ) {
      return route.abort();
    }
    for (const key of allSecrets) {
      assert(!url.href.includes(key));
      assert(!JSON.stringify(route.request().headers()).includes(key));
      assert(!route.request().postData()?.includes(key));
    }
    return route.continue();
  });
  // Closing the entire Home tab destroys the settings view, the Supervisor
  // and its Wasm instances. The next app must load the saved connection.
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
  const setupVault = await openHome("ai");
  console.log("Home test login ready");
  const store = page.frameLocator('iframe[data-app="appstore"]');
  const add = store
    .getByRole("button", { name: "Add app", exact: true })
    .first();

  for (let i = 0; i < 45; i++) {
    if (
      (await page.locator('iframe[data-app="ai"]').count()) &&
      (await app
        .locator("#cloud-provider")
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

  const providers = switching ? [provider, ...otherProviders] : [provider];
  for (const name of providers) {
    if (name !== provider) await app.locator("#edit:enabled").click();
    await app.locator("#cloud-provider:enabled").selectOption(name);
    if (loopback) await app.locator("#origin:enabled").fill(localOrigin);
    await app.locator("#connect-" + name + ":enabled").click();
    await setupVault.locator("#save:enabled").waitFor();
    assert.equal(
      await setupVault.locator("#origin").textContent(),
      loopback ? localOrigin : clouds[name][0],
    );
    assert(
      (await setupVault.locator("#routes").textContent()).includes(
        name === "gemini" ? "GET /v1beta/openai/models" : "GET /v1/models",
      ),
    );
    if (name === "claude")
      assert.match(
        await setupVault.locator("#hint").innerText(),
        /direct browser access/,
      );
    if (name === provider)
      await page.screenshot({ path: path.join(out, "vault-consent.png") });
    if (loopback) assert(await setupVault.locator("#credential").isHidden());
    else await setupVault.locator("#credential").fill(secrets[name]);
    assert(
      !discoveries.has(name),
      "No request is allowed before Vault consent.",
    );
    await setupVault.locator("#save:enabled").click();
    await pickModels(name, loopback ? model : clouds[name][1]);
    assert.equal(toolCalls, 0);
  }
  if (switching) {
    // The stored credential must fetch models again without asking for a key.
    await app.locator("#edit:enabled").click();
    await app.locator("#cloud-provider:enabled").selectOption(provider);
    await choice(model).waitFor();
    assert(await choice(model).isDisabled());
    const reads = discoveries.get(provider);
    await app.locator("#discovery-refresh:enabled").click();
    await choice(model).waitFor();
    assert(await choice(model).isDisabled());
    assert(discoveries.get(provider) > reads);
    await app.locator("#back").click();
    await app.locator("#setup").waitFor({ state: "hidden" });
    await page.screenshot({ path: path.join(out, "saved-providers.png") });
    if (!catalog) await forgetOthers();
  }
  if (catalog) {
    assert(panel || gameMode);
    assert.equal(
      await app.locator("#models [data-model]").count(),
      switching ? 4 : 3,
    );
    await saveShare(gameMode ? "pside" : "cryptopoly", [hiddenModel]);
  }
  if (!gameMode && !panel) await saveShare("pside", [model]);
  discoveryOpen = false;
  const vault = await openHome(gameMode ? "cryptopoly" : "pside");
  noAIView();
  if (gameMode) await testGame();
  else await testPsiDE(vault);
  assert.equal(bridgeCalls, 0);
  console.log("AI E2E PASS");
} catch (e) {
  await page?.screenshot({ path: path.join(out, "error.png") }).catch(() => {});
  console.log(
    "Vault status",
    await page
      .frameLocator("dialog.http-credential iframe")
      .locator("#status")
      .textContent({ timeout: 400 })
      .catch(() => "-"),
  );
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
  server?.close();
  await rm(tmp, { recursive: true, force: true });
}

function choice(id) {
  return app.locator('#discovery-list input[data-model="' + id + '"]');
}
async function pickModels(name, target) {
  const additions =
    catalog && !switching ? [target, otherModel, hiddenModel] : [target];
  const row = (id) =>
    app.locator(
      '#models [data-provider="' + name + '"][data-model="' + id + '"]',
    );
  if (fallback) {
    await app
      .locator("#discovery-status")
      .filter({ hasText: /load models/i })
      .waitFor();
    assert(
      !(await app.locator("body").innerText()).includes(
        "provider-private-diagnostic",
      ),
    );
    assert.equal(await row(target).count(), 0);
    await app.locator("#manual summary").click();
    await app.locator("#model").fill(target);
    await page.screenshot({ path: path.join(out, "manual.png") });
    await app.locator("#manual-add").click();
  } else {
    await choice(target).waitFor();
    assert.equal(
      await row(target).count(),
      0,
      "Discovery must not add a model.",
    );
    assert.equal(await app.locator("#discovery-list input:checked").count(), 0);
    assert(await app.locator("#discovery-add").isDisabled());
    await choice(notAdded[name]).waitFor();
    const search = app.locator("#discovery-search");
    await search.fill(notAdded[name]);
    await choice(target).waitFor({ state: "hidden" });
    await choice(notAdded[name]).waitFor();
    await search.clear();
    for (const id of additions) await choice(id).check();
    if (name === provider)
      await page.screenshot({ path: path.join(out, "model-picker.png") });
    await app.locator("#discovery-add:enabled").click();
  }
  assert.equal(discoveries.get(name), !fallback && name === "claude" ? 2 : 1);
  await app.locator("#setup").waitFor({ state: "hidden" });
  for (const id of additions)
    await row(id).filter({ hasText: "Private" }).waitFor();
  assert.equal(await row(notAdded[name]).count(), 0);
  console.log(
    name,
    fallback ? "manual fallback PASS" : "model discovery PASS",
    additions,
  );
}
async function forgetOthers() {
  for (const name of otherProviders) {
    const forget = app
      .locator("#saved-keys")
      .getByRole("button", { name: new RegExp("^Forget " + name, "i") });
    await forget.click();
    await forget.waitFor({ state: "detached" });
  }
  console.log("Provider switching and independent removal PASS");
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
async function chooseModels(frame, select) {
  const ask = page.frameLocator("#ask-body iframe");
  await frame.locator("#ai-refresh:enabled").click();
  await ask.locator("#share-options input").first().waitFor({ timeout: 16000 });
  const account = gameMode ? "cryptopoly" : "pside";
  assert((await ask.locator("#title").innerText()).includes("@" + account));
  assert(await ask.locator("#allow").isDisabled());
  assert.equal(
    await ask
      .locator('#share-options input[data-model="' + notAdded[provider] + '"]')
      .count(),
    0,
  );
  assert.equal(toolCalls, 0);
  for (const name of catalog ? [otherModel, model] : [model])
    await ask
      .locator('#share-options input[data-model="' + name + '"]')
      .check();
  await page.screenshot({ path: path.join(out, "share-approval.png") });
  await ask.locator("#allow:enabled").click();
  const item = frame.locator(select + " option").filter({ hasText: model });
  await item.waitFor({ state: "attached", timeout: 17500 });
  assert.equal(
    await frame
      .locator(select + " option")
      .filter({ hasText: hiddenModel })
      .count(),
    0,
  );
  if (catalog)
    assert.equal(
      await frame
        .locator(select + " option")
        .filter({ hasText: otherModel })
        .count(),
      1,
    );
  if (catalog && !gameMode) {
    const visible = await frame.locator("body").evaluate(async () => {
      const { clientPlugin } = await import("./sdk/deps/common-lib.js");
      return JSON.parse(await clientPlugin().call("ai_status", {}));
    });
    assert.deepEqual(
      visible.models.map((m) => m.model).sort(),
      [otherModel, model].sort(),
    );
    assert(!JSON.stringify(visible).includes(hiddenModel));
  }
  await frame.locator(select).selectOption(await item.getAttribute("value"));
  assert.equal(toolCalls, 0);
  console.log("Scoped model sharing PASS", account, model);
}
async function testPsiDE(vault) {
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
    await chooseModels(ide, "#ai-mode");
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
    await approve(ask);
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
      provider,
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
    const visible = JSON.parse(await agent("ai_status"));
    assert.deepEqual(
      visible.models.map((m) => m.model),
      [model],
    );
    assert(
      !visible.origin && !visible.models[0].apps && !visible.models[0].origin,
    );
    req.connection = visible.models[0].connection;
    console.log("Private model selection survived closing Home", model);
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
    if (budget) await ask.locator("#tokens").fill("100");
    await page.screenshot({ path: path.join(out, "approved.png") });
    await approve(ask);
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
    if (budget) {
      await assert.rejects(
        () => agent("ai_submit", { request: JSON.stringify(req) }),
        unreported ? /did not report token usage/ : /token budget is spent/,
      );
      assert.equal(toolCalls, 1);
      console.log("Budget blocked second call before provider dispatch");
    } else {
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
  }
  noAIView();
  assert.equal(bridgeCalls, 0);
  if (github) {
    await ide.locator("#git").click();
    await ide.locator("#git-remote").click();
    await ide.locator("#gh-controls:not([disabled])").waitFor();
    await ide.locator("#gh-repo").fill("sample/demo");
    await ide.locator("#gh-branch").fill("main");
    await ide.locator("#gh-write").check();
    await ide.locator("#gh-connect:enabled").click();
    await vault.locator("#credential").waitFor();
    assert.equal(
      await vault.locator("#origin").textContent(),
      "https://api.github.com",
    );
    await vault.locator("#credential").fill(gitSecret);
    await vault.locator("#save:enabled").click();
    await ide
      .locator("#gh-vault-note")
      .filter({ hasText: "fetch and push" })
      .waitFor();
    assert.equal(await ide.locator("#gh-token").count(), 0);
    await ide.locator("#gh-fetch:enabled").click();
    await ide.locator("#gh-review").waitFor();
    assert.equal(gitCalls, 3);
    await page.screenshot({ path: path.join(out, "github-fetch.png") });
    await ide.locator("#gh-forget").click();
    await ide.locator("#gh-confirm").click();
    await ide.locator("#gh-forget").waitFor({ state: "hidden" });
    console.log("GitHub fetch + forget PASS");
  }
  await ide.locator("body").evaluate(async () => {
    const { dock } = await import("./sdk/deps/common-lib.js");
    dock.open("ai", "/");
  });
  await app.locator("#grants button").first().waitFor();
  if (budget) {
    await app.locator("#grants meter").waitFor();
    const details = await app.locator("#grants").innerText();
    assert.match(
      details,
      unreported ? /missing usage report/ : /of 100 tokens/,
    );
    await app.locator("#usage").filter({ hasText: "@pside" }).waitFor();
    console.log("Meter", details.slice(-200));
  }
  if (panel) {
    const input = (claude ? 103 + 7 + 11 : 103) * toolCalls;
    const output = 23 * toolCalls;
    const totals = input + " input · " + output + " output";
    await app.locator("#grants").filter({ hasText: totals }).waitFor();
    console.log("Provider usage", totals);
  }
  await page.waitForTimeout(800);
  await page.screenshot({ path: path.join(out, "permissions.png") });
  await app
    .locator("#active")
    .screenshot({ path: path.join(out, "access.png") });
  if (catalog && switching) {
    await page.setViewportSize({ width: 1550, height: 1900 });
    await app.locator("#share-pside").click();
    await app
      .locator("#active")
      .screenshot({ path: path.join(out, "catalog.png") });
  }
  await app.locator("#grants button").first().click();
  await app.locator("#grants button").first().waitFor({ state: "detached" });
  if (catalog) {
    await saveShare("pside", []);
    const status = await ide.locator("body").evaluate(async () => {
      const { clientPlugin } = await import("./sdk/deps/common-lib.js");
      return JSON.parse(await clientPlugin().call("ai_status", {}));
    });
    assert.deepEqual(status, { ready: false, models: [] });
    console.log("Removing shared models PASS");
  }
  if (catalog && switching) await forgetOthers();
  await app.locator("#disconnect").click();
  await app.locator("#resume").waitFor();
  const disconnected = await ide.locator("body").evaluate(async () => {
    const { clientPlugin } = await import("./sdk/deps/common-lib.js");
    return JSON.parse(await clientPlugin().call("ai_status", {}));
  });
  assert.equal(disconnected.ready, false);
  await app.locator("#forget").click();
  await app.locator("#saved").waitFor({ state: "hidden" });
}

async function approve(ask) {
  assert((await ask.locator("#title").innerText()).includes(model));
  assert(
    (await ask.locator("#details").innerText()).includes(localOrigin || origin),
  );
  assert.equal(toolCalls, 0);
  authorized = true;
  await ask.locator("#allow").click();
}

function promptText(request) {
  if (responses) return request.input;
  const last = request.messages.at(-1);
  assert.equal(last.role, "user");
  if (!claude) return last.content;
  assert(!request.messages.some((msg) => msg.role === "system"));
  if (panel) assert.equal(typeof request.system, "string");
  assert.equal(last.content.length, 1);
  assert.equal(last.content[0].type, "text");
  return last.content[0].text;
}

// Return the provider's wire format. The deployed plugin performs the
// conversion before PsiDE or Cryptopoly can consume the result.
function modelReply(text, name, args) {
  if (claude) {
    return {
      id: "msg_" + toolCalls,
      type: "message",
      role: "assistant",
      model,
      usage,
      stop_reason: name ? "tool_use" : "end_turn",
      content: name
        ? [{ type: "tool_use", id: "toolu_" + toolCalls, name, input: args }]
        : [{ type: "text", text }],
    };
  }
  if (responses) {
    return {
      status: "completed",
      usage,
      output: [
        { type: "function_call", name, arguments: JSON.stringify(args) },
      ],
    };
  }
  const message = { role: "assistant", content: text };
  if (name) {
    message.tool_calls = [
      {
        id: "call_" + toolCalls,
        type: "function",
        function: { name, arguments: JSON.stringify(args) },
      },
    ];
  }
  return {
    usage,
    model,
    choices: [
      { index: 0, message, finish_reason: name ? "tool_calls" : "stop" },
    ],
  };
}

// Respond to the live game with an index into its submitted legal moves.
// No player names, Home account or event history may leave the browser.
function gameReply(request) {
  assert.equal(request[outputLimit], 256);
  assert.equal(request.tools, undefined);
  const board = JSON.parse(promptText(request));
  assert.equal(board.actor, 1);
  assert.equal(board.tiles.length, 40);
  assert(board.moves.length > 1);
  assert(!JSON.stringify(board).includes("Nova"));
  assert(!JSON.stringify(board).includes(WALK_NAME));
  assert(!("log" in board));
  let i = board.moves.findIndex((x) =>
    ["bid", "buy", "end", "roll", "decline"].includes(x.type),
  );
  if (i < 0) i = 0;
  action ??= board.moves[i];
  console.log(
    "AI received anonymous",
    board.phase,
    "for seat",
    board.actor,
    "return",
    i,
    board.moves[i],
  );

  return modelReply(JSON.stringify({ index: i }));
}

async function testGame() {
  const game = page.frameLocator('iframe[data-app="cryptopoly"]');
  await game.locator("[data-do=new]").click({ timeout: 18000 });
  await game.locator("#count").selectOption("2");
  await game.locator("#opponent").selectOption("ai");
  await chooseModels(game, "#ai-model");
  await page.waitForTimeout(500);
  await page.screenshot({ path: path.join(out, "game-select.png") });
  await game.locator("[data-do=start]").click();
  await game.locator("dialog").waitFor({ state: "hidden" });
  assert.match(await game.locator("body").innerText(), /AI via Home/);
  console.log("Launched solo game via Home");
  const ask = page.frameLocator("#ask-body iframe");
  for (let i = 0; i < 96; i++) {
    if (await page.locator("#ask-body iframe").count()) break;
    const next = game
      .locator("dialog[open]")
      .getByRole("button", { name: "Continue", exact: true });
    if (await next.count()) {
      await next.click();
      continue;
    }
    const button = game
      .locator(
        "[data-do=roll]:enabled,[data-do=auction]:enabled,[data-do=pass]:enabled,[data-do=decline]:enabled,[data-do=end]:enabled",
      )
      .first();
    if (await button.count()) {
      console.log(
        "Solo control",
        await button.textContent({ timeout: 300 }).catch(() => ""),
      );
      await button.click({ timeout: 550 }).catch(() => {});
    }
    await page.waitForTimeout(140);
    if ((await game.locator("#toast").textContent()).includes("AI unavailable"))
      throw Error("AI switched offline");
  }
  await ask.locator("#allow").waitFor({ timeout: 3000 });
  assert.match(await ask.locator("#title").textContent(), /@cryptopoly/);
  assert.match(await ask.locator("#purpose").textContent(), /solo Cryptopoly/);
  assert.doesNotMatch(
    await ask.locator("#scope").textContent(),
    /function definitions|inline images/,
  );
  await ask.locator("#calls").selectOption("12");
  await ask.locator("#seconds").selectOption("300");
  await page.waitForTimeout(650);
  await page.screenshot({ path: path.join(out, "game-approval.png") });
  noAIView();
  assert.equal(toolCalls, 0);
  await approve(ask);
  for (let i = 0; i < 70 && !toolCalls; i++) await page.waitForTimeout(180);
  assert(toolCalls > 0);
  const match =
    action.type === "buy"
      ? "Nova bought"
      : action.type === "bid"
        ? "Nova bid " + action.amount + " for"
        : null;
  assert(match, JSON.stringify(action));
  await game
    .getByText(match, { exact: false })
    .first()
    .waitFor({ timeout: 12000 });
  await page.waitForTimeout(350);
  const result = await game.locator("body").innerText();
  console.log(
    "Tested move",
    result
      .split("\n")
      .filter((l) => l.includes("Nova") || l.includes("auction"))
      .slice(0, 8),
  );
  assert.match(result, /AI via Home/);
  await page.screenshot({ path: path.join(out, "game-move.png") });
  noAIView();
  assert.equal(bridgeCalls, 0);
  console.log(
    "Game E2E PASS • browser provider requests:",
    toolCalls,
    "• AI settings closed • no companion",
  );
}
