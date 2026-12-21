// THE WALK OF THE MARGIN SCREENS over the mock build (mock-dist/index.html), headless, opened from the file itself:
// nothing is served and no port is used.
//
//   yarn mock && EX_PLAYWRIGHT=<folder> node e2e/ex-margin.mjs
//   EX_ENGINES=chromium,webkit   EX_FILE=<another build of the page>
//
// ONE THING OF THE MACHINE IT RUNS ON IS TOLD TO IT, and it is not guessed: EX_PLAYWRIGHT, the node_modules folder
// that holds playwright-core. Not set, or naming nothing that is there, is said and the walk ends.
//
// WHAT IT MEASURES, at 1280x900 and at 390x844:
//   - THE ORDER BUTTON IS ALWAYS IN VIEW, in each state of the margin form (a position, the take profit line, the
//     tallest refusal, an expiry set, Advanced open, ...): its bottom edge is within the window and nothing lies on
//     top of it at its centre; and in Spot too.
//   - the strip is the same one row in Margin as in Spot;
//   - the History table is no wider than its pane, with long token names; and History, the selected tab of the
//     account pane, is whole within its row of tabs (narrow: the row has moved to bring it there);
//   - two markets of the same two tokens: the Positions row names its market with its fee, within the window;
//   - a quote that could not be read: the margin button says so by the kind of what failed the read, and that text
//     is behind Details under it, the button still in view with them open;
//   - a press-through, pressing only what is in view: an order placed from the margin account; a refused order with
//     the button off, and the press it offers; where no amount passes, no press that would fail (the refusal's, Max
//     and its parts) and the press that mends it (Move) in view; collateral moved in.
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";

const here = path.dirname(new URL(import.meta.url).pathname);
const at = process.env.EX_PLAYWRIGHT;
if (!at || !fs.existsSync(at)) {
    console.error(`ex-margin: EX_PLAYWRIGHT ${at ? `names ${at}, which is not there` : "is not set"}: the node_modules folder that holds playwright-core`);
    process.exit(2);
}
const pw = createRequire(path.join(at, path.sep))("playwright-core");
const FILE = process.env.EX_FILE ?? path.join(here, "..", "mock-dist", "index.html");
const ENGINES = (process.env.EX_ENGINES ?? "chromium,webkit").split(",");
const SIZES = [[1280, 900], [390, 844]]; // prettier-ignore
if (!fs.existsSync(FILE)) throw new Error("no mock build: run `yarn mock` first");

/** The states of the margin form the button is measured in: a name, and the mock's address for it. */
const STATES = [
    ["nothing owed", "margin=none"],
    ["a limit order with a position", "margin=long&type=limit&amount=0.01"],
    ["a market order with a position", "margin=long&type=market&amount=0.01"],
    ["the take profit line", "margin=edge&type=limit&side=sell&price=70000&amount=0.05"],
    ["the tallest refusal", "margin=long&type=limit&side=sell&price=70000&amount=0.2"],
    ["no amount passes: the smallest order is too large", "margin=waiting&type=limit&amount=0.01"],
    ["no amount passes: collateral is missing", "margin=small&type=market&amount=0.01"],
    ["near the forced-cover price", "margin=risk&type=limit&amount=0.01"],
    ["a short", "margin=short&type=limit&amount=0.01"],
    ["a quote that could not be read", "margin=long&type=limit&amount=0.01&unread=lost"],
];

