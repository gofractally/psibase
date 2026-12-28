// End-to-end local browser exercise. Substitute only the Home message port
// with the CLI broker, loading both real client plugins into a scratch home.
// node test/browser.mjs CLPSI KIT SIGNED_CHECKOUT [SCREENSHOT_DIR]
import { createRequire } from "node:module";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { mkdtemp, rm, writeFile, readFile } from "node:fs/promises";
import { join, resolve, extname } from "node:path";
import { tmpdir } from "node:os";
import assert from "node:assert/strict";
const [cli, kit, fixture, out] = process.argv.slice(2).map((p) => resolve(p));
const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const home = await mkdtemp(join(tmpdir(), "git-browser-"));
const cliCall = async (...args) => {
  const { stdout } = await promisify(execFile)(
    cli,
    [
      "--dev",
      "git=" + join(kit, "git"),
      "--dev",
      "pside=" + join(kit, "pside"),
      ...args,
    ],
    {
      cwd: fixture,
      env: { ...process.env, CLPSI_HOME: home },
      maxBuffer: 4000000,
    },
  );
  return stdout.trim();
};
let browser;
try {
  await writeFile(
    join(home, "session.json"),
    JSON.stringify({
      api: "http://psibase.localhost:1/",
      chain: "b".repeat(64),
      user: "alice",
      token: "test-only",
    }),
  );
  await cliCall("git", "create", "sdk-test");
  // The test checkout belongs to this fixture. The plugin receives only the chosen bundle.
  const file = join(home, "fixture.bundle");
  await promisify(execFile)("git", ["bundle", "create", file, "vault-interop"], {
    cwd: fixture,
  });
  await cliCall("git", "save", "sdk-test", "--branch", "vault-interop", file);
  for (const engine of ["chromium", "webkit"]) {
    browser = await pw[engine].launch({
      executablePath:
        engine === "webkit" ? process.env.WEBKIT : process.env.CHROME,
    });
    const page = await browser.newPage({
      viewport: { width: 1170, height: 760 },
      serviceWorkers: "block",
    });
    const error = [];
    page.on("pageerror", (e) => error.push(e.message));
    page.setDefaultTimeout(20000);
    await page.exposeFunction("testCall", async (app, method, args) => {
      assert(["repository", "git_repo"].includes(method));
      return JSON.parse(
        await cliCall("call", app, method, JSON.stringify(args)),
      );
    });
    await page.route("https://*.test/**", async (route) => {
      const url = new URL(route.request().url()),
        app = url.hostname.split(".")[0];
      const path = decodeURIComponent(
        url.pathname === "/" ? "/index.html" : url.pathname,
      );
      if (
        !["git", "pside"].includes(app) ||
        path.includes("..") ||
        path.includes("\\")
      )
        return route.abort();
      if (["/common/common-lib.js", "/sdk/deps/common-lib.js"].includes(path)) {
        const shim =
          'const service="' +
          app +
          '",state=()=>({service,session:1,user:"alice",status:"live"});export const dock={open(){}};export const clientPlugin=()=>({state,onSession(){},onState(f){f(state())},callAs:(user,m,args)=>testCall(service,m,args)});';
        return route.fulfill({ body: shim, contentType: "text/javascript" });
      }
      const types = {
        ".js": "text/javascript",
        ".mjs": "text/javascript",
        ".json": "application/json",
        ".html": "text/html",
        ".svg": "image/svg+xml",
        ".css": "text/css",
        ".wasm": "application/wasm",
      };
      try {
        return await route.fulfill({
          path: join(kit, app, "site", path),
          contentType: types[extname(path)] || "application/octet-stream",
        });
      } catch {
        return route.fulfill({ status: 404, body: "Missing" });
      }
    });
    const click = (id) => page.locator("#" + id).click();
    const snap = async (label) => {
      if (out)
        await page.screenshot({
          path: join(out, engine + "-" + label + ".png"),
        });
    };
    await page.goto("https://git.test/");
    await page.locator(".revision").last().click();
    await page.getByText(/^Valid SSH signature/).waitFor();
    await page.locator("#changes summary").first().click();
    await page.locator("#changes pre").waitFor();
    await snap("signature");
    await click("close");
    await click("pin");
    await click("approve");
    await page.getByText(/Branch saved in Offline copies/).waitFor();
    await click("local");
    await page.locator(".revision").last().click();
    await page.getByText(/^Valid SSH signature/).waitFor();
    await click("close");
    await click("save");
    await page.locator("#files").setInputFiles({
      name: "notes.txt",
      mimeType: "text/plain",
      buffer: Buffer.from("Offline draft " + engine),
    });
    await page.locator("#save-form button").click();
    await page
      .locator(".revision")
      .nth(engine === "webkit" ? 2 : 1)
      .waitFor();
    await click("pin");
    await click("approve");
    await page.getByText(/Copied vault-interop to My account/).waitFor();
    await click("forget");
    await click("approve");
    await page.getByText("No repositories yet.").waitFor();
    await click("account");
    await page.locator(".revision").nth(1).waitFor();
    await click("share");
    await page.locator("#access").selectOption("write");
    await page.locator("#grant button").click();
    await page.locator("#grants button").waitFor();
    await click("close");
    await page.setViewportSize({ width: 360, height: 730 });
    assert(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= window.innerWidth,
      ),
    );
    await snap("git-phone");
    await page.setViewportSize({ width: 1320, height: 900 });
    await page.goto("https://pside.test/");
    await page.locator("#state.ok").waitFor({ state: "attached" });
    await click("git");
    await page.locator("#git-account summary").click();
    await page.locator("#message").fill("Preserve the working copy");
    await click("commit-btn");
    await page.waitForFunction(() =>
      document
        .querySelector("#git-status")
        .textContent.startsWith("Committed "),
    );
    await click("git-available");
    await page.waitForFunction(
      () =>
        document.querySelector("#git-shared-branch").value === "vault-interop",
    );
    await click("git-receive");
    await page
      .waitForFunction(() =>
        document
          .querySelector("#git-status")
          .textContent.startsWith("Fetched "),
      )
      .catch(async (e) => {
        console.error(await page.locator("#git-status").innerText(), error);
        throw e;
      });
    await snap("ide");
    await page.goto("https://git.test/");
    await click("share");
    await page.locator("#grants button").click();
    await page.getByText("App access updated.").waitFor();
    assert.equal(await page.locator("#grants button").count(), 0);
    await click("close");
    const enter = async () => {
      await page.goto("https://pside.test/");
      await page
        .locator("#git-account:not([hidden])")
        .waitFor({ state: "attached" });
      await click("git");
      await page.locator("#git-account summary").click();
    };
    await enter();
    await page.locator("#git-access").selectOption("write");
    await click("git-request");
    await page.getByText(/Choose a repository in Git, approve/).waitFor();
    await page.goto("https://git.test/");
    await page.locator("#requests select").selectOption("sdk-test");
    await page.locator(".revision").nth(1).waitFor();
    await snap("requests");
    await page.locator("#requests .primary").click();
    await page.locator("#requests").waitFor({ state: "hidden" });
    await click("share");
    await page.locator("#grants button").click();
    await page.getByText("App access updated.").waitFor();
    await click("close");
    await enter();
    await click("git-request");
    await page.getByText(/Approve in Git, then return/).waitFor();
    await page.goto("https://git.test/");
    await page.locator("#requests .primary").click();
    await page.locator("#requests").waitFor({ state: "hidden" });
    await enter();
    await page.locator("#git-create-name").fill(engine);
    await click("git-create");
    await page.waitForFunction(
      (key) => document.querySelector("#git-shared").value === key,
      "pside/" + engine,
    );
    await click("git-send");
    await click("gh-confirm");
    await page.locator("#git-status").filter({ hasText: "Saved " }).waitFor();
    await page.goto("https://git.test/");
    await page
      .locator("#repos")
      .getByText("pside/" + engine)
      .waitFor();
    await page.locator(".revision").first().waitFor();
    await snap("projects");
    await click("apps");
    await page.locator("#creators button").click();
    await page.getByText(/can no longer create/).waitFor();
    await cliCall("git", "grant", "pside/" + engine, "pside", "none");
    assert.deepEqual(error, []);
    console.log(
      engine +
        " PASS signature, diff, grant, PsiDE branch fetch, revoke and phone layout.",
    );
    await browser.close();
    browser = null;
  }
} finally {
  await browser?.close();
  await rm(home, { recursive: true, force: true });
}
