// Exercise the actual Tickets view in the sandbox and read independently
// observed broker receipts. This complements the editable Home script.
import { createRequire } from "node:module";
import { serve } from "../host.mjs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import assert from "node:assert/strict";
const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const server = process.argv[2] ? null : await serve({ port: 0 });
const url = server
  ? "http://127.0.0.1:" + server.address().port + "/"
  : pathToFileURL(resolve(process.argv[2])).href;
try {
  for (const kind of ["chromium", "webkit"]) {
    const browser = await pw[kind].launch({
      executablePath:
        kind === "webkit" ? process.env.WEBKIT : process.env.CHROME,
    });
    const p = await browser.newPage({ viewport: { width: 1440, height: 967 } });
    p.setDefaultTimeout(20000);
    const errors = [];
    p.on("pageerror", (e) => errors.push(e.message.slice(0, 220)));
    const f = p.frameLocator("iframe.test-frame");
    const snap = async (name) => {
      if (process.env.CHAIN_SHOTS)
        await p.screenshot({
          path: resolve(process.env.CHAIN_SHOTS, kind + "-" + name + ".png"),
        });
    };
    const action = (name) =>
      f
        .getByRole("button", { name, exact: typeof name === "string" })
        .first()
        .click();
    const see = (text) => f.getByText(text).first().waitFor();
    const decision = (app, ok = true) =>
      p
        .locator(
          '.sim-modal[data-app="' +
            app +
            '"] ' +
            (ok ? ".primary" : "button:not(.primary)"),
        )
        .click();
    const user = async (name) => {
      await p.selectOption("#test-user", name);
      await f.getByRole("heading", { name: "Explore events" }).waitFor();
    };
    const tab = (name) => f.getByRole("link", { name, exact: true }).click();
    const fill = (name, value) =>
      f.locator('[name="' + name + '"]').fill(value);
    const price = async (amount) => {
      await f.getByPlaceholder("1", { exact: true }).fill("1");
      await f.getByPlaceholder("0.00").fill(amount);
      await action("Add");
    };
    const stamp = (n) =>
      new Date(Date.now() + n * 60000 - new Date().getTimezoneOffset() * 60000)
        .toISOString()
        .slice(0, 16);
    const closeCode = () =>
      p
        .locator("dialog.psi-pass")
        .getByRole("button", { name: "Close", exact: true })
        .first()
        .click();
    try {
      if (!server) await p.context().setOffline(true);
      await p.goto(url, { timeout: 120000 });
      await p.selectOption("#project", "tickets");
      if (process.env.TICKETS_IMPL === "cpp") {
        await p.selectOption("#implementation", "cpp");
        await p.click("#build");
      }
      await f.getByText("Winter market").first().waitFor({ timeout: 900000 });
      await p.click("#widen");
      await user("alice");
      await tab("Organize");
      await tab("Create");
      await fill("title", "Night concert");
      await fill("venue", "Main stage");
      await fill("sale", stamp(-20));
      await fill("starts", stamp(-5));
      await fill("ends", stamp(180));
      await fill("capacity", "80");
      await price("3.00");
      await f.locator("textarea").fill("## Lineup\n\nThe **quartet**.");
      await action("Publish event");
      await see("Night concert");
      if (!(await f.getByPlaceholder("@account").count()))
        await f.getByText("Night concert", { exact: true }).first().click();
      await f.getByPlaceholder("@account").fill("door");
      await action("Add Usher");
      await action(/remove door/i);
      await f
        .getByRole("button", { name: /remove door/i })
        .waitFor({ state: "hidden" });
      await user("door");
      await tab("Check in");
      await see("Winter market");
      assert.equal(await f.getByText("Night concert").count(), 0);
      await user("bob");
      await f.getByText("Night concert", { exact: true }).first().click();
      await f.locator("strong").filter({ hasText: "quartet" }).waitFor();
      await action(/buy for/i);
      await decision("nft", false);
      await see(/declined/i);
      await action(/buy for/i);
      await decision("nft");
      await decision("tokens", false);
      await see(/declined/i);
      assert(!/tickets\.buy/.test(await p.innerText("#log")));
      await action(/buy for/i);
      await decision("nft");
      await decision("tokens");
      await see("Ready offline");
      const nft = await f
        .getByText(/^NFT #/)
        .first()
        .innerText();
      await action("Transfer");
      await f.getByPlaceholder("@account").fill("carol");
      await action("Offer ticket");
      await decision("nft");
      await see("Offered to @carol");
      await user("carol");
      await tab("My tickets");
      await action("Accept ticket");
      await decision("nft");
      await see("Ready offline");
      await action("Resell");
      await price("2.00");
      await action("List for resale");
      await decision("nft");
      await see(/Listed for 2/);
      await snap("listed");
      await action("Withdraw offer");
      await decision("nft");
      await see("Ready offline");
      await action("Resell");
      await price("2.00");
      await action("List for resale");
      await decision("nft");
      await see(/Listed for 2/);
      await user("other");
      await f.getByText("Night concert", { exact: true }).first().click();
      await see("Resale from @carol");
      await snap("market");
      await action(/Buy for 2 /i);
      await decision("nft");
      await decision("tokens");
      await see("Ready offline");
      await see(nft);
      await action("Show entry code");
      await p
        .locator(".psi-pass-seconds")
        .filter({ hasText: /Expires in/ })
        .waitFor();
      await p
        .locator(".psi-pass")
        .getByRole("button", { name: "Refresh code" })
        .click();
      await snap("qr");
      await closeCode();
      await user("bob");
      await tab("My tickets");
      assert.equal(await f.getByText(nft).count(), 0);
      await user("other");
      await p.click("#wallet");
      await p.locator(".psi-pass").getByText("Night concert").waitFor();
      await closeCode();
      await p.click("#rerun");
      await tab("My tickets");
      await see(nft);
      const log = await p.innerText("#log");
      for (const [method, count] of [
        ["tickets.create", 1],
        ["tickets.assign", 2],
        ["tickets.buy", 2],
        ["tickets.list", 2],
        ["nft.uncredit", 1],
        ["tickets.bind", 3],
      ])
        assert.equal(log.split(method).length - 1, count, method);
      await p.click("#reset-lab");
      await p.getByRole("button", { name: "Empty events" }).click();
      await f.getByRole("heading", { name: "Explore events" }).waitFor();
      assert.equal(await f.getByText("Night concert").count(), 0);
      assert.deepEqual(errors, []);
      console.log(
        kind,
        "events, approvals, gifting, listing, withdrawal, resale, pass refresh, isolation and reset passed",
      );
    } catch (e) {
      console.error(
        kind,
        (
          await f
            .locator("body")
            .innerText({ timeout: 700 })
            .catch(() => "")
        ).slice(-640),
        (await p.innerText("#log")).slice(-950),
        errors,
      );
      await snap("error");
      throw e;
    } finally {
      await browser.close();
    }
  }
} finally {
  server?.close();
}
