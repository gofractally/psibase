// No node, files, signed credentials or network calls. Exercise the same guard
// the installer uses with literal Files CLI output and synthetic read results.
import test from "node:test";
import assert from "node:assert/strict";
import {confirmUpload} from "./deploy.mjs";

const cid = "bafybeihjuupif7vshddgartak3hvvrlulm2p4sm3hjglcy54q46z5yeboi";
const other = cid.slice(0,-1) + "e";
const account = "pside", folder = "/local-81a90099147b1e389a2f0dcf", stage = "/private/QA Data/release/app";
const plan = stage + ": 31 files, 5707287 bytes, folder id " + cid;
const written = "Uploaded. " + account + folder + " is now folder " + cid;
const idle = account + folder + " is this folder already: nothing to do";
const response = receipt => [plan,"to upload (nothing is sent yet): 0 of 45 chunks",receipt,""].join("\r\n");
const fresh = response(written);
const noOp = response(idle);

function simulate(outputs, reads, platform="pside") {
  let calls=0,queries=0;
  const result=confirmUpload({
    account, folder, stage, count:31, bytes:5707287, platform, onLog:()=>{},
    upload: async()=>{assert(calls<2);return outputs[calls++];},
    lookup: async()=>{assert(queries<reads.length);return reads[queries++];},
  });
  return {result, counts:()=>[calls,queries]};
}

test("ordinary and duplicate uploads need only one receipt",async()=>{
  for (const output of [fresh,noOp]) {
    const run=simulate([output],[cid]);
    assert.equal(await run.result,cid);
    assert.deepEqual(run.counts(),[1,1]);
  }
});
test("one idempotent confirmation of an incomplete native receipt",async()=>{
  for (const output of [plan, written, "", fresh+"additional CLI progress\n","progress\n"+fresh]) {
    const run=simulate([output,noOp],[cid,cid]);
    assert.equal(await run.result,cid);
    assert.deepEqual(run.counts(),[2,2]);
  }
});
test("never accept contradictory content or rewrite a staged app",async()=>{
  for (const [first,second,reads] of [
    [written,noOp,[other]], [plan,noOp,[other]], [plan,noOp,[cid,other]], [plan,noOp.replace(cid,other),[cid]],
    [plan,fresh,[cid]], [plan,plan,[cid]], [fresh.replace(cid,other),noOp,[cid]],
    [response(written.replace(cid,other)),noOp,[cid]], [fresh,noOp,[other]],
    [plan.replace("31 files","30 files"),noOp,[cid]],
    [response(idle.replace(account,"ai")),noOp,[cid]],
    [plan+"\n"+plan.replace(cid,other),noOp,[cid]],
  ]) {
    const run=simulate([first,second],reads);
    await assert.rejects(run.result,/differs from the local folder/);
    assert(run.counts()[0]<=2);
  }
});
test("a user build never gets the packaged retry even at the same account",async()=>{
  for (const platform of [null, "ai"]) {
    const run=simulate([plan,noOp],[cid],platform);
    await assert.rejects(run.result,/receipt differs/);
    assert.deepEqual(run.counts(),[1,0]);
  }
});
test("missing read view may catch up, wrong read view never gets retried",async()=>{
  const run=simulate([fresh],[null,cid]);
  assert.equal(await run.result,cid);
  assert.deepEqual(run.counts(),[1,2]);
  const mismatch=simulate([fresh],[other,cid]);
  await assert.rejects(mismatch.result,/staged release differs/);
  assert.deepEqual(mismatch.counts(),[1,1]);
});
