// node test/home-offline.mjs GIT_RELEASE [HOME_DIST]
// Use Home's built UI and both service workers. Only the initial signed-in
// account and installed-app list are fixtures. The server stops before relaunch.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:https";
import { X509Certificate, createHash } from "node:crypto";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";

import { fileURLToPath } from "node:url";

if (!process.argv[2]) throw Error("Pass an assembled Git release directory.");
const site = path.resolve(process.argv[2], "site");
const root = path.resolve(
  process.argv[3] ||
    fileURLToPath(new URL("../../Home/ui/dist", import.meta.url)),
);
const errors = [];
let fixtures = 0;
const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? path.join(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const engine = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const bin = engine === "webkit" ? process.env.WEBKIT : process.env.CHROME;
const tmp = mkdtempSync(path.join(tmpdir(), "home-git-"));
const files = {
  ".html": "text/html",
  ".js": "application/javascript",
  ".mjs": "text/javascript",
  ".css": "text/css",
  ".webmanifest": "application/manifest+json",
  ".png": "image/png",
  ".svg": "image/svg+xml",
  ".wasm": "application/wasm",
  ".json": "application/json",
};
const pem = path.join(tmp, "cert.pem"),
  key = path.join(tmp, "key.pem");
execFileSync(
  "openssl",
  [
    "req",
    "-new",
    "-newkey",
    "rsa:2048",
    "-x509",
    "-nodes",
    "-subj",
    "/CN=*.ide.localhost",
    "-keyout",
    key,
    "-out",
    pem,
    "-days",
    "1",
  ],
  { stdio: "ignore" },
);
const cert = readFileSync(pem);
const digest = createHash("sha256")
  .update(
    new X509Certificate(cert).publicKey.export({ type: "spki", format: "der" }),
  )
  .digest("base64");
const server = createServer(
  { cert, key: readFileSync(key) },
  (request, response) => {
    const app = request.headers.host.startsWith("git.");
    if (!app && !request.headers.host.startsWith("home."))
      return response.writeHead(404).end();
    let pathname = new URL(request.url, "https://localhost").pathname;
    if (app && pathname === "/common/common-lib.js") {
      return response.writeHead(200, { "content-type": "text/javascript" })
        .end(`
      const home='https://home.ide.localhost:${server.address().port}';
      export const clientPlugin=()=>({
        onSession(){},onState(say){
          say({status:'starting'});
          window.addEventListener('message',ev=>{
            if(ev.source!==parent||ev.origin!==home||ev.data?.dock!==1)return;
            const {type,word}=ev.data;
            if(type==='word')parent.postMessage({dock:1,type:'hello',word,path:location.pathname},home);
            if(type==='hello')say({status:'live',service:'git',user:'alice',session:1});
          });
          parent.postMessage({dock:1,type:'ask-word'},home);
        },
        async callAs(user,method,{request}){
          if(user!=='alice'||method!=='repository')throw Error('Unexpected call');
          const op=JSON.parse(request).op;
          if(op==='list')return "[]";
          if(op==='permissions')return JSON.stringify({creators:[],requests:[]});
          throw Error('Unexpected request');
        }
      })`);
    }
    if (pathname === "/common/whoami")
      return response
        .writeHead(200, {
          "Content-Type": "application/json",
          "Cache-Control": "no-store",
        })
        .end(JSON.stringify({ account: "alice" }));
    if (pathname === "/" || pathname.startsWith("/@")) pathname = "/index.html";
    try {
      const file = path.join(app ? site : root, pathname);
      let bytes = readFileSync(file);
      if (
        !app &&
        pathname.startsWith("/assets/index-") &&
        pathname.endsWith(".js") &&
        request.headers["sec-fetch-dest"] === "script"
      ) {
        const script = bytes
          .toString()
          .replace(
            /myApps:\w+\(\w+=>[^\n]*?\.myApps\)\)\)\),apps:/,
            'myApps:say=>{queueMicrotask(()=>say({data:[{account:"git",name:"Git",category:"tools",line:"Versions",icon:"",preAdded:false}]}));return()=>{}},apps:',
          );
        if (!script.includes('line:"Versions"')) throw Error("Missing fixture");
        fixtures++;
        bytes = Buffer.from(script);
      }
      const headers = {
        "Content-Type": files[path.extname(file)] || "application/octet-stream",
        "Cache-Control": "no-cache",
      };

      if (app)
        headers["Content-Security-Policy"] = readFileSync(
          path.join(site, "_csp"),
          "utf8",
        ).replaceAll("{{root}}", "ide.localhost:" + server.address().port);
      response.writeHead(200, headers).end(bytes);
    } catch {
      response.writeHead(404).end();
    }
  },
);
const listen = (port) =>
  new Promise((resolve) => server.listen(port, "127.0.0.1", resolve));
const stop = () =>
  new Promise((resolve) => {
    server.close(resolve);
    server.closeAllConnections();
  });
