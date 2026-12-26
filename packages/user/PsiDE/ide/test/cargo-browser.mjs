// Full integration check. Select an engine and pass the optional standalone
// document. If no path is provided the SDK runs from an unsigned loopback host.
import { createRequire } from "node:module";
import { mkdtemp, mkdir, readFile, writeFile, rm } from "node:fs/promises";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { tmpdir } from "node:os";
import assert from "node:assert/strict";
import { serve, readTree, home, createTree } from "../host.mjs";
import { unpack } from "../archive.mjs";
import { schemaPaths } from "../cargo-schema.mjs";
import { extractSchemas } from "../schema.mjs";
import { fingerprint } from "../files.mjs";

const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const [engine = "chromium", documentPath] = process.argv.slice(2);
const edit = process.env.PROVE_EDIT === "1";
const dest = process.env.CHAIN_SHOTS
  ? resolve(process.env.CHAIN_SHOTS)
  : await mkdtemp(resolve(tmpdir(), "cargo-audit-"));
await mkdir(dest, { recursive: true });
const prefix = resolve(dest, engine + (edit ? "-edit" : ""));
const server = documentPath ? null : await serve({ port: 0 });
const url = server
  ? "http://127.0.0.1:" + server.address().port + "/"
  : pathToFileURL(resolve(documentPath)).href;
const browser = await pw[engine].launch({
  executablePath: engine === "webkit" ? process.env.WEBKIT : process.env.CHROME,
});
const p = await browser.newPage({ viewport: { width: 1500, height: 1000 } });
p.setDefaultTimeout(30000);
const started = Date.now();
const log = (...args) =>
  console.log(engine, Math.floor((Date.now() - started) / 1000) + "s", ...args);
