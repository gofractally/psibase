// The Trade page against a REAL build of the service, in Chromium with a
// virtual passkey: sign up, deposit (through the wallet's approval),
// place an order, take against the pool and against a level, see the
// order's "left" and "to claim" change BY EVENT when somebody else trades
// with its level (no reload), claim, cancel, join and leave the pool,
// withdraw. Screenshots light, dark and at phone width.
//
// The chain: walk-chain.sh. Run from a directory that holds
// node_modules/playwright-core:
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=<ca.pem> PSIBASE=<psibase> CHAIN_DIR=<dir> SHOTS=<dir> node walk.mjs <port>
import { T, browser, carryOn, check, done, originOf, person, rand, root, shots, step } from "../../../Home/ui/e2e/lib.mjs";
import { requireCli } from "../../../Tokens/ui/e2e/chain-cli.mjs";
import { claimWelcome } from "../../../Tokens/ui/e2e/welcome.mjs";

const port = process.argv[2];
const TRADE = originOf("trade");
const cli = requireCli(port);
// (A refused push says why in what the client wrote: that is the step's failure.)
for (const method of ["push", "pushed"]) {
    const run = cli[method];
    cli[method] = (...args) => {
        try {
            return run(...args);
        } catch (e) {
            throw new Error(`${method} refused: ${String(e.stderr ?? e.message).replace(/\s+/g, " ").slice(-500)}`);
        }
    };
}
const name = "trd" + rand();
const MAKER = "mkr" + rand();
const own = (a) => ({ trustee: a, beneficiary: a, kind: 0, tag: "" });
const aside = (a) => ({ trustee: a, beneficiary: "trade", kind: 16, tag: "" });
const tokens = (sender, method, data) => ({ sender, service: "tokens", method, data });
const transfer = (sender, token, from, to, units) => tokens(sender, "transfer", { token_id: token, from, to, amount: { value: units }, memo: "", data: "", flags: 0, terms: 0 });
const trade = (sender, method, data) => ({ sender, service: "trade", method, data });

const p = await person({ width: 1200, height: 1000 });
const { page } = p;
// (Everything the page's console said, over the whole walk: the steps keep only their own.)
const heard = [];
page.on("console", (m) => heard.push(m.text().slice(0, 4000)));
const text = (sel) => page.locator(sel).first().innerText({ timeout: T });
const visible = (sel) => page.locator(sel).first().isVisible().catch(() => false);
const frame = () => page.evaluate(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))));
const shot = (label) => page.screenshot({ path: `${shots}/${label}.png`, fullPage: true });
const said = async (scope, pattern, ms = 60000) => {
    await page.waitForFunction(([s, r]) => [...document.querySelectorAll(`${s} .trade-ok, ${s} .trade-problem, ${s} .trade-need`)].some((el) => new RegExp(r).test(el.textContent)), [scope, pattern.source], { timeout: ms }).catch(async () => {
        throw new Error(`"${pattern.source}" was not said in ${scope}; it shows: ${(await page.locator(scope).innerText().catch(() => "")).replace(/\s+/g, " ").slice(-300)}`);
    });
};
const orders = () => page.locator("#orders .trade-row:visible").allInnerTexts().then((rows) => rows.map((r) => r.replace(/\n/g, " | ")));
const here = (token) => page.locator(`#funds .trade-row[data-token="${token}"] [data-here]`).innerText({ timeout: T });

/**
 * Waits for what an action changed to SHOW. First with no reload: then it came by the service's event. If it does
 * not, the page is loaded again (the queries answer it) and the step says so: "ONLY AFTER A RELOAD".
 */
const events = { by: 0, reload: 0 };
const shown = async (what, holds, tab = "", ms = 15000) => {
    const wait = (time) => page.waitForFunction(holds.fn, holds.arg, { timeout: time }).then(() => true, () => false);
    if (await wait(ms)) {
        events.by += 1;
        await frame();
        return `${what}: by its event`;
    }
    await page.goto(`${TRADE}/?market=${MARKET}`);
    await page.waitForSelector("#ticket", { timeout: T });
    if (tab) await page.click(tab);
    if (!(await wait(30000))) throw new Error(`${what}: not shown, also after a reload`);
    events.reload += 1;
    await frame();
    return `${what}: ONLY AFTER A RELOAD (no event changed the page)`;
};
const where = (fn, arg) => ({ fn, arg });

let PSI = 0;
let T2 = 0;
let MARKET = 0;
// (1.0 is 512 * 2^-9: the grid around the pool's first price.)
const X = -9;

