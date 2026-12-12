// Opens page/market.html from the file system in Chromium, steps through
// every scenario and takes screenshots in light and dark.
//   PATH=/opt/homebrew/opt/node@22/bin:$PATH node scripts/check-page.mjs [dir for the shots] [prefix of the file names]
// Uses the Playwright install the other apps' e2e scripts use
// (PLAYWRIGHT_CORE, CHROME as in packages/user/Bridge/ui/e2e/bridge.mjs).
// It fails if the page logs an error, makes any network request, or a
// panel that should have content is empty.
import { createRequire } from "node:module";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const page_file = path.join(here, "../page/market.html");
const shots = process.argv[2] ?? "/tmp/exchange-model/shots";
const prefix = process.argv[3] ?? "";
fs.mkdirSync(shots, { recursive: true });
const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "agents/psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });
let bad = 0;
const fail = m => { bad++; console.error("FAIL " + m); };
for (const scheme of ["light", "dark"]) {
    const ctx = await browser.newContext({ viewport: { width: 1366, height: 900 }, colorScheme: scheme });
    const page = await ctx.newPage();
    page.on("console", m => { if (m.type() === "error") fail(`console: ${m.text()}`); });
    page.on("pageerror", e => fail(`page error: ${e.message}`));
    page.on("request", r => { if (!r.url().startsWith("file:")) fail(`network request: ${r.url()}`); });
    await page.goto(pathToFileURL(page_file).href);
    const n = await page.locator("#pick option").count();
    if (n < 5) fail(`only ${n} scenarios`);
    for (let i = 0; i < n; i++) {
        await page.selectOption("#pick", String(i));
        const id = await page.evaluate(() => run.id);
        const frames = await page.evaluate(() => run.frames.length);
        // Step through all of it: every frame must draw.
        for (let f = 0; f < frames; f += Math.max(1, Math.floor(frames / 40))) await page.evaluate(k => go(k), f);
        // Rest on the step with the most to show: the last batch, else two thirds in.
        const at = await page.evaluate(() => { let b = -1; run.frames.forEach((f, i) => { if (f.ev.some(e => e.k === "batch")) b = i; }); return b >= 0 ? b : Math.floor(run.frames.length * 2 / 3); });
        await page.evaluate(k => go(k), at);
        for (const sel of ["#main path", "#ladder line", "#small svg path", "#events li"]) if (!(await page.locator(sel).count())) fail(`${id}: nothing drawn for ${sel}`);
        // Every run carries the fee as a bid and an ask; the fee scenarios also an outside price.
        const fee = await page.evaluate(() => ({ band: document.querySelectorAll('#main path[opacity=".22"]').length, ask: run.frames.every(f => f.ask > f.price * 0.999999 && f.bid < f.price * 1.000001), out: run.frames.some(f => f.out != null), widest: Math.max(...run.frames.map(f => f.ask / f.bid - 1)) }));
        if (!fee.band || !fee.ask) fail(`${id}: the bid and ask band is missing or not around the price`);
        if (id.startsWith("fee-") && !fee.out) fail(`${id}: no outside price`);
        if (id === "fee-2-a" && fee.widest < 0.02) fail(`${id}: the spread never widens (widest ${fee.widest})`);
        if (!(await page.locator("#switches").textContent()).includes("fee setting:")) fail(`${id}: the settings line does not state the fee setting`);
        // The redemption queue (note section 16): the scenarios that have one show it, with today's 5% and the carry-over.
        if (["redemption", "run-on-pool", "attack-tiny-relay"].includes(id)) {
            const q = await page.evaluate(() => { const i = run.frames.findIndex(f => f.rq && f.rq.pending > 0 && f.rq.carry > 0); if (i < 0) return null; go(i); return { text: document.querySelector("#pending").textContent, rows: document.querySelectorAll("#pending tbody tr").length, f: run.frames[i].rq, limits: document.querySelector("#limits").textContent }; });
            if (!q) fail(`${id}: no step with a redemption queue`);
            else {
                if (!q.rows || !/Next moment in/.test(q.text) || !/today's 5\.00%/.test(q.text) || !/will be paid/.test(q.text) || !/carries over/.test(q.text)) fail(`${id}: the queue panel is incomplete: ${q.text.slice(0, 200)}`);
                if (q.f.pays + q.f.carry !== q.f.pending || q.f.pays > q.f.limit) fail(`${id}: the queue's numbers do not add up`);
                if (!/Debt limit/.test(q.limits)) fail(`${id}: the debt limit line is missing`);
            }
            await page.evaluate(k => go(k), at);
        }
        // Rules r4: the settings line, the edge and the speed limits in every frame, the orders table with the lock.
        if (id.startsWith("r4-")) {
            if (!(await page.locator("#switches").textContent()).includes("RULES r4")) fail(`${id}: the settings line does not state rules r4`);
            const r4 = await page.evaluate(() => ({ every: run.frames.every(f => f.r4 && f.r4.lo < f.r4.avg && f.r4.avg < f.r4.hi), inside: run.frames.every(f => f.price > f.r4.lo * 0.5 && f.price < f.r4.hi * 2), locked: run.frames.findIndex(f => f.r4.orders.some(o => o[5])), lend: run.frames.some(f => f.r4.orders.some(o => o[4])), plain: run.frames.some(f => f.r4.orders.some(o => !o[4])), refused: run.frames.some(f => f.refused && /locked/.test(f.refused)), edge: run.frames.some(f => f.sides.some(s => s.maint != null)), limits: document.querySelectorAll('#main path[stroke-dasharray]').length }));
            if (!r4.every || !r4.inside) fail(`${id}: the average and the speed limits are missing or not around the price`);
            if (!r4.edge) fail(`${id}: no edge is drawn`);
            if (r4.limits < 3) fail(`${id}: the speed limits are not drawn`);
            if (id !== "r4-jump-revert") {
                if (!r4.lend || r4.locked < 0) fail(`${id}: no lendable order is ever locked`);
                await page.evaluate(k => go(k), r4.locked);
                const t = await page.locator("#orders").textContent();
                if (!/LOCKED: refused/.test(t) || !/LENDABLE/.test(t) || !/The average the trigger uses/.test(t)) fail(`${id}: the orders panel is incomplete: ${t.slice(0, 160)}`);
                await page.screenshot({ path: path.join(shots, `${prefix}${id}-locked-${scheme}.png`), fullPage: true });
                await page.evaluate(k => go(k), at);
            }
            if ((id === "r4-locked-maker" || id === "r4-tiny-relay") && !r4.refused) fail(`${id}: no cancel is refused by the lock`);
            if ((id === "r4-locked-maker" || id === "r4-crash") && !r4.plain) fail(`${id}: no order that does not lend`);
            if (id !== "r4-locked-maker" && id !== "r4-jump-revert" && !(await page.evaluate(() => run.frames.some(f => f.rq && f.rq.cont)))) { /* the continuous queue is in the two redemption scenarios only */ }
            if (["r4-tiny-relay", "r4-run-on-pool"].includes(id)) {
                const i = await page.evaluate(() => { const i = run.frames.findIndex(f => f.rq && f.rq.cont && f.rq.pending > 0); if (i >= 0) go(i); return i; });
                if (i < 0 || !/Redemption is continuous/.test(await page.locator("#pendnote").textContent()) || !/one payout pays at most/.test(await page.locator("#pending").textContent())) fail(`${id}: the continuous queue panel is missing`);
                await page.evaluate(k => go(k), at);
            }
        }
        const where = await page.locator("#where").textContent();
        await page.screenshot({ path: path.join(shots, `${prefix}${id}-${scheme}.png`), fullPage: true });
        console.log(`${scheme} ${id}: ${frames} steps, shot at ${where}`);
    }
    // The controls.
    await page.selectOption("#pick", "0");
    await page.click("#ns"); await page.click("#nb"); await page.click("#pb");
    await page.click("#play"); await page.waitForTimeout(700); await page.click("#play");
    if ((await page.evaluate(() => cur)) < 1) fail("play did not advance");
    await ctx.close();
}
// A narrow laptop.
{
    const ctx = await browser.newContext({ viewport: { width: 1180, height: 760 }, colorScheme: "light" });
    const page = await ctx.newPage();
    await page.goto(pathToFileURL(page_file).href);
    await page.selectOption("#pick", "1");
    await page.evaluate(() => go(Math.floor(run.frames.length / 2)));
    await page.screenshot({ path: path.join(shots, `${prefix}narrow-crash-light.png`), fullPage: true });
    const over = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1);
    if (over) fail("the page scrolls sideways at 1180 px");
    await ctx.close();
}
await browser.close();
console.log(bad ? `${bad} problem(s)` : `ok: shots in ${shots}`);
process.exit(bad ? 1 : 0);
