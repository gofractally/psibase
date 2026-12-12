// The Trade page over its mock (yarn build:mock -> dist-mock), in headless
// Chromium: a visitor sees the market and nothing of an account's; signed
// in, every ticket is used once; an order's "filled" and "left" change
// when SOMEBODY ELSE trades with its level, by the event, with no reload
// and no query; screenshots light, dark and at phone width; and the
// main-thread measurements (src/mock/perf.ts).
//
// Run from a directory that holds node_modules/playwright-core:
//   node <this file> <dist-mock directory> [shots directory] [--perf]
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { createRequire } from "node:module";

const require = createRequire(path.join(process.cwd(), "x.js"));
const { chromium } = require("playwright-core");

const [dir, shots = "/tmp/trade-ui/shots"] = process.argv.slice(2).filter((a) => !a.startsWith("--"));
const perf = process.argv.includes("--perf");
fs.mkdirSync(shots, { recursive: true });

const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
const server = http.createServer((req, res) => {
    const file = path.join(dir, decodeURIComponent(new URL(req.url, "http://x").pathname).replace(/\/$/, "/index.html"));
    if (!file.startsWith(path.resolve(dir)) || !fs.existsSync(file)) return void res.writeHead(404).end();
    res.writeHead(200, { "content-type": types[path.extname(file)] ?? "application/octet-stream" }).end(fs.readFileSync(file));
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const origin = `http://127.0.0.1:${server.address().port}`;

let failed = 0;
const check = (what, ok, detail = "") => {
    if (!ok) failed += 1;
    console.log(`${ok ? "ok  " : "FAIL"} ${what}${detail ? `: ${detail}` : ""}`);
};

const browser = await chromium.launch();
// `known`: this device has shown an account's view before, so it holds how the tokens are written (lib/token-cache.ts);
// a visitor's view is not told by the wallet. False: a device that never did.
const open = async (query, viewport = { width: 1200, height: 900 }, known = true) => {
    const context = await browser.newContext({ viewport });
    if (known) await context.addInitScript(() => localStorage.setItem("trade:tokens", JSON.stringify({ 1: { precision: 4, label: "PSI" }, 2: { precision: 4, label: "USD" } })));
    const page = await context.newPage();
    page.on("pageerror", (e) => check("no page error", false, e.message));
    await page.goto(`${origin}/?${query}`);
    await page.waitForSelector("#pool-price");
    return page;
};
const text = (page, selector) => page.locator(selector).innerText();
const frame = (page) => page.evaluate(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))));

// ---- a visitor behind the identity gate (the standard's G6: trade's host is public) ----
{
    // THE FAULT AS IT WAS (the plugin asked the wallet a token's name for a visitor; the node's "sign-in required"
    // ended the visitor's session): kept as a switch of the mock so that the test below is seen to catch it.
    const before = await open("gate&as-before", undefined, false);
    await before.waitForTimeout(300);
    const was = await before.evaluate(() => ({ status: window.mock.state().status, note: document.querySelector("#price-note")?.innerText ?? "", wallet: window.mock.walletReads.visitor }));
    check("(the fault, reproduced with the plugin as it was: the wallet asked for a visitor, the session ended, the next read failed signed-out)", was.wallet > 0 && was.status === "stale" && was.note.includes("signed-out"), JSON.stringify(was));
    await before.context().close();

    const page = await open("gate", undefined, false);
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.waitForFunction(() => document.querySelector("#price-chart")?.chart?.shown?.state === "ready");
    await page.waitForTimeout(300);
    const seen = await page.evaluate(() => ({
        market: document.querySelector(".trade-market").innerText,
        problems: [...document.querySelectorAll(".trade-problem")].map((p) => p.innerText),
        stale: !!document.querySelector("#stale"),
        line: document.querySelector("#visitor-line")?.innerText ?? "",
        units: document.querySelector("#units-note")?.innerText ?? "",
        signedOut: document.querySelector("#signed-out")?.innerText ?? "",
        wallet: window.mock.walletReads,
        requests: { ...window.mock.service.requests },
        bids: document.querySelectorAll("#bids .trade-row").length,
        trades: document.querySelectorAll("#trades .trade-row").length,
    }));
    check("a visitor behind the gate sees the public market: book, trades and chart", seen.bids > 3 && seen.trades > 0, JSON.stringify(seen));
    check("no error line, nothing said to be stale, nothing uncaught", seen.problems.length === 0 && !seen.stale && errors.length === 0, JSON.stringify([seen.problems, seen.stale, errors]));
    check("no read through another app and no personal read was made for the visitor", seen.wallet.all === 0 && seen.requests.personal === 0, JSON.stringify([seen.wallet, seen.requests]));
    check("a token is shown by its number, and the page says why", seen.market === "Token 1 / Token 2" && /smallest unit/.test(seen.units), `${seen.market} | ${seen.units}`);
    check("the page says plainly: as of a block, sign in to trade", /as of block \d+\. Sign in to trade/.test(seen.line) && /Sign in to trade/.test(seen.signedOut), `${seen.line} | ${seen.signedOut}`);
    // "Read again" reads the public view again; signing in brings the names.
    const asked = seen.requests.public;
    await page.click("#visitor-refresh");
    await page.waitForFunction((n) => window.mock.service.requests.public > n, asked);
    check("Read again asks the public view once more, and nothing else", (await page.evaluate(() => window.mock.walletReads.all)) === 0);
    await page.screenshot({ path: `${shots}/mock-visitor-gate.png`, fullPage: true });
    await page.click("#sign-in");
    await page.waitForSelector("#ticket");
    check("signed in, the tokens have their names", (await text(page, ".trade-market")) === "PSI / USD" && (await page.locator("#units-note").count()) === 0 && (await page.locator("#visitor-line").count()) === 0);
    await page.context().close();
}

