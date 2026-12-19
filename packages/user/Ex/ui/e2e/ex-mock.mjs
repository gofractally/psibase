// THE WALK over the mock build (mock-dist/index.html), headless.
//
//   yarn mock && node e2e/ex-mock.mjs
//   EX_ENGINES=chromium,webkit  EX_SIZES=1280x800,390x844  EX_SCHEMES=light,dark  EX_PORT=8898  EX_SHOTS=<folder>
//   EX_FILE=<another build of the page>
//   EX_ONLY=<part of a walk's name>   (while fixing: only the walks whose name has it)
//
// It serves the one built file over https on loopback (mock-loop/serve.mjs),
// and stops that server by its own pid. A walk PRESSES ONLY WHAT A PERSON
// CAN SEE: before every press the control must be shown, inside the window,
// on top at its own centre, and (narrow) at least 44 px high and wide.
// After every press nothing is wider than the window.
import { spawn } from "node:child_process";
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";

const here = path.dirname(new URL(import.meta.url).pathname);
const require = createRequire(process.env.EX_PLAYWRIGHT ?? "/Users/dlarimer/agents/social/demo/e2e/node_modules/");
const pw = require("playwright-core");
const SERVE = process.env.EX_SERVE ?? "/Users/dlarimer/agents/social/mock-loop/serve.mjs";
const FILE = process.env.EX_FILE ?? path.join(here, "..", "mock-dist", "index.html");
const PORT = Number(process.env.EX_PORT ?? 8898);
const ENGINES = (process.env.EX_ENGINES ?? "chromium,webkit").split(",");
const SIZES = (process.env.EX_SIZES ?? "1280x800,390x844").split(",").map((s) => s.split("x").map(Number));
const SCHEMES = (process.env.EX_SCHEMES ?? "light,dark").split(",");
const SHOTS = process.env.EX_SHOTS ?? "";
const ONLY = process.env.EX_ONLY ?? "";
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
    await w.type("#p-quote", "8000"); // (a market's first pool is at least one whole token: more than one share is entered for)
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
    await done(w, `${tag} empty`);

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
}

// ----------------------------------------------------------------- stage 2
// Each part of stage 2 is open per market (`?open=`, `?open.<market>=`), in the order the parts land. A walk opens a
// page with some of them and checks, besides what it presses, that NOTHING OF A CLOSED PART is on the page.
const DRAWN = {
    margin: ["#modes", "#acct [data-margin]", "#acct [data-transfer]"],
    exit_queue: ["#exitq"],
    borrow: ["#ratebox", '[data-atab="positions"]', "#r-borrow", "#r-ratio"],
    lend: ['[data-atab="lending"]', "#kind option[value=LEND]"],
};
/** With the Balances tab shown: every closed part's marks are absent, and the Rate chart is offered only with borrowing. */
async function closedParts(w, open, where) {
    for (const part of Object.keys(DRAWN)) {
        if (open.includes(part)) continue;
        for (const s of DRAWN[part]) ok((await w.count(s)) === 0, `${where}: ${part} is closed but ${s} is on the page`);
    }
    ok((await w.text("#mode")).includes("Rate") === open.includes("borrow"), `${where}: the Rate chart is offered without borrowing, or not with it`);
}

/** A signed-in page whose first answers are in: the tabs have their counts, so nothing moves under the first press. */
async function openWith(context, query, narrow) {
    const w = await open(context, query, narrow);
    await w.until("the person's orders are in", async () => (await w.count("#atabs .n")) > 0);
    return w;
}

/** The Stop order type (the page's own switch): a stop is placed and cancelled. */
async function stops(context, narrow, tag) {
    const w = await open(context, "tick=off&stage2=on", narrow);
    await w.section("order");
    ok((await w.text(".types")).includes("Stop"), "the switch is on but Stop is not offered");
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
    await done(w, `${tag} stops`);
}

