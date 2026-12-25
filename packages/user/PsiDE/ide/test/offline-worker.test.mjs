import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

const script = await readFile(new URL("../offline-worker.js", import.meta.url), "utf8");
const origin = "https://pside.example.test";
const base = "/__pside_offline__/";
const digest = (body) => createHash("sha256").update(body).digest("hex");
const row = (path, body, group = "web") => [path, digest(body), body.length, group];
const valid = [row("desk.mjs", "editor"), row("sdk/cpp/clang.wasm", "clang", "cpp")];
function setup(
  files = valid,
  data = new Map(),
  sources = new Map([
    ["/desk.mjs", "editor"],
    ["/sdk/cpp/clang.wasm", "clang"],
  ]),
) {
  const handlers = {},
    fetched = [];
  const cache = {
    put: (key, response) => data.set(key, response),
    match: (key) => data.get(key)?.clone(),
    delete: (key) => data.delete(key),
    keys: () => [...data.keys()].map((path) => ({ url: origin + path })),
  };
  const context = {
    BUILD: { version: "v1", html: "editor shell", files },
    crypto,
    self: { location: new URL(origin), addEventListener: (type, fn) => (handlers[type] = fn) },
    URL,
    Response,
    caches: { open: async () => cache },
    fetch: (path, options) => {
      assert.equal(options.redirect, "error");
      assert.equal(options.mode, "same-origin");
      fetched.push(path);
      return new Response(sources.get(path), {
        status: sources.has(path) ? 200 : 404,
        headers: { "X-Personal": "sensitive" },
      });
    },
  };
  runInNewContext(script, context);
  async function dispatch(type, event = {}) {
    let task;
    handlers[type]({ ...event, waitUntil: (p) => (task = p), respondWith: (p) => (task = p) });
    return task;
  }
  async function ask(op, group, source = "/", version = "v1") {
    let last;
    await dispatch("message", {
      source: { url: origin + source },
      ports: [{ postMessage: (m) => (last = m), close() {} }],
      data: { op, group, version },
    });
    return last;
  }
  const read = (path, extra = {}) =>
    dispatch("fetch", {
      request: { url: new URL(path, origin).href, method: "GET", ...extra },
    });
  return { dispatch, fetched, data, read, ask };
}

test("the offline worker answers only static release paths, with no network fallback or account authority", async () => {
  const worker = setup();
  await worker.dispatch("install");
  assert.deepEqual(worker.fetched, ["/desk.mjs"]);
  const html = await worker.read(base, { mode: "navigate" });
  assert.equal(await html.text(), "editor shell");
  const policy = html.headers.get("Content-Security-Policy");
  assert.match(policy, /frame-ancestors https:\/\/home\.example\.test;/);
  assert.match(policy, /connect-src 'self';/);
  const module = await worker.read(base + "desk.mjs");
  assert.equal(await module.text(), "editor");
  assert.equal(module.headers.get("X-Personal"), null);
  for (const path of [
    "/common/whoami",
    "/proxy/vault",
    base + "desk.mjs?user=alice",
    base + "../desk.mjs",
    "https://api.github.com/repos/example/demo",
  ])
    assert.equal((await worker.read(path)).type, "error");
  assert.equal((await worker.read("/publish", { method: "POST" })).type, "error");
  assert.equal((await worker.read(base + "sdk/cpp/clang.wasm")).status, 503);
  assert.deepEqual(worker.fetched, ["/desk.mjs"]);
});

test("optional tools require an online document and a known group for the same release", async () => {
  const worker = setup();
  await worker.dispatch("install");
  assert.equal((await worker.ask("status")).needed.cpp, 5);
  for (const response of [
    await worker.ask("save", "cpp", base),
    await worker.ask("save", "/common/whoami"),
    await worker.ask("save", "cpp", "/", "wrong-release"),
  ])
    assert.ok(response.error);
  assert.deepEqual(worker.fetched, ["/desk.mjs"]);
  assert.equal((await worker.ask("save", "cpp")).needed.cpp, 0);
  await worker.ask("save", "cpp");
  assert.deepEqual(worker.fetched, ["/desk.mjs", "/sdk/cpp/clang.wasm"]);
  assert.equal(await (await worker.read(base + "sdk/cpp/clang.wasm")).text(), "clang");
});

test("a failed update cannot replace an older complete offline installation", async () => {
  const old = setup();
  await old.dispatch("install");
  const broken = setup([row("desk.mjs", "broken")], old.data);
  await assert.rejects(broken.dispatch("install"), /release changed/);
  assert.equal(await (await old.read(base + "desk.mjs")).text(), "editor");
  assert.equal((await broken.read(base + "desk.mjs")).status, 503);
  const next = setup([row("desk.mjs", "new")], old.data, new Map([["/desk.mjs", "new"]]));
  await next.dispatch("install");
  assert.equal(old.data.size, 2);
  await next.dispatch("activate");
  assert.equal(old.data.size, 1);
  assert.equal(await (await next.read(base + "desk.mjs")).text(), "new");
});
