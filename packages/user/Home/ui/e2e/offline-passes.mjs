// Run with yarn node e2e/offline-passes.mjs. Set PLAYWRIGHT_CORE to playwright-core or provide
// it in node_modules. WALK_BROWSER=webkit selects WebKit. The server holds
// Home and its worker from the production Vite configuration. Only whoami, the installed app list and the
// app's test frame are fixtures. It is shut down before the offline launch.
import assert from "node:assert/strict";
import { readFileSync, mkdtempSync, rmSync } from "node:fs";
import { createServer } from "node:http";
import { createPublicKey, verify } from "node:crypto";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";
import { build } from "vite";
import { fileURLToPath } from "node:url";

const engine = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const pw = createRequire(import.meta.url)(process.env.PLAYWRIGHT_CORE || "playwright-core");
const bin = engine === "webkit" ? process.env.WEBKIT : process.env.CHROME;
const root = fileURLToPath(new URL("../public/", import.meta.url));
// The account's copy on disk draws the icon, but only the live store
// authorizes opening a frame. Supply that one live answer in this test build.
const result = await build({
    logLevel: "error",
    build: { write: false },
    plugins: [{
        name: "installed-tickets",
        enforce: "pre",
        transform(code, file) {
            if (!file.endsWith("/hooks-live.ts")) return;
            const result = code.replace(/myApps: fetched\(.*$/m, 'myApps: (say) => { queueMicrotask(() => say({ data: [{ account: "tickets", name: "Tickets", line: "Events", category: "social", icon: "", preAdded: false }] })); return () => {}; },');
            assert.notEqual(result, code);
            return result;
        },
    }],
});
const built = new Map(result.output.map((file) => ["/" + file.fileName, file.type === "chunk" ? file.code : file.source]));
const profile = mkdtempSync(path.join(tmpdir(), "home-passes-"));
const files = { ".html": "text/html", ".js": "application/javascript", ".css": "text/css", ".webmanifest": "application/manifest+json", ".png": "image/png", ".svg": "image/svg+xml" };
let owner = "alice";
const server = createServer((request, response) => {
    let pathname = new URL(request.url, "http://localhost").pathname;
    if (pathname === "/common/whoami") return response.writeHead(200, { "Content-Type": "application/json", "Cache-Control": "no-store" }).end(JSON.stringify({ account: owner }));
    if (pathname === "/" || pathname.startsWith("/@")) pathname = "/index.html";
    try {
        const file = path.join(root, pathname);
        const bytes = built.get(pathname) ?? readFileSync(file);
        response.writeHead(200, { "Content-Type": files[path.extname(file)] || "text/plain" }).end(bytes);
    } catch {
        response.writeHead(404).end();
    }
});
const listen = (port) => new Promise((resolve) => server.listen(port, "127.0.0.1", resolve));
const stop = () => new Promise((resolve) => {
    server.close(resolve);
    server.closeAllConnections();
});
await listen(0);
const port = server.address().port;
const home = "http://localhost:" + port;
const app = "http://tickets.localhost:" + port;
const fixture = `<!doctype html><html><body>Test ticket<script>
const home = ${JSON.stringify(home)};
let greeted = false;
const send = data => parent.postMessage(data, home);
const waiting = new Map();
window.send = (op, values) => new Promise(resolve => {
  const id = String(Math.random());
  waiting.set(id, resolve);
  send({type:'psibase-pass', id, op, nftId:417, ...values});
});
addEventListener('message', ({source, origin, data}) => {
    if (source !== parent || origin !== home) return;
    if (!greeted && data.type === 'word') {
        greeted = true;
        send({dock:1,type:'hello',word:data.word,path:location.pathname});
    }
    if (data.type === 'hello') document.body.id = 'ready';
    if (data.type === 'psibase-pass-result') waiting.get(data.id)?.(data);
});
send({dock:1,type:'ask-word'});
</script></body></html>`;
let context;
const launch = async () => {
    context = await pw[engine].launchPersistentContext(profile, { headless: true, executablePath: bin, viewport: { width: 375, height: 667 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true });
    context.setDefaultTimeout(9500);
    await context.addInitScript(() => {
        Object.defineProperty(navigator, "standalone", { value: true, configurable: true });
        if (top === window && location.hostname === "localhost") localStorage.setItem("home.dock.v1", JSON.stringify({ alice: [{ app: "tickets", name: "Tickets" }] }));
    });
    await context.route(app + "/**", (route) => route.fulfill({ status: 200, contentType: "text/html", body: fixture }));
    const page = await context.newPage();
    page.on("pageerror", (e) => console.error(e.message));
    return page;
};
const passcode = "825613";
const picture = ".pass-picture svg";
// Rasterize the raw display with the browser, decode using the same library
// as the Tickets camera and verify independently with the JS runtime.
const decode = createRequire(new URL("../../../Tickets/ui/package.json", import.meta.url))("jsqr");
const checkProof = async (page, compressed, context) => {
    const pixels = await page.locator(picture).evaluate(async (svg) => {
        const size = 270;
        const image = new Image();
        const copy = svg.cloneNode(true);
        copy.setAttribute("width", String(size));
        copy.setAttribute("height", String(size));
        image.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(new XMLSerializer().serializeToString(copy));
        await image.decode();
        const canvas = document.createElement("canvas");
        canvas.width = canvas.height = size;
        const ctx = canvas.getContext("2d");
        ctx.drawImage(image, 0, 0);
        return [...ctx.getImageData(0, 0, size, size).data];
    });
    const raw = Buffer.from(decode(Uint8ClampedArray.from(pixels), 270, 270).binaryData);
    assert.equal(raw.length, 72);
    assert.equal(raw.readUInt32LE(0), 417);
    const key = createPublicKey({ key: Buffer.from("3039301306072a8648ce3d020106082a8648ce3d030107032200" + compressed, "hex"), format: "der", type: "spki" });
    const message = Buffer.concat([Buffer.from("tickets/admit/v1"), Buffer.from(context, "hex"), raw.subarray(4, 8)]);
    const valid = () => verify("sha256", message, { key, dsaEncoding: "ieee-p1363" }, raw.subarray(8));
    assert.equal(valid(), true);
    message[48] ^= 1;
    assert.equal(valid(), false);
    assert.ok(BigInt("0x" + raw.subarray(40).toString("hex")) <= 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551n / 2n);
};
const shot = async (page, name) => {
    if (process.env.SHOTS) await page.screenshot({ path: path.join(process.env.SHOTS, engine + "-pass-" + name + ".png") });
};
let page;
try {
    page = await launch();
    await page.goto(home + "/@tickets/");
    await page.waitForFunction(() => navigator.serviceWorker?.controller);
    if (!(await page.locator('iframe[data-app="tickets"]').count())) {
        await page.getByText("Tickets", { exact:true }).first().click();
    }
    const frame = page.frameLocator('iframe[data-app="tickets"]');
    await frame.locator("#ready").waitFor();
    const send = (op, data = {}) => page.frames().find((f) => f.url().startsWith(app + "/")).evaluate(([op, data]) => window.send(op, data), [op, data]);
    console.log(engine, "connected to app slot");
    const first = send("key");
    await page.getByLabel("Ticket passcode", { exact: true }).fill(passcode);
    await page.getByLabel("Confirm passcode").fill(passcode);
    await page.getByRole("button", { name: "Save passcode" }).click();
    const key = await first;
    assert.equal(key.ok, true, key.error);
    assert.match(key.publicKey, /^0[23][a-f0-9]{64}$/);
    const ticket = { publicKey: key.publicKey, context: "af".repeat(32), title: "Midnight Jazz", venue: "The Lantern Room", when: "Sat, Sep 18 · 8 PM EDT", block: 42 };
    const saved = await send("sync", ticket);
    assert.equal(saved.ready, true);
    assert.equal(saved.offline, true);
    const other = await send("key", { nftId: 418 });
    assert.equal((await send("sync", { ...ticket, publicKey: other.publicKey, nftId: 418 })).ready, true);
    assert.equal((await send("reconcile", { ids: [417], block: 41 })).removed, 0);
    assert.equal((await send("reconcile", { ids: [417], block: 43 })).removed, 1);
    assert.equal((await send("status", { nftId: 418 })).publicKey, undefined);
    assert.equal((await send("status", { publicKey: "02" + "00".repeat(32) })).ready, false);
    assert.equal((await send("show")).ready, true);
    assert.equal(await page.locator(picture).getAttribute("viewBox"), "0 0 45 45");
    await checkProof(page, key.publicKey, ticket.context);
    await shot(page, "online");
    await page.locator(".pass-close").click();
    assert.equal((await send("suspend")).ready, false);
    assert.equal((await send("status")).ready, false);
    assert.equal((await send("sync", { ...ticket, context: "c3".repeat(32), block: 44 })).ready, true);
    const denied = send("camera");
    await page.getByRole("button", { name: "Cancel", exact: true }).click();
    assert.equal((await denied).ok, false);
    assert.equal(await page.locator('iframe[data-app="tickets"]').getAttribute("allow"), "clipboard-write; fullscreen 'none'");
    void send("camera").catch(() => undefined);
    await page.getByRole("button", { name: "Allow camera", exact: true }).click();
    await page.locator(`iframe[data-app="tickets"][allow="clipboard-write; camera; fullscreen 'none'"]`).waitFor();
    await frame.locator("#ready").waitFor();
    assert.equal((await send("camera")).ok, true);
    console.log(engine, "online pass, status, suspension and camera-only permission ok");
    // No tabs, workers, JS globals or live account survive this process.
    await context.close();
    await stop();
    console.log(engine, "browser and server both shut down");
    page = await launch();
    await context.setOffline(true);
    await page.goto(home + "/");
    await page.locator("#offline-tickets").click();
    assert.equal(await page.getByText(ticket.title, { exact: true }).count(), 0);
    await page.getByLabel("Ticket passcode", { exact: true }).fill("121314");
    await page.getByRole("button", { name: "Unlock", exact: true }).click();
    await page.getByText("Incorrect passcode.", { exact: false }).waitFor();
    await page.getByLabel("Ticket passcode", { exact: true }).fill(passcode);
    await page.getByRole("button", { name: "Unlock", exact: true }).click();
    await page.getByText(ticket.title, { exact: true }).waitFor();
    assert.equal(await page.locator(picture).count(), 0);
    await page.getByRole("button", { name: "Show entry code" }).click();
    await page.locator(picture).waitFor();
    const drawn = () => page.locator(picture + " path").getAttribute("d");
    const code = await drawn();
    await checkProof(page, key.publicKey, "c3".repeat(32));
    await shot(page, "offline");
    await page.getByRole("button", { name: "Refresh code" }).click();
    await page.waitForFunction((d) => document.querySelector(".pass-picture svg path")?.getAttribute("d") !== d, code);
    assert.ok(await drawn());
    await page.evaluate(() => {
        const now = Date.now;
        Date.now = () => now() + 61000;
    });
    await page.getByText("Code expired").waitFor();
    assert.equal(await page.locator(picture).count(), 0);
    await page.getByRole("button", { name: "Refresh code" }).click();
    await page.locator(picture).waitFor();
    await checkProof(page, key.publicKey, "c3".repeat(32));
    console.log(engine, "offline cold launch, locked metadata, wrong PIN, fresh 72-byte QR, expiry and refresh ok");
    await context.setOffline(false);
    owner = engine === "webkit" ? "bob" : null;
    await listen(port);
    await page.goto(home + "/");
    await page.waitForFunction(() => localStorage.getItem("home.offline-passes.v1") === null);
    console.log(engine, owner ? "account switch removed offline access" : "sign-out removed offline access");
} catch (error) {
    if (page && !page.isClosed()) {
        await shot(page, "error").catch(() => undefined);
        console.error(await page.evaluate(() => ({ frames: Array.from(document.querySelectorAll("iframe"), (frame) => frame.src), page: document.body.innerText.slice(0, 350) })).catch(() => "no document"));
    }
    throw error;
} finally {
    await context?.close();
    if (server.listening) await stop();
    rmSync(profile, { recursive: true, force: true });

}
