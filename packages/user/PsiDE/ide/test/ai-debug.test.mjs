import assert from "node:assert/strict";
import test from "node:test";
import {
  agentContext,
  agentDebugger,
  runAgent,
  toolPrompt,
} from "../ai-workspace.mjs";
import { providerTools, functionReply } from "../ai-tools.mjs";
const path = "services/room.rs";
const tree = new Map([[path, new TextEncoder().encode("fn listing() {}\n")]]);
const signal = new AbortController().signal;
const launch = {
  action: "launch",
  path,
  method: "listing",
  args: "[2,3]",
  breakpoints: [{ path, line: 1 }],
};
const index = (debug) => ({ debug, items: [], names: [], chain: true });
const context = (i) => agentContext(tree, "Inspect the caller", i);
const paused = {
  state: "paused",
  mode: "Test chain · execution trace",
  frames: [
    {
      name: "listing",
      path,
      line: 1,
      locals: [{ name: "price", type: "u64", value: 32n }],
    },
    {
      name: "caller",
      path,
      line: 4,
      locals: Array.from({ length: 64 }, (_, i) => ({
        name: "arg" + i,
        value: i,
      })),
    },
  ],
};

test("debug tool is opt-in and rejects injected arguments and invalid breakpoints", () => {
  const plain = providerTools(toolPrompt(context(index()), []));
  assert(!plain.some((t) => t.name === "debug"));
  const tools = providerTools(toolPrompt(context(index(true)), []));
  assert(tools.some((t) => t.name === "debug"));
  const reply = (a) => functionReply("debug", JSON.stringify(a), tools);
  assert.deepEqual(JSON.parse(reply(launch)), { tool: "debug", ...launch });
  for (const bad of [
    { action: "eval" },
    { action: "inspect", frame: -1 },
    { ...launch, expression: "run()" },
    { ...launch, breakpoints: [{ line: 0, path }] },
    { ...launch, breakpoints: [{ line: 1, path, code: "run()" }] },
  ])
    assert.equal(reply(bad), undefined);
});

test("draft debugger gives bounded stack and locals without reexecuting inspection", async () => {
  const calls = [];
  let disposed = 0;
  const debug = agentDebugger({
    run: async (_, a) => {
      calls.push(a);
      return paused;
    },
    dispose() {
      disposed++;
    },
  });
  const first = await debug.run(tree, launch, signal);
  assert.deepEqual(calls[0].args, [2, 3]);
  assert.equal(first.locals[0].value, "32");
  assert.equal(first.depth, 2);
  assert.equal(first.frames[0].locals, undefined);
  const view = await debug.run(
    tree,
    { action: "inspect", frame: 1, offset: 16 },
    signal,
  );
  assert.equal(view.locals.length, 16);
  assert.equal(view.locals[0].name, "arg16");
  assert.equal(view.count, 64);
  const single = await debug.run(
    tree,
    { action: "inspect", frame: 1, name: "arg60" },
    signal,
  );
  assert.deepEqual(single.locals, [{ name: "arg60", value: 60 }]);
  assert.equal(calls.length, 1);
  await debug.run(tree, { action: "stepOver" }, signal);
  assert.deepEqual(calls.at(-1).breakpoints, launch.breakpoints);
  await debug.run(tree, { action: "breakpoints", breakpoints: [] }, signal);
  for (const action of ["stepInto", "stepOut", "stepBack", "continue"]) {
    await debug.run(tree, { action }, signal);
    assert.deepEqual(calls.at(-1), { action, breakpoints: [] });
  }
  await assert.rejects(
    debug.run(new Map(tree), { action: "inspect" }, signal),
    /this revision/,
  );
  await debug.run(tree, { ...launch, steps: '[{"action":"status"}]' }, signal);
  assert.deepEqual(calls.at(-1).steps, [{ action: "status" }]);
  assert.equal(calls.at(-1).args, undefined);
  assert.deepEqual(await debug.run(tree, { action: "stop" }, signal), {
    state: "stopped",
  });
  assert(disposed > 0);
  await assert.rejects(
    debug.run(tree, { action: "continue" }, signal),
    /this revision/,
  );
});

test("agent guard confines debug reads to draft sources and withholds credentials", async () => {
  let runs = 0;
  const engine = {
    run: async () => {
      runs++;
      return { ...paused, note: "Bearer " + "x".repeat(24) };
    },
  };
  const debug = agentDebugger(engine);
  for (const bad of [
    { ...launch, path: "../host.rs" },
    { ...launch, path: "absent.cc" },
    { ...launch, breakpoints: [{ path, line: -1 }] },
    { ...launch, steps: [] },
    { ...launch, action: "replace" },
  ])
    await assert.rejects(debug.run(tree, bad, signal));
  assert.equal(runs, 0);
  await assert.rejects(debug.run(tree, launch, signal), /credentials/);
  assert.equal(runs, 1);
});

test("agent loop delivers source stops and caller inspection to the next model turn", async () => {
  const i = index({ run: async () => paused });
  const requests = [
    { tool: "debug", ...launch },
    { tool: "debug", action: "inspect", frame: 1, name: "arg21" },
    { tool: "answer", message: "Inspected" },
  ];
  const result = await runAgent({
    context: context(i),
    index: i,
    tree,
    signal,
    progress() {},
    ask: async (prompt) => {
      if (requests.length === 1) assert.match(prompt, /arg21/);
      return JSON.stringify(requests.shift());
    },
  });
  assert.equal(result.message, "Inspected");
  assert.equal(JSON.parse(result.events[1].result).locals[0].value, 21);
});
