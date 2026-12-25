// Exercise PsiDE's actual history graph, revision checkout and link storage.
// The test has no GitHub credentials. Intercept every request outside the IDE.
import { createRequire } from "node:module";
import { resolve } from "node:path";
import assert from "node:assert/strict";
import { serve } from "../host.mjs";
import { historyFixture } from "./github-history-fixture.mjs";

const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const service = await serve({ port: 0 });
const origin = "http://127.0.0.1:" + service.address().port;
const desktop = { width: 1310, height: 920 },
  narrow = { width: 375, height: 667 };
const feature = "feature/usher",
  other = "fix/qr-clock";
const subject = (row) => row.commit.message.split("\n")[0];

async function exercise(engine) {
  const browser = await pw[engine].launch({
    executablePath:
      engine === "webkit" ? process.env.WEBKIT : process.env.CHROME,
  });
  const p = await browser.newPage({
    viewport: desktop,
    serviceWorkers: "block",
  });
  const fixture = historyFixture(),
    errors = [],
    writes = [];
  const { repo, main, merge, old, hostile, history, heads, calls } = fixture;
  let failOlder = false;
  p.setDefaultTimeout(8000);
  p.on("pageerror", (error) => errors.push(error.message));
  await p.route("**/*", async (route) => {
    const request = route.request(),
      url = new URL(request.url());
    if (url.origin === origin) return route.continue();
    if (url.origin !== "https://api.github.com") return route.abort();
    if (!["GET", "OPTIONS"].includes(request.method()))
      writes.push(request.method());
    // Fail the second branch *after* the first branch's page succeeds.
    if (
      failOlder &&
      request.method() === "GET" &&
      url.searchParams.get("sha") === heads[other] &&
      url.searchParams.get("page") === "2"
    ) {
      failOlder = false;
      return route.fulfill({
        status: 503,
        headers: { "Access-Control-Allow-Origin": origin },
        json: { message: "Unavailable" },
      });
    }
    try {
      await fixture.handle(route);
    } catch (e) {
      errors.push(e.message);
      await route.abort();
    }
  });
  const loc = (id) => p.locator("#" + id);
  const value = (id) => loc(id).inputValue();
  const text = (id) => loc(id).textContent();
  const click = (id) => loc(id).click();
  const idle = () => p.locator("#gh-controls:not([disabled])").waitFor();
  const run = async (id) => {
    await click(id);
    await idle();
  };
  const branch = (name) =>
    p.locator('#gh-branches [data-branch="' + name + '"]');
  async function choose(name) {
    await branch(name).click();
    await idle();
    assert.equal(await text("gh-active"), name);
    assert.equal(await branch(name).getAttribute("aria-pressed"), "true");
  }
  const rows = p.locator("#gh-rows .gh-revision");
  const hashes = () =>
    rows.evaluateAll((elements) => elements.map((e) => e.dataset.sha));
  const show = async (row) => {
    await p.locator('#gh-rows [data-sha="' + row.sha + '"]').click();
    assert.equal(await text("gh-subject"), subject(row));
    assert.equal(await loc("gh-copy").getAttribute("title"), row.sha);
    assert.equal(
      await loc("gh-on-github").getAttribute("href"),
      "https://github.com/" + repo + "/commit/" + row.sha,
    );
    assert.ok((await text("gh-by")).includes(row.commit.author.name));
  };
  const compare = async (name) => {
    await loc("gh-compare").selectOption(name);
    await idle();
    assert.equal(await value("gh-compare"), name);
  };
  async function verifyGraph(commits) {
    const actual = await hashes();
    const expected = new Set(commits.map((c) => c.sha));
    assert.equal(actual.length, expected.size, "each commit appears once");
    assert.deepEqual(new Set(actual), expected);
    const positions = new Map(actual.map((sha, i) => [sha, i]));
    for (const row of commits)
      for (const parent of row.parents)
        if (positions.has(parent.sha))
          assert(
            positions.get(row.sha) < positions.get(parent.sha),
            "child before parent",
          );
    const lanes = await p
      .locator("#gh-rows svg.gh-graph circle")
      .evaluateAll(
        (nodes) => new Set(nodes.map((n) => n.getAttribute("cx"))).size,
      );
    assert(lanes >= 2, "merge draws two lanes");
    assert.equal(await p.locator("#gh-rows [aria-pressed=true]").count(), 1);
  }
  async function checkWidth() {
    const overflow = await p.evaluate(() =>
      ["repository", "gh-history", "gh-timeline"].filter((id) => {
        const e = document.getElementById(id);
        return (
          e.scrollWidth > e.clientWidth + 1 ||
          e.getBoundingClientRect().right > innerWidth + 1
        );
      }),
    );
    assert.deepEqual(overflow, [], "revision view fits the viewport");
  }
  // Inspect the persisted baseline and source independently of the form.
  const stored = (key, file) =>
    p.evaluate(
      ({ key, file }) =>
        new Promise((resolve, reject) => {
          const open = indexedDB.open("pside-sources");
          open.onerror = () => reject(open.error);
          open.onsuccess = () => {
            const db = open.result;
            const read = db
              .transaction("projects")
              .objectStore("projects")
              .get(key);
            read.onsuccess = () => {
              resolve(
                file
                  ? new TextDecoder().decode(read.result?.get(file))
                  : read.result,
              );
              db.close();
            };
            read.onerror = () => {
              reject(read.error);
              db.close();
            };
          };
        }),
      { key, file },
    );
  const switchProject = async (id, source) => {
    await loc("project").selectOption(id);
    await p.waitForFunction(
      (text) => document.getElementById("source").value === text,
      source,
    );
  };
  try {
    await p.goto(origin);
    await p.waitForSelector("#state.ok", { state: "attached" });
    const original = await value("project");
    const initial = (await value("source")) + "\n// Keep this local edit.\n";
    await loc("source").fill(initial);
    await run("github-view");
    await loc("gh-repo").fill(repo);
    await run("gh-browse");
    await loc("gh-history").waitFor();
    assert.equal(await text("gh-name"), repo);
    assert.equal(await text("gh-active"), "main");
    assert.equal(await text("gh-count"), "4");
    assert.match(await branch("main").innerText(), /Default.*Protected/);
    await verifyGraph(main.slice(0, 30));
    await checkWidth();
    await show(merge);
    assert.match(await text("gh-body"), /continuous admission scanner/);
    const parents = p.locator("#gh-parents button");
    assert.deepEqual(
      await parents.allTextContents(),
      merge.parents.map((x) => x.sha.slice(0, 8)),
    );
    await parents.nth(1).click();
    assert.equal(await text("gh-subject"), subject(history[feature][0]));
    await show(main[29]);
    assert(await parents.first().isDisabled(), "parent outside loaded page");
    await compare(other);
    const firstPages = [...main.slice(0, 30), ...history[other].slice(0, 30)];
    await verifyGraph(firstPages);
    await show(hostile);
    assert.equal(
      await p.locator("#history-fixture-message").count(),
      0,
      "markup stays literal",
    );
    // An interrupted two-branch fetch must retain both old pages and selection.
    failOlder = true;
    const before = await hashes();
    await run("gh-older");
    assert.equal(failOlder, false);
    assert.match(await text("gh-status"), /failed|503/i);
    assert.deepEqual(await hashes(), before);
    assert.equal(await text("gh-subject"), subject(hostile));
    await run("gh-older");
    await verifyGraph([...main, ...history[other]]);
    assert(await loc("gh-older").isHidden());
    await compare("");
    await verifyGraph(main);
    assert.deepEqual(
      await hashes(),
      main.map((c) => c.sha),
    );
    assert(!(await hashes()).includes(hostile.sha));
    await show(main.at(-1));
    assert.match(await text("gh-parents"), /Initial commit/);

    await p.setViewportSize(narrow);
    await checkWidth();
    await show(merge);
    await parents.first().click();
    assert.equal(await text("gh-subject"), subject(history["release/1.2"][0]));
    await loc("gh-search").fill("nothing");
    assert.equal(await p.locator(".gh-ref").count(), 0);
    await loc("gh-search").fill("USHER");
    assert.equal(await p.locator(".gh-ref").count(), 1);
    await choose(feature);
    await checkWidth();
    const beforeUse = calls.length;
    await run("gh-use");
    assert.equal(await value("gh-branch"), feature);
    assert.equal(calls.length, beforeUse, "Use for sync is a local prefill");
    assert.equal(await stored("github/" + original), undefined);
    assert(await loc("gh-unlink").isHidden());
    assert.equal(await value("source"), initial);

    await p.setViewportSize(desktop);
    await run("gh-fetch");
    await click("gh-open");
    await loc("repository").waitFor({ state: "hidden" });
    const linked = await value("project"),
      linkedSource = await value("source");
    assert.notEqual(linked, original);
    const baseline = await stored("github/" + linked);
    assert.equal(baseline.branch, feature);
    assert.equal(baseline.head, heads[feature]);
    const dirty = linkedSource + "\n// Uncommitted organizer change.\n";
    await loc("source").fill(dirty);
    await run("github-view");
    assert.equal(await text("gh-active"), feature);
    await choose("main");
    assert(
      await loc("gh-use").isHidden(),
      "other branch cannot change a pinned destination",
    );
    await run("gh-settings");
    assert.equal(await value("gh-branch"), feature);
    assert(await loc("gh-branch").evaluate((el) => el.readOnly));
    assert(await loc("gh-repo").evaluate((el) => el.readOnly));
    await run("gh-browse");
    await choose("main");
    await run("gh-older");
    await show(old);
    await click("gh-import");
    await loc("repository").waitFor({ state: "hidden" });
    const fork = await value("project");
    assert(![original, linked].includes(fork));
    assert.notEqual(await value("source"), linkedSource);
    assert((await stored(fork, "README.md")).includes(subject(old)));
    assert.equal(await stored(fork, "ui/main.tsx"), await value("source"));
    assert.equal(await stored("github/" + fork), undefined);
    assert.deepEqual(await stored("github/" + linked), baseline);
    await click("git");
    assert.ok((await text("commits")).includes(old.sha));
    await run("git-remote");
    assert.equal(await value("gh-repo"), "");
    assert.equal(await value("gh-branch"), "");
    await p.click("#repository .dismiss");
    await switchProject(linked, dirty);
    await p.setViewportSize(narrow);
    await run("github-view");
    assert.equal(await text("gh-active"), feature);
    await checkWidth();
    assert.match(await text("gh-foot"), /feature\/usher/);
    await p.click("#repository .dismiss");
    await switchProject(original, initial);
    assert.equal(await stored("github/" + original), undefined);
    assert.deepEqual(writes, []);
    assert.deepEqual(errors, []);
    console.log(
      engine,
      "GitHub history desktop and narrow browser checks passed.",
    );
  } catch (e) {
    console.error(
      engine,
      errors,
      (await loc("repository").innerText()).slice(-500),
    );
    throw e;
  } finally {
    await browser.close();
  }
}
try {
  for (const engine of ["chromium", "webkit"]) await exercise(engine);
} finally {
  service.close();
}
