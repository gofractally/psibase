import test from "node:test";
import assert from "node:assert/strict";
import { buildThreads, cliThreadLimit, schedule, threadLimit } from "../build-jobs.mjs";

test("build concurrency respects manual settings and conservative device hints", () => {
  assert.equal(threadLimit("auto", {}), 1);
  assert.equal(threadLimit("auto", {hardwareConcurrency:16, deviceMemory:2}), 1);
  assert.equal(threadLimit("auto", {hardwareConcurrency:12, userAgent:"Mobile"}), 1);
  assert.equal(threadLimit("auto", {hardwareConcurrency:8}), 2);
  assert.equal(threadLimit("auto", {hardwareConcurrency:8, deviceMemory:8}), 3);
  for (const x of [1,2,3,4]) assert.equal(threadLimit(String(x), {}), x);
  for (const x of ["8", "0", -2, 2.2, "2e3"]) assert.equal(threadLimit(x, {}), 1);
});

test("the dependency graph gates dispatch, caps workers and preserves output order", async () => {
  const edges = { rpc:["service"], schema:["rpc","plugin"], plugin:["api"] };
  const order = ["schema","service","rpc","plugin","api","independent"];
  for (const width of [1,2,3]) {
    const done = new Set();
    let live = 0, peak = 0;
    const results = await schedule(order,width,k=>edges[k] ?? [],async name=>{
      peak=Math.max(peak,++live);
      for(const required of edges[name] ?? []) assert.ok(done.has(required));
      await new Promise(resolve=>setTimeout(resolve,name === "service" ? 16 : 1));
      done.add(name);
      --live;
      return name;
    });
    assert.deepEqual(results,order);
    assert.equal(peak,width);
  }
});

test("cycles and failures never release dependent jobs",async () => {
  let ran = false;
  await assert.rejects(schedule(["a","b"],2,x=>[x==="a"?"b":"a"],()=>{ran=true;}),/cycle/);
  await assert.rejects(schedule(["a","b"],2,x=>x==="b"?["a"]:[],x=>{
    if(x==="a")throw Error("expected compiler failure");
    ran=true;
  }),/expected compiler failure/);
  assert.equal(ran,false);
});

test("CLI limits preserve two-digit overrides independently of browser settings", async () => {
  for (const n of [1, 2, 4, 8, 12, 18, 256]) assert.equal(cliThreadLimit(String(n)), n);
  for (const n of [undefined, "", "0", -1, 257, "1.1", "2e2"]) assert.equal(cliThreadLimit(n), 1);
  const before = process.env.PSIDE_BUILD_THREADS;
  try {
    process.env.PSIDE_BUILD_THREADS = "18";
    assert.equal(buildThreads(), 18);
    const inputs = Array.from({length:24}, (_, i) => i);
    let running = 0, peak = 0;
    const results = await schedule(inputs, buildThreads(), () => [], async i => {
      peak = Math.max(peak, ++running);
      await Promise.resolve();
      --running;
      return i;
    });
    assert.deepEqual(results, inputs);
    assert.equal(peak, 18);
  } finally {
    if (before === undefined) delete process.env.PSIDE_BUILD_THREADS;
    else process.env.PSIDE_BUILD_THREADS = before;
  }
});

test("only the regenerated API blocks the client targets", async () => {
  const targets = ["api", "service", "query", "verifier", "plugin", "cli"];
  const completed = new Set();
  const output = await schedule(targets, 18, name =>
    ["plugin", "cli"].includes(name) ? ["api"] : [], async name => {
    if (name === "api") await new Promise(resolve => setTimeout(resolve, 5));
    if (["plugin", "cli"].includes(name)) assert(completed.has("api"));
    if (["service", "query", "verifier"].includes(name)) assert(!completed.has("api"));
    completed.add(name);
    return name;
  });
  assert.deepEqual(output, targets);
});