const errors = [];
p.on("pageerror", (e) => {
  log(e.message.slice(0, 200));
  errors.push(e.message.slice(0, 300));
});
p.on("crash", () => log("Browser page stopped"));
const snap = async (tag) => p.screenshot({ path: prefix + "-" + tag + ".png" });
const save = async (selector, path) => {
  const [file] = await Promise.all([
    p.waitForEvent("download"),
    p.click(selector),
  ]);
  await file.saveAs(prefix + path);
};
let copy;
try {
  if (!server) await p.context().setOffline(true);
  await p.goto(url, { timeout: 120000 });
  await p.waitForSelector("#state.ok", { timeout: 60000 });
  await p.exposeFunction("notifyBuild", log);
  await p.evaluate(() => {
    for (const id of ["log", "verify-status", "lab-status-line"]) {
      const el = document.getElementById(id);
      new MutationObserver(() =>
        window.notifyBuild(
          el.textContent.trim().split("\n").at(-1)?.slice(0, 165),
        ),
      ).observe(el, { childList: true, subtree: true, characterData: true });
    }
  });
  if (edit) {
    const files = await readTree(resolve(home, "examples/tickets"));
    const path = "services/tickets.rs";
    const src = new TextDecoder().decode(files.get(path));
    const text = src.replace(
      "let data = Event {",
      'let title = format!("Local Rust · {}", title);\n        let data = Event {',
    );
    assert.notEqual(src, text);
    files.set(path, new TextEncoder().encode(text));
    copy = await mkdtemp(resolve(tmpdir(), "cargo-rust-"));
    await createTree(resolve(copy, "tickets"), files);
    await p.setInputFiles("#directory", resolve(copy, "tickets"));
    await p.waitForSelector('#project:has(option[value^="user-"]:checked)');
    await p.click("#build");
  } else {
    await p.selectOption("#project", "tickets");
    if (process.env.TICKETS_IMPL === "cpp") {
      await p.selectOption("#implementation", "cpp");
      await p.click("#build");
    }
  }
  await p.waitForFunction(
    () =>
      document.querySelector("#log").textContent.includes("Build  Tickets") ||
      document.querySelector("#state.error") ||
      document.querySelector("#log").textContent.includes("Cargo  "),
  );
  await p.waitForSelector("#state.ok, #state.error", { timeout: 900000 });
  if (await p.locator("#state.error").count()) throw Error("Compile failure");
  const frame = p.frameLocator("iframe.test-frame");
  await frame
    .getByText(edit ? "Local Rust · Winter market" : "Winter market", {
      exact: true,
    })
    .first()
    .waitFor({ timeout: 60000 });
  const buildLog = await p.innerText("#log");
  await writeFile(prefix + "-build.txt", buildLog);
  for (const needle of [
    "rustc  tickets-client-plugin",
    "rustc  tickets-cli-view",
    "Link  verify-tkt",
    "Link  r-tickets",
    "Schema  10",
    "wasm-opt  tickets",
  ])
    assert.ok(buildLog.includes(needle), needle);
  if (process.env.TICKETS_IMPL === "cpp")
    assert.match(buildLog, /Clang  services\/tickets.cpp/);
  if (edit) {
    await p.click("#file-view");
    const file = p.locator('[data-path="services/tickets.rs"]');
    await file.evaluate((e) => {
      for (let a = e.parentElement; a; a = a.parentElement)
        if (a.tagName === "DETAILS") a.open = true;
    });
    await file.click();
    await p.locator("#source").evaluate((e) => {
      const index = e.value.indexOf('let title = format!("Local Rust');
      if (index < 0) throw Error("Missing source edit");
      e.focus();
      e.setSelectionRange(index, e.value.indexOf("\n", index));
      e.scrollTop =
        (e.value.slice(0, index).split("\n").length - 11) *
        parseFloat(getComputedStyle(e).lineHeight);
      e.dispatchEvent(new Event("scroll"));
      e.dispatchEvent(new Event("keyup"));
    });
  }
  await snap("tickets");
  if (!edit) {
    await p.click("#ui-test");
    await p.locator(".sim-modal .primary").click();
    const line = p.locator("#lab-status-line");
    await line
      .filter({ hasText: /passed|Timed out|Stopped/ })
      .waitFor({ timeout: 80000 });
    assert.match(await line.innerText(), /passed.*22 steps/);
    await snap("ui-passed");
  }
  await save("#export", ".zip");
  const app = await unpack(await readFile(prefix + ".zip"));
  const modules = [...app.keys()].filter((p) => p.endsWith(".wasm"));
  assert.equal(modules.length, 5);
  for (const key of modules) {
    assert.ok(!key.startsWith("source/") && WebAssembly.validate(app.get(key)));
    assert.ok(extractSchemas(app.get(key)).size);
  }
  for (const path of schemaPaths) {
    assert.ok(!app.has("source/" + path));
    assert.deepEqual(
      Buffer.from(app.get(path)),
      await readFile(resolve(home, "test/native-ticket-reference", path)),
      path,
    );
  }
  log(
    "Exported five modules, 10 native schema matches",
    await fingerprint(app),
  );
  if (!edit && !process.env.BUILD_ONLY) {
    await p.click("#verify");
    await p.selectOption("#verify-mode", "zip");
    await p.setInputFiles("#verify-input", prefix + ".zip");
    await p.click("#verify-run");
    await p.waitForSelector("#verify-download", { timeout: 900000 });
    await snap("verify");
    await save("#verify-download", ".json");
    const result = JSON.parse(await readFile(prefix + ".json", "utf8"));
    assert.equal(result.status, "verified", result.summary);
    assert.equal(result.locked, true);
    assert.equal(result.bundle, await fingerprint(app));
    for (const path of [...modules, ...schemaPaths]) {
      const item = result.files.find((row) => row.path === path);
      assert.equal(item.kind, "generated");
      assert.equal(item.status, "match");
      assert.equal(item.expected, item.actual);
    }
    log(result.summary);
  }
  assert.deepEqual(errors, []);
} catch (e) {
  try {
    console.error((await p.innerText("#log", { timeout: 2000 })).slice(-2500));
    console.error(
      (await p.innerText("#check-result", { timeout: 2000 })).slice(0, 1000),
    );
    await snap("failure");
  } catch {}
  throw e;
} finally {
  if (copy) await rm(copy, { recursive: true, force: true });
  await browser.close();
  server?.close();
}
