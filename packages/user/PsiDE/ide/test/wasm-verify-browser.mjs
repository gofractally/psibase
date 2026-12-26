// SDK maintainer check. Test the local host, or pass a full standalone HTML
// to exercise its embedded compilers and starter files without a network.
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";
import { home, serve } from "../host.mjs";
import { unpack } from "../archive.mjs";
import { createProject } from "../project.mjs";
const require = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
);
const pw = require("playwright-core");
const path = process.argv[2];
const server = path ? null : await serve({ port: 0 });
const out =
  process.env.CHAIN_SHOTS ||
  (await mkdtemp(resolve(tmpdir(), "pside-verify-")));
try {
  for (const kind of ["chromium", "webkit"]) {
    // Exercise both input methods. Headless WebKit can send simulated
    // pointer events outside the viewport.
    const activate = (control) =>
      kind === "webkit" ? control.press("Enter") : control.click();
    const browser = await pw[kind].launch({
      executablePath:
        kind === "webkit" ? process.env.WEBKIT : process.env.CHROME,
    });
    try {
      for (const profile of ["cpp", "rust"]) {
        const p = await browser.newPage({
          viewport: { width: 1440, height: 950 },
        });
        try {
          if (!server) await p.context().setOffline(true);
          const url = server
            ? "http://127.0.0.1:" + server.address().port + "/"
            : pathToFileURL(resolve(path)).href;
          await p.goto(url, { timeout: 120000 });
          await p.waitForSelector("#state.ok");
          await activate(p.locator("#new-project"));
          await p.selectOption("#starter-type", profile);
          const account = "my-7-app";
          await p.fill("#app-name", account);
          await p.press("#app-name", "Enter");
          await p.waitForSelector("#starter", { state: "hidden" });
          await p.waitForSelector("#state.ok", { timeout: 65000 });
          await activate(p.locator("#ui-test"));
          await p
            .locator("#stats")
            .filter({ hasText: "4 checks passed" })
            .waitFor({ timeout: 14000 });
          await activate(p.locator("#verify"));
          await activate(p.locator("#verify-run"));
          await p.waitForSelector("#verify-status.verified", {
            timeout: 65000,
          });
          const row = p
            .locator(".checks-list details")
            .filter({ hasText: "site/tables.wasm" });
          assert.match(await row.innerText(), /match/);
          await activate(row.locator("summary"));
          const name = resolve(out, kind + "-" + profile);
          await p.screenshot({ path: name + ".png" });
          const [report] = await Promise.all([
            p.waitForEvent("download"),
            activate(p.locator("#verify-download")),
          ]);
          await report.saveAs(name + ".json");
          await activate(p.locator("#verify-close"));
          const [zip] = await Promise.all([
            p.waitForEvent("download"),
            activate(p.locator("#export")),
          ]);
          await zip.saveAs(name + ".zip");
          const bundle = await unpack(await readFile(name + ".zip"));
          const project = await createProject(account, profile);
          for (const [file, bytes] of project) {
            const source = bundle.get("source/" + file);
            assert(source, "Missing source/" + file);
            assert.deepEqual(new Uint8Array(source), bytes, file);
          }
          const reportData = JSON.parse(await readFile(name + ".json", "utf8"));
          assert.equal(
            reportData.files.find((f) => f.path === "site/tables.wasm").kind,
            "generated",
          );
          if (process.env.CLPSI_VERIFY_BIN) {
            const cli = execFileSync(
              process.env.CLPSI_VERIFY_BIN,
              [
                "pside",
                "verify",
                name + ".zip",
                "--sdk",
                home,
                "--report",
                "json",
              ],
              { encoding: "utf8" },
            );
            assert.deepEqual(JSON.parse(cli), reportData);
          }
          console.log(kind, profile, reportData.status, reportData.bundle);
        } catch (e) {
          console.error(
            await p.innerText("#log"),
            await p.innerText("#check-result"),
          );
          throw e;
        } finally {
          await p.close();
        }
      }
    } finally {
      await browser.close();
    }
  }
} finally {
  server?.close();
  if (!process.env.CHAIN_SHOTS) await rm(out, { recursive: true, force: true });
}