/** 2a + 2b: margin open and nothing else. Spot and Margin, Transfer with Max, Balances with Margin, the form in Margin. */
async function margin(context, narrow, tag) {
    const w = await openWith(context, "tick=off&open=margin", narrow);
    const { page } = w;
    const cell = async (token, what) => num(await w.text(`#acct tr[data-token="${token}"] [data-${what}]`));

    // ---- balances: Spot and Margin; a transfer between them
    await w.atab("balances");
    await closedParts(w, ["margin"], "margin open");
    await w.targets("balances with Margin");
    const spot = await cell(2, "available"), held = await cell(2, "margin"); // prettier-ignore
    ok(held === 8000, `the Margin account does not show its 8,000 USD: ${held}`);
    ok((await w.count("#acct [data-transfer]")) === 2, "Transfer is not offered for exactly the two tokens of the market shown");
    await w.press('#acct tr[data-token="2"] [data-transfer]');
    ok((await w.text("dialog h3")) === "Transfer USD · BTC/USD", `the transfer sheet does not say whose account: ${await w.text("dialog h3")}`);
    await w.targets("the transfer sheet");
    // Max: the line that says how much there is fills the field with all of it
    await w.press("#t-max");
    ok(Number(await w.value("#t-amt")) === spot, `Max filled ${await w.value("#t-amt")}, Spot holds ${spot}`);
    await w.type("#t-amt", "5,000.5x");
    ok((await w.value("#t-amt")) === "5000.5", "the amount typed is not made a number");
    await w.press("#ok");
    await w.toast("Transferred");
    await w.until("5,000.5 USD moved to Margin", async () => Math.abs((await cell(2, "margin")) - held - 5000.5) < 0.01 && Math.abs((await cell(2, "available")) - spot + 5000.5) < 0.01);
    // back: more than is there is refused in the sheet, in a person's words; Max is all that is in Margin
    await w.press('#acct tr[data-token="2"] [data-transfer]');
    await w.press('#t-dir [data-v="out"]');
    await w.type("#t-amt", "99999999");
    await w.press("#ok");
    await w.until("too much is refused", async () => (await w.text("#dmsg")) === "Not enough balance");
    await w.press("#t-max");
    ok(Number(await w.value("#t-amt")) === held + 5000.5, `Max out of Margin filled ${await w.value("#t-amt")}`);
    await w.type("#t-amt", "1000");
    await w.press("#ok");
    await w.toast("Transferred");
    await w.until("1,000 USD moved back", async () => Math.abs((await cell(2, "margin")) - held - 4000.5) < 0.01);
    // a deposit says where to; into Margin it lands in this market's account
    await w.press('#acct tr[data-token="2"] [data-fund="deposit"]');
    ok((await w.text("#d-side")).replace(/\s+/g, "") === "ToSpotToMargin", "a deposit does not ask Spot or Margin");
    await w.targets("the deposit sheet with Margin");
    await w.press('#d-side [data-v="MARGIN"]');
    await w.type("#d-amt", "100");
    await w.press("#ok");
    await w.toast("Deposited");
    await w.until("100 USD more in Margin", async () => Math.abs((await cell(2, "margin")) - held - 4100.5) < 0.01);
    await w.press('#acct tr[data-token="2"] [data-fund="withdraw"]');
    await w.press('#d-side [data-v="MARGIN"]');
    await w.until("what can leave Margin is said", async () => num(await w.text("#d-max")) === held + 4100.5);
    await w.press("dialog .foot .ghost");

    // ---- the form in Margin: the price is the worst price, and nothing waits
    await w.section("order");
    ok((await w.text("#l-price")) === "Price" && (await w.count("#kind")) === 1 && (await w.count("#expires")) === 1, "in Spot the form is not stage 1's");
    await w.press("#modes button:nth-child(2)");
    ok((await w.text("#l-price")) === "Worst price", "in Margin the price is not called the worst price");
    ok((await w.count("#kind")) === 0 && (await w.count("#expires")) === 0 && (await w.count("#r-rests")) === 0, "in Margin an order kind, a time or a resting price is offered");
    ok((await w.text("#mg-returns")) === "What does not trade now is returned", "the form does not say that nothing waits");
    ok(num(await w.text("#avail")) === held + 4100.5, `Available is not the Margin account's: ${await w.text("#avail")}`);
    await w.targets("the Margin form");
    await w.type("#price", "64,010");
    await w.type("#amount", "0.3");
    await w.until("a part is returned", async () => (await w.count("#returned")) > 0 && num(await w.text("#returned")) > 0.25);
    ok(num(await w.text("#avg")) <= 64010, `the average ${await w.text("#avg")} is over the worst price`);
    await w.press("#go");
    await w.toast("Bought 0.0");
    // more than the account holds: said in the form, nothing sent
    await w.type("#price", "70000");
    await w.type("#amount", "5");
    await w.press("#go");
    await w.until("an order the account cannot pay is refused", async () => (await w.text("#msg")) === "Not enough USD in Margin");
    // a market order, then what was bought is sold again: Max is the account's BTC
    await w.press(".types button:nth-child(2)");
    await w.type("#amount", "0.01");
    await w.press("#go");
    await w.toast("Bought 0.01 BTC");
    await w.press(".sides .s");
    await w.until("the BTC bought is in Margin", async () => num(await w.text("#avail")) > 0.01);
    await w.press(".pct button:nth-child(4)");
    ok(Number(await w.value("#amount")) > 0.01, "Max did not fill the amount");
    await w.press("#go");
    await w.toast("Sold 0.0");
    await w.press(".sides .b");
    await w.press(".types button:nth-child(1)");
    // with Margin chosen a row of Balances offers Transfer and nothing else
    await w.atab("balances");
    ok((await w.count("#acct [data-fund]")) === 0 && (await w.count("#acct [data-transfer]")) === 2, "with Margin chosen Balances offers more than Transfer");
    await w.targets("balances with Margin chosen");
    // no order was left waiting by any of it
    await w.atab("orders");
    ok((await w.count("#acct tr[data-mark]")) === 4, "a Margin order was left waiting");
    await w.atab("history");
    ok((await w.text("#acct")).includes("Transfer"), "the history does not say Transfer");

    // ---- another market's Margin account is its own: empty, so the form offers a transfer into it
    await w.press("#pick");
    await w.press('#picker [data-mk="2"]');
    await w.until("ETH/USD shown", async () => (await w.text("#pair")) === "ETH/USD");
    await w.section("order");
    ok((await w.text("#go")) === "Transfer USD", `with an empty Margin account the form offers: ${await w.text("#go")}`);
    await w.press("#go");
    ok((await w.text("dialog h3")) === "Transfer USD · ETH/USD", "the transfer sheet is not this market's");
    await w.press("dialog .foot .ghost");
    await w.press("#modes button:nth-child(1)");
    ok((await w.text("#go")) === "Buy ETH", "back in Spot the form is not Spot's");

    // ---- details: the plumbing of it, and nowhere else
    await w.section("chart");
    await w.press("#details summary");
    ok((await w.text("#detailtext")).includes("stage 2 parts open in this market: margin"), "Details does not say which parts are open");
    const body = await page.evaluate(() => [...document.querySelectorAll("#app > .panel:not(#details)")].map((e) => e.textContent).join(" "));
    for (const word of ["atoms", "ppm", "plugin", "sub-account", "row", "query"]) ok(!new RegExp(`\\b${word}\\b`).test(body), `"${word}" is said outside Details`);
    await done(w, `${tag} margin`);
}