const results = [];
let failed = 0;
for (const engine of ENGINES) {
    const browser = await pw[engine].launch({ headless: true });
    for (const [width, height] of SIZES) {
        const narrow = width <= 700, where = `${engine} ${width}x${height}`; // prettier-ignore
        const context = await browser.newContext({ viewport: { width, height }, hasTouch: narrow, locale: "en-US" });
        let checks = 0;
        const ok = (cond, text, got) => {
            checks++;
            if (cond) return;
            failed++;
            results.push(`FAIL  ${where}: ${text}${got === undefined ? "" : "  << " + JSON.stringify(got)}`);
        };
        const open = async (query) => {
            const page = await context.newPage();
            page.on("pageerror", (e) => ok(false, `a page error at ${query}`, e.message));
            await page.goto(`file://${FILE}?tick=off&${query}${narrow ? "&tab=order" : ""}`);
            await page.waitForSelector("#form #go");
            await page.waitForTimeout(500);
            return page;
        };
        /** Where a control is: within the window, and on top at its own centre. */
        const seen = (page, selector) =>
            page.evaluate((s) => {
                const e = document.querySelector(s);
                if (!e) return { there: false };
                const b = e.getBoundingClientRect(), top = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2); // prettier-ignore
                return { there: true, top: Math.round(b.top), under: Math.round(b.bottom - window.innerHeight), onTop: !!top && (e === top || e.contains(top)), formUnder: Math.round(document.querySelector("#form").getBoundingClientRect().bottom - window.innerHeight) };
            }, selector);
        const inView = async (page, state) => {
            const go = await seen(page, "#go");
            ok(go.there && go.under <= 0 && go.top >= 0 && go.onTop, `the order button is not in view: ${state}`, go);
            return go;
        };
        /** A press of what a person can see: in the window and on top. */
        const press = async (page, selector) => {
            const it = await seen(page, selector);
            ok(it.there && it.under <= 0 && it.top >= 0 && it.onTop, `${selector} is pressed but is not in view`, it);
            // (what is not there is not pressed: the walk says so above and goes on)
            if (!it.there) return;
            await page.click(selector);
            await page.waitForTimeout(350);
        };

        // ---- the order button, in each state
        let taller = 0;
        for (const [state, query] of STATES) {
            const page = await open(query);
            ok((await page.getAttribute("#form", "data-mode")) === "margin", `the form is not in Margin: ${state}`);
            if (state === "the take profit line") ok((await page.locator("#tpline").count()) === 1, "the take profit line is not there");
            if ((await inView(page, state)).formUnder > 0) taller++;
            await page.close();
        }
        // (Advanced open, and an expiry set: the tallest the form gets)
        {
            const page = await open("margin=long&type=limit&amount=0.01");
            await press(page, "#adv");
            ok((await page.getAttribute("#adv", "aria-expanded")) === "true", "Advanced did not open");
            if ((await inView(page, "Advanced open")).formUnder > 0) taller++;
            await page.selectOption("#expires", "86400");
            await page.waitForTimeout(300);
            ok((await page.locator("#exp-does").count()) === 1, "the expiry is not said");
            if ((await inView(page, "an expiry set")).formUnder > 0) taller++;
            // (the window scrolled: the button is still there while any of the form is)
            await page.evaluate(() => window.scrollBy(0, 80));
            await page.waitForTimeout(150);
            await inView(page, "an expiry set, the window scrolled");
            await page.close();
        }
        // (the measure means something only where the form is taller than the window at least once)
        ok(taller > 0, "no state of the form is taller than the window: the walk did not measure a button that sticks", taller);
        // (Spot: the same rule)
        {
            const page = await open("margin=long&type=limit&amount=0.01");
            await press(page, "#modes button:first-child");
            ok((await page.getAttribute("#form", "data-mode")) !== "margin", "Spot was pressed and the form is still in Margin");
            await inView(page, "Spot");
            // (Spot at its tallest: Advanced open and an expiry set)
            await press(page, "#adv");
            await page.selectOption("#expires", "86400");
            await page.waitForTimeout(300);
            const spot = await inView(page, "Spot, Advanced open and an expiry set");
            if (narrow) ok(spot.formUnder > 0, "the spot form is not taller than the window at its tallest: the walk did not measure its button that sticks", spot);
            await page.close();
        }

        // ---- the strip: the same one row in Margin as in Spot
        if (!narrow) {
            const page = await open("margin=long");
            const tall = () => page.evaluate(() => Math.round(document.querySelector("#strip").getBoundingClientRect().height));
            const margin = await tall();
            await press(page, "#modes button:first-child");
            const spot = await tall();
            ok(margin === spot && (await page.locator("#marginbox, #ratebox").count()) === 0, "the strip is not the same row in Margin as in Spot", { margin, spot });
            await page.close();
        }

        // ---- the History table is no wider than its pane, with long token names
        {
            const page = await context.newPage();
            await page.goto(`file://${FILE}?tick=off&margin=covered&tokens=long&atab=history${narrow ? "&tab=account" : ""}`);
            await page.waitForSelector("#hlines");
            await page.waitForTimeout(500);
            const wide = await page.evaluate(() => {
                const pane = document.querySelector("#acct"), table = document.querySelector("#hlines");
                return { table: Math.ceil(table.getBoundingClientRect().width), pane: pane.clientWidth, scrolls: pane.scrollWidth - pane.clientWidth };
            });
            ok(wide.table <= wide.pane && wide.scrolls <= 0, "the History table is wider than its pane", wide);
            // (the forced cover's line: what was sold; right under it what that repaid, in the loan's token, and the
            // charge, in the token sold: each a line to itself, whole within the pane, a figure and its token)
            const cover = await page.evaluate(() => {
                const row = document.querySelector('#hlines tr[data-what="FORCED_COVER"]'), pane = document.querySelector("#acct").getBoundingClientRect();
                const line = (r) => {
                    const cells = [...(r?.querySelectorAll("td") ?? [])].filter((c) => c.getBoundingClientRect().width > 0), last = cells[cells.length - 1], word = cells[1], amount = r?.querySelector("td .tok")?.closest("td"); // prettier-ignore
                    const b = amount?.getBoundingClientRect();
                    return { word: word?.textContent.trim() ?? null, figure: /^[\d,.]+/.test(amount?.textContent.trim() ?? ""), token: amount?.querySelector(".tok")?.getAttribute("data-tok") ?? null, within: !!b && b.left >= pane.left && b.right <= pane.right + 1 && b.width > 0, last: !!last };
                };
                const sold = row?.querySelector("td:nth-child(4) .tok")?.getAttribute("data-tok") ?? null;
                return { word: row?.querySelector(".tag")?.textContent ?? null, sold, repaid: line(row?.nextElementSibling), charge: line(row?.nextElementSibling?.nextElementSibling) };
            });
            ok(cover.word === "Forced cover" && cover.repaid.word === "Repaid" && cover.repaid.figure && cover.repaid.within && cover.charge.word === "Charge" && cover.charge.figure && cover.charge.within, "the forced cover's line does not say under it what it repaid and its charge, each within the pane", cover);
            ok(!!cover.sold && cover.charge.token === cover.sold && cover.repaid.token !== cover.sold, "the forced cover's charge is not in the token that was sold, or what it repaid is not in the loan's token", cover);
            // (History is the selected tab: whole within the row of tabs, which on a narrow screen had to move for it)
            const tab = await page.evaluate(() => {
                const row = document.querySelector("#atabs"), on = row.querySelector('[aria-pressed="true"]'), a = row.getBoundingClientRect(), b = on.getBoundingClientRect(); // prettier-ignore
                return { tab: on.getAttribute("data-atab"), left: Math.round(b.left - a.left), right: Math.round(b.right - a.right), window: Math.round(b.right - window.innerWidth), moved: Math.round(row.scrollLeft) };
            });
            ok(tab.tab === "history" && tab.left >= 0 && tab.right <= 0 && tab.window <= 0, "the selected tab of the account pane is not whole within its row", tab);
            if (narrow) ok(tab.moved > 0, "the row of tabs did not have to move: the walk did not measure a tab brought into view", tab);
            await page.close();
        }

        // ---- two markets of the same two tokens: the Positions row names its market with its fee
        {
            const page = await context.newPage();
            await page.goto(`file://${FILE}?tick=off&margin=long&markets=twin&tokens=long&atab=positions${narrow ? "&tab=account" : ""}`);
            await page.waitForSelector("#positions .pm");
            await page.waitForTimeout(500);
            const fee = await page.evaluate(() => {
                const at = document.querySelector("#positions .pm .pair-fee > .fee"), b = at?.getBoundingClientRect();
                return { says: at?.textContent ?? null, within: !!b && b.left >= 0 && b.right <= window.innerWidth && b.width > 0, page: document.documentElement.scrollWidth - window.innerWidth };
            });
            ok(fee.says === " 0.10%" && fee.within && fee.page <= 0, "the Positions row does not name its market with its fee, or not within the window", fee);
            await page.close();
        }

        // ---- a trade back after a forced cover pays over the fee: "Fee" without the rate, and right under it the surcharge,
        // a part of it in the same token; You pay is more than the trade by that fee. In Margin and, typed again, in Spot.
        {
            const page = await open("margin=covered&type=market&side=buy&amount=0.01");
            const lines = () =>
                page.evaluate(() => {
                    const says = (s) => document.querySelector(s)?.textContent.replace(/\s+/g, " ").trim() ?? null;
                    const figure = (s) => { const t = says(s), n = t && /^(≈ )?([\d,]*\.?\d+) (\S.*)$/.exec(t); return n ? { n: Number(n[2].replace(/,/g, "")), token: n[3] } : null; }; // prettier-ignore
                    const fee = document.querySelector("#r-fee"), under = fee?.nextElementSibling, a = fee?.getBoundingClientRect(), b = under?.getBoundingClientRect(); // prettier-ignore
                    under?.scrollIntoView({ block: "center" });
                    const c = under?.getBoundingClientRect(), top = c && document.elementFromPoint(c.left + c.width / 2, c.top + c.height / 2); // prettier-ignore
                    return {
                        mode: document.querySelector("#form").getAttribute("data-mode"), label: says("#l-fee"), fee: figure("#fee"), under: under?.id ?? null, word: says("#l-surcharge"), surcharge: figure("#surcharge"), pay: figure("#est"),
                        below: a && b ? Math.round(b.top - a.bottom) : null, within: !!c && c.left >= 0 && c.right <= window.innerWidth && c.width > 0, seen: !!top && !!under && under.contains(top),
                    };
                });
            const holds = (l) => l.label === "Fee" && l.under === "r-surcharge" && l.word === "of which surcharge" && !!l.fee && !!l.surcharge && l.surcharge.token === l.fee.token && l.surcharge.n > 0 && l.surcharge.n < l.fee.n;
            const margin = await lines();
            ok(margin.mode === "margin" && holds(margin), "after the forced cover a purchase's fee line in Margin is not Fee alone with the surcharge under it, a part of it in the same token", margin);
            ok(margin.below !== null && margin.below >= -4 && margin.below <= 6 && margin.within && margin.seen, "the surcharge's line is not right under the fee line, within the window and to be seen", margin);
            await page.evaluate(() => window.scrollTo(0, 0));
            await press(page, "#modes button:first-child");
            await press(page, ".types button:nth-child(2)");
            ok((await page.textContent('.types button[aria-pressed="true"]')) === "Market", "Market was pressed in Spot and is not the order type");
            await press(page, "#amount");
            await page.fill("#amount", "0.01");
            await page.waitForTimeout(500);
            const spot = await lines();
            ok(spot.mode !== "margin" && holds(spot), "after the forced cover a purchase's fee line in Spot is not Fee alone with the surcharge under it, a part of it in the same token", spot);
            ok(spot.below !== null && spot.below >= -4 && spot.below <= 6 && spot.within && spot.seen, "the surcharge's line in Spot is not right under the fee line, within the window and to be seen", spot);
            // (the same purchase in both forms is charged the same and pays the same; and what it pays holds the fee)
            ok(!!spot.fee && !!margin.fee && spot.fee.n === margin.fee.n && spot.surcharge?.n === margin.surcharge?.n && !!spot.pay && spot.pay.n === margin.pay?.n && spot.pay.n > spot.fee.n, "the two forms do not say the same fee, surcharge and You pay of the same purchase", { margin, spot });
            await page.evaluate(() => window.scrollTo(0, 0));
            await inView(page, "Spot, a trade back after a forced cover");
            // (a sale there pays the fee alone: the rate is beside the word, and no line under it)
            await press(page, ".sides .s");
            await page.waitForTimeout(500);
            const sale = await page.evaluate(() => ({ label: document.querySelector("#l-fee")?.textContent ?? null, under: document.querySelector("#r-surcharge") !== null }));
            ok(sale.label === "Fee 0.10%" && !sale.under, "a sale after the forced cover does not say the fee with the market's rate, or says a surcharge", sale);
            await page.close();
        }

        // ---- a quote that could not be read: said on the button by its kind, the text behind Details under it
        {
            const page = await open("margin=long&type=limit&amount=0.01&unread=lost");
            const says = (await page.textContent("#go")).trim();
            ok((await page.isDisabled("#go")) && says === "Connection lost" && (await page.locator("#msg .said, #msg .raw").count()) === 0, "a quote that could not be read is not said on the margin button by its kind", [says, await page.textContent("#msg")]);
            await press(page, "#msg .det");
            const raw = (await page.locator("#msg .raw").count()) === 1 ? await page.textContent("#msg .raw") : null;
            ok(!!raw && /^lost: /.test(raw), "what failed the read is not behind Details under the margin button", raw);
            await inView(page, "a quote that could not be read, Details open");
            await page.close();
        }

        // ---- a press-through
        {
            // an order from the margin account: placed, and the form is clear again
            let page = await open("margin=none&type=limit&amount=0.01");
            ok(!(await page.isDisabled("#go")), "the order's button is off", await page.textContent("#go"));
            await press(page, "#go");
            await page.waitForSelector("#toast");
            ok((await page.textContent("#toast")) === "Order placed" && (await page.inputValue("#amount")) === "", "the order was not placed", [await page.textContent("#toast"), await page.textContent("#msg")]);
            await page.close();
            // a refused order: the button is off with the reason, and the most that passes is a press that fills it
            page = await open("margin=long&type=market&amount=1");
            const why = (await page.textContent("#go")).trim();
            ok((await page.isDisabled("#go")) && /more collateral needed$/.test(why), "a refused order's button is not off with its reason", why);
            await press(page, "#o-most");
            await page.waitForTimeout(400);
            ok(Number(await page.inputValue("#amount")) > 0 && !(await page.isDisabled("#go")), "the offered most does not pass", [await page.inputValue("#amount"), (await page.textContent("#go")).trim()]);
            await inView(page, "after the offered press");
            await page.close();
            // no amount passes, for the smallest order at that price is too large: no press is offered, and the button says so
            page = await open("margin=waiting&type=limit&amount=0.01");
            const little = (await page.textContent("#go")).trim();
            ok((await page.isDisabled("#go")) && /^Too little collateral for the smallest order \(.+\)$/.test(little) && (await page.locator("#o-most").count()) === 0, "a most under the smallest order is offered, or not said", little);
            // (Max and its parts would each fail: all four are off, and no Max is written)
            const parts = () => page.evaluate(() => ({ on: [...document.querySelectorAll("#form .pct button")].filter((b) => !b.disabled).map((b) => b.textContent), of: document.querySelectorAll("#form .pct button").length, max: document.querySelector("#mmax").textContent }));
            let fills = await parts();
            ok(fills.of === 4 && fills.on.length === 0 && fills.max === "—", "Max or a part of it can be pressed where no amount passes (the smallest order is too large)", fills);
            await page.close();
            // no amount passes, for collateral is missing (the smallest order's loan is under the least loan): the button
            // says what is missing, no press is offered that would fail, and the press that mends it is in view and opens
            page = await open("margin=small&type=market&amount=0.01");
            const lacks = (await page.textContent("#go")).trim();
            ok((await page.isDisabled("#go")) && /^[\d,.]+ \S+ more collateral needed$/.test(lacks) && (await page.locator("#o-most, #offers").count()) === 0, "where collateral is missing a press is offered, or what is missing is not said", lacks);
            fills = await parts();
            ok(fills.of === 4 && fills.on.length === 0 && fills.max === "—", "Max or a part of it can be pressed where no amount passes (collateral is missing)", fills);
            await press(page, "#mmove");
            ok((await page.locator("#dlg #mv-amt").count()) === 1, "Move did not open where collateral is missing");
            await page.close();
            // collateral moved in
            page = await open("margin=long");
            await press(page, "#mmove");
            await page.waitForSelector("#dlg #mv-amt");
            await page.fill("#mv-amt", "100");
            await page.waitForTimeout(400);
            ok(!(await page.isDisabled("#dlg #ok")), "the move's button is off", await page.textContent("#dlg #dmsg"));
            await press(page, "#dlg #ok");
            await page.waitForSelector("#toast");
            ok((await page.textContent("#toast")) === "Collateral added" && (await page.locator("#dlg").count()) === 0, "the collateral was not moved in", await page.textContent("#toast"));
            await page.close();
        }
        results.push(`done  ${where}: ${checks} checks`);
        await context.close();
    }
    await browser.close();
}
console.log(results.join("\n"));
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);
