// The store's look, captured: node look.mjs <port>; env SHOTS (a directory), APP (default todo).
// The front page and one app's page, light and dark, and what a first view of the front page weighs.
import fs from "node:fs";
import path from "node:path";
import { T, carryOn, done, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const APP = process.env.APP ?? "todo";
const STORE = originOf("appstore");
const who = `sl${rand()}`;
const p = await person({ width: 1280, height: 900 });
const ready = () => p.page.waitForFunction(() => document.querySelectorAll('[data-testid="app-card"]').length > 0 && [...document.images].every((img) => img.complete), null, { timeout: T });

await step(p, "a first view of the front page: what is fetched, and how long until the cards are drawn", async () => {
    await signUpAtWww(p, who);
    await p.page.goto(`${STORE}/`);
    await carryOn(p, who, async () => new URL(p.page.url()).host === `appstore.${root}` && (await p.page.locator('[data-testid="whoami"]').innerText().catch(() => "")) === who, 90000);
    await ready();
    // Measured on a load of its own, with nothing kept from before.
    const fresh = await p.page.context().newPage();
    const client = await fresh.context().newCDPSession(fresh);
    await client.send("Network.enable");
    await client.send("Network.setCacheDisabled", { cacheDisabled: true });
    const got = new Map();
    client.on("Network.responseReceived", (e) => got.set(e.requestId, { url: e.response.url, bytes: 0 }));
    client.on("Network.loadingFinished", (e) => got.has(e.requestId) && (got.get(e.requestId).bytes = e.encodedDataLength));
    const began = Date.now();
    await fresh.goto(`${STORE}/`);
    await fresh.waitForFunction(() => document.querySelectorAll('[data-testid="app-card"]').length > 0 && [...document.images].every((img) => img.complete), null, { timeout: T });
    const ms = Date.now() - began;
    await fresh.waitForTimeout(500);
    const rows = [...got.values()].filter((r) => r.bytes > 0).sort((a, b) => b.bytes - a.bytes);
    const total = rows.reduce((sum, r) => sum + r.bytes, 0);
    const pictures = rows.filter((r) => r.url.includes("/listing/"));
    const lines = [
        `first view of ${STORE}/ (no cache): ${rows.length} responses, ${total} bytes over the wire, cards and pictures drawn after ${ms} ms`,
        `of which the listings' pictures: ${pictures.length} files, ${pictures.reduce((sum, r) => sum + r.bytes, 0)} bytes`,
        ...rows.map((r) => `${String(r.bytes).padStart(9)}  ${r.url.replace(/^https:\/\/[^/]+/, (h) => h.replace(`.${root}`, "").replace("https://", "")).slice(0, 110)}`),
    ];
    fs.writeFileSync(path.join(shots, "weights.txt"), lines.join("\n") + "\n");
    await fresh.close();
    return lines.slice(0, 2).join("; ");
});

for (const theme of ["light", "dark"]) {
    await step(p, `the front page and the page of ${APP}, ${theme}`, async () => {
        await p.page.goto(`${STORE}/`);
        await p.page.evaluate((t) => localStorage.setItem("vite-ui-theme", t), theme);
        await p.page.reload();
        await ready();
        await p.page.screenshot({ path: path.join(shots, `front-${theme}.png`), fullPage: true });
        await p.page.locator(`[data-testid="app-card"][data-app="${APP}"]`).click();
        await p.page.waitForSelector('[data-testid="app-page"]', { timeout: T });
        await p.page.waitForFunction(() => [...document.images].every((img) => img.complete), null, { timeout: T });
        await p.page.screenshot({ path: path.join(shots, `app-${theme}.png`), fullPage: true });
    });
}
await step(p, "the front page on a phone's width, light", async () => {
    await p.page.evaluate(() => localStorage.setItem("vite-ui-theme", "light"));
    await p.page.setViewportSize({ width: 390, height: 844 });
    await p.page.goto(`${STORE}/`);
    await ready();
    await p.page.screenshot({ path: path.join(shots, "front-phone-light.png"), fullPage: true });
});
await done();