await step(p, "the chain: a maker with a token, a pool of it against the network's token, a ladder on each side", async () => {
    PSI = cli.networkToken();
    check(PSI > 0, "the chain has no network token");
    cli.account(MAKER);
    T2 = Number(cli.pushed([tokens(MAKER, "create", { precision: 4, max_issued: { value: 10 ** 15 } })], "tokens", "create"));
    check(T2 > 0, "no token was made");
    cli.push([tokens(MAKER, "mint", { token_id: T2, amount: { value: 10 ** 11 }, memo: "" }), transfer("prod", PSI, own("prod"), own(MAKER), 400_000_000)]);
    cli.push([transfer(MAKER, T2, own(MAKER), aside(MAKER), 300_000_000), trade(MAKER, "deposit", { token: T2, amount: 300_000_000 }), transfer(MAKER, PSI, own(MAKER), aside(MAKER), 300_000_000), trade(MAKER, "deposit", { token: PSI, amount: 300_000_000 })]);
    MARKET = Number(cli.pushed([trade(MAKER, "create", { base: T2, quote: PSI, x0: 20_000_000, y0: 20_000_000 })], "trade", "create"));
    check(MARKET > 0, `the market is ${MARKET}`);
    cli.push([517, 519, 522].map((m) => trade(MAKER, "place", { market: MARKET, side: 1, m, x: X, amount: 500_000 })));
    // (Below 1.0 the grid is one exponent down: 0.986 is 1010 * 2^-10.)
    cli.push([1010, 1006].map((m) => trade(MAKER, "place", { market: MARKET, side: 0, m, x: X - 1, amount: 500_000 })));
    return `market ${MARKET}: token #${T2} against #${PSI}`;
});

await step(p, "a visitor sees the market and nothing of an account's", async () => {
    await page.goto(`${TRADE}/?market=${MARKET}`);
    await page.waitForFunction((host) => location.host !== host || !!document.querySelector("#pool-price, #sign-in"), `trade.${root}`, { timeout: T });
    if (new URL(page.url()).host !== `trade.${root}`) return `sent to ${new URL(page.url()).host} (the network asks visitors to sign in)`;
    await page.waitForSelector("#asks .trade-row", { timeout: T });
    check((await page.locator("#asks .trade-row:visible").count()) === 3 && (await page.locator("#bids .trade-row:visible").count()) === 2, "the book is not the maker's ladder");
    check((await page.locator("#ticket").count()) === 0, "a visitor has a ticket");
    // (The identity gate is on: the visitor's view makes no read that needs an account, and nothing fails.)
    await page.waitForTimeout(5000);
    const problems = await page.locator(".trade-problem").allInnerTexts();
    const failures = heard.filter((line) => /sign-in required|signed-out/.test(line));
    check(problems.length === 0 && (await page.locator("#stale").count()) === 0 && failures.length === 0, `the visitor's page says ${JSON.stringify(problems)}; heard ${JSON.stringify(failures)}`);
    check(/Sign in to trade/.test(await text("#signed-out")) && /as of block \d+/.test(await text("#visitor-line")), "the visitor is not told plainly to sign in");
    await shot("real-visitor");
    return `price ${await text("#pool-price")}; market "${await text(".trade-market")}"; ${await text("#visitor-line")}`;
});

await step(p, `sign up as ${name} and arrive at the page`, async () => {
    if (await visible("#sign-in")) await page.click("#sign-in");
    await carryOn(p, name, async () => new URL(page.url()).host === `trade.${root}` && (await visible("#ticket")));
    await page.waitForSelector("#asks .trade-row", { timeout: T });
    return `book: ${await page.locator("#asks .trade-row:visible").count()} asks, ${await page.locator("#bids .trade-row:visible").count()} bids; price ${await text("#pool-price")}`;
});

await step(p, "the new account takes the network's token into its wallet", async () => {
    const got = await claimWelcome(page, { root, psi: PSI });
    cli.fuel(name);
    cli.push([transfer("prod", PSI, own("prod"), own(name), 9_000_000)]);
    return got;
});

