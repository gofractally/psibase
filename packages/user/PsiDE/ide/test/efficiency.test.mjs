import assert from "node:assert/strict";
import { test } from "node:test";
import { DataMeter, fromScenarios, feedback } from "../efficiency.mjs";
import { execute } from "../sdk/test-chain.mjs";

test("measures PSSZ bodies independently of proof bytes, event fan-out and database IO",async()=>{
  const scenario=await execute(null);
  assert.equal(scenario.nativeParity,true);
  assert.equal(scenario.efficiency.length,scenario.results.length);
  const purchase=scenario.efficiency[5];
  assert.equal(purchase.transactionBytes,383);
  assert.deepEqual(purchase.actions.map(([,size])=>size),[5,81,34,6,52]);
  assert.equal(purchase.rows.tickets.rowsWritten>0,true);
  assert(purchase.rows.tickets.rowsRead>0);
  assert.equal(scenario.efficiency[19].proofBytes,97);
  for(const [i,result] of scenario.results.entries()){
    if(result.refused) assert.deepEqual(scenario.efficiency[i].uiEvents,{});
  }
  const r=fromScenarios(scenario);
  assert.equal(r.totals.queries,13);
  assert.equal(r.totals.rejected,14);
  assert(r.totals.requestBytes && r.totals.responseBytes);
  assert.equal(r.totals.eventDeliveries,0);
  assert.equal(feedback(r).totals.argumentBytes,r.totals.argumentBytes);
  assert.equal(fromScenarios({results:[]}),undefined);
});
test("only consecutive identical payloads of one subscription count as repeats",()=>{
  const meter=new DataMeter();
  const bytes=Uint8Array.of(19,28,37);
  meter.live(1,bytes); meter.live(2,bytes); meter.live(1,bytes);
  meter.stop(1); meter.live(1,bytes);
  const old=meter.report("Interactive preview");
  assert.equal(old.totals.repeatedBytes,3);
  meter.forgetAnswers(); meter.live(2,bytes);
  assert.equal(old.totals.liveAnswers,4);
  meter.delivery(bytes); meter.delivery(bytes);
  const r=meter.report("Interactive preview");
  assert.equal(r.totals.liveAnswers,5);
  assert.equal(r.totals.repeatedAnswers,1);
  assert.equal(r.totals.deliveryBytes,6);
  assert(!JSON.stringify(r).includes("19,28,37"));
  assert(!("previous" in r));
});
