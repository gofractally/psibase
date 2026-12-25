// From a prepared SDK, run: node test/debug-tickets.mjs [rust|cpp]
// Build the same Tickets project twice. Both runs go through the real
// debugger, Home supervisor, compiled client plugin and disposable chain.
import assert from "node:assert/strict";
import { join } from "node:path";
import { debugSession } from "../debug-session.mjs";
import { home, readTree } from "../host.mjs";

const languages =
  process.argv.length === 3 ? [process.argv[2]] : ["rust", "cpp"];
const example = await readTree(join(home, "examples/tickets"));
const decode = (bytes) => new TextDecoder().decode(bytes);
for (const language of languages) {
  assert(["rust", "cpp"].includes(language));
  const project = new Map(example);
  const manifest = JSON.parse(decode(project.get("pside.json")));
  manifest.implementation = language;
  project.set(
    "pside.json",
    new TextEncoder().encode(JSON.stringify(manifest, null, 2) + "\n"),
  );
  const { source: path } = manifest.components.find(
    (c) => c.role === "service" && c.language === language,
  );
  const line =
    decode(project.get(path))
      .split("\n")
      .findIndex((text) => text.includes("sale <= starts")) + 1;
  assert(line > 0, "Find the event capacity check in " + path);
  const now = Math.floor(Date.now() / 1000);
  const request = {
    action: "launch",
    user: "alice",
    path,
    method: "create",
    breakpoints: [{ path, line }],
    args: {
      title: "The Observatory",
      venue: "Hall",
      zone: "UTC",
      starts: now + 86400,
      ends: now + 90000,
      sale: now - 60,
      capacity: 17,
      prices: [{ token: 1, amount: "1000" }],
      brochure: "Hello",
    },
  };
  const session = await debugSession(project, request, console.log);
  const paused = await session.run(request);
  assert.equal(paused.reason, "breakpoint", JSON.stringify(paused.result));
  assert.equal(paused.frames[0].path, path);
  assert.equal(paused.frames[0].line, line);
  assert(paused.frames.length >= 2, "Expected a call stack");
  const capacity = paused.frames[0].locals.find((v) => v.name === "capacity");
  assert.equal(capacity?.value, "17");
  assert.equal(capacity.parameter, true);
  const local = (name) =>
    paused.frames[0].locals.find((v) => v.name === name)?.value;
  assert.equal(paused.frames[0].name, "create");
  assert.equal(local("title"), '"The Observatory"');
  assert.equal(local("venue"), '"Hall"');
  // Leave the breakpoint enabled across the nested call to now().
  const next = await session.run({ action: "stepOver" });
  assert(
    next.position > paused.position &&
      next.frames.length <= paused.frames.length,
  );
  const previous = await session.run({ action: "stepBack" });
  assert(previous.position < next.position);
  const done = await session.run({ action: "continue" });
  assert.equal(done.state, "finished");
  assert.equal(done.reason, "returned", JSON.stringify(done.result));
  assert.deepEqual(done.result.receipt.methods, ["tickets.create"]);
  assert.equal(done.result.reply.value, done.result.receipt.id);
  console.log(
    language,
    path + ":" + line,
    "capacity",
    capacity.value,
    "frames",
    paused.frames.length,
    "stops",
    paused.total,
    "receipt",
    done.result.receipt.id,
  );
}
