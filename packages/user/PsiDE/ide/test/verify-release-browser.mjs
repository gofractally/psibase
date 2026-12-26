// Verify the same release in the editor and clpsi. Requires Playwright Core.
// node test/verify-release-browser.mjs RELEASE.zip CLPSI_REPORT.json [PsiDE.html]
import assert from "node:assert/strict";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { serve } from "../host.mjs";

const [zip, receipt, standalone] = process.argv.slice(2);
assert(zip && receipt, "Pass a release ZIP and clpsi verification report");
const read = async (path) => JSON.parse(await readFile(path, "utf8"));
const cli = await read(receipt);
assert.equal(cli.status, "verified", cli.summary);
const { chromium } = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const dir = await mkdtemp(join(tmpdir(), "pside-browser-"));
const server = standalone ? null : await serve({ port: 0 });
let browser;
try {
  browser = await chromium.launch({ executablePath: process.env.CHROME });
  const page = await browser.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  if (standalone) await page.context().setOffline(true);
  await page.goto(
    standalone
      ? pathToFileURL(resolve(standalone)).href
      : "http://127.0.0.1:" + server.address().port + "/",
    { timeout: 120000 },
  );
  await page.waitForSelector("#state.ok", { timeout: 90000 });
  await page.click("#verify");
  await page.selectOption("#verify-mode", "zip");
  await page.setInputFiles("#verify-input", resolve(zip));
  await page.click("#verify-run");
  console.log("Rebuilding", cli.account, "in Chromium");
  await page.waitForSelector("#verify-download", { timeout: 1200000 });
  const [file] = await Promise.all([
    page.waitForEvent("download"),
    page.click("#verify-download"),
  ]);
  const target = join(dir, "receipt.json");
  await file.saveAs(target);
  const report = await read(target);
  assert.deepEqual(errors, []);
  assert.equal(report.status, "verified", report.summary);
  for (const key of ["account", "sdk", "source", "release", "files", "counts", "locked"])
    assert.deepEqual(report[key], cli[key], key);
  console.log(report.account, report.release, report.summary);
} finally {
  await browser?.close();
  server?.close();
  await rm(dir, { recursive: true, force: true });
}