await step(p, "deposit: the wallet asks on its own page; approved there, the deposit is finished here and the balance shows it", async () => {
    await page.goto(`${TRADE}/?market=${MARKET}`);
    await page.waitForSelector("#tab-funds", { timeout: T });
    await page.click("#tab-funds");
    await page.selectOption("#funds-token", String(PSI));
    await page.fill("#funds-amount", "600");
    await page.click("#funds-deposit");
    await page.waitForSelector("#funds .trade-ok, #funds .trade-problem, #funds .trade-need", { timeout: 60000 });
    let how = "the wallet did not ask";
    if (await visible("#funds .trade-need")) {
        const sentence = await text("#funds .trade-need p");
        await page.click("#funds .trade-need button");
        await page.waitForURL((u) => u.host === `tokens.${root}`, { timeout: 60000 });
        await carryOn(p, name, async () => (await visible("#approve")) || new URL(page.url()).host === `trade.${root}`, 90000);
        if (await visible("#approve")) {
            await page.waitForFunction(() => !document.querySelector("#approve").disabled, null, { timeout: T });
            await page.click("#approve");
        }
        await page.waitForURL((u) => u.host === `trade.${root}`, { timeout: 60000 });
        await page.waitForSelector("#funds-deposit:not([disabled])", { timeout: T });
        check((await page.inputValue("#funds-amount")) === "600", "the amount typed was lost by the visit to the wallet");
        await page.click("#funds-deposit");
        how = `the wallet said "${sentence}"; approved there; back, the amount was still in the ticket`;
    }
    await said("#funds", /Deposited/);
    await frame();
    check((await here(PSI)) === "600", `the balance here reads ${await here(PSI)}`);
    await shot("real-funds");
    return `${how}; balance here: ${await here(PSI)}`;
});

await step(p, "place: a buy order at 0.99 is in the book and in the account's orders", async () => {
    await page.click("#tab-orders");
    await page.click("#mode-price");
    await page.fill("#ticket-price", "0.9903");
    await page.fill("#ticket-amount", "20");
    await page.click("#ticket-send");
    await said("#ticket", /in the book/);
    const how = await shown("the order in the list and its level in the book", where(() => document.querySelectorAll("#orders .trade-row").length >= 1 && [...document.querySelectorAll("#bids .trade-row")].some((r) => r.textContent.startsWith("0.99"))));
    const rows = await orders();
    check(rows.length === 1 && /^Buy \| 0\.99\d* \| Filled 0 \S+, 20 \S+ left \| Open/.test(rows[0]), `the orders read ${JSON.stringify(rows)}`);
    return `${rows[0]}; ${how}`;
});

await step(p, "take against the pool, then against a level: bought, and the book and balances follow by events", async () => {
    await page.click("#mode-now");
    await page.fill("#ticket-price", "");
    await page.fill("#ticket-amount", "2");
    const price = await text("#pool-price");
    await page.click("#ticket-send");
    await said("#ticket", /Bought/);
    const first = await shown("the pool's new price", where((was) => document.querySelector("#pool-price")?.innerText !== was, price));
    const level = (await page.locator("#asks .trade-row:visible").first().innerText()).replace(/\n/g, " | ");
    await page.fill("#ticket-amount", "40");
    await page.click("#ticket-send");
    await said("#ticket", /Bought/);
    const second = await shown("the level that was taken from", where((was) => document.querySelector("#asks .trade-row")?.innerText.replace(/\n/g, " | ") !== was, level));
    const now = (await page.locator("#asks .trade-row:visible").first().innerText()).replace(/\n/g, " | ");
    const trades = await page.locator("#trades .trade-row:visible").count();
    return `pool ${price} -> ${await text("#pool-price")} (${first}); best ask ${level} -> ${now} (${second}); ${trades} trades listed`;
}, false);

await step(p, "SOMEBODY ELSE sells into the order's level: its filled and left change with no reload and no query, and the proceeds are in the ONE balance", async () => {
    const was = (await orders())[0];
    cli.push([trade(MAKER, "take", { market: MARKET, side: 1, amount: 1_500_000, limit: null, rest: false })]);
    const how = await shown("the order's left and to-claim", where((before) => document.querySelector("#orders .trade-row")?.innerText.replace(/\n/g, " | ") !== before, was));
    const now = (await orders())[0];
    check(!/Filled 0 /.test(now) && /\| (Partly filled|Filled|Ended) \|/.test(now), `nothing was filled: ${now}`);
    check((await page.locator('[data-what="claim"]').count()) === 0 && !/claim|collect/i.test(await text("#yours")), "the page speaks of claiming");
    await shot("real-orders");
    // The one balance of the token the order receives: more than the exchange holds, by what the order earned.
    await page.click("#tab-funds");
    const cell = page.locator(`#funds .trade-row[data-token="${T2}"] [data-here]`);
    const [one, stored, detail] = [await cell.innerText(), await cell.getAttribute("data-stored"), await cell.getAttribute("title")];
    check(Number(one.replace(/,/g, "")) * 1e4 > Number(stored) + 0.5 && /from your filled orders/.test(detail ?? ""), `the balance shows ${one} with ${stored} atoms stored (${detail})`);
    await page.click("#tab-orders");
    return `${was}  ->  ${now}; ${how}; to trade with: ${one} (stored ${stored} atoms; ${detail})`;
}, false);

