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
// The market shown: the picker's chosen line where there are several markets, else the name itself.
const marketShown = (page) => page.evaluate(() => ((el) => (el.tagName === "SELECT" ? el.selectedOptions[0].textContent : el.innerText))(document.querySelector(".trade-market")));
const fill = async (page, selector, value) => {
    await page.fill(selector, value);
    await page.evaluate(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))));
};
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
        market: ((el) => (el.tagName === "SELECT" ? el.selectedOptions[0].textContent : el.innerText))(document.querySelector(".trade-market")),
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
    check("signed in, the tokens have their names", (await marketShown(page)) === "PSI / USD" && (await page.locator("#units-note").count()) === 0 && (await page.locator("#visitor-line").count()) === 0);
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
    // (Amendment 16, R7: a sell pays its 0.1% fee in the base token ON TOP of what it sells. 50% is the most base
    // whose amount and fee together are within half of the balance; 100% the same of all of it.)
    const fee = (d) => (d * 1000n + 999999n) / 1000000n;
    for (const part of [50, 100]) {
        await page.click(`#ticket-parts [data-part="${part}"]`);
        const got = await page.evaluate((part) => [document.querySelector("#ticket-amount").value, `${(window.store().usable(1).total * BigInt(part)) / 100n}`], part);
        const d = BigInt(Math.round(Number(got[0]) * 1e4));
        const within = BigInt(got[1]);
        check(`${part}% of a sell "Now" leaves room for the fee: the amount and its fee are within the part, and one atom more is not`, d + fee(d) <= within && d + 1n + fee(d + 1n) > within, `${got[0]} PSI of ${got[1]} atoms`);
    }
    await page.click("#mode-price");
    await page.click('#ticket-parts [data-part="100"]');
    const whole = await page.evaluate(() => [document.querySelector("#ticket-amount").value, `${window.store().usable(1).total}`]);
    check("100% of a sell order that waits is the whole balance (an order that waits pays no fee)", BigInt(Math.round(Number(whole[0]) * 1e4)) === BigInt(whole[1]), JSON.stringify(whole));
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
    await page.fill("#depth-range", "5");
    await frame(page);
    const d4 = await shown();
    check("a typed range widens the window", d4.high - d4.low > (d3.high - d3.low) * 2, `${d3.low}..${d3.high} -> ${d4.low}..${d4.high}`);
    // Any figure from 0.05 to 25 may be typed; one that is not a range leaves the chart and says so.
    await page.fill("#depth-range", "3.3");
    await frame(page);
    const d5 = await shown();
    check("any figure may be typed (±3.3%)", Math.abs((d5.high - d5.low) / (d5.high + d5.low) - 0.033) < 0.001, `${d5.low}..${d5.high}`);
    await page.fill("#depth-range", "99");
    await frame(page);
    check("a figure outside 0.05 to 25 leaves the chart as it is and says so", (await shown()).high === d5.high && /0\.05 to 25/.test(await text(page, "#depth-problem")));
    await page.fill("#depth-range", "5");
    // The wheel over the chart: wider and closer by the presets.
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.wheel(0, 120);
    await frame(page);
    const d6 = await shown();
    await page.mouse.wheel(0, -120);
    await frame(page);
    const d7 = await shown();
    check("the wheel over the depth chart widens and narrows the window", d6.high - d6.low > (d4.high - d4.low) * 1.5 && Math.abs(d7.high - d4.high) < 1e-9, `${d4.high - d4.low} -> ${d6.high - d6.low} -> ${d7.high - d7.low}`);
    await page.mouse.move(2, 2);
    await page.screenshot({ path: `${shots}/mock-depth-light.png` });
    // Off screen nothing is drawn; back on screen it is drawn once, with what came meanwhile.
    await page.evaluate(() => (document.querySelector(".trade-area-chart").style.display = "none"));
    await frame(page);
    const drawn3 = await page.evaluate(() => window.chartFrames.drawn);
    await page.evaluate(() => {
        for (let i = 0; i < 5; i++) window.mock.service.take("carol", 1, i % 2, 30_000n, null, false);
    });
    await frame(page);
    const drawn4 = await page.evaluate(() => window.chartFrames.drawn);
    await page.evaluate(() => (document.querySelector(".trade-area-chart").style.display = ""));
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
    await page.click("#depth-all");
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
    check("its first line is the page's sections and which market is shown", /PSI \/ USD/.test(await marketShown(visitor)) && (await visitor.locator("#first-line #sections").count()) === 1 && (await visitor.locator("h1").count()) === 0);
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
    check("the ticket says what a press will do", /^Buys 5 PSI now for about [\d.,]+ USD, the 0\.1% fee included\.$/.test(await text(page, "#ticket-line")), await text(page, "#ticket-line"));
    const est = await page.evaluate(() => ({ ...document.querySelector("#estimate").dataset, rows: [...document.querySelectorAll("#estimate [data-row]")].map((r) => r.dataset.row) }));
    check("the estimate box: pay, get, average price, fee, pool and orders", ["pay", "get", "average", "fee", "from"].every((r) => est.rows.includes(r)) && BigInt(est.gets) === 50000n && BigInt(est.left) === 0n, JSON.stringify(est));
    const usdBefore = await page.evaluate(() => window.mock.service.balance("alice", 2));
    await page.click("#ticket-send");
    await page.waitForFunction(() => /^Bought [\d.,]+ PSI for/.test(document.querySelector("#ticket .trade-ok")?.textContent ?? ""));
    const bought = await text(page, "#ticket .trade-ok");
    const paid = await page.evaluate((before) => `${BigInt(before) - window.mock.service.balance("alice", 2)}`, `${usdBefore}`);
    check("take: the ticket says what the take did, in the service's own figures", /^Bought 5 PSI for [\d.,]+ USD \(fee [\d.,]+ USD included\)\.$/.test(bought), bought);
    check("and the estimate was what the service then charged, to the atom (nobody traded in between)", paid === est.pays, `estimated ${est.pays}, charged ${paid}`);

    // place, by pressing a level of the book
    await page.locator("#asks .trade-row").nth(3).click();
    await frame(page);
    check("a press on a price of the book puts it in the ticket, as an order at that price", (await page.inputValue("#ticket-price")) !== "" && (await page.getAttribute("#mode-price", "aria-selected")) === "true");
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

    // deposit, withdraw: the account dialog, from the ticket
    await page.click("#side-sell");
    await page.click("#open-funds");
    await page.waitForSelector("#account-dialog[open] #funds");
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
    await page.screenshot({ path: `${shots}/mock-funds-light.png` });
    await page.click("#dialog-positions");
    check("the dialog's Positions: the markets the account has orders or a share in", (await page.locator("#dialog-places tr[data-market]").count()) >= 1);
    await page.click("#dialog-close");
    check("the dialog closes", (await page.locator("#account-dialog[open]").count()) === 0);

    // join, leave: the pool dialog, from the market's strip
    await page.click("#strip-pool");
    await page.waitForSelector("#pool-dialog[open]");
    await page.fill("#pool-base", "100");
    await page.click("#pool-send");
    await page.waitForFunction(() => /^Your share:/.test(document.querySelector("#pool-mine")?.textContent ?? ""));
    check("add to the pool: the user has a share of the pool", /Your share: [\d.]+% of the pool, worth [\d.,]+ PSI and [\d.,]+ USD/.test(await text(page, "#pool-mine")), await text(page, "#pool-mine"));
    await page.click("#pool-tab-out");
    await page.click('#pool-parts [data-part="100"]');
    await page.click("#pool-send");
    await page.waitForFunction(() => /no share of this pool yet/.test(document.querySelector("#pool-mine")?.textContent ?? ""));
    check("take out: the share is taken out, and the page says where it is", /Taken out of the pool: .* It is in your trade balance; Withdraw moves it to your wallet\./.test(await text(page, "#pool-dialog .trade-ok")), await text(page, "#pool-dialog .trade-ok"));
    await page.click("#pool-close");

    // history
    await page.click("#tab-history");
    await page.waitForSelector("#activity .trade-row");
    const lines = await page.locator("#activity .trade-row").allInnerTexts();
    check("the market's history has the account's own lines, newest first", lines[0].startsWith("Leave pool") && lines.some((l) => /^(Bought|Sold|Traded)/.test(l)), lines.slice(0, 4).join(" / ").replace(/\n/g, " "));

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
    await page.click("#open-funds");
    await page.waitForSelector("#account-dialog[open] #funds");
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


