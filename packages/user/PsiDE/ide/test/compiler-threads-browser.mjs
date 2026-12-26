// Observe messages at the browser boundary without substituting a compiler.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { serve } from "../host.mjs";
import { threadLimit } from "../build-jobs.mjs";

const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const server = await serve({ port: 0 });
try {
  for (const engine of ["chromium", "webkit"]) {
    const browser = await pw[engine].launch({
      executablePath: engine === "chromium" ? process.env.CHROME : process.env.WEBKIT,
    });
    try {
      const page = await browser.newPage();
      const errors = [];
      page.on("pageerror", err => errors.push(err.message));
      await page.addInitScript(() => {
        const send = Worker.prototype.postMessage;
        window.jobs = [];
        Worker.prototype.postMessage = function (message) {
          if (message?.files || message?.verify) {
            const { clean, verify, verifyDraft, buildThreads } = message;
            window.jobs.push([verify ? "verify" : verifyDraft ? "ai" : clean ? "clean" : "build", buildThreads]);
          }
          return Reflect.apply(send, this, arguments);
        };
      });
      const ready = () => page.locator("#state.ok").waitFor();
      const jobs = () => page.evaluate(() => window.jobs);
      const select = page.locator("#build-threads");
      await page.goto("http://127.0.0.1:" + server.address().port);
      await ready();
      const auto = threadLimit("auto", await page.evaluate(() => ({
        hardwareConcurrency: navigator.hardwareConcurrency,
        deviceMemory: navigator.deviceMemory,
        userAgentData: { mobile: navigator.userAgentData?.mobile },
        userAgent: navigator.userAgent,
      })));
      assert.deepEqual((await jobs())[0], ["build", auto]);
      await page.click("#settings");
      assert.equal(await select.inputValue(), "auto");
      assert.equal(await select.locator("option").first().textContent(), "Auto (" + auto + ")");
      await select.selectOption("4");
      await page.locator("#settings-status").filter({ hasText: "Saved" }).waitFor();
      assert.equal(await page.evaluate(() => localStorage.getItem("pside.buildThreads")), "4");
      await page.click("#clean-build");
      await ready();
      assert.deepEqual((await jobs()).at(-1), ["clean", 4]);
      await page.reload();
      await ready();
      assert.equal(await select.inputValue(), "4");
      assert.deepEqual((await jobs())[0], ["build", 4]);
      await page.click("#verify");
      await page.click("#verify-run");
      await page.locator("#verify-status.verified").waitFor();
      assert.deepEqual((await jobs()).at(-1), ["verify", 4]);
      await page.click("#verify-close");
      const ok = await page.evaluate(async () => {
        const { checkDraft } = await import("./ai-check.mjs");
        const { createProject } = await import("./project.mjs");
        return (await checkDraft(await createProject("threadtest"), { verifyDraft: true })).ok;
      });
      assert(ok);
      assert.deepEqual((await jobs()).at(-1), ["ai", 4]);
      // The editor's IndexedDB backup also works without localStorage.
      await page.evaluate(() => localStorage.removeItem("pside.buildThreads"));
      await page.reload();
      await ready();
      assert.deepEqual((await jobs())[0], ["build", 4]);
      await page.click("#settings");
      await select.selectOption("auto");
      await page.click("#close-settings");
      await page.click("#build");
      await ready();
      assert.deepEqual((await jobs()).at(-1), ["build", auto]);
      assert.deepEqual(errors, []);
      console.log(engine, "OK Auto, persistence, clean build, Verify and AI draft threads");
    } finally {
      await browser.close();
    }
  }
} finally {
  server.close();
}
