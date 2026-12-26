// Run against an uncompressed Git assembly: node test/offline.mjs RELEASE.
// A two-origin launcher replaces only Home and the online login, never the
// offline app, worker, storage, versioning or integrity checks.
import assert from "node:assert/strict";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { extname, join, resolve } from "node:path";

if (!process.argv[2]) throw Error("Pass the Git release directory.");
const site = join(resolve(process.argv[2]), "site");
const html = await readFile(join(site, "index.html"), "utf8");
const version = html.match(
  /<meta name="git-offline-version" content="([a-f0-9]{64})"/,
)?.[1];
assert(version, "Expected a Git assembly with offline support");
const { chromium } = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const dir = await mkdtemp(join(tmpdir(), "psibase-git-offline-"));
const mime = {
  ".mjs": "text/javascript",
  ".js": "text/javascript",
  ".css": "text/css",
  ".svg": "image/svg+xml",
};
const errors = [],
  hits = [];
let tamper = true,
  context,
  home,
  git;
const server = createServer(async (req, res) => {
  const send = (type, body) =>
    res
      .writeHead(200, {
        "content-type": type,
        "cache-control": "no-store",
        "x-test-private": "uncached",
      })
      .end(body);
  const origin = "http://" + req.headers.host;
  if (origin === home) {
    if (req.url === "/launcher.js") {
      const shell =
        '<!doctype html><iframe sandbox="allow-scripts allow-same-origin allow-downloads" width="1080" height="720" src="' +
        git +
        '/__offline__/index.html"></iframe>';
      return send(
        "text/javascript",
        "self.onfetch=e=>{if(e.request.mode==='navigate') e.respondWith(new Response(" +
          JSON.stringify(shell) +
          ",{headers:{'content-type':'text/html'}}))}",
      );
    }
    return send(
      "text/html",
      `<!doctype html><script>
      window.ready=0;
      onmessage=e=>{if(e.origin===${JSON.stringify(git)} && e.data?.type==="psibase-offline-ready")ready++};
      navigator.serviceWorker.register("/launcher.js");
    </script><iframe src="${git}/"></iframe>`,
    );
  }
  if (origin === git) {
    hits.push(req.url);
    if (req.url === "/") return send("text/html", html);
    if (req.url === "/common/common-lib.js")
      return send(
        "text/javascript",
        `
      export const clientPlugin=()=>({
        onSession(){},
        onState(fn){
          fn({status:"starting"});
          window.signIn=()=>fn({service:"git",user:"fixture-owner",session:1,status:"live"});
        },
        async callAs(user,method,{request}) {
          if(user!=="fixture-owner"||method!=="repository")throw Error("Unexpected broker call");
          const op=JSON.parse(request).op;
          if(op==="list")return "[]";
          if(op==="permissions")return JSON.stringify({requests:[],creators:[]});
          throw Error("Unexpected repository request");
        }
      });
    `,
      );
    // Change only the pre-cache response, leaving the running page intact.
    if (
      req.url === "/verify.mjs" &&
      tamper &&
      req.headers["sec-fetch-dest"] !== "script"
    )
      return send("text/javascript", "throw Error('Mismatched release')");
    if (
      /^\/(?:__offline__\/sw\.js|[a-z0-9-]+\.(?:m?js|css|svg))$/.test(req.url)
    ) {
      try {
        return send(
          mime[extname(req.url)],
          await readFile(join(site, req.url)),
        );
      } catch {}
    }
  }
  res.writeHead(404).end();
});
async function launch(profile, offline = false) {
  context = await chromium.launchPersistentContext(join(dir, profile), {
    executablePath: process.env.CHROME,
    headless: true,
    viewport: { width: 1200, height: 800 },
    args: [
      "--disable-background-networking",
      "--host-resolver-rules=" +
        (offline
          ? "MAP * ~NOTFOUND"
          : "MAP *.localhost 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1"),
    ],
  });
  if (offline) await context.setOffline(true);
  const page = await context.newPage();
  page.setDefaultTimeout(12000);
  page.on("pageerror", (e) => errors.push(e.message));
  let shell;
  if (offline) {
    page.on("response", (r) => {
      if (r.url() === git + "/__offline__/index.html") shell = r;
    });
    page.on("request", (r) => {
      const u = new URL(r.url());
      if (u.origin === git && !u.pathname.startsWith("/__offline__/"))
        errors.push("Unexpected offline request " + u.pathname);
    });
  }
  await page.goto(home);
  if (offline) {
    assert(shell?.fromServiceWorker());
    const csp = shell.headers()["content-security-policy"];
    assert(
      csp.includes("connect-src 'none'") &&
        csp.includes("frame-ancestors " + home),
    );
  }
  if (!offline) {
    assert.equal(await page.evaluate(() => window.ready), 0);
    await page
      .frameLocator("iframe")
      .locator("body")
      .evaluate(() => window.signIn());
  }
  return page;
}
const stop = () =>
  new Promise((done) => {
    server.close(done);
    server.closeAllConnections();
  });
