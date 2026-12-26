// Full-history workflow in the real browser UI, from a new workspace through
// two reviewed pushes. No GitHub access. All Git data is an in-memory fixture.
import { createRequire } from "node:module";
import { resolve } from "node:path";
import assert from "node:assert/strict";
import { serve } from "../host.mjs";
import { commit, commitRefs, entries } from "../git.mjs";
import { mockGitHub, repo } from "./github-full-fixture.mjs";

const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const service = await serve({ port: 0 });
const origin = "http://127.0.0.1:" + service.address().port;
const token = "github_pat_fixture_dummy_nonsecret";
const encode = (s) => new TextEncoder().encode(s);
const decode = (b) => new TextDecoder().decode(b);
const feature = "feature/entrance",
  release = "release/notes";
async function fixture() {
  const author = "Test Dev <dev@example.test>";
  const files = (title, notes = "Tickets") =>
    new Map([
      [
        "pside.json",
        encode(JSON.stringify({ name: "Tickets", entry: "app.ts" })),
      ],
      ["app.ts", encode('export const title = "' + title + '";\n')],
      ["README.md", encode(notes + "\n")],
      ["scripts/build.sh", encode("echo Building\n")],
    ]);
  const start = await commit(
    files("Start").set(".github/workflows/build.yml", encode("# Preserved\n")),
    null,
    "Start Tickets",
    author,
    100,
    { full: true, modes: new Map([["scripts/build.sh", "100755"]]) },
  );
  const left = await commit(files("Left"), start, "Sketch entry", author, 101);
  const right = await commit(files("Right"), left, "Sketch pass", author, 102, {
    parents: [start.head],
  });
  const main = await commit(
    files("Tickets"),
    right,
    "Merge pass and entry",
    author,
    103,
    { parents: [left.head, right.head] },
  );
  const notes = await commit(
    files("Tickets", "Published notes"),
    main,
    "Release notes",
    author,
    104,
  );
  const api = mockGitHub(notes);
  api.refs.set("main", main.head);
  api.refs.set(release, notes.head);
  return { api, main, notes, left, right };
}

