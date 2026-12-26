// Load the real GitHub panel inside a cross-origin, sandboxed Home frame.
// Only Home and the clientPlugin boundary are simulated. All URLs below
// are intercepted locally. The fixture neither creates nor accepts tokens.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { resolve } from "node:path";
const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const here = "https://pside.test";
const home = "https://home.test";
const source = new URL("../", import.meta.url);
const installed = (await readFile(new URL("index.html", source), "utf-8"))
  .replace("<head>", '<head><meta name="pside-host" content="psibase"/>')
  .replace('<script src="sdk/jszip.js"></script>', "")
  .replace(
    '<script type="module" src="desk.mjs"></script>',
    `<script type="module">
    import {attachGitHub} from './github-panel.mjs';
    const local={key:"key",revision:0,repo:null,files:new Map()};
    const gh=attachGitHub({current:()=>local,read:()=>null});
    await gh.startVault();
    addEventListener("message",e=>{
      if(e.data?.type==="hello") document.querySelector("#repository").showModal();
    });
    parent.postMessage("ready","https://home.test");
  </script>`,
  );
const mock = `
  const state={service:"pside",user:"alice",session:1};
  let pending, grant;
  const plugin={
    state:()=>state,
    onState:fn=>fn(state),
    async callAs(user,method,args){
      if(!method.startsWith("github_")||user!=="alice") throw Error("invalid scope");
      const cmd={action:method.slice(7),...args};
      window.seen??=[];window.seen.push(cmd);
      if(cmd.action==="authorize"){pending=cmd;return "f".repeat(32)}
      if(cmd.action==="poll"&&pending&&cmd.id==="f".repeat(32)){
        grant={ready:true,state:"ready",grant:"d".repeat(32),write:pending.write,scope:pending.repo};
        pending=null;
        return JSON.stringify(grant);
      }
      if(cmd.action==="status") return JSON.stringify(grant??{ready:false,state:"missing"});
      if(cmd.action==="execute"){
        if(!grant||cmd.grant!==grant.grant)throw Error("Missing grant");
        const sha="1".repeat(40),tree="2".repeat(40);
        const data={
          repositories:[{full_name:"Team/Archive",private:true}],
          ref:{ref:"refs/heads/main",object:{type:"commit",sha}},
          commit:{sha,parents:[],tree:{sha:tree}},
          tree:{sha:tree,truncated:false,tree:[]},
        }[JSON.parse(cmd.operation).op];
        if(!data) throw Error("Unexpected operation");
        return JSON.stringify({status:200,body:JSON.stringify(data),headers:{}});
      }
      if(cmd.action==="release"){grant=null;return}
      throw Error("Unexpected action");
    }
  };
  export const clientPlugin=()=>plugin;
  export const dock={open(app,path){if(app!=="github"||path!=="/?request="+"f".repeat(32)) throw Error("Bad route")}};
`;
for (const engine of ["chromium", "webkit"]) {
  const browser = await pw[engine].launch({
    executablePath:
      engine === "chromium" ? process.env.CHROME : process.env.WEBKIT,
  });
  try {
    const page = await browser.newPage({
      viewport: { width: 1310, height: 900 },
    });
    page.setDefaultTimeout(4500);
    const direct = [],
      errors = [];
    page.on("pageerror", (e) => {
      errors.push(e.message);
      console.error(e.message);
    });
    await page.route("**/*", async (r) => {
      const { origin, pathname } = new URL(r.request().url());
      if (origin === home)
        return r.fulfill({
          contentType: "text/html",
          body: `<script>
        addEventListener("message",e=>{if(e.data==="ready")e.source.postMessage({dock:1,type:"hello",account:"alice",supervisor:true},"https://pside.test")})
      </script><iframe style="width:100%;height:96vh" sandbox="allow-same-origin allow-scripts" src="https://pside.test/"></iframe>`,
        });
      if (origin === "https://api.github.com") {
        const headers = {
          "access-control-allow-origin": "*",
          "access-control-allow-headers": "accept,x-github-api-version",
          "access-control-allow-methods": "GET,OPTIONS",
        };
        if (r.request().method() === "OPTIONS")
          return r.fulfill({ status: 204, headers });
        direct.push(r.request());
        return r.fulfill({ status: 403, headers, body: "{}" });
      }
      if (origin !== here) return r.abort();
      if (pathname === "/")
        return r.fulfill({ contentType: "text/html", body: installed });
      if (pathname === "/sdk/deps/common-lib.js")
        return r.fulfill({ contentType: "text/javascript", body: mock });
      if (!/^\/[\w.-]+\.(?:mjs|svg|css)$/.test(pathname)) return r.abort();
      return r.fulfill({
        contentType: pathname.endsWith(".css")
          ? "text/css"
          : pathname.endsWith(".svg")
            ? "image/svg+xml"
            : "text/javascript",
        body: await readFile(new URL(pathname.slice(1), source)),
      });
    });
    await page.goto(home);
    const f = page.frameLocator("iframe"),
      el = (id) => f.locator("#" + id);
    await el("git-remote").waitFor();
    await el("git-remote").click();
    await el("gh-vault").waitFor();
    assert.equal(await el("gh-token").count(), 0);
    assert.equal(await el("gh-owner").textContent(), "@alice");
    await el("gh-repo").fill("Team/Repo");
    await el("gh-branch").fill("main");
    assert.equal(
      new URL(await el("gh-new-token").getAttribute("href")).searchParams.get(
        "contents",
      ),
      "read",
    );
    await el("gh-connect").click();
    await el("gh-vault-note").filter({ hasText: "fetch only" }).waitFor();
    await el("gh-write").check();
    await el("gh-connect").click();
    await el("gh-vault-note").filter({ hasText: "fetch and push" }).waitFor();
    await el("gh-fetch").click();
    await el("gh-review").waitFor();
    const calls = await el("gh-vault").evaluate(() => window.seen);
    assert.equal(calls.filter((c) => c.action === "execute").length, 3);
    assert(calls.every((c) => c.action === "poll" || c.repo === "team/repo"));
    assert.equal(direct.length, 0);
    await el("gh-remember").uncheck();
    await el("gh-fetch").click();
    await el("gh-status").filter({ hasText: "GitHub denied" }).waitFor();
    assert.equal(direct.length, 1);
    assert.equal(await direct[0].headerValue("authorization"), null);
    await el("gh-forget").click();
    await el("gh-confirm").click();
    await el("gh-status").filter({ hasText: "Removed" }).waitFor();
    assert(await el("gh-forget").isHidden());
    await el("gh-repo").fill("");
    await el("gh-permission").selectOption("all");
    await el("gh-connect").click();
    await el("gh-discover").click();
    await el("gh-pick").selectOption("team/archive");
    assert.equal(await el("gh-repo").inputValue(), "team/archive");
    assert.equal(await el("gh-branch").inputValue(), "");
    await el("gh-vault-note").filter({hasText:"All repositories"}).waitFor();
    await el("gh-forget").click();
    assert.match(await el("gh-detail").innerText(), /all repositories/);
    await el("gh-confirm").click();
    await el("gh-status").filter({hasText:"Removed"}).waitFor();
    const more = await el("gh-vault").evaluate(() => window.seen);
    assert.equal(more.filter(c => c.action === "release").at(-1).repo, "*");
    assert.deepEqual(JSON.parse(more.filter(c=>c.repo==="*" && c.action==="execute")[0].operation),
      {op:"repositories",page:1});
    assert.equal(direct.length,1);
    assert.deepEqual(errors, []);
    console.log(engine, "installed GitHub view passed");
  } finally {
    await browser.close();
  }
}
