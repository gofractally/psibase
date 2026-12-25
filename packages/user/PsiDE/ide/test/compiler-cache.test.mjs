import test from "node:test";
import assert from "node:assert/strict";
import { compilerCache } from "../compiler-cache.mjs";

const sdk = "a".repeat(64);
const bytes = (text) => new TextEncoder().encode(text);
function memory() {
  const log = [];
  const records = new Map();
  const open = () => ({
    get: (id) => records.get(id),
    put: (id, data) => records.set(id, data),
    clear: () => records.clear(),
  });
  return {
    log,
    records,
    cache: (options = {}, store = open) =>
      compilerCache({ sdk, ...options }, (line) => log.push(line), store),
  };
}

test("clean builds and builds without a verified SDK never open a store", async () => {
  let opens = 0;
  const open = () => {
    ++opens;
  };
  const { cache } = memory();
  for (const opts of [{ clean: true }, { sdk: null }, { sdk: "fake" }])
    assert.equal(await cache(opts, open), undefined);
  assert.equal(opens, 0);
});

test("cache keys bind the SDK, recipe and bytes, and reject swapped or damaged objects", async () => {
  const { cache, records } = memory();
  let calls = 0;
  const build = async (options, kind = "rust", text = "src") =>
    (await cache(options)).run("service", [kind], bytes(text), () =>
      Uint8Array.of(++calls),
    );
  assert.deepEqual(await build(), await build());
  assert.equal(calls, 1);
  await build({ sdk: "b".repeat(64) });
  await build({}, "cpp");
  await build({}, "rust", "edited");
  assert.equal(calls, 4);
  const [a, b] = [...records.keys()];
  records.set(a, records.get(b));
  await build();
  records.get(a)[32] ^= 1;
  await build();
  assert.equal(calls, 6);
  await build({ clearCache: true });
  assert.equal(calls, 7);
  assert.equal(records.size, 1);
});

test("storage failures preserve the compiler result and compiler errors propagate", async () => {
  const { cache } = memory();
  const fail = () => {
    throw Error("unavailable");
  };
  assert.equal(await cache({}, fail), undefined);
  for (const store of [{ get: fail }, { get: () => undefined, put: fail }]) {
    const c = await cache({}, () => store);
    const result = await c.run("link", ["link"], bytes("src"), () =>
      bytes("ok"),
    );
    assert.deepEqual(result, bytes("ok"));
  }
  const c = await cache();
  await assert.rejects(
    c.run("link", ["link"], bytes("src"), fail),
    /unavailable/,
  );
  assert.deepEqual(
    await c.run("link", ["link"], bytes("src"), () => bytes("retry")),
    bytes("retry"),
  );
});

function rustFixture() {
  const entries = new Map();
  const fs = {
    entries,
    writeFile: (path, data) => entries.set(path, { kind: "file", data }),
    readFile: (path) => entries.get(path)?.data,
  };
  const root = "/work/App",
    entry = root + "/lib.rs",
    output = "/out/libapp.rlib";
  const args = [
    "rustc",
    "--extern",
    "a=/out/liba.rlib",
    "-Clink-arg=/out/x.o",
    entry,
    "-o",
    output,
  ];
  const step = { fs, root, entry, output, args, env: ["MODE=1"], name: "app" };
  const write = (path, text) => fs.writeFile(path, bytes(text));
  write(entry, "mod x;");
  write(root + "/x.rs", 'include_bytes!("schema.bin")');
  write(root + "/schema.bin", "");
  write(root + "/unrelated.rs", "unused");
  write("/out/liba.rlib", "a");
  write("/out/x.o", "b");
  write("/out/other", "size");
  return { fs, step, write };
}

test("a rustc hit restores a fresh VFS and tracks includes, generated schemas, stats, externs, paths, flags and env", async () => {
  const { cache, log } = memory();
  let calls = 0;
  const run = async (fixture, hit) => {
    const { fs, step } = fixture;
    fs.entries.delete(step.output);
    const before = calls;
    const result = await (
      await cache()
    ).rustc(step, () => {
      ++calls;
      fs.readFile(step.root + "/x.rs");
      fs.readFile(step.root + "/schema.bin");
      const other = fs.entries.get("/out/other");
      other.statOnly = true;
      const size = other.data.length;
      delete other.statOnly;
      fs.writeFile(step.output, Uint8Array.of(calls, size));
      return fs.readFile(step.output);
    });
    assert.equal(calls, before + (hit ? 0 : 1), log.at(-1));
    assert.deepEqual(fs.readFile(step.output), result);
  };
  await run(rustFixture(), false);
  const f = rustFixture();
  await run(f, true);
  f.write("/work/App/unrelated.rs", "changed but never read");
  await run(f, true);
  f.write("/work/App/schema.bin", "generated");
  await run(f, false);
  await run(f, true);
  f.write("/work/App/schema.bin", "");
  await run(f, true);
  f.write("/out/other", "same");
  await run(f, true);
  for (const [path, text] of [
    ["/out/other", "longer"],
    ["/work/App/x.rs", "changed"],
    ["/out/x.o", "c"],
    ["/out/liba.rlib", "d"],
    ["/work/App/optional.rs", "new path"],
  ]) {
    f.write(path, text);
    await run(f, false);
  }
  f.step.env[0] = "MODE=2";
  await run(f, false);
  f.step.args.push("--cfg", "extra");
  await run(f, false);
  await run(f, true);
});

test("rustc failures restore observed files and never publish a partial result", async () => {
  const { cache, records } = memory();
  const { fs, step } = rustFixture();
  const c = await cache();
  await assert.rejects(
    c.rustc(step, () => {
      fs.readFile(step.entry);
      fs.writeFile(step.output, bytes("interrupted"));
      throw Error("compile failed");
    }),
    /compile failed/,
  );
  assert.equal(records.size, 0);
  assert.equal(
    Object.getOwnPropertyDescriptor(fs.entries.get(step.entry), "data")
      .writable,
    true,
  );
});
