// Real editor, navigation, modals, Git objects and IndexedDB. The only
// substituted data boundary is the network's verified public release reader.
import { createRequire } from "node:module";
import { resolve } from "node:path";
import assert from "node:assert/strict";
import { serve } from "../host.mjs";
import { releaseIdentity } from "../release-git.mjs";

const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const service = await serve({ port: 0 });
const origin = "http://127.0.0.1:" + service.address().port;
const cid = "bafybei"+"a".repeat(52), old = "bafybei"+"b".repeat(51)+"a";
const source = new Map(Object.entries({
  "pside.json": '{"entry":"ui/index.js","selfHost":{"format":1,"app":"git"}}',
  "release/psibase.json": '{"account":"git","version":"1.0.0"}',
  "ui/index.js": 'throw Error("Do not run untrusted code")',
  "README.md": '# Guide\n\n## Overview\n\n**Read this first** and use `register`.\n\n<img src="https://malicious.invalid/stop">\nRelease docs',
  "LICENSE": "Nonstandard file",
}).map(([path,text])=>[path,new TextEncoder().encode(text)]));
const snapshot = await releaseIdentity(source);
const files = Object.fromEntries([...source].map(([path,bytes])=>["source/"+path,new TextDecoder().decode(bytes)]));
files["appstore/developer.json"] = JSON.stringify({
  format:1, snapshot, repository:{url:"https://github.com/acme/git",commit:"1".repeat(40),path:"Git"},
  documentation:"README.md",
});
files["server/git.schema.json"] = '{"name":"register"}';
files["schema/client-api.json"] = JSON.stringify({methods:[
  {name:"register",args:[{name:"key",type:"PublicKey"}],result:"bool",description:"Register **one** signing key."},
  {name:"revoke",args:[],result:"()",description:"Retire an existing key."}
],types:[{name:"PublicKey",signature:"PublicKey = String"}]});
const mock = `
export async function readDeveloper(network,account,revision){
 if(account!=="git") throw Error("Unknown app");
 const paths=${JSON.stringify(files)};
 if (revision===${JSON.stringify(old)}) {
   paths["source/README.md"]="Old release";
   delete paths["appstore/developer.json"];
 }
 return {files:new Map(Object.entries(paths).map(([k,v])=>[k,new TextEncoder().encode(v)])),
    cid:revision||${JSON.stringify(cid)},latest:${JSON.stringify(cid)},
    history:[{version:${JSON.stringify(old)},label:"Older version",source:"appstore"}]};
}`;
async function run(engine) {
  const browser = await pw[engine].launch({executablePath: engine==="webkit"?process.env.WEBKIT:process.env.CHROME});
  try {
    const page = await browser.newPage({viewport:{width:1290,height:845}});
    page.setDefaultTimeout(10000);
    const errors = [], remote = [];
    page.on("pageerror", e=>errors.push(e.message));
    await page.route("**/*", async route=>{
      const url=new URL(route.request().url());
      if(url.origin!==origin) {
        if(url.protocol==="https:" || url.protocol==="http:")remote.push(url.origin);
        return route.abort();
      }
      if(url.pathname==="/target.json")return route.fulfill({json:{node:"https://test.example",account:"qa"}});
      if(url.pathname==="/store-read.mjs"){
        const response=await route.fetch();
        const text=await response.text();
        return route.fulfill({contentType:"text/javascript",body:text.replace("export async function readDeveloper(","async function previousDeveloper(")+"\n"+mock});
      }
      return route.continue();
    });
    const loc=id=>page.locator("#"+id);
    const click=id=>loc(id).click();
    const shot=async name=>{
      if(process.env.PSIDE_SCREENSHOTS)await page.screenshot({path:resolve(process.env.PSIDE_SCREENSHOTS,engine+"-explore-"+name+".png")});
    };
    try {
      await page.goto(origin+"/?explore=git&revision="+old);
      await loc("dev-content").waitFor();
      assert.equal(await loc("dev-cid").textContent(),old);
      await page.locator('[data-view="docs"]').click();
      assert.equal(await loc("dev-text").textContent(),"Old release");
      await loc("dev-history").selectOption(cid);
      await page.locator("#dev-cid").filter({hasText:cid}).waitFor();
      await page.locator('[data-view="docs"]').click();
      assert.match(await loc("dev-text").textContent(),/malicious.invalid/);
      assert.equal(await loc("dev-text").locator("img").count(),0);
      assert.equal(await loc("dev-text").locator("h3").innerText(), "Guide");
      assert.equal(await loc("dev-text").locator("strong").innerText(), "Read this first");
      await page.locator("#dev-list .dev-toc button").filter({hasText:"Overview"}).click();
      await shot("guide");
      await page.locator('[data-view="methods"]').click();
      await loc("dev-search").fill("retire");
      assert.equal(await loc("dev-text").locator("h3").innerText(),"revoke");
      await loc("dev-search").fill("publickey");
      assert.match(await loc("dev-text").innerText(),/Returns\s+bool/);
      await shot("method");
      await loc("dev-text").locator("button").filter({hasText:"PublicKey"}).click();
      assert.match(await loc("dev-text").innerText(),/PublicKey = String/);
      await click("dev-original");
      assert.equal(await loc("dev-path").innerText(),"schema/client-api.json");
      await page.locator('[data-view="schemas"]').click();
      assert.match(await loc("dev-text").textContent(),/register/);
      await page.locator('[data-view="git"]').click();
      assert.match(await loc("dev-git").textContent(),new RegExp(snapshot.head));
      await page.locator('[data-view="paths"]').click();
      await page.locator("#dev-list button").filter({hasText:"LICENSE"}).click();
      assert.match(await loc("dev-text").textContent(),/Nonstandard/);
      await shot("desktop");
      await page.setViewportSize({width:390,height:790});
      await shot("mobile");
      assert(await loc("developer").evaluate(el=>el.scrollWidth<=el.clientWidth+1));
      await page.setViewportSize({width:1290,height:845});
      const current=await loc("project").inputValue();
      const before=await loc("source").inputValue();
      await click("dev-verify");
      assert.equal(await loc("verify-account").inputValue(),cid);
      await click("verify-close");
      assert.equal(await loc("project").inputValue(),current);
      assert.equal(await loc("source").inputValue(),before);
      await click("explore");
      await click("dev-fork");
      await loc("fork-account").fill("git");
      await click("fork-create");
      await loc("fork-error").filter({hasText:"different"}).waitFor();
      await loc("fork-account").fill("mygit");
      await shot("fork");
      await click("fork-create");
      await loc("developer").waitFor({state:"hidden"});
      const next=await loc("project").inputValue();
      assert.match(next,/^user-/);
      assert.equal(await loc("source").inputValue(),new TextDecoder().decode(source.get("ui/index.js")));
      await click("git");
      assert.equal(await page.locator(".commit-row").count(),2);
      assert.match(await page.locator(".commit-row").first().innerText(),/Fork @git as @mygit/);
      assert.match(await page.locator(".commit-row").last().innerText(),new RegExp(snapshot.head.slice(0,9)));
      await shot("git");
      await page.locator("#repository .dismiss").click();
      await page.goto(origin+"/");
      await loc("source").waitFor();
      await page.waitForFunction(key=>document.querySelector("#project")?.value===key,next);
      await click("git");
      assert.equal(await page.locator(".commit-row").count(),2);
      await page.locator("#repository .dismiss").click();
      await loc("project").selectOption(current);
      await page.waitForFunction(text=>document.querySelector("#source")?.value===text,before);
      assert.deepEqual(remote,[]);
      assert.deepEqual(errors,[]);
      console.log(engine,"passed release query, history, source isolation, docs, schema, verify handoff, separate persisted Git fork");
    } catch(e) {
      console.error({errors, remote, page:(await page.locator("body").innerText()).slice(-550)});
      await shot("error");
      throw e;
    }
  } finally { await browser.close(); }
}
try {
  await run("chromium");
  if(process.env.WEBKIT)await run("webkit");
} finally {service.close();}