// ---- the candles of 5 and 15 seconds (Amendment 13, F1), and a build without them ----
{
    const page = await open("user=alice");
    await page.waitForFunction(() => document.querySelector("#price-chart")?.chart?.shown?.state === "ready");
    check("the interval switch offers six", (await page.locator("[id^=interval-]").count()) === 6);
    await page.evaluate(() => window.mock.service.take("carol", 1, 0, 60_000n, null, false));
    await page.click("#interval-5");
    await page.waitForFunction(() => document.querySelector("#price-chart").chart.shown.state === "ready" && document.querySelector("#price-chart").chart.shown.held >= 1 && document.querySelector("#price-chart").chart.shown.last % 5 === 0 && document.querySelector("#interval-5").getAttribute("aria-pressed") === "true");
    check("the 5 second candles are read and shown", true);
    check("the ticket offers 25, 50, 75 and 100% of the balance", (await page.locator("#ticket-parts [data-part]").count()) === 4);
    await page.click("#side-sell");
    await page.click('#ticket-parts [data-part="50"]');
    const half = await page.evaluate(() => [document.querySelector("#ticket-amount").value, `${window.store().usable(1).total / 2n}`]);
    check("50% of a sell is half of the one balance, exactly", half[0].replace(".", "").replace(/^0+/, "") === half[1].replace(/0+$/, "") || Number(half[0]) * 1e4 === Number(half[1]), JSON.stringify(half));
    await page.context().close();
    const old = await open("user=alice&four-intervals");
    await old.waitForFunction(() => document.querySelector("#price-chart")?.chart?.shown?.state === "ready");
    await old.click("#interval-15");
    await old.waitForFunction(() => document.querySelectorAll("[id^=interval-]").length === 4);
    await old.waitForFunction(() => document.querySelector("#price-chart").chart.shown.state === "ready" && document.querySelector("#interval-60").getAttribute("aria-pressed") === "true");
    check("a build that answers `bad interval` for them: the two are taken away, and the minute candles stay", (await old.locator(".trade-problem").count()) === 0 && !(await old.locator("#price-note").count()));
    await old.context().close();
}

