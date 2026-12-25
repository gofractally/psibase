// The Rust live_tests suite changes a real Tickets service and observes a
// changed rejection. Exercise the independent JS ↔ Wasm staging ABI here.
import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { createRuntime } from "../chain-runtime.mjs";
import { createLab } from "../live.mjs";

const sample = JSON.parse(
  await readFile(new URL("profiles-chain.json", import.meta.url), "utf8"),
).install[0];
const wasm = Buffer.from(sample.wasm, "hex");
const now = 1800000000;
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
const boot = (run, services) =>
  run("chain_live", JSON.stringify({ op: "boot", now, seed: false, services }));

test("a project needs its own application and query Wasm, bound in order", async () => {
  const run = await createRuntime();
  const app = "oakfund";
  const pair = [wasm, wasm];
  const install = (services) =>
    run("chain_live", JSON.stringify({ op: "boot", now, app, services }));
  assert.throws(() => run.stageServices([wasm], app), /both/);
  assert.throws(() => run.stageServices([...pair, wasm], app), /both/);
  run.stageServices(pair, app);
  assert.match(install([sha(wasm), "0".repeat(64)]).error, /hash mismatch/);
  assert.equal(install(pair.map(sha)).ok, false, "staged slots are consumed");
  run.stageServices(pair, app);
  const report = install(pair.map(sha));
  assert.equal(report.ok, true, report.error);
  assert.equal(report.app, app);
  assert.deepEqual(
    report.services.filter((s) => s.source === "project").map((s) => s.account),
    [app, app + "+1"],
  );
});

test("the local broker never registers projects on protected or partial channels", async () => {
  const start = (app, services) =>
    createLab(() => {}, wasm, false, services, app);
  for (const app of [
    "tokens",
    "supervisor",
    "home",
    "cli",
    "nft",
    "alice",
    "give+1",
  ])
    await assert.rejects(start(app), /reserved/);
  await assert.rejects(start("give"), /Rebuild both/);
  await assert.rejects(
    start("give", { give: wasm, tokens: wasm }),
    /Rebuild both/,
  );
  await assert.rejects(start("tickets", { tickets: wasm }), /three Tickets/);
});

test("only a complete hash-bound project set overrides the three Tickets slots", async () => {
  const run = await createRuntime();
  assert.throws(() => run.stageServices([wasm]), /three Tickets/);
  assert.throws(
    () => run.stageServices([new Uint8Array(7), wasm, wasm]),
    /size/,
  );
  const inputs = [wasm, wasm, wasm];
  const ids = inputs.map(sha);
  assert.equal(boot(run, ids).ok, false);
  run.stageServices(inputs);
  assert.match(
    boot(run, ["0".repeat(64), ...ids.slice(1)]).error,
    /hash mismatch/,
  );
  assert.equal(boot(run, ids).ok, false);
  run.stageServices(inputs);
  assert.match(boot(run).error, /complete hash/);
  // The test service implements the service ABI but no Tickets actions.
  // Seed is off so no overridden action needs to run to check activation.
  run.stageServices(inputs);
  const report = boot(run, ids);
  assert.equal(report.ok, true, report.error);
  const changed = report.services.filter((s) => s.source === "project");
  assert.deepEqual(changed.map((s) => s.account).sort(), [
    "tickets",
    "tickets+1",
    "verify-tkt",
  ]);
  for (const row of changed) {
    assert.equal(row.sha256, sample.sha256);
    assert.notEqual(row.kitSha256, row.sha256);
  }
  const reset = boot(run);
  assert.equal(reset.ok, true, reset.error);
  for (const row of changed) {
    const original = reset.services.find((s) => s.account === row.account);
    assert.equal(original.sha256, row.kitSha256);
    assert.equal(original.source, undefined);
  }
});

test("binary staging keeps custom sections larger than the JSON script buffer", async () => {
  const run = await createRuntime();
  const large = Buffer.concat([
    wasm,
    Buffer.from([0, 0x80, 0x80, 0x80, 1]),
    Buffer.alloc(2 << 20),
  ]);
  const inputs = [large, wasm, wasm];
  run.stageServices(inputs);
  const report = boot(run, inputs.map(sha));
  assert.equal(report.ok, true, report.error);
  const actual = report.services.find((s) => s.account === "tickets");
  assert.equal(actual.size, large.length);
  assert.equal(actual.sha256, sha(large));
  assert.throws(() => run("chain_live", " ".repeat(large.length)), /2 MiB/);
});

test("malformed Wasm is rejected even if its hash is supplied", async () => {
  const run = await createRuntime();
  const modules = [wasm, wasm, Buffer.from("bad code")];
  run.stageServices(modules);
  const result = boot(run, modules.map(sha));
  assert.equal(result.ok, false);
  assert.match(result.error, /verify-tkt/);
});