/** A part is a market's own: open in one market only, it is drawn there and nowhere else; opened while the page looks, it appears. */
async function perMarket(context, narrow, tag) {
    const w = await openWith(context, "tick=off&open.2=margin", narrow);
    await w.atab("balances");
    await closedParts(w, [], "BTC/USD, every part closed");
    ok((await w.text("#acct thead")).includes("Available"), "with every part closed Balances is not stage 1's");
    await w.press("#pick");
    await w.press('#picker [data-mk="2"]');
    await w.until("ETH/USD shown", async () => (await w.text("#pair")) === "ETH/USD");
    await w.section("order");
    ok((await w.count("#modes button")) === 2, "margin is open in ETH/USD but Spot / Margin is not offered there");
    await w.atab("balances");
    ok((await w.count("#acct [data-transfer]")) === 2, "Transfer is not offered for ETH and USD");
    // the switch of BTC/USD is thrown while the page looks: the view follows the hook's value, with no reload
    await w.press("#pick");
    await w.press('#picker [data-mk="1"]');
    await w.until("BTC/USD shown", async () => (await w.text("#pair")) === "BTC/USD");
    await w.section("order");
    ok((await w.count("#modes")) === 0, "margin is closed in BTC/USD but Spot / Margin is offered");
    await w.mock("exMock.set_open(1, ['margin'])");
    await w.until("Spot / Margin appears", async () => (await w.count("#modes button")) === 2);
    await w.press("#modes button:nth-child(2)");
    ok((await w.text("#go")) === "Transfer USD", "a Margin account just opened is not empty");
    // the exit queue is closed here: leaving the pool is stage 1's, paid at once, and no request is drawn
    await w.atab("pool");
    await w.press('[data-pool="leave"]');
    ok((await w.count("#x-r-ends")) === 0, "the exit queue is closed but the sheet says when the exit ends");
    await w.type("#x-amt", "1");
    await w.press("#ok");
    await w.toast("Exited pool");
    ok((await w.count("#exitq")) === 0, "the exit queue is closed but a request is drawn");
    await done(w, `${tag} per-market`);
}

