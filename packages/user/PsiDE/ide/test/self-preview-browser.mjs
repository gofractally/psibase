// Render the actual hosted UIs inside opaque-origin previews. No credentials,
// production endpoints or external requests are needed for these tests.
import assert from "node:assert/strict";
import {readFile,readdir} from "node:fs/promises";
import {createRequire} from "node:module";
import {resolve,join} from "node:path";
import {serve, home} from "../host.mjs";
const pw=createRequire(process.env.PLAYWRIGHT_CORE?resolve(process.env.PLAYWRIGHT_CORE,"package.json"):import.meta.url)("playwright-core");
const service=await serve({port:0});
const origin="http://127.0.0.1:"+service.address().port;
const shots=process.env.PSIDE_SCREENSHOTS;
async function assets(app) {
  const root=process.env.HOSTED_APPS;
  const folder=app==="pside"?home:root?join(root,app,"site"):resolve(home,"../../"+(app==="git"?"Git":"Github")+"/site");
  const files=new Map();
  const add=async (path,base=folder)=>files.set("site/"+path,(await readFile(join(base,path))).toString("base64"));
  for(const path of await readdir(folder)){
    if(/^[a-z0-9_-]+\.(?:m?js|css|svg)$/.test(path)||path==="index.html")await add(path);
  }
  if (!root && app!=="pside") {
    // Direct source previews have no build products. Mirror the local React
    // imports with the pinned runtime. The preview broker has no live carrier.
    // HOSTED_APPS exercises the actual generated modules without any fallback.
    const imports = new Set(["react", "react-dom-client"]);
    for (const name of imports) {
      const code = await readFile(join(home, "sdk/deps", name+".js"), "utf8");
      const local = code.replace(/\.\/(chunk-[A-Z0-9]+)\.js/g, (_, id) => {
        imports.add(id);
        return "./" + id.toLowerCase() + ".mjs";
      });
      files.set("site/"+name.toLowerCase()+".mjs", Buffer.from(local).toString("base64"));
    }
    files.set("site/live-query.mjs", Buffer.from("export const query=null;").toString("base64"));
  }
  if(app==="git"&&!root){
    for(const file of ["git.mjs","git-store.mjs","git-diff.mjs","git-exchange.mjs","files.mjs"])await add(file,home);
  }
  if(app==="github"&&!root){
    for(const file of ["files","git","git-exchange","github","github-full","github-vault"])await add(file+".mjs",home);
  }
  return [...files];
}
async function run(engine){
 const browser=await pw[engine].launch({executablePath:engine==="webkit"?process.env.WEBKIT:process.env.CHROME});
 try{
  for(const app of ["git","github","pside"]){
   const page=await browser.newPage({viewport:{width:1170,height:830}});
   const errors=[],remote=[];
   page.setDefaultTimeout(6500);
   page.on("pageerror",e=>errors.push(e.message.slice(0,230)));
   page.on("console",m=>{if(m.type()==="error")console.log("console",m.text().slice(0,160))});
   await page.route("**/*",r=>{
    const url=new URL(r.request().url());
    if(url.origin!==origin){if(url.protocol==="https:"||url.protocol==="http:")remote.push(url.origin);return r.abort();}
    if(url.pathname==="/preview")return r.fulfill({contentType:"text/html",headers:{"Content-Security-Policy":"default-src 'self';script-src 'self' data: 'wasm-unsafe-eval';worker-src 'self';style-src 'self' data: 'unsafe-inline';img-src 'self' data:;frame-src 'self';base-uri 'none';object-src 'none'"},body:"<!doctype html><style>html,body,div{height:100%;margin:0}</style><div></div>"});
    return r.continue();
   });
   try{
    await page.goto(origin+"/preview");
    await page.evaluate(async ({files,app})=>{
     const [{selfPreview},{homeShell}]=await Promise.all([import("/self-preview.mjs"),import("/home-shell.mjs")]);
     const map=new Map(files.map(([path,b64])=>[path,Uint8Array.from(atob(b64),s=>s.charCodeAt(0))]));
     const b64=bytes=>{let output="";for(let at=0;at<bytes.length;at+=4096)output+=String.fromCharCode(...bytes.slice(at,at+4096));return btoa(output)};
     const frame=document.createElement("iframe");
     document.querySelector("div").replaceChildren(homeShell({frame,account:app,name:app}));
     selfPreview(frame,{files:map,account:app},app,b64,message=>document.body.textContent=message);
    },{files:await assets(app),app});
    const f=page.frameLocator("iframe");
    if(app==="git"){
     await f.locator("#who").filter({hasText:"demo"}).waitFor();
     await f.locator("#name").fill("sandbox");
     await f.locator("#new button").click();
     await f.locator("#save").click();
     await f.locator("#files").setInputFiles({name:"demo.txt",mimeType:"text/plain",buffer:Buffer.from("local")});
     await f.locator("#save-form button").click();
     await f.locator(".revision").first().click();
     await f.locator("#changes summary").click();
     assert.match(await f.locator("#changes pre").innerText(),/local/);
    }else if(app==="github"){
     await f.locator("#user").filter({hasText:"demo"}).waitFor();
     await f.locator("#settings-toggle").click();
     await f.locator("#coverage").selectOption("one");
     await f.locator("#repo").fill("demo/example");
     await f.locator("#connect").click();
     await f.locator("#count").filter({hasText:"2"}).waitFor({state:"attached"});
     await f.locator(".repo-title").filter({hasText:"example"}).click();
     await f.locator(".markdown").filter({hasText:"Sandbox preview"}).waitFor();
    }else{
     await f.locator("#source").waitFor();
     await f.locator("#source").filter({visible:true}).waitFor();
     await page.waitForFunction(()=>!!document.querySelector("iframe"));
     await f.locator("#project option").filter({hasText:"Hello"}).waitFor({state:"attached"});
     await page.waitForTimeout(350);
     assert.match(await f.locator("#source").inputValue(),/Hello/);
     assert(await f.locator("#deploy").isDisabled());
    }
    assert.equal(await f.locator("body").evaluate(()=>{
       try{return parent.document.title;}catch{return "opaque";}
    }),"opaque");
    if(shots)await page.screenshot({path:join(shots,engine+"-sandbox-"+app+".png")});
    assert.deepEqual(errors,[]);
    assert.deepEqual(remote,[]);
    console.log(engine,app,"isolated sandbox passed");
   }catch(e){
    console.error(app,errors,remote,(await page.locator("body").innerText()).slice(0,280));
    const frame=page.frames()[1];
    if(frame)console.error((await frame.locator("body").innerText()).slice(0,420));
    if(shots)await page.screenshot({path:join(shots,engine+"-failed-"+app+".png")});
    throw e;
   }finally{await page.close();}
  }
 }finally{await browser.close();}
}
try{await run("chromium");if(process.env.WEBKIT)await run("webkit");}finally{service.close();}
