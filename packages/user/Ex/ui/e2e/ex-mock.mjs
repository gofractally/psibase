// THE WALK over the mock build (mock-dist/index.html), headless.
//
//   yarn mock && EX_PLAYWRIGHT=<folder> node e2e/ex-mock.mjs
//   EX_ENGINES=chromium,webkit  EX_SIZES=1280x800,390x844  EX_SCHEMES=light,dark  EX_PORT=8898  EX_SHOTS=<folder>
//   EX_FILE=<another build of the page>
//
// ONE THING OF THE MACHINE IT RUNS ON IS TOLD TO IT, and is not guessed:
//   EX_PLAYWRIGHT   the node_modules folder that holds playwright-core
// Not set, or naming nothing that is there, it is said by name and the walk ends.
//
// THE PAGE IS SERVED BY THE WALK ITSELF: it starts serve-file.mjs, which lies beside it (`node serve-file.mjs
// <file> <port>`: the one built file over https at 127.0.0.1, port EX_PORT, with a certificate made for the run
// that the walk's browsers are told to take; nothing is served in the clear), waits for its line "up <port>",
// and stops that server by its own pid when the walk ends. A walk PRESSES ONLY WHAT A PERSON
// CAN SEE: before every press the control must be shown, inside the window,
// on top at its own centre, and (narrow) at least 44 px high and wide.
// After every press nothing is wider than the window.
import { spawn } from "node:child_process";
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { historyAgainst, historyAnswer, readHistory } from "./walk-rules.mjs";

const here = path.dirname(new URL(import.meta.url).pathname);
/** A place of this machine: told, there, or the walk ends saying which is missing. */
const told = (name, what) => {
    const at = process.env[name];
    if (at && fs.existsSync(at)) return at;
    console.error(`ex-mock: ${name} ${at ? `names ${at}, which is not there` : "is not set"}: ${what}`);
    process.exit(2);
};
const require = createRequire(path.join(told("EX_PLAYWRIGHT", "the node_modules folder that holds playwright-core"), path.sep));
const pw = require("playwright-core");
const SERVE = path.join(here, "serve-file.mjs");
const FILE = process.env.EX_FILE ?? path.join(here, "..", "mock-dist", "index.html");
const PORT = Number(process.env.EX_PORT ?? 8898);
const ENGINES = (process.env.EX_ENGINES ?? "chromium,webkit").split(",");
const SIZES = (process.env.EX_SIZES ?? "1280x800,390x844").split(",").map((s) => s.split("x").map(Number));
const SCHEMES = (process.env.EX_SCHEMES ?? "light,dark").split(",");
const SHOTS = process.env.EX_SHOTS ?? "";
const BASE = `https://127.0.0.1:${PORT}/`;
// THE DEVICE'S ZONE: one where neither the hour nor the minute is UTC's. Every time on the page is this device's.
const ZONE = "Asia/Kolkata";

if (!fs.existsSync(FILE)) throw new Error("no mock build: run `yarn mock` first");

let checks = 0;
const fail = (text) => { throw new Error(text); }; // prettier-ignore
const ok = (cond, text) => { checks++; if (!cond) fail(text); }; // prettier-ignore

/** One page of the walk, with the rules of a press. */
function walker(page, narrow) {
    const w = {
        page,
        narrow,
        async overflow(where) {
            const r = await page.evaluate(() => {
                const wide = document.documentElement.scrollWidth, win = window.innerWidth; // prettier-ignore
                const out = [...document.querySelectorAll("button,input,select,summary,a")].filter((e) => {
                    const b = e.getBoundingClientRect();
                    if (!b.width || !b.height || getComputedStyle(e).visibility === "hidden") return false;
                    if (e.closest("dialog:not([open])")) return false;
                    // (the account's row of tabs is a strip a person slides; a tab is brought into the window before it is pressed)
                    if (e.closest(".tabs")) return false;
                    return b.right > win + 0.5 || b.left < -0.5;
                }).map((e) => e.id || e.textContent.trim().slice(0, 30)); // prettier-ignore
                // nothing a person must scroll sideways for: the account's tables and the sheets fit their boxes
                const cut = [...document.querySelectorAll("#acct, dialog[open], #form, #book, #trades")].filter((e) => e.clientWidth > 0 && e.scrollWidth > e.clientWidth + 1).map((e) => `${e.id} ${e.scrollWidth} in ${e.clientWidth}`);
                return { wide, win, out, cut };
            });
            ok(r.cut.length === 0, `${where}: wider than its box: ${r.cut.join(", ")}`);
            ok(r.wide <= r.win, `${where}: the page is ${r.wide} px wide in a window of ${r.win}`);
            ok(r.out.length === 0, `${where}: outside the window: ${r.out.join(", ")}`);
        },
        /** Every control shown is at least 44 px (narrow). */
        async targets(where) {
            if (!narrow) return;
            const small = await page.evaluate(() => {
                const top = document.querySelector("dialog[open]") ?? document;
                return [...top.querySelectorAll("button,input,select,summary,a,tr[tabindex]")].filter((e) => {
                    const b = e.getBoundingClientRect();
                    if (!b.width || !b.height || getComputedStyle(e).visibility === "hidden") return false;
                    if (e.type === "checkbox") { const l = e.closest("label").getBoundingClientRect(); return l.height < 44; } // prettier-ignore
                    return b.height < 43.5 || (e.tagName === "BUTTON" && b.width < 43.5);
                }).map((e) => `${e.id || e.textContent.trim().slice(0, 24)} ${Math.round(e.getBoundingClientRect().width)}x${Math.round(e.getBoundingClientRect().height)}`); // prettier-ignore
            });
            ok(small.length === 0, `${where}: smaller than 44 px: ${small.join("; ")}`);
        },
        /** The control a person would press: shown, in the window, on top, big enough. Returns its centre. */
        async see(selector) {
            const el = page.locator(selector).first();
            ok((await el.count()) > 0, `not there: ${selector}`);
            await el.scrollIntoViewIfNeeded();
            const r = await el.evaluate((e) => {
                const b = e.getBoundingClientRect(), x = b.left + b.width / 2, y = b.top + b.height / 2; // prettier-ignore
                const at = document.elementFromPoint(x, y);
                return { x, y, w: b.width, h: b.height, inside: b.left >= -0.5 && b.top >= -0.5 && b.right <= innerWidth + 0.5 && b.bottom <= innerHeight + 0.5, top: !!at && (e === at || e.contains(at) || (at.closest("label")?.contains(e) ?? false)), off: e.disabled === true, by: at ? `${at.tagName.toLowerCase()}#${at.id}.${at.className}` : "nothing" };
            });
            ok(r.w > 0 && r.h > 0, `not shown: ${selector}`);
            ok(r.inside, `not in the window: ${selector}`);
            ok(r.top, `covered by ${r.by}: ${selector}`);
            ok(!r.off, `switched off: ${selector}`);
            if (narrow && !(await el.evaluate((e) => e.type === "checkbox"))) ok(r.h >= 43.5 && r.w >= 43.5, `smaller than 44 px: ${selector} (${Math.round(r.w)}x${Math.round(r.h)})`);
            return r;
        },
        async press(selector) {
            const r = await w.see(selector);
            await page.mouse.click(r.x, r.y);
            await page.waitForTimeout(60);
            await w.overflow("after " + selector);
        },
        async type(selector, text) {
            const r = await w.see(selector);
            await page.mouse.click(r.x, r.y);
            await page.keyboard.press(process.platform === "darwin" ? "Meta+A" : "Control+A");
            await page.keyboard.press("Backspace");
            if (text) await page.keyboard.type(text);
        },
        async choose(selector, value) {
            await w.see(selector);
            await page.selectOption(selector, value);
        },
        text: (selector) => page.locator(selector).first().innerText(),
        value: (selector) => page.locator(selector).first().inputValue(),
        count: (selector) => page.locator(selector).count(),
        async until(what, test, ms = 4000) {
            const start = Date.now();
            for (;;) {
                if (await test()) return void checks++;
                if (Date.now() - start > ms) fail(`never: ${what}`);
                await page.waitForTimeout(40);
            }
        },
        toast: (text) => w.until(`toast "${text}"`, async () => (await w.count("#toast")) > 0 && (await w.text("#toast")).includes(text)),
        /** Narrow: the section's tab is pressed first. */
        async section(name) {
            if (narrow) await w.press(`#ntabs [data-ntab="${name}"]`);
        },
        async atab(name) {
            await w.section("account");
            await w.press(`#atabs [data-atab="${name}"]`);
        },
        mock: (expr) => page.evaluate(expr),
    };
    return w;
}

