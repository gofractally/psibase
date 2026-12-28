import process from "node:process";
import assert from "node:assert/strict";
import test from "node:test";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readdirSync, readFileSync, writeFileSync, mkdirSync, rmSync, symlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";

const cli = resolve(process.env.PSIDE_CLI || "site/pside.mjs");
function run(cwd: string, ...args: string[]) {
  const proc = spawnSync(process.execPath, [cli, ...args], {cwd,encoding:"utf8",timeout:20000,env:{...process.env,OPENAI_API_KEY:""}});
  assert.ifError(proc.error);
  assert.equal(proc.signal,null,proc.stderr);
  return proc;
}
function scenario(files: Record<string,string>, assertions:(dir:string)=>void) {
  const dir=mkdtempSync(join(tmpdir(),"pside review "));
  try {
    for(const [path,text] of Object.entries({"pside.json":'{"name":"Manual","entry":"ui/main.ts","deployed":true}',...files})){
      mkdirSync(dirname(join(dir,path)),{recursive:true});
      writeFileSync(join(dir,path),text);
    }
    assertions(dir);
  } finally {rmSync(dir,{recursive:true,force:true})}
}
function report(dir:string,status:number,...args:string[]){
  const r=run(dir,"audit","--json",...args);
  assert.equal(r.status,status,r.stderr+' '+r.stdout.slice(0,600));
  assert.equal(r.stderr,"");
  return JSON.parse(r.stdout);
}

test("audit appears in root help and supports standalone help and coding standards",()=>{
  scenario({},dir=>{
    assert.match(run(dir,"--help").stdout,/pside audit/);
    assert.match(run(dir,"audit","-h").stdout,/--migrate-deployed/);
    assert.match(run(dir,"audit","--help").stdout,/Exit codes/);
    const data=report(dir,0,"--standards");
    assert.ok(Array.isArray(data.standards)&&data.standards.length>=6);
    const plain=run(dir,"audit","--standards");
    assert.equal(plain.status,0,plain.stderr);
    for(const {title,why} of data.standards) {
      assert.ok(typeof title === "string" && !!title && plain.stdout.includes(title));
      assert.ok(typeof why === "string" && !!why && plain.stdout.includes(why));
    }
  });
});
test("default directory and explicit directory work without writes or source execution",()=>{
  const source="throw Error('this must never execute');";
  scenario({"ui/main.ts":source},dir=>{
    const snapshot=()=>readdirSync(dir,{recursive:true}).sort();
    const before=snapshot();
    const data=report(dir,0);
    assert.equal(data.checked,1);
    assert.equal(data.blocking,0);
    assert.equal(data.count,0);
    assert.deepEqual(snapshot(),before);
    assert.equal(readFileSync(join(dir,"ui/main.ts"),"utf8"),source);
    const r=run(tmpdir(),"audit",dir);
    assert.equal(r.status,0,r.stderr);
    assert.match(r.stdout,/1 checked/);
    assert.doesNotMatch(r.stdout,/never execute/);
  });
});
test("critical source findings have precise locations and reasons in both formats",()=>{
  scenario({"services/notes.rs":"// note\nlet raw = serde_json::to_string(&PRIVATE_FIELD)?;", "ui/view.jsx":"export const View = () => <section />;"},dir=>{
    const result=report(dir,1);
    assert.ok(result.blocking>=2);
    const plain=run(dir,"audit");
    assert.equal(plain.status,1);
    assert.match(plain.stdout,/services\/notes.rs:2/);
    assert.match(plain.stdout,/typescript-required/);
    assert.match(plain.stdout,/json-service/);
    assert.doesNotMatch(plain.stdout,/PRIVATE_FIELD/);
    for(const finding of result.findings) {
      assert.ok(typeof finding.why === "string" && !!finding.why && plain.stdout.includes(finding.why));
      assert.ok(plain.stdout.includes(finding.message));
    }
  });
});
test("C++ Unicode validation leaves real JSON readers visible to the audit", () => {
  const decoder = "rapidjson::MemoryStream input(ptr, size); rapidjson::UTF8<>::Decode(input, &cp);";
  scenario({"services/check.cpp":decoder}, dir => {
    assert.equal(report(dir, 0).count, 0);
    writeFileSync(join(dir, "services/check.cpp"),
      decoder + " rapidjson::Document doc; doc.ParseStream(input);\nrapidjson::Reader reader;");
    const result = report(dir, 1);
    assert.deepEqual(result.findings.filter((hit: {rule:string}) => hit.rule === "json-service")
      .map((hit: {line:number}) => hit.line), [1, 2]);
  });
});
test("warning-only audit exits cleanly and migration requires explicit opt-in",()=>{
  scenario({"ui/main.ts":"localStorage.setItem(k,JSON.stringify(store));"},dir=>{
    const ordinary=report(dir,0);
    assert.equal(ordinary.count,1);
    assert.match(ordinary.findings[0].message,/Do not add a legacy reader/);
    const deployed=report(dir,0,"--migrate-deployed");
    assert.match(deployed.findings[0].message,/temporary reader/);
  });
});
test("partial, empty and malformed scans return 2 with JSON-safe output",()=>{
  scenario({},dir=>{
    assert.equal(report(dir,2).checked,0);
    for(const args of [["--invalid"],["a","b"],["--standards","--migrate-deployed"],["--standards",dir],["--","missing"]]) {
      const {error}=report(dir,2,...args);
      assert.ok(typeof error==="string"&&!!error);
    }
    writeFileSync(join(dir,"pside.json"),"{");
    assert.ok(report(dir,2).error);
    rmSync(join(dir,"pside.json"));
    assert.match(report(dir,2).error,/pside.json/);
  });
  scenario({"ui/main.ts":"export const status = 1;", "ui/oversize.ts":" ".repeat(524289)},dir=>{
    assert.equal(report(dir,2).skipped,1);
    symlinkSync(join(dir,"ui/main.ts"),join(dir,"ui/linked.ts"));
    assert.match(report(dir,2).error,/Links|links/);
  });
});
test("full audit visits beyond the worker's 64 files",()=>{
  scenario(Object.fromEntries(Array.from({length:70},(_,i)=>["ui/item"+i+".ts","export const count=0;"])),dir=>{
    const r=report(dir,0);
    assert.equal(r.checked,70);
    assert.equal(r.skipped,0);
  });
});

