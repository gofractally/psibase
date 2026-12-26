// Exercise the installed owner's page without a real token or network.
// Use --screenshot to capture the local illustrated App Store fixture.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const root = new URL("../", import.meta.url);
const mock = String.raw`
const state={user:"alice",session:1,service:"github",status:"live"};
const id="a".repeat(32);
let repos=location.search? [{repo:"studio/maps",write:false,grants:[{app:"git",write:false}]}]:[];
window.seen=[];
let listener, send, ended, generation=0;
window.stream={opens:0,stops:0};
const emit=(user=state.user)=>{
  const data={user,connections:repos,generation:String(generation)};
  send?.({answer:new TextEncoder().encode(JSON.stringify({kind:"data",data,errors:[]}))});
};
window.addGrant=()=>{repos[0].grants.push({app:"editor",repo:"*",write:false});emit()};
window.removeGrant=()=>{repos[0].grants=repos[0].grants.filter(g=>g.app!=="editor");emit()};
window.rotate=()=>{generation++;emit()};
window.fail=()=>ended?.("stream closed");
window.foreign=()=>emit("intruder");
window.stale=()=>{const deliver=send;setTimeout(()=>deliver({answer:new Uint8Array()}),20)};
window.switchAccount=()=>{repos=[];listener(Object.assign(state,{user:"bob",session:2}))};
export const clientPlugin=()=>({
 state:()=>state,onState(fn){listener=fn;fn(state)},
 live:window.noLive?undefined:(bytes,callback,end)=>{
   if (!(bytes instanceof Uint8Array) || bytes[0]!==85)throw Error("Expected prepared query");
   ++window.stream.opens;
   send=callback; ended=end; emit();
   return ()=>{++window.stream.stops;if(send===callback)send=undefined};
 },
 async callAs(who,method,args){
  if(who!==state.user)throw Error("Wrong account");
  window.seen.push([method,args]);
  switch(method){
   case "settings":return JSON.stringify({user:who,repos,generation:String(generation)});
   case "request":
    if(window.expiredRequest)throw Error("private request error");
    if(args.id==="b".repeat(32)) return JSON.stringify({user:who,app:"contacts",kind:"identity",identity:{login:"octocat",id:"72"},usable:true});
    if(args.id!==id||who!=="alice")throw Error();
    return JSON.stringify({user:who,app:"pside",repo:"studio/tickets",write:true,usable:repos.some(r=>r.repo==="studio/tickets")});
   case "connect":
    if(!args.ticket)return JSON.stringify({pending:true,ticket:id});
    if(args.ticket!==id || !["studio/tickets","studio/hello","*"].includes(args.repo)) throw Error();
    repos.push({repo:args.repo,write:args.write,grants:args.repo==="*"?
      [{app:"pside",repo:"*",write:false},{app:"git",repo:"studio/tickets",write:false}]:[]});
    generation++;emit();return JSON.stringify({ready:true});
   case "decide":
    if(window.expiredRequest)throw Error("private decision error");
    if(args.id==="b".repeat(32))return;
    if(args.id!==id||!args.allow)throw Error();
    repos[1].grants.push({app:"pside",write:true});emit();
    return;
   case "profile":
     if(window.pagination && !window.releaseProfile) {
       await new Promise(resolve=>{window.releaseProfile=resolve});
       return JSON.stringify({state:"upgrade"});
     }
     return JSON.stringify(window.legacy?{state:"upgrade"}:{state:"ready",profile:{name:"Alex Morgan",login:"octocat",id:"72",followers:41,following:16,bio:"Developer tooling and open source.",location:"Austin, TX",company:"Studio"}});
   case "extend_profile":window.legacy=false;return JSON.stringify({ready:true});
   case "browse":{
     const o=JSON.parse(args.operation);
     const sha=n=>String(n).repeat(40);
     const data=body=>JSON.stringify({status:200,body:JSON.stringify(body)});
     if(o.op==="repositories"){
       if(window.pagination){
         window.pagination.push(o.page);
         if(o.page===1)return data(Array.from({length:100},(_,i)=>({full_name:"org/demo-"+i})));
         if(!window.releasePage) {
           await new Promise(resolve=>{window.releasePage=resolve});
           return data([{full_name:"org/obsolete"}]);
         }
         return data([{full_name:"org/current"}]);
       }
       if(window.expired) return JSON.stringify({status:401});
       if(window.delay)await new Promise(resolve=>setTimeout(resolve,250));
       return data([
        {full_name:"studio/tickets",organization:true,description:"Issue, transfer and check in event tickets with offline QR codes.",language:"Rust",pushed_at:"2026-12-15",private:true,stargazers_count:18,default_branch:"dev"},
        {full_name:"octocat/samples",description:"A collection of tiny examples to get started with Psibase.",language:"TypeScript",pushed_at:"2026-12-07",private:false,stargazers_count:5},
        {full_name:"studio/ledger",organization:true,description:"Explore transactions across services.",language:"C++",pushed_at:"2026-11-28",private:false,stargazers_count:39},
        {full_name:"studio/shares",organization:true,description:"A starter project for creating shared resources.",language:"JavaScript",pushed_at:"2026-11-09",private:false,stargazers_count:2},
        {full_name:"<img>"}
       ]);
     }
     if(o.op==="branches")return data([{name:"dev",commit:{sha:sha(1)}},{name:"main",commit:{sha:sha(2)},protected:true}]);
     if(o.op==="commit")return data({tree:{sha:sha(4)},message:o.sha===sha(1)?"Add booking form":o.sha===sha(2)?"Publish preview":"First commit",author:{name:"Alex",date:"2026-12-15"}});
     if(o.op==="tree")return data({tree:o.sha===sha(4)?[{path:"src",type:"tree",sha:sha(5)},{path:"README.md",type:"blob",size:500,sha:sha(6)}]:[{path:"app.ts",type:"blob",sha:sha(7),size:126}]});
     if(o.op==="blob")return data({encoding:"base64",content:btoa(o.sha===sha(6)?"# Tickets\n\n**Offline** QR codes.\n\n- Create events\n- Transfer tickets\n\n<img src=x onerror=alert(1)>":"export const offline = true;")});
     if(o.op==="history")return data([{sha:sha(3),commit:{message:"First commit",author:{name:"Alex",date:"2026-12-01"}}}]);
     throw Error("Unknown operation");
   }
   case "branches":
     if(args.repo==="*") return JSON.stringify({status:200,body:JSON.stringify([
       {full_name:"Studio/Tickets",private:true},{full_name:"Studio/Samples"},{full_name:"<img>"}])});
     return JSON.stringify({status:200,body:JSON.stringify([{name:"main",commit:{sha:"abcde".repeat(8)},protected:true}])});
   case "revoke":
     for (const row of repos) row.grants=row.grants.filter(g=>g.app!==args.app||(g.repo||row.repo)!==args.repo);
     emit();return;
   case "disconnect":repos=repos.filter(r=>r.repo!==args.repo);generation++;emit();return;
   default:throw Error("Unknown action");
  }
 }
});
export const dock={open(app,path){window.opened=[app,path]}};
`;
for (const engine of ["chromium", "webkit"]) {
  const browser = await pw[engine].launch({
    executablePath: engine === "chromium" ? process.env.CHROME : process.env.WEBKIT,
  });
  try {
    const page = await browser.newPage({
      viewport: { width: 1060, height: 805 },
    });
    const errors = [];
    const live = !process.argv.includes("--fixture-only");
    await page.addInitScript((enabled) => (window.noLive = !enabled), live);
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("dialog", (d) => {
      errors.push("Native dialogs are unavailable in Home");
      void d.dismiss();
    });
    page.setDefaultTimeout(5000);
    await page.route("**/*", async (r) => {
      const { origin, pathname } = new URL(r.request().url());
      if (origin === "https://avatars.githubusercontent.com") return r.abort();
      if (origin === "https://home.test")
        return r.fulfill({
          contentType: "text/html",
          body: '<iframe style="border:0;width:100%;height:700px" src="https://github.test/' +
            (pathname === "/connected" ? "?connected" : "") + '"></iframe>',
        });
      assert.equal(origin, "https://github.test");
      const assets = {
        "/": "site/index.html",
        "/explore.css": "site/explore.css",
        "/explore.js": "site/explore.js",
        "/app.css": "site/app.css",
        "/clone.js": "site/clone.js",
        ...Object.fromEntries(
          ["files", "git", "git-exchange", "github", "github-full", "github-vault"].map((n) => [
            "/" + n + ".mjs",
            "../PsiDE/ide/" + n + ".mjs",
          ]),
        ),
        "/app.js": "site/app.js",
        "/catalog.js": "site/catalog.js",
        "/react.mjs": "../PsiDE/ide/sdk/deps/react.js",
        "/react-dom-client.mjs": "../PsiDE/ide/sdk/deps/react-dom-client.js",
        "/icon.svg": "appstore/img/icon.svg",
      };
      if (pathname === "/common/common-lib.js")
        return r.fulfill({ contentType: "text/javascript", body: mock });
      if (pathname === "/live-query.mjs")
        return r.fulfill({
          contentType: "text/javascript",
          body: "export const query={request:()=>new Uint8Array([85]),read:bytes=>JSON.parse(new TextDecoder().decode(bytes))};",
        });
      if (/^\/chunk-[A-Z0-9]+\.js$/.test(pathname))
        assets[pathname] = "../PsiDE/ide/sdk/deps" + pathname;
      if (!assets[pathname]) return r.fulfill({ status: 404 });
      return r.fulfill({
        path: fileURLToPath(new URL(assets[pathname], root)),
      });
    });
    const el = (id) => page.locator("#" + id);
    for (const width of [360, 1060]) {
      await page.setViewportSize({ width, height: 805 });
      const app = page.frameLocator("iframe");
      await page.goto("https://home.test/setup");
      await app.getByRole("heading", { name: "Connect GitHub", level: 1 }).waitFor();
      assert.equal(await app.locator("header, #user, #subtitle").count(), 0);
      assert(await app.locator("#connect").isEnabled());
      await page.goto("https://home.test/connected");
      const toggle = app.locator("#settings-toggle");
      await toggle.waitFor();
      assert.equal(await app.locator("#user, #subtitle").count(), 0);
      assert.equal(await app.locator("h1").textContent(), "Repositories");
      await toggle.click();
      await app.locator("#manage").waitFor();
      assert.equal(await app.locator("h1").textContent(), "Repository access");
      assert(await app.locator("body").evaluate((el) => el.scrollWidth <= el.ownerDocument.documentElement.clientWidth));
      await toggle.click();
      await app.locator(".workspace").waitFor();
    }
    await page.goto(
      "https://github.test/?request=" + "a".repeat(32) + "&app=impersonator&repo=other/org",
    );
    await el("question").waitFor();
    assert.equal(await el("user").textContent(), "@alice");
    assert.match(await el("question").textContent(), /@pside .*studio\/tickets/);
    assert.equal(await el("repo").inputValue(), "studio/tickets");
    assert(await el("allow").isDisabled());
    assert.equal(await page.locator('input[type="password"]').count(), 0);
    await el("connect").click();
    await page.locator("#allow:enabled").click();
    await el("back").click();
    assert.deepEqual(await page.evaluate(() => window.opened), ["pside", "/"]);
    await el("settings-toggle").click();
    const card = page.locator("article").filter({ hasText: "studio/tickets" });
    await card.locator(".grant").waitFor();
    await page.setViewportSize({ width: 350, height: 700 });
    assert(await page.evaluate(() => document.body.scrollWidth <= innerWidth));
    await card.getByText("Revoke").click();
    await card.locator(".grant").waitFor({ state: "detached" });
    await card.getByText("Disconnect").click();
    await el("review").waitFor();
    assert.match(await el("review-title").innerText(), /studio\/tickets/);
    await el("cancel").click();
    await el("review").waitFor({ state: "hidden" });
    assert(await card.isVisible());
    await card.getByText("Disconnect").click();
    await el("proceed").click();
    await card.waitFor({ state: "detached" });
    await el("repo").fill("studio/maps");
    await el("connect").click();
    await el("review").waitFor();
    assert.match(await el("review-title").innerText(), /studio\/maps/);
    await page.keyboard.press("Escape");
    await el("review").waitFor({ state: "hidden" });
    await el("connect").click();
    await el("review").waitFor();
    await page.evaluate(() => window.switchAccount());
    await el("review").waitFor({ state: "hidden" });
    await el("empty").waitFor();
    assert.equal(await page.locator("article").count(), 0);
    await page.goto("https://github.test/");
    await el("connect").waitFor();
    assert.equal(await el("coverage").inputValue(), "all");
    assert.equal(await el("connect").innerText(), "Add token in Vault");
    assert.equal(await el("scope-select").inputValue(), "read");
    assert(await el("repo-field").isHidden());
    assert(await page.evaluate(() => document.body.scrollWidth <= innerWidth));
    if (process.env.PSIDE_SCREENSHOTS)
      await page.screenshot({
        path: resolve(process.env.PSIDE_SCREENSHOTS, engine + "-setup-mobile.png"),
        fullPage: true,
      });
    await page.setViewportSize({ width: 1160, height: 846 });
    if (process.env.PSIDE_SCREENSHOTS)
      await page.screenshot({
        path: resolve(process.env.PSIDE_SCREENSHOTS, engine + "-setup.png"),
      });
    await el("connect").click();
    assert.match(await el("review-detail").innerText(), /private and future/);
    await el("cancel").click();
    assert.equal(await page.evaluate(() => window.seen.filter(([k]) => k === "connect").length), 0);
    await el("connect").click();
    await el("proceed").click();
    const shot = async (name) => {
      if (process.env.PSIDE_SCREENSHOTS)
        await page.screenshot({
          path: resolve(process.env.PSIDE_SCREENSHOTS, engine + "-" + name + ".png"),
          fullPage: true,
        });
    };
    await el("explore").getByText("@octocat").waitFor();
    assert.equal(await page.locator(".repo-title").count(), 4);
    await shot("repos");
    if (engine === "chromium" && process.argv.includes("--screenshot"))
      await page.screenshot({
        path: fileURLToPath(new URL("appstore/img/screenshot-1.png", root)),
        fullPage: true,
      });
    await page.locator(".owner").filter({ hasText: "studio" }).click();
    assert.equal(await page.locator(".repo-title").count(), 3);
    await el("repo-search").fill("tickets");
    assert.equal(await page.locator(".repo-title").count(), 1);
    await page.locator(".repo-title").click();
    await page.locator(".markdown strong").filter({ hasText: "Offline" }).waitFor();
    assert.equal(await page.locator(".markdown img").count(), 0);
    await shot("tree");
    if (live) {
      const activity = () =>
        page.evaluate(() => ({
          settings: window.seen.filter(([k]) => k === "settings").length,
          profile: window.seen.filter(([k]) => k === "profile").length,
          opens: window.stream.opens,
        }));
      const initial = await activity();
      assert.deepEqual(initial, { settings: 1, profile: 1, opens: 1 });
      const root = await page.locator(".workspace").elementHandle();
      await page.evaluate(() => window.addGrant());
      const grant = page.locator("article .grant").filter({ hasText: "@editor" });
      await grant.waitFor({ state: "attached" });
      await page.evaluate(() => window.removeGrant());
      await grant.waitFor({ state: "detached" });
      assert.deepEqual(await activity(), initial);
      assert(await root.evaluate((el) => el.isConnected));
      assert(await page.locator(".markdown strong").isVisible());
    }
    await page.getByRole("button", { name: "Clone to Git" }).click();
    assert.equal(await page.locator(".clone input").inputValue(), "studio-tickets");
    await page.locator(".clone button").filter({ hasText: "Cancel" }).click();
    await page.getByLabel("Branch", { exact: true }).selectOption("main");
    await page.getByText("Publish preview").waitFor();
    await page.locator(".entry").filter({ hasText: "src" }).click();
    await page.locator(".entry").filter({ hasText: "app.ts" }).click();
    await page.locator(".source code").filter({ hasText: "offline = true" }).waitFor();
    await page.getByText("History", { exact: true }).click();
    await page.locator(".revision").first().click();
    await page.getByText("First commit").waitFor();
    await page.locator(".workbench button.link").first().click();
    await el("repo-search").fill("");
    await page.setViewportSize({ width: 350, height: 795 });
    await page.emulateMedia({ colorScheme: "dark" });
    await shot("repos-mobile");
    assert(await page.evaluate(() => document.body.scrollWidth <= innerWidth));
    // The user refreshes while page 2 and the old profile are in flight.
    await page.evaluate(() => {
      window.pagination = [];
    });
    const refresh = page.getByText("Refresh", { exact: true });
    const more = page.getByText("Load more repositories", { exact: true });
    await refresh.click();
    await more.click();
    await page.waitForFunction(() => !!window.releasePage && !!window.releaseProfile);
    await refresh.click();
    await more.waitFor();
    await el("explore").getByText("@octocat").waitFor();
    await page.evaluate(() => {
      window.releasePage();
      window.releaseProfile();
    });
    await more.click();
    await page.locator(".repo-title").filter({ hasText: "current" }).waitFor();
    assert.equal(await page.locator(".repo-title").count(), 101);
    assert.equal(await page.locator(".repo-title").filter({ hasText: "obsolete" }).count(), 0);
    assert(await el("explore").getByText("@octocat").isVisible());
    assert.deepEqual(await page.evaluate(() => window.pagination), [1, 2, 1, 2]);
    await page.evaluate(() => {
      window.pagination = null;
      window.expired = true;
      window.legacy = true;
    });
    await page.getByText("Refresh", { exact: true }).click();
    await page.getByText(/GitHub rejected this/).waitFor();
    await page.evaluate(() => {
      window.expired = false;
    });
    await page.getByText("Retry", { exact: true }).click();
    await page.locator(".repo-title").first().waitFor();
    await el("explore").getByText("Connect profile", { exact: true }).click();
    await el("explore").getByText("@octocat").waitFor();
    await el("settings-toggle").click();
    const all = page.locator("article").filter({ hasText: "All accessible repositories" });
    await all.locator(".grant").filter({ hasText: "@git" }).getByText("Revoke").click();
    await all.locator(".grant").filter({ hasText: "@git" }).waitFor({ state: "detached" });
    assert.equal(await all.locator(".grant").count(), 1);
    assert.deepEqual(
      await page.evaluate(() => window.seen.filter(([k]) => k === "revoke").at(-1)),
      ["revoke", { app: "git", repo: "studio/tickets" }],
    );
    await el("coverage").selectOption("one");
    await el("repo").fill("https://github.com.evil.test/owner/app");
    assert(await el("connect").isDisabled());
    await el("repo").fill("https://github.com/Studio/Hello.git");
    await el("connect").click();
    await el("explore").waitFor();
    await el("settings-toggle").click();
    await page.locator("article").filter({ hasText: "studio/hello" }).waitFor();
    if (live) {
      // Swapping a credential must clear private workbench data even
      // when its repo list, grant set and write scope do not change.
      const root = await page.locator(".workspace").elementHandle();
      await page.evaluate(() => window.rotate());
      await page.waitForFunction((el) => !el.isConnected, root);
      await el("explore").getByText("@octocat").waitFor({ state: "attached" });
      assert.equal(
        await page.evaluate(() => window.seen.filter(([m]) => m === "settings").length),
        1,
      );
    }
    await page.evaluate(() => {
      window.delay = true;
    });
    await el("settings-toggle").click();
    await page.getByText("Refresh", { exact: true }).click();
    await page.evaluate(() => {
      if (!window.noLive) window.stale();
      window.switchAccount();
    });
    await el("empty").waitFor();
    await page.waitForTimeout(300);
    assert.equal(await page.locator(".repo-title").count(), 0);
    assert(
      !(await page
        .locator("body")
        .innerText()
        .then((v) => v.includes("octocat"))),
    );
    if (live) {
      assert.deepEqual(await page.evaluate(() => window.stream), { opens: 2, stops: 1 });
      await page.evaluate(() => window.foreign());
      await page.getByText("Retry", { exact: true }).click();
      await el("empty").waitFor();
      await page.evaluate(() => window.fail());
      await page.getByText("Retry", { exact: true }).click();
      await el("empty").waitFor();
      assert.deepEqual(await page.evaluate(() => window.stream), { opens: 4, stops: 3 });
    }
    await page.goto("https://github.test/?request=" + "b".repeat(32));
    await el("question").filter({ hasText: "@contacts" }).waitFor();
    assert.match(await el("permission-source").textContent(), /octocat.*72/);
    assert(await el("manage").isHidden());
    await el("allow").click();
    await el("back").waitFor();
    assert.deepEqual(await page.evaluate(() => window.seen.find(([k]) => k === "decide")), [
      "decide",
      { id: "b".repeat(32), allow: true },
    ]);
    if (live) {
      await page.evaluate(() => window.fail());
      await page.getByText("Retry", { exact: true }).click();
      await el("settings-toggle").waitFor();
      assert.equal(await el("question").count(), 0);
      assert.equal(
        await page.evaluate(() => window.seen.filter(([m]) => m === "request").length),
        1,
      );
    }
    // Expired links leave a way back into the app and never echo URL fields.
    await page.goto("https://github.test/?request=" + "c".repeat(32) + "&app=impostor");
    await el("request-error").waitFor();
    assert.equal(await el("allow").count(), 0);
    assert(!(await page.locator("body").innerText()).includes("impostor"));
    await el("retry-request").click();
    await page.waitForFunction(() => window.seen.filter(([m]) => m === "request").length === 2);
    await el("dismiss-request").click();
    await el("settings-toggle").waitFor();
    assert.equal(await page.evaluate(() => window.seen.some(([m]) => m === "decide")), false);
    if (live) {
      await page.evaluate(() => window.fail());
      await page.getByText("Retry", { exact: true }).click();
      await el("settings-toggle").waitFor();
      assert.equal(await el("request-error").count(), 0);
    }

    // A credential rotation invalidates the reviewed identity. An expired
    // decision on the local fixture must also require a fresh user action.
    await page.goto("https://github.test/?request=" + "b".repeat(32));
    await el("question").waitFor();
    await page.evaluate(() => {
      window.expiredRequest = true;
      if (!window.noLive) window.rotate();
    });
    if (!live) await el("allow").click();
    await el("request-error").waitFor();
    assert.equal(await el("permission-source").count(), 0);
    assert.equal(await el("allow").count(), 0);
    assert.doesNotMatch(await page.locator("body").innerText(), /octocat|private .* error/);
    await page.evaluate(() => {
      window.expiredRequest = false;
    });
    await el("retry-request").click();
    await el("question").waitFor();
    assert.equal(
      await page.evaluate(() => window.seen.filter(([m]) => m === "decide").length),
      live ? 0 : 1,
    );
    await el("allow").click();
    await el("back").waitFor();
    assert.deepEqual(errors, []);
    console.log(
      engine,
      "GitHub owner and permission controls passed",
      live
        ? "(live catalog, credential and session changes)"
        : "(local preview without live transport)",
    );
  } finally {
    await browser.close();
  }
}
