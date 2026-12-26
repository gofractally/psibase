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
const mock = `
const state={user:"alice",session:1,service:"github",status:"live"};
const id="a".repeat(32);
let repos=[{repo:"studio/maps",write:false,grants:[{app:"git",write:false}]}];
window.seen=[];
let listener;
window.switchAccount=()=>{repos=[];listener(Object.assign(state,{user:"bob",session:2}))};
export const clientPlugin=()=>({
 state:()=>state,onState(fn){listener=fn;fn(state)},
 async callAs(who,method,args){
  if(who!==state.user)throw Error("Wrong account");
  window.seen.push([method,args]);
  switch(method){
   case "settings":return JSON.stringify({user:who,repos});
   case "request":
    if(args.id!==id||who!=="alice")throw Error();
    return JSON.stringify({user:who,app:"pside",repo:"studio/tickets",write:true,usable:repos.some(r=>r.repo==="studio/tickets")});
   case "connect":
    if(!args.ticket)return JSON.stringify({pending:true,ticket:id});
    if(args.ticket!==id || !["studio/tickets","studio/hello","*"].includes(args.repo)) throw Error();
    repos.push({repo:args.repo,write:args.write,grants:args.repo==="*"?
      [{app:"pside",repo:"*",write:false},{app:"git",repo:"studio/tickets",write:false}]:[]});
    return JSON.stringify({ready:true});
   case "decide":
    if(args.id!==id||!args.allow)throw Error();
    repos[1].grants.push({app:"pside",write:true});
    return;
   case "branches":
     if(args.repo==="*") return JSON.stringify({status:200,body:JSON.stringify([
       {full_name:"Studio/Tickets",private:true},{full_name:"Studio/Samples"},{full_name:"<img>"}])});
     return JSON.stringify({status:200,body:JSON.stringify([{name:"main",commit:{sha:"abcde".repeat(8)},protected:true}])});
   case "revoke":
     for (const row of repos) row.grants=row.grants.filter(g=>g.app!==args.app||(g.repo||row.repo)!==args.repo);
     return;
   case "disconnect":repos=repos.filter(r=>r.repo!==args.repo);return;
   default:throw Error("Unknown action");
  }
 }
});
export const dock={open(app,path){window.opened=[app,path]}};
`;
for (const engine of ["chromium", "webkit"]) {
  const browser = await pw[engine].launch({
    executablePath:
      engine === "chromium" ? process.env.CHROME : process.env.WEBKIT,
  });
  try {
    const page = await browser.newPage({
      viewport: { width: 1060, height: 805 },
    });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("dialog", (d) => {
      errors.push("Native dialogs are unavailable in Home");
      void d.dismiss();
    });
    page.setDefaultTimeout(5000);
    await page.route("**/*", async (r) => {
      const { origin, pathname } = new URL(r.request().url());
      assert.equal(origin, "https://github.test");
      const assets = {
        "/": "site/index.html",
        "/app.css": "site/app.css",
        "/app.js": "site/app.js",
        "/icon.svg": "appstore/img/icon.svg",
      };
      if (pathname === "/common/common-lib.js")
        return r.fulfill({ contentType: "text/javascript", body: mock });
      if (!assets[pathname]) return r.fulfill({ status: 404 });
      return r.fulfill({
        path: fileURLToPath(new URL(assets[pathname], root)),
      });
    });
    const el = (id) => page.locator("#" + id);
    await page.goto(
      "https://github.test/?request=" +
        "a".repeat(32) +
        "&app=impersonator&repo=other/org",
    );
    await el("question").waitFor();
    assert.match(
      await el("question").textContent(),
      /@pside .*studio\/tickets/,
    );
    assert.equal(await el("repo").inputValue(), "studio/tickets");
    assert(await el("allow").isDisabled());
    assert.equal(await page.locator('input[type="password"]').count(), 0);
    await el("connect").click();
    await page.locator("#allow:enabled").click();
    await el("back").click();
    assert.deepEqual(await page.evaluate(() => window.opened), ["pside", "/"]);
    const card = page.locator("article").filter({ hasText: "studio/tickets" });
    await card.locator(".grant").waitFor();
    await card.getByText("Branches", { exact: true }).click();
    await card.getByText("main", { exact: false }).waitFor();
    if (engine === "chromium" && process.argv.includes("--screenshot"))
      await page.screenshot({
        path: fileURLToPath(new URL("appstore/img/screenshot-1.png", root)),
        fullPage: true,
      });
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
    assert.equal(await el("coverage").inputValue(),"all");
    assert.equal(await el("connect").innerText(),"Add token in Vault");
    assert.equal(await el("scope-select").inputValue(),"read");
    assert(await el("repo-field").isHidden());
    assert(await page.evaluate(()=>document.body.scrollWidth <= innerWidth));
    if (process.env.PSIDE_SCREENSHOTS) await page.screenshot({path:resolve(process.env.PSIDE_SCREENSHOTS,engine+"-setup-mobile.png"),fullPage:true});
    await page.setViewportSize({width:1160,height:846});
    if (process.env.PSIDE_SCREENSHOTS) await page.screenshot({path:resolve(process.env.PSIDE_SCREENSHOTS,engine+"-setup.png")});
    await el("connect").click();
    assert.match(await el("review-detail").innerText(),/private and future/);
    await el("cancel").click();
    assert.equal(await page.evaluate(()=>window.seen.filter(([k])=>k==="connect").length),0);
    await el("connect").click();
    await el("proceed").click();
    const all=page.locator("article").filter({hasText:"All accessible repositories"});
    await all.getByText("List repositories",{exact:true}).click();
    await all.getByText("studio/tickets · private",{exact:true}).waitFor();
    assert.equal(await all.locator("img").count(),0);
    await all.locator("input").fill("tickets");
    assert.equal(await all.locator("li[data-repo]:visible").count(),1);
    await all.getByText("Branches",{exact:true}).first().click();
    await all.getByText("main",{exact:false}).waitFor();
    await all.locator(".grant").filter({hasText:"@git"}).getByText("Revoke").click();
    await all.locator(".grant").filter({hasText:"@git"}).waitFor({state:"detached"});
    assert.equal(await all.locator(".grant").count(),1);
    assert.deepEqual(await page.evaluate(()=>window.seen.filter(([k])=>k==="revoke").at(-1)),
      ["revoke",{app:"git",repo:"studio/tickets"}]);
    await el("coverage").selectOption("one");
    await el("repo").fill("https://github.com.evil.test/owner/app");
    assert(await el("connect").isDisabled());
    await el("repo").fill("https://github.com/Studio/Hello.git");
    await el("connect").click();
    await page.locator("article").filter({hasText:"studio/hello"}).waitFor();
    assert.deepEqual(errors, []);
    console.log(engine, "GitHub owner and permission controls passed");
  } finally {
    await browser.close();
  }
}