/** 2f: margin and the exit queue open. Leaving the pool waits in the queue: asked, waiting, paid, Claim, Cancel. */
async function exitQueue(context, narrow, tag) {
    // (the clock stands still: time passes when the walk says so, as a busy market's would)
    const w = await openWith(context, "tick=off&clock=still&open=margin,exit_queue", narrow);
    const request = async () => Promise.all(["#x-state", "#x-asked", "#x-waiting", "#x-paid"].map((s) => w.text(s)));
    await w.atab("balances");
    await closedParts(w, ["margin", "exit_queue"], "margin and the exit queue open");
    await w.atab("pool");
    ok((await w.count("#exitq")) === 0, "a request to leave is drawn before one was made");
    const shares = num((await w.text("#myshares")).split("·")[0]);

    // ---- the sheet says about what and about when; the request then waits under the pool
    await w.press('[data-pool="leave"]');
    await w.targets("the exit sheet");
    await w.press("#x-max");
    ok(Number(await w.value("#x-amt")) === shares, `Max filled ${await w.value("#x-amt")} of ${shares} shares`);
    await w.type("#x-amt", "3");
    ok((await w.text("#x-out")).startsWith("≈ 3 BTC + "), `what is received is not said as about: ${await w.text("#x-out")}`);
    const ends = await w.text("#x-ends");
    // (the 19th on this device too, written the device's way: the walk's device is en-US in ZONE)
    ok(/^≈ Dec 19, \d{1,2}:\d\d [AP]M$/.test(ends), `when the exit ends is not said: ${ends}`);
    await w.press("#ok");
    await w.toast("Exiting");
    await w.until("the request is drawn", async () => (await w.count("#exitq")) === 1);
    let [state, asked, waiting, paid] = await request();
    ok(state === "Exiting · ends " + ends.slice(2), `the request ends ${state}, the sheet said ${ends}`);
    ok(asked === "3 shares" && waiting === "3 shares" && paid === "—", `a request just made: ${asked}, ${waiting}, ${paid}`);
    ok((await w.count("#x-claim")) === 0, "Claim is offered with nothing to claim");
    ok(num((await w.text("#myshares")).split("·")[0]) === shares - 3, "the shares asked did not leave Spot");
    await w.see("#x-cancel");
    await w.targets("the pool with a request");

    // ---- ten minutes of a busy market: a slice is paid, and waits to be claimed
    await w.mock("exMock.elapse(600)");
    await w.until("Claim appears", async () => (await w.count("#x-claim")) === 1);
    [state, asked, waiting, paid] = await request();
    ok(state.startsWith("Exiting · ends") && asked === "3 shares" && num(waiting) < 3 && num(waiting) > 2.9 && paid === "—", `after a slice: ${state}, ${asked}, ${waiting}, ${paid}`);
    ok(/^Claim 0\.0\d+ BTC \+ [\d,.]+ USD$/.test(await w.text("#x-claim")), `Claim does not say what it pays: ${await w.text("#x-claim")}`);
    await w.targets("the pool with something to claim");
    await w.press("#x-claim");
    await w.toast("Claimed");
    await w.until("claimed", async () => (await w.count("#x-claim")) === 0 && (await w.text("#x-paid")) !== "—");
    ok((await w.text("#x-state")).startsWith("Exiting"), "the request is said to be paid out while shares wait");

    // ---- three days: nothing waits any more; it says so only now, and the last claim ends it
    await w.mock("exMock.elapse(3 * 86400)");
    await w.until("paid out", async () => (await w.text("#x-state")) === "Paid out");
    ok((await w.text("#x-waiting")) === "0 shares" && (await w.count("#x-cancel")) === 0, "paid out, but shares wait or Cancel is offered");
    await w.press("#x-claim");
    await w.toast("Claimed");
    await w.until("the request is gone", async () => (await w.count("#exitq")) === 0);

    // ---- a second request, cancelled: the shares are back
    await w.press('[data-pool="leave"]');
    await w.type("#x-amt", "2");
    await w.press("#ok");
    await w.toast("Exiting");
    await w.until("the second request is drawn", async () => (await w.count("#exitq")) === 1);
    await w.press("#x-cancel");
    await w.toast("Exit cancelled");
    await w.until("the request is gone", async () => (await w.count("#exitq")) === 0);
    ok(num((await w.text("#myshares")).split("·")[0]) === shares - 3, `after the cancel the person has ${await w.text("#myshares")}`);
    await w.atab("history");
    const said = await w.text("#acct tbody");
    ok(said.includes("Exit cancelled") && said.includes("Exit pool"), "the history does not say the exit and its cancel");
    await done(w, `${tag} exit queue`);
}

