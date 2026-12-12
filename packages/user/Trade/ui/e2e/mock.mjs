// The Trade page over its mock (yarn build:mock -> dist-mock), in headless
// Chromium: a visitor sees the market and nothing of an account's; signed
// in, every ticket is used once; an order's "left" and "to claim" change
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
const open = async (query, viewport = { width: 1200, height: 900 }) => {
    const context = await browser.newContext({ viewport });
    const page = await context.newPage();
    page.on("pageerror", (e) => check("no page error", false, e.message));
    await page.goto(`${origin}/?${query}`);
    await page.waitForSelector("#pool-price");
    return page;
};
const text = (page, selector) => page.locator(selector).innerText();
const frame = (page) => page.evaluate(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))));

// ---- a visitor ------------------------------------------------------------
{
    const page = await open("");
    check("a visitor sees the pool, the book and the trades", (await page.locator("#bids .trade-row").count()) > 3 && (await page.locator("#asks .trade-row").count()) > 3 && (await page.locator("#trades .trade-row").count()) > 0);
    check("a visitor sees no ticket and no balances", (await page.locator("#ticket").count()) === 0 && (await page.locator("#yours").count()) === 0 && (await page.locator("#sign-in").count()) === 1);
    const requests = await page.evaluate(() => ({ ...window.mock.service.requests }));
    check("nothing personal is asked for a visitor", requests.personal === 0, JSON.stringify(requests));
    await page.screenshot({ path: `${shots}/mock-visitor-light.png`, fullPage: true });
    await page.close();
}

// ---- signed in: every ticket ----------------------------------------------
{
    const page = await open("user=alice");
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
    check("place: the order is in the list with all of it left and nothing to claim", /40 PSI/.test(await orderText(newest)) && /\n0 USD/.test(await orderText(newest)), (await orderText(newest)).replace(/\n/g, " | "));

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
    check("another account's trade changes the order's left and to-claim with no reload", was !== now && !/\n0 USD/.test(now), `${was.replace(/\n/g, " | ")}  ->  ${now.replace(/\n/g, " | ")}`);
    check("and no query was made for it", before.public === after.public && before.personal === after.personal, JSON.stringify(after));

    // claim, then cancel
    const row = page.locator(`#orders .trade-row[data-order="${first}"]:visible`);
    await row.locator('button[data-what="claim"]').click();
    await page.waitForFunction(() => /Claimed/.test(document.querySelector("#yours .trade-ok")?.textContent ?? ""));
    await frame(page);
    const stillThere = await row.count();
    check("claim: paid", stillThere === 0 || /\n0 USD/.test(await orderText(first)));
    const fresh = page.locator(`#orders .trade-row[data-order="${newest}"]:visible`);
    check("claim is not offered where nothing is to claim", await fresh.locator('button[data-what="claim"]').isDisabled());
    const count = await page.locator("#orders .trade-row:visible").count();
    await fresh.locator('button[data-what="cancel"]').click();
    await page.waitForFunction(() => /cancelled/.test(document.querySelector("#yours .trade-ok")?.textContent ?? ""));
    await frame(page);
    check("cancel: the order is gone", (await page.locator(`#orders .trade-row[data-order="${newest}"]:visible`).count()) === 0 && (await page.locator("#orders .trade-row:visible").count()) === count - 1);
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
