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
const server = process.argv[2] ? null : await serve({ port: 0 });
const url = server
  ? "http://127.0.0.1:" + server.address().port + "/"
  : pathToFileURL(resolve(process.argv[2])).href;
try {
  for (const kind of ["chromium", "webkit"]) {
    const b = await pw[kind].launch({
      executablePath:
        kind === "webkit" ? process.env.WEBKIT : process.env.CHROME,
    });
    const p = await b.newPage({ viewport: { width: 1500, height: 980 } });
    const errors = [];
    p.on("pageerror", (e) => errors.push(e.message.slice(0, 140)));
    const api = p.locator("#account-api");
    const snap = async (label) => {
      if (process.env.CHAIN_SHOTS)
        await p.screenshot({
          path: resolve(process.env.CHAIN_SHOTS, kind + "-" + label + ".png"),
        });
    };
    try {
      if (!server) await p.context().setOffline(true);
      await p.goto(url, { timeout: 120000 });
      await p.waitForSelector("#state.ok", { timeout: 90000 });
      await p.selectOption("#project", "tickets");
      await p.waitForSelector('[data-path="services/tickets.rs"]');
      if (process.env.TEST_OWN_API && kind === "chromium") {
        await p.waitForSelector('[data-account="tickets"]', {
          timeout: 600000,
          state: "attached",
        });
        await p.locator('[data-account="tickets"]').click();
        await api.getByRole("searchbox").fill("assign");
        await api
          .getByText(/Appoint an usher or revoke/)
          .first()
          .waitFor();
        await snap("docs-generated");
        await api
          .getByRole("button", { name: "+ Write docs", exact: true })
          .first()
          .click();
        await p
          .locator(".api-writer textarea")
          .fill("An **organizer** appoints an usher to check tickets.");
        await p.getByRole("button", { name: "Save documentation" }).click();
        await api.getByText(/appoints an usher/).waitFor();
        await snap("project-api");
        assert.equal(await p.locator("#state").innerText(), "Changed");
        await api.getByRole("button", { name: "Open file" }).first().click();
        assert.equal(
          await p.locator("#filename").innerText(),
          "docs/api/tickets/actions/assign.md",
        );
        console.log(kind, "read and wrote own API documentation");
      }
      await p.click("#add-dependency");
      const picker = p.locator("#dependencies");
      await picker.getByRole("searchbox").fill("profiles");
      await picker.locator('[data-dependency="profiles"]').click();
      await picker
        .locator(".dep-purpose input")
        .fill("Display an organizer’s avatar");
      await snap("pick-account");
      await picker.locator("#dependency-apply").click();
      assert.equal(await api.locator("h2").innerText(), "@profiles");
      await p.locator('[data-account="tokens"]').click();
      await api.getByRole("searchbox").fill("setState");
      const state = api.locator(".api-member").first();
      await state.locator(".api-choices").waitFor();
      assert.match(
        await state.locator(".api-signature").innerText(),
        /state: DepositPolicy/,
      );
      assert.deepEqual(
        await state.locator(".api-choice code").allTextContents(),
        ["Ask = 0", "Accept = 1", "Reject = 2"],
      );
      assert.match(await state.locator(".api-args").innerText(), /u8/);
      await snap("deposit-policy");
      await state
        .locator(".api-type")
        .filter({ hasText: "DepositPolicy" })
        .click();
      assert.match(
        await state.locator(".api-definition").innerText(),
        /enum DepositPolicy/,
      );
      await api.getByRole("searchbox").fill("setHalves");
      const halves = api
        .locator(".api-member")
        .filter({ has: p.locator("summary code", { hasText: /^setHalves$/ }) })
        .first();
      await halves.getByText(/pool share represents/).waitFor();
      await halves.locator(".api-type").first().click();
      await halves.getByText(/Unsigned 32-bit integer/).waitFor();
      await halves.getByRole("button", { name: "Close type" }).click();
      await halves.locator(".api-more summary").click();
      await snap("set-halves");
      await halves.locator(".api-more summary").click();
      await halves
        .getByRole("button", { name: "+ Add note", exact: true })
        .first()
        .click();
      await p
        .locator(".api-writer textarea")
        .fill("**Issuer hint** only. <script>apiDocLeak()</script>");
      await p
        .locator(".api-writer")
        .getByRole("button", { name: "Preview" })
        .click();
      assert.equal(
        await p.locator(".api-preview strong").innerText(),
        "Issuer hint",
      );
      assert.equal(await p.locator(".api-preview script").count(), 0);
      await p.getByRole("button", { name: "Save documentation" }).click();
      await halves.locator(".api-notes strong").waitFor();
      await halves.getByRole("button", { name: "Open file" }).click();
      assert.equal(
        await p.locator("#filename").innerText(),
        "docs/api/tokens/actions/setHalves.md",
      );
      await p.locator('[data-account="tokens"]').click();
      await api.getByRole("searchbox").fill("issuer hint");
      assert.equal(
        await api
          .locator(".api-member")
          .first()
          .locator("summary code")
          .first()
          .innerText(),
        "setHalves",
      );
      await p.locator("#add-dependency").click();
      await picker.getByRole("searchbox").fill("profiles");
      await picker.locator('[data-dependency="profiles"]').click();
      await picker.locator("#dependency-apply").click();
      assert.equal(await p.locator('[data-account="profiles"]').count(), 0);
      console.log(
        kind,
        "account picker, add, remove, issuer metadata, numbers and safe editable Markdown passed",
      );
      await p.locator('[data-account="tokens"]').click();
      await api.getByRole("searchbox").fill("transfer");
      const entry = api
        .locator(".api-member")
        .filter({ has: p.locator("summary code", { hasText: /^transfer$/ }) })
        .first();
      await entry.waitFor();
      if (!(await entry.evaluate((e) => e.open)))
        await entry.locator("summary").click();
      assert.match(await entry.locator("pre").innerText(), /token_id/);
      await entry
        .locator(".api-type")
        .filter({ hasText: "Address" })
        .first()
        .click();
      assert.match(
        await entry.locator(".api-definition").innerText(),
        /trustee/,
      );
      await snap("account-api");
      await api.getByRole("button", { name: /^Client / }).click();
      await api.locator(".api-member").first().waitFor();
      await api.getByRole("button", { name: /^Queries / }).click();
      assert((await api.locator(".api-member").count()) > 0);
      await p.locator('[data-account="nft"]').click();
      assert.equal(await api.locator("h2").innerText(), "@nft");
      await p.locator('[data-account="appstore"]').click();
      await api.getByRole("searchbox").fill("listIfReady");
      assert.match(await api.locator(".api-list").innerText(), /listIfReady/);
      await api.locator(".api-refs summary").click();
      await api
        .getByRole("button", { name: "service/Cargo.toml", exact: true })
        .click();
      assert.equal(await p.innerText("#filename"), "service/Cargo.toml");
      await p.setViewportSize({ width: 393, height: 852 });
      const choose = p.locator('button[data-pane="files"]');
      if (await choose.isVisible()) await choose.click();
      await p.locator('[data-account="tokens"]').click();
      await api.getByRole("searchbox").fill("transfer");
      assert(await api.isVisible());
      assert(
        await p.evaluate(
          () => document.documentElement.scrollWidth <= innerWidth,
        ),
      );
      await snap("api-phone");
      await api.locator(".api-bar button").click();
      assert(!(await api.isVisible()));
      assert.deepEqual(errors, []);
      console.log(
        kind,
        "Tokens, NFT, App Store, action signatures, query + client interfaces, source navigation, narrow layout passed",
      );
    } catch (e) {
      console.error(errors);
      await snap("api-failure");
      throw e;
    } finally {
      await b.close();
    }
  }
} finally {
  server?.close();
}
