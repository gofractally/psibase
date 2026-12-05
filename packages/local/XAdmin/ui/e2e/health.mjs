// THE "DATABASE HEALTH" PAGE OF THE NODE ADMIN, in a browser
// (gofractally/psibase#2396).
//
// THIS DOES NOT TEST A NODE. Every request is answered by a stand-in written
// from the format's description (health-standin.mjs, beside this file, which
// test/health-standin.test.mjs holds to the format's example files). What is
// tested is the page: that the figures it shows are the ones in the records
// it was sent, that it asks before the record is turned off (its history is
// deleted) and what it shows once it is, what it says when the stream is
// lost, when the node is too new to have the routes or has no record yet,
// that it opens the stream again, what it asks for an hour and for seven
// days, that the segment map tells freed space that is being left alone from
// freed space the compactor will take, that a state has one colour in the
// chart and in the map, and that all of it holds in the light and the dark
// theme. Once, in the light theme: stores of 3,200 and of 200,000 segments
// (the map draws groups), a Rust node's figures, a node with no chain, a
// reader that is stuck (the lag chart's greatest shows it), a node whose
// record is off (and turned on from there), one whose span is 0, one that
// could not write its settings, and one that keeps a minute of records. And, since the
// stand-in's visitor has no chain account: that the sidebar names the node's
// host, with no placeholder.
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

