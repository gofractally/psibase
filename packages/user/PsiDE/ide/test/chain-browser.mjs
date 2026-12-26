// Browser integration test against the real test-chain worker and service kit.
// node test/chain-browser.mjs [standalone.html]
// PLAYWRIGHT_CORE may point to a project containing Playwright Core.
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { readFile, writeFile } from "node:fs/promises";
import { pathToFileURL } from "node:url";
import assert from "node:assert/strict";
import { serve } from "../host.mjs";
const require = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
);
const pw = require("playwright-core");
const path = process.argv[2];
const server = path ? null : await serve({ port: 0 });
const url = path
  ? pathToFileURL(resolve(path)).href
  : "http://127.0.0.1:" + server.address().port + "/";
const out = process.env.CHAIN_SHOTS;
async function exercise(engine, browser) {
  const p = await browser.newPage({ viewport: { width: 1410, height: 940 } });
  const errors = [];
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("request", (r) => {
    if (/^https?:/.test(r.url()) && (path || !r.url().startsWith(url)))
      errors.push(r.url());
  });
  p.setDefaultTimeout(12000);
  if (path) await p.context().setOffline(true);
  const snap = (name) =>
    out && p.screenshot({ path: resolve(out, engine + "-" + name + ".png") });
  const open = () => p.click("#chain");
  const run = async (valid = true) => {
    await p.click("#chain-run");
    await p.locator("#chain-status:not(.running)").waitFor({ timeout: 95000 });
    assert.equal(
      await p.getAttribute("#chain-status", "class"),
      valid ? "passed" : "failed",
      await p.innerText("#chain-status"),
    );
  };
  const report = async () => {
    const waiting = p.waitForEvent("download");
    await p.click("#chain-download");
    return JSON.parse(await readFile(await (await waiting).path(), "utf8"));
  };
  try {
    await p.goto(url, { timeout: 120000 });
    await p.locator("#state.ok").waitFor();
    await open();
    assert.equal(
      await p.innerText("#chain-command"),
      "clpsi pside test tickets",
    );
    // Cancel immediately, without racing the speed of the emulator.
    await p.evaluate(() => {
      const run = document.querySelector("#chain-run");
      run.click();
      run.click();
    });
    assert.match(await p.innerText("#chain-status"), /Cancelled/);
    await run();
    const baseline = await report();
    const checks = baseline.results;
    const refusals = checks.filter((s) => s.refused != null).length;
    const queries = checks.reduce((n, step) => n + step.queries, 0);
    assert(baseline.ok && baseline.nativeParity && baseline.events && queries);
    assert(checks.length > 1 && refusals > 0);
    assert(checks.every((s) => s.ok));
    assert(
      checks.some((s) => s.trace.some((call) => call.startsWith("tickets."))),
    );
    assert(checks.some((s) => s.refused?.includes("already used")));
    assert.equal(await p.locator(".chain-step").count(), checks.length);
    assert.equal(await p.locator(".chain-step.refused").count(), refusals);
    assert.equal(
      await p.locator(".chain-service").count(),
      baseline.services.length,
    );
    assert.equal(await p.locator("#chain-counts .failed b").innerText(), "0");
    if (out)
      await writeFile(
        resolve(out, engine + "-report.json"),
        JSON.stringify(baseline, null, 2) + "\n",
      );
    await p.locator(".chain-step.refused summary").first().click();
    await snap("steps");
    await p.selectOption("#chain-filter", "refused");
    assert.equal(await p.locator(".chain-step:visible").count(), refusals);
    await p.click("#chain-manifest-title");
    assert(
      (await p.innerText("#chain-manifest")).includes(
        baseline.services[0].sha256,
      ),
    );
    await snap("manifest");
    await p.click("#chain-edit");
    await p
      .locator("#filename")
      .filter({ hasText: "tests/chain.json" })
      .waitFor();
    assert.equal(await p.inputValue("#project"), "tickets");
    const editor = p.locator("#source");
    const original = await editor.inputValue();
    const script = JSON.parse(original);
    assert.equal(script.steps.length, checks.length);
    await open();
    assert.equal(
      await p.innerText("#chain-command"),
      "clpsi pside test file tests/chain.json",
    );
    assert(await p.isHidden("#chain-result"));
    await run();
    assert.deepEqual(await report(), baseline);
    await p.click("#chain-edit");
    await open();
    await p.selectOption("#chain-source", "tests/branch.chain.json");
    await run();
    const branch = await report();
    assert(branch.ok && !branch.nativeParity);
    assert.deepEqual(branch.results[4].answer, {
      roster: [{ account: "door" }],
    });
    assert.deepEqual(branch.results[6].answer, { roster: [] });
    assert.match(await p.innerText("#chain-command"), /branch\.chain\.json$/);
    await p.selectOption("#chain-source", "tests/chain.json");
    await p.click("#chain-edit");
    // A changed expectation must fail on the real worker; error text stays inert.
    const broken = {
      ...script,
      steps: [{ ...script.steps[0], expect: "<img src=x>" }],
    };
    const wrong = JSON.stringify(broken);
    await editor.fill(wrong);
    await open();
    await run(false);
    assert.equal(await p.locator("#chain-dialog img").count(), 0);
    assert.equal(await p.locator(".chain-step.failed[open]").count(), 1);
    await snap("failed");
    await p.click("#chain-edit");
    await editor.fill("{");
    await open();
    await run(false);
    assert(await p.isHidden("#chain-result"));
    assert(await p.isHidden("#chain-download"));
    await p.click("#chain-edit");
    // Undo both edits and check the original buffer byte for byte.
    // WebKit may group both replacements into a single edit.
    await p.locator("#chain-dialog").waitFor({ state: "hidden" });
    assert.equal(await editor.inputValue(), "{");
    await editor.press("ControlOrMeta+z");
    if ((await editor.inputValue()) === wrong)
      await editor.press("ControlOrMeta+z");
    assert.equal(await editor.inputValue(), original);
    // A failed run keeps the editor buffer alive for a one-key fix.
    await p.click("#vim");
    await p.waitForSelector(".cm-content");
    const line =
      original.split("\n").findIndex((s) => s.includes('"expect": "ok"')) + 1;
    await p.keyboard.type(":" + line + "s/ok/wrong/");
    await p.keyboard.press("Enter");
    await open();
    await run(false);
    assert.match(await p.innerText("#chain-status"), /wrong/);
    await p.click("#chain-edit");
    await p.keyboard.press("u");
    assert.equal(await editor.inputValue(), original);
    await p.keyboard.type(":build");
    await p.keyboard.press("Enter");
    await p.waitForSelector("#state.ok, #state.error", { timeout: 900000 });
    assert.equal(
      await p.getAttribute("#state", "class"),
      "ok",
      await p.innerText("#log"),
    );
    await snap("vim");
    await open();
    await run();
    assert.deepEqual(await report(), baseline);
    await p.keyboard.press("Escape");
    await p.setViewportSize({ width: 375, height: 780 });
    await p.click("#mobile-chain");
    await run();
    assert(
      await p.evaluate(() => {
        const dialog = document.getElementById("chain-dialog");
        return (
          dialog.scrollWidth <= dialog.clientWidth &&
          document.body.scrollWidth <= innerWidth
        );
      }),
    );
    await snap("mobile");
    assert.deepEqual(errors, []);
    console.log(
      engine,
      checks.length,
      "checks,",
      refusals,
      "expected refusals,",
      queries,
      "queries,",
      baseline.events,
      "events,",
      baseline.digest,
    );
    return baseline;
  } catch (e) {
    await snap("unexpected");
    console.error(engine, errors, await p.textContent("#chain-status"));
    throw e;
  }
}
try {
  let first;
  for (const engine of process.env.TEST_ENGINE ? [process.env.TEST_ENGINE] : ["chromium","webkit"]) {
    const b = await pw[engine].launch();
    try {
      const baseline = await exercise(engine, b);
      if (first) assert.deepEqual(baseline, first);
      first = baseline;
    } finally {
      await b.close();
    }
  }
} finally {
  server?.close();
}
