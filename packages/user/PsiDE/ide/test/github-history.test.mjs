import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import {
  githubBranches,
  githubBranch,
  githubHistory,
  fetchGitHubRevision,
} from "../github.mjs";

const repo = "example/fund",
  token = "github_pat_local_test_value_123456789";
const base = "https://api.github.com/repos/" + repo;
const id = (i) => i.toString(16).padStart(40, "0");
const head = id(256),
  branch = "release/é.二+v2#4";
const date = "2025-07-18T10:17:00Z";
const json = (value, link) =>
  Response.json(value, link ? { headers: { Link: link } } : {});
const ref = (name, sha = head) => ({
  name,
  commit: { sha },
  protected: name === branch,
});
const row = (sha = head, parents = []) => ({
  sha,
  commit: {
    message: "Improve search\n\nPreserve case",
    author: { name: "Ada", date },
  },
  parents: parents.map((sha) => ({ sha })),
});

// No real GitHub requests. Even malformed server responses run through the
// same fetch mock to catch an attempt to follow a Link or resolve a real ref.
function mock(t, handler) {
  const calls = [];
  t.mock.method(globalThis, "fetch", async (url, options) => {
    assert.ok(url.startsWith(base));
    assert.equal(options.method, "GET");
    assert.equal(options.body, undefined);
    assert.equal(options.redirect, "error");
    assert.equal(options.cache, "no-store");
    assert.equal(options.credentials, "omit");
    assert.equal(options.referrerPolicy, "no-referrer");
    assert.ok(options.signal instanceof AbortSignal);
    assert.ok(!url.includes(token));
    const path = url.slice(base.length);
    calls.push({ path, auth: options.headers.Authorization });
    return handler(path);
  });
  return calls;
}

test("branch pages and named lookup keep dotted and Unicode names and stay on the selected repository", async (t) => {
  const calls = mock(t, (path) => {
    if (!path) return json({ default_branch: branch });
    if (path === "/branches?per_page=100&page=1")
      return json(
        Array.from({ length: 100 }, (_, i) => ref("feature/v1." + i, id(i))),
        '<https://other.invalid/>; rel="next"',
      );
    if (path === "/branches?per_page=100&page=2")
      return json([ref(branch)], '<https://other.invalid/>; rel="prev"');
    if (path === "/branches/" + encodeURIComponent(branch))
      return json(ref(branch));
    assert.fail(path);
  });
  const messages = [];
  const one = await githubBranches({
    repo,
    token,
    progress: (m) => messages.push(m),
  });
  assert.equal(one.defaultBranch, branch);
  assert.equal(one.repo, repo);
  assert.equal(one.more, true);
  assert.equal(one.branches.length, 100);
  assert.equal(messages.length, 1);
  assert.deepEqual(one.branches[0], {
    name: "feature/v1.0",
    head: id(0),
    protected: false,
  });
  const two = await githubBranches({ repo, token, page: 2 });
  assert.equal(two.more, false);
  const linked = await githubBranch({ repo, token, branch });
  assert.deepEqual(linked, { name: branch, head, protected: true });
  assert.deepEqual(two.branches, [linked]);
  assert.equal(calls.length, 5);
  assert.ok(calls.every((c) => c.auth === "Bearer " + token));
  assert.ok(!JSON.stringify([one, two, linked, messages]).includes(token));
});

test("history pages are pinned to the initial SHA and retain both merge parents", async (t) => {
  const query = "/commits?sha=" + head + "&per_page=30&page=";
  const calls = mock(t, (path) => {
    if (path === query + 1)
      return json([
        row(head, [id(1), id(2)]),
        ...Array.from({ length: 29 }, (_, i) => row(id(i + 1))),
      ]);
    if (path === query + 2)
      return json(
        Array.from({ length: 30 }, (_, i) => row(id(i + 30))),
        '<https://api.github.com/>; rel="prev"',
      );
    assert.fail(path);
  });
  const page = await githubHistory({ repo, head });
  assert.equal(page.more, true);
  assert.deepEqual(page.commits[0], {
    sha: head,
    message: "Improve search\n\nPreserve case",
    author: "Ada",
    date,
    parents: [id(1), id(2)],
  });
  assert.equal(page.commits.length, 30);
  const next = await githubHistory({ repo, head, page: 2 });
  assert.equal(next.more, false);
  assert.equal(next.commits[0].sha, id(30));
  assert.deepEqual(
    calls.map((c) => c.path),
    [query + 1, query + 2],
  );
  assert.ok(calls.every((c) => c.auth === undefined));
});

test("history metadata is bounded and strips reflected credentials and directional controls", async (t) => {
  const item = row();
  item.commit.message = "test " + token + "\u202e" + "x".repeat(6000);
  item.commit.author = null;
  item.author = { login: "Test" };
  item.commit.committer = { date };
  mock(t, () => json([item]));
  const result = await githubHistory({ repo, token, head });
  const [record] = result.commits;
  assert.equal(record.author, "Test");
  assert.equal(record.date, date);
  assert.equal(record.message.length, 4000);
  assert.ok(!record.message.includes(token));
  assert.ok(!record.message.includes("\u202e"));
});

