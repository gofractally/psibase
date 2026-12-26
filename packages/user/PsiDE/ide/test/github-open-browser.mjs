// Exercise the real desk, GitHub bridge, Git object checks and IndexedDB.
// Only the Home session and Github client-plugin RPC boundary are simulated.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import { serve } from "../host.mjs";
import { commit } from "../git.mjs";
import { describe } from "./github-full-fixture.mjs";
const pw = createRequire(
  process.env.PLAYWRIGHT_CORE ? resolve(process.env.PLAYWRIGHT_CORE, "package.json") : import.meta.url,
)("playwright-core");
const service = await serve({ port: 0 });
const origin = "http://127.0.0.1:" + service.address().port;
const utf8 = text => new TextEncoder().encode(text);
const app = text => new Map([
  ["pside.json", utf8('{"entry":"src/app.js"}')],
  ["release/psibase.json", utf8('{"account":"orchard"}')],
  ["src/app.js", utf8(text)],
]);
const author = "Fixture <local@example.test>";
const first = await commit(app("start"), null, "First", author, 1);
const main = await commit(app("main"), first, "Main", author, 2);
const other = await commit(app("branch"), main, "Release", author, 3);
const docs = await commit(new Map([["README.md", utf8("Docs")]]), null, "Docs", author, 1);
const panel = await readFile(new URL("../github-panel.mjs", import.meta.url), "utf8");
const bridge = `
  import {githubVault as create} from './github-vault.mjs';
  export { repository } from './github-vault.mjs';
  export function githubVault(onChange) {
    const user = sessionStorage.getItem("mock-user") || "alice";
    const parent = {}, loc = {origin:"https://pside.test"};
    const frame = {parent,location:loc,document:{querySelector:()=>true},addEventListener(type,fn){
      if(type==="message")fn({source:parent,origin:"https://home.test",data:{dock:1,type:"hello",account:user,supervisor:true}});
    }};
    const state={service:"pside",session:1,user};
    const plugin={state:()=>state,
      live(req, send) {
        if (!req.github) throw Error("Wrong live provider");
        window.changeRevision=revision=>send({answer:{kind:"data",data:{user,github:revision.repeat(64)},errors:[]}});
        window.changeRevision("a");
        return () => {delete window.changeRevision;};
      },onState(fn){window.endHomeSession=()=>{state.user=null;state.session++;fn()}},callAs:window.ghRPC};
    return create(onChange,frame,async()=>({clientPlugin:()=>plugin,dock:{open(){}}}));
  }
`;
async function run(engine) {
  const browser = await pw[engine].launch({ executablePath: engine === "chromium" ? process.env.CHROME : process.env.WEBKIT });
  try {
    const page = await browser.newPage({viewport:{width:1280,height:840}});
    page.setDefaultTimeout(7000);
    const errors = [], seen = [], direct = [];
    let shared = false, pause = false, grant = "1".repeat(32), revokeAtClone = false;
    page.on("pageerror", e => errors.push(e.message));
    await page.exposeFunction("ghRPC", async (user, method, args) => {
      assert.equal(user, "alice");

      if (method === "github_authorize") {
        assert.equal(args.repo, "*"); assert.equal(args.write, false);
        return "2".repeat(32);
      }
      if (method === "github_poll") shared = true;
      if (method === "github_status" || method === "github_poll")
        return JSON.stringify(shared ? { ready:true, write:false, scope:"*", grant } : { ready:false, state:"missing" });
      if (method === "github_cancel") return "null";
      assert.equal(method, "github_execute");
      assert.equal(args.grant, grant);
      const op = JSON.parse(args.operation);
      seen.push(op.op);
      const good = args.repo === "org/orchard";
      const source = good ? other : docs;
      let data;
      if (op.op === "repositories") data = [{full_name:"org/orchard",private:true},{full_name:"team/docs",private:false},
        ...Array.from({length:10}, (_,i) => ({full_name:"team/example-" + i,private:false}))];
      else if (op.op === "repository") data = { default_branch:"main" };
      else if (op.op === "branches") data = [{name:"main",commit:{sha:good?main.head:docs.head},protected:false},
        {name:"release/week",commit:{sha:source.head},protected:false}];
      else if (["commit","tree","blob"].includes(op.op)) data = describe(source.objects,op.sha);
      else throw Error("Unexpected operation " + op.op);
      if (revokeAtClone && op.op === "blob") shared = false;
      if (pause) await new Promise(done => setTimeout(done, 300));
      return JSON.stringify({ status:200, body:JSON.stringify(data), headers:{} });
    });
    await page.route("**/*", async route => {
      const url = new URL(route.request().url());
      if (url.origin !== origin) {
        direct.push(url.origin); return route.abort();
      }
      if (url.pathname === "/live-query.mjs") return route.fulfill({contentType:"text/javascript",body:
        "export const query = { request: obj=>obj, read: obj=>obj }"});
      if (url.pathname === "/github-panel.mjs") return route.fulfill({
        contentType:"text/javascript", body:panel.replace('from "./github-vault.mjs"', 'from "./mock-github.mjs"'),
      });
      if (url.pathname === "/mock-github.mjs") return route.fulfill({contentType:"text/javascript", body:bridge});
      await route.continue();
    });
    const id = name => page.locator("#" + name);
    const click = name => id(name).click();
    const idle = () => page.locator("#op-controls:not([disabled])").waitFor({state:"attached"});
    try {
      await page.goto(origin);
      await page.waitForFunction(() => document.getElementById("source").value.length > 0);
      const old = await id("project").inputValue();
      const edit = (await id("source").inputValue()) + "\n// my unfinished edits";
      await id("source").fill(edit);
      await click("open");
      await click("op-access");
      await idle();
      assert.deepEqual(seen, ["repositories"]);
      assert.match(await id("op-bulk").innerText(), /12/);
      await id("op-filter").fill("Not a match");
      await id("op-only").check();
      assert.match(await id("op-list").innerText(), /No matches/);
      await id("op-filter").fill("");
      assert.match(await id("op-list").innerText(), /Check the matching/);
      await id("op-only").uncheck();
      assert.deepEqual(seen, ["repositories"]);
      await click("op-scan");
      await idle();
      assert.match(await id("op-bulk").innerText(), /8/);
      assert(!seen.includes("blob"));
      pause = true;
      await click("op-bulk");
      await click("op-stop");
      await idle();
      pause = false;
      assert.match(await id("op-status").innerText(), /Stopped/);
      assert.match(await id("op-bulk").innerText(), /8/);
      await click("op-bulk");
      await idle();
      assert(await id("op-bulk").isHidden());
      assert(!seen.includes("blob"));
      await id("op-only").check();
      assert.equal(await page.locator("#op-list button").count(),1);
      await page.locator("#op-list button").click();
      await idle();
      assert.equal(await id("op-branch").inputValue(),"main");
      await id("op-branch").selectOption("release/week");
      await idle();
      assert.match(await id("op-status").innerText(), /@orchard/);
      if (process.env.GITHUB_OPEN_SHOTS) await page.screenshot({path:resolve(process.env.GITHUB_OPEN_SHOTS,engine+"-open.png")});
      const cleared = async () => {
        await id("op-access").filter({hasText:"Check access again"}).waitFor();
        for (const part of ["list", "branch", "target", "count", "bulk"])
          assert.equal(await id("op-" + part).textContent(), "", part);
        assert.equal(await id("op-filter").inputValue(), "");
        assert(await id("op-catalog").isHidden());
        assert(await id("op-confirm").isDisabled());
        assert.equal(await id("project").inputValue(), old);
      };
      const reopen = async () => {
        shared = true;
        await click("op-access");
        await idle();
        await page.locator('#op-list [data-repo="org/orchard"]').click();
        await idle();
        await id("op-branch").selectOption("release/week");
        await idle();
        assert(await id("op-confirm").isEnabled());
      };
      const beforeFocus = seen.length;
      await page.evaluate(() => window.dispatchEvent(new Event("focus")));
      await page.waitForTimeout(40);
      assert.equal(await id("op-branch").inputValue(),"release/week");
      assert.equal(seen.length,beforeFocus);
      grant = "3".repeat(32); // same account and scope, different approval
      await page.evaluate(()=>window.dispatchEvent(new Event("focus")));
      await cleared();
      await reopen();
      shared = false;
      await page.evaluate(()=>document.dispatchEvent(new Event("visibilitychange")));
      await cleared();
      await reopen();
      pause = true;
      await click("op-scan");
      grant = "4".repeat(32);
      await page.evaluate(()=>window.changeRevision("b"));
      await cleared();
      pause = false;
      await reopen();
      revokeAtClone = true;
      await click("op-confirm");
      await cleared();
      assert.equal(await id("source").inputValue(),edit);
      revokeAtClone = false;
      await reopen();
      await click("op-confirm");
      await id("op-dialog").waitFor({state:"hidden"});
      const copy = await id("project").inputValue();
      assert.notEqual(copy,old);
      assert.equal(await id("source").inputValue(),"branch");
      await page.reload();
      await page.waitForFunction(copy=>document.getElementById("project").value===copy,copy);
      const actual = await page.evaluate(async (copy) => {
        const read = r=>new Promise((resolve,reject)=>{r.onsuccess=()=>resolve(r.result);r.onerror=()=>reject(r.error)});
        const db = await read(indexedDB.open("pside-sources"));
        const git = await read(db.transaction("projects").objectStore("projects").get("git/"+copy));
        db.close();
        return [git.head,git.branch,git.commits.size,git.upstreams.get(git.branch)];
      },copy);
      assert.deepEqual(actual,[other.head,"release/week",3,{repo:"org/orchard",branch:"release/week"}]);
      // Switching the Home account with a dirty private checkout open hides the
      // project, even on restart. Returning to the original owner restores edits.
      await id("source").fill("branch with private edit");
      await Promise.all([
        page.waitForEvent("framenavigated", frame => frame === page.mainFrame()),
        page.evaluate(()=>{sessionStorage.setItem("mock-user","bob");window.endHomeSession()}),
      ]);
      await page.waitForFunction(old=>document.getElementById("project")?.value === old &&
        document.getElementById("source")?.value.length > 0,old);
      assert(!(await id("project").innerText()).includes("org/orchard"));
      assert.equal(await id("source").inputValue(),edit);
      await page.evaluate(()=>sessionStorage.removeItem("mock-user"));
      await page.reload();
      await page.waitForFunction(()=>document.getElementById("source")?.value === "branch with private edit");
      await id("project").selectOption(old);
      await page.waitForFunction(edit=>document.getElementById("source").value===edit,edit);
      await page.setViewportSize({width:375,height:700});
      await click("open");
      await idle();
      await id("op-filter").fill("docs");
      assert.equal(await page.locator("#op-list button").count(),1);
      await page.locator("#op-list button").click();
      await idle();
      assert(await id("op-confirm").isDisabled());
      assert(await id("op-dialog").evaluate(el=>el.scrollWidth<=el.clientWidth));
      if (process.env.GITHUB_OPEN_SHOTS) await page.screenshot({path:resolve(process.env.GITHUB_OPEN_SHOTS,engine+"-open-mobile.png")});
      await page.evaluate(()=>window.endHomeSession());
      await idle();
      assert.equal(await id("op-list").innerText(),"");
      assert(await id("op-confirm").isDisabled());
      await click("op-close");
      assert(!(await id("project").innerText()).includes("org/orchard"));
      assert.equal(await id("source").inputValue(),edit);
      assert.deepEqual(errors,[]);
      assert.deepEqual(direct,[]);
      console.log(engine, "OK read grant, metadata-only quick and bulk discovery, cancellation, three-commit clone, persisted upstream, local edits, mobile filter, session reset");
    } catch (e) {
      console.error(errors,await id("op-status").textContent());
      throw e;
    }
  } finally { await browser.close(); }
}
try { for(const engine of ["chromium","webkit"]) await run(engine); } finally { service.close(); }
