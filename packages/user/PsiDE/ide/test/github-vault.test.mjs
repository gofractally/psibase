import assert from "node:assert/strict";
import test from "node:test";
import { createHash } from "node:crypto";
import { githubVault, githubOperation } from "../github-vault.mjs";
import {
  fetchGitHub,
  pushGitHub,
  githubClient,
  standaloneGitHub,
} from "../github.mjs";
import { fetchHistory, pushHistory } from "../github-full.mjs";
import { commit } from "../git.mjs";
import { repo, mockGitHub } from "./github-full-fixture.mjs";

const origin = "https://pside.dev.localhost:9657";
const missing = { ready: false, state: "missing" };
const grant = (write = false) => ({
  ready: true,
  state: "ready",
  grant: "c".repeat(32),
  write,
});

// Support only presence checks and removal of legacy entries. There is no
// value-read, write, seal or unseal operation available to the editor.
function storage() {
  const rows = new Map();
  return {
    rows,
    open(name, version) {
      assert.equal(name, "pside-vault-cache");
      assert.equal(version, 1);
      const db = {
        close() {},
        transaction(name, mode) {
          assert.equal(name, "sealed");
          const tx = {
            abort() {
              tx.stopped = true;
              tx.onabort?.();
            },
            objectStore() {
              const request = (fn) => {
                const r = {};
                queueMicrotask(() => {
                  if (tx.stopped) return;
                  r.result = structuredClone(fn());
                  tx.oncomplete();
                });
                return r;
              };
              return {
                getKey: (k) =>
                  request(() => (rows.has(JSON.stringify(k)) ? k : undefined)),
                delete: (k) =>
                  request(() => {
                    rows.delete(JSON.stringify(k));
                  }),
              };
            },
          };
          return tx;
        },
      };
      const r = { result: db };
      queueMicrotask(() => r.onsuccess());
      return r;
    },
  };
}

function fixture(options = {}) {
  const page = {
    location: { origin },
    document: { querySelector: () => true },
    parent: {},
    indexedDB: storage(),
    ...options,
  };
  const home = new URL(page.location.origin);
  home.hostname = "home." + home.hostname.split(".").slice(1).join(".");
  let receive;
  page.addEventListener = (kind, listener) => {
    assert.equal(kind, "message");
    receive = listener;
  };
  page.removeEventListener = () => {
    receive = null;
  };
  const state = { service: "pside", user: "alice", session: 1 };
  const calls = [];
  let stateChanged;
  const plugin = {
    state: () => state,
    onState(fn) {
      stateChanged = fn;
      fn(state);
    },
    answer: () => missing,
    async callAs(account, method, args) {
      assert.equal(account, state.user);
      assert.match(
        method,
        /^github_(status|authorize|poll|release|execute|cancel)$/,
      );
      const cmd = { action: method.slice(7), ...args };
      calls.push(cmd);
      if (cmd.action === "authorize") return "d".repeat(32);
      return JSON.stringify(await plugin.answer(cmd));
    },
  };
  function hello(data = {}, envelope = {}) {
    receive?.({
      origin: home.origin,
      source: page.parent,
      ...envelope,
      data: {
        dock: 1,
        type: "hello",
        account: state.user,
        supervisor: true,
        ...data,
      },
    });
  }
  function switchUser(user) {
    Object.assign(state, { user, session: state.session + 1 });
    stateChanged?.(state);
    hello();
  }
  const start = (data = {}) =>
    githubVault(
      () => {},
      page,
      async () => {
        if (data) hello(data);
        return {
          clientPlugin: () => plugin,
          dock: {
            open(app, path) {
              assert.equal(app, "github");
              assert.equal(path, "/?request=" + "d".repeat(32));
            },
          },
        };
      },
    );
  return { page, state, plugin, calls, hello, switchUser, start };
}

