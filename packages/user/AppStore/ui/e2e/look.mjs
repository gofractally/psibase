// The store's look, captured: node look.mjs <port>; env SHOTS (a directory), APP (default todo).
// The front page and one app's page, light and dark, and what a first view of the front page weighs.
// THE STORE IS USED IN HOME (gofractally/psibase#2892): its own address typed into a tab ends at
// home.<network>/@appstore/ with the store in Home's frame; the pictures are of the tab (Home with the store in it)
// and the weights are of everything that first view fetches, Home's part included. Beside it: lib.mjs and in-home.mjs
// of packages/user/Home/ui/e2e.
import fs from "node:fs";
import path from "node:path";
import { appIn } from "./in-home.mjs";
import { T, carryOn, done, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const APP = process.env.APP ?? "todo";
const STORE = originOf("appstore");
const who = `sl${rand()}`;
const p = await person({ width: 1280, height: 900 });
// (The tab, answering as the store's document while it shows it: in-home.mjs `asPage`. `page.tab`: the tab.)
const store = appIn(p.page, "appstore", root);
const page = store.asPage();
const ready = () => page.waitForFunction(() => document.querySelectorAll('[data-testid="app-card"]').length > 0 && [...document.images].every((img) => img.complete), null, { timeout: T });

await step(p, "a first view of the front page: what is fetched, and how long until the cards are drawn", async () => {
    await signUpAtWww(p, who);
    await page.goto(`${STORE}/`);
    // (In Home the account is Home's, and the store draws no bar of its own; at its own address the store names it.)
    const asWho = async () => (store.where() === "home" ? await page.tab.evaluate(() => window.__home?.account).catch(() => undefined) : await page.locator('[data-testid="whoami"]').innerText().catch(() => ""));
    await carryOn(p, who, async () => store.where() !== undefined && (await asWho()) === who, 90000);
    await ready();
    // Measured on a load of its own, with nothing kept from before.
    const fresh = appIn(await page.context().newPage(), "appstore", root).asPage();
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
        await page.goto(`${STORE}/`);
        // (In Home the look is Home's account's, which follows the device unless the person chose one: the device's
        // scheme is set. At its own address the store went by its own stored choice, which is set too.)
        await page.emulateMedia({ colorScheme: theme });
        await page.evaluate((t) => localStorage.setItem("vite-ui-theme", t), theme);
        await page.reload();
        await ready();
        await page.screenshot({ path: path.join(shots, `front-${theme}.png`), fullPage: true });
        await page.locator(`[data-testid="app-card"][data-app="${APP}"]`).click();
        await page.waitForSelector('[data-testid="app-page"]', { timeout: T });
        await page.waitForFunction(() => [...document.images].every((img) => img.complete), null, { timeout: T });
        await page.screenshot({ path: path.join(shots, `app-${theme}.png`), fullPage: true });
    });
}
await step(p, "the front page on a phone's width, light", async () => {
    await page.emulateMedia({ colorScheme: "light" });
    await page.evaluate(() => localStorage.setItem("vite-ui-theme", "light"));
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(`${STORE}/`);
    await ready();
    await page.screenshot({ path: path.join(shots, "front-phone-light.png"), fullPage: true });
});
await done();
