// THE WALK OF THE MARGIN SCREENS over the mock build (mock-dist/index.html), headless, opened from the file itself:
// nothing is served and no port is used.
//
//   yarn mock && EX_PLAYWRIGHT=<folder> node e2e/ex-margin.mjs
//   EX_ENGINES=chromium,webkit   EX_FILE=<another build of the page>   EX_KEPT=1 (only the kept box's measure)
//   EX_ONLY=opens,total,history,sheet,coin,orders,position,cover,max,closed,tape,fit,held,figure,transfer,rows,level,profit,heads,way,stays,moves,spot,foot,head,price,advanced,most,notice,tabs,nochart,same,offer,bals (only these parts, by name: the ones a name is given to below)
//   EX_SHOTS=<a folder that is there> (the pictures of the parts that keep some: "profit")
//
// ONE THING OF THE MACHINE IT RUNS ON IS TOLD TO IT, and it is not guessed: EX_PLAYWRIGHT, the node_modules folder
// that holds playwright-core. Not set, or naming nothing that is there, is said and the walk ends.
//
// WHAT IT MEASURES, at 1280x900 and at 390x844 (the first of these also at 1280x800 and at 844x390, a phone on its side;
// and, of a phone, at 402x670 too: the exchange's frame under Home's bar. THE PHONE'S OWN PARTS, the last ten below,
// are walked at 390x844 and at 402x670 and at no other size):
//   - NO CONTROL OF THE FORM IS UNDER THE KEPT BOX of the order button, in Spot and in Margin, in each state that
//     shows more controls (Advanced open, each choice of Expires, a market order, a stop, Margin's lines, what a
//     refusal offers): scrolled to or tabbed to, each control is wholly above the box with itself at its centre; what
//     a press or a choice opens is so at once; a press at the place of the date field of "A date" is the field's.
//   - THE ORDER BUTTON IS ALWAYS IN VIEW, in each state of the margin form (a position, the
//     tallest refusal, an expiry set, Advanced open, ...): its bottom edge is within the window and nothing lies on
//     top of it at its centre; and in Spot too.
//   - "opens": THE PANES END AT THE WINDOW'S EDGE WHEN THE EXCHANGE OPENS (three columns; also at 1280x800 and in
//     the frame under Home's bar): the past trades and the account pane are whole within the window, the page not
//     scrolled, in Spot and in Margin, with a form taller than the panes beside it and with a strip of two lines;
//   - "total": A MARKET ORDER'S TOTAL IS THE TRADE'S OWN FIGURE, in both forms: with the amount typed, the Total, the
//     fee and "You pay" / "You get" agree, and the total is not the amount at the best offer's price; with the total
//     typed, the amount is what trades for it;
//   - "history": IN HISTORY A FIGURE AND ITS TOKEN ARE ONE LINE (the lines and the orders that rest above them), a
//     pool's two amounts break only between the two, a short name is never cut, a name that is cut says the whole of
//     itself to the pointer, the time of day is never broken, and no table is wider than its pane;
//   - "sheet": THE CLOSE SHEET OPENS WITH THE FOCUS ON THE PART THAT IS CHOSEN (All), and no part that is not chosen
//     has a ring, as it opens and after another part is pressed;
//   - "coin": A COIN SHOWS ONE FACE: the front before it is turned over and the back after (the pointer over it, a
//     press on a token), by what is visible and by what is painted at the coin's corner;
//   - "orders": IN OPEN ORDERS A FIGURE AND ITS TOKEN ARE ONE LINE TOO (what is left, what a press collects, the
//     loan under a margin order), with short and with long names, the table no wider than its pane;
//   - "position": A POSITION'S ROW IS WHOLE WITHIN ITS PANE, with collateral of one token and of both, with short and
//     with long names: no cell's figures run out of the cell, nothing reaches outside the row, a figure is on one
//     line with its token, and a token is its coin and its short name; an amount wider than its cell (the widest,
//     in a window 1101 wide): its name gives way, cut with "…" and whole under the pointer, its figure never;
//   - "cover": A FORCED COVER AMONG THE PAST TRADES is a row as the others, its figures on one line, with History's
//     words for it on a line under them at the row's left, whole and in view when the row is scrolled to; its colour
//     is its side's (a sale's);
//   - "max": IN SPOT, MAX IS AN AMOUNT THE ORDER BUTTON TAKES, where the exchange charges over the fee (a purchase in
//     the market of a forced cover): the button is on after the press, and "You pay" is no more than what is held and
//     nearly all of it;
//   - "closed": A CLOSE SAYS ONE WORD, WITH THE ANSWERS IN THE ORDER A NODE SAYS THEM (the account again as it stands at
//     the press, the receipt with its block, and what the close changed after it): Close, All, of a long and of a
//     short says "Position closed" and nothing before it, with no row in the pane; Close 50% says "Position reduced"
//     and nothing else; where the receipt names no block, All says what the order did and never "Position closed";
//     with another's transaction before the close in its block (the account said as it stood under the close's own
//     block first: issue 2997) All still says "Position closed"; a loan that stands after the close is said only with
//     an answer of a later block, and until the word is said the position's row is marked as being worked (a thin
//     moving bar along its bottom edge, under its buttons and clear of the tab strip, that takes no room and turns
//     nothing off; where the device asks for less motion it stands still, drawn whole);
//   - "held": THE MARGIN FORM'S LINES GIVE WAY BEFORE THE FORM LEAVES THE WINDOW: where the form does not fit and there
//     is room for three lines, the lines are held to that room and scroll inside it, and nothing of the form is
//     behind the button's box; where the form fits nothing is held; where there is less room the form is as it was
//     and the cell is named with its pixels (a "note" line, no failure); the measure is taken again when the window
//     or the strip over the form changes, the lines staying where they were scrolled to; a drawing of the form that
//     changes none of its heights leaves the held lines alone; AT EVERY WIDTH the lines that say what the order costs
//     (its liq. price, what is paid, the fee) are kept at the foot of a held list, and the sign that more lines are a
//     scroll away is 2 px of a shade in the gap over them, darker than the panel in the dark scheme and in the light
//     one, over no line's letters, and gone at the end it speaks of; with room for three lines or fewer the list
//     begins with the kept lines and one sign stands over the first line in view;
//   - "rows": THE PERSON'S ROWS THAT COULD NOT BE READ ARE NEVER DRAWN AS "NOTHING THERE" (`show=norows`): both forms
//     say no figure and their button is off, whole and in view, saying so, and a press at it or at Max does nothing; a
//     pane has its mark and Refresh and never "none"; the Transfer, Close, pool, Deposit and Withdraw sheets say a dash
//     and are off with the reason within the dialog (a deposit only where the wallet's own figure is not said either);
//     the wallet's own words stand behind Details alone; Refresh, and the wallet saying the rows again with the page
//     open, bring them with no reload; signed out and an empty account are drawn as they were;
//   - "level": THE MARGIN LEVEL'S BAR SAYS WHAT ITS PARTS ARE: a pointer resting on the fill, the line, either end or the
//     figure is told what it is, with the person's own figure; the row is a button with its sign (44 high under a
//     finger) and a press, Enter or Space opens the guide: the same bar larger, each label where its part stands, the
//     level now and the forced-cover price as the form says it, whole within the window in dark and in light; it
//     closes by its own close, Escape and a press outside, the focus back on the row; one guide at a time;
//   - "profit": A POSITION SAYS WHAT ITS LOAN HAS WON OR LOST, with a network's flags, in dark and in light, at a
//     phone's two widths too: a shape, a sign and the share in the colour of a gain or of a loss, the row's own
//     figures, on one line within its row and clear of the rest of the row's head; a button with its sign (44 high
//     under a finger) that tells a resting pointer what it counts; a press, Enter or Space opens its guide, whole
//     within the window: the price now as the row says it and the interest so far, each beside its name, in words that
//     stand out from their ground; it closes by its own close, Escape and a press outside, the focus back on the
//     figure; "Near liq. price" beside the level of a position that is near, on one line; a loan that has not traded
//     says a dash, and its guide that one sentence. EX_SHOTS: a picture of each, and (pictures alone, nothing measured)
//     of the margin form filled in beside the row of a long and of a short;
//   - "heads": BALANCES IS HEADED BY WHAT STANDS BESIDE IT, on the sample page as with a network's flags: a Margin
//     column only where the margin of the market shown is open, the first figure "Spot" beside it and "Available"
//     where there is none;
//   - the strip is the same one row in Margin as in Spot;
//   - the way into Margin with the flags a network has: the Spot form offers Spot / Margin where the market's margin
//     is open, each form leads to the other, and a market whose margin is not open offers no switch;
//   - the Positions tab's count is of what its pane lists (collateral with nothing owed is no position);
//   - Close, All: a long's sale and its fee are all the account holds; a short buys what is owed with the interest
//     until it lands; "Position closed" with nothing owed after, and what is left is what the sheet said;
//   - a market order the market fills only in part says how much trades and how much comes back, before the press;
//   - the History table is no wider than its pane, with long token names; and History, the selected tab of the
//     account pane, is whole within its row of tabs (narrow: the row has moved to bring it there);
//   - two markets of the same two tokens: the Positions row names its market with its fee, within the window;
//   - a quote that could not be read: the margin button says so by the kind of what failed the read, and that text
//     is behind Details under it, the button still in view with them open;
//   - a press-through, pressing only what is in view: an order placed from the margin account; a refused order with
//     the button off, and the press it offers; where no amount passes, no press that would fail (the refusal's, Max
//     and its parts) and the press that mends it (Move) in view; collateral moved in;
//   - "stays": NOTHING UNDER THE HEAD OF THE MARGIN FORM MOVES: its lines are always there (a dim dash where there is
//     nothing to say; the balance both tokens of the market, a line each, a dim 0 of one the account has none of),
//     each one line of text at every width; a second token arriving, a token leaving, a loan opened, paid back in
//     full, and paid back by the sale of part of the collateral move no line of the head and none of Buy / Sell, the
//     kinds of order, the amount and the button; with names longer than their place the token's name gives way (cut
//     with "…", whole in its tip and at a press), never a figure, the rate or the line's own name; and the amount
//     stands where it stood while the most of an order is not said (a dash at "Max").
//   - "moves": THE MARGIN FORM WHILE THE MARKET MOVES AND THE PLUGIN'S ANSWERS COME LATE, read at every frame the
//     browser draws: the lines of what the order does have their places whatever figures there are, and keep their
//     figures until the new ones are there; the button stands at one place and is on only over a list that says what
//     the order does; a press sends the order with the worst price the fold showed; an amount typed over another
//     puts the button off until the page knows what that order does; a line that is seldom there scrolls inside the
//     list's own room; an order at the edge of what the account carries, which the market turns into a refused one
//     and back, moves neither the button nor the press of what the refusal offers, which stands in the room under
//     the button; and the page's words of the last press keep their room there while an offer is shown in it.
//   - "spot": THE SPOT FORM, BUILT THE SAME WAY, under the same reading at every frame: a market order's five places
//     and a limit order's four (where it fills to, or, while a figure that is no grid price is typed, where it rests,
//     is one place, kept empty at the list's foot once the field holds a grid price; the fee says a dash where nothing
//     is charged), whatever figures there are; THE PRICE'S FIELD, LEFT, TAKES THE GRID'S PRICE, and one press with a
//     figure off the grid still in the field sends one order at that price; the list keeps its figures until the new ones are there; the button
//     stands at one place, is on only over a list that says what the order does, and is off, saying the page is
//     checking the order, from a key until the answer; a press sends the order with the worst price the fold showed;
//     what an order hands back is a line more inside the list's own room, and stands in the room of how far one
//     order reaches where that is not said (a market just made), which is otherwise kept empty at the list's foot;
//     with names longer than their place every line is one line of text: the token's name gives way, the line's own
//     name and the figure stand whole.
//   ON A PHONE ONLY (390x844 and 402x670):
//   - "foot": WHAT AN ORDER DOES IS IN VIEW WITH THE BUTTON, a market order typed and nothing scrolled, in Spot and in
//     Margin, light and dark, a purchase and a sale: what is paid or got and the fee (in Margin also what the order
//     borrows or repays and its liq. price: all four, in every cell, with 8 px or more to spare) are whole in view
//     above the button, each on top at its own middle; the margin form in each state of its head (nothing owed; a
//     loan standing, the level a figure; a level that says words, which takes a line more); the amount and the total
//     stand side by side in boxes of one width, each box its figure alone, the token once on the label's line by its
//     coin and its name; no name and no figure of the form is cut; the row of parts is four presses of one width and
//     44 px, 25% / 50% / 75% / Max, no figure in them; the lines the margin form keeps at the foot of a held list
//     leave room to scroll to every other; THE ONE KEEP RULE, room by room, with and without a surcharge (first the
//     liq. price, then the fee, which with its surcharge is one unit of two lines, then what is paid or got; a unit
//     that does not fit whole is passed over); the spot form's list loses no line of its places to a gap; a window
//     lower than the form has the button in view all the same;
//   - "head": "MARGIN LEVEL" AND "LIQ. PRICE" SHARE ONE LINE OF THE MARGIN FORM'S HEAD, two pairs, each its name and
//     then its figure, the first from the head's left edge, the second ending at its right edge, 12 px or more
//     between them, nothing cut and the type the head's own: with nothing owed and with a loan standing (a figure in
//     all five places), light and dark; the level's row is pressed over 44 px and opens its guide. Where the two do
//     not fit one line (a level that says in words that it does not hold; every narrower window down to 300) they
//     are two lines, name left and figure right, whole, the same type; IN A SHORT WINDOW (402x670) THE HEAD OPENS
//     CLOSED to that line, 44 px high, its own press the whole of the head and nothing outside it, the level's row
//     keeping its press over it; pressed, it opens what is borrowed and the balance in place, the focus staying;
//   - "price" (also in a wide window, where the label stands over the box): THE PRICE'S LABEL STANDS INSIDE ITS BOX,
//     at the left, the figure written from the right and the token at the right, no line over the box, nothing cut,
//     in both forms and in every window down to 300 wide; the amount and the total keep their labels over theirs;
//   - "advanced" (also in a wide window, where the fold is a line of its own): ADVANCED IS A PRESS AT THE RIGHT END
//     OF THE ROW OF THE KINDS OF ORDER and has no line of its own: the word and its chevron, 44 px to a finger, on
//     the kinds' line; pressed it opens the fold's fields in view under the form's fields, pressed again it closes;
//     what is set inside the closed fold is a line of text; a stop has no press; where the row does not hold the
//     press (the mock-up's row of five; every narrower window down to 300) the fold keeps its own line and nothing
//     is made smaller;
//   - "most" (also in a wide window): THE MOST OF AN ORDER IS ASKED AT A PRESS AND NEVER KEPT OPEN: no question for
//     it is open, or was opened, while the margin form merely stands in view; a press of Max and of each per cent
//     opens one, closed at its first answer, and fills the amount with that part of the most, cut, an amount the
//     sample takes; awaited, the pressed part says so and nothing moves; a newer press overtakes; the form leaving
//     view closes the question; a press that finds nothing writes nothing and says the exchange's reason;
//   - "notice": THE WORD AT THE PAGE'S FOOT ("Bought ...", "Transferred") is whole within the window and lies neither
//     on the order button nor on its box, in both forms;
//   - "tabs": THE ACCOUNT PANE'S FIVE TABS ARE WHOLE within the pane, on one row, no name cut, each 44 px to a finger;
//   - "nochart": A CHART WITH NOTHING TO DRAW SAYS SO, its words whole within the chart's pane and in view;
//   - "same": THE ORDER BUTTON STANDS AT THE SAME PLACE IN BOTH FORMS where its box is kept at the window's foot;
//   - "offer": WHAT IS PRESSED UNDER THE BUTTON (what a refusal offers: "Max ..."; "Details" of a read that failed)
//     begins 8 px or more under the button, is 44 px high, and no part of it lies on the button;
//   - "bals": BALANCES: Deposit, Withdraw and Transfer are ONE ROW under the token's figures, each whole and 44 px
//     high; no figure and no name is cut or wrapped, every figure under its heading, the table no wider than its pane.
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import zlib from "node:zlib";

import { notAsItStood, reader, said, stood, taken } from "./frames.mjs";

const here = path.dirname(new URL(import.meta.url).pathname);
const at = process.env.EX_PLAYWRIGHT;
if (!at || !fs.existsSync(at)) {
    console.error(`ex-margin: EX_PLAYWRIGHT ${at ? `names ${at}, which is not there` : "is not set"}: the node_modules folder that holds playwright-core`);
    process.exit(2);
}
const pw = createRequire(path.join(at, path.sep))("playwright-core");
const FILE = process.env.EX_FILE ?? path.join(here, "..", "mock-dist", "index.html");
const ENGINES = (process.env.EX_ENGINES ?? "chromium,webkit").split(",");
// (EX_KEPT=1: only the measure of the kept box, at every size)
const ONLY_KEPT = !!process.env.EX_KEPT;
// (EX_ONLY: only the parts it names; a part with a name is otherwise walked wherever the kept box is not all there is)
const ONLY = process.env.EX_ONLY ? process.env.EX_ONLY.split(",") : null;
const part = (name) => (ONLY ? ONLY.includes(name) : !ONLY_KEPT);
// (EX_SHOTS: a folder that is there; the parts that keep pictures ("profit") write them into it, to be looked at)
const SHOTS = process.env.EX_SHOTS ?? "";
if (SHOTS && !fs.existsSync(SHOTS)) throw new Error(`EX_SHOTS names ${SHOTS}, which is not there`);
// (the third of a size: true = only the measure of the kept box is walked there. 1280x800: the window the fault was
// found in. 844x390: a phone on its side, where the form's own fields are more than what is left above the box.)
// 402x670: the exchange's frame on a phone under Home's bar. The parts of a phone's own rules (below: "foot" and after)
// are walked wherever the window is narrow, here too; of the rest, the measure of the kept box.
const SIZES = [[1280, 900], [1280, 800, true], [844, 390, true], [390, 844], [402, 670, true]]; // prettier-ignore
if (!fs.existsSync(FILE)) throw new Error("no mock build: run `yarn mock` first");

/** The states of the margin form the button is measured in: a name, and the mock's address for it. */
const STATES = [
    ["nothing owed", "margin=none"],
    ["a limit order with a position", "margin=long&type=limit&amount=0.01"],
    ["a market order with a position", "margin=long&type=market&amount=0.01"],
    ["the tallest refusal", "margin=long&type=limit&side=sell&price=70000&amount=0.2"],
    ["no amount passes: the smallest order is too large", "margin=waiting&type=limit&amount=0.01"],
    ["no amount passes: collateral is missing", "margin=small&type=market&amount=0.01"],
    ["near the forced-cover price", "margin=risk&type=limit&amount=0.01"],
    ["a short", "margin=short&type=limit&amount=0.01"],
    ["a quote that could not be read", "margin=long&type=limit&amount=0.01&unread=lost"],
];

const results = [];
let failed = 0;
// EVERY WAY OUT CLOSES THE BROWSER THE WALK LAUNCHED, with its contexts and pages: an error thrown and a stop from
// outside too (the walk itself closes each page as its step ends, and each context after its window).
let launched = null;
const leave = (code) => void Promise.resolve(launched?.close()).catch(() => {}).finally(() => process.exit(code));
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => leave(130));
process.on("uncaughtException", (e) => (console.error(e), leave(1)));
for (const engine of ENGINES) {
    // (the key that goes from control to control: WebKit, as Safari does unless told otherwise, goes with Tab alone
    // only to fields, and with Option to every control)
    const TAB = engine === "webkit" ? "Alt+Tab" : "Tab";
    const browser = await pw[engine].launch({ headless: true });
    launched = browser;
    for (const [width, height, keptOnly = ONLY_KEPT] of SIZES) {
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

        /**
         * HOW HIGH A CONTROL IS TO A FINGER, in px: the run of the window's rows through the control's own middle at which a
         * press is the control's (its own height and the room it is pressed over besides, wherever that room lies: over
         * it, under it or both). 0: a press at its middle is not its own.
         */
        const pressHigh = (page, selector) =>
            page.evaluate((s) => {
                const e = document.querySelector(s), b = e?.getBoundingClientRect(); // prettier-ignore
                if (!b) return 0;
                const x = b.left + b.width / 2, mid = b.top + b.height / 2, own = (y) => { const top = document.elementFromPoint(x, y); return !!top && e.contains(top); }; // prettier-ignore
                if (!own(mid)) return 0;
                let over = 0, under = 0; // prettier-ignore
                while (over < 60 && own(mid - over - 1)) over++;
                while (under < 60 && own(mid + under + 1)) under++;
                return over + under + 1;
            }, selector);
        /** A press of what a person can see (scrolled to first, as a person would), with no wait of a fixed time. */
        const tap = async (page, selector) => {
            await page.locator(selector).first().scrollIntoViewIfNeeded();
            const it = await seen(page, selector);
            ok(it.there && it.under <= 0 && it.top >= 0 && it.onTop, `${selector} is pressed but is not in view`, it);
            if (it.there) await page.locator(selector).first().click();
        };
        /** A page of the mock at an address, as soon as its form is there (no wait of a fixed time; `there`: what is waited for instead, on a network with no market, which has no form). `high`: in a window of that height. */
        const fresh = async (query, { tab = "order", high = height, device = null, there = "#form #go" } = {}) => {
            const page = await context.newPage();
            page.on("pageerror", (e) => ok(false, `a page error at ${query}`, e.message));
            if (high !== height) await page.setViewportSize({ width, height: high });
            // (the device's own scheme, where a walk says one: the page honours it while the person has set none)
            if (device) await page.emulateMedia({ colorScheme: device });
            await page.goto(`file://${FILE}?tick=off&${query}${narrow ? `&tab=${tab}` : ""}`);
            await page.waitForSelector(there, { state: "attached" });
            return page;
        };
        /** How well an element's ink stands out from what is behind it (the contrast of the two colours; null: one could not be read). */
        const contrast = (page, selector) =>
            page.evaluate((s) => {
                const rgb = (text) => { const m = /^rgba?\(([^)]+)\)$/.exec(text); const p = m ? m[1].split(/[\s,/]+/).filter(Boolean).map(Number) : []; return p.length >= 3 ? { c: p.slice(0, 3), a: p[3] ?? 1 } : null; }; // prettier-ignore
                const light = ({ c }) => { const [r, g, b] = c.map((v) => (v / 255 <= 0.03928 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4)); return 0.2126 * r + 0.7152 * g + 0.0722 * b; }; // prettier-ignore
                const e = document.querySelector(s), ink = e && rgb(getComputedStyle(e).color);
                let behind = null;
                for (let n = e; n && !behind; n = n.parentElement) { const b = rgb(getComputedStyle(n).backgroundColor); if (b && b.a === 1) behind = b; } // prettier-ignore
                if (!ink || ink.a !== 1 || !behind) return null;
                const [more, less] = [light(ink), light(behind)].sort((x, y) => y - x);
                return Math.round(((more + 0.05) / (less + 0.05)) * 100) / 100;
            }, selector);
        /** The first figure a text says. */
        const num = (text) => Number((/[\d,]*\.?\d+/.exec(text ?? "") ?? ["NaN"])[0].replaceAll(",", ""));

        // ---- "opens": THE PANES END AT THE WINDOW'S EDGE WHEN THE EXCHANGE OPENS. Three columns: the past trades and the
        // account pane are whole within the window with the page not scrolled, in Spot and in Margin, whatever the form
        // beside them needs (a margin form can be taller than both rows of panes: `TALL` with Advanced opened) and whatever the strip's
        // height (long names make it two lines); and in the frame under Home's bar, 44 px shorter (with a strip of one
        // line: two lines and the bar are more than a window of 800 has room for, and the page is longer by a little).
        // The chart keeps a height it can be read at, the panes stand under the chart and the book and not over them,
        // THE POOL TAB STILL DRAWS ITS CHARTS, whole within the window (it is the chart above that gave way), and THE
        // BOOK SHOWS THE LEVELS THAT FIT, each whole: none is cut through at the panel's edge.
        if (part("opens") && width > 1100) {
            // (the form that is taller than both rows of panes in a window of 800: in a short window the margin form is
            // denser and its lines are held to the whole lines that fit, so with a limit order over what the account
            // carries it ends about where the panes do; with Advanced opened, by its press, it is taller by far)
            const TALL = "margin=long&tokens=long&type=limit&amount=0.05&price=60000";
            const advanced = async (page) => {
                await tap(page, "#form #adv");
                await page.waitForSelector("#form #advbox");
                await page.evaluate(() => scrollTo(0, 0));
                await page.waitForFunction(() => scrollY === 0);
            };
            for (const [state, query, frame, adv] of [["Spot", "", true], ["Margin, nothing owed", "margin=none", true], ["Margin, a position", "margin=long", true], ["History, a position", "margin=long&atab=history", true], ["the Pool tab", "atab=pool", true], ["long names", "tokens=long", false], ["long names, a position", "margin=long&tokens=long", false], ["long names, a position, a limit order over what the account carries", TALL, false], ["long names, a position, a limit order over what the account carries, Advanced opened", TALL, false, true]]) {
                for (const high of frame ? [height, height - 44] : [height]) {
                    const page = await fresh(query, { high });
                    await page.waitForFunction(() => document.querySelectorAll("#traderows .tr").length > 3);
                    if (adv) await advanced(page);
                    if (query === "atab=pool") await page.waitForSelector("#poolsize");
                    const at = await page.evaluate(() => {
                        const box = (s) => { const e = document.querySelector(s), b = e?.getBoundingClientRect(); return b ? { top: Math.round(b.top), bottom: Math.round(b.bottom) } : null; }; // prettier-ignore
                        const trades = document.querySelector("#trades").getBoundingClientRect();
                        const rows = [...document.querySelectorAll("#traderows .tr")].filter((r) => r.getBoundingClientRect().bottom <= Math.min(trades.bottom, innerHeight) + 0.5).length;
                        // (the book's levels: each whole within its side of the book)
                        const cut = [], levels = [];
                        for (const side of document.querySelectorAll("#asks, #bids")) {
                            const edge = side.getBoundingClientRect(), all = [...side.querySelectorAll(".lv")]; // prettier-ignore
                            levels.push(all.length);
                            for (const level of all) { const b = level.getBoundingClientRect(); if (b.top < edge.top - 0.5 || b.bottom > edge.bottom + 0.5) cut.push(level.textContent); } // prettier-ignore
                        }
                        return { window: innerHeight, scrolled: Math.round(scrollY), strip: box("#strip"), chart: box("#chart"), book: box("#book"), trades: box("#trades"), account: box("#account"), form: box("#form"), rows, pool: box("#poolchart svg"), cut, levels };
                    });
                    ok(at.scrolled === 0 && at.trades.bottom <= at.window && at.account.bottom <= at.window, `as the exchange opens, the trades or the account pane end below the window's edge: ${state}, ${high} high`, at);
                    ok(at.chart.bottom - at.chart.top >= 300 && at.trades.bottom - at.trades.top >= 220 && at.rows >= 3 && at.trades.top >= at.book.bottom && at.account.top >= at.chart.bottom, `as the exchange opens, the chart or the trades have no height to be read at, or the panes are not under them: ${state}, ${high} high`, at);
                    if (query === "atab=pool") ok(!!at.pool && at.pool.bottom - at.pool.top >= 160 && at.pool.bottom <= at.account.bottom, `as the exchange opens on the Pool tab, its charts are not drawn whole: ${high} high`, at);
                    ok(at.cut.length === 0 && at.levels.length === 2 && at.levels.every((l) => l >= 3 && l <= 7), `as the exchange opens, a level of the book is cut at the panel's edge, or a side has fewer than three: ${state}, ${high} high`, { cut: at.cut, levels: at.levels, book: at.book });
                    await page.close();
                }
            }
            // (THE WALK'S OWN PREMISES: in a window of 800 the margin form of `TALL`, Advanced opened, is taller than
            // both rows of panes, and long names make the strip higher than one line; else the two faults these
            // states are for would not be seen)
            const page = await fresh(TALL);
            await page.waitForFunction(() => document.querySelectorAll("#traderows .tr").length > 3);
            await advanced(page);
            const premise = await page.evaluate(() => ({ form: Math.round(document.querySelector("#form").getBoundingClientRect().bottom), panes: Math.round(document.querySelector("#trades").getBoundingClientRect().bottom), strip: Math.round(document.querySelector("#strip").getBoundingClientRect().height) }));
            ok((height > 800 || premise.form > premise.panes) && premise.strip > 70, "the walk's premise: the margin form is no taller than the panes, or long names leave the strip one line", premise);
            await page.close();
        }

        // ---- "total": A MARKET ORDER'S TOTAL IS THE TRADE'S OWN FIGURE, in both forms. The amount typed: a buy pays the
        // Total and the fee, to the cent ("You pay"); the Total is the amount at the average price the form says, and it
        // is NOT the amount at the best offer's price (the pool trades before the book: that the two differ here is the
        // walk's premise). A sale gets the Total ("You get"). The total typed: the box keeps what was typed, and the
        // amount is what trades for it, to the cent. (THE TOTAL'S BOX IS CUT, NEVER ROUNDED UP: a box of two places says
        // no more than the trade's figure, and less than a cent under it.)
        if (part("total") && !keptOnly) {
            for (const [form, query, typed, sum] of [["Spot", "", "0.2", "500"], ["Margin", "margin=none", "0.01", "300"]]) {
                const page = await fresh(query);
                const read = () =>
                    page.evaluate(() => {
                        const text = (s) => document.querySelector(s)?.textContent ?? null, best = document.querySelector("#asks .lv:last-child span")?.textContent ?? null; // prettier-ignore
                        return { amount: document.querySelector("#amount").value, total: document.querySelector("#total")?.value ?? null, avg: text("#avg"), est: text("#est"), word: text("#l-est"), fee: text("#fee"), best };
                    });
                // (settled: two looks a moment apart read the same, and the form has an answer)
                const settled = () =>
                    page.waitForFunction(() => {
                        const now = [document.querySelector("#amount").value, document.querySelector("#total")?.value, document.querySelector("#est")?.textContent, document.querySelector("#avg")?.textContent].join("|"), same = globalThis.walkWas === now; // prettier-ignore
                        globalThis.walkWas = now;
                        return same && !now.includes("—");
                    }, null, { polling: 300 }); // prettier-ignore
                await tap(page, ".types button:nth-child(2)");
                await page.waitForSelector("#r-avg");
                await page.fill("#amount", typed);
                await settled();
                const buy = await read(), T = num(buy.total), F = num(buy.fee), E = num(buy.est), A = num(buy.avg), B = num(buy.best), N = Number(typed); // prettier-ignore
                ok(buy.word === "You pay" && E - F - T > -0.00006 && E - F - T < 0.01, `${form}, a market buy: the Total and the fee are not what "You pay" says (the Total says more than the trade's figure, or a cent or more under it)`, buy);
                ok(Math.abs(T - A * N) <= 0.011 + N * 0.005, `${form}, a market buy: the Total is not the amount at the average price the form says`, buy);
                ok(Math.abs(B * N - T) > 0.05, `${form}: the walk's premise, the trade's total differs from the amount at the best offer's price`, buy);
                // the total typed
                await page.fill("#total", sum);
                await settled();
                const paid = await read();
                ok(paid.total === sum && Math.abs(num(paid.est) - num(paid.fee) - Number(sum)) <= 0.005 && paid.amount !== typed && num(paid.amount) > 0, `${form}, a market buy with the total typed: the amount is not what trades for it`, paid);
                // a sale gets the total
                await tap(page, ".sides .s");
                await page.fill("#amount", typed);
                await settled();
                const sale = await read();
                ok(sale.word === "You get" && num(sale.est) - num(sale.total) > -0.00006 && num(sale.est) - num(sale.total) < 0.01 && num(sale.total) > 0, `${form}, a market sale: the Total is not what "You get" says (it says more, or a cent or more under it)`, sale);
                await page.close();
            }
        }

        // ---- "history": IN HISTORY A FIGURE AND ITS TOKEN ARE ONE LINE, in the lines and in the orders that rest above
        // them: the figure whole, its token right after it on the same line, both within their cell and the pane. What a
        // pool took or gave is two such, on one line or two, never more. A SHORT NAME IS NEVER CUT, and is whole within
        // its cell; a name that is cut says the whole of itself to the pointer. The time of day is never broken. No
        // table is wider than the pane, which does not scroll sideways. Where names are cut (three columns), neither the
        // time's column nor the market's has room to spare. (The premises: the short-names state has a pool's line, an
        // order that rests and a name of more than five letters; with long names a name is cut.)
        if (part("history") && !keptOnly) {
            for (const [state, query, long] of [["short names", "atab=history", false], ["a position", "margin=long&atab=history", false], ["long names", "tokens=long&atab=history", true], ["long names, a cover", "margin=covered&tokens=long&atab=history", true]]) {
                const page = await fresh(query, { tab: "account" });
                await page.waitForSelector("#hlines tbody tr");
                await page.evaluate(() => document.fonts.ready.then(() => true));
                const read = await page.evaluate(() => {
                    const pane = document.querySelector("#acct"), edge = pane.getBoundingClientRect();
                    const boxes = (node) => { const r = document.createRange(); r.selectNodeContents(node); return [...r.getClientRects()].filter((b) => b.width > 0); }; // prettier-ignore
                    const mid = (b) => (b.top + b.bottom) / 2;
                    const split = [], out = [], shortCut = [], untold = [], broken = [], pool = [];
                    let amounts = 0, cut = 0, longNames = 0;
                    for (const tok of pane.querySelectorAll("#hlines td .tok, #hresting td .tok")) {
                        const t = tok.getBoundingClientRect(), cell = tok.closest("td").getBoundingClientRect(), name = tok.querySelector(".nm"), text = name?.textContent ?? ""; // prettier-ignore
                        if (!t.width || !name) continue;
                        // (the name: cut or whole)
                        const n = name.getBoundingClientRect(), isCut = name.scrollWidth > name.clientWidth + 1 || name.scrollHeight > name.clientHeight + 1; // prettier-ignore
                        if (text.length > 5) longNames++;
                        if (isCut) cut++;
                        if (text.length <= 5 && (isCut || n.left < cell.left - 0.5 || n.right > cell.right + 0.5)) shortCut.push(tok.closest("td").textContent);
                        if (isCut && !tok.title.includes(text)) untold.push(`${text}: ${tok.title}`);
                        // (the figure the token is of: the text right before it; the two tokens of a market's name have none)
                        let before = tok.previousSibling;
                        while (before && !(before.nodeType === 3 && /\d/.test(before.textContent))) before = before.nodeType === 3 ? before.previousSibling : null;
                        if (!before) continue;
                        amounts++;
                        const f = boxes(before), says = before.textContent + " " + text;
                        if (f.length !== 1 || Math.abs(mid(f[0]) - mid(t)) > 6 || f[0].right > t.left + 1) split.push(says);
                        else if (f[0].left < cell.left - 0.5 || t.right > cell.right + 0.5 || t.right > edge.right + 0.5 || f[0].left < edge.left - 0.5) out.push(says);
                    }
                    // (the time of day: one piece)
                    for (const cell of pane.querySelectorAll("#hlines tbody td:first-child")) {
                        const walk = document.createTreeWalker(cell, NodeFilter.SHOW_TEXT);
                        for (let node = walk.nextNode(); node; node = walk.nextNode()) if (/\d:\d\d/.test(node.textContent) && boxes(node).length !== 1) broken.push(node.textContent);
                    }
                    // (the room a column has over what stands in it: the time's, over the wider of its two pieces; the
                    // market's, over the widest of its names as they are drawn)
                    const inner = (cell) => { const c = getComputedStyle(cell); return cell.clientWidth - parseFloat(c.paddingLeft) - parseFloat(c.paddingRight); }; // prettier-ignore
                    let timeSpare = null, marketSpare = null, twoLines = false;
                    for (const cell of pane.querySelectorAll("#hlines tbody td:first-child")) {
                        const pieces = [...cell.children].map((e) => e.getBoundingClientRect());
                        if (pieces.length !== 2) continue;
                        twoLines ||= pieces[1].top > pieces[0].top + 6;
                        timeSpare = Math.min(timeSpare ?? Infinity, Math.round(inner(cell) - Math.max(pieces[0].width, pieces[1].width)));
                    }
                    for (const cell of pane.querySelectorAll("#hlines tbody td:nth-child(3)")) {
                        const names = cell.querySelector(".pair")?.getBoundingClientRect();
                        if (names?.width) marketSpare = Math.min(marketSpare ?? Infinity, Math.round(inner(cell) - names.width));
                    }
                    // (a pool's line: the lines its two amounts stand on)
                    for (const row of pane.querySelectorAll('#hlines tr[data-what="ENTER"], #hlines tr[data-what="EXIT"]')) {
                        // (the lines of the cell: the middles of its pieces, each amount with its token and the sign between
                        // them; a new line where one is 10 px lower)
                        const mids = [...row.children[3].childNodes].flatMap((piece) => (piece.nodeType === 3 ? boxes(piece) : [piece.getBoundingClientRect()])).filter((b) => b.width > 0).map(mid).sort((a, b) => a - b); // prettier-ignore
                        pool.push({ tokens: row.children[3].querySelectorAll(".tok").length, lines: mids.filter((m, i) => i === 0 || m - mids[i - 1] > 10).length, high: Math.round(row.getBoundingClientRect().height) });
                    }
                    const tables = [...pane.querySelectorAll("table")].map((t) => Math.ceil(t.getBoundingClientRect().width));
                    return { split, out, shortCut, untold, broken: [...new Set(broken)], pool, amounts, cut, longNames, timeSpare, marketSpare, twoLines, resting: pane.querySelectorAll("#hresting tbody tr").length, tables, pane: pane.clientWidth, scrolls: pane.scrollWidth - pane.clientWidth };
                });
                ok(read.amounts > 5 && read.split.length === 0, `History, ${state}: a figure and its token are not on one line`, read.split.slice(0, 4));
                ok(read.out.length === 0, `History, ${state}: a figure or its token is outside its cell or the pane`, read.out.slice(0, 4));
                ok(read.shortCut.length === 0, `History, ${state}: a short name is cut`, read.shortCut.slice(0, 4));
                ok(read.untold.length === 0, `History, ${state}: a name that is cut does not say the whole of itself to the pointer`, read.untold.slice(0, 4));
                ok(read.broken.length === 0, `History, ${state}: the time of day is broken over two lines`, read.broken.slice(0, 4));
                ok(read.pool.every((l) => l.tokens === 2 && l.lines <= 2), `History, ${state}: a pool's line is not its two amounts on one line or two`, read.pool);
                ok(read.tables.every((t) => t <= read.pane) && read.scrolls <= 0, `History, ${state}: a table is wider than the pane`, { tables: read.tables, pane: read.pane, scrolls: read.scrolls });
                // (three columns, where the table is short of room: the time stands on two lines in a column of no more
                // than they need, and the market's column has no more than its names need: the room goes to the names)
                if (width > 1100 && width < 1500 && read.cut > 0) ok(read.twoLines && read.timeSpare !== null && read.timeSpare <= 2 && read.marketSpare !== null && read.marketSpare <= 2, `History, ${state}: names are cut while the time's or the market's column has room to spare`, { time: read.timeSpare, market: read.marketSpare, twoLines: read.twoLines });
                if (long) ok(read.cut > 0, `History, ${state}: the walk's premise, a long name is cut`, read);
                else if (state === "short names") ok(read.pool.length > 0 && read.resting > 0 && read.longNames > 0, `History, ${state}: the walk's premise, a pool's line, an order that rests and a name of more than five letters`, read);
                await page.close();
            }
        }
        // ---- "sheet": THE CLOSE SHEET OPENS WITH THE FOCUS ON THE PART THAT IS CHOSEN. The browser gives the focus to a
        // sheet's first control, which here is "25%", and one engine (WebKit) draws its ring around what was given the
        // focus so: a ring around 25% with All chosen. The focus is on All; nothing that is not chosen is ringed; and
        // after another part is pressed nothing but that part is.
        if (part("sheet") && !keptOnly) {
            const page = await fresh("margin=long&atab=positions", { tab: "account" });
            await page.waitForSelector("#positions [data-close]");
            const look = () =>
                page.evaluate(() => {
                    const on = document.activeElement, says = (e) => e?.getAttribute("data-v") ?? e?.id ?? e?.tagName ?? null; // prettier-ignore
                    const ringed = [...document.querySelectorAll("#dlg :focus-visible")];
                    return { focus: says(on), chosen: says(document.querySelector('#c-part [aria-pressed="true"]')), ringed: ringed.map(says), wrong: ringed.filter((e) => e.getAttribute("aria-pressed") === "false").map(says) };
                });
            await tap(page, "#positions [data-close]");
            await page.waitForSelector("#dlg #c-part");
            const opened = await look();
            ok(opened.chosen === "100" && opened.focus === "100" && opened.wrong.length === 0, "the Close sheet opens with the focus, or a ring, on a part that is not the chosen one", opened);
            await tap(page, '#dlg #c-part [data-v="50"]');
            await page.waitForFunction(() => document.querySelector('#c-part [aria-pressed="true"]')?.getAttribute("data-v") === "50");
            const pressed = await look();
            ok(pressed.wrong.length === 0 && pressed.focus !== "100" && pressed.focus !== "25", "after another part of the Close sheet is pressed, a part that is not chosen has the focus or a ring", pressed);
            await page.close();
        }

        // ---- "coin": A COIN SHOWS ONE FACE. Before it is turned over, the front: the back is not visible, and what is
        // PAINTED at the coin's corner, where the back's rounded square reaches and the round front does not, is what
        // is painted beside the coin. Turned over (the pointer over it; and a press on a token that stands in no
        // control), the back: the front is not visible, and the corner is painted otherwise. (An engine that paints
        // the page with no depth drew the face turned away too, on top: seen in Playwright's WebKit.) With less motion
        // asked for, a face changes at once.
        if (part("coin") && !keptOnly) {
            const page = await fresh("", { tab: "book" });
            const COIN = "#pair .coin.turns";
            await page.waitForSelector(COIN);
            await page.waitForFunction((s) => [...document.querySelectorAll(`${s} img`)].every((i) => i.complete), COIN);
            const faces = (selector) =>
                page.evaluate((s) => {
                    const coin = document.querySelector(s), b = coin.getBoundingClientRect(), look = (e) => (e ? getComputedStyle(e).visibility : null); // prettier-ignore
                    return { front: look(coin.querySelector(".face:not(.back)")), back: look(coin.querySelector(".face.back")), turn: new DOMMatrixReadOnly(getComputedStyle(coin.querySelector(".faces")).transform).m11, left: b.left, top: b.top, size: b.width };
                }, selector);
            /** What is painted at a point: the bytes of a picture of that one point. */
            const painted = async (x, y) => (await page.screenshot({ clip: { x: Math.floor(x), y: Math.floor(y), width: 1, height: 1 } })).toString("hex");
            /** The coin's corner (inside the back's rounded square, outside the front's circle) and a point beside the coin. */
            const corner = async (at) => ({ corner: await painted(at.left + 2, at.top + 2), beside: await painted(at.left - 3, at.top + at.size / 2) });
            const turned = (selector) => page.waitForFunction((s) => { const c = document.querySelector(s); return new DOMMatrixReadOnly(getComputedStyle(c.querySelector(".faces")).transform).m11 < -0.999 && getComputedStyle(c.querySelector(".face.back")).visibility === "visible"; }, selector); // prettier-ignore
            await page.mouse.move(1, 1);
            const before = await faces(COIN), was = await corner(before);
            ok(before.size >= 24 && before.turn > 0.999, "the walk's premise: the strip's coin is large enough to read its corner, and not turned", before);
            ok(before.front === "visible" && before.back === "hidden", "a coin that is not turned over: its back is visible, or its front is not", before);
            ok(was.corner === was.beside, "a coin that is not turned over: something is painted at its corner, where only the back's square reaches", was);
            // the pointer over it: turned over
            await page.mouse.move(before.left + before.size / 2, before.top + before.size / 2);
            await turned(COIN);
            const over = await faces(COIN), now = await corner(over);
            ok(over.front === "hidden" && over.back === "visible", "a coin turned over: its front is visible, or its back is not", over);
            ok(now.corner !== now.beside, "a coin turned over: nothing of the back is painted at its corner", now);
            await page.mouse.move(1, 1);
            // a press on a token that stands in no control turns its coin
            const HEAD = "#bk-a .tok";
            const head = await faces(`${HEAD} .coin.turns`);
            await tap(page, HEAD);
            await turned(`${HEAD} .coin.turns`);
            const pressed = await faces(`${HEAD} .coin.turns`);
            ok(head.front === "visible" && head.back === "hidden" && pressed.front === "hidden" && pressed.back === "visible", "a token pressed: before it the back is visible, or after it the front is", { head, pressed });
            // (a face changes at the half of the turn: before it the coin is edge on, and neither face is the wrong one)
            const half = await page.evaluate((s) => { const c = document.querySelector(s); return { wait: parseFloat(getComputedStyle(c.querySelector(".face")).transitionDelay), turn: parseFloat(getComputedStyle(c.querySelector(".faces")).transitionDuration) }; }, COIN); // prettier-ignore
            ok(half.turn > 0 && Math.abs(half.wait * 2 - half.turn) < 0.001, "a coin's face does not change at the half of its turn", half);
            // less motion asked for: a face changes at once
            await page.emulateMedia({ reducedMotion: "reduce" });
            const still = await page.evaluate((s) => { const c = getComputedStyle(document.querySelector(`${s} .face`)); return { property: c.transitionProperty, delay: c.transitionDelay, duration: c.transitionDuration }; }, COIN); // prettier-ignore
            ok(still.property === "none" || (parseFloat(still.delay) === 0 && parseFloat(still.duration) === 0), "with less motion asked for, a coin's face waits before it changes", still);
            await page.close();
        }
        // ---- "orders": IN OPEN ORDERS A FIGURE AND ITS TOKEN ARE ONE LINE TOO: what is left of an order, what a press
        // collects ("Collect" may stand over its amount: the amount is not broken from its token), the loan under an
        // order of the Margin account. With short and with long names; the table no wider than its pane. (The premise,
        // on a wide page: an order with something to collect is there.)
        if (part("orders") && !keptOnly) {
            for (const [state, query] of [["short names", "atab=orders"], ["long names", "tokens=long&atab=orders"], ["a margin order that waits", "margin=waiting&atab=orders"]]) {
                const page = await fresh(query, { tab: "account" });
                await page.waitForSelector("#acct tr[data-mark]");
                await page.evaluate(() => document.fonts.ready.then(() => true));
                const read = await page.evaluate(() => {
                    const pane = document.querySelector("#acct"), edge = pane.getBoundingClientRect();
                    const boxes = (node) => { const r = document.createRange(); r.selectNodeContents(node); return [...r.getClientRects()].filter((b) => b.width > 0); }; // prettier-ignore
                    const mid = (b) => (b.top + b.bottom) / 2;
                    const split = [], out = [];
                    let amounts = 0;
                    for (const tok of pane.querySelectorAll("table .tok")) {
                        const t = tok.getBoundingClientRect();
                        if (!t.width) continue;
                        let before = tok.previousSibling;
                        while (before && !(before.nodeType === 3 && /\d/.test(before.textContent))) before = before.nodeType === 3 ? before.previousSibling : null;
                        if (!before) continue;
                        amounts++;
                        const f = boxes(before), says = before.textContent + " " + tok.textContent;
                        if (f.length !== 1 || Math.abs(mid(f[0]) - mid(t)) > 6 || f[0].right > t.left + 1) split.push(says);
                        else if (t.right > edge.right + 0.5 || f[0].left < edge.left - 0.5) out.push(says);
                    }
                    const tables = [...pane.querySelectorAll("table")].map((t) => Math.ceil(t.getBoundingClientRect().width));
                    return { split, out, amounts, collect: [...pane.querySelectorAll("[data-collect]")].filter((b) => b.getBoundingClientRect().width > 0 && b.querySelector(".tok")).length, tables, pane: pane.clientWidth, scrolls: pane.scrollWidth - pane.clientWidth };
                });
                ok(read.amounts > 2 && read.split.length === 0, `Open orders, ${state}: a figure and its token are not on one line`, read.split.slice(0, 4));
                ok(read.out.length === 0 && read.tables.every((t) => t <= read.pane) && read.scrolls <= 0, `Open orders, ${state}: an amount is outside the pane, or the table is wider than it`, { out: read.out.slice(0, 4), tables: read.tables, pane: read.pane, scrolls: read.scrolls });
                if (!narrow && state !== "a margin order that waits") ok(read.collect > 0, `Open orders, ${state}: the walk's premise, an order with something to collect`, read);
                await page.close();
            }
        }
        // ---- "position": A POSITION'S ROW IS WHOLE WITHIN ITS PANE. Its cells are of a few widths and its figures of
        // many: collateral may be of both tokens, each with eight places and a name as long as names are shown. No
        // cell's figures run out of the cell (into the next one, or past the pane's edge, where they would be cut);
        // nothing of the row reaches outside the row; a figure is on one line with its token; a token is its coin and
        // its short name (never its handle written out, and so never a pool's "ex.#n"), and a name that is short is
        // not cut. (The premise: the collateral is of as many tokens as the state says.) On a wide page also at 1101
        // wide, the narrowest window of three columns, where the pane and so the cells are at their least: there the
        // widest amount (`margin=wide`: a figure of eight places under a name longer than names are shown) is wider
        // than its cell, AND THE NAME GIVES WAY, THE FIGURE NEVER. And with BOTH tokens by names longer than names are
        // shown (`tokens=longest`) the two in the row's head give way in a narrow window: the row is no wider than its pane.
        // (What runs out of a cell is what is SEEN to: a name cut with "…" ends where it is cut.)
        if (part("position") && !keptOnly) {
            const WIDEST = "a short of dust, both tokens held, the widest amounts under long names";
            const LONGEST = "a long, both tokens by names longer than names are shown";
            for (const [state, query, tokens, long] of [["a long", "margin=long&atab=positions", 1, false], ["both tokens held", "margin=both&atab=positions", 2, false], ["both tokens held, long names", "margin=both&tokens=long&atab=positions", 2, true], ["a short", "margin=short&atab=positions", 1, false], ["a short, long names", "margin=short&tokens=long&atab=positions", 1, true], ["an order that waits", "margin=waiting&atab=positions", 1, false], [WIDEST, "margin=wide&atab=positions", 2, true], [LONGEST, "margin=long&tokens=longest&atab=positions", 1, true]]) {
                const page = await fresh(query, { tab: "account" });
                await page.waitForSelector("#positions .pos [data-coll]");
                await page.evaluate(() => document.fonts.ready.then(() => true));
                // (the narrow window, and for the two long names a window 360 wide as well: names are measured a little narrower
                // by one engine than by the other, and at 360 the two side by side are wider than the row in both)
                for (const across of narrow ? (state === LONGEST ? [width, 360] : [width]) : [width, 1101]) {
                    if (across !== width) await page.setViewportSize({ width: across, height });
                    const at = across === width ? state : `${state}, ${across} wide`;
                    const read = await page.evaluate(() => {
                        const pane = document.querySelector("#acct"), row = document.querySelector("#positions .pos"), box = row.getBoundingClientRect(), pad = getComputedStyle(row); // prettier-ignore
                        const left = box.left + parseFloat(pad.paddingLeft), right = box.right - parseFloat(pad.paddingRight);
                        const boxes = (node) => { const r = document.createRange(); r.selectNodeContents(node); return [...r.getClientRects()].filter((b) => b.width > 0); }; // prettier-ignore
                        const mid = (b) => (b.top + b.bottom) / 2, says = (e) => (e.textContent ?? "").trim().slice(0, 40);
                        /** A box as it is SEEN: cut to every box around it, from `from` up to `within`, that cuts what runs out of it. */
                        const cutTo = (b, from, within) => {
                            let left = b.left, right = b.right; // prettier-ignore
                            for (let e = from; e && e !== within; e = e.parentElement) {
                                if (getComputedStyle(e).overflowX === "visible") continue;
                                const c = e.getBoundingClientRect();
                                left = Math.max(left, c.left);
                                right = Math.min(right, c.right);
                            }
                            return { left, right };
                        };
                        /** Everything drawn under a node, text and boxes, each as it is seen. */
                        const shown = (within) => {
                            const all = [], walker = document.createTreeWalker(within, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT); // prettier-ignore
                            for (let node = walker.nextNode(); node; node = walker.nextNode()) {
                                for (const b of node.nodeType === 3 ? boxes(node) : [node.getBoundingClientRect()]) {
                                    const s = cutTo(b, node.parentElement, within);
                                    if (b.width > 0 && s.right > s.left) all.push(s);
                                }
                            }
                            return all;
                        };
                        const split = [], outside = [], over = [], bare = [], cut = [], names = [];
                        let amounts = 0;
                        for (const tok of row.querySelectorAll(".tok")) {
                            const t = tok.getBoundingClientRect(), name = tok.querySelector(":scope > .nm");
                            if (!t.width) continue;
                            if (tok.classList.contains("full") || !tok.querySelector(":scope > .coin")?.getBoundingClientRect().width || !name?.textContent || /#\d/.test(tok.textContent)) bare.push(says(tok));
                            else if (name.classList.contains("short") && name.scrollWidth > name.clientWidth) cut.push(says(tok));
                            let before = tok.previousSibling;
                            while (before && !(before.nodeType === 3 && /\d/.test(before.textContent))) before = before.nodeType === 3 ? before.previousSibling : null;
                            if (!before) continue;
                            amounts++;
                            const f = boxes(before);
                            if (f.length !== 1 || Math.abs(mid(f[0]) - mid(t)) > 6 || f[0].right > t.left + 1) split.push(before.textContent + " " + tok.textContent);
                            // (an amount of a cell: how wide it is with its name as long as names are shown, and how its name and its figure stand)
                            const cell = tok.closest(".pgrid .stat");
                            if (!cell || f.length !== 1 || !name) continue;
                            const c = cell.getBoundingClientRect(), n = name.getBoundingClientRect(), limit = parseFloat(getComputedStyle(name).maxWidth), most = Math.min(Number.isFinite(limit) ? limit : Infinity, name.scrollWidth), seen = cutTo(f[0], before.parentElement, cell); // prettier-ignore
                            names.push({
                                says: `${before.textContent.trim()} ${name.textContent}`, room: +c.width.toFixed(1), needs: +(t.right - f[0].left - n.width + most).toFixed(1), name: +n.width.toFixed(1), most: +most.toFixed(1),
                                within: n.right <= c.right + 0.5, dots: name.scrollWidth > name.clientWidth && getComputedStyle(name).textOverflow === "ellipsis", title: (tok.getAttribute("title") ?? "").includes(name.textContent),
                                figure: seen.left <= f[0].left + 0.5 && seen.right >= f[0].right - 0.5 && f[0].left >= c.left - 0.5 && f[0].right <= c.right + 0.5,
                            });
                        }
                        for (const e of row.querySelectorAll("*")) {
                            const b = e.getBoundingClientRect();
                            if (b.width > 0 && (b.right > right + 0.5 || b.left < left - 0.5) && !e.querySelector("*")) outside.push(`${e.tagName.toLowerCase()}.${e.className}: ${says(e)}`);
                        }
                        for (const cell of row.querySelectorAll(".pgrid .stat")) {
                            const c = cell.getBoundingClientRect();
                            if (shown(cell).some((b) => b.right > c.right + 0.5 || b.left < c.left - 0.5)) over.push(says(cell));
                        }
                        const held = [...row.querySelectorAll("[data-coll] .of")];
                        // (the two names of the market in the row's head: is each cut with its dots?)
                        const heads = [...row.querySelectorAll("header .pm .tok > .nm")], pair = heads.map((n) => n.scrollWidth > n.clientWidth && getComputedStyle(n).textOverflow === "ellipsis");
                        // (... and how wide the two are side by side with each name as long as names are shown, against the room a row
                        // has in its pane)
                        const both = row.querySelector("header .pm .pair")?.getBoundingClientRect().width ?? 0;
                        const pairNeeds = +heads.reduce((sum, n) => sum - n.getBoundingClientRect().width + Math.min(parseFloat(getComputedStyle(n).maxWidth) || Infinity, n.scrollWidth), both).toFixed(1), room = +(pane.clientWidth - parseFloat(pad.paddingLeft) - parseFloat(pad.paddingRight)).toFixed(1);
                        return { split, outside, over, bare, cut, names, pair, pairNeeds, room, amounts, held: held.length, heldTokens: held.filter((of) => of.querySelector(".tok > .coin") && of.querySelector(".tok > .nm")).length, text: row.textContent.includes("ex.#"), scrolls: pane.scrollWidth - pane.clientWidth, cells: row.querySelectorAll(".pgrid .stat").length };
                    });
                    ok(read.cells > 2 && read.held === tokens && read.heldTokens === tokens, `the position's row, ${at}: the walk's premise, collateral of ${tokens} token(s), each with its coin and its name`, read);
                    // (THE MARKET'S TWO NAMES IN THE ROW'S HEAD, both longer than names are shown: side by side, each as long as names
                    // are shown, they are wider than the row in a window 360 wide, and they give way there as names do, the row no
                    // wider than its pane: the line "something reaches outside the row" below)
                    if (state === LONGEST) ok(read.pair.length === 2 && read.pair.every((cut) => cut) && (across !== 360 || read.pairNeeds > read.room + 1), `the position's row, ${at}: the walk's premise, the market's two names in the row's head, each longer than names are shown and cut with "…"${across === 360 ? ", and the two as long as names are shown wider than the row" : ""}`, { cut: read.pair, needs: read.pairNeeds, room: read.room });
                    ok(read.over.length === 0, `the position's row, ${at}: a cell's figures run out of the cell`, read.over);
                    // AN AMOUNT WIDER THAN ITS CELL: THE NAME GIVES WAY, THE FIGURE NEVER. The name is cut with "…" to what room
                    // there is and ends within the cell, its token says it whole under the pointer (its title), and the
                    // figure is whole. An amount that fits its cell has its name as long as names are shown anywhere.
                    const tight = read.names.filter((n) => n.needs > n.room + 1), roomy = read.names.filter((n) => n.needs <= n.room - 1); // prettier-ignore
                    if (state === WIDEST) ok(tight.length > 0 === (across === 1101) && roomy.length > 0, `the position's row, ${at}: the walk's premise, an amount that is wider than its cell with its name as long as names are shown (in a window 1101 wide, and in no other walked)`, read.names);
                    ok(tight.every((n) => n.within && n.dots && n.title && n.figure) && read.names.every((n) => n.figure), `the position's row, ${at}: an amount wider than its cell: its name does not give way (it is not cut with "…" within the cell, or its token does not say it whole under the pointer), or a figure is cut`, read.names.filter((n) => !n.figure || (n.needs > n.room + 1 && !(n.within && n.dots && n.title))));
                    ok(roomy.every((n) => n.name >= n.most - 1), `the position's row, ${at}: an amount that fits its cell has its name cut shorter than names are shown`, roomy.filter((n) => n.name < n.most - 1));
                    ok(read.outside.length === 0 && read.scrolls <= 0, `the position's row, ${at}: something reaches outside the row, or the pane scrolls sideways`, { outside: read.outside.slice(0, 4), scrolls: read.scrolls });
                    ok(read.amounts > 2 && read.split.length === 0, `the position's row, ${at}: a figure and its token are not on one line`, read.split.slice(0, 4));
                    ok(read.bare.length === 0 && !read.text && (long || read.cut.length === 0), `the position's row, ${at}: a token is not its coin and its short name, or a short name is cut`, { bare: read.bare, cut: read.cut, handle: read.text });
                }
                await page.close();
            }
        }
        // ---- "cover": A FORCED COVER AMONG THE PAST TRADES. The market of the mock's covered long has one on its tape:
        // a row as the others (price, amount and time on one line), and under them, at the row's left, the words
        // History has for it, no wider than the words; scrolled to, the row is whole within the list and the mark is
        // in view with nothing on top of it; the list is no wider than its pane. Its colour is its side's: the
        // exchange sold, so a sale's, and not a purchase's.
        if (part("cover") && !keptOnly) {
            const page = await fresh("margin=covered", { tab: "trades" });
            await page.waitForSelector("#traderows .tr");
            await page.evaluate(() => document.fonts.ready.then(() => true));
            const covers = await page.locator("#traderows [data-cover]").count();
            ok(covers === 1, "the past trades of the covered market: the walk's premise, one row that is a forced cover", covers);
            if (covers === 1) {
                await page.locator("#traderows [data-cover]").scrollIntoViewIfNeeded();
                const read = await page.evaluate(() => {
                    const list = document.querySelector("#traderows"), box = list.getBoundingClientRect(), mark = list.querySelector("[data-cover]"), row = mark.parentElement; // prettier-ignore
                    const r = row.getBoundingClientRect(), k = mark.getBoundingClientRect(), cells = [...row.children].filter((c) => c !== mark).map((c) => c.getBoundingClientRect()); // prettier-ignore
                    const words = document.createRange();
                    words.selectNodeContents(mark);
                    const colour = (of) => of && getComputedStyle(of.firstElementChild).color, plain = [...list.querySelectorAll(".tr")].filter((t) => !t.querySelector("[data-cover]")); // prettier-ignore
                    const top = document.elementFromPoint(k.left + k.width / 2, k.top + k.height / 2);
                    return {
                        says: mark.textContent, arrow: row.firstElementChild.textContent[0],
                        inList: r.top >= box.top - 0.5 && r.bottom <= box.bottom + 0.5 && k.right <= r.right + 0.5,
                        inView: k.top >= 0 && k.bottom <= window.innerHeight && top === mark,
                        whole: mark.scrollWidth <= mark.clientWidth, left: Math.round(k.left - r.left), slack: Math.round(k.width - words.getBoundingClientRect().width),
                        oneLine: cells.length === 3 && cells.every((c) => Math.abs(c.top - cells[0].top) < 2 && Math.abs(c.height - cells[0].height) < 2),
                        under: Math.round(k.top - Math.max(...cells.map((c) => c.bottom))),
                        colours: [colour(row), colour(plain.find((t) => t.firstElementChild.textContent.startsWith("▼"))), colour(plain.find((t) => t.firstElementChild.textContent.startsWith("▲")))],
                        scrolls: list.scrollWidth - list.clientWidth,
                    }; // prettier-ignore
                });
                ok(read.says === "Forced cover" && read.inList && read.inView && read.whole, "a forced cover among the past trades: its mark does not say History's words, whole and in view within its row", read);
                ok(read.oneLine && read.under >= -1 && read.left <= 16 && read.slack <= 20 && read.scrolls <= 0, "a forced cover among the past trades: its figures are not one line with the mark under them at the row's left, or the list is wider than its pane", read);
                ok(read.arrow === "▼" && !!read.colours[1] && read.colours[0] === read.colours[1] && read.colours[0] !== read.colours[2], "a forced cover among the past trades: its colour is not its side's, a sale's", read.colours);
            }
            await page.close();
        }
        // ---- "max": IN SPOT, MAX IS AN AMOUNT THE ORDER BUTTON TAKES. In the market of the mock's forced cover a purchase
        // is charged over the fee: the page's own figure of the most (what is held, with room for the fee) would be
        // refused for want of money. The plugin's reading is the judge: after Max is pressed the button is on, and
        // "You pay" is no more than what is held and nearly all of it.
        if (part("max") && !keptOnly) {
            const page = await fresh("margin=covered");
            await tap(page, "#modes button:not([aria-pressed=true])");
            await page.waitForSelector("#form #r-avail");
            await tap(page, "#form .types button:nth-child(2)");
            await tap(page, "#form .pct button:last-child");
            const taken = await page.waitForFunction(() => { const go = document.querySelector("#go"); return !!go && !go.disabled && /\d/.test(document.querySelector("#est")?.textContent ?? ""); }, null, { timeout: 5000 }).then(() => true, () => false); // prettier-ignore
            const read = await page.evaluate(() => ({ mode: document.querySelector("#modes [aria-pressed=true]")?.textContent, type: document.querySelector("#form .types [aria-pressed=true]")?.textContent, button: document.querySelector("#go")?.textContent, held: document.querySelector("#avail")?.textContent, pays: document.querySelector("#est")?.textContent, amount: document.querySelector("#amount")?.value }));
            ok(read.mode === "Spot" && read.type === "Market" && num(read.held) > 0, "Max in Spot: the walk's premise, a market order in the Spot form with something held", read);
            ok(taken && num(read.pays) <= num(read.held) && num(read.pays) >= num(read.held) * 0.99, "Max in Spot, where the exchange charges over the fee: the order button does not take the amount, or it is not nearly all that is held", read);
            await page.close();
        }
        // ---- "closed": A CLOSE SAYS ONE WORD, WITH THE ANSWERS IN THE ORDER A NODE SAYS THEM (the mock's `answers=late`: at
        // the press the account is said again as it stands, then the receipt comes, naming its block, and what the
        // close changed is said after it). Close, All, of a long and of a short: "Position closed" is all the page says,
        // and the pane has no row then. Close 50%: "Position reduced" is all it says, once the row says the smaller
        // position. A RECEIPT THAT NAMES NO BLOCK (`receipt=noblock`), in a node's order and in the mock's own: All says
        // what the order did, with its figure, and never "Position closed". (Every word shown at the page's foot is
        // kept in order from before the press, an empty one too.)
        // ANOTHER'S TRANSACTION BEFORE THE CLOSE IN ITS BLOCK (issue 2997; the mock's `answers=busy`: under the close's
        // own block the account is first said as it stood, and what the close changed after the receipt): All still
        // says "Position closed" and nothing else. A LOAN THAT STANDS AFTER THE CLOSE (Close 50%) is said only by an
        // answer of a LATER block (a second after an applied press the mock plays the chain's next block): "Position
        // reduced" comes then, in each of the three orders. WHILE THE WORD IS WAITED FOR THE POSITION'S ROW IS MARKED AS
        // BEING WORKED: a thin moving bar along its BOTTOM edge (under the buttons that were pressed, and nowhere near
        // the tab strip's line), inside the row, taking no room; no button of the row is turned off by it and Close can
        // still be pressed; it is gone when the word is said. Where the device asks for less motion the bar stands
        // still, drawn whole. A close whose word is said with its receipt marks nothing. (The walk hears the account's
        // answers itself, from before the press.)
        if (part("closed") && !keptOnly) {
            const play = async (query, of, still = false) => {
                const page = await fresh(`${query}&atab=positions`, { tab: "account" });
                // (`still`: the device asks for less motion)
                if (still) await page.emulateMedia({ reducedMotion: "reduce" });
                await page.waitForSelector("#positions [data-close]");
                const { size, again, off } = await page.evaluate(() => {
                    const words = (window.walkWords = []);
                    const seen = (window.walkSeen = { marked: false, heard: [], wordAt: null });
                    const market = Number(document.querySelector("#positions [data-pos]").dataset.pos);
                    // (the account as the mock says it from here on: what is owed, null where nothing is, and the block of the answer)
                    globalThis.exMock.positions(market)((list, stamp) => { const owes = Array.isArray(list) ? list.find((p) => p.market === market)?.owes : undefined; seen.heard.push([owes ? String(owes.amount) : null, stamp?.block ?? null]); }); // prettier-ignore
                    let shown = null;
                    new MutationObserver(() => {
                        const foot = document.querySelector("#toast");
                        if (foot && (foot !== shown || foot.textContent !== words.at(-1))) {
                            // (the block of the newest answer when the first word is said)
                            if (!words.length) seen.wordAt = seen.heard.at(-1)?.[1] ?? null;
                            words.push(foot.textContent);
                        }
                        shown = foot;
                        // (the row's mark of a close being worked: measured the first time it stands with the sheet gone)
                        const row = document.querySelector('#positions [aria-busy="true"]');
                        if (!row || seen.marked || document.querySelector("#dlg")) return;
                        const bar = row.querySelector(".pwork"), r = row.getBoundingClientRect(), b = bar?.getBoundingClientRect(), close = row.querySelector("[data-close]"), c = close.getBoundingClientRect(), tabs = document.querySelector("#atabs").getBoundingClientRect(), acts = row.querySelector(".pacts").getBoundingClientRect(); // prettier-ignore
                        Object.assign(seen, {
                            marked: true,
                            words: words.length,
                            // (the bar: inside the row's box, how far its bottom is from the row's, how far it is under the row's buttons and under the tab strip, its width against the row's, its height; out of the flow; whether it moves, and whether it is drawn whole)
                            bar: bar ? { inRow: b.left >= r.left - 0.5 && b.right <= r.right + 0.5 && b.top >= r.top && b.bottom <= r.bottom + 0.5, fromBottom: r.bottom - b.bottom, underActs: b.top - acts.bottom, underTabs: b.top - tabs.bottom, wide: b.width >= r.width - 1, high: b.height, out: getComputedStyle(bar).position === "absolute", moving: getComputedStyle(bar, "::after").animationName !== "none", whole: parseFloat(getComputedStyle(bar, "::after").width) >= b.width - 1 } : null,
                            off: [...row.querySelectorAll("button")].map((button) => button.disabled),
                            pressable: !close.disabled && document.elementFromPoint(c.left + c.width / 2, c.top + c.height / 2) === close,
                        });
                    }).observe(document.body, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ["aria-busy"] });
                    // (the walk's premise: whether this mock says its answers again at a press. One that names no order of hers changes nothing.)
                    let said = 0;
                    const stop = globalThis.exMock.stamp(() => said++), before = said; // prettier-ignore
                    void globalThis.exMock.cancel_stop("none");
                    const again = said - before;
                    stop();
                    return { size: document.querySelector("#positions [data-size]")?.textContent ?? null, again, off: [...document.querySelectorAll("#positions [data-pos] button")].map((button) => button.disabled) };
                });
                await tap(page, "#positions [data-close]");
                if (of) await tap(page, `#dlg #c-part [data-v="${of}"]`);
                await page.waitForFunction(() => document.querySelector("#dlg #ok") && !document.querySelector("#dlg #ok").disabled && document.querySelector("#c-avg").textContent !== "—");
                await tap(page, "#dlg #ok");
                // (until the pane says what the close left, no row or the row of a smaller position, and a word has been said)
                const left = await page.waitForFunction((was) => { const row = document.querySelector("#positions [data-size]"); return window.walkWords.length > 0 && (row ? row.textContent !== was : !!document.querySelector("#nopos")); }, size, { timeout: 5000 }).then(() => true, () => false); // prettier-ignore
                const read = await page.evaluate(() => ({ words: window.walkWords, rows: document.querySelectorAll("#positions .pm").length, none: !!document.querySelector("#nopos"), sheet: !!document.querySelector("#dlg"), busy: document.querySelectorAll("#positions [aria-busy], #positions .pwork").length, seen: window.walkSeen }));
                await page.close();
                // THE CLOSE'S OWN BLOCK, as the walk heard it: the block of the first answer in which the account is after the
                // close (nothing owed; of a part, a quarter less owed at least). `shared`: the account was said under that
                // block before it, as it stood. `later`: the first word came with an answer of a later block.
                const heard = read.seen.heard, owed = heard[0]?.[0] ?? null, hit = heard.findIndex(([owes]) => owes === null || (owed !== null && BigInt(owes) * 4n < BigInt(owed) * 3n)), block = hit < 0 ? null : heard[hit][1]; // prettier-ignore
                return { size, again, off, left, ...read, block, shared: hit > 0 && heard.slice(0, hit).some((answer) => answer[1] === block), later: block !== null && read.seen.wordAt !== null && read.seen.wordAt > block };
            };
            const one = (end, word) => end.words.length === 1 && (typeof word === "string" ? end.words[0] === word : word.test(end.words[0]));
            /** The row was marked while the word was waited for, and no word was said before the mark. */
            const marked = (end) => end.seen.marked && end.seen.words === 0;
            for (const state of ["long", "short"]) {
                const end = await play(`margin=${state}&answers=late`, null);
                ok(!!end.size && end.again === 1, `Close, All, of a ${state}, with the answers in a node's order: the walk's premise, a position and a mock that says its answers again at a press`, end);
                ok(end.left && one(end, "Position closed") && end.rows === 0 && end.none && !end.sheet, `Close, All, of a ${state}, with the answers in a node's order: "Position closed" is not the one word the page says, or the pane still has a row`, end);
            }
            // (another's transaction before the close in its block: the account as it stood is said first under the close's own block)
            for (const state of ["long", "short"]) {
                const end = await play(`margin=${state}&answers=busy`, null);
                ok(!!end.size && end.again === 0 && end.shared, `Close, All, of a ${state}, with another's transaction before it in its block: the walk's premise, a position and a mock that says the account as it stood under the close's own block before what the close changed`, end);
                ok(end.left && one(end, "Position closed") && end.rows === 0 && end.none && !end.sheet, `Close, All, of a ${state}, with another's transaction before it in its block (issue 2997): "Position closed" is not the one word the page says, or the pane still has a row`, end);
                ok(marked(end), `Close, All, of a ${state}, with another's transaction before it in its block: between the receipt and the close's own answer the position's row is not marked as being worked, or a word was said before the mark`, end);
                ok(end.block !== null && !end.later, `Close, All, of a ${state}, with another's transaction before it in its block: the word is not said with the answer of the close's own block in which nothing is owed (it waited for a later block)`, end);
            }
            // (the close's answer before its receipt: the word is said with the receipt, of that answer)
            let end = await play("margin=long", null);
            ok(!!end.size && end.again === 0 && !end.shared && end.left && one(end, "Position closed") && end.rows === 0 && end.none && !end.sheet && end.block !== null && !end.later, "Close, All, in the mock's own order (the close's answer before its receipt): \"Position closed\" is not the one word the page says, or it is not said with the receipt (it waited for a later block)", end);
            // CLOSE 50%: a loan stands after it. The word comes with an answer of a later block, and the row is marked until then
            for (const [order, name] of [["&answers=late", "with the answers in a node's order"], ["&answers=busy", "with another's transaction before it in its block"], ["", "in the mock's own order"]]) {
                end = await play(`margin=long${order}`, 50);
                ok(!!end.size && end.again === (order === "&answers=late" ? 1 : 0) && end.shared === (order === "&answers=busy") && end.block !== null, `Close 50%, ${name}: the walk's premise, a position, the mock's order of answers, and an answer in which less is owed`, end);
                ok(end.left && end.rows === 1 && !end.sheet && one(end, "Position reduced"), `Close 50%, ${name}: "Position reduced" is not the one word the page says, or the row is gone`, end);
                ok(end.later, `Close 50%, ${name}: the word is said before an answer of a later block than the close's own has come (a loan that stands under the close's own block is not yet the block whole)`, end);
                ok(marked(end), `Close 50%, ${name}: while the word is waited for the position's row is not marked as being worked, or a word was said before the mark`, end);
                ok(end.busy === 0, `Close 50%, ${name}: the row is still marked as being worked after the word is said`, end);
                if (order) continue;
                // (the mark itself, measured where it stands longest: a second, until the next block)
                const bar = end.seen.bar;
                ok(!!bar && bar.inRow && bar.wide && bar.high >= 2 && bar.high <= 4 && bar.out && bar.moving && !bar.whole, `Close 50%, ${name}: the mark of a close being worked is not a thin moving bar as wide as the position's row, inside it and taking no room`, end.seen);
                ok(!!bar && bar.fromBottom >= 0 && bar.fromBottom <= 2 && bar.underActs >= 0 && bar.underTabs >= 24, `Close 50%, ${name}: the bar of a close being worked is not along the bottom edge of the position's row, under its buttons, or it stands at the tab strip's line`, end.seen);
                ok(JSON.stringify(end.seen.off) === JSON.stringify(end.off) && end.seen.pressable, `Close 50%, ${name}: the mark of a close being worked turns a button of the row off, or Close cannot be pressed under it`, { ...end.seen, before: end.off });
            }
            // (where the device asks for less motion: the same bar, standing still and drawn whole)
            end = await play("margin=long", 50, true);
            ok(marked(end) && !!end.seen.bar && !end.seen.bar.moving && end.seen.bar.whole && end.seen.bar.high >= 2 && end.seen.bar.fromBottom >= 0 && end.seen.bar.fromBottom <= 2, "Close 50%, where the device asks for less motion: the bar of a close being worked moves, or is not drawn whole along the row's bottom edge", end.seen);
            for (const order of ["&answers=late", ""]) {
                end = await play(`margin=long&receipt=noblock${order}`, null);
                ok(!!end.size && end.again === (order ? 1 : 0) && end.left && one(end, /^Sold [\d,.]+ BTC$/) && end.rows === 0 && end.none && !end.sheet, `Close, All, where the receipt names no block (${order ? "a node's order" : "the mock's own order"}): what the order did is not the one word the page says`, end);
            }
            // (... and of a part, where the row stays: the word with the receipt, not a block later, and the row is never marked: nothing is waited for)
            end = await play("margin=long&receipt=noblock", 50);
            ok(!!end.size && end.left && end.rows === 1 && !end.sheet && one(end, "Position reduced") && end.block !== null && !end.later, "Close 50%, where the receipt names no block: \"Position reduced\" is not the one word the page says, or it is not said with the receipt (it waited for a later block)", end);
            ok(!end.seen.marked && end.busy === 0, "Close 50%, where the receipt names no block: the position's row is marked as being worked though nothing is waited for", end);
        }
        // ---- "tape": WHAT AN ENTRY TO THE POOL CONVERTS IS A ROW AMONG THE PAST TRADES. Enter pool with a hundredth of the
        // base token and, of the quote token, two hundredths less than the pool's proportion asks for it: the sheet says
        // the little it converts (under four places). After the press the newest of the past trades is a new row, a
        // sale, whose amount is the sheet's figure and not 0, drawn inside its own column and clear of the price before
        // it and of the time after it. EVERY ROW HAS THE SAME THREE COLUMNS, AND THE HEADING HAS THEM: a row's own text
        // widens none of them (the little amount of ten characters is the widest an amount of four places or of a
        // token's eight is written with).
        if (part("tape") && !keptOnly) {
            const page = await fresh("market=1&atab=pool", { tab: "account" });
            await page.waitForSelector('[data-pool="join"]');
            // (the pool's proportion, as the mock says it: what it holds of each token, the fees kept beside the reserves too)
            const pool = await page.evaluate(() => new Promise((said) => { const stop = globalThis.exMock.market(1)((m) => { said({ base: String(m.pool.base + m.pool.fee_base), quote: String(m.pool.quote + m.pool.fee_quote), bp: m.base.precision, qp: m.quote.precision }); queueMicrotask(() => stop()); }); })); // prettier-ignore
            const a = 10n ** BigInt(pool.bp - 2), even = (a * BigInt(pool.quote) + BigInt(pool.base) - 1n) / BigInt(pool.base), b = even - 2n * 10n ** BigInt(pool.qp - 2); // prettier-ignore
            const units = (atoms, places) => `${atoms / 10n ** BigInt(places)}.${String(atoms % 10n ** BigInt(places)).padStart(places, "0")}`;
            await tap(page, '[data-pool="join"]');
            await page.fill("#dlg #p-base", units(a, pool.bp));
            await page.fill("#dlg #p-quote", units(b, pool.qp));
            const told = await page.waitForFunction(() => /^about 0\.0000\d+ /.test(document.querySelector("#p-conv")?.textContent ?? "") && !document.querySelector("#dlg #ok").disabled, null, { timeout: 5000 }).then(() => true, () => false); // prettier-ignore
            const before = await page.evaluate(() => ({ converts: document.querySelector("#p-conv")?.textContent ?? null, rows: [...document.querySelectorAll("#traderows .tr")].map((row) => row.dataset.seq) }));
            const figure = (/^about ([\d.]+) /.exec(before.converts ?? "") ?? [])[1] ?? null;
            ok(told && b > 0n && !!figure && Number(figure) > 0 && before.rows.length > 1, "an entry's row among the past trades: the walk's premise, a sheet that says it converts an amount under four places, and past trades to stand over", { ...before, rows: before.rows.length, typed: [units(a, pool.bp), units(b, pool.qp)] });
            await tap(page, "#dlg #ok");
            const came = await page.waitForFunction((had) => { const top = document.querySelector("#traderows .tr"); return !document.querySelector("#dlg") && !!top && !had.includes(top.dataset.seq); }, before.rows, { timeout: 5000 }).then(() => true, () => false); // prettier-ignore
            if (narrow) await tap(page, '#ntabs [data-ntab="trades"]');
            const row = await page.evaluate((had) => {
                const drawn = (e) => { const r = document.createRange(); r.selectNodeContents(e); const b = r.getBoundingClientRect(); return [b.left, b.right]; }; // prettier-ignore
                const rows = [...document.querySelectorAll("#traderows .tr")], top = rows[0], [price, amount, time] = top.children, cell = amount.getBoundingClientRect(), pane = document.querySelector("#trades").getBoundingClientRect(); // prettier-ignore
                const columns = (line) => [...line.children].slice(0, 3).map((c) => { const b = c.getBoundingClientRect(); return [b.left, b.right]; }); // prettier-ignore
                return { fresh: !had.includes(top.dataset.seq), under: rows.slice(1, 1 + had.length).map((r) => r.dataset.seq), says: [price.textContent, amount.textContent, time.textContent], sale: price.classList.contains("down"), cell: [cell.left, cell.right], amount: drawn(amount), price: drawn(price), time: drawn(time), pane: [pane.left, pane.right], inView: pane.width > 0 && cell.width > 0, columns: rows.map(columns), heading: columns(document.querySelector("#trades .cols")) };
            }, before.rows);
            const { columns, heading, ...drawn } = row;
            const alike = (one) => one.length === 3 && one.every((c, i) => Math.abs(c[0] - columns[0][i][0]) <= 0.1 && Math.abs(c[1] - columns[0][i][1]) <= 0.1);
            ok(came && row.fresh && row.sale && row.says[1] === figure && Number(row.says[1]) > 0, "an entry's row among the past trades: the newest row is not a new one, not a sale, or its amount is not what the sheet said the entry converts", { figure, ...drawn });
            ok(row.under.join() === before.rows.slice(0, row.under.length).join() && row.under.length >= before.rows.length - 1, "an entry's row among the past trades: the rows under it are not the past trades as they stood", { had: before.rows.slice(0, 3), under: row.under.slice(0, 3) });
            ok(row.inView && row.amount[0] >= row.cell[0] - 0.5 && row.amount[1] <= row.cell[1] + 0.5 && row.price[1] <= row.amount[0] && row.amount[1] <= row.time[0] && row.price[0] >= row.pane[0] && row.time[1] <= row.pane[1], "an entry's row among the past trades: its amount is not drawn inside its own column, clear of the price and of the time", drawn);
            ok(columns.length > 1 && columns.every(alike) && alike(heading), "an entry's row among the past trades: its three columns are not those of the rows under it and of the heading", { entry: columns[0], other: columns.find((one) => !alike(one)) ?? null, heading });
            await page.close();
        }
        // ---- "fit": THE MARGIN FORM IN A WINDOW'S HEIGHT.
        // A LOAN'S COST IS ITS RATE, SAID AS AN APR ON THE LOAN'S LINE: "4,000 USD @ 2.17% APR". Beside the loan an "@", the
        // rate and "APR", not the word "interest" (one who hears the page is told it is the interest); the rate as
        // the mock's plugin says it (`rate_ppm`), and no money a day on the form, in the Positions row or anywhere under
        // them; the word "a year" is nowhere. THE RATE IS SAID ONCE: at the loan that stands (the head's Borrowed), and at
        // an order's "Borrows" only where no loan of that token stands; "Owed after" is the money alone.
        // ONE LINE FOR ONE FACT: a loan and its interest are one line, the interest beside the loan. Where the two do
        // not fit beside the line's label (names at their limit) the interest stands under the loan, whole, and nothing
        // is cut; the words are the same. In each scheme the interest's ink can be read on what is behind it.
        // THE LIQ. PRICE A DAY ON SAYS WHAT MOVES IT: in the Positions row, under the liq. price, small, the plugin's
        // other price with the words "after a day's interest", whole within the row. The form's head says the liq. price
        // alone: no second price beside it with no word of its own.
        if (part("fit") && !keptOnly) {
            const loans = (page) =>
                page.evaluate(() => {
                    const form = document.querySelector("#form").getBoundingClientRect();
                    return ["#mowed", "#borrows", "#owedafter"].map((id) => {
                        const loan = document.querySelector(id), owed = loan?.querySelector("[data-owed]"), cost = loan?.querySelector(".cost") ?? null;
                        if (!loan || !owed) return { id, there: false };
                        // (the money: the figure's letters and its token's box, as one box. In the form's head what groups the
                        // two has no box of its own; and a name that is cut is as wide as its box, not as its letters.)
                        const boxes = [...owed.childNodes].filter((n) => n.nodeType === 1 || n.textContent.trim()).map((n) => { if (n.nodeType === 1) return n.getBoundingClientRect(); const letters = document.createRange(); letters.selectNodeContents(n); return letters.getBoundingClientRect(); }); // prettier-ignore
                        const edge = (pick, side) => pick(...boxes.map((b) => b[side]));
                        const o = { left: edge(Math.min, "left"), right: edge(Math.max, "right"), top: edge(Math.min, "top"), bottom: edge(Math.max, "bottom"), width: edge(Math.max, "right") - edge(Math.min, "left") };
                        const name = owed.querySelector(".tok .nm"), named = loan.parentElement.firstElementChild; // prettier-ignore
                        const c = cost?.getBoundingClientRect() ?? null, row = loan.parentElement.getBoundingClientRect(), label = named.getBoundingClientRect(); // prettier-ignore
                        return { id, there: true, cut: !!name && name.scrollWidth > name.clientWidth, named: named.scrollWidth <= named.clientWidth, rate: !cost || cost.scrollWidth <= cost.clientWidth, says: [owed.textContent, cost?.textContent ?? null], heard: cost?.getAttribute("aria-label") ?? null, all: loan.textContent, beside: !!c && c.top < o.bottom - 2 && c.bottom > o.top + 2 && c.left >= o.right, gap: c ? Math.round(c.left - o.right) : null, under: !!c && c.top >= o.bottom - 2, row: Math.round(row.height), whole: Math.min(o.left, c?.left ?? o.left) >= label.right && Math.max(o.right, c?.right ?? o.right) <= row.right + 0.5 && row.right <= form.right && o.width > 0 && (!c || c.width > 0) };
                    });
                });
            /** The rates the mock's plugin says now, as the page writes one: the loan's own (null: nothing owed), and the market's of each token. */
            const rates = (page) =>
                page.evaluate(async () => {
                    const first = (live) => new Promise((said) => { const stop = live((v) => { said(v); queueMicrotask(() => stop()); }); }); // prettier-ignore
                    const apr = (ppm) => (ppm == null ? null : `@ ${(ppm / 1e4).toFixed(2)}% APR`);
                    const market = await first(globalThis.exMock.margin_market(1)), owes = (await first(globalThis.exMock.positions(1))).find((p) => p.market === 1)?.owes ?? null;
                    return { loan: apr(owes?.rate_ppm), base: apr(market.base?.rate_ppm), quote: apr(market.quote?.rate_ppm) };
                });
            const APR = /^@ \d+\.\d\d% APR$/;
            /** A loan's line is the money, a space and the rate, with no word between, and drawn a word's space apart; and one who hears the page is told the rate is the interest. */
            const oneLine = (l) => l.all === `${l.says[0]} ${l.says[1]}` && !/interest/i.test(l.all) && l.heard === `interest ${(l.says[1] ?? "").slice(2)}` && l.gap >= 3 && l.gap <= 8;
            /** No money a day and no "a year" in a text of the page ("after a day's interest" is the liq. price's, and stays). */
            const noDay = (text) => !/a year/.test(text ?? "a year") && !/ a day(?!'s interest)/.test(text ?? "");
            for (const scheme of ["dark", "light"]) {
                // (a loan stands and the order borrows more of its token: the rate at the loan, the two lines the money alone)
                let page = await fresh(`scheme=${scheme}&margin=long&type=market&amount=0.05`);
                await page.waitForSelector("#form #owedafter [data-owed]");
                let read = await loans(page), said = await rates(page), text = await page.evaluate(() => document.querySelector("#form").textContent); // prettier-ignore
                const [loan, borrows, after] = read;
                ok(loan.there && loan.beside && loan.whole && loan.row <= 24 && APR.test(loan.says[1] ?? "") && loan.says[1] === said.loan && oneLine(loan), `the margin form, ${scheme}: the loan that stands does not say its interest as an APR, the plugin's rate, on the loan's own line beside what is owed`, { loan, said });
                ok([borrows, after].every((l) => l.there && l.says[1] === null && l.all === l.says[0] && l.whole && l.row <= 24) && /^[\d,.]+ USD$/.test(borrows.all ?? "") && /^≈ [\d,.]+ USD$/.test(after.all ?? ""), `the margin form, ${scheme}: "Borrows" of the token already owed, or "Owed after", is not the money alone on one line (the rate is said once, at the loan)`, { borrows, after });
                ok(noDay(text), `the margin form, ${scheme}: money a day, or "a year", is said on the form`, text);
                const head = await page.evaluate(() => ({ drift: document.querySelectorAll("#form [data-drift]").length, cell: document.querySelector("#mliqnow")?.closest("div")?.textContent ?? null }));
                ok(head.drift === 0 && /^Liq\. price≈ [\d,.]+$/.test(head.cell ?? ""), `the margin form, ${scheme}: the head's liq. price is not the one price alone (a second price stands beside it)`, head);
                const ink = await contrast(page, "#mowed .cost");
                ok(ink !== null && ink >= 4.5, `the margin form, ${scheme}: the interest's ink does not stand out from what is behind it (4.5 to 1 at least)`, ink);
                await page.close();
                // (nothing is owed: the order's own line says the interest its loan would run at, the market's rate of the token it borrows)
                page = await fresh(`scheme=${scheme}&margin=none&type=market&amount=0.03`);
                await page.waitForSelector("#form #owedafter [data-owed]");
                (read = await loans(page)), (said = await rates(page));
                ok(!read[0].there && said.loan === null && read[1].there && read[1].beside && read[1].whole && read[1].row <= 24 && APR.test(read[1].says[1] ?? "") && read[1].says[1] === said.quote && oneLine(read[1]) && read[2].there && read[2].says[1] === null && read[2].all === read[2].says[0], `the margin form, ${scheme}, nothing owed: "Borrows" does not say the interest as an APR, the market's rate of the token borrowed, beside the loan; or "Owed after" is not the money alone`, { read, said });
                await page.close();
                // (the Positions row: the loan and its rate on one line, whole within the cell)
                page = await fresh(`scheme=${scheme}&margin=long&atab=positions`, { tab: "account" });
                await page.waitForSelector(".pos [data-borrowed] [data-owed]");
                const cell = await page.evaluate(() => {
                    const loan = document.querySelector(".pos [data-borrowed]"), owed = loan.querySelector("[data-owed]").getBoundingClientRect(), cost = loan.querySelector(".cost"), c = cost?.getBoundingClientRect(), card = document.querySelector(".pos").getBoundingClientRect(), label = loan.parentElement.querySelector("small").getBoundingClientRect(); // prettier-ignore
                    return { says: cost?.textContent ?? null, heard: cost?.getAttribute("aria-label") ?? null, all: loan.textContent, money: loan.querySelector("[data-owed]").textContent, beside: !!c && c.top < owed.bottom - 2 && c.bottom > owed.top + 2 && c.left >= owed.right, gap: c ? Math.round(c.left - owed.right) : null, start: Math.abs(owed.left - label.left) <= 1, whole: !!c && c.width > 0 && c.right <= card.right && c.bottom <= card.bottom, text: document.querySelector(".pos").textContent };
                });
                said = await rates(page);
                ok(APR.test(cell.says ?? "") && cell.says === said.loan && cell.beside && cell.start && cell.whole && noDay(cell.text) && oneLine({ all: cell.all, says: [cell.money, cell.says], heard: cell.heard, gap: cell.gap }), `the Positions row, ${scheme}: what is borrowed does not say its rate on its own line after an "@", as an APR, the plugin's rate, from the cell's left edge and whole within the row; or money a day is said`, { ...cell, said });
                // (the liq. price a day on: under the price, with its cause, another figure than the price)
                const drift = await page.evaluate(() => {
                    const liq = document.querySelector(".pos [data-liq]"), later = document.querySelector(".pos [data-drift]"), l = liq?.getBoundingClientRect(), d = later?.getBoundingClientRect(), card = document.querySelector(".pos").getBoundingClientRect(); // prettier-ignore
                    return { liq: liq?.textContent ?? null, says: later?.textContent ?? null, under: !!l && !!d && d.top >= l.bottom - 2 && Math.abs(d.left - l.left) <= 1, whole: !!d && d.width > 0 && d.left >= card.left && d.right <= card.right && d.bottom <= card.bottom && later.scrollWidth <= later.clientWidth + 1, lines: d ? Math.round(d.height / parseFloat(getComputedStyle(later).lineHeight)) : 0 };
                });
                const figure = /^(≈ [\d,.]+) after a day's interest$/.exec(drift.says ?? "");
                ok(figure !== null && figure[1] !== drift.liq && drift.under && drift.whole && drift.lines === 1, `the Positions row, ${scheme}: under the liq. price the price a day on is not said with its cause ("after a day's interest"), another figure than the price, whole within the row on one line`, drift);
                const inkDrift = await contrast(page, ".pos [data-drift]");
                ok(inkDrift !== null && inkDrift >= 4.5, `the Positions row, ${scheme}: the ink of the liq. price a day on does not stand out from what is behind it (4.5 to 1 at least)`, inkDrift);
                const inkRow = await contrast(page, ".pos [data-borrowed] .cost");
                ok(inkRow !== null && inkRow >= 4.5, `the Positions row, ${scheme}: the interest's ink does not stand out from what is behind it (4.5 to 1 at least)`, inkRow);
                // (the Pool tab's rates of borrowing: by the same one word)
                if (narrow) await tap(page, '#ntabs [data-ntab="chart"]');
                await tap(page, "#mode button:nth-child(3)");
                await page.waitForSelector("#brates");
                const pool = await page.evaluate(() => { const box = document.querySelector("#brates"), b = box.getBoundingClientRect(), pane = document.querySelector("#chart").getBoundingClientRect(); return { label: box.querySelector("span").textContent, rates: [...box.querySelectorAll("[data-rate]")].map((e) => e.textContent), text: box.textContent, whole: b.width > 0 && b.left >= pane.left && b.right <= pane.right + 0.5 }; }); // prettier-ignore
                ok(pool.label === "Borrow APR" && pool.rates.length === 2 && pool.rates.every((r) => /^\d+\.\d\d% (USD|BTC)$/.test(r)) && noDay(pool.text) && pool.whole, `the Pool tab, ${scheme}: the rates of borrowing are not said as "Borrow APR" with a rate of each token, whole within the pane`, pool);
                await page.close();
            }
            let page = await fresh("margin=long&tokens=long&type=market&amount=0.05");
            await page.waitForSelector("#form #owedafter [data-owed]");
            let read = (await loans(page)).filter((l) => l.there && l.says[1] !== null);
            // (the loan that stands, in the form's head: ONE LINE at every width, the rate and the line's own name whole.
            // Where the line has not the room, in three columns, it is the token's name that gave way; a phone's line has the room.)
            ok(read.length === 1 && read[0].id === "#mowed" && read[0].whole && read[0].beside && read[0].row <= 24 && APR.test(read[0].says[1]) && read[0].rate && read[0].named && read[0].cut === !narrow, "the margin form, names at their limit: the loan's interest is not beside the loan on its one line, whole; or the token's name is not what gave way (the walk's premise: in three columns a name at its limit is cut, and on a phone it has the room)", read);
            await page.close();
            page = await fresh("margin=none&tokens=long&type=market&amount=0.03");
            await page.waitForSelector("#form #owedafter [data-owed]");
            read = (await loans(page)).filter((l) => l.there && l.says[1] !== null);
            ok(read.length === 1 && read[0].id === "#borrows" && read[0].whole && (read[0].beside || read[0].under) && APR.test(read[0].says[1]), "the margin form, names at their limit, nothing owed: the interest of what the order borrows is neither beside the loan nor whole under it, or something is cut", read);
            await page.close();
            // A DENSER FORM IN A SHORT WINDOW (three columns, a pointer that hits small things). THE MEASURE: in a window of
            // 800 under Home's bar (a frame 756 high) and in one of 800, the form that opens a position and the form with
            // a position and a market order, of a long and of a short, end within the window with the page not scrolled:
            // nothing of them is behind the button's box. In a tall window (960) the form is as it was: its press areas
            // have the heights they had; in the short one each is lower, and none lower than 28 px.
            if (!narrow) {
                const stands = async (query, high) => {
                    const page = await fresh(query, { high });
                    await page.waitForFunction(() => /\d/.test(document.querySelector("#form #est")?.textContent ?? ""));
                    const at = await page.evaluate(() => {
                        const form = document.querySelector("#form"), box = document.querySelector("#gobox").getBoundingClientRect(), high = (s) => Math.round(form.querySelector(s)?.getBoundingClientRect().height ?? 0), f = form.getBoundingClientRect(); // prettier-ignore
                        const under = [...form.querySelectorAll("#mhead>div, .sides, .types, .fld, .pct, .fold, #advbox>*, #mlines>div")].filter((e) => { const b = e.getBoundingClientRect(); return b.height > 0 && b.bottom > box.top + 0.5; }).map((e) => e.id || e.className); // prettier-ignore
                        return { window: innerHeight, scrolled: Math.round(scrollY), form: [Math.round(f.top), Math.round(f.bottom)], under, heights: { mode: high(".modes button"), side: high(".sides button"), type: high(".types button"), field: high(".inp"), part: high(".pct button"), fold: high(".fold"), go: high("#go") } };
                    });
                    await page.close();
                    return at;
                };
                for (const high of [756, 800]) {
                    for (const [state, query] of [["opening a position", "margin=none&type=market&amount=0.03"], ["with a long position, a market order", "margin=long&type=market&amount=0.05"], ["with a short position, a market order", "margin=short&type=market&amount=0.05"]]) {
                        const at = await stands(query, high);
                        ok(at.scrolled === 0 && at.form[1] <= at.window && at.under.length === 0, `the margin form does not end within a window ${high} high, or something of it is behind the button's box: ${state}`, at);
                    }
                }
                const tall = await stands("margin=long&type=market&amount=0.05", 960), short = await stands("margin=long&type=market&amount=0.05", 756); // prettier-ignore
                ok(JSON.stringify(tall.heights) === JSON.stringify({ mode: 44, side: 44, type: 44, field: 46, part: 44, fold: 44, go: 48 }), "the margin form in a tall window (960): its press areas are not the heights they were", tall.heights);
                ok(Object.entries(short.heights).every(([name, v]) => v < tall.heights[name] && v >= 28), "the margin form in a short window (756): a press area is no lower than in a tall one, or is lower than 28 px", short.heights);
            }
        }
        // ---- (for "held" and "foot") THE SIGN AT AN EDGE OF A HELD LIST, READ FROM A PICTURE of a row of its points: how
        // light most of the row is painted (its letters are the fewer). `list`: the margin form's lines, or the spot form's.
        /** How light each pixel of a row is (0 black to 255 white), from a picture of that row; null: a picture the walk cannot read. */
        const lightAlong = async (page, x, y, wide) => {
            const png = await page.screenshot({ clip: { x: Math.ceil(x), y, width: Math.floor(wide), height: 1 } });
            // (a PNG: its head says how a pixel is written; its data, unpacked, begins with the first row, and a pixel of the first row is written by itself or against the one on its left)
            const across = png.readUInt32BE(16), each = png[25] === 6 ? 4 : png[25] === 2 ? 3 : 0, data = []; // prettier-ignore
            if (png[24] !== 8 || !each || png[28] !== 0) return null;
            for (let at = 8; at < png.length; at += 12 + png.readUInt32BE(at)) if (png.toString("latin1", at + 4, at + 8) === "IDAT") data.push(png.subarray(at + 8, at + 8 + png.readUInt32BE(at)));
            const raw = zlib.inflateSync(Buffer.concat(data)), how = raw[0], row = raw.subarray(1, 1 + across * each), light = []; // prettier-ignore
            for (let i = each; i < row.length; i++) row[i] = (row[i] + (how === 1 || how === 4 ? row[i - each] : how === 3 ? row[i - each] >> 1 : 0)) & 255;
            for (let i = 0; i < across; i++) light.push(0.2126 * row[i * each] + 0.7152 * row[i * each + 1] + 0.0722 * row[i * each + 2]);
            return light;
        };
        const most = (all) => (all ? +[...all].sort((p, q) => p - q)[all.length >> 1].toFixed(1) : null);
        /** The two edges of the lines' box, as they are painted, and the panel's own lightness. */
        const edges = async (page, list = "#mlines") => {
            await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
            // (the row of points read at the lower edge: the one next over it, at every width: the sign is 2 px there, or
            // the gap between two lines where that is less)
            const box = await page.evaluate(([list]) => {
                const lines = document.querySelector(list), b = lines.getBoundingClientRect(), panel = getComputedStyle(document.querySelector("#form")).backgroundColor.match(/[\d.]+/g).map(Number); // prettier-ignore
                // (THE LOWER EDGE OF WHAT SCROLLS: the box's own, or, where lines are kept at the foot of the list, the top of the first of them: the shade stands over the kept lines)
                const foot = [...lines.children].find((e) => getComputedStyle(e).position === "sticky")?.getBoundingClientRect().top ?? b.bottom;
                // (and the two rows of points next over where the box's first line begins, in the box's own room over it: where a list that begins with its kept lines has its one sign)
                return { left: b.left, wide: b.width, over: Math.ceil(b.top + parseFloat(getComputedStyle(lines).borderTopWidth)) + 1, sign: Math.round(b.top + parseFloat(getComputedStyle(lines).borderTopWidth) + parseFloat(getComputedStyle(lines).paddingTop)) - 2, under: Math.round(foot) - 1, panel: +(0.2126 * panel[0] + 0.7152 * panel[1] + 0.0722 * panel[2]).toFixed(1), at: Math.round(lines.scrollTop), more: lines.scrollHeight - lines.clientHeight };
            }, [list]);
            const row = async (y) => most(await lightAlong(page, box.left + 1, y, box.wide - 2));
            return { panel: box.panel, at: box.at, more: box.more, top: await row(box.over), bottom: await row(box.under), bottom2: await row(box.under - 1), sign: [await row(box.sign), await row(box.sign + 1)], above: await row(box.sign - 1) };
        };
        /**
         * THE SIGN NEVER LIES OVER A LINE'S LETTERS, AT ANY WIDTH. The line next to an edge of what scrolls ("bottom":
         * the line over the first of the lines kept at the list's foot; "top": the first line whole under the box's
         * top), and how each row of pixels of that line's box is painted where the line has no letters (between its
         * name and its figure): the panel's own lightness there means that nothing of the shade lies over the line.
         */
        const lineAt = async (page, edge, list = "#mlines") => {
            const at = await page.evaluate(([edge, list]) => {
                const lines = document.querySelector(list), b = lines.getBoundingClientRect(), rows = [...lines.children].filter((e) => e.getBoundingClientRect().height > 0); // prettier-ignore
                const kept = rows.filter((e) => getComputedStyle(e).position === "sticky"), foot = kept[0]?.getBoundingClientRect().top ?? null; // prettier-ignore
                // (the lines as they are drawn from the box's top down, which is not everywhere the order they are written in; those whole inside the box)
                const free = rows.filter((e) => !kept.includes(e)).map((e) => ({ e, r: e.getBoundingClientRect() })).filter(({ r }) => r.top >= b.top - 0.5 && r.bottom <= (foot ?? b.bottom) + 0.5).sort((p, q) => p.r.top - q.r.top);
                // ("top": the first line whole under the box's top, whichever it is: scrolled to its end a list with room for one line besides the kept ones begins with a kept line, in its own place)
                const it = edge === "bottom" ? free.at(-1) : rows.map((e) => ({ e, r: e.getBoundingClientRect() })).filter(({ r }) => r.top >= b.top - 0.5 && r.bottom <= b.bottom + 0.5).sort((p, q) => p.r.top - q.r.top)[0];
                if (!it) return null;
                const name = document.createRange(), rest = document.createRange(); // prettier-ignore
                name.selectNodeContents(it.e.firstElementChild);
                rest.setStartAfter(it.e.firstElementChild);
                rest.setEndAfter(it.e.lastChild);
                return { id: it.e.id, top: it.r.top, bottom: it.r.bottom, left: name.getBoundingClientRect().right + 3, right: rest.getBoundingClientRect().left - 3, foot, kept: kept.length, from: b.left + 1, wide: b.width - 2 };
            }, [edge, list]);
            if (!at || at.right - at.left < 6) return { at, rows: null, last: null };
            const rows = [];
            for (let y = Math.round(at.top); y <= Math.round(at.bottom) - 1; y++) rows.push(most(await lightAlong(page, at.left, y, at.right - at.left)));
            // (the line's last row of points, the whole line across, its letters too: how dark its darkest point is)
            const across = await lightAlong(page, at.from, Math.round(at.bottom) - 1, at.wide);
            return { at, rows, last: across ? +Math.min(...across).toFixed(1) : null };
        };
        // ---- "held": THE LINES GIVE WAY BEFORE THE FORM LEAVES THE WINDOW (a layout choice, changeable). The margin form in
        // five states (opening a position; with a position a market order, a limit order; each of those two with
        // Advanced open), in windows 756, 800 and 900 high and on a phone, the page not scrolled. The walk measures each
        // cell itself: the lines' own height (from the first line's top to the last one's bottom) and the room the
        // window leaves for them under the form's top with the rest of the form.
        // THE FORM FITS: nothing is held: no scroll bar, no height set, nothing behind the button's box.
        // IT DOES NOT, AND THERE IS ROOM FOR THREE LINES (56 px): the lines are held to the room and scroll inside it; the
        // form ends within the window; no field, nothing of Advanced and nothing else of the form is behind the button's
        // box, the lines' box neither; three lines at least are whole in view; scrolled to its end the box shows the
        // last line whole; it takes the focus and the keys scroll it; nothing scrolls sideways.
        // LESS ROOM THAN THAT: nothing is held, the form is as it was (the page scrolls under the kept box), and THE CELL
        // IS NAMED HERE WITH ITS PIXELS (a "note" line, no failure).
        // Which cell is which is also written down (measured in both engines): a cell that changes its kind is said.
        // THE MEASURE IS TAKEN AGAIN when the window changes its height and when the strip over the form grows, with no
        // drawing of the form between, and the lines stay scrolled to where they were; a drawing of the form that
        // changes none of its heights leaves the held lines' box alone.
        if (part("held") && !keptOnly) {
            const CELLS = [
                ["opening a position", "margin=none&type=market&amount=0.03", false],
                ["with a position, a market order", "margin=long&type=market&amount=0.05", false],
                ["with a position, a limit order", "margin=long&type=limit&amount=0.01&price=60000", false],
                ["with a position, a limit order, Advanced open", "margin=long&type=limit&amount=0.01&price=60000", true],
                ["with a position, a market order, Advanced open", "margin=long&type=market&amount=0.05", true],
            ];
            // (THE HEAD'S FIVE LINES ALWAYS STAND, 22 Dec: the form that opens a position has four lines more over its own
            // than it had, the form with a position one more. On a phone the first no longer fits and its lines are held;
            // in windows 756 and 800 high the limit order with a position no longer fits and its lines are held.)
            // (THE LIST'S PLACES ALWAYS STAND TOO, 22 Dec: seven of either kind of order, a dash where there is nothing to say.
            // A limit order with a position has the fee's place besides its six lines: in a window 900 high it no longer
            // fits, and its lines are held, six of the seven in view.)
            // (THE FORM ON A PHONE IS SET CLOSER, 23 Dec: Spot / Margin and Buy / Sell share a row, the amount and the total
            // stand side by side. At 390x844 the form fits with Advanced closed; with a market order's Advanced open its lines
            // are held, and the money lines are kept at the foot of the list: part "foot" holds that at 402x670 too.)
            // (ON A PHONE THE HEAD'S LAST TWO LINES SHARE ONE, 23 Dec: with a limit order's Advanced open there is room for a
            // whole line now, and the lines are held to it.)
            // (A LIMIT ORDER WITH A GRID PRICE IN ITS FIELD HAS SIX LINES AND AN EMPTY PLACE, 24 Dec: where it goes is said
            // only while a figure off the grid is typed, and its place is kept empty at the list's foot. THE EMPTY PLACE
            // GIVES ITS ROOM UP BEFORE ANY LINE IS HELD: in a window 900 high the six lines fit again, as they did before
            // the fee's place was added, and nothing is held. Written from the rule and from the two notes above, on a
            // day no browser could be run; MEASURED 25 Dec, the first runs with one: the cell is as written, in
            // Chromium and in WebKit.)
            const KINDS = narrow ? { [height]: ["fits", "fits", "fits", "held", "held"] } : { 756: ["fits", "fits", "held", "over", "held"], 800: ["fits", "fits", "held", "over", "held"], 900: ["fits", "fits", "fits", "over", "held"] };
            // (the order the exchange would refuse, Advanced closed and open: measured likewise)
            const REFUSED = narrow ? { [height]: ["fits"] } : { 756: ["fits", "held"], 800: ["fits", "held"], 900: ["fits", "held"] };
            const measure = (page) =>
                page.evaluate(() => {
                    const form = document.querySelector("#form"), lines = document.querySelector("#mlines"), box = document.querySelector("#gobox").getBoundingClientRect(), f = form.getBoundingClientRect(), l = lines.getBoundingClientRect(), style = getComputedStyle(lines); // prettier-ignore
                    const rows = [...lines.children].filter((e) => e.getBoundingClientRect().height > 0), first = rows[0].getBoundingClientRect(), last = rows.at(-1).getBoundingClientRect(); // prettier-ignore
                    const px = (v) => parseFloat(v) || 0;
                    // (ON A PHONE THE MONEY LINES ARE KEPT AT THE FOOT OF A HELD LIST, or, with room for three lines or fewer, the
                    // list begins with them: they stand where they are kept, not where the list has them. A line's place in
                    // the list is told from the heights of the lines before it and the gap between two)
                    const gap = px(style.rowGap), highs = rows.map((e) => e.getBoundingClientRect().height), kept = rows.some((e) => getComputedStyle(e).position === "sticky" || getComputedStyle(e).order !== "0"); // prettier-ignore
                    const placed = highs.map((_, i) => px(style.paddingTop) + px(style.borderTopWidth) + highs.slice(0, i + 1).reduce((sum, h) => sum + h, 0) + i * gap);
                    // (the lines' own height with nothing held, and the room the window leaves for them)
                    const whole = kept ? placed.at(-1) + px(style.paddingBottom) + px(style.borderBottomWidth) : last.bottom - first.top + px(style.paddingTop) + px(style.paddingBottom) + px(style.borderTopWidth) + px(style.borderBottomWidth);
                    const room = innerHeight - (f.top + scrollY) - (f.height - l.height);
                    // (WHOLE LINES: where each line ends from the top of the lines' box, wherever the lines are scrolled to; the
                    // last of them that the room has all of: where a held box ends. And the lines the box's own edges cut now.)
                    const ends = rows.map((e, i) => (kept ? placed[i] : e.getBoundingClientRect().bottom - l.top + lines.scrollTop) + px(style.paddingBottom) + px(style.borderBottomWidth));
                    const fit = ends.filter((end) => end <= room + 0.5);
                    // (cut: across an edge of the lines' own box; or, as far as that box shows it, partly behind the button's box)
                    const shows = style.overflowY === "visible" ? Infinity : l.bottom;
                    const cut = rows.filter((e) => { const b = e.getBoundingClientRect(); return (b.top < l.bottom - 0.6 && b.bottom > l.bottom + 0.6) || (b.top < l.top - 0.6 && b.bottom > l.top + 0.6) || (b.top < box.top - 0.6 && Math.min(b.bottom, shows) > box.top + 0.6); }).map((e) => e.id); // prettier-ignore
                    const under = [...form.querySelectorAll("#mhead>*, .modes, .sides, .types, .fld, .pct, .fold, #advbox>*, #mlines")].filter((e) => { const b = e.getBoundingClientRect(); return b.height > 0 && b.bottom > box.top + 0.5; }).map((e) => e.id || e.className); // prettier-ignore
                    // (the lines whole in view: inside the lines' box and over the button's box, to a pixel and a half: heights are not whole
                    // pixels; and, where lines are kept at the foot of the list, itself on top at its own middle: not under a kept line)
                    const whole3 = rows.filter((e) => { const b = e.getBoundingClientRect(), on = kept ? document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2) : e; return b.top >= l.top - 1.5 && b.bottom <= Math.min(l.bottom, box.top) + 1.5 && !!on && e.contains(on); }).map((e) => e.id); // prettier-ignore
                    // (the list's last line: the one drawn lowest; where lines are kept at the list's foot, the last of those)
                    return { window: innerHeight, scrolled: Math.round(scrollY), bottom: +f.bottom.toFixed(1), whole: +whole.toFixed(1), room: +room.toFixed(1), held: lines.hasAttribute("data-held"), set: lines.style.maxHeight, high: +l.height.toFixed(1), fit: fit.length, want: fit.length ? +fit.at(-1).toFixed(1) : null, cut, scroll: [lines.scrollHeight, lines.clientHeight, Math.round(lines.scrollTop)], sideways: lines.scrollWidth - lines.clientWidth, overflow: style.overflowY, tab: lines.getAttribute("tabindex"), under, lines: rows.length, seen: whole3, last: (rows.some((e) => getComputedStyle(e).position === "sticky") ? rows.at(-1) : rows.reduce((low, e) => (e.getBoundingClientRect().bottom > low.getBoundingClientRect().bottom ? e : low))).id};
                });
            /** The form at an address in a window so high, Advanced opened by its press where asked, the page not scrolled. */
            const stands = async (query, high, adv, device = null) => {
                const page = await fresh(query, { high, device });
                await page.waitForFunction(() => /\d/.test(document.querySelector("#form #est")?.textContent ?? ""));
                if (adv) {
                    await tap(page, "#form #adv");
                    await page.waitForSelector("#form #advbox");
                    await page.evaluate(() => scrollTo(0, 0));
                    await page.waitForFunction(() => scrollY === 0);
                }
                return page;
            };
            // (held: to whole lines, one at least. The box ends at the foot of the last line the room has all of.)
            const kindOf = (at) => (at.whole <= at.room + 0.5 ? "fits" : at.fit >= 1 ? "held" : "over");
            const whole = (at) => at.want !== null && Math.abs(at.high - at.want) <= 0.6 && at.high <= at.room + 0.6;
            for (const high of Object.keys(KINDS).map(Number)) {
                for (const [i, [state, query, adv]] of CELLS.entries()) {
                    const cell = `the margin form in a window ${high} high, ${state}`, page = await stands(query, high, adv), at = await measure(page), kind = kindOf(at); // prettier-ignore
                    ok(at.scrolled === 0 && at.lines >= 3 && kind === KINDS[high][i], `${cell}: the walk's premise, the page not scrolled and the cell as it was measured (${KINDS[high][i]}: its lines ${kind === "fits" ? "fit" : kind === "held" ? "do not fit and the window has room for one of them or more" : "have no room for one of them"})`, at);
                    if (kind === "fits") ok(!at.held && at.set === "" && at.overflow === "visible" && at.tab === null && at.under.length === 0 && at.bottom <= at.window + 0.5, `${cell}: the form fits, and its lines are held all the same (a height is set, or they scroll), or something of it is behind the button's box`, at);
                    if (kind === "over") {
                        ok(!at.held && at.set === "" && at.overflow === "visible" && at.tab === null, `${cell}: there is no room for one whole line, and the lines are held all the same`, at);
                        results.push(`note  ${where}: ${cell}: NOT HELD: the lines (${Math.round(at.whole)} px) have room for ${Math.round(at.room)} px, less than one line; the form ends ${Math.round(at.bottom - at.window)} px under the window's edge and the page scrolls, as before`);
                    }
                    if (kind === "held") {
                        ok(at.held && whole(at) && at.cut.length === 0 && at.seen.length === at.fit, `${cell}: the lines are not held to the whole lines the window has room for: their box does not end at the foot of a line (a line is cut by it), or a line that fits whole is left out`, at);
                        ok(at.bottom <= at.window + 0.5 && at.under.length === 0, `${cell}: with its lines held the form does not end within the window, or a field, something of Advanced or the lines' box is behind the button's box`, at);
                        ok(at.overflow === "auto" && at.scroll[0] > at.scroll[1] && at.sideways <= 0 && at.seen.length >= 1, `${cell}: the held lines do not scroll inside their own height, or scroll sideways, or not one of them is whole in view`, at);
                        // (scrolled to its end, by a key: the box takes the focus and End brings the last line whole into view)
                        const key = await page.evaluate(() => { const lines = document.querySelector("#mlines"); lines.focus(); return { tab: lines.getAttribute("tabindex"), has: document.activeElement === lines }; }); // prettier-ignore
                        await page.keyboard.press("End");
                        const ended = await page.waitForFunction(() => { const lines = document.querySelector("#mlines"); return lines.scrollTop > 0 && Math.abs(lines.scrollTop + lines.clientHeight - lines.scrollHeight) <= 1; }, null, { timeout: 3000 }).then(() => true, () => false); // prettier-ignore
                        const end = await measure(page);
                        ok(key.tab === "0" && key.has && ended && end.seen.includes(end.last) && end.scrolled === 0 && end.under.length === 0, `${cell}: the held lines do not take the focus, or the End key does not bring their last line whole into view above the button's box, or the page moved`, { key, ended, end });
                    }
                    await page.close();
                }
            }
            // AN ORDER THE EXCHANGE WOULD REFUSE, WITH WHAT IT OFFERS IN PLACE (the most that passes, and what that borrows),
            // in both schemes, Advanced closed and open: NO LINE OF THE FORM IS CUT by the lines' box (held, it ends at the
            // foot of a line); the offer begins where the form's labels begin, each piece of it whole inside the form, and
            // the two stand on one line where the form has the width for both (it has, here).
            for (const [scheme, high, adv] of ["dark", "light"].flatMap((sc) => Object.keys(KINDS).flatMap((h) => (narrow ? [false] : [false, true]).map((a) => [sc, Number(h), a])))) {
                {
                    const cell = `the margin form in a window ${high} high, ${scheme}, an order the exchange would refuse${adv ? ", Advanced open" : ""}`, page = await stands(`scheme=${scheme}&margin=long&type=market&amount=1`, high, adv); // prettier-ignore
                    await page.waitForSelector("#gobox #o-most");
                    const at = await measure(page);
                    const offer = await page.evaluate(() => {
                        const form = document.querySelector("#form").getBoundingClientRect(), label = document.querySelector("#mlines > div > span").getBoundingClientRect(), most = document.querySelector("#o-most"); // prettier-ignore
                        const pieces = [...document.querySelectorAll("#offers > *")].map((e) => { const b = e.getBoundingClientRect(); return { id: e.id, left: +b.left.toFixed(1), right: +b.right.toFixed(1), mid: +((b.top + b.bottom) / 2).toFixed(1), boxes: e.getClientRects().length }; }); // prettier-ignore
                        return { pieces, text: +(most.getBoundingClientRect().left + (parseFloat(getComputedStyle(most).paddingLeft) || 0)).toFixed(1), label: +label.left.toFixed(1), inner: [+(form.left + 12).toFixed(1), +(form.right - 12).toFixed(1)] };
                    });
                    ok(at.lines >= 3 && offer.pieces.length === 2, `${cell}: the walk's premise, three lines and an offer of two pieces (the most, and what it borrows)`, { at, offer });
                    ok(kindOf(at) === REFUSED[high][adv ? 1 : 0], `${cell}: the walk's premise, the cell as it was measured (${REFUSED[high][adv ? 1 : 0]}: its lines ${kindOf(at) === "fits" ? "fit" : kindOf(at) === "held" ? "do not fit and the window has room for one of them or more" : "have no room for one of them"})`, at);
                    ok(at.cut.length === 0 && (at.held ? whole(at) && at.seen.length === at.fit && at.bottom <= at.window + 0.5 : at.set === ""), `${cell}: a line of the form is cut (by the lines' box, or by the button's box over it), or the held box does not end at the foot of the last line the window has room for`, at);
                    ok(Math.abs(offer.text - offer.label) <= 1 && offer.pieces.every((o) => o.boxes === 1 && o.left >= offer.inner[0] - 10.5 && o.right <= offer.inner[1] + 0.5), `${cell}: what the refusal offers does not begin where the form's labels begin, or a piece of it is broken or leaves the form`, offer);
                    ok(Math.abs(offer.pieces[0].mid - offer.pieces[1].mid) <= 3, `${cell}: the most and what it borrows do not stand on one line, with the width for both`, offer);
                    await page.close();
                }
            }
            // THE MEASURE IS TAKEN AGAIN with no drawing of the form between (the market stands still): a lower window (the
            // lines scrolled to their end before it: they stay where they were), a little taller, tall enough, and the strip over the form grown.
            if (!narrow) {
                const [, query] = CELLS[4];
                const page = await stands(query, 900, true);
                await page.evaluate(() => { const lines = document.querySelector("#mlines"); lines.scrollTop = lines.scrollHeight; }); // prettier-ignore
                const first = await measure(page);
                await page.setViewportSize({ width, height: 756 });
                const lower = await page.waitForFunction((was) => document.querySelector("#mlines").style.maxHeight !== was, first.set, { timeout: 3000 }).then(() => true, () => false); // prettier-ignore
                const low = await measure(page);
                ok(first.held && lower && low.held && low.high < first.high - 20 && whole(low) && low.bottom <= low.window + 0.5 && low.under.length === 0, "the margin form, its lines held, the window made lower (900 to 756): the lines are not held anew to the room there is now", { first, low });
                // (a lower window draws the form denser: the lines are a few px nearer one another, and so is where they were scrolled to)
                ok(first.scroll[2] > 8 && low.scroll[2] > 0 && low.scroll[2] <= first.scroll[2] + 1 && low.scroll[2] >= first.scroll[2] - 8, "the margin form, its lines held and scrolled to their end, the window made lower: the lines are back at their top, or not near where they were scrolled to", { first: first.scroll, low: low.scroll });
                // (a little taller: there is more room, and still not enough: the lines are held to the more there is)
                await page.setViewportSize({ width, height: 800 });
                const more = await page.waitForFunction((was) => document.querySelector("#mlines").style.maxHeight !== was, low.set, { timeout: 3000 }).then(() => true, () => false); // prettier-ignore
                const mid = await measure(page);
                ok(more && mid.held && mid.high > low.high && whole(mid) && mid.overflow === "auto" && mid.bottom <= mid.window + 0.5 && mid.under.length === 0, "the margin form, its lines held, the window made a little taller (756 to 800): the lines are let go, or not held anew to the room there is now", { low, mid });
                await page.setViewportSize({ width, height: 1100 });
                const freed = await page.waitForFunction(() => !document.querySelector("#mlines").hasAttribute("data-held"), null, { timeout: 3000 }).then(() => true, () => false); // prettier-ignore
                const tall = await measure(page);
                ok(freed && tall.set === "" && tall.overflow === "visible" && tall.tab === null && tall.scroll[0] <= tall.scroll[1] && tall.bottom <= tall.window + 0.5, "the margin form, its lines held, the window made tall enough (1100): the lines are still held, or still scroll", tall);
                await page.setViewportSize({ width, height: 900 });
                await page.waitForFunction(() => document.querySelector("#mlines").hasAttribute("data-held"), null, { timeout: 3000 }).catch(() => null);
                const back = await measure(page);
                // (the strip over the form made 24 px higher: the form's top moves down, and the room is that much less)
                const grown = await page.evaluate(() => { const strip = document.querySelector("#strip"); strip.style.minHeight = `${strip.getBoundingClientRect().height + 24}px`; return true; }); // prettier-ignore
                const again = await page.waitForFunction((was) => document.querySelector("#mlines").style.maxHeight !== was, back.set, { timeout: 3000 }).then(() => true, () => false); // prettier-ignore
                const less = await measure(page);
                ok(back.held && grown && again && less.held && less.high < back.high && back.room - less.room > 22 && back.room - less.room < 26 && whole(less) && less.bottom <= less.window + 0.5 && less.under.length === 0, "the margin form, its lines held, the strip over it grown by 24 px: the lines are not held anew to the room that is left", { back, less });
                await page.close();
            }
            // A DRAWING OF THE FORM THAT CHANGES NONE OF ITS HEIGHTS LEAVES THE HELD LINES ALONE (somebody's trade moves the
            // price: "You pay" is another figure, the lines are as many and as high): their box is not set anew, so that a
            // scroll under way is not broken off, and they stay where they were scrolled to. (The walk counts every change
            // to the box itself, and lets others trade until the form's figure has moved.)
            {
                const high = narrow ? height : 756, [, query, adv] = CELLS[4]; // prettier-ignore
                const page = await stands(query, high, adv);
                const was = await page.evaluate(() => {
                    const lines = document.querySelector("#mlines");
                    lines.scrollTop = lines.scrollHeight;
                    window.walkSet = 0;
                    new MutationObserver((all) => void (window.walkSet += all.length)).observe(lines, { attributes: true, attributeFilter: ["style", "data-held", "tabindex"] });
                    return { top: Math.round(lines.scrollTop), held: lines.hasAttribute("data-held"), says: document.querySelector("#form #est").textContent };
                });
                const drawn = await page.evaluate(async (said) => {
                    const frame = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
                    for (let i = 0; i < 40 && document.querySelector("#form #est").textContent === said; i++) (globalThis.exMock.tick_once(), await frame());
                    return document.querySelector("#form #est").textContent !== said;
                }, was.says);
                const now = await measure(page), set = await page.evaluate(() => window.walkSet); // prettier-ignore
                ok(was.held && was.top > 0 && drawn && now.held && now.lines >= 3, "the margin form, its lines held and scrolled to their end: the walk's premise, lines that are held and a trade of somebody's that moved the form's figure", { was, drawn, now });
                ok(set === 0 && Math.abs(now.scroll[2] - was.top) <= 1, "the margin form, its lines held and scrolled to their end: a drawing of the form that changes none of its heights (a price that moved) sets the lines' box anew, or the lines are not where they were scrolled to", { was, set, now });
                await page.close();
            }
            // THE LINES THAT SAY WHAT THE ORDER COSTS ARE KEPT, AND THE SIGN THAT MORE LINES ARE A SCROLL AWAY DARKENS THE PANEL
            // AND LIES OVER NO LINE: ONE RULE AT EVERY WIDTH (a wide window has it as a phone does). With room for another
            // line besides them the liq. price, what is paid and the fee stand at the list's foot; what says that more
            // lines are below is the shade's tone in the gap over the first of them (2 px, or the gap where that is
            // less), and what says that more are above stands in the box's own room over its first line. No shade is
            // laid over the box's edge, where it would lie over a line.
            // Read from a picture of a row of pixels: how light most of the row is painted (its letters are the fewer).
            // Where more lines are that way the row is darker than the panel, a shade and no black band; where none are
            // (the lines at their top: the top edge; scrolled to their end: the gap over the kept lines) it is painted as
            // the panel. In the dark scheme by the person's setting, in the dark scheme by the device's with nothing set,
            // and in the light scheme set on a dark device.
            {
                const high = narrow ? height : 756, [, query, adv] = CELLS[4]; // prettier-ignore
                // (ALSO IN LOWER WINDOWS, ones that leave the list room for three lines or fewer: the list begins with its kept
                // lines there, nothing is kept at its foot, and ONE sign says that a line is a scroll away, over the first
                // line in view. `few`: the room; two lines in every scheme, three and one in the light scheme.)
                for (const [scheme, said, device, few] of [["dark", "&scheme=dark", "light"], ["dark", "", "dark"], ["light", "&scheme=light", "dark"]].flatMap((cell, i) => [[...cell, 0], [...cell, 2], ...(i === 2 ? [[...cell, 3], [...cell, 1]] : [])])) {
                    const held = await stands(query + said, high, adv, device);
                    // (`want`: the room looked for. A wide window as the cell opens leaves the list room for three lines or
                    // fewer: the cell with the three kept at the list's foot is the window that leaves it room for four.)
                    const want = few || (narrow ? 0 : 4);
                    if (want) {
                        let room = null;
                        for (let lower = high + 200; lower >= high - 400 && room !== want; lower -= 10) {
                            await held.setViewportSize({ width, height: lower });
                            room = await held.evaluate(async () => {
                                await new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)));
                                const lines = document.querySelector("#mlines");
                                return lines.hasAttribute("data-held") ? Number(lines.getAttribute("data-room")) : null;
                            });
                        }
                        ok(room === want && (!few || (await held.evaluate(() => [...document.querySelectorAll("#mlines > div")].every((e) => getComputedStyle(e).position !== "sticky")))), `the margin form, its lines held, the ${scheme} scheme, the window made lower: the walk's premise, a window that leaves the list room for ${want} line(s)${few ? ", none of them kept at its foot" : ""}`, room);
                        await held.evaluate(() => scrollTo(0, 0));
                    }
                    const kept = await held.evaluate(() => [...document.querySelectorAll("#mlines > div")].filter((e) => getComputedStyle(e).position === "sticky").map((e) => e.id));
                    const first = await edges(held), low = await lineAt(held, "bottom"), head = few ? await lineAt(held, "top") : null; // prettier-ignore
                    await held.evaluate(() => { const lines = document.querySelector("#mlines"); lines.scrollTop = lines.scrollHeight; }); // prettier-ignore
                    const last = await edges(held), up = await lineAt(held, "top"), end = few ? await lineAt(held, "bottom") : null; // prettier-ignore
                    const name = `the margin form, its lines held, the ${scheme} scheme (${said ? "the person's setting" : "the device's, nothing set"}, a ${device} device)${few ? `, in a lower window that leaves the list room for ${few} line(s)` : ""}`;
                    const read = [first.top, first.bottom, last.top, last.bottom, ...first.sign, ...last.sign].every((v) => v !== null);
                    ok(read && first.more > 8 && first.at === 0 && last.at >= last.more - 1 && (scheme === "dark") === first.panel < 128, `${name}: the walk's premise, a panel of that scheme and lines held with more of them than are in view, at their top and then at their end`, { first, last });
                    const plain = (light) => light !== null && Math.abs(light - first.panel) <= 3;
                    if (!few) {
                        // THE THREE THAT SAY WHAT THE ORDER COSTS, kept at the list's foot: in a wide window as on a phone
                        ok(JSON.stringify(kept) === JSON.stringify(["r-liq", "r-est", "r-fee"]), `${name}: the lines kept at the foot of the list are not the liq. price, what is paid and the fee (at every width)`, kept);
                        ok(read && first.bottom <= first.panel - 5 && last.top <= last.panel - 5, `${name}: the sign at the edge where more lines are is not darker than the panel (a lighter band, or no sign)`, { first, last });
                        // (a shade, and no black band: the scheme's own, not the other scheme's laid on this panel)
                        ok(read && first.bottom >= first.panel - 70 && last.top >= last.panel - 70, `${name}: the sign at the edge where more lines are is a dark band, not a shade (more than 70 of 255 darker than the panel)`, { first, last });
                        ok(read && plain(first.top) && plain(last.bottom) && plain(last.bottom2), `${name}: the edge where no more lines are is not painted as the panel is (a sign stays there)`, { first, last });
                        // (THE SIGN STANDS IN THE GAP OVER THE KEPT LINES: no row of the line above them is painted otherwise than the
                        // panel; and scrolled to the end, none of the first line whole in view.)
                        ok(!!low.at && low.at.kept > 0 && (low.rows?.length ?? 0) >= 16 && low.rows.every(plain), `${name}: the sign that says more lines are below lies over the letters of a line (a row of the line above the lines kept at the list's foot is not painted as the panel is where the line has no letters), or no line is kept at the list's foot`, { panel: first.panel, low });
                        ok(!!up.at && (up.rows?.length ?? 0) >= 16 && up.rows.every(plain), `${name}, the lines scrolled to their end: the sign that says more lines are above lies over the first line whole in view (a row of that line's box, where it has no letters, is not painted as the panel is), or there is no such line`, { panel: first.panel, up });
                    } else {
                        // ROOM FOR THREE LINES OR FEWER: ONE SIGN, the two rows of points over the first line in view, as long as
                        // the list is held (at its top, and scrolled to its end); NOTHING under the last line in view, and
                        // nothing over the sign.
                        const signs = [...first.sign, ...last.sign];
                        ok(read && signs.every((v) => v <= first.panel - 5), `${name}: no sign over the first line in view says that a line is a scroll away (the two rows of points over that line are not darker than the panel), with the list at its top or scrolled to its end`, { first, last });
                        ok(read && signs.every((v) => v >= first.panel - 70), `${name}: the sign over the first line in view is a dark band, not a shade (more than 70 of 255 darker than the panel)`, { first, last });
                        ok(read && plain(first.bottom) && plain(last.bottom) && plain(first.above), `${name}: something is drawn under the last line in view (its last row of points is not painted as the panel is: a sign over the button's box), or the sign at the list's top is more than its two rows of points`, { first, last });
                        // (THE SIGN LIES OVER NO LINE: every row of the first and of the last line whole in view, where the line
                        // has no letters, is painted as the panel is; with the list at its top, and scrolled to its end.)
                        const lines = { "the first line in view, the list at its top": head, "the last line in view, the list at its top": low, "the first line in view, the list scrolled to its end": up, "the last line in view, the list scrolled to its end": end };
                        const over = Object.entries(lines).filter(([, line]) => !line?.at || (line.rows?.length ?? 0) < 16 || !line.rows.every(plain)).map(([which]) => which);
                        ok(over.length === 0, `${name}: the sign lies over a line, or under one (a row of a line's box, where the line has no letters, is not painted as the panel is: ${over.join("; ")})`, { panel: first.panel, head, low, up, end });
                    }
                    await held.close();
                }
            }
        }
        // ---- "figure": A FIELD A FIGURE IS TYPED IN WRITES ITS OWN THOUSANDS COMMAS. 100000 typed key by key reads
        // 100,000, the caret after each digit; a key in the middle leaves the caret at its digit whatever commas come
        // or go; Backspace just after a comma takes the digit before it, Delete just before one the digit after it.
        // What the form writes into a field (the total of a price and an amount) is grouped the same. WHAT IS SENT IS
        // THE NUMBER: an order typed at 10,000 rests at that price, of the amount typed. Every such field of the margin form
        // and of its sheets is this one field; the field of a time is not.
        if (part("figure") && !keptOnly) {
            /** What a field shows, its caret marked "|". */
            const shows = (page, selector) => page.evaluate((s) => { const e = document.querySelector(s); return e.value.slice(0, e.selectionStart) + "|" + e.value.slice(e.selectionStart); }, selector); // prettier-ignore
            /** A field is pressed, emptied and typed into, key by key; said: what it shows after each key. */
            const keys = async (page, selector, text) => {
                await tap(page, selector);
                await page.locator(selector).fill("");
                const seen = [];
                for (const k of text) { await page.keyboard.type(k); seen.push(await shows(page, selector)); } // prettier-ignore
                return seen;
            };
            const same = (x, y) => JSON.stringify(x) === JSON.stringify(y);
            // (an account that holds 1,000 USD and owes nothing)
            let page = await fresh("margin=none&type=limit&side=buy");
            const typed = await keys(page, "#price", "100000");
            ok(same(typed, ["1|", "10|", "100|", "1,000|", "10,000|", "100,000|"]), "a price typed key by key: 100000 does not read 100,000 with the caret after each digit", typed);
            // (three to the left: the caret stands just after the comma)
            for (let i = 0; i < 3; i++) await page.keyboard.press("ArrowLeft");
            const moved = [await shows(page, "#price")];
            await page.keyboard.press("Backspace");
            moved.push(await shows(page, "#price"));
            await page.keyboard.type("5");
            moved.push(await shows(page, "#price"));
            await page.keyboard.press("Delete");
            moved.push(await shows(page, "#price"));
            ok(same(moved, ["100,|000", "10|,000", "105|,000", "10,5|00"]), "a price's keys in its middle: Backspace after the comma, a digit, Delete before the comma do not leave the number and the caret as they should", moved);
            // (a paste with commas and a unit: the number it says; a second point and a letter typed: not taken)
            await page.locator("#price").fill("1,234,567.5 USD");
            const pasted = [await page.inputValue("#price")];
            await page.keyboard.type(".x7");
            pasted.push(await shows(page, "#price"));
            ok(same(pasted, ["1,234,567.5", "1,234,567.57|"]), "a price pasted with commas and a unit, then a second point, a letter and a digit typed: not the number they say", pasted);
            // (what the form writes: the total of the price and the amount)
            await keys(page, "#price", "100000");
            await keys(page, "#amount", "0.05");
            await page.waitForFunction(() => document.querySelector("#total").value !== "");
            const total = await page.inputValue("#total");
            ok(total === "5,000", "the total the form writes of 0.05 at 100,000 does not read 5,000", total);
            const made = await keys(page, "#total", "2500");
            await page.waitForFunction(() => document.querySelector("#amount").value === "0.025").catch(() => null);
            ok(made.at(-1) === "2,500|" && (await page.inputValue("#amount")) === "0.025", "a total typed as 2500 does not read 2,500, or the amount is not what it buys at the price", [made, await page.inputValue("#amount")]);
            // WHAT IS SENT: the order rests at the price typed, of the amount typed (a purchase the account pays whole: 500 USD)
            const low = await keys(page, "#price", "10000");
            await keys(page, "#amount", "0.05");
            await page.waitForFunction(() => !document.querySelector("#go").disabled).catch(() => null);
            await tap(page, "#go");
            await page.waitForFunction(() => !!document.querySelector("#toast")).catch(() => null);
            const sent = await page.evaluate(async () => {
                const first = (live) => new Promise((said) => { const stop = live((v) => { said(v); queueMicrotask(() => stop()); }); }); // prettier-ignore
                const mine = (await first(globalThis.exMock.orders(1))).filter((o) => o.mode === "MARGIN" && o.side === "BUY");
                return { toast: document.querySelector("#toast")?.textContent ?? null, orders: mine.map((o) => ({ price: o.price.m * 2 ** o.price.x, remaining: Number(o.remaining) })) };
            });
            // (the mock's two tokens: a BTC of 8 places against a USD of 4: 10,000 USD a BTC is one quote atom a base atom, a
            // price of the grid, where the order rests; it offers what it pays, 500 USD)
            ok(low.at(-1) === "10,000|" && sent.toast === "Order placed" && sent.orders.length === 1 && sent.orders[0].price === 1 && sent.orders[0].remaining === 5_000_000, "the order sent of 0.05 at 10,000: it does not rest at that price, of that amount", { low, ...sent });
            await page.close();
            // ---- every other field of the margin form and its sheets
            page = await fresh("margin=long&type=market");
            await tap(page, "#adv");
            await page.waitForSelector("#worst");
            await page.locator("#worst").fill("1234567");
            const worst = [await page.inputValue("#worst")];
            await page.close();
            page = await fresh("margin=long&type=stop");
            await page.waitForSelector("#worst");
            await page.locator("#worst").fill("1234567");
            worst.push(await page.inputValue("#worst"));
            ok(same(worst, ["1,234,567", "1,234,567"]), "a worst price, of a market order and of a stop: 1234567 does not read 1,234,567", worst);
            await page.close();
            page = await fresh("margin=long&atab=positions", { tab: "account" });
            await tap(page, ".pos [data-stops]");
            await page.waitForSelector("#dlg #st-tp");
            await page.locator("#st-sl").fill("1234567");
            await page.locator("#st-tp").fill("7654321");
            const stops = [await page.inputValue("#st-sl"), await page.inputValue("#st-tp")];
            ok(same(stops, ["1,234,567", "7,654,321"]), "the two prices of Stop / take profit do not write their commas", stops);
            await page.close();
            // (a transfer's amount, of a token of 4 places: a field whose number no form reads over again. What is pasted with
            // a unit and more places is the number it says, to the token's places; a second point and a digit past them, typed
            // at its end, are not taken)
            page = await fresh("margin=long&sheet=transfer&token=2");
            await page.waitForSelector("#dlg #mv-amt");
            await page.locator("#mv-amt").fill("1,234.567891 USD");
            const amount = [await page.inputValue("#mv-amt")];
            await page.evaluate(() => { const e = document.querySelector("#mv-amt"); e.focus(); e.setSelectionRange(e.value.length, e.value.length); }); // prettier-ignore
            await page.keyboard.type(".5");
            amount.push(await shows(page, "#mv-amt"));
            ok(same(amount, ["1,234.5678", "1,234.5678|"]), "a transfer's amount pasted with a unit and more places than its token has, then a second point and a digit typed: not the number they say, to the token's places", amount);
            await page.close();
            // (the time an order ends at is no figure: digits with the page's own marks, and no comma)
            page = await fresh("margin=long&type=limit");
            await tap(page, "#adv");
            await page.selectOption("#expires", "custom");
            await page.waitForSelector("#expat");
            await page.locator("#expat").fill("202612251230");
            const time = await page.inputValue("#expat");
            ok(time === "2026-12-25 12:30", "the field of a time is not left as it was (a comma, or other marks than its own)", time);
            await page.close();
        }
        // ---- "transfer": ONE TRANSFER DIALOG OF A MARGIN ACCOUNT, whatever opens it: the form's button where the account
        // has nothing ("Add funds"), "Transfer" in the order-type row, a position's "Add collateral" and "Withdraw", Balances'
        // "Transfer", and the mock's address. Its title and its button say "Transfer" and what was done "Transferred";
        // nothing of it says "collateral" before a loan's own lines. FROM, TO AND AMOUNT ARE ONE GRID: the three labels
        // one column, the three boxes one width; one of the two places is the margin account, a plain value with no
        // press, the other the choice Wallet | Spot; the press between them turns the two round and is in view. THE
        // TOKEN IS CHOSEN AT THE AMOUNT, beside the field, which has no unit in it; what the From place has is a figure
        // alone under it. The button is off with its reason over what the place has and out of an account whose funds
        // do not carry its loan; while nothing is entered it is off and no words are said. IT OPENS WITH THE FOCUS IN
        // THE AMOUNT, whatever opened it: no ring around another control, and what is typed next is the amount. THE
        // PRESS BETWEEN FROM AND TO IS NEVER OFF: where the place funds would then leave holds nothing, or may give
        // nothing, it turns the two round all the same, Available says so, and the button is off with the reason in
        // the dialog's line, in view (not under a pointer). WHAT IS SENT IS WHAT WAS TYPED: the account holds that much
        // more, or less, after it. THE WORD: what an account holds is its "Margin balance" where nothing is owed and
        // "Collateral" where a loan stands. In each scheme the grid's words can be read on what is behind them.
        if (part("transfer") && !keptOnly) {
            /** The dialog as it stands: its words, where it goes from and to, what its rows hold, and where its boxes are. Null: none is open. */
            const dialog = (page) =>
                page.evaluate(() => {
                    const d = document.querySelector("#dlg"), grid = d?.querySelector("#mv"); // prettier-ignore
                    if (!d || !grid) return null;
                    const box = (e) => { const b = e.getBoundingClientRect(); return { l: b.left, r: b.right, t: b.top, b: b.bottom }; }; // prettier-ignore
                    const row = (id) => { const e = d.querySelector(id), choice = e.querySelector("#mv-place"); return choice ? { choice: [...choice.querySelectorAll("button")].map((b) => b.textContent + (b.getAttribute("aria-pressed") === "true" ? "*" : "")) } : { plain: e.textContent, presses: e.querySelectorAll("button").length, cut: e.firstElementChild.scrollWidth > e.firstElementChild.clientWidth + 1 }; }; // prettier-ignore
                    const swap = d.querySelector("#mv-swap"), s = swap.getBoundingClientRect(), top = document.elementFromPoint(s.left + s.width / 2, s.top + s.height / 2); // prettier-ignore
                    // (the dialog's line: whole within the dialog and the window, and nothing over it where it is read)
                    const line = d.querySelector("#dmsg"), lb = line.getBoundingClientRect(), db = d.getBoundingClientRect(), over = document.elementFromPoint(lb.left + lb.width / 2, lb.top + lb.height / 2); // prettier-ignore
                    return {
                        // (where the focus is, by its id, and every control of the dialog an engine would ring for it)
                        focus: document.activeElement?.id ?? null, ringed: [...d.querySelectorAll(":focus-visible")].map((e) => e.id || e.tagName),
                        whySeen: line.textContent !== "" && lb.height > 0 && lb.top >= db.top && lb.bottom <= db.bottom && lb.left >= db.left && lb.right <= db.right && lb.top >= 0 && lb.bottom <= innerHeight && !!over && line.contains(over),
                        title: d.querySelector("h3").textContent, ok: d.querySelector("#ok").textContent, off: d.querySelector("#ok").disabled, why: d.querySelector("#dmsg").textContent,
                        from: grid.dataset.from, to: grid.dataset.to, rows: [row("#mv-from"), row("#mv-to")], token: d.querySelector('#mv-token [aria-pressed="true"]')?.textContent ?? null, tokens: [...d.querySelectorAll("#mv-token button")].map((b) => b.textContent),
                        typed: d.querySelector("#mv-amt").value, units: d.querySelectorAll(".tamt .inp em").length, avail: d.querySelector("#mv-avail")?.textContent ?? null, availTokens: d.querySelectorAll("#mv-r-avail .tok").length, text: d.textContent,
                        // (between the wallet and Spot: the token is the amount's unit, in the field; "Show" for a figure the wallet has not let the page read; the press between From and To, off or not, and what it says under the pointer)
                        unit: d.querySelector("#mv-unit") ? { says: d.querySelector("#mv-unit").textContent, ...box(d.querySelector("#mv-unit")) } : null, show: !!d.querySelector("#mv-read"), maxOn: !!d.querySelector("#mv-max") && !d.querySelector("#mv-max").disabled, swapOff: swap.disabled, swapSays: swap.title, lines: !!d.querySelector(".sum"),
                        // (the choice of places: whether a word of it runs out of its box)
                        spills: [...d.querySelectorAll("#mv-place")].some((choice) => choice.scrollWidth > choice.clientWidth + 1 || [...choice.querySelectorAll("button")].some((b) => b.getBoundingClientRect().right > choice.getBoundingClientRect().right + 0.5 || b.scrollWidth > b.clientWidth + 1)),
                        // (a label's `needs`: how wide its word is written, whatever room its cell has)
                        labels: [...grid.querySelectorAll(".lbl")].map((l) => { const word = document.createRange(); word.selectNodeContents(l); return { says: l.textContent, needs: word.getBoundingClientRect().width, ...box(l) }; }),
                        boxes: { from: box(d.querySelector("#mv-from").firstElementChild), to: box(d.querySelector("#mv-to").firstElementChild), amount: box(d.querySelector(".tamt")), field: box(d.querySelector(".tamt .inp")), token: d.querySelector("#mv-token") ? box(d.querySelector("#mv-token")) : null, swap: box(swap), avail: d.querySelector("#mv-r-avail") ? box(d.querySelector("#mv-r-avail")) : null, dlg: box(d) },
                        swapOnTop: !!top && swap.contains(top), window: [innerWidth, innerHeight],
                    }; // prettier-ignore
                });
            /** What of the grid is not as it is drawn to be (none: all is). `wrapped`: names at their limit, where the token's choice may stand under the field. */
            const amiss = (at, wrapped = false) => {
                if (!at.boxes) return ["no dialog is open"];
                const { from, to, amount, field, token, swap, avail, dlg } = at.boxes, near = (x, y) => Math.abs(x - y) <= 0.5, mid = (b) => (b.t + b.b) / 2, wrong = []; // prettier-ignore
                if (!(near(from.l, to.l) && near(to.l, amount.l) && near(from.r, to.r) && near(to.r, amount.r))) wrong.push("the three boxes are not one width");
                if (!(at.labels.length === 3 && at.labels.map((l) => l.says).join() === "From,To,Amount" && at.labels.every((l) => near(l.l, at.labels[0].l) && l.r <= from.l))) wrong.push("the three labels are not one column before the boxes");
                if (!at.labels.every((l, i) => { const row = [from, to, amount][i]; return row && mid(l) > row.t && mid(l) < row.b; })) wrong.push("a label is not at its own box");
                // (the labels' column is as wide as its longest word: no narrower, a word would be written over its box; no wider, the room is the boxes')
                if (!at.labels.every((l) => Math.abs(l.r - l.l - Math.max(...at.labels.map((other) => other.needs))) <= 1)) wrong.push("the labels' column is not as wide as its longest word");
                if (!(from.b <= to.t && to.b <= amount.t && mid(swap) > from.b - 1 && mid(swap) < to.t + 1 && (swap.l + swap.r) / 2 > from.l && (swap.l + swap.r) / 2 < from.r && at.swapOnTop)) wrong.push("the press that turns From and To round is not between the two, in view");
                // (with a margin account as a place the token is chosen at the amount; between the wallet and Spot it is the amount's unit, in the field, and nothing is chosen)
                if (token && !(at.units === 0 && token.l >= amount.l - 0.5 && token.r <= amount.r + 0.5 && token.b <= amount.b + 0.5 && (wrapped ? token.t >= field.t : token.l >= field.r && mid(token) > field.t && mid(token) < field.b))) wrong.push("the token's choice is not at the amount's field, or the field has a unit in it");
                if (!token && !(at.units === 1 && at.unit && at.unit.says.length > 0 && at.unit.l >= field.l && at.unit.r <= field.r + 0.5 && mid(at.unit) > field.t && mid(at.unit) < field.b && near(field.l, amount.l) && near(field.r, amount.r))) wrong.push("the amount's unit is not in its field, or the field is not the amount's whole box");
                if (avail && !(avail.t >= amount.b - 1 && avail.l >= amount.l - 0.5 && avail.r <= amount.r + 0.5 && at.availTokens === 0)) wrong.push("what the place has is not a figure alone under the amount");
                if (!(dlg.l >= 0 && dlg.t >= 0 && dlg.r <= at.window[0] && dlg.b <= at.window[1] && [from, to, amount, token].every((b) => !b || (b.l >= dlg.l && b.r <= dlg.r)))) wrong.push("the dialog, or a box of it, is not whole within the window");
                return wrong;
            };
            /** What the mock's margin account of the market holds now, in whole tokens; and, of the quote token, what the exchange balance and the wallet have. */
            const holds = (page) =>
                page.evaluate(async () => {
                    const first = (live) => new Promise((said) => { const stop = live((v) => { said(v); queueMicrotask(() => stop()); }); }); // prettier-ignore
                    const m = (await first(globalThis.exMock.markets(100, null))).find((x) => x.id === 1), p = (await first(globalThis.exMock.positions(1))).find((x) => x.market === 1); // prettier-ignore
                    const row = (await first(globalThis.exMock.balances([m.quote.id])))[0], q = 10 ** m.quote.precision; // prettier-ignore
                    return { base: Number(p?.held.base ?? 0n) / 10 ** m.base.precision, quote: Number(p?.held.quote ?? 0n) / q, spot: Number(row?.spot ?? 0n) / q, wallet: Number(row?.wallet ?? 0n) / q };
                });
            /** A wait that ends after five seconds: what did not come is said by the check that reads it. */
            const until = (page, when, arg = null) => page.waitForFunction(when, arg, { timeout: 5000 }).then(() => true, () => false); // prettier-ignore
            /** What the page says at its foot (null: nothing), once the dialog is gone. */
            const said = async (page) => { await until(page, () => !!document.querySelector("#toast") && !document.querySelector("#dlg")); return page.evaluate(() => document.querySelector("#toast")?.textContent ?? null); }; // prettier-ignore
            /** The dialog once it says what its From place has (the account's own answers come a moment after it opens); `token`: and that token is the one chosen. */
            const settled = async (page, token = null) => {
                await until(page, (token) => !!document.querySelector("#dlg #mv-avail") && (!token || document.querySelector('#mv-token [aria-pressed="true"]')?.textContent === token), token);
                return dialog(page);
            };
            /** The dialog once the mock has said what a transfer of nothing does: asked after the dialog's own question of it, it is answered after it; and what the answer changed is drawn. */
            const answered = async (page) => {
                await page.evaluate(async () => {
                    const first = (live) => new Promise((said) => { const stop = live((v) => { said(v); queueMicrotask(() => stop()); }); }); // prettier-ignore
                    await first(globalThis.exMock.margin_move(1, 2, 0n, "SPOT", "MARGIN"));
                    await new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)));
                });
                return (await dialog(page)) ?? NONE;
            };
            /** The order-type row: each item's word (the chosen one marked *), whether Transfer is its last, drawn as the others and no choice; whether the row is one line with no word cut, in view; and how many presses the head has beside the margin level's row (that one opens the guide to its bar, and no dialog). */
            const kinds = (page) =>
                page.evaluate(() => {
                    // (on a phone the fold's press, Advanced, stands at the row's end where the row holds it: part "advanced". It is none of these.)
                    const row = document.querySelector("#form .types"), items = [...row.querySelectorAll("button:not(#adv)")], boxes = items.map((b) => b.getBoundingClientRect()), form = document.querySelector("#form").getBoundingClientRect(), last = items.at(-1); // prettier-ignore
                    const drawn = (b) => { const s = getComputedStyle(b); return [s.fontSize, s.fontWeight, s.color, s.paddingLeft, s.paddingRight, Math.round(b.getBoundingClientRect().height)].join(" "); }; // prettier-ignore
                    const other = items.find((b) => b.getAttribute("aria-pressed") === "false");
                    return {
                        says: items.map((b) => b.textContent + (b.getAttribute("aria-pressed") === "true" ? "*" : "")), transfer: last.id === "mmove" && last.textContent === "Transfer" && !last.hasAttribute("aria-pressed"), alike: !!other && drawn(other) === drawn(last),
                        oneLine: boxes.every((b) => Math.abs(b.top - boxes[0].top) <= 0.5 && b.bottom <= innerHeight && b.top >= 0) && boxes.every((b, i) => i === 0 || b.left >= boxes[i - 1].right) && boxes.at(-1).right <= form.right && items.every((b) => b.scrollWidth <= b.clientWidth + 1),
                        head: document.querySelectorAll("#mhead button:not([data-level])").length, typed: document.querySelector("#amount")?.value ?? null,
                    };
                });
            /** (no dialog opened: said so by the checks that read it, and nothing of it is pressed) */
            const NONE = { title: null, ok: null, off: null, why: null, from: null, to: null, rows: [{}, {}], token: null, tokens: [], typed: null, units: 0, avail: null, availTokens: 0, text: "", labels: [], boxes: null, swapOnTop: false, window: [0, 0], focus: null, ringed: [], whySeen: false };
            /** THE DIALOG OPENS WITH THE FOCUS IN ITS AMOUNT: the amount has it, and no other control of the dialog is ringed for it. */
            const begins = (at, what) => ok(at.focus === "mv-amt" && at.ringed.every((id) => id === "mv-amt"), `${what}: the dialog does not open with the focus in the amount, or another control is ringed`, { focus: at.focus, ringed: at.ringed });
            const opened = async (page, token = null) => { await until(page, () => !!document.querySelector("#dlg #mv")); return (await settled(page, token)) ?? NONE; }; // prettier-ignore
            const MARGIN = { plain: "Margin BTC/USD", presses: 0, cut: false }, same = (x, y) => JSON.stringify(x) === JSON.stringify(y); // prettier-ignore
            for (const scheme of ["dark", "light"]) {
                // ---- the form's button of an account with nothing in it
                let page = await fresh(`scheme=${scheme}&margin=empty`);
                await until(page, () => /^Add /.test(document.querySelector("#go")?.textContent ?? ""));
                let words = await page.evaluate(() => [document.querySelector("#go")?.textContent, document.querySelector("#l-mcoll")?.textContent ?? null, document.querySelector("#mmove")?.textContent, /collateral/i.test(document.querySelector("#form").textContent)]);
                ok(same(words, ["Add funds", "Margin balance", "Transfer", false]), `the margin form, ${scheme}, nothing in the account: its button is not "Add funds", it does not say "Margin balance" and "Transfer", or it says "collateral"`, words);
                await tap(page, "#go");
                let at = await opened(page);
                ok(at.title === "Transfer" && at.ok === "Transfer" && !/collateral/i.test(at.text), `the transfer, ${scheme}: its title and its button are not "Transfer", or it says "collateral"`, { title: at.title, ok: at.ok, text: at.text });
                begins(at, `the transfer, ${scheme}, from the form's button`);
                ok(at.from === "SPOT" && at.to === "MARGIN" && same(at.rows, [{ choice: ["Wallet", "Spot*"] }, MARGIN]) && at.token === "USD" && same(at.tokens, ["USD", "BTC"]), `the transfer, ${scheme}, from the form's button: it is not into the account from the exchange balance, the quote token chosen; or the account is not a plain value`, { from: at.from, to: at.to, rows: at.rows, token: at.token, tokens: at.tokens });
                ok(amiss(at).length === 0, `the transfer, ${scheme}: its grid is not as drawn`, { amiss: amiss(at), boxes: at.boxes, labels: at.labels });
                // (read once the plugin has answered: a button that is off only until then is not off)
                at = await answered(page);
                ok(at.off && at.why === "" && at.avail === "25,000", `the transfer, ${scheme}: with nothing entered its button is not off with no words said, or what the exchange balance has is not said`, { off: at.off, why: at.why, avail: at.avail });
                for (const [what, selector] of [["a label", "#mv .lbl"], ["the margin account's name", "#mv-margin"], ["what the place has", "#mv-avail"]]) {
                    const ink = await contrast(page, selector);
                    ok(ink !== null && ink >= 4.5, `the transfer, ${scheme}: the ink of ${what} does not stand out from what is behind it (4.5 to 1 at least)`, ink);
                }
                // (what is sent is what was typed: the account holds it after)
                let before = await holds(page);
                await page.fill("#mv-amt", "100");
                await until(page, () => !document.querySelector("#dlg #ok").disabled);
                await tap(page, "#dlg #ok");
                let toast = await said(page), after = await holds(page); // prettier-ignore
                ok(toast === "Transferred" && before.quote === 0 && after.quote === 100 && after.base === before.base && after.spot === before.spot - 100 && after.wallet === before.wallet, `the transfer, ${scheme}: what was done is not said as "Transferred", or the 100 that was typed did not go from the exchange balance into the account`, { toast, before, after });
                await page.close();

                // ---- TRANSFER IN THE ORDER-TYPE ROW: its last item, drawn as the kinds of order and none of them; the four on
                // one line with no word cut; the head has no press of a transfer (its one press is the margin level's row,
                // which opens the guide to its bar). A press opens the dialog into the account, and when the dialog is
                // closed the kind chosen and what was typed are as they were.
                page = await fresh(`scheme=${scheme}&margin=long&type=market&amount=0.05`);
                await page.waitForSelector("#mmove");
                let row = await kinds(page);
                ok(same(row.says, ["Limit", "Market*", "Stop", "Transfer"]) && row.transfer && row.alike && row.oneLine && row.head === 0 && row.typed === "0.05", `the order-type row, ${scheme}: Transfer is not its last item, drawn as the others and no choice, the four on one line in view with no word cut; or the head still has a press`, row);
                await tap(page, "#mmove");
                at = await opened(page);
                ok(at.title === "Transfer" && at.to === "MARGIN", `the order-type row, ${scheme}: Transfer does not open the transfer into the account`, { title: at.title, to: at.to });
                begins(at, `the order-type row, ${scheme}`);
                // (what is typed next, with nothing pressed first, is the amount)
                await page.keyboard.type("12");
                const keyed = await page.inputValue("#mv-amt");
                ok(keyed === "12", `the order-type row, ${scheme}: what is typed as the dialog opens is not its amount`, keyed);
                await tap(page, "#dlg .foot .ghost");
                await until(page, () => !document.querySelector("#dlg"));
                const back = await kinds(page);
                ok(same(back.says, row.says) && back.typed === "0.05" && (await page.locator("#dlg").count()) === 0, `the order-type row, ${scheme}: with the dialog closed the kind of order chosen, or the amount typed, is not as it was`, back);
                await page.close();
                if (scheme === "dark") {
                    // (a network has no Stop: Transfer is the third; signed out there is no account: no Transfer)
                    page = await fresh("margin=long&flags=network&form=margin");
                    await page.waitForSelector("#mmove");
                    row = await kinds(page);
                    ok(same(row.says, ["Limit*", "Market", "Transfer"]) && row.transfer && row.oneLine && row.head === 0, "the order-type row with a network's flags: it is not Limit, Market, Transfer on one line", row);
                    await page.close();
                    page = await fresh("margin=long&show=signedout");
                    row = await kinds(page);
                    ok(same(row.says.map((k) => k.replace("*", "")), ["Limit", "Market", "Stop"]) && (await page.locator("#mmove").count()) === 0, "the order-type row, signed out: Transfer is drawn", row);
                    await page.close();
                }

                // ---- the type row's Transfer, turned round: out of an account that owes nothing, to the wallet
                page = await fresh(`scheme=${scheme}&margin=none`);
                await page.waitForSelector("#mmove");
                await tap(page, "#mmove");
                at = await opened(page);
                ok(at.from === "SPOT" && at.to === "MARGIN", `the transfer, ${scheme}, from the type row's press: it is not into the account`, { from: at.from, to: at.to });
                await page.fill("#mv-amt", "7");
                await tap(page, "#mv-swap");
                await until(page, () => document.querySelector("#mv")?.dataset.from === "MARGIN");
                at = await settled(page);
                ok(at.to === "SPOT" && same(at.rows, [MARGIN, { choice: ["Wallet", "Spot*"] }]) && at.typed === "" && at.avail === "1,000" && amiss(at).length === 0, `the transfer, ${scheme}, turned round: From is not the account as a plain value and To the choice, the amount is not emptied, what the account has is not said, or the grid is not as drawn`, { to: at.to, rows: at.rows, typed: at.typed, avail: at.avail, amiss: amiss(at) });
                await page.fill("#mv-amt", "5000");
                await until(page, () => document.querySelector("#dlg #dmsg").textContent !== "");
                at = await dialog(page);
                ok(at.off && at.why === "Only 1,000 USD available", `the transfer, ${scheme}: over what the account has its button is not off with the reason, the figure the dialog says is there`, { off: at.off, why: at.why, avail: at.avail });
                await tap(page, '#mv-place [data-v="WALLET"]');
                await until(page, () => document.querySelector("#mv")?.dataset.to === "WALLET");
                await settled(page);
                await tap(page, "#mv-max");
                await until(page, () => !document.querySelector("#dlg #ok").disabled);
                at = await dialog(page);
                before = await holds(page);
                await tap(page, "#dlg #ok");
                (toast = await said(page)), (after = await holds(page));
                ok(at.typed === "1,000" && same(at.rows, [MARGIN, { choice: ["Wallet*", "Spot"] }]) && toast === "Transferred" && before.quote === 1000 && after.quote === 0 && after.wallet === before.wallet + 1000 && after.spot === before.spot, `the transfer, ${scheme}, out to the wallet: Max does not fill all the account has, or it did not go from the account to the wallet`, { typed: at.typed, rows: at.rows, toast, before, after });
                await page.close();

                // ---- a position's two presses; and the same by the mock's address
                page = await fresh(`scheme=${scheme}&margin=long&atab=positions`, { tab: "account" });
                await page.waitForSelector(".pos [data-add]");
                words = await page.evaluate(() => [document.querySelector(".pos [data-add]").textContent, document.querySelector(".pos [data-out]").textContent, document.querySelector(".pos [data-out]").disabled]);
                ok(same(words, ["Add collateral", "Withdraw", false]), `a position's row, ${scheme}: its two presses are not "Add collateral" and "Withdraw"`, words);
                await tap(page, ".pos [data-add]");
                at = await opened(page);
                ok(at.title === "Transfer" && at.from === "SPOT" && at.to === "MARGIN" && at.token === "USD" && !/collateral/i.test(at.text) && amiss(at).length === 0, `the transfer, ${scheme}, from a position's "Add collateral": it is not the one dialog, into the account, or it says "collateral"`, { title: at.title, from: at.from, to: at.to, token: at.token, amiss: amiss(at) });
                begins(at, `the transfer, ${scheme}, from a position's "Add collateral"`);
                await tap(page, "#dlg .foot .ghost");
                await until(page, () => !document.querySelector("#dlg"));
                await tap(page, ".pos [data-out]");
                at = await opened(page, "BTC");
                const out = { from: at.from, to: at.to, rows: at.rows, token: at.token, avail: at.avail };
                begins(at, `the transfer, ${scheme}, from a position's "Withdraw"`);
                ok(at.title === "Transfer" && at.from === "MARGIN" && at.to === "SPOT" && same(at.rows, [MARGIN, { choice: ["Wallet", "Spot*"] }]) && at.token === "BTC" && num(at.avail) > 0 && num(at.avail) < 0.1 && amiss(at).length === 0, `the transfer, ${scheme}, from a position's "Withdraw": it is not out of the account to the exchange balance, the token the account holds chosen, with the most that can leave now`, { ...out, amiss: amiss(at) });
                // (more than can leave: the reason names the figure the dialog says is there, not all the account holds)
                await page.fill("#mv-amt", "100");
                await until(page, () => document.querySelector("#dlg #dmsg").textContent !== "");
                const over = await dialog(page);
                ok(over.off && over.why === `Only ${at.avail} BTC available`, `the transfer, ${scheme}, out of an account with a loan: over what can leave its button is not off, or the reason does not name the figure the dialog says is there`, { off: over.off, why: over.why, avail: at.avail });
                await page.close();
                page = await fresh(`scheme=${scheme}&margin=long&atab=positions&sheet=transfer&dir=out`, { tab: "account" });
                at = await opened(page, "BTC");
                ok(same({ from: at.from, to: at.to, rows: at.rows, token: at.token, avail: at.avail }, out), `the transfer, ${scheme}, by the mock's address: it is not the dialog as the position's "Withdraw" opens it`, { address: { from: at.from, to: at.to, rows: at.rows, token: at.token, avail: at.avail }, press: out });
                begins(at, `the transfer, ${scheme}, by the mock's address`);
                await page.close();

                // ---- Balances' Transfer: the row's token, from the exchange balance; the table still within its pane
                page = await fresh(`scheme=${scheme}&margin=long&atab=balances`, { tab: "account" });
                await page.waitForSelector("#acct [data-move]");
                const rows = await page.evaluate(() => ({ says: [...document.querySelectorAll("#acct [data-move]")].map((b) => b.textContent), wide: Math.round(document.querySelector("#acct table").getBoundingClientRect().right - document.querySelector("#acct").getBoundingClientRect().right), row: document.querySelector("#acct [data-move]").closest("tr").querySelector(".tk .nm")?.textContent }));
                ok(rows.says.length === 2 && rows.says.every((t) => t === "Transfer") && rows.wide <= 0, `Balances, ${scheme}: the press of a row of the margin market's tokens is not "Transfer", or the table is wider than its pane`, rows);
                await tap(page, "#acct [data-move]");
                at = await opened(page);
                ok(at.title === "Transfer" && at.from === "SPOT" && at.to === "MARGIN" && same(at.rows, [{ choice: ["Wallet", "Spot*"] }, MARGIN]) && at.token === "USD" && amiss(at).length === 0, `the transfer, ${scheme}, from Balances: it is not into the account from the exchange balance, the row's token chosen`, { from: at.from, to: at.to, rows: at.rows, token: at.token, amiss: amiss(at) });
                begins(at, `the transfer, ${scheme}, from Balances`);
                await page.close();

                // ---- an account whose funds do not carry its loan: nothing leaves it, said where the press is and in the dialog
                page = await fresh(`scheme=${scheme}&margin=risk&atab=positions`, { tab: "account" });
                await page.waitForSelector(".pos [data-add]");
                words = await page.evaluate(() => [document.querySelector(".pos [data-out]").disabled, document.querySelector(".pos .pwhy")?.textContent ?? null]);
                ok(same(words, [true, "Withdraw: 1.25x needed"]), `a position's row, ${scheme}, the funds not carrying the loan: "Withdraw" is not off with its reason`, words);
                // (into it a transfer goes, and the press that turns it round is there: pressed, it is out of the account, what can leave is said, and the button is off with the reason in the dialog's line, in view; opened out of it, as by the address, the same)
                await tap(page, ".pos [data-add]");
                at = await opened(page);
                ok(at.to === "MARGIN" && !at.swapOff && at.swapSays === "Swap From and To" && at.why === "", `the transfer, ${scheme}, into an account whose funds do not carry its loan: the press that turns From and To round is off, or the line says something with nothing typed`, { to: at.to, off: at.swapOff, says: at.swapSays, why: at.why });
                await tap(page, "#mv-swap");
                await until(page, () => document.querySelector("#mv")?.dataset.from === "MARGIN" && !!document.querySelector("#dlg #mv-avail") && document.querySelector("#dlg #dmsg").textContent !== "");
                at = (await dialog(page)) ?? NONE;
                ok(at.from === "MARGIN" && at.avail === "0" && !at.maxOn && at.off && at.why === "Margin level under 1.25x" && at.whySeen && !at.swapOff && amiss(at).length === 0, `the transfer, ${scheme}, turned round out of an account whose funds do not carry its loan: it did not turn, Available does not say that nothing can leave, or the button is not off with that reason in the dialog's line, in view`, { from: at.from, avail: at.avail, max: at.maxOn, off: at.off, why: at.why, seen: at.whySeen, swapOff: at.swapOff, amiss: amiss(at) });
                await page.close();
                page = await fresh(`scheme=${scheme}&margin=risk&atab=positions&sheet=transfer&dir=out`, { tab: "account" });
                await until(page, () => document.querySelector("#mv")?.dataset.from === "MARGIN");
                at = (await dialog(page)) ?? NONE;
                ok(at.from === "MARGIN" && at.off && at.why === "Margin level under 1.25x" && at.whySeen && !at.swapOff, `the transfer, ${scheme}, out of an account whose funds do not carry its loan: its button is not off with that reason in view, or the turn back into it is off`, { from: at.from, off: at.off, why: at.why, seen: at.whySeen, swapOff: at.swapOff });
                await page.close();

                // ---- names at their limit: the grid holds, the token's choice may stand under the field, nothing is wider than the dialog
                page = await fresh(`scheme=${scheme}&margin=long&tokens=long&sheet=transfer`);
                at = await opened(page);
                ok(amiss(at, true).length === 0 && at.rows[1].presses === 0 && at.rows[1].cut === false && at.tokens.length === 2, `the transfer, ${scheme}, names at their limit: its grid is not as drawn, or something is wider than the dialog`, { amiss: amiss(at, true), rows: at.rows, boxes: at.boxes });
                await page.close();
            }

            // ---- DEPOSIT AND WITHDRAW ARE THE SAME DIALOG: the wallet a plain value, and the other place Spot, or the choice
            // Spot | the market's margin account where that market's margin is open and the token is one of its two. Between
            // the wallet and Spot the token is the amount's unit, in the field, and nothing is chosen; with the margin account
            // chosen it is chosen at the amount and the account's lines stand. Where the wallet has not let the page read,
            // "Show" stands for its figure. The press between From and To is never off: turned round to a place that holds
            // nothing, Available says 0 and the button is off with "Nothing in Spot", "Nothing in wallet" or "Nothing in
            // Margin" in the dialog's line, in view.
            {
                const DEPOSIT = '#acct tr[data-token="2"] [data-fund="deposit"]', WITHDRAW = '#acct tr[data-token="2"] [data-fund="withdraw"]'; // prettier-ignore
                const open = async (query, button) => { const p = await fresh(query, { tab: "account" }); await p.waitForSelector(button); await tap(p, button); await until(p, () => !!document.querySelector("#dlg #mv-r-avail")); return p; }; // prettier-ignore
                const available = (p) => p.evaluate(() => document.querySelector('#acct tr[data-token="2"] [data-available]')?.textContent ?? null);
                // (no margin: Spot is a plain value)
                let p = await open("atab=balances", DEPOSIT), d = (await dialog(p)) ?? NONE; // prettier-ignore
                ok(d.title === "Transfer" && d.ok === "Transfer" && d.from === "WALLET" && d.to === "SPOT" && d.rows?.[0].plain === "Wallet" && d.rows[1].plain === "Spot" && d.rows[0].presses + d.rows[1].presses === 0 && d.tokens.length === 0 && !d.lines && amiss(d).length === 0 && d.off && d.why === "" && /[1-9]/.test(d.avail ?? "") && d.maxOn && !d.show && !d.swapOff, "Deposit: it is not the Transfer dialog from the wallet to Spot, both plain values, the token the amount's unit, on the one grid", { amiss: amiss(d), d });
                begins(d, "Deposit");
                await p.keyboard.type("34");
                const keyed = await p.inputValue("#mv-amt");
                ok(keyed === "34", "Deposit: what is typed as the dialog opens is not its amount", keyed);
                await tap(p, "#mv-swap");
                await until(p, () => document.querySelector("#dlg #mv")?.dataset.from === "SPOT");
                d = (await dialog(p)) ?? NONE;
                ok(d.from === "SPOT" && d.to === "WALLET" && d.rows?.[0].plain === "Spot" && d.rows[1].plain === "Wallet" && amiss(d).length === 0 && /[1-9]/.test(d.avail ?? "") && d.maxOn, "Deposit, turned round: it is not the transfer from Spot to the wallet, with what Spot has", { amiss: amiss(d), d });
                const whole = d.avail;
                await tap(p, "#mv-max");
                await until(p, () => !document.querySelector("#dlg #ok").disabled);
                d = (await dialog(p)) ?? NONE;
                await tap(p, "#dlg #ok");
                let word = await said(p);
                await until(p, () => document.querySelector('#acct tr[data-token="2"] [data-available]')?.textContent === "0");
                ok(d.typed === whole && word === "Transferred" && (await available(p)) === "0" && (await p.locator(WITHDRAW).count()) === 0, "Withdraw by Max: the amount is not all that Spot has, or it did not go, or Withdraw is still offered with none at Spot", { typed: d.typed, whole, word, available: await available(p) });
                // (nothing at Spot now: Deposit again, the turn is there; turned round, Spot's nought is said and the button is off with that in the line)
                await tap(p, DEPOSIT);
                await until(p, () => !!document.querySelector("#dlg #mv-r-avail"));
                d = (await dialog(p)) ?? NONE;
                ok(d.from === "WALLET" && !d.swapOff && d.swapSays === "Swap From and To" && d.why === "", "Deposit with nothing at Spot: the press that turns From and To round is off, or the line says something with nothing typed", { from: d.from, swapOff: d.swapOff, says: d.swapSays, why: d.why });
                await tap(p, "#mv-swap");
                await until(p, () => document.querySelector("#dlg #mv")?.dataset.from === "SPOT");
                d = (await dialog(p)) ?? NONE;
                ok(d.from === "SPOT" && d.to === "WALLET" && d.avail === "0" && !d.maxOn && d.off && d.why === "Nothing in Spot" && d.whySeen && !d.swapOff && amiss(d).length === 0, "Deposit with nothing at Spot, turned round: it did not turn, Available is not 0 with Max off, or the button is not off with \"Nothing in Spot\" in the dialog's line, in view", { from: d.from, avail: d.avail, max: d.maxOn, off: d.off, why: d.why, seen: d.whySeen, amiss: amiss(d) });
                await p.close();
                p = await open("atab=balances", WITHDRAW);
                d = (await dialog(p)) ?? NONE;
                ok(d.from === "SPOT" && d.to === "WALLET" && d.rows?.[0].plain === "Spot" && d.rows[1].plain === "Wallet" && amiss(d).length === 0 && d.title === "Transfer", "Withdraw: it is not the Transfer dialog from Spot to the wallet", { amiss: amiss(d), d });
                begins(d, "Withdraw");
                await p.close();
                // (a token at Spot that the wallet has none of: Withdraw, turned round, says the wallet's nought, and the button is off with that in the line)
                const NOWHERE = await (async () => { const q = await fresh("atab=balances", { tab: "account" }); await q.waitForSelector(DEPOSIT); const id = await q.evaluate(async () => { const first = (live) => new Promise((said) => { const stop = live((v) => { said(v); queueMicrotask(() => stop()); }); }); return (await first(globalThis.exMock.balances(null))).find((b) => b.wallet === 0n && b.spot > 0n)?.token.id ?? null; }); await q.close(); return id; })(); // prettier-ignore
                p = await open("atab=balances", `#acct tr[data-token="${NOWHERE}"] [data-fund="withdraw"]`);
                d = (await dialog(p)) ?? NONE;
                ok(NOWHERE !== null && d.from === "SPOT" && d.to === "WALLET" && !d.swapOff && d.why === "", "Withdraw of a token the wallet has none of: the press that turns From and To round is off", { token: NOWHERE, from: d.from, swapOff: d.swapOff, why: d.why });
                await tap(p, "#mv-swap");
                await until(p, () => document.querySelector("#dlg #mv")?.dataset.from === "WALLET");
                d = (await dialog(p)) ?? NONE;
                ok(d.from === "WALLET" && d.to === "SPOT" && d.avail === "0" && !d.maxOn && !d.show && d.off && d.why === "Nothing in wallet" && d.whySeen && amiss(d).length === 0, "Withdraw of a token the wallet has none of, turned round: it did not turn, Available is not 0 with Max off, or the button is not off with \"Nothing in wallet\" in the dialog's line, in view", { from: d.from, avail: d.avail, max: d.maxOn, show: d.show, off: d.off, why: d.why, seen: d.whySeen, amiss: amiss(d) });
                await p.close();

                // (the market's margin is open and the token is one of its two: Spot | Margin; the account chosen, the token is chosen at the amount, and 100 goes from the wallet into the account, which owes nothing)
                p = await open("margin=none&atab=balances", DEPOSIT);
                d = (await dialog(p)) ?? NONE;
                ok(d.from === "WALLET" && d.to === "SPOT" && d.rows?.[0].plain === "Wallet" && d.rows[1].choice?.join("|") === "Spot*|Margin BTC/USD" && !d.spills && d.tokens.length === 0 && !d.lines && amiss(d).length === 0, "Deposit where the market's margin is open: the other place is not the choice Spot | Margin, Spot chosen, on the one grid", { amiss: amiss(d), d });
                const before = await holds(p);
                await tap(p, '#mv-place [data-v="MARGIN"]');
                await until(p, () => !!document.querySelector("#dlg #mv-token") && !!document.querySelector("#dlg #mv-avail"));
                d = (await dialog(p)) ?? NONE;
                ok(d.from === "WALLET" && d.to === "MARGIN" && d.rows?.[1].choice?.join("|") === "Spot|Margin BTC/USD*" && !d.spills && d.tokens.length === 2 && d.token === "USD" && d.unit === null && amiss(d, narrow).length === 0 && !d.swapOff, "Deposit, the margin account chosen: the token is not chosen at the amount from the market's two, or the grid is not as drawn", { amiss: amiss(d, narrow), d });
                await p.fill("#mv-amt", "100");
                await until(p, () => !document.querySelector("#dlg #ok").disabled);
                await tap(p, "#dlg #ok");
                word = await said(p);
                const after = await holds(p);
                ok(word === "Transferred" && Math.abs(after.quote - before.quote - 100) < 1e-6 && Math.abs(before.wallet - after.wallet - 100) < 1e-6 && after.spot === before.spot, "Deposit into the margin account: 100 did not go from the wallet into the account", { word, before, after });
                await p.close();

                // (both tokens by names longer than names are shown: the choice holds within its box, and the dialog within the window)
                p = await open("margin=long&tokens=longest&atab=balances", DEPOSIT);
                d = (await dialog(p)) ?? NONE;
                ok(d.rows?.[1].choice?.length === 2 && !d.spills && amiss(d, true).length === 0, "Deposit, names at their limit: the choice of places is wider than its box, or the grid is not as drawn", { amiss: amiss(d, true), d });
                await tap(p, '#mv-place [data-v="MARGIN"]');
                await until(p, () => !!document.querySelector("#dlg #mv-token"));
                d = (await dialog(p)) ?? NONE;
                ok(d.to === "MARGIN" && d.rows?.[1].choice?.length === 2 && !d.spills && amiss(d, true).length === 0, "Deposit into the margin account, names at their limit: the choice of places is wider than its box, or the grid is not as drawn", { amiss: amiss(d, true), d });
                await p.close();

                // (a margin account that holds nothing: the press between From and To is there; turned round, the account's nought is said and the button is off with that in the line)
                p = await open("margin=empty&atab=balances", DEPOSIT);
                await tap(p, '#mv-place [data-v="MARGIN"]');
                await until(p, () => !!document.querySelector("#dlg #mv-token") && !!document.querySelector("#dlg #mv-avail"));
                d = (await dialog(p)) ?? NONE;
                ok(d.to === "MARGIN" && !d.swapOff && d.swapSays === "Swap From and To" && d.why === "", "Deposit into a margin account that holds nothing: the press that turns From and To round is off, or the line says something with nothing typed", { off: d.swapOff, says: d.swapSays, to: d.to, why: d.why });
                await tap(p, "#mv-swap");
                await until(p, () => document.querySelector("#dlg #mv")?.dataset.from === "MARGIN" && document.querySelector("#dlg #mv-avail")?.textContent === "0" && document.querySelector("#dlg #dmsg").textContent !== "");
                d = (await dialog(p)) ?? NONE;
                ok(d.from === "MARGIN" && d.to === "WALLET" && d.avail === "0" && !d.maxOn && d.off && d.why === "Nothing in Margin" && d.whySeen && !d.swapOff && amiss(d, narrow).length === 0, "out of a margin account that holds nothing (Deposit, turned round): it did not turn, Available is not 0 with Max off, or the button is not off with \"Nothing in Margin\" in the dialog's line, in view", { from: d.from, to: d.to, avail: d.avail, max: d.maxOn, off: d.off, why: d.why, seen: d.whySeen, amiss: amiss(d, narrow) });
                await p.fill("#mv-amt", "5");
                d = (await dialog(p)) ?? NONE;
                ok(d.off && d.why === "Nothing in Margin", "out of a margin account that holds nothing, an amount typed: the button is on, or its reason is gone", { off: d.off, why: d.why });
                await p.close();

                // (the wallet has not let the page read: "Show" stands for its figure; pressed and allowed, the figure and Max)
                p = await open("show=nowallet&atab=balances", DEPOSIT);
                d = (await dialog(p)) ?? NONE;
                ok(d.from === "WALLET" && d.show && d.avail === null && !d.maxOn && amiss(d).length === 0, "Deposit, the wallet not shown: \"Show\" does not stand for the wallet's figure, or a figure is drawn", { amiss: amiss(d), d });
                await tap(p, "#mv-read");
                await until(p, () => !!document.querySelector("#dlg #mv-avail"));
                d = (await dialog(p)) ?? NONE;
                ok(!d.show && /[1-9]/.test(d.avail ?? "") && d.maxOn && d.why === "" && amiss(d).length === 0, "Deposit, the wallet shown from the dialog: its figure and Max are not drawn where Show was", { amiss: amiss(d), d });
                await p.close();
            }
        }
        // ---- "rows": THE PERSON'S ROWS THAT COULD NOT BE READ ARE NEVER DRAWN AS "NOTHING THERE" (the mock's `show=norows`:
        // the wallet could not say them; it says them again at Refresh). Both forms, the panes and the sheets, in a browser:
        // what a person sees and can press.
        if (part("rows") && !keptOnly) {
            const until = (page, when, arg = null) => page.waitForFunction(when, arg, { timeout: 5000 }).then(() => true, () => false); // prettier-ignore
            const WORDS = "Balances not available", WHY = "the node could not be asked for what ex holds"; // prettier-ignore
            /** The form, and what the page says around it. `said`: how often the words stand outside the Details panel; `plumbing`: whether the wallet's own words do. */
            const form = (page) =>
                page.evaluate(([words, why]) => {
                    const go = document.querySelector("#go"), b = go.getBoundingClientRect(), box = document.querySelector("#form").getBoundingClientRect(), top = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2); // prettier-ignore
                    // (what a person reads: the page without its Details panel, and without the page's own code, which is in the body of this build)
                    const copy = document.body.cloneNode(true);
                    for (const e of copy.querySelectorAll("#details, script, style")) e.remove();
                    return {
                        go: go.textContent, off: go.disabled, whole: go.scrollWidth <= go.clientWidth + 1 && b.left >= box.left && b.right <= box.right && b.bottom <= innerHeight && !!top && go.contains(top),
                        coll: [...document.querySelectorAll("#mcoll .of")].map((line) => line.textContent).join(" | "), owed: !!document.querySelector("#mowed"), avail: document.querySelector("#avail")?.textContent ?? null, max: document.querySelector("#mmax")?.textContent ?? null,
                        parts: [...document.querySelectorAll("#form .pct button")].map((x) => x.disabled), typed: document.querySelector("#amount").value, raw: document.querySelector("#msg .raw")?.textContent ?? null,
                        badge: document.querySelector("#live .badge")?.textContent ?? null, dialog: !!document.querySelector("#dlg"), toast: document.querySelector("#toast")?.textContent ?? null,
                        said: copy.textContent.split(words).length - 1, plumbing: copy.textContent.includes(why), at: [Math.round(b.left + b.width / 2), Math.round(b.top + b.height / 2)],
                    }; // prettier-ignore
                }, [WORDS, WHY]);
            /** A press of what must be there by now: where it is not, the walk says so and goes on. */
            const tapNow = async (page, selector) => ((await page.locator(selector).count()) ? tap(page, selector) : void ok(false, `${selector} is to be pressed and is not there`));
            /** A press at a place, as a finger or a pointer makes it, whatever stands there. */
            const pressAt = async (page, [x, y]) => { await page.mouse.click(x, y); await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)))); }; // prettier-ignore
            const centre = (page, selector) => page.evaluate((s) => { const b = document.querySelector(s).getBoundingClientRect(); return [Math.round(b.left + b.width / 2), Math.round(b.top + b.height / 2)]; }, selector); // prettier-ignore
            /** A sheet: its line, its button, the figure at `figure` and whether that is a press; and whether the line is whole within the dialog and the dialog within the window. */
            const sheet = (page, figure) =>
                page.evaluate((figure) => {
                    const d = document.querySelector("#dlg"), line = d?.querySelector("#dmsg"), f = d?.querySelector(figure); // prettier-ignore
                    if (!d || !line) return { open: false };
                    const a = d.getBoundingClientRect(), l = line.getBoundingClientRect(); // prettier-ignore
                    return { open: true, title: d.querySelector("h3").textContent, why: line.textContent, raw: line.querySelector(".raw")?.textContent ?? null, off: d.querySelector("#ok").disabled, figure: f?.textContent ?? null, press: f?.tagName === "BUTTON" && !f.disabled, whole: l.left >= a.left && l.right <= a.right + 0.5 && l.bottom <= a.bottom && a.left >= 0 && a.right <= innerWidth && a.bottom <= innerHeight && a.top >= 0 };
                }, figure);
            /** The wallet cannot say the rows from now on (`own` false: nor its own list), or says them again: with the page open. */
            const rows = (page, why, own = true) => page.evaluate(([why, own]) => { globalThis.exMock.rows(why, own); return new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))); }, [why, own]); // prettier-ignore

            // THE MARGIN FORM of a person who has a loan: no figure of the account, the button off and saying so, in view;
            // a press at its place does nothing; the wallet's words behind Details alone; the top bar says "Not live"
            let page = await fresh("show=norows&margin=long");
            await until(page, (words) => document.querySelector("#go")?.textContent === words, WORDS);
            let at = await form(page);
            ok(at.go === WORDS && at.off && at.whole, "the margin form, the account not read: the button is not off, whole and in view, with the words", at);
            ok(at.coll === "— BTC | — USD" && !at.owed && at.max === null && at.parts.every((x) => x), "the margin form, the account not read: a figure of the account is drawn, or something fills an amount", at);
            ok(at.said === 1 && !at.plumbing && at.badge === "Not live", "the margin form, the account not read: the words are not said once, or the wallet's own words are in view, or the page says it is live", at);
            await pressAt(page, at.at);
            await pressAt(page, await centre(page, "#form .pct button:last-child"));
            at = await form(page);
            ok(!at.dialog && at.toast === null && at.typed === "" && at.go === WORDS, "the margin form, the account not read: a press at the button, or at Max, did something", at);
            // (a sheet that did open is closed as a person would close it: the line above has said so, and the walk goes on)
            if (at.dialog) await page.keyboard.press("Escape");
            await tapNow(page, "#msg .det");
            at = await form(page);
            ok(at.raw === WHY, "the margin form, the account not read: what failed the read is not behind Details under the button", at.raw);
            // (opened, those words are where a person can read them: within the window, nothing over them)
            const opened = await seen(page, "#msg .raw");
            ok(opened.there && opened.top >= 0 && opened.under <= 0 && opened.onTop, "the margin form, the account not read: what Details opens is not in view", opened);
            // THE ROWS COME AT REFRESH (the top bar's, in view): the form is the account's, with no reload
            await tapNow(page, "#refresh");
            await until(page, () => !!document.querySelector("#mcoll .of") && !document.querySelector("#mcoll").textContent.includes("—"));
            at = await form(page);
            ok(at.go === "Enter an amount" && at.coll === "0.1 BTC | 0 USD" && at.owed && at.max === null && at.parts.every((x) => !x) && at.said === 0 && at.badge === "Live" && at.raw === null, "the margin form: Refresh did not bring the account, with no reload", at);
            // ... AND THEY GO AND COME WITH THE PAGE OPEN, nothing pressed
            await rows(page, WHY);
            await until(page, (words) => document.querySelector("#go")?.textContent === words, WORDS);
            at = await form(page);
            ok(at.go === WORDS && at.off && at.coll === "— BTC | — USD" && !at.owed && at.badge === "Not live", "the margin form: the account lost with the page open is not said so", at);
            await rows(page, null);
            await until(page, () => !!document.querySelector("#mcoll .of") && !document.querySelector("#mcoll").textContent.includes("—"));
            at = await form(page);
            ok(at.go === "Enter an amount" && at.coll === "0.1 BTC | 0 USD" && at.owed && at.badge === "Live", "the margin form: the account back with the page open is not drawn", at);
            await page.close();

            // THE SPOT FORM: Available is no nought, no Deposit is offered, the button off and saying so
            page = await fresh("show=norows");
            await until(page, (words) => document.querySelector("#go")?.textContent === words, WORDS);
            at = await form(page);
            ok(at.go === WORDS && at.off && at.whole && at.avail === "—" && at.parts.every((x) => x) && at.said === 1 && !at.plumbing, "the spot form, the balances not read: not off with the words, or a figure is drawn", at);
            await pressAt(page, at.at);
            await pressAt(page, await centre(page, "#form .pct button:last-child"));
            at = await form(page);
            ok(!at.dialog && at.toast === null && at.typed === "", "the spot form, the balances not read: a press at the button, or at Max, did something", at);
            if (at.dialog) await page.keyboard.press("Escape");
            await tapNow(page, "#refresh");
            await until(page, () => document.querySelector("#avail")?.textContent !== "—");
            at = await form(page);
            ok(at.go === "Enter an amount" && /^[\d,.]*[1-9][\d,.]* USD$/.test(at.avail ?? "") && at.parts.every((x) => !x) && at.said === 0, "the spot form: Refresh did not bring the balances, with no reload", at);
            await page.close();

            // THE PANES: the mark and its Refresh, whole within the pane and in view; never "none", never an offer made to an
            // empty account; the pane's own Refresh brings the rows
            for (const [pane, query, mark, none, rowsOf] of [["Positions", "show=norows&margin=long&atab=positions", "#unread-positions", "#nopos", "#positions .pos"], ["Balances", "show=norows&atab=balances", "#unread-balances", "#firstdeposit", "#acct tr[data-token]"]]) {
                page = await fresh(query, { tab: "account" });
                await until(page, (mark) => !!document.querySelector(mark), mark);
                const drawn = await page.evaluate(([mark, none, rowsOf]) => {
                    const m = document.querySelector(mark), pane = document.querySelector("#acct").getBoundingClientRect(), b = m?.getBoundingClientRect();
                    return { says: m?.querySelector(".badge")?.textContent ?? null, within: !!b && b.left >= pane.left && b.right <= pane.right && b.width > 0, none: !!document.querySelector(none), rows: document.querySelectorAll(rowsOf).length, count: document.querySelector("#n-pos")?.textContent ?? null };
                }, [mark, none, rowsOf]);
                ok(drawn.says === "Not available" && drawn.within && !drawn.none && drawn.rows === 0 && drawn.count === null, `${pane}, not read: the pane has no mark within it, or says "none", or offers what an empty account is offered`, drawn);
                await tapNow(page, `${mark} #reread`);
                const came = await until(page, ([mark, rowsOf]) => !document.querySelector(mark) && document.querySelectorAll(rowsOf).length > 0, [mark, rowsOf]);
                ok(came, `${pane}: the pane's Refresh did not bring the rows, with no reload`);
                await page.close();
            }

            // THE TRANSFER DIALOG: no figure, Max off, the reason whole within the dialog with the wallet's words behind its
            // Details, the button off; and the account's own when the rows come
            page = await fresh("show=norows&margin=long&sheet=transfer");
            await until(page, () => !!document.querySelector("#dlg #mv-avail"));
            let it = await sheet(page, "#mv-avail");
            ok(it.open && it.figure === "—" && it.off && it.why === WORDS + "Details" && it.whole && (await page.isDisabled("#mv-max")), "the transfer, the balances not read: a figure is drawn, or the button is not off with the reason, whole within the dialog", it);
            await tapNow(page, "#dlg #dmsg .det");
            it = await sheet(page, "#mv-avail");
            ok(it.raw === WHY && it.whole, "the transfer, the balances not read: what failed the read is not behind Details, whole within the dialog", it);
            await page.fill("#mv-amt", "5");
            it = await sheet(page, "#mv-avail");
            ok(it.off && it.why.startsWith(WORDS), "the transfer, the balances not read: an amount typed turned the button on", it);
            await rows(page, null);
            await until(page, () => document.querySelector("#dlg #mv-avail")?.textContent !== "—" && !document.querySelector("#dlg #ok").disabled);
            it = await sheet(page, "#mv-avail");
            ok(/^[\d,.]+$/.test(it.figure ?? "") && !it.off && it.why === "", "the transfer: the rows back with the dialog open are not drawn", it);
            await page.close();

            // A POSITION'S CLOSE SHEET, open when the account can no longer be read: it stands, with the reason and no figure
            page = await fresh("margin=long&atab=positions", { tab: "account" });
            await page.waitForSelector("#positions [data-close]");
            await tap(page, "#positions [data-close]");
            await until(page, () => !!document.querySelector("#dlg #c-amount"));
            await rows(page, WHY);
            await until(page, () => !document.querySelector("#dlg #c-amount"));
            it = await sheet(page, "#c-amount");
            ok(it.open && it.title === "Close BTC/USD" && it.figure === null && it.off && it.why === WORDS + "Details" && it.whole, "the close sheet, the account lost while it is open: it is gone, or draws a figure, or its button is not off with the reason", it);
            await rows(page, null);
            await until(page, () => !!document.querySelector("#dlg #c-amount") && !document.querySelector("#dlg #ok").disabled);
            it = await sheet(page, "#c-amount");
            ok(/BTC$/.test(it.figure ?? "") && !it.off && it.why === "", "the close sheet: the account back with the sheet open is not drawn", it);
            await page.close();

            // ENTER POOL: both Available figures a dash, the button off with the reason, with an amount typed too (no press waits)
            page = await fresh("show=norows&atab=pool", { tab: "account" });
            await page.waitForSelector('[data-pool="join"]');
            const shares = await page.evaluate(() => [document.querySelector("#myshares").textContent, document.querySelector("#myworth").textContent, document.querySelectorAll('[data-pool="leave"]').length]);
            ok(shares[0] === "Not available" && shares[1] === "—" && shares[2] === 0, "the Pool tab, the balances not read: the person's shares are drawn as a figure", shares);
            await tap(page, '[data-pool="join"]');
            await until(page, () => !!document.querySelector("#dlg #p-bmax"));
            await page.fill("#p-base", "0.01");
            await until(page, () => document.querySelector("#p-base").value === "0.01");
            it = await sheet(page, "#p-bmax");
            const receives = await page.evaluate(() => [document.querySelector("#p-qmax").textContent, document.querySelector("#p-shares").textContent]);
            ok(it.figure === "—" && !it.press && receives[0] === "—" && receives[1] === "—" && it.off && it.why === WORDS + "Details" && it.whole, "Enter pool, the balances not read: a figure is drawn, or the button is not off with the reason", { it, receives });
            await page.close();

            // FROM THE WALLET TO SPOT (Deposit: the one Transfer dialog) THE TRANSFER RESTS ON THE WALLET'S OWN FIGURE. The
            // balances lost with the dialog open: where the wallet still says its own list the dialog is as on any day, Max
            // to press and a transfer going; where it cannot say that either, a dash and the button off with the reason.
            // FROM SPOT TO THE WALLET (Withdraw) it rests on the balances: off, with a dash.
            /** The dialog's way and its Max: from where to where, and whether Max can be pressed. */
            const way = (page) => page.evaluate(() => { const g = document.querySelector("#dlg #mv"), max = document.querySelector("#dlg #mv-max"); return { from: g?.dataset.from ?? null, to: g?.dataset.to ?? null, max: !!max && !max.disabled, show: !!document.querySelector("#dlg #mv-read"), unit: document.querySelector("#dlg #mv-unit")?.textContent ?? null }; }); // prettier-ignore
            for (const own of [true, false]) {
                page = await fresh("atab=balances", { tab: "account" });
                await page.waitForSelector('#acct tr[data-token="2"] [data-fund="deposit"]');
                await tap(page, '#acct tr[data-token="2"] [data-fund="deposit"]');
                await until(page, () => /[1-9]/.test(document.querySelector("#dlg #mv-avail")?.textContent ?? ""));
                const before = { ...(await sheet(page, "#mv-avail")), ...(await way(page)) };
                ok(before.title === "Transfer" && before.from === "WALLET" && before.to === "SPOT" && before.max && !before.show && !!before.unit, "a deposit: the walk's premise, the Transfer dialog from the wallet to Spot, with the wallet's figure and Max to press", before);
                await rows(page, WHY, own);
                await until(page, (own) => (document.querySelector("#dlg #mv-avail")?.textContent !== "—") === own, own);
                await page.fill("#mv-amt", "1");
                await until(page, () => document.querySelector("#mv-amt").value === "1");
                it = { ...(await sheet(page, "#mv-avail")), ...(await way(page)) };
                if (own) {
                    ok(it.from === "WALLET" && it.to === "SPOT" && it.unit === before.unit && it.figure === before.figure && it.max && !it.off && it.why === "", "a deposit, the balances not read and the wallet's own figure said: the dialog is not as on any day", { before, it });
                    // (a button that is off is not pressed: the line above has said so)
                    if (!it.off) await tapNow(page, "#dlg #ok");
                    const done = !it.off && (await until(page, () => !document.querySelector("#dlg") && document.querySelector("#toast")?.textContent === "Transferred"));
                    ok(done, "a deposit, the balances not read and the wallet's own figure said: a press did not deposit", await page.evaluate(() => [!!document.querySelector("#dlg"), document.querySelector("#toast")?.textContent ?? null]));
                } else {
                    ok(it.from === "WALLET" && it.to === "SPOT" && it.unit === before.unit && it.figure === "—" && !it.max && it.off && it.why === WORDS + "Details" && it.whole && !it.show, "a deposit, the wallet's own figure not read either: a figure or \"Show\" is drawn, or the button is not off with the reason", it);
                }
                await page.close();
            }
            page = await fresh("atab=balances", { tab: "account" });
            await page.waitForSelector('#acct tr[data-token="2"] [data-fund="withdraw"]');
            await tap(page, '#acct tr[data-token="2"] [data-fund="withdraw"]');
            await until(page, () => /[1-9]/.test(document.querySelector("#dlg #mv-avail")?.textContent ?? ""));
            it = await way(page);
            ok(it.from === "SPOT" && it.to === "WALLET" && it.max, "a withdrawal: the walk's premise, the Transfer dialog from Spot to the wallet, with Max to press", it);
            await rows(page, WHY);
            await until(page, () => document.querySelector("#dlg #mv-avail")?.textContent === "—");
            await page.fill("#mv-amt", "1");
            it = { ...(await sheet(page, "#mv-avail")), ...(await way(page)) };
            ok(it.from === "SPOT" && it.to === "WALLET" && it.figure === "—" && !it.max && it.off && it.why === WORDS + "Details" && it.whole, "a withdrawal, the balances not read: a figure is drawn, or the button is not off with the reason", it);
            await page.close();

            // SIGNED OUT, and AN ACCOUNT TRULY EMPTY, are drawn as they were: the sign-in; the offer of funds
            page = await fresh("show=signedout&margin=long");
            at = await form(page);
            ok(at.go === "Sign in" && !at.off && at.said === 0, "signed out: the margin form does not offer the sign-in", at);
            await page.close();
            page = await fresh("margin=empty");
            await until(page, () => document.querySelector("#go")?.textContent === "Add funds");
            at = await form(page);
            ok(at.go === "Add funds" && !at.off && at.said === 0 && at.badge === "Live", "an empty margin account: the form does not offer funds", at);
            await page.close();
        }
        // ---- "level": THE MARGIN LEVEL'S BAR SAYS WHAT ITS PARTS ARE, AND ITS ROW OPENS THE GUIDE TO IT (the owner, 2026-12-21:
        // "without tool tips I don't know what the green is, what the white line is, and what the full bar means ... clicking
        // on it should bring up a guide that explains how to read it"). In a browser, dark and light: what a pointer resting
        // on each part is told; the row as a button with its sign, 44 high under a finger; the guide whole within the
        // window, the same bar larger with each label where its part stands, the person's own figures in it; its three
        // ways to close, and Enter and Space on the row; one guide at a time.
        if (part("level") && !keptOnly) {
            const until = (page, when, arg = null) => page.waitForFunction(when, arg, { timeout: 5000 }).then(() => true, () => false); // prettier-ignore
            const there = (page) => page.evaluate(() => document.querySelectorAll("#lguide").length);
            /** A press of what is to be there, on top: what is not there, or lies under something, is said and not pressed, and the walk goes on. */
            const tapNow = async (page, selector) => {
                if (!(await page.locator(selector).count())) return void ok(false, `${selector} is to be pressed and is not there`);
                await page.locator(selector).first().scrollIntoViewIfNeeded();
                const it = await seen(page, selector);
                if (!it.onTop) return void ok(false, `${selector} is to be pressed and does not take the press`, it);
                await tap(page, selector);
            };
            const centre = (page, selector) => page.evaluate((s) => { const b = document.querySelector(s).getBoundingClientRect(); return [Math.round(b.left + b.width / 2), Math.round(b.top + b.height / 2)]; }, selector); // prettier-ignore
            /** A row of the margin level: what it is, its sign, its figure, its bar, and how high it is to press. */
            const rowOf = (page, selector) =>
                page.evaluate((selector) => {
                    const r = document.querySelector(selector);
                    if (!r) return { there: false, tag: null, sign: false, signSays: null, figure: null, bar: null, fill: null, ink: null, inView: false, height: 0, focused: false, expanded: null }; // prettier-ignore
                    const b = r.getBoundingClientRect(), q = r.querySelector(".q"), sign = q?.getBoundingClientRect(), bar = r.querySelector(".lb")?.getBoundingClientRect() ?? null; // prettier-ignore
                    const hit = (x, y) => { const top = document.elementFromPoint(x, y); return !!top && r.contains(top); }; // prettier-ignore
                    return {
                        there: true, tag: r.tagName, sign: !!sign && sign.width >= 10 && sign.height >= 10 && sign.left >= b.left && sign.right <= b.right && sign.top >= b.top - 1 && sign.bottom <= b.bottom + 1, signSays: q ? getComputedStyle(q, "::before").content : null,
                        says: r.textContent, figure: r.querySelector(".lvl > b")?.textContent ?? null, bar: bar && { width: bar.width, height: bar.height }, fill: r.querySelector(".lb i")?.style.width ?? null, ink: bar ? getComputedStyle(r.querySelector(".lb i")).backgroundColor : null,
                        inView: b.top >= 0 && b.bottom <= innerHeight && b.left >= 0 && b.right <= innerWidth && hit(b.left + b.width / 2, b.top + b.height / 2), height: Math.round(b.height),
                        focused: document.activeElement === r, expanded: r.getAttribute("aria-expanded"),
                    }; // prettier-ignore
                }, selector);
            /** The guide as it stands: whether it is the page's top sheet, whole within the window; its bar; each label and where it stands; its inks. */
            const guide = (page) =>
                page.evaluate(() => {
                    const d = document.querySelector("#lguide");
                    if (!d) return { open: false };
                    const box = (e) => { const b = e.getBoundingClientRect(); return { left: b.left, right: b.right, top: b.top, bottom: b.bottom, width: b.width, height: b.height }; }; // prettier-ignore
                    const label = (name) => { const e = d.querySelector(`[data-part="${name}"]`); return e ? { says: e.textContent, ...box(e) } : null; }; // prettier-ignore
                    const a = box(d), line = box(d.querySelector(".lb u")), paint = (s) => { const e = d.querySelector(s); return e ? getComputedStyle(e).backgroundColor : null; }; // prettier-ignore
                    return {
                        open: d.open && d.matches(":modal"), within: a.left >= 0 && a.top >= 0 && a.right <= innerWidth && a.bottom <= innerHeight && a.width > 0, scrolls: d.scrollHeight > d.clientHeight + 1, title: d.querySelector("h3").textContent,
                        bar: box(d.querySelector(".lb")), fill: box(d.querySelector(".lb i")), line: (line.left + line.right) / 2, ink: paint(".lb i"), swatches: [paint('[data-part="fill"] .sw'), paint('[data-part="under"] .sw')],
                        labels: { line: label("line"), from: label("from"), full: label("full"), fill: label("fill"), under: label("under"), cover: label("cover"), counts: label("counts") },
                        liq: d.querySelector('[data-part="cover"] b')?.textContent ?? null, paper: getComputedStyle(d).backgroundColor, panel: getComputedStyle(document.querySelector("#form")).backgroundColor,
                    }; // prettier-ignore
                });
            const FORM = "#mhead .lvrow", POS = "#positions .lvrow"; // prettier-ignore
            for (const scheme of ["dark", "light"]) {
                // THE FORM'S ROW, a level that holds: a button with its sign, in view, as high as the head's rows are
                let page = await fresh(`scheme=${scheme}&margin=long`);
                await page.waitForSelector("#mhead #mlevel");
                const row = await rowOf(page, FORM);
                const liq = await page.evaluate(() => document.querySelector("#mliqnow")?.textContent ?? null);
                ok(row.tag === "BUTTON" && row.sign && row.signSays === '"i"' && row.inView && row.height <= 24 && row.expanded === "false", `the margin level's row, ${scheme}: it is not a button with its sign within it, in view, one line high`, row);
                // (on a phone the row shares the head's last line with the liq. price: it is pressed from the head's foot upward there)
                if (narrow) { const high = await pressHigh(page, FORM); ok(high >= 43, `the margin level's row, ${scheme}: under a finger it is not 44 high to press`, high); } // prettier-ignore
                // WHAT A POINTER RESTING ON EACH PART IS TOLD (where a pointer hovers): the fill near its end, the line, the two ends, the figure
                if (!narrow) {
                    const told = await page.evaluate(() => {
                        const lvl = document.querySelector("#mlevel"), box = (s) => lvl.querySelector(s).getBoundingClientRect(), bar = box(".lb"), fill = box(".lb i"), line = box(".lb u"), figure = box(":scope > b"), name = lvl.closest("#mhead > *").firstElementChild.getBoundingClientRect(); // prettier-ignore
                        const at = (x, y) => document.elementFromPoint(x, y)?.closest("[title]")?.title ?? null, y = bar.top + bar.height / 2; // prettier-ignore
                        // (`over`, `beside`: a little off the thin bar and its thinner line, where a pointer comes to rest on its way to them)
                        return { fill: at(fill.right - 3, y), line: at((line.left + line.right) / 2, y), from: at(bar.left + 2, y), full: at(bar.right - 2, y), figure: at(figure.left + figure.width / 2, figure.top + figure.height / 2), over: at(fill.right - 10, bar.top - 4), beside: at((line.left + line.right) / 2 + 3, y), rest: at((fill.right + bar.right) / 2, y), name: at(name.left + 10, name.top + name.height / 2) };
                    });
                    ok(told.fill === `Your level now: ${row.figure}` && told.figure === told.fill && told.line === "1.25x: needed to borrow or withdraw" && told.from === "1.00x: forced cover" && told.full === "2.00x or more", `the margin level's bar, ${scheme}: a pointer resting on a part of it is not told what that part is`, told);
                    ok(told.over === told.fill && told.beside === told.line && told.fill !== null && told.line !== null, `the margin level's bar, ${scheme}: a pointer resting a little over the bar, or just beside its line, is not told what the fill and the line are`, told);
                    ok(told.rest === "How to read this" && told.name === "How to read this", `the margin level's row, ${scheme}: a pointer resting on its name, or on the bar's empty part, is not told what a press does`, told);
                }
                // A PRESS OPENS THE GUIDE: the page's top sheet, whole within the window with nothing to scroll
                await tapNow(page, FORM);
                await until(page, () => !!document.querySelector("#lguide"));
                let g = await guide(page);
                ok(g.open && g.within && !g.scrolls && g.title === "How to read this" && (await there(page)) === 1, `the guide, ${scheme}: it is not open as the top sheet, whole within the window`, g);
                if (g.open) {
                    // (the same bar, larger: its fill the same part of it, in the same colour)
                    ok(!!row.bar && g.bar.width >= 2 * row.bar.width && g.bar.height > row.bar.height && Math.abs(g.fill.width / g.bar.width - parseFloat(row.fill) / 100) < 0.01 && g.ink === row.ink, `the guide, ${scheme}: its bar is not the row's bar drawn larger`, { row: row.bar, fill: row.fill, guide: g.bar, filled: g.fill.width, inks: [row.ink, g.ink] });
                    // (each label where its part stands: the line's over the line, within the bar; the forced cover under the left end; the full bar under the right end)
                    const { line, from, full, fill } = g.labels;
                    ok(!!line && line.says === "1.25x needed to borrow or withdraw" && line.left <= g.line && g.line <= line.right && line.bottom <= g.bar.top + 1 && line.left >= g.bar.left - 1 && line.right <= g.bar.right + 1, `the guide, ${scheme}: the line's label does not stand over the line, within the bar`, { line, at: g.line, bar: g.bar });
                    ok(from.says === "1.00x forced cover" && Math.abs(from.left - g.bar.left) <= 1 && from.top >= g.bar.bottom - 1 && full.says === "2.00x or more" && Math.abs(full.right - g.bar.right) <= 1 && full.top >= g.bar.bottom - 1 && from.right <= full.left, `the guide, ${scheme}: the two ends' labels do not stand under the bar's ends`, { from, full, bar: g.bar });
                    // (the forced cover is at the left end and the line within the bar: the two labels are not at one place)
                    ok(!!line && g.line - g.bar.left >= 0.2 * g.bar.width && from.left < g.line, `the guide, ${scheme}: the line does not stand within the bar, apart from the forced cover's end`, { at: g.line, bar: g.bar });
                    ok(fill.says === `Your level now: ${row.figure}` && liq !== null && g.liq === liq && g.labels.cover.says.includes(`Liq. price ${liq}`), `the guide, ${scheme}: its figures are not the row's own level and the forced-cover price as the form says it`, { fill: fill.says, row: row.figure, liq: [liq, g.liq] });
                    // (a level that holds: its swatch is the bar's colour and not the colour of "under the line")
                    ok(g.swatches[0] === g.ink && g.swatches[1] !== g.ink && !!g.labels.under && !!g.labels.counts, `the guide, ${scheme}: the level's swatch is not the bar's colour, apart from the colour of under the line`, { ink: g.ink, swatches: g.swatches });
                    // (drawn in the scheme's own colours, its words standing out from its ground)
                    const inks = [await contrast(page, "#lguide h3"), await contrast(page, '#lguide [data-part="counts"]'), await contrast(page, '#lguide [data-part="from"]'), await contrast(page, '#lguide [data-part="line"]')];
                    ok(g.paper === g.panel && inks.every((c) => c !== null && c >= 4.5), `the guide, ${scheme}: it is not on the scheme's own ground, or its words do not stand out from it`, { paper: g.paper, panel: g.panel, inks });
                }
                // IT CLOSES BY ITS OWN CLOSE, and the row has the focus again
                await tapNow(page, "#lg-close");
                let shut = await until(page, () => !document.querySelector("#lguide"));
                let after = await rowOf(page, FORM);
                ok(shut && after.focused && after.expanded === "false", `the guide, ${scheme}: its own close does not close it, with the focus back on the row`, { shut, focused: after.focused });
                // ENTER ON THE ROW OPENS IT, ESCAPE CLOSES IT; SPACE OPENS IT, A PRESS OUTSIDE CLOSES IT, and a press inside does not
                await page.evaluate((s) => document.querySelector(s)?.focus(), FORM);
                await page.keyboard.press("Enter");
                const byEnter = await until(page, () => !!document.querySelector("#lguide"));
                await page.keyboard.press("Escape");
                shut = await until(page, () => !document.querySelector("#lguide"));
                after = await rowOf(page, FORM);
                ok(byEnter && shut && after.focused, `the guide, ${scheme}: Enter on the row does not open it, or Escape does not close it with the focus back on the row`, { byEnter, shut, focused: after.focused });
                await page.evaluate((s) => document.querySelector(s)?.focus(), FORM);
                await page.keyboard.press("Space");
                const bySpace = await until(page, () => !!document.querySelector("#lguide"));
                if (bySpace) await page.mouse.click(...(await centre(page, "#lguide .lgkey")));
                const stays = (await there(page)) === 1;
                await page.mouse.click(3, 3);
                shut = await until(page, () => !document.querySelector("#lguide"));
                ok(bySpace && stays && shut, `the guide, ${scheme}: Space on the row does not open it, or a press inside closes it, or a press outside does not`, { bySpace, stays, shut });
                await page.close();

                // A LEVEL UNDER THE LINE: the row has no bar and opens the guide all the same; its bar and the level's swatch are the colour of "under the line"
                page = await fresh(`scheme=${scheme}&margin=edge`);
                await page.waitForSelector("#mhead #mlevel");
                const under = await rowOf(page, FORM);
                await tapNow(page, FORM);
                await until(page, () => !!document.querySelector("#lguide"));
                g = await guide(page);
                ok(under.there && under.bar === null && g.open && g.within && g.labels.fill.says === `Your level now: ${under.figure}` && g.swatches[0] === g.ink && g.swatches[1] === g.ink && g.fill.width > 0 && g.fill.right < g.line, `the guide of a level under the line, ${scheme}: it does not open from a row without a bar, or its bar is not short of the line in the colour of under the line`, { under, ink: g.ink, swatches: g.swatches, fill: g.fill, line: g.line });
                await page.close();

                // A POSITION'S ROW IN THE POSITIONS PANE opens the guide of that position; AND ONE GUIDE AT A TIME: with the form's
                // guide open (the mock's address), a press at the pane's row opens no second one
                page = await fresh(`scheme=${scheme}&margin=long&atab=positions${narrow ? "" : "&guide=level"}`, { tab: "account" });
                await page.waitForSelector("#positions .plevel");
                if (!narrow) {
                    const opened = await until(page, () => !!document.querySelector("#lguide"));
                    await page.mouse.click(...(await centre(page, "#positions .plevel")));
                    await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
                    const count = await there(page);
                    ok(opened && count <= 1, `the guide, ${scheme}: the address does not open it as the page is drawn, or a press at another row while it is open opens a second`, { opened, count });
                    if (count === 1) await page.keyboard.press("Escape");
                    await until(page, () => !document.querySelector("#lguide"));
                }
                const pos = await rowOf(page, POS), posHigh = narrow ? await pressHigh(page, POS) : null; // prettier-ignore
                const posLiq = await page.evaluate(() => document.querySelector("#positions [data-liq]")?.textContent ?? null);
                ok(pos.tag === "BUTTON" && pos.sign && pos.signSays === '"i"' && (!narrow || posHigh >= 43), `a position's margin level row, ${scheme}: it is not a button with its sign${narrow ? ", 44 high under a finger" : ""}`, { ...pos, pressed: posHigh });
                await tapNow(page, POS);
                await until(page, () => !!document.querySelector("#lguide"));
                g = await guide(page);
                ok(g.open && g.within && !g.scrolls && (await there(page)) === 1 && g.labels.fill.says === `Your level now: ${pos.figure}` && posLiq !== null && g.liq === posLiq, `a position's margin level row, ${scheme}: a press does not open the guide of that position, whole within the window`, { open: g.open, within: g.within, fill: g.labels?.fill?.says, figure: pos.figure, liq: [posLiq, g.liq] });
                await page.close();
            }
        }
        // ---- "profit": A POSITION SAYS WHAT ITS LOAN HAS WON OR LOST, AND THE FIGURE OPENS ITS GUIDE. With a network's flags
        // over the sample states, dark and light, at a desk's width and at a phone's two: the figure with its shape, its
        // sign and its share in the colour of a gain or of a loss, whole within its row on one line and clear of the rest
        // of the row's head; a button with its sign (44 high under a finger); what a pointer resting on it is told; the
        // guide by a press, by Enter and by Space, whole within the window, with the price now as the row says it and the
        // interest so far, its words standing out from their ground; its three ways to close, the focus back on the figure;
        // "Near liq. price" beside the level of a position that is near; a loan that has not traded: a dash, and the
        // guide's one sentence. EX_SHOTS: a picture of each state and of each guide is kept there, and of the margin form
        // filled in beside a long's row and a short's.
        if (part("profit") && (!keptOnly || narrow)) {
            const until = (page, when, arg = null) => page.waitForFunction(when, arg, { timeout: 5000 }).then(() => true, () => false); // prettier-ignore
            const FIGURE = "#positions .pos .ppl", TIP = "Interest so far counted in, the closing fee left out"; // prettier-ignore
            const picture = async (page, name) => { if (SHOTS) await page.screenshot({ path: path.join(SHOTS, `${engine}-${width}x${height}-${name}.png`) }); }; // prettier-ignore
            /** The guide is open as a sheet; it is gone. */
            const OPEN = () => !!document.querySelector("#pguide")?.open, GONE = () => !document.querySelector("#pguide"); // prettier-ignore
            /** The Positions pane of a sample state, with a network's flags, its first row scrolled to. */
            const pane = async (state, scheme) => {
                const page = await fresh(`flags=network&scheme=${scheme}&margin=${state}&atab=positions`, { tab: "account" });
                await page.waitForSelector(FIGURE);
                await page.locator("#positions .pos").first().scrollIntoViewIfNeeded();
                return page;
            };
            /** The row's profit figure as it stands: what it is and says, where it lies in its row, what a pointer on it is told, and the row's own figures beside it. */
            const figureOf = (page) =>
                page.evaluate((selector) => {
                    const f = document.querySelector(selector), row = f?.closest(".pos"); // prettier-ignore
                    if (!f) return { there: false };
                    const box = (e) => e.getBoundingClientRect(), b = box(f), r = box(row), q = f.querySelector(".q"), sign = q && box(q), pl = f.querySelector("[data-pl]"), p = box(pl), name = box(f.querySelector("small")); // prettier-ignore
                    const own = (x, y) => { const top = document.elementFromPoint(x, y); return !!top && f.contains(top); }; // prettier-ignore
                    const told = (x, y) => document.elementFromPoint(x, y)?.closest("[title]")?.title ?? null;
                    // (everything else in the row's head that takes room: none of it lies on the figure)
                    const others = [...row.querySelectorAll("header > *")].filter((e) => e !== f).map(box).filter((o) => o.width > 0 && o.height > 0);
                    const num = (text) => Number((/[\d,]*\.?\d+/.exec(text ?? "") ?? ["NaN"])[0].replaceAll(",", ""));
                    const cell = (label) => [...row.querySelectorAll(".pgrid .stat")].find((c) => c.querySelector("small")?.textContent === label)?.querySelector("b")?.textContent ?? null;
                    // (the mark of a position near its forced cover: in the level's own row, clear of the bar and its figure, on one line as the row's "Long" is)
                    const near = row.querySelector(".plevel [data-near]"), tag = near && box(near), lv = row.querySelector(".plevel"), in_ = lv && box(lv), bar = row.querySelector(".plevel .lvl"), fig = bar && box(bar), dir = box(row.querySelector("[data-dir]")); // prettier-ignore
                    // (the coin of the figure's token: how far each edge of its face is from the coin's own, in px; null: no coin is drawn)
                    const face = pl.querySelector(".coin .face:not(.back)"), round = face && box(face.closest(".coin")), fb = face && box(face); // prettier-ignore
                    return {
                        coin: face && [fb.left - round.left, fb.top - round.top, fb.right - round.right, fb.bottom - round.bottom].map((v) => Math.round(v * 10) / 10),
                        there: true, tag: f.tagName, title: f.getAttribute("title"), expanded: f.getAttribute("aria-expanded"), focused: document.activeElement === f,
                        sign: !!sign && sign.width >= 10 && sign.height >= 10 && sign.left >= b.left - 0.5 && sign.right <= b.right + 0.5 && sign.top >= b.top - 1 && sign.bottom <= b.bottom + 1, signSays: q ? getComputedStyle(q, "::before").content : null,
                        says: pl.textContent.replace(/\s+/g, " ").trim(), colour: pl.className, ink: getComputedStyle(pl).color,
                        within: b.left >= r.left - 0.5 && b.right <= r.right + 0.5 && b.top >= r.top - 0.5 && b.bottom <= r.bottom + 0.5 && p.left >= b.left - 0.5 && p.right <= b.right + 0.5 && b.left >= 0 && b.right <= innerWidth,
                        oneLine: p.height < 2 * parseFloat(getComputedStyle(pl).fontSize), onTop: own(b.left + b.width / 2, b.top + b.height / 2),
                        apart: others.every((o) => o.right <= b.left + 0.5 || o.left >= b.right - 0.5 || o.bottom <= b.top + 0.5 || o.top >= b.bottom - 0.5),
                        told: [told(p.left + 4, p.top + p.height / 2), told(name.left + 4, name.top + name.height / 2)],
                        entry: num(row.querySelector("[data-entry]")?.textContent), price: num(cell("Price")), priceSays: cell("Price"), size: num(row.querySelector("[data-size]")?.textContent),
                        near: near?.textContent ?? null,
                        nearWhole: !!tag && !!in_ && !!fig && tag.left >= in_.left - 0.5 && tag.right <= in_.right + 0.5 && tag.top >= in_.top - 0.5 && tag.bottom <= in_.bottom + 0.5 && tag.right <= innerWidth && tag.left >= 0 && Math.abs(tag.height - dir.height) <= 1 && (tag.left >= fig.right - 0.5 || tag.right <= fig.left + 0.5 || tag.top >= fig.bottom - 0.5 || tag.bottom <= fig.top + 0.5),
                        level: row.querySelector(".plevel .lvl > b")?.textContent ?? null, liqInk: row.querySelector("[data-liq]")?.className ?? null,
                    }; // prettier-ignore
                }, FIGURE);
            /** What a figure says, in its parts: the shape, the amount's sign and figure, the token, the share's sign and figure; null: it says no such thing. */
            const parts = (says) => {
                const m = /^([▲▼]) ([+−])([\d,]+(?:\.\d+)?) (\S+) ([+−])(\d+\.\d\d)%$/.exec(says ?? "");
                return m && { shape: m[1], sign: m[2], amount: Number(m[3].replaceAll(",", "")), token: m[4], shareSign: m[5], share: Number(m[6]) };
            };
            /** The figure is the row's own arithmetic of a long (the sample states' positions are longs): what the size has won or lost between the entry price and the price now, and that as a share of what it cost, TO THE NEAREST HUNDREDTH OF A PERCENT (never further from it than half a hundredth: a share that is cut is, where its third place is 5 or more). */
            const adds = (f, says) => !!says && Math.abs(says.amount - Math.abs(f.price - f.entry) * f.size) <= Math.max(0.006, 0.0005 * says.amount) && Math.abs(says.share - (100 * says.amount) / (f.entry * f.size)) <= 0.00501;
            /** WHOLE WITHIN ITS ROW, at every width: on one line, within the row and the window, on top at its own middle, and nothing else of the row's head on it. */
            const whole = (f, state, scheme) => ok(f.there && f.within && f.oneLine && f.onTop && f.apart, `the profit figure of ${state}, ${scheme}: it is not whole within its row on one line, clear of the rest of the row's head`, { within: f.within, oneLine: f.oneLine, onTop: f.onTop, apart: f.apart, says: f.says });
            /** The guide as it stands: whether it is the page's top sheet, whole within the window; its two figures, each beside its name; its words. */
            const guideOf = (page) =>
                page.evaluate(() => {
                    const d = document.querySelector("#pguide");
                    if (!d) return { open: false };
                    const a = d.getBoundingClientRect(), said = (name) => d.querySelector(`[data-part="${name}"]`)?.textContent.replace(/\s+/g, " ").trim() ?? null; // prettier-ignore
                    const rows = [...d.querySelectorAll(".pgrows dt")].map((t) => { const tb = t.getBoundingClientRect(), vb = t.nextElementSibling.getBoundingClientRect(); return { name: t.textContent, beside: Math.abs(tb.top - vb.top) < tb.height && vb.left >= tb.left + 20 && tb.left >= a.left && vb.right <= a.right }; }); // prettier-ignore
                    return { open: d.open && d.matches(":modal"), within: a.left >= 0 && a.top >= 0 && a.right <= innerWidth && a.bottom <= innerHeight && a.width > 0, scrolls: d.scrollHeight > d.clientHeight + 1, title: d.querySelector("h3").textContent, price: said("price"), interest: said("interest"), counts: said("counts"), of: said("of"), none: said("none"), rows };
                });
            const guides = (page) => page.evaluate(() => document.querySelectorAll("#pguide").length);
            for (const scheme of ["dark", "light"]) {
                // A POSITION THAT HAS WON: the figure, a button with its sign; its shape, sign, amount and share, in the colour of a gain
                let page = await pane("long", scheme);
                const won = await figureOf(page), wonSays = parts(won.says); // prettier-ignore
                await picture(page, `${scheme}-profit-won`);
                ok(won.tag === "BUTTON" && won.sign && won.signSays === '"i"' && won.expanded === "false", `the profit figure, ${scheme}: it is not a button with its sign within it`, won);
                ok(!!wonSays && wonSays.shape === "▲" && wonSays.sign === "+" && wonSays.shareSign === "+" && won.colour === "up" && won.price > won.entry && adds(won, wonSays), `the profit figure of a position that has won, ${scheme}: it does not say a gain with its shape, its sign and its share, the row's own figures`, { says: won.says, colour: won.colour, entry: won.entry, price: won.price, size: won.size });
                whole(won, "a position that has won", scheme);
                // (the figure's token has its coin, drawn as coins are everywhere: the face fills the coin's own round)
                ok(!!won.coin && won.coin.every((v) => Math.abs(v) <= 0.5), `the profit figure, ${scheme}: the coin of its token is not drawn as a coin is, its face within its own round`, won.coin);
                // (where a pointer hovers: resting on the figure or on its name, it is told what the figure counts; under a finger the figure is 44 high to press)
                if (!narrow) ok(won.told[0] === TIP && won.told[1] === TIP, `the profit figure, ${scheme}: a pointer resting on it is not told what the figure counts`, won.told);
                else { const high = await pressHigh(page, FIGURE); ok(high >= 43, `the profit figure, ${scheme}: under a finger it is not 44 high to press`, high); } // prettier-ignore
                // A PRESS OPENS THE GUIDE: the page's top sheet, whole within the window with nothing to scroll
                await tap(page, FIGURE);
                await until(page, OPEN);
                const g = await guideOf(page);
                await picture(page, `${scheme}-profit-guide`);
                ok(g.open && g.within && !g.scrolls && g.title === "Profit / loss" && (await guides(page)) === 1, `the profit guide, ${scheme}: it is not open as the top sheet, whole within the window`, g);
                if (g.open) {
                    // (the price now is the row's own; the interest so far is an amount of the token owed; then what is counted, and of what)
                    ok(g.price === won.priceSays && /^[\d,.]+ \S+$/.test(g.interest ?? "") && g.rows.length === 2 && g.rows[0].name === "Price now" && g.rows[1].name === "Interest so far" && g.rows.every((r) => r.beside) && g.counts === TIP + "." && /^It is what the loan has won or lost at the price now\./.test(g.of ?? "") && g.none === null, `the profit guide, ${scheme}: it does not say the price now as the row says it and the interest so far, each beside its name, and what the figure counts`, g);
                    // (drawn in the scheme's own colours: its words stand out from its ground)
                    const inks = [await contrast(page, "#pguide h3"), await contrast(page, "#pguide .pgrows dt"), await contrast(page, "#pguide .pgrows dd"), await contrast(page, '#pguide [data-part="counts"]'), await contrast(page, '#pguide [data-part="of"]')];
                    ok(inks.every((c) => c !== null && c >= 4.5), `the profit guide, ${scheme}: its words do not stand out from its ground`, inks);
                }
                // IT CLOSES BY ITS OWN CLOSE, and the figure has the focus again
                if (g.open) await tap(page, "#pg-close");
                let shut = await until(page, GONE);
                let after = await figureOf(page);
                ok(shut && after.focused && after.expanded === "false", `the profit guide, ${scheme}: its own close does not close it, with the focus back on the figure`, { shut, focused: after.focused, expanded: after.expanded });
                // ENTER ON THE FIGURE OPENS IT, ESCAPE CLOSES IT with the focus back; SPACE OPENS IT, a press inside it does not close it, A PRESS OUTSIDE DOES
                // (a guide its own close left open is closed by Escape first: the keys begin on the figure either way)
                if (!shut) { await page.keyboard.press("Escape"); await until(page, GONE); } // prettier-ignore
                await page.evaluate((s) => document.querySelector(s)?.focus(), FIGURE);
                await page.keyboard.press("Enter");
                const byEnter = await until(page, OPEN);
                await page.keyboard.press("Escape");
                shut = await until(page, GONE);
                after = await figureOf(page);
                await page.evaluate((s) => document.querySelector(s)?.focus(), FIGURE);
                await page.keyboard.press("Space");
                const bySpace = await until(page, OPEN);
                if (bySpace) await page.mouse.click(...(await page.evaluate(() => { const b = document.querySelector('#pguide [data-part="of"]').getBoundingClientRect(); return [Math.round(b.left + b.width / 2), Math.round(b.top + b.height / 2)]; }))); // prettier-ignore
                const stays = (await guides(page)) === 1;
                await page.mouse.click(3, 3);
                const out = await until(page, GONE);
                ok(byEnter && shut && after.focused && bySpace && stays && out, `the profit guide, ${scheme}: Enter or Space on the figure does not open it, or Escape does not close it with the focus back, or a press inside closes it, or a press outside does not`, { byEnter, shut, focused: after.focused, bySpace, stays, out });
                await page.close();

                // A POSITION THAT HAS LOST: the other shape and sign, in the colour of a loss
                page = await pane("edge", scheme);
                const lost = await figureOf(page), lostSays = parts(lost.says); // prettier-ignore
                await picture(page, `${scheme}-profit-lost`);
                ok(!!lostSays && lostSays.shape === "▼" && lostSays.sign === "−" && lostSays.shareSign === "−" && lost.colour === "down" && lost.ink !== won.ink && lost.price < lost.entry && adds(lost, lostSays), `the profit figure of a position that has lost, ${scheme}: it does not say a loss with its shape, its sign and its share, in a colour of its own`, { says: lost.says, colour: lost.colour, inks: [won.ink, lost.ink], entry: lost.entry, price: lost.price, size: lost.size });
                whole(lost, "a position that has lost", scheme);
                await page.close();

                // A POSITION NEAR ITS FORCED COVER says so beside its level, whole within the row, the forced-cover price in the warning's ink
                page = await pane("risk", scheme);
                const near = await figureOf(page);
                await picture(page, `${scheme}-profit-near`);
                ok(near.near === "▲ Near liq. price" && near.nearWhole && /^\d\.\d\dx$/.test(near.level ?? "") && near.liqInk === "warnink", `a position near its forced cover, ${scheme}: its row does not say "Near liq. price" beside its level, whole within the row`, { near: near.near, whole: near.nearWhole, level: near.level, liq: near.liqInk });
                whole(near, "a position near its forced cover", scheme);
                // (ITS SHARE IS SAID TO THE NEAREST: it has lost 450 of 6,850, which is 6.569%, and reads −6.57%; cut, it would read −6.56%)
                const nearSays = parts(near.says);
                ok(!!nearSays && nearSays.shape === "▼" && nearSays.shareSign === "−" && adds(near, nearSays), `the profit figure of a position near its forced cover, ${scheme}: its share is not what the position has lost of what it cost, to the nearest hundredth of a percent`, { says: near.says, entry: near.entry, price: near.price, size: near.size });
                await page.close();

                // A LOAN THAT HAS NOT TRADED (all of it waits in an order): a dash in no colour, still a button; its guide says that and no figure
                page = await pane("waiting", scheme);
                const none = await figureOf(page);
                await picture(page, `${scheme}-profit-none`);
                ok(none.tag === "BUTTON" && none.says === "—" && none.colour === "", `the profit figure of a loan that has not traded, ${scheme}: it is not a dash in no colour, a button still`, { tag: none.tag, says: none.says, colour: none.colour });
                whole(none, "a loan that has not traded", scheme);
                await tap(page, FIGURE);
                await until(page, OPEN);
                const dash = await guideOf(page);
                await picture(page, `${scheme}-profit-none-guide`);
                ok(dash.open && dash.none === "Nothing of the loan has traded yet." && dash.price === null && dash.interest === null && dash.rows.length === 0, `the profit guide of a loan that has not traded, ${scheme}: it does not say that one sentence, with no price and no interest`, dash);
                await page.close();

                // EX_SHOTS ALONE, AND NOTHING IS MEASURED HERE: THE MARGIN FORM FILLED IN BESIDE THE POSITION ITS ORDER ADDS TO,
                // of a long and of a short (a limit purchase of 0.01, the order the button's own states are walked with). A
                // desk has the form and the Positions row in one window; a phone shows a section at a time: the form, and
                // after it the short's row (a long's row is "profit-won"). A form that has not said in time what the order
                // does is named in a "note" line, and its picture is kept as it stands.
                if (SHOTS) {
                    for (const state of ["long", "short"]) {
                        page = await fresh(`flags=network&scheme=${scheme}&margin=${state}&form=margin&type=limit&amount=0.01&atab=positions`);
                        const says = await until(page, () => document.querySelector("#form")?.getAttribute("data-mode") === "margin" && !!document.querySelector("#mliq"));
                        if (!says) results.push(`note  ${where}: the picture of the margin form, ${state}, ${scheme}: the form has not said what the order does`);
                        if (!narrow && (await until(page, () => !!document.querySelector("#positions .pos")))) await page.locator("#positions .pos").first().scrollIntoViewIfNeeded();
                        await picture(page, `${scheme}-margin-${state}`);
                        await page.close();
                    }
                    if (narrow) {
                        page = await pane("short", scheme);
                        await picture(page, `${scheme}-margin-short-row`);
                        await page.close();
                    }
                }
            }
        }
        // ---- "heads": BALANCES IS HEADED BY WHAT STANDS BESIDE IT, on the sample page as with a network's flags: a Margin column
        // only where the margin of the market shown is open (a cell in every row), the first figure headed "Spot" beside
        // it, and "Available" where there is none.
        if (part("heads") && !keptOnly) {
            for (const [query, market, open] of [["margin=long", 1, true], ["margin=long&flags=network", 1, true], ["margin=long&market=2", 2, false], ["margin=long&flags=network&market=2", 2, false]]) {
                const page = await context.newPage();
                await page.goto(`file://${FILE}?tick=off&${query}&atab=balances${narrow ? "&tab=account" : ""}`);
                await page.waitForSelector("#acct tr[data-token]");
                // (what the plugin says of the market's margin has been heard, and the page drawn after it)
                const side = await page.evaluate((id) => new Promise((done) => globalThis.exMock.margin_market(id)((v) => done(!!v?.open))), market);
                if (open) await page.waitForSelector("#th-margin");
                await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
                const heads = await page.evaluate(() => ({ first: document.querySelector("#th-spot")?.textContent ?? null, margin: document.querySelector("#th-margin")?.textContent ?? null, cells: document.querySelectorAll("#acct td[data-margin]").length, rows: document.querySelectorAll("#acct tr[data-token]").length }));
                const right = open ? heads.first === "Spot" && /^Margin/.test(heads.margin ?? "") && heads.rows > 0 && heads.cells === heads.rows : heads.first === "Available" && heads.margin === null && heads.cells === 0;
                ok(side === open && right, `Balances (${query}): ${open ? "the market's margin is open and the table has no Margin column in every row, or its first figure is not headed Spot" : "the market's margin is not open and the table has a Margin column, or its first figure is not headed Available"}`, { open: side, ...heads });
                await page.close();
            }
        }
        // ---- THE WAY INTO MARGIN, with the flags a network has (`flags=network`: nothing of stage 2). The page opens on
        // the Spot form (its address names no form). Where the market's margin is open the Spot form offers Spot /
        // Margin, in view, and each form leads to the other; an address that names the Margin form opens on it; where
        // the margin is not open, no switch is offered at all.
        if (part("way") && !keptOnly) {
            const mode = (page) => page.evaluate(() => document.querySelector("#form").getAttribute("data-mode"));
            const page = await open("margin=long&flags=network");
            await page.waitForSelector("#form #modes");
            ok((await mode(page)) !== "margin" && (await page.getAttribute("#app", "data-stage2")) === "off", "with a network's flags the form does not open on Spot, or stage 2 is on the page", await mode(page));
            const offered = await page.evaluate(() => [...document.querySelectorAll("#form #modes button")].map((b) => [b.textContent, b.getAttribute("aria-pressed"), b.disabled]));
            ok(JSON.stringify(offered) === JSON.stringify([["Spot", "true", false], ["Margin", "false", false]]), "the Spot form of a market whose margin is open does not offer Spot / Margin", offered);
            await press(page, "#modes button:nth-child(2)");
            await page.waitForFunction(() => document.querySelector("#form").getAttribute("data-mode") === "margin");
            await press(page, "#modes button:first-child");
            await page.waitForFunction(() => document.querySelector("#form").getAttribute("data-mode") !== "margin");
            await page.close();
            const named = await open("margin=long&flags=network&form=margin");
            await named.waitForSelector("#form #modes");
            ok((await mode(named)) === "margin", "an address that names the Margin form does not open on it", await mode(named));
            await named.close();
            const other = await open("margin=long&flags=network&market=2");
            const side = await other.evaluate(() => new Promise((done) => globalThis.exMock.margin_market(2)((v) => done(v ? v.open : null))));
            ok(side === false && (await mode(other)) !== "margin" && (await other.locator("#modes").count()) === 0, "a market whose margin is not open offers Spot / Margin", { open: side, switches: await other.locator("#modes").count() });
            await other.close();
        }
        // ---- "stays": NOTHING UNDER THE HEAD OF THE MARGIN FORM MOVES, WHATEVER THE ACCOUNT DOES. The head's height is one
        // constant. Its lines are always there: Borrowed, the balance's two (both tokens of the market, the base token
        // first; one the account has none of says 0, dim), Margin level and Liq. price, each a dim dash where there is
        // nothing to say; and each is one line of text at every width. WALKED AS ONE ACCOUNT'S DAY, with the names as
        // they are and with names longer than their place: a second token arrives (a transfer in); a token leaves (all of it
        // out); a loan is opened (a market purchase of more than the account holds); it is paid back in full (the sale
        // of what was bought); a loan is opened again and paid back by the sale of PART of the collateral, which
        // leaves a good part of both tokens in the account. Before and after each, measured as a person finds the form (the same side
        // and kind chosen, no amount typed): the lines of the head, Buy / Sell, the row of the kinds of order, the
        // amount and the button stand where they stood, and the page is not scrolled.
        // NO LINE TAKES A SECOND LINE OF TEXT: in every state walked each line is as high as every other, every piece
        // of a line stands within its line and within the head with none over another, a figure and a loan's rate are
        // whole, and so is the line's own name. A token's name that does not fit is cut with "…": the whole of it is
        // the token's tip, and shows at a press on the token.
        if (part("stays") && !keptOnly) {
            // (the sample market's two tokens, as the mock numbers them: the base token, BTC, and the quote token, USD)
            const BASE = "3", QUOTE = "2"; // prettier-ignore
            for (const [names, query] of [["the names as they are", ""], ["names longer than their place", "&tokens=longest"]]) {
                const page = await fresh("margin=none&type=market" + query);
                await page.waitForSelector("#mcoll .tok");
                /**
                 * A press as a person's, who presses a control where it stands: at its own place while it is wholly in
                 * the window and on top there, so that nothing is scrolled for it (a control out of the window is
                 * scrolled to first, as a person would). What scrolls after such a press, the page scrolled.
                 */
                const touch = async (selector) => {
                    const it = await page.evaluate((s) => {
                        const e = document.querySelector(s), b = e?.getBoundingClientRect(); // prettier-ignore
                        if (!b) return null;
                        const x = b.left + b.width / 2, y = b.top + b.height / 2, top = document.elementFromPoint(x, y); // prettier-ignore
                        return { x, y, within: b.width > 0 && b.top >= 0 && b.bottom <= innerHeight && b.left >= 0 && b.right <= innerWidth && !!top && e.contains(top) };
                    }, selector);
                    if (!it?.within) return tap(page, selector);
                    await page.mouse.click(it.x, it.y);
                };
                const stands = (of = page) =>
                    of.evaluate(() => {
                        const tenth = (v) => Math.round(v * 10) / 10, ink = (e) => getComputedStyle(e).color; // prettier-ignore
                        const head = document.querySelector("#mhead"), box = head.getBoundingClientRect(), lines = [...head.querySelectorAll(":scope > div:not(.mbal), :scope > .lvrow, :scope > .mbal > div")]; // prettier-ignore
                        /** The pieces of a line, in their order: its name, and after it each thing that has a box of its own (a figure is a text that stands by itself among them). */
                        const pieces = (line) => {
                            const found = [];
                            const within = (node) => {
                                for (const child of node.childNodes) {
                                    if (child.nodeType === 3 && child.textContent.trim()) { const all = document.createRange(); all.selectNodeContents(child); found.push(["a figure", all.getBoundingClientRect()]); } // prettier-ignore
                                    else if (child.nodeType === 1 && getComputedStyle(child).display === "contents") within(child);
                                    else if (child.nodeType === 1) found.push([child === line.children[0] ? "the line's name" : child.matches(".tok") ? "a token" : child.matches(".cost") ? "the rate" : "what the line says", child.getBoundingClientRect()]);
                                }
                            };
                            within(line);
                            return found.filter(([, b]) => b.width > 0);
                        };
                        /** What of a line does not stand where it should: outside its line, outside the head, or over the piece after it. */
                        const astray = lines.flatMap((line) => {
                            const l = line.getBoundingClientRect(), all = pieces(line), name = line.children[0].textContent || "the balance's second line"; // prettier-ignore
                            return all.flatMap(([what, b], i) => [
                                ...(b.top < l.top - 1.5 || b.bottom > l.bottom + 1.5 ? [`${name}: ${what} stands outside its line`] : []),
                                ...(b.left < box.left - 0.5 || b.right > box.right + 0.5 ? [`${name}: ${what} stands outside the head`] : []),
                                ...(i + 1 < all.length && b.right > all[i + 1][1].left + 0.5 ? [`${name}: ${what} stands over ${all[i + 1][0]}`] : []),
                            ]);
                        });
                        const rate = head.querySelector(".cost");
                        return {
                            lines: lines.map((line) => [line.children[0].textContent, line.children[1].textContent.replace(/\s+/g, " ").trim()]), dim: lines.map((line) => line.children[1].classList.contains("dim")),
                            inks: lines.map((line) => ink(line.children[1])), name: ink(lines[0].children[0]), held: [...head.querySelectorAll("#mcoll .tok")].map((token) => token.getAttribute("data-tok")),
                            tops: lines.map((line) => tenth(line.getBoundingClientRect().top)), highs: lines.map((line) => tenth(line.getBoundingClientRect().height)),
                            rows: [["Buy / Sell", "#form .sides"], ["the kinds of order", "#form .types"], ["the amount", "#amount"], ["the button", "#go"]].map(([name, s]) => [name, tenth(document.querySelector(s).getBoundingClientRect().top)]),
                            astray, whole: lines.map((line) => line.children[0].scrollWidth <= line.children[0].clientWidth), rate: rate ? rate.scrollWidth <= rate.clientWidth : null,
                            tokens: [...head.querySelectorAll(".tok")].map((token) => { const nm = token.querySelector(".nm"); return { says: nm.textContent, cut: nm.scrollWidth > nm.clientWidth, dots: getComputedStyle(nm).textOverflow === "ellipsis", tip: token.getAttribute("title") }; }),
                            owes: !!document.querySelector("#mowed"), side: document.querySelector("#form .sides [aria-pressed=true]").textContent, typed: document.querySelector("#amount").value, scrolled: Math.round(window.scrollY),
                            most: document.querySelector("#mmax")?.textContent ?? null,
                        }; // prettier-ignore
                    });
                const stood = (x, y) => JSON.stringify([x.tops, x.rows, x.scrolled]) === JSON.stringify([y.tops, y.rows, y.scrolled]);
                /** The two lines of the balance: what each says, without its token's name ("0", "1,000"). */
                const funds = (at) => [at.lines[1][1], at.lines[2][1]].map((says) => says.split(" ")[0]);
                /**
                 * A STATE OF THE HEAD IS SOUND: its five lines by their names, the three of a loan a dash where nothing is
                 * owed and a figure where a loan stands; the balance both tokens, the base token first, a 0 dim and a figure
                 * not; every line one line of text, as high as every other, each piece where it should stand; the lines'
                 * names and the rate whole; a name that is cut, cut with "…" and whole in its token's tip.
                 */
                const sound = (at, state) => {
                    const dash = at.lines.map(([, says]) => says === "—");
                    ok(JSON.stringify(at.lines.map(([name]) => name)) === JSON.stringify(["Borrowed", at.owes ? "Collateral" : "Margin balance", "", "Margin level", "Liq. price"]) && dash[0] === !at.owes && dash[3] === !at.owes && dash[4] === !at.owes, `${names}, ${state}: the head of the margin form does not have its five lines (Borrowed, the balance's two, Margin level, Liq. price), the three of a loan a dash while nothing is owed and a figure while a loan stands`, at.lines);
                    ok(JSON.stringify(at.held) === JSON.stringify([BASE, QUOTE]) && [1, 2].every((i) => /^[\d,.]+ \S/.test(at.lines[i][1]) && (funds(at)[i - 1] === "0") === at.dim[i]), `${names}, ${state}: the balance is not both tokens of the market, the base token first, a line each, a token the account has none of a dim 0 and no other line dim`, { lines: at.lines.slice(1, 3), dim: at.dim.slice(1, 3), tokens: at.held });
                    ok(at.highs.every((high) => high === at.highs[0]) && at.astray.length === 0, `${names}, ${state}: a line of the head is not one line of text as high as every other, or a piece of a line stands outside its line, outside the head or over the next piece`, { highs: at.highs, astray: at.astray });
                    ok(at.whole.every((x) => x) && at.rate !== false && at.tokens.every((token) => !token.cut || (token.dots && (token.tip ?? "").includes(token.says))), `${names}, ${state}: a line's own name or a loan's rate is cut; or a token's name that does not fit is not cut with "…", or its whole is not the token's tip`, { names: at.whole, rate: at.rate, tokens: at.tokens });
                };
                /**
                 * One move with the Transfer dialog, of the base token: into the margin account (an amount typed) or out of
                 * it (all of it, with Max); until the dialog is gone and the head says something else than it said (what
                 * it then says, and where, is the checks' to judge: the wait takes no line of it for granted).
                 */
                const move = async (out, amount) => {
                    const said = await page.evaluate(() => document.querySelector("#mhead").textContent);
                    await touch("#mmove");
                    await page.waitForSelector("#dlg #mv-amt");
                    if (out) {
                        await touch("#mv-swap");
                        await page.waitForFunction(() => document.querySelector("#dlg #mv")?.getAttribute("data-from") === "MARGIN");
                    }
                    await touch(`#mv-token [data-v="${BASE}"]`);
                    await page.waitForFunction((token) => document.querySelector(`#mv-token [data-v="${token}"]`)?.getAttribute("aria-pressed") === "true" && !!document.querySelector("#mv-avail"), BASE);
                    if (out) await touch("#mv-max");
                    else await page.locator("#mv-amt").fill(amount);
                    await page.waitForFunction(() => document.querySelector("#mv-amt").value !== "" && !document.querySelector("#dlg #ok").disabled);
                    await touch("#dlg #ok");
                    await page.waitForFunction((said) => !document.querySelector("#dlg") && document.querySelector("#mhead").textContent !== said, said);
                };
                /** A market order of the side chosen, of an amount, typed and pressed as a person does; until the head says a loan (or none) and the amount is empty again. */
                const order = async (amount, owes) => {
                    await touch("#amount");
                    await page.keyboard.type(amount);
                    await page.waitForFunction(() => !document.querySelector("#go").disabled);
                    await touch("#go");
                    await page.waitForFunction((owes) => !!document.querySelector("#mowed") === owes && document.querySelector("#amount").value === "", owes);
                };
                const side = async (sell) => {
                    await touch(sell ? "#form .sides .s" : "#form .sides .b");
                    await page.waitForFunction((sell) => document.querySelector(sell ? "#form .sides .s" : "#form .sides .b").getAttribute("aria-pressed") === "true", sell);
                };

                // NOTHING OWED, ONE TOKEN HELD (1,000 of the quote token): the dashes are in the dim ink of the lines' names, and so is the 0
                const one = await stands();
                sound(one, "nothing owed, one token held");
                ok(!one.owes && JSON.stringify(funds(one)) === JSON.stringify(["0", "1,000"]) && one.side === "Buy" && one.typed === "", "the walk's premise: the account holds 1,000 of the quote token alone and owes nothing, and the form opens on Buy with no amount", one.lines);
                ok([0, 1, 3, 4].every((i) => one.inks[i] === one.name) && one.inks[2] !== one.name, `${names}: a dash of the head, or the 0 of a token the account has none of, is not in the dim ink of the lines' names; or a figure is`, { inks: one.inks, name: one.name });
                // AN ACCOUNT WITH NOTHING IN IT: the lines of the head and every row of the form stand where they stand with
                // something in it. (No most of an order is written in either: it is asked at a press of the row of parts.)
                const bare = await fresh("margin=empty&type=market" + query);
                // (until the head's balance is there: what its lines are is the checks' to judge, the wait takes no line of it for granted)
                await bare.waitForSelector("#mcoll", { state: "attached" });
                const none = await stands(bare);
                sound(none, "nothing in the account");
                ok(none.most === null && one.most === null && JSON.stringify(funds(none)) === JSON.stringify(["0", "0"]), "the walk's premise: an account with nothing in it; and no most of an order is written by the amount, in it or in one with 1,000 of the quote token", { nothing: [none.most, none.lines], some: one.most });
                ok(stood(one, none), `${names}: with nothing in the account, the lines of the head, Buy / Sell, the kinds of order, the amount and the button do not all stand where they stand with 1,000 of the quote token in it`, { some: one, nothing: none });
                await bare.close();
                // A SECOND TOKEN ARRIVES: 0.15 of the base token is moved in
                await move(false, "0.15");
                const both = await stands();
                sound(both, "nothing owed, both tokens held");
                ok(JSON.stringify(funds(both)) === JSON.stringify(["0.15", "1,000"]) && stood(one, both), `${names}: a second token arrived in the margin account, and the lines of the head, Buy / Sell, the kinds of order, the amount and the button did not all stay where they stood`, { before: one, after: both });
                // A TOKEN LEAVES: all of the base token is moved out
                await move(true);
                const left = await stands();
                sound(left, "nothing owed, a token gone");
                ok(JSON.stringify(funds(left)) === JSON.stringify(["0", "1,000"]) && stood(both, left), `${names}: a token left the margin account, and the lines of the head, Buy / Sell, the kinds of order, the amount and the button did not all stay where they stood`, { before: both, after: left });
                // A LOAN IS OPENED: 0.03 of the base token at the market costs more than the 1,000 the account holds
                await order("0.03", true);
                const opened = await stands();
                sound(opened, "a loan opened");
                ok(opened.owes && opened.side === "Buy" && JSON.stringify(funds(opened)) === JSON.stringify(["0.03", "0"]) && stood(left, opened), `${names}: a loan was opened, and the lines of the head, Buy / Sell, the kinds of order, the amount and the button did not all stay where they stood`, { before: left, after: opened });
                // IT IS PAID BACK IN FULL: what was bought is sold (0.0299: the sale and its fee, which is taken in the token
                // sold, are within the 0.03 the account holds; a sale of more would be a sale on loan)
                await side(true);
                const owing = await stands();
                await order("0.0299", false);
                const paid = await stands();
                sound(paid, "the loan paid back in full");
                ok(owing.owes && !paid.owes && stood(owing, paid), `${names}: the loan was paid back in full, and the lines of the head, Buy / Sell, the kinds of order, the amount and the button did not all stay where they stood`, { before: owing, after: paid });
                // A LOAN AGAIN, PAID BACK BY THE SALE OF PART OF THE COLLATERAL: 0.02 of the 0.03 bought pays it, and both tokens are left
                await side(false);
                await order("0.03", true);
                await side(true);
                const again = await stands();
                sound(again, "a loan, before the sale of part of the collateral");
                await order("0.02", false);
                const part2 = await stands();
                sound(part2, "the loan paid back by the sale of part of the collateral");
                ok(again.owes && !part2.owes && funds(part2)[0] !== "0" && funds(part2)[1] !== "0" && stood(again, part2), `${names}: the loan was paid back by the sale of part of the collateral (both tokens are left), and the lines of the head, Buy / Sell, the kinds of order, the amount and the button did not all stay where they stood`, { before: again, after: part2 });
                // A NAME THAT IS CUT IS WHOLE AT A PRESS ON ITS TOKEN (names longer than their place: each is cut wherever it stands)
                if (query) {
                    // (nothing is owed here: the head's tokens are the balance's two, the quote token the second)
                    const pressed = part2.tokens[1];
                    ok(part2.tokens.length === 2 && pressed.cut, "the walk's premise, names longer than their place: the quote token's name in the balance is cut", part2.tokens);
                    await touch(`#mcoll .tok[data-tok="${QUOTE}"]`);
                    const tip = await page.waitForSelector("#mcoll .tok .whole", { timeout: 3000 }).then(() => page.evaluate(() => { const whole = document.querySelector("#mcoll .tok .whole"), b = whole.getBoundingClientRect(); return { says: whole.textContent, within: b.left >= 0 && b.right <= innerWidth && b.top >= 0 && b.bottom <= innerHeight }; }), () => null); // prettier-ignore
                    ok(tip !== null && tip.says.includes(pressed.says) && tip.within, "names longer than their place: a press on a token whose name is cut does not show the whole of the name, within the window", { tip, name: pressed.says });
                    await page.keyboard.press("Escape");
                }
                await page.close();
            }
        }

        // ---- "moves": THE FORM WHILE THE MARKET MOVES AND WHILE THE PLUGIN HAS NOT ANSWERED. A market order's worst
        // price follows the best asking price: at every move of that price the page asks anew how the worst price
        // reads and what the order would do. Here each such answer comes 400 ms late (`?slow`), so the time between
        // asking and the answer is long by construction, and the market is moved by the walk at an instant of its
        // choosing (somebody else's trades, one after another, until the best asking price is another).
        // READ AT EVERY FRAME THE BROWSER DRAWS (frames.mjs), from the page's first frame to its last:
        //  - the button is on only over a list that says what the order does: in no frame is it on with a line of the
        //    list missing or a figure of it gone;
        //  - while an order stands typed and the market moves, the list is as it stood until the new figures are there,
        //    and the button is not put off and on;
        //  - the button stands at one place in every frame, whatever the list says: nothing typed, the order being
        //    checked, its figures, the form cleared after an order;
        //  - a press at the button's place, made while the price is asked for, while the order is asked for, and at
        //    rest: each sends ONE order, of the amount typed and with THE WORST PRICE THE FOLD SHOWED AT THE PRESS, and
        //    the page says "Bought";
        //  - an amount typed over another: the figures stand, the button is off and says the page is checking the
        //    order, a press then sends nothing, and the button comes on with the new figures.
        if (part("moves") && !keptOnly) {
            const SLOW = 400, PLACES = ["r-borrow", "r-owed", "r-after", "r-liq", "r-avg", "r-est", "r-fee"]; // prettier-ignore
            for (const [flags, query] of [["a network's flags", "flags=network&form=margin&"], ["the mock-up's flags", ""]]) {
                const page = await fresh(`${query}margin=none&type=market&side=buy&slow=${SLOW}`);
                await page.waitForSelector("#mcoll .tok");
                await page.evaluate(reader);
                const all = [];
                /** The frames read since the last asking (kept for the part's own account of every frame), and the presses. */
                const read = async () => {
                    const now = await taken(page);
                    all.push(...now.frames);
                    return now;
                };
                // (what the page sends: each `take`, as it was called)
                await page.evaluate(() => {
                    const mock = window.exMock, take = mock.take; // prettier-ignore
                    window.__sent = [];
                    mock.take = (market, side, amount, worst, atLeast, mode) => (window.__sent.push({ side, amount: String(amount), worst: `${worst.quote}/${worst.base}`, mode }), take(market, side, amount, worst, atLeast, mode));
                });
                const sent = () => page.evaluate(() => window.__sent.splice(0));
                /** How the plugin reads a price as the fold shows it: the price a press with that worst price sends. */
                const reads = (text) => page.evaluate(([text]) => new Promise((done) => window.exMock.parse_price(Number(/^market (\d+) /.exec(document.querySelector("#detailtext").textContent)[1]), "BUY", text.replaceAll(",", ""))((v) => done(v ? `${v.limit.quote}/${v.limit.base}` : null))), [text]);
                /** Somebody else trades until the best asking price of the market shown is another. */
                const move = () =>
                    page.evaluate(() => {
                        const id = Number(/^market (\d+) /.exec(document.querySelector("#detailtext").textContent)[1]);
                        const ask = () => { let best = null; window.exMock.book(id)((levels) => { best = JSON.stringify(levels.find((l) => l.side === "SELL")?.price ?? null); })(); return best; }; // prettier-ignore
                        const was = ask();
                        let trades = 0;
                        while (ask() === was && trades < 5000) { window.exMock.tick_once(); trades += 1; } // prettier-ignore
                        return { moved: ask() !== was, trades };
                    });
                // (when each press falls, and the amount it buys: the first uses up what the account holds and borrows, each later one is all on the loan)
                const waits = [["while the worst price is asked for", (l) => l.given.price > l.said.price, "0.03"], ["while the order is asked for", (l) => l.given.price === l.said.price && l.given.quote > l.said.quote, "0.002"], ["at rest", null, "0.002"]];
                const on = () => page.waitForFunction(() => { const go = document.querySelector("#go"); return !go.disabled && /^Buy /.test(go.textContent) && ["price", "quote", "most"].every((k) => window.exMock.late.given[k] === window.exMock.late.said[k]); }, null, { polling: "raf" }); // prettier-ignore
                const typeAmount = async (text) => {
                    await tap(page, "#amount");
                    await page.keyboard.type(text, { delay: 10 });
                };
                await tap(page, "#adv");
                await page.waitForSelector("#worst");
                await tap(page, "#amount");
                // (the frames are counted from here: the fold is open and the amount has the keys; nothing the walk does from here on scrolls the page)
                await taken(page);
                await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
                // -- the first amount into the empty form
                const empty = (await read()).frames.at(-1);
                ok(empty.off && empty.says === "Enter an amount" && empty.lines.map(([id]) => id).join() === PLACES.join() && empty.lines.every(([, text]) => /—$/.test(text)), `${flags}: nothing typed: the list has not its places, each with a dash, or the button does not ask for an amount`, { says: empty.says, lines: said(empty) });
                await typeAmount("0.03");
                await on();
                const first = await read();
                const checking = first.frames.filter((f) => f.says === "Checking the order");
                // (the premise: with the answers late the page is seen asking, for many frames)
                ok(checking.reduce((n, f) => n + f.n, 0) >= 5 && checking.every((f) => f.off) && checking.some((f) => f.late > 0), `${flags}: the walk's premise: the answers come late, and the button is off and says the page is checking the order meanwhile`, checking.map((f) => [f.n, f.off, f.late]));
                const rest = first.frames.at(-1), figured = rest.lines.filter(([, text]) => !/—$/.test(text)).map(([id]) => id); // prettier-ignore
                ok(["r-borrow", "r-owed", "r-avg", "r-est", "r-fee"].every((id) => figured.includes(id)), `${flags}: the walk's premise: the order typed is one on a loan, and the list says its figures`, said(rest));
                const place = await seen(page, "#go"), box = await page.locator("#go").boundingBox(); // prettier-ignore
                ok(place.there && place.under <= 0 && place.top >= 0 && place.onTop, `${flags}: the button is not in view with the order typed`, place);
                const at = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
                // -- a press at each instant of a move
                for (const [when, waited, amount] of waits) {
                    // (what the page said of the order before has gone first: its words are not this one's)
                    await page.waitForFunction(() => !document.querySelector("#toast"));
                    if ((await page.inputValue("#amount")) === "") {
                        await typeAmount(amount);
                        await on();
                    }
                    const before = (await read()).frames.at(-1) ?? rest;
                    const moved = await move();
                    ok(moved.moved, `${flags}, ${when}: the walk's premise: the best asking price moved`, moved);
                    // (at rest: once every answer of the move has come: the fold shows the worst price of the new best asking price)
                    if (when === "at rest") await page.waitForFunction(([worst]) => document.querySelector("#worst").value !== worst && ["price", "quote", "most"].every((k) => window.exMock.late.given[k] === window.exMock.late.said[k]), [before.worst], { polling: "raf" });
                    else await page.waitForFunction(`(${waited})(window.exMock.late)`, null, { polling: "raf" });
                    await page.mouse.click(at.x, at.y);
                    await page.waitForFunction(() => /^Bought /.test(document.querySelector("#toast")?.textContent ?? ""), null, { timeout: 5000 }).catch(() => null);
                    const now = await read(), press = now.presses[0], orders = await sent(); // prettier-ignore
                    ok(now.presses.length === 1 && press.onButton && !press.off, `${flags}, ${when}: the press at the button's place did not reach the button, on`, now.presses.map((p) => ({ reached: p.reached, off: p.off, says: p.says, top: p.top, lines: said(p) })));
                    if (!press) continue;
                    // (the premise: the press fell in the time it was meant for)
                    const late = await page.evaluate(() => window.exMock.late);
                    ok(when === "at rest" ? press.late === 0 : press.late > 0, `${flags}, ${when}: the walk's premise: the press fell ${when}`, { waiting: press.late, late });
                    // (while the order stands typed the list is as it stood; until the press the button is on)
                    const until = now.frames.filter((f) => f.t <= press.t), gone = notAsItStood(now.frames.filter((f) => f.amount === amount), PLACES, figured), offs = until.filter((f) => f.off); // prettier-ignore
                    ok(gone.length === 0, `${flags}, ${when}: from the market's move until the order was sent the list was not as it stood, in ${gone.reduce((n, f) => n + f.n, 0)} frames`, gone.slice(0, 2).map(said));
                    ok(offs.length === 0, `${flags}, ${when}: between the market's move and the press the button went off, in ${offs.reduce((n, f) => n + f.n, 0)} frames`, offs.slice(0, 2).map((f) => f.says));
                    // (while the answers are on their way the fold shows the worst price of the figures in the list: the one before the move)
                    if (when !== "at rest") ok(press.worst === before.worst && press.ask !== before.ask, `${flags}, ${when}: at the press the book shows the new best asking price, and the fold the worst price of the list's figures`, { before: [before.ask, before.worst], press: [press.ask, press.worst] });
                    else ok(press.worst !== before.worst, `${flags}, ${when}: after the answers the worst price in the fold is the one of the new best asking price`, { before: before.worst, press: press.worst });
                    const shown = await reads(press.worst);
                    ok(orders.length === 1 && orders[0].side === "BUY" && orders[0].mode === "MARGIN" && orders[0].worst === shown, `${flags}, ${when}: the press did not send one order with the worst price the fold showed (${press.worst}: ${shown})`, orders);
                    const toast = now.frames.filter((f) => f.t > press.t).map((f) => f.toast).filter(Boolean).at(-1) ?? null;
                    ok((toast ?? "").startsWith(`Bought ${amount} `), `${flags}, ${when}: the page did not say Bought ${amount}`, { toast, msg: await page.textContent("#msg") });
                    await page.waitForFunction(() => document.querySelector("#amount").value === "");
                }
                // -- an amount typed over another, and a press while the page is checking
                await page.waitForFunction(() => !document.querySelector("#toast"));
                await typeAmount("0.002");
                await on();
                const was = (await read()).frames.at(-1);
                await page.keyboard.type("1");
                await page.waitForFunction(() => document.querySelector("#go").textContent === "Checking the order", null, { polling: "raf" });
                // (a button that is off takes no press, and an engine may say nothing of one: when the press was is read
                // from the page's own clock, a frame after the button's words were drawn and again after the press, and
                // held against the frames: those from the last one drawn before the press to the last one drawn before its end)
                const clock = () => page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => drawn(performance.timeOrigin + performance.now()))));
                const from = await clock();
                await page.mouse.click(at.x, at.y);
                const to = await clock();
                await on();
                const over = await read(), nothing = await sent(); // prettier-ignore
                const during = over.frames.slice(Math.max(0, over.frames.findLastIndex((f) => f.t <= from)), Math.max(0, over.frames.findLastIndex((f) => f.t <= to)) + 1);
                const asked = over.frames.filter((f) => f.amount === "0.0021" && f.says === "Checking the order"), lost = notAsItStood(over.frames, PLACES, figured); // prettier-ignore
                ok(asked.reduce((n, f) => n + f.n, 0) >= 5 && asked.every((f) => f.off), `${flags}: an amount typed over another: the button is not off, saying the page is checking the order, until the answer has come`, over.frames.map((f) => [f.amount, f.says, f.off, f.n]));
                ok(lost.length === 0 && asked.every((f) => JSON.stringify(f.lines) === JSON.stringify(was.lines)), `${flags}: an amount typed over another: the list did not keep its figures until the new ones came`, { was: said(was), then: [...new Set(over.frames.map(said))].slice(0, 3) });
                ok(during.length > 0 && during.every((f) => f.amount === "0.0021" && f.says === "Checking the order"), `${flags}: the walk's premise: the press fell while the page was checking the order`, { from, to, frames: over.frames.map((f) => [f.t, f.to, f.amount, f.says]) });
                ok(during.every((f) => f.off) && nothing.length === 0 && over.frames.every((f) => !f.toast && !f.msg), `${flags}: a press while the page is checking the order: something was sent or said, or the button was not off with that as its words`, { during: during.map((f) => [f.off, f.says]), sent: nothing, said: over.frames.map((f) => [f.toast, f.msg]).filter(([a, b]) => a || b) });
                const then = over.frames.at(-1);
                ok(!then.off && then.amount === "0.0021" && JSON.stringify(then.lines) !== JSON.stringify(was.lines), `${flags}: an amount typed over another: the button is not on again with the figures of the amount typed`, { says: then.says, lines: said(then) });
                // -- over every frame of the page's life here
                await read();
                const onWithout = all.filter((f) => !f.off && /^Buy /.test(f.says ?? "") && notAsItStood([f], PLACES, figured).length > 0), places = all.filter((f) => f.lines.map(([id]) => id).join() !== PLACES.join()), tops = stood(all); // prettier-ignore
                ok(onWithout.length === 0, `${flags}: the button was on over a list that does not say what the order does, in ${onWithout.reduce((n, f) => n + f.n, 0)} frames`, onWithout.slice(0, 2).map(said));
                ok(places.length === 0, `${flags}: the list had not its places in ${places.reduce((n, f) => n + f.n, 0)} frames`, places.slice(0, 2).map(said));
                ok(tops.length === 1, `${flags}: the button did not stand at one place in every frame (${all.reduce((n, f) => n + f.n, 0)} frames read)`, tops);
                await page.close();
            }
            // -- A LINE THAT IS SELDOM THERE IS A LINE MORE INSIDE THE SAME ROOM (here: the surcharge within the fee, of a
            // trade back after a forced cover): with it the list is as high as without it and scrolls inside that
            // height, and the button stands where it stood with nothing typed.
            {
                const page = await fresh("margin=covered&type=market&side=buy");
                await page.waitForSelector("#mcoll .tok");
                await tap(page, "#amount");
                const list = () => page.evaluate(() => { const lines = document.querySelector("#mlines"); return { go: Math.round(document.querySelector("#go").getBoundingClientRect().top * 10) / 10, high: Math.round(lines.getBoundingClientRect().height * 10) / 10, held: lines.hasAttribute("data-held"), holds: lines.scrollHeight, shows: lines.clientHeight, more: [...lines.querySelectorAll(":scope > [data-extra]")].map((line) => line.id), scrolled: Math.round(scrollY) }; }); // prettier-ignore
                const without = await list();
                await page.keyboard.type("0.01", { delay: 10 });
                await page.waitForSelector("#r-surcharge");
                const withIt = await list();
                ok(without.more.length === 0 && withIt.more.join() === "r-surcharge", "the walk's premise: a trade back after a forced cover says its surcharge, a line more than the list's places", { without, withIt });
                ok(withIt.go === without.go && withIt.high === without.high && withIt.scrolled === without.scrolled, "a line that is seldom there made the list higher, or moved the button", { without, withIt });
                ok(withIt.held && withIt.holds > withIt.shows, "with a line more than its places the list does not scroll inside its own height", withIt);
                await page.close();
            }
            // -- THE MARKET TURNS AN ORDER AT THE EDGE OF WHAT THE ACCOUNT CARRIES INTO ONE THE EXCHANGE WOULD REFUSE, AND
            // BACK. The most that passes at this price is in the amount (`toTheEdge`). Somebody else buys until the best asking price
            // is higher: the order no longer passes, the button is off and says why, and the refusal offers its own
            // most, a "Max" press. Somebody else sells until the order passes again. The answers come 150 ms late.
            // READ AT EVERY FRAME, from the order that would go to the order that would go again: THE BUTTON IS ONE BOX
            // (where it stands and how large it is); the box that holds it and the room under it is one box; THE
            // OFFER'S PRESS, in every frame that has it, STANDS AT ONE PLACE, UNDER THE BUTTON, no part of it where the
            // button is. Then the offer's press is pressed, at its place: the amount is the most it said, and that order
            // would go; the button has not moved.
            /**
             * Somebody else trades in the market shown, and the page's answers of it are in: what the form says then.
             * A purchase takes from the asking side: purchases until its best price is another (the price up a tick). A
             * sale moves the pool's price alone, down: one sale.
             */
            const others = async (page, side) => {
                const asked = await page.evaluate(() => Object.values(window.exMock.late.given).reduce((n, v) => n + v, 0));
                const moved = await page.evaluate(([side]) => {
                    const id = Number(/^market (\d+) /.exec(document.querySelector("#detailtext").textContent)[1]);
                    const ask = () => { let best = null; window.exMock.book(id)((levels) => { best = JSON.stringify(levels.find((l) => l.side === "SELL")?.price ?? null); })(); return best; }; // prettier-ignore
                    const was = ask();
                    let trades = 0;
                    do { window.exMock.tick_once(id, side); trades += 1; } while (side === "BUY" && ask() === was && trades < 60); // prettier-ignore
                    return { moved: side === "SELL" || ask() !== was, trades };
                }, [side]);
                await page.waitForFunction(([asked]) => Object.values(window.exMock.late.given).reduce((n, v) => n + v, 0) > asked && ["price", "quote", "most"].every((k) => window.exMock.late.given[k] === window.exMock.late.said[k]), [asked], { polling: "raf" });
                // (a frame more: what the last answer drew is read)
                await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
                return { ...moved, ...(await page.evaluate(() => ({ off: document.querySelector("#go").disabled, says: document.querySelector("#go").textContent, most: document.querySelector("#o-most")?.textContent.replace(/\s+/g, " ").trim() ?? null }))) };
            };
            /** The form at rest with an order that would go: the button on, every answer in. */
            const goes = (page) => page.waitForFunction(() => { const go = document.querySelector("#go"); return !go.disabled && /^Buy /.test(go.textContent) && ["price", "quote", "most"].every((k) => window.exMock.late.given[k] === window.exMock.late.said[k]); }, null, { polling: "raf" }); // prettier-ignore
            /** Somebody else sells until the order passes again (a sale at a time; at most twenty). */
            const back = async (page) => {
                for (let n = 0; n < 20; n++) {
                    const now = await others(page, "SELL");
                    if (!now.off) return { ...now, sales: n + 1 };
                }
                return null;
            };
            /** Somebody else buys until the order is refused and the refusal offers its most (the price up a tick at a time; at most twenty). */
            const up1 = async (page) => {
                let now = null;
                for (let n = 0; n < 20; n++) {
                    now = await others(page, "BUY");
                    if (!now.moved || (now.off && now.most !== null)) return { ...now, ticks: n + 1 };
                }
                return { ...now, ticks: 20 };
            };
            /**
             * THE ORDER AT THE EDGE, as a person comes to it: Max is pressed, where it is drawn. The most is asked at that
             * press, and its answer fills the amount (with the mock's answers late, `slow`: when it has come).
             */
            const toTheEdge = async (page) => {
                await tap(page, '#form .pct [data-pct="100"]');
                await goes(page);
            };
            // (with a network's flags, by the tokens' own names and by labels of the person's own, longer than names are
            // shown: the reason the button is off then takes two lines, and the button is as high as with one; and with the
            // mock-up's flags)
            for (const [names, query] of [["a network's flags, the tokens' names", "flags=network&form=margin&"], ["a network's flags, long labels of the person's own", "flags=network&form=margin&tokens=longest&"], ["the mock-up's flags", ""]]) {
                const page = await fresh(`${query}margin=none&type=market&side=buy&slow=150`);
                await page.waitForSelector("#mcoll .tok");
                await page.evaluate(reader);
                await toTheEdge(page);
                const most = await page.inputValue("#amount");
                // (the frames are counted from here: nothing the walk does from here on scrolls the page)
                await taken(page);
                await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
                const up = await up1(page);
                ok(Number(most) > 0 && up.moved && up.off && up.most !== null, `${names}: the walk's premise: the most that passes is in the amount, and after somebody's purchases the order is refused and the refusal offers its most`, { most, up });
                const down = await back(page);
                ok(down !== null && !down.off && /^Buy /.test(down.says) && down.most === null, `${names}: the walk's premise: after somebody's sales the same order would go again`, down);
                const turn = (await taken(page)).frames, refused = turn.filter((f) => f.most !== null), boxOf = (f) => [f.top, f.left, f.wide, f.high].join(" "); // prettier-ignore
                const buttons = [...new Set(turn.map(boxOf))], feet = [...new Set(turn.map((f) => f.foot.join(" ")))], presses = [...new Set(refused.map((f) => [f.most[0], f.most[1], f.most[3]].join(" ")))]; // prettier-ignore
                ok(turn.length > 0 && !turn[0].off && !turn.at(-1).off && refused.reduce((n, f) => n + f.n, 0) >= 5 && refused.every((f) => f.off && f.amount === most) && turn.every((f) => f.amount === most), `${names}: the walk's premise: the frames read go from the order that would go, through the refusal with its offer, to the order that would go, the amount the same throughout`, turn.map((f) => [f.n, f.off, f.says, f.amount, f.most]));
                ok(buttons.length === 1, `${names}: the market turned an order at the edge into a refused one and back: the button did not stand at one place, as large, in every frame (${turn.reduce((n, f) => n + f.n, 0)} read)`, buttons);
                ok(feet.length === 1, `${names}: the market turned an order at the edge into a refused one and back: the box of the button and the room under it was not one box in every frame`, feet);
                ok(presses.length === 1 && refused.every((f) => f.most[0] >= f.top + f.high - 0.05 && f.most[0] + f.most[3] <= f.foot[0] + f.foot[3] + 0.05), `${names}: what the refusal offers: its press did not stand at one place in every frame, wholly under the button and within the box kept with it`, { presses, button: buttons, box: feet });
                ok(turn.every((f) => f.says !== "Checking the order"), `${names}: the market moved and the button said the page was checking the order: the order as typed was the same`, turn.filter((f) => f.says === "Checking the order").map((f) => [f.n, f.amount]));
                // -- the offer's press, pressed at its place
                const again = await up1(page);
                ok(again.off && again.most !== null, `${names}: the walk's premise: refused again after somebody's purchases, with its offer`, again);
                if (!again.off || again.most === null) {
                    await page.close();
                    continue;
                }
                const offer = (await taken(page)).frames.at(-1), figure = /^Max ([\d.,]+) /.exec(again.most ?? "")?.[1]?.replaceAll(",", "") ?? null; // prettier-ignore
                /** A plain decimal cut to its first four digits that say something, zeros at its end dropped: what "Max" writes of an amount. */
                // (NOT HELD HERE: that the cut is at FOUR digits and not at three. The sample's most has a zero for its
                // fourth digit, so both read alike on this page: a fault planted for it passes this walk. It is held by
                // the unit test of the figure alone, src/lib/num.test.ts.)
                const cut4 = (text) => {
                    const [whole, part = ""] = text.split("."), lead = whole.replace(/^0+/, "").length, kept = part.slice(0, lead > 0 ? Math.max(0, 4 - lead) : part.match(/^0*/)[0].length + 4).replace(/0+$/, ""); // prettier-ignore
                    return (whole.replace(/^0+(?=\d)/, "") || "0") + (kept ? "." + kept : "");
                };
                const place = await seen(page, "#o-most");
                ok(place.there && place.under <= 0 && place.top >= 0 && place.onTop, `${names}: what the refusal offers: its press is not in view, or something lies over it`, place);
                await page.mouse.click(offer.most[1] + offer.most[2] / 2, offer.most[0] + offer.most[3] / 2);
                await goes(page);
                const pressed = await taken(page), reached = pressed.presses[0], filled = (await page.inputValue("#amount")).replaceAll(",", ""); // prettier-ignore
                ok(pressed.presses.length === 1 && /^button#o-most$| in #o-most$/.test(reached.reached) && figure !== null && cut4(filled) === figure, `${names}: the press of what the refusal offers ("${again.most}") did not reach it, or the amount it filled in does not read as the most it said (the offer says the most CUT to its first four digits, never rounded up: typed as it reads it is not more than the most; the amount filled in is the whole of it)`, { reached: pressed.presses.map((p) => p.reached), amount: filled, figure });
                ok(pressed.frames.every((f) => boxOf(f) === buttons[0] && f.foot.join(" ") === feet[0]) && !pressed.frames.at(-1).off && pressed.frames.at(-1).most === null, `${names}: after the press of what the refusal offers the order would not go, or the button moved while the page checked it`, [...new Set(pressed.frames.map((f) => `${boxOf(f)} | ${f.says}`))]);
                await page.close();
            }
            // -- THE PAGE'S WORDS OF THE LAST PRESS, AND AN OFFER, HAVE THE ONE ROOM UNDER THE BUTTON: a press the wallet
            // declined is said there ("Declined"); the market then turns the order into a refused one: the offer is
            // shown in that room and the words are not, though they keep their room (nothing moves); when the order would
            // go again the words are there as they were.
            {
                const page = await fresh("flags=network&form=margin&margin=none&type=market&side=buy&fail=declined&slow=50");
                await page.waitForSelector("#mcoll .tok");
                await toTheEdge(page);
                await tap(page, "#go");
                await page.waitForFunction(() => document.querySelector("#msg").textContent.trim() !== "");
                await goes(page);
                const room = () => page.evaluate(() => { const box = (sel) => [document.querySelector(sel).getBoundingClientRect()].map((b) => [b.top, b.left, b.width, b.height].map((v) => Math.round(v * 10) / 10).join(" "))[0], msg = document.querySelector("#msg"); return { says: msg.textContent.replace(/\s+/g, " ").trim(), shown: getComputedStyle(msg).visibility, most: document.querySelector("#o-most") !== null, button: box("#go"), box: box("#gobox"), room: box("#under"), scrolled: Math.round(scrollY) }; }); // prettier-ignore
                const said = await room();
                ok(said.says !== "" && said.shown === "visible" && !said.most, "the walk's premise: a press the wallet declined is said under the button, and nothing is offered", said);
                const up = await up1(page), over = await room(); // prettier-ignore
                ok(up.off && over.most, "the walk's premise: after somebody's purchases the order is refused, with its offer", { up, over });
                ok(over.shown === "hidden" && over.says === said.says, "an offer and the page's words of the last press: the words are shown with the offer, or they are gone from the page", over);
                ok(over.button === said.button && over.box === said.box && over.room === said.room, "an offer came where the page's words of the last press stood: the button, its box or the room under it moved", { said, over });
                const down = await back(page), then = await room(); // prettier-ignore
                ok(down !== null && !down.off && !then.most, "the walk's premise: after somebody's sales the order would go again", { down, then });
                ok(then.shown === "visible" && then.says === said.says && then.button === said.button && then.box === said.box && then.room === said.room, "the offer went: the page's words of the last press are not there as they were, or something moved", { said, then });
                await page.close();
            }
        }

        // ---- "spot": THE SPOT FORM WHILE THE MARKET MOVES AND WHILE THE PLUGIN HAS NOT ANSWERED: what part "moves" holds
        // of the margin form, held of the spot form, which is built the same way. A market order's worst price follows
        // the best asking price; each answer comes 400 ms late (`?slow`), and the walk moves the market at an instant
        // of its choosing. READ AT EVERY FRAME THE BROWSER DRAWS (frames.mjs), from the form at rest to the last frame:
        //  - the lines under the fields have their places, those of the kind of order: of a market order what is
        //    available, the average price, how far one order reaches (the sample book has such an end), what is paid,
        //    the fee. A place with nothing to say says a dash;
        //  - the button is on only over a list that says what the order does;
        //  - while an order stands typed and the market moves, the list is as it stood until the new figures are there,
        //    and the button is not put off and on;
        //  - the button stands at one place in every frame;
        //  - a press at the button's place, made while the price is asked for, while the order is asked for, and at
        //    rest: each sends ONE order, of the amount typed and with THE WORST PRICE THE FOLD SHOWED AT THE PRESS, and
        //    the page says "Bought";
        //  - an amount typed over another: the figures stand, the button is off and says the page is checking the
        //    order, a press then sends nothing, and the button comes on with the new figures.
        // Then, with the answers at once: a line that is seldom there (what an order hands back that the book cannot
        // fill) is a line more inside the list's own room; where how far one order reaches is not said its room stays,
        // empty, at the foot of the list, and such a line stands in it; a limit order has its four places whether it
        // waits or trades at once, and the button one place; and with names longer than their place every line is one
        // line of text: the token's name gives way, and the line's own name and the figure stand whole.
        if (part("spot") && !keptOnly) {
            const SLOW = 400, PLACES = ["r-avail", "r-avg", "r-reach", "r-est", "r-fee"], ORDER = ["r-avg", "r-est", "r-fee"]; // prettier-ignore
            /** The list and the button as they stand now: the lines' places (a line's id; of a line with none, its figure's, as frames.mjs reads it), each line's height, the list's box (how high; how much of it is under its last line; how far a line is from the next), and the button's top edge. */
            const list = (page) =>
                page.evaluate(() => {
                    const lines = document.querySelector("#form > .sum"), tenth = (v) => Math.round(v * 10) / 10, rows = [...lines.querySelectorAll(":scope > div:not(.note):not(.blank)")]; // prettier-ignore
                    const placeOf = (line) => line.id || (line.querySelector(":scope > b[id]") ? `r-${line.querySelector(":scope > b[id]").id}` : "");
                    const boxes = rows.map((line) => line.getBoundingClientRect());
                    return {
                        under: tenth(lines.getBoundingClientRect().bottom - boxes.at(-1).bottom), pitch: boxes.length > 1 ? tenth(boxes.at(-1).top - boxes.at(-2).top) : null,
                        go: tenth(document.querySelector("#go").getBoundingClientRect().top), high: tenth(lines.getBoundingClientRect().height), held: lines.hasAttribute("data-held"), holds: lines.scrollHeight, shows: lines.clientHeight,
                        places: rows.map(placeOf), more: rows.filter((line) => line.hasAttribute("data-extra")).map(placeOf), highs: rows.map((line) => tenth(line.getBoundingClientRect().height)),
                        says: Object.fromEntries(rows.map((line) => [placeOf(line), line.textContent.replace(/\s+/g, " ").trim()])), scrolled: Math.round(window.scrollY), button: document.querySelector("#go").textContent, off: document.querySelector("#go").disabled,
                    }; // prettier-ignore
                });
            /** A wait that a page with a fault may never see the end of: it ends then (10 s), and the checks after it say what is wrong. */
            const soon = (page, test, given = null) => page.waitForFunction(test, given, { polling: "raf", timeout: 10000 }).catch(() => null);
            for (const [flags, query] of [["a network's flags", "flags=network&form=spot&"], ["the mock-up's flags", "form=spot&"]]) {
                const page = await fresh(`${query}slow=${SLOW}`);
                await page.waitForSelector("#form #avail", { state: "attached" });
                ok((await page.getAttribute("#form", "data-mode")) !== "margin", `${flags}: the walk's premise: the form shown is the spot form`);
                await tap(page, "#form .types button:nth-child(2)");
                await page.evaluate(reader);
                const all = [];
                /** The frames read since the last asking (kept for the part's own account of every frame), and the presses. */
                const read = async () => {
                    const now = await taken(page);
                    all.push(...now.frames);
                    return now;
                };
                // (what the page sends: each `take`, as it was called; a spot order names no account to trade for)
                await page.evaluate(() => {
                    const mock = window.exMock, take = mock.take; // prettier-ignore
                    window.__sent = [];
                    mock.take = (market, side, amount, worst, atLeast, mode) => (window.__sent.push({ side, amount: String(amount), worst: `${worst.quote}/${worst.base}`, mode: mode ?? null }), take(market, side, amount, worst, atLeast, mode));
                });
                const sent = () => page.evaluate(() => window.__sent.splice(0));
                /** How the plugin reads a price as the fold shows it: the price a press with that worst price sends. */
                const reads = (text) => page.evaluate(([text]) => new Promise((done) => window.exMock.parse_price(Number(/^market (\d+) /.exec(document.querySelector("#detailtext").textContent)[1]), "BUY", text.replaceAll(",", ""))((v) => done(v ? `${v.limit.quote}/${v.limit.base}` : null))), [text]);
                /** Somebody else trades until the best asking price of the market shown is another. */
                const move = () =>
                    page.evaluate(() => {
                        const id = Number(/^market (\d+) /.exec(document.querySelector("#detailtext").textContent)[1]);
                        const ask = () => { let best = null; window.exMock.book(id)((levels) => { best = JSON.stringify(levels.find((l) => l.side === "SELL")?.price ?? null); })(); return best; }; // prettier-ignore
                        const was = ask();
                        let trades = 0;
                        while (ask() === was && trades < 5000) { window.exMock.tick_once(); trades += 1; } // prettier-ignore
                        return { moved: ask() !== was, trades };
                    });
                const answered = () => ["price", "quote", "most"].every((k) => window.exMock.late.given[k] === window.exMock.late.said[k]);
                const waits = [["while the worst price is asked for", (l) => l.given.price > l.said.price, "0.03"], ["while the order is asked for", (l) => l.given.price === l.said.price && l.given.quote > l.said.quote, "0.002"], ["at rest", null, "0.002"]];
                const on = () => soon(page, () => { const go = document.querySelector("#go"); return !go.disabled && /^Buy /.test(go.textContent) && ["price", "quote", "most"].every((k) => window.exMock.late.given[k] === window.exMock.late.said[k]); }); // prettier-ignore
                const typeAmount = async (text) => {
                    await tap(page, "#amount");
                    await page.keyboard.type(text, { delay: 10 });
                };
                await tap(page, "#adv");
                await page.waitForSelector("#worst");
                // (at rest: every answer of the form with nothing typed is in, the book's own line among them)
                await page.waitForFunction(`!!document.querySelector("#r-reach") && (${answered})()`, null, { polling: "raf" });
                await tap(page, "#amount");
                // (the frames are counted from here: the fold is open and the amount has the keys; nothing the walk does from here on scrolls the page)
                await taken(page);
                await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
                // -- the first amount into the empty form
                const empty = (await read()).frames.at(-1);
                ok(empty.off && empty.says === "Enter an amount" && empty.lines.map(([id]) => id).join() === PLACES.join() && empty.lines.every(([id, text]) => ORDER.includes(id) === /—$/.test(text)), `${flags}: nothing typed: the list has not its places, those of the order each with a dash, or the button does not ask for an amount`, { says: empty.says, lines: said(empty) });
                await typeAmount("0.03");
                await on();
                const first = await read();
                const checking = first.frames.filter((f) => f.says === "Checking the order");
                // (the premise: with the answers late the page is seen asking, for many frames)
                ok(checking.reduce((n, f) => n + f.n, 0) >= 5 && checking.every((f) => f.off) && checking.some((f) => f.late > 0), `${flags}: the walk's premise: the answers come late, and the button is off and says the page is checking the order meanwhile`, checking.map((f) => [f.n, f.off, f.late]));
                ok(checking.every((f) => f.lines.map(([id]) => id).join() === PLACES.join() && JSON.stringify(f.lines.filter(([id]) => !ORDER.includes(id))) === JSON.stringify(empty.lines.filter(([id]) => !ORDER.includes(id)))), `${flags}: the first amount typed: while the page checked it the list had not its places, or the lines that are not of the order did not say what they said`, [...new Set(checking.map(said))].slice(0, 3));
                const rest = first.frames.at(-1), figured = rest.lines.filter(([, text]) => !/—$/.test(text)).map(([id]) => id); // prettier-ignore
                ok(PLACES.every((id) => figured.includes(id)), `${flags}: the walk's premise: the order typed would go, and the list says its figures`, said(rest));
                const place = await seen(page, "#go"), box = await page.locator("#go").boundingBox(); // prettier-ignore
                ok(place.there && place.under <= 0 && place.top >= 0 && place.onTop, `${flags}: the button is not in view with the order typed`, place);
                const at = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
                // -- a press at each instant of a move
                for (const [when, waited, amount] of waits) {
                    // (what the page said of the order before has gone first: its words are not this one's)
                    await soon(page, () => !document.querySelector("#toast"));
                    if ((await page.inputValue("#amount")) === "") {
                        await typeAmount(amount);
                        await on();
                    }
                    const before = (await read()).frames.at(-1) ?? rest;
                    const moved = await move();
                    ok(moved.moved, `${flags}, ${when}: the walk's premise: the best asking price moved`, moved);
                    // (at rest: once every answer of the move has come: the fold shows the worst price of the new best asking price)
                    if (when === "at rest") await soon(page, ([worst]) => document.querySelector("#worst").value !== worst && ["price", "quote", "most"].every((k) => window.exMock.late.given[k] === window.exMock.late.said[k]), [before.worst]);
                    else await soon(page, `(${waited})(window.exMock.late)`);
                    await page.mouse.click(at.x, at.y);
                    await page.waitForFunction(() => /^Bought /.test(document.querySelector("#toast")?.textContent ?? ""), null, { timeout: 5000 }).catch(() => null);
                    const now = await read(), press = now.presses[0], orders = await sent(); // prettier-ignore
                    ok(now.presses.length === 1 && press.onButton && !press.off, `${flags}, ${when}: the press at the button's place did not reach the button, on`, now.presses.map((p) => ({ reached: p.reached, off: p.off, says: p.says, top: p.top, lines: said(p) })));
                    if (!press) continue;
                    // (the premise: the press fell in the time it was meant for)
                    const late = await page.evaluate(() => window.exMock.late);
                    ok(when === "at rest" ? press.late === 0 : press.late > 0, `${flags}, ${when}: the walk's premise: the press fell ${when}`, { waiting: press.late, late });
                    // (while the order stands typed the list is as it stood; until the press the button is on)
                    const until = now.frames.filter((f) => f.t <= press.t), gone = notAsItStood(now.frames.filter((f) => f.amount === amount), PLACES, figured), offs = until.filter((f) => f.off); // prettier-ignore
                    ok(gone.length === 0, `${flags}, ${when}: from the market's move until the order was sent the list was not as it stood, in ${gone.reduce((n, f) => n + f.n, 0)} frames`, gone.slice(0, 2).map(said));
                    ok(offs.length === 0, `${flags}, ${when}: between the market's move and the press the button went off, in ${offs.reduce((n, f) => n + f.n, 0)} frames`, offs.slice(0, 2).map((f) => f.says));
                    // (while the answers are on their way the fold shows the worst price of the figures in the list: the one before the move)
                    if (when !== "at rest") ok(press.worst === before.worst && press.ask !== before.ask, `${flags}, ${when}: at the press the book shows the new best asking price, and the fold the worst price of the list's figures`, { before: [before.ask, before.worst], press: [press.ask, press.worst] });
                    else ok(press.worst !== before.worst, `${flags}, ${when}: after the answers the worst price in the fold is the one of the new best asking price`, { before: before.worst, press: press.worst });
                    const shown = await reads(press.worst);
                    ok(orders.length === 1 && orders[0].side === "BUY" && orders[0].mode === null && orders[0].worst === shown, `${flags}, ${when}: the press did not send one spot order with the worst price the fold showed (${press.worst}: ${shown})`, orders);
                    const toast = now.frames.filter((f) => f.t > press.t).map((f) => f.toast).filter(Boolean).at(-1) ?? null;
                    ok((toast ?? "").startsWith(`Bought ${amount} `), `${flags}, ${when}: the page did not say Bought ${amount}`, { toast, msg: await page.textContent("#msg") });
                    await soon(page, () => document.querySelector("#amount").value === "");
                }
                // -- an amount typed over another, and a press while the page is checking
                await soon(page, () => !document.querySelector("#toast"));
                await typeAmount("0.002");
                await on();
                const was = (await read()).frames.at(-1);
                await page.keyboard.type("1");
                await soon(page, () => document.querySelector("#go").textContent === "Checking the order");
                // (a button that is off takes no press, and an engine may say nothing of one: when the press was is read
                // from the page's own clock, a frame after the button's words were drawn and again after the press, and
                // held against the frames: those from the last one drawn before the press to the last one drawn before its end)
                const clock = () => page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => drawn(performance.timeOrigin + performance.now()))));
                const from = await clock();
                await page.mouse.click(at.x, at.y);
                const to = await clock();
                await on();
                const over = await read(), nothing = await sent(); // prettier-ignore
                const during = over.frames.slice(Math.max(0, over.frames.findLastIndex((f) => f.t <= from)), Math.max(0, over.frames.findLastIndex((f) => f.t <= to)) + 1);
                const asked = over.frames.filter((f) => f.amount === "0.0021" && f.says === "Checking the order"), lost = notAsItStood(over.frames, PLACES, figured); // prettier-ignore
                ok(asked.reduce((n, f) => n + f.n, 0) >= 5 && asked.every((f) => f.off), `${flags}: an amount typed over another: the button is not off, saying the page is checking the order, until the answer has come`, over.frames.map((f) => [f.amount, f.says, f.off, f.n]));
                ok(lost.length === 0 && asked.every((f) => JSON.stringify(f.lines) === JSON.stringify(was.lines)), `${flags}: an amount typed over another: the list did not keep its figures until the new ones came`, { was: said(was), then: [...new Set(over.frames.map(said))].slice(0, 3) });
                ok(during.length > 0 && during.every((f) => f.amount === "0.0021" && f.says === "Checking the order"), `${flags}: the walk's premise: the press fell while the page was checking the order`, { from, to, frames: over.frames.map((f) => [f.t, f.to, f.amount, f.says]) });
                ok(during.every((f) => f.off) && nothing.length === 0 && over.frames.every((f) => !f.toast && !f.msg), `${flags}: a press while the page is checking the order: something was sent or said, or the button was not off with that as its words`, { during: during.map((f) => [f.off, f.says]), sent: nothing, said: over.frames.map((f) => [f.toast, f.msg]).filter(([a, b]) => a || b) });
                const then = over.frames.at(-1);
                ok(!then.off && then.amount === "0.0021" && JSON.stringify(then.lines) !== JSON.stringify(was.lines), `${flags}: an amount typed over another: the button is not on again with the figures of the amount typed`, { says: then.says, lines: said(then) });
                // -- over every frame of the page's life here
                await read();
                const onWithout = all.filter((f) => !f.off && /^Buy /.test(f.says ?? "") && notAsItStood([f], PLACES, figured).length > 0), places = all.filter((f) => f.lines.map(([id]) => id).join() !== PLACES.join()), tops = stood(all); // prettier-ignore
                ok(onWithout.length === 0, `${flags}: the button was on over a list that does not say what the order does, in ${onWithout.reduce((n, f) => n + f.n, 0)} frames`, onWithout.slice(0, 2).map(said));
                ok(places.length === 0, `${flags}: the list had not its places in ${places.reduce((n, f) => n + f.n, 0)} frames`, places.slice(0, 2).map(said));
                ok(tops.length === 1, `${flags}: the button did not stand at one place in every frame (${all.reduce((n, f) => n + f.n, 0)} frames read)`, tops);
                await page.close();
            }
            // -- A LINE THAT IS SELDOM THERE IS A LINE MORE INSIDE THE SAME ROOM (here: what an order hands back that
            // the book cannot fill, of an amount larger than the book): with it the list is as high as without it
            // and scrolls inside that height, and the button stands where it stood with nothing typed.
            let deep = null;
            {
                const page = await fresh("flags=network&form=spot");
                await page.waitForSelector("#form #avail", { state: "attached" });
                await tap(page, "#form .types button:nth-child(2)");
                await page.waitForSelector("#r-reach");
                await tap(page, "#amount");
                const without = (deep = await list(page));
                await page.keyboard.type("50", { delay: 10 });
                await page.waitForSelector("#r-returned");
                const withIt = await list(page);
                ok(without.more.length === 0 && withIt.more.join() === "r-returned", "spot: the walk's premise: an order larger than the book says what it hands back, a line more than the list's places", { without, withIt });
                ok(withIt.go === without.go && withIt.high === without.high && withIt.scrolled === without.scrolled, "spot: a line that is seldom there made the list higher, or moved the button", { without, withIt });
                ok(withIt.held && withIt.holds > withIt.shows, "spot: with a line more than its places the list does not scroll inside its own height", withIt);
                await page.close();
            }
            // -- WHERE HOW FAR ONE ORDER REACHES IS NOT SAID, ITS ROOM STAYS, EMPTY, AT THE FOOT OF THE LIST (a book with
            // fewer levels than one order takes: here a market the person has just made, whose book is empty): a market
            // order's list is as high as where the line is said, the room of one line under its last one. AND THE FIRST
            // LINE THAT IS SELDOM THERE STANDS IN THAT ROOM (an order of more than the new market's pool sells: what is
            // handed back): the list is as high, nothing of it scrolls, and the button stands where it stood.
            {
                const page = await fresh("flags=network&form=spot&markets=none", { there: "#firstmarket" });
                // (the market is made as the big walk makes it, ex-mock.mjs: these presses are the way here, not what is looked at; there is no form yet to hold them against)
                await page.locator("#firstmarket").click();
                await page.waitForFunction(() => document.querySelector("#ok")?.textContent === "Create");
                await page.fill("#m-b", "1000");
                await page.fill("#m-q", "250");
                await page.locator("#ok").click();
                await page.waitForSelector("#form #avail", { state: "attached" });
                await tap(page, "#form .types button:nth-child(2)");
                await page.waitForSelector("#r-avg");
                const empty = await list(page);
                ok(empty.places.join() === "r-avail,r-avg,r-est,r-fee" && deep.places.join() === PLACES.join(), "spot: the walk's premise: at a market just made a market order's list does not say how far one order reaches, and at the sample's first market it does", { made: empty.places, first: deep.places });
                ok(empty.high === deep.high && empty.pitch !== null && Math.abs(empty.under - deep.under - empty.pitch) <= 0.5 && !empty.held, "spot: where how far one order reaches is not said, the list is not as high as where it is, with the room of that one line empty under its last line", { made: [empty.high, empty.under, empty.pitch, empty.held], first: [deep.high, deep.under, deep.pitch] });
                await tap(page, "#amount");
                await page.keyboard.type("5", { delay: 10 });
                await page.waitForSelector("#r-returned");
                const back = await list(page);
                ok(back.places.join() === "r-avail,r-avg,r-est,r-fee,r-returned" && back.more.length === 0, "spot: the walk's premise: at the market just made an order of 5 is handed back in part, and that line is no line more than the list's rooms", { places: back.places, more: back.more });
                // (not held: the list does not scroll. What it "holds" is not asked: on a phone a token's room for a finger, which is not drawn, reaches under the list's last line.)
                ok(back.high === empty.high && back.go === empty.go && back.scrolled === empty.scrolled && !back.held && Math.abs(back.under - deep.under) <= 0.5, "spot: what an order hands back, where the room of how far one order reaches is empty: the list is not as high, or is held to scroll, or the button moved, or the line does not stand in that room", { empty: [empty.high, empty.go, empty.under], back: [back.high, back.go, back.under, back.held] });
                await page.close();
            }
            // -- A LIMIT ORDER HAS ITS FOUR PLACES: what is available; where it goes; what is paid; the fee, which says a
            // dash where nothing is charged (an order that only waits). WHERE IT GOES is a line of an order that trades
            // at once ("Fills to") and, of one that waits, ONLY WHILE A FIGURE THAT IS NO GRID PRICE IS TYPED ("Rests
            // at": the price the order goes at, which the field does not show yet). With a grid price in the field (the
            // one the form begins with, one typed in full, the one the field takes when it is left) that line would
            // say the field's own figure a second time: it is not drawn, and its room is kept, empty, at the list's foot.
            // THE FIELD LEFT TAKES THE GRID'S PRICE (here by the key that goes to the next field). The list is as high
            // and the button stands at one place in all of them: nothing typed, an order that waits, a figure off the
            // grid being typed, the field left, an order that trades.
            {
                const page = await fresh("flags=network&form=spot");
                await page.waitForSelector("#form #avail", { state: "attached" });
                const empty = await list(page);
                /** The amount typed, then the price, whose field keeps the caret. `goes`: the line of where the order goes that is waited for; none: what is paid. */
                const typed = async (price, goes) => {
                    await page.fill("#amount", "0.03");
                    await page.fill("#price", price);
                    await soon(page, ([goes]) => { const go = document.querySelector("#go"); return !go.disabled && /^Buy /.test(go.textContent) && (goes ? /\d/.test(document.querySelector(`#${goes} b`)?.textContent ?? "") : !document.querySelector("#r-rests, #r-fills") && /\d/.test(document.querySelector("#est")?.textContent ?? "")); }, [goes]);
                    return list(page);
                };
                // (60,000 is a grid price, 768 × 2^-7 of the smallest units: typed in full, no line says where the order rests.
                // 60,000.5 is none: a purchase with it rests at 60,000, and the line says so while the field is typed in.)
                const waits = await typed("60000", null), typing = await typed("60000.5", "r-rests"); // prettier-ignore
                await page.keyboard.press(TAB);
                await soon(page, () => document.activeElement?.id !== "price" && !document.querySelector("#r-rests"));
                const left = await list(page), took = await page.inputValue("#price"); // prettier-ignore
                const trades = await typed("70000", "r-fills"), all = [empty, waits, typing, left, trades]; // prettier-ignore
                ok([empty, waits, left].every((s) => s.places.join() === "r-avail,r-est,r-fee") && typing.places.join() === "r-avail,r-rests,r-est,r-fee" && trades.places.join() === "r-avail,r-fills,r-est,r-fee" && all.every((s) => s.more.length === 0), "spot, a limit order: the list has not its lines: with a grid price in the field (nothing typed, an order that waits, the field left) what is available, what is paid and the fee; while a figure off the grid is typed, where the order rests besides; of an order that trades at once, where it fills to", { empty: empty.places, waits: waits.places, typing: typing.places, left: left.places, trades: trades.places });
                ok(/—$/.test(empty.says["r-est"]) && /—$/.test(empty.says["r-fee"]) && !/—$/.test(waits.says["r-est"]) && /^Rests at ?60,000\.00$/.test(typing.says["r-rests"] ?? "") && [trades.says["r-fills"], trades.says["r-est"], trades.says["r-fee"]].every((line) => !/—$/.test(line ?? "—")), "spot, a limit order: a place does not say its figure where there is one, or a dash where there is none; or, while 60,000.5 is typed, the list does not say that the order rests at 60,000.00", { empty: empty.says, waits: waits.says, typing: typing.says, trades: trades.says });
                // THE FEE OF AN ORDER THAT ONLY WAITS IS A FIGURE, AND IT IS NOTHING: "Fee" with no rate beside it and 0 of the token
                // the fee is charged in, never a dash (which reads as a figure that is missing). With nothing typed there is no
                // order: the rate and a dash. An order that trades at once: the rate, and its fee.
                ok(/^Fee ?0 USD$/.test(waits.says["r-fee"] ?? "") && /^Fee ?0 USD$/.test(typing.says["r-fee"] ?? "") && /^Fee 0\.10% ?—$/.test(empty.says["r-fee"] ?? "") && /^Fee 0\.10% ?[\d,.]*[1-9][\d,.]* USD$/.test(trades.says["r-fee"] ?? ""), "spot, a limit order: the fee of an order that only waits is not \"Fee\" and 0 of its token with no rate; or the line of no order is not the rate and a dash; or an order that trades at once does not say the rate and its fee", { empty: empty.says["r-fee"], waits: waits.says["r-fee"], typing: typing.says["r-fee"], trades: trades.says["r-fee"] });
                ok(took === "60,000", "spot, a limit order: the price's field, left with 60,000.5 in it, has not taken the grid's price for a purchase, 60,000", took);
                ok(new Set(all.map((s) => s.go)).size === 1 && new Set(all.map((s) => s.high)).size === 1 && all.every((s) => !s.held), "spot, a limit order: the list is not as high, or the button does not stand at one place, with nothing typed, with an order that waits, while a figure off the grid is typed, with the field left, and with an order that trades", all.map((s) => [s.go, s.high, s.held]));
                await page.close();
            }
            // -- ONE PRESS SENDS THE ORDER, AT THE GRID'S PRICE, WHILE A FIGURE THAT IS NO GRID PRICE IS STILL IN THE FIELD. The
            // order is at its grid price from the first key: the press that takes the caret out of the field changes the
            // field's text and nothing else. THE PLUGIN IS SLOW HERE (each answer `SLOW` ms): were anything asked anew at
            // that press, the button would be off under the finger and nothing would be sent. What the page sends is
            // read where it is sent (the sample's own `place_limit`, as it was called): 64,010 typed for a purchase
            // goes at 63,984.375, which is 819 × 2^-7 of the smallest units.
            {
                const page = await fresh(`flags=network&form=spot&slow=${SLOW}`);
                await page.waitForSelector("#form #avail", { state: "attached" });
                await page.evaluate(() => {
                    const mock = window.exMock, place = mock.place_limit; // prettier-ignore
                    window.__placed = [];
                    mock.place_limit = (order) => (window.__placed.push(`${order.side} ${order.amount} at ${order.limit.quote}/${order.limit.base}`), place(order));
                });
                await page.fill("#amount", "0.03");
                await page.fill("#price", "64010");
                await soon(page, () => { const go = document.querySelector("#go"); return !go.disabled && /^Buy /.test(go.textContent) && /\d/.test(document.querySelector("#rests")?.textContent ?? ""); });
                const before = await list(page), typed = await page.inputValue("#price"), caret = await page.evaluate(() => document.activeElement?.id ?? null); // prettier-ignore
                ok(typed === "64,010" && caret === "price" && !before.off && /^Rests at ?63,984\.375$/.test(before.says["r-rests"] ?? ""), "spot, one press with a figure off the grid in the field: the walk's premise, 64,010 typed and the caret still in the field, the button on, the list saying that the order rests at 63,984.375", { typed, caret, off: before.off, says: before.says });
                await tap(page, "#go");
                await soon(page, () => window.__placed.length > 0 && document.querySelector("#amount").value === "");
                const placed = await page.evaluate(() => window.__placed), after = await page.inputValue("#price"); // prettier-ignore
                ok(placed.join("; ") === "BUY 3000000 at 819/128", "spot, one press with a figure off the grid in the field: the press did not send ONE order, of the amount typed, at the grid's price (0.03 at 819/128; nothing sent: the button was off under the press)", placed);
                ok(after === "63,984.38", "spot, one press with a figure off the grid in the field: after the press the field does not show the grid's price as the book writes it, 63,984.38", after);
                await page.close();
            }
            // -- NAMES LONGER THAN THEIR PLACE: every line is one line of text, as high as with short names; nothing of a
            // line is outside it; the token's name gives way (cut with "…"), first and here alone: the line's own name
            // and the figure stand whole.
            {
                const measure = async (query) => {
                    const page = await fresh(query);
                    await page.waitForSelector("#form #avail", { state: "attached" });
                    await tap(page, "#form .types button:nth-child(2)");
                    await tap(page, "#amount");
                    await page.keyboard.type("0.03", { delay: 10 });
                    await page.waitForFunction(() => { const go = document.querySelector("#go"); return !go.disabled && /^Buy /.test(go.textContent) && !/—\s*$/.test(document.querySelector("#r-fee")?.textContent ?? "—"); }, null, { polling: "raf" });
                    const lines = await page.evaluate(() =>
                        [...document.querySelectorAll("#lines > div:not(.note):not(.blank)")].map((line) => {
                            const box = line.getBoundingClientRect(), name = line.querySelector(".tok .nm, .tn"), label = line.children[0].getBoundingClientRect(); // prettier-ignore
                            // (the figure's own text: what stands in the line's second part before its token)
                            const digits = document.createRange(), figure = line.children[1]; // prettier-ignore
                            digits.selectNodeContents(figure);
                            if (name) digits.setEndBefore(figure.querySelector(".tok, .tn"));
                            const drawn = [...digits.getClientRects()].filter((r) => r.width > 0), left = Math.min(...drawn.map((r) => r.left)), right = Math.max(...drawn.map((r) => r.right)); // prettier-ignore
                            // (what is DRAWN of the line: its label, the figure's text, the token's coin and name, each as far as it is
                            // shown. Not the room a token keeps for a finger in a narrow window, which is not drawn, ex.css `.tok::before`.)
                            const shown = [label, ...drawn, ...[...line.querySelectorAll(".tok, .coin, .nm, .tn")].map((part) => part.getBoundingClientRect())];
                            return { id: line.id, named: line.children[0].scrollWidth <= line.children[0].clientWidth, high: Math.round(box.height * 10) / 10, inside: shown.every((r) => r.left >= box.left - 0.5 && r.right <= box.right + 0.5 && r.top >= box.top - 0.5 && r.bottom <= box.bottom + 0.5), figure: drawn.length > 0 && left >= label.right - 0.5 && right <= box.right + 0.5 && new Set(drawn.map((r) => Math.round(r.top))).size === 1, cut: name ? name.scrollWidth > name.clientWidth : null, dots: name ? getComputedStyle(name).textOverflow === "ellipsis" : null };
                        }),
                    );
                    const now = await list(page);
                    await page.close();
                    return { lines, high: now.high };
                };
                const short = await measure("flags=network&form=spot"), long = await measure("flags=network&form=spot&tokens=longest"); // prettier-ignore
                ok(long.lines.length === PLACES.length && long.lines.some((line) => line.cut), "spot: the walk's premise: with labels of the person's own a market order's list has its places and a name longer than its place", long.lines);
                ok(new Set([...short.lines, ...long.lines].map((line) => line.high)).size === 1 && long.high === short.high, "spot, names longer than their place: a line is not one line of text, as high as with short names, or the list is higher", { short: short.lines.map((line) => line.high), long: long.lines.map((line) => line.high), lists: [short.high, long.high] });
                ok(long.lines.every((line) => line.inside && line.named && line.figure && (line.cut === null || !line.cut || line.dots)), "spot, names longer than their place: something of a line is outside it, the line's own name or a figure is cut or wrapped, or a token's name is cut without its dots", long.lines);
            }
        }

        // ==== ON A PHONE: the narrow layout at 390x844, and at 402x670, the exchange's frame under Home's bar on a phone ====
        // (All of what follows is walked where the window is narrow, and nowhere else: these are the phone's own rules.)
        const sameAs = (x, y) => JSON.stringify(x) === JSON.stringify(y), tenthOf = (v) => Math.round(v * 10) / 10; // prettier-ignore
        /** A market order typed by a person: Market pressed where it is drawn (and Sell, for a sale), the amount typed key by key; then the form's own figures are waited for. */
        const typedOrder = async (query, { side = "buy", amount = "0.02", high = height, read = true } = {}) => {
            const page = await fresh(query, { high });
            await page.waitForSelector("#form #go");
            if (side === "sell") await tap(page, "#form .sides button.s");
            ok((await page.textContent("#form .types button:nth-child(2)")) === "Market", "the walk's premise: the second kind of order is Market", query);
            await tap(page, "#form .types button:nth-child(2)");
            await tap(page, "#form #amount");
            await page.keyboard.type(amount);
            // (`read` false: a state in which what the order would do cannot be read; no figure is waited for)
            if (read) await page.waitForFunction(() => /\d/.test(document.querySelector("#form #est")?.textContent ?? "") && /\d/.test(document.querySelector("#form #fee")?.textContent ?? ""), null, { timeout: 10000 }).catch(() => null);
            await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
            return page;
        };

        // ---- "foot": WHAT AN ORDER DOES IS IN VIEW WITH THE BUTTON ON A PHONE (the owner's choice of 23 Dec). With a market
        // order typed and NOTHING SCROLLED, in Spot and in Margin, light and dark, a purchase and a sale: what is paid or
        // got and the fee (and in Margin what the order borrows or repays and its liq. price) are WHOLE in view above the
        // button, each on top at its own middle; the button is in view; the amount and the total stand side by side in
        // boxes of ONE WIDTH, each box its figure alone, the token on the label's line beside the label by its coin and
        // its name; no name and no figure of the form is cut. THE ROW OF PARTS, in both forms: 25%, 50%, 75% and Max,
        // four presses of ONE WIDTH with no figure and no token in them, none narrower or lower than 44 px.
        // THE MARGIN FORM IS WALKED IN EACH STATE OF ITS HEAD: nothing owed (its last two lines say dashes, on one
        // line); a loan standing, the level a figure with its bar (one line); and a level that does not hold and says
        // so in words, "Near liq. price" and "Under 1.25x" (two lines: the two do not fit one; the worse cells).
        // EVERY CELL HAS ALL FOUR WANTED LINES, WITH 8 PX OR MORE TO SPARE (the owner's, 23 Dec: "a fit by 0.2 px is not
        // a fit"): the room the window leaves the order's lines, the page not scrolled, is 8 px or more over what four
        // lines take. What gives the room on a phone: the head's last two lines share one where they fit (part "head"),
        // and Advanced is a press at the end of the row of kinds and has no line of its own (part "advanced"). The spare
        // of each margin cell is said in the walk's own lines (SAYS).
        // WHERE THE MARGIN FORM'S LINES ARE HELD to the room the window leaves: the money lines stay at the foot of that
        // room (with room for four lines or more the liq. price, what is paid or got, the fee; for three the last two;
        // for two the fee), every line of the list can be scrolled to inside the box, and the kept lines stay in view
        // wherever it is scrolled to.
        // A WINDOW LOWER THAN THE FORM (560 high; the margin form 500): the button is in view all the same, the form
        // scrolling under it.
        if (part("foot") && narrow) {
            // (the least a margin cell has to spare, in px, over its four wanted lines)
            const SPARE = 8;
            // (A LIMIT SALE THAT FILLS IN PART AND RESTS at the sample's first market: its price and its amount. 63,980 is
            // no grid price: a sale with it goes at the next one up, the best bid, 63,984.375. The pool and that bid take
            // a part of 0.72 BTC, never all of it, and the rest waits there. A purchase typed between two grid prices no
            // longer does both: it goes at the grid price under the figure, where nothing is for sale.)
            const PART = ["63980", "0.72"];
            const stands = (page) =>
                page.evaluate(() => {
                    const form = document.querySelector("#form"), lines = form.querySelector("#mlines, #lines"), tenth = (v) => Math.round(v * 10) / 10; // prettier-ignore
                    const box = document.querySelector("#gobox").getBoundingClientRect(), l = lines.getBoundingClientRect(), f = form.getBoundingClientRect(), held = lines.hasAttribute("data-held"); // prettier-ignore
                    // (what is in view of the lines ends at the button's box, at the window's foot and, where they are held, at their own box's foot)
                    const edge = Math.min(box.top, innerHeight, held ? l.bottom : Infinity), over = Math.max(0, held ? l.top : 0); // prettier-ignore
                    const rows = [...lines.children].filter((e) => !e.classList.contains("blank") && e.getBoundingClientRect().height > 0).map((e) => {
                        const b = e.getBoundingClientRect(), on = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2), name = e.firstElementChild; // prettier-ignore
                        return {
                            id: e.id, name: name?.textContent ?? "", says: e.textContent.replace(/\s+/g, " ").trim(), kept: getComputedStyle(e).position === "sticky", whole: b.top >= over - 0.5 && b.bottom <= edge + 0.5 && !!on && e.contains(on),
                            // (nothing of it cut: the line's own name, a token's name, and nothing of the line past the line's own edge)
                            cut: [...(name && name.scrollWidth > name.clientWidth ? ["its name"] : []), ...[...e.querySelectorAll(".tok .nm")].filter((n) => n.scrollWidth > n.clientWidth).map((n) => `the name ${n.textContent}`), ...(e.scrollWidth > e.clientWidth ? ["wider than its place"] : [])],
                        }; // prettier-ignore
                    });
                    const field = (id) => {
                        const input = form.querySelector(id), inp = input?.closest(".inp"), fld = input?.closest(".fld"), b = inp?.getBoundingClientRect(); // prettier-ignore
                        if (!input || !inp || !fld || !b) return null;
                        const em = fld.querySelector(":scope > span em"), tok = em?.querySelector(".tok") ?? null, line = em?.parentElement ?? fld.querySelector(":scope > span"), word = document.createRange(); // prettier-ignore
                        word.selectNodeContents(line.firstChild);
                        const w = word.getBoundingClientRect(), t = tok?.getBoundingClientRect() ?? null, nm = tok?.querySelector(".nm") ?? null, coin = tok?.querySelector(".coin")?.getBoundingClientRect() ?? null; // prettier-ignore
                        return {
                            box: { left: tenth(b.left), right: tenth(b.right), top: tenth(b.top), width: tenth(b.width), height: tenth(b.height) }, half: fld.classList.contains("half"), word: line.firstChild.textContent,
                            holds: [...inp.children].map((c) => c.tagName.toLowerCase() + (c.id ? "#" + c.id : "")), tokens: fld.querySelectorAll(".tok").length,
                            token: tok && t && nm ? { coin: !!coin && coin.width > 0, name: nm.textContent, cut: nm.scrollWidth > nm.clientWidth, onLine: Math.abs((t.top + t.bottom) / 2 - (w.top + w.bottom) / 2) <= 3, after: t.left >= w.right - 0.5, within: t.right <= b.right + 0.5, over: t.bottom <= b.top + 0.5 } : null,
                            figure: { says: input.value, cut: input.scrollWidth > input.clientWidth },
                        }; // prettier-ignore
                    };
                    return {
                        scrolled: Math.round(scrollY), linesAt: Math.round(lines.scrollTop), wide: document.documentElement.scrollWidth - innerWidth, held, off: document.querySelector("#go").disabled, room: held ? Number(lines.getAttribute("data-room")) : null, rows, amount: field("#amount"), total: field("#total"),
                        // (the room the window leaves the lines, the page not scrolled, as the form measures it; and what one line with the gap to the next takes)
                        free: tenth(innerHeight - (f.top + scrollY) - (f.height - l.height)), pitch: rows.length > 1 ? tenth(lines.children[1].getBoundingClientRect().top - lines.children[0].getBoundingClientRect().top) : null, line: tenth(lines.children[0].getBoundingClientRect().height),
                        names: [...form.querySelectorAll(".tok .nm")].filter((n) => n.getBoundingClientRect().width > 0 && n.scrollWidth > n.clientWidth).map((n) => n.textContent),
                        head: [...form.querySelectorAll("#mhead > div:not(.mbal), #mhead > .lvrow, #mhead > .mbal > div")].filter((e) => e.scrollWidth > e.clientWidth).map((e) => e.textContent),
                        parts: [...form.querySelectorAll(".pct button")].map((b) => { const q = b.getBoundingClientRect(); return { says: b.textContent.replace(/\s+/g, " ").trim(), wide: tenth(q.width), high: tenth(q.height), cut: b.scrollWidth > b.clientWidth, tokens: b.querySelectorAll(".tok").length }; }),
                        // (WHAT THE FOUR WANTED LINES TAKE of the lines' box: from the box's top to the foot of its fourth line, and what the box has under its last line)
                        need: (() => { const [first, next] = [...lines.children].map((c) => c.getBoundingClientRect()).filter((b) => b.height > 0).sort((p, q) => p.top - q.top); return tenth(first.top - l.top + 3 * (next.top - first.top) + first.height + (parseFloat(getComputedStyle(lines).paddingBottom) || 0) + (parseFloat(getComputedStyle(lines).borderBottomWidth) || 0)); })(),
                        // (the head's last two lines, "Margin level" and "Liq. price": on one line, or two; and what the level says)
                        head2: (() => { const two = [...form.querySelectorAll("#mhead > .mpair")].map((e) => e.getBoundingClientRect()); return two.length === 2 ? { one: Math.abs(two[0].top - two[1].top) <= 0.5, level: form.querySelector("#mhead > .mpair").children[1]?.textContent.replace(/\s+/g, " ").trim() ?? "" } : null; })(),
                        // (a head that is the balance alone, as a short phone window has it with nothing owed: of its pieces only the balance is drawn)
                        alone: [...form.querySelectorAll("#mhead > *")].filter((e) => e.getBoundingClientRect().height > 0).map((e) => e.id).join() === "mcoll",
                        // (Advanced: in the row of the kinds of order, or a line of its own)
                        adv: (() => { const adv = form.querySelector("#adv"); return adv ? { row: !!adv.closest(".types"), high: tenth(adv.getBoundingClientRect().height) } : null; })(),
                    }; // prettier-ignore
                });
            /** Each line of the held list, brought into view inside the lines' own box (as a key or a reader of the screen brings it): whether it is whole in view then, whether the kept lines still are, and whether the page moved. */
            const reached = (page) =>
                page.evaluate(async () => {
                    const lines = document.querySelector("#form").querySelector("#mlines, #lines"), frame = () => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))), out = []; // prettier-ignore
                    const whole = (e) => { const b = e.getBoundingClientRect(), l = lines.getBoundingClientRect(), box = document.querySelector("#gobox").getBoundingClientRect(), on = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2); return b.top >= l.top - 0.5 && b.bottom <= Math.min(l.bottom, box.top) + 0.5 && !!on && e.contains(on); }; // prettier-ignore
                    // (THE FEE AND ITS SURCHARGE ARE ONE UNIT: wherever the fee is whole in view, its surcharge is whole in view right under it, no further than a line of its own would stand)
                    const unit = () => { const fee = lines.querySelector("#r-fee"), over = lines.querySelector("#r-surcharge"); return !fee || !over || !whole(fee) || (whole(over) && over.getBoundingClientRect().top - fee.getBoundingClientRect().bottom >= 0 && over.getBoundingClientRect().top - fee.getBoundingClientRect().bottom <= (parseFloat(getComputedStyle(lines).rowGap) || 0) + 0.5); }; // prettier-ignore
                    for (const e of [...lines.children].filter((x) => x.getBoundingClientRect().height > 0)) {
                        e.scrollIntoView({ block: "nearest" });
                        await frame();
                        out.push({ id: e.id, whole: whole(e), kept: [...lines.children].filter((k) => getComputedStyle(k).position === "sticky").every(whole), unit: unit(), page: Math.round(scrollY), at: Math.round(lines.scrollTop) });
                    }
                    return out;
                });
            /** The lines kept at the foot of a held list with room for so many whole lines: the three that say what the order costs where the room has a line more than them (with a surcharge they are four); with less nothing is kept there (the list begins with them). */
            const keptIn = (room, surcharge = false) => { const money = ["r-liq", "r-est", "r-fee", ...(surcharge ? ["r-surcharge"] : [])]; return room > money.length ? money : []; }; // prettier-ignore
            // THE ONE KEEP RULE OF THE MARGIN FORM, as it was ruled (the owner's, 23 Dec), by the room in whole lines: first the
            // liq. price; then the fee's unit (one line, or two with a surcharge) if it fits whole in what is left; then
            // what is paid or got; a unit that does not fit whole is passed over for the next that fits. Written out,
            // per room, for a list with no surcharge and for one with: the lines in view, in the list's own order.
            const RULED = {
                plain: { 1: ["r-liq"], 2: ["r-liq", "r-fee"], 3: ["r-liq", "r-est", "r-fee"] },
                surcharge: { 1: ["r-liq"], 2: ["r-liq", "r-est"], 3: ["r-liq", "r-fee", "r-surcharge"], 4: ["r-liq", "r-est", "r-fee", "r-surcharge"] },
            };
            /** The lines whole in view inside the lines' own box, as they are drawn from its top down. */
            const drawnIn = (page) =>
                page.evaluate(() => {
                    const lines = document.querySelector("#form").querySelector("#mlines, #lines"), l = lines.getBoundingClientRect(); // prettier-ignore
                    return [...lines.children].map((e) => ({ e, id: e.id, b: e.getBoundingClientRect() })).filter(({ e, b }) => { const on = b.height > 0 ? document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2) : null; return b.top >= l.top - 0.5 && b.bottom <= l.bottom + 0.5 && !!on && e.contains(on); }).sort((p, q) => p.b.top - q.b.top).map(({ id }) => id); // prettier-ignore
                });
            // (the margin form's cells: the state of the mock's account and what the head's level is to say there. Whether the
            // head's last two lines share one line is the "head" part's to hold; here it is said beside each cell's spare.
            // In a short window a head with nothing owed is the balance alone, and has no level to say.)
            const HEADS = { none: ["nothing owed", /^—$/], long: ["a loan standing, the level a figure", /^[\d.]+x$/], risk: ['a level that says "Near liq. price"', /^▲ Near liq\. price ?[\d.]+x$/], edge: ['a level that says "Under 1.25x"', /^Under 1\.25x ?[\d.]+x$/] };
            const CELLS = [
                ["spot", "light", "buy", null], ["spot", "dark", "buy", null], ["spot", "light", "sell", null],
                ["margin", "light", "buy", "none"], ["margin", "dark", "buy", "none"], ["margin", "light", "sell", "none"],
                ["margin", "light", "buy", "long"], ["margin", "dark", "buy", "long"], ["margin", "light", "sell", "long"],
                ["margin", "light", "sell", "risk"], ["margin", "dark", "sell", "risk"], ["margin", "light", "buy", "risk"],
                ["margin", "light", "sell", "edge"], ["margin", "dark", "sell", "edge"],
            ]; // prettier-ignore
            for (const [form, scheme, side, state] of CELLS) {
                const margin = form === "margin", [stateSays, levelSays] = HEADS[state ?? "none"]; // prettier-ignore
                const cell = `on a phone, the ${form} form, ${scheme}${margin ? `, ${stateSays}` : ""}, a market ${side === "buy" ? "purchase" : "sale"} typed`;
                const page = await typedOrder(`scheme=${scheme}&flags=network&margin=${state ?? "none"}&form=${form}`, { side });
                const at = await stands(page), by = (id) => at.rows.find((r) => r.id === id) ?? { id, name: "", says: "", whole: false, kept: false, cut: ["not there"] }; // prettier-ignore
                ok(at.scrolled === 0 && at.linesAt === 0 && at.wide <= 0 && at.amount?.figure.says === "0.02", `${cell}: the walk's premise, the amount typed, nothing scrolled (the page, the lines) and nothing wider than the window`, { scrolled: at.scrolled, lines: at.linesAt, wide: at.wide, amount: at.amount?.figure });
                // WHAT IS PAID OR GOT AND THE FEE, whole in view above the button
                const money = [by("r-est"), by("r-fee")];
                ok(money.every((r) => r.whole) && new RegExp(`^${side === "buy" ? "You pay" : "You get"} ?≈ [\\d,.]+ USD$`).test(money[0].says) && /^Fee( [\d.]+%)? ?[\d,.]+ (USD|BTC)$/.test(money[1].says), `${cell}: what is ${side === "buy" ? "paid" : "got"} and the fee are not whole in view above the button with nothing scrolled, each on top at its own middle, or do not say a figure and its token`, { money, held: at.held, room: at.room, free: at.free });
                if (margin) {
                    // THE HEAD AS THE CELL NAMES IT, and Advanced in the row of kinds: what gives the lines their room
                    const alone = state === "none" && height < 730;
                    ok((alone ? at.alone && at.head2 === null : !at.alone && !!at.head2 && levelSays.test(at.head2.level)) && !!at.adv && at.adv.row, `${cell}: the walk's premise, ${alone ? "a head that is the balance alone" : `a head whose level says ${levelSays}`}, and Advanced a press in the row of the kinds of order`, { head: at.head2, alone: at.alone, adv: at.adv });
                    // ALL FOUR WANTED LINES, whole in view: what the order borrows or repays, its liq. price, and the two above
                    const loan = by(at.rows.some((r) => r.id === "r-borrow") ? "r-borrow" : "r-repay"), liq = by("r-liq"), spare = tenthOf(at.free - at.need), four = !at.held || at.room >= 4; // prettier-ignore
                    results.push(`SAYS  ${where}: ${cell}: ${spare} px to spare over its four wanted lines (the lines have ${at.free} px, four take ${at.need}; ${at.held ? `held, room for ${at.room}` : "nothing held"}; ${alone ? "the head is the balance alone" : `the head's last two lines ${at.head2?.one ? "share one line" : "are two"}`})`);
                    ok(four && spare >= SPARE, `${cell}: the window does not leave the order's lines ${SPARE} px or more over what the four wanted lines take`, { spare, free: at.free, need: at.need, held: at.held, room: at.room, pitch: at.pitch, head: at.head2, adv: at.adv });
                    // (an order the exchange would refuse, a purchase on a level that does not hold: the two lines have their places and say a dash)
                    const refused = state === "risk" && side === "buy";
                    ok(at.off === refused && (refused ? /^Borrows ?—$/.test(loan.says) && /^Liq\. price ?—$/.test(liq.says) : /^(Borrows|Borrows now) ?[\d,.]+ (USD|BTC)( ?@ [\d.]+% APR)?$|^Repays ?≈ [\d,.]+ (USD|BTC) of your loan$/.test(loan.says) && (state !== "none" || / APR$/.test(loan.says)) && /^Liq\. price ?≈ [\d,.]+$/.test(liq.says)) && loan.whole && liq.whole, `${cell}: what the order borrows or repays and its liq. price are not whole in view above the button with nothing scrolled, or do not say ${refused ? "a dash, of an order the exchange would refuse" : "their figures"}`, { off: at.off, loan, liq, held: at.held, room: at.room, free: at.free });
                    // THE LINES KEPT AT THE FOOT OF A HELD LIST, and every line reached inside it
                    ok(sameAs(at.rows.filter((r) => r.kept).map((r) => r.id), at.held ? keptIn(at.room) : []), `${cell}: the lines kept at the foot of the list are not ${at.held ? `those a room of ${at.room} lines keeps (${keptIn(at.room).join(", ") || "none"})` : "none (nothing is held)"}`, { held: at.held, room: at.room, kept: at.rows.filter((r) => r.kept).map((r) => r.id) });
                    if (at.held) {
                        const all = await reached(page);
                        ok(all.length === at.rows.length && all.every((r) => r.whole && r.kept && r.page === 0), `${cell}: a line of the held list cannot be brought whole into view inside the lines' own box (it stays under the lines kept at its foot), or a kept line leaves the view meanwhile, or the page moved`, all);
                    }
                }
                // NO NAME AND NO FIGURE CUT
                ok(at.rows.every((r) => r.cut.length === 0) && at.names.length === 0 && at.head.length === 0 && !at.amount.figure.cut && !at.total?.figure.cut && at.parts.every((p) => !p.cut), `${cell}: a name or a figure of the form is cut`, { lines: at.rows.filter((r) => r.cut.length).map((r) => [r.id, r.cut]), names: at.names, head: at.head, amount: at.amount.figure, total: at.total?.figure, parts: at.parts.filter((p) => p.cut) });
                // THE TWO BOXES: side by side, of one width; each its figure alone, the token on the label's line
                const [a, t] = [at.amount, at.total];
                ok(!!a && !!t && a.half && t.half && Math.abs(a.box.width - t.box.width) <= 0.5 && Math.abs(a.box.top - t.box.top) <= 0.5 && Math.abs(a.box.height - t.box.height) <= 0.5 && a.box.right < t.box.left && a.box.width >= 150, `${cell}: the amount and the total do not stand side by side in boxes of one width`, { amount: a?.box, total: t?.box });
                ok(!!a && !!t && [[a, "Amount", "BTC"], [t, "Total", "USD"]].every(([f, word, name]) => f.word === word && f.tokens === 1 && !!f.token && f.token.coin && f.token.name === name && !f.token.cut && f.token.onLine && f.token.after && f.token.within && f.token.over && sameAs(f.holds, [`input#${word.toLowerCase()}`])), `${cell}: a box does not hold its figure alone, or its token does not stand once, by its coin and its name, on the label's line beside the label`, { amount: a, total: t });
                // THE ROW OF PARTS: four presses of one width, no figure in them
                ok(sameAs(at.parts.map((p) => p.says), ["25%", "50%", "75%", "Max"]) && at.parts.every((p) => p.tokens === 0 && p.wide >= 43.5 && p.high >= 43.5 && Math.abs(p.wide - at.parts[0].wide) <= 0.5), `${cell}: the row of parts is not 25%, 50%, 75% and Max, four presses of one width with no figure and no token in them, each 44 px at least each way`, at.parts);
                await inView(page, cell);
                await page.close();
            }
            // EVERY ROOM A LOWER WINDOW LEAVES THE LINES, AND WHICH LINES LEAVE LAST (the owner's, 23 Dec: ONE KEEP RULE, with or
            // without a surcharge, `RULED` above). This window is made lower a pixel at a time, from 700 high down to
            // where the list is no longer held. IN THE LOWEST WINDOW OF EACH ROOM (there the list stands on the button's
            // box to the pixel), with nothing scrolled:
            //   WITH NO SURCHARGE (a level that says so in words, a market sale typed): room for one line shows the liq.
            //   price; for two the liq. price and the fee; for three the liq. price, what is got and the fee, and the
            //   list begins with them, nothing kept at its foot; room for four or more shows the first of the other
            //   lines and those three, kept at the list's foot.
            //   WITH A SURCHARGE (after a forced cover, a market purchase typed): the fee and "of which surcharge" right
            //   under it are ONE UNIT of two lines. Room for one line shows the liq. price; for two the liq. price and
            //   what is paid (the unit does not fit whole and is passed over); for three the liq. price, the fee and its
            //   surcharge; for four all four; room for five or more the first of the other lines and those four, kept
            //   at the list's foot. At no place the list rests at is the fee whole in view without its surcharge whole
            //   in view right under it, and the surcharge is the line next under the fee wherever the two stand.
            // Every line is reached inside the list's own box, and the page does not move.
            for (const [kind, query, side, says] of [["plain", "flags=network&margin=risk&form=margin", "sell", 'a level that says "Near liq. price", a market sale typed'], ["surcharge", "flags=network&margin=covered&form=margin", "buy", "after a forced cover, a market purchase that pays a surcharge"]]) {
                const surcharge = kind === "surcharge", page = await typedOrder(query, { side, amount: surcharge ? "0.01" : "0.02" }); // prettier-ignore
                if (surcharge) await page.waitForFunction(() => !!document.querySelector("#form #r-surcharge"), null, { timeout: 10000 }).catch(() => null);
                const roomAt = async (high) => {
                    await page.setViewportSize({ width, height: high });
                    return page.evaluate(async () => {
                        await new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)));
                        const lines = document.querySelector("#mlines");
                        return lines.hasAttribute("data-held") ? Number(lines.getAttribute("data-room")) : null;
                    });
                };
                const lowest = new Map();
                for (let high = 700, held = false; high >= 440; high--) {
                    const room = await roomAt(high);
                    if (room === null && held) break;
                    if (room !== null) (lowest.set(room, high), (held = true));
                }
                const money = ["r-liq", "r-est", "r-fee", ...(surcharge ? ["r-surcharge"] : [])], rooms = Array.from({ length: money.length + 1 }, (_, i) => i + 1); // prettier-ignore
                ok(rooms.every((room) => lowest.has(room)), `on a phone, the margin form, ${says}, this window made lower: the walk's premise, windows in which the list is held to ${rooms.join(", ")} line(s)`, [...lowest]);
                for (const [room, high] of lowest) {
                    if (room > money.length + 1) continue;
                    const cell = `on a phone, the margin form, ${says}, in the lowest window that leaves its lines room for ${room} (${width}x${high})`;
                    await roomAt(high);
                    await page.evaluate(() => { scrollTo(0, 0); document.querySelector("#mlines").scrollTop = 0; }); // prettier-ignore
                    const at = await stands(page), by = (id) => at.rows.find((r) => r.id === id) ?? { id, whole: false }, ids = at.rows.map((r) => r.id); // prettier-ignore
                    ok(at.held && at.room === room && at.scrolled === 0 && at.linesAt === 0 && at.wide <= 0 && surcharge === ids.includes("r-surcharge") && money.every((id) => ids.includes(id)), `${cell}: the walk's premise, a list ${surcharge ? "with" : "without"} a surcharge's line held to that room, nothing scrolled`, { held: at.held, room: at.room, scrolled: at.scrolled, lines: at.linesAt, rows: ids });
                    // (a room with a line more than the kept ones: the first of the other lines, then the kept ones at the list's foot)
                    const wanted = RULED[kind][room] ?? [...ids.filter((id) => !money.includes(id)).slice(0, room - money.length), ...money], drawn = await drawnIn(page); // prettier-ignore
                    results.push(`SAYS  ${where}: ${cell}: in view ${drawn.map((id) => by(id).name ?? id).join(", ")} (the lines have ${at.free} px; ${tenthOf(at.free - at.need)} px over what four lines take)`);
                    ok(sameAs(drawn, wanted) && wanted.every((id) => by(id).whole), `${cell}: the lines whole in view above the button, nothing scrolled, are not ${wanted.join(", ")} in that order (first the liq. price; then the fee${surcharge ? " with its surcharge, one unit of two lines," : ""} where it fits whole; then what is ${side === "buy" ? "paid" : "got"}; then the others)`, { drawn, whole: at.rows.filter((r) => r.whole).map((r) => r.id), free: at.free, need: at.need });
                    ok(sameAs(at.rows.filter((r) => r.kept).map((r) => r.id), keptIn(room, surcharge)), `${cell}: the lines kept at the foot of the list are not those a room of ${room} lines keeps (${keptIn(room, surcharge).join(", ") || "none"})`, { room: at.room, kept: at.rows.filter((r) => r.kept).map((r) => r.id) });
                    // (THE SURCHARGE IS THE LINE NEXT UNDER THE FEE, wherever the two stand: in view or a scroll away, never at the list's end apart from it)
                    if (surcharge) {
                        const under = await page.evaluate(() => Math.round((document.querySelector("#form #r-surcharge").getBoundingClientRect().top - document.querySelector("#form #r-fee").getBoundingClientRect().bottom) * 10) / 10);
                        ok(under >= 0 && under <= at.pitch - at.line + 0.5 && drawn.includes("r-fee") === drawn.includes("r-surcharge"), `${cell}: the surcharge's line is not the line next under the fee (${under} px under it), or one of the two is in view without the other`, { under, pitch: at.pitch, line: at.line, drawn });
                    }
                    const all = await reached(page);
                    ok(all.length === at.rows.length && all.every((r) => r.whole && r.kept && r.page === 0), `${cell}: a line of the held list cannot be brought whole into view inside the lines' own box (it stays under the lines kept at its foot), or a kept line leaves the view meanwhile, or the page moved`, all);
                    // (A ROOM FOR ONE LINE cannot show a unit of two: there the fee and its surcharge are brought into view one after the other, which is said)
                    if (room >= 2) ok(all.every((r) => r.unit), `${cell}: with a line of the list brought into view the fee is whole in view without its surcharge whole in view right under it`, all.filter((r) => !r.unit));
                    else if (surcharge) results.push(`note  ${where}: ${cell}: a room for one line shows the fee and its surcharge one after the other, each whole (a unit of two lines has no room there)`);
                }
                await page.close();
            }
            // THE SPOT FORM'S LIST DOES NOT GIVE WAY TO THE WINDOW (there the page scrolls under the button): it is held only
            // to its own places, when a line that is seldom there stands. A LIMIT ORDER THAT FILLS IN PART AND RESTS,
            // WHILE A FIGURE THAT IS NO GRID PRICE IS TYPED, has five lines in the room of four ("Rests at" is said only
            // then: the amount is typed first and the price last, and its field keeps the caret). WHAT IS PAID OR GOT
            // AND THE FEE ARE THE LAST TO LEAVE (the owner's, 23 Dec: "Spot: You pay last, then Fee"), AND WHERE THE
            // ORDER RESTS IS KEPT WITH THEM: it is the line that says why what is paid or got is not the amount at the
            // figure in the field. The three stay at the list's foot, what is available stands over them, and where the
            // order fills to is the line a scroll away, under the kept lines. Every line is reached inside the list's
            // own box and the page does not move; scrolled to its end the list shows its last four lines whole and goes
            // no further. THE SIGN that a line is below is the two rows of points in the gap over the first kept line,
            // over no line's box, and goes when the list is at its end; what says that a line is above stands in the
            // box's own room over its first line.
            for (const scheme of ["light", "dark"]) {
                const cell = `on a phone, the spot form, ${scheme}, a limit sale that fills in part and rests, its price still being typed`;
                const page = await fresh(`scheme=${scheme}&flags=network&margin=none&form=spot`);
                await tap(page, "#form .sides button.s");
                await tap(page, "#form #amount");
                await page.keyboard.type(PART[1]);
                // (the price's field, pressed where it is drawn, is written anew: it holds the market's price to begin with. It is not left after.)
                await tap(page, "#form #price");
                await page.fill("#form #price", PART[0]);
                await page.waitForFunction(() => !!document.querySelector("#form #r-fills") && /\d/.test(document.querySelector("#form #rests")?.textContent ?? "") && /\d/.test(document.querySelector("#form #fee")?.textContent ?? ""), null, { timeout: 10000 }).catch(() => null);
                await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
                const at = await stands(page), by = (id) => at.rows.find((r) => r.id === id) ?? { id, whole: false, says: "" }; // prettier-ignore
                ok(sameAs(at.rows.map((r) => r.id), ["r-avail", "r-fills", "r-rests", "r-est", "r-fee"]) && at.held && at.room === 4 && at.scrolled === 0 && at.linesAt === 0 && at.wide <= 0 && (await page.evaluate(() => document.activeElement?.id)) === "price", `${cell}: the walk's premise, the list's five lines (Available, Fills to, Rests at, You get, Fee) held to the room of four, nothing scrolled, the caret in the price's field`, { rows: at.rows.map((r) => r.id), held: at.held, room: at.room, scrolled: at.scrolled, lines: at.linesAt });
                const wanted = ["r-avail", "r-rests", "r-est", "r-fee"], drawn = await drawnIn(page); // prettier-ignore
                ok(sameAs(drawn, wanted) && wanted.every((id) => by(id).whole) && /^Rests at ?63,984\.375$/.test(by("r-rests").says) && /^You get ?[\d,.]+ USD$/.test(by("r-est").says) && /^Fee( [\d.]+%)? ?[\d,.]+ (USD|BTC)$/.test(by("r-fee").says), `${cell}: the lines whole in view above the button, nothing scrolled, are not Available, Rests at, You get and Fee in that order, the last three saying their figures (where the order rests, what is got and the fee are the last to leave: the line a scroll away is where it fills to)`, { drawn, whole: at.rows.filter((r) => r.whole).map((r) => r.id), rests: by("r-rests").says, est: by("r-est").says, fee: by("r-fee").says });
                ok(sameAs(at.rows.filter((r) => r.kept).map((r) => r.id), ["r-rests", "r-est", "r-fee"]), `${cell}: the lines kept at the foot of the list are not where the order rests, what is got and the fee`, at.rows.filter((r) => r.kept).map((r) => r.id));
                ok(at.rows.every((r) => r.cut.length === 0) && at.names.length === 0, `${cell}: a name or a figure of the list is cut`, { lines: at.rows.filter((r) => r.cut.length).map((r) => [r.id, r.cut]), names: at.names });
                const all = await reached(page);
                ok(all.length === at.rows.length && all.every((r) => r.whole && r.kept && r.page === 0), `${cell}: a line of the held list cannot be brought whole into view inside the list's own box (it stays under the lines kept at its foot), or a kept line leaves the view meanwhile, or the page moved`, all);
                // THE SIGN, with the list at its top and then at its end
                await page.evaluate(() => void (document.querySelector("#lines").scrollTop = 0));
                const first = await edges(page, "#lines"), low = await lineAt(page, "bottom", "#lines"); // prettier-ignore
                await page.evaluate(() => { const lines = document.querySelector("#lines"); lines.scrollTop = lines.scrollHeight; }); // prettier-ignore
                const last = await edges(page, "#lines"), up = await lineAt(page, "top", "#lines"), ended = await drawnIn(page); // prettier-ignore
                ok(sameAs(ended, ["r-fills", "r-rests", "r-est", "r-fee"]) && Math.abs(last.at - at.pitch) <= 1 && last.at >= last.more - 1, `${cell}, the list scrolled to its end: it does not show its last four lines whole (Fills to, Rests at, You get, Fee), or it scrolls further than its lines (one line with its gap, ${at.pitch} px)`, { ended, at: last.at, more: last.more, pitch: at.pitch });
                const read = [first.top, first.bottom, first.bottom2, last.top, last.bottom, last.bottom2].every((v) => v !== null), plain = (light) => light !== null && Math.abs(light - first.panel) <= 3; // prettier-ignore
                ok(read && first.at === 0 && first.more > 8 && (scheme === "dark") === first.panel < 128, `${cell}: the walk's premise, a panel of that scheme and a list with more lines than are in view, read at its top and at its end`, { first, last });
                ok(read && [first.bottom, first.bottom2].every((v) => v <= first.panel - 5 && v >= first.panel - 70) && last.top <= last.panel - 5 && last.top >= last.panel - 70, `${cell}: the sign that a line is below is not the two rows of points over the first kept line, a shade darker than the panel (or nothing says that a line is above once the list is scrolled to its end)`, { first, last });
                ok(read && plain(first.top) && plain(last.bottom) && plain(last.bottom2), `${cell}: the edge where no more lines are is not painted as the panel is (the sign stays there)`, { first, last });
                ok(!!low.at && low.at.kept === 3 && (low.rows?.length ?? 0) >= 16 && low.rows.every(plain), `${cell}: the sign that a line is below lies over the line above the kept lines (a row of that line's box, where it has no letters, is not painted as the panel is)`, { panel: first.panel, low });
                ok(!!up.at && (up.rows?.length ?? 0) >= 16 && up.rows.every(plain), `${cell}, the list scrolled to its end: what says that a line is above lies over the first line whole in view (a row of that line's box, where it has no letters, is not painted as the panel is), or there is no such line`, { panel: first.panel, up });
                await page.close();
            }
            // A SURCHARGE'S LINE IS PART OF THE FEE AND IS SEEN WITH IT, NOTHING SCROLLED (the older rule, which stands beside
            // the one above). After a forced cover a market purchase pays over the fee: "of which surcharge" stands right
            // under "Fee" and is a line more than the list's places, so the list is held. THE LINES KEPT AT ITS FOOT ARE
            // THEN THREE: what is paid, the fee, and the surcharge right under the fee (closer to it than a line of its
            // own is); the others have the room that is left, from the list's first line on, and the rest are a scroll
            // away under the kept ones. Every line is reached inside the list's own box and the page does not move;
            // scrolled to its end the list shows its last lines whole and goes no further. The sign stands in the gap
            // over the first kept line, as above.
            for (const scheme of ["light", "dark"]) {
                const cell = `on a phone, the spot form, ${scheme}, a market purchase that pays a surcharge`, KEPT = ["r-est", "r-fee", "r-surcharge"]; // prettier-ignore
                const page = await typedOrder(`scheme=${scheme}&flags=network&margin=covered&form=spot`, { amount: "0.01" });
                await page.waitForFunction(() => !!document.querySelector("#form #r-surcharge"), null, { timeout: 10000 }).catch(() => null);
                await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
                const at = await stands(page), by = (id) => at.rows.find((r) => r.id === id) ?? { id, whole: false, says: "" }, ids = at.rows.map((r) => r.id), others = ids.filter((id) => !KEPT.includes(id)); // prettier-ignore
                ok(sameAs(ids.slice(-3), KEPT) && others.length >= 2 && at.held && at.room >= 4 && ids.length > at.room && at.scrolled === 0 && at.linesAt === 0 && at.wide <= 0, `${cell}: the walk's premise, a list that ends with You pay, Fee and the surcharge's line, held to fewer lines than it has (four or more), nothing scrolled`, { rows: ids, held: at.held, room: at.room, scrolled: at.scrolled, lines: at.linesAt });
                const wanted = [...others.slice(0, at.room - KEPT.length), ...KEPT], drawn = await drawnIn(page); // prettier-ignore
                ok(sameAs(drawn, wanted) && wanted.every((id) => by(id).whole) && /^You pay ?≈ [\d,.]+ USD$/.test(by("r-est").says) && /^Fee ?[\d,.]+ (USD|BTC)$/.test(by("r-fee").says) && /^of which surcharge ?[\d,.]+ (USD|BTC)$/.test(by("r-surcharge").says), `${cell}: the lines whole in view above the button, nothing scrolled, are not ${wanted.join(", ")} in that order, the last three saying their figures (what is paid, the fee and the surcharge under it are the last to leave)`, { drawn, whole: at.rows.filter((r) => r.whole).map((r) => r.id), est: by("r-est").says, fee: by("r-fee").says, surcharge: by("r-surcharge").says });
                ok(sameAs(at.rows.filter((r) => r.kept).map((r) => r.id), KEPT), `${cell}: the lines kept at the foot of the list are not what is paid, the fee and the surcharge's line`, at.rows.filter((r) => r.kept).map((r) => r.id));
                // (right under the fee: no further under it than a line of its own would stand, and not over it)
                const under = await page.evaluate(() => Math.round((document.querySelector("#form #r-surcharge").getBoundingClientRect().top - document.querySelector("#form #r-fee").getBoundingClientRect().bottom) * 10) / 10);
                ok(under >= 0 && under <= at.pitch - at.line, `${cell}: the surcharge's line does not stand right under the fee's line with nothing scrolled (${under} px under it; a line of its own stands ${tenthOf(at.pitch - at.line)} px under)`, { under, pitch: at.pitch, line: at.line });
                ok(at.rows.every((r) => r.cut.length === 0) && at.names.length === 0, `${cell}: a name or a figure of the list is cut`, { lines: at.rows.filter((r) => r.cut.length).map((r) => [r.id, r.cut]), names: at.names });
                const all = await reached(page);
                ok(all.length === at.rows.length && all.every((r) => r.whole && r.kept && r.page === 0), `${cell}: a line of the held list cannot be brought whole into view inside the list's own box (it stays under the lines kept at its foot), or a kept line leaves the view meanwhile, or the page moved`, all);
                // THE SIGN, with the list at its top and then at its end
                await page.evaluate(() => void (document.querySelector("#lines").scrollTop = 0));
                const first = await edges(page, "#lines"), low = await lineAt(page, "bottom", "#lines"); // prettier-ignore
                await page.evaluate(() => { const lines = document.querySelector("#lines"); lines.scrollTop = lines.scrollHeight; }); // prettier-ignore
                const last = await edges(page, "#lines"), up = await lineAt(page, "top", "#lines"), ended = await drawnIn(page); // prettier-ignore
                // NO LINE OF THE LIST'S PLACES IS LOST TO A GAP (the owner's, 23 Dec): the surcharge's line is one more than the
                // places, and stands closer under the fee than a line of its own; the list still shows as many whole lines
                // as it has places (all its lines but one), and takes the room of those places to the pixel, so that the
                // button stands where it stood before the surcharge came.
                const takes = await page.evaluate(() => { const lines = document.querySelector("#lines"); return Math.round((lines.getBoundingClientRect().height + (parseFloat(getComputedStyle(lines).marginBottom) || 0)) * 10) / 10; }); // prettier-ignore
                results.push(`SAYS  ${where}: ${cell}: the list has ${ids.length} lines and shows ${at.room} whole; it takes ${takes} px (its ${ids.length - 1} places take ${tenthOf(at.need + (ids.length - 5) * at.pitch)})`);
                ok(at.room === ids.length - 1 && Math.abs(takes - (at.need + (ids.length - 5) * at.pitch)) <= 0.6, `${cell}: the list does not show as many whole lines as it has places (${ids.length - 1}: a line is lost to the gap the surcharge's line does not take), or it does not take the room of its places to the pixel`, { rows: ids, room: at.room, takes, places: tenthOf(at.need + (ids.length - 5) * at.pitch) });
                // (how far its lines let it scroll: each line it has more than its room, with its gap)
                const far = (ids.length - at.room) * at.pitch;
                ok(sameAs(ended, ids.slice(-at.room)) && Math.abs(last.at - far) <= 1 && last.at >= last.more - 1, `${cell}, the list scrolled to its end: it does not show its last ${at.room} lines whole (${ids.slice(-at.room).join(", ")}), or it scrolls further than its lines (${tenthOf(far)} px)`, { ended, at: last.at, more: last.more, far });
                const read = [first.top, first.bottom, first.bottom2, last.top, last.bottom, last.bottom2].every((v) => v !== null), plain = (light) => light !== null && Math.abs(light - first.panel) <= 3; // prettier-ignore
                ok(read && first.at === 0 && first.more > 8 && (scheme === "dark") === first.panel < 128, `${cell}: the walk's premise, a panel of that scheme and a list with more lines than are in view, read at its top and at its end`, { first, last });
                ok(read && [first.bottom, first.bottom2].every((v) => v <= first.panel - 5 && v >= first.panel - 70) && last.top <= last.panel - 5 && last.top >= last.panel - 70, `${cell}: the sign that a line is below is not the two rows of points over the first kept line, a shade darker than the panel (or nothing says that a line is above once the list is scrolled to its end)`, { first, last });
                ok(read && plain(first.top) && plain(last.bottom) && plain(last.bottom2), `${cell}: the edge where no more lines are is not painted as the panel is (the sign stays there)`, { first, last });
                ok(!!low.at && low.at.kept === KEPT.length && (low.rows?.length ?? 0) >= 16 && low.rows.every(plain), `${cell}: the sign that a line is below lies over the line above the kept lines (a row of that line's box, where it has no letters, is not painted as the panel is)`, { panel: first.panel, low });
                ok(!!up.at && (up.rows?.length ?? 0) >= 16 && up.rows.every(plain), `${cell}, the list scrolled to its end: what says that a line is above lies over the first line whole in view (a row of that line's box, where it has no letters, is not painted as the panel is), or there is no such line`, { panel: first.panel, up });
                await page.close();
            }
            // A WINDOW LOWER THAN THE FORM: the button is in view all the same, and the form scrolls under it. (560 high; the
            // margin form 500: in a window 560 high its lines are held to the lines there is room for, and it ends at the
            // window's foot.)
            for (const [form, high] of [["spot", 560], ["margin", 500]]) {
                const page = await typedOrder(`flags=network&margin=none&form=${form}`, { high }), go = await seen(page, "#go"); // prettier-ignore
                ok(go.formUnder > 0, `on a phone, the ${form} form in a window ${high} high: the walk's premise, a form that ends under the window's foot`, go);
                await inView(page, `on a phone, the ${form} form in a window ${high} high (lower than the form)`);
                await page.close();
            }
        }

        // ---- "head": ON A PHONE "MARGIN LEVEL" AND "LIQ. PRICE" SHARE ONE LINE OF THE MARGIN FORM'S HEAD (the owner's
        // choice of 23 Dec: it is what gives the order's lines their fourth line of room at 402x670). TWO PAIRS, each its
        // name and then its figure: the first begins at the head's left edge, the second ends at its right edge, 12 px
        // or more between the two; nothing of either is cut and their type is the head's own. Walked with nothing owed
        // (two dashes) and with a loan standing (a figure in all five places of the head, the level with its bar),
        // light and dark. The level's row is pressed over 44 px there, and a press where it is drawn opens its guide.
        // WHERE THE TWO DO NOT FIT ONE LINE THEY ARE TWO, name left and figure right as every line of the head, nothing
        // cut, the same type: a level that does not hold, which says so in words; and, the loan standing, every window
        // from this one down to 300 wide: at each width the two are one line or two by whether they fit with 12 px
        // between them, and whole either way; back at this width they are one line again.
        // IN A SHORT PHONE WINDOW (lower than 730 px: 402x670, the exchange's frame under Home's bar) THE HEAD OPENS CLOSED,
        // to that line alone: the head stands 44 px high, the two lines at its middle (one line where the two fit it
        // beside the head's own press, else two), what is borrowed and the balance not drawn. THE HEAD'S OWN PRESS stands
        // at the line's right end, drawn as a fold's chevron, and IS THE WHOLE OF THE CLOSED HEAD AND NOTHING OUTSIDE IT:
        // every point of the head's 44 px is that press's or the margin level's row's, and no point over, under or beside
        // the head is either's. THE MARGIN LEVEL'S ROW KEEPS ITS OWN PRESS, 44 px to a finger, inside the head and over
        // the head's press, never under it: pressed where it is drawn it opens its guide and the head stays closed.
        // Pressed where it is drawn the head's press opens what is borrowed (with its rate) and the balance's two lines
        // IN PLACE, under the line, the line and the press where they were; pressed again it closes them. It says
        // whether it is open and names what it opens; reached and pressed with the keys, the focus stays on it. NOTHING
        // IS KEPT: the page loaded again opens closed. In a window that is not short (390x844) the head is as it was:
        // no press, its five lines.
        // WITH NOTHING OWED A SHORT WINDOW'S HEAD IS THE BALANCE ALONE, the same 44 px: its name and what the account holds,
        // whole, clear of the head's last 44 px. IT HAS NO PRESS: nothing in it is one, and the keys pass it by. (How
        // the balance stands in it width by width, and a loan opened and paid back there by presses: the sample
        // walk's, e2e/ex-mock.mjs.)
        if (part("head") && narrow) {
            // (CHEVRON: what the chevron of the head's own press takes of a line the two share, with the gap before it; STRIP: where
            // they are two lines, the lines end that far before the head's right edge, and the strip is the head's press)
            const BETWEEN = 12, CHEVRON = 18, STRIP = 44; // prettier-ignore
            const short = height < 730;
            const headOf = (page) =>
                page.evaluate(async ([CHEVRON, STRIP]) => {
                    await new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)));
                    const tenth = (v) => Math.round(v * 10) / 10, head = document.querySelector("#mhead"), cs = getComputedStyle(head), hb = head.getBoundingClientRect(); // prettier-ignore
                    const inner = { left: hb.left + parseFloat(cs.borderLeftWidth) + parseFloat(cs.paddingLeft), right: hb.right - parseFloat(cs.borderRightWidth) - parseFloat(cs.paddingRight) };
                    const press = !!head.querySelector(":scope > #mfold");
                    // (the lines that are drawn: a closed head has two)
                    const lines = [...head.querySelectorAll(":scope > div:not(.mbal), :scope > .lvrow, :scope > .mbal > div")].filter((line) => line.getBoundingClientRect().height > 0).map((line) => {
                        // (a line's name: its words, with the sign beside them; what it says: all that stands after the name)
                        const b = line.getBoundingClientRect(), name = line.children[0], words = document.createRange(), rest = document.createRange(); // prettier-ignore
                        words.selectNodeContents(name);
                        rest.setStartAfter(name);
                        rest.setEndAfter(line.lastChild);
                        const n = name.textContent ? words.getBoundingClientRect() : null, f = rest.getBoundingClientRect(), figure = line.querySelector(".lvl > b, .liq > b, [data-owed], .dim, .of"); // prettier-ignore
                        return {
                            name: name.textContent, says: line.children[1].textContent.replace(/\s+/g, " ").trim(), top: tenth(b.top), bottom: tenth(b.bottom), left: tenth(b.left), right: tenth(b.right),
                            nameLeft: n && tenth(n.left), nameRight: n && tenth(n.right), figLeft: tenth(f.left), figRight: tenth(f.right),
                            // (what the line's pieces take, side by side with nothing between them: as measured, not rounded)
                            take: [...line.children].reduce((sum, piece) => sum + piece.getBoundingClientRect().width, 0),
                            cut: line.scrollWidth > line.clientWidth || name.scrollWidth > name.clientWidth, type: [getComputedStyle(name).fontSize, getComputedStyle(figure ?? name).fontSize],
                        };
                    });
                    const bar = head.querySelector(".lvl .lb")?.getBoundingClientRect() ?? null;
                    // (`right`: where the two lines of the level and the liq. price end: the head's right edge; in a head with its own press,
                    // where the chevron begins with the gap before it (the two on one line), or the press's strip (two lines). `room`: what one
                    // line has for the two.)
                    const level = lines.find((line) => line.name === "Margin level"), liq = lines.find((line) => line.name === "Liq. price"), shared = !!level && !!liq && Math.abs(level.top - liq.top) <= 0.5; // prettier-ignore
                    const right = !press ? inner.right : shared ? inner.right - CHEVRON : hb.right - STRIP;
                    return { wide: innerWidth, left: tenth(inner.left), right: tenth(right), room: inner.right - inner.left - (press ? CHEVRON : 0), type: cs.fontSize, lines, bar: bar && tenth(bar.width), words: head.querySelector(".lvrow .tag, #mlevel .tag")?.textContent ?? null, fold: head.getAttribute("data-fold"), box: { top: tenth(hb.top), bottom: tenth(hb.bottom), high: tenth(hb.height) }, edge: tenth(hb.right) };
                }, [CHEVRON, STRIP]);
            const lineOf = (at, name) => at.lines.find((line) => line.name === name) ?? null;
            /** The two lines as they stand: on one line or on two, and what is not as it should be then (nothing: sound). */
            const standing = (at) => {
                const level = lineOf(at, "Margin level"), liq = lineOf(at, "Liq. price"), near = (x, y) => Math.abs(x - y) <= 0.5, wrong = []; // prettier-ignore
                if (!level || !liq || at.lines.length !== (at.fold === "closed" ? 2 : 5)) return { one: false, fits: false, wrong: [`the head has not its lines (${at.fold === "closed" ? "closed: Margin level and Liq. price alone" : "five, Margin level and Liq. price among them"})`] };
                const one = near(level.top, liq.top), fits = level.take + liq.take + BETWEEN <= at.room; // prettier-ignore
                for (const line of [level, liq]) {
                    if (line.cut || line.nameLeft < line.left - 0.5 || line.figRight > line.right + 0.5 || line.figRight > at.right + 0.5 || line.nameLeft < at.left - 0.5) wrong.push(`${line.name}: cut, or not whole within its line and the head`);
                    if (line.figLeft < line.nameRight - 0.5) wrong.push(`${line.name}: its figure stands over its name`);
                    if (line.type[0] !== at.type || line.type[1] !== at.type) wrong.push(`${line.name}: its type (${line.type.join(", ")}) is not the head's (${at.type})`);
                }
                if (one) {
                    if (!near(level.bottom, liq.bottom)) wrong.push("the two are not one line: one is higher than the other");
                    if (!near(level.nameLeft, at.left)) wrong.push("the first pair does not begin at the head's left edge");
                    if (!near(liq.figRight, at.right)) wrong.push("the second pair does not end at the head's right edge (in a short window: where the chevron of the head's own press begins, with the gap before it)");
                    for (const line of [level, liq]) if (line.figLeft - line.nameRight > 10) wrong.push(`${line.name}: its figure does not stand next after its name (${tenthOf(line.figLeft - line.nameRight)} px after it)`);
                    if (liq.nameLeft - level.figRight < BETWEEN - 0.5) wrong.push(`the two pairs are ${tenthOf(liq.nameLeft - level.figRight)} px apart: under ${BETWEEN}`);
                } else {
                    if (liq.top < level.bottom - 0.5) wrong.push("the two are neither one line nor one under the other");
                    for (const line of [level, liq]) if (!near(line.nameLeft, at.left) || !near(line.figRight, at.right)) wrong.push(`${line.name}: on a line of its own its name is not at the head's left edge, or its figure does not end at the right edge (in a short window: ${STRIP} px before the head's edge, where the strip of the head's own press begins)`);
                }
                return { one, fits, wrong };
            };
            const brief = (at) => ({ wide: at.wide, head: [at.left, at.right], fold: at.fold, lines: at.lines.filter((line) => line.name === "Margin level" || line.name === "Liq. price").map((line) => ({ ...line, take: tenthOf(line.take) })), bar: at.bar });
            /**
             * THE CLOSED HEAD AND ITS TWO PRESSES, read point by point: the head's box; what the head's own press says of
             * itself; of the points of the head's box (a row of them every 4 px across, at seven heights from its top to
             * its foot), whose press each is: the head's own, the margin level's row's, or neither; and of the points
             * just outside the box (3 px over it, under it and beside it), how many are either's. `own`: what is the head's
             * own press around its chevron, the chevron's place being 16 px before the head's right edge at its middle:
             * how far from the head's right edge leftward (`strip`), and how high at the chevron (`high`).
             */
            const pressesOf = (page) =>
                page.evaluate(() => {
                    const tenth = (v) => Math.round(v * 10) / 10, head = document.querySelector("#mhead"), b = head.getBoundingClientRect(), press = head.querySelector("#mfold"), row = head.querySelector(".lvrow"); // prettier-ignore
                    const whose = (x, y) => { const on = document.elementFromPoint(x, y); return on && press && press.contains(on) ? "head" : on && row && row.contains(on) ? "level" : "neither"; }; // prettier-ignore
                    const inside = { head: 0, level: 0, neither: 0 }, outside = { head: 0, level: 0, neither: 0 }, xs = [], level = { left: Infinity, right: -Infinity }; // prettier-ignore
                    for (let x = b.left + 2; x <= b.right - 2; x += 4) xs.push(x);
                    // (the head's corners are round, 8 px: a point beside the curve is not the head's, and is not asked)
                    for (const y of [b.top + 1, b.top + 8, b.top + 15, b.top + b.height / 2, b.bottom - 15, b.bottom - 8, b.bottom - 1])
                        for (const x of xs) {
                            if ((y < b.top + 8 || y > b.bottom - 8) && (x < b.left + 8 || x > b.right - 8)) continue;
                            const is = whose(x, y);
                            inside[is]++;
                            if (is === "level") (level.left = Math.min(level.left, x)), (level.right = Math.max(level.right, x));
                        }
                    for (const x of xs) for (const y of [b.top - 3, b.bottom + 3]) outside[whose(x, y)]++;
                    for (const y of [b.top + 4, b.top + b.height / 2, b.bottom - 4]) for (const x of [b.left - 3, b.right + 3]) outside[whose(x, y)]++;
                    const controls = (press?.getAttribute("aria-controls") ?? "").split(" ").filter(Boolean), r = row?.getBoundingClientRect() ?? null, p = press?.getBoundingClientRect() ?? null; // prettier-ignore
                    const own = { strip: 0, high: 0 };
                    while (own.strip < 400 && whose(b.right - 1 - own.strip, b.top + b.height / 2) === "head") own.strip++;
                    for (let y = b.top + 0.5; y < b.bottom; y += 1) if (whose(b.right - 16, y) === "head") own.high++;
                    return {
                        own,
                        fold: head.getAttribute("data-fold"), box: { top: tenth(b.top), bottom: tenth(b.bottom), high: tenth(b.height), wide: tenth(b.width) },
                        press: press && { tag: press.tagName.toLowerCase(), expanded: press.getAttribute("aria-expanded"), says: press.getAttribute("aria-label"), drawn: p && [tenth(p.left), tenth(p.top), tenth(p.right), tenth(p.bottom)], controls: controls.map((id) => { const e = document.getElementById(id); return { id, there: !!e, hidden: !!e && e.hidden, high: e ? tenth(e.getBoundingClientRect().height) : null }; }) },
                        inside, outside, level: row && r ? { drawn: [tenth(r.left), tenth(r.right)], pressed: [tenth(level.left), tenth(level.right)] } : null,
                        focus: document.activeElement?.id || document.activeElement?.tagName,
                    };
                });
            /** The head's own press, pressed where its chevron is drawn (16 px before the head's right edge, at its middle), in view and on top there; waited for: the head saying it is open, or closed. */
            const pressHead = async (page, to) => {
                await page.locator("#mhead #mfold").scrollIntoViewIfNeeded();
                const at = await page.evaluate(() => {
                    const press = document.querySelector("#mhead #mfold"), b = press?.getBoundingClientRect(); // prettier-ignore
                    if (!b) return null;
                    const x = b.right - 16, y = b.top + b.height / 2, on = document.elementFromPoint(x, y); // prettier-ignore
                    return { x, y, own: !!on && press.contains(on), top: Math.round(b.top), under: Math.round(b.bottom - innerHeight) };
                });
                ok(!!at && at.own && at.top >= 0 && at.under <= 0, "the head's own press is pressed at its chevron but is not in view there, on top", at);
                if (at) await page.mouse.click(at.x, at.y);
                return page.waitForSelector(`#mhead[data-fold="${to}"]`, { timeout: 5000 }).then(() => true, () => false); // prettier-ignore
            };
            if (short) {
                for (const [state, scheme] of [["long", "light"], ["long", "dark"], ["risk", "light"], ["edge", "light"]]) {
                    const cell = `on a phone, in a short window, the margin form's head, ${scheme}, ${state === "long" ? "a loan standing, the level a figure" : `a level that says words (${state})`}`;
                    const page = await fresh(`scheme=${scheme}&flags=network&margin=${state}&form=margin`);
                    await page.waitForSelector("#mhead #mlevel");
                    // AS IT OPENS: closed, 44 px high, its line of the margin level and the liq. price alone
                    const at = await headOf(page), is = standing(at), shut = await pressesOf(page); // prettier-ignore
                    results.push(`SAYS  ${where}: ${cell}: closed, ${shut.box.high} px high; Margin level and Liq. price ${is.one ? "share one line" : "are two lines"} (the two take ${tenthOf((lineOf(at, "Margin level")?.take ?? 0) + (lineOf(at, "Liq. price")?.take ?? 0))} px, the line has ${tenthOf(at.room)}); the head's press ${shut.inside.head} of ${shut.inside.head + shut.inside.level + shut.inside.neither} points of the head, the level's row ${shut.inside.level}; at its chevron the head's press is ${shut.own.strip} px wide and ${shut.own.high} high`);
                    ok(shut.fold === "closed" && Math.abs(shut.box.high - 44) <= 0.5, `${cell}: the head does not open closed, or closed it does not stand 44 px high`, { fold: shut.fold, box: shut.box });
                    ok(at.lines.length === 2 && is.wrong.length === 0 && is.one === is.fits, `${cell}: the closed head does not show its line of the margin level and the liq. price alone, whole, one line where the two fit it beside the press and two where they do not`, { wrong: is.wrong, one: is.one, fits: is.fits, lines: at.lines.map((l) => [l.name, l.says]), ...brief(at) });
                    ok(at.lines.every((l) => l.top >= shut.box.top - 0.5 && l.bottom <= shut.box.bottom + 0.5) && Math.abs((Math.min(...at.lines.map((l) => l.top)) + Math.max(...at.lines.map((l) => l.bottom))) / 2 - (shut.box.top + shut.box.bottom) / 2) <= 1, `${cell}: the closed head's line does not stand within the head, at its middle`, { box: shut.box, lines: at.lines.map((l) => [l.name, l.top, l.bottom]) });
                    // THE HEAD'S OWN PRESS: says it is closed and names what it opens, which is there and not drawn
                    ok(!!shut.press && shut.press.tag === "button" && shut.press.expanded === "false" && shut.press.controls.length === 2 && shut.press.controls.every((c) => c.there && c.hidden && c.high === 0) && /^Borrowed and /.test(shut.press.says ?? ""), `${cell}: the head has no press of its own that says it is closed and names the lines it opens (what is borrowed, the balance), there and not drawn`, shut.press);
                    // ITS PRESS IS THE WHOLE OF THE CLOSED HEAD AND NOTHING OUTSIDE IT; the level's row's lies inside the head too
                    ok(shut.inside.neither === 0 && shut.inside.head > 0 && shut.outside.head === 0 && shut.outside.level === 0, `${cell}: a point of the closed head is neither the head's press nor the margin level's row's, or a point outside the head is one of theirs (the press does not lie wholly inside the head)`, { inside: shut.inside, outside: shut.outside, box: shut.box });
                    // (its own box is the head's box; and around its chevron it is the head's press 44 px each way, the level's row not over it)
                    ok(!!shut.press && Math.abs(shut.press.drawn[1] - shut.box.top) <= 0.5 && Math.abs(shut.press.drawn[3] - shut.box.bottom) <= 0.5 && Math.abs(shut.press.drawn[2] - shut.press.drawn[0] - shut.box.wide) <= 0.5 && shut.own.strip >= STRIP && shut.own.high >= 43, `${cell}: the head's own press is not the head's box, 44 px high from edge to edge, or around its chevron it is not the head's press ${STRIP} px wide and 44 high (the margin level's row lies over it there)`, { press: shut.press?.drawn, box: shut.box, own: shut.own });
                    ok(shut.inside.level > 0 && !!shut.level && shut.level.pressed[1] - shut.level.pressed[0] >= 40, `${cell}: the margin level's row has no press of its own on the closed head, 44 px wide at least`, { inside: shut.inside, level: shut.level });
                    {
                        // (44 px to a finger, on top at its own middle: not under the head's press)
                        const row = { wide: await page.evaluate(() => Math.round(document.querySelector("#mhead .lvrow")?.getBoundingClientRect().width ?? 0)), high: await pressHigh(page, "#mhead .lvrow") };
                        ok(row.wide >= 44 && row.high >= 43 && row.high <= 45, `${cell}: the margin level's row is not pressed over the head's 44 px (and no more), on top at its own middle`, row);
                        // (pressed only where it is on top at its own middle: a row that lies under the head's press is said above, and is not pressed)
                        if (row.high > 0) await tap(page, "#mhead .lvrow");
                        const guide = row.high > 0 && (await page.waitForFunction(() => !!document.querySelector("#lguide")?.open, null, { timeout: 5000 }).then(() => true, () => false)); // prettier-ignore
                        ok(guide && (await page.getAttribute("#mhead", "data-fold")) === "closed", `${cell}: a press on the margin level's row, where it is drawn, does not open its guide, or opens the head`);
                        await page.keyboard.press("Escape");
                        await page.waitForFunction(() => !document.querySelector("#lguide"), null, { timeout: 5000 }).catch(() => null);
                    }
                    // (and it takes nothing of the rows over and under the head: each press there is its own over its whole height)
                    const beside = await page.evaluate(() => [...document.querySelectorAll("#form .modes button, #form .sides button, #form .types button")].map((k) => { const b = k.getBoundingClientRect(), own = (y) => { const top = document.elementFromPoint(b.left + b.width / 2, y); return !!top && k.contains(top); }; return { says: k.textContent, high: Math.round(b.height), own: own(b.top + 1) && own(b.bottom - 1) }; })); // prettier-ignore
                    ok(beside.length >= 6 && beside.every((k) => k.high >= 44 && k.own), `${cell}: a press of the rows over and under the head is not pressed over its whole height (a press of the head lies on it)`, beside);
                    // PRESSED WHERE IT IS DRAWN: the three lines open in place under the line, which stays where it was
                    const opened = await pressHead(page, "open"), open = await headOf(page), now = await pressesOf(page), again = standing(open); // prettier-ignore
                    const under = ["Borrowed", "Collateral"].map((name) => lineOf(open, name)), bar = [lineOf(at, "Margin level"), lineOf(open, "Margin level"), lineOf(at, "Liq. price"), lineOf(open, "Liq. price")]; // prettier-ignore
                    ok(opened && now.press?.expanded === "true" && now.press.controls.every((c) => c.there && !c.hidden && c.high > 0) && open.lines.length === 5 && under.every((line) => !!line), `${cell}: a press on the head's press, where it is drawn, does not open what is borrowed and the balance's two lines, or the press does not say that it is open`, { opened, press: now.press, lines: open.lines.map((l) => [l.name, l.says]) });
                    ok(bar.every((line) => !!line) && bar[0].top === bar[1].top && bar[2].top === bar[3].top && under.every((line) => !!line && line.top >= Math.max(bar[1].bottom, bar[3].bottom) - 0.5) && Math.abs(now.box.top - shut.box.top) <= 0.5 && again.wrong.length === 0 && again.one === is.one, `${cell}: opened, the lines are not in place under the line of the margin level and the liq. price, or that line has moved or stands otherwise than it did closed`, { closed: brief(at), open: brief(open), under, wrong: again.wrong });
                    ok(/^[\d,.]+ USD @ [\d.]+% APR$/.test(under[0]?.says ?? "") && open.lines.filter((l) => /BTC$|USD$/.test(l.says) && !/APR/.test(l.says)).length === 2, `${cell}: opened, the head does not say what is borrowed with its rate and the balance's two tokens`, open.lines.map((l) => [l.name, l.says]));
                    ok(open.lines.every((l) => !l.cut) && now.outside.head === 0 && now.outside.level === 0, `${cell}: opened, a line of the head is cut, or a press of the head lies outside it`, { lines: open.lines.filter((l) => l.cut), outside: now.outside });
                    // PRESSED AGAIN AT THE SAME PLACE: closed again, 44 px
                    const closed = await pressHead(page, "closed"), back = await pressesOf(page); // prettier-ignore
                    ok(closed && back.press?.expanded === "false" && Math.abs(back.box.high - 44) <= 0.5 && back.press.controls.every((c) => c.hidden && c.high === 0) && JSON.stringify(back.press.drawn) === JSON.stringify(shut.press?.drawn), `${cell}: pressed again where it stands, the head's press does not close the head to its 44 px again, or it had moved`, { closed, back: back.press, was: shut.press, box: back.box });
                    // WITH THE KEYS: reached from the amount, back through the form; Enter opens and closes; the focus stays on it
                    await tap(page, "#form #amount");
                    let reached = false;
                    for (let n = 0; n < 14 && !reached; n++) {
                        await page.keyboard.press(`Shift+${TAB}`);
                        reached = await page.evaluate(() => document.activeElement?.id === "mfold");
                    }
                    const turn = async (to) => {
                        await page.keyboard.press("Enter");
                        await page.waitForSelector(`#mhead[data-fold="${to}"]`, { timeout: 5000 }).catch(() => null);
                        return pressesOf(page);
                    };
                    const keyed = [await turn("open"), await turn("closed")];
                    ok(reached && keyed[0].press?.expanded === "true" && keyed[0].focus === "mfold" && keyed[0].press.controls.every((c) => !c.hidden) && keyed[1].press?.expanded === "false" && keyed[1].focus === "mfold" && keyed[1].press.controls.every((c) => c.hidden), `${cell}: reached with the keys and pressed with them, the head's press does not open the lines it names with the focus staying on it, or does not close them again the same way`, { reached, open: { press: keyed[0].press, focus: keyed[0].focus }, closed: { press: keyed[1].press, focus: keyed[1].focus } });
                    // NOTHING IS KEPT: opened, and the page loaded again, the head opens closed
                    await pressHead(page, "open");
                    await page.reload();
                    await page.waitForSelector("#form #mhead");
                    ok((await page.getAttribute("#mhead", "data-fold")) === "closed" && (await page.getAttribute("#mfold", "aria-expanded")) === "false", `${cell}: opened and the page loaded again, the head does not open closed (what was opened is kept somewhere)`);
                    await page.close();
                }
                // WITH NOTHING OWED THE HEAD IS THE BALANCE ALONE, AND HAS NO PRESS
                for (const scheme of ["light", "dark"]) {
                    const cell = `on a phone, in a short window, the margin form's head, ${scheme}, nothing owed`;
                    const page = await fresh(`scheme=${scheme}&flags=network&margin=none&form=margin`);
                    await page.waitForSelector("#mhead #mcoll .tok");
                    const at = await headOf(page), shut = await pressesOf(page), drawn = await page.evaluate(() => [...document.querySelectorAll("#mhead > *")].filter((e) => e.getBoundingClientRect().height > 0).map((e) => e.id)); // prettier-ignore
                    results.push(`SAYS  ${where}: ${cell}: the balance alone, ${shut.box.high} px high (${at.lines.map((l) => `${l.name} ${l.says}`).join("; ")}), nothing in it a press`);
                    ok(shut.fold === null && Math.abs(shut.box.high - 44) <= 0.5 && drawn.join() === "mcoll" && at.lines.length === 1 && at.lines[0].name === "Margin balance" && /^[\d,.]+ USD$/.test(at.lines[0].says) && !at.lines[0].cut, `${cell}: the head is not the balance alone, 44 px high: its name and what the account holds, whole, and no line that would say a dash`, { fold: shut.fold, box: shut.box, drawn, lines: at.lines.map((l) => [l.name, l.says, l.cut]) });
                    ok(at.lines.every((l) => l.top >= shut.box.top - 0.5 && l.bottom <= shut.box.bottom + 0.5 && l.nameLeft >= at.left - 0.5 && l.figRight <= at.edge - STRIP + 0.5) && Math.abs((Math.min(...at.lines.map((l) => l.top)) + Math.max(...at.lines.map((l) => l.bottom))) / 2 - (shut.box.top + shut.box.bottom) / 2) <= 1, `${cell}: the balance does not stand within the head, at its middle, clear of the head's last ${STRIP} px (the room of a loan's chevron, which stays empty)`, { box: shut.box, lines: at.lines.map((l) => [l.name, l.top, l.bottom, l.nameLeft, l.figRight]) });
                    // NO PRESS: nothing in the head is a press, takes the focus, or says of itself that it opens something
                    const presses = await page.evaluate(() => [...document.querySelectorAll("#mhead *")].filter((e) => e.tabIndex >= 0 || e.matches("button, a, [role], [aria-expanded], [aria-controls]")).map((e) => e.id || e.tagName.toLowerCase()));
                    ok(presses.length === 0, `${cell}: something in the head is a press, takes the focus, or says that it opens something`, presses);
                    // WITH THE KEYS: back from the amount through the form, past where the head stands, to Spot / Margin: nothing of the head takes the focus
                    await tap(page, "#form #amount");
                    const passed = [];
                    for (let n = 0; n < 14 && !passed.includes("in the head") && !passed.includes("Spot / Margin"); n++) {
                        await page.keyboard.press(`Shift+${TAB}`);
                        passed.push(await page.evaluate(() => { const on = document.activeElement; return on?.closest("#mhead") ? "in the head" : on?.closest("#form .modes") ? "Spot / Margin" : on?.id || on?.textContent?.trim().slice(0, 16) || on?.tagName; })); // prettier-ignore
                    }
                    ok(passed.at(-1) === "Spot / Margin", `${cell}: back through the form with the keys, the focus stops in the head, or does not come to Spot / Margin over it`, passed);
                    await page.close();
                }
            }
            /** A page of the margin form whose head shows its five lines: in a short window the head's own press is pressed first. */
            const withHead = async (query, level = true) => {
                const page = await fresh(query);
                if (level) await page.waitForSelector("#mhead #mlevel");
                if (short) await pressHead(page, "open");
                else ok((await page.getAttribute("#mhead", "data-fold")) === null && (await page.locator("#mfold").count()) === 0, `on a phone, in a window ${height} high (not short), the margin form's head: it has a press of its own, or folds (the head stands open as it did)`, query);
                return page;
            };
            for (const scheme of ["light", "dark"]) {
                // NOTHING OWED: two dashes, one line (in a window that is not short: a short one's head is then the balance alone, above)
                if (!short) {
                    const page = await withHead(`scheme=${scheme}&flags=network&margin=none&form=margin`, false);
                    const at = await headOf(page), is = standing(at); // prettier-ignore
                    ok(at.lines.length === 5 && ["Borrowed", "Margin level", "Liq. price"].every((name) => lineOf(at, name)?.says === "—"), `on a phone, the margin form's head, ${scheme}, nothing owed: the walk's premise, a head whose three lines of a loan say a dash`, at.lines.map((l) => [l.name, l.says]));
                    ok(is.one && is.wrong.length === 0, `on a phone, the margin form's head, ${scheme}, nothing owed: "Margin level" and "Liq. price" do not share one line, two pairs, each its name and then its dash, the first from the left edge, the second ending at the right edge`, { wrong: is.wrong, ...brief(at) });
                    await page.close();
                }
                // A LOAN STANDING: a figure in all five places, the level with its bar
                const page = await withHead(`scheme=${scheme}&flags=network&margin=long&form=margin`);
                const at = await headOf(page), is = standing(at); // prettier-ignore
                ok(at.lines.length === 5 && at.lines.every((l) => /\d/.test(l.says)) && /^[\d.]+x$/.test(lineOf(at, "Margin level")?.says ?? "") && /^≈ [\d,.]+$/.test(lineOf(at, "Liq. price")?.says ?? "") && at.bar > 0 && at.words === null, `on a phone, the margin form's head, ${scheme}, a loan standing: the walk's premise, a figure in all five places of the head, the level a figure with its bar and no words`, { lines: at.lines.map((l) => [l.name, l.says]), bar: at.bar, words: at.words });
                // (one line where the two fit it: in a short window the head's own press stands at the line's end and takes its width of it)
                ok(is.one === is.fits && (short || is.one) && is.wrong.length === 0, `on a phone, the margin form's head, ${scheme}, a loan standing: "Margin level" and "Liq. price" do not share one line where they fit it, two pairs, each its name and then its figure, the first from the left edge, the second ending at the right edge, ${BETWEEN} px or more between them, nothing cut, in the head's own type`, { one: is.one, fits: is.fits, wrong: is.wrong, ...brief(at) });
                // THE LEVEL'S ROW: 44 px high to a finger, and a press where it is drawn opens its guide
                const row = { wide: await page.evaluate(() => Math.round(document.querySelector("#mhead .lvrow")?.getBoundingClientRect().width ?? 0)), high: await pressHigh(page, "#mhead .lvrow") };
                ok(row.wide >= 44 && row.high >= 43, `on a phone, the margin form's head, ${scheme}, a loan standing: the margin level's row is not 44 px to a finger, each way, on the line it shares`, row);
                // (and it takes nothing of the row of the kinds of order under the head: each of those is its own over its whole height)
                const kinds = await page.evaluate(() => [...document.querySelectorAll("#form .types button")].map((k) => { const b = k.getBoundingClientRect(), own = (y) => { const top = document.elementFromPoint(b.left + b.width / 2, y); return !!top && k.contains(top); }; return { says: k.textContent, high: Math.round(b.height), own: own(b.top + 1) && own(b.bottom - 1) }; })); // prettier-ignore
                ok(kinds.length >= 2 && kinds.every((k) => k.high >= 44 && k.own), `on a phone, the margin form's head, ${scheme}, a loan standing: a kind of order under the head is not pressed over its whole height (the margin level's row lies on it)`, kinds);
                if (row.high > 0) {
                    await tap(page, "#mhead .lvrow");
                    const opened = await page.waitForFunction(() => !!document.querySelector("#lguide")?.open, null, { timeout: 5000 }).then(() => true, () => false); // prettier-ignore
                    ok(opened, `on a phone, the margin form's head, ${scheme}, a loan standing: a press on the margin level's row, on the line it shares, does not open its guide`);
                }
                await page.close();
            }
            // A LEVEL THAT DOES NOT HOLD SAYS SO IN WORDS, and the two do not fit one line: two lines, whole
            for (const [state, words] of [["risk", "▲ Near liq. price"], ["edge", "Under 1.25x"]]) {
                const page = await withHead(`flags=network&margin=${state}&form=margin`);
                const at = await headOf(page), is = standing(at); // prettier-ignore
                ok(at.words === words && !is.fits, `on a phone, the margin form's head, a level that says "${words}": the walk's premise, a head that says so, whose last two lines do not fit one line with ${BETWEEN} px between them`, { words: at.words, ...brief(at) });
                ok(!is.one && is.wrong.length === 0, `on a phone, the margin form's head, a level that says "${words}": the two lines that do not fit one are not two lines, name left and figure right, nothing cut, in the head's own type`, { wrong: is.wrong, ...brief(at) });
                await page.close();
            }
            // EVERY NARROWER WINDOW DOWN TO 300, the loan standing: one line or two by whether the two fit, whole either way
            // (in a short window from 480 wide, where the two fit beside the head's press whatever the letters' widths: the head closed, as it opens)
            const page = await fresh("flags=network&margin=long&form=margin"), from = short ? 480 : width; // prettier-ignore
            await page.waitForSelector("#mhead #mlevel");
            const swept = [];
            for (let wide = from; wide >= 300; wide -= 2) {
                await page.setViewportSize({ width: wide, height });
                const at = await headOf(page);
                swept.push({ wide, at, ...standing(at) });
            }
            await page.setViewportSize({ width: from, height });
            const back = await headOf(page), again = standing(back); // prettier-ignore
            const astray = swept.filter((w) => w.at.wide !== w.wide || w.one !== w.fits || w.wrong.length > 0 || (short && Math.abs(w.at.box.high - 44) > 0.5));
            ok(swept[0].one && !swept[swept.length - 1].one, `on a phone, the margin form's head, a loan standing, the window made narrower: the walk's premise, one line at ${from} wide and two at ${swept[swept.length - 1].wide}`, swept.filter((w, i) => i === 0 || i === swept.length - 1).map((w) => ({ wide: w.wide, one: w.one, fits: w.fits })));
            ok(astray.length === 0, `on a phone, the margin form's head, a loan standing, in every window from ${from} down to 300 wide: at some width the two lines are not one line where they fit with ${BETWEEN} px between them and two where they do not, or are not whole there${short ? ", or the closed head is not 44 px high" : ""}`, astray.slice(0, 4).map((w) => ({ wide: w.wide, one: w.one, fits: w.fits, wrong: w.wrong, box: w.at.box, ...brief(w.at) })));
            // (never smaller type: the head's own type is one and the same at every width, where the two share a line and where they do not)
            const types = [...new Set(swept.map((w) => w.at.type))];
            ok(types.length === 1, `on a phone, the margin form's head, a loan standing, in every window from ${from} down to 300 wide: the head's type is not the same where its last two lines share one and where they do not`, types);
            ok(again.one && again.wrong.length === 0, `on a phone, the margin form's head, a loan standing: back in a window ${from} wide the two do not share one line again`, { wrong: again.wrong, ...brief(back) });
            await page.close();
        }

        // ---- "price": ON A PHONE THE PRICE'S LABEL STANDS INSIDE ITS BOX, AT THE LEFT (the owner's, 23 Dec), in both forms,
        // at every phone width: the label once, in the box, beginning where the box's own room begins and at its middle;
        // then the figure, written from the right; then the token, ending where the box's room ends. The field is its
        // box alone: no line stands over it (the label's own line went to the order's lines). Nothing of the three is
        // cut, with a price of six digits before the point typed; a press on the label is a press in the field. THE
        // AMOUNT AND THE TOTAL KEEP THEIR LABELS OVER THEIR BOXES. So in every window from this one down to 300 wide.
        // The mock-up's stop, whose label is long ("When the price reaches"): inside its box the same, whole. IN A WIDE
        // WINDOW the label stands over the box, as every label of the form.
        if (part("price") && (narrow || !keptOnly)) {
            const fieldOf = (page) =>
                page.evaluate(async () => {
                    await new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)));
                    const tenth = (v) => Math.round(v * 10) / 10, form = document.querySelector("#form"), f = form.querySelector("#f-price"), label = f.querySelector("#l-price"), box = f.querySelector(".inp"), input = f.querySelector("#price"), tok = f.querySelector(".tok"), nm = tok.querySelector(".nm"); // prettier-ignore
                    const fb = f.getBoundingClientRect(), b = box.getBoundingClientRect(), l = label.getBoundingClientRect(), i = input.getBoundingClientRect(), t = tok.getBoundingClientRect(), bs = getComputedStyle(box), fr = form.getBoundingClientRect(); // prettier-ignore
                    // (the amount's and the total's labels: over their boxes)
                    const over = ["#f-amount", "#f-total"].map((id) => { const fld = form.querySelector(id), lab = fld?.querySelector(":scope > span"), inp = fld?.querySelector(".inp"); return { id, there: !!fld, bottom: lab ? tenth(lab.getBoundingClientRect().bottom) : null, box: inp ? tenth(inp.getBoundingClientRect().top) : null, inBox: !!inp?.querySelector(":scope > span") }; }); // prettier-ignore
                    return {
                        wide: innerWidth, labels: document.querySelectorAll("#l-price").length, says: label.textContent, form: [tenth(fr.left), tenth(fr.right)],
                        field: { top: tenth(fb.top), high: tenth(fb.height) }, box: { left: tenth(b.left), right: tenth(b.right), top: tenth(b.top), bottom: tenth(b.bottom), high: tenth(b.height), room: [tenth(b.left + parseFloat(bs.borderLeftWidth) + parseFloat(bs.paddingLeft)), tenth(b.right - parseFloat(bs.borderRightWidth) - parseFloat(bs.paddingRight))] },
                        label: { inBox: box.contains(label), left: tenth(l.left), right: tenth(l.right), top: tenth(l.top), bottom: tenth(l.bottom), cut: label.scrollWidth > label.clientWidth, lines: label.getClientRects().length, type: getComputedStyle(label).fontSize },
                        figure: { left: tenth(i.left), right: tenth(i.right), wide: tenth(i.width), from: getComputedStyle(input).textAlign, says: input.value, cut: input.scrollWidth > input.clientWidth },
                        token: { left: tenth(t.left), right: tenth(t.right), name: nm.textContent, cut: nm.scrollWidth > nm.clientWidth }, over, sideways: document.documentElement.scrollWidth - innerWidth,
                    };
                });
            /** What is not as it should be on a phone (nothing: sound). */
            const inside = (at, says) => {
                const wrong = [], near = (x, y, by = 0.6) => Math.abs(x - y) <= by; // prettier-ignore
                if (at.labels !== 1 || at.says !== says) wrong.push(`the label "${says}" does not stand once`);
                if (!at.label.inBox || !near(at.label.left, at.box.room[0]) || at.label.top < at.box.top || at.label.bottom > at.box.bottom || !near((at.label.top + at.label.bottom) / 2, (at.box.top + at.box.bottom) / 2, 1.5)) wrong.push("the label does not stand inside the box, at the left, at the box's middle");
                if (!near(at.field.top, at.box.top) || !near(at.field.high, at.box.high)) wrong.push(`the field is not its box alone: a line stands over the box (the field ${at.field.high} px, its box ${at.box.high})`);
                if (at.figure.left < at.label.right - 0.5 || at.token.left < at.figure.right - 0.5 || !near(at.token.right, at.box.room[1]) || at.figure.from !== "right") wrong.push("the figure does not stand after the label, written from the right, with the token after it at the box's right end");
                if (at.label.cut || at.label.lines !== 1 || at.token.cut || at.figure.cut) wrong.push("the label, the figure or the token's name is cut (or the label is broken in two)");
                if (!near(at.box.left, at.form[0] + 12, 1) || !near(at.box.right, at.form[1] - 12, 1)) wrong.push("the box has not the form's whole width");
                if (at.over.some((o) => o.there && (o.inBox || o.bottom === null || o.bottom > o.box + 0.5))) wrong.push("the amount or the total has not its label over its box");
                if (at.sideways > 0) wrong.push("the page is wider than the window");
                return wrong;
            };
            for (const [form, query, says] of [["spot", "flags=network&margin=none&form=spot", "Price"], ["margin", "flags=network&margin=long&form=margin", "Price"], ...(narrow ? [["margin", "margin=long&type=stop", "When the price reaches"]] : [])]) {
                const cell = `${narrow ? "on a phone" : "in a wide window"}, the ${form} form${says === "Price" ? "" : ", the mock-up's stop"}, the price's field`;
                const page = await fresh(query);
                await page.waitForSelector("#form #f-price #price");
                // (a price of six digits before the point and two after it, typed by a person where the field is drawn. A GRID
                // PRICE, 791 × 2^-6 of the smallest units: the field keeps it as it was typed when it is left below, and is
                // measured with that figure in every narrower window)
                await tap(page, "#form #price");
                await page.fill("#form #price", "123593.75");
                const at = await fieldOf(page);
                if (!narrow) {
                    ok(at.labels === 1 && at.says === says && !at.label.inBox && at.label.bottom <= at.box.top + 0.5 && at.field.high > at.box.high + 10 && !at.label.cut && !at.figure.cut, `${cell}: the label does not stand once, over the field's box, as every label of the form`, at);
                    await page.close();
                    continue;
                }
                const wrong = inside(at, says);
                results.push(`SAYS  ${where}: ${cell}: the field takes ${at.field.high} px, its box ${at.box.high}; "${at.says}" ${at.label.left} to ${at.label.right}, the figure "${at.figure.says}" ${at.figure.left} to ${at.figure.right}, ${at.token.name} ${at.token.left} to ${at.token.right}, in a box ${at.box.left} to ${at.box.right}`);
                ok(at.figure.says === "123,593.75" && wrong.length === 0, `${cell}: ${wrong.join("; ") || "the walk's premise, a price of six digits before the point typed"}`, at);
                // A PRESS ON THE LABEL IS A PRESS IN THE FIELD
                await page.evaluate(() => document.activeElement?.blur());
                await tap(page, "#form #l-price");
                ok((await page.evaluate(() => document.activeElement?.id)) === "price", `${cell}: a press on the label, where it is drawn, does not put the caret into the price's field`);
                // EVERY NARROWER WINDOW DOWN TO 300
                if (says === "Price") {
                    const astray = [];
                    for (let wide = width; wide >= 300; wide -= 6) {
                        await page.setViewportSize({ width: wide, height });
                        const now = await fieldOf(page), not = inside(now, says); // prettier-ignore
                        if (now.wide !== wide || not.length) astray.push({ wide, not, label: now.label, figure: now.figure, token: now.token, box: now.box });
                    }
                    ok(astray.length === 0, `${cell}, in every window from ${width} down to 300 wide: at some width the label is not inside its box at the left, the figure after it and the token at the right, nothing cut`, astray.slice(0, 3));
                }
                await page.close();
            }
        }

        // ---- "advanced": ON A PHONE "ADVANCED" IS A PRESS AT THE RIGHT END OF THE ROW OF THE KINDS OF ORDER (the owner's
        // choice of 23 Dec: with the head's shared line it is what gives the order's lines their room). The same word
        // and chevron, in the row's own type; 44 px to a finger each way; on the kinds' own line, its right end where
        // the form's fields end; no kind of the row is cut or lies under it; AND IT HAS NO LINE OF ITS OWN: the order's
        // lines begin right under the fields. Pressed where it is drawn it opens the fold's fields, in view then, under
        // the form's fields and over the order's lines; pressed again it closes; open and closed are told apart by its
        // chevron (drawn turned) and told to a reader of the screen. WHAT IS SET INSIDE THE CLOSED FOLD is said on a
        // line of text where the fold's line stood, and is no press. Walked in both forms, light and dark, a limit and
        // a market order, with a network's flags: the margin form's row there, Limit / Market / Transfer / Advanced, is
        // the longest a network has (what the row has and what the four take is said in the walk's own lines, SAYS).
        // A KIND WITH NO FOLD (a stop, the mock-up's): no press. WHERE THE ROW DOES NOT HOLD THE PRESS nothing is made
        // smaller: the fold keeps its own line, as in a wide window. So the mock-up's row of five (Limit / Market /
        // Stop / Transfer and Advanced); and, of a network's row, every window narrower than the four need: at each
        // width from this one down to 300 the press is in the row where the row holds it and a line of its own where
        // not, nothing cut and the kinds' type the same. IN A WIDE WINDOW the fold is a line of its own.
        if (part("advanced") && (narrow || !keptOnly)) {
            const rowOf = (page) =>
                page.evaluate(async () => {
                    await new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)));
                    const tenth = (v) => Math.round(v * 10) / 10, form = document.querySelector("#form"), row = form.querySelector(".types"), cs = getComputedStyle(row), rb = row.getBoundingClientRect(); // prettier-ignore
                    const inner = { left: rb.left + parseFloat(cs.paddingLeft), right: rb.right - parseFloat(cs.paddingRight) }, between = parseFloat(cs.columnGap) || 0; // prettier-ignore
                    const adv = form.querySelector("#adv"), box = form.querySelector("#advbox"), lines = form.querySelector("#mlines, #lines").getBoundingClientRect(), kept = document.querySelector("#gobox").getBoundingClientRect(); // prettier-ignore
                    const typeOf = (e) => { const s = getComputedStyle(e); return `${s.fontSize} ${s.fontWeight}`; }; // prettier-ignore
                    const kinds = [...row.children].filter((k) => k !== adv).map((k) => { const b = k.getBoundingClientRect(); return { says: k.textContent, left: tenth(b.left), right: tenth(b.right), top: tenth(b.top), bottom: tenth(b.bottom), wide: tenth(b.width), cut: k.scrollWidth > k.clientWidth, type: typeOf(k) }; }); // prettier-ignore
                    // (the form's fields end where the last box of them ends: the total's, or the amount's where there is none)
                    const fields = [...form.querySelectorAll(":scope > .fld .inp, :scope > .pct")].map((e) => e.getBoundingClientRect()).filter((b) => b.height > 0), under = Math.max(...fields.map((b) => b.bottom)), end = Math.max(...fields.map((b) => b.right)); // prettier-ignore
                    const set = form.querySelector("#advset"), sb = set?.getBoundingClientRect(); // prettier-ignore
                    let press = null;
                    if (adv) {
                        const b = adv.getBoundingClientRect(), mark = getComputedStyle(adv, "::after"), words = document.createRange(); // prettier-ignore
                        words.selectNodeContents(adv);
                        const w = words.getBoundingClientRect(), on = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2); // prettier-ignore
                        press = {
                            says: adv.textContent, tag: adv.tagName, open: adv.getAttribute("aria-expanded"), controls: adv.getAttribute("aria-controls"), row: adv.parentElement === row, own: adv.parentElement === form,
                            left: tenth(b.left), right: tenth(b.right), top: tenth(b.top), bottom: tenth(b.bottom), wide: tenth(b.width), high: tenth(b.height), type: typeOf(adv), seen: b.top >= 0 && b.bottom <= Math.min(kept.top, innerHeight) + 0.5 && !!on && adv.contains(on),
                            // (its words whole inside it, and clear of its chevron; the chevron drawn, and how it is turned)
                            words: w.left >= b.left - 0.5 && w.top >= b.top - 0.5 && w.bottom <= b.bottom + 0.5 && w.right <= b.right - (parseFloat(mark.right) || 0) - (parseFloat(mark.width) || 0) + 0.5,
                            mark: mark.content !== "none" && parseFloat(mark.width) > 0 && parseFloat(mark.borderRightWidth) > 0 && parseFloat(mark.borderBottomWidth) > 0 ? mark.transform : null,
                        }; // prettier-ignore
                    }
                    const shown = (e) => { const b = e?.getBoundingClientRect(), on = b && b.height > 0 ? document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2) : null; return !!b && b.height > 0 && b.top >= -0.5 && b.bottom <= Math.min(kept.top, innerHeight) + 0.5 && !!on && e.contains(on); }; // prettier-ignore
                    const bb = box?.getBoundingClientRect();
                    return {
                        window: innerWidth, kinds, press, room: tenth(inner.right - inner.left), take: tenth(kinds.reduce((sum, k) => sum + k.wide, 0) + between * Math.max(0, kinds.length - 1)), between, inner: { left: tenth(inner.left), right: tenth(inner.right) }, end: tenth(end),
                        // (what stands between the fields and the order's lines: nothing, the fold's own line, or what is set inside it)
                        gap: tenth(lines.top - under), folds: form.querySelectorAll(":scope > .fold").length,
                        set: set && sb ? { says: set.textContent, press: !!set.closest("button, a, [role=button]") || !!set.querySelector("button, a"), cut: set.scrollWidth > set.clientWidth, between: sb.top >= under - 0.5 && sb.bottom <= lines.top + 0.5, seen: shown(set) } : null,
                        box: box && bb ? { hidden: box.hidden, high: tenth(bb.height), under: bb.top >= under - 0.5, over: bb.bottom <= lines.top + 0.5, fields: [...box.querySelectorAll("select, input, button")].map((e) => ({ id: e.id, seen: shown(e) })) } : null,
                        scrolled: Math.round(scrollY), wider: document.documentElement.scrollWidth - innerWidth,
                    }; // prettier-ignore
                });
            /**
             * THE PRESS ADVANCED REACHED AND PRESSED WITH THE KEYS (the ordinary pattern of a press that shows and hides a
             * region): it says whether it is open and names the region its fields are in; the focus stays on it when it
             * opens and when it closes. The focus is put into the amount by a press where that is drawn, and the keys go
             * on from there: back where the press stands over the fields (in the row of kinds), forward where the fold has
             * its own line under them.
             */
            const byKeys = async (page) => {
                await tap(page, "#form #amount");
                const back = await page.evaluate(() => !!(document.querySelector("#adv").compareDocumentPosition(document.querySelector("#amount")) & Node.DOCUMENT_POSITION_FOLLOWING));
                let reached = false;
                for (let n = 0; n < 12 && !reached; n++) {
                    await page.keyboard.press(back ? `Shift+${TAB}` : TAB);
                    reached = await page.evaluate(() => document.activeElement?.id === "adv");
                }
                const now = (open) =>
                    page.waitForFunction((open) => document.querySelector("#adv")?.getAttribute("aria-expanded") === open, open, { timeout: 5000 }).catch(() => null).then(() =>
                        page.evaluate(async () => {
                            await new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)));
                            const press = document.querySelector("#adv"), region = document.getElementById(press?.getAttribute("aria-controls") ?? "");
                            return { focus: document.activeElement?.id || document.activeElement?.tagName, expanded: press?.getAttribute("aria-expanded"), controls: press?.getAttribute("aria-controls"), shown: !!region && !region.hidden, fields: region ? [...region.querySelectorAll("input, select")].map((e) => e.id) : [] };
                        }),
                    ); // prettier-ignore
                const start = await now("false");
                await page.keyboard.press("Enter");
                const open = await now("true");
                await page.keyboard.press("Enter");
                const closed = await now("false");
                return { back, reached, start, open, closed };
            };
            const keysHold = (k) => k.reached && k.start.focus === "adv" && k.start.expanded === "false" && k.open.expanded === "true" && k.open.focus === "adv" && k.open.controls === "advbox" && k.open.shown && k.open.fields.length > 0 && k.closed.expanded === "false" && k.closed.focus === "adv" && !k.closed.shown && k.closed.fields.length === 0; // prettier-ignore
            const brief = (at) => ({ window: at.window, kinds: at.kinds.map((k) => `${k.says} ${k.wide}`), press: at.press && { says: at.press.says, row: at.press.row, own: at.press.own, wide: at.press.wide, high: at.press.high, left: at.press.left, right: at.press.right }, room: at.room, take: at.take, gap: at.gap });
            const FOLD = { limit: ["kind", "kindinfo", "expires"], market: ["worst", "whole"] };
            if (!narrow) {
                // IN A WIDE WINDOW the fold is a line of its own, between the fields and the order's lines, and no press of the row
                for (const form of ["spot", "margin"]) {
                    const page = await fresh(`flags=network&margin=none&form=${form}`);
                    await page.waitForSelector("#form #adv");
                    const at = await rowOf(page);
                    ok(!!at.press && at.press.own && !at.press.row && at.press.says === "Advanced" && at.folds === 1 && at.kinds.every((k) => k.says !== "Advanced") && at.press.top >= at.kinds[0].bottom, `in a wide window, the ${form} form: Advanced is not a line of its own under the fields (it is a press of the row of kinds, or is not there)`, brief(at));
                    const keys = await byKeys(page);
                    ok(keysHold(keys), `in a wide window, the ${form} form: reached with the keys and pressed with them, Advanced does not open its fields in the region it names with the focus staying on it, or does not close them again the same way`, keys);
                    await page.close();
                }
            } else {
                for (const [form, scheme, type] of [["margin", "light", "limit"], ["margin", "dark", "market"], ["spot", "light", "market"], ["spot", "dark", "limit"]]) {
                    const cell = `on a phone, the ${form} form, ${scheme}, a ${type} order`, wanted = form === "margin" ? ["Limit", "Market", "Transfer"] : ["Limit", "Market"]; // prettier-ignore
                    const page = await fresh(`scheme=${scheme}&flags=network&margin=none&form=${form}&type=${type}`);
                    await page.waitForSelector("#form #adv");
                    if (type === "market" && form === "spot") await tap(page, "#form .types button:nth-child(2)");
                    await page.waitForFunction((market) => !document.querySelector("#f-price") === market, type === "market");
                    let at = await rowOf(page);
                    const press = at.press ?? {}, last = at.kinds.at(-1); // prettier-ignore
                    ok(sameAs(at.kinds.map((k) => k.says), wanted) && at.scrolled === 0 && at.wider <= 0, `${cell}: the walk's premise, a network's row of kinds (${wanted.join(" / ")}), nothing scrolled and nothing wider than the window`, brief(at));
                    if (form === "margin" && type === "limit") results.push(`SAYS  ${where}: the row ${[...wanted, "Advanced"].join(" / ")} of the margin form: the row has ${at.room} px, the four with ${at.between} px between them take ${tenthOf(at.take + at.between + (press.wide ?? 0))} (${[...at.kinds.map((k) => `${k.says} ${k.wide}`), `Advanced ${press.wide}`].join(", ")}): ${tenthOf(at.room - at.take - at.between - (press.wide ?? 0))} px to spare`);
                    // THE PRESS: at the row's right end, on the kinds' line, the word and its chevron, 44 px to a finger
                    ok(press.row && press.tag === "BUTTON" && press.controls === "advbox" && press.open === "false" && press.says === "Advanced", `${cell}: Advanced is not a press of the row of the kinds of order that says "Advanced" alone, names what it opens and says it is closed`, press);
                    ok(Math.abs(press.right - at.inner.right) <= 0.5 && Math.abs(press.right - at.end) <= 0.5 && Math.abs(press.top - last.top) <= 0.5 && Math.abs(press.bottom - last.bottom) <= 0.5 && press.left >= last.right + at.between - 0.5, `${cell}: the press Advanced does not stand at the right end of the row, ending where the form's fields end, on the kinds' own line and clear of the last of them`, brief(at));
                    const high = await pressHigh(page, "#form #adv");
                    ok(press.wide >= 44 && press.high >= 43.5 && high >= 44 && press.seen, `${cell}: the press Advanced is not 44 px to a finger each way, or is not in view`, { wide: press.wide, drawn: press.high, toAFinger: high, seen: press.seen });
                    ok(press.words && press.mark !== null && press.type === last.type, `${cell}: the word of the press Advanced is not whole inside it and clear of its chevron, the chevron is not drawn, or its type is not the row's own (${last.type})`, press);
                    ok(at.kinds.every((k, i) => !k.cut && Math.abs(k.top - at.kinds[0].top) <= 0.5 && (i === 0 || k.left >= at.kinds[i - 1].right - 0.5)), `${cell}: a kind of the row is cut, or the kinds are not one line`, brief(at));
                    // NO LINE OF ITS OWN: the order's lines begin right under the fields
                    ok(at.folds === 0 && at.set === null && at.gap <= 6 && at.box?.hidden === true, `${cell}: Advanced still has a line of its own (or something else stands between the fields and the order's lines, ${at.gap} px apart)`, { folds: at.folds, set: at.set, gap: at.gap, box: at.box });
                    // PRESSED WHERE IT IS DRAWN: the fold's fields open, in view, under the form's fields and over the order's lines
                    await tap(page, "#form #adv");
                    const opened = await page.waitForFunction(() => document.querySelector("#adv")?.getAttribute("aria-expanded") === "true" && !!document.querySelector("#advbox input, #advbox select"), null, { timeout: 5000 }).then(() => true, () => false); // prettier-ignore
                    const open = await rowOf(page);
                    ok(opened && open.press?.row && open.press.says === "Advanced" && !!open.box && !open.box.hidden && sameAs(open.box.fields.map((f) => f.id), FOLD[type]) && open.box.fields.every((f) => f.seen) && open.box.under && open.box.over, `${cell}: a press of Advanced where it is drawn does not open the fold's fields (${FOLD[type].join(", ")}) in view, under the form's fields and over the order's lines`, { opened, press: open.press, box: open.box });
                    ok(open.press?.mark !== null && open.press?.mark !== press.mark, `${cell}: open and closed, the press Advanced is drawn the same (its chevron is not turned)`, { closed: press.mark, open: open.press?.mark });
                    await inView(page, `${cell}, Advanced open`);
                    // (a limit order: something is set inside, for what the closed fold says of it below)
                    if (type === "limit") await page.selectOption("#kind", "POST_ONLY");
                    // PRESSED AGAIN: closed, nothing of the fold on the page
                    await tap(page, "#form #adv");
                    const closed = await page.waitForFunction(() => document.querySelector("#adv")?.getAttribute("aria-expanded") === "false" && !document.querySelector("#advbox input, #advbox select"), null, { timeout: 5000 }).then(() => true, () => false); // prettier-ignore
                    at = await rowOf(page);
                    ok(closed && at.press?.row && at.press.mark === press.mark && at.box?.hidden === true && at.folds === 0, `${cell}: a second press of Advanced does not close the fold (its fields gone, the press drawn as it was closed)`, { closed, press: at.press, box: at.box });
                    // WHAT IS SET INSIDE THE CLOSED FOLD: a line of text where the fold's line stood; the press says "Advanced" alone
                    if (type === "limit") ok(at.press?.says === "Advanced" && !!at.set && at.set.says === "Post only" && !at.set.press && !at.set.cut && at.set.between && at.set.seen, `${cell}, Post only chosen inside the fold and the fold closed: what is set inside is not said, whole and in view, on a line of text between the form's fields and the order's lines (or the press says more than "Advanced")`, { press: at.press?.says, set: at.set });
                    else ok(at.set === null && at.gap <= 6, `${cell}, the fold closed again with nothing set inside: a line stands between the fields and the order's lines`, { set: at.set, gap: at.gap });
                    // WITH THE KEYS: the focus stays on the press when it opens and when it closes
                    const keys = await byKeys(page);
                    ok(keysHold(keys), `${cell}: reached with the keys and pressed with them, the press Advanced does not open the fold's fields in the region it names with the focus staying on it, or does not close them again the same way`, keys);
                    // THE LINE OF WHAT IS SET BEGINS WITH A CAPITAL (a market order: "All or nothing", which after "Advanced ·" in
                    // the fold's own press reads "all or nothing")
                    if (type === "market") {
                        await tap(page, "#form #adv");
                        await page.waitForSelector("#advbox #whole", { timeout: 5000 }).catch(() => null);
                        await tap(page, "#advbox #whole");
                        await tap(page, "#form #adv");
                        await page.waitForFunction(() => document.querySelector("#adv")?.getAttribute("aria-expanded") === "false" && !!document.querySelector("#advset"), null, { timeout: 5000 }).catch(() => null);
                        const whole = await rowOf(page);
                        ok(whole.press?.says === "Advanced" && whole.set?.says === "All or nothing" && !whole.set.press && !whole.set.cut && whole.set.between && whole.set.seen, `${cell}, All or nothing chosen inside the fold and the fold closed: the line of what is set does not say "All or nothing", beginning with a capital, whole and in view between the form's fields and the order's lines`, { press: whole.press?.says, set: whole.set });
                    }
                    await page.close();
                }
                // A KIND WITH NO FOLD (a stop: the mock-up's flags; the spot form, whose row Limit / Market / Stop holds the
                // press): no press, and no line. Limit chosen again, the press is back in the row.
                {
                    const page = await fresh("margin=none&form=spot");
                    await page.waitForSelector("#form #go");
                    const limit = await rowOf(page);
                    ok(sameAs(limit.kinds.map((k) => k.says), ["Limit", "Market", "Stop"]) && !!limit.press?.row, "on a phone, the spot form with the mock-up's flags: the walk's premise, a row of Limit / Market / Stop that holds the press Advanced", brief(limit));
                    await tap(page, "#form .types button:nth-child(3)");
                    await page.waitForSelector('#form .types button:nth-child(3)[aria-pressed="true"]', { timeout: 5000 }).catch(() => null);
                    const stop = await rowOf(page);
                    await tap(page, "#form .types button:nth-child(1)");
                    await page.waitForSelector('#form .types button:nth-child(1)[aria-pressed="true"]', { timeout: 5000 }).catch(() => null);
                    const back = await rowOf(page);
                    ok(stop.press === null && stop.folds === 0 && stop.set === null && !!back.press?.row, "on a phone, the spot form with the mock-up's flags, a stop: Advanced is shown (a stop has no fold), or Limit chosen again does not bring the press back into the row", { stop: brief(stop), back: brief(back) });
                    await page.close();
                }
                // THE MOCK-UP'S ROW OF FIVE: the row does not hold the press beside Limit / Market / Stop / Transfer. Nothing is made
                // smaller: the fold keeps its own line, as wide as the fields and 44 px high, and the four kinds are whole on their row
                {
                    const page = await fresh("margin=none&form=margin&type=limit");
                    await page.waitForSelector("#form #adv");
                    const at = await rowOf(page), press = at.press ?? {}, net = await fresh("flags=network&margin=none&form=margin&type=limit"); // prettier-ignore
                    await net.waitForSelector("#form #adv");
                    const inRow = (await rowOf(net)).press ?? {}, kinds = (await rowOf(net)).kinds; // prettier-ignore
                    await net.close();
                    const short = tenthOf(at.take + at.between + inRow.wide - at.room);
                    results.push(`SAYS  ${where}: the mock-up's row of five (${at.kinds.map((k) => `${k.says} ${k.wide}`).join(", ")}, and Advanced ${inRow.wide}): the row has ${at.room} px, the five with ${at.between} px between them take ${tenthOf(at.take + at.between + inRow.wide)}: ${short} px short; Advanced keeps its own line there`);
                    ok(sameAs(at.kinds.map((k) => k.says), ["Limit", "Market", "Stop", "Transfer"]) && inRow.row && short > 0, "on a phone, the margin form with the mock-up's flags: the walk's premise, a row of four kinds (Limit / Market / Stop / Transfer) that does not hold the press Advanced beside them", { ...brief(at), short });
                    ok(press.own && !press.row && at.folds === 1 && press.says === "Advanced" && press.high >= 43.5 && Math.abs(press.wide - at.room) <= 1 && press.words && at.gap >= press.high - 10, "on a phone, the margin form with the mock-up's flags: where the row does not hold the press, Advanced is not a line of its own as wide as the fields and 44 px high", brief(at));
                    ok(at.kinds.every((k, i) => !k.cut && Math.abs(k.top - at.kinds[0].top) <= 0.5 && (i === 0 || k.left >= at.kinds[i - 1].right - 0.5)) && at.kinds.at(-1).right <= at.inner.right + 0.5 && at.wider <= 0 && at.kinds.every((k) => { const same = kinds.find((n) => n.says === k.says); return !same || (same.wide === k.wide && same.type === k.type); }), "on a phone, the margin form with the mock-up's flags: a kind of the row of four is cut, off its line, past the row's end, or drawn smaller than in a network's row", brief(at));
                    await page.close();
                }
                // EVERY NARROWER WINDOW DOWN TO 300, a network's row of the margin form: in the row where the row holds it, a line
                // of its own where not; nothing cut, nothing smaller
                {
                    const page = await fresh("flags=network&margin=none&form=margin&type=limit");
                    await page.waitForSelector("#form #adv");
                    const first = await rowOf(page), takes = first.press?.wide ?? 0, swept = []; // prettier-ignore
                    for (let wide = width; wide >= 300; wide -= 2) {
                        await page.setViewportSize({ width: wide, height });
                        const at = await rowOf(page);
                        swept.push({ wide, at, fits: at.take + at.between + takes <= at.room + 0.05 });
                    }
                    await page.setViewportSize({ width, height });
                    const back = await rowOf(page);
                    const whole = (w) => !!w.at.press && w.at.press.says === "Advanced" && w.at.press.words && w.at.press.high >= 43.5 && w.at.kinds.every((k, i) => !k.cut && k.wide === first.kinds[i].wide && k.type === first.kinds[i].type && Math.abs(k.top - w.at.kinds[0].top) <= 0.5) && w.at.wider <= 0 && (w.at.press.row ? w.at.press.wide === takes && w.at.press.type === first.press.type && Math.abs(w.at.press.right - w.at.inner.right) <= 0.5 && w.at.folds === 0 : w.at.press.own && w.at.folds === 1 && Math.abs(w.at.press.wide - w.at.room) <= 1); // prettier-ignore
                    const astray = swept.filter((w) => w.at.window !== w.wide || !w.at.press || w.at.press.row !== w.fits || !whole(w));
                    ok(first.press?.row && swept[0].fits && !swept.at(-1).fits, `on a phone, the margin form, a network's row of kinds, the window made narrower: the walk's premise, the press Advanced in the row at ${width} wide, and a row too narrow for it at ${swept.at(-1).wide}`, [brief(first), brief(swept.at(-1).at)]);
                    ok(astray.length === 0, `on a phone, the margin form, a network's row of kinds, in every window from ${width} down to 300 wide: at some width Advanced is not a press of the row where the row holds it and a line of its own where it does not, or something of the row is cut or drawn smaller there`, astray.slice(0, 4).map((w) => ({ wide: w.wide, fits: w.fits, ...brief(w.at) })));
                    results.push(`SAYS  ${where}: a network's row of the margin form holds the press Advanced down to a window ${Math.min(...swept.filter((w) => w.at.press?.row).map((w) => w.wide))} px wide; narrower, the fold keeps its own line`);
                    ok(!!back.press && back.press.row && back.folds === 0, `on a phone, the margin form, a network's row of kinds: back in a window ${width} wide Advanced is not a press of the row again`, brief(back));
                    await page.close();
                }
            }
        }

        // ---- "most": THE MOST OF AN ORDER IS ASKED AT A PRESS AND NEVER KEPT OPEN (the owner's choice of 23 Dec). While the
        // margin form merely stands in view (nothing typed, and with an amount typed and what the order does read; a
        // limit and a market order, a purchase and a sale) NO question for the most is open and none has been opened:
        // counted in the sample's own hooks (`exMock.most`), not in a chain's page. THE ROW IS 25% / 50% / 75% / Max, no
        // figure in it. A PRESS of Max and of each per cent, where it is drawn, opens ONE question, closed at its first
        // answer: the amount is then that part of the most, cut and never rounded up, and the sample takes the order
        // (the button is on and says its side). WITH THE SAMPLE'S ANSWERS LATE (`slow`): while the answer is awaited the
        // pressed part says so to a reader of the screen and no press of the row moves or is turned off, nor the amount;
        // a newer press overtakes the older one (one question open, the older answer dropped). ON A PHONE the form
        // leaving view (another tab of the page chosen) closes the open question before its answer is said, and the
        // answer writes nothing. A PRESS THAT FINDS NOTHING CAN BE HAD (an account whose collateral does not carry the
        // smallest order) writes nothing into Amount and says the exchange's reason under the button.
        if (part("most") && (narrow || !keptOnly)) {
            // (what the sample says where the collateral does not carry the smallest order: the exchange's reason, as the page writes it)
            const NOTHING = "Under the opening margin";
            const count = (page) => page.evaluate(() => ({ ...window.exMock.most }));
            const row = (page) =>
                page.evaluate(() => ({
                    parts: [...document.querySelectorAll("#form .pct button")].map((b) => { const q = b.getBoundingClientRect(); return { says: b.textContent, off: b.disabled, busy: b.getAttribute("aria-busy") === "true", box: [q.left, q.top, q.width, q.height].map((v) => Math.round(v * 10) / 10).join(" ") }; }),
                    amount: document.querySelector("#amount").value, amountOff: document.querySelector("#amount").disabled, go: document.querySelector("#go").textContent, goOff: document.querySelector("#go").disabled, msg: document.querySelector("#msg")?.textContent ?? "", written: document.querySelector("#mmax")?.textContent ?? null,
                })); // prettier-ignore
            /** A figure of the amount field in the base token's atoms (eight places). */
            const atoms = (text) => { const [whole, part = ""] = text.replaceAll(",", "").split("."); return BigInt(whole || "0") * 100_000_000n + BigInt((part + "00000000").slice(0, 8)); }; // prettier-ignore
            const settled = (page) => page.waitForFunction(() => { const go = document.querySelector("#go"); return go.textContent !== "Checking the order" && ["price", "quote", "most"].every((k) => window.exMock.late.given[k] === window.exMock.late.said[k]); }, null, { timeout: 8000, polling: "raf" }).then(() => true, () => false); // prettier-ignore
            for (const [type, side] of [["limit", "buy"], ["limit", "sell"], ["market", "buy"], ["market", "sell"]]) {
                const cell = `the margin form, a ${type} ${side === "buy" ? "purchase" : "sale"}`, word = side === "buy" ? "Buy" : "Sell"; // prettier-ignore
                const page = await fresh(`flags=network&margin=long&form=margin&type=${type}&side=${side}`);
                await page.waitForSelector("#form .pct button");
                await page.waitForFunction((market) => market || document.querySelector("#price")?.value !== "", type === "market");
                await settled(page);
                // THE FORM MERELY STANDS: nothing typed
                let at = await row(page);
                ok(sameAs(at.parts.map((p) => [p.says, p.off]), [["25%", false], ["50%", false], ["75%", false], ["Max", false]]) && at.written === null && at.amount === "", `${cell}: the walk's premise, the row of parts 25% / 50% / 75% / Max, on, no figure of the most written and nothing typed`, at);
                ok(sameAs(await count(page), { open: 0, opened: 0 }), `${cell}, nothing typed: a question for the most of an order is open, or was opened, while the form merely stands in view`, await count(page));
                // ... AND WITH AN AMOUNT TYPED, what the order does read
                await tap(page, "#form #amount");
                await page.keyboard.type("0.01");
                const read = await page.waitForFunction((word) => { const go = document.querySelector("#go"); return !go.disabled && go.textContent.startsWith(word + " "); }, word, { timeout: 8000 }).then(() => true, () => false); // prettier-ignore
                ok(read && sameAs(await count(page), { open: 0, opened: 0 }), `${cell}, an amount typed and what the order does read: a question for the most of an order is open, or was opened, while the form merely stands in view (or the walk's premise, an order the sample takes, is not so)`, { read, ...(await count(page)), ...(await row(page)) });
                // A PRESS OF MAX AND OF EACH PER CENT: one question each, closed at its answer; that part of the most in the amount
                const filled = {};
                let n = 0;
                for (const of of [100, 75, 50, 25]) {
                    const was = (await row(page)).amount;
                    await tap(page, `#form .pct [data-pct="${of}"]`);
                    n++;
                    const came = await page.waitForFunction(([n, was]) => window.exMock.most.opened === n && window.exMock.most.open === 0 && document.querySelector("#amount").value !== was, [n, was], { timeout: 8000 }).then(() => true, () => false); // prettier-ignore
                    const goes = await page.waitForFunction((word) => { const go = document.querySelector("#go"); return !go.disabled && go.textContent.startsWith(word + " ") && document.querySelector("#msg").textContent === ""; }, word, { timeout: 8000 }).then(() => true, () => false); // prettier-ignore
                    at = await row(page);
                    filled[of] = at.amount;
                    ok(came && sameAs(await count(page), { open: 0, opened: n }), `${cell}: a press of ${of === 100 ? "Max" : of + "%"} does not open one question for the most and close it at its answer, or fills no amount`, { ...(await count(page)), presses: n, amount: at.amount });
                    ok(goes && atoms(at.amount) > 0n, `${cell}: after a press of ${of === 100 ? "Max" : of + "%"} the amount (${at.amount}) is not one the sample takes: the button is not on, saying ${word}`, at);
                }
                const most = atoms(filled[100]);
                ok([75, 50, 25].every((of) => atoms(filled[of]) === (most * BigInt(of)) / 100n), `${cell}: a part of the most is not that part of what Max fills, cut and never rounded up`, filled);
                await page.close();
            }
            // THE ANSWER AWAITED (the sample's answers a second and a half late): the pressed part says so; nothing moves, nothing is turned off; a newer press overtakes
            {
                const page = await fresh("flags=network&margin=long&form=margin&type=limit&side=buy&slow=1500");
                await page.waitForSelector("#form .pct button");
                await page.waitForFunction(() => document.querySelector("#price")?.value !== "");
                await settled(page);
                const before = await row(page);
                await tap(page, '#form .pct [data-pct="100"]');
                const waits = await page.waitForFunction(() => !!document.querySelector("#form .pct [aria-busy=true]"), null, { timeout: 1200, polling: "raf" }).then(() => true, () => false); // prettier-ignore
                let at = await row(page), had = await count(page); // prettier-ignore
                ok(waits && sameAs(at.parts.filter((p) => p.busy).map((p) => p.says), ["Max"]) && sameAs(had, { open: 1, opened: 1 }) && at.amount === "", "the margin form, the most awaited: the walk's premise, one question open after the press of Max, its answer not yet come; or the pressed part does not say that it waits", { waits, had, at });
                ok(sameAs(at.parts.map((p) => [p.box, p.off]), before.parts.map((p) => [p.box, p.off])) && !at.amountOff, "the margin form, the most awaited: a press of the row moved or was turned off, or the amount was", { before: before.parts, awaited: at.parts, amountOff: at.amountOff });
                // (a newer press, of a half: it overtakes; one question is open, and the older answer writes nothing)
                await tap(page, '#form .pct [data-pct="50"]');
                had = await count(page);
                at = await row(page);
                ok(sameAs(had, { open: 1, opened: 2 }) && sameAs(at.parts.filter((p) => p.busy).map((p) => p.says), ["50%"]) && at.amount === "", "the margin form, the most awaited and a half pressed: the newer press does not overtake the older (one question open, the half the part that waits, nothing written yet)", { had, at });
                const came = await page.waitForFunction(() => window.exMock.most.open === 0 && document.querySelector("#amount").value !== "" && window.exMock.late.given.most === window.exMock.late.said.most, null, { timeout: 8000 }).then(() => true, () => false); // prettier-ignore
                const half = (await row(page)).amount;
                // (what Max itself fills, asked again with nothing else pressed meanwhile)
                await tap(page, '#form .pct [data-pct="100"]');
                await page.waitForFunction((half) => window.exMock.most.open === 0 && document.querySelector("#amount").value !== half && window.exMock.late.given.most === window.exMock.late.said.most, half, { timeout: 8000 }).catch(() => null);
                at = await row(page);
                ok(came && atoms(half) > 0n && atoms(half) === atoms(at.amount) / 2n && at.parts.every((p) => !p.busy), "the margin form, the most awaited and a half pressed: the amount is not half of the most when the answers have come (the older answer was written, or the newer was not), or a part still says that it waits", { half, most: at.amount, parts: at.parts });
                await page.close();
            }
            // ON A PHONE: THE FORM LEAVES VIEW (the chart's tab chosen) while the answer is awaited: the question is closed before its answer is said, and writes nothing
            if (narrow) {
                const page = await fresh("flags=network&margin=long&form=margin&type=limit&side=buy&slow=2500");
                await page.waitForSelector("#form .pct button");
                await page.waitForFunction(() => document.querySelector("#price")?.value !== "");
                await settled(page);
                await tap(page, '#form .pct [data-pct="100"]');
                await page.waitForFunction(() => window.exMock.most.open === 1, null, { timeout: 2000, polling: "raf" }).catch(() => null);
                await tap(page, '#ntabs [data-ntab="chart"]');
                const closed = await page.waitForFunction(() => window.exMock.most.open === 0, null, { timeout: 8000, polling: "raf" }).then(() => true, () => false); // prettier-ignore
                const then = await page.evaluate(() => ({ given: window.exMock.late.given.most, said: window.exMock.late.said.most, most: { ...window.exMock.most } }));
                ok(closed && sameAs(then.most, { open: 0, opened: 1 }) && then.given === 1 && then.said === 0, "on a phone, the margin form, the most awaited and another tab of the page chosen: the question is not closed when the form leaves view, before its answer is said", then);
                await page.waitForFunction(() => window.exMock.late.given.most === window.exMock.late.said.most, null, { timeout: 8000 }).catch(() => null);
                await tap(page, '#ntabs [data-ntab="order"]');
                await page.waitForSelector("#form .pct button");
                const at = await row(page);
                ok(at.amount === "" && at.parts.every((p) => !p.busy) && sameAs(await count(page), { open: 0, opened: 1 }), "on a phone, the margin form, back at the form after its question was closed: the answer that came meanwhile was written, a part still says that it waits, or a question was opened by the form coming into view", { at, ...(await count(page)) });
                await page.close();
            }
            // NOTHING CAN BE HAD: nothing is written, and the exchange's reason stands under the button
            {
                const page = await fresh("flags=network&margin=waiting&form=margin&type=limit&side=buy");
                await page.waitForSelector("#form .pct button");
                await page.waitForFunction(() => document.querySelector("#price")?.value !== "");
                await settled(page);
                ok(sameAs(await count(page), { open: 0, opened: 0 }), "the margin form of an account whose collateral does not carry the smallest order: a question for the most is open, or was opened, while the form merely stands in view", await count(page));
                await tap(page, '#form .pct [data-pct="100"]');
                const said = await page.waitForFunction(() => window.exMock.most.open === 0 && window.exMock.most.opened === 1 && document.querySelector("#msg").textContent !== "", null, { timeout: 8000 }).then(() => true, () => false); // prettier-ignore
                const at = await row(page), reason = await seen(page, "#msg"); // prettier-ignore
                ok(said && at.amount === "" && at.msg === NOTHING && reason.there && reason.top >= 0 && reason.under <= 0, `the margin form of an account whose collateral does not carry the smallest order, Max pressed: something is written into Amount, or the exchange's reason ("${NOTHING}") is not said under the button, in view`, { at, reason });
                await page.close();
            }
        }

        // ---- "notice": THE WORD AT THE FOOT OF THE PAGE NEVER LIES ON THE ORDER BUTTON NOR ON ITS BOX ("Bought ...", after a
        // market order of each form; "Transferred", after a transfer into the margin account). While it stands it is whole
        // within the window and meets neither the button nor the button's box (what a refusal offers is pressed there).
        if (part("notice") && narrow) {
            const place = (page) =>
                page.evaluate(async () => {
                    await new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)));
                    const word = document.querySelector("#toast"), t = word?.getBoundingClientRect(), box = document.querySelector("#gobox")?.getBoundingClientRect(), go = document.querySelector("#go")?.getBoundingClientRect(); // prettier-ignore
                    const meets = (a, b) => a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top, four = (b) => [b.left, b.top, b.right, b.bottom].map((v) => Math.round(v)); // prettier-ignore
                    if (!t || !box || !go) return { says: word?.textContent ?? null };
                    return { says: word.textContent, word: four(t), box: four(box), button: four(go), onBox: box.height > 0 && meets(t, box), onButton: go.height > 0 && meets(t, go), inside: t.width > 0 && t.left >= 0 && t.top >= 0 && t.right <= innerWidth + 0.5 && t.bottom <= innerHeight + 0.5, shown: box.height > 0 };
                });
            for (const form of ["spot", "margin"]) {
                const page = await typedOrder(`flags=network&margin=none&form=${form}`);
                await tap(page, "#go");
                await page.waitForFunction(() => /^Bought /.test(document.querySelector("#toast")?.textContent ?? ""), null, { timeout: 5000 }).catch(() => null);
                const at = await place(page);
                ok(/^Bought [\d,.]+ BTC$/.test(at.says ?? "") && at.shown && at.inside && !at.onBox && !at.onButton, `on a phone, the ${form} form: after a market purchase the page's word ("Bought ...") is not said whole within the window, or lies on the order button or on its box`, at);
                await page.close();
            }
            {
                const page = await fresh("flags=network&margin=none&form=margin");
                await page.waitForSelector("#form #mmove");
                await tap(page, "#form #mmove");
                await page.waitForSelector("#dlg #mv-avail");
                await page.fill("#mv-amt", "100");
                await page.waitForFunction(() => !document.querySelector("#dlg #ok").disabled, null, { timeout: 5000 }).catch(() => null);
                await tap(page, "#dlg #ok");
                await page.waitForFunction(() => !!document.querySelector("#toast") && !document.querySelector("#dlg"), null, { timeout: 5000 }).catch(() => null);
                const at = await place(page);
                ok(at.says === "Transferred" && at.shown && at.inside && !at.onBox && !at.onButton, 'on a phone, the margin form: after a transfer into the account the page\'s word ("Transferred") is not said whole within the window, or lies on the order button or on its box', at);
                await page.close();
            }
        }

        // ---- "tabs": THE ACCOUNT PANE'S TABS ARE ALL IN VIEW ON A PHONE, EACH NAME WHOLE: the five a network has (Open orders,
        // Positions, Balances, History, Pool), with the count of a position beside its name: each tab is whole within the
        // pane, 44 px high, its words on one line and none of them cut; the row does not have to be moved along.
        if (part("tabs") && narrow) {
            const page = await fresh("flags=network&margin=long&atab=balances", { tab: "account", there: "#atabs button" });
            await page.waitForSelector("#atabs #n-pos");
            const at = await page.evaluate(() => {
                const row = document.querySelector("#atabs"), r = row.getBoundingClientRect(), pane = document.querySelector("#account").getBoundingClientRect(); // prettier-ignore
                return {
                    row: [Math.round(r.left), Math.round(r.right)], pane: [Math.round(pane.left), Math.round(pane.right)], moves: row.scrollWidth - row.clientWidth, at: Math.round(row.scrollLeft),
                    tabs: [...row.querySelectorAll("button")].map((b) => { const q = b.getBoundingClientRect(), words = document.createRange(); words.selectNodeContents(b); const w = words.getBoundingClientRect(); return { says: b.textContent, left: Math.round(q.left * 10) / 10, right: Math.round(q.right * 10) / 10, high: Math.round(q.height), whole: q.left >= r.left - 0.5 && q.right <= r.right + 0.5 && q.right <= innerWidth + 0.5, cut: b.scrollWidth > b.clientWidth || w.left < q.left - 0.5 || w.right > q.right + 0.5, lines: (() => { const mids = [...words.getClientRects()].filter((x) => x.width > 0).map((x) => (x.top + x.bottom) / 2); return Math.max(...mids) - Math.min(...mids) <= 8 ? 1 : 2; })() }; }),
                }; // prettier-ignore
            });
            ok(sameAs(at.tabs.map((t) => t.says.replace(/\d+$/, "")), ["Open orders", "Positions", "Balances", "History", "Pool"]) && /^Positions\d+$/.test(at.tabs[1].says), "on a phone, the account pane: the walk's premise, the five tabs of a network, a position counted", at.tabs.map((t) => t.says));
            ok(at.moves <= 0 && at.at === 0 && at.tabs.every((t) => t.whole && !t.cut && t.lines === 1 && t.high >= 44) && at.row[1] <= at.pane[1], "on a phone, the account pane: a tab is not whole within the pane with its name whole on one line (the row has to be moved along to read one), or is lower than 44 px", at);
            await page.close();
        }

        // ---- "nochart": AN EMPTY CHART SAYS SO IN WORDS, WHOLE, ON A PHONE (a market with no trade yet: `candles=0`): "No
        // trades yet" stands whole within the plot and within the window, on top at its own middle; the small sign over
        // the words keeps its size and does not push them out.
        if (part("nochart") && narrow) {
            const page = await fresh("flags=network&candles=0", { tab: "chart", there: "#plot .empty" });
            const at = await page.evaluate(() => {
                const plot = document.querySelector("#plot"), p = plot.getBoundingClientRect(), empty = plot.querySelector(".empty"), sign = empty.querySelector("svg")?.getBoundingClientRect() ?? null, words = document.createRange(), four = (b) => [b.left, b.top, b.right, b.bottom].map((v) => Math.round(v)); // prettier-ignore
                const text = [...empty.childNodes].find((n) => n.nodeType === 3 && n.textContent.trim());
                if (!text) return { says: empty.textContent, words: null };
                words.selectNodeContents(text);
                const w = words.getBoundingClientRect(), on = document.elementFromPoint((w.left + w.right) / 2, (w.top + w.bottom) / 2); // prettier-ignore
                return { says: text.textContent, words: four(w), plot: four(p), sign: sign && [Math.round(sign.width), Math.round(sign.height)], inPlot: w.width > 0 && w.left >= p.left - 0.5 && w.right <= p.right + 0.5 && w.top >= p.top - 0.5 && w.bottom <= p.bottom + 0.5, inWindow: w.top >= 0 && w.bottom <= innerHeight + 0.5 && w.left >= 0 && w.right <= innerWidth + 0.5, onTop: !!on && empty.contains(on), lines: words.getClientRects().length, under: !sign || w.top >= sign.bottom - 0.5, holds: [plot.scrollWidth - plot.clientWidth, plot.scrollHeight - plot.clientHeight] };
            });
            ok(at.says === "No trades yet" && !!at.words && at.inPlot && at.inWindow && at.onTop && at.lines === 1 && at.under && !!at.sign && at.sign[0] <= 64 && at.sign[1] <= 64 && at.holds.every((v) => v <= 0), 'on a phone, a chart with no trade yet: "No trades yet" is not said whole within the plot and the window on one line, on top at its own middle, under a small sign that keeps its size', at);
            await page.close();
        }

        // ---- "same": THE ORDER BUTTON STANDS AT THE SAME PLACE IN BOTH FORMS wherever its box is kept at the window's foot:
        // the room under the button is of one height in Spot and in Margin (in Margin what a refusal offers is pressed
        // there, in Spot it is what a press was answered with). Measured in a window lower than either form (560 high),
        // so that both boxes are kept: the button's top edge and its height are the same to half a pixel.
        if (part("same") && narrow) {
            const at = {};
            for (const form of ["spot", "margin"]) {
                const page = await fresh(`flags=network&margin=none&form=${form}`, { high: 560 });
                await page.waitForSelector("#form #go");
                await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
                at[form] = await page.evaluate(() => { const go = document.querySelector("#go").getBoundingClientRect(), box = document.querySelector("#gobox").getBoundingClientRect(), tenth = (v) => Math.round(v * 10) / 10; return { top: tenth(go.top), high: tenth(go.height), box: tenth(box.height), kept: Math.abs(box.bottom - innerHeight) <= 0.5 && document.querySelector("#form").getBoundingClientRect().bottom > innerHeight, scrolled: Math.round(scrollY) }; }); // prettier-ignore
                await page.close();
            }
            ok(at.spot.kept && at.margin.kept && at.spot.scrolled === 0 && at.margin.scrolled === 0, "on a phone, a window 560 high: the walk's premise, both forms longer than the window, the button's box kept at its foot", at);
            ok(Math.abs(at.spot.top - at.margin.top) <= 0.5 && Math.abs(at.spot.high - at.margin.high) <= 0.5 && Math.abs(at.spot.box - at.margin.box) <= 0.5, "on a phone: the order button does not stand at the same place in Spot and in Margin where its box is kept at the window's foot (the room under it is not of one height)", at);
        }

        // ---- "offer": WHAT STANDS UNDER THE ORDER BUTTON IS PRESSED CLEAR OF IT. What a refusal offers in the margin form
        // ("Max ..."), and "Details" under the button of either form (a reading that could not be had): the press of each
        // is 44 px high at least, begins 8 px or more under the button's lower edge, and no part of it lies on the
        // button; between the two a press is nobody's. MEASURED BY PRESSES: point by point up and down from the middle
        // of what is pressed, as far as the press is still its own.
        if (part("offer") && narrow) {
            const area = (page, selector) =>
                page.evaluate((s) => {
                    const it = document.querySelector(s), go = document.querySelector("#go"), g = go.getBoundingClientRect(), b = it.getBoundingClientRect(), x = b.left + b.width / 2, mid = (b.top + b.bottom) / 2; // prettier-ignore
                    const whose = (y) => { const e = document.elementFromPoint(x, y); return !e ? "nothing" : it.contains(e) ? "its own" : go.contains(e) ? "the button's" : "another's"; }; // prettier-ignore
                    let top = mid, bottom = mid; // prettier-ignore
                    while (top - 0.5 >= 0 && whose(top - 0.5) === "its own") top -= 0.5;
                    while (bottom + 0.5 <= innerHeight - 0.5 && whose(bottom + 0.5) === "its own") bottom += 0.5;
                    return { says: it.textContent.replace(/\s+/g, " ").trim(), button: [Math.round(g.top * 10) / 10, Math.round(g.bottom * 10) / 10], press: [top, bottom], high: bottom - top + 0.5, gap: Math.round((top - g.bottom) * 10) / 10, between: [1, 3, 5, 7].map((d) => whose(g.bottom + d)), onButton: [1, 10, 20].map((d) => whose(g.bottom - d)), window: innerHeight, scrolled: Math.round(scrollY) };
                }, selector);
            const clear = (at) => at.gap >= 7.5 && at.high >= 43.5 && at.between.every((w) => w !== "its own" && w !== "the button's") && at.onButton.every((w) => w === "the button's");
            {
                const page = await fresh("flags=network&form=margin&margin=long&type=market&amount=1");
                await page.waitForSelector("#gobox #o-most", { timeout: 10000 }).catch(() => null);
                ok((await page.locator("#gobox #o-most").count()) === 1 && (await page.isDisabled("#go")), "on a phone, the margin form, an order the exchange would refuse: the walk's premise, the button off and the most that passes offered under it", await page.evaluate(() => document.querySelector("#gobox")?.textContent ?? null));
                const at = await area(page, "#o-most");
                ok(/^Max [\d,.]+ BTC$/.test(at.says) && clear(at), "on a phone, the margin form: the press of what a refusal offers does not begin 8 px or more under the order button, is under 44 px high, or lies partly on the button", at);
                await page.close();
            }
            for (const form of ["margin", "spot"]) {
                const page = await typedOrder(`flags=network&form=${form}&margin=long&unread=lost`, { amount: "0.01", read: false });
                await page.waitForSelector("#gobox .det", { timeout: 10000 }).catch(() => null);
                ok((await page.locator("#gobox .det").count()) === 1, `on a phone, the ${form} form, a reading that could not be had: the walk's premise, "Details" under the button`, await page.evaluate(() => document.querySelector("#gobox")?.textContent ?? null));
                const at = await area(page, "#gobox .det");
                ok(at.says === "Details" && clear(at), `on a phone, the ${form} form: the press of "Details" under the order button does not begin 8 px or more under it, is under 44 px high, or lies partly on the button`, at);
                await page.close();
            }
        }

        // ---- "bals": IN BALANCES ON A PHONE WHAT CAN BE DONE WITH A TOKEN IS ONE ROW OF PRESSES (Deposit, Withdraw, Transfer
        // beside one another, under the token and its figures), each whole within the pane, 44 px high, its word whole;
        // and no figure and no name of a row is cut: each figure stands whole under its heading, the table no wider than
        // its pane.
        if (part("bals") && narrow) {
            const page = await fresh("flags=network&margin=long&atab=balances", { tab: "account", there: "#acct table.bals tbody tr" });
            await page.waitForSelector("#acct [data-move]");
            const at = await page.evaluate(() => {
                const pane = document.querySelector("#acct"), p = pane.getBoundingClientRect(), tenth = (v) => Math.round(v * 10) / 10, heads = [...pane.querySelectorAll("table.bals thead th")].filter((h) => h.getBoundingClientRect().width > 0); // prettier-ignore
                const inside = (b) => b.width > 0 && b.left >= p.left - 0.5 && b.right <= p.right + 0.5;
                return {
                    holds: pane.scrollWidth - pane.clientWidth, heads: heads.map((h) => h.textContent),
                    rows: [...pane.querySelectorAll("table.bals tbody tr")].map((row) => {
                        const cells = [...row.querySelectorAll("td")].filter((c) => c.getBoundingClientRect().width > 0 && !c.classList.contains("act")), acts = [...row.querySelectorAll("td.act button")].map((b) => ({ says: b.textContent, b: b.getBoundingClientRect(), cut: b.scrollWidth > b.clientWidth })); // prettier-ignore
                        const name = row.querySelector("td.tk .tok .nm"), figures = cells.slice(1); // prettier-ignore
                        return {
                            token: name?.textContent ?? null, coin: !!row.querySelector("td.tk .tok .coin"), nameCut: !!name && name.scrollWidth > name.clientWidth, nameIn: !!name && inside(name.getBoundingClientRect()),
                            figures: figures.map((c, i) => { const words = document.createRange(); words.selectNodeContents(c); const w = words.getBoundingClientRect(), h = heads[i + 1]?.getBoundingClientRect(); return { says: c.textContent, whole: inside(w) && c.scrollWidth <= c.clientWidth && w.left >= c.getBoundingClientRect().left - 0.5, lines: (() => { const mids = []; for (let all = document.createTreeWalker(c, NodeFilter.SHOW_TEXT), n = all.nextNode(); n; n = all.nextNode()) { const text = document.createRange(); text.selectNodeContents(n); for (const x of text.getClientRects()) if (x.width > 0) mids.push((x.top + x.bottom) / 2); } mids.sort((p, q) => p - q); return mids.filter((m, i) => i === 0 || m - mids[i - 1] > 6).length; })(), under: !!h && Math.abs(w.right - (h.right - parseFloat(getComputedStyle(heads[i + 1]).paddingRight))) <= 1.5, clear: !name || w.left >= name.getBoundingClientRect().right - 0.5 || i > 0 }; }),
                            acts: acts.map((a) => ({ says: a.says, top: tenth(a.b.top), high: tenth(a.b.height), whole: inside(a.b), cut: a.cut })), oneRow: acts.every((a) => Math.abs(a.b.top - acts[0].b.top) <= 0.5), apart: acts.every((a, i) => i === 0 || a.b.left >= acts[i - 1].b.right - 0.5),
                            under: acts.length > 0 && cells.every((c) => c.getBoundingClientRect().bottom <= acts[0].b.top + 0.5),
                            // (what the token's cell says more than its name, what a pool's shares are worth, stands under the name and within the cell)
                            more: [...row.querySelector("td.tk").children].slice(1).filter((e) => e.getBoundingClientRect().width > 0).map((e) => { const b = e.getBoundingClientRect(), first = row.querySelector("td.tk").children[0].getBoundingClientRect(), cell = row.querySelector("td.tk").getBoundingClientRect(); const words = document.createRange(); words.selectNodeContents(e); const w = words.getBoundingClientRect(); return { says: e.textContent, under: b.top >= first.bottom - 0.5, whole: b.left >= cell.left - 0.5 && b.right <= cell.right + 0.5 && w.left >= cell.left - 0.5 && w.right <= cell.right + 0.5 && [...e.querySelectorAll(".nm")].every((n) => n.scrollWidth <= n.clientWidth) }; }),
                        }; // prettier-ignore
                    }),
                };
            });
            const full = at.rows.filter((r) => r.acts.some((a) => a.says === "Transfer"));
            ok(sameAs(at.heads.map((h) => h.replace(/BTC.*$/, "")), ["Token", "Spot", "Margin"]) && full.length >= 1 && full.every((r) => sameAs(r.acts.map((a) => a.says), ["Deposit", "Withdraw", "Transfer"])), "on a phone, Balances: the walk's premise, the columns Token, Spot and Margin, and a token with Deposit, Withdraw and Transfer", { heads: at.heads, rows: at.rows.map((r) => [r.token, r.acts.map((a) => a.says)]) });
            ok(at.rows.every((r) => r.oneRow && r.apart && r.under && r.acts.every((a) => a.whole && !a.cut && a.high >= 43.5)), "on a phone, Balances: what can be done with a token is not one row of presses under its figures, each whole within the pane, its word whole, 44 px high", at.rows.map((r) => ({ token: r.token, oneRow: r.oneRow, apart: r.apart, under: r.under, acts: r.acts })));
            ok(at.holds <= 0 && at.rows.every((r) => r.coin && !r.nameCut && r.nameIn && r.figures.length === 2 && r.figures.every((f) => f.whole && f.lines === 1 && f.under && f.clear)), "on a phone, Balances: a figure or a name of a row is cut or wrapped, a figure does not stand under its heading, or the table is wider than its pane", { holds: at.holds, rows: at.rows.map((r) => ({ token: r.token, coin: r.coin, nameCut: r.nameCut, nameIn: r.nameIn, figures: r.figures })) });
            ok(at.rows.some((r) => r.more.length > 0) && at.rows.every((r) => r.more.every((m) => m.under && m.whole)), "on a phone, Balances: what a pool's shares are worth does not stand under their name, whole within the token's cell (or the walk's premise, a row of a pool's shares that says it, is not there)", at.rows.filter((r) => r.more.length).map((r) => ({ token: r.token, more: r.more })));
            await page.close();
        }

        if (ONLY) {
            results.push(`done  ${where}: ${checks} checks`);
            await context.close();
            continue;
        }

        // ---- NO CONTROL OF THE FORM UNDER THE KEPT BOX. The order button's box stays at the window's bottom edge; what is
        // in view ends at its top edge. A control brought into view (scrolled to, from above and from below; or tabbed
        // to) stands wholly within the window and above the box, itself on top at its own centre; what a press or a
        // choice opens (Advanced's fields, the date of "A date", the fields of an order type) stands so at once, the
        // walk not scrolling; and a press at the date field's place goes to the date field, never to the button.
        {
            /**
             * The controls of the form that are drawn, each marked to be found again. And THE LINES' BOX WHERE THE LINES ARE
             * HELD (the "held" part): it takes the focus, so that the keys scroll it, and is a stop like the others.
             */
            const controls = (page) =>
                page.evaluate(() =>
                    [...document.querySelectorAll("#form input, #form select, #form button, #form #mlines[tabindex]")]
                        .filter((e) => e.getBoundingClientRect().width > 0)
                        .map((e, i) => {
                            e.setAttribute("data-walk", String(i));
                            return { at: `#form [data-walk="${i}"]`, name: e.id || e.getAttribute("aria-label") || e.textContent.trim().slice(0, 24), off: e.disabled };
                        }),
                );
            /** Where a control is: wholly within the window and above the kept box (or in it), and itself on top at its centre. */
            const measure = (s) => {
                const e = document.querySelector(s), kept = document.querySelector("#gobox").getBoundingClientRect(); // prettier-ignore
                if (!e) return { there: false, whole: false, itself: false };
                // (the point asked: the control's centre; of the head's own press, a short phone window's, its chevron: the margin level's row lies over the head's middle)
                const b = e.getBoundingClientRect(), top = document.elementFromPoint(e.id === "mfold" ? b.right - 16 : b.left + b.width / 2, b.top + b.height / 2), inBox = !!e.closest("#gobox"); // prettier-ignore
                // (a narrow window keeps the row of the page's tabs at its top edge: what is in view begins under it)
                const row = document.querySelector("#ntabs")?.getBoundingClientRect(), begins = row && row.height > 0 ? Math.max(0, row.bottom) : 0; // prettier-ignore
                return {
                    there: true, top: Math.round(b.top), bottom: Math.round(b.bottom), begins: Math.round(begins), box: Math.round(kept.top), window: window.innerHeight, moved: Math.round(window.scrollY),
                    whole: b.height > 0 && b.top >= begins - 0.5 && b.bottom <= window.innerHeight + 0.5 && (inBox || b.bottom <= kept.top + 0.5),
                    itself: !!top && (e === top || e.contains(top)), on: top ? top.id || top.tagName.toLowerCase() : null,
                };
            }; // prettier-ignore
            const place = (page, selector) => page.evaluate(measure, selector);
            /**
             * The same of the control that took the focus, once the window stands still (a browser brings what has the
             * focus a moment after the key, WebKit does): read when it has stood right for two frames, or wrong and
             * unmoved for twelve.
             */
            const focused = async (page, selector) => {
                await page.waitForFunction(([read, s]) => {
                    const at = (0, eval)(`(${read})`)(s), stands = `${s} ${at.top} ${at.moved}`, w = window; // prettier-ignore
                    w.walkStill = w.walkStands === stands ? w.walkStill + 1 : 0;
                    w.walkStands = stands;
                    return w.walkStill >= (at.there && at.whole && at.itself ? 1 : 12);
                }, [measure.toString(), selector], { timeout: 1500, polling: "raf" }).catch(() => {}); // prettier-ignore
                return place(page, selector);
            };
            /** Scrolled to, as far as it needs and no further: what a person's scrolling ends at once the control is seen. */
            const bring = async (page, selector) => {
                await page.evaluate((s) => document.querySelector(s)?.scrollIntoView({ block: "nearest" }), selector);
                return place(page, selector);
            };
            const right = (at) => at.there && at.whole && at.itself;
            let hidden = 0, crossed = 0, stops = 0; // prettier-ignore
            /** Every control of the form as it stands: scrolled to going down, scrolled to going up, and tabbed to. */
            const sweep = async (page, state) => {
                const all = await controls(page), bad = [];
                if (all.some((c) => c.name === "mlines")) stops++;
                await page.evaluate(() => window.scrollTo(0, 0));
                for (const c of all) {
                    // (at the page's top, before anything is scrolled to: is it under the box, or below the window?)
                    const before = await place(page, c.at);
                    if (before.there && !before.whole) hidden++;
                    const at = await bring(page, c.at);
                    if (!right(at)) bad.push(["down", c.name, at]);
                }
                await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
                for (const c of [...all].reverse()) {
                    const at = await bring(page, c.at);
                    if (!right(at)) bad.push(["up", c.name, at]);
                }
                ok(all.length >= 9 && bad.length === 0, `a control scrolled to is not wholly above the kept box, itself at its centre: ${state}`, bad.length ? bad.slice(0, 4) : all.length);
                // (tabbed to: from the form's first control on, to the last; each as the browser brings it)
                await page.evaluate(() => window.scrollTo(0, 0));
                const can = all.filter((c) => !c.off), reached = [], under = [];
                await page.focus(can[0].at);
                for (let i = 0; i < can.length + 4; i++) {
                    const on = await page.evaluate(() => { const e = document.activeElement; return e && e.closest("#form") ? `#form [data-walk="${e.getAttribute("data-walk")}"]` : null; }); // prettier-ignore
                    if (!on) break;
                    reached.push(on);
                    const at = await focused(page, on);
                    if (!right(at)) under.push([can.find((c) => c.at === on)?.name ?? on, at]);
                    await page.keyboard.press(TAB);
                }
                ok(reached.length === can.length && can.every((c) => reached.includes(c.at)), `tabbing does not reach every control of the form that is on: ${state}`, { reached: reached.length, on: can.length, not: can.filter((c) => !reached.includes(c.at)).map((c) => c.name) });
                // (and tabbed back, from the last to the first, the window at its end)
                await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
                await page.focus(can[can.length - 1].at);
                for (let i = 0; i < can.length + 4; i++) {
                    const on = await page.evaluate(() => { const e = document.activeElement; return e && e.closest("#form") ? `#form [data-walk="${e.getAttribute("data-walk")}"]` : null; }); // prettier-ignore
                    if (!on) break;
                    const at = await focused(page, on);
                    if (!right(at)) under.push(["back", can.find((c) => c.at === on)?.name ?? on, at]);
                    await page.keyboard.press("Shift+" + TAB);
                }
                ok(under.length === 0, `a control tabbed to is not wholly above the kept box, itself at its centre: ${state}`, under.slice(0, 4));
                await page.evaluate(() => window.scrollTo(0, 0));
            };
            /** What a press or a choice has just opened: each of them stands right, the walk not having scrolled. */
            const opened = async (page, selectors, what) => {
                const at = [];
                for (const s of selectors) at.push([s, await place(page, s)]);
                ok(at.every(([, a]) => right(a)), `${what}: what it opened is not wholly in view above the kept box at once`, at.filter(([, a]) => !right(a)));
            };
            /** A press of a control the way a person does it: scrolled to until it is seen, and then pressed. */
            const reach = async (page, selector) => {
                const at = await bring(page, selector);
                ok(right(at), `${selector} is pressed but could not be brought into view above the kept box`, at);
                await page.click(selector);
            };
            for (const mode of ["Spot", "Margin"]) {
                const spot = mode === "Spot";
                // (the Spot form takes nothing from the address: what the walk needs in it is typed)
                const begin = async (query) => {
                    const page = await open(query);
                    if (spot) {
                        await reach(page, "#modes button:first-child");
                        await page.waitForFunction(() => document.querySelector("#form").getAttribute("data-mode") !== "margin");
                    }
                    ok(((await page.getAttribute("#form", "data-mode")) === "margin") === !spot, `the form is not in ${mode}`);
                    return page;
                };
                // -- a limit order: closed, Advanced opened, and each choice of Expires
                let page = await begin("margin=none&type=limit");
                await reach(page, "#amount");
                await page.fill("#amount", "0.01");
                await page.waitForFunction(() => !document.querySelector("#go").disabled);
                await sweep(page, `${mode}, a limit order`);
                await reach(page, "#adv");
                await page.waitForFunction(() => document.querySelector("#expires"));
                await opened(page, ["#kind", "#kindinfo", "#expires"], `${mode}, Advanced pressed`);
                for (const choice of await page.evaluate(() => [...document.querySelectorAll("#expires option")].map((o) => o.value))) {
                    await reach(page, "#expires");
                    await page.selectOption("#expires", choice);
                    if (choice === "custom") {
                        // THE DATE FIELD, RIGHT AFTER "A date" IS CHOSEN: there at once, and a press at its place is its own
                        await page.waitForFunction(() => document.querySelector("#expat"));
                        await opened(page, ["#expat", "#expires"], `${mode}, "A date" chosen`);
                        const date = await page.evaluate(() => { const b = document.querySelector("#expat").getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; }); // prettier-ignore
                        ok(!(await page.isDisabled("#go")), `${mode}: the order's button is off, and a press that reached it would not be told from one that did not`, await page.textContent("#go"));
                        await page.mouse.click(date.x, date.y);
                        const after = await page.evaluate(() => ({ focus: document.activeElement?.id ?? null, amount: document.querySelector("#amount").value, toast: document.querySelector("#toast")?.textContent ?? null }));
                        ok(after.focus === "expat" && after.amount === "0.01" && after.toast === null, `${mode}: a press at the date field's place did not go to the date field (an order left, or the field has no focus)`, after);
                        // (A FIELD HALF UNDER THE BOX, PRESSED WHERE IT IS SEEN: once the press is over it is wholly above. The
                        // window is put so that the box's top edge crosses the date field, where it can be.)
                        const half = await page.evaluate(() => {
                            document.activeElement?.blur();
                            const edge = () => document.querySelector("#gobox").getBoundingClientRect().top, field = () => document.querySelector("#expat").getBoundingClientRect(); // prettier-ignore
                            window.scrollBy(0, field().top + field().height / 2 - edge());
                            const b = field();
                            return { crossed: b.top < edge() - 8 && b.bottom > edge() + 8, x: b.left + b.width / 2, y: b.top + 6 };
                        });
                        if (half.crossed) {
                            crossed++;
                            await page.mouse.click(half.x, half.y);
                            const at = await focused(page, "#expat");
                            ok(right(at) && (await page.evaluate(() => document.activeElement?.id)) === "expat", `${mode}: a field pressed where it was seen, half under the kept box, is not wholly above it once the press is over`, at);
                        }
                    }
                    await sweep(page, `${mode}, Advanced open, Expires ${choice}`);
                }
                await page.close();
                // -- a market order with Advanced open (the worst price, all or nothing); then the order types' own fields
                page = await begin("margin=none&type=limit");
                await reach(page, ".types button:nth-child(2)");
                await reach(page, "#amount");
                await page.fill("#amount", "0.01");
                await reach(page, "#adv");
                await page.waitForFunction(() => document.querySelector("#whole"));
                await opened(page, ["#worst", "#whole"], `${mode}, a market order, Advanced pressed`);
                await sweep(page, `${mode}, a market order, Advanced open`);
                // (Limit again, Advanced still open: its fields are the limit order's)
                await reach(page, ".types button:nth-child(1)");
                await page.waitForFunction(() => document.querySelector("#expires"));
                await opened(page, ["#kind", "#expires"], `${mode}, Limit pressed with Advanced open`);
                if ((await page.locator(".types button:nth-child(3)[aria-pressed]:not(:disabled)").count()) === 1) {
                    await reach(page, ".types button:nth-child(3)");
                    await page.waitForFunction(() => !document.querySelector("#adv"));
                    // (THE SPOT FORM KEEPS ITS PRICE AT THE PRESS OF STOP, and a stop's trigger is read as it is typed: the
                    // plugin is asked once, and until it has answered the button is off and says that the page is asking.
                    // The controls are listed after that moment, as before a limit order's sweep: listed inside it, the
                    // button is counted off and then tabbed to. The Margin form empties the price there, and its button
                    // stays off until one is typed.)
                    if (spot) await page.waitForFunction(() => !document.querySelector("#go").disabled);
                    else await opened(page, ["#worst"], `${mode}, Stop pressed`);
                    await sweep(page, `${mode}, a stop`);
                    await reach(page, ".types button:nth-child(1)");
                    await page.waitForFunction(() => document.querySelector("#adv"));
                    await opened(page, ["#total", "#adv"], `${mode}, Limit pressed after a stop`);
                } else ok(spot, `${mode}: the Stop tab is not there to be walked`);
                await page.close();
                // -- the same change of order type with Advanced closed: what a stop leaves out comes back in view
                page = await begin("margin=none&type=limit");
                if ((await page.locator(".types button:nth-child(3)[aria-pressed]:not(:disabled)").count()) === 1) {
                    await reach(page, ".types button:nth-child(3)");
                    await page.waitForFunction(() => !document.querySelector("#adv"));
                    if (!spot) await opened(page, ["#worst"], `${mode}, Stop pressed, Advanced closed`);
                    await reach(page, ".types button:nth-child(1)");
                    await page.waitForFunction(() => document.querySelector("#adv"));
                    await opened(page, ["#total", "#adv"], `${mode}, Limit pressed after a stop, Advanced closed`);
                }
                await page.close();
            }
            // -- Margin's own lines, and what a refusal offers (in the room under the button): measured again
            for (const [state, query] of [["a position, what the order does to it", "margin=long&type=limit&amount=0.01"], ["the tallest refusal", "margin=long&type=limit&side=sell&price=70000&amount=0.2"], ["a refusal that offers the most", "margin=long&type=market&amount=1"]]) {
                const page = await open(query);
                if (state === "a refusal that offers the most") ok((await page.locator("#gobox #o-most").count()) === 1, "the refusal's offer is not in the kept box");
                await reach(page, "#adv");
                await page.waitForFunction(() => document.querySelector("#advbox input, #advbox select"));
                await sweep(page, `Margin, ${state}, Advanced open`);
                await page.close();
            }
            // -- a refusal that comes while the amount is typed: what it offers stands in the room under the button, which is
            // there with nothing in it too: the box is as high as it was, and what is in view ends at it
            {
                const page = await open("margin=long&type=market");
                await reach(page, "#adv");
                await page.waitForFunction(() => document.querySelector("#whole"));
                const before = await page.evaluate(() => document.querySelector("#gobox").getBoundingClientRect().height);
                await reach(page, "#amount");
                await page.fill("#amount", "1");
                await page.waitForFunction(() => document.querySelector("#gobox #o-most"));
                const grown = await page.evaluate(() => document.querySelector("#gobox").getBoundingClientRect().height);
                ok(Math.abs(grown - before) < 0.05, "the kept box is not as high with what the refusal offers as without it", { before, grown });
                await sweep(page, "Margin, a refusal come while typing, Advanced open");
                await page.close();
            }
            // (the measure means something only where a control stood under the box, or below the window, before it was
            // brought. In three columns that is a window of 800: in one of 900 the margin form, denser under 940, has
            // no control under the box in any state walked here, and only its lines are. On a phone it is the short
            // window, 670: in one of 844 every state walked here fits the window whole since the price's label stands
            // inside its box, and no control is under the box.)
            ok(hidden > 0 || height > 800, "no control was ever out of view before it was scrolled to: the walk did not measure a kept box that covers", hidden);
            // (a window higher than 800 has the date field above the box as the page opens: there is nothing to cross there)
            if (height <= 800) ok(crossed > 0, "the kept box never crossed the date field: the walk did not measure a press on a field half under it", crossed);
            // (and in a wide window 800 high the lines of a limit order with an expiry are held: their box was one of the stops)
            if (!narrow && height === 800) ok(stops > 0, "the lines' box was never one of the form's stops: the walk did not scroll and tab to lines that are held", stops);
        }
        if (keptOnly) {
            results.push(`done  ${where}: ${checks} checks`);
            await context.close();
            continue;
        }

        // ---- the order button, in each state
        let taller = 0;
        for (const [state, query] of STATES) {
            const page = await open(query);
            ok((await page.getAttribute("#form", "data-mode")) === "margin", `the form is not in Margin: ${state}`);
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
            // (ON A PHONE the margin form at its tallest ends within a window 844 high since 23 Dec: the head's last two lines
            // share one, and the order's lines give way to the window. The button that sticks is measured there in a
            // lower window, 560 high, where the form does end under it.)
            if (narrow) {
                await page.setViewportSize({ width, height: 560 });
                await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
                if ((await inView(page, "an expiry set, in a window 560 high")).formUnder > 0) taller++;
            }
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
            await inView(page, "Spot, Advanced open and an expiry set");
            // (on a phone the spot form at its tallest ends within a window 844 high, Advanced being a press of the row of
            // kinds: its button that sticks is measured in a window 560 high, where the form ends under it)
            if (narrow) {
                await page.setViewportSize({ width, height: 560 });
                await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
                const low = await inView(page, "Spot, Advanced open and an expiry set, in a window 560 high");
                ok(low.formUnder > 0, "the spot form is not taller than a window 560 high at its tallest: the walk did not measure its button that sticks", low);
            }
            await page.close();
        }

        // ---- the strip: the same one row in Margin as in Spot
        if (!narrow) {
            const page = await open("margin=long");
            const tall = () => page.evaluate(() => Math.round(document.querySelector("#strip").getBoundingClientRect().height));
            const margin = await tall();
            await press(page, "#modes button:first-child");
            const spot = await tall();
            ok(margin === spot, "the strip is not the same row in Margin as in Spot", { margin, spot });
            await page.close();
        }

        // ---- THE POSITIONS TAB'S COUNT IS OF WHAT ITS PANE LISTS: collateral held with nothing owed is no position (no
        // count; the pane says there is none); a loan is one, and its row is there.
        for (const [state, query, want] of [["collateral and nothing owed", "margin=none", { count: null, rows: 0, none: true }], ["a loan", "margin=long", { count: "1", rows: 1, none: false }]]) {
            const page = await context.newPage();
            await page.goto(`file://${FILE}?tick=off&${query}&atab=positions${narrow ? "&tab=account" : ""}`);
            await page.waitForSelector("#nopos, #positions .pm");
            const tab = await page.evaluate(() => ({ count: document.querySelector("#n-pos")?.textContent ?? null, rows: document.querySelectorAll("#positions .pm").length, none: !!document.querySelector("#nopos") }));
            ok(JSON.stringify(tab) === JSON.stringify(want), `the Positions tab's count is not of what its pane lists: ${state}`, tab);
            await page.close();
        }

        // ---- CLOSE. All, of a long: the sale and its fee are all the account holds of the base token (no more than a
        // fee's rounding is left); the press is answered "Position closed", and the account then owes nothing, holds
        // what the sheet said comes back, and the Positions pane has no row. All, of a short: what is bought is over
        // what is owed by the interest until it lands and by no more; what is left over is what the sheet said. A
        // part: "Position reduced", and the row stays. (The mock applies a press at once and charges no interest
        // between: a close that leaves a loan is held by the page's tests, over a service that does.)
        {
            const account = (page) =>
                page.evaluate(() => {
                    let seen = null;
                    globalThis.exMock.positions(1)((v) => (seen = v.find((p) => p.market === 1) ?? null))();
                    return seen && { base: String(seen.held.base), quote: String(seen.held.quote), owes: seen.owes ? String(seen.owes.amount) : null, day: seen.owes ? String(seen.owes.interest_day) : null };
                });
            const places = (page) => page.evaluate(() => new Promise((done) => globalThis.exMock.markets(100, null)((v) => done(v.filter((m) => m.id === 1).map((m) => [m.base.precision, m.quote.precision])[0]))));
            const atoms = (text, n) => { const [whole, part = ""] = (text ?? "").replace(/[^\d.]/g, "").split("."); return BigInt(whole + part.padEnd(n, "0").slice(0, n)); }; // prettier-ignore
            /** A press of what a person can see (scrolled to first, as a person would), with no wait of a fixed time. */
            const hit = async (page, selector) => {
                await page.locator(selector).scrollIntoViewIfNeeded();
                const it = await seen(page, selector);
                ok(it.there && it.under <= 0 && it.top >= 0 && it.onTop, `${selector} is pressed but is not in view`, it);
                await page.click(selector);
            };
            const sheet = async (query, part) => {
                const page = await context.newPage();
                page.on("pageerror", (e) => ok(false, `a page error at ${query}`, e.message));
                await page.goto(`file://${FILE}?tick=off&${query}&atab=positions${narrow ? "&tab=account" : ""}`);
                await page.waitForSelector("#positions [data-close]");
                const before = await account(page);
                await hit(page, "#positions [data-close]");
                if (part) await hit(page, `#dlg #c-part [data-v="${part}"]`);
                await page.waitForFunction(() => document.querySelector("#dlg #ok") && !document.querySelector("#dlg #ok").disabled && document.querySelector("#c-avg").textContent !== "—");
                const [bp, qp] = await places(page);
                const said = await page.evaluate(() => Object.fromEntries(["c-amount", "c-fee", "c-repays", "c-back"].map((id) => [id, [...(document.querySelector("#" + id)?.querySelectorAll(".of") ?? [])].map((o) => o.textContent)])));
                const figure = await page.evaluate(() => Object.fromEntries(["c-amount", "c-fee"].map((id) => [id, document.querySelector("#" + id)?.firstChild?.textContent ?? ""])));
                return { page, before, bp, qp, said, amount: atoms(figure["c-amount"], bp), fee: figure["c-fee"] };
            };
            const done = async (page) => {
                await hit(page, "#dlg #ok");
                await page.waitForSelector("#toast");
                await page.waitForFunction(() => !document.querySelector("#dlg"));
                return { toast: await page.textContent("#toast"), after: await account(page), rows: await page.locator("#positions .pm").count(), none: await page.locator("#nopos").count(), count: await page.locator("#n-pos").count() };
            };
            // A LONG, ALL
            let at = await sheet("margin=long");
            const held = BigInt(at.before.base), fee = atoms(at.fee, at.bp), left = held - at.amount - fee; // prettier-ignore
            ok(at.amount > 0n && fee > 0n && left >= 0n && left <= 4n, "Close, All, of a long: the sale and its fee are not all the account holds of the base token", { held: String(held), sells: String(at.amount), fee: String(fee), left: String(left) });
            let end = await done(at.page);
            ok(end.toast === "Position closed" && end.after && end.after.owes === null && BigInt(end.after.base) === left && end.rows === 0 && end.none === 1 && end.count === 0, "Close, All, of a long: a loan or more of the base token than a fee's rounding stands after it, or the page does not say it is closed", { ...end, left: String(left) });
            const back = atoms(at.said["c-back"][0], at.qp), got = BigInt(end.after?.quote ?? 0); // prettier-ignore
            ok(at.said["c-back"].length === (left > 0n ? 2 : 1) && got - back <= 10n ** BigInt(at.qp - 2) && back - got <= 10n ** BigInt(at.qp - 2), "Close, All, of a long: what the sheet said comes back is not what the account then holds", { said: at.said["c-back"], holds: end.after });
            await at.page.close();
            // A SHORT, ALL
            at = await sheet("margin=short");
            const owed = BigInt(at.before.owes), day = BigInt(at.before.day), over = at.amount - owed; // prettier-ignore
            ok(over >= 1n && over <= (day * 1200n) / 86400n + 2n, "Close, All, of a short: what is bought is not what is owed with the interest until it lands, or is more than that", { owed: String(owed), buys: String(at.amount), day: String(day) });
            end = await done(at.page);
            ok(end.toast === "Position closed" && end.after && end.after.owes === null && BigInt(end.after.base) === over && end.rows === 0 && end.none === 1, "Close, All, of a short: a loan stands after it, or what is left over is not what was bought over the loan, or the page does not say it is closed", { ...end, over: String(over) });
            ok(at.said["c-back"].length === 2 && atoms(at.said["c-back"][1], at.bp) === over, "Close, All, of a short: the sheet does not say what is left over of the base token", at.said["c-back"]);
            await at.page.close();
            // A PART
            at = await sheet("margin=long", 50);
            end = await done(at.page);
            ok(end.toast === "Position reduced" && end.after && end.after.owes !== null && end.rows === 1 && end.count === 1, "Close 50%: the page does not say the position is reduced, or its row is gone", end);
            await at.page.close();
        }

        // ---- A MARKET ORDER THE MARKET FILLS ONLY IN PART says before the press how much of it trades and how much
        // comes back: the two figures make the amount typed, and stand over the trade's price. An order filled whole
        // has neither line.
        for (const [side, word, query, typed] of [["BUY", "Buys", "margin=small&type=market&side=buy&amount=5", 5], ["SELL", "Sells", "margin=long&type=market&side=sell&amount=5", 5], ["BUY", null, "margin=small&type=market&side=buy&amount=0.5", 0.5]]) {
            const page = await open(query);
            await page.waitForFunction(() => document.querySelector("#est") && document.querySelector("#est").textContent !== "—");
            const lines = await page.evaluate(() => {
                const figure = (id) => { const e = document.querySelector(id); return e ? Number(e.firstChild.textContent.replaceAll(",", "")) : null; }; // prettier-ignore
                return { ids: [...document.querySelectorAll("#mlines > div")].map((d) => d.id), word: document.querySelector("#l-part")?.textContent ?? null, back: document.querySelector("#l-returned")?.textContent ?? null, trades: figure("#part"), returned: figure("#returned"), tokens: [...document.querySelectorAll("#part .tok, #returned .tok")].map((t) => t.textContent) };
            });
            const at = (id) => lines.ids.indexOf(id);
            const twice = await page.evaluate(() => [...document.querySelectorAll("[id]")].map((e) => e.id).filter((id, i, all) => all.indexOf(id) !== i));
            ok(twice.length === 0, `a ${side}: an id stands twice on the page with the form's lines`, twice);
            if (word) {
                ok(lines.word === word && lines.back === "Returned" && lines.trades > 0 && lines.returned > 0 && Math.abs(lines.trades + lines.returned - typed) < 1e-9, `a ${side} the market fills in part does not say how much trades and how much comes back, the two making the amount typed`, lines);
                ok(at("r-part") >= 0 && at("r-returned") === at("r-part") + 1 && at("r-avg") === at("r-returned") + 1, `a ${side} filled in part: the two lines do not stand together over the trade's price`, lines.ids);
                ok(lines.tokens.length === 2 && lines.tokens.every((t) => t === "BTC"), `a ${side} filled in part: the two figures are not in the market's base token`, lines.tokens);
            } else ok(at("r-part") < 0 && at("r-returned") < 0 && at("r-avg") >= 0, `a ${side} the market fills whole has a line of what comes back`, lines.ids);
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
            ok(num(await page.inputValue("#amount")) > 0 && !(await page.isDisabled("#go")), "the offered most does not pass", [await page.inputValue("#amount"), (await page.textContent("#go")).trim()]);
            await inView(page, "after the offered press");
            await page.close();
            // no amount passes, for the smallest order at that price is too large: no press is offered, and the button says so
            page = await open("margin=waiting&type=limit&amount=0.01");
            const little = (await page.textContent("#go")).trim();
            ok((await page.isDisabled("#go")) && /^Too little in margin for the smallest order \(.+\)$/.test(little) && (await page.locator("#o-most").count()) === 0, "a most under the smallest order is offered, or not said", little);
            // (Max and its parts would each fail: all four are off; and no most is written by the amount)
            const parts = () => page.evaluate(() => ({ on: [...document.querySelectorAll("#form .pct button")].filter((b) => !b.disabled).map((b) => b.textContent), of: document.querySelectorAll("#form .pct button").length, max: document.querySelector("#mmax")?.textContent ?? null }));
            let fills = await parts();
            ok(fills.of === 4 && fills.on.length === 0 && fills.max === null, "Max or a part of it can be pressed where no amount passes (the smallest order is too large)", fills);
            await page.close();
            // no amount passes, for collateral is missing (the smallest order's loan is under the least loan): the button
            // says what is missing, no press is offered that would fail, and the press that mends it is in view and opens
            page = await open("margin=small&type=market&amount=0.01");
            const lacks = (await page.textContent("#go")).trim();
            ok((await page.isDisabled("#go")) && /^[\d,.]+ \S+ more collateral needed$/.test(lacks) && (await page.locator("#o-most, #offers").count()) === 0, "where collateral is missing a press is offered, or what is missing is not said", lacks);
            fills = await parts();
            ok(fills.of === 4 && fills.on.length === 0 && fills.max === null, "Max or a part of it can be pressed where no amount passes (collateral is missing)", fills);
            await press(page, "#mmove");
            ok((await page.locator("#dlg #mv-amt").count()) === 1, "Transfer did not open where collateral is missing");
            await page.close();
            // collateral moved in
            page = await open("margin=long");
            await press(page, "#mmove");
            await page.waitForSelector("#dlg #mv-amt");
            await page.fill("#mv-amt", "100");
            await page.waitForTimeout(400);
            ok(!(await page.isDisabled("#dlg #ok")), "the transfer's button is off", await page.textContent("#dlg #dmsg"));
            await press(page, "#dlg #ok");
            await page.waitForSelector("#toast");
            ok((await page.textContent("#toast")) === "Transferred" && (await page.locator("#dlg").count()) === 0, "the collateral was not moved in", await page.textContent("#toast"));
            await page.close();
        }
        results.push(`done  ${where}: ${checks} checks`);
        await context.close();
    }
    await browser.close();
    launched = null;
}
console.log(results.join("\n"));
console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);