test("only a bound account in its own authenticated Home frame can use a connection", async () => {
  assert.equal(await githubVault(), null);
  for (const opts of [
    { location: { origin: "https://other.dev.localhost" } },
    { document: { querySelector: () => false } },
    { location: { origin: "http://pside.example" } },
  ])
    assert.equal(await fixture(opts).start(), null);
  const top = fixture();
  top.page.parent = top.page;
  assert.equal(await top.start(), null);
  assert.equal(standaloneGitHub(top.page), false);
  const local = fixture({
    location: { origin: "http://localhost", hostname: "localhost" },
    document: { querySelector: () => false },
  });
  assert.equal(standaloneGitHub(local.page), false);
  local.page.parent = local.page;
  assert.equal(standaloneGitHub(local.page), true);
  const unsupported = fixture();
  delete unsupported.plugin.callAs;
  assert.equal(await unsupported.start(), null);
  const f = fixture(),
    vault = await f.start(null);
  f.hello({}, { origin: "https://home.dev.localhost:9658" });
  f.hello({}, { source: {} });
  f.hello({ account: "bob" });
  assert.equal(vault.user(), null);
  await assert.rejects(vault.setup(repo, true), /Home/);
  f.hello();
  assert.equal(vault.user(), "alice");
  f.hello({ level: "read" });
  await assert.rejects(vault.connection(repo), /Home/);
  f.hello({ level: "admin" });
  await assert.rejects(vault.forget(repo), /Home/);
  assert.equal(f.calls.length, 0);
});

test("setup sends repository and scope. Only an opaque request id goes to Home. No raw credential enters the page", async () => {
  const f = fixture(),
    vault = await f.start();
  for (const bad of [
    "x",
    "https://github.com/x/y",
    "x/..",
    "x/y/z",
    "a/github_pat_b",
    "..//x",
    null,
  ])
    await assert.rejects(vault.setup(bad, true), /owner\/repository/);
  const hash = createHash("sha256")
    .update("pside/github-token/v1\n" + repo)
    .digest("hex");
  const key = JSON.stringify([origin, "pside", "alice", hash]);
  const rows = f.page.indexedDB.rows;
  rows.set(key, new Uint8Array(32));
  assert.equal((await vault.status(repo.toUpperCase())).previous, true);
  assert.equal(await vault.connection(repo), null);
  f.plugin.answer = () => grant(true);
  assert.deepEqual(await vault.setup(repo, true), { ready: true, write: true });

  assert.deepEqual(f.calls, [
    { action: "status", repo },
    { action: "status", repo },
    { action: "authorize", repo, write: true },
    { action: "poll", id: "d".repeat(32) },
  ]);
  assert.equal(rows.size, 0);
  const connection = await vault.connection(repo);
  await vault.forget(repo);
  assert.deepEqual(f.calls.at(-1), { repo, action: "release" });
  await assert.rejects(
    connection.request({ repo, path: "", method: "GET" }),
    /credential changed/,
  );
});

test("expired, declined and malformed credentials never turn into anonymous reads", async () => {
  const f = fixture(),
    vault = await f.start();
  for (const response of [
    { ready: false, state: "expired" },
    { ready: false, state: "exhausted" },
    { pending: true, ready: false },
    null,
    { ready: true, version: "fake" },
  ]) {
    f.plugin.answer = () => response;
    await assert.rejects(vault.connection(repo), /credential/);
  }
  f.plugin.answer = () => ({ state: "declined", ready: false });
  await assert.rejects(vault.setup(repo, false), /declined/);
  f.plugin.answer = () => {
    throw Error("secret response bytes");
  };
  await assert.rejects(
    vault.status(repo),
    (e) => !e.message.includes("secret"),
  );
});

test("fetch-only connections enforce the requested repository, scope and current session", async () => {
  const f = fixture({ indexedDB: undefined }),
    vault = await f.start();
  f.plugin.answer = () => grant();
  const credential = await vault.connection(repo);
  assert.equal(credential.write, false);
  assert.throws(() => githubClient({ repo, credential }, true), /fine-grained/);
  assert.throws(
    () => githubClient({ repo, credential, token: "github_pat_dummy" }, false),
    /fine-grained/,
  );
  await assert.rejects(
    credential.request({ repo: "elsewhere/project", method: "GET" }),
    /repository changed/,
  );
  await assert.rejects(
    credential.request({ repo, method: "PATCH" }),
    /push access/,
  );
  assert.equal(f.calls.length, 1);
  f.plugin.answer = () => new Promise(() => {});
  const pending = credential.request({ repo, path: "", method: "GET" });
  f.switchUser("bob");
  await assert.rejects(pending, /session changed/);
  await assert.rejects(
    credential.request({ repo, path: "", method: "GET" }),
    /session changed/,
  );
  assert.equal(f.calls.length, 2);
});