await step(p, "the charts: depth from the book and the pool; candles from the service, then moved by a trade's event and equal to what the service answers after it", async () => {
    const chart = (id) => page.evaluate((sel) => document.querySelector(sel)?.chart?.shown ?? null, id);
    // Depth: what the book's two lists hold, and the pool.
    await page.click("#chart-depth");
    await page.waitForFunction(() => document.querySelector("#depth-chart")?.chart?.shown, null, { timeout: T });
    const depth = await chart("#depth-chart");
    const [asks, bids] = [await page.locator("#asks .trade-row:visible").count(), await page.locator("#bids .trade-row:visible").count()];
    check(depth.asks === asks && depth.bids === bids && depth.bestBid < depth.price && depth.price < depth.bestAsk, `the depth chart shows ${JSON.stringify(depth)} beside a book of ${bids} bids and ${asks} asks`);
    const poolWas = depth.price;
    await shot("real-depth");
    // Price: the service's candles.
    await page.click("#chart-price");
    await page.waitForFunction(() => ["ready", "none", "problem"].includes(document.querySelector("#price-chart")?.chart?.shown?.state) || /No price history|could not be read/.test(document.querySelector("#price-note")?.textContent ?? ""), null, { timeout: T });
    const note = await page.locator("#price-note").innerText().catch(() => "");
    if (/No price history/.test(note)) return `depth ${JSON.stringify(depth)}; CANDLES: this build has no candles query; the chart says "${note}"`;
    check(!note, `the price chart says: ${note}`);
    await frame();
    const before = await chart("#price-chart");
    check(before.state === "ready" && before.held >= 1 && before.trades >= 1, `the candles read ${JSON.stringify(before)}`);
    // Somebody else trades: the newest candle moves by the event, with no request of the page's.
    // (Three trades, in three transactions: a buy, a sell, a buy.)
    for (const [side, amount] of [[0, 30_000], [1, 20_000], [0, 45_000]]) cli.push([trade(MAKER, "take", { market: MARKET, side, amount, limit: null, rest: false })]);
    const how = await shown("the three trades in the newest candles", where((was) => { const c = document.querySelector("#price-chart")?.chart?.shown; return !!c && (c.last > was.last ? c.trades >= 1 : c.trades >= was.trades + 3); }, before));
    await page.waitForTimeout(1500);
    const folded = await chart("#price-chart");
    await shot("real-price");
    // The depth chart followed the same trade (it was not on screen: it is drawn when shown).
    await page.click("#chart-depth");
    await page.waitForFunction((was) => document.querySelector("#depth-chart")?.chart?.shown?.price !== was, poolWas, { timeout: 15000 }).catch(() => {});
    const depthNow = await chart("#depth-chart");
    check(depthNow.price > poolWas, `the depth chart's pool price did not follow the buy: ${poolWas} -> ${depthNow.price}`);
    await page.click("#chart-price");
    // What the service answers for that candle a few blocks later is what the page folded.
    await page.waitForTimeout(4000);
    await page.goto(`${TRADE}/?market=${MARKET}`);
    await page.waitForFunction(() => document.querySelector("#price-chart")?.chart?.shown?.state === "ready", null, { timeout: T });
    await frame();
    const asked = await chart("#price-chart");
    const same = asked.last === folded.last ? asked.trades === folded.trades && asked.volume === folded.volume && asked.close === folded.close && asked.high >= folded.close && asked.low <= folded.close : true;
    check(same, `folded ${JSON.stringify(folded)}, the service then answered ${JSON.stringify(asked)}`);
    // The other intervals.
    const held = {};
    for (const interval of [300, 3600, 86400]) {
        await page.click(`#interval-${interval}`);
        await page.waitForFunction((i) => { const c = document.querySelector("#price-chart")?.chart?.shown; return c?.state === "ready" && c.held >= 1 && c.last % i === 0 && !document.querySelector("#price-note"); }, interval, { timeout: T });
        held[interval] = (await chart("#price-chart")).held;
    }
    await page.click("#interval-60");
    await page.waitForSelector("#orders .trade-row", { timeout: T });
    return `depth: ${depth.bids} bids, ${depth.asks} asks, pool ${poolWas} -> ${depthNow.price}; candles: ${before.held} held of 1 m, newest ${JSON.stringify([before.last, before.trades])} -> ${JSON.stringify([folded.last, folded.trades])} (${how})${asked.last === folded.last ? "; the service's answer after it is the same candle, figure for figure" : "; (the minute had passed: not compared)"}; 5 m ${held[300]}, 1 h ${held[3600]}, 1 d ${held[86400]} held`;
}, false);