// ---- a visitor ------------------------------------------------------------
{
    const page = await open("");
    check("a visitor sees the pool, the book and the trades", (await page.locator("#bids .trade-row").count()) > 3 && (await page.locator("#asks .trade-row").count()) > 3 && (await page.locator("#trades .trade-row").count()) > 0);
    check("a visitor sees no ticket and no balances", (await page.locator("#ticket").count()) === 0 && (await page.locator("#yours").count()) === 0 && (await page.locator("#sign-in").count()) === 1);
    const requests = await page.evaluate(() => ({ ...window.mock.service.requests }));
    check("nothing personal is asked for a visitor", requests.personal === 0, JSON.stringify(requests));
    await page.screenshot({ path: `${shots}/mock-visitor-light.png`, fullPage: true });

    // ---- the price chart: candles with volume ----
    const price = () => page.evaluate(() => document.querySelector("#price-chart").chart.shown);
    await page.waitForFunction(() => document.querySelector("#price-chart")?.chart?.shown?.state === "ready" && !document.querySelector("#price-note"));
    await frame(page);
    const p0 = await price();
    check("the price chart shows the newest candles of one page, with gaps where nothing traded", p0.held === 100 && p0.shown + p0.gaps === 60 && p0.gaps >= 1 && p0.high > p0.low, JSON.stringify(p0));
    const asked0 = await page.evaluate(() => window.mock.service.requests.public);
    const cdrawn0 = await page.evaluate(() => window.chartFrames.drawn);
    await page.evaluate(() => window.mock.service.take("carol", 1, 0, 400_000n, null, false));
    await frame(page);
    const p1 = await price();
    const sameCandle = p1.last === p0.last;
    check("a trade is folded into the newest candle by its event (or starts a new one)", sameCandle ? p1.trades === p0.trades + 1 && p1.volume === p0.volume + 400_000 : p1.trades === 1 && p1.last > p0.last, `${JSON.stringify([p0.last, p0.trades, p0.close])} -> ${JSON.stringify([p1.last, p1.trades, p1.close])}`);
    check("with one drawing and no request", (await page.evaluate(() => window.chartFrames.drawn)) === cdrawn0 + 1 && (await page.evaluate(() => window.mock.service.requests.public)) === asked0);
    {
        const box = await page.locator("#price-chart").boundingBox();
        await page.mouse.move(box.x + box.width - 14 - (box.width - 64) / 60 / 2, box.y + box.height / 2);
        await frame(page);
        const p = await price();
        check("under the pointer: the candle's open, high, low, close, volume and trades", /· O [\d.,]+ H [\d.,]+ L [\d.,]+ C [\d.,]+ · Vol [\d.,]+ PSI · \d+ trades?$/.test(p.readout), p.readout);
        await page.mouse.move(2, 2);
    }
    await page.screenshot({ path: `${shots}/mock-price-light.png` });
    // Older candles: a page at a time, as the chart is moved back.
    await page.click("#older-candles");
    await page.click("#older-candles");
    await page.waitForFunction(() => document.querySelector("#price-chart").chart.shown.held > 100);
    const p2 = await price();
    const asked1 = await page.evaluate(() => window.mock.service.requests.public);
    check("moving back reads one page of older candles", p2.held === 200 && asked1 === asked0 + 1 && p2.last < p1.last, `${p2.held} held, ${asked1 - asked0} request`);
    await page.click("#latest-candles");
    // The interval switch: one read of the other series.
    await page.click("#interval-3600");
    await page.waitForFunction(() => document.querySelector("#price-chart").chart.shown.state === "ready" && document.querySelector("#price-chart").chart.shown.held < 100 && document.querySelector("#price-chart").chart.shown.first % 3600 === 0);
    const p3 = await price();
    check("the interval switch shows the hour candles", p3.held < 30 && p3.held >= 4 && p3.last % 3600 === 0 && (await page.evaluate(() => window.mock.service.requests.public)) === asked1 + 1, JSON.stringify(p3));
    await page.click("#interval-60");
    await page.waitForFunction(() => document.querySelector("#price-chart").chart.shown.held === 100);

    // ---- the depth chart and the trades beside it ----
    await page.click("#chart-depth");
    await page.waitForFunction(() => document.querySelector("#depth-chart").chart.shown);
    const shown = () => page.evaluate(() => document.querySelector("#depth-chart").chart.shown);
    const colours = () =>
        page.evaluate(() => {
            const c = document.querySelector("#depth-chart");
            const data = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
            let [green, red, blue] = [0, 0, 0];
            for (let i = 0; i < data.length; i += 4) {
                if (data[i + 3] < 200) continue;
                const [r, g, b] = [data[i], data[i + 1], data[i + 2]];
                if (g > r + 40 && g > b) green += 1;
                else if (r > g + 60 && r > b + 40) red += 1;
                else if (b > r + 60 && b > g + 30) blue += 1;
            }
            return { green, red, blue };
        });
    await frame(page);
    const d0 = await shown();
    check("the depth chart draws both sides of the book", d0 && d0.bids > 3 && d0.asks > 3 && d0.bestBid < d0.price && d0.price < d0.bestAsk, JSON.stringify(d0));
    const seen = await colours();
    check("on the canvas: buyers green, sellers red, the pool's band in its own colour", seen.green > 100 && seen.red > 100 && seen.blue > 100, JSON.stringify(seen));
    const rows0 = await page.locator("#trades .trade-row:visible").allInnerTexts();
    check("the trades list has side, price, size and time", rows0.length > 0 && rows0.every((r) => r.split("\n").length === 4) && /^(Bought|Sold)/.test(rows0[0]), rows0[0]?.replace(/\n/g, " | "));
    // Somebody trades: the pool moves, a trade is listed with its time, the chart is drawn again ONCE.
    const drawn0 = await page.evaluate(() => window.chartFrames.drawn);
    await page.evaluate(() => window.mock.service.take("carol", 1, 0, 150_000n, null, false));
    await frame(page);
    const d1 = await shown();
    const rows1 = await page.locator("#trades .trade-row:visible").allInnerTexts();
    const drawn1 = await page.evaluate(() => window.chartFrames.drawn);
    check("a trade moves the chart's pool price by its event", d1.price > d0.price, `${d0.price} -> ${d1.price}`);
    check("and is first in the list, with the time it arrived", rows1.length === rows0.length + 1 && /^Bought\n.*\n15\n\d\d:\d\d:\d\d$/.test(rows1[0]), rows1[0]?.replace(/\n/g, " | "));
    check("one drawing for the block", drawn1 === drawn0 + 1, `${drawn0} -> ${drawn1}`);
    // A new level: the chart has one more, by levelChanged alone. Ten blocks in one frame: still one drawing.
    await page.evaluate(() => {
        const s = window.mock.service;
        for (let i = 0; i < 10; i++) s.place("bob", 1, 1, 830 + i, -3, 500_000n);
    });
    await frame(page);
    const d2 = await shown();
    const drawn2 = await page.evaluate(() => window.chartFrames.drawn);
    check("ten new levels in one frame are on the chart after one drawing", d2.asks === d1.asks + 10 && drawn2 === drawn1 + 1, `${d1.asks} -> ${d2.asks} levels, drawings ${drawn1} -> ${drawn2}`);
    // The pointer: the price under it and what would trade to it.
    const box = await page.locator("#depth-chart").boundingBox();
    await page.mouse.move(box.x + box.width * 0.8, box.y + box.height / 2);
    await frame(page);
    const d3 = await shown();
    check("under the pointer: the price, and orders and pool apart", /^Up to [\d.,]+ USD: [\d.,]+ PSI offered \(orders [\d.,]+ · pool [\d.,]+\)$/.test(d3.readout), d3.readout);
    await page.mouse.move(2, 2);
    // A wider window.
    await page.selectOption("#depth-range", "5");
    await frame(page);
    const d4 = await shown();
    check("the range control widens the window", d4.high - d4.low > (d3.high - d3.low) * 2, `${d3.low}..${d3.high} -> ${d4.low}..${d4.high}`);
    await page.screenshot({ path: `${shots}/mock-depth-light.png` });
    // Off screen nothing is drawn; back on screen it is drawn once, with what came meanwhile.
    await page.evaluate(() => (document.querySelector(".trade-top").style.display = "none"));
    await frame(page);
    const drawn3 = await page.evaluate(() => window.chartFrames.drawn);
    await page.evaluate(() => {
        for (let i = 0; i < 5; i++) window.mock.service.take("carol", 1, i % 2, 30_000n, null, false);
    });
    await frame(page);
    const drawn4 = await page.evaluate(() => window.chartFrames.drawn);
    await page.evaluate(() => (document.querySelector(".trade-top").style.display = ""));
    await frame(page);
    await frame(page);
    const drawn5 = await page.evaluate(() => window.chartFrames.drawn);
    check("a chart that is not on screen is not drawn; it is drawn once when it is back", drawn4 === drawn3 && drawn5 === drawn4 + 1, `${drawn3} ${drawn4} ${drawn5}`);
    await page.close();
}