async function offlineFrame(page) {
  const frame = page.frameLocator("iframe");
  await frame.locator("#name").waitFor();
  assert.deepEqual(
    await frame.locator("body").evaluate(() => ({
      path: location.pathname,
      online: navigator.onLine,
      worker: navigator.serviceWorker.controller?.scriptURL,
      shell: document.querySelector('meta[name="git-offline"]')?.content,
    })),
    {
      path: "/__offline__/index.html",
      online: false,
      worker: git + "/__offline__/sw.js",
      shell: "true",
    },
  );
  assert(
    !(await frame.locator("body").textContent()).includes("fixture-owner"),
  );
  assert(await frame.locator("#keys").isHidden());
  return frame;
}
try {
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  home = "http://home.localhost:" + server.address().port;
  git = "http://git.localhost:" + server.address().port;
  const bad = await launch("bad");
  await bad
    .frameLocator("iframe")
    .locator("#ready")
    .filter({ hasText: "unavailable" })
    .waitFor();
  assert.equal(
    await bad.evaluate(() => window.ready),
    0,
    "Corrupt files cannot signal readiness",
  );
  await context.close();
  tamper = false;
  const setup = await launch("good");
  await setup.waitForFunction(() => window.ready === 1);
  await setup.evaluate(async () => {
    await navigator.serviceWorker.ready;
  });
  const verified = await setup
    .frameLocator("iframe")
    .locator("body")
    .evaluate(async () => {
      const cache = await caches.open(
        (await caches.keys()).find((k) => k.startsWith("git-offline:")),
      );
      const urls = (await cache.keys()).map((k) => k.url);
      const copy = await cache.match(urls[0]);
      await cache.put("/__offline__/verify.mjs", new Response("corrupt"));
      const repaired = await (await import("/install.mjs")).installOffline();
      const fixed = await (await cache.match("/__offline__/verify.mjs")).text();
      return {
        scope: (await navigator.serviceWorker.getRegistrations()).map(
          (r) => r.scope,
        ),
        urls,
        secret: copy.headers.has("x-test-private"),
        ok: repaired && fixed !== "corrupt",
      };
    });
  assert.deepEqual(verified.scope, [git + "/__offline__/"]);
  assert(!verified.secret && verified.ok);
  for (const file of [
    "git-store.mjs",
    "versions.mjs",
    "offline-local.mjs",
    "index.html",
  ])
    assert(verified.urls.includes(git + "/__offline__/" + file));
  assert(verified.urls.every((url) => url.startsWith(git + "/__offline__/")));
  assert.equal(
    hits.filter((path) => path === "/common/common-lib.js").length,
    2,
  );
  await context.close();
  await stop();

  const first = await launch("good", true);
  const f = await offlineFrame(first);
  await f.locator("#name").fill("notes");
  await f.locator("#new button").click();
  await f.locator("#title").filter({ hasText: "notes" }).waitFor();
  assert(await f.locator("#share").isHidden());
  for (const [i, value] of ["abc", "changed"].entries()) {
    await f.locator("#save").click();
    await f.locator("#files").setInputFiles({
      name: "hello.txt",
      mimeType: "text/plain",
      buffer: Buffer.from(value),
    });
    await f.locator("#note").fill("Version " + (i + 1));
    await f.locator("#save-form button").click();
    await f.locator(".revision").nth(i).waitFor();
  }
  await context.close();

  const second = await launch("good", true);
  const reopened = await offlineFrame(second);
  const history = reopened.locator(".revision");
  await history.nth(1).waitFor();
  assert.equal(await history.count(), 2);
  assert(await reopened.locator("#share").isHidden());
  await history.last().click();
  await reopened.locator("#restore").click();
  await reopened.locator("#approve").click();
  await history.nth(2).waitFor();
  assert.equal(await history.count(), 3);
  await history.first().click();
  await reopened
    .locator("#changes summary")
    .filter({ hasText: "hello.txt" })
    .click();
  const diff = await reopened.locator("#changes pre").innerText();
  assert.match(diff, /^\+abc$/m);
  assert.match(diff, /^-changed$/m);
  assert.deepEqual(errors, []);
  console.log(
    "Git offline passed: verified installation, cache repair, two cold launches, save and restore.",
  );
} finally {
  await context?.close();
  if (server.listening) await stop();
  await rm(dir, { recursive: true, force: true });
}