await step(p, "WITHOUT ANY CLAIM: a second order spends the proceeds, in one transaction; then cancel", async () => {
    // Everything of the received token, as the page shows it: more than is stored.
    await page.click("#tab-funds");
    const cell = page.locator(`#funds .trade-row[data-token="${T2}"] [data-here]`);
    const [all, stored] = [await cell.innerText(), Number(await cell.getAttribute("data-stored"))];
    await page.click("#tab-orders");
    const count = (await orders()).length;
    await page.click("#side-sell");
    await page.click("#mode-price");
    await page.fill("#ticket-price", "1.2");
    await page.fill("#ticket-amount", all.replace(/,/g, ""));
    const sent = heard.length;
    await page.click("#ticket-send");
    await said("#ticket", /in the book|Not enough|Nothing to do/);
    check(/in the book/.test(await text("#ticket .trade-ok, #ticket .trade-problem")), `the order that needs the proceeds was refused: ${await text("#ticket .trade-ok, #ticket .trade-problem")}`);
    const placed = await shown("the sell order", where((n) => [...document.querySelectorAll("#orders .trade-row")].filter((r) => r.style.display !== "none").length >= n, count));
    await page.click("#tab-funds");
    const after = await page.locator(`#funds .trade-row[data-token="${T2}"] [data-here]`).getAttribute("data-stored");
    // (What the host said of the transaction: how many actions it had.)
    const actions = heard.slice(sent).filter((line) => /"method": "claim"/.test(line)).length;
    await page.click("#tab-orders");
    const rows = await orders();
    await page.locator("#orders .trade-row:visible").first().locator('button[data-what="cancel"]').click();
    await said("#yours", /cancelled/);
    const cancelled = await shown("the cancel", where((n) => [...document.querySelectorAll("#orders .trade-row")].filter((r) => r.style.display !== "none").length < n, rows.length));
    return `sold ${all} of the received token with ${stored} atoms stored before (${placed}); stored after: ${after}; claims the plugin put in front: ${actions}; the orders then: ${JSON.stringify(rows)}; cancelled (${cancelled})`;
}, false);

await step(p, "Cancel all orders", async () => {
    await page.click("#tab-orders");
    await page.click("#side-buy");
    await page.click("#mode-price");
    for (const price of ["0.95", "0.94"]) {
        await page.fill("#ticket-price", price);
        await page.fill("#ticket-amount", "3");
        await page.click("#ticket-send");
        await said("#ticket", /in the book/);
        await page.waitForTimeout(1500);
    }
    const before = (await orders()).length;
    await page.click("#cancel-all");
    const asked = await text("#cancel-all-ask");
    await page.click("#cancel-all-yes");
    await said("#yours", /All your orders/);
    const how = await shown("no order left", where(() => [...document.querySelectorAll("#orders .trade-row")].filter((r) => r.style.display !== "none").length === 0));
    return `${before} orders; asked "${asked.split("?")[0]}?"; ${how}`;
}, false);

await step(p, "join and leave the pool", async () => {
    await page.click("#tab-pool");
    await page.fill("#pool-add", "10");
    await page.click("#pool-join");
    await said("#pool-panel", /You joined/);
    const joined = await shown("the account's part of the pool", where(() => /Your part of the pool/.test(document.querySelector("#pool-mine")?.textContent ?? "")), "#tab-pool");
    const part = await text("#pool-mine");
    await page.fill("#pool-out", "100");
    await page.click("#pool-leave");
    await said("#pool-panel", /You left/);
    const left = await shown("the part taken out", where(() => /earn the 0.1% fee/.test(document.querySelector("#pool-mine")?.textContent ?? "")), "#tab-pool");
    return `${part} (${joined}); left (${left})`;
}, false);

