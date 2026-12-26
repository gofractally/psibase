import assert from "node:assert/strict";
import test from "node:test";
import {
  commit,
  gitObjectId,
  commitRefs,
  importGit,
  checkoutGit,
  checkout,
} from "../git.mjs";
import { pushHistory, fetchHistory } from "../github-full.mjs";
import { historyFixture } from "./github-history-fixture.mjs";

import { repo, describe, mockGitHub } from "./github-full-fixture.mjs";
const token = "github_pat_fixture_dummy_nonsecret";
const opts = { repo, token, branch: "main" };
const bytes = (text) => new TextEncoder().encode(text);
const text = (raw) => new TextDecoder().decode(raw);
const files = (value) => new Map([["script.sh", bytes(value)]]);
const author = "Ada <ada@example.test>";
async function dag() {
  const base = await commit(
    files("A").set(".github/workflows/test.yml", bytes("hidden")),
    null,
    "Start",
    author,
    100,
    { full: true, modes: new Map([["script.sh", "100755"]]) },
  );
  const left = await commit(files("B"), base, "Left", author, 101);
  const right = await commit(files("C"), left, "Right", author, 102, {
    parents: [base.head],
  });
  const local = await commit(
    files("D"),
    right,
    "Merge\n\nBoth branches",
    author,
    103,
    { parents: [left.head, right.head] },
  );
  return { base, left, right, local };
}

function mock(t, remote) {
  const state = mockGitHub(remote);
  t.mock.method(globalThis, "fetch", state.fetch);
  return state;
}

test("full fixture follows both merge parents and deduplicates shared history", async (t) => {
  const fixture = historyFixture();
  t.mock.method(globalThis, "fetch", (url, { method }) =>
    fixture.handle({
      request: () => ({ url: () => url, method: () => method }),
      fulfill: ({ json, status }) => Response.json(json, { status }),
    }),
  );
  const result = await fetchHistory({ repo: fixture.repo, branch: "" });
  assert.equal(result.head, fixture.heads.main);
  assert.equal(result.branch, "main");
  assert.equal(result.anchorCount, 0);
  assert.equal(result.commitCount, fixture.main.length);
  assert.deepEqual(
    result.commits.get(fixture.merge.sha).parents,
    fixture.merge.parents.map((p) => p.sha),
  );
  assert.equal(result.requests, new Set(fixture.calls).size);
  const local = await importGit(null, result);
  assert.equal(local.history.length, fixture.main.length);
  const cached = await fetchHistory({
    repo: fixture.repo,
    branch: "main",
    local,
  });
  assert.equal(cached.requests, 1);
  const pinned = await fetchHistory({
    repo: fixture.repo,
    branch: "main",
    head: fixture.old.sha,
    local,
  });
  assert.equal(pinned.requests, 0);
  assert.equal(pinned.head, fixture.old.sha);
  assert(!pinned.commits.has(fixture.heads.main));
});

test("checkout retains hidden files and executable modes for every revision", async (t) => {
  const { base, local } = await dag(),
    state = mock(t, local);
  const result = await fetchHistory(opts);
  assert.deepEqual(result.objects, local.objects);
  const imported = await importGit(null, result);
  assert.deepEqual(await checkout(imported), files("D"));
  const old = await checkoutGit(imported, base.head);
  assert.equal(old.modes.get("script.sh"), "100755");
  assert.equal(text(old.files.get(".github/workflows/test.yml")), "hidden");
  const edit = await commit(files("E"), imported, "Edit", author, 104);
  const current = await checkoutGit(edit);
  assert.deepEqual(current.modes, old.modes);
  assert.equal(text(current.files.get(".github/workflows/test.yml")), "hidden");
  for (const { url, options } of state.calls) {
    assert.equal(new URL(url).origin, "https://api.github.com");
    assert(!url.includes(token));
    assert.equal(options.headers.Authorization, "Bearer " + token);
    assert.equal(options.redirect, "error");
    assert.equal(options.credentials, "omit");
    assert.equal(options.referrerPolicy, "no-referrer");
  }
});