// ---- a trade at an interval's boundary: the device's clock is not the block's ----
{
    const page = await open("history=5");
    await page.waitForFunction(() => document.querySelector("#price-chart")?.chart?.shown?.state === "ready");
    // This device's clock is two seconds ahead of the block's, and a boundary of the minute is a second away.
    await page.evaluate(() => {
        const t0 = performance.now();
        const from = Math.floor(Date.now() / 60000) * 60000 + 60000 - 1000;
        const device = () => from + (performance.now() - t0);
        window.store().clock = device;
        window.mock.service.clock = () => Math.floor((device() - 2000) / 1000);
    });
    // (The interval is chosen again so that the page's one timer is set by this clock.)
    await page.click("#interval-300");
    await page.click("#interval-60");
    await page.waitForFunction(() => document.querySelector("#price-chart").chart.shown?.state === "ready" && !document.querySelector("#price-note"));
    await page.waitForTimeout(1500);
    const asked = await page.evaluate(() => window.mock.service.requests.public);
    await page.evaluate(() => window.mock.service.take("carol", 1, 0, 123_000n, null, false));
    await frame(page);
    const folded = await page.evaluate(() => document.querySelector("#price-chart").chart.shown);
    const service = await page.evaluate(() => window.mock.service.candles(1, 60, 1).edges[0].node.start);
    check("a trade whose block is before the boundary and whose event arrives after it is first folded into the new candle", folded.last === service + 60, `page ${folded.last}, service ${service}`);
    await page.waitForFunction((start) => document.querySelector("#price-chart").chart.shown.last === start, service, { timeout: 8000 }).catch(() => {});
    const mended = await page.evaluate(() => document.querySelector("#price-chart").chart.shown);
    const after = await page.evaluate(() => window.mock.service.requests.public);
    check("and is put right by ONE request shortly after the boundary", mended.last === service && after === asked + 2, `page ${mended.last}, service ${service}, requests ${after - asked - 1}`);
    await page.waitForTimeout(500);
    await page.close();
}