async function open(context, query, narrow) {
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    page.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); }); // prettier-ignore
    await page.goto(BASE + "?" + query);
    await page.waitForSelector("#strip #pair");
    const w = walker(page, narrow);
    w.errors = errors;
    await w.overflow("at the start");
    return w;
}
const done = async (w, name) => {
    ok(w.errors.length === 0, `${name}: errors on the page: ${w.errors.join(" | ")}`);
    if (SHOTS) await w.page.screenshot({ path: path.join(SHOTS, name.replace(/[^a-z0-9]+/gi, "-") + ".png"), fullPage: true });
    await w.page.close();
};
/** A picture of THE WINDOW as it is at this point of a walk (not the whole page): what a person sees then. */
const shot = async (w, name) => {
    if (SHOTS) await w.page.screenshot({ path: path.join(SHOTS, name.replace(/[^a-z0-9]+/gi, "-") + ".png") });
};
const num = (text) => Number(text.replace(/[^0-9.]/g, ""));

// ----------------------------------------------------------------- stage 1
async function stage1(context, narrow, scheme, tag) {
    const w = await open(context, `tick=off&scheme=${scheme}`, narrow);
    const { page } = w;

    // the person's setting decides the colours, not the device
    ok((await page.evaluate(() => document.documentElement.dataset.scheme)) === scheme, "the scheme is not the person's setting");
    const bg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    const lum = bg.match(/\d+/g).slice(0, 3).reduce((s, v) => s + Number(v), 0);
    ok(scheme === "dark" ? lum < 200 : lum > 560, `${scheme}: the page's background is ${bg}`);

    ok((await w.text("#pair")) === "BTC/USD", "the first market is not BTC/USD");
    ok((await w.text("#live")).includes("Live"), "not marked Live");
    ok(/Today/.test(await w.text("#strip")) && /^(▲ \+|▼ -?)\d+\.\d\d%$/.test((await w.text("#chg")).trim()), "the change since 00:00 UTC is not shown as Today");
    // stage 2 is off: none of it is on the page
    for (const s of ["#modes", "#marginbox", '[data-atab="lending"]', '[data-atab="positions"]', "#kind option[value=LEND]"]) ok((await w.count(s)) === 0, `stage 2 is off but ${s} is on the page`);
    ok(!(await w.text(".types")).includes("Stop"), "stage 2 is off but Stop is offered");
    ok(!(await w.text("#mode")).includes("Rate"), "stage 2 is off but the Rate chart is offered");
    await w.targets("the first view");

    // ---- the charts
    await w.section("chart");
    ok((await w.count("#plot svg")) === 1, "no price chart");
    ok((await w.text("#ohlc")).includes("O"), "no figures over the price chart");
    // TIMES ARE THE DEVICE'S (it is five and a half hours ahead of UTC, ZONE below): an hour's candle begins at half
    // past, and the axis says so; the tape's times are the device's hours; and no zone is named outside Details.
    const axis = (await page.locator("#plot svg text").allTextContents()).filter((t) => t.includes(":"));
    ok(axis.length > 1 && axis.every((t) => /^\d{1,2}:30\s[AP]M$/.test(t)), `the chart's hours are not the device's: ${axis.join(" | ")}`);
    await w.section("trades");
    const tape = await page.locator("#traderows .tr span:last-child").allInnerTexts();
    // (the dummy's clock starts 17 Dec 2026 14:30 UTC, 8 in the evening on this device: its last trades are of that evening)
    ok(tape.length > 3 && tape.every((t) => /^[5-8]:\d\d:\d\d\sPM$/.test(t)), `the tape's times are not the device's: ${tape.slice(0, 4).join(" | ")}`);
    const zoned = await page.evaluate(() => [...document.querySelectorAll("body *")].filter((e) => !e.closest("#details, script, style")).flatMap((e) => [...[...e.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent), e.getAttribute("title") ?? ""]).filter((t) => /UTC|GMT/.test(t)));
    ok(zoned.length === 0, `a zone is named: ${zoned.join(" | ")}`);
    ok(/^Since Dec 17, 5:30\sAM$/.test(await page.getAttribute("#today", "title")), `the day's start is not said in the device's time: ${await page.getAttribute("#today", "title")}`);
    await w.section("chart");
    await w.press("#ivals button:nth-child(6)");
    await w.until("the 1d candles", async () => (await w.count("#plot svg")) === 1);
    await w.press("#mode button:nth-child(2)");
    await w.until("the depth chart", async () => (await w.text("#ohlc")).includes("Pool") && (await w.text("#ohlc")).includes("Orders"));
    ok((await w.count("#zooms button")) === 6, "the depth chart's six zooms are not there");
    await w.press("#zooms button:nth-child(4)");
    ok((await page.getAttribute("#zooms button:nth-child(4)", "aria-pressed")) === "true", "the zoom pressed is not the zoom shown");
    await w.press("#mode button:nth-child(3)");
    await w.until("the pool chart", async () => (await w.count("#plot svg")) === 1 && (await w.count("#punit button")) === 2);
    await w.press("#punit button:nth-child(2)");
    await w.press("#mode button:nth-child(1)");
    await w.targets("the chart");

    // ---- the market picker
    await w.press("#pick");
    ok((await w.count("#picker [data-mk]")) === 4, "the picker does not list four markets");
    ok((await w.text("#picker")).includes("Side pool of BTC/USD"), "the side pool is not named as one");
    await w.targets("the picker");
    await w.press('#picker [data-mk="2"]');
    await w.until("ETH/USD shown", async () => (await w.text("#pair")) === "ETH/USD");
    await w.press("#pick");
    await w.press('#picker [data-mk="1"]');
    await w.until("BTC/USD shown", async () => (await w.text("#pair")) === "BTC/USD");

    // ---- a price picked in the book goes into the form
    await w.section("book");
    const level = num(await w.text("#bids .lv:nth-child(3) span:first-of-type"));
    await w.press("#bids .lv:nth-child(3)");
    if (narrow) ok((await page.getAttribute("#app", "data-ntab")) === "order", "a price picked in the book does not open the order form");
    ok(Math.abs(Number(await w.value("#price")) - level) < 0.01, `the price picked (${level}) is not in the form (${await w.value("#price")})`);

    // ---- the order form: any price may be typed; it is never sent back
    await w.section("order");
    await w.type("#price", "63,900.12345678x9");
    ok((await w.value("#price")) === "63900.1234", `what was typed became "${await w.value("#price")}", not 63900.1234`);
    // 63900.1234 USD a BTC is 6.39001234 quote atoms a base atom: back from it on the grid is 817 * 2^-7 = 6.3828125
    await w.until("rests at 63,828.125", async () => (await w.count("#rests")) > 0 && (await w.text("#rests")) === "63,828.125");
    await w.type("#amount", "0.01");
    await w.until("you pay 638.2813 USD", async () => (await w.text("#est")).startsWith("638.2813"));
    ok((await w.value("#total")) !== "", "the total does not follow the amount");
    // the smallest order: one grid position at this price is ceil(10^8 / 817) = 122400 atoms
    await w.type("#amount", "0.001");
    await w.until("the minimum is said", async () => (await w.text("#msg")) === "Minimum 0.001224 BTC at this price");
    const before = (await w.count("#n-orders")) ? Number(await w.text("#n-orders")) : 0;
    await w.press("#go");
    await page.waitForTimeout(400);
    ok(Number(await w.text("#n-orders")) === before, "an order under the minimum was placed");
    // expiration: "Until cancelled" is what is chosen to begin with
    ok((await w.value("#expires")) === "none" && (await page.locator("#expires option:checked").innerText()) === "Until cancelled", "Until cancelled is not preselected");
    ok((await page.locator("#kind option").allInnerTexts()).join("|") === "Standard|Post only", "the order kinds are not Standard and Post only");
    await w.press("#kindinfo");
    ok((await w.count("#kindpop div")) === 2 && (await w.text("#kindpop")).includes("Only waits"), "the (i) does not say what the kinds are");
    await w.choose("#expires", "86400");
    await w.type("#amount", "0.01");
    await w.press("#go");
    await w.toast("Order placed");
    await w.until("one more open order", async () => Number(await w.text("#n-orders")) === before + 1);
    // post only at a price that would trade now is not placed
    await w.choose("#kind", "POST_ONLY");
    await w.type("#price", "70000");
    await w.type("#amount", "0.01");
    await w.press("#go");
    await w.until("post only refused", async () => (await w.text("#msg")) === "This price would trade now");
    await w.choose("#kind", "STANDARD");
    await w.targets("the limit form");

    // ---- a market order: fill what fits, unless ticked
    await w.press(".types button:nth-child(2)");
    ok((await w.count("#f-price")) === 0 && Number(await w.value("#worst")) > 64000, "a market order has no worst price filled in");
    ok(/^[\d,.]+ now$/.test(await w.text("#reach")), `"One order reaches to <price> now" is not shown: ${await w.text("#reach")}`);
    ok(!(await page.isChecked("#whole")), "All or nothing is ticked to begin with");
    // more than the worst price allows (here: just over the pool's price, under the best offer): what fits is filled and the rest returned ...
    await w.type("#worst", "64,010");
    ok((await w.value("#worst")) === "64010", "the worst price typed is not kept as typed");
    await w.type("#amount", "0.3");
    await w.until("a part is returned", async () => (await w.count("#returned")) > 0);
    const back = num(await w.text("#returned"));
    ok(back > 0.25 && back < 0.3, `returned ${back} of 0.3`);
    // ... and ticked "All or nothing" it is refused whole
    await w.press("#whole");
    ok(await page.isChecked("#whole"), "the tick did not take");
    await w.press("#go");
    await w.until("all or nothing refused", async () => (await w.text("#msg")).startsWith("Not filled:"));
    await w.press("#whole");
    await w.type("#worst", "64400");
    await w.type("#amount", "0.05");
    await w.until("an average price", async () => num(await w.text("#avg")) > 64000 && (await w.count("#returned")) === 0);
    await w.targets("the market form");
    await w.press("#go");
    await w.toast("Bought 0.05 BTC");
    // the market minimum: a sale under the exchange's least (0.0001 BTC) is told its figure while it is typed, and a press sends nothing
    await w.press(".sides .s");
    await w.type("#amount", "0.00005");
    await w.until("the market minimum is said", async () => (await w.text("#msg")) === "Minimum 0.0001 BTC");
    await w.press("#go");
    await w.until("the press is answered", async () => !(await page.isDisabled("#go")));
    ok((await w.text("#msg")) === "Minimum 0.0001 BTC" && ((await w.count("#toast")) === 0 || !(await w.text("#toast")).startsWith("Sold")), "a sale under the market minimum was sent");
    await w.press(".sides .b");
    await w.press(".types button:nth-child(1)");

    // keys alone reach the form's controls
    await w.type("#price", "64000");
    const reached = [];
    for (let i = 0; i < 12; i++) {
        await page.keyboard.press(context.browser().browserType().name() === "webkit" ? "Alt+Tab" : "Tab");
        reached.push(await page.evaluate(() => document.activeElement?.id || document.activeElement?.textContent?.trim().slice(0, 12)));
    }
    ok(reached.includes("amount") && reached.includes("go") && reached.includes("kind") && reached.includes("expires"), `the keys reach only: ${reached.join(", ")}`);

    // ---- open orders
    await w.atab("orders");
    await w.targets("open orders");
    ok((await w.text("#acct")).includes("cancels at"), 'an order with a time does not say "cancels at"');
    const rows = await w.count("#acct tr[data-mark]");
    await w.press("#acct tr[data-mark]:first-of-type [data-cancel]");
    await w.toast("Order cancelled");
    await w.until("one order fewer", async () => (await w.count("#acct tr[data-mark]")) === rows - 1);
    await w.press(narrow ? "#acct [data-collect-n]" : "#acct [data-collect]");
    await w.toast("Collected");
    await w.until("nothing left to collect", async () => (await w.count("#acct [data-collect]")) === 0);
    // an order's time is changed where it is shown: in its column, or (narrow) on the line under the market's name
    const when = narrow ? '#acct [data-expires-n="9101"]' : '#acct [data-expires="9101"]';
    ok((await w.text(when)) === "Until cancelled", "an order with no time does not say Until cancelled");
    await w.press(when);
    ok((await w.value("#e-expires")) === "none", "the sheet does not start from the order's own time");
    await w.targets("the time sheet");
    await w.choose("#e-expires", "3600");
    await w.press("#ok");
    await w.toast("Time set");
    // (an hour from the dummy's start: 9 in the evening on this device)
    await w.until("the row says when, in the device's time", async () => /^cancels at\sDec\s17,\s9:0\d\sPM/.test(await w.text(when)));
    // marked, it is shown on the depth chart
    await w.press('#acct tr[data-mark="9101"] td:nth-child(3)');
    await w.until("the depth chart", async () => (await page.getAttribute("#mode button:nth-child(2)", "aria-pressed")) === "true");
    if (narrow) ok((await page.getAttribute("#app", "data-ntab")) === "chart", "a marked order does not show the chart");

    // ---- balances: deposit and withdraw
    await w.atab("balances");
    await w.targets("balances");
    const avail = async (t) => num(await w.text(`#acct tr[data-token="${t}"] [data-available]`));
    const usd = await avail(2);
    await w.press('#acct tr[data-token="2"] [data-fund="deposit"]');
    ok((await w.count("#d-side")) === 0, "stage 2 is off but a deposit asks Spot or Margin");
    await w.targets("the deposit sheet");
    await w.type("#d-amt", "1,000.5");
    ok((await w.value("#d-amt")) === "1000.5", "the amount typed is not made a number");
    await w.press("#ok");
    await w.toast("Deposited");
    await w.until("1,000.5 USD more", async () => Math.abs((await avail(2)) - usd - 1000.5) < 0.01);
    await w.press('#acct tr[data-token="2"] [data-fund="withdraw"]');
    await w.press("#d-max");
    ok(Math.abs(Number(await w.value("#d-amt")) - (usd + 1000.5)) < 0.01, "the line that says how much there is does not fill the field");
    await w.type("#d-amt", "500");
    await w.press("#ok");
    await w.toast("Withdrawn");
    await w.until("500 USD fewer", async () => Math.abs((await avail(2)) - usd - 500.5) < 0.01);
    ok((await w.count("#acct tr[data-share]")) >= 1, "pool shares are not among the balances");

    // ---- history: the newest rows live, older pages asked for once and kept
    await w.atab("history");
    const hist = () => w.count("#acct tr[data-seq]");
    ok((await hist()) >= 25, "fewer than a page of history");
    // first the person's resting orders (what rests, what is to collect), above the lines; what was collected above
    // is a line that names its order
    ok((await w.count("#hresting tr[data-resting]")) >= 1, "the history does not begin with the resting orders");
    ok(await page.evaluate(() => document.querySelector("#hresting").getBoundingClientRect().bottom <= document.querySelector("#hlines").getBoundingClientRect().top), "the resting orders are not above the lines");
    ok(/^#\d+$/.test(await w.text('#hlines tr[data-what="PAYOUT"] [data-order]')), "a payout's line does not name its order");
    // THE NODE WALK'S READER AND RULE (walk-rules.mjs `readHistory`, `historyAgainst`: ex-walk.mjs compares a node's
    // lines with the model by them) ARE HELD TO THIS PAGE: every line the page has drawn, read by that reader, is the
    // line the page was given, by that rule: what it is, its order, its amount to the atom, and, where this window
    // shows them, its market, a trade's price and its fee (narrow, those three are in the page and not shown).
    const drawn = await page.locator("#acct").evaluate(readHistory);
    const given = await page.evaluate((count) => {
        const now = (live) => {
            let got;
            live((answer) => (got = answer))();
            return got;
        };
        const markets = new Map(now(exMock.markets(100, null)).map((m) => [m.id, m]));
        return now(exMock.history(null, null, null, 100, null)).slice(0, count).map((e) => {
            const m = e.market === null ? null : markets.get(e.market);
            return { what: e.what, side: e.side, order: e.order === null ? null : String(e.order), base: String(e.base ?? 0n), quote: String(e.quote ?? 0n), fee: String(e.fee ?? 0n), of: m ? { pair: `${m.base.name}/${m.quote.name}`, base: [m.base.name, m.base.precision], quote: [m.quote.name, m.quote.precision] } : null };
        });
    }, drawn.lines.length);
    ok(drawn.lines.length === (await hist()) && given.length === drawn.lines.length, `the reader found ${drawn.lines.length} lines of the ${await hist()} drawn; the page was given ${given.length} or more`);
    ok(drawn.lines.every((l) => l.cells.length === 6 && l.cells[1].shown && l.cells[3].shown && [2, 4, 5].every((k) => l.cells[k].shown === !narrow)), "a line's words or amount are not shown, or its market, price and fee are shown narrow (or not shown wide)");
    const wanted = given.filter((e) => ["FILL", "PAYOUT", "ENTER", "EXIT"].includes(e.what)).map((e) => {
        const base = BigInt(e.base), quote = BigInt(e.quote); // prettier-ignore
        if (e.what === "FILL") return { what: "FILL", says: e.side === "SELL" ? "Sold" : "Bought", base, quote, price: Number(quote) / 10 ** e.of.quote[1] / (Number(base) / 10 ** e.of.base[1]), fee: [BigInt(e.fee), e.side === "SELL" ? "base" : "quote"], of: e.of };
        if (e.what === "PAYOUT") return { what: "PAYOUT", says: e.order === null ? "Cancelled orders paid out" : "Order paid out", order: e.order, base, quote, of: e.of };
        return { what: e.what, says: e.what === "ENTER" ? "Enter pool" : "Exit pool", base, quote, of: e.of };
    });
    const against = historyAgainst(drawn.lines, wanted, null);
    ok(against.wrong.length === 0 && against.compared === wanted.length && against.compared >= 20 && against.others === given.length - wanted.length, `the history the page drew is not what it was given, by the node walk's rule (${against.compared} of ${wanted.length} lines compared): ${against.wrong.slice(0, 3).join("; ")}`);
    ok(["FILL", "PAYOUT"].every((kind) => wanted.some((e) => e.what === kind)) && given.some((e) => e.what === "DEPOSIT" || e.what === "WITHDRAW"), `the lines compared lack a trade, a payout or a transfer of the wallet's: ${[...new Set(given.map((e) => e.what))].join(", ")}`);
    // (The orders that rest, as that reader finds them: each with its side and what is left where this window shows them.)
    ok(drawn.resting.length === (await w.count("#hresting tr[data-resting]")) && drawn.resting.every((r) => r.cells.length === 5 && r.cells[3].shown && /^[\d,.]+ \S+$/.test(r.cells[3].text) && r.cells[4].shown && r.cells[1].shown === !narrow && [r.cells[0], r.cells[1]].some((c) => c.shown && /(^| )(Buy|Sell)$/.test(c.text))), `the resting orders as the reader finds them: ${JSON.stringify(drawn.resting.slice(0, 2))}`);
    ok((await w.mock("exMock.asked.history.length")) === 0, "an older page was asked for before More");
    const shown = await hist();
    await w.press("#morehistory");
    await w.until("a page more", async () => (await hist()) === shown + 25);
    ok((await w.mock("exMock.asked.history.length")) === 1, "More asked more than once");
    await w.atab("balances");
    await w.atab("history");
    await w.until("the page is shown again", async () => (await hist()) >= shown + 25);
    ok((await w.mock("exMock.asked.history.length")) === 1, "a final page shown again was asked for again");
    await w.press("#morehistory");
    await w.until("another page", async () => (await hist()) === shown + 50);
    ok((await w.mock("exMock.asked.history.length")) === 2, "the next page was not asked for once");
    await w.targets("history");

    // ---- the pool: enter with one token, exit, sell shares
    await w.atab("pool");
    await w.until("the pool chart", async () => (await w.count("#poolchart svg")) === 1);
    await w.targets("the pool");
    const shares = async () => num((await w.text("#myshares")).split("·")[0]);
    const s0 = await shares();
    await w.press('[data-pool="join"]');
    await w.targets("the enter sheet");
    await w.type("#p-base", "0.1");
    await w.until("the entry's preview", async () => (await w.count("#p-conv")) > 0 && /^about 0\.0\d+ BTC$/.test(await w.text("#p-conv")) && /^0\.0\d+ shares$/.test(await w.text("#p-shares")));
    const get = num(await w.text("#p-shares"));
    ok(num(await w.text("#p-least")) < get && num(await w.text("#p-least")) > get * 0.99, "the least shares accepted is not just under the preview");
    await w.press("#ok");
    await w.toast("Entered pool");
    await w.until("more shares", async () => Math.abs((await shares()) - s0 - get) < 0.0002);
    // both tokens, more than the balance: refused in a person's words
    await w.press('[data-pool="join"]');
    await w.type("#p-base", "0.1");
    await w.type("#p-quote", "9999999");
    await w.press("#ok");
    await w.until("too much is refused", async () => (await w.text("#dmsg")) === "Not enough balance");
    await w.press("dialog .foot .ghost");
    await w.press('[data-pool="leave"]');
    await w.type("#x-amt", "1");
    ok(/BTC \+ .* USD/.test(await w.text("#x-out")), "the exit does not say what comes out");
    await w.press("#ok");
    await w.toast("Exited pool");
    await w.until("one share fewer", async () => Math.abs((await shares()) - (s0 + get - 1)) < 0.0002);
    // the entry and the exit are lines of the history, each with what was pooled of both tokens
    await w.atab("history");
    await w.until("the pool's lines", async () => (await w.count('#hlines tr[data-what="EXIT"]')) > 0 && (await w.count('#hlines tr[data-what="ENTER"]')) > 0);
    for (const [what, word] of [["ENTER", "Enter pool"], ["EXIT", "Exit pool"]]) {
        const cells = await page.locator(`#hlines tr[data-what="${what}"]`).first().locator("td").allInnerTexts();
        ok(cells[1] === word && /^[\d,.]+ BTC \+ [\d,.]+ USD$/.test(cells[3]), `the history's ${word} line says "${cells[1]}", "${cells[3]}"`);
    }
    await w.atab("pool");
    // BTC/USD's shares have a market: they can be sold now
    ok((await w.count('[data-pool="market"]')) === 0, "a market for these shares exists, yet making one is offered");
    await w.press('[data-pool="sell"]');
    await w.type("#s-amt", "0.5");
    await w.until("the sale's preview", async () => (await w.text("#s-get")).startsWith("≈"));
    await w.press("#ok");
    await w.toast("Sold");
    await w.until("the shares' market", async () => (await w.text("#pair")) === "BTC/USD Pool/USD");

    // ETH/USD's shares have none: one can be made, by anybody
    await w.press("#pick");
    await w.press('#picker [data-mk="2"]');
    await w.atab("pool");
    await w.press('[data-pool="join"]');
    await w.type("#p-quote", "8000"); // (8,000 USD: more than one share is entered for)
    await w.until("the entry's preview", async () => /shares$/.test(await w.text("#p-shares")) && (await w.text("#p-conv")).endsWith("USD"));
    await w.press("#ok");
    await w.toast("Entered pool");
    ok((await w.count('[data-pool="sell"]')) === 0, "no market for these shares, yet selling them is offered");
    await w.press('[data-pool="market"]');
    await w.targets("the new market sheet");
    ok(await page.isDisabled("#m-base"), "the share token is not the market's token");
    await w.type("#m-fee", "25");
    ok((await w.value("#m-fee")) === "10.00", "a fee over the most allowed is not set back");
    await w.type("#m-fee", "0.3");
    await w.press("#m-bmax");
    await w.type("#m-q", "900");
    await w.press("#ok");
    await w.toast("Market created");
    await w.until("the new market is shown", async () => (await w.text("#pair")) === "ETH/USD Pool/USD" && (await w.text("#feestat")) === "0.30%");
    await w.press("#pick");
    ok((await w.count("#picker [data-mk]")) === 5, "the new market is not in the picker");
    await w.press("#newmk");
    ok((await w.text("dialog h3")) === "New market" && !(await page.isDisabled("#m-base")), "New market does not open");
    await w.press("#ok");
    await w.until("nothing typed is refused", async () => (await w.text("#dmsg")) !== "");
    await w.press("dialog .foot .ghost");
    ok((await w.count("dialog")) === 0, "Cancel does not close the sheet");

    // ---- details: the one place for the plumbing
    await w.section("chart");
    await w.press("#details summary");
    const details = await w.text("#detailtext");
    ok(details.includes("market 5") && details.includes("while this app is open on one of your devices"), "Details does not say the plumbing");
    const body = await page.evaluate(() => [...document.querySelectorAll("#app > .panel:not(#details)")].map((e) => e.textContent).join(" "));
    for (const word of ["atoms", "ppm", "plugin", "(m, x)", "block "]) ok(!body.includes(word), `"${word}" is said outside Details`);
    await done(w, `${tag} stage1`);
}

// ------------------------------------------------- states a press does not reach
async function states(context, narrow, tag) {
    // nobody signed in
    let w = await open(context, "tick=off&show=signedout", narrow);
    await w.section("order");
    ok((await w.text("#go")) === "Sign in", "signed out, the form does not offer Sign in");
    await w.press("#go");
    await w.until("signed in", async () => (await w.text("#go")) === "Buy BTC");
    await done(w, `${tag} signedout`);

    // nothing at the exchange yet
    w = await open(context, "tick=off&show=empty", narrow);
    await w.section("order");
    ok((await w.text("#go")) === "Deposit", "with nothing held the form does not offer Deposit");
    await w.press("#go");
    ok((await w.text("dialog h3")) === "Deposit USD", "Deposit does not open the deposit sheet");
    await w.press("dialog .foot .ghost");
    await w.atab("orders");
    ok((await w.text("#acct")).includes("No open orders"), "no orders is not said");
    // THE NODE WALK'S SIGN THAT A PERSON'S PANELS HAVE DRAWN (walk-rules.mjs `historyAnswer`: ex-walk.mjs looks at a new
    // person's account only after it) IS HELD TO THIS PAGE. With nothing held, the History says so, of an answer.
    const answer = async (v) => historyAnswer(await v.page.locator("#acct").evaluate(readHistory), (await v.count("#acct .empty")) ? await v.text("#acct .empty") : "");
    await w.atab("history");
    await w.until("the History's own words for none", async () => (await answer(w)) === "No history yet");
    await done(w, `${tag} empty`);
    // WHILE THE HISTORY'S ANSWER IS STILL OUT it says nothing of itself, and the walk's sign is not given. (Of the three
    // panels only the History can be shown so here: the mock answers the balances and the orders at once.)
    w = await open(context, "tick=off&show=waiting", narrow);
    await w.atab("history");
    await w.until("the History's panel, with no line", async () => (await w.count("#acct .empty")) === 1 && (await w.count("#acct tr[data-seq]")) === 0);
    ok((await answer(w)) === undefined, `with its answer still out the History says "${await w.text("#acct .empty")}", and the node walk would take the page for drawn`);
    await done(w, `${tag} waiting`);

    // not live, and at the order limit
    w = await open(context, "tick=off&show=busy", narrow);
    ok((await w.text("#live")).includes("Not live"), "a picture that is not live is not marked");
    await w.atab("orders");
    ok((await w.text("#n-orders")) === "256 / 256", "the order limit is not shown");
    await w.section("order");
    ok((await w.text("#go")) === "Order limit reached" && (await w.page.isDisabled("#go")), "at the limit an order can still be sent");
    // Refresh is the person's own press: the picture is read again, once. It is still not live (that is the node's to say).
    await w.press("#refresh");
    await w.page.waitForTimeout(200);
    ok((await w.text("#live")).includes("Not live") && (await w.count("#refresh")) === 1, "a press of Refresh made the view call itself live");
    await done(w, `${tag} busy`);

    // HELD BY THE HOST (the supervisor's host holds this app's updates until the person's next action here, and says
    // so): Not live, with the host's own words where the badge is, inside the window. Refresh is that next action:
    // the view is live again, and the words and the button are gone. (The words are the mock's: hooks-dummy.ts.)
    w = await open(context, "tick=off&show=held", narrow);
    ok((await w.text("#live .badge")).trim() === "Not live", "a view the host holds is not marked Not live");
    const why = await w.page.evaluate(() => {
        const e = document.querySelector("#live #whynot");
        if (!e) return { text: "", inside: false };
        const b = e.getBoundingClientRect();
        return { text: e.textContent, inside: b.width > 0 && b.height > 0 && b.left >= -0.5 && b.top >= -0.5 && b.right <= innerWidth + 0.5 && b.bottom <= innerHeight + 0.5 };
    });
    ok(why.text === "updates are on hold until your next action here" && why.inside, `the host's reason is not said, in the window, where the badge is: "${why.text}"`);
    await w.press("#refresh");
    await w.until("live again after the person's press, with the reason and Refresh gone", async () => (await w.text("#live")).trim() === "Live" && (await w.count("#whynot")) === 0 && (await w.count("#refresh")) === 0);
    await done(w, `${tag} held`);

    // An order's time comes. The permission is each order's own: the one that has it is cancelled by the app,
    // the one whose permission the person withdrew asks, and nothing is sent for it.
    w = await open(context, "tick=off&show=expiring", narrow);
    await w.atab("orders");
    ok((await w.count("#acct tr[data-mark]")) === 4, "four orders to begin with");
    await w.until("the order with the permission is cancelled at its time", async () => (await w.count('#acct tr[data-mark="9107"]')) === 0, 9000);
    await w.until("the order without it asks", async () => ((await w.text('#acct tr[data-mark="9101"]')).match(/Expired: cancel\?/g) ?? []).length >= 1, 9000);
    ok((await w.count("#acct tr[data-mark]")) === 3, "an order was cancelled without its permission");
    await w.press('#acct tr[data-mark="9101"] [data-cancel]');
    await w.until("the one pressed is cancelled", async () => (await w.count("#acct tr[data-mark]")) === 2);
    ok((await w.count('#acct tr[data-mark="9102"]')) === 1 && (await w.count('#acct tr[data-mark="9110"]')) === 1, "the wrong orders were cancelled");
    await done(w, `${tag} expiring`);

    // The history while the person's last action is not in it yet: marked, and never as if it were all; the person's
    // press reads it. In each scheme: the picture "history not live" is the window WHILE the mark stands, and the one
    // "history behind" is the whole page at the end, on the History tab, after the presses.
    for (const scheme of SCHEMES) {
        w = await open(context, `tick=off&index=behind&scheme=${scheme}`, narrow);
        await w.section("order");
        await w.press(".types button:nth-child(2)");
        await w.type("#amount", "0.01");
        await w.press("#go");
        await w.toast("Bought");
        await w.atab("history");
        const newest = () => w.page.locator("#hlines tbody tr").first().getAttribute("data-seq");
        const was = await newest();
        ok((await w.text("#acct #notlive .badge")) === "Not live", "a history that may lack the person's last action is not marked");
        // (The mark and its press are in the window together with the tab just pressed and the head of the list they
        // are about: a person on the History tab sees both without looking for them.)
        await w.see("#acct #reread");
        const unseen = await w.page.evaluate(() => ["#atabs [data-atab=history]", "#acct #notlive .badge", "#acct #reread", "#acct #hresting thead"].filter((s) => { const b = document.querySelector(s).getBoundingClientRect(); return !(b.width > 0 && b.top >= 0 && b.bottom <= innerHeight && b.left >= 0 && b.right <= innerWidth); })); // prettier-ignore
        ok(unseen.length === 0, `not in the window with the mark: ${unseen.join(", ")}`);
        await shot(w, `${tag} history not live ${scheme}`);
        await w.press("#acct #reread");
        await w.until("the trade's line", async () => (await w.count("#acct #notlive")) === 0 && (await newest()) !== was);
        ok((await w.text("#hlines tbody tr:first-child")).includes("Bought"), "the line read is not the trade");
        // All her orders in the market cancelled in one: ONE line of what they paid, which names no order.
        await w.atab("orders");
        await w.press("#cancelall");
        await w.toast("Orders cancelled");
        await w.atab("history");
        await w.press("#acct #reread");
        await w.until("the cancel's line", async () => (await w.text("#hlines tbody tr:first-child")).includes("Cancelled orders paid out"));
        ok((await w.count("#hlines tbody tr:first-child [data-order]")) === 0, "the line of a cancel-all names an order");
        await w.overflow("the history with the cancel's line");
        await done(w, `${tag} history behind ${scheme}`);
    }
}

// ----------------------------------------------------------------- stage 2
async function stage2(context, narrow, tag) {
    const w = await open(context, "tick=off&stage2=on&show=position", narrow);
    const { page } = w;
    await w.section("order");
    ok((await w.count("#modes button")) === 2, "stage 2 is on but Spot / Margin is not offered");
    ok((await page.locator("#kind option").allInnerTexts()).join("|") === "Standard|Post only|Lend", "stage 2 is on but Lend is not offered");
    ok((await w.text(".types")).includes("Stop"), "stage 2 is on but Stop is not offered");
    await w.targets("the form with stage 2");
    // a lend order says whether it would earn where it rests
    await w.choose("#kind", "LEND");
    await w.type("#amount", "0.01");
    await w.until("earning or not is said", async () => (await w.count("#lendchip [data-earning]")) === 1);
    await w.choose("#kind", "STANDARD");
    // a stop
    await w.press(".types button:nth-child(3)");
    ok((await w.text("#l-price")) === "Trigger price", "a stop has no trigger price");
    await w.press(".sides .s");
    await w.type("#price", "60000");
    await w.type("#amount", "0.02");
    await w.press("#go");
    await w.toast("Stop placed");
    await w.atab("orders");
    await w.until("two stops", async () => (await w.count("#acct tr[data-stop]")) === 2);
    await w.press("#acct tr[data-stop]:first-of-type [data-cstop]");
    await w.until("one stop", async () => (await w.count("#acct tr[data-stop] [data-cstop]")) === 1);
    // margin
    await w.section("order");
    await w.press(".types button:nth-child(1)");
    await w.press("#modes button:nth-child(2)");
    await w.until("the margin figures", async () => (await w.count("#r-borrow")) === 1 && (await w.count("#r-ratio")) === 1 && (await w.count("#r-line")) === 1);
    ok((await w.count("#marginbox")) === 1 && (await w.count("#ratebox")) === 1, "the strip does not show the margin and the borrow rate");
    await w.atab("positions");
    ok((await w.text("#acct")).includes("Borrowed") && (await w.count("#closepos")) === 1, "the position is not shown");
    await w.targets("positions");
    await w.atab("lending");
    ok((await w.count("#acct [data-earning]")) >= 1, "lending orders are not shown");
    await w.targets("lending");
    await w.press("#acct [data-edit]");
    ok((await w.text("dialog h3")).startsWith("Edit "), "a lending order's edit does not open");
    await w.press("dialog .foot .ghost");
    // deposit and withdraw say where to and where from; a transfer between the two
    await w.atab("balances");
    await w.press('#acct tr[data-token="2"] [data-fund="deposit"]');
    ok((await w.text("#d-side")) === "To SpotTo Margin" || (await w.text("#d-side")).replace(/\s+/g, "") === "ToSpotToMargin", "a deposit does not ask Spot or Margin");
    await w.targets("the deposit sheet with stage 2");
    await w.press('#d-side [data-v="MARGIN"]');
    await w.type("#d-amt", "100");
    await w.press("#ok");
    await w.toast("Deposited");
    await w.press('#acct tr[data-token="2"] [data-fund="withdraw"]');
    await w.press('#d-side [data-v="MARGIN"]');
    ok((await w.text(".sum")).length > 0 && (await w.text("dialog .sum")).includes("Can leave Margin"), "a withdrawal from Margin does not say what can leave");
    await w.press("dialog .foot .ghost");
    // (on a narrow page too: nothing a person can do on a wide one is missing)
    await w.press('#acct tr[data-token="2"] [data-transfer]');
    await w.targets("the transfer sheet");
    await w.press('#t-dir [data-v="out"]');
    ok((await w.text("dialog .sum")).includes("Can move"), "a transfer out of Margin does not say what can move");
    await w.press("#t-max");
    await w.press("#ok");
    await w.toast("Transferred");
    await w.section("chart");
    await w.press("#mode button:nth-child(3)");
    await w.until("the rate chart", async () => (await w.text("#mode button:nth-child(3)")) === "Rate" && (await w.count("#plot svg")) === 1 && (await w.count("#rtok button")) === 2);
    await done(w, `${tag} stage2`);
}

// ----------------------------------------------- a network with no market yet
/** THE FIRST MARKET, made from the page by a person who has two tokens in the wallet and nothing at the exchange. */
async function firstMarket(context, narrow, tag) {
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    page.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); }); // prettier-ignore
    await page.goto(BASE + "?tick=off&markets=none&show=nowallet");
    await page.waitForSelector("#firstmarket");
    const w = walker(page, narrow);
    w.errors = errors;
    await w.overflow("at the start");
    let presses = 0;
    const press = async (selector) => (presses++, await w.press(selector));
    const shown = async (selector) => (await page.locator(selector).evaluateAll((all) => all.filter((e) => e.getBoundingClientRect().width > 0).length));
    ok((await w.text("#nomarkets")).replace(/\s+/g, " ").trim() === "No markets New market", "a network with no market does not say so with the one thing to do");
    ok((await shown("main button")) === 1, "more than one thing to do is offered on a network with no market");
    await press("#firstmarket");
    await w.targets("the new market sheet, the wallet not shown");
    // Nothing at the exchange and the wallet not shown: one thing to do.
    ok((await w.text("dialog h3")) === "New market" && (await w.text("#ok")) === "Show wallet", "with the wallet not shown the sheet does not offer to show it");
    ok((await shown("dialog .primary")) === 1 && (await w.count("#m-b")) === 0 && (await page.isDisabled("#m-base")), "more than the one thing to do is offered");
    await press("#ok");
    await w.until("the person's tokens, as the wallet lists them", async () => (await w.text("#ok")) === "Create" && (await w.count("#m-base option")) === 3);
    await w.targets("the new market sheet");
    ok((await w.value("#m-base")) === "1" && (await w.value("#m-quote")) === "2", "the first two of the person's tokens are not the ones chosen");
    ok((await w.text("#m-bmax")) === "50,000 PSI" && (await w.text("#m-qmax")) === "82,000 USD", `what there is of each is not what is in the wallet: ${await w.text("#m-bmax")} | ${await w.text("#m-qmax")}`);
    ok((await shown("dialog .primary")) === 1 && (await w.count("#d-read")) === 0, "the sheet has more than its one primary action");
    await w.type("#m-b", "1000");
    await w.type("#m-q", "250");
    await press("#ok");
    await w.toast("Market created");
    await w.until("the market made is the one shown", async () => (await w.count("#pair")) > 0 && (await w.text("#pair")) === "PSI/USD" && (await w.text("#feestat")) === "0.10%");
    ok(presses === 3, `the first market took ${presses} presses, not 3`);
    ok((await w.count("dialog")) === 0, "the sheet did not close");
    // What it took came out of the wallet: all of it is in the pool, and the shares are the person's.
    await w.atab("balances");
    await w.press('#acct tr[data-token="1"] [data-fund="deposit"]');
    await w.until("what is left in the wallet", async () => (await w.count("#d-max")) > 0 && (await w.text("#d-max")) === "49,000 PSI");
    await w.press("dialog .foot .ghost");
    await done(w, `${tag} first market`);
}

