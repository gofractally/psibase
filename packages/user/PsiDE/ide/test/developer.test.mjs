import assert from "node:assert/strict";
import test from "node:test";
import { displayFile, releaseAddress, releaseDetails } from "../developer.mjs";
import { forkIssue, forkRelease } from "../developer-view.mjs";
import { checkout } from "../git.mjs";
import { releaseIdentity } from "../release-git.mjs";

const cid = "bafybei" + "a".repeat(52);
const prior = "bafybei" + "b".repeat(51) + "a";
const data = new TextEncoder(), decode = new TextDecoder();
const encode = (obj) => data.encode(JSON.stringify(obj));
function published(app, custom={}) {
  const source = {
    "source/pside.json":encode({entry:"app.mjs",selfHost:{format:1,app}}),
    "source/release/psibase.json":encode({account:app}),
    "source/app.mjs":data.encode("neverRun();"),
    "source/README.md":data.encode("Release notes"),
    "schema/app.json":encode({api:"yes"}),
    "server/service.schema.json":encode({api:"yes"}),
    "appstore/developer.json":encode({format:1,repository:{commit:"c".repeat(40)}}),
    ...custom,
  };
  return releaseDetails(app, {files:new Map(Object.entries(source)),cid,latest:cid,history:[
    {version:prior,label:"Older",source:"appstore"},{version:prior,label:"Forged",source:"publisher"}
  ]});
}
for(const app of ["github","git","pside"]) {
  test("fork "+app+" preserves its compiler target, original snapshot and Git ancestry",async()=>{
    const release=published(app), next="mine-"+app;
    release.manifest.snapshot=await releaseIdentity(release.source);
    const {gitRepo,files}=await forkRelease(release,next);
    const read=path=>JSON.parse(decode.decode(files.get(path)));
    assert.equal(read("pside.json").selfHost.app,app);
    assert.equal(read("release/psibase.json").account,next);
    assert.equal(gitRepo.history.length,2);
    assert.equal(gitRepo.history[1].oid,release.manifest.snapshot.head);
    assert.deepEqual(await checkout(gitRepo,gitRepo.history[1].oid),release.source);
    assert.deepEqual(await checkout(gitRepo),files);
    assert.equal(release.versions.length,2);
    assert.equal(release.versions[1].origin,"App Store");
    assert.equal(release.repository.commit,"c".repeat(40));
    assert.equal(release.docs[0],"source/README.md");
    assert.equal(release.schemas.length,2);
    release.source.set("app.mjs",data.encode("tampered"));
    await assert.rejects(forkRelease(release,next),/Git revision differs/);
  });
}
test("fork changes the structured manifest account and matching components only",async()=>{
  const release=published("demo",{"source/pside.json":encode({entry:"app.mjs",components:[
    {role:"ui",account:"demo",source:"app.mjs"},{role:"service",account:"other",source:"other.rs"}
  ]}),"source/psibase.json":encode({account:"demo"})});
  release.source.delete("release/psibase.json");
  const {files}=await forkRelease(release,"changed");
  assert.deepEqual(JSON.parse(decode.decode(files.get("pside.json"))).components.map(row=>row.account),["changed","other"]);
  assert.equal(JSON.parse(decode.decode(files.get("psibase.json"))).account,"changed");
  assert.equal(decode.decode(files.get("app.mjs")),"neverRun();");
});
test("hostile addresses and filesystem names cannot become a project",async()=>{
  for(const value of ["x-test","bad--name","https://host.test","../x","git\nquery","meta-",""])
    assert.throws(()=>releaseAddress(value,cid));
  assert.throws(()=>releaseAddress("pside","../../secret"));
  assert.deepEqual(releaseAddress("@git",cid),{account:"git",revision:cid});
  for(const name of ["../escape",".git/config","node_modules/readme","src/.env","a/key.pem","a\\b","__proto__"]){
    const release=published("git",{["source/"+name]:data.encode("test")});
    assert(forkIssue(release));
    await assert.rejects(forkRelease(release,"changed"));
  }
  await assert.rejects(forkRelease(published("git"),"git"),/different account/);
  const other=published("git",{"source/release/psibase.json":encode({account:"other"})});
  assert.match(forkIssue(other),/another app/);
  assert.match(displayFile(Uint8Array.of(255,0),"attack.js"),/Binary/);
});
test("retargets only the fork's own host and service guards",async()=>{
  const checks={
    git:["app.js",'location.hostname.startsWith("git.");home.hostname.slice(4)','location.hostname.startsWith("mygit.");home.hostname.slice(6)'],
    github:["app.js",'state.service !== "github";const url="https://github.com/"','state.service !== "mygithub";const url="https://github.com/"'],
    pside:["github-vault.mjs",'origin.hostname.startsWith("pside.");origin.hostname.slice(6);state?.service === "pside";dock.open("github","/")','origin.hostname.startsWith("mypside.");origin.hostname.slice(8);state?.service === "mypside";dock.open("github","/")'],
  };
  for(const [app,[file,before,after]] of Object.entries(checks)) {
    const release=published(app,{["source/ui/"+file]:data.encode(before)});
    const {files}=await forkRelease(release,"my"+app);
    assert.equal(decode.decode(files.get("ui/"+file)),after);
    assert.equal(decode.decode(release.source.get("ui/"+file)),before);
  }
});