// ---- a market with no trade yet: the first trade's event starts the chart ----
{
    const page = await open("history=0");
    await page.evaluate(() => (window.mock.service.log = []));
    await page.click("#interval-300");
    await page.waitForFunction(() => /No trades yet/.test(document.querySelector("#price-note")?.textContent ?? ""));
    await page.evaluate(() => window.mock.service.take("carol", 1, 0, 50_000n, null, false));
    await frame(page);
    await frame(page);
    const shown = await page.evaluate(() => document.querySelector("#price-chart").chart.shown);
    check("with no trade yet the chart says so; the first trade's event draws the first candle and takes the words away", shown.held === 1 && shown.trades === 1 && (await page.locator("#price-note").count()) === 0, JSON.stringify(shown));
    await page.screenshot({ path: `${shots}/mock-one-candle.png` });
    await page.close();
}

// ---- a service with no candles query (a build from before Amendment 11) --------
{
    const page = await open("no-candles");
    await page.waitForFunction(() => document.querySelector("#chart-depth")?.getAttribute("aria-selected") === "true");
    await frame(page);
    check("with no price history from the service the depth chart is shown first", await page.locator("#depth-chart").isVisible());
    await page.click("#chart-price");
    check("and the price chart says so plainly, with no error", (await text(page, "#price-note")) === "No price history from this service yet." && (await page.locator(".trade-problem").count()) === 0);
    await page.screenshot({ path: `${shots}/mock-no-candles.png` });
    await page.close();
}

// ---- a book deeper than what is held: the chart marks the edge -------------
{
    const page = await open("levels=70");
    await page.click("#chart-depth");
    await page.selectOption("#depth-range", "0");
    await page.waitForFunction(() => document.querySelector("#depth-chart").chart.shown?.edges > 0).catch(() => {});
    const d = await page.evaluate(() => document.querySelector("#depth-chart").chart.shown);
    check("with more levels on the node than are held, the chart draws the held ones and marks where they end", d.bids === 50 && d.asks === 50 && d.edges === 2, JSON.stringify(d));
    await page.screenshot({ path: `${shots}/mock-depth-edge.png` });
    await page.close();
}

// ---- in the dock: no header, no sign-in of its own ---------------------------
{
    const visitor = await open("dock");
    check("in the dock a visitor's page has no header and no sign-in control; it says where to sign in", (await visitor.locator("#own-header").count()) === 0 && (await visitor.locator("#sign-in").count()) === 0 && /top right/.test(await text(visitor, "#sign-in-where")));
    check("its first line is which market is shown", /PSI \/ USD/.test(await text(visitor, "#first-line")) && (await visitor.locator("h1").count()) === 0);
    await visitor.close();
    const page = await open("dock&user=alice", { width: 390, height: 844 });
    await page.waitForSelector("#ticket");
    check("in the dock, signed in: the ticket and the charts, no header, no account shown by the page", (await page.locator("#own-header").count()) === 0 && (await page.locator("#mock-user").count()) === 0 && (await page.locator("#depth-chart").count()) === 1);
    await page.screenshot({ path: `${shots}/mock-dock-phone.png`, fullPage: true });
    await page.close();
    const own = await open("user=alice");
    check("at its own address the header stays, with the account as @name", (await own.locator("#own-header").count()) === 1 && (await text(own, "#mock-user [data-account=alice]")) === "@alice");
    await own.close();
}