/** 2c + 2d: borrowing open. The position card, the form's Borrow / Margin ratio / Liq. price, Pay back, the Rate chart; then a position at risk. */
async function borrow(context, narrow, tag) {
    let w = await openWith(context, "tick=off&clock=still&open=margin,exit_queue,borrow&show=position", narrow);
    /** Where the bar's filled part ends and where its tick stands, in pixels; and its colour. */
    const bar = (id) => w.page.evaluate((id) => { const e = document.querySelector(id); return { end: e.querySelector(".hb i").getBoundingClientRect().right, tick: e.querySelector(".hb u").getBoundingClientRect().left, colour: e.className.replace("health", "").trim(), says: e.querySelector("b").textContent }; }, id); // prettier-ignore
    await w.atab("balances");
    await closedParts(w, ["margin", "exit_queue", "borrow"], "borrowing open");
    ok(num(await w.text('#acct tr[data-token="3"] [data-margin]')) === 0.5, "the sample position's 0.5 BTC are not in Margin");

    // ---- the position card
    await w.atab("positions");
    const card = async () => Promise.all(["#pos-holding", "#pos-borrowed", "#pos-collateral", "#posratio", "#pos-line"].map((s) => w.text(s)));
    ok((await card()).join(" | ") === "0.5 BTC | 20,833 USD | 32,000 USD | 65.1% | 44,040.96", `the position card says ${(await card()).join(" | ")}`);
    let b = await bar("#posbar");
    ok(b.end < b.tick && b.colour === "" && b.says === "65.1%", `inside the limit the bar is not left of its tick: ${JSON.stringify(b)}`);
    ok((await w.count("#atrisk")) === 0, "At risk is said of a position that is not");
    await w.targets("the position card");

    // ---- the form in Margin: what an order borrows, and the account after it
    await w.section("order");
    await w.press("#modes button:nth-child(2)");
    await w.until("the borrow rate is said", async () => /^\d+\.\d\d% USD · \d+\.\d\d% BTC$/.test(await w.text("#ratestat")));
    ok((await bar("#ratio")).says === "65.1%" && (await w.text("#line")) === "44,040.96", "before an amount is typed the form does not say the account as it is");
    await w.type("#price", "64400");
    await w.type("#amount", "0.1");
    await w.until("what is borrowed is said", async () => /^6,4\d\d(\.\d+)? USD$/.test(await w.text("#borrow")));
    b = await bar("#ratio");
    ok(num(b.says) > 65.1 && num(b.says) < 80 && b.end < b.tick, `the ratio after the order: ${JSON.stringify(b)}`);
    await w.targets("the Margin form with borrowing");
    await w.press("#go");
    await w.toast("Bought 0.1 BTC");
    // more than four fifths of the collateral: refused in the form
    await w.type("#price", "70000");
    await w.type("#amount", "3");
    await w.press("#go");
    await w.until("over the limit is refused", async () => (await w.text("#msg")) === "Over the margin limit");

    // ---- pay back a part, then all of it
    await w.atab("positions");
    await w.until("the card follows the order", async () => /^27,2\d\d(\.\d+)? USD$/.test(await w.text("#pos-borrowed")) && (await w.text("#pos-holding")) === "0.6 BTC");
    await w.press("#closepos");
    ok((await w.text("dialog h3")) === "Pay back USD · BTC/USD", "the Pay back sheet does not say what and where");
    await w.targets("the Pay back sheet");
    await w.type("#pb-amt", "10,000x");
    ok((await w.value("#pb-amt")) === "10000", "the amount typed is not made a number");
    await w.until("what is sold is said", async () => /^≈ 0\.15\d+ BTC$/.test(await w.text("#pb-sell")));
    const after = await bar("#pb-ratio");
    await w.press("#ok");
    await w.toast("Paid back");
    await w.until("the card says the ratio the sheet said", async () => (await w.text("#posratio")) === after.says && /^17,2\d\d(\.\d+)? USD$/.test(await w.text("#pos-borrowed")));
    await w.press("#closepos");
    await w.press("#pb-max");
    await w.until("nothing would be owed", async () => (await bar("#pb-ratio")).says === "0.0%" && (await w.text("#pb-line")) === "—");
    await w.press("#ok");
    await w.toast("Paid back");
    await w.until("no position is left", async () => (await w.count("#closepos")) === 0 && (await w.text("#acct")).includes("No open position"));
    await w.atab("history");
    ok((await w.text("#acct tbody")).includes("Paid back"), "the history does not say Paid back");

    // ---- the rate chart
    await w.section("chart");
    await w.press("#mode button:nth-child(3)");
    await w.until("the rate is drawn", async () => (await w.count("#plot svg path, #plot svg polyline")) > 0);
    await w.press("#rtok button:nth-child(2)");
    await w.until("the other token's rate is drawn", async () => (await w.count("#plot svg path, #plot svg polyline")) > 0);
    await w.press("#details summary");
    ok((await w.text("#detailtext")).includes("borrowing:"), "Details does not say the borrowing");
    await done(w, `${tag} borrow`);

    // ---- a position near its line
    w = await openWith(context, "tick=off&clock=still&open=margin,exit_queue,borrow&show=risk&atab=positions", narrow);
    await w.section("account");
    ok(await w.page.locator("#atrisk").isVisible(), "At risk is not shown");
    b = await bar("#posbar");
    ok(b.end > b.tick && b.colour === "low" && b.says === "91.3%", `at risk the bar is not past its tick and red: ${JSON.stringify(b)}`);
    ok((await w.text("#atrisk")).includes("At risk"), "At risk is not said");
    await w.targets("the position card at risk");
    // nothing may leave: Max is nothing, and the sheet refuses
    await w.atab("balances");
    await w.press('#acct tr[data-token="3"] [data-transfer]');
    await w.press('#t-dir [data-v="out"]');
    await w.until("nothing can leave", async () => num(await w.text("#t-max")) < 0.05);
    await w.type("#t-amt", "0.1");
    await w.press("#ok");
    await w.until("over the limit is refused in the sheet", async () => (await w.text("#dmsg")) === "Over the margin limit");
    await done(w, `${tag} at-risk`);
}

