// Host-only command. Build an imported working copy through PsiDE's own editor
// and run its UI scenario in a disposable browser with no deployment bridge.
import { lines } from "./efficiency.mjs";
import { createRequire } from "node:module";
import { isAbsolute, join, resolve } from "node:path";
import { lstat, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { createTree, readTree, serve } from "./host.mjs";
import { byteCount } from "./files.mjs";
import { decodeChecks } from "./prompt.mjs";

const [project, browser, format, mode] = process.argv.slice(2);
const result = { ok: false, browser, steps: 0, summary: "" };
async function run() {
  if (
    !project ||
    !isAbsolute(project) ||
    !["chromium", "webkit"].includes(browser) ||
    !["json", "text"].includes(format)
  )
    throw Error(
      "Expected an absolute PsiDE project directory, chromium or webkit, and json or text.",
    );
  if (!(await lstat(project)).isDirectory())
    throw Error("Choose a project directory directly.");
  const files = await readTree(project);
  if (byteCount(files) > 33554432)
    throw Error("Project exceeds the 32 MB editor limit.");
  const input = (name) => {
    if (!files.has(name)) throw Error("Missing " + name);
    return JSON.parse(new TextDecoder().decode(files.get(name)));
  };
  const settings = input("pside.json");
  // Use the same script selection as the editor, including older exports.
  const app = input(
    files.has("psibase.json") ? "psibase.json" : "release/psibase.json",
  );
  const home = app.account === "tickets" || settings.cargo === "service-v1" ||
    (settings.cargo === "funding-v1" && files.has("tests/home.json"));
  const scenario = home ? "home.json" : "ui.json";
  const script = ["tests/", "test/"]
    .map((prefix) => prefix + scenario)
    .find((name) => files.has(name));
  if (!script) throw Error("Missing tests/" + scenario);
  const steps = home ? input(script) : decodeChecks(files.get(script));
  if (!Array.isArray(steps) || !steps.length || steps.length > 128)
    throw Error("Use 1–128 Home UI steps.");
  result.steps = steps.length;
  const require = createRequire(
    process.env.PLAYWRIGHT_CORE
      ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
      : import.meta.url,
  );
  const pw = require("playwright-core");
  const dir = await mkdtemp(join(tmpdir(), "pside-home-"));
  let server, engine, page;
  try {
    const source = join(dir, "ui-test");
    await createTree(source, files);
    const log = console.log;
    try {
      console.log = () => {};
      server = await serve({ port: 0 });
    } finally {
      console.log = log;
    }
    const origin = "http://127.0.0.1:" + server.address().port;
    engine = await pw[browser].launch({
      executablePath:
        browser === "webkit" ? process.env.WEBKIT : process.env.CHROME,
    });
    const context = await engine.newContext({
      acceptDownloads: false,
      viewport: { width: 1450, height: 990 },
    });
    // Playwright's built-in block script reads navigator.serviceWorker in
    // every frame. That getter throws in the opaque preview. Block registration
    // without touching the getter or swallowing errors from the app.
    await context.addInitScript(() => {
      if (typeof ServiceWorkerContainer !== "undefined")
        ServiceWorkerContainer.prototype.register = async () => undefined;
    });
    await context.route("**/*", (route) =>
      new URL(route.request().url()).origin === origin &&
      route.request().method() === "GET"
        ? route.continue()
        : route.abort(),
    );
    if (context.routeWebSocket)
      await context.routeWebSocket("**/*", (socket) => socket.close());
    page = await context.newPage();
    page.setDefaultTimeout(30000);
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("dialog", (dialog) => {
      errors.push(dialog.message());
      dialog.dismiss().catch(() => {});
    });
    try {
      await page.goto(origin);
      await page.waitForSelector("#state.ok");
      await page.setInputFiles("#directory", source);
      await page.waitForSelector(
        '#project:has(option[value^="user-"]:checked)',
      );
      await page.click("#build");
      await page.waitForSelector("#state.ok, #state.error", {
        timeout: 900000,
      });
      if (await page.locator("#state.error").count())
        throw Error("Build failed");
      const collect = async () => {
        const encoded = await page.locator("#data-efficiency").getAttribute("data-report", {timeout:2000});
        if (encoded) result.efficiency = JSON.parse(encoded);
        if (mode === "efficiency" && !result.efficiency)
          throw Error("No service traffic measured. Use an app with test-chain services and UI steps.");
      };
      if (!home) {
        await page.waitForSelector('iframe[title="App preview"]');
        await page.click("#ui-test");
        result.summary = await page
          .locator("#stats")
          .filter({ hasText: /^UI test · / })
          .innerText({ timeout: 12000 });
        if (errors.length) throw Error(errors[0]);
        await collect();
        result.ok =
          result.summary === "UI test · " + steps.length + " checks passed";
        return;
      }
      await page.waitForSelector(
        "iframe.test-frame, #frame .message:has-text('stopped'), #frame .message:has-text('unavailable')",
      );
      if (!(await page.locator("iframe.test-frame").count()))
        throw Error(await page.innerText("#frame"));
      await page.click("#ui-test");
      const approve = page
        .locator(".sim-modal")
        .filter({ hasText: "Run " + steps.length + " UI steps?" });
      await approve
        .getByRole("button", { name: "Run UI test", exact: true })
        .click({ timeout: 5000 });
      const status = page.locator("#lab-status-line");
      result.summary = await status
        .filter({
          hasText:
            /^(UI test passed ·|Timed out at |Stopped$|Unknown test account\.)/,
        })
        .innerText({ timeout: 30000 + 16000 * steps.length });
      const lines = (await page.innerText("#log")).split("\n");
      result.receipts = lines.filter((line) => /^#\d+ @/.test(line));
      if (errors.length) throw Error(errors[0]);
      await collect();
      result.ok = new RegExp(
        "^UI test passed · " + steps.length + " steps · #\\d+$",
      ).test(result.summary);
      if (result.summary === "Stopped")
        result.summary += " · " + (await page.innerText("#frame"));
    } catch (e) {
      const detail = await page
        .innerText("#log", { timeout: 500 })
        .catch(() => "");
      throw Error(
        (errors[0] || e.message.split("\n")[0]) +
          " · " +
          detail.trim().slice(-450),
      );
    }
  } finally {
    await engine?.close().catch(() => {});
    server?.close();
    await rm(dir, { recursive: true, force: true });
  }
}

try {
  await run();
} catch (e) {
  result.ok = false;
  result.summary = e.message;
}
if (format === "json") console.log(JSON.stringify(mode === "efficiency" && result.ok ? result.efficiency : result));
else
  console.log(
    browser + " · " + result.summary.replace(/[\x00-\x1f\x7f]/g, " "),
  );
if(format==="text" && result.efficiency) {
  console.log("Data efficiency · "+result.efficiency.source);
  for (const [label, value] of lines(result.efficiency)) console.log("  "+label.padEnd(32)+" "+value);
  for (const note of result.efficiency.notes) console.log("  "+note);
}
process.exitCode = result.ok ? 0 : 1;