test("malformed names, abbreviated revisions, page numbers and aborted requests never start a read", async (t) => {
  const calls = mock(t, () => assert.fail("unexpected read"));
  for (const value of [
    "",
    "../main",
    "main/../x",
    "a/.hidden",
    "x?",
    "x\\y",
    "a\nb",
    token,
  ]) {
    await assert.rejects(githubBranch({ repo, branch: value }));
    await assert.rejects(fetchGitHubRevision({ repo, branch: value, head }));
  }
  for (const value of [
    undefined,
    null,
    "main",
    head.slice(0, 7),
    head + "?",
    head + "/child",
  ]) {
    await assert.rejects(githubHistory({ repo, head: value }));
    await assert.rejects(fetchGitHubRevision({ repo, branch, head: value }));
  }
  for (const page of [0, -1, 1.3, "1", Infinity]) {
    await assert.rejects(githubBranches({ repo, page }));
    await assert.rejects(githubHistory({ repo, head, page }));
  }
  for (const api of [
    githubBranches,
    githubBranch,
    githubHistory,
    fetchGitHubRevision,
  ]) {
    await assert.rejects(api({ repo: "evil.invalid/address?x", branch, head }));
    await assert.rejects(api({ repo, branch, head, token: "ghp_no" }));
    await assert.rejects(
      api({ repo, branch, head, signal: AbortSignal.abort() }),
      { name: "AbortError" },
    );
  }
  assert.equal(calls.length, 0);
});

test("invalid pages and mismatches are never presented as trusted history or branches", async (t) => {
  let reply;
  mock(t, (path) => (path ? json(reply) : json({ default_branch: "main" })));
  for (reply of [
    {},
    [ref("main", "bad")],
    [ref("main"), ref("main")],
    Array.from({ length: 101 }, (_, i) => ref("b" + i)),
    [ref("a".repeat(1024 * 1024 + 1))],
  ])
    await assert.rejects(githubBranches({ repo }));
  reply = ref("other");
  await assert.rejects(githubBranch({ repo, branch }));
  for (reply of [
    {},
    [],
    [row(id(1))],
    [row(), row()],
    [row(head, ["abbrev"])],
    [{ ...row(), parents: null }],
    Array.from({ length: 31 }, (_, i) => row(i ? id(i) : head)),
  ])
    await assert.rejects(githubHistory({ repo, head }));
});

function fixture(t, mutate = () => {}) {
  const data = Buffer.from("example source");
  const sha = createHash("sha1")
    .update("blob " + data.length + "\0")
    .update(data)
    .digest("hex");
  const entry = {
    type: "blob",
    path: "main.rs",
    sha,
    size: data.length,
    mode: "100644",
  };
  const commit = {
    sha: head,
    parents: [{ sha: id(2) }],
    tree: { sha: id(1) },
    author: { name: "Ada" },
    message: "Example",
  };
  const tree = {
    sha: id(1),
    truncated: false,
    tree: [
      entry,
      { ...entry, path: "other.rs" },
      { ...entry, path: ".gitignore" },
    ],
  };
  const blob = {
    encoding: "base64",
    size: data.length,
    sha,
    content: data.toString("base64"),
  };
  const calls = mock(t, (path) => {
    if (path === "/git/commits/" + head) return json(commit);
    if (path === "/git/trees/" + id(1) + "?recursive=1") return json(tree);
    if (path === "/git/blobs/" + sha) return json(blob);
    assert.fail(path);
  });
  mutate({ entry, commit, tree, blob });
  return calls;
}

test("detached checkout reads the selected commit directly, shares blobs and preserves hidden paths", async (t) => {
  const calls = fixture(t),
    progress = [];
  const result = await fetchGitHubRevision({
    repo,
    branch,
    head,
    token,
    progress: (m) => progress.push(m),
  });
  assert.equal(result.repo, repo);
  assert.equal(result.branch, branch);
  assert.equal(result.head, head);
  assert.equal(result.parent, id(2));
  assert.equal(result.tree, id(1));
  assert.equal(result.message, "Example");
  assert.equal(result.preserved, 1);
  assert.equal(result.files.size, 2);
  assert.equal(
    new TextDecoder().decode(result.files.get("main.rs")),
    "example source",
  );
  assert.notEqual(result.files.get("main.rs"), result.files.get("other.rs"));
  assert.equal(calls.length, 3);
  assert.equal(calls[0].path, "/git/commits/" + head);
  assert.equal(progress.length, 2);
  assert.ok(calls.every((c) => c.auth === "Bearer " + token));
});

for (const [title, mutate] of [
  ["commit drift", ({ commit }) => (commit.sha = id(45))],
  ["truncated tree", ({ tree }) => (tree.truncated = true)],
  ["symlink", ({ entry }) => (entry.mode = "120000")],
  ["path traversal", ({ entry }) => (entry.path = "../outside")],
  ["private key", ({ entry }) => (entry.path = "service.pem")],
  ["oversized file", ({ entry }) => (entry.size = 8 * 1024 * 1024 + 1)],
  [
    "altered blob",
    ({ blob }) =>
      (blob.content = Buffer.from("changed source").toString("base64")),
  ],
])
  test("detached checkout rejects " + title, async (t) => {
    fixture(t, mutate);
    await assert.rejects(fetchGitHubRevision({ repo, branch, head }));
  });
