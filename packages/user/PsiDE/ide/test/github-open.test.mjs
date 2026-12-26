// The picker may inspect Git metadata, but only opening downloads ancestors.
import test from "node:test";
import assert from "node:assert/strict";
import { commit, checkout, checkoutGit } from "../git.mjs";
import { githubDestination } from "../git-sync.mjs";
import { cloneApp, inspectBranch, scanApps } from "../github-open.mjs";
import { mockGitHub, repo } from "./github-full-fixture.mjs";

const utf8 = text => new TextEncoder().encode(text);
const author = "Bob <bob@example.test>";
const signal = new AbortController().signal;
async function fixture(change = () => {}) {
  const root = new Map([
    ["pside.json", utf8('{"entry":"ui/start.js"}')],
    ["release/psibase.json", utf8('{"account":"sample"}')],
    ["ui/start.js", utf8("play()")],
  ]);
  change(root);
  const first = await commit(new Map([["README.md", utf8("Start")]]), null, "Initial", author, 10);
  const last = await commit(new Map(root).set(".github/note", utf8("note")), first, "Add source", author, 20, { full: true });
  const api = mockGitHub(last);
  const vault = {
    async connection() {
      return { request: ({ path, ...opts }) => api.fetch("https://api.github.com/repos/" + repo + path, opts) };
    },
  };
  return { first, last, api, vault, root, tip: { name: "feature/one", head: last.head } };
}

test("one discovery checks at most four default branch trees and no blobs", async () => {
  const { api, vault } = await fixture();
  const rows = Array.from({ length: 80 }, (_, i) => ({ repo: "example/" + i }));
  const hits = await scanApps(vault, rows, signal);
  assert.equal(hits.length, 4);
  assert.ok(hits.every(row => row.state === "possible"));
  assert.equal(api.calls.length, 20);
  assert.ok(api.calls.every(({ path, url, method }) => !path.includes("blobs/") && !url.includes("recursive") && method === "GET"));
});

test("explicit branch inspection reads both manifests concurrently under one grant", async () => {
  const { tip, vault, api } = await fixture();
  const auth = await vault.connection();
  let active = 0, peak = 0, grants = 0;
  const delayed = { async connection() {
    ++grants;
    return { async request(options) {
      if (!options.path.includes("/blobs/")) return auth.request(options);
      peak = Math.max(peak, ++active);
      await new Promise(resolve => setImmediate(resolve));
      --active;
      return auth.request(options);
    }};
  }};
  const selected = await inspectBranch(delayed, repo, tip, signal);
  assert.equal(grants, 1);
  assert.equal(peak, 2);
  assert.equal(selected.entry, "ui/start.js");
  assert.equal(selected.account, "sample");
  assert.ok(api.calls.every(row => row.method === "GET"));
});

test("keep every ancestor, hidden files and exact selected commit even if the branch subsequently moves", async () => {
  const { api, first, last, root, vault, tip } = await fixture();
  const selected = await inspectBranch(vault, repo, tip, signal);
  assert.equal(selected.account, "sample");
  assert.equal(api.calls.filter(row => row.path.includes("blobs/")).length, 2);
  api.refs.set(tip.name, first.head);
  const result = await cloneApp(vault, selected, signal);
  assert.equal(result.gitRepo.head, last.head);
  assert.equal(result.gitRepo.branch, tip.name);
  assert.equal(result.gitRepo.commits.size, 2);
  assert.deepEqual(result.files, root);
  assert.deepEqual(await checkout(result.gitRepo, first.head), await checkout(first));
  assert.deepEqual(await checkoutGit(result.gitRepo), await checkoutGit(last));
  assert.deepEqual(githubDestination(result.gitRepo), { repo, branch: tip.name });
  assert.equal(result.gitRepo.tracking.get(repo + "#" + tip.name).head, last.head);
  assert.ok(api.calls.every(({ method }) => method === "GET"));
});

