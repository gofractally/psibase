// Exercise the modal with real SDK catalogs and a disposable starter.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { serve } from "../host.mjs";
const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const server = await serve({ port: 0 });
try {
  for (const kind of ["chromium", "webkit"]) {
    const browser = await pw[kind].launch({
      executablePath:
        kind === "chromium" ? process.env.CHROME : process.env.WEBKIT,
    });
    try {
      const page = await browser.newPage({
        viewport: { width: 1300, height: 850 },
      });
      await page.goto("http://127.0.0.1:" + server.address().port + "/");
      await page.waitForSelector("#state.ok");
      await page.evaluate(async () => {
        const { showDependencies } = await import("/dependencies.mjs");
        const { apiCatalog } = await import("/account-api.mjs");
        const { createProject } = await import("/project.mjs");
        const { projectInfo } = await import("/app-view.mjs");
        const files = await createProject("hall", "rust"),
          catalog = await apiCatalog();
        window.events = [];
        window.picker = () =>
          showDependencies({
            ...catalog,
            files,
            parts: projectInfo(files).parts,
            changed: (path, name) => events.push([path, name]),
            inspect: (name) => events.push(name),
          });
        window.picker();
      });
      const dialog = page.locator("#dependencies");
      const search = dialog.getByRole("searchbox");
      const button = (label) =>
        dialog.getByRole("button", { name: label, exact: true });
      await search.fill("@tokens");
      await dialog.locator('[data-dependency="tokens"]').click();
      await dialog.getByLabel("Purpose").fill("Accept tokens");
      if (process.env.CHAIN_SHOTS)
        await page.screenshot({
          path: resolve(process.env.CHAIN_SHOTS, kind + "-dependency.png"),
        });
      await button("Add dependency").click();
      await dialog.waitFor({ state: "detached" });
      await page.setViewportSize({ width: 375, height: 695 });
      await page.evaluate(() => {
        window.picker();
      });
      await button("In project · 1").click();
      await dialog.getByText("Accept tokens", { exact: true }).waitFor();
      assert(
        await dialog.evaluate(
          (d) =>
            d.scrollWidth <= d.clientWidth && d.clientHeight <= innerHeight,
        ),
      );
      if (process.env.CHAIN_SHOTS)
        await page.screenshot({
          path: resolve(
            process.env.CHAIN_SHOTS,
            kind + "-dependency-small.png",
          ),
        });
      await button("Remove dependency").click();
      await dialog.waitFor({ state: "detached" });
      await page.evaluate(() => {
        window.picker();
      });
      await search.fill("nft");
      await button("View API →").click();
      await dialog.waitFor({ state: "detached" });
      assert.deepEqual(await page.evaluate(() => window.events), [
        ["psibase.json", "tokens"],
        ["psibase.json", "tokens"],
        "nft",
      ]);
      await page.setViewportSize({ width: 1300, height: 850 });
      await page.evaluate(() => {
        window.picker();
      });
      await search.fill("@tokens");
      await dialog.getByLabel("Required methods").fill("getToken,transfer");
      await button("Add interface").click();
      await dialog.waitFor({ state: "detached" });
      assert.deepEqual(await page.evaluate(() => window.events.at(-1)), [
        "dependencies.lock",
        "tokens",
      ]);
      await page.evaluate(() => {
        window.picker();
      });
      await search.fill("@tokens");
      await button("Check compatibility").click();
      await dialog.getByText(/@tokens · exact/).waitFor();
      await button("View bindings").click();
      const select = dialog.getByLabel("Generated file");
      await select.selectOption("rust/src/lib.rs");
      assert.match(
        await dialog.locator(".binding-view pre").textContent(),
        /fn getToken/,
      );
      await select.selectOption("cpp/include/services/user/Tokens.hpp");
      assert.match(
        await dialog.locator(".binding-view pre").textContent(),
        /transfer/,
      );
      await button("Close").click();
      await button("Unpin").click();
      await dialog.waitFor({ state: "detached" });
      await page.click("#add-dependency");
      await search.fill("@tokens");
      await dialog.getByLabel("Purpose").fill("Accept payments");
      await button("Add dependency").click();
      await dialog.waitFor({ state: "detached" });
      await page.waitForSelector('[data-account="tokens"]');
      assert.equal(
        await page.locator("#account-api h2").innerText(),
        "@tokens",
      );
      await page.click("#build");
      await page.waitForSelector("#state.ok");
      await page.click("#add-dependency");
      await search.fill("@tokens");
      await dialog.getByText("Accept payments", { exact: true }).waitFor();
      await button("Remove dependency").click();
      await dialog.waitFor({ state: "detached" });
      await page.waitForSelector('[data-account="tokens"]', {
        state: "detached",
      });
      console.log(
        kind,
        "add, remove, API preview, sidebar integration and build passed",
      );
    } finally {
      await browser.close();
    }
  }
} finally {
  server.close();
}