await listen(0);
const port = server.address().port;
const home = "https://home.ide.localhost:" + port;
const app = "https://git.ide.localhost:" + port;
let context, page;
async function launch(cold) {
  context = await pw[engine].launchPersistentContext(
    path.join(tmp, "profile"),
    {
      executablePath: bin,
      headless: true,
      ignoreHTTPSErrors: true,
      viewport: { width: 1440, height: 900 },
      ...(engine === "chromium"
        ? {
            args: [
              "--ignore-certificate-errors-spki-list=" + digest,
              "--disable-background-networking",
              "--disable-sync",
              "--host-resolver-rules=MAP *.ide.localhost 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
            ],
          }
        : {}),
    },
  );
  context.setDefaultTimeout(7500);
  if (cold) await context.setOffline(true);
  page = await context.newPage();
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => {
    if (m.type() === "error" && !m.text().includes("Failed to load resource"))
      console.error("browser", m.text().slice(0, 150));
  });
  if (!cold)
    await page.addInitScript(() => {
      if (top === window)
        localStorage.setItem(
          "home.dock.v1",
          JSON.stringify({ alice: [{ app: "git", name: "Git" }] }),
        );
    });
  await page.goto(cold ? home + "/" : home + "/@git/");
  if (!cold) {
    await page.waitForFunction(() => navigator.serviceWorker?.controller);
    if (!(await page.locator('iframe[data-app="git"]').count()))
      await page.getByText("Git", { exact: true }).first().click();
  }
}
try {
  await launch(false);
  const online = page.frameLocator('iframe[data-app="git"]');
  await online
    .locator("#ready")
    .filter({ hasText: "Ready for offline use" })
    .waitFor();
  assert.equal(await online.locator("header").isVisible(), false);
  assert.equal(await online.locator("h1").innerText(), "My repositories");
  await page.waitForFunction(() =>
    JSON.parse(
      localStorage.getItem("home.offline.logins.v1") || "{}",
    ).apps?.some((entry) => entry.app === "git"),
  );
  console.log(
    "Home successfully registered Git using real postMessage and online installer.",
    fixtures,
    await page.evaluate(() => navigator.serviceWorker.controller.scriptURL),
  );
  await context.close();
  await stop();
  const cold = async () => {
    await launch(true);
    assert.equal(await page.evaluate(() => navigator.onLine), false);
    assert.equal(
      await page.evaluate(() => navigator.serviceWorker.controller.scriptURL),
      home + "/sw.js",
    );
    const tile = page.locator('[data-offline-app="git"]');
    await tile.waitFor();
    await tile.click();
    const f = page.frameLocator("dialog.offline-app iframe");
    await f.locator("#name").waitFor();
    assert.equal(await f.locator("header").isVisible(), false);
    assert.equal(await f.locator("h1").innerText(), "Offline copies");
    assert.equal(
      await f
        .locator("body")
        .evaluate(() => navigator.serviceWorker.controller.scriptURL),
      app + "/__offline__/sw.js",
    );
    assert.equal(
      await f.locator("body").evaluate(() => navigator.onLine),
      false,
    );
    assert(await f.locator("#keys").isHidden());
    return f;
  };
  const f = await cold();
  await f.locator("#name").fill("home-test");
  await f.locator("#new button").click();
  await f.locator("#title").filter({ hasText: "home-test" }).waitFor();
  assert(await f.locator("#share").isHidden());
  for (const [i, value] of ["abc", "changed"].entries()) {
    await f.locator("#save").click();
    await f
      .locator("#files")
      .setInputFiles({
        name: "hello.txt",
        mimeType: "text/plain",
        buffer: Buffer.from(value),
      });
    await f.locator("#note").fill("Home version " + i);
    await f.locator("#save-form button").click();
    await f.locator(".revision").nth(i).waitFor();
  }
  console.log("First offline Home cold launch: two revisions");
  await context.close();
  const second = await cold();
  const history = second.locator(".revision");
  await history.nth(1).waitFor();
  await history.last().click();

  await second.locator("#restore").click();
  await second.locator("#approve").click();
  await history.nth(2).waitFor();
  await history.first().click();
  await second.locator("#changes summary").click();
  const diff = await second.locator("#changes pre").innerText();
  assert.match(diff, /^\+abc$/m);
  assert.match(diff, /^-changed$/m);
  assert.deepEqual(errors, []);
  if (process.env.GIT_SCREENSHOT)
    await page.screenshot({ path: process.env.GIT_SCREENSHOT });
  console.log(
    "Second real Home cold launch: 3 commits, restored exact patch. PASS",
  );
} catch (e) {
  console.error("ERR", e.message.slice(0, 440), errors, fixtures);
  console.log(
    await page
      ?.evaluate(() => [
        window.__home?.account,
        window.__home?.active,
        localStorage.getItem("home.offline.logins.v1"),
        document.body.innerText.slice(0, 320),
      ])
      .catch(() => null),
  );
  for (const f of page?.frames() || []) console.log(f.url().slice(0, 140));
  process.exitCode = 1;
} finally {
  await context?.close();
  if (server.listening) await stop();
  rmSync(tmp, { recursive: true, force: true });
}
