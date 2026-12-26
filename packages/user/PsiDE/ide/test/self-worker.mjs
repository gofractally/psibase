// Integration test. Point at independent exported sources and a release
// directory produced by clpsi. Only the SDK worker executes code.
import {createRequire} from "node:module";
import {join,resolve} from "node:path";
import assert from "node:assert/strict";
import {readTree,serve} from "../host.mjs";
import {fingerprint} from "../files.mjs";

const [project,release,change] = process.argv.slice(2);
if (!project || !release) throw Error("Use self-worker.mjs SOURCE CLPSI_RELEASE [tamper|verify-release]");
const files = await readTree(change === "verify-release" ? release : project);
const payload = [...files].map(([p,b])=>[p,Buffer.from(b).toString("base64")]);
const expected = await fingerprint(await readTree(release));
const pw = createRequire(process.env.PLAYWRIGHT_CORE
  ? join(resolve(process.env.PLAYWRIGHT_CORE),"package.json")
  : import.meta.url)("playwright-core");
const srv = await serve({port:0});
let browser;
try {
  browser = await pw.chromium.launch({executablePath:process.env.CHROME});
  const page = await browser.newPage();
  page.on("console",m=>console.log(m.text().slice(0,240)));
  page.on("pageerror",e=>console.log(e.message.slice(0,240)));
  page.on("response",r=>{if(!r.ok())console.log("HTTP",r.status(),r.url().slice(0,175))});
  await page.goto("http://127.0.0.1:"+srv.address().port+"/mark.svg");
  const result = await page.evaluate(async ({payload,change})=>{
    function run(job) {
      return new Promise((done,fail)=>{
        const w = new Worker("/worker.mjs",{type:"module"});
        const timer=setTimeout(()=>end(fail,Error("Browser worker timed out")),1200000);
        function end(cb,value) {clearTimeout(timer);w.terminate();cb(value)}
        w.onerror=e=>end(fail,Error(e.message+" at "+e.filename+":"+e.lineno));
        w.onmessage=({data:d})=>{
          if(d.error)end(fail,Error(d.error));
          else if(d.line || d.progress)console.log(d.line || d.progress);
          else if(d.result || d.report)end(done,d.result??d.report);
        };
        w.postMessage(job);
      });
    }
    const files=new Map(payload.map(([path,s])=>[path,Uint8Array.from(atob(s),c=>c.charCodeAt(0))]));
    // Run a single independent browser compile against the exact CLI bytes.
    if (change === "verify-release") {
      const report = await run({seq:1,verify:{files}});
      return {name:report.account,hash:report.bundle,verified:report.status,counts:report.counts,
        errors:report.errors,issues:report.files.filter(f=>f.status!=="match").slice(0,5)};
    }
    const built = await run({seq:1,files,clean:true});
    if(change==="tamper") built.files.get("client/client-plugin.wasm")[30]^=1;
    const verified=await run({seq:2,verify:{files:built.files}});
    return {name:built.account,hash:built.hash,verified:verified.status,counts:verified.counts,
      errors:verified.errors,issues:verified.files.filter(f=>f.status!=="match").slice(0,5)};
  },{payload,change});
  console.log(JSON.stringify(result));
  assert.equal(result.hash,expected,"Browser build differs from clpsi");
  assert.equal(result.verified,change==="tamper"?"mismatch":"verified");
  if (change==="tamper") assert.equal(result.issues[0].path,"client/client-plugin.wasm");
} finally {
  await browser?.close();
  srv.closeAllConnections();
  srv.close();
}