// --------------------------------------------------------------------- run
const server = spawn(process.execPath, [SERVE, FILE, String(PORT)], { stdio: ["ignore", "pipe", "inherit"] });
const results = [];
let failed = 0;
try {
    await new Promise((up, no) => {
        server.stdout.on("data", (d) => String(d).includes("up ") && up());
        server.on("exit", (code) => no(new Error(`the server stopped (${code}): is port ${PORT} free?`)));
        setTimeout(() => no(new Error("the server did not start")), 5000);
    });
    for (const engine of ENGINES) {
        const browser = await pw[engine].launch({ headless: true });
        for (const [width, height] of SIZES) {
            const narrow = width <= 700;
            const run = async (name, device, walk) => {
                const context = await browser.newContext({ viewport: { width, height }, ignoreHTTPSErrors: true, colorScheme: device, hasTouch: false, timezoneId: ZONE, locale: "en-US" });
                const start = Date.now(), at = checks; // prettier-ignore
                try {
                    await walk(context);
                    results.push(`ok    ${engine} ${width}x${height} ${name}  (${checks - at} checks, ${((Date.now() - start) / 1000).toFixed(1)} s)`);
                } catch (e) {
                    failed++;
                    results.push(`FAIL  ${engine} ${width}x${height} ${name}: ${e.message.split("\n")[0]}`);
                    if (SHOTS) for (const p of context.pages()) await p.screenshot({ path: path.join(SHOTS, `fail-${engine}-${width}-${name.replace(/\W+/g, "-")}.png`) }).catch(() => {});
                }
                await context.close();
            };
            const tag = `${engine}-${width}`;
            // the device's own scheme is the opposite of the person's setting each time: the setting wins
            for (const scheme of SCHEMES) await run(`stage 1, ${scheme}`, scheme === "dark" ? "light" : "dark", (c) => stage1(c, narrow, scheme, `${tag}-${scheme}`));
            // Auto: the device's
            await run("auto follows the device", "dark", async (c) => {
                const w = await open(c, "tick=off", narrow);
                const lum = (await w.page.evaluate(() => getComputedStyle(document.body).backgroundColor)).match(/\d+/g).slice(0, 3).reduce((s, v) => s + Number(v), 0);
                ok(lum < 200 && (await w.page.evaluate(() => document.documentElement.dataset.scheme)) === undefined, "Auto does not follow a dark device");
                await done(w, `${tag} auto`);
            });
            await run("states", "light", (c) => states(c, narrow, tag));
            await run("the first market", "dark", (c) => firstMarket(c, narrow, tag));
            await run("stage 2 switch on", "light", (c) => stage2(c, narrow, tag));
        }
        await browser.close();
    }
} finally {
    server.kill();
}
console.log(results.join("\n"));
console.log(`${results.length} walks, ${failed} failed, ${checks} checks`);
process.exit(failed ? 1 : 0);