test("built CLI serves the editor, its auditor and the compressed SDK on loopback", async () => {
  const { pathToFileURL } = await import("node:url");
  const { serve } = await import(pathToFileURL(join(dirname(cli), "host.mjs")).href);
  const server = await serve({ port: 0 });
  try {
    const url = "http://127.0.0.1:" + server.address().port;
    const index = await (await fetch(url)).text();
    assert.match(index, /id="open-tests"[\s\S]*id="open-audit"/);
    assert.doesNotMatch(index, /name="pside-host"|src="offline-panel.mjs"/);
    for (const path of ["audit-panel.mjs", "audit-project.mjs", "audit-worker.mjs"]) {
      const response = await fetch(url + "/" + path);
      assert.equal(response.status, 200);
      assert.match(response.headers.get("content-type") || "", /javascript/);
      await response.arrayBuffer();
    }
    const moduleUrl = url + "/sdk/live-host.mjs";
    const unpacked = await fetch(moduleUrl, { headers: { "accept-encoding": "identity" } });
    const compressed = await fetch(moduleUrl, { headers: { "accept-encoding": "br" } });
    assert.equal(unpacked.status, 200);
    assert.equal(compressed.status, 200);
    assert.equal(unpacked.headers.get("content-encoding"), null);
    assert.match(compressed.headers.get("content-type") || "", /javascript/);
    assert.deepEqual(await compressed.arrayBuffer(), await unpacked.arrayBuffer());
    for (const path of ["host.mjs", "pside.mjs", "audit-cli.mjs"]) {
      const response = await fetch(url + "/" + path);
      assert.equal(response.status, 404);
      await response.arrayBuffer();
    }
  } finally {
    server.closeAllConnections();
    server.close();
  }
});