// ---- signed in: every ticket ----------------------------------------------
// Twice: against a build that collects by itself (Amendment 15: the plugin sends nothing extra), and against a
// build from before it (the plugin's claims go in front, out of sight). The person sees and does the same.
for (const build of ["", "&no-collect"]) {
    console.log(build ? "-- a build from before Amendment 15 --" : "-- a build with Amendment 15 --");
    const page = await open(`user=alice${build}`);
    await page.waitForSelector("#orders .trade-row");
    const requests = await page.evaluate(() => ({ ...window.mock.service.requests }));
    const orderText = (id) => page.locator(`#orders .trade-row[data-order="${id}"]:visible`).innerText();
    const here = (token) => page.locator(`#funds .trade-row[data-token="${token}"] [data-here]`).innerText();

    // take
    await page.fill("#ticket-amount", "5");
    check("the ticket says what a press will do", /Buys 5 PSI now, for about/.test(await text(page, "#ticket-line")), await text(page, "#ticket-line"));
    await page.click("#ticket-send");
    await page.waitForSelector(".trade-ok");
    check("take: bought", /^Bought\./.test(await text(page, ".trade-ok")));

    // place, by pressing a level of the book
    await page.locator("#asks .trade-row").nth(3).click();
    await page.click("#side-sell");
    await page.fill("#ticket-amount", "40");
    await page.click("#ticket-send");
    await page.waitForFunction(() => document.querySelector(".trade-ok")?.textContent === "Your order is in the book.");
    await frame(page);
    const newest = Number(await page.locator("#orders .trade-row:visible").first().getAttribute("data-order"));
    check("place: the order is in the list, nothing filled, all of it left, open", /Filled 0 USD, 40 PSI left/.test(await orderText(newest)) && /\nOpen\n/.test(await orderText(newest)), (await orderText(newest)).replace(/\n/g, " | "));

    // A refusal, in words.
    await page.click("#side-buy");
    await page.fill("#ticket-price", "500");
    await page.fill("#ticket-amount", "100");
    await page.click("#ticket-send");
    await page.waitForSelector("#ticket .trade-problem");
    check("a refusal is said in words", /would trade right away/.test(await text(page, "#ticket .trade-problem")));

    // SOMEBODY ELSE trades with the level: the order changes by the public event alone.
    const before = { ...(await page.evaluate(() => ({ ...window.mock.service.requests }))) };
    const first = await page.evaluate(() => {
        const o = [...window.mock.service.orders.values()].filter((o) => o.owner === "alice" && o.side === 1).sort((a, b) => a.m - b.m)[0];
        return o.id;
    });
    const was = await orderText(first);
    await page.evaluate(() => window.mock.service.take("carol", 1, 0, 1_000_000_000n, { m: 802, x: -3 }, false));
    await frame(page);
    const now = await orderText(first);
    const after = await page.evaluate(() => ({ ...window.mock.service.requests }));
    check("another account's trade changes the order's filled and left with no reload", was !== now && !/Filled 0 USD/.test(now) && /\n(Partly filled|Filled|Ended)\n/.test(now), `${was.replace(/\n/g, " | ")}  ->  ${now.replace(/\n/g, " | ")}`);
    check("and no query was made for it", before.public === after.public && before.personal === after.personal, JSON.stringify(after));

    // NOTHING ASKS THE PERSON TO COLLECT: no claim control, no "to claim", no word about it.
    const yours = await text(page, "#yours");
    check("there is no claim control and no word about claiming or collecting", (await page.locator('[data-what="claim"]').count()) === 0 && !/claim|collect|dust/i.test(yours), yours.replace(/\n/g, " | ").slice(0, 200));
    // THE ONE BALANCE: what the orders earned is shown as usable at once.
    await page.click("#side-buy");
    await page.click("#mode-price");
    const one = await page.evaluate(() => {
        const u = window.store().usable(2);
        return { stored: `${u.stored}`, fromOrders: `${u.fromOrders}`, total: `${u.total}` };
    });
    const availableText = await text(page, "#ticket-available");
    const typed = (atoms) => `${atoms.slice(0, -4) || "0"}.${atoms.slice(-4).padStart(4, "0")}`;
    check("the balance line shows the proceeds as usable before anything was collected", BigInt(one.fromOrders) > 0n && availableText.replace(/,/g, "").includes(String(Number(typed(one.total)))), `${availableText} (stored ${one.stored}, from orders ${one.fromOrders})`);
    // A SECOND ORDER THAT NEEDS THE PROCEEDS, with no claim pressed: all of the one balance, at a price far under the market.
    await page.fill("#ticket-price", "50");
    await page.fill("#ticket-amount", typed(one.total));
    await page.click("#ticket-send");
    await page.waitForFunction(() => document.querySelector("#ticket .trade-ok")?.textContent === "Your order is in the book." || document.querySelector("#ticket .trade-problem"));
    await frame(page);
    const sent = await page.evaluate(() => ({ ok: document.querySelector("#ticket .trade-ok")?.textContent ?? document.querySelector("#ticket .trade-problem")?.textContent, claims: window.mock.sent.claims.length, rereads: window.mock.sent.rereads, lastTransaction: window.mock.service.transactions.at(-1), collected: window.mock.service.collected.at(-1), left: `${window.store().usable(2).total}`, stored: `${window.mock.service.balance("alice", 2)}` }));
    check("the second order went through in ONE transaction, spending the proceeds", sent.ok === "Your order is in the book." && sent.left === "0" && sent.stored === "0" && sent.lastTransaction === sent.claims + 1, JSON.stringify(sent));
    check(build ? "(a build from before: the plugin put the claims in front, at most 16; the stale-view retry was not needed)" : "(a build that collects: the plugin sent nothing in front; the service collected)", build ? sent.claims >= 1 && sent.claims <= 16 && sent.rereads === 0 : sent.claims === 0 && sent.collected >= 1, JSON.stringify(sent));
    const second = Number(await page.locator("#orders .trade-row:visible").first().getAttribute("data-order"));

    // cancel one
    const count = await page.locator("#orders .trade-row:visible").count();
    await page.locator(`#orders .trade-row[data-order="${second}"]:visible button[data-what="cancel"]`).click();
    await page.waitForFunction(() => /cancelled/.test(document.querySelector("#yours .trade-ok")?.textContent ?? ""));
    await frame(page);
    check("cancel: the order is gone, and what it held is in the balance", (await page.locator(`#orders .trade-row[data-order="${second}"]:visible`).count()) === 0 && (await page.locator("#orders .trade-row:visible").count()) === count - 1 && (await page.evaluate(() => `${window.store().usable(2).total}`)) === one.total);
    await page.screenshot({ path: `${shots}/mock-orders-light.png`, fullPage: true });

    // deposit, withdraw
    await page.click("#tab-funds");
    const psi = await here(1);
    await page.fill("#funds-amount", "12.5");
    await page.click("#funds-withdraw");
    await page.waitForFunction(() => /Withdrawn/.test(document.querySelector("#funds .trade-ok")?.textContent ?? ""));
    await frame(page);
    const less = await here(1);
    await page.fill("#funds-amount", "2.5");
    await page.click("#funds-deposit");
    await page.waitForFunction(() => /Deposited/.test(document.querySelector("#funds .trade-ok")?.textContent ?? ""));
    await frame(page);
    const num = (t) => Number(t.replace(/,/g, ""));
    check("withdraw and deposit change the balance by their events", Math.abs(num(psi) - num(less) - 12.5) < 1e-9 && Math.abs(num(await here(1)) - num(less) - 2.5) < 1e-9, `${psi} -> ${less} -> ${await here(1)}`);
    await page.click("#grant-wallet");
    await page.waitForFunction(() => !document.querySelector("#grant-wallet"));
    await page.screenshot({ path: `${shots}/mock-funds-light.png`, fullPage: true });

    // join, leave
    await page.click("#tab-pool");
    await page.fill("#pool-add", "100");
    await page.click("#pool-join");
    await page.waitForFunction(() => /Your part of the pool/.test(document.querySelector("#pool-mine")?.textContent ?? ""));
    check("join: the user has a part of the pool", /Your part of the pool: \d/.test(await text(page, "#pool-mine")), await text(page, "#pool-mine"));
    await page.fill("#pool-out", "100");
    await page.click("#pool-leave");
    await page.waitForFunction(() => /earn the 0.1% fee/.test(document.querySelector("#pool-mine")?.textContent ?? ""));
    check("leave: the part is taken out", true);

    // history
    await page.click("#tab-history");
    await page.waitForSelector("#activity .trade-row");
    const lines = await page.locator("#activity .trade-row").allInnerTexts();
    check("the history has the account's own lines, newest first", lines[0].startsWith("Leave pool") && lines.some((l) => l.startsWith("Trade")), lines.slice(0, 4).join(" / ").replace(/\n/g, " "));

    // CANCEL ALL ORDERS, with a plain question first.
    await page.click("#tab-orders");
    const open0 = await page.locator("#orders .trade-row:visible").count();
    await page.click("#cancel-all");
    check("Cancel all orders asks first, in plain words", /Cancel (all \d+ orders|your order) in this market\?/.test(await text(page, "#cancel-all-ask")), await text(page, "#cancel-all-ask"));
    await page.click("#cancel-all-no");
    check("No leaves them", (await page.locator("#orders .trade-row:visible").count()) === open0 && open0 > 0);
    await page.click("#cancel-all");
    await page.click("#cancel-all-yes");
    await page.waitForFunction(() => /All your orders/.test(document.querySelector("#yours .trade-ok")?.textContent ?? ""));
    await frame(page);
    check("Yes cancels every order of the market", (await page.evaluate(() => [...window.mock.service.orders.values()].filter((o) => o.owner === "alice").length)) === 0 && (await page.locator("#orders .trade-row:visible").count()) === 0 && (await page.locator("#cancel-all").count()) === 0);

    // WITHDRAW EVERYTHING: "Max" fills the one balance; nothing is left behind.
    await page.click("#tab-funds");
    for (const token of [1, 2]) {
        await page.selectOption("#funds-token", String(token));
        await page.click("#funds-max");
        await page.click("#funds-withdraw");
        await page.waitForFunction((t) => window.mock.service.balance("alice", t) === 0n, token);
        await frame(page);
    }
    check("Max and Withdraw leave nothing behind, of either token", (await here(1)) === "0" && (await here(2)) === "0" && (await page.evaluate(() => `${window.store().usable(1).total}/${window.store().usable(2).total}`)) === "0/0", `${await here(1)} / ${await here(2)}`);

    const end = await page.evaluate(() => ({ ...window.mock.service.requests }));
    console.log(`requests of the whole walk: at load ${JSON.stringify(requests)}, at the end ${JSON.stringify(end)}`);
    await page.close();
}

