import { createRequire } from "node:module";
import { serve } from "../host.mjs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { mkdtemp } from "node:fs/promises";
import { tmpdir } from "node:os";
import assert from "node:assert/strict";
const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const out =
  process.env.CHAIN_SHOTS || (await mkdtemp(resolve(tmpdir(), "pside-home-")));
const server = process.argv[2] ? null : await serve({ port: 0 });
try {
  for (const kind of ["chromium", "webkit"]) {
    const b = await pw[kind].launch({
      executablePath:
        kind === "webkit" ? process.env.WEBKIT : process.env.CHROME,
    });
    const p = await b.newPage({ viewport: { width: 1450, height: 990 } });
    p.setDefaultTimeout(18000);
    const errors = [];
    p.on("pageerror", (e) => errors.push(e.message.slice(0, 270)));
    p.on("console", (e) => {
      if (e.type() === "error") console.log(e.text().slice(0, 200));
    });
    const snap = (name) =>
      p.screenshot({ path: out + "/" + kind + "-" + name + ".png" });
    try {
      if (!server) await p.context().setOffline(true);
      const url = server
        ? "http://127.0.0.1:" + server.address().port + "/"
        : pathToFileURL(resolve(process.argv[2])).href;
      await p.goto(url, { timeout: 120000 });
      await p.locator("#state.ok").waitFor();
      await p.click("#settings");
      await p.selectOption("#binding", "vim");
      await p.click("#close-settings");
      await p.waitForSelector(".cm-content");
      await p.reload();
      await p.waitForSelector(".cm-content");
      await p.locator("#state.ok").waitFor();
      await p.click("#verify");
      await p.click("#verify-run");
      await p.locator("#verify-status.verified").waitFor();
      await snap("verified");
      await p.click("#verify-close");
      await p.selectOption("#project", "tickets");
      const f = p.frameLocator("iframe.test-frame");
      await f
        .getByText("Winter market", { exact: true })
        .first()
        .waitFor({ timeout: 900000 });
      await p.waitForSelector(".cm-content");
      await snap("tickets");
      await p.click("#net");
      await p.getByRole("button", { name: "Tickets", exact: true }).click();
      await f.getByRole("heading", { name: "Explore events" }).waitFor();
      await p.click("#me");
      await p.locator(".sim-modal button").filter({ hasText: "alice" }).click();
      await f.getByRole("heading", { name: "Explore events" }).waitFor();
      await p.click("#ui-test");
      await p.locator(".sim-modal .primary").click();
      await p
        .locator("#lab-status-line")
        .filter({ hasText: /passed|Timed out|Stopped/ })
        .waitFor({ timeout: 42000 });
      console.log(kind, await p.innerText("#lab-status-line"));
      await snap("ui-passed");
      assert.match(await p.innerText("#lab-status-line"), /passed/);
      await p.click("#verify");
      await p.click("#verify-run");
      await p.locator("#verify-status.verified").waitFor({ timeout: 900000 });
      await snap("cargo");
      const [report] = await Promise.all([
        p.waitForEvent("download"),
        p.click("#verify-download"),
      ]);
      await report.saveAs(resolve(out, kind + "-verify.json"));
      await p.click("#verify-close");
      const [zip] = await Promise.all([
        p.waitForEvent("download"),
        p.click("#export"),
      ]);
      const path = resolve(out + "/" + kind + "-tickets.zip");
      await zip.saveAs(path);
      await p.click("#verify");
      await p.selectOption("#verify-mode", "zip");
      await p.setInputFiles("#verify-input", path);
      await p.click("#verify-run");
      await p.locator("#verify-status.verified").waitFor({ timeout: 900000 });
      await p.click("#verify-close");
      await p.selectOption("#test-user", "");
      await f.getByRole("heading", { name: "Explore events" }).waitFor();
      await snap("guest");
      await p.setViewportSize({ width: 390, height: 844 });
      await p.locator("button[data-pane=preview]").click();
      await snap("mobile");
      assert(await p.evaluate(() => document.body.scrollWidth <= innerWidth));
      assert.deepEqual(errors, []);
      console.log(
        kind,
        "Home tests, Vim setting persistence and verification OK",
      );
    } catch (e) {
      console.log(
        kind,
        errors,
        await p.innerText("#check-result"),
        (await p.innerText("#log")).slice(-1400),
        await p.innerText("#verify-status"),
        e.message.slice(0, 410),
      );
      await snap("fail");
      process.exitCode = 1;
    } finally {
      await b.close();
    }
  }
} finally {
  server?.close();
}