test("aborting a request cancels its Supervisor job", async () => {
  const f = fixture(),
    vault = await f.start();
  f.plugin.answer = () => grant();
  const credential = await vault.connection(repo);
  f.plugin.answer = (cmd) =>
    cmd.action === "cancel" ? {} : new Promise(() => {});
  const controller = new AbortController();
  const pending = credential.request({
    repo,
    path: "/branches?per_page=100&page=1",
    method: "GET",
    signal: controller.signal,
  });
  controller.abort();
  await assert.rejects(pending, { name: "AbortError" });
  const { job } = f.calls[1];
  assert.match(job, /^[0-9a-f]{32}$/);
  assert.deepEqual(f.calls[2], { action: "cancel", repo, job });
});

test("both full history and snapshot use versioned requests on a private repository", async (t) => {
  t.mock.method(globalThis, "fetch", async () => {
    throw Error("Direct fetch must not be used");
  });
  const f = fixture(),
    vault = await f.start();
  const files = (value) =>
    new Map([["script.sh", new TextEncoder().encode(value)]]);
  const author = "Ada <ada@example.test>";
  const base = await commit(files("A"), null, "Start", author, 100);
  const server = mockGitHub(base);
  f.plugin.answer = async (cmd) => {
    if (cmd.action === "status") return grant(true);
    assert.equal(cmd.action, "execute");
    assert.equal(cmd.grant, "c".repeat(32));
    assert.equal(cmd.repo, repo);
    assert.deepEqual(Object.keys(cmd).sort(), [
      "action",
      "grant",
      "job",
      "operation",
      "repo",
    ]);
    // Translate only the typed calls used in this test to the mock REST server.
    const { op, ...value } = JSON.parse(cmd.operation);
    const paths = {
      ref: "/git/ref/heads/" + value.branch,
      commit: "/git/commits/" + value.sha,
      tree: "/git/trees/" + value.sha,
      blob: "/git/blobs/" + value.sha,
      putTree: "/git/trees",
      putBlob: "/git/blobs",
      putCommit: "/git/commits",
      advanceBranch: "/git/refs/heads/" + value.branch,
    };
    assert(Object.hasOwn(paths, op));
    const method = op.startsWith("put")
      ? "POST"
      : op === "advanceBranch"
        ? "PATCH"
        : "GET";
    const body =
      op === "advanceBranch"
        ? { sha: value.sha, force: false }
        : op === "putBlob"
          ? { ...value, encoding: "base64" }
          : value;
    const response = await server.fetch(
      "https://api.github.com/repos/" + repo + paths[op],
      { method, body: method === "GET" ? undefined : JSON.stringify(body) },
    );
    return {
      status: response.status,
      body: await response.text(),
      headers: {},
    };
  };
  const credential = await vault.connection(repo);
  const opts = { repo, branch: "main", credential, token: "" };
  assert.equal((await fetchHistory(opts)).head, base.head);
  const local = await commit(files("B"), base, "Second", author, 101);
  await pushHistory({ ...opts, local, head: local.head, previous: base.head });
  assert.equal(server.refs.get("main"), local.head);
  const snapshot = await fetchGitHub(opts);
  assert.equal(snapshot.head, local.head);
  await assert.rejects(
    pushGitHub({
      ...opts,
      files: files("C"),
      head: local.head,
      message: "github_pat_fakesecretfakesecret",
    }),
    /without secrets/,
  );
  // The fixture returns author data only for full-history pushes. Check
  // an unchanged snapshot through the authenticated write client.
  assert.equal(
    (
      await pushGitHub({
        ...opts,
        files: snapshot.files,
        head: local.head,
        message: "No changes",
      })
    ).unchanged,
    true,
  );
  const signature =
    "-----BEGIN SSH SIGNATURE-----\nYWJj\n-----END SSH SIGNATURE-----\n";
  const signed = await commit(files("signed"), local, "Signed", author, 102, {
    sign: () => signature,
  });
  await pushHistory({
    ...opts,
    local: signed,
    head: signed.head,
    previous: local.head,
  });
  assert.equal(server.refs.get("main"), signed.head);
  assert.deepEqual(
    server.objects.get(signed.head).bytes,
    signed.objects.get(signed.head).bytes,
  );
  const altered = await commit(
    files("altered"),
    signed,
    "Signed again",
    author,
    103,
    { sign: () => signature },
  );
  server.intercept = ({ method, path, body }) => {
    if (method === "POST" && path === "/git/commits") {
      assert.equal(body.signature, signature);
      return Response.json({ sha: signed.head });
    }
  };
  await assert.rejects(
    pushHistory({
      ...opts,
      local: altered,
      head: altered.head,
      previous: signed.head,
    }),
    /exactly/,
  );
  assert.equal(server.refs.get("main"), signed.head);
  assert.equal(
    new Set(f.calls.filter((c) => c.job).map((c) => c.job)).size,
    server.calls.length,
  );
});