// ---- THE BOOK AS ONE LADDER (group A) ------------------------------------------
{
    const page = await open("user=alice&levels=30");
    await page.waitForSelector("#asks .trade-row");
    const ladder = () =>
        page.evaluate(() => {
            const rows = (id) => [...document.querySelectorAll(`#${id} .trade-row`)].map((r) => ({ price: Number(r.children[1].textContent.replace(/,/g, "")), amount: Number(r.children[2].textContent.replace(/,/g, "")), total: Number(r.children[3].textContent.replace(/,/g, "")), bar: parseFloat(r.children[0].style.width) }));
            const top = (id) => document.querySelector(`#${id}`).getBoundingClientRect().top;
            return { asks: rows("asks"), bids: rows("bids"), mid: Number(document.querySelector("#book-mid-price").textContent.replace(/,/g, "")), spread: document.querySelector("#book-spread").textContent, order: [top("asks"), top("book-mid"), top("bids")] };
        });
    const l0 = await ladder();
    const falling = (rows) => rows.every((r, i) => i === 0 || r.price < rows[i - 1].price);
    check("one ladder: the sellers above, the market's line, the buyers below, ten of each", l0.asks.length === 10 && l0.bids.length === 10 && l0.order[0] < l0.order[1] && l0.order[1] < l0.order[2]);
    check("prices fall from the top to the bottom; the nearest seller and buyer are either side of the pool's price", falling(l0.asks) && falling(l0.bids) && l0.asks.at(-1).price > l0.mid && l0.mid > l0.bids[0].price, `${l0.asks.at(-1).price} > ${l0.mid} > ${l0.bids[0].price}`);
    const near = [l0.asks.at(-1), l0.bids[0]];
    check("the total runs from the market outwards, and the bar behind a row is as long as its total", near.every((r) => Math.abs(r.total - r.amount) < 1e-6) && l0.asks[0].total > l0.asks.at(-1).total && l0.asks[0].bar > l0.asks.at(-1).bar && l0.bids.at(-1).bar > l0.bids[0].bar && Math.max(l0.asks[0].bar, l0.bids.at(-1).bar) === 100, JSON.stringify([l0.asks[0], l0.bids.at(-1)]));
    check("the market's line says the spread of the orders", /^Spread [\d.,]+ \([\d.]+%\)$/.test(l0.spread), l0.spread);
    // A press on a price: the ticket, an order at that price.
    await page.locator("#bids .trade-row").nth(2).click();
    await frame(page);
    check("a press on a buyer's price fills the ticket with it", Number(await page.inputValue("#ticket-price")) === l0.bids[2].price && (await page.getAttribute("#mode-price", "aria-selected")) === "true", await page.inputValue("#ticket-price"));
    // Live: a better buyer comes, by its event; nothing is asked.
    const asked = await page.evaluate(() => ({ ...window.mock.service.requests }));
    await page.evaluate(() => window.mock.service.place("bob", 1, 0, 800, -3, 12_345_678n));
    await frame(page);
    const l1 = await ladder();
    check("a new best buyer is the first row under the line, by its event, with no request", l1.bids[0].price > l0.bids[0].price && l1.bids.length === 10 && JSON.stringify(await page.evaluate(() => ({ ...window.mock.service.requests }))) === JSON.stringify(asked), `${l0.bids[0].price} -> ${l1.bids[0].price}`);
    // More levels.
    await page.click("#ladder-more");
    await frame(page);
    check("More levels shows ten more of each side", (await ladder()).asks.length === 20 && (await ladder()).bids.length === 20);
    await page.screenshot({ path: `${shots}/mock-ladder.png` });

    // ---- the market's strip (group D) and the large price over the chart (group E) ----
    await page.waitForFunction(() => document.querySelector("#price-chart")?.chart?.shown?.state === "ready");
    await frame(page);
    const strip = () => page.evaluate(() => Object.fromEntries(["pool-price", "strip-last", "strip-change", "strip-range", "strip-volume", "strip-spread", "chart-figure"].map((id) => [id, document.querySelector(`#${id}`).textContent.trim()]).concat([["labels", [...document.querySelectorAll("#pool .trade-label")].map((l) => l.textContent).join("|")], ["heading", document.querySelector("#chart-heading").dataset.of]])));
    const s0 = await strip();
    check("the strip: the price, and for the interval shown the last trade, change, high and low, volume; the spread", /^[\d.,]+ USD$/.test(s0["pool-price"]) && /^[\d.,]+$/.test(s0["strip-last"]) && /^[+−][\d.]+%$/.test(s0["strip-change"]) && /^[\d.,]+ · [\d.,]+$/.test(s0["strip-range"]) && /^[\d.,]+ PSI$/.test(s0["strip-volume"]) && /Change · 1 m/.test(s0.labels) && /^[\d.,]+ \([\d.]+%\)$/.test(s0["strip-spread"]), JSON.stringify(s0));
    check("the large figure over the price chart is the last trade's price", s0.heading === "last" && s0["chart-figure"] === s0["strip-last"], s0["chart-figure"]);
    const before = await page.evaluate(() => window.mock.service.requests.public);
    await page.evaluate(() => window.mock.service.take("carol", 1, 0, 2_000_000n, null, false));
    await frame(page);
    const s1 = await strip();
    check("a trade moves the last price, the volume and the large figure by its event, with no request", s1["strip-last"] !== s0["strip-last"] && s1["strip-volume"] !== s0["strip-volume"] && s1["chart-figure"] === s1["strip-last"] && (await page.evaluate(() => window.mock.service.requests.public)) === before, `${s0["strip-last"]} -> ${s1["strip-last"]}`);
    await page.click("#interval-300");
    await page.waitForFunction(() => /Change · 5 m/.test(document.querySelector("#pool").textContent));
    check("the strip follows the interval chosen", true);
    await page.click("#chart-depth");
    await frame(page);
    check("over the depth chart the large figure is the pool's price", (await strip()).heading === "pool" && (await strip())["chart-figure"] === (await strip())["pool-price"].replace(" USD", ""));
    await page.click("#chart-price");
    // The wheel over the price chart: more and fewer candles on screen.
    await page.click("#interval-60");
    await page.waitForFunction(() => document.querySelector("#price-chart").chart.shown.state === "ready" && document.querySelector("#price-chart").chart.shown.held >= 60);
    const box = await page.locator("#price-chart").boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    const count = () => page.evaluate(() => document.querySelector("#price-chart").chart.count);
    const c0 = await count();
    await page.mouse.wheel(0, 120);
    await frame(page);
    const c1 = await count();
    await page.mouse.wheel(0, -120);
    await page.mouse.wheel(0, -120);
    await frame(page);
    const c2 = await count();
    check("the wheel over the price chart shows more candles, then fewer", c0 === 60 && c1 === 100 && c2 === 30, `${c0} ${c1} ${c2}`);
    await page.mouse.move(2, 2);

    // ---- the last line of the page (group G) ----
    const foot = () => page.evaluate(() => ({ state: document.querySelector("#footer-state").textContent.trim(), block: Number(document.querySelector("#footer-block").dataset.block), words: document.querySelector("#footer-block").textContent, build: document.querySelector("#footer-build").textContent.trim() }));
    const f0 = await foot();
    await page.evaluate(() => window.mock.service.take("carol", 1, 1, 10_000n, null, false));
    await frame(page);
    const f1 = await foot();
    check("the last line: live, the block (with its time) and what the page talks to", f0.state === "Live" && f1.block === f0.block + 1 && /^Block [\d,]+ · \d\d:\d\d:\d\d$/.test(f1.words) && f1.build === "Exchange service: trade · rules through Amendment 16", JSON.stringify(f1));
    await page.context().close();
    for (const [query, words] of [["user=alice&no-collect", "rules from before Amendment 15"], ["user=alice&no-16", "rules through Amendment 15"]]) {
        const old = await open(query);
        await old.waitForSelector("#orders .trade-row");
        check(`(${query}) the last line says which rules the build has`, (await text(old, "#footer-build")).endsWith(words), await text(old, "#footer-build"));
        await old.context().close();
    }
    const visitor = await open("");
    check("a visitor's last line: as of when it was read, the block, the service", (await text(visitor, "#footer-state")).trim() === "As of when it was read" && (await text(visitor, "#footer-build")) === "Exchange service: trade" && (await visitor.locator("#toasts").count()) === 0);
    await visitor.context().close();
}