test("fork keeps typed Home sessions and local repository namespaces on the new account", async () => {
  for (const [role, file, before, after] of [
    ["git","app.ts",'location.hostname.startsWith("git."); home.hostname.slice(4)', 'location.hostname.startsWith("mygit."); home.hostname.slice(6)'],
    ["git","install.ts",'home.hostname.slice(4)', 'home.hostname.slice(6)'],
    ["github","catalog.ts",'state.service === "github"; import type {Methods} from "@psibase/github"', 'state.service === "mygithub"; import type {Methods} from "@psibase/github"'],
    ["github","clone.ts",'path.textContent = "Local copy · github/" + input.value', 'path.textContent = "Local copy · mygithub/" + input.value'],
    ["pside","git-app.mts",'service !== "pside"; result?.name !== "pside/" + name; dock.open("git", "/")', 'service !== "mypside"; result?.name !== "mypside/" + name; dock.open("git", "/")'],
    ["pside","index.html",'<label>pside/<input id="git-create-name">', '<label>mypside/<input id="git-create-name">'],
  ]) {
    const path = "ui/" + file;
    const release = published(role, {["source/"+path]: data.encode(before)});
    const {files} = await forkRelease(release, "my" + role);
    assert.equal(decode.decode(files.get(path)), after);
    assert.equal(decode.decode(release.source.get(path)), before);
  }
});

import {releaseMethods, releaseTypes} from "../developer-reader.mjs";
test("release API combines raw service ABI, documentation, queries and clients",()=>{
  const ref = name => ({value:{Type:{type:name}}});
  const schema = {
    service:"git",
    types:{types:[
      {name:"@0",type:{value:{Object:{members:[{name:"key",type:ref("Key")}]}}}},
      {name:"Key",type:{value:{Int:{bits:32}}}}
    ]},
    actions:{register:{params:ref("@0"),result:ref("Key")}}
  };
  const release = published("git", {
    "schema/git.json":encode(schema),
    "server/service.schema.json":encode(schema),
    "source/service/src/lib.rs":data.encode("/// Attach this signing key.\n#[action]\nfn register(key: Key) {}"),
    "schema/client-api.json":encode({methods:[{name:"send",args:[],result:"String"}]}),
    "schema/schema.graphql":data.encode('type Query { "Look up a key" key(id: Int!): String }'),
  });
  const methods=releaseMethods(release);
  assert.deepEqual(methods.map(row=>row.name),["register","send","key"]);
  assert.equal(methods[0].description,"Attach this signing key.");
  assert.equal(methods[0].parameters[0].type,"Key");
  assert.equal(methods[2].parameters[0].type,"Int!");
  assert.equal(methods[2].result,"String");
  assert.equal(releaseTypes(release)[0].name,"Key");
});
test("recursive anonymous references fall back to raw schemas without hiding other APIs",()=>{
  const alias = {value:{Type:{type:"@0"}}};
  const release=published("git",{
    "schema/git.json":encode({service:"git",types:{types:[{name:"@0",type:alias}]},actions:{loop:{params:alias}}}),
    "schema/client-api.json":encode({methods:[{name:"safe",args:[],description:"<b>text only</b>"}]}),
  });
  assert.deepEqual(releaseMethods(release).map(row=>row.name),["safe"]);
});