async function exercise(engine) {
  const browser = await pw[engine].launch({
    executablePath:
      engine === "webkit" ? process.env.WEBKIT : process.env.CHROME,
  });
  const context = await browser.newContext({
    viewport: { width: 1310, height: 920 },
    serviceWorkers: "block",
  });
  const { api, main, notes, left, right } = await fixture();
  const errors = [];
  const headers = {
    "Access-Control-Allow-Origin": origin,
    "Access-Control-Allow-Methods": "GET, POST, PATCH, OPTIONS",
    "Access-Control-Allow-Headers":
      "Accept, Content-Type, Authorization, X-GitHub-Api-Version",
    "Cache-Control": "no-store",
  };
  await context.route("**/*", async (route) => {
    const req = route.request(),
      url = new URL(req.url());
    if (url.origin === origin) return route.continue();
    if (url.origin !== "https://api.github.com") return route.abort();
    try {
      const method = req.method();
      if (method === "OPTIONS") return route.fulfill({ status: 204, headers });
      if (method !== "GET")
        assert.equal(req.headers().authorization, "Bearer " + token);
      const response = await api.fetch(req.url(), {
        method,
        body: req.postData(),
      });
      return route.fulfill({
        headers,
        status: response.status,
        json: await response.json(),
      });
    } catch (e) {
      errors.push(e.message);
      return route.abort();
    }
  });
  const p = await context.newPage();
  p.setDefaultTimeout(8000);
  p.on("pageerror", (e) => errors.push(e.message));
  const at = (id) => p.locator("#" + id);
  const click = (id) => at(id).click();
  const fill = (id, text) => at(id).fill(text);
  const value = (id) => at(id).inputValue();
  const text = (id) => at(id).textContent();
  const idle = () =>
    p.locator("#gh-controls:not([disabled])").waitFor({ state: "attached" });
  const remote = async () => {
    await click("git-remote");
    await idle();
    assert.equal(await value("gh-repo"), repo);
  };
  const local = async () => {
    await idle();
    assert(await at("git-here").isVisible(), await text("gh-status"));
    assert.equal(await value("gh-token"), "");
  };
  const close = async () => {
    await p.click("#repository .dismiss");
    await at("repository").waitFor({ state: "hidden" });
  };
  const commits = () =>
    p
      .locator("#commits [data-oid]")
      .evaluateAll((items) => items.map((x) => x.dataset.oid));
  // Read the actual browser database independently of the visible controls.
  const state = () =>
    p.evaluate(async () => {
      const key = document.getElementById("project").value;
      const read = (req) =>
        new Promise((resolve, reject) => {
          req.onsuccess = () => resolve(req.result);
          req.onerror = () => reject(req.error);
        });
      const db = await read(indexedDB.open("pside-sources"));
      const table = db.transaction("projects").objectStore("projects");
      const [repo, files] = await Promise.all([
        read(table.get("git/" + key)),
        read(table.get(key)),
      ]);
      db.close();
      return {
        head: repo.head,
        branch: repo.branch,
        branches: Object.fromEntries(repo.branches),
        tracking: [...repo.tracking.values()],
        parents: repo.commits.get(repo.head).parents,
        count: repo.commits.size,
        notes: new TextDecoder().decode(files.get("README.md")),
        paths: [...files.keys()],
      };
    });
  async function edit(message) {
    await close();
    await fill("source", (await value("source")) + "// " + message + "\n");
    await click("git");
    await fill("message", message);
    await click("commit-btn");
    await p.locator("#commit-btn:not([disabled])").waitFor();
    assert.match(await text("git-status"), /^Committed/);
    return (await state()).head;
  }
  async function requestPush() {
    await remote();
    assert.equal(await value("gh-publish-name"), feature);
    await fill("gh-token", token);
    await click("gh-full-push");
    await at("gh-approval").waitFor();
    assert((await text("gh-detail")).includes(feature));
  }
  try {
    await p.goto(origin);
    await p.waitForSelector("#state.ok", { state: "attached" });
    const original = await value("project");
    await click("github-view");
    await idle();
    await fill("gh-repo", repo);
    await click("gh-full-open");
    await local();
    assert.notEqual(await value("project"), original);
    assert.equal(await value("git-ref"), "main");
    const imported = await state();
    assert.equal(imported.count, 4);
    assert.equal(imported.head, main.head);
    assert.deepEqual(imported.parents, [left.head, right.head]);
    assert(!imported.paths.includes(".github/workflows/build.yml"));
    assert.deepEqual(new Set(await commits()), new Set(main.commits.keys()));
    await remote();
    await click("gh-browse");
    await idle();
    await p.locator('#gh-rows [data-sha="' + main.head + '"]').click();
    await click("gh-new-branch");
    await fill("git-name", feature);
    await click("git-op-ok");
    await at("git-operation").waitFor({ state: "hidden" });
    await local();
    assert.equal(await value("git-ref"), feature);
    assert.equal((await state()).branches.main, main.head);
    const edit1 = await edit("Add scanner");
    const edit2 = await edit("Show result");
    await remote();
    await fill("gh-branch", release);
    await click("gh-full-fetch");
    await local();
    const fetched = await state();
    assert.equal(fetched.head, edit2);
    assert.equal(fetched.notes, "Tickets\n");
    assert.equal(
      fetched.tracking.find((r) => r.branch === release)?.head,
      notes.head,
    );
    assert.equal(await value("git-base"), notes.head);
    assert.match(await text("git-distance"), /2 ahead.*1 behind/);
    await click("git-merge");
    await at("git-operation").waitFor();
    assert(!(await at("git-conflicts").isVisible()));
    await click("git-op-ok");
    await p.locator("#git-here:not([inert])").waitFor();
    const merged = await state();
    assert.deepEqual(merged.parents, [edit2, notes.head]);
    assert.equal(merged.count, 8);
    assert.equal(merged.notes, "Published notes\n");
    assert(!api.refs.has(feature));
    await requestPush();
    assert.match(await text("gh-question"), /new branch/i);
    assert.match(await text("gh-detail"), /8 commits/);
    await click("gh-cancel");
    await idle();
    assert(api.calls.every((c) => c.method === "GET"));
    await click("gh-full-push");
    await click("gh-confirm");
    await local();
    assert.equal(api.refs.get(feature), merged.head);
    assert.equal(api.refs.get("main"), main.head);
    assert.equal(api.refs.get(release), notes.head);
    const sent = api.calls
      .filter((c) => c.path === "/git/commits")
      .map((c) => c.body);
    assert.deepEqual(
      sent.map((c) => c.parents),
      [[main.head], [edit1], [edit2, notes.head]],
    );
    assert.equal(api.calls.at(-1).method, "POST");
    assert.deepEqual(api.calls.at(-1).body, {
      ref: "refs/heads/" + feature,
      sha: merged.head,
    });
    assert.equal(
      (await state()).tracking.find((r) => r.branch === feature)?.head,
      merged.head,
    );
    const tip = await edit("Retain scanned passes");
    await requestPush();
    assert.match(await text("gh-detail"), /1 commit .*Fast-forward/);
    await click("gh-confirm");
    await local();
    assert.deepEqual(api.calls.at(-1).body, { sha: tip, force: false });
    assert.equal(api.calls.at(-1).method, "PATCH");
    assert.equal(api.refs.get(feature), tip);
    const root = commitRefs(api.objects.get(tip).bytes).tree;
    const entry = (id, name) =>
      [...entries(api.objects.get(id).bytes)].find((e) => e.name === name);
    const scripts = entry(root, "scripts").oid,
      hidden = entry(root, ".github").oid;
    assert.equal(entry(scripts, "build.sh").mode, "100755");
    const workflows = entry(hidden, "workflows").oid;
    assert.equal(
      decode(api.objects.get(entry(workflows, "build.yml").oid).bytes),
      "# Preserved\n",
    );
    await close();
    await p.reload();
    await p.waitForFunction(
      (name) => document.getElementById("source").value.includes(name),
      "Retain scanned passes",
    );
    await click("git");
    assert.equal(await value("git-ref"), feature);
    assert.equal((await state()).head, tip);
    assert.equal((await commits()).length, 9);
    assert.deepEqual(errors, []);
    console.log(
      engine,
      "full GitHub history opened, branched, fetched, merged, published, fast-forwarded and reloaded.",
    );
  } catch (e) {
    console.error(
      engine,
      errors,
      await text("git-status"),
      await text("gh-status"),
      await text("git-op-error"),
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