test("Home adapter translates branch, comparison and pagination fields and refuses arbitrary REST calls", () => {
  const sha = "a".repeat(40);
  assert.deepEqual(githubOperation("/branches/a%2Fb", "GET"), {
    op: "branch",
    branch: "a/b",
  });
  assert.deepEqual(githubOperation("/branches?per_page=100&page=2", "GET"), {
    op: "branches",
    page: 2,
  });
  assert.deepEqual(
    githubOperation("/commits?sha=" + sha + "&per_page=30&page=3", "GET"),
    { op: "history", sha, page: 3 },
  );
  assert.deepEqual(
    githubOperation("/compare/" + sha + "..." + sha + "?per_page=1", "GET"),
    { op: "compare", base: sha, head: sha },
  );
  assert.deepEqual(
    githubOperation(
      "/git/refs",
      "POST",
      JSON.stringify({ ref: "refs/heads/a/b", sha }),
    ),
    { op: "createBranch", sha, branch: "a/b" },
  );
  assert.throws(() =>
    githubOperation(
      "/git/refs/heads/main",
      "PATCH",
      JSON.stringify({ force: true, sha }),
    ),
  );
  assert.throws(() => githubOperation("/issues", "GET"));
  assert.throws(() => githubOperation("/git/refs/heads/main", "DELETE"));
});

test("wildcard grants permit typed repository discovery only",async()=>{
  const f=fixture(), vault=await f.start();
  await assert.rejects(vault.connection("*"),/owner\/repository/);
  await assert.rejects(vault.repositories(0),/Invalid page/);
  f.plugin.answer=()=>grant(true);
  await assert.rejects(vault.repositories(1),/Request access/);
  f.plugin.answer=cmd=>cmd.action==="status"? {...grant(false),scope:"*"} :
    {status:200,body:JSON.stringify([{full_name:"Team/Docs",private:true}])};
  assert.deepEqual(await vault.repositories(2),[{repo:"team/docs",private:true}]);
  const exec=f.calls.at(-1);
  assert.equal(exec.repo,"*");
  assert.deepEqual(JSON.parse(exec.operation),{op:"repositories",page:2});
  const link=await vault.connection("team/docs");
  await assert.rejects(link.request({repo:"team/code",path:"",method:"GET"}),/changed/);
});

test("a picker pins its wildcard grant and any exact overrides without listing again", async () => {
  const f = fixture();
  const vault = await f.start();
  let broad = { ...grant(), scope: "*" };
  const exact = { ...grant(), scope: repo, grant: "e".repeat(32) };
  let override = exact;
  f.plugin.answer = (cmd) => cmd.action === "status"
    ? cmd.repo === repo ? override : broad
    : { status: 200, body: "[]" };
  let revoked = 0;
  const catalog = vault.catalog(() => ++revoked);
  await catalog.repositories(1);
  await catalog.connection(repo);
  await catalog.connection("other/first");
  await catalog.connection("other/second");
  f.calls.length = 0;
  await catalog.revalidate();
  assert.deepEqual(f.calls, [{action:"status",repo:"*"},{action:"status",repo}]);
  assert.equal(revoked, 0);
  override = broad;
  await assert.rejects(catalog.revalidate(), /credential/);
  assert.equal(revoked, 1);
  await assert.rejects(catalog.repositories(1), /credential/);
  assert.equal(revoked, 1);
  for (const stale of [
    { ...broad, grant: "f".repeat(32) },
    { ...broad, write: true },
    { ready: false, state: "exhausted" },
    null,
  ]) {
    let invalid = false;
    const fresh = vault.catalog(() => { invalid = true; });
    await fresh.repositories(1);
    const initial = broad;
    broad = stale;
    await assert.rejects(fresh.revalidate(), /credential/);
    assert.equal(invalid, true);
    broad = initial;
  }
});
