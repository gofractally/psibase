import test from "node:test";
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import {
  chmod,
  mkdir,
  mkdtemp,
  readFile,
  readdir,
  rename,
  rm,
  stat,
  symlink,
  utimes,
  writeFile,
} from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { openCompilerStore } from "../compiler-store.mjs";

const a = "a".repeat(64),
  b = "b".repeat(64),
  c = "c".repeat(64);
const binary = Uint8Array.of(0, 255, 1);

async function temporaryCache(t) {
  const previous = process.env.PSIDE_CACHE_DIR;
  const root = await mkdtemp(join(tmpdir(), "pside-cache-"));
  process.env.PSIDE_CACHE_DIR = root;
  t.after(async () => {
    if (previous === undefined) delete process.env.PSIDE_CACHE_DIR;
    else process.env.PSIDE_CACHE_DIR = previous;
    await rm(root, { recursive: true, force: true });
  });
  return join(root, "compiler-v1");
}

test("binary slices persist across independent stores and clear preserves unrelated files", async (t) => {
  const dir = await temporaryCache(t);
  const first = await openCompilerStore();
  assert.equal(await first.get(a), undefined);
  const buffer = Buffer.of(2, ...binary, 3);
  const write = first.put(a, buffer.subarray(1, 4));
  buffer.fill(4);
  await write;
  if (process.platform !== "win32") {
    assert.equal((await stat(dir)).mode & 0o077, 0);
    assert.equal((await stat(join(dir, a))).mode & 0o077, 0);
  }
  const second = await openCompilerStore();
  const hit = await second.get(a);
  assert.deepEqual(hit, binary);
  hit.fill(9);
  assert.deepEqual(await first.get(a), binary);
  await writeFile(join(dir, "unrelated"), "keep");
  await second.clear();
  assert.equal(await first.get(a), undefined);
  assert.deepEqual(await readdir(dir), ["unrelated"]);
});

test("a sandboxed clpsi process needs access only to the compiler directory", async (t) => {
  const dir = await temporaryCache(t);
  const store = await openCompilerStore();
  await store.put(a, binary);
  const module = new URL("../compiler-store.mjs", import.meta.url);
  const flags = process.allowedNodeEnvironmentFlags.has("--permission")
    ? [
        "--permission",
        "--allow-fs-read=" + fileURLToPath(module),
        "--allow-fs-read=" + dir,
        "--allow-fs-write=" + dir,
      ]
    : [];
  await promisify(execFile)(process.execPath, [
    ...flags,
    "--input-type=module",
    "-e",
    `import { openCompilerStore } from "${module}";
    const store = await openCompilerStore();
    await store.put("${b}", await store.get("${a}"));`,
  ]);
  assert.deepEqual(await store.get(b), binary);
});

test("capacity is bounded and reading a cached entry renews its recency", async (t) => {
  const dir = await temporaryCache(t);
  const store = await openCompilerStore({ maxBytes: 6 });
  await store.put(a, binary);
  await store.put(b, binary);
  await utimes(join(dir, a), 2, 2);
  await utimes(join(dir, b), 1, 1);
  assert.deepEqual(await store.get(b), binary);
  await store.put(c, binary);
  assert.equal(await store.get(a), undefined);
  assert.deepEqual(await store.get(b), binary);
  assert.deepEqual(await store.get(c), binary);
  await store.put(a, new Uint8Array(7));
  assert.equal(await store.get(a), undefined);
  assert.deepEqual((await readdir(dir)).sort(), [b, c]);
});

test("concurrent writers publish whole entries and leave no temporary files", async (t) => {
  const dir = await temporaryCache(t);
  const left = await openCompilerStore(),
    right = await openCompilerStore();
  await Promise.all(
    Array.from({ length: 12 }, (_, i) =>
      (i % 2 ? left : right).put(a, new Uint8Array(65536).fill(i)),
    ),
  );
  const hit = await left.get(a);
  assert.equal(hit.length, 65536);
  assert.ok(hit[0] < 12 && hit.every((v) => v === hit[0]));
  assert.deepEqual(await readdir(dir), [a]);
});