test("a root Psibase manifest is recognized, without rewriting the checkout", async () => {
  const { vault, tip } = await fixture(files => {
    files.set("psibase.json", files.get("release/psibase.json"));
    files.delete("release/psibase.json");
  });
  const match = await inspectBranch(vault, repo, tip, signal);
  assert.equal(match.release, false);
  assert.ok((await cloneApp(vault, match, signal)).files.has("psibase.json"));
});

test("non-apps, invalid accounts, unsafe entry paths and missing entry files fail before opening", async () => {
  const empty = await fixture(files => files.delete("pside.json"));
  assert.equal(await inspectBranch(empty.vault, repo, empty.tip, signal), null);
  assert.equal((await scanApps(empty.vault, [{repo}], signal))[0].state, "other");
  assert.ok(!empty.api.calls.some(row => row.path.includes("/blobs/")));
  for (const [path, value] of [
    ["pside.json", '{"entry":"../outside"}'],
    ["pside.json", "null"],
    ["release/psibase.json", '{"account":"not an account"}'],
  ]) {
    const { api, vault, tip } = await fixture(files => files.set(path, utf8(value)));
    await assert.rejects(inspectBranch(vault, repo, tip, signal), /valid PsiDE/);
    assert.ok(!api.calls.some(row => row.path.includes("branches")));
  }
  const missing = await fixture(files => files.delete("ui/start.js"));
  const selected = await inspectBranch(missing.vault, repo, missing.tip, signal);
  await assert.rejects(cloneApp(missing.vault, selected, signal), /missing/);
});

test("a revoked grant or a cancelled scan cannot silently fall back to anonymous access", async t => {
  const { vault, tip } = await fixture();
  const selected = await inspectBranch(vault, repo, tip, signal);
  const fetch = t.mock.method(globalThis, "fetch", () => { throw Error("unexpected fetch"); });
  const denied = { connection: async () => null };
  await assert.rejects(cloneApp(denied, selected, signal), /access/);
  assert.equal((await scanApps(denied, [{repo}], signal))[0].state, "unknown");
  await assert.rejects(scanApps(vault, [{repo}], AbortSignal.abort()), {name:"AbortError"});
  assert.equal(fetch.mock.callCount(), 0);
});

test("explicit bulk checks cap at 100 repositories with at most two in flight, retaining results on stop", async () => {
  const { api, vault } = await fixture();
  const rows = Array.from({length: 110}, (_, i) => ({repo: "team/" + i}));
  let active = 0, most = 0;
  const wrapped = { async connection() {
    const auth = await vault.connection();
    return { async request(options) {
      most = Math.max(most, ++active);
      try { return await auth.request(options); }
      finally { --active; }
    }};
  }};
  const found = await scanApps(wrapped, rows, signal, undefined, true);
  assert.equal(most, 2);
  assert.equal(found.length, 100);
  assert.equal(new Set(found.map(e => e.repo)).size, 100);
  assert.equal(api.calls.length, 500);
  assert.ok(!api.calls.some(row => row.path.includes("/blobs/")));
  const controller = new AbortController();
  const partial = [];
  await assert.rejects(scanApps(wrapped, rows, controller.signal, item => {
    partial.push(item);
    controller.abort();
  }, true), {name: "AbortError"});
  assert.equal(partial.length, 1);
  assert.equal(partial[0].state, "possible");
  assert.ok(api.calls.length <= 510);
});

test("a rate-limited or unauthorized response stops bulk discovery", async () => {
  const rows = Array.from({length:100}, (_, i) => ({repo: "team/" + i}));
  for (const status of [401,403,429]) {
    let hits = 0;
    const denied = { async connection() {
      return { async request() { ++hits; return new Response(null, {status}); } };
    }};
    await assert.rejects(scanApps(denied, rows, signal, undefined, true), /paused/);
    assert.ok(hits <= 2);
  }
});