/**
 * Stage 2e, lending: Lend in the form's one dropdown and its chip; the depth chart at the plugin's spans with the
 * earning threshold, the order being typed and the picked lend order; the Lending table; notice and what is left of
 * it; an order moved at once and one moved by notice; what happens at a notice's end.
 */
async function lending(context, narrow, tag) {
    const w = await openWith(context, "tick=off&clock=still&open=margin,exit_queue,borrow,lend", narrow);
    const box = (s) => w.page.evaluate((s) => { const r = document.querySelector(s).getBoundingClientRect(); return { left: r.left, right: r.right, width: r.width }; }, s); // prettier-ignore
    const row = (id) => `#acct tr[data-lend="${id}"]`;
    await w.atab("balances");
    await closedParts(w, ["margin", "exit_queue", "borrow", "lend"], "every part open");

    // ---- the form: Lend is one of the kinds of a limit order, in Spot
    await w.section("order");
    await w.type("#price", "63900");
    await w.type("#amount", "0.05");
    await w.press("#kindinfo");
    ok((await w.count("#kindpop div")) === 3 && (await w.text("#kindpop-lend")).includes("24 h notice"), "the (i) does not say what Lend is");
    await w.choose("#kind", "LEND");
    await w.until("the chip says it would earn there", async () => (await w.count("#lendchip [data-earning=true]")) === 1 && (await w.text("#lendchip")) === "● Earning");
    ok((await w.count("#f-exp")) === 0, "a Lend order is offered a time of its own");
    await w.type("#price", "62000");
    await w.until("far from the market it would not earn", async () => (await w.text("#lendchip")) === "▲ Not earning at this price");
    await w.targets("the lend form");
    await w.type("#price", "63900");
    await w.until("the chip follows the price", async () => (await w.text("#lendchip")) === "● Earning");

    // ---- the depth chart: the plugin's four spans, the earning threshold each side, the order being typed
    await w.section("chart");
    await w.press("#mode button:nth-child(2)");
    await w.until("the lend chart", async () => (await w.count("#earn-b")) === 1 && (await w.count("#earn-a")) === 1 && (await w.count("#previewline")) === 1);
    ok((await w.count("#zooms button")) === 4 && (await w.text("#zooms")).replace(/\s+/g, " ") === "2% 10% 50% 200%", `the lend chart's zooms are ${await w.text("#zooms")}`);
    ok((await w.page.locator("#earnlabel").textContent()) === "Earning", "the earning band is not named");
    ok((await w.count("#plot .poolcurve")) === 2 && (await w.count("#plot .ordersline")) === 2, "the pool's curve or the orders are not drawn each side");
    let band = await box("#earn-b"), typed = await box("#previewline"); // prettier-ignore
    ok(band.width > 2 && typed.left >= band.left - 1 && typed.left <= band.right + 1, `an order that would earn is drawn outside the buyers' earning band: ${JSON.stringify([band, typed])}`);
    await w.press("#zooms button:nth-child(1)");
    await w.until("2% each side", async () => (await w.page.getAttribute("#zooms button:nth-child(1)", "aria-pressed")) === "true" && (await box("#earn-b")).width > band.width * 2);
    await w.targets("the lend chart");

    // ---- placed: a third lend order, at the price of the first
    await w.section("order");
    await w.press("#go");
    await w.toast("Order placed");

    // ---- the Lending table
    await w.atab("lending");
    await w.until("three lend orders", async () => (await w.count("#acct tr[data-lend]")) === 3);
    const says = async (id) => (await w.text(row(id))).replace(/\s+/g, " ");
    ok(/● Earning/.test(await says(9101)) && (await w.count(`${row(9101)} [data-notice]`)) === 1 && (await w.count(`${row(9101)} [data-lcancel]`)) === 0, `the order that earns: ${await says(9101)}`);
    ok(/○ Not earning/.test(await says(9102)) && (await w.count(`${row(9102)} [data-lcancel]`)) === 1 && (await w.count(`${row(9102)} [data-notice]`)) === 0, `the order that does not earn: ${await says(9102)}`);
    await w.targets("lending");

    // ---- the far order picked: marked on the chart, beyond the earning band
    await w.press(`${row(9102)} td:nth-child(2)`);
    await w.until("the picked lend order is marked", async () => (await w.count("#markline")) === 1 && (await w.page.getAttribute("#markline", "stroke-width")) === "2.5");
    band = await box("#earn-b");
    const mark = await box("#markline");
    ok(mark.left < band.left, `an order that does not earn is marked inside the earning band: ${JSON.stringify([band, mark])}`);
    ok((await w.page.locator("#marklabel").textContent()).includes("USD"), "the mark does not say the order's amount");

    // ---- notice: the row says what is left of it, from the notice's end and the clock
    await w.atab("lending");
    await w.press(`${row(9101)} [data-notice]`);
    await w.toast("Notice given");
    await w.until("the row says what is left", async () => (await says(9101)).includes("Leaves in 24:00 while this app is open on one of your devices"));
    ok((await w.count(`${row(9101)} td.act button`)) === 0, "an order under notice can still be edited");
    await w.mock("exMock.advance(7260)");
    await w.atab("balances");
    await w.atab("lending");
    await w.until("two hours later", async () => (await says(9101)).includes("Leaves in 21:59"));
    await w.targets("a notice running");

    // ---- an order moved: the far one, toward the market, at once
    await w.press(`${row(9102)} [data-edit]`);
    ok((await w.text("#dlg h3")) === "Edit BTC/USD" && (await w.value("#e-price")) === "62812.5", `the sheet opens with ${await w.value("#e-price")}`);
    ok(await w.page.locator("#ok").isDisabled(), "nothing changed and Move can be pressed");
    await w.type("#e-price", "63000");
    await w.until("Move", async () => (await w.text("#ok")) === "Move" && !(await w.page.locator("#ok").isDisabled()));
    await w.targets("the edit sheet");
    await w.press("#ok");
    await w.toast("Moved");
    await w.until("the order is at its new price", async () => (await w.count(row(9102))) === 0 && (await w.text("#acct")).includes("62,968.75"));

    // ---- the third order earns: away from the market it moves by notice, and the sheet says when
    const third = await w.page.evaluate(() => [...document.querySelectorAll("#acct tr[data-lend]")].map((r) => r.dataset.lend).find((id) => id !== "9101" && document.querySelector(`#acct tr[data-lend="${id}"] [data-notice]`)));
    ok(!!third, "the order placed here does not earn");
    await w.press(`${row(third)} [data-edit]`);
    await w.type("#e-price", "63500");
    await w.until("Give notice", async () => (await w.text("#ok")) === "Give notice" && (await w.count("#e-ends")) === 1);
    ok(/^[A-Z][a-z]{2} \d{1,2}, \d{1,2}:\d\d [AP]M$/.test(await w.text("#e-ends")), `the notice's end is said as ${await w.text("#e-ends")}`);
    await w.press("#ok");
    await w.toast("Notice given");
    await w.until("the row says Moves", async () => (await says(third)).includes("Moves in 24:00"));

    // ---- the first notice's end: the plugin's cancel has gone, the order is not there, its funds are the person's
    await w.mock("exMock.advance(86400 - 7260)");
    await w.mock("exMock.tick()");
    await w.until("the order left at its notice's end", async () => (await w.count(row(9101))) === 0);
    // ---- the second's: nothing is sent by itself; the row asks, and the press sends the move
    await w.mock("exMock.advance(7260)");
    await w.mock("exMock.tick()");
    await w.until("the row asks", async () => (await w.count(`${row(third)} [data-movenow]`)) === 1 && (await says(third)).includes("Notice over: move now?"));
    await w.targets("a notice over");
    await w.press(`${row(third)} [data-movenow]`);
    await w.toast("Moved");
    await w.until("moved", async () => (await w.count(row(third))) === 0 && (await w.text("#acct")).includes("63,437.50"));
    await w.atab("history");
    await w.until("the history has the steps", async () => (await w.text("#acct")).includes("Order cancelled") && (await w.text("#acct")).includes("Order placed"));
    await done(w, `${tag} lending`);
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
                if (ONLY && !name.includes(ONLY)) return;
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
            await run("stops", "light", (c) => stops(c, narrow, tag));
            await run("stage 2: margin", "light", (c) => margin(c, narrow, tag));
            await run("stage 2: a part per market", "dark", (c) => perMarket(c, narrow, tag));
            await run("stage 2: the exit queue", "dark", (c) => exitQueue(c, narrow, tag));
            await run("stage 2: borrowing", "light", (c) => borrow(c, narrow, tag));
            await run("stage 2: lending", "dark", (c) => lending(c, narrow, tag));
        }
        await browser.close();
    }
} finally {
    server.kill();
}
console.log(results.join("\n"));
console.log(`${results.length} walks, ${failed} failed, ${checks} checks`);
process.exit(failed ? 1 : 0);