test("uses supplied signed payload only when the complete object ID matches", async (t) => {
  const { base } = await dag(),
    state = mock(t, base);
  const payload = text(base.objects.get(base.head).bytes);
  const signature =
    "-----BEGIN PGP SIGNATURE-----\n\nfixture\n-----END PGP SIGNATURE-----\n";
  const raw = bytes(
    payload.replace(
      "\n\n",
      "\ngpgsig " + signature.trimEnd().replaceAll("\n", "\n ") + "\n\n",
    ),
  );
  const head = await gitObjectId("commit", raw);
  state.intercept = ({ path }) =>
    path === "/git/commits/" + head &&
    Response.json({
      ...describe(state.objects, base.head),
      sha: head,
      verification: { payload, signature },
    });
  const result = await fetchHistory({ ...opts, head });
  assert.equal(result.anchorCount, 0);
  assert.deepEqual(result.objects.get(head).bytes, raw);
});

test("an omitted Git timezone leaves an explicit anchor, usable only where verified", async (t) => {
  const { base } = await dag(),
    state = mock(t, base);
  const raw = bytes(
    text(base.objects.get(base.head).bytes).replaceAll(" +0000", " +0530"),
  );
  const head = await gitObjectId("commit", raw);
  state.objects.set(head, { kind: "commit", bytes: raw });
  state.refs.set("main", head);
  const input = await fetchHistory(opts);
  assert.equal(input.anchorCount, 1);
  assert(input.anchors.has(head));
  assert(!input.objects.has(head));
  const local = await commit(
    files("after"),
    await importGit(null, input),
    "Follow-up",
    author,
    105,
  );
  const result = await pushHistory({
    ...opts,
    local,
    head: local.head,
    previous: head,
  });
  assert.equal(result.commitCount, 1);
  assert.deepEqual(commitRefs(state.objects.get(local.head).bytes).parents, [
    head,
  ]);
  state.objects.clear();
  state.refs.clear();
  state.calls.length = 0;
  await assert.rejects(
    pushHistory({ ...opts, local, head: local.head, previous: null }),
    /anchor/,
  );
  assert(state.calls.every((c) => c.method === "GET"));
});

test("fast-forward publishes new trees and commits in parent order, then updates one ref", async (t) => {
  const { base, left, right, local } = await dag(),
    state = mock(t, base);
  const args = { ...opts, local, head: local.head, previous: base.head };
  let checked = false;
  const result = await pushHistory({
    ...args,
    beforeUpdate: async () => {
      checked = true;
      assert.equal(state.refs.get("main"), base.head);
    },
  });
  assert(checked);
  assert.equal(result.commitCount, 3);
  assert.equal(result.uploaded, local.objects.size - base.objects.size);
  assert.deepEqual(state.objects, local.objects);
  const sent = state.calls
    .filter((c) => c.path === "/git/commits")
    .map((c) => c.body);
  assert.deepEqual(
    sent.map((c) => c.parents),
    [[base.head], [base.head], [left.head, right.head]],
  );
  assert.equal(state.calls.at(-1).method, "PATCH");
  assert.deepEqual(state.calls.at(-1).body, { sha: local.head, force: false });
  assert.equal(state.refs.get("main"), local.head);
  state.calls.length = 0;
  const noop = await pushHistory({ ...args, previous: local.head });
  assert(noop.unchanged);
  assert(state.calls.every((c) => c.method === "GET"));
  const branch = "topic/étude";
  const created = await pushHistory({ ...args, branch, previous: null });
  assert.equal(created.uploaded, 0);
  assert.equal(state.refs.get(branch), local.head);
  assert.deepEqual(state.calls.at(-1).body, {
    ref: "refs/heads/" + branch,
    sha: local.head,
  });
  assert.equal(state.calls.at(-1).method, "POST");
  await assert.rejects(
    pushHistory({ ...args, branch, previous: null }),
    /changed/,
  );
});

test("rejects divergence and detects competing updates before touching refs", async (t) => {
  const { base, left, right, local } = await dag(),
    state = mock(t, left);
  const args = { ...opts, local, head: local.head, previous: left.head };
  await assert.rejects(
    pushHistory({ ...args, head: right.head }),
    /fast-forward/,
  );
  await assert.rejects(
    pushHistory({ ...args, previous: base.head }),
    /changed/,
  );
  assert(state.calls.every((c) => c.method === "GET"));
  await assert.rejects(
    pushHistory({ ...args, beforeUpdate: async () => false }),
    /Local project changed/,
  );
  assert.equal(state.refs.get("main"), left.head);
  let read = 0;
  state.intercept = ({ path }) => {
    if (path === "/git/ref/heads/main" && ++read === 2)
      state.refs.set("main", right.head);
  };
  await assert.rejects(pushHistory(args), /changed/);
  assert(!state.calls.some((c) => c.method === "PATCH"));
  state.refs.set("main", left.head);
  state.intercept = ({ method }) =>
    method === "PATCH" && Response.json({}, { status: 422 });
  await assert.rejects(pushHistory(args), /rejected/);
  assert.equal(state.refs.get("main"), left.head);
});

