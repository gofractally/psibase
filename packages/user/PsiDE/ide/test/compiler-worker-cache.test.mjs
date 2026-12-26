import test from "node:test";
import assert from "node:assert/strict";
import { compilerCache, observeWorkerFiles } from "../compiler-cache.mjs";

const root = "/work/app";
const entry = root + "/lib.rs";
const schema = root + "/generated.bin";
const unused = root + "/other.rs";
const extern = "/out/libshared.rlib";
const candidate = "/out/other.rlib";
const output = "/out/libapp.rlib";
const encode = text => new TextEncoder().encode(text);

async function setup() {
  const entries = new Map();
  const fs = {
    entries,
    writeFile: (path, data) => entries.set(path, { kind: "file", data }),
  };
  const write = (path, text) => fs.writeFile(path, encode(text));
  write(entry, "mod app;");
  write(schema, "first");
  write(unused, "unreferenced");
  write(extern, "one");
  write(candidate, "abc");
  const args = ["rustc", "--extern", "shared=" + extern, entry, "-o", output];
  const step = { fs, root, args, env: [], entry, output, name: "app" };
  const store = new Map();
  const cache = await compilerCache({ sdk: "a".repeat(64) }, () => {}, () => ({
    get: key => store.get(key),
    put: (key, data) => store.set(key, data),
  }));
  return { fs, step, write, cache, store };
}

function stat(fs, path) {
  const file = fs.entries.get(path);
  file.statOnly = true;
  const size = file.data.byteLength;
  delete file.statOnly;
  return size;
}

test("serial and worker builds share precise dependency records across cache hits", async () => {
  const { fs, step, write, cache } = await setup();
  let calls = 0;
  function compile(job) {
    ++calls;
    stat(job, schema);
    const data = job.entries.get(schema).data;
    return Uint8Array.of(data[0], stat(job, candidate));
  }
  function run(worker) {
    fs.entries.delete(output);
    return cache.rustc(step, trace => {
      if (!worker) return compile(fs);
      // Mimic dispatch. Copy the entire job, but only hash the files it used.
      const inputs = [...fs.entries.keys()];
      const entries = new Map(inputs.map(path => [
        path, { kind: "file", data: trace.snapshot(path) },
      ]));
      const job = structuredClone({ entries });
      const finish = observeWorkerFiles(job, inputs);
      const result = compile(job);
      const { reads, stats } = finish();
      assert.deepEqual(reads, [schema]);
      assert.deepEqual(stats, [candidate]);
      assert(Object.getOwnPropertyDescriptor(job.entries.get(schema), "data").writable);
      trace.report(reads, stats);
      return result;
    });
  }
  const cold = await run(true);
  write(unused, "changed length, never read");
  write(candidate, "xyz");
  assert.deepEqual(await run(false), cold);
  assert.equal(calls, 1);
  write(schema, "other");
  const edited = await run(false);
  assert.notDeepEqual(edited, cold);
  assert.deepEqual(await run(true), edited);
  assert.equal(calls, 2);
  write(candidate, "longer");
  assert.notDeepEqual(await run(true), edited);
  assert.equal(calls, 3);
  write(extern, "two");
  await run(true);
  assert.equal(calls, 4);
});

test("a bad worker report never publishes a cache entry or leaves observers installed", async () => {
  const { fs, step, cache, store } = await setup();
  await assert.rejects(cache.rustc(step, trace => {
    trace.report([schema], ["/tmp/unknown"]);
  }), /Invalid compiler worker dependency report/);
  assert.equal(store.size, 0);
  assert.throws(() => observeWorkerFiles(fs, [entry, "/unknown"]), /Invalid compiler worker input/);
  for (const file of fs.entries.values())
    assert(Object.getOwnPropertyDescriptor(file, "data").writable);
});
