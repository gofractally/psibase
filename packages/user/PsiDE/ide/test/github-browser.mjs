// Direct GitHub integration, including the actual fetch and push transports.
// Intercept every non-local request. No GitHub account, token or write needed.
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { createHash } from "node:crypto";
import assert from "node:assert/strict";
import { serve } from "../host.mjs";
const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const service = await serve({ port: 0 });
const origin = "http://127.0.0.1:" + service.address().port;
const fake = "github_pat_not_a_real_token";
const prefix = "https://api.github.com/repos/sample/daybloom";
const oid = (n) => String(n).repeat(40);
const sha = (data) =>
  createHash("sha1")
    .update("blob " + data.length + "\0")
    .update(data)
    .digest("hex");
function github() {
  let head = oid(1),
    tree = oid(2),
    parent,
    nextTree,
    next;
  const blobs = new Map(),
    trees = new Map([[tree, new Map()]]);
  const store = (bytes) => {
    blobs.set(sha(bytes), bytes);
    return sha(bytes);
  };
  for (const [path, value] of [
    ["pside.json", '{"name":"Daybloom","entry":"main.tsx"}'],
    ["main.tsx", "export default 1"],
    [".gitignore", "test"],
  ]) {
    const data = Buffer.from(value);
    trees.get(tree).set(path, {
      path,
      type: "blob",
      mode: "100644",
      sha: store(data),
      size: data.length,
    });
  }
  const writes = [];
  const ref = () => ({
    ref: "refs/heads/main",
    object: { type: "commit", sha: head },
  });
  function respond(req) {
    const method = req.method(),
      url = req.url(),
      endpoint = url.slice(prefix.length);
    const key = method + " " + endpoint;
    assert.ok(url.startsWith(prefix));
    assert.ok(!url.includes(fake) && !req.postData()?.includes(fake));
    if (key === "GET ") return { default_branch: "main" };
    if (key === "GET /git/ref/heads/main") return ref();
    if (key === "GET /git/commits/" + head)
      return {
        sha: head,
        parents: parent ? [{ sha: parent }] : [],
        tree: { sha: tree },
      };
    if (key.startsWith("GET /compare/")) {
      if (head === oid(8)) return { status: "diverged" };
      assert.equal(
        key,
        "GET /compare/" + oid(7) + "..." + oid(9) + "?per_page=1",
      );
      return {
        status: "ahead",
        ahead_by: 2,
        behind_by: 0,
        base_commit: { sha: oid(7) },
        merge_base_commit: { sha: oid(7) },
      };
    }
    if (key.startsWith("GET /git/trees/")) {
      const id = endpoint.split("/").pop().split("?")[0];
      return { sha: id, truncated: false, tree: [...trees.get(id).values()] };
    }
    if (key.startsWith("GET /git/blobs/")) {
      const id = endpoint.split("/").pop(),
        data = blobs.get(id);
      return {
        sha: id,
        size: data.length,
        encoding: "base64",
        content: data.toString("base64"),
      };
    }
    assert.equal(req.headers().authorization, "Bearer " + fake);
    writes.push(key);
    const body = req.postDataJSON();
    if (key === "POST /git/blobs")
      return { sha: store(Buffer.from(body.content, "base64")) };
    if (key === "POST /git/trees") {
      assert.equal(body.base_tree, tree);
      nextTree = tree === oid(2) ? oid(3) : oid(4);
      const candidate = new Map(trees.get(tree));
      for (const row of body.tree) {
        if (!row.sha) candidate.delete(row.path);
        else
          candidate.set(row.path, { ...row, size: blobs.get(row.sha).length });
      }
      assert.ok(candidate.has(".gitignore"));
      trees.set(nextTree, candidate);
      return { sha: nextTree, truncated: false };
    }
    if (key === "POST /git/commits") {
      assert.deepEqual(body.parents, [head]);
      assert.equal(body.tree, nextTree);
      next = head === oid(1) ? oid(5) : oid(6);
      return { sha: next, parents: [{ sha: head }], tree: { sha: nextTree } };
    }
    if (key === "PATCH /git/refs/heads/main") {
      assert.deepEqual(body, { sha: next, force: false });
      head = next;
      tree = nextTree;
      return ref();
    }
    assert.fail(key);
  }
  return {
    writes,
    respond,
    advance() {
      head = oid(8);
    },
    update(value) {
      parent = value === 3 ? head : oid(0);
      head = value === 3 ? oid(7) : oid(9);
      const copy = new Map(trees.get(tree));
      const data = Buffer.from("export default " + value);
      copy.set("main.tsx", {
        ...copy.get("main.tsx"),
        sha: store(data),
        size: data.length,
      });
      tree = value === 3 ? oid("a") : oid("b");
      trees.set(tree, copy);
    },
  };
}
async function exercise(engine) {
  const b = await pw[engine].launch({
    executablePath:
      engine === "webkit" ? process.env.WEBKIT : process.env.CHROME,
  });
  const p = await b.newPage({
    viewport: { width: 1310, height: 920 },
    serviceWorkers: "block",
  });
  const server = github(),
    errors = [];
  p.setDefaultTimeout(8000);
  p.on("pageerror", (err) => errors.push(err.message));
  await p.route("**/*", async (route) => {
    const req = route.request();
    if (req.url().startsWith(origin + "/")) return route.continue();
    if (!req.url().startsWith(prefix)) return route.abort();
    try {
      const headers = {
        "Access-Control-Allow-Origin": origin,
        "Access-Control-Allow-Headers":
          "authorization, content-type, x-github-api-version, accept",
        "Access-Control-Allow-Methods": "GET,POST,PATCH,OPTIONS",
      };
      if (req.method() === "OPTIONS")
        return route.fulfill({ status: 204, headers });
      return await route.fulfill({ json: server.respond(req), headers });
    } catch (e) {
      errors.push(e.message);
      await route.abort();
    }
  });
  const click = (id) => p.click("#" + id),
    fill = (id, v) => p.fill("#" + id, v);
  const open = async () => {
    await click("git");
    await click("git-remote");
    await p.locator("#gh-controls:not([disabled])").waitFor();
  };
  const close = () => p.click("#repository .dismiss");
  const fetchBranch = async () => {
    await click("gh-fetch");
    await p.waitForSelector("#gh-review");
  };
  const commit = async () => {
    await click("git");
    await fill("message", "My changes");
    await click("commit-btn");
    await p.locator("#git-status").filter({ hasText: "Committed" }).waitFor();
    await click("git-remote");
  };
  const agree = () => p.once("dialog", async (d) => d.accept());
  try {
    await p.goto(origin);
    await p.waitForSelector("#state.ok", { state: "attached" });
    const original = await p.inputValue("#project");
    await open();
    await fill("gh-repo", "https://github.com/sample/daybloom.git");
    const link = new URL(await p.getAttribute("#gh-new-token", "href"));
    assert.equal(link.origin, "https://github.com");
    assert.equal(link.searchParams.get("target_name"), "sample");
    assert.equal(link.searchParams.get("contents"), "write");
    assert.equal(await p.textContent("#gh-target"), "sample/daybloom");
    await fetchBranch();
    assert.equal(await p.inputValue("#gh-branch"), "main");
    assert.ok(await p.isHidden("#gh-link"));
    assert.equal(server.writes.length, 0);
    await click("gh-open");
    await p.waitForSelector("#repository", { state: "hidden" });
    assert.notEqual(await p.inputValue("#project"), original);
    await fill("source", "export default 2");
    await open();
    await fetchBranch();
    assert.ok(await p.isHidden("#gh-push"));
    assert.match(await p.textContent("#gh-guide"), /Commit the current/);
    await close();
    await commit();
    await fetchBranch();
    assert.match(await p.textContent("#gh-summary"), /1 replaced/);
    await fill("gh-token", fake);
    await click("gh-push");
    await click("gh-cancel");
    await p.waitForSelector("#gh-controls:not([disabled])");
    assert.equal(server.writes.length, 0);
    await click("gh-push");
    await click("gh-confirm");
    await p
      .locator("#gh-status")
      .filter({ hasText: "Pushed one commit" })
      .waitFor();
    assert.equal(server.writes.filter((x) => x.startsWith("PATCH")).length, 1);
    await close();
    await p.reload();
    await p.waitForFunction(
      () => document.getElementById("source").value === "export default 2",
    );
    await open();
    assert.equal(await p.inputValue("#gh-token"), "");
    assert.equal(await p.inputValue("#gh-repo"), "sample/daybloom");
    assert.match(await p.textContent("#gh-status"), /5555555/);
    const stored = await p.evaluate(
      () =>
        new Promise((yes, no) => {
          const db = indexedDB.open("pside-sources");
          db.onsuccess = () => {
            const request = db.result
              .transaction("projects")
              .objectStore("projects")
              .getAll();
            request.onsuccess = () =>
              yes(
                JSON.stringify(request.result, (_, v) =>
                  v instanceof Map ? [...v] : v,
                ),
              );
            request.onerror = no;
          };
        }),
    );
    assert.ok(!stored.includes(fake));
    const editOtherTab = (v) =>
      p.evaluate(
        (text) =>
          new Promise((resolve, reject) => {
            const db = indexedDB.open("pside-sources");
            db.onsuccess = () => {
              const tx = db.result.transaction("projects", "readwrite"),
                s = tx.objectStore("projects");
              const key = document.getElementById("project").value,
                r = s.get(key);
              r.onsuccess = () =>
                s.put(
                  r.result.set("main.tsx", new TextEncoder().encode(text)),
                  key,
                );
              tx.oncomplete = () => resolve();
              tx.onabort = reject;
            };
          }),
        v,
      );
    const importedId = await p.inputValue("#project");
    for (const value of [3, 4]) {
      server.update(value);
      await fetchBranch();
      assert.match(await p.textContent("#gh-summary"), /Changes from GitHub/);
      if (value === 3) {
        await click("gh-update");
        await click("gh-cancel");
        assert.equal(await p.inputValue("#source"), "export default 2");
        await click("gh-update");
        await editOtherTab("A working edit in a second tab");
        await click("gh-confirm");
        await p
          .locator("#gh-status")
          .filter({ hasText: /working files changed/ })
          .waitFor();
        assert.equal(await p.inputValue("#source"), "export default 2");
        await editOtherTab("export default 2");
      }
      await click("gh-update");
      await click("gh-confirm");
      await p.waitForSelector("#repository", { state: "hidden" });
      assert.equal(await p.inputValue("#project"), importedId);
      assert.equal(await p.inputValue("#source"), "export default " + value);
      await p.reload();
      await p.waitForFunction(
        (v) =>
          document.getElementById("source").value === "export default " + v,
        value,
      );
      await open();
      assert.equal(await p.locator("#commits .commit-row").count(), value);
    }
    await close();
    agree();
    await click("remove");
    await commit();
    await fetchBranch();
    assert.match(await p.textContent("#gh-files"), /Removemain.tsx/);
    await fill("gh-token", fake);
    const before = server.writes.length;
    await click("gh-push");
    await p
      .locator("#gh-status")
      .filter({ hasText: /confirm deletion/ })
      .waitFor();
    assert.equal(server.writes.length, before);
    await p.check("#gh-delete");
    await click("gh-push");
    await click("gh-confirm");
    await p
      .locator("#gh-status")
      .filter({ hasText: "Pushed one commit" })
      .waitFor();
    server.advance();
    await fetchBranch();
    assert.ok(await p.isHidden("#gh-push"));
    assert.ok(await p.isHidden("#gh-update"));
    assert.match(await p.textContent("#gh-guide"), /branch changed/);
    await click("gh-unlink");
    await click("gh-confirm");
    await p.locator("#gh-status").filter({ hasText: "Unlinked" }).waitFor();
    assert.equal(await p.inputValue("#gh-token"), "");
    await fill("gh-repo", "sample/daybloom");
    await fetchBranch();
    await click("gh-link");
    await click("gh-confirm");
    await p
      .locator("#gh-status")
      .filter({ hasText: "Linked in this browser" })
      .waitFor();
    assert.equal(server.writes.filter((x) => x.startsWith("PATCH")).length, 2);
    await p.setViewportSize({ width: 375, height: 667 });
    assert.ok(
      await p.evaluate(
        () => document.getElementById("repository").scrollWidth <= innerWidth,
      ),
    );
    assert.deepEqual(errors, []);
    console.log(
      engine,
      "GitHub browser checks passed with two simulated pushes.",
    );
  } catch (e) {
    console.log(
      errors,
      (await p.locator("#repository").innerText()).slice(-680),
    );
    throw e;
  } finally {
    await b.close();
  }
}
try {
  for (const engine of ["chromium", "webkit"]) await exercise(engine);
} finally {
  service.close();
}
