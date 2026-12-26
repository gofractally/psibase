// Run with yarn node e2e/offline-apps.mjs. The two sample apps have independent
// origins, storage and workers. Stop both the browser and the HTTPS server
// before launching Home again from the same profile in airplane mode.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash, X509Certificate } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:https";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";
import { build } from "vite";

const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "package.json") : import.meta.url)("playwright-core");
const engine = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const apps = ["notebook", "outline", "unprepared", "retired"];
const cards = apps.map((account) => ({ account, name: account.toUpperCase(), line: "Writing", category: "tools", icon: "", preAdded: false }));
const result = await build({
    logLevel: "error",
    build: { write: false },
    plugins: [{
        name: "offline-app-fixtures",
        enforce: "pre",
        transform(code, file) {
            if (!file.endsWith("/hooks-live.ts")) return;
            const source = code.replace(
                /myApps: fetched\(.*$/m,
                "myApps: (say) => { queueMicrotask(() => say({ data: " + JSON.stringify(cards) + " })); return () => {}; },",
            );
            assert.notEqual(source, code);
            return source;
        },
    }],
});
const built = new Map(result.output.map((file) => ["/" + file.fileName, file.type === "chunk" ? file.code : file.source]));

// The fixture implements just the standard dock handshake and offline protocol.
// No app name, title, path, profile or credentials are supplied to Home.
function online(home) {
    const post = (message) => parent.postMessage(message, home);
    const spoof = location.hostname.startsWith("unprepared.");
    let started = false;
    window.addEventListener("message", async (event) => {
        if (event.source !== parent || event.origin !== home || event.data?.dock !== 1) return;
        const { type, word } = event.data;
        if (type === "word" && !started) {
            started = true;
            // Even a real installed slot must finish its greeting first.
            if (spoof) post({ type: "psibase-offline-ready" });
            post({ dock: 1, type: "hello", word, path: location.pathname + location.search + location.hash });
        }
        if (type !== "hello") return;
        if (location.hostname.startsWith("retired.")) {
            post({ type: "psibase-offline-ready" });
            post({ type: "psibase-offline-unavailable" });
        } else if (!spoof) {
            const registration = await navigator.serviceWorker.register("/__offline__/sw.js");
            const worker = registration.installing || registration.waiting || registration.active;
            if (worker.state !== "activated") await new Promise((resolve) => {
                worker.addEventListener("statechange", () => {
                    if (worker.state === "activated") resolve();
                });
            });
            post({ type: "psibase-offline-ready" });
            // A valid frame cannot register another slot via a legacy or
            // generic message, or choose its own launch URL.
            post({ type: "cryptopoly-offline-ready" });
            post({ type: "psibase-offline-ready", app: "unprepared", account: "eve", url: home });
        }
        // Barrier after Home received the previous message.
        post({ type: "test-prepared" });
    });
    post({ dock: 1, type: "ask-word" });
}

function worker() {
    const page = "/__offline__/index.html";
    self.addEventListener("install", (event) => event.waitUntil(caches.open("fixture").then((cache) => cache.add(page))));
    self.addEventListener("fetch", (event) => {
        if (event.request.url === new URL(page, location.origin).href) event.respondWith(caches.match(page));
    });
}

function local(home) {
    window.addEventListener("message", (event) => {
        if (event.source !== parent || event.origin !== home) return;
        if (event.data?.dock) document.body.dataset.dock = "unexpected";
        if (event.data?.type !== "psibase-offline-user" || document.querySelector("input")) return;
        const input = document.createElement("input");
        input.value = event.data.account;
        document.body.append(input);
        parent.postMessage({ type: "psibase-offline-open" }, home);
    });
    parent.postMessage({ type: "psibase-offline-who" }, home);
}

const tmp = mkdtempSync(path.join(tmpdir(), "home-offline-apps-"));
const pem = path.join(tmp, "cert.pem");
const key = path.join(tmp, "key.pem");
execFileSync("openssl", [
    "req", "-new", "-newkey", "rsa:2048", "-x509", "-nodes", "-subj", "/CN=*.offline.localhost", "-keyout", key, "-out", pem, "-days", "1",
], { stdio: "ignore" });
const cert = readFileSync(pem);
const pin = createHash("sha256").update(new X509Certificate(cert).publicKey.export({ type: "spki", format: "der" })).digest("base64");
const mime = {
    ".html": "text/html",
    ".js": "text/javascript",
    ".css": "text/css",
    ".webmanifest": "application/manifest+json",
    ".png": "image/png",
    ".svg": "image/svg+xml",
};
let account = "alice";
const server = createServer({ cert, key: readFileSync(key) }, (request, response) => {
    const app = request.headers.host.split(".")[0];
    const { pathname } = new URL(request.url, "https://localhost");
    const send = (type, body) => response.writeHead(200, { "Content-Type": type, "Cache-Control": "no-store" }).end(body);
    if (app === "home") {
        if (pathname === "/common/whoami") return send("application/json", JSON.stringify({ account }));
        const file = pathname === "/" || pathname.startsWith("/@") ? "/index.html" : pathname;
        const body = built.get(file) ?? (/^\/(icons\/[-\w.]+|manifest\.webmanifest)$/.test(file) && readFileSync(new URL("../public" + file, import.meta.url)));
        if (body) return send(mime[path.extname(file)] || "application/octet-stream", body);
    } else if (apps.includes(app)) {
        if (pathname === "/__offline__/sw.js") return send("text/javascript", "(" + worker + ")()");
        if (pathname === "/" || pathname === "/__offline__/index.html") {
            const script = pathname === "/" ? online : local;
            return send("text/html", "<!doctype html><body><script>(" + script + ")(" + JSON.stringify(home) + ")</script>");
        }
    }
    response.writeHead(404).end();
});
const listen = (port) => new Promise((resolve) => server.listen(port, "127.0.0.1", resolve));
const stop = () => new Promise((resolve) => {
    server.close(resolve);
    server.closeAllConnections();
});
await listen(0);
const port = server.address().port;
const origin = (name) => "https://" + name + ".offline.localhost:" + port;
const home = origin("home");
let context, page;
const errors = [];
async function launch(cold) {
    context = await pw[engine].launchPersistentContext(path.join(tmp, "profile"), {
        executablePath: engine === "webkit" ? process.env.WEBKIT : process.env.CHROME,
        headless: true,
        ignoreHTTPSErrors: true,
        viewport: { width: 390, height: 844 },
        ...(engine === "chromium" ? { args: [
            "--ignore-certificate-errors-spki-list=" + pin,
            "--host-resolver-rules=MAP *.offline.localhost 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
        ] } : {}),
    });
    context.setDefaultTimeout(15000);
    if (cold) await context.setOffline(true);
    page = await context.newPage();
    page.on("pageerror", (error) => errors.push(error.message));
    if (!cold) await page.addInitScript(() => {
        if (window === top) window.addEventListener("message", (event) => {
            if (event.data?.type === "test-prepared") document.documentElement.dataset.prepared = event.origin;
        });
    });
}
async function warm(name) {
    await page.goto(home + "/@" + name + "/", { waitUntil: "domcontentloaded" });
    await page.waitForFunction((who) => !!navigator.serviceWorker.controller && window.__home?.account === who, account);
    if (!(await page.locator('iframe[data-app="' + name + '"]').count()))
        await page.getByText(name.toUpperCase(), { exact: true }).first().click();
    await page.waitForFunction((app) => document.documentElement.dataset.prepared === app, origin(name));
    console.log(engine, "greeted", name, "as", account);
}

const tile = (app) => page.locator('[data-offline-app="' + app + '"]');
const panel = "dialog.offline-app";
const input = () => page.frameLocator(panel + " iframe").locator("input");
const back = () => page.getByRole("button", { name: "Back to Home", exact: true }).click();
async function checkOpen(app, person) {
    await input().waitFor();
    assert.equal(await page.locator(panel + " iframe").getAttribute("src"), origin(app) + "/__offline__/index.html");
    assert.equal(await input().inputValue(), person);
    assert.equal(await input().evaluate(() => navigator.onLine), false);
    assert.equal(await input().evaluate(() => navigator.serviceWorker.controller?.scriptURL), origin(app) + "/__offline__/sw.js");
    assert.equal(await input().evaluate(() => document.body.dataset.dock), undefined);
}
try {
    await launch(false);
    await warm("unprepared");
    await warm("retired");
    await warm("notebook");
    await context.close();
    account = "bob";
    await launch(false);
    await warm("outline");
    await context.close();
    await stop();
    await launch(true);
    const response = await page.goto(home + "/");
    assert(response.fromServiceWorker());
    await tile("outline").waitFor();
    assert.equal(await tile("notebook").count(), 0);
    await page.locator("#offline-account-selector").selectOption("alice");
    await tile("notebook").waitFor();
    assert.equal(await tile("outline").count(), 0);
    assert.equal(await tile("unprepared").count(), 0);
    assert.equal(await tile("retired").count(), 0);
    assert.equal(await tile("cryptopoly").count(), 0);
    await tile("notebook").click();
    await checkOpen("notebook", "alice");
    await back();
    await page.locator(panel).waitFor({ state: "detached" });
    console.log(engine, "cold offline app, greeting gate, profile selection and isolation passed");

    // A manual profile choice is local to the page. A fresh launch uses the
    // last successful online profile, and honors its own installed deep link.
    await page.goto(home + "/@outline/");
    await checkOpen("outline", "bob");
    await input().fill("unsaved edit");
    await listen(port);
    await context.setOffline(false);
    await page.locator(panel + " [role=status]").filter({ hasText: /connected|online/i }).waitFor();
    assert.equal(await input().inputValue(), "unsaved edit");
    await back();
    await page.locator(panel).waitFor({ state: "detached" });
    await page.waitForFunction(() => window.__home?.account === "bob" && !document.getElementById("pwa-offline"));
    assert.deepEqual(errors, []);
    console.log(engine, "second app, deep link and reconnect without interrupting local work passed");
} catch (error) {
    console.error("Page errors", errors);
    console.error(await page?.evaluate(() => [location.pathname, window.__home?.account, window.__home?.active, document.body.innerText.slice(0, 500)]).catch(() => null));
    throw error;
} finally {
    await context?.close();
    if (server.listening) await stop();
    rmSync(tmp, { recursive: true, force: true });
}