await step(p, "withdraw, and the history", async () => {
    await page.click("#tab-funds");
    await page.selectOption("#funds-token", String(PSI));
    const before = await here(PSI);
    await page.fill("#funds-amount", "25");
    await page.click("#funds-withdraw");
    await said("#funds", /Withdrawn/);
    const how = await shown("the balance after the withdrawal", where(([token, was]) => document.querySelector(`#funds .trade-row[data-token="${token}"] [data-here]`)?.innerText !== was, [PSI, before]), "#tab-funds");
    const after = await here(PSI);
    check(Math.abs(Number(before.replace(/,/g, "")) - Number(after.replace(/,/g, "")) - 25) < 1e-6, `the balance went from ${before} to ${after}`);
    await page.click("#tab-history");
    await page.waitForSelector("#activity .trade-row", { timeout: T });
    const lines = (await page.locator("#activity .trade-row").allInnerTexts()).map((l) => l.replace(/\n/g, " "));
    return `balance here ${before} -> ${after} (${how}); history: ${lines.slice(0, 5).join(" / ")}`;
}, false);

await step(p, "the service's times: every listed trade and every history entry has its block's time (Amendment 12)", async () => {
    const lines = await page.locator("#activity .trade-row [data-time]").evaluateAll((cells) => cells.map((c) => [Number(c.dataset.time), c.textContent]));
    await page.goto(`${TRADE}/?market=${MARKET}`);
    await page.waitForSelector("#trades .trade-row", { timeout: T });
    await page.waitForTimeout(1500);
    const times = (await page.locator("#trades .trade-row:visible").allInnerTexts()).map((r) => r.split("\n").pop());
    await page.click("#tab-history");
    await page.waitForSelector("#activity .trade-row", { timeout: T });
    const read = await page.locator("#activity .trade-row [data-time]").evaluateAll((cells) => cells.map((c) => [Number(c.dataset.time), c.textContent]));
    const now = Date.now() / 1000;
    const timed = read.every(([time, words]) => time > now - 3600 && time <= now + 5 && /^\d\d:\d\d:\d\d$/.test(words));
    if (times.includes("earlier") || !timed) return `THIS BUILD GIVES NO TIME (from before Amendment 12): the trades list says ${JSON.stringify(times.slice(0, 3))}, the history ${JSON.stringify(read.slice(0, 3))}`;
    check(times.length > 0 && times.every((t) => /^\d\d:\d\d:\d\d$/.test(t)), `the trades' times read ${JSON.stringify(times)}`);
    return `${times.length} trades listed with times ${times[times.length - 1]} to ${times[0]}; ${read.length} history entries with times (${read[0]?.[1]}); entries that had come by their event showed ${JSON.stringify(lines.slice(0, 2).map((l) => l[1]))} until read`;
}, false);

await step(p, "Max and Withdraw leave nothing behind", async () => {
    await page.click("#tab-funds");
    const left = [];
    for (const token of [PSI, T2]) {
        await page.selectOption("#funds-token", String(token));
        if (await page.locator("#funds-max").isDisabled()) continue;
        await page.click("#funds-max");
        await page.click("#funds-withdraw");
        await said("#funds", /Withdrawn/);
        await shown(`token ${token} at nothing`, where((t) => document.querySelector(`#funds .trade-row[data-token="${t}"] [data-here]`)?.innerText === "0", token), "#tab-funds");
        left.push(`${token}: ${await here(token)}`);
    }
    check(left.length > 0, "there was nothing to withdraw");
    return `left here: ${left.join(", ")}`;
}, false);

await step(p, "screenshots: light, dark, phone", async () => {
    await page.click("#tab-orders");
    await shot("real-light");
    await page.emulateMedia({ colorScheme: "dark" });
    await page.evaluate(() => document.documentElement.classList.add("dark"));
    await shot("real-dark");
    await page.evaluate(() => document.documentElement.classList.remove("dark"));
    await page.emulateMedia({ colorScheme: "light" });
    await page.setViewportSize({ width: 390, height: 844 });
    await page.reload();
    await page.waitForSelector("#asks .trade-row", { timeout: T });
    await frame();
    await shot("real-phone");
}, false);

console.log(`\nchanges shown by an event: ${events.by}; only after a reload: ${events.reload}`);
console.log("what the plugin said of events it could not read:\n" + [...new Set(heard.filter((l) => l.includes("not the standard's")))].slice(0, 12).join("\n"));
await done();
await browser.close();
