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

import {reflectedServices} from "./deploy.mjs";

function selfBuild(app = "git", account = "localgit") {
  const source = {selfHost: {app, format: 1}};
  const code = {"server/service.wasm": "", "server/query.wasm": "+1"};
  const files = new Map();
  const json = (name, data) => files.set(name, Buffer.from(JSON.stringify(data)));
  json("source/pside.lock", {profile: "pside-self"});
  for (const [file, suffix] of Object.entries(code)) {
    const schema = {service: account + suffix, types: {types: []}, actions: suffix ? {serveSys: {}} : {}};
    files.set(file, Buffer.from([0,97,115,109,1,0,0,0]));
    json(file.replace(".wasm", ".schema.json"), schema);
    json("schema/" + schema.service + ".json", schema);
  }
  return {files, source, code, json, read: () => reflectedServices(files, source, account, code)};
}

test("only the two compiler-reflected service recipes may use detached schemas", () => {
  for (const [app, account] of [["git", "localgit"], ["appstore", "appstore"]]) {
    const build = selfBuild(app, account);
    assert.deepEqual([...build.read().values()].map(x => x.schema.service), [account, account + "+1"]);
    delete build.source.selfHost;
    assert.equal(build.read(), null);
  }
  assert.throws(selfBuild("appstore", "localstore").read);
  assert.equal(selfBuild("github").read(), null);
});

test("reject mismatched identities, schemas, profiles, flags and extra modules", () => {
  for (const mutate of [
    b => b.json("source/pside.lock", {profile:"web"}),
    b => b.code["server/query.wasm"] = "+2",
    b => b.files.delete("server/query.wasm"),
    b => b.files.set("server/other.wasm", b.files.get("server/query.wasm")),
    b => b.json("schema/localgit.json", {service:"localgit"}),
    b => b.json("server/query.schema.json", {service:"vault"}),
    ...[{service:"vault"}, {flags:["isVerify"]}, {actions:{}}].map(change => b => {
      const schema = {...JSON.parse(b.files.get("schema/localgit+1.json")), ...change};
      b.json("server/query.schema.json", schema);
      b.json("schema/localgit+1.json", schema);
    }),
  ]) {
    const build = selfBuild();
    mutate(build);
    assert.throws(build.read);
  }
});

import {installation, moduleStem} from "./deploy.mjs";

test("use the project name for code files, including the last index service", () => {
  assert.deepEqual([0,1,2,254,255].map(n => moduleStem("catalog",n)),
    ["catalog","catalog-query","catalog-index1","catalog-index253","catalog-validate"]);
  for (const reserved of ["service","query","index13","validate","nodelocal"])
    assert.equal(moduleStem(reserved,0),"app-"+reserved);
  assert.equal(new Set(Array.from({length:256}, (_,n) => moduleStem("catalog",n))).size,256);
});

test("use SDK activation for both types of install, with a listing last only on request", () => {
  const module = {service:account, schema:{service:account}, sub:0, target:"server/pside.wasm", digest:"00".repeat(32)};
  const activation = {sender:account, service:"ipfs", method:"followEntry", data:{}};
  const plan = {
    account, modules:[module], card:{title:"A catalog", summary:"Source releases",category:"developer"},
    installationActions: (...args) => {
      assert.deepEqual(args,[account,folder,cid,[]]);
      return [activation];
    }
  };
  const direct = installation(plan,folder,cid,[],false);
  assert.deepEqual(direct.map(x => x.method),["authCode","deploy","setSchema","followEntry"]);
  assert.deepEqual(direct.at(-1),activation);
  assert.equal(direct[1].data.site,false);
  const listed = installation(plan,folder,cid,[],true);
  assert.deepEqual(listed.slice(0,-1),direct);
  assert.deepEqual(listed.at(-1),{sender:account,service:"appstore",method:"list",
    data:{folder:"/site",name:"A catalog",line:"Source releases",category:"developer"}});
});
