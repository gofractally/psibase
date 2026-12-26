import assert from "node:assert/strict";
import test from "node:test";
import { createHash } from "node:crypto";
import { githubVault } from "../github-vault.mjs";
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
  version: "credential-1",
  policy: {
    origin: "https://api.github.com",
    auth: "bearer",
    delegated: false,
    routes: write ? [{ method: "PATCH" }] : [{ method: "GET" }],
  },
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
    async callAs(account, method, { request }) {
      assert.equal(account, state.user);
      assert.equal(method, "github_http");
      const cmd = JSON.parse(request);
      calls.push(cmd);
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
        return { clientPlugin: () => plugin };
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

test("setup sends repository, scope and random ticket. No raw credential enters the page", async () => {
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
  f.plugin.answer = (cmd) =>
    cmd.action === "setup" ? { ready: false, pending: true } : grant(true);
  assert.deepEqual(await vault.setup(repo, true), { ready: true, write: true });
  const ticket = f.calls[2].ticket;
  assert.match(ticket, /^[0-9a-f]{32}$/);
  assert.deepEqual(f.calls, [
    { action: "status", repo },
    { action: "status", repo },
    { action: "setup", ticket, repo, write: true },
    { action: "status", repo, ticket },
  ]);
  assert.equal(rows.size, 0);
  const connection = await vault.connection(repo);
  await vault.forget(repo);
  assert.deepEqual(f.calls.at(-1), { repo, action: "forget" });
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
    path: "/branches",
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
    assert.equal(cmd.action, "request");
    assert.equal(cmd.version, "credential-1");
    assert.equal(cmd.repo, repo);
    assert.equal(cmd.headers, undefined);
    const response = await server.fetch(
      "https://api.github.com/repos/" + repo + cmd.path,
      cmd,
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
  assert.equal(
    new Set(f.calls.filter((c) => c.job).map((c) => c.job)).size,
    server.calls.length,
  );
});
