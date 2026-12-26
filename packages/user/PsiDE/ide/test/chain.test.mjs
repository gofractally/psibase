import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { execute } from "../sdk/test-chain.mjs";
const load = name => readFile(new URL(name, import.meta.url), "utf8");
const suite = await load("../examples/tickets/tests/chain.json");
const branch = await load("../examples/tickets/tests/branch.chain.json");
const profiles = await load("profiles-chain.json");

test("the example and the compiled-in Tickets run have one execution report",async()=>{
  const report=await execute(null);
  assert.equal(report.ok,true);
  assert.equal(report.nativeParity,true);
  assert.equal(report.results.length,22);
  assert.equal(report.services.length,11);
  assert.equal(report.events,59);
  assert.equal(report.results.filter(s=>s.refused).length,14);
  assert.equal(report.results.reduce((n,s)=>n+s.changes,0),97);
  assert.equal(report.results.reduce((n,s)=>n+s.queries,0),13);
  assert.deepEqual(await execute(suite),report);
});
test("a fork restores state, reads PQL and advances the pending clock",async()=>{
  const result=await execute(branch);
  assert.equal(result.ok,true);
  assert.equal(result.nativeParity,false);
  assert.deepEqual(result.results[4].answer,{roster:[{account:"door"}]});
  assert.deepEqual(result.results[6].answer,{roster:[]});
  const edited=JSON.parse(branch);
  const start=edited.steps[0].actions[0].args.starts;
  assert.equal(result.clock,start+edited.steps.find(step=>step.advance).advance);
  assert.match(result.results.at(-1).refused,/sales are closed/);
  edited.steps[6].equals.roster.push({account:"door"});
  assert.equal((await execute(JSON.stringify(edited))).ok,false);
});
test("deploy an extra service into only this run, reject bad hashes and protected names",async()=>{
  const report=await execute(profiles);
  assert.equal(report.ok,true);
  assert.equal(report.services.at(-1).account,"profiles");
  assert.equal(report.results[0].changes,1);
  assert.equal(Buffer.from(report.results[1].returns[0],"hex").toString(),"https://alice.example");
  const edited=JSON.parse(profiles);
  edited.install[0].sha256="0".repeat(64);
  await assert.rejects(execute(JSON.stringify(edited)),/hash/);
  edited.install[0].account="db";
  await assert.rejects(execute(JSON.stringify(edited)),/new, non-empty/);
  assert.equal((await execute(branch)).services.length,11);
});
test("bad scripts cannot silently run the reference",async()=>{
  await assert.rejects(execute(""),/empty/);
  await assert.rejects(execute("{}"),/suite|steps/);
  await assert.rejects(execute(suite.replace('"title"', '"titel"')),/titel/);
  await assert.rejects(execute(suite.replace(/"kit": "[a-f0-9]+"/,'"kit": "other"')),/different network/);
});
