// Exercise the actual editor, IndexedDB, modal dialogs and downloaded bundle.
import { createRequire } from "node:module";
import { execFileSync } from "node:child_process";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import assert from "node:assert/strict";
import { serve } from "../host.mjs";

const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const service = await serve({ port: 0 });
const origin = "http://127.0.0.1:" + service.address().port;
async function exercise(engine) {
  const browser = await pw[engine].launch({
    executablePath:
      engine === "webkit" ? process.env.WEBKIT : process.env.CHROME,
  });
  const context = await browser.newContext({
    viewport: { width: 1310, height: 920 },
  });
  const p = await context.newPage();
  const tmp = await mkdtemp(join(tmpdir(), "pside-local-"));
  const errors = [];
  p.on("pageerror", (e) => errors.push(e.message));
  const loc = (id) => p.locator("#" + id);
  const click = (id) => loc(id).click();
  const snap = async (label) => {
    if (process.env.PSIDE_SCREENSHOTS)
      await p.screenshot({
        path: join(
          process.env.PSIDE_SCREENSHOTS,
          engine + "-" + label + ".png",
        ),
      });
  };
  const idle = () => p.waitForSelector("#git-here:not([inert])");
  const ref = async (name) => {
    await idle();
    assert.equal(await loc("git-ref").inputValue(), name);
  };
  const edit = async (text) => {
    if (await loc("repository").isVisible())
      await p.locator("#repository .dismiss").first().click();
    await loc("source").fill(text);
    await click("git");
  };
  const head = () => p.locator(".commit-row").first().getAttribute("data-oid");
  const commit = async (message) => {
    await loc("message").fill(message);
    await click("commit-btn");
    await p.waitForFunction(
      () => !document.getElementById("commit-btn").disabled,
    );
    assert.match(await loc("git-status").innerText(), /^Committed/);
    return head();
  };
  const create = async (name, id) => {
    if (id)
      await p
        .locator('.commit-row[data-oid="' + id + '"] button')
        .filter({ hasText: "Branch" })
        .click();
    else await click("git-new");
    if (id) assert.equal(await loc("git-start").inputValue(), id);
    await loc("git-name").fill(name);
    await click("git-op-ok");
    await ref(name);
  };
  const change = async (name) => {
    await loc("git-ref").selectOption(name);
    await ref(name);
  };
  const compare = async (name) => {
    const choice = await p
      .locator("#git-base option")
      .evaluateAll(
        (list, name) => list.findIndex((o) => o.dataset.label === name),
        name,
      );
    assert(choice >= 0);
    await loc("git-base").selectOption({ index: choice });
  };
  p.setDefaultTimeout(8200);
  try {
    await p.goto(origin);
    await p.waitForSelector("#state.ok", { state: "attached", timeout: 30000 });
    const text = "const seats = 12;\nconst price = 5;\nconst day = 1;\n";
    await edit(text);
    const root = await commit("Set up seating for the opening event");
    const main = text.replace("12", "25");
    await edit(main);
    const second = await commit("Increase capacity for Saturday");
    await create("feature/pricing", root);
    assert.equal(await loc("source").inputValue(), text);
    const feature = text.replace("5;", "7;");
    await edit(feature);
    await loc("git-ref").selectOption("main");
    await ref("feature/pricing");
    assert.match(await loc("git-status").innerText(), /Commit your changes/);
    assert.equal(await loc("source").inputValue(), feature);
    await click("git-changes");
    await loc("git-patch").waitFor();
    assert.match(await loc("git-patch").textContent(), /\+const price = 7;/);
    await p.locator("#git-diff .dismiss").click();
    const original = await commit("Adjust early bird pricing");
    await create("merge-example");
    await compare("main");
    await click("git-rebase");
    await loc("git-operation").waitFor();
    await click("git-op-ok");
    await ref("merge-example");
    assert.match(await loc("git-status").innerText(), /Rebased 1 commit/);
    assert.equal(await loc("source").inputValue(), feature.replace("12", "25"));
    const backup = "pside-backup-" + original.slice(0, 12);
    await change(backup);
    assert.equal(await head(), original);
    await change("main");
    await compare("feature/pricing");
    await click("git-merge");
    await loc("git-operation").waitFor();
    await click("git-op-ok");
    await ref("main");
    assert.match(await loc("git-status").innerText(), /Merged/);
    const merged = await head();
    assert.equal(await loc("source").inputValue(), feature.replace("12", "25"));
    await create("feature/capacity", second);
    await edit(main.replace("5;\nconst day", "6;\nconst day"));
    await commit("Introduce group pricing");
    await change("main");
    await compare("feature/capacity");
    await snap("branches");
    await click("git-compare");
    await loc("git-patch").waitFor();
    assert.match(await loc("git-patch").textContent(), /\+const price = 6;/);
    await snap("diff");
    await p.locator("#git-diff .dismiss").click();
    await p
      .locator(".commit-row")
      .first()
      .getByText("Diff", { exact: true })
      .click();
    await loc("git-patch").waitFor();
    assert.match(await loc("git-patch").textContent(), /\+const price = 7;/);
    await p.locator("#git-diff .dismiss").click();
    await click("git-merge");
    await loc("git-conflicts").waitFor();
    await click("git-op-cancel");
    await ref("main");
    assert.equal(await head(), merged);
    await click("git-merge");
    await loc("git-conflicts").waitFor();
    await p.locator('#git-conflicts input[value="edit"]').check();
    const edited = main.replace("5;\nconst day", "8;\nconst day");
    await p.locator("#git-conflicts textarea").fill(edited);
    await snap("resolution");
    await click("git-op-ok");
    await loc("git-conflicts").waitFor({ state: "hidden" });
    await click("git-op-ok");
    await ref("main");
    assert.equal(await loc("source").inputValue(), edited);
    const final = await head();
    assert.notEqual(final, merged);
    await p.reload();
    await loc("source").waitFor();
    await click("git");
    await ref("main");
    assert.equal(await head(), final);
    assert.equal(await loc("source").inputValue(), edited);
    const pending = p.waitForEvent("download");
    await click("bundle");
    const bundle = join(tmp, "all.bundle");
    await (await pending).saveAs(bundle);
    const git = (...args) =>
      execFileSync("git", args, { cwd: tmp, encoding: "utf8" }).trim();
    git("clone", "--quiet", "--mirror", bundle, "refs.git");
    const read = (...args) => git("--git-dir=refs.git", ...args);
    read("fsck", "--strict", "--full");
    assert.equal(read("rev-parse", "main"), final);
    assert.equal(read("rev-parse", backup), original);
    assert.equal(
      read("show", "-s", "--format=%P", merged),
      second + " " + original,
    );
    assert.equal(read("show", "-s", "--format=%P", "merge-example"), second);
    await p.setViewportSize({ width: 375, height: 667 });
    await snap("small");
    assert(
      await loc("repository").evaluate(
        (n) => n.scrollWidth <= n.clientWidth + 1,
      ),
    );
    // An open Git dialog in tab A must never restore or commit over a
    // concurrently saved, uncommitted edit on the same branch in tab B.
    const secondTab = await p.context().newPage();
    secondTab.setDefaultTimeout(10000);
    await secondTab.goto(origin);
    await secondTab.waitForFunction(
      (value) => document.getElementById("source").value === value,
      edited,
    );
    await secondTab.locator("#source").fill(edited + "// other tab");
    await secondTab.waitForFunction(
      () => document.getElementById("saved").textContent === "Saved locally",
    );
    await p
      .locator(".commit-row")
      .last()
      .getByText("Restore", { exact: true })
      .click();
    await click("git-op-ok");
    await loc("git-status")
      .filter({ hasText: /working files changed/ })
      .waitFor();
    assert.equal(await head(), final);
    await p.setViewportSize({ width: 1310, height: 920 });
    await p.reload();
    await p.waitForFunction(
      () => document.getElementById("source").value.length > 0,
    );
    assert.equal(await loc("source").inputValue(), edited + "// other tab");
    await secondTab.close();
    assert.deepEqual(errors, []);
    console.log(
      engine,
      "branch, checkout, edit guard, rebase backup, merge, conflict, restart and native bundle passed",
    );
  } catch (e) {
    console.error(
      engine,
      errors,
      await loc("git-status").textContent(),
      await loc("git-op-error").textContent(),
    );
    await snap("error");
    throw e;
  } finally {
    await browser.close();
    await rm(tmp, { force: true, recursive: true });
  }
}
try {
  for (const engine of ["chromium", "webkit"]) await exercise(engine);
} finally {
  service.close();
}