test("possible credentials in deleted paths, hidden files or commit messages block every upload", async (t) => {
  const { base } = await dag(),
    state = mock(t, base);
  for (const [path, value, message] of [
    ["deleted.txt", token, "Added file"],
    [".env", "test", "Hidden file"],
    [".data/cache", "-----BEGIN PRIVATE KEY-----", "Key"],
    ["config.toml", 'api_key = "synthetic secret"', "Config"],
    ["doc", "ok", "Example " + token],
  ]) {
    const temp = await commit(
      files("x").set(path, bytes(value)),
      base,
      message,
      author,
      102,
      { full: true },
    );
    const local = await commit(
      files("clean"),
      temp,
      "Remove file",
      author,
      103,
      { full: true },
    );
    await assert.rejects(
      pushHistory({ ...opts, local, head: local.head, previous: base.head }),
      /credential/i,
    );
  }
  assert(state.calls.every((c) => c.method === "GET"));
});

test("corruption, unsupported entries and failed probes cannot install or publish a partial graph", async (t) => {
  const { base, local } = await dag(),
    state = mock(t, base);
  const args = { ...opts, local, head: local.head, previous: base.head };
  const url = "/git/trees/" + base.tree;
  for (const [patch, pattern] of [
    [(row) => (row.truncated = true), /truncated/],
    [(row) => (row.tree[0].mode = "120000"), /Symlinks/],
    [(row) => (row.tree[0].path = ".git"), /Invalid Git path/],
    [(row) => (row.tree[0].path = "swapped"), /identity/],
    [(row) => (row.tree.at(-1).size = 1e9), /limit/],
  ]) {
    state.intercept = ({ path }) => {
      if (path !== url) return;
      const row = describe(state.objects, base.tree);
      patch(row);
      return Response.json(row);
    };
    await assert.rejects(fetchHistory(opts), pattern);
  }
  state.intercept = ({ path }) =>
    path.startsWith("/git/blobs/") &&
    Response.json({
      ...describe(state.objects, path.split("/").at(-1)),
      content: "eA==",
    });
  await assert.rejects(fetchHistory(opts), /identity/);
  state.intercept = ({ path }) =>
    path.startsWith("/git/commits/") &&
    Response.json({ message: token }, { status: 403 });
  await assert.rejects(
    pushHistory(args),
    (e) => /denied/.test(e.message) && !e.message.includes(token),
  );
  const corrupt = structuredClone(local);
  corrupt.objects.get(local.head).bytes[0] ^= 1;
  await assert.rejects(pushHistory({ ...args, local: corrupt }), /Corrupt/);
  assert(state.calls.every((c) => c.method === "GET"));
  state.intercept = ({ path }) =>
    path === "/git/commits" && Response.json({ sha: base.head });
  await assert.rejects(pushHistory(args), /exactly/);
  assert.equal(state.refs.get("main"), base.head);
});

test("validates selected IDs and URLs, respects cancellation, never leaks credentials", async (t) => {
  const { base } = await dag(),
    state = mock(t, base);
  await assert.rejects(fetchHistory({ ...opts, head: "main" }), /object ID/);
  await assert.rejects(
    fetchHistory({ ...opts, repo: "https://example.invalid/x" }),
    /owner/,
  );
  await assert.rejects(
    fetchHistory({ ...opts, branch: "../escape" }),
    /branch/,
  );
  await assert.rejects(
    pushHistory({
      ...opts,
      local: base,
      head: base.head,
      previous: null,
      token: "",
    }),
    /fine-grained/,
  );
  assert.equal(state.calls.length, 0);
  const stop = new AbortController();
  await assert.rejects(
    fetchHistory({
      ...opts,
      signal: stop.signal,
      progress: () => stop.abort(),
    }),
    { name: "AbortError" },
  );
  assert(
    state.calls.every(
      (c) => c.method === "GET" && !c.path.startsWith("/git/trees/"),
    ),
  );
});