// ---- the wallet asks first (a deposit's needs-user) -------------------------
{
    const page = await open("user=alice&wallet-asks");
    await page.click("#tab-funds");
    await page.fill("#funds-amount", "1");
    await page.click("#funds-deposit");
    await page.waitForSelector("#funds .trade-problem, #funds .trade-need");
    check("a deposit the wallet must ask about says so", /wallet/i.test(await text(page, "#funds .trade-problem, #funds .trade-need")));
    await page.close();
}

// ---- screenshots ------------------------------------------------------------
for (const [name, query, viewport] of [
    ["mock-light", "user=alice&theme=light", { width: 1200, height: 900 }],
    ["mock-dark", "user=alice&theme=dark", { width: 1200, height: 900 }],
    ["mock-phone", "user=alice&theme=light", { width: 390, height: 844 }],
    ["mock-phone-dark", "user=alice&theme=dark", { width: 390, height: 844 }],
    ["mock-visitor-phone", "theme=light", { width: 390, height: 844 }],
]) {
    const page = await open(query, viewport);
    await frame(page);
    const wide = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth + 1);
    check(`${name}: nothing is wider than the screen`, !wide);
    await page.screenshot({ path: `${shots}/${name}.png`, fullPage: true });
    await page.close();
}

// ---- the measurements ---------------------------------------------------------
if (perf) {
    const page = await open("user=alice");
    await page.waitForSelector("#orders .trade-row");
    const nodes = await page.evaluate(() => ({ all: document.querySelectorAll("*").length, rows: document.querySelectorAll(".trade-list .trade-row").length }));
    await page.waitForFunction(() => document.querySelector("#price-chart")?.chart?.shown?.state === "ready");
    const priceRows = await page.evaluate(() => window.perfCharts());
    await page.click("#chart-depth");
    await page.waitForFunction(() => document.querySelector("#depth-chart").chart.shown);
    const charts = [...(await page.evaluate(() => window.perfCharts())), ...priceRows];
    await page.click("#chart-price");
    console.table(charts);
    fs.writeFileSync(`${shots}/perf-charts.json`, JSON.stringify({ chromium: browser.version(), charts }, null, 2));
    const table = await page.evaluate(() => window.perf());
    const after = await page.evaluate(() => ({ all: document.querySelectorAll("*").length, rows: document.querySelectorAll(".trade-list .trade-row").length, marks: performance.getEntriesByName("trade:apply").length }));
    console.log(`DOM elements in the page: ${nodes.all} with a small book, ${after.all} with 100,000 rows held (list rows: ${nodes.rows} and ${after.rows}); Performance API measures taken: ${after.marks}`);
    console.table(table);
    fs.writeFileSync(`${shots}/perf.json`, JSON.stringify({ chromium: browser.version(), nodes, after, table }, null, 2));
    await page.screenshot({ path: `${shots}/mock-100000.png`, fullPage: true });
    await page.close();
}

await browser.close();
server.close();
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);