test("eviction reclaims interrupted writes and keeps an active writer's temp file", async (t) => {
  const dir = await temporaryCache(t);
  const store = await openCompilerStore();
  const interrupted = ".00000000-0000-4000-8000-000000000000.tmp";
  const active = ".00000000-0000-4000-8000-000000000001.tmp";
  await writeFile(join(dir, interrupted), binary);
  await utimes(join(dir, interrupted), 1, 1);
  await writeFile(join(dir, active), binary);
  await store.put(a, binary);
  assert.deepEqual((await readdir(dir)).sort(), [active, a]);
});

test("rejects non-digest keys, nonbinary entries and relative cache paths", async (t) => {
  const dir = await temporaryCache(t);
  const store = await openCompilerStore();
  for (const key of [
    "../escape",
    a + "/",
    a.toUpperCase(),
    a.slice(1),
    [a],
    null,
  ]) {
    await assert.rejects(store.put(key, binary), /key/);
    await assert.rejects(store.get(key), /key/);
  }
  await assert.rejects(store.put(a, "bytes"), /bytes/);
  assert.deepEqual(await readdir(dir), []);
  process.env.PSIDE_CACHE_DIR = "relative";
  await assert.rejects(openCompilerStore(), /absolute/);
});

test(
  "refuses symlinks, shared directories and directory replacement",
  { skip: process.platform === "win32" },
  async (t) => {
    const dir = await temporaryCache(t);
    const store = await openCompilerStore();
    const outside = join(process.env.PSIDE_CACHE_DIR, "outside");
    await writeFile(outside, "untouched");
    await symlink(outside, join(dir, a));
    await assert.rejects(store.get(a), { code: "ELOOP" });
    await store.put(a, binary);
    await store.clear();
    assert.equal(await readFile(outside, "utf8"), "untouched");
    await chmod(dir, 0o755);
    await assert.rejects(openCompilerStore(), /private/);
    await assert.rejects(store.put(b, binary), /changed/);
    await rename(dir, dir + "-old");
    await symlink(dir + "-old", dir);
    await assert.rejects(openCompilerStore(), /private/);
    await rm(dir);
    await mkdir(dir, { mode: 0o700 });
    await assert.rejects(store.put(b, binary), /changed/);
  },
);

test(
  "IndexedDB persists across Chrome workers and page reloads",
  {
    skip: !process.env.PLAYWRIGHT_CORE || !process.env.CHROME,
    timeout: 30000,
  },
  async (t) => {
    const { chromium } = createRequire(
      join(process.env.PLAYWRIGHT_CORE, "package.json"),
    )("playwright-core");
    const browser = await chromium.launch({
      executablePath: process.env.CHROME,
    });
    t.after(() => browser.close());
    const page = await browser.newPage();
    const module = await readFile(
      new URL("../compiler-store.mjs", import.meta.url),
    );
    const worker = `
    import { openCompilerStore } from "./compiler-store.mjs";
    self.onmessage = async ({ data }) => {
      const store = await openCompilerStore({ maxBytes: 6 });
      const results = [];
      for (const [op, key, bytes] of data) {
        if (op === "put") await store.put(key, Uint8Array.from(bytes));
        if (op === "get") results.push(Array.from(await store.get(key) ?? []));
        if (op === "clear") await store.clear();
      }
      postMessage(results);
    };
  `;
    await page.route("http://127.0.0.1/**", (route) => {
      const path = new URL(route.request().url()).pathname;
      if (path === "/")
        return route.fulfill({
          contentType: "text/html",
          body: "<!doctype html>",
        });
      return route.fulfill({
        contentType: "text/javascript",
        body: path === "/worker.mjs" ? worker : module,
      });
    });
    const run = (...commands) =>
      page.evaluate(async (commands) => {
        const worker = new Worker("/worker.mjs", { type: "module" });
        try {
          return await new Promise((resolve, reject) => {
            worker.onmessage = (e) => resolve(e.data);
            worker.onerror = (e) => reject(Error(e.message));
            worker.postMessage(commands);
          });
        } finally {
          worker.terminate();
        }
      }, commands);
    await page.goto("http://127.0.0.1/");
    const value = [...binary];
    await Promise.all([run(["put", a, value]), run(["put", b, value])]);
    await page.reload();
    assert.deepEqual(
      await run(
        ["get", b],
        ["get", a],
        ["put", c, value],
        ["get", a],
        ["get", b],
        ["get", c],
      ),
      [value, value, value, [], value],
    );
    await run(["clear"]);
    assert.deepEqual(await run(["get", a], ["get", c]), [[], []]);
  },
);
