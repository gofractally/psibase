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
    async callAs(user,method,{request}){
      if (method!=="github_http"||user!=="alice") throw Error("invalid scope");
      const cmd=JSON.parse(request);
      window.seen??=[];window.seen.push(cmd);
      if(cmd.action==="setup"){pending=cmd;return JSON.stringify({ready:false,pending:true})}
      if(cmd.action==="status"){
        if(pending && pending.ticket===cmd.ticket){
          grant={ready:true,state:"ready",version:"credential-1",policy:{origin:"https://api.github.com",auth:"bearer",delegated:false,routes:[{method:pending.write?"PATCH":"GET"}]}};
          pending=null;
        }
        return JSON.stringify(grant??{ready:false,state:"missing"});
      }
      if(cmd.action==="request"){
        if(!grant||cmd.version!==grant.version)throw Error("Missing credential");
        const sha="1".repeat(40),tree="2".repeat(40);
        const data={
          "/git/ref/heads/main":{ref:"refs/heads/main",object:{type:"commit",sha}},
          ["/git/commits/"+sha]:{sha,parents:[],tree:{sha:tree}},
          ["/git/trees/"+tree+"?recursive=1"]:{sha:tree,truncated:false,tree:[]},
        }[cmd.path];
        if(!data) throw Error("Unexpected path");
        return JSON.stringify({status:200,body:JSON.stringify(data),headers:{}});
      }
      if(cmd.action==="forget"){grant=null;return '{}'}
      throw Error("Unexpected action");
    }
  };
  export const clientPlugin=()=>plugin;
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
    assert.equal(calls.filter((c) => c.action === "request").length, 3);
    assert(calls.every((c) => c.repo === "team/repo"));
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
    assert.deepEqual(errors, []);
    console.log(engine, "installed GitHub view passed");
  } finally {
    await browser.close();
  }
}
