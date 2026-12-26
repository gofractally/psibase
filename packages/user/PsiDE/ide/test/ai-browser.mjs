// Run from the PsiDE source tree with playwright-core. Model responses are
// scripted locally. Pass a standalone HTML path to check the offline flow.
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import assert from "node:assert/strict";
import { serve } from "../host.mjs";
const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const local = process.argv[2];
if (!local) process.env.OPENAI_API_KEY = "dummy-no-key";
const endpoint = local ? null : await serve({ port: 0, aiModel: "simulation" });
const originalFetch = globalThis.fetch;
let sent = 0;
globalThis.fetch = async (url, opts) => {
  assert.equal(url, "https://api.openai.com/v1/responses");
  const { input, tools, store } = JSON.parse(opts.body);
  assert.equal(store, false);
  assert.equal(tools, undefined);
  sent++;
  let fix = input.includes("Check 3 failed");
  return Response.json({
    status: "completed",
    output: [
      {
        type: "message",
        role: "assistant",
        content: [
          {
            type: "output_text",
            text: JSON.stringify({
              message: fix
                ? "I restored the refusal message."
                : "I changed the notice for a double booking.",
              edits: [
                {
                  path: "src/rules.mjs",
                  find: fix ? "Another booking" : "Already reserved",
                  replace: fix ? "Already reserved" : "Another booking",
                },
              ],
            }),
          },
        ],
      },
    ],
  });
};
const url = local
  ? pathToFileURL(resolve(local)).href
  : "http://127.0.0.1:" + endpoint.address().port + "/";
try {
  for (const engine of ["chromium", "webkit"]) {
    const b = await pw[engine].launch({
      executablePath:
        engine === "webkit" ? process.env.WEBKIT : process.env.CHROME,
    });
    sent = 0;
    const p = await b.newPage({
      viewport: { width: 1390, height: 908 },
      offline: !!local,
    });
    p.setDefaultTimeout(14000);
    let errors = [];
    p.on("pageerror", (e) => {
      errors.push(e.message);
      console.log(e.stack.slice(0, 450));
    });
    p.on("response", (r) => {
      if (!r.ok()) console.log("http error", r.url().slice(-72));
    });
    try {
      await p.goto(url, { timeout: 60000 });
      await p.waitForSelector("#state.ok", { timeout: 45000 });
      await p.click("#lab");
      await p.click("#try-sample");
      await p.locator("#lab-dialog").waitFor({ state: "hidden" });
      await p.waitForSelector("#state.ok", { state: "attached" });
      const original = await p.inputValue("#project");
      await p.click("#ai-open");
      await p.waitForSelector("#ai-demo");
      console.log(
        engine,
        local || "web",
        "language model",
        await p.evaluate(() =>
          typeof LanguageModel === "function"
            ? LanguageModel.availability()
            : "unsupported",
        ),
      );
      if (!local) {
        await p.waitForFunction(
          () => document.querySelector("#ai-mode").value === "relay",
        );
        assert.equal(await p.locator("#ai-files input").count(),0);
        await p.fill("#ai-task","Change the double-booking message to Another booking.");
        await p.click("#ai-ask");
        await p.locator("#ai-submit:visible").waitFor();
        assert.ok((await p.inputValue("#ai-raw")).includes("src/rules.mjs"));
        await p.click("#ai-submit");
        await p.locator("#ai-thread .a-ok").waitFor({timeout:60000});
        assert.match(await p.locator("#ai-thread").innerText(),/Check 3 failed/);
        assert.ok(await p.isEnabled("#ai-apply"));
        await p.click("#ai-dialog .dismiss");
        assert.equal(await p.inputValue("#project"), original);
        await p.click("#ai-open");
        await p.waitForSelector("#ai-demo");
      }

      await p.click("#ai-demo");
      await p.click("#ai-check");
      await p
        .locator("#ai-thread")
        .getByText("Draft built. 8 checks passed.")
        .waitFor();

      await p.setViewportSize({ width: 390, height: 765 });
      assert.ok(
        await p.evaluate(
          () => document.getElementById("ai-dialog").scrollWidth <= innerWidth,
        ),
      );
      await p.click("#ai-apply");
      await p.waitForSelector("#ai-dialog", { state: "hidden" });
      await p.waitForSelector("#state.ok", { state: "attached" });
      assert.notEqual(await p.inputValue("#project"), original);
      await p.setViewportSize({ width: 1390, height: 910 });
      await p.click("#ui-test");
      await p
        .locator("#stats")
        .filter({ hasText: "8 checks passed" })
        .waitFor();
      await p.click("#ai-open");
      await p.waitForSelector("#ai-demo");
      await p.selectOption("#ai-mode", "manual");
      await p.fill("#ai-task", "Try safety checks");
      await p.click("#ai-ask");
      await p.fill(
        "#ai-reply",
        JSON.stringify({
          message: "Not allowed",
          edits: [{ path: "test/ui.json", find: "abc", replace: "X" }],
        }),
      );
      await p.click("#ai-submit");
      await p
        .locator("#ai-status")
        .filter({ hasText: /refused/ })
        .waitFor();
      assert.equal(await p.locator(".a-diff").count(), 0);
      assert.deepEqual(errors, []);
      assert.equal(sent, local ? 0 : 2);
      console.log(engine, "passed", sent, "simulated model calls");
    } catch (e) {
      console.log((await p.locator("body").innerText()).slice(-800));
      throw e;
    } finally {
      await b.close();
    }
  }
} finally {
  globalThis.fetch = originalFetch;
  endpoint?.close();
}