const MIB = 1048576;
/** A segment's state, and whether the compactor takes it: by rules written here, not taken from the page. */
const stateOf = (x) => (x.flags & 16 ? "free" : x.flags & 8 ? "emptied" : x.flags & 32 ? "prepared" : x.flags & 4 ? "being written" : "read-only");
const over = (x) => stateOf(x) === "read-only" && Math.floor(x.freed / 64) * 64 >= 16 * MIB;
/** The words of the block that stands for `size` segments from `first` (more than one). */
const groupWords = (all, first, size) => {
    const group = all.slice(first, first + size);
    const states = ["read-only", "being written", "emptied", "prepared", "free"].map((name) => [name, group.filter((x) => stateOf(x) === name).length]).filter(([, n]) => n);
    const inUse = group.filter((x) => stateOf(x) !== "free");
    const freed = inUse.reduce((sum, x) => sum + Math.floor(x.freed / 64) * 64, 0);
    const readOnly = group.filter((x) => stateOf(x) === "read-only").length;
    const n = group.filter(over).length;
    return [
        `Segments ${first.toLocaleString("en-US")} to ${(first + group.length - 1).toLocaleString("en-US")} (${bytes(group.length * 32 * MIB)}): ${states.map(([name, count]) => `${count.toLocaleString("en-US")} ${name}`).join(", ")}`,
        ...(inUse.length ? [`${bytes(freed)} freed`] : []),
        ...(readOnly ? [`${n.toLocaleString("en-US")} ${n === 1 ? "segment" : "segments"} over the compactor's line`] : []),
    ].join("; ");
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
        node.setScenario("cpp");
        node.setCross(false);
        node.setNoChain(false);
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
        // Made-up figures say that they are.
        same(await text("health-sample"), "Sample data. These figures are made up by a stand-in for a node; they are not a node's.", "the badge over a stand-in's figures");
    });

    await step(`${theme}: the sidebar's heading, for an admin with no chain account: the node's host, and no placeholder`, async () => {
        const heading = (await page.locator('[data-sidebar="header"], [data-slot="sidebar-header"]').first().innerText({ timeout: T })).replace(/\s+/g, " ").trim();
        same(heading, "psibase.localhost", "the sidebar's heading");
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
        same(await text("tile-store-value"), "704 MiB", "a C++ node's store");
        expect((await text("tile-store")).includes("of 64 GiB, the size it is configured for; the bar is the part used"), `the store's limit: ${await text("tile-store")}`);
        same(await text("tile-reclaimable-value"), bytes(r.reclaimable), "reclaimable");
        // About 160 MiB are freed and the compactor will take none of it: said, not left to be guessed.
        expect(r.reclaimable > 140 * MIB && r.segments_compactable === 0, "the stand-in's C++ figures");
        expect((await text("tile-reclaimable")).includes("none of it in a compactable segment: all of it is in segments the compactor will not take yet"), `reclaimable: ${await text("tile-reclaimable")}`);
        // The tile and the map are of the same store.
        expect((await text("segment-map-caption")).startsWith(`${r.segments} in the file`), `the map's count against the record's ${r.segments}: ${await text("segment-map-caption")}`);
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
        expect((await text("chart-reclaimable")).includes("It includes freed space in segments the compactor will not take yet: it takes a read-only segment only once 16 MiB of it are freed."), "the reclaimable chart's note");
        // Nothing is judged: no status colour is on the page.
        same(await count('[data-testid="health-page"] [class*="text-destructive"], [data-testid="health-page"] [class*="bg-destructive"]'), 0, "judgements on the page");
    });

    await step(`${theme}: operations by kind: the kinds with any, the busiest first; those with none and those the engine never performs are named apart`, async () => {
        const rows = await page.locator('[data-testid="kind-bars"] tbody tr td:first-child').allInnerTexts();
        same(rows.slice(0, 2), ["Cursor lower bound", "Cursor value"], "the two busiest kinds");
        same([...rows].sort(), ["Cursor lower bound", "Cursor next", "Cursor previous", "Cursor upper bound", "Cursor value", "Transaction remove", "Transaction upsert"], "the kinds shown");
        const rates = (await page.locator('[data-testid="kind-bars"] tbody tr td:nth-child(3)').allInnerTexts()).map(Number);
        expect(rates.every((rate, i) => i === 0 || rates[i - 1] >= rate), `not ranked: ${rates}`);
        expect(rates[0] > 100 && rates[0] < 220, `cursor lower bound a second: ${rates[0]}`);
        const quiet = await text("kinds-quiet");
        same(quiet.split(":")[1].split(",").length, 7, "kinds named as having none in this time");
        const never = await text("kinds-never");
        expect(never.startsWith("Never performed by this node's engine:"), never);
        same(never.split(":")[1].split(",").length, 11, "kinds named as never performed");
        // What is listed and what is said never to happen do not contradict each other.
        const named = [quiet, never].flatMap((line) => line.split(":")[1].replace(/\.$/, "").split(",").map((name) => name.trim()));
        same(named.length + rows.length, 25, "every kind is in one of the three places");
        for (const row of rows) expect(!named.includes(row.toLowerCase()), `"${row}" is shown and also named as having none`);
        expect(never.includes("tree upsert") && never.includes("tree remove range (counted)") && !rows.some((r) => r.startsWith("Tree")), "the tree kinds");
    });

    await step(`${theme}: the segment map: freed space drawn one way, and the compactor's line on every read-only segment`, async () => {
        const map = page.locator('[data-testid="segment-map"]');
        expect((await text("segment-map-caption")).endsWith("each block is one segment (32 MiB)."), await text("segment-map-caption"));
        same(await map.locator(".viz-block").count(), 22, "blocks");
        same(
            await map.locator("ul li").allInnerTexts(),
            [
                "Read-only (9)",
                "Being written (4)",
                "Prepared (empty, ready for writers) (8)",
                "Free (1)",
                "Lighter, from the top: the part that is freed",
                "Outlined: freed down to the compactor's line (0 segments)",
                "Bar at the top: pinned in memory (none pinned)",
                "Tick: the compactor's line",
            ],
            "the legend: every colour and mark on the map",
        );
        expect(!(await page.locator('[data-testid="health-page"]').innerText()).toLowerCase().includes("queued"), "\"queued\" is on the page");
        // Nine read-only segments, each with the line marked and none over it: left alone, and said to be.
        same(await map.locator('.viz-block[data-over="false"]').count(), 9, "read-only blocks under the line");
        same(await map.locator('.viz-block[data-over="true"], .viz-block.viz-over').count(), 0, "blocks over the line");
        same(await map.locator('.viz-block [data-part="line"]').count(), 9, "ticks");
        const words = await map.locator(".viz-block").first().getAttribute("title");
        expect(/^Segment 0: read-only; 1[1-5](\.\d+)? MiB freed; under the compactor's line: left alone; .+ old$/.test(words), `a read-only segment's words: ${words}`);
        // The tick is at half the block's height: 16 MiB of 32.
        const tick = await map.locator('.viz-block [data-part="line"]').first().evaluate((e) => {
            const line = e.getBoundingClientRect();
            const block = e.parentElement.getBoundingClientRect();
            return (line.top + line.height / 2 - block.top) / block.height;
        });
        expect(Math.abs(tick - 0.5) < 0.03, `the tick is at ${tick} of the block's height`);
        same(await map.locator(".viz-block").nth(21).getAttribute("title"), "Segment 21: free", "a free segment's words (the stand-in's still says 32 MiB freed, 54 s old)");
        expect(/^Segment 13: prepared; 0 B freed$/.test(await map.locator(".viz-block").nth(13).getAttribute("title")), `a prepared segment's words: ${await map.locator(".viz-block").nth(13).getAttribute("title")}`);
        same(
            await text("segment-map-rule"),
            "The compactor takes a read-only segment only once at least 16 MiB of its 32 MiB are freed; below that line it leaves the segment alone on purpose. 0 of the 9 read-only segments are over it.",
            "the rule, in a sentence",
        );
    });

    await step(`${theme}: a state has one colour: read-only blue and being written orange, in the chart and in the map`, async () => {
        same(await page.locator('[data-testid="chart-segments"] ul li').allInnerTexts(), ["All", "Read-only", "Being written", "Emptied", "Prepared", "Free", "Compactable"], "the chart's lines");
        const colors = await page.evaluate(() => {
            const rgb = (e, what) => getComputedStyle(e)[what];
            const chart = [...document.querySelectorAll('[data-testid="chart-segments"] ul li')].map((li) => [li.innerText.trim(), rgb(li.querySelector(".viz-key"), "backgroundColor")]);
            const map = [...document.querySelectorAll('[data-testid="segment-map"] ul li')].slice(0, 4).map((li) => [li.innerText.trim().replace(/ \(.*$/, ""), rgb(li.querySelector(".viz-swatch"), "backgroundColor")]);
            const lines = [...document.querySelectorAll('[data-testid="chart-segments"] svg path[stroke]')].map((p) => rgb(p, "stroke"));
            const block = (n) => rgb(document.querySelectorAll('[data-testid="segment-map"] .viz-block')[n], "backgroundImage");
            return { chart: Object.fromEntries(chart), map: Object.fromEntries(map), lines, readOnlyBlock: block(0), activeBlock: block(9) };
        });
        const expected = theme === "light" ? { blue: "rgb(37, 125, 224)", orange: "rgb(244, 114, 48)" } : { blue: "rgb(51, 140, 237)", orange: "rgb(231, 102, 36)" };
        same([colors.chart["Read-only"], colors.map["Read-only"]], [expected.blue, expected.blue], "read-only, in the chart and in the map");
        same([colors.chart["Being written"], colors.map["Being written"]], [expected.orange, expected.orange], "being written, in the chart and in the map");
        same(colors.chart["Prepared"], colors.map["Prepared"], "prepared");
        same(colors.chart["Free"], colors.map["Free"], "free");
        expect(colors.readOnlyBlock.includes(expected.blue) && colors.activeBlock.includes(expected.orange), `the blocks' own colours: ${colors.readOnlyBlock} / ${colors.activeBlock}`);
        // The lines are drawn in the legend's colours, and "All" in one that is no state's.
        expect(colors.lines.includes(expected.blue) && colors.lines.includes(expected.orange), "the lines' colours");
        expect(!Object.entries(colors.chart).some(([name, color]) => name !== "All" && color === colors.chart.All), "\"All\" shares a state's colour");
    });

    await step(`${theme}: a segment freed down to the line: outlined, counted as the record counts it, and its bytes named on the tile`, async () => {
        node.pause(false);
        node.setCross(true);
        await open();
        const map = page.locator('[data-testid="segment-map"]');
        await map.locator(".viz-block.viz-over").waitFor({ timeout: T });
        same(await map.locator('.viz-block[data-over="true"]').count(), 1, "blocks over the line");
        same(await map.locator(".viz-block").nth(5).getAttribute("title"), "Segment 5: read-only; 17 MiB freed; over the compactor's line; " + (await map.locator(".viz-block").nth(5).getAttribute("title")).split("; ").pop(), "its words");
        expect((await map.locator("ul").innerText()).includes("Outlined: freed down to the compactor's line (1 segment)"), "the legend's count");
        expect((await text("segment-map-rule")).includes("1 of the 9 read-only segments is over it."), await text("segment-map-rule"));
        await until("the tile", async () => (await text("tile-reclaimable")).includes("17 MiB of it in 1 compactable segment; the rest is in segments the compactor will not take yet"));
        // The outline is the colour of the chart's "Compactable" line.
        const colors = await page.evaluate(() => [
            getComputedStyle(document.querySelector('[data-testid="segment-map"] .viz-block.viz-over')).boxShadow,
            getComputedStyle([...document.querySelectorAll('[data-testid="chart-segments"] ul li')].find((li) => li.innerText.trim() === "Compactable").querySelector(".viz-key")).backgroundColor,
        ]);
        expect(colors[0].includes(colors[1]), `the outline ${colors[0]} against the line ${colors[1]}`);
        node.setCross(false);
        await open();
        await until("the map without it", async () => (await map.locator(".viz-block.viz-over").count()) === 0 && (await map.locator(".viz-block").count()) === 22);
        await until("records", async () => (await text("health-footer")).startsWith("Latest record"));
    });

    if (shots) {
        await step(`${theme}: a screenshot`, async () => {
            await page.mouse.move(0, 0);
            await page.screenshot({ path: path.join(shots, `health-dashboard-${theme}.png`), fullPage: true });
        });
    }

    const choices = async () => (await page.locator('[data-testid^="health-time-"]:is(button)').allInnerTexts()).join();
    const puts = (from) => asked.slice(from).filter((a) => a.method === "PUT").map((a) => [a.path, a.body]);

    await step(`${theme}: the recorder's switch: turning off asks first and sends nothing if declined; confirmed, the record is off; on again is a new and empty record`, async () => {
        node.pause(false);
        const before = asked.length;
        const recorder = page.locator('[data-testid="health-recorder"]');
        await recorder.click();
        same(await text("health-turn-off-question"), "Turn the record off? Its history (7 days) is deleted.", "the question");
        await page.locator('[data-testid="health-turn-off-cancel"]').click();
        await page.waitForTimeout(600);
        same(puts(before), [], "what was sent when the question was declined");
        same([await recorder.getAttribute("aria-checked"), await count('[data-testid="health-record-off"]'), await count('[data-testid="health-turn-off-question"]')], ["true", 0, 0], "the page after declining");
        // Confirmed: sent, and the page is the off state, read again from the node.
        await recorder.click();
        await page.locator('[data-testid="health-turn-off-confirm"]').click();
        await page.locator('[data-testid="health-record-off"]').waitFor({ timeout: T });
        same(puts(before), [["/native/admin/health/recorder", '{"enabled":false}']], "what was sent");
        same(await text("health-record-off"), "The record is off: only what arrives while this page is open is shown", "what the page says");
        await until("the switch", async () => (await recorder.getAttribute("aria-checked")) === "false");
        await until("the live view alone", async () => (await choices()) === "5 minutes");
        // The stream stays open and its records go on: the node samples all the same, and the page does not say that it does not.
        same(node.clients(), 1, "subscribers while the record is off");
        const stopped = await text("health-footer");
        await until("records while the record is off", async () => (await text("health-footer")) !== stopped);
        await page.waitForTimeout(1200);
        same(await count('[data-testid="health-recorder-off"]'), 0, "a warning that the node is not sampling");
        // On: not asked, a new ring of the node's span, and nothing in it from before.
        const mark = asked.length;
        await recorder.click();
        await until("the times of a record that is kept", async () => (await choices()) === "5 minutes,1 hour,24 hours,7 days");
        same(puts(mark), [["/native/admin/health/recorder", '{"enabled":true}']], "what was sent");
        same([await count('[data-testid="health-turn-off-question"]'), await count('[data-testid="health-record-off"]')], [0, 0], "a question, or the off line, once it is on");
        await until("the switch", async () => (await recorder.getAttribute("aria-checked")) === "true");
        same(await text("health-reach"), "The record goes back 7 days.", "how far back the new record can go");
        await page.locator('[data-testid="health-time-1h"]').click();
        await until("the hour's note", async () => (await text("health-time-note")).includes("each point is the mean of 12 s"));
        const chart = page.locator('[data-testid="chart-store-size"]');
        await chart.locator('button:has-text("Table")').click();
        await page.waitForTimeout(500);
        const rows = await chart.locator("tbody tr").count();
        expect(rows <= 3, `an hour of a record made seconds ago has ${rows} intervals with records`);
        await chart.locator('button:has-text("Chart")').click();
        await page.locator('[data-testid="health-time-5m"]').click();
        // (The stand-in's history again, for the steps below.)
        node.setScenario("cpp");
        await open();
        await until("records", async () => (await text("health-footer")).startsWith("Latest record"));
    });

    await step(`${theme}: the node's own word: the recorder turned off and on elsewhere, and a record that could not be written`, async () => {
        const recorder = page.locator('[data-testid="health-recorder"]');
        node.setRecorder(false);
        await page.locator('[data-testid="health-record-off"]').waitFor({ timeout: T });
        await until("the switch", async () => (await recorder.getAttribute("aria-checked")) === "false");
        same(await count('[data-testid="health-recorder-off"], [data-testid="health-turn-off-question"]'), 0, "a stale warning, or a question nobody asked for");
        node.setRecorder(true);
        await until("the off line gone with the first record of the new ring", async () => (await count('[data-testid="health-record-off"]')) === 0);
        await until("the switch", async () => (await recorder.getAttribute("aria-checked")) === "true");
        node.setScenario("cpp");
        await open();
        await until("records", async () => (await text("health-footer")).startsWith("Latest record"));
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

    if (theme === "light") {
        for (const [scenario, segments, caption, blocks, size] of [
            ["large", 3200, "each block is 512 MiB (16 segments).", 200, 16],
            ["huge", 200000, "each block is 32 GiB (1,024 segments).", 196, 1024],
        ]) {
            await step(`a store of ${segments.toLocaleString("en-US")} segments: the map draws ${blocks} blocks, says what a block stands for, and a block gives its numbers`, async () => {
                node.setScenario(scenario);
                const began = Date.now();
                await open();
                const map = page.locator('[data-testid="segment-map"]');
                await map.waitFor({ timeout: T });
                const took = Date.now() - began;
                expect(took < 5000, `the map took ${took} ms`);
                const said = await text("segment-map-caption");
                expect(said.startsWith(`${segments.toLocaleString("en-US")} in the file`) && said.endsWith(caption), said);
                same(await map.locator(".viz-block").count(), blocks, "blocks");
                expect((await map.locator("*").count()) < 600, "the map's elements");
                same(await map.locator('.viz-block [data-part="line"]').count(), 0, "ticks on blocks of several segments");
                const all = node.segments(0);
                // A block in the middle, one that holds a segment over the line, and the last (free ones).
                const firstOver = Math.floor(all.findIndex(over) / size);
                for (const n of [Math.floor(blocks / 2), firstOver, blocks - 1]) {
                    const block = map.locator(".viz-block").nth(n);
                    await block.hover();
                    same(await block.getAttribute("title"), groupWords(all, n * size, size), `block ${n}`);
                    same(await block.getAttribute("aria-label"), groupWords(all, n * size, size), `block ${n}, for a screen reader`);
                }
                same(await map.locator(".viz-block").nth(firstOver).evaluate((e) => e.classList.contains("viz-over")), true, "a block that holds a segment over the line is outlined");
                const compactable = all.filter(over);
                expect((await map.locator("ul").innerText()).includes(`Outlined: holds a segment freed down to the compactor's line (${compactable.length.toLocaleString("en-US")} segments)`), await map.locator("ul").innerText());
                expect((await text("segment-map-rule")).includes(`${compactable.length.toLocaleString("en-US")} of the ${all.filter((x) => stateOf(x) === "read-only").length.toLocaleString("en-US")} read-only segments are over it.`), await text("segment-map-rule"));
                const freed = compactable.reduce((sum, x) => sum + Math.floor(x.freed / 64) * 64, 0);
                expect((await text("tile-reclaimable")).includes(`${bytes(freed)} of it in ${compactable.length.toLocaleString("en-US")} compactable segments`), await text("tile-reclaimable"));
                // The page still answers at once: a chart's table opens, and records keep coming.
                const clicked = Date.now();
                await page.locator('[data-testid="chart-store-size"] button:has-text("Table")').click();
                await page.locator('[data-testid="chart-store-size"] tbody tr').first().waitFor({ timeout: T });
                expect(Date.now() - clicked < 1500, `a click took ${Date.now() - clicked} ms`);
                const stopped = await text("health-footer");
                await until("records going on", async () => (await text("health-footer")) !== stopped);
            });
        }

        await step("a Rust node's figures, asked for by the address: wasm memory and code, and no prepared segments", async () => {
            await page.goto(`${ORIGIN}/?scenario=rust#/health`);
            await page.locator('[data-testid="segment-map"]').waitFor({ timeout: T });
            same(node.scenario(), "rust", "the stand-in's scenario");
            same(await text("tile-store-value"), "256 MiB", "the store");
            same(await text("memory-split-memory-wasm-code"), "Wasm code\n50 MiB", "wasm code");
            expect(/^Wasm memory\n[12]\.\d\d MiB$/.test(await text("memory-split-memory-wasm-memory")), `wasm memory: ${await text("memory-split-memory-wasm-memory")}`);
            same(await page.locator('[data-testid="segment-map"] ul li').allInnerTexts().then((all) => all.slice(0, 3)), ["Read-only (5)", "Being written (2)", "Free (1)"], "the states present");
            expect((await page.locator('[data-testid="kind-bars"] tbody tr td:first-child').allInnerTexts()).includes("Cursor seek"), "cursor seek, which the Rust engine performs");
        });

        await step("a store with segments pinned in memory: a bar on each, counted in the legend, and their own line", async () => {
            await page.goto(`${ORIGIN}/?scenario=pinned#/health`);
            const map = page.locator('[data-testid="segment-map"]');
            await map.waitFor({ timeout: T });
            same(node.scenario(), "pinned", "the stand-in's scenario");
            same(await text("segment-map-legend-pinned"), "Bar at the top: pinned in memory (2 segments)", "the legend's line");
            same(await map.locator(".viz-block.viz-pinned").count(), 2, "blocks with the bar");
            same(await map.locator('.viz-block[data-pinned="1"]').count(), 2, "blocks that say they hold one pinned segment");
            expect((await map.locator(".viz-block.viz-pinned").first().getAttribute("title")).includes("pinned in memory"), "a pinned block's words");
            // The bar is drawn: the block's ::before has a height.
            const bar = await map.locator(".viz-block.viz-pinned").first().evaluate((e) => getComputedStyle(e, "::before").height);
            same(bar, "3px", "the bar's height");
            expect((await text("segment-map-rule")).includes("for one pinned in memory"), await text("segment-map-rule"));
        });

        await step("a node with no chain: \"no chain yet\", not block 1", async () => {
            node.setScenario("cpp");
            node.setNoChain(true);
            await open();
            await until("a record", async () => (await text("health-footer")).startsWith("Latest record"));
            same(await text("tile-head-value"), "no chain yet", "the head block's tile");
            expect(!(await text("tile-head")).includes("irreversible"), `the tile: ${await text("tile-head")}`);
            node.setNoChain(false);
        });

        await step("the store's sizes are the node's, asked each time the page opens; assumed, and said to be, where it gives none (404, 503)", async () => {
            node.setScenario("cpp");
            node.setCross(false);
            const rule = () => text("segment-map-rule");
            const base = "The compactor takes a read-only segment only once at least 16 MiB of its 32 MiB are freed; below that line it leaves the segment alone on purpose. 0 of the 9 read-only segments are over it.";
            const opened = async () => {
                const before = asked.filter((a) => a.path === "/native/admin/health/info").length;
                await open();
                await page.locator('[data-testid="segment-map"]').waitFor({ timeout: T });
                same(asked.filter((a) => a.path === "/native/admin/health/info").length - before >= 1, true, "the node was asked when the page opened");
            };
            await opened();
            same(await rule(), base, "the rule by the node's word");
            same(await text("health-reach"), "The record goes back 7 days.", "how far back the record goes");
            // A node from before the route (404), and one that had no store open when it started (503).
            node.setScenario("old");
            await opened();
            same(await rule(), `${base} These numbers are assumed: this node does not say its store's sizes.`, "a node without the route");
            same(await text("health-reach"), "The record goes back 7 days (assumed).", "the record's reach where the node does not say");
            node.setScenario("nostore");
            await opened();
            same(await rule(), `${base} These numbers are assumed: this node had no store open when it started, and does not know its sizes.`, "a node that does not know its store's sizes");
            // The node says: a line at 12 MiB. Segments with 12 MiB or more freed are then over it, and nothing is assumed.
            node.setScenario("cpp");
            node.setInfo({ compactThreshold: 12 * MIB });
            await opened();
            const all = node.segments(Math.floor(Date.now() / 1000));
            const n = all.filter((x) => stateOf(x) === "read-only" && Math.floor(x.freed / 64) * 64 >= 12 * MIB).length;
            expect(n > 0 && n < 9, `the stand-in's read-only segments over 12 MiB: ${n}`);
            same(await rule(), `The compactor takes a read-only segment only once at least 12 MiB of its 32 MiB are freed; below that line it leaves the segment alone on purpose. ${n} of the 9 read-only segments ${n === 1 ? "is" : "are"} over it.`, "the rule by the node's word, changed");
            same(await page.locator('[data-testid="segment-map"] .viz-block.viz-over').count(), n, "blocks outlined");
            // Asked once by one page, not with every record.
            const mark = asked.filter((a) => a.path === "/native/admin/health/info").length;
            await page.waitForTimeout(2500);
            same(asked.filter((a) => a.path === "/native/admin/health/info").length, mark, "more requests for the sizes by the same page");
            node.setInfo(undefined);
        });

        await step("a ring of 24 hours: no \"7 days\" is offered, and the page says how far back the record goes", async () => {
            node.setScenario("day");
            await open();
            await page.locator('[data-testid="health-page"]').waitFor({ timeout: T });
            await until("the day's choices", async () => (await page.locator('[data-testid^="health-time-"]:is(button)').allInnerTexts()).join() === "5 minutes,1 hour,24 hours");
            same(await text("health-reach"), "The record goes back 1 day.", "how far back");
            const before = asked.length;
            await page.locator('[data-testid="health-time-24h"]').click();
            await until("the day's range", async () => asked.slice(before).some((a) => a.path.endsWith("/range") && Number(a.query.to) - Number(a.query.from) === 86400));
            // A ring of an hour offers nothing longer.
            node.setInfo({ capacity: 3600 });
            await open();
            await until("the hour's choices", async () => (await page.locator('[data-testid^="health-time-"]:is(button)').allInnerTexts()).join() === "5 minutes,1 hour");
            same(await text("health-reach"), "The record goes back 1.0 hours.", "how far back");
            node.setInfo(undefined);
        });

        await step("a record of another version: said plainly, and nothing of it is read", async () => {
            node.setScenario("cpp");
            node.setInfo({ version: 2 });
            const sockets0 = sockets.length;
            await open();
            same(
                await text("health-unknown-version"),
                "This page does not know this record version: the node's health record is version 2 with records of 384 bytes, and this page reads version 1 with records of 384 bytes. Nothing of it is shown.",
                "what the page says",
            );
            await page.waitForTimeout(1500);
            same(sockets.length, sockets0, "streams opened for a record the page cannot read");
            same(await page.locator('[data-testid="health-page"]').count(), 0, "charts");
            node.setInfo({ recordSize: 512 });
            await open();
            expect((await text("health-unknown-version")).includes("version 1 with records of 512 bytes"), await text("health-unknown-version"));
            node.setInfo(undefined);
        });

        await step("a reader that is stuck: the lag's tile is the latest record's, and over a day the chart's main line is each interval's greatest", async () => {
            node.setScenario("stuck");
            node.setCross(false);
            await open();
            await until("records", async () => (await text("health-footer")).startsWith("Latest record"));
            const chart = page.locator('[data-testid="chart-reader-lag"]');
            expect((await chart.innerText()).includes("Space the store cannot reuse because a reader is still looking at it; 0 means no reader is behind."), `the chart's note: ${await chart.innerText()}`);
            // Now: the latest record's figure, beside the store's tiles.
            node.pause(true);
            await page.waitForTimeout(1300);
            const r = node.last();
            await until("the last record on the page", async () => (await text("health-footer")).includes(`number ${r.seq.toLocaleString("en-US")} since`));
            same(await text("tile-reader-lag-value"), r.oldest_reader_lag.toLocaleString("en-US"), "the tile");
            same(await page.locator('[data-testid="tile-reclaimable"] + [data-testid="tile-reader-lag"]').count(), 1, "the tile is beside the store's");
            // Live: one line, the value of each second.
            same(await chart.locator("ul li").count(), 0, "a legend over the live line");
            node.pause(false);
            // A day: 288 seconds to a point. A stall of 45 seconds is lost in such a mean and stands in the greatest.
            await page.locator('[data-testid="health-time-24h"]').click();
            await until("the day's note", async () => (await text("health-time-note")).includes("each point is the mean of 5 min"));
            await until("the two lines", async () => (await chart.locator("ul li").allInnerTexts()).join() === "Greatest,Mean");
            const tops = await chart.locator("svg path[stroke]").evaluateAll((paths) =>
                paths.map((p) => ({ stroke: getComputedStyle(p).stroke, width: getComputedStyle(p).strokeWidth, top: Math.min(...[...p.getAttribute("d").matchAll(/,(-?[\d.]+)/g)].map((m) => Number(m[1]))) })),
            );
            const keys = await chart.locator("ul li .viz-key").evaluateAll((all) => all.map((e) => getComputedStyle(e).backgroundColor));
            const top = (color) => Math.min(...tops.filter((p) => p.stroke === color).map((p) => p.top));
            expect(top(keys[0]) < top(keys[1]) - 20, `the greatest's line peaks at y ${top(keys[0])}, the mean's at ${top(keys[1])}`);
            // The axis reaches the stall's 45, which the mean alone would not need.
            const axis = (await chart.locator("svg text").allTextContents()).map(Number).filter((n) => !Number.isNaN(n));
            expect(Math.max(...axis) >= 45, `the axis: ${axis}`);
            await chart.locator('button:has-text("Table")').click();
            const rows = (await chart.locator("tbody tr").allInnerTexts()).map((row) => row.split("\t").slice(1).map(Number));
            same(Math.max(...rows.map(([greatest]) => greatest)), 45, "the greatest of the day");
            expect(rows.some(([greatest, mean]) => greatest === 45 && mean < 5), `no interval with a greatest of 45 and a small mean: ${JSON.stringify(rows.slice(0, 6))}`);
            await chart.locator('button:has-text("Chart")').click();
            await page.locator('[data-testid="health-time-5m"]').click();
            node.setCross(undefined);
        });

        await step("a record that is off: said in one line, the live view drawn from the stream, no longer time offered, and the switch off", async () => {
            node.setScenario("off");
            const before = asked.length;
            await open();
            await page.locator('[data-testid="health-page"]').waitFor({ timeout: T });
            same(await text("health-record-off"), "The record is off: only what arrives while this page is open is shown", "what the page says");
            same((await page.locator('[data-testid^="health-time-"]:is(button)').allInnerTexts()).join(), "5 minutes", "the times offered");
            same(await page.locator('[data-testid="health-recorder"]').getAttribute("aria-checked"), "false", "the switch");
            // The node is sampling: the page does not say that it is not, nor how far back a record goes that is not kept.
            same(await count('[data-testid="health-recorder-off"], [data-testid="health-reach"]'), 0, "what is said of a record that is kept");
            // What arrives is shown: the tiles, and a chart that grows from nothing.
            await until("records", async () => (await text("health-footer")).startsWith("Latest record"));
            same(await text("tile-store-value"), "704 MiB", "the store's tile");
            const chart = page.locator('[data-testid="chart-store-size"]');
            await chart.locator('button:has-text("Table")').click();
            await until("three records in the table", async () => (await chart.locator("tbody tr").count()) >= 3);
            const rows = await chart.locator("tbody tr").count();
            expect(rows < 30, `the table has ${rows} rows a few seconds after the page opened`);
            await chart.locator('button:has-text("Chart")').click();
            same(asked.slice(before).filter((a) => a.path.endsWith("/range")).length, 0, "ranges asked of a node that keeps no record");
            // The node said `recorder off` on the stream, before its records: no warning that it is not sampling stands beside the off line.
            same(await count('[data-testid="health-recorder-off"]'), 0, "a warning that the node is not sampling");
            // Turned on from here: not asked, and the times of the node's span come back, read again from the node.
            const mark = asked.length;
            await page.locator('[data-testid="health-recorder"]').click();
            await until("the times of a record that is kept", async () => (await choices()) === "5 minutes,1 hour,24 hours,7 days");
            same(puts(mark), [["/native/admin/health/recorder", '{"enabled":true}']], "what was sent");
            same([await count('[data-testid="health-record-off"]'), await count('[data-testid="health-turn-off-question"]')], [0, 0], "the off line, or a question, once it is on");
            same(await text("health-reach"), "The record goes back 7 days.", "how far back");
        });

        await step("a node set to keep no record (a span of 0): said, the switch disabled, and the live view drawn from the stream", async () => {
            node.setScenario("nospan");
            const before = asked.length;
            await open();
            await page.locator('[data-testid="health-page"]').waitFor({ timeout: T });
            same(await text("health-record-none"), "This node is set to keep no health record (health-span is 0): only what arrives while this page is open is shown", "what the page says");
            const recorder = page.locator('[data-testid="health-recorder"]');
            same([await recorder.getAttribute("aria-checked"), await recorder.isDisabled()], ["false", true], "the switch");
            same(await choices(), "5 minutes", "the times offered");
            await until("records", async () => (await text("health-footer")).startsWith("Latest record"));
            same(await text("tile-store-value"), "704 MiB", "the store's tile");
            same(await count('[data-testid="health-record-off"], [data-testid="health-recorder-off"], [data-testid="health-reach"]'), 0, "what is said of a record that could be kept");
            same(asked.slice(before).filter((a) => a.method === "PUT" || a.path.endsWith("/range")).length, 0, "changes or ranges asked of a node that keeps no record");
        });

        await step("a node that could not write its settings: the page says how long the change holds", async () => {
            node.setScenario("cpp");
            node.setPersisted(false);
            await open();
            await until("records", async () => (await text("health-footer")).startsWith("Latest record"));
            same(await count('[data-testid="health-not-persisted"]'), 0, "before anything was changed");
            await page.locator('[data-testid="health-recorder"]').click();
            await page.locator('[data-testid="health-turn-off-confirm"]').click();
            same(await text("health-not-persisted"), "This holds until the node stops; the node could not write its settings.", "what the page says");
            await page.locator('[data-testid="health-record-off"]').waitFor({ timeout: T });
            // A node that can write them again: the next change is said no such thing of.
            node.setPersisted(true);
            await page.locator('[data-testid="health-recorder"]').click();
            await until("the line gone", async () => (await count('[data-testid="health-not-persisted"]')) === 0);
            node.setScenario("cpp");
        });

        await step("a record of 60 seconds: the live view is what the ring holds, and is named for it", async () => {
            node.setScenario("minute");
            await open();
            await page.locator('[data-testid="health-page"]').waitFor({ timeout: T });
            await until("the minute's choice", async () => (await page.locator('[data-testid^="health-time-"]:is(button)').allInnerTexts()).join() === "60 seconds");
            same(await text("health-reach"), "The record goes back 60 seconds.", "how far back");
            same(await count('[data-testid="health-record-off"]'), 0, "\"the record is off\" of a record that is kept");
            await until("records", async () => (await text("health-footer")).startsWith("Latest record"));
            const chart = page.locator('[data-testid="chart-store-size"]');
            await chart.locator('button:has-text("Table")').click();
            // Sixty seconds, less the stand-in's hole of twenty if it falls within them; and no more as records go on arriving.
            const first = await chart.locator("tbody tr").count();
            expect(first >= 38 && first <= 60, `the table has ${first} rows`);
            const stopped = await text("health-footer");
            await until("three more records", async () => (await text("health-footer")) !== stopped, T);
            await page.waitForTimeout(3000);
            const later = await chart.locator("tbody tr").count();
            expect(later >= 38 && later <= 60, `the table has ${later} rows after more records came`);
            await chart.locator('button:has-text("Chart")').click();
            node.setScenario("cpp");
        });

        await step("the dashboard: memory from the node's answer whether its figures are numbers or strings; an answer that is not understood is said to be", async () => {
            const dashboard = async (form) => {
                node.setPerf(form);
                await page.goto(`${ORIGIN}/#/dashboard`);
                await page.reload();
                await page.locator('h2:has-text("Dashboard")').waitFor({ timeout: T });
                await page.locator('text="RAM usage"').waitFor({ timeout: T });
                await page.waitForTimeout(800);
                return (await page.locator("body").innerText()).replace(/\s+/g, " ");
            };
            // 638812160 + 16023552 + 9633792 + 0 + 0 + 551354368 bytes: 610 + 16 + 10 + 526 MB, each rounded up as the chart does.
            for (const form of ["numbers", "strings"]) {
                const said = await dashboard(form);
                expect(/1,162 ?MB/.test(said), `figures as ${form}: the chart's total: "${said.slice(0, 400)}"`);
                same(await page.locator('[data-testid="dashboard-perf-error"]').count(), 0, `figures as ${form}: an error`);
                expect(!said.includes("Process memory statistics are unavailable"), `figures as ${form}: "unavailable"`);
            }
            await dashboard("broken");
            same(await text("dashboard-perf-error"), "The node's answer was not understood (/native/admin/perf).", "an answer that is not understood");
            node.setPerf("numbers");
        });

        await step("the dashboard's storage: from the health record; nothing, and no word of \"pressure\", from a node without one", async () => {
            node.setScenario("cpp");
            await page.goto(`${ORIGIN}/#/dashboard`);
            await page.reload();
            await page.locator('[data-testid="dashboard-storage"]').waitFor({ timeout: T });
            same(await text("dashboard-store-size"), "704 MiB", "the store's size");
            same(await text("dashboard-store-limit"), "1.1% of its limit of 64 GiB (the size it is configured for)", "against its limit");
            expect(/^1[4-7]\d MiB$/.test(await text("dashboard-reclaimable")), `reclaimable: ${await text("dashboard-reclaimable")}`);
            same(await text("dashboard-store-grow"), "63.3 GiB", "room to grow");
            expect((await text("dashboard-storage")).includes("Sample data"), "the stand-in's figures are not marked on the dashboard");
            node.setRoutes(false);
            await page.reload();
            await page.locator('text="RAM usage"').waitFor({ timeout: T });
            await page.waitForTimeout(1500);
            same(await page.locator('[data-testid="dashboard-storage"]').count(), 0, "a storage card from a node that does not record health");
            const said = await page.locator("body").innerText();
            expect(!/storage pressure|Storage information/i.test(said), `the page speaks of storage pressure: "${said.match(/[^.]*storage pressure[^.]*/i)?.[0]}"`);
            node.setRoutes(true);
        });

        await step("the routes' other answers: 405 for another method on a range, 404 for another name, and the stand-in's mark on each", async () => {
            const got = await page.evaluate(async () => {
                const ask = async (path, method) => {
                    const r = await fetch(path, { method });
                    return [r.status, r.headers.get("X-Psibase-Stand-In")];
                };
                return [await ask("/native/admin/health/range?from=1&to=2&points=1", "POST"), await ask("/native/admin/health/other", "GET"), await ask("/native/admin/health/recorder", "DELETE"), await ask("/native/admin/health/range?from=2&to=1&points=1", "GET")];
            });
            same(got, [[405, "1"], [404, "1"], [405, "1"], [400, "1"]], "status and mark");
        });
    }

    await context.close();
}

await browser.close();
await served.stop();
console.log(`\n${passed} passed, ${failed.length} failed`);
if (failed.length) console.log(`failed: ${failed.join("; ")}`);
process.exit(failed.length ? 1 : 0);