// ---- NOTES 2 AND 3 TO AMENDMENT 15, and passing lines (group F) -------------------------
{
    const page = await open("user=alice");
    await page.waitForSelector("#orders .trade-row");
    const toasts = () => page.locator("#toasts .trade-toast").allInnerTexts();
    // (67) An order filled whole by somebody else; the person presses Cancel on its row. The exchange settles it
    // first in that very action, which takes it away: the cancel is shown as a cancel, never as an error.
    const ask = await page.evaluate(() => [...window.mock.service.orders.values()].find((o) => o.owner === "alice" && o.side === 1).id);
    await page.evaluate(() => window.mock.service.take("carol", 1, 0, 1_000_000_000n, { m: 802, x: -3 }, false));
    await frame(page);
    check("somebody's trade that fills an order is said in a passing line, with what it earned", (await toasts()).some((t) => /^Your sell order at 100\.25 was filled: \+2,506\.25 USD in your balance\.$/.test(t)), (await toasts()).join(" | "));
    check("the filled order's row says Filled", /\nFilled\n/.test(await page.locator(`#orders .trade-row[data-order="${ask}"]:visible`).innerText()));
    // P8: THE ONE BALANCE DOES NOT MOVE BY A SETTLING ALONE. Every frame from here on is watched.
    await page.evaluate(() => {
        window.totals = [];
        window.store().onFlush(() => window.totals.push(`${window.store().usable(2).total}/${window.store().usable(2).stored}`));
    });
    await page.click("#side-buy");
    const shownBefore = await text(page, "#ticket-available");
    const usd = await page.evaluate(() => ({ total: `${window.store().usable(2).total}`, stored: `${window.store().usable(2).stored}` }));
    await page.locator(`#orders .trade-row[data-order="${ask}"]:visible button[data-what="cancel"]`).click();
    await page.waitForFunction(() => /cancelled/.test(document.querySelector("#yours .trade-ok")?.textContent ?? ""));
    await frame(page);
    const after = await page.evaluate(() => ({ total: `${window.store().usable(2).total}`, stored: `${window.store().usable(2).stored}`, totals: window.totals, problems: [...document.querySelectorAll(".trade-problem")].map((p) => p.textContent) }));
    check("(67) a cancel of an order the exchange settled in that very action is a cancel, not an error; the row is gone", after.problems.length === 0 && (await page.locator(`#orders .trade-row[data-order="${ask}"]:visible`).count()) === 0, JSON.stringify(after.problems));
    check("P8: the balance shown is the same before and after (what the order earned moved into what is held, in one step)", after.total === usd.total && BigInt(after.stored) > BigInt(usd.stored) && (await text(page, "#ticket-available")) === shownBefore && after.totals.every((t) => t.split("/")[0] === usd.total), `${JSON.stringify(usd)} -> ${JSON.stringify({ total: after.total, stored: after.stored })}; frames ${after.totals.length}`);
    check("the cancel is said in a passing line with what came back", (await toasts()).some((t) => /^Order cancelled: 2,506\.25 USD back in your balance\.$/.test(t)), (await toasts()).join(" | "));
    await page.click("#tab-history");
    await page.waitForSelector("#activity .trade-row");
    const first = (await page.locator("#activity .trade-row").first().innerText()).replace(/\n/g, " | ");
    check("(67) its history line carries what the action paid for that order", /^Order cancelled \| 2,506\.25 USD/.test(first), first);
    await page.click("#tab-orders");

    // (66) A take whose rest was not placed: the take is done, and the page says the rest was not placed.
    await page.click("#mode-now");
    const limit = await page.evaluate(() => {
        const m = window.store().market();
        // (The next price of the grid above the pool's: an eighth, at these prices.)
        return (Math.floor((Number(m.pool_quote) / Number(m.pool_base)) * 8 + 1e-6) + 1) / 8;
    });
    await fill(page, "#ticket-price", String(limit));
    await fill(page, "#ticket-amount", "40000");
    const big = await page.evaluate(() => ({ ...document.querySelector("#estimate").dataset }));
    const fills = (BigInt(400000000) - BigInt(big.left)).toString();
    check("(a buy the price stops: the estimate says how much would fill and that the rest is not filled)", BigInt(big.left) > 0n && BigInt(fills) > 0n && (await page.locator('#estimate [data-row="left"]').count()) === 1, JSON.stringify(big));
    // What would fill, and 30 atoms more: a rest too small to be an order.
    const amount = (BigInt(fills) + 30n).toString();
    await fill(page, "#ticket-amount", `${amount.slice(0, -4)}.${amount.slice(-4)}`);
    await page.check("#ticket-rest");
    await frame(page);
    check("with the rest asked for, the estimate says what would wait", (await page.locator('#estimate [data-row="rests"]').count()) === 1, await text(page, "#estimate"));
    await page.click("#ticket-send");
    await page.waitForFunction(() => /^Bought [\d.,]+ PSI for/.test(document.querySelector("#ticket .trade-ok")?.textContent ?? "") || document.querySelector("#ticket .trade-problem"));
    const done = await page.evaluate(() => ({ ok: document.querySelector("#ticket .trade-ok")?.textContent ?? "", problem: document.querySelector("#ticket .trade-problem")?.textContent ?? "" }));
    check("(66) a take whose rest was not placed: the take is said as done, and that the rest was not placed, in plain words", /^Bought [\d.,]+ PSI for [\d.,]+ USD \(fee [\d.,]+ USD included\)\. The rest, 0\.003 PSI, was not placed as an order and was not charged\.$/.test(done.ok) && done.problem === "", JSON.stringify(done));
    // And one whose rest IS placed says where it waits.
    await fill(page, "#ticket-amount", "5");
    await page.click("#ticket-send");
    await page.waitForFunction(() => /waits as an order/.test(document.querySelector("#ticket .trade-ok")?.textContent ?? "") || document.querySelector("#ticket .trade-problem"));
    check("a take whose rest is placed says where it waits", /^(Nothing was traded\.|Bought .*) The rest, [\d.,]+ PSI, waits as an order at [\d.,]+\.$/.test(await text(page, "#ticket .trade-ok")), await text(page, "#ticket .trade-ok, #ticket .trade-problem"));

    // A deposit by its event: a passing line.
    await page.evaluate(() => window.mock.service.deposit("alice", 1, 25_000n));
    await frame(page);
    check("a deposit that arrives is said in a passing line", (await toasts()).some((t) => t === "Deposit arrived: 2.5 PSI to trade with."), (await toasts()).join(" | "));
    check("no passing line says claim, collect, page or dust", !(await toasts()).some((t) => /claim|collect|page|dust|generation/i.test(t)));

    // A draft: the ticket as it stands is kept across a reload.
    await page.click("#side-sell");
    await page.click("#mode-price");
    await fill(page, "#ticket-amount", "12.5");
    await fill(page, "#ticket-price", "123.25");
    await page.reload();
    await page.waitForSelector("#ticket");
    const kept = await page.evaluate(() => ({ amount: document.querySelector("#ticket-amount").value, price: document.querySelector("#ticket-price").value, sell: document.querySelector("#side-sell").getAttribute("aria-selected"), mode: document.querySelector("#mode-price").getAttribute("aria-selected") }));
    check("the ticket as it stood is there after a reload", kept.amount === "12.5" && kept.price === "123.25" && kept.sell === "true" && kept.mode === "true", JSON.stringify(kept));
    await page.context().close();
}

