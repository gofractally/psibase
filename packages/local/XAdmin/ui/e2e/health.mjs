// THE "DATABASE HEALTH" PAGE OF THE NODE ADMIN, in a browser
// (gofractally/psibase#2396).
//
// THIS DOES NOT TEST A NODE. Every request is answered by a stand-in written
// from the format's description (health-standin.mjs, beside this file, which
// test/health-standin.test.mjs holds to the format's example files). What is
// tested is the page: that the figures it shows are the ones in the records
// it was sent, what it says when the recorder is off, when the stream is
// lost, when the node is too new to have the routes or has no record yet,
// that it opens the stream again, what it asks for an hour and for seven
// days, and that all of it holds in the light and the dark theme.
//
//   PLAYWRIGHT_CORE=<…/playwright-core/index.mjs> node health.mjs [<directory for screenshots>]
//
// It needs this tree's build of the admin UI (dist/, `yarn vite build`) and
// of common-lib (its dist/). It starts the stand-in itself, on a port the
// system gives it. `CHROME` names the browser, as for the other suites.
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { healthStandIn } from "./health-standin.mjs";

const { chromium } = await import(process.env.PLAYWRIGHT_CORE ?? "playwright-core");
const HERE = path.dirname(fileURLToPath(import.meta.url));
const shots = process.argv[2];
const T = 15000;
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");

let passed = 0;
const failed = [];
const step = async (name, run) => {
    try {
        await run();
        passed += 1;
        console.log(`ok   ${name}`);
    } catch (e) {
        failed.push(name);
        console.log(`FAIL ${name}\n     ${String(e?.message ?? e).split("\n").slice(0, 6).join("\n     ")}`);
    }
};
const same = (got, wanted, what) => {
    if (JSON.stringify(got) !== JSON.stringify(wanted)) throw new Error(`${what}: ${JSON.stringify(got)}, expected ${JSON.stringify(wanted)}`);
};
const expect = (ok, what) => {
    if (!ok) throw new Error(what);
};
/** Bytes in words, by a rule written here and not taken from the page. */
const bytes = (n) => {
    const units = ["B", "KiB", "MiB", "GiB", "TiB"];
    let u = 0;
    while (n >= 1024 && u < 4) {
        n /= 1024;
        u += 1;
    }
    return `${u === 0 || n >= 100 || Number.isInteger(n) ? n.toFixed(0) : n >= 10 ? n.toFixed(1) : n.toFixed(2)} ${units[u]}`;
};
const until = async (what, check, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await check();
        if (got) return got;
        if (Date.now() > end) throw new Error(`not within ${ms} ms: ${what}`);
        await new Promise((r) => setTimeout(r, 100));
    }
};

const node = healthStandIn();
const served = await node.listen(0, path.join(HERE, "../dist"));
const ORIGIN = `http://x-admin.psibase.localhost:${served.port}`;
const browser = await chromium.launch({ executablePath: exe });

for (const theme of ["light", "dark"]) {
    const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
    await context.addInitScript((t) => localStorage.setItem("vite-ui-theme", t), theme);
    const page = await context.newPage();
    const asked = [];
    page.on("request", (r) => {
        const url = new URL(r.url());
        if (url.pathname.startsWith("/native/admin/health/")) asked.push({ method: r.method(), path: url.pathname, query: Object.fromEntries(url.searchParams), body: r.postData() });
    });
    const sockets = [];
    page.on("websocket", (ws) => sockets.push(ws.url()));
    const text = (id) => page.locator(`[data-testid="${id}"]`).innerText({ timeout: T });
    const count = (selector) => page.locator(selector).count();
    const open = async () => {
        await page.goto(`${ORIGIN}/#/health`);
        await page.reload();
    };

    await step(`${theme}: the page is in the sidebar and opens the stream, once`, async () => {
        node.setRoutes(true);
        node.setEmpty(false);
        node.setRecorder(true);
        node.pause(false);
        await open();
        await page.locator('[data-testid="health-page"]').waitFor({ timeout: T });
        expect(await count('a:has-text("Database health")'), "no \"Database health\" in the sidebar");
        await until("the stream's records", async () => (await text("health-footer")).startsWith("Latest record"));
        same(sockets, [`ws://x-admin.psibase.localhost:${served.port}/native/admin/health/stream`], "the WebSockets opened");
        same(asked.filter((a) => a.path.endsWith("/recorder")).map((a) => a.method), ["GET"], "requests for the setting");
        same(await count('[data-testid="health-recorder-off"], [data-testid="health-stream-lost"], [data-testid="health-notice"], [data-testid="health-empty"]'), 0, "notices on a healthy stream");
        same(await page.evaluate(() => document.documentElement.classList.contains("dark")), theme === "dark", "the theme");
    });

    await step(`${theme}: the tiles show the figures of the last record sent`, async () => {
        node.pause(true);
        await page.waitForTimeout(1300);
        const r = node.last();
        expect(r, "the stand-in has sent no record");
        await until("the last record on the page", async () => (await text("health-footer")).includes(`number ${r.seq.toLocaleString("en-US")} since`));
        same(await text("tile-head-value"), r.head_block.toLocaleString("en-US"), "head block");
        expect((await text("tile-head")).includes(`irreversible ${r.irreversible_block.toLocaleString("en-US")}`), "irreversible block");
        same(await text("tile-store-value"), bytes(r.store_size), "store size");
        // From the example file: a limit of 64 GiB, of the kind "configured size".
        expect((await text("tile-store")).includes("of 64 GiB, the size it is configured for"), `the store's limit: ${await text("tile-store")}`);
        same(await text("tile-reclaimable-value"), bytes(r.reclaimable), "reclaimable");
        expect((await text("tile-reclaimable")).includes(`${r.segments_compactable} of ${r.segments} segments compactable`), "compactable segments");
        const memory = r.memory_database + r.memory_code + r.memory_data + r.memory_wasm_memory + r.memory_wasm_code + r.memory_unclassified;
        same(await text("tile-memory-value"), bytes(memory), "process memory");
        expect((await text("tile-memory")).includes(`${r.threads} threads`), "threads");
        same(await text("tile-disk-value"), bytes(r.volume_free), "disk free");
        expect((await text("tile-disk")).includes("of 1 TiB"), "the volume's size");
        same(await text("tile-machine-value"), bytes(r.machine_memory_free_mib * 1048576), "machine memory free");
        expect((await text("tile-machine")).includes(`of 128 GiB; load ${(r.load_x100 / 100).toFixed(2)} on 18 processors`), `machine: ${await text("tile-machine")}`);
        // The split of the process's memory, by name; the rest is "Heap and system", never "unclassified".
        same(await text("memory-split-memory-database"), `Database\n${bytes(r.memory_database)}`, "database memory");
        same(await text("memory-split-memory-wasm-code"), `Wasm code\n${bytes(r.memory_wasm_code)}`, "wasm code");
        same(await text("memory-split-memory-wasm-memory"), `Wasm memory\n${bytes(r.memory_wasm_memory)}`, "wasm memory");
        same(await text("memory-split-memory-rest"), `Heap and system\n${bytes(r.memory_unclassified)}`, "the rest");
        expect(!(await page.locator('[data-testid="health-page"]').innerText()).toLowerCase().includes("unclassified"), "\"unclassified\" is on the page");
    });

    await step(`${theme}: every chart is drawn, reads out under the keys, and has its table`, async () => {
        const charts = ["store-size", "reclaimable", "segments", "reader-lag", "operations", "memory", "cpu", "disk", "page-faults", "blocks", "transactions", "worst-block", "largest-block"];
        // (A level line has no height, which a browser test's "visible" does not count: the line has to be there.)
        for (const name of charts) {
            const chart = page.locator(`[data-testid="chart-${name}"]`);
            await chart.locator("svg path[stroke]").first().waitFor({ state: "attached", timeout: T });
            same(await chart.locator("text=No records in this time.").count(), 0, `chart ${name} says it has no records`);
        }
        const r = node.last();
        const chart = page.locator('[data-testid="chart-store-size"]');
        await chart.locator("svg").focus();
        const readout = await chart.locator(".viz-tip").innerText({ timeout: T });
        expect(readout.includes(bytes(r.store_size)), `the readout at the newest record: ${readout}`);
        await page.keyboard.press("ArrowLeft");
        expect((await chart.locator(".viz-tip").innerText()).includes("MiB"), "the readout one record back");
        await chart.locator('button:has-text("Table")').click();
        const first = await chart.locator("tbody tr").first().innerText();
        expect(first.includes(bytes(r.store_size)), `the table's newest row: ${first}`);
        // Five minutes less the stand-in's hole of twenty seconds, if it falls within them.
        const rows = await chart.locator("tbody tr").count();
        expect(rows >= 280 && rows <= 300, `the table has ${rows} rows`);
        await chart.locator('button:has-text("Chart")').click();
        // Six kinds of memory, each named in the legend.
        same(await page.locator('[data-testid="chart-memory"] ul li').allInnerTexts(), ["Database", "Code", "Data", "Wasm code", "Wasm memory", "Heap and system"], "the memory chart's legend");
        // Nothing is judged: no status colour is on the page.
        same(await count('[data-testid="health-page"] [class*="text-destructive"], [data-testid="health-page"] [class*="bg-destructive"]'), 0, "judgements on the page");
    });

    await step(`${theme}: operations by kind: the fourteen the engine performs, the busiest first; the eleven it never does are named, not drawn`, async () => {
        same(await count('[data-testid="kind-bars"] tbody tr'), 14, "kinds shown");
        const rates = (await page.locator('[data-testid="kind-bars"] tbody tr td:nth-child(3)').allInnerTexts()).map(Number);
        expect(rates.every((rate, i) => i === 0 || rates[i - 1] >= rate), `not ranked: ${rates}`);
        expect(rates[0] > 0, "the busiest kind is at 0");
        const never = await text("kinds-never");
        same(never.split(":")[1].split(",").length, 11, "kinds named as never performed");
        expect(never.includes("cursor key info") && never.includes("tree remove range (counted)"), never);
    });

    await step(`${theme}: the segment map: one cell a segment, free ones empty and grey whatever the store still says of them`, async () => {
        same(await count('[data-testid="segment-map"] .viz-cell'), 40, "cells");
        same(await count('[data-testid="segment-map"] .viz-cell[data-state="free"]'), 6, "free cells");
        same(await text("segment-map-legend-free"), "Free (6)", "the legend's free");
        same(await text("segment-map-legend-read-only"), "Read-only (30)", "the legend's read-only");
        // The stand-in's segment 36 is free with 32 MiB "freed" and an age of 54 s: neither is shown.
        same(await page.locator('[data-testid="segment-map"] .viz-cell').nth(36).getAttribute("title"), "Segment 36: free", "a free segment's words");
        same(await page.locator('[data-testid="segment-map"] .viz-cell[data-state="free"] div').count(), 0, "fill in free cells");
        const words = await page.locator('[data-testid="segment-map"] .viz-cell').nth(30).getAttribute("title");
        same(words, "Segment 30: emptied, waiting for readers; 32 MiB freed; 12 s old", "a pending segment's words");
        expect((await page.locator('[data-testid="segment-map"]').innerText()).includes("a segment is 32 MiB"), "the segment's size");
    });

    if (shots) {
        await step(`${theme}: a screenshot`, async () => {
            await page.mouse.move(0, 0);
            await page.screenshot({ path: path.join(shots, `health-dashboard-${theme}.png`), fullPage: true });
        });
    }

    await step(`${theme}: the recorder's switch: off is sent to the node and said on the page; on, and records come again`, async () => {
        node.pause(false);
        const before = asked.length;
        await page.locator('[data-testid="health-recorder"]').click();
        await page.locator('[data-testid="health-recorder-off"]').waitFor({ timeout: T });
        const put = asked.slice(before).filter((a) => a.method === "PUT");
        same(put.map((a) => [a.path, a.body]), [["/native/admin/health/recorder", '{"enabled":false}']], "what was sent");
        same(await page.locator('[data-testid="health-recorder"]').getAttribute("aria-checked"), "false", "the switch");
        // The stream stays open, and what the ring holds stays on the page.
        same(node.clients(), 1, "subscribers while the recorder is off");
        expect((await text("tile-store-value")).includes("MiB"), "the tiles while the recorder is off");
        const stopped = await text("health-footer");
        await page.waitForTimeout(2200);
        same(await text("health-footer"), stopped, "the latest record while the recorder is off");
        await page.locator('[data-testid="health-recorder"]').click();
        await until("records again", async () => (await text("health-footer")) !== stopped);
        same(await count('[data-testid="health-recorder-off"]'), 0, "the notice once records come again");
        same(await page.locator('[data-testid="health-recorder"]').getAttribute("aria-checked"), "true", "the switch");
    });

    await step(`${theme}: the node's own notices: the recorder turned off elsewhere, and a record that could not be written`, async () => {
        node.setRecorder(false);
        await page.locator('[data-testid="health-recorder-off"]').waitFor({ timeout: T });
        node.setRecorder(true);
        await until("the notice gone with the next record", async () => (await count('[data-testid="health-recorder-off"]')) === 0);
        node.notice("write error: No space left on device (os error 28)");
        same(await text("health-notice"), "The node says: write error: No space left on device (os error 28)", "the write error");
    });

    await step(`${theme}: the stream closed as too slow, and lost: said, opened again, and the page goes on`, async () => {
        const opened = sockets.length;
        node.pause(true);
        node.drop(1008, "too slow");
        const said = await text("health-stream-lost");
        expect(said.includes("did not keep up"), said);
        await until("a second connection", async () => node.clients() === 1 && sockets.length === opened + 1);
        await until("the notice gone", async () => (await count('[data-testid="health-stream-lost"]')) === 0);
        // A notice held for the connection it came on.
        same(await count('[data-testid="health-notice"]'), 0, "the old connection's notice");
        node.drop(1011, "gone");
        expect((await text("health-stream-lost")).includes("The live stream is lost"), "a loss that is not the node's \"too slow\"");
        expect((await text("tile-store-value")).includes("MiB"), "the figures while the stream is lost");
        await until("a third connection", async () => node.clients() === 1 && sockets.length === opened + 2);
        node.pause(false);
        const stopped = await text("health-footer");
        await until("records again", async () => (await text("health-footer")) !== stopped);
    });

    await step(`${theme}: an hour, a day, seven days: asked of the node in 300 intervals, and drawn with their least and greatest`, async () => {
        for (const [key, span, each] of [
            ["1h", 3600, "12 s"],
            ["24h", 86400, "5 min"],
            ["7d", 604800, "34 min"],
        ]) {
            const before = asked.length;
            await page.locator(`[data-testid="health-time-${key}"]`).click();
            await until(`the note for ${key}`, async () => (await text("health-time-note")).includes(`each point is the mean of ${each}`));
            const range = asked.slice(before).filter((a) => a.path.endsWith("/range"));
            expect(range.length >= 1, `no range asked for ${key}`);
            same([Number(range[0].query.to) - Number(range[0].query.from), range[0].query.points, Object.keys(range[0].query).sort()], [span, "300", ["from", "points", "to"]], `the range asked for ${key}`);
            const chart = page.locator('[data-testid="chart-store-size"]');
            await chart.locator("svg path[stroke]").first().waitFor({ state: "attached", timeout: T });
            // The shading from the least to the greatest of each interval.
            expect(await chart.locator('svg path[fill-opacity="0.18"]').count(), `no least-to-greatest shading for ${key}`);
            await chart.locator("svg").focus();
            const readout = await chart.locator(".viz-tip").innerText({ timeout: T });
            expect(/mean of/.test(readout) && / to /.test(readout), `the readout of an interval: ${readout}`);
        }
        // The tiles are the stream's latest whatever time the charts show.
        expect((await text("health-footer")).startsWith("Latest record"), "the footer in a range");
        await page.locator('[data-testid="health-time-5m"]').click();
        same(await text("health-time-note"), "live, one record a second", "back to live");
    });

    await step(`${theme}: a node that has only just started: no record yet`, async () => {
        node.setEmpty(true);
        await open();
        same(await text("health-empty"), "No records yet. The first arrives within a second.", "what the page says");
        same(await text("tile-store-value"), "–", "a tile with no record");
        expect((await text("chart-store-size")).includes("No records in this time."), "a chart with no record");
        node.setEmpty(false);
        await until("the first record", async () => (await count('[data-testid="health-empty"]')) === 0);
        expect((await text("tile-store-value")).includes("MiB"), "the tile once a record came");
    });

    await step(`${theme}: a node without the routes: said in one line, and no stream is tried`, async () => {
        node.setRoutes(false);
        const opened = sockets.length;
        await open();
        same(await text("health-absent"), "This node does not record health.", "what the page says");
        await page.waitForTimeout(1500);
        same(sockets.length, opened, "WebSockets tried");
        same(await count('[data-testid="health-page"]'), 0, "the charts");
        node.setRoutes(true);
    });

    await context.close();
}

await browser.close();
await served.stop();
console.log(`\n${passed} passed, ${failed.length} failed`);
if (failed.length) console.log(`failed: ${failed.join("; ")}`);
process.exit(failed.length ? 1 : 0);