// ---- NEW MARKET: created and funded in one press, from tokens only in the wallet ------------------
for (const asks of [false, true]) {
    const page = await open(`user=dave${asks ? "&wallet-asks" : ""}`);
    // Dave has GOLD and PSI in his wallet and nothing at the exchange.
    await page.evaluate(() => {
        window.mock.service.fund("dave", 3, 500_000_000n);
        window.mock.service.fund("dave", 1, 490_000_000n);
    });
    await page.click("#section-markets");
    await page.click("#market-new");
    await page.click("#new-grant-button");
    await page.waitForFunction(() => document.querySelectorAll("#new-base option").length >= 2);
    const options = await page.locator("#new-base option").allInnerTexts();
    check("New market: the tokens to choose from are those in the wallet, by the wallet's names", options.includes("PSI") && options.includes("GOLD · bob.GOLD") && !options.includes("USD"), options.join(" | "));
    await page.selectOption("#new-base", "3");
    await page.selectOption("#new-quote", "1");
    check("it says which token the price is in, in plain words", (await text(page, "#new-orientation")).startsWith("Price is shown in PSI per GOLD."));
    // A market of the pair exists already: shown with its price, and "Add to this market" offered.
    const existing = await text(page, "#new-existing");
    check("a market of the pair that exists already is shown with its price; adding to it is offered, a second one is not refused", /^There is a GOLD \/ PSI market already\n+Market #3 trades this pair at [\d.,]+ PSI per GOLD, with [\d.,]+ GOLD and [\d.,]+ PSI in its pool\./.test(existing) && /Add to this market/.test(existing) && /You can still open a second market/.test(existing), existing.replace(/\n+/g, " | "));
    // Too little: said before the press, in the tokens' own units.
    await fill(page, "#new-x0", "0.5");
    await fill(page, "#new-y0", "2893.2");
    check("an amount under the smallest pool: said plainly, and the button waits", (await text(page, "#new-line")) === "A pool needs at least 1 GOLD and 100 PSI. Put in more GOLD." && (await page.isDisabled("#new-create")), await text(page, "#new-line"));
    await fill(page, "#new-x0", "900");
    check("more than is held, here and in the wallet together: said plainly", /^You do not hold that much GOLD/.test(await text(page, "#new-line")) && (await page.isDisabled("#new-create")));
    await fill(page, "#new-x0", "120");
    const figures = await page.evaluate(() => ({ ...document.querySelector("#new-figures").dataset, rows: Object.fromEntries([...document.querySelectorAll("#new-figures [data-row]")].map((r) => [r.dataset.row, r.querySelector("dd").textContent])) }));
    check("the form shows the starting price, the smallest pool, what is held of each, and what is moved from the wallet", figures.rows.price === "24.11 PSI per GOLD" && figures.rows.smallest === "1 GOLD and 100 PSI" && figures.rows["have-base"] === "0 to trade with · 500 in your wallet" && figures.rows["have-quote"] === "0 to trade with · 49,000 in your wallet" && figures.rows.moved === "120 GOLD and 2,893.2 PSI" && figures.depositBase === "120000000" && figures.depositQuote === "28932000", JSON.stringify(figures.rows));
    await page.screenshot({ path: `${shots}/mock-new-market.png` });
    const before = await page.evaluate(() => ({ transactions: window.mock.service.transactions.length, markets: window.mock.service.markets.length, gold: `${window.mock.service.wallet.get("dave").get(3)}` }));
    if (asks) {
        // The wallet asks first: nothing is sent; the page says so, and the same press finishes it afterwards.
        await page.click("#new-create");
        await page.waitForSelector("#new-market .trade-need");
        const mid = await page.evaluate(() => ({ transactions: window.mock.service.transactions.length, markets: window.mock.service.markets.length, kept: sessionStorage.getItem("trade:new-market-draft") }));
        check("where the wallet must ask first, nothing is moved, the page says the wallet asks, and the form is kept for the way back", mid.transactions === before.transactions && mid.markets === before.markets && /"x0":"120"/.test(mid.kept ?? "") && /Your wallet asks you to allow the transfers/.test(await text(page, "#new-market .trade-need")), JSON.stringify(mid));
    } else {
        // A part that fails: the whole fails, nothing is moved, and the page says which part and why.
        await page.evaluate(() => window.mock.service.wallet.get("dave").set(3, 5n));
        await page.click("#new-create");
        await page.waitForSelector("#new-market .trade-problem");
        const failed = await page.evaluate(() => ({ words: document.querySelector("#new-market .trade-problem").textContent, markets: window.mock.service.markets.length, psi: `${window.mock.service.wallet.get("dave").get(1)}`, here: `${window.mock.service.balance("dave", 1)}` }));
        check("if a part fails the whole fails: no market, nothing moved, and the page says which part and why", failed.words === "The market was not opened and nothing was moved: your wallet does not hold that much GOLD" && failed.markets === before.markets && failed.psi === "490000000" && failed.here === "0", JSON.stringify(failed));
        await page.evaluate(() => window.mock.service.wallet.get("dave").set(3, 500_000_000n));
    }
    // ONE PRESS, ONE TRANSACTION: the two deposits, then the market.
    await page.click("#new-create");
    await page.waitForSelector("#created");
    await frame(page);
    const made = await page.evaluate(() => {
        const s = window.mock.service;
        return { line: document.querySelector("#created").innerText.split("\n")[0], transactions: s.transactions.slice(-1), funded: window.mock.sent.funded, markets: s.markets.length, open: window.store().marketId, wallet: [`${s.wallet.get("dave").get(3)}`, `${s.wallet.get("dave").get(1)}`], here: [`${s.balance("dave", 3)}`, `${s.balance("dave", 1)}`], share: document.querySelector("#strip-share").dataset.share };
    });
    check("one press, ONE transaction: the two deposits and the market", made.transactions[0] === 3 && JSON.stringify(made.funded) === JSON.stringify([[3, "120000000"], [1, "28932000"]]) && made.markets === 4, JSON.stringify(made));
    check("exactly what was missing left the wallet, and nothing is left over at the exchange", made.wallet[0] === "380000000" && made.wallet[1] === "461068000" && made.here.join() === "0,0", JSON.stringify([made.wallet, made.here]));
    check("the page opens the new market and says the person's share of its pool", made.open === 4 && (await marketShown(page)) === "GOLD / PSI" && /^Your market GOLD \/ PSI is open\. You provided 100% of its pool: 120 GOLD and 2,893\.2 PSI\./.test(made.line) && made.share === "100%", made.line);
    // A market with a pool and no orders looks alive.
    await page.waitForFunction(() => /No trades yet/.test(document.querySelector("#price-note")?.textContent ?? ""));
    const alive = await page.evaluate(() => ({ asks: document.querySelector("#asks-none")?.textContent ?? "", bids: document.querySelector("#bids-none")?.textContent ?? "", mid: document.querySelector("#book-mid").innerText.replace(/\n/g, " "), price: document.querySelector("#pool-price").textContent.trim(), problems: document.querySelectorAll(".trade-problem").length }));
    check("a market with a pool and no orders: the book says the pool trades at every price; the chart says no trades yet; no error", /The pool sells at every price/.test(alive.asks) && /The pool buys at every price/.test(alive.bids) && /^24\.11 PSI · pool price No orders yet: the pool trades at every price$/.test(alive.mid) && alive.price === "24.11 PSI" && alive.problems === 0, JSON.stringify(alive));
    await fill(page, "#ticket-amount", "2");
    const est = await page.evaluate(() => ({ ...document.querySelector("#estimate").dataset, from: document.querySelector('#estimate [data-row="from"] dd')?.textContent }));
    check("the ticket works against the pool alone", BigInt(est.gets) === 2_000_000n && BigInt(est.pays) > 482_000n && est.from === "2 · 0 GOLD", JSON.stringify(est));
    await page.click("#chart-depth");
    await frame(page);
    const depth = await page.evaluate(() => document.querySelector("#depth-chart").chart.shown);
    check("the depth chart draws the pool with no order", depth && depth.bids === 0 && depth.asks === 0 && depth.price > 24 && depth.price < 24.2, JSON.stringify(depth));
    await page.screenshot({ path: `${shots}/mock-market-created.png` });
    // It is in the list of markets for everybody.
    await page.click("#section-markets");
    await page.waitForSelector('#markets-table tr[data-market="4"]');
    const row = (await page.locator('#markets-table tr[data-market="4"]').innerText()).replace(/\s+/g, " ");
    check("the new market is in the Markets list, with the person's share", /^GOLD \/ PSI #4 24\.11 PSI 120 GOLD · 2,893\.2 PSI — \/ — — 100% Trade Pool$/.test(row), row);
    if (!asks) {
        // Somebody takes against it (the pool alone): the maker's share is worth what the pool now holds, fee included.
        await page.evaluate(() => {
            const s = window.mock.service;
            s.fund("carol", 1, 10_000_000n);
            s.deposit("carol", 1, 10_000_000n);
            s.take("carol", 4, 0, 2_000_000n, null, false);
        });
        await page.locator('#markets-table tr[data-market="4"] [data-what="pool"]').click();
        await page.waitForSelector("#pool-dialog[open]");
        const mine = await text(page, "#pool-mine");
        check("after somebody's trade against the pool: the share is worth what the pool holds now, fees earned included", /^Your share: 100% of the pool, worth 118 GOLD and 2,942\.\d+ PSI now, fees earned included\./.test(mine), mine);
        // Taking all of it out would leave the pool with nothing: said before the press, with the most that can be.
        await page.click("#pool-tab-out");
        await page.click('#pool-parts [data-part="100"]');
        const most = await text(page, "#pool-problem");
        check("taking out more than the pool can lose: said plainly, with the most that can be taken out", /^The pool must keep at least 1 GOLD and 100 PSI: the most you can take out now is [\d.]+% of your share\.$/.test(most) && (await page.isDisabled("#pool-send")), most);
        await fill(page, "#pool-base", "9999");
        check("more than the share is worth: said plainly", (await text(page, "#pool-problem")) === "That is more than your share.");
        await page.click('#pool-parts [data-part="50"]');
        const half = await page.evaluate(() => ({ ...document.querySelector("#pool-figures").dataset }));
        const held = await page.evaluate(() => [`${window.mock.service.balance("dave", 3)}`, `${window.mock.service.balance("dave", 1)}`]);
        await page.click("#pool-send");
        await page.waitForSelector("#pool-dialog .trade-ok");
        const out = await page.evaluate(() => ({ ok: document.querySelector("#pool-dialog .trade-ok").textContent, here: [`${window.mock.service.balance("dave", 3)}`, `${window.mock.service.balance("dave", 1)}`], share: document.querySelector("#pool-mine").dataset.share, where: document.querySelector("#pool-where").textContent }));
        check("take out half: both tokens arrive in the trade balance, exactly as shown; the page says Withdraw moves them to the wallet", BigInt(out.here[0]) - BigInt(held[0]) === BigInt(half.base) && BigInt(out.here[1]) - BigInt(held[1]) === BigInt(half.quote) && out.share === "100%" && /It is in your trade balance; Withdraw moves it to your wallet\.$/.test(out.ok) && /arrives in your trade balance\. Withdraw moves it to your wallet\./.test(out.where), JSON.stringify(out));
        // Withdraw: the account dialog, with the one balance.
        await page.click("#pool-withdraw");
        await page.waitForSelector("#account-dialog[open] #funds");
        check("Withdraw opens the account dialog on that token", (await page.locator("#pool-dialog[open]").count()) === 0 && (await page.inputValue("#funds-token")) === "3");
        await page.click("#funds-max");
        await page.click("#funds-withdraw");
        await page.waitForFunction(() => window.mock.service.balance("dave", 3) === 0n);
        check("Max and Withdraw move all of it to the wallet", (await page.evaluate(() => `${window.mock.service.wallet.get("dave").get(3)}`)) === (380_000_000n + BigInt(half.base)).toString());
        await page.click("#dialog-close");
        // A visitor sees the same market: alive, no ticket, no error.
        await page.click("#section-trade");
        await page.click("#mock-user");
        await page.waitForSelector("#visitor-line");
        await frame(page);
        const seen = await page.evaluate(() => ({ market: window.store().marketId, asks: !!document.querySelector("#asks-none"), problems: document.querySelectorAll(".trade-problem").length, ticket: !!document.querySelector("#ticket"), price: document.querySelector("#pool-price").textContent.trim() }));
        check("a visitor sees the pool-only market the same: its price, the book's words, no ticket, no error", seen.market === 4 && seen.asks && seen.problems === 0 && !seen.ticket && /^\d/.test(seen.price), JSON.stringify(seen));
    }
    await page.context().close();
}

// ---- ADD TO A POOL, funded from the wallet in the same step (a second account) ---------------------
{
    const page = await open("user=erin");
    await page.evaluate(() => {
        window.mock.service.fund("erin", 1, 3_000_000n);
        window.mock.service.fund("erin", 2, 500_000_000n);
    });
    await page.click("#section-markets");
    await page.locator('#markets-table tr[data-market="1"] [data-what="pool"]').click();
    await page.waitForSelector("#pool-dialog[open]");
    // (The wallet's balances are asked when the dialog opens, never at the page's load; where the person has not
    // let Trade see them, the dialog offers it.)
    await page.click("#pool-grant-button");
    await page.waitForFunction(() => /300 in your wallet/.test(document.querySelector("#pool-dialog").textContent));
    check("the pool dialog: no share yet; what is held of each token, here and in the wallet", /^You have no share of this pool yet\./.test(await text(page, "#pool-mine")) && /You hold 0 to trade with · 300 in your wallet of PSI; 0 to trade with · 50,000 in your wallet of USD\./.test(await text(page, "#pool-dialog")));
    // An amount of ONE token: the other follows, and the shares.
    await fill(page, "#pool-base", "100");
    const add = await page.evaluate(() => ({ ...document.querySelector("#pool-figures").dataset, quoteField: document.querySelector("#pool-quote").value, rows: Object.fromEntries([...document.querySelectorAll("#pool-figures [data-row]")].map((r) => [r.dataset.row, r.querySelector("dd").textContent])) }));
    const want = await page.evaluate(() => {
        const m = window.mock.service.markets[0];
        const up = (a, b) => (a + b - 1n) / b;
        const shares = (1_000_000n * m.t) / (m.x + m.fx);
        return { quote: `${up(m.y * shares, m.t) + up(m.fy * shares, m.t)}`, base: `${up(m.x * shares, m.t) + up(m.fx * shares, m.t)}` };
    });
    check("typing an amount of one token works out the other, rounded up as the exchange does; all of it comes from the wallet", BigInt(add.base) <= 1_000_000n && BigInt(add.base) >= 999_990n && Math.abs(Number(BigInt(add.quote) - BigInt(want.quote))) <= 200 && add.depositBase === add.base && add.depositQuote === add.quote && /^[\d.,]+ PSI and [\d.,]+ USD$/.test(add.rows.moved) && /% of the pool$/.test(add.rows.after), JSON.stringify([add, want]));
    // The other way: typing the priced-in token.
    await fill(page, "#pool-quote", "10000");
    const byQuote = await page.evaluate(() => ({ ...document.querySelector("#pool-figures").dataset }));
    check("typing the other token works the first out", BigInt(byQuote.quote) <= 100_000_000n && BigInt(byQuote.quote) > 99_990_000n && BigInt(byQuote.base) > 990_000n && BigInt(byQuote.base) < 1_010_000n, JSON.stringify(byQuote));
    // More than is held: said.
    await fill(page, "#pool-base", "400");
    check("more than is held: said plainly, and the button waits", /^You do not hold that much PSI/.test(await text(page, "#pool-problem")) && (await page.isDisabled("#pool-send")), await text(page, "#pool-problem"));
    // A part of what is held: the scarcer token decides.
    await page.click('#pool-parts [data-part="100"]');
    const all = await page.evaluate(() => ({ ...document.querySelector("#pool-figures").dataset }));
    check("100% of what is held: as much as BOTH holdings allow", BigInt(all.base) <= 3_000_000n && BigInt(all.base) > 2_999_000n && BigInt(all.quote) <= 500_000_000n, JSON.stringify(all));
    await page.screenshot({ path: `${shots}/mock-pool-dialog.png` });
    await page.click("#pool-send");
    await page.waitForSelector("#pool-dialog .trade-ok");
    const added = await page.evaluate(() => {
        const s = window.mock.service;
        return { ok: document.querySelector("#pool-dialog .trade-ok").textContent, transactions: s.transactions.slice(-1), wallet: [`${s.wallet.get("erin").get(1)}`, `${s.wallet.get("erin").get(2)}`], here: [`${s.balance("erin", 1)}`, `${s.balance("erin", 2)}`], shares: `${s.markets[0].pool.get("erin")}`, mine: document.querySelector("#pool-mine").textContent };
    });
    check("one press, ONE transaction: the two deposits and the addition; nothing is left over at the exchange", added.transactions[0] === 3 && added.shares === all.shares && added.here.join() === "0,0" && BigInt(added.wallet[0]) === 3_000_000n - BigInt(all.base) && BigInt(added.wallet[1]) === 500_000_000n - BigInt(all.quote), JSON.stringify(added));
    check("the share and what it is worth in both tokens are shown", /^Added to the pool: [\d.,]+ PSI and [\d.,]+ USD\.$/.test(added.ok) && /^Your share: [\d.]+% of the pool, worth [\d.,]+ PSI and [\d.,]+ USD now, fees earned included\./.test(added.mine), added.mine);
    await page.click("#pool-close");
    const cell = await page.locator('#markets-table tr[data-market="1"] [data-cell="part"]').innerText();
    check("and it is in the Markets list as the person's share", /^[\d.]+%$/.test(cell), cell);
    await page.context().close();
}

// ---- THE MARKETS VIEW (group H) ---------------------------------------------------------------
{
    const page = await open("user=alice");
    await page.waitForSelector("#orders .trade-row");
    const loaded = await page.evaluate(() => ({ ...window.mock.service.requests, wallet: window.mock.walletReads.all }));
    await page.click("#section-markets");
    await page.waitForFunction(() => /GOLD \/ USD/.test(document.querySelector("#markets-table")?.textContent ?? ""));
    const rows = () => page.evaluate(() => Object.fromEntries([...document.querySelectorAll("#markets-table tr[data-market]")].map((r) => [r.dataset.market, Object.fromEntries([["name", r.children[0].innerText.trim()], ...[...r.querySelectorAll("[data-cell]")].map((c) => [c.dataset.cell, c.innerText.trim()])])])));
    const r0 = await rows();
    const asked = await page.evaluate(() => ({ ...window.mock.service.requests }));
    check("Markets: every market by its tokens' names, with its price, pool, best buyer and seller, and spread", Object.keys(r0).length === 3 && r0[1].name === "PSI / USD #1" && r0[2].name === "GOLD / USD #2" && r0[3].name === "GOLD / PSI #3" && /^[\d.,]+ USD$/.test(r0[2].price) && /^[\d.,]+ GOLD · [\d.,]+ USD$/.test(r0[2].pool) && /^[\d.,]+ \/ [\d.,]+$/.test(r0[2].best) && /^[\d.]+%$/.test(r0[2].spread), JSON.stringify(r0));
    check("a side with no order shows a dash, and so does the spread", r0[3].best.startsWith("— / ") && r0[3].spread === "—", JSON.stringify(r0[3]));
    check("opening the view asked ONE public request (and the wallet for the names not known yet)", asked.public === loaded.public + 1 && asked.personal === loaded.personal, JSON.stringify([loaded, asked]));
    // Another market's trade and a better order there: its row changes by events, with no request.
    await page.evaluate(() => {
        const s = window.mock.service;
        s.take("carol", 2, 1, 400_000n, null, false);
        s.place("bob", 2, 0, 771, -5, 5_000_000n);
    });
    await frame(page);
    const r1 = await rows();
    check("a trade and a better order in a market that is not open change its row by their events, with no request", r1[2].pool !== r0[2].pool && r1[2].best !== r0[2].best && r1[2].spread !== r0[2].spread && (await page.evaluate(() => window.mock.service.requests.public)) === asked.public, `${JSON.stringify(r0[2])} -> ${JSON.stringify(r1[2])}`);
    // The best order of a side goes: the page does not know the next, shows a dash, and asks nothing.
    await page.evaluate(() => {
        const s = window.mock.service;
        s.cancel("bob", [...s.orders.values()].find((o) => o.owner === "bob" && o.market === 2 && o.side === 0 && o.m === 771).id);
    });
    await frame(page);
    const r2 = await rows();
    check("when a market's best order goes its spread shows a dash until the view is opened again, and nothing is asked", r2[2].best.startsWith("— / ") && r2[2].spread === "—" && (await page.evaluate(() => window.mock.service.requests.public)) === asked.public, JSON.stringify(r2[2]));
    await page.click("#section-trade");
    await page.click("#section-markets");
    await page.waitForFunction(() => !document.querySelector('#markets-table tr[data-market="2"] [data-cell="best"]').innerText.startsWith("—"));
    check("opened again, it is read again", true);
    await page.screenshot({ path: `${shots}/mock-markets.png` });
    // Open a market by its number; "Trade" on a row.
    await fill(page, "#market-number", "3");
    await page.click("#market-open");
    await page.waitForFunction(() => window.store().marketId === 3 && !document.querySelector("#trade-view").hidden);
    check("a market is opened by its number", (await marketShown(page)) === "GOLD / PSI" && /No buy orders yet/.test(await text(page, "#bids-none")));
    await page.click("#section-markets");
    await page.locator('#markets-table tr[data-market="2"] [data-what="trade"]').click();
    await page.waitForFunction(() => window.store().marketId === 2 && !document.querySelector("#trade-view").hidden);
    await frame(page);
    check("Trade on a row opens that market", (await marketShown(page)) === "GOLD / USD" && (await page.locator("#asks .trade-row").count()) >= 3, `${await marketShown(page)}, ${await page.locator("#asks .trade-row").count()} sellers`);
    await page.context().close();

    // A visitor: the table, nothing of an account's, no request but the one.
    const visitor = await open("");
    const v0 = await visitor.evaluate(() => ({ ...window.mock.service.requests, wallet: window.mock.walletReads.all }));
    await visitor.click("#section-markets");
    await visitor.waitForSelector("#markets-table tr[data-market]");
    await frame(visitor);
    const seen = await visitor.evaluate(() => ({ rows: document.querySelectorAll("#markets-table tr[data-market]").length, pool: document.querySelectorAll('[data-what="pool"]').length, create: !!document.querySelector("#market-new"), note: document.querySelector("#markets-note").textContent, account: !!document.querySelector("#section-account"), requests: { ...window.mock.service.requests }, wallet: window.mock.walletReads.all, problems: document.querySelectorAll(".trade-problem").length }));
    check("a visitor sees every market; no pool control, no New market, no account section; one public request, nothing personal, no wallet", seen.rows === 3 && seen.pool === 0 && !seen.create && !seen.account && /Sign in to open a market/.test(seen.note) && seen.requests.public === v0.public + 1 && seen.requests.personal === 0 && seen.wallet === 0 && seen.problems === 0, JSON.stringify(seen));
    await visitor.context().close();

    // A build without the best prices: said once, dashes, no error.
    const old = await open("user=alice&no-16");
    await old.click("#section-markets");
    await old.waitForFunction(() => /does not say the best buyer and seller/.test(document.querySelector("#markets-note")?.textContent ?? ""));
    const cells = await old.evaluate(() => [...document.querySelectorAll('#markets-table tr[data-market] [data-cell="best"]')].map((c) => c.innerText.trim()));
    check("a build that does not say a market's best prices: the open market's are the book's own, the others a dash; said plainly", cells.length === 3 && !cells[0].startsWith("—") && cells[1] === "— / —" && (await old.locator(".trade-problem").count()) === 0, cells.join(" | "));
    await old.context().close();
}

// ---- YOUR ACCOUNT (group I): one balance, every order, the history as a table -------------------------
for (const [build, whole] of [["", true], ["&no-16", true], ["&no-collect", true]]) {
    console.log(build ? `-- your account, a build ${build === "&no-16" ? "with Amendment 15 and without 16" : "from before Amendment 15"} --` : "-- your account, a build with Amendment 16 --");
    const page = await open(`user=alice${build}`);
    // Alice has an order in ANOTHER market (GOLD / USD) from before the page was opened... placed here, then the page read again.
    await page.evaluate(() => {
        const s = window.mock.service;
        s.deposit("alice", 3, 50_000_000n);
        s.place("alice", 2, 1, 775, -5, 5_000_000n);
        window.mock.walletGranted = true;
    });
    await page.reload();
    await page.waitForSelector("#orders .trade-row");
    // (After a reload the mock is new: the same again, by events this time, which only a page that holds every market's orders takes.)
    await page.evaluate(() => {
        const s = window.mock.service;
        s.deposit("alice", 3, 50_000_000n);
        window.mock.walletGranted = true;
    });
    await page.waitForFunction(() => window.store().wholeOrders);
    const personal = await page.evaluate(() => window.mock.service.requests.personal);
    check(build ? "the orders of the other markets were asked each in turn after the page was shown (one request a market)" : "one personal read held the orders of every market", build ? personal === 2 + 2 : personal === 1, `${personal} personal requests`);
    const other = await page.evaluate(() => window.mock.service.place("alice", 2, 1, 775, -5, 5_000_000n));
    await frame(page);
    const usd0 = await page.evaluate(() => `${window.store().usable(2).total}`);
    // Carol buys GOLD through it: the proceeds, in USD, are usable at once though market 1 is the one open.
    await page.evaluate(() => window.mock.service.take("carol", 2, 0, 4_000_000n, null, false));
    await frame(page);
    const earned = await page.evaluate((id) => window.store().orders.get(id)?.claimable ?? "", other);
    const usd1 = await page.evaluate(() => `${window.store().usable(2).total}`);
    await page.waitForFunction(() => document.querySelectorAll("#toasts .trade-toast").length >= 2);
    const lines = await page.locator("#toasts .trade-toast").allInnerTexts();
    check("the passing lines name a token that came by its event rightly (its name and decimal places are asked first)", lines.some((t) => t === "Deposit arrived: 50 GOLD to trade with.") && lines.some((t) => /^Your sell order at 2,421\.88 was partly filled: \+[\d.,]+ USD in your balance\.$/.test(t)), lines.join(" | "));
    check("an order in a market that is not open counts for the one balance: its fill is usable at once", BigInt(earned) > 0n && BigInt(usd1) === BigInt(usd0) + BigInt(earned), `${usd0} + ${earned} = ${usd1}`);
    await page.click("#side-buy");
    check("and the ticket's balance line shows it", (await text(page, "#ticket-available")).replace(/,/g, "").includes(String(Number(usd1) / 1e4)), await text(page, "#ticket-available"));

    await page.click("#section-account");
    await page.waitForSelector("#account-orders-table");
    await page.waitForSelector("#history-table tbody tr");
    const account = await page.evaluate(() => ({
        balances: Object.fromEntries([...document.querySelectorAll("#account-balances tr[data-token]")].map((r) => [r.children[0].innerText.trim(), Object.fromEntries([...r.querySelectorAll("[data-cell]")].map((c) => [c.dataset.cell, c.dataset.atoms ?? c.innerText.trim()]))])),
        orders: [...document.querySelectorAll("#account-orders-table tr[data-order]")].map((r) => r.innerText.replace(/\s+/g, " ").trim()),
        note: document.querySelector("#account-note").innerText,
        head: document.querySelector("#account-orders h3").innerText,
    }));
    const want = await page.evaluate(() => ({ usd: `${window.store().usable(2).total}`, gold: `${window.store().reserved(3)}` }));
    check("Your account: one balance for each token, what open orders hold, the wallet's balance", account.balances.USD.usable === want.usd && account.balances.GOLD.reserved === want.gold && BigInt(want.gold) > 0n && /^[\d.,]+$/.test(account.balances.PSI.wallet) && !/claim|collect|dust/i.test(JSON.stringify(account)), JSON.stringify(account.balances));
    check("every open order of every market, with its market", account.orders.some((o) => /^GOLD \/ USD Sell [\d.,]+ [\d.,]+ USD [\d.,]+ GOLD (Partly filled|Open) Cancel$/.test(o)) && account.orders.some((o) => o.startsWith("PSI / USD ")) && account.head === "Your open orders", account.orders.join(" || "));
    check("nothing says a figure is of one market only (they are whole)", !/only those in/.test(account.note), account.note);
    // The history as a table.
    const history = () => page.evaluate(() => [...document.querySelectorAll("#history-table tbody tr")].map((r) => ({ kind: r.dataset.kind, cells: [...r.children].map((c) => c.innerText.replace(/\s+/g, " ").trim()) })));
    const h0 = await history();
    const head = await page.locator("#history-table thead").innerText();
    check("the history is a table: time, market, what, price, paid, received, block", head.replace(/\s+/g, " ").trim() === "Time Market What Price Paid Received Block" && h0.length >= 4, head.replace(/\s+/g, " "));
    const placed = h0.find((r) => r.cells[2] === "Sell order placed" && r.cells[1] === "GOLD / USD");
    check("entries of every market are in it: the order placed in the other market, with its price (the order is still held)", !!placed && /^5 GOLD set aside$/.test(placed.cells[4]) && /^[\d.,]+$/.test(placed.cells[3]), JSON.stringify(placed));
    check(build === "" ? "an entry read from the service has its block" : "(a build without an entry's block: a dash for an entry read from the service)", build === "" ? h0.filter((r) => /^[\d,]+$/.test(r.cells[6])).length === h0.length : h0.some((r) => r.cells[6] === "—"), h0.map((r) => r.cells[6]).join(" "));
    if (build) check("(the newest entries of each market in turn, said plainly)", /newest 20 entries of each market/.test(await text(page, "#history")));
    // A take, live: its row comes by its event: bought, the price, what was paid with the fee, what was received.
    await page.click("#section-trade");
    await page.click("#mode-now");
    await fill(page, "#ticket-price", "");
    await fill(page, "#ticket-amount", "3");
    await page.click("#ticket-send");
    await page.waitForFunction(() => /^Bought 3 PSI/.test(document.querySelector("#ticket .trade-ok")?.textContent ?? ""));
    await page.click("#side-sell");
    await fill(page, "#ticket-amount", "2");
    await page.click("#ticket-send");
    await page.waitForFunction(() => /^Sold 2 PSI/.test(document.querySelector("#ticket .trade-ok")?.textContent ?? ""));
    const sold = await text(page, "#ticket .trade-ok");
    check("a sell says its fee is in the token sold, on top (Amendment 16, R7)", /^Sold 2 PSI for [\d.,]+ USD \(fee 0\.002 PSI on top\)\.$/.test(sold), sold);
    await page.click("#section-account");
    await frame(page);
    const h1 = await history();
    // (A build with the history over every market lists them newest first with their blocks; from a build without,
    // the lists of the markets are put together by their times, and entries of one second may stand either way.)
    const [soldRow, boughtRow] = build === "" ? [h1[0], h1[1]] : [h1.find((r) => r.cells[2] === "Sold"), h1.find((r) => r.cells[2] === "Bought")];
    check("a buy and a sell are in the table: what, the price, paid with the fee apart, received", !!boughtRow && !!soldRow && /^[\d.,]+ USD · fee [\d.,]+ USD$/.test(boughtRow.cells[4]) && boughtRow.cells[5] === "3 PSI" && soldRow.cells[2] === "Sold" && soldRow.cells[4] === "2 PSI · fee 0.002 PSI" && /^[\d.,]+ USD$/.test(soldRow.cells[5]) && /^[\d.,]+$/.test(soldRow.cells[3]) && (build !== "" || /^[\d,]+$/.test(soldRow.cells[6])), JSON.stringify(h1.map((r) => r.cells.join("~"))) + JSON.stringify(await page.evaluate(() => [window.store().activityCount, window.store().activity.length, window.store().build, document.querySelector("#history").innerText.slice(-200)])));
    await page.selectOption("#history-market", "open");
    check("the history can be narrowed to the open market", (await history()).every((r) => r.cells[1] === "PSI / USD" || r.cells[1] === "—") && (await history()).length < h1.length);
    await page.selectOption("#history-market", "all");
    await page.screenshot({ path: `${shots}/mock-account${build.replace("&", "-")}.png`, fullPage: true });
    // Cancel the order of the other market from here; then Cancel all orders: every market's.
    await page.locator(`#account-orders-table tr[data-order="${other}"] [data-what="cancel"]`).click();
    await page.waitForFunction((id) => !document.querySelector(`#account-orders-table tr[data-order="${id}"]`), other);
    check("an order of another market is cancelled from the account's list", (await page.evaluate((id) => window.mock.service.orders.has(id), other)) === false);
    await page.evaluate(() => window.mock.service.place("alice", 2, 1, 777, -5, 1_000_000n));
    await frame(page);
    await page.click("#account-cancel-all");
    await page.click("#account-cancel-yes");
    await page.waitForFunction(() => /All your orders are cancelled/.test(document.querySelector("#account-orders .trade-ok")?.textContent ?? ""));
    await frame(page);
    check("Cancel all orders here cancels the orders of every market", (await page.evaluate(() => [...window.mock.service.orders.values()].filter((o) => o.owner === "alice").length)) === 0 && (await page.locator("#account-orders-table").count()) === 0);
    // Deposit / Withdraw from a row opens the dialog on that token.
    await page.locator('#account-balances tr[data-token="3"] [data-what="funds"]').click();
    await page.waitForSelector("#account-dialog[open] #funds");
    check("Deposit / Withdraw on a token's row opens the account dialog on that token", (await page.inputValue("#funds-token")) === "3");
    await page.context().close();
    void whole;
}

// ---- too many markets to ask each (a build that lists orders a market at a time): said where a figure would be wrong ----
{
    const page = await open("user=alice&no-16");
    await page.evaluate(() => {
        for (let i = 0; i < 8; i++) window.mock.service.create("bob", 1, 2, 1_000_000n, 100_000_000n);
    });
    await page.waitForSelector("#orders .trade-row");
    await page.click("#visitor-refresh").catch(() => {});
    await page.evaluate(() => window.mock.signIn("alice"));
    await page.waitForFunction(() => window.store().markets.size === 11 && window.store().ownLoaded);
    await page.waitForTimeout(200);
    await page.click("#section-account");
    await page.waitForSelector("#account-note");
    const said = await page.evaluate(() => ({ whole: window.store().wholeOrders, note: document.querySelector("#account-note").innerText, head: document.querySelector("#account-orders h3").innerText, history: document.querySelector("#history").innerText }));
    check("with more markets than are asked each in turn the page says which figures are of the open market only", !said.whole && /only those in PSI \/ USD are counted here/.test(said.note) && said.head === "Your open orders in PSI / USD" && /Listed: what you did in PSI \/ USD, and your deposits and withdrawals/.test(said.history), JSON.stringify([said.note, said.head]));
    await page.context().close();
}

// ---- the address names the market: also when the session is told while the first read is on its way ----
{
    const page = await open("user=alice&market=3&session-early");
    await page.waitForFunction(() => window.store().ownLoaded);
    await page.waitForTimeout(200);
    const got = await page.evaluate(() => ({ market: window.store().marketId, address: new URLSearchParams(location.search).get("market") }));
    check("the market the address names is the one opened, though the session was told during the first read (found on a real chain: the first market was opened instead)", got.market === 3 && got.address === "3" && (await marketShown(page)) === "GOLD / PSI", JSON.stringify(got));
    await page.click("#section-markets");
    await page.locator('#markets-table tr[data-market="2"] [data-what="trade"]').click();
    await page.waitForFunction(() => window.store().marketId === 2);
    check("opening another market puts it in the address: a reload opens it again", (await page.evaluate(() => new URLSearchParams(location.search).get("market"))) === "2");
    await page.context().close();
}

// ---- the wallet asks first (a deposit's needs-user) -------------------------
{
    const page = await open("user=alice&wallet-asks");
    await page.click("#open-funds");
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
