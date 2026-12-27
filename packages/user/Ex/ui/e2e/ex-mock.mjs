// THE WALK over the mock build (mock-dist/index.html), headless.
//
//   yarn mock && EX_PLAYWRIGHT=<folder> node e2e/ex-mock.mjs
//   EX_ENGINES=chromium,webkit  EX_SIZES=1280x800,390x844  EX_SCHEMES=light,dark  EX_PORT=8898  EX_SHOTS=<folder>
//   EX_FILE=<another build of the page>   EX_WALKS=young,states  (only the walks whose name has one of these words)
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
import zlib from "node:zlib";
import { namesOf, pooled } from "./pooled.mjs";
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
const WALKS = process.env.EX_WALKS ? process.env.EX_WALKS.split(",") : null;
const BASE = `https://127.0.0.1:${PORT}/`;
// THE DEVICE'S ZONE: one where neither the hour nor the minute is UTC's. Every time on the page is this device's.
const ZONE = "Asia/Kolkata";

if (!fs.existsSync(FILE)) throw new Error("no mock build: run `yarn mock` first");

let checks = 0;
const fail = (text) => { throw new Error(text); }; // prettier-ignore
const ok = (cond, text) => { checks++; if (!cond) fail(text); }; // prettier-ignore

const oneLine = (text) => text.replace(/[ \t]*\n[ \t]*/g, " ").trim();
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
                // (a sheet whose rows scroll inside it: the rows too)
                const cut = [...document.querySelectorAll("#acct, dialog[open], dialog[open] .body, #form, #book, #trades")].filter((e) => e.clientWidth > 0 && e.scrollWidth > e.clientWidth + 1).map((e) => `${e.id || "the sheet's rows"} ${e.scrollWidth} in ${e.clientWidth}`);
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
        // (What is read: the words as they are drawn. A token is a box of its own in its line, a coin and a name: the
        // break the browser's reading puts around such a box is no break on the page.)
        text: async (selector) => oneLine(await page.locator(selector).first().innerText()),
        attr: (selector, name) => page.locator(selector).first().getAttribute(name),
        /** The market as the strip names it: its two tokens by their short names. */
        pair: () => page.evaluate(() => [...document.querySelectorAll("#pair .nm")].map((e) => e.textContent).join("/")),
        /** A token of the New market sheet is chosen: its row is pressed, then the entry in the list under it. */
        async pick(id, value) {
            await w.press(`#${id}`);
            await w.press(`#${id}-list [data-v="${value}"]`);
        },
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
        /** A FIELD OF THE SHEET THAT MUST BE FILLED IS EMPTY: its button is off, and its line says nothing (nothing was refused). */
        sheetEmpty: () => w.until("the sheet's button off, and its line saying nothing", async () => (await page.isDisabled("#ok")) && (await w.text("#dmsg")) === ""),
        /**
         * THE SHEET AS IT IS FILLED IN WOULD BE REFUSED: its button is off and its line says why, with no press. The line
         * is in the window, and none of its words is cut off.
         */
        async sheetOff(reason) {
            await w.until(`the sheet's button off, saying: ${reason}`, async () => (await page.isDisabled("#ok")) && (await w.text("#dmsg")) === reason);
            const r = await page.evaluate(() => {
                const line = document.querySelector("#dmsg"), b = line.getBoundingClientRect(); // prettier-ignore
                return { inside: b.width > 0 && b.height > 0 && b.left >= -0.5 && b.top >= -0.5 && b.right <= innerWidth + 0.5 && b.bottom <= innerHeight + 0.5, whole: line.scrollWidth <= line.clientWidth + 1 };
            });
            ok(r.inside, `the sheet's reason is not in the window: ${reason}`);
            ok(r.whole, `the sheet's reason is cut off: ${reason}`);
        },
        toast: (text) => w.until(`toast "${text}"`, async () => (await w.count("#toast")) > 0 && (await w.text("#toast")).includes(text)),
        /**
         * THE ORDER AS TYPED WOULD NOT GO: the form's button is off and `reason` is its own words, with no press; nothing
         * stands under it (but "Details", where `details`). The button is in the window as the window stands (`scrolled`: after the person has scrolled
         * down to it: a form made longer by an order's time is longer than a low window), its words are on one line
         * and none of them cut off, and it is drawn as one that cannot be pressed: not in the colour it has when it
         * can. Answers the words.
         */
        async refused(reason, { scrolled = false, details = false } = {}) {
            const says = typeof reason === "string" ? (text) => text === reason : (text) => reason.test(text);
            await w.until(`the button off, saying: ${reason}`, async () => says(await w.text("#go")) && (await page.isDisabled("#go")));
            if (scrolled) await page.locator("#go").scrollIntoViewIfNeeded();
            const r = await page.evaluate(() => {
                const inside = (e) => { const b = e.getBoundingClientRect(); return b.width > 0 && b.height > 0 && b.left >= -0.5 && b.top >= -0.5 && b.right <= innerWidth + 0.5 && b.bottom <= innerHeight + 0.5; }; // prettier-ignore
                const go = document.querySelector("#go"), words = document.createRange(), box = go.getBoundingClientRect(); // prettier-ignore
                // (the words themselves: where the button holds them in a box of their own, `.says`, what is in that box)
                words.selectNodeContents(go.querySelector(".says") ?? go);
                const lines = new Set([...words.getClientRects()].map((q) => Math.round(q.top))).size, text = words.getBoundingClientRect(); // prettier-ignore
                const off = getComputedStyle(go).backgroundColor, cursor = getComputedStyle(go).cursor; // prettier-ignore
                // (the colour the same button has when it can be pressed: read, and nothing is drawn in between)
                go.disabled = false;
                const on = getComputedStyle(go).backgroundColor;
                go.disabled = true;
                return { go: inside(go), lines, cut: text.left < box.left - 0.5 || text.right > box.right + 0.5 || text.top < box.top - 0.5 || text.bottom > box.bottom + 0.5, on, off, cursor, under: document.querySelector("#msg").textContent };
            });
            ok(r.go, "the button that is off and says why is not in the window");
            ok(r.lines === 1 && !r.cut, `the off button's words are not on one line inside it: "${await w.text("#go")}" (${r.lines} lines${r.cut ? ", cut off" : ""})`);
            // (`details`: a reading that could not be had; what failed it is behind "Details" there, closed, and no word beside it)
            ok(r.under === (details ? "Details" : ""), `${details ? "not Details alone, closed, under the button" : "the reason is said a second time under the button"}: "${r.under}"`);
            ok(r.off !== r.on && r.cursor === "not-allowed", `the button that is off is drawn as one to press (${r.off}; to press: ${r.on}; pointer ${r.cursor})`);
            return w.text("#go");
        },
        /** Nothing is said against the order as typed: the button is its side's (Buy ..., Sell ...) and to press, and nothing stands under it. */
        async goes(what) {
            await w.until(`the button to press: ${what}`, async () => /^(Buy|Sell) /.test(await w.text("#go")) && (await w.text("#msg")) === "" && !(await page.isDisabled("#go")));
        },
        /**
         * THE ORDER FORM'S ADVANCED FOLD, `state`: "closed" or "open", and its words `says` ("Advanced", then what is
         * set inside it while it is closed). It is a button a screen reader is told the state of, at least 44 px high,
         * its words whole inside it. Closed, none of the fold's controls is on the page; open, those of the order's
         * type are shown inside it, under the form's fields and over what the order does and the button.
         * IN A WIDE WINDOW IT IS A LINE OF ITS OWN, as wide as the form's fields, between the fields and what the
         * order does, and says all of `says`. ON A PHONE IT IS A PRESS AT THE RIGHT END OF THE ROW OF KINDS (Limit,
         * Market, ...): it says "Advanced" alone, on the kinds' own line and of their height, its right end the
         * fields' right end, and no kind of the row is cut or lies under it; what is set inside the closed fold is
         * a line of text where the fold's line stood, whole, between the fields and what the order does. THAT LINE
         * BEGINS WITH A CAPITAL: `says` is given as the fold's own line says it ("Advanced · all or nothing"), and
         * on a phone the line of what is set is wanted as "All or nothing".
         */
        async fold(state, says) {
            const open = state === "open";
            // (what is set inside, as a line of its own says it: its first letter a capital)
            const inside = says.split(" · ").slice(1).join(" · "), own = inside.charAt(0).toUpperCase() + inside.slice(1); // prettier-ignore
            const said = () => page.evaluate(() => { const adv = document.querySelector("#adv"); return adv ? { open: adv.getAttribute("aria-expanded"), row: !!adv.closest(".types"), press: adv.textContent, set: document.querySelector("#advset")?.textContent ?? "" } : null; }); // prettier-ignore
            await w.until(`the Advanced fold ${state}, saying: ${says}${narrow && inside ? ` (on a phone "Advanced", and on a line of its own "${own}")` : ""}`, async () => { const now = (await w.count("#adv")) === 1 ? await said() : null; return !!now && now.open === String(open) && (now.row ? now.press === "Advanced" && now.set === own : now.press === says && now.set === ""); }); // prettier-ignore
            const r = await page.evaluate(() => {
                const line = document.querySelector("#adv"), b = line.getBoundingClientRect(), box = document.querySelector("#advbox"), words = document.createRange(); // prettier-ignore
                words.selectNodeContents(line);
                // (A FIELD'S WIDTH: the amount's box; on a phone, where the amount and the total stand side by side in two
                // boxes of half that, the two together, from the left edge of the one to the right edge of the other)
                const amount = document.querySelector("#amount").closest(".inp").getBoundingClientRect(), beside = document.querySelector("#amount").closest(".fld.half") ? document.querySelector("#total")?.closest(".inp").getBoundingClientRect() : null; // prettier-ignore
                const text = words.getBoundingClientRect(), field = { width: (beside ? beside.right : amount.right) - amount.left, right: beside ? beside.right : amount.right }; // prettier-ignore
                const shown = (e) => { const q = e.getBoundingClientRect(); return q.width > 0 && q.height > 0; }; // prettier-ignore
                const market = !document.querySelector("#f-price");
                const between = (q) => q.top >= document.querySelector("#amount").getBoundingClientRect().bottom - 0.5 && q.top >= document.querySelector(".pct").getBoundingClientRect().bottom - 0.5 && q.bottom <= document.querySelector("#r-avail").getBoundingClientRect().top + 0.5 && q.bottom <= document.querySelector("#go").getBoundingClientRect().top + 0.5; // prettier-ignore
                // (in the row of kinds: the kinds beside it, each whole, on one line with it and none under it; what is set inside, said where the line stood)
                const row = line.closest(".types"), kinds = row ? [...row.children].filter((k) => k !== line).map((k) => { const q = k.getBoundingClientRect(); return { says: k.textContent, top: q.top, bottom: q.bottom, right: q.right, cut: k.scrollWidth > k.clientWidth }; }) : [], set = document.querySelector("#advset"), sb = set?.getBoundingClientRect(); // prettier-ignore
                return {
                    tag: line.tagName, controls: line.getAttribute("aria-controls"), boxHidden: box.hidden, boxShown: shown(box), // prettier-ignore
                    w: b.width, h: b.height, field: field.width, cut: text.left < b.left - 0.5 || text.right > b.right + 0.5 || text.top < b.top - 0.5 || text.bottom > b.bottom + 0.5, // prettier-ignore
                    between: between(b), inRow: !!row, says: line.textContent, atEnd: Math.abs(b.right - field.right) <= 1, // prettier-ignore
                    kinds: kinds.length > 0 && kinds.every((k) => !k.cut && Math.abs(k.top - b.top) <= 0.5 && Math.abs(k.bottom - b.bottom) <= 0.5 && k.right <= b.left + 0.5), // prettier-ignore
                    set: set && sb ? { says: set.textContent, between: between(sb), cut: set.scrollWidth > set.clientWidth, press: !!set.closest("button, a") || set.querySelector("button, a") !== null } : null, // prettier-ignore
                    there: ["#kind", "#kindinfo", "#expires", "#worst", "#whole"].filter((s) => document.querySelector(s)).join(" "),
                    inside: (market ? ["#worst", "#whole"] : ["#kind", "#kindinfo", "#expires"]).filter((s) => { const e = document.querySelector(s); return e && shown(e) && box.contains(e); }).join(" "),
                    want: market ? "#worst #whole" : "#kind #kindinfo #expires",
                };
            });
            ok(r.tag === "BUTTON" && r.controls === "advbox", `the fold's line is no button that names what it opens (${r.tag}, ${r.controls})`);
            ok(!r.cut, `the fold's words are cut off: "${says}"`);
            ok(r.inRow === narrow, narrow ? "on a phone Advanced is not a press in the row of the kinds of order" : "in a wide window Advanced is not a line of its own");
            if (r.inRow) {
                ok(r.says === "Advanced" && r.h >= 43.5 && r.w >= 43.5 && r.atEnd && r.kinds, `Advanced in the row of kinds: it does not say "Advanced" alone (${r.says}), is under 44 px (${Math.round(r.w)}x${Math.round(r.h)}), does not end where the fields end, or a kind of the row is cut, lies under it or is not on its line`);
                ok(inside === "" ? r.set === null : !!r.set && r.set.says === own && r.set.between && !r.set.cut && !r.set.press, `what is set inside the closed fold ("${own}") is not said whole, beginning with a capital, on a line of text between the form's fields and what the order does (or a line stands there with nothing set)`, r.set);
            } else {
                ok(r.h >= 43.5 && Math.abs(r.w - r.field) <= 1, `the fold's line is ${Math.round(r.w)}x${Math.round(r.h)} px: not as wide as a field (${Math.round(r.field)}) or under 44 px high`);
                ok(r.between, "the fold's line is not between the form's fields and what the order does");
            }
            if (open) ok(!r.boxHidden && r.boxShown && r.there === r.want && r.inside === r.want, `the fold is open and shows inside it "${r.inside}" (on the page: "${r.there}"), not "${r.want}"`);
            else ok(r.boxHidden && !r.boxShown && r.there === "", `the fold is closed, and on the page are: ${r.there || "its box"}`);
        },
        /**
         * (Narrow; and wide where the device is touched: `touched`.) EVERY TOKEN THAT STANDS IN NO CONTROL IS PRESSED
         * OVER AT LEAST 44 PX each way. MEASURED: from the token's middle, point by point to the left and to the right,
         * then up and down, as far as a press is still the token's. Less than 44 px is allowed only where the way ends
         * at a control or at a chart (which is read by touching it), which keep their own press, or at another token.
         * WHAT IS DRAWN OF A TOKEN IS ITS OWN PRESS: at
         * the middle of its coin and of its name, whatever token stands near. NO CONTROL LOSES A PRESS TO A TOKEN: at
         * its middle and just inside each of its edges the press is not that of a token outside it. AND NOTHING MOVED
         * FOR IT: with the press boxes taken away, every coin and every name is where it was, and no pane holds more
         * than it did.
         */
        async tokenAreas(where, touched = false) {
            if (!narrow && !touched) return;
            const r = await page.evaluate(() => {
                const CONTROL = "button,a,label,summary,[role=option],input,select";
                const shown = (e) => { const b = e.getBoundingClientRect(); return b.width > 0 && b.height > 0 && getComputedStyle(e).visibility !== "hidden" && !e.closest("dialog:not([open])"); }; // prettier-ignore
                const says = (e) => e.textContent.trim().slice(0, 18);
                const small = [], lost = []; // prettier-ignore
                for (const t of document.querySelectorAll(".tok")) {
                    if (t.closest(CONTROL) || !shown(t)) continue;
                    t.scrollIntoView({ block: "center", inline: "nearest" });
                    const b = t.getBoundingClientRect(), cx = b.left + b.width / 2, cy = b.top + b.height / 2; // prettier-ignore
                    for (const part of t.querySelectorAll(":scope > .coin, :scope > .nm, :scope > .nh > .nm")) {
                        const p = part.getBoundingClientRect(), at = document.elementFromPoint(p.left + p.width / 2, p.top + p.height / 2); // prettier-ignore
                        if (p.width > 0 && !(at && t.contains(at))) small.push(`${says(t)}: a press on what is drawn of it is ${at ? `${at.tagName.toLowerCase()}${at.id ? "#" + at.id : ""}'s (${says(at)})` : "nobody's"}`);
                    }
                    /** How far from the middle the press is the token's, going by (dx, dy); and whether what ends it keeps a press of its own. */
                    const reach = (dx, dy) => {
                        for (let n = 0; n <= 60; n++) {
                            const at = document.elementFromPoint(cx + dx * n, cy + dy * n);
                            if (!at || !t.contains(at)) return { far: n - 0.5, kept: !!at && (!!at.closest(CONTROL) || !!at.closest(".tok") || !!at.closest("svg")), by: at ? `${at.tagName.toLowerCase()}${at.id ? "#" + at.id : ""}` : "the window's edge" };
                        }
                        return { far: 60, kept: false, by: "" };
                    };
                    const [left, right, up, down] = [reach(-1, 0), reach(1, 0), reach(0, -1), reach(0, 1)];
                    const wide = left.far + right.far, high = up.far + down.far; // prettier-ignore
                    if (wide < 43.5 && !left.kept && !right.kept) small.push(`${says(t)}: ${wide} px wide (${left.far} to ${left.by}, ${right.far} to ${right.by})`);
                    if (high < 43.5 && !up.kept && !down.kept) small.push(`${says(t)}: ${high} px high (${up.far} up to ${up.by}, ${down.far} down to ${down.by})`);
                }
                for (const c of document.querySelectorAll(CONTROL)) {
                    if (!shown(c)) continue;
                    c.scrollIntoView({ block: "center", inline: "nearest" });
                    const b = c.getBoundingClientRect(), mx = b.left + b.width / 2, my = b.top + b.height / 2; // prettier-ignore
                    for (const [x, y] of [[mx, my], [b.left + 2, my], [b.right - 2, my], [mx, b.top + 2], [mx, b.bottom - 2]]) {
                        const tok = document.elementFromPoint(x, y)?.closest(".tok");
                        if (tok && !c.contains(tok) && !tok.contains(c)) lost.push(`${says(c)} to ${says(tok)}`);
                    }
                }
                return { small, lost };
            });
            ok(r.small.length === 0, `${where}: a token is pressed over less than 44 px: ${r.small.join("; ")}`);
            ok(r.lost.length === 0, `${where}: a control loses a press to a token: ${r.lost.join("; ")}`);
            const place = () => page.evaluate(() => [
                ...[...document.querySelectorAll(".tok, .tok > .coin, .tok > .nm, .tok > .nh")].map((e) => { const b = e.getBoundingClientRect(); return `${e.textContent.trim().slice(0, 14) || "a coin"} at ${[b.left, b.top, b.width, b.height].map((v) => Math.round(v * 2) / 2).join(" ")}`; }),
                ...[...document.querySelectorAll("html, #acct, #form, #book, #trades, dialog[open]")].map((e) => `${e.id || e.tagName.toLowerCase()} holds ${e.scrollWidth}x${e.scrollHeight}`),
            ]); // prettier-ignore
            const larger = await place();
            const plain = await page.addStyleTag({ content: ".tok::before{content:none!important}" });
            const without = await place();
            await plain.evaluate((e) => e.remove());
            const moved = larger.findIndex((at, i) => at !== without[i]);
            ok(larger.length === without.length && moved < 0, `${where}: the tokens' press boxes move the page: ${larger[moved]}, without them ${without[moved]}`);
        },
        /** Narrow: the section's tab is pressed first. */
        async section(name) {
            if (narrow) await w.press(`#ntabs [data-ntab="${name}"]`);
        },
        async atab(name) {
            await w.section("account");
            await w.press(`#atabs [data-atab="${name}"]`);
        },
        mock: (expr) => page.evaluate(expr),
        /**
         * THE POOL TAB NEVER SCROLLS INSIDE ITS PANE. Its figures and every button of it are in view: inside the pane
         * and, the panel brought into the window as a person scrolls to it, inside the window (a narrow page scrolls as
         * a whole: there only the pane is looked at, which has no scroll of its own). `charts`: "drawn": the three
         * charts take the room that is left, whole, at their least height or more; "none": the pool has no history:
         * nothing is drawn and nothing is said in their place; "left out": less than their least is left, and they are
         * not drawn.
         */
        async poolPane(charts, where) {
            await w.atab("pool");
            await w.until(`the pool's figures and its charts (${charts}) ${where}`, async () => (await w.count("#poolsize")) > 0 && (await w.count("#poolchart svg")) === (charts === "drawn" ? 1 : 0) && (await w.count("#poolchart.none")) === (charts === "none" ? 1 : 0));
            await page.locator("#account").scrollIntoViewIfNeeded();
            const r = await page.evaluate((wide) => {
                const pane = document.querySelector("#acct"), box = pane.getBoundingClientRect(); // prettier-ignore
                const within = (e) => { const b = e.getBoundingClientRect(); return b.width > 0 && b.height > 0 && b.top >= box.top - 0.5 && b.bottom <= box.bottom + 0.5 && (!wide || (b.top >= -0.5 && b.bottom <= innerHeight + 0.5 && b.left >= -0.5 && b.right <= innerWidth + 0.5)); }; // prettier-ignore
                const chart = document.querySelector("#poolchart"), svg = chart.querySelector("svg"); // prettier-ignore
                return {
                    scroll: pane.scrollHeight, client: pane.clientHeight, own: getComputedStyle(pane).overflowY, // prettier-ignore
                    out: [...pane.querySelectorAll(".pool .stat, .pool .acts button, [data-unredeem]")].filter((e) => !within(e)).map((e) => e.textContent.trim().slice(0, 28)),
                    buttons: pane.querySelectorAll(".pool .acts button").length, figures: pane.querySelectorAll(".pool .stat").length, // prettier-ignore
                    chart: chart.getBoundingClientRect().height, svg: svg ? svg.getBoundingClientRect().height : 0, whole: !svg || within(svg), says: svg ? "" : chart.textContent.trim(), // prettier-ignore
                };
            }, !narrow);
            ok(r.scroll <= r.client, `${where}: the Pool tab scrolls inside its pane (${r.scroll} px in ${r.client})`);
            if (narrow) ok(r.own === "visible", `${where}: on a narrow page the Pool tab's pane has a scroll of its own (${r.own})`);
            ok(r.figures === 5 && r.buttons > 0 && r.out.length === 0, `${where}: not in view on the Pool tab: ${r.out.join("; ") || "no figures or no button"}`);
            if (charts === "drawn") ok(r.svg >= 160 && r.whole, `${where}: the pool's charts are not whole in the room that is left (${Math.round(r.svg)} px high in ${Math.round(r.chart)})`);
            if (charts === "none") ok(r.says === "" && r.chart === 0, `${where}: a pool with no history has no charts, yet something stands in their place over the figures ("${r.says}", ${Math.round(r.chart)} px high)`);
            if (charts === "left out") ok(r.says === "" && r.chart < 160, `${where}: the charts are left out, yet ${Math.round(r.chart)} px are left for them ("${r.says}")`);
        },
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
/**
 * HOW LIGHT EACH POINT OF A ROW OF THE WINDOW IS PAINTED (0 black to 255 white), from a picture of that row, one point
 * high; null: a picture the walk cannot read. (A PNG: its head says how a point is written; its data, unpacked,
 * begins with the first row, and a point of the first row is written by itself or against the one on its left.)
 */
const lightAlong = async (page, x, y, wide) => {
    const png = await page.screenshot({ clip: { x: Math.ceil(x), y, width: Math.floor(wide), height: 1 } });
    const across = png.readUInt32BE(16), each = png[25] === 6 ? 4 : png[25] === 2 ? 3 : 0, data = []; // prettier-ignore
    if (png[24] !== 8 || !each || png[28] !== 0) return null;
    for (let at = 8; at < png.length; at += 12 + png.readUInt32BE(at)) if (png.toString("latin1", at + 4, at + 8) === "IDAT") data.push(png.subarray(at + 8, at + 8 + png.readUInt32BE(at)));
    const raw = zlib.inflateSync(Buffer.concat(data)), how = raw[0], row = raw.subarray(1, 1 + across * each), light = []; // prettier-ignore
    for (let i = each; i < row.length; i++) row[i] = (row[i] + (how === 1 || how === 4 ? row[i - each] : how === 3 ? row[i - each] >> 1 : 0)) & 255;
    for (let i = 0; i < across; i++) light.push(Math.round(0.2126 * row[i * each] + 0.7152 * row[i * each + 1] + 0.0722 * row[i * each + 2]));
    return light;
};

// ----------------------------------------------------------------- stage 1
async function stage1(context, narrow, scheme, tag) {
    const w = await open(context, `tick=off&scheme=${scheme}`, narrow);
    const { page } = w;

    // the person's setting decides the colours, not the device
    ok((await page.evaluate(() => document.documentElement.dataset.scheme)) === scheme, "the scheme is not the person's setting");
    const bg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    const lum = bg.match(/\d+/g).slice(0, 3).reduce((s, v) => s + Number(v), 0);
    ok(scheme === "dark" ? lum < 200 : lum > 560, `${scheme}: the page's background is ${bg}`);

    ok((await w.pair()) === "BTC/USD", "the first market is not BTC/USD");
    ok((await w.text("#live")).includes("Live"), "not marked Live");
    ok(/Today/.test(await w.text("#strip")) && /^(▲ \+|▼ -?)\d+\.\d\d%$/.test((await w.text("#chg")).trim()), "the change since 00:00 UTC is not shown as Today");
    // stage 2 is off: none of it is on the page
    for (const s of ["#modes", '[data-atab="lending"]', '[data-atab="positions"]']) ok((await w.count(s)) === 0, `stage 2 is off but ${s} is on the page`);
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
    ok((await page.locator("#zooms button").allInnerTexts()).join(" ") === "0.5% 1% 2% 5% 10% 25% 50% All", `the depth chart's eight zooms are not there: ${(await page.locator("#zooms button").allInnerTexts()).join(" ")}`);
    // all eight on one line and in the window, at a phone's width too
    const zooms = await page.evaluate(() => [...document.querySelectorAll("#zooms button")].map((b) => { const r = b.getBoundingClientRect(); return { top: Math.round(r.top), left: r.left, right: r.right, in: innerWidth }; })); // prettier-ignore
    ok(zooms.every((z) => z.top === zooms[0].top && z.left >= -0.5 && z.right <= z.in + 0.5), `the zooms are not on one line in the window: ${JSON.stringify(zooms.map((z) => [z.top, Math.round(z.left), Math.round(z.right)]))}`);
    await w.press("#zooms button:nth-child(4)");
    ok((await page.getAttribute("#zooms button:nth-child(4)", "aria-pressed")) === "true", "the zoom pressed is not the zoom shown");
    // HALF THE PRICE EACH SIDE: the pool's line is seen to be the curve it is. Half way out the sellers' side stands over
    // the straight line from the price to the edge (it flattens: 7.5% of the edge's height at the middle) and the
    // buyers' side under it (it steepens: 12.7%); and the orders still step on it.
    await w.press("#zooms button:nth-child(7)");
    const [buyers, sellers] = await page.evaluate(() => {
        const points = (path) => (path.getAttribute("d").match(/-?[\d.]+,-?[\d.]+/g) ?? []).map((s) => s.split(",").map(Number));
        return ["up", "down"].map((side) => {
            const pool = points(document.querySelector(`#plot .depth-${side} .poolcurve`)), total = points(document.querySelector(`#plot .depth-${side} .ordersline`)); // prettier-ignore
            const [x0, y0] = pool[0], [x1, y1] = pool[pool.length - 1], half = (x0 + x1) / 2; // prettier-ignore
            const [xm, ym] = pool.reduce((a, q) => (Math.abs(q[0] - half) < Math.abs(a[0] - half) ? q : a));
            const chord = y0 + ((y1 - y0) * (xm - x0)) / (x1 - x0);
            // (the picture's y grows downward: over the chord is a smaller y)
            return { off: (chord - ym) / (y0 - y1), high: y0 - y1, steps: total.filter((q, i) => i > 0 && q[0] === total[i - 1][0] && Math.abs(q[1] - total[i - 1][1]) >= 1).length };
        });
    });
    ok(sellers.high > 20 && sellers.off > 0.06 && sellers.off < 0.09, `at 50% the sellers' side of the pool's line is not the curve (over the chord by ${sellers.off.toFixed(3)} of ${sellers.high.toFixed(0)} px; the rule gives 0.075)`);
    ok(buyers.high > 20 && buyers.off < -0.11 && buyers.off > -0.14, `at 50% the buyers' side of the pool's line is not the curve (under the chord by ${(-buyers.off).toFixed(3)} of ${buyers.high.toFixed(0)} px; the rule gives 0.127)`);
    ok(buyers.steps > 0 && sellers.steps > 0, `at 50% the orders' steps are not to be seen (buyers ${buyers.steps}, sellers ${sellers.steps})`);
    if (!narrow) await shot(w, `${tag} depth at 50`);
    await w.press("#zooms button:nth-child(4)");
    await w.press("#mode button:nth-child(3)");
    await w.until("the pool chart", async () => (await w.count("#plot svg")) === 1 && (await w.count("#punit button")) === 2);
    await w.press("#punit button:nth-child(2)");
    await w.press("#mode button:nth-child(1)");
    await w.targets("the chart");

    // ---- the market picker
    await w.press("#pick");
    ok((await w.count("#picker [data-mk]")) === 6, "the picker does not list the six sample markets");
    ok((await page.locator("#picker .sidetag").first().textContent()) === "Side pool of BTC/USD", "the side pool is not named as one");
    await w.targets("the picker");
    await w.press('#picker [data-mk="2"]');
    await w.until("ETH/USD shown", async () => (await w.pair()) === "My ether/USD");
    await w.press("#pick");
    await w.press('#picker [data-mk="1"]');
    await w.until("BTC/USD shown", async () => (await w.pair()) === "BTC/USD");

    // ---- a price picked in the book goes into the form
    await w.section("book");
    const level = num(await w.text("#bids .lv:nth-child(3) span:first-of-type"));
    await w.press("#bids .lv:nth-child(3)");
    if (narrow) ok((await page.getAttribute("#app", "data-ntab")) === "order", "a price picked in the book does not open the order form");
    ok(Math.abs(num(await w.value("#price")) - level) < 0.01, `the price picked (${level}) is not in the form (${await w.value("#price")})`);

    // ---- the order form: any price may be typed; it is never sent back
    await w.section("order");
    await w.type("#price", "63,900.12345678x9");
    // (the number is 63900.1234: the field writes its thousands comma itself, key by key)
    ok((await w.value("#price")) === "63,900.1234", `what was typed became "${await w.value("#price")}", not 63,900.1234`);
    // no amount yet: the button asks for one, and is off
    ok((await w.value("#amount")) === "", "an amount is typed already");
    await w.refused("Enter an amount");
    // 63900.1234 USD a BTC is 6.39001234 quote atoms a base atom: back from it on the grid is 817 * 2^-7 = 6.3828125.
    // WHILE THE FIGURE IS TYPED the list says where an order with it rests: the field does not show that price yet
    await w.until("rests at 63,828.125", async () => (await w.count("#rests")) > 0 && (await w.text("#rests")) === "63,828.125");
    const linesHigh = () => page.evaluate(() => Math.round(document.querySelector("#lines").getBoundingClientRect().height * 10) / 10);
    const whileTyped = await linesHigh();
    // THE FIELD LEFT (here by the press into Amount) TAKES THAT GRID PRICE ITSELF, written as the book writes a price;
    // the line that said it is gone, for it would say the field's own figure twice; and its room stays, empty, at the
    // list's foot: the list is as high as it was, and nothing under it has moved
    await w.type("#amount", "0.01");
    await w.until("the price's field, left, has the grid's price for a purchase: 63,828.13", async () => (await w.value("#price")) === "63,828.13");
    ok((await w.count("#r-rests")) === 0, '"Rests at" is still said with the grid\'s price in the field: the field\'s own figure a second time');
    ok((await linesHigh()) === whileTyped, `the list under the fields is ${await linesHigh()} px high with the grid's price in the field, and was ${whileTyped} while the figure was typed: what is under it moved`);
    await w.until("you pay 638.2813 USD", async () => (await w.text("#est")).startsWith("638.2813"));
    ok((await w.value("#total")) !== "", "the total does not follow the amount");
    await w.goes("0.01 BTC");
    // the smallest order: one grid position at this price is ceil(10^8 / 817) = 122400 atoms. Under it the button is off,
    // and the minimum is said while the amount is typed
    await w.type("#amount", "0.001");
    await w.refused("Minimum 0.001224 BTC");
    // more than the person has (25,000 USD): the button is off and says so, with no press ...
    await w.type("#amount", "900000");
    await w.refused("Not enough USD");
    if (!narrow) await shot(w, `${tag} order refused`);
    // ... and brought under it by ONE key (10.01, and its 1 taken away: the field is never empty in between) the
    // button is to press again
    await w.type("#amount", "10.01");
    await w.refused("Not enough USD");
    for (let i = 0; i < 4; i++) await page.keyboard.press("ArrowLeft");
    await page.keyboard.press("Backspace");
    ok((await w.value("#amount")) === "0.01", `the amount is "${await w.value("#amount")}", not 0.01`);
    await w.goes("0.01 BTC, which she has");
    const before =(await w.count("#n-orders")) ? Number(await w.text("#n-orders")) : 0;
    // ---- THE ADVANCED FOLD. Closed to begin with: its line says Advanced alone, and the order's kind and its time are
    // not on the page. An order at the form's own choices is placed with the fold never opened.
    await w.fold("closed", "Advanced");
    await w.press("#go");
    await w.toast("Order placed");
    await w.until("one more open order", async () => Number(await w.text("#n-orders")) === before + 1);
    // the whole line is the control (on a phone the whole press at the end of the row of kinds): pressed at its left
    // end it opens, at its right end it closes. (Each end is pressed where the line then stands, in view and on top
    // there: in a low window the form brings what the fold holds into view when it opens, and the line moves with it.)
    // (ITS RIGHT END IS PRESSED AT THE CHEVRON DRAWN THERE, 12 px inside the end, not at the last points of the line:
    // on a phone the press ends where the form's fields end, 12 px from the window's edge, and in Playwright's WebKit
    // the window's own scroll bar, once the page has moved, takes a mouse's press in the window's last 17 px or so; the
    // page then hears the button go down and up and no click. Measured, 23 Dec: so of Sell and of Max as of Advanced,
    // and of none of them with the scroll bar taken away.)
    const lineEnd = async (end) => {
        const line = await page.locator("#adv").boundingBox(), x = end === "left" ? line.x + 5 : line.x + line.width - 12, y = line.y + line.height / 2; // prettier-ignore
        ok(await page.evaluate(([x, y]) => y >= 0 && y <= innerHeight && !!document.elementFromPoint(x, y)?.closest("#adv"), [x, y]), `the Advanced line's ${end} end is not in view and on top, to be pressed there`);
        await page.mouse.click(x, y);
    };
    await lineEnd("left");
    await w.fold("open", "Advanced");
    await lineEnd("right");
    await w.fold("closed", "Advanced");
    // opened: the order's kinds, with the (i) that says what they are, and its time: "Until cancelled" to begin with
    await w.press("#adv");
    await w.fold("open", "Advanced");
    ok((await w.value("#expires")) === "none" && (await page.locator("#expires option:checked").innerText()) === "Until cancelled", "Until cancelled is not preselected");
    ok((await page.locator("#kind option").allInnerTexts()).join("|") === "Standard|Post only", "the order kinds are not Standard and Post only");
    await w.press("#kindinfo");
    ok((await w.count("#kindpop div")) === 2 && (await w.text("#kindpop")).includes("Only waits"), "the (i) does not say what the kinds are");
    // (the note is closed by a press anywhere else: it does not stay over the fold's line, whatever the browser does with the focus.
    // On a phone the fold has no line of its own and the note, which opens upward, lies over the amount meanwhile: the press
    // goes to the price, the field over it.)
    await w.press(narrow ? "#price" : "#amount");
    ok((await w.count("#kindpop")) === 0, "the (i)'s note stays open after a press elsewhere");
    await w.targets("the limit form, its fold open");
    // POST ONLY, FOR A DAY, set through the fold. Closed again, its line says both, and the order placed is that one:
    // its row says Post only and when it is cancelled
    const postOnly = async () => {
        await w.atab("orders");
        const rows = await page.locator("#acct tr[data-mark]").filter({ hasText: "Post only" }).filter({ hasText: "cancels at" }).count();
        await w.section("order");
        return rows;
    };
    const were = await postOnly();
    await w.choose("#kind", "POST_ONLY");
    await w.choose("#expires", "86400");
    await w.press("#adv");
    await w.fold("closed", "Advanced · Post only · expires in 1 day");
    await shot(w, `${tag} order advanced set`);
    await w.type("#amount", "0.01");
    await w.goes("0.01 BTC, post only, for a day");
    await w.targets("the limit form, its fold closed");
    await w.press("#go");
    await w.toast("Order placed");
    await w.until("one more open order", async () => Number(await w.text("#n-orders")) === before + 2);
    ok((await postOnly()) === were + 1, "the order placed with the fold closed is not a Post only order with a time");
    await w.fold("closed", "Advanced · Post only · expires in 1 day");
    // post only at a price that would trade now cannot be placed: said, with no press. The cause is inside the fold,
    // which opens by itself on it
    await w.type("#price", "70000");
    await w.type("#amount", "0.01");
    await w.refused("This price would trade now", { scrolled: true });
    await w.fold("open", "Advanced");
    await w.choose("#kind", "STANDARD");
    await w.choose("#expires", "none");
    await w.goes("the same as a standard order");
    await w.press("#adv");
    await w.fold("closed", "Advanced");

    // ---- a market order: fill what fits, unless ticked
    await w.press(".types button:nth-child(2)");
    // (its worst price and All or nothing are inside the fold, closed as it was left)
    await w.fold("closed", "Advanced");
    await w.press("#adv");
    await w.fold("open", "Advanced");
    ok((await w.count("#f-price")) === 0 && num(await w.value("#worst")) > 64000 && /^\d\d,\d{3}(\.\d+)?$/.test(await w.value("#worst")), "a market order has no worst price filled in, or it is not written with its thousands comma");
    ok(/^[\d,.]+ now$/.test(await w.text("#reach")), `"One order reaches to <price> now" is not shown: ${await w.text("#reach")}`);
    ok(!(await page.isChecked("#whole")), "All or nothing is ticked to begin with");
    // more than the worst price allows (here: just over the pool's price, under the best offer): what fits is filled and the rest returned ...
    await w.type("#worst", "64,010");
    ok((await w.value("#worst")) === "64,010", "the worst price typed is not kept as typed");
    await w.type("#amount", "0.3");
    await w.until("a part is returned", async () => (await w.count("#returned")) > 0);
    const back = num(await w.text("#returned"));
    ok(back > 0.25 && back < 0.3, `returned ${back} of 0.3`);
    await w.goes("a market order that is filled in part");
    // ... and ticked "All or nothing" it cannot go: the button is off and says how much there is, with no press
    await w.press("#whole");
    ok(await page.isChecked("#whole"), "the tick did not take");
    const only = await w.refused(/^Only [\d.]+ BTC available$/);
    ok(Math.abs(num(only) + back - 0.3) < 1e-9, `"${only}", and ${back} of 0.3 would come back`);
    // (closed, the fold's line says the price and the tick that the button's reason comes of)
    await w.press("#adv");
    await w.fold("closed", "Advanced · worst price 64,010.00 · all or nothing");
    await w.refused(/^Only [\d.]+ BTC available$/);
    await w.press("#adv");
    await w.press("#whole");
    await w.type("#worst", "64400");
    await w.type("#amount", "0.05");
    await w.until("an average price", async () => num(await w.text("#avg")) > 64000 && (await w.count("#returned")) === 0);
    await w.targets("the market form");
    await w.press("#go");
    await w.toast("Bought 0.05 BTC");
    // the market minimum: a sale under the exchange's least (0.0001 BTC) is told its figure while it is typed, and the button is off
    await w.press(".sides .s");
    await w.type("#amount", "0.00005");
    await w.refused("Minimum 0.0001 BTC");
    await w.press(".sides .b");
    await w.press(".types button:nth-child(1)");

    // keys alone reach the form's controls (the button, when the order as typed would go): the fold's line, and while
    // the fold is open what is inside it
    await w.type("#amount", "0.01");
    await w.type("#price", "64000");
    await w.goes("0.01 BTC at 64,000");
    await w.fold("open", "Advanced");
    const tab = context.browser().browserType().name() === "webkit" ? "Alt+Tab" : "Tab";
    const focused = () => page.evaluate(() => document.activeElement?.id || document.activeElement?.textContent?.trim().slice(0, 12));
    // (ON A PHONE THE FOLD'S PRESS STANDS IN THE ROW OF KINDS, before the fields: the keys begin at the row there, and
    // after the press they go through the fields; what the fold holds comes after the fields, before the button)
    const inRow = await page.evaluate(() => !!document.querySelector("#adv")?.closest(".types"));
    if (inRow) await page.focus(".types button");
    const reached = [];
    for (let i = 0; i < (inRow ? 16 : 12); i++) {
        await page.keyboard.press(tab);
        reached.push(await focused());
    }
    ok(["amount", "adv", "kind", "expires", "go"].every((id) => reached.includes(id)), `the keys reach only: ${reached.join(", ")}`);
    /** What the keys reach from the fold's press on, up to the button. */
    const after = async () => {
        const went = [];
        for (let i = 0; i < 14 && went.at(-1) !== "go"; i++) {
            await page.keyboard.press(tab);
            went.push(await focused());
        }
        return went;
    };
    // THE FOLD BY KEYS. Enter on its line closes it, and the next key is on the button (on a phone: on the form's
    // fields and then on the button): nothing of the fold is there to be reached. Space opens it, and the next key
    // is on the order's kind (on a phone: after the fields, before the button).
    await page.focus("#adv");
    await page.keyboard.press("Enter");
    await w.fold("closed", "Advanced");
    const shut = await after();
    ok(inRow ? shut.at(-1) === "go" && shut.includes("amount") && !shut.includes("kind") && !shut.includes("expires") : shut[0] === "go", `with the fold closed the keys after its ${inRow ? "press" : "line"} go: ${shut.join(", ")}: ${inRow ? "not through the fields to the button, or to something of the fold" : "not to the button"}`);
    await page.focus("#adv");
    await page.keyboard.press("Space");
    await w.fold("open", "Advanced");
    const wide = await after();
    ok(inRow ? wide.at(-1) === "go" && wide.indexOf("amount") >= 0 && wide.indexOf("kind") > wide.indexOf("amount") && wide.indexOf("expires") > wide.indexOf("kind") : wide[0] === "kind", `with the fold open the keys after its ${inRow ? "press" : "line"} go: ${wide.join(", ")}: ${inRow ? "not through the fields to the order's kind and its time and then to the button" : "not to the order's kind"}`);
    await page.focus("#adv");
    await page.keyboard.press("Enter");
    await w.fold("closed", "Advanced");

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
    // (Deposit and Withdraw open the page's one Transfer dialog, between the wallet and Spot: no margin here, so Spot is a plain value and nothing is chosen)
    const ways = async () => [await w.page.getAttribute("#mv", "data-from"), await w.page.getAttribute("#mv", "data-to"), await w.text("#mv-from"), await w.text("#mv-to"), await w.count("#mv-place"), await w.count("#mv-token")].join(" ");
    await w.press('#acct tr[data-token="2"] [data-fund="deposit"]');
    ok((await w.text("dialog h3")) === "Transfer" && (await ways()) === "WALLET SPOT Wallet Spot 0 0", `a deposit is not the Transfer dialog from the wallet to Spot: ${await ways()}`);
    await w.targets("the deposit sheet");
    // Nothing typed: the button is off and the sheet's line says nothing. Then more than her wallet has: off, and the line says why, with no press.
    await w.sheetEmpty();
    await w.type("#mv-amt", "82000.0001");
    await w.sheetOff("Not enough in wallet");
    await w.type("#mv-amt", "1,000.5");
    ok((await w.value("#mv-amt")) === "1,000.5", "the amount typed is not made a number, written with its thousands comma");
    await w.press("#ok");
    await w.toast("Transferred");
    await w.until("1,000.5 USD more", async () => Math.abs((await avail(2)) - usd - 1000.5) < 0.01);
    await w.press('#acct tr[data-token="2"] [data-fund="withdraw"]');
    ok((await ways()) === "SPOT WALLET Spot Wallet 0 0", `a withdrawal is not the Transfer dialog from Spot to the wallet: ${await ways()}`);
    await w.targets("the withdraw sheet");
    await w.press("#mv-max");
    ok(Math.abs(num(await w.value("#mv-amt")) - (usd + 1000.5)) < 0.01, "Max does not fill the field with what there is");
    await w.type("#mv-amt", "500");
    await w.press("#ok");
    await w.until("the dialog gone", async () => (await w.count("dialog[open]")) === 0);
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
    // A LINE'S TOKENS ARE CALLED WHAT THE PAGE CALLS THEM IN THE LINE'S MARKET, worked here from what the page was
    // given, by the page's one rule for a token's short name (src/view.ts `tokenShown`): the person's own label; else
    // the name the market's maker gave it there; else its issuer's name; else its handle; a pool's shares, which nobody
    // named, by their pool ("BTC/USD Pool", with the pool's fee where another pool is of the same two). The market's
    // cell writes the two names with " / " between them. FOR THE MARKET SHOWN THOSE NAMES ARE HELD TO THE ONES THE
    // PAGE'S STRIP WRITES (pooled.mjs `namesOf`), so the rule as it is worked here is the page's. IN WEBKIT the words
    // are compared with their spaces left out, in Chromium word for word (walk-rules.mjs `spaceless` says why).
    const drawn = await page.locator("#acct").evaluate(readHistory);
    const given = await page.evaluate((count) => {
        const now = (live) => {
            let got;
            live((answer) => (got = answer))();
            return got;
        };
        const all = now(exMock.markets(100, null)), markets = new Map(all.map((m) => [m.id, m])); // prettier-ignore
        const feeMark = (m) => (all.some((x) => x.id !== m.id && x.base.id === m.base.id && x.quote.id === m.quote.id) ? `${(m.fee_ppm / 1e4).toFixed(2)}%` : null);
        const called = (t, within, depth = 0) => {
            const named = t.own_name || (!within ? null : within.base.id === t.id ? within.base_name : within.quote.id === t.id ? within.quote_name : null);
            if (named) return named;
            const pool = depth < 4 ? all.find((m) => m.share_token === t.id) : undefined;
            if (!pool) return t.issuer_name || t.name || `Token ${t.id}`;
            const fee = feeMark(pool);
            return `${called(pool.base, pool, depth + 1)}/${called(pool.quote, pool, depth + 1)} Pool${fee ? ` ${fee}` : ""}`;
        };
        const shown = Number((document.querySelector("#detailtext")?.textContent ?? "").match(/^market (\d+) /)?.[1] ?? 0), strip = markets.get(shown);
        return {
            strip: strip ? [called(strip.base, strip), called(strip.quote, strip)] : null,
            lines: now(exMock.history(null, null, null, 100, null)).slice(0, count).map((e) => {
                const m = e.market === null ? null : markets.get(e.market);
                return { what: e.what, side: e.side, order: e.order === null ? null : String(e.order), base: String(e.base ?? 0n), quote: String(e.quote ?? 0n), fee: String(e.fee ?? 0n), of: m ? { pair: `${called(m.base, m)} / ${called(m.quote, m)}`, base: [called(m.base, m), m.base.precision], quote: [called(m.quote, m), m.quote.precision] } : null };
            }),
        };
    }, drawn.lines.length).then(async (said) => {
        const strip = await page.locator("#pair .tok").evaluateAll(namesOf);
        ok(!!said.strip && said.strip.join(" | ") === strip.join(" | "), `the names the walk works out for the market shown (${JSON.stringify(said.strip)}) are not the ones the page's strip writes (${JSON.stringify(strip)})`);
        return said.lines;
    });
    ok(drawn.lines.length === (await hist()) && given.length === drawn.lines.length, `the reader found ${drawn.lines.length} lines of the ${await hist()} drawn; the page was given ${given.length} or more`);
    ok(drawn.lines.every((l) => l.cells.length === 6 && l.cells[1].shown && l.cells[3].shown && [2, 4, 5].every((k) => l.cells[k].shown === !narrow)), "a line's words or amount are not shown, or its market, price and fee are shown narrow (or not shown wide)");
    const wanted = given.filter((e) => ["FILL", "PAYOUT", "ENTER", "EXIT"].includes(e.what)).map((e) => {
        const base = BigInt(e.base), quote = BigInt(e.quote); // prettier-ignore
        if (e.what === "FILL") return { what: "FILL", says: e.side === "SELL" ? "Sold" : "Bought", base, quote, price: Number(quote) / 10 ** e.of.quote[1] / (Number(base) / 10 ** e.of.base[1]), fee: [BigInt(e.fee), e.side === "SELL" ? "base" : "quote"], of: e.of };
        if (e.what === "PAYOUT") return { what: "PAYOUT", says: e.order === null ? "Cancelled orders paid out" : "Order paid out", order: e.order, base, quote, of: e.of };
        return { what: e.what, says: e.what === "ENTER" ? "Enter pool" : "Exit pool", base, quote, of: e.of };
    });
    const against = historyAgainst(drawn.lines, wanted, null, page.context().browser().browserType().name());
    ok(against.wrong.length === 0 && against.compared === wanted.length && against.compared >= 20 && against.others === given.length - wanted.length, `the history the page drew is not what it was given, by the node walk's rule (${against.compared} of ${wanted.length} lines compared): ${against.wrong.slice(0, 3).join("; ")}`);
    ok(["FILL", "PAYOUT"].every((kind) => wanted.some((e) => e.what === kind)) && given.some((e) => e.what === "DEPOSIT" || e.what === "WITHDRAW"), `the lines compared lack a trade, a payout or a transfer of the wallet's: ${[...new Set(given.map((e) => e.what))].join(", ")}`);
    // (The orders that rest, as that reader finds them: each with its side and what is left where this window shows them.
    // What is left is a figure and the token's name, which may be of several words; the side ends the cell that says it.
    // WebKit's text of a cell has no space where its line breaks: there the space after the figure, and the one before
    // the side, may be missing, and in Chromium neither may.)
    const loose = page.context().browser().browserType().name() === "webkit";
    const LEFT = loose ? /^[\d,.]+ ?[^\d,. ].*$/ : /^[\d,.]+ [^\d,. ].*$/, SIDE = loose ? /(Buy|Sell)$/ : /(^| )(Buy|Sell)$/; // prettier-ignore
    ok(drawn.resting.length === (await w.count("#hresting tr[data-resting]")) && drawn.resting.every((r) => r.cells.length === 5 && r.cells[3].shown && LEFT.test(r.cells[3].text) && r.cells[4].shown && r.cells[1].shown === !narrow && [r.cells[0], r.cells[1]].some((c) => c.shown && SIDE.test(c.text))), `the resting orders as the reader finds them: ${JSON.stringify(drawn.resting.slice(0, 2))}`);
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
    await w.poolPane("drawn", "with its history");
    await w.targets("the pool");
    const shares = async () => num((await w.text("#myshares")).split("·")[0]);
    /** In a line of more than one amount: each amount and the token it is of are one piece of one line (there is at least one such piece). */
    const oneLineEach = (selector) => page.evaluate((sel) => { const all = [...document.querySelector(sel).querySelectorAll(".of")]; return all.length > 0 && all.every((e) => e.getClientRects().length === 1 && !!e.querySelector(".tok")); }, selector); // prettier-ignore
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
    await w.sheetOff("Not enough balance");
    await w.press("dialog .foot .ghost");
    await w.press('[data-pool="leave"]');
    await w.sheetEmpty();
    await w.type("#x-amt", "99999");
    await w.sheetOff("More than your shares");
    await w.type("#x-amt", "1");
    // (what comes out of both tokens, each called what the strip calls it in this market: the reading the walk on a
    // node makes of the same line, pooled.mjs)
    const called = await page.locator("#pair .tok").evaluateAll(namesOf);
    ok(called.join("/") === "BTC/USD", `the strip calls the market's two tokens "${called.join('" and "')}", not BTC and USD`);
    ok(pooled(await w.text("#x-out"), called) !== null, `the exit does not say what comes out of both tokens, each by its name in this market: "${await w.text("#x-out")}"`);
    ok(await oneLineEach("#x-out"), "the exit: an amount and its token stand on two lines");
    // THE LEAST THE EXIT ACCEPTS, as entering says its own: the line right under what comes out, of each token just under
    // it, each amount and its token one piece of one line, within the window.
    const comes = pooled(await w.text("#x-out"), called);
    const least = await page.evaluate(() => {
        const next = document.querySelector("#x-out").closest("div").nextElementSibling, b = next?.querySelector("#x-least")?.getBoundingClientRect(); // prettier-ignore
        return b ? { label: next.querySelector("span")?.textContent, inside: b.width > 0 && b.height > 0 && b.left >= -0.5 && b.top >= -0.5 && b.right <= innerWidth + 0.5 && b.bottom <= innerHeight + 0.5 } : null;
    });
    const floor = least && pooled(await w.text("#x-least"), called);
    ok(!!floor && least.label === "At least" && least.inside && [0, 1].every((i) => num(floor[i]) < num(comes[i]) && num(floor[i]) > num(comes[i]) * 0.99), `the exit does not say the least it accepts right under what comes out, of each token just under it, within the window: ${JSON.stringify(least)}, "${floor}" under "${comes}"`);
    ok(!!floor && (await oneLineEach("#x-least")), "the exit's least: an amount and its token stand on two lines");
    // THE TWO LINES STAND ON ONE GRID: the four amounts end under one another, the four coins begin under one another,
    // and so do the four names; each token of each line is a line of its own, one under the other, and the second
    // token's "+" stands before its amount. Read with shares that bring a little over 1,000 of the second token: the
    // least of it is then under 1,000, a figure two digits shorter than the one over it, so that amounts which merely
    // are as long as one another do not pass for a grid.
    await w.type("#x-amt", (1002 / num(comes[1])).toFixed(8));
    await w.until("what comes out of the second token a little over 1,000, and the least of it under 1,000", async () => {
        const [out, under] = [pooled(await w.text("#x-out"), called), pooled(await w.text("#x-least"), called)];
        return !!out && !!under && num(out[1]) >= 1000 && num(under[1]) < 1000;
    });
    const grid = await page.evaluate(() => {
        const at = (e) => { const b = e.getBoundingClientRect(); return { left: b.left, right: b.right, top: b.top, bottom: b.bottom }; }; // prettier-ignore
        const all = (selector) => ["#x-out", "#x-least"].flatMap((line) => [...document.querySelectorAll(`${line} ${selector}`)].map(at));
        return { amounts: all(".amt"), coins: all(".tok > .coin"), names: all(".tok .nm"), plus: all(".plus") };
    });
    const apart = (boxes, edge) => Math.max(...boxes.map((b) => b[edge])) - Math.min(...boxes.map((b) => b[edge]));
    const edges = (boxes, edge) => boxes.map((b) => Math.round(b[edge] * 10) / 10).join(", ");
    ok(grid.amounts.length === 4 && apart(grid.amounts, "right") <= 1, `the exit's two lines: the four amounts do not end under one another (within 1 px): they end at ${edges(grid.amounts, "right")}`);
    ok(grid.coins.length === 4 && apart(grid.coins, "left") <= 1, `the exit's two lines: the four coins do not begin under one another (within 1 px): they begin at ${edges(grid.coins, "left")}`);
    ok(grid.names.length === 4 && apart(grid.names, "left") <= 1, `the exit's two lines: the four names do not begin under one another (within 1 px): they begin at ${edges(grid.names, "left")}`);
    ok(grid.amounts.length === 4 && [1, 2, 3].every((i) => grid.amounts[i].top >= grid.amounts[i - 1].bottom - 0.5), `the exit's two lines: the four amounts are not four lines, one under the other: their tops are at ${edges(grid.amounts, "top")}, their bottoms at ${edges(grid.amounts, "bottom")}`);
    ok(grid.plus.length === 2 && [0, 1].every((i) => grid.plus[i].right <= grid.amounts[2 * i + 1].left + 0.5 && grid.plus[i].top < grid.amounts[2 * i + 1].bottom && grid.plus[i].bottom > grid.amounts[2 * i + 1].top), `the exit's two lines: the "+" does not stand before the second token's amount, on its line: ${JSON.stringify(grid.plus)} before ${JSON.stringify([grid.amounts[1], grid.amounts[3]])}`);
    await w.type("#x-amt", "1");
    await w.until("the exit of one share again", async () => pooled(await w.text("#x-out"), called)?.join() === comes.join());
    await w.press("#ok");
    await w.toast("Exited pool");
    await w.until("one share fewer", async () => Math.abs((await shares()) - (s0 + get - 1)) < 0.0002);
    // the entry and the exit are lines of the history, each with what was pooled of both tokens
    await w.atab("history");
    await w.until("the pool's lines", async () => (await w.count('#hlines tr[data-what="EXIT"]')) > 0 && (await w.count('#hlines tr[data-what="ENTER"]')) > 0);
    for (const [what, word] of [["ENTER", "Enter pool"], ["EXIT", "Exit pool"]]) {
        // (What the cells say, whatever their lines: where the table is short of room a figure may stand over its token,
        // and the engines differ in what they call the space the line broke at.)
        const cells = (await page.locator(`#hlines tr[data-what="${what}"]`).first().locator("td").allTextContents()).map((t) => t.replace(/\s+/g, " ").trim());
        ok(cells[1] === word && pooled(cells[3], called) !== null, `the history's ${word} line says "${cells[1]}", "${cells[3]}"`);
    }
    await w.atab("pool");
    // BTC/USD's shares have a market: they can be sold now
    ok((await w.count('[data-pool="market"]')) === 0, "a market for these shares exists, yet making one is offered");
    await w.press('[data-pool="sell"]');
    await w.type("#s-amt", "0.5");
    await w.until("the sale's preview", async () => (await w.text("#s-get")).startsWith("≈"));
    await w.press("#ok");
    await w.toast("Sold");
    await w.until("the shares' market", async () => (await w.pair()) === "BTCUSD/USD");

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
    // The shares' short name in the market is offered from their pool's market's two; its maker types another, in small
    // letters and with a stroke, and the box holds capitals and no stroke.
    ok((await w.value("#m-base-name")) === "ETHUSD", `the shares' short name is offered as "${await w.value("#m-base-name")}"`);
    await w.type("#m-base-name", "eth-lp");
    ok((await w.value("#m-base-name")) === "ETHLP", `a short name typed as eth-lp stands as "${await w.value("#m-base-name")}"`);
    await w.pick("m-quote", "2");
    await w.press("#m-bmax");
    await w.type("#m-q", "900");
    await w.press("#ok");
    await w.toast("Market created");
    await w.until("the new market is shown", async () => (await w.pair()) === "ETHLP/USD" && (await w.text("#feestat")) === "0.30%");
    await w.press("#pick");
    ok((await w.count("#picker [data-mk]")) === 7, "the new market is not in the picker");
    await w.press("#newmk");
    ok((await w.text("dialog h3")) === "New market" && !(await page.isDisabled("#m-base")), "New market does not open");
    // Nothing typed: the sheet's button is off, and its line says nothing.
    await w.sheetEmpty();
    await w.press("dialog .foot .ghost");
    ok((await w.count("dialog")) === 0, "Cancel does not close the sheet");

    // ---- details: the one place for the plumbing
    await w.section("chart");
    await w.press("#details summary");
    const details = await w.text("#detailtext");
    ok(details.includes("market 7") && details.includes("while Exchange is open on this device"), "Details does not say the plumbing");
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
    await w.until("signed in", async () => (await w.text("#go")) === "Enter an amount");
    await done(w, `${tag} signedout`);

    // nothing at the exchange yet
    w = await open(context, "tick=off&show=empty", narrow);
    await w.section("order");
    ok((await w.text("#go")) === "Deposit", "with nothing held the form does not offer Deposit");
    await w.press("#go");
    // (the page's one Transfer dialog, from the wallet to Spot; opened from the market's form, the token is called as that market calls it)
    ok((await w.text("dialog h3")) === "Transfer" && (await w.text("#mv-from")) === "Wallet" && (await w.text("#mv-to")) === "Spot" && (await w.text("#mv-unit")) === "USD", `Deposit does not open the Transfer dialog from the wallet to Spot, of USD: "${await w.text("dialog h3")}", "${await w.text("#mv-from")}" to "${await w.text("#mv-to")}"`);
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
    const w = await open(context, "tick=off&stage2=on", narrow);
    const { page } = w;
    await w.section("order");
    // (the switch alone is lending and stops: nothing of margin, which the page has only where a market's margin is open)
    ok((await w.count("#modes")) === 0 && (await w.count('[data-atab="positions"]')) === 0, "stage 2 is on alone and Spot / Margin, or a Positions tab, is offered");
    await w.fold("closed", "Advanced");
    await w.press("#adv");
    ok((await page.locator("#kind option").allInnerTexts()).join("|") === "Standard|Post only|Lend", "stage 2 is on but Lend is not offered");
    ok((await w.text(".types")).includes("Stop"), "stage 2 is on but Stop is not offered");
    await w.targets("the form with stage 2");
    // a lend order says whether it would earn where it rests
    await w.choose("#kind", "LEND");
    await w.type("#amount", "0.01");
    await w.until("earning or not is said", async () => (await w.count("#lendchip [data-earning]")) === 1);
    // (closed, the fold's line says Lend, and whether the order would earn stays in view under it)
    await w.press("#adv");
    await w.fold("closed", "Advanced · Lend");
    ok((await w.count("#lendchip [data-earning]")) === 1, "with the fold closed a lend order no longer says whether it would earn");
    await w.press("#adv");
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
    // (the form is a limit order's again, as the rest of the walk found it)
    await w.section("order");
    await w.press(".types button:nth-child(1)");
    await w.atab("lending");
    ok((await w.count("#acct [data-earning]")) >= 1, "lending orders are not shown");
    await w.targets("lending");
    await w.press("#acct [data-edit]");
    ok((await w.text("dialog h3")).startsWith("Edit "), "a lending order's edit does not open");
    await w.press("dialog .foot .ghost");
    // (with the switch alone no margin account is a place: Balances has no Margin column, its first figure is headed Available, and Deposit is the page's one Transfer dialog between the wallet and Spot)
    await w.atab("balances");
    ok((await w.count("#th-margin")) === 0 && (await w.text("#th-spot")) === "Available", "with stage 2 alone Balances has a Margin column, or a first figure not headed Available");
    await w.press('#acct tr[data-token="2"] [data-fund="deposit"]');
    ok((await w.page.getAttribute("#mv", "data-to")) === "SPOT" && (await w.count("#mv-place")) === 0, "with stage 2 a deposit is not the Transfer dialog from the wallet to Spot alone");
    await w.targets("the deposit sheet with stage 2");
    await w.press("dialog .foot .ghost");
    await w.section("chart");
    // (the exchange keeps no history of the rate: the chart has no Rate tab, with lending on too)
    ok((await w.page.locator("#mode button").allInnerTexts()).join("|") === "Price|Depth|Pool" && (await w.count("#rtok")) === 0, "the chart offers a Rate tab, of a history nobody keeps");
    // THE POOL TAB WITH AN EXIT THAT WAITS: its line takes room from the charts. Less than their least is left, so they
    // are left out, and the figures, the buttons and the line's Cancel stay in view; the exit cancelled, they are back.
    // (A narrow page scrolls as a whole: its charts have a height of their own.)
    await w.poolPane("drawn", "in stage 2");
    await w.press('[data-pool="leave"]');
    await w.type("#x-amt", "1");
    await w.press("#ok");
    await w.until("the exit waits", async () => (await w.count("#acct [data-unredeem]")) === 1);
    await w.poolPane(narrow ? "drawn" : "left out", "with an exit that waits");
    await w.press("#acct [data-unredeem]");
    await w.until("the exit is cancelled", async () => (await w.count("#acct [data-unredeem]")) === 0);
    await w.poolPane("drawn", "with the exit cancelled");
    await done(w, `${tag} stage2`);
}

// ------------------- what the exchange sends by itself while the person's switch is off; a stop of another device
//
// THE ONE QUESTION'S BUTTON ("Send without asking") stands where the page says that something asks because the
// person's switch is off: in the stop form, beside a limit order's time, and over the open orders. After a no it
// stays, and under it stands where the switch is changed. A STOP THAT WAITS ON ANOTHER DEVICE has its Cancel drawn
// off, and under it where it is cancelled. Each walk reaches one of these as a person does, LOOKS AT HOW IT IS DRAWN
// (`lookAt`), and leaves a picture of the window as it stands then.
const SEND = "Send without asking", CHANGE = "Change in Settings › Apps", CANCEL_THERE = "Cancel it on the device that placed it"; // prettier-ignore
/**
 * HOW EACH OF `parts` IS DRAWN NOW (null: not on the page): what it says; its box; THE BOX OF ITS WORDS (a button is 44 px high with
 * its words in the middle of it: what stands under a button stands under its words, and begins where they begin);
 * `lines`: over how many lines its words run; `cut`: its box is too small for its words, and hides what does not fit;
 * `seen`: it is whole inside the window and nothing lies over the middle of its words; the colour of its words and
 * the pointer over it.
 */
const lookAt = (page, parts) =>
    page.evaluate((list) => Object.fromEntries(Object.entries(list).map(([name, selector]) => {
        const e = document.querySelector(selector);
        if (!e) return [name, null];
        const range = document.createRange();
        range.selectNodeContents(e);
        const b = e.getBoundingClientRect(), t = range.getBoundingClientRect(), style = getComputedStyle(e), at = document.elementFromPoint(t.left + t.width / 2, t.top + t.height / 2); // prettier-ignore
        return [name, {
            text: e.textContent, left: b.left, top: b.top, right: b.right, bottom: b.bottom, words: { left: t.left, top: t.top, right: t.right, bottom: t.bottom }, // prettier-ignore
            lines: new Set([...range.getClientRects()].map((q) => Math.round(q.top))).size,
            cut: e.scrollWidth > e.clientWidth + 1 || e.scrollHeight > e.clientHeight + 1,
            seen: b.width > 0 && b.height > 0 && b.left >= -0.5 && b.top >= -0.5 && b.right <= innerWidth + 0.5 && b.bottom <= innerHeight + 0.5 && !!at && (e === at || e.contains(at)),
            colour: style.color, pointer: style.cursor, // prettier-ignore
        }];
    })), parts); // prettier-ignore
/** What a look found wrong, each fact in its own words (those of `facts` whose first is false); nothing: "". */
const wrongOf = (facts) => facts.filter(([right]) => !right).map(([, says]) => says).join("; "); // prettier-ignore
const px1 = (v) => Math.round(v * 10) / 10;

/**
 * IN THE STOP FORM, AND THE QUESTION ANSWERED NO (`background=no`). The form says the stop asks at its price, and
 * under that stands the button. It is pressed as a person can (in the window, on top, 44 px on a phone); the played
 * person says no. The button stays, to press again, and under it stands where the switch is changed.
 * THE LOOK: that line's words are UNDER the button's words; the stop's sentence, the button's words and the line
 * begin at one edge; the line's box does not cut its words; the line is seen (on a touch screen a button is laid
 * over what is no control, and its ground would cover the line's upper half); the form's next line begins under it.
 */
async function askedInTheStopForm(context, narrow, scheme, tag) {
    const w = await open(context, `tick=off&scheme=${scheme}&flags=network&stops=on&background=no`, narrow);
    const { page } = w;
    await w.section("order");
    await w.press(".types button:nth-child(3)");
    await w.press(".sides .s");
    await w.type("#price", "60000");
    await w.type("#amount", "0.02");
    await page.waitForSelector("#stop-does");
    await w.press("#stop-allow [data-allow]");
    await w.until(`in the stop form, after a no, "${SEND}" stays, to press, and under it stands "${CHANGE}"`, async () => (await w.count("#stop-allow [data-allow]:not(:disabled)")) === 1 && (await w.text("#stop-allow [data-allow]")) === SEND && (await w.count("#stop-allow [data-allow-where]")) === 1 && (await w.text("#stop-allow [data-allow-where]")) === CHANGE);
    await page.locator("#stop-allow [data-allow-where]").scrollIntoViewIfNeeded();
    const at = await lookAt(page, { says: "#stop-does", button: "#stop-allow [data-allow]", where: "#stop-allow [data-allow-where]", next: "#r-avail" });
    const wrong = wrongOf([
        [at.where.words.top >= at.button.words.bottom - 0.5, `the line's words (from ${px1(at.where.words.top)} px down) are not under the button's (to ${px1(at.button.words.bottom)})`],
        [Math.abs(at.where.words.left - at.button.words.left) <= 1 && Math.abs(at.button.words.left - at.says.words.left) <= 1, `the stop's sentence, the button's words and the line under it do not begin at one edge (${px1(at.says.words.left)}, ${px1(at.button.words.left)}, ${px1(at.where.words.left)} px)`],
        [!at.where.cut, "the line's box cuts its words"],
        [at.where.seen, "the line is not whole in the window, or something lies over its words"],
        [at.next.top >= at.where.words.bottom - 0.5, `the form's next line (from ${px1(at.next.top)} px down) lies on the line under the button (to ${px1(at.where.words.bottom)})`],
    ]);
    ok(wrong === "", `the stop form after "${SEND}" was answered no: ${wrong}`);
    await shot(w, `${tag} the stop form asked and answered no`);
    await done(w, `${tag} asked in the stop form`);
}

/**
 * OVER THE OPEN ORDERS, AND THE QUESTION ANSWERED NO (`background=no`): the person's stop asks, so the button stands
 * over the list. Pressed as a person can; the played person says no; it stays, with where the switch is changed
 * under it. THE LOOK: the line's words are under the button's words, and begin where they begin; the button stands at
 * the LEFT end of the bar over the list; "Cancel all" (where the person has orders for it) begins to the right of
 * the button and of its line, on neither; the line's box does not cut its words; the line is seen; and the list
 * begins under the line.
 */
async function askedOverTheOrders(context, narrow, scheme, tag) {
    const w = await open(context, `tick=off&scheme=${scheme}&flags=network&stops=on&background=no`, narrow);
    const { page } = w;
    await w.atab("orders");
    await w.press("#acct .toolbar [data-allow]");
    await w.until(`over the open orders, after a no, "${SEND}" stays, to press, and under it stands "${CHANGE}"`, async () => (await w.count("#acct .toolbar [data-allow]:not(:disabled)")) === 1 && (await w.text("#acct .toolbar [data-allow]")) === SEND && (await w.count("#acct .toolbar [data-allow-where]")) === 1 && (await w.text("#acct .toolbar [data-allow-where]")) === CHANGE);
    await page.locator("#acct .toolbar [data-allow-where]").scrollIntoViewIfNeeded();
    const at = await lookAt(page, { bar: "#acct .toolbar", button: "#acct .toolbar [data-allow]", where: "#acct .toolbar [data-allow-where]", all: "#cancelall", list: "#acct table" });
    const wrong = wrongOf([
        [at.where.words.top >= at.button.words.bottom - 0.5, `the line's words (from ${px1(at.where.words.top)} px down) are not under the button's (to ${px1(at.button.words.bottom)})`],
        [Math.abs(at.where.words.left - at.button.words.left) <= 1, `the line's words (${px1(at.where.words.left)} px) do not begin where the button's begin (${px1(at.button.words.left)})`],
        [at.button.left - at.bar.left <= 6, `the button stands ${px1(at.button.left - at.bar.left)} px from the bar's left end, not at it`],
        [!at.all || at.all.left >= Math.max(at.button.right, at.where.words.right) - 0.5, `"Cancel all" (from ${px1(at.all?.left ?? 0)} px across) lies on the button or on its line (which end at ${px1(at.button.right)} and ${px1(at.where.words.right)})`],
        [!at.where.cut, "the line's box cuts its words"],
        [at.where.seen, "the line is not whole in the window, or something lies over its words"],
        [at.list.top >= at.where.words.bottom - 0.5, `the list (from ${px1(at.list.top)} px down) begins on the line under the button (to ${px1(at.where.words.bottom)})`],
    ]);
    ok(wrong === "", `the bar over the open orders after "${SEND}" was answered no: ${wrong}`);
    await shot(w, `${tag} the open orders asked and answered no`);
    await done(w, `${tag} asked over the open orders`);
}

/**
 * BESIDE A LIMIT ORDER'S TIME (`background=off`): with a time chosen in the Spot form, the form says the order asks at
 * that time, and under that stands the button, with no line under it (nothing was answered). THE LOOK: it is one a
 * person can press (in the window, on top, 44 px on a phone); its words are under the sentence's, and begin where
 * the sentence begins; the sentence's box does not cut its words; and the form's next line begins under the
 * button's words.
 */
async function askedBesideATime(context, narrow, scheme, tag) {
    const w = await open(context, `tick=off&scheme=${scheme}&flags=network&stops=on&background=off`, narrow);
    const { page } = w;
    await w.section("order");
    await w.press("#adv");
    await w.choose("#expires", "86400");
    await w.until(`with a time chosen the form says the order asks then, and under that stands "${SEND}" alone`, async () => (await w.count("#exp-does")) === 1 && /^asks at \D*\d/.test(await w.text("#exp-does")) && (await w.count("#exp-allow [data-allow]:not(:disabled)")) === 1 && (await w.text("#exp-allow [data-allow]")) === SEND && (await w.count("[data-allow-where]")) === 0);
    await w.see("#exp-allow [data-allow]");
    const at = await lookAt(page, { says: "#exp-does", button: "#exp-allow [data-allow]", next: "#r-avail" });
    const wrong = wrongOf([
        [at.button.words.top >= at.says.words.bottom - 0.5, `the button's words (from ${px1(at.button.words.top)} px down) are not under the sentence's (to ${px1(at.says.words.bottom)})`],
        [Math.abs(at.button.words.left - at.says.words.left) <= 1, `the button's words (${px1(at.button.words.left)} px) do not begin where the sentence begins (${px1(at.says.words.left)})`],
        [!at.says.cut, "the sentence's box cuts its words"],
        [at.next.top >= at.button.words.bottom - 0.5, `the form's next line (from ${px1(at.next.top)} px down) lies on the button's words (to ${px1(at.button.words.bottom)})`],
    ]);
    ok(wrong === "", `the Spot form with a time chosen while the switch is off: ${wrong}`);
    await shot(w, `${tag} a time chosen and the one question beside it`);
    await done(w, `${tag} asked beside a time`);
}

/**
 * A STOP THAT WAITS ON ANOTHER DEVICE OF THE PERSON'S (`elsewhere=on`; the mock-up's s312, beside this device's own
 * s311): its Cancel is drawn off, and where it is cancelled stands on a line of its own under the row; this device's
 * own stop's Cancel is to press, with no such line. THE LOOK: the sentence is under the off Cancel's words; it ends
 * where they end; it is ONE line (in the row's last cell it broke at every word, or made the list wider than its
 * pane: that a pane is never wider than its box is the walk's rule at every step); the off Cancel is DRAWN AS
 * OFF: the pointer over it says it cannot be pressed, and its words are not in the colour of the Cancel that can;
 * and THE MARKET'S TWO NAMES ARE DRAWN WHOLE in that stop's row and in this device's own stop's (the state "On another
 * device" on one line took the market's room on the wide page, and the market read "B…/U…": the state gives way).
 */
async function onAnotherDevice(context, narrow, scheme, tag) {
    const w = await open(context, `tick=off&scheme=${scheme}&flags=network&stops=on&elsewhere=on`, narrow);
    const { page } = w;
    await w.atab("orders");
    await w.until(`the stop of another device: its Cancel is off, with "${CANCEL_THERE}" under it; this device's own stop's Cancel is to press, with nothing under it`, async () => (await w.count('#acct [data-cstop="s312"]:disabled')) === 1 && (await w.count('#acct [data-cstop-where="s312"]')) === 1 && (await w.text('#acct [data-cstop-where="s312"]')) === CANCEL_THERE && (await w.count('#acct [data-cstop="s311"]:not(:disabled)')) === 1 && (await w.count('#acct [data-cstop-where="s311"]')) === 0);
    await page.locator('#acct [data-cstop-where="s312"]').scrollIntoViewIfNeeded();
    const cell = (id) => `#acct tr[data-stop="${id}"] td.tk`, name = (id, which) => `${cell(id)} .pair .tok:${which}-child .nm`; // prettier-ignore
    const at = await lookAt(page, {
        off: '#acct [data-cstop="s312"]', where: '#acct [data-cstop-where="s312"]', own: '#acct [data-cstop="s311"]',
        farCell: cell("s312"), farBase: name("s312", "first"), farQuote: name("s312", "last"), ownCell: cell("s311"), ownBase: name("s311", "first"), ownQuote: name("s311", "last"), // prettier-ignore
    });
    /** Those of a row's two names that are not drawn whole: cut by their own box, or by the row's cell. */
    const cutIn = (row, names, whose) => names.filter((n) => !n || n.cut || n.words.right > n.right + 0.5 || n.right > row.right + 0.5).map((n) => `${n ? `"${n.text}"` : "a name that is not there"} of ${whose}`);
    const cut = [...cutIn(at.farCell, [at.farBase, at.farQuote], "the other device's stop"), ...cutIn(at.ownCell, [at.ownBase, at.ownQuote], "this device's stop")]; // prettier-ignore
    const wrong = wrongOf([
        [at.where.words.top >= at.off.words.bottom - 0.5, `the sentence (from ${px1(at.where.words.top)} px down) is not under the off Cancel's words (to ${px1(at.off.words.bottom)})`],
        [Math.abs(at.where.words.right - at.off.words.right) <= 1.5, `the sentence ends ${px1(at.where.words.right)} px across, not where the off Cancel's words end (${px1(at.off.words.right)})`],
        [at.where.lines === 1, `the sentence is broken over ${at.where.lines} lines`],
        [at.off.pointer === "not-allowed", `the pointer over the Cancel that is off is that of one to press (${at.off.pointer})`],
        [at.off.colour !== at.own.colour, `the words of the Cancel that is off are in the colour of the one to press (${at.off.colour})`],
        [cut.length === 0, `the market's names are not drawn whole: ${cut.join(", ")}`],
    ]);
    ok(wrong === "", `the row of a stop that waits on another device: ${wrong}`);
    await shot(w, `${tag} a stop that waits on another device`);
    await done(w, `${tag} a stop on another device`);
}

/**
 * A MARKET WHOSE TWO SHORT NAMES HAVE NO ROOM, AMONG THE OPEN ORDERS (`tight=on`: one order more, in the market of
 * "BTCS" and "USD27", beside the stop of another device, an order with a time and one with something to collect):
 * on the wide page the list cannot hold both names whole. THE LIST IS NEVER WIDER THAN ITS PANE FOR A NAME, and no
 * row's Cancel leaves the pane: the names are cut instead (the walk's own rule of every step, asked here by name).
 */
async function noRoomForTheNames(context, narrow, scheme, tag) {
    const w = await open(context, `tick=off&scheme=${scheme}&flags=network&stops=on&elsewhere=on&tight=on`, narrow);
    await w.atab("orders");
    await w.until('the order in the market of "BTCS" and "USD27" is among the open orders', async () => (await w.count('#acct tr[data-mark="9116"]')) === 1);
    await w.page.locator('#acct tr[data-mark="9116"]').scrollIntoViewIfNeeded();
    await w.overflow("the open orders with a market whose two short names have no room");
    await shot(w, `${tag} open orders with no room for a market's names`);
    await done(w, `${tag} no room for a market's names`);
}

// ------------------------------------------- tokens as they are: long, unnamed, alike
const LONG = ["bridge-a-custody-trust.btc-main-settled", "intercontinentalexchange+255.usd-savings-2027-a"];
/**
 * TOKENS AS THEY ARE: handles as long as a handle can be, a token of no name but its handle, one the person labelled,
 * two that are called the same. A handle is written whole in the market's strip and in a list a token is picked from,
 * and nowhere else. Everywhere else a token is its coin and a short name on one line; a name too long for its place
 * is cut with "…", never makes the place wider, and is shown whole at a press. A coin turns over to its issuer's.
 */
async function tokens(context, narrow, scheme, tag) {
    let w = await open(context, `tick=off&scheme=${scheme}&market=5`, narrow);
    let { page } = w;
    const turned = (selector) => page.evaluate((s) => getComputedStyle(document.querySelector(s)).transform.replace(/\s/g, "").startsWith("matrix3d(-1,0,0,0,0,1"), selector);
    /** A press on a token: at its middle, where it is in the window and nothing is over it. (It is no control: the 44 px of one are not asked of it.) */
    const pressToken = async (selector) => {
        const el = page.locator(selector).first();
        await el.scrollIntoViewIfNeeded();
        const r = await el.evaluate((e) => {
            const b = e.getBoundingClientRect(), x = b.left + b.width / 2, y = b.top + b.height / 2, at = document.elementFromPoint(x, y); // prettier-ignore
            return { x, y, inside: b.width > 0 && b.left >= -0.5 && b.top >= -0.5 && b.right <= innerWidth + 0.5 && b.bottom <= innerHeight + 0.5, top: !!at && e.contains(at) };
        });
        ok(r.inside && r.top, `a token is not where it can be pressed: ${selector}`);
        await page.mouse.click(r.x, r.y);
    };

    // ---- the market between the two longest handles: short names, and under each its handle, whole
    ok((await w.pair()) === "BTCS/USD27", `the market of the two long handles is called ${await w.pair()}`);
    const strip = await page.evaluate(() => [...document.querySelectorAll("#pair .hd")].map((e) => { const b = e.getBoundingClientRect(); return { text: e.textContent, cut: e.scrollWidth > e.clientWidth + 1 || e.scrollHeight > e.clientHeight + 1, inside: b.width > 0 && b.left >= -0.5 && b.right <= innerWidth + 0.5 }; })); // prettier-ignore
    ok(strip.map((h) => h.text).join(" ") === LONG.join(" "), `the strip's handles are: ${strip.map((h) => h.text).join(" ")}`);
    ok(strip.every((h) => !h.cut && h.inside), "a handle of the strip is cut off or outside the window");
    // A handle of two lines: the two evened out, and never a few characters alone on the second.
    const lines = await page.evaluate(() => [...document.querySelectorAll("#pair .hd")].map((hd) => {
        const rows = new Map(), walker = document.createTreeWalker(hd, NodeFilter.SHOW_TEXT); // prettier-ignore
        for (let n = walker.nextNode(); n; n = walker.nextNode()) for (let i = 0; i < n.length; i++) { const r = document.createRange(); r.setStart(n, i); r.setEnd(n, i + 1); const b = r.getBoundingClientRect(), key = Math.round(b.top); rows.set(key, { text: (rows.get(key)?.text ?? "") + n.data[i], width: (rows.get(key)?.width ?? 0) + b.width }); }
        return [...rows.values()];
    })); // prettier-ignore
    for (const rows of lines) {
        const says = rows.map((r) => r.text).join(" | ");
        if (rows.length === 2) ok(Math.min(rows[0].width, rows[1].width) >= 0.5 * Math.max(rows[0].width, rows[1].width), `the two lines of a handle of the strip are not evened out: ${says}`);
    }
    // Everywhere else, section by section: a coin and a name on one line, and no handle written.
    for (const part of ["chart", "book", "order", "account"]) {
        await w.section(part);
        const short = await page.evaluate(() => [...document.querySelectorAll("#app .tok")].filter((t) => !t.closest("#pair") && t.getBoundingClientRect().width > 0).map((t) => ({
            name: t.querySelector(".nm")?.textContent ?? "", coin: !!t.querySelector(".coin") && t.querySelector(".coin").getBoundingClientRect().width > 0, handle: !!t.querySelector(".hd"),
            lines: t.getBoundingClientRect().height / parseFloat(getComputedStyle(t).fontSize), title: t.title,
        }))); // prettier-ignore
        if (part !== "chart") ok(short.length > 0, `no token is drawn in ${part}`);
        const wrong = short.filter((t) => !t.name || !t.coin || t.handle || t.lines > 2 || !t.title);
        ok(wrong.length === 0, `${part}: not a coin and a short name on one line: ${wrong.map((t) => `${t.name} (${t.lines.toFixed(1)} lines)`).join(", ")}`);
        await w.overflow(`the long-handled market, ${part}`);
        await w.tokenAreas(`the long-handled market, ${part}`);
    }
    // ON THE NARROW PAGE A TOKEN IS PRESSED OVER 44 PX, in every tab of the account, and nothing moved for it.
    if (narrow) {
        for (const tab of ["orders", "balances", "history", "pool"]) {
            await w.atab(tab);
            await w.tokenAreas(`the account's ${tab}`);
        }
        // TOKENS OF THE SHORTEST NAMES (a letter: here every name is cut to that width): 44 px still, and no pane is wider for
        // it. In a table a token's press box grows away from the table's edge.
        const shortest = await page.addStyleTag({ content: ".tok>.nm{max-width:1ch!important}" });
        for (const tab of ["history", "balances"]) {
            await w.atab(tab);
            await w.tokenAreas(`names of one letter, the account's ${tab}`);
            await w.overflow(`names of one letter, the account's ${tab}`);
        }
        await shortest.evaluate((e) => e.remove());
    }
    await w.section("order");
    ok((await w.text("#avail")).endsWith("USD27"), `the form's Available is in "${await w.text("#avail")}"`);

    // ---- her balances: the token of the long handle reads by the name its market gives it, as the strip reads it, and
    // never by the handle; the handle is told to the pointer with the name, and shown whole at a press
    await w.atab("balances");
    const row = '#acct tr[data-token="11"]';
    const cut = await page.evaluate((sel) => {
        const name = document.querySelector(`${sel} .tok .nm`), share = document.querySelector('#acct tr[data-token="5"]'); // prettier-ignore
        return { title: name.closest(".tok").title, share: share.getBoundingClientRect().height };
    }, row);
    ok(cut.title === `BTCS · ${LONG[0]}`, `the pointer over a token of her balances is told "${cut.title}"`);
    // A NAME TOO LONG FOR ITS COLUMN is cut with "…", on one line, in a row no higher for it. (Her balances call a token
    // by a market's name wherever a market names it; what is long there is a label of the person's own: here the
    // shares of a pool whose two tokens she labelled at length, against the same row where the labels are short.)
    const long = await open(context, `tick=off&scheme=${scheme}&market=5&tokens=longest`, narrow);
    await long.atab("balances");
    const lcut = await long.page.evaluate(() => {
        const name = document.querySelector('#acct tr[data-token="5"] .tok .nm');
        return { cut: name.scrollWidth > name.clientWidth + 1, dots: getComputedStyle(name).textOverflow, high: name.closest("tr").getBoundingClientRect().height };
    });
    ok(lcut.cut && lcut.dots === "ellipsis", "a name too long for its column is not cut with …");
    ok(Math.abs(lcut.high - cut.share) < 1, `the row of a long name is ${lcut.high} px high, the same row with a short name ${cut.share}`);
    await long.overflow("balances with a long name");
    await long.page.close();
    // A PRESS ON A TOKEN shows the whole of it, its name and its handle, in the window and over everything, and turns its coin; a press elsewhere puts both back.
    await pressToken(`${row} .tok`);
    await w.until("the whole of a token at a press on it", async () => (await w.count(`${row} .tok .whole`)) === 1);
    const whole = await page.evaluate((sel) => {
        const e = document.querySelector(`${sel} .tok .whole`), b = e.getBoundingClientRect(), at = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2); // prettier-ignore
        const name = document.querySelector(`${sel} .tok > .nm`).getBoundingClientRect();
        return { text: e.textContent, inside: b.left >= -0.5 && b.top >= -0.5 && b.right <= innerWidth + 0.5 && b.bottom <= innerHeight + 0.5, top: !!at && e.contains(at), cut: e.scrollWidth > e.clientWidth + 1, under: b.top - name.bottom, left: b.left - name.left };
    }, row);
    ok(whole.text === `BTCS${LONG[0]}`, `a press on a token of her balances shows "${whole.text}"`);
    ok(whole.inside && whole.top && !whole.cut, "the whole of a token is outside the window, under something, or cut off");
    // (by what is drawn of the token, not by the larger box a narrow page presses it over)
    ok(whole.under >= 0 && whole.under <= 10, `the whole of a token stands ${whole.under} px under its name`);
    await w.until("its coin turned over", () => turned(`${row} .tok .coin .faces`));
    await w.atab("balances");
    await w.until("a press elsewhere puts the token back", async () => (await w.count(`${row} .tok .whole`)) === 0 && !(await turned(`${row} .tok .coin .faces`)));
    // UNDER THE POINTER (a wide page has one) a coin turns to its issuer's picture.
    if (!narrow) {
        await page.hover('#acct tr[data-token="2"] .coin');
        await w.until("a coin under the pointer turns over", () => turned('#acct tr[data-token="2"] .coin .faces'));
        ok((await w.attr('#acct tr[data-token="2"] .coin .face.back', "src")) !== (await w.attr('#acct tr[data-token="2"] .coin .face:not(.back)', "src")), "the other side of a coin is the same picture");
    }

    // ---- two tokens called the same: each its own coin everywhere, and its own handle in the strip
    await w.press("#pick");
    await w.targets("the picker");
    await w.press('#picker [data-mk="6"]');
    await w.until("the look-alike market", async () => (await w.pair()) === "USD/USD");
    const alike = await page.evaluate(() => ({
        strip: [...document.querySelectorAll("#pair .tok")].map((t) => [t.querySelector(".hd").textContent, t.querySelector(".face").getAttribute("src")]),
        book: ["#bk-a", "#bk-p"].map((s) => document.querySelector(`${s} .tok .face`).getAttribute("src")),
    }));
    ok(alike.strip[0][0] === "mybanc.usd" && alike.strip[1][0] === "mybank.usd", `the look-alike's handles in the strip: ${alike.strip.map((t) => t[0]).join(" ")}`);
    ok(alike.strip[0][1] !== alike.strip[1][1] && alike.book[0] === alike.strip[0][1] && alike.book[1] === alike.strip[1][1], "two tokens called the same are not drawn each with its own coin");
    await w.overflow("the look-alike market");
    await done(w, `${tag} tokens`);

    // ---- rows of one list that read alike: those, and only those, with their handles under their names
    w = await open(context, `tick=off&scheme=${scheme}&markets=alike&atab=balances`, narrow);
    page = w.page;
    await w.section("account");
    // (a handle counts where a person can read it: drawn, and inside the window)
    const held = await page.evaluate(() => [...document.querySelectorAll("#acct tbody tr[data-token]")].map((r) => { const hd = r.querySelector(".held .tok .hd"), b = hd?.getBoundingClientRect(); return `${r.getAttribute("data-token")} ${hd && b.width > 0 && b.left >= -0.5 && b.right <= innerWidth + 0.5 ? hd.textContent : ""}`.trim(); })); // prettier-ignore
    ok(held.filter((r) => r.includes(" ")).join(", ") === "2 mybank.usd, 9 mybanc.usd", `her balances write a handle under: ${held.join(", ")}`);
    // (a row of one of the shown market's two tokens is named as the strip names it: by its short name, never by its handle or by another name)
    const named = await page.evaluate(() => {
        const strip = Object.fromEntries([...document.querySelectorAll("#pair .tok")].map((t) => [t.getAttribute("data-tok"), t.querySelector(".nm")?.textContent ?? ""]));
        return Object.keys(strip).map((id) => { const tok = document.querySelector(`#acct tbody tr[data-token="${id}"] .held .tok`); return { id, strip: strip[id], row: tok?.querySelector(".nm")?.textContent ?? null }; });
    });
    ok(named.length === 2 && named.every((t) => t.strip && t.row === t.strip), `her balances do not name the market's two tokens as its strip does: ${JSON.stringify(named)}`);
    await w.overflow("balances with two tokens that read alike");
    await w.tokenAreas("balances with two tokens that read alike");
    await w.press("#pick");
    await w.targets("the menu with two markets that read alike");
    const menu = await page.evaluate(() => [...document.querySelectorAll("#picker [data-mk]")].map((r) => {
        const hds = [...r.querySelectorAll("b > .pair .hd")].filter((e) => { const b = e.getBoundingClientRect(); return b.width > 0 && b.left >= -0.5 && b.right <= innerWidth + 0.5; }); // prettier-ignore
        return { is: `${r.getAttribute("data-mk")} ${[...r.querySelectorAll("b > .pair .nm")].map((e) => e.textContent).join("/")} ${hds.map((e) => e.textContent).join(" ")}`.trim(), marked: hds.length > 0 };
    }));
    ok(menu.filter((m) => m.marked).map((m) => m.is).join(", ") === "1 BTC/USD bridge-a.btc-main mybank.usd, 7 BTC/USD bridge-a.btc-main mybanc.usd", `the menu writes handles in: ${menu.map((m) => m.is).join(", ")}`);
    await w.overflow("the menu with two markets that read alike");
    await shot(w, `${tag} alike menu`);
    await w.press('#picker [data-mk="7"]');
    await w.until("the other BTC/USD, by its dollar's handle", () => page.evaluate(() => [...document.querySelectorAll("#pair .hd")].map((e) => e.textContent).join(" ") === "bridge-a.btc-main mybanc.usd"));
    await done(w, `${tag} alike`);

    // ---- a new market of such tokens: each row shows its token in full, the lists too; the short names are its maker's
    w = await open(context, `tick=off&scheme=${scheme}&sheet=new`, narrow);
    page = w.page;
    await page.waitForSelector("dialog[open] #m-base");
    // (neither the sheet nor its rows, which are what scrolls where the window is low)
    const fits = () => page.evaluate(() => { const d = document.querySelector("dialog[open]"), rows = d.querySelector(".body"); return d.scrollHeight <= d.clientHeight + 1 && rows.scrollHeight <= rows.clientHeight + 1; }); // prettier-ignore
    await w.targets("the new market sheet");
    if (!narrow) ok(await fits(), "the new market sheet scrolls inside itself");
    await w.press("#m-quote");
    const entries = await page.evaluate(() => [...document.querySelectorAll("#m-quote-list [role=option] .tok")].map((t) => ({ handle: t.querySelector(".hd")?.textContent, cut: [...t.querySelectorAll(".hd,.nm")].some((e) => e.scrollWidth > e.clientWidth + 1) })));
    ok(entries.some((e) => e.handle === LONG[1]) && entries.some((e) => e.handle === LONG[0]), "the list of tokens does not write the long handles whole");
    ok(entries.every((e) => !e.cut), "a token of the list is cut off");
    ok((await w.count('#m-quote-list [data-v="other"]')) === 0, "the wallet is shown, yet the list ends with Other…");
    await w.targets("the list of tokens");
    await w.overflow("the list of tokens");
    await w.press('#m-quote-list [data-v="10"]');
    ok((await page.locator("#m-quote .hd").textContent()) === LONG[1], "the row of the token chosen does not write its handle whole");
    ok((await w.value("#m-quote-name")) === "USDSAVIN", `the short name offered for it is "${await w.value("#m-quote-name")}"`);
    // Its maker types another: small letters are capitals, a space and a mark are not taken; emptied, Create is off and says why.
    await w.type("#m-quote-name", "sav 27!");
    ok((await w.value("#m-quote-name")) === "SAV27", `a short name typed as "sav 27!" stands as "${await w.value("#m-quote-name")}"`);
    await w.type("#m-b", "100");
    await w.type("#m-q", "99");
    await w.until("the sheet's amounts are written with the short names", async () => /^1 USD = 0\.990* SAV27$/.test(await w.text("#m-price")));
    ok(!(await page.isDisabled("#ok")), `two tokens, two names and two amounts, yet Create is off: ${await w.text("#dmsg")}`);
    await w.type("#m-quote-name", "");
    await w.sheetEmpty();
    await w.type("#m-quote-name", "sav27");
    await w.until("named again, the market can be made", async () => !(await page.isDisabled("#ok")));
    if (!narrow) ok(await fits(), "the new market sheet, filled in, scrolls inside itself");
    await w.overflow("the new market sheet, filled in");
    await shot(w, `${tag} new market sheet`);
    await w.press("dialog .foot .ghost");
    await done(w, `${tag} new market`);

    // ---- a pair a pool prices (the first market's shares against its Token): the one amount fills the other
    w = await open(context, `tick=off&scheme=${scheme}&sheet=new&shares=1`, narrow);
    page = w.page;
    await page.waitForSelector("dialog[open] #m-b");
    const both = async () => `${await w.value("#m-b")} | ${await w.value("#m-q")}`;
    ok((await w.text("#m-now")) === "1 BTCUSD = 2 BTCMAIN", `the price of the shares is said as "${await w.text("#m-now")}"`);
    await w.type("#m-b", "0.4");
    await w.until("the other amount is filled", async () => (await both()) === "0.4 | 0.8");
    await w.type("#m-q", "0.5");
    await w.until("and the first from the other", async () => (await both()) === "0.25 | 0.5");
    await w.type("#m-q", "");
    await w.until("emptied, the other is empty", async () => (await both()) === " | ");
    await w.sheetEmpty();
    await w.press("#m-bmax");
    await w.until("all of the one is as much as the other covers", async () => (await both()) === "0.5 | 1");
    ok(!(await page.isDisabled("#ok")), `both amounts filled, yet Create is off: ${await w.text("#dmsg")}`);
    if (!narrow) ok(await fits(), "the new market sheet of a priced pair scrolls inside itself");
    await w.overflow("the new market sheet of a priced pair");
    await done(w, `${tag} priced pair`);
}

// ----------------------------------------------- a network with no market yet
/** THE FIRST MARKET, made from the page by a person who has two tokens in the wallet and nothing at the exchange. */
// A YOUNG MARKET (one candle, two, three, five, nine): the times under its candles never stand over one another,
// and none is cut off at the chart's edge; there is always one. (One candle stands 16 px from the edge: its time is
// wider than twice that.)
// THE PRICES AT ITS RIGHT AND THE TAG OF THE LAST PRICE: the tag stands on the axis at the last price's height. No axis
// price is written under it or against it: the one it would cover gives way (its grid line stays), and a price of a
// line the tag is not at is written. Among these charts the tag takes a price in some and none in others.
async function young(context, narrow, tag) {
    const gaveWay = [];
    for (const candles of [1, 2, 3, 5, 9, 120]) {
        const w = await open(context, `tick=off&candles=${candles}`, narrow);
        await w.section("chart");
        await w.until(`the chart of ${candles} candles`, async () => (await w.count("#plot .candle")) > 0);
        const drawn = await w.page.evaluate(() => {
            const plot = document.querySelector("#plot svg").getBoundingClientRect();
            return { candles: document.querySelectorAll("#plot .candle").length, times: [...document.querySelectorAll("#plot text.tm")].map((t) => { const b = t.getBoundingClientRect(); return { text: t.textContent, left: b.left - plot.left, right: b.right - plot.left }; }) };
        }); // prettier-ignore
        const says = drawn.times.map((t) => `${t.text} ${t.left.toFixed(0)}-${t.right.toFixed(0)}`).join(", ");
        ok(drawn.candles >= Math.min(candles, 2) && drawn.candles <= candles, `the chart of ${candles} candles draws ${drawn.candles}`);
        ok(drawn.times.length >= 1, `a chart of ${candles} candles has no time under it`);
        ok(drawn.times.every((t) => t.left >= -0.5), `a chart of ${candles} candles: a time is cut off at the left edge: ${says}`);
        ok(drawn.times.every((t, i) => i === 0 || t.left >= drawn.times[i - 1].right + 2), `a chart of ${candles} candles: its times stand over one another: ${says}`);
        const axis = await w.page.evaluate(() => {
            const svg = document.querySelector("#plot svg"), plot = svg.getBoundingClientRect(), box = (e) => { const b = e.getBoundingClientRect(); return { top: b.top - plot.top, bottom: b.bottom - plot.top }; }; // prettier-ignore
            const mark = svg.querySelector("rect.ptag");
            return { lines: [...svg.querySelectorAll("line.grid")].map((l) => box(l).top), prices: [...svg.querySelectorAll("text.ap")].map((t) => ({ text: t.textContent, ...box(t) })), tag: mark && box(mark), last: svg.querySelector("text.ptagt")?.textContent ?? null };
        }); // prettier-ignore
        const stands = `the tag ${axis.tag ? `${axis.tag.top.toFixed(0)}-${axis.tag.bottom.toFixed(0)}` : "none"}; ${axis.prices.map((p) => `${p.text} ${p.top.toFixed(0)}-${p.bottom.toFixed(0)}`).join(", ")}`;
        ok(!!axis.tag && axis.tag.bottom - axis.tag.top >= 16 && !!axis.last && axis.lines.length === 5, `a chart of ${candles} candles has not its five grid lines and the tag of the last price: ${axis.lines.length} lines; ${stands}`);
        // (a pixel of air at the least between the tag and a price that is written)
        ok(axis.prices.every((p) => p.bottom <= axis.tag.top - 1 || p.top >= axis.tag.bottom + 1), `a chart of ${candles} candles: an axis price is written under the last price's tag or against it: ${stands}`);
        // (a line 20 px or more from the tag's middle is not one the tag is at: its price is written, at the line)
        const middle = (axis.tag.top + axis.tag.bottom) / 2, written = (y) => axis.prices.some((p) => Math.abs((p.top + p.bottom) / 2 - y) <= 3); // prettier-ignore
        ok(axis.lines.filter((y) => Math.abs(y - middle) >= 20).every(written), `a chart of ${candles} candles: a grid line the tag is not at has no price written: lines ${axis.lines.map((y) => y.toFixed(0)).join(" ")}; ${stands}`);
        gaveWay.push(5 - axis.prices.length);
        if (candles === 2) await shot(w, `${tag} two candles`);
        await done(w, `${tag} young ${candles}`);
    }
    ok(gaveWay.includes(1) && gaveWay.includes(0) && gaveWay.every((n) => n <= 1), `the young charts do not show both a price that gives way to the tag and a chart whose five prices are all written: prices not written ${gaveWay.join(" ")}`);
}

// ------------------------------------------------ a press that failed
// WHAT A PRESS THAT DID NOT DO ITS WORK IS ANSWERED WITH: the page's own words for the kind of failure, in the sheet
// (or under the form's button) and at the foot of the page. The text as it came stands nowhere a person sees until
// "Details" beside those words is pressed, and then under them only. The sheet stays open with what was typed, and
// its button asks again. (What came back on a node when the wallet's question was closed was printed whole.)
const ASKED = "needs-user: tokens c8c6aa01f3: Wallet needs your OK: @ex wants to move 0.00197838 ex.#5.";
const SENDING = "host: request 41 of alice42 at node-7";
/** What fails a reading of what an order would do, naming no kind; and the words of each kind that has its own, for a reading. */
const UNREAD = "quote 41 of alice42 could not be read at node-7";
const UNREAD_KINDS = [
    ["instance-ended", "Interrupted. Try again"], ["not-signed-in", "Sign in"], ["no-place", "The network is busy"], ["lost", "Connection lost"], ["too-slow", "Connection too slow"],
    ["reset", "Out of date. Try again"], ["refused", "Not available now"], ["key-replaced", "Sign in again"], ["out-of-fuel", "Out of fuel"], ["not-allowed", "Not allowed"],
    ["vault-locked", "Locked. Unlock with your passkey"], ["vault-apart", "Not available on this page"], ["other-passkey", "Another passkey is needed"],
    // (kinds whose words are a press's: nobody pressed)
    ["host", "Not available now"], ["unknown-outcome", "Not available now"], ["declined", "Not available now"], ["chain", "Not available now"], ["needs-user", "Not available now"],
]; // prettier-ignore
const CAME = /needs-user|c8c6|Wallet needs|@ex|0\.00197838|ex\.#5|request 41|alice42|node-7/;
async function failures(context, narrow, tag) {
    const w = await open(context, "tick=off", narrow);
    const { page } = w;
    /** The next press that sends something is answered so (the dummy hooks' `fail`). */
    const play = (refused, how) => page.evaluate(([r, h]) => window.exMock.fail(r, h ?? undefined), [refused, how ?? null]);
    /** Nothing of a failure's text is written where a person sees it (what is folded away is not), but in `but`. */
    const unseen = async (where, but = null) => {
        const text = await page.evaluate((but) => {
            const raw = but && document.querySelector(but);
            return document.body.innerText.replace(raw ? raw.innerText : "", "");
        }, but);
        ok(!CAME.test(text), `${where}: the failure's text as it came is on the page: "${(text.match(CAME) ?? [""])[0]}"`);
    };
    /** A line's words are said as a reason is: in the colour it has without being an answer at all, or not. */
    const calm = (id) => page.evaluate((id) => {
        const at = document.querySelector(id), now = getComputedStyle(at).color, was = at.className;
        at.className = "";
        const plain = getComputedStyle(at).color;
        at.className = was;
        return now !== plain;
    }, id);
    const details = async (id, where, came = ASKED) => {
        ok((await page.getAttribute(`${id} .det`, "aria-expanded")) === "false" && (await w.count(`${id} .raw`)) === 0, `${where}: Details are open before they are pressed`);
        await w.press(`${id} .det`);
        const r = await page.evaluate((id) => {
            const raw = document.querySelector(`${id} .raw`), b = raw?.getBoundingClientRect();
            const det = document.querySelector(`${id} .det`).getBoundingClientRect();
            return raw ? { text: raw.textContent, under: b.top - det.bottom } : null;
        }, id);
        ok(r !== null && r.text === came, `${where}: Details pressed do not show the text as it came ("${r?.text}")`);
        ok(r.under >= -0.5, `${where}: the press of Details lies over the text under it (${(-r.under).toFixed(0)} px)`);
        await unseen(`${where}, Details open`, `${id} .raw`);
    };

    // ---- A SHEET. The wallet's question is closed with no answer.
    await w.atab("balances");
    await w.press('#acct tr[data-token="2"] [data-fund="deposit"]');
    await w.type("#mv-amt", "5");
    await play(ASKED, "closed");
    await w.press("#ok");
    await w.toast("Not approved");
    ok((await w.count("dialog[open]")) === 1, "the sheet did not stay open");
    await w.until("the sheet says Not approved", async () => (await w.count("#dlg #dmsg .said")) === 1 && (await w.text("#dlg #dmsg .said")) === "Not approved");
    await unseen("the wallet's question closed");
    ok(await calm("#dlg #dmsg"), "Not approved is said as an error is");
    await w.targets("the sheet after a press that failed");
    await details("#dlg #dmsg", "the sheet");
    await shot(w, `${tag} a failed press and its details`);
    // A failure of the sending, in the same sheet: its few words, as an error, and its Details closed again.
    await play(SENDING);
    await w.press("#ok");
    await w.toast("Could not be sent");
    await w.until("the sheet says Could not be sent", async () => (await w.text("#dlg #dmsg .said")) === "Could not be sent");
    ok(!(await calm("#dlg #dmsg")), "a failure of the sending is said as a reason is");
    ok((await page.getAttribute("#dlg #dmsg .det", "aria-expanded")) === "false", "the Details of a new failure come open");
    await unseen("a failure of the sending");
    // The second press asks again: answered with yes, the deposit is made and the sheet closes.
    await w.press("#ok");
    await w.toast("Transferred");
    await w.until("the sheet closes", async () => (await w.count("dialog[open]")) === 0);

    // ---- A ROW'S PRESS has no line of its own: the word at the foot says it, and the row stays.
    await w.atab("orders");
    await play(ASKED, "busy");
    await w.press("#acct tr[data-mark]:first-of-type [data-cancel]");
    await w.toast("The wallet was asking something else. Try again");
    await unseen("an order's Cancel");

    // ---- THE ORDER FORM: under its button.
    await w.section("order");
    await w.type("#price", "60000");
    await w.type("#amount", "0.01");
    await w.goes("0.01 BTC at 60,000");
    await play(ASKED, "blocked");
    await w.press("#go");
    await w.toast("Blocked. Allow it in Settings › Apps");
    await w.until("the form says Blocked", async () => (await w.count("#msg .said")) === 1 && (await w.text("#msg .said")) === "Blocked. Allow it in Settings › Apps");
    await unseen("the order form");
    ok((await calm("#msg")) && (await w.value("#amount")) === "0.01" && !(await page.locator("#go").isDisabled()), "the form after a blocked question: not calm, or the amount gone, or the button off");
    await w.targets("the form after a press that failed");
    await details("#msg", "the form");
    await shot(w, `${tag} a failed order and its details`);
    await w.press("#go");
    await w.toast("Order placed");

    // ---- A READING THAT COULD NOT BE HAD (what the order typed would do). Nobody pressed: the button is off and says
    // so, in the page's words for the kind of what failed the read; that text is under the button behind Details, and
    // nowhere else. Had again, the button is to press and nothing stands under it.
    const unreadable = (why) => page.evaluate((why) => window.exMock.unreadable(why), why);
    await unreadable(UNREAD);
    await w.type("#price", "60000");
    await w.type("#amount", "0.02");
    await w.refused("Not available now", { details: true });
    ok((await w.count("#msg .said")) === 0, "the button's words are said a second time under it");
    await unseen("a reading that could not be had");
    await w.targets("the form, a reading that could not be had");
    await details("#msg", "the form, a reading that could not be had", UNREAD);
    await shot(w, `${tag} a reading not had and its details`);
    // each kind's words are the button's own: on one line, none cut off, and the Details of each come closed
    for (const [i, [kind, says]] of UNREAD_KINDS.entries()) {
        await unreadable(`${kind}: request 41 of alice42 at node-7`);
        await w.type("#amount", i % 2 ? "0.02" : "0.03");
        await w.refused(says, { details: true });
    }
    await unseen("a reading that could not be had, by its kind");
    await shot(w, `${tag} a reading not had by its kind`);
    // (had again: the form says what the order would cost, which only a reading says)
    await unreadable(null);
    await w.type("#amount", "0.01");
    await w.until("what the order would cost is read again", async () => /^[\d,.]+ USD$/.test(await w.text("#est")));
    await w.goes("0.01 BTC at 60,000");
    // IN A SHEET (pool shares sold): it is the reason the sheet's button is off, with Details beside it.
    await w.atab("pool");
    await w.press('[data-pool="sell"]');
    await unreadable(UNREAD);
    await w.type("#s-amt", "1");
    await w.until("the sheet says Not available now, its button off", async () => (await w.count("#dlg #dmsg .said")) === 1 && (await w.text("#dlg #dmsg .said")) === "Not available now" && (await page.isDisabled("#ok")));
    await details("#dlg #dmsg", "the sheet, a reading that could not be had", UNREAD);
    await shot(w, `${tag} a sheet's reading not had and its details`);
    await done(w, `${tag} failures`);

    // ---- THE MOCK'S ADDRESS plays a failure of every press (for a look at it): `?fail=`.
    const m = await open(context, "tick=off&fail=closed&atab=balances", narrow);
    await m.atab("balances");
    await m.press('#acct tr[data-token="2"] [data-fund="deposit"]');
    await m.type("#mv-amt", "5");
    await m.press("#ok");
    await m.toast("Not approved");
    // (and the next press as well: its answer is a new one, whose Details are closed, in the sheet still open)
    await m.press("#dlg #dmsg .det");
    await m.press("#ok");
    await m.until("the second press fails as the first", async () => (await m.count('dialog[open] #dmsg .det[aria-expanded="false"]')) === 1);
    await done(m, `${tag} failures by the address`);
    // (and `?unread=` a reading that cannot be had, by its kind)
    const u = await open(context, "tick=off&unread=lost", narrow);
    await u.section("order");
    await u.type("#price", "60000");
    await u.type("#amount", "0.01");
    await u.refused("Connection lost", { details: true });
    await done(u, `${tag} a reading not had by the address`);
}

// ------------------------------------------------ two markets of one pair
// TWO MARKETS OF THE SAME TWO TOKENS ARE TOLD APART BY THEIR FEE (`?markets=twin`: one market more of BTC and USD, at
// 0.30%; the first is at 0.10%). The menu's two rows differ by the fee each row says; a market's cell in the open
// orders, and the name of each pool's shares in the balances, have the fee after the name: a piece of its own, shown
// whole inside its cell however short the name before it is cut.
async function twins(context, narrow, tag) {
    const w = await open(context, "tick=off&markets=twin", narrow);
    const { page } = w;
    /** The fees written after names (`selector`), as drawn: each one's words, and whether it is shown whole inside its cell. */
    const fees = async (where, selector, want) => {
        const got = await page.evaluate((selector) => [...document.querySelectorAll(selector)].map((f) => {
            const b = f.getBoundingClientRect(), box = f.closest("td").getBoundingClientRect(); // prettier-ignore
            return { text: f.textContent.trim(), whole: b.width > 0 && b.height > 0 && b.left >= box.left - 0.5 && b.right <= box.right + 0.5 && b.left >= -0.5 && b.right <= innerWidth + 0.5 };
        }), selector);
        const texts = got.map((f) => f.text).sort();
        ok(JSON.stringify(texts) === JSON.stringify(want), `${where}: the fees after the names are ${JSON.stringify(texts)}`);
        ok(got.every((f) => f.whole), `${where}: a fee after a name is not shown whole inside its cell`);
    };
    // THE MENU: every row's fee is in view inside the row; the two rows of BTC/USD differ by theirs; the market that is
    // the side pool of one of the two says of which, by its fee, and its row is no wider for it.
    await w.press("#pick");
    const rows = await page.evaluate(() => [...document.querySelectorAll("#picker [data-mk]")].map((r) => {
        const fee = r.querySelector(":scope > .fee"), b = fee?.getBoundingClientRect(), box = r.getBoundingClientRect(); // prettier-ignore
        const tag = r.querySelector(".sidetag"), words = document.createRange(), price = r.querySelector(":scope > span:not(.fee)").getBoundingClientRect(); // prettier-ignore
        if (tag) words.selectNodeContents(tag);
        return { name: [...r.querySelectorAll("b > .pair .nm")].map((n) => n.textContent).join("/"), fee: fee ? fee.innerText.trim() : null, shown: !!b && b.width > 0 && b.height > 0 && b.left >= box.left - 0.5 && b.right <= box.right + 0.5, side: tag?.innerText.replace(/\s+/g, "") ?? null, under: !!tag && words.getBoundingClientRect().right > price.left + 0.5 };
    }));
    const two = rows.filter((r) => r.name === "BTC/USD").map((r) => r.fee).sort();
    ok(JSON.stringify(two) === '["0.10%","0.30%"]', `the menu's two rows of BTC/USD say the fees ${JSON.stringify(two)}`);
    ok(rows.every((r) => r.shown), `a row of the menu does not have its fee in view inside it: ${rows.filter((r) => !r.shown).map((r) => r.name).join(", ")}`);
    // (its words as they are drawn, whatever their lines: the engines differ in what they call the space a line broke at)
    const side = rows.filter((r) => r.side !== null).map((r) => r.side);
    ok(JSON.stringify(side) === '["SidepoolofBTC/USD0.10%"]', `the side pool's row says ${JSON.stringify(side)} (its words without their spaces)`);
    ok(!rows.some((r) => r.under), "the side pool's words run under its row's price");
    await shot(w, `${tag} two markets of one pair in the menu`);
    await w.press('#picker [data-mk="8"]');
    await w.until("the second market is shown, at its fee", async () => (await w.text("#feestat")) === "0.30%" && (await w.pair()) === "BTC/USD");
    // HER OPEN ORDERS: three in the first, one in the second (and one in ETH/USD, which is the only market of its two tokens).
    await w.atab("orders");
    await fees("open orders", "#acct tr[data-mark] .pair-fee > .fee", ["0.10%", "0.10%", "0.10%", "0.30%"]);
    // (the two names are whole beside their fee: it went under them where the column is tight)
    const cut = await page.evaluate(() => [...document.querySelectorAll("#acct tr[data-mark] .pair-fee .nm")].filter((n) => n.scrollWidth > n.clientWidth + 1).map((n) => n.textContent));
    ok(cut.length === 0, `open orders: a name is cut short beside its market's fee: ${cut.join(", ")}`);
    await shot(w, `${tag} two markets of one pair in the open orders`);
    // HER BALANCES: the shares of each of the two pools.
    await w.atab("balances");
    await fees("balances", "#acct tr[data-token] .held .tok > .fee", ["0.10%", "0.30%"]);
    await shot(w, `${tag} two pools of one pair in the balances`);
    await done(w, `${tag} two markets of one pair`);
}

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
    // Nothing at the exchange and the wallet not shown: the press that opened the sheet is the ask. (The sample wallet says yes.)
    await w.until("the person's tokens, as the wallet lists them", async () => (await w.count("dialog h3")) > 0 && (await w.text("#ok")) === "Create");
    await w.targets("the new market sheet");
    ok((await w.attr("#m-base", "data-v")) === "1" && (await w.attr("#m-quote", "data-v")) === "2", "the first two of the person's tokens are not the ones chosen");
    // The list under a row: every token of hers with its handle whole, and no "Other…" (the wallet is shown: all is listed).
    await w.press("#m-base");
    const listed = await page.locator("#m-base-list [role=option]").evaluateAll((all) => all.map((o) => o.querySelector(".hd")?.textContent ?? o.textContent));
    ok(listed.join(" ") === "psi mybank.usd bridge-a.btc-main mybanc.usd intercontinentalexchange+255.usd-savings-2027-a", `the list of her tokens is: ${listed.join(" ")}`);
    await w.targets("the list of tokens");
    await w.press("#m-base");
    ok((await w.count("#m-base-list")) === 0, "a second press of the row does not close its list");
    ok((await w.text("#m-bmax")) === "50,000 PSI" && (await w.text("#m-qmax")) === "82,000 USD", `what there is of each is not what is in the wallet: ${await w.text("#m-bmax")} | ${await w.text("#m-qmax")}`);
    ok((await shown("dialog .primary")) === 1, "the sheet has more than its one primary action");
    await w.type("#m-b", "1000");
    await w.type("#m-q", "250");
    await press("#ok");
    await w.toast("Market created");
    await w.until("the market made is the one shown", async () => (await w.count("#pair")) > 0 && (await w.pair()) === "PSI/USD" && (await w.text("#feestat")) === "0.10%");
    ok(presses === 2, `the first market took ${presses} presses, not 2`);
    ok((await w.count("dialog")) === 0, "the sheet did not close");
    // What it took came out of the wallet: all of it is in the pool, and the shares are the person's.
    await w.atab("balances");
    await w.press('#acct tr[data-token="1"] [data-fund="deposit"]');
    await w.until("what is left in the wallet", async () => (await w.count("#mv-avail")) > 0 && (await w.text("#mv-avail")) === "49,000" && (await w.text("#mv-unit")) === "PSI");
    await w.press("dialog .foot .ghost");
    // A market made a moment ago has no history: the Pool tab says so in one line, and nothing of it is out of view.
    await w.poolPane("none", "of a market made a moment ago");
    await w.targets("the pool of a new market");
    await done(w, `${tag} first market`);
}

/** A market with no history yet: the first market of a network, made by its presses (looked at step by step in `firstMarket`). */
async function newMarket(context) {
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(BASE + "?tick=off&markets=none&show=nowallet");
    await page.waitForSelector("#firstmarket");
    const w = walker(page, false);
    w.errors = errors;
    await w.press("#firstmarket");
    await w.until("the person's tokens, as the wallet lists them", async () => (await w.count("#ok")) > 0 && (await w.text("#ok")) === "Create");
    await w.type("#m-b", "1000");
    await w.type("#m-q", "250");
    await w.press("#ok");
    await w.until("the market made is the one shown", async () => (await w.count("#pair")) > 0 && (await w.pair()) === "PSI/USD");
    return w;
}
/** THE POOL TAB IN WINDOWS OF THREE SIZES, with the sample history and with none: it never scrolls inside its pane. */
// ---------------------------------------------------------- a wide device that is touched
/**
 * A WIDE WINDOW OF A DEVICE THAT IS TOUCHED (a tablet): a token is pressed over 44 px there too, in every tab of the
 * account, and A TABLE'S HEADING STAYS OVER THE ROWS THAT PASS UNDER IT, whatever of a row is drawn over its press box.
 */
async function touched(context, tag) {
    const w = await open(context, "tick=off", false);
    const { page } = w;
    ok(await page.evaluate(() => matchMedia("(pointer:coarse)").matches), "the window of a device that is touched does not say that it is");
    await w.tokenAreas("touched, the page", true);
    for (const tab of ["orders", "balances", "history", "pool"]) {
        await w.atab(tab);
        await w.tokenAreas(`touched, the account's ${tab}`, true);
    }
    await w.atab("history");
    const over = await page.evaluate(() => {
        const pane = document.querySelector("#acct"), heads = [...pane.querySelectorAll("th")].filter((h) => h.getBoundingClientRect().width > 0), wrong = []; // prettier-ignore
        const room = pane.scrollHeight - pane.clientHeight;
        for (let top = 0; top <= Math.min(room, 96); top += 4) {
            pane.scrollTop = top;
            for (const h of heads) {
                const b = h.getBoundingClientRect();
                for (let x = b.left + 1; x < b.right; x += 6) {
                    const at = document.elementFromPoint(x, b.top + b.height / 2);
                    if (at && !at.closest("th") && pane.contains(at)) wrong.push(`${at.textContent.trim().slice(0, 14)} over "${h.textContent.trim()}"`);
                }
            }
        }
        pane.scrollTop = 0;
        return { room, heads: heads.length, wrong: [...new Set(wrong)] };
    });
    ok(over.room >= 96 && over.heads > 3, `the history does not scroll under its heading here (${over.room} px, ${over.heads} headings)`);
    ok(over.wrong.length === 0, `a row passing under the table's heading is drawn over it: ${over.wrong.join("; ")}`);
    await done(w, `${tag} touched`);
}

const POOL_SIZES = [[1280, 900], [1440, 900], [1280, 720]]; // prettier-ignore
async function poolTab(context, size) {
    let w = await open(context, "tick=off", false);
    await w.poolPane("drawn", `at ${size}, with its history`);
    await done(w, `the pool tab ${size}`);
    await w.page.close();
    w = await newMarket(context);
    await w.poolPane("none", `at ${size}, of a market made a moment ago`);
    await done(w, `the pool tab ${size}, no history`);
}

// ------------------------------------------------------ the address says the view
/**
 * THE ADDRESS SAYS THE VIEW (src/lib/address.ts), in a tab's own history. Each move of a person's (a tab of the
 * account, what the chart shows, Spot or Margin, a market chosen; narrow: a section) is written to the address, which
 * then names what is shown; Back returns through the views one by one and Forward goes on through them again, the page
 * never loaded anew; the page loaded again at an address shows the view it showed there, and Back still returns from
 * it. An address that names what is not there is said truly in place: Back from it leaves the page.
 */
async function address(context, narrow, tag) {
    const w = await open(context, "tick=off&margin=long", narrow);
    const { page } = w;
    const at = () => new URL(page.url()).search;
    const view = () => page.evaluate(() => ({
        market: Number(/^market (\d+) /.exec(document.querySelector("#detailtext")?.textContent ?? "")?.[1] ?? 0),
        atab: document.querySelector('#atabs [aria-pressed="true"]')?.getAttribute("data-atab") ?? null,
        chart: (document.querySelector('#mode [aria-pressed="true"]')?.textContent ?? "").toLowerCase(),
        form: document.querySelector("#form")?.getAttribute("data-mode") ?? "spot",
        ntab: document.querySelector("#app")?.getAttribute("data-ntab") ?? null,
    })); // prettier-ignore
    // (WHETHER THE PAGE WAS LOADED ANEW: a mark the walk puts on the document's window; a page loaded anew has none, and
    // is given another. Not `performance.timeOrigin`: in Playwright's WebKit that figure of ONE document moves on by a
    // millisecond now and then (measured, 23 Dec: three figures in 150 s, the document never loaded again), and this
    // walk's last check was red once for it.)
    const born = () => page.evaluate(() => (window.walkBorn ??= Math.random()));
    /** The address names what is shown: each key it has, and for each it has not, the usual (the form: whichever the page opens on). */
    const says = async (where) => {
        const q = new URLSearchParams(at()), v = await view(); // prettier-ignore
        const named = { market: Number(q.get("market") ?? 1), atab: q.get("atab") ?? "orders", chart: q.get("view") ?? "price", form: q.get("form") ?? v.form, ntab: narrow ? (q.get("tab") ?? "chart") : v.ntab };
        ok(JSON.stringify(named) === JSON.stringify(v), `${where}: the address ${at()} names ${JSON.stringify(named)}, and the page shows ${JSON.stringify(v)}`);
        return v;
    };
    await w.until("the margin form, as the sample page opens", async () => (await view()).form === "margin" && (await view()).market === 1);
    const first = await born();
    const places = [{ what: "the page as it opened", at: at(), view: await says("as the page opened") }];
    ok(places[0].at === "?tick=off&margin=long", `the page wrote its address with no move made: ${places[0].at}`);
    /** One move: the press, the address another than it was, and naming what is then shown. */
    const move = async (what, selector) => {
        const before = at();
        await w.press(selector);
        await w.until(`${what}: the address is another`, () => at() !== before);
        places.push({ what, at: at(), view: await says(what) });
    };
    if (narrow) await move("the Account section", '#ntabs [data-ntab="account"]');
    await move("the Balances tab", '#atabs [data-atab="balances"]');
    if (narrow) await move("the Chart section", '#ntabs [data-ntab="chart"]');
    await move("the depth chart", "#mode button:nth-child(2)");
    if (narrow) await move("the Order section", '#ntabs [data-ntab="order"]');
    await move("the Spot form", "#form #modes button:first-child");
    const spot = places.length - 1;
    await w.press("#pick");
    await move("another market", '#picker [data-mk="2"]');
    // A press on what is shown already is no move: Back from here is still the place before (the loop below).
    await w.section("account");
    if (narrow) places.push({ what: "the Account section again", at: at(), view: await says("the Account section again") });
    await w.press('#atabs [data-atab="balances"]');
    const shows = async (i) => at() === places[i].at && JSON.stringify(await view()) === JSON.stringify(places[i].view);
    // BACK, one view at a time, to where the page opened; FORWARD, through them again. The same page all along.
    for (let i = places.length - 2; i >= 0; i--) {
        await page.goBack();
        await w.until(`Back shows ${places[i].what} (${places[i].at}), not ${at()}`, () => shows(i));
    }
    for (let i = 1; i < places.length; i++) {
        await page.goForward();
        await w.until(`Forward shows ${places[i].what} (${places[i].at}), not ${at()}`, () => shows(i));
    }
    ok((await born()) === first, "Back and Forward loaded the page anew");
    // LOADED AGAIN at the place where Spot was chosen (the sample page opens on Margin): the same view; and Back from
    // there is the place before it still.
    for (let i = places.length - 2; i >= spot; i--) await page.goBack();
    await w.until(`Back shows ${places[spot].what}`, () => shows(spot));
    await page.reload();
    await page.waitForSelector("#strip #pair");
    await w.until(`loaded again at ${places[spot].at}, the page shows what it showed there, not ${at()}`, () => shows(spot));
    await page.goBack();
    await w.until(`after the page was loaded again, Back shows ${places[spot - 1].what}`, () => shows(spot - 1));
    await done(w, `${tag} address`);
    // WHAT IS NOT THERE: a market this network has not, a tab it does not offer, Margin where no market of it has it
    // asked for by the address of a tab opened new. The first market, its open orders and the Spot form are shown, the
    // address names none of the three, and Back leaves the page: the correction added no entry.
    const other = await open(context, "tick=off&flags=network&market=99&atab=lending&form=margin&view=depth", narrow);
    const there = () => new URL(other.page.url()).search;
    await other.until(`the address said truly, not ${there()}`, () => there() === "?tick=off&flags=network&view=depth");
    const shown = await other.page.evaluate(() => [document.querySelector("#detailtext")?.textContent.split(" ").slice(0, 2).join(" "), document.querySelector('#atabs [aria-pressed="true"]')?.getAttribute("data-atab"), document.querySelector("#form")?.getAttribute("data-mode") ?? "spot", document.querySelector('#mode [aria-pressed="true"]')?.textContent]);
    ok(shown.join("|") === "market 1|orders|spot|Depth", `the nearest view that is, is not what is shown: ${shown.join("|")}`);
    await other.page.goBack();
    await other.until(`Back from a corrected address leaves the page, and does not stay at ${other.page.url()}`, () => other.page.url() === "about:blank");
    await other.page.close();
}

// ------------------------------------------- by the window: the price's label, the margin form's head
/**
 * THE PRICE'S LABEL AND THE MARGIN FORM'S HEAD, BY THE WINDOW (src/components/form.tsx `PriceLabel`,
 * src/components/margin.tsx `HeadPress`), on the sample's margin account with a loan standing.
 * THE PRICE'S LABEL, in both forms: on a phone it stands inside the price's box, at the left, whole, the figure after
 * it and the token last, and the field is its box alone (no line over it); in a wide window it stands over the box.
 * The amount's and the total's stand over their boxes at every width.
 * THE HEAD: in a short phone window (lower than 730 px) it opens closed, 44 px high, to its line of the margin level
 * and the liq. price; pressed where its chevron is drawn it opens what is borrowed, with its rate, and the collateral,
 * in place and in the window; pressed there again it closes them. In any other window the head has no press of its
 * own and its lines all stand.
 */
async function byWindow(context, narrow, height, tag) {
    const w = await open(context, "tick=off&margin=long&tab=order", narrow);
    const { page } = w;
    const mode = async () => (await w.attr("#form", "data-mode")) ?? "spot";
    await w.until("the margin form with its head, as the sample page opens", async () => (await mode()) === "margin" && (await w.count("#mhead #mlevel")) === 1);
    const head = () => page.evaluate(() => {
        const h = document.querySelector("#form #mhead"), b = h.getBoundingClientRect(), press = h.querySelector("#mfold"); // prettier-ignore
        const drawn = (selector) => { const r = h.querySelector(selector)?.getBoundingClientRect(); return !!r && r.height > 0 && r.top >= 0 && r.bottom <= innerHeight; }; // prettier-ignore
        // (the chevron's place: 16 px before the head's right edge, at the middle of its first 44 px)
        const x = b.right - 16, y = b.top + 22, on = document.elementFromPoint(x, y); // prettier-ignore
        return { fold: h.getAttribute("data-fold"), high: Math.round(b.height * 10) / 10, press: press && { open: press.getAttribute("aria-expanded"), x, y, own: !!on && press.contains(on), inside: b.top >= 0 && b.top + 44 <= innerHeight }, loan: drawn("#mloan"), balance: drawn("#mcoll"), level: drawn("#mlevel"), liq: drawn("#mliqnow") };
    }); // prettier-ignore
    let at = await head();
    if (narrow && height < 730) {
        ok(at.fold === "closed" && Math.abs(at.high - 44) <= 0.5 && at.press?.open === "false" && at.level && at.liq && !at.loan && !at.balance, `in a short phone window the margin form's head does not open closed, 44 px high, to its line of the margin level and the liq. price: ${JSON.stringify(at)}`);
        const turn = async (to) => {
            const now = await head();
            ok(!!now.press && now.press.own && now.press.inside, `the head's own press is not there to be pressed at its chevron, in the window and on top: ${JSON.stringify(now)}`);
            await page.mouse.click(now.press.x, now.press.y);
            await w.until(`the head ${to} after a press at its chevron`, async () => (await w.attr("#mhead", "data-fold")) === to);
            await w.overflow("after the head's own press");
            return head();
        };
        at = await turn("open");
        const loan = await w.text("#mloan");
        ok(at.press?.open === "true" && at.loan && at.balance && at.level && at.liq && /^Borrowed ?[\d,.]+ ?USD ?@ [\d.]+% APR$/.test(loan), `pressed at its chevron the head does not open what is borrowed, with its rate, and the collateral, in the window: ${JSON.stringify(at)} "${loan}"`);
        await shot(w, `${tag} head open`);
        at = await turn("closed");
        ok(Math.abs(at.high - 44) <= 0.5 && at.press?.open === "false" && !at.loan && !at.balance && at.level && at.liq, `pressed again at its chevron the head does not close to its 44 px: ${JSON.stringify(at)}`);
    } else ok(at.fold === null && at.press === null && at.loan && at.balance && at.level && at.liq, `in a window that is not a short phone window the margin form's head has a press of its own, or not all its lines stand: ${JSON.stringify(at)}`);
    const label = () => page.evaluate(() => {
        const field = document.querySelector("#form #f-price"), l = field?.querySelector("#l-price"), box = field?.querySelector(".inp"), figure = box?.querySelector("input"), token = box?.querySelector(".tok"); // prettier-ignore
        if (!field || !l || !box || !figure || !token) return null;
        const lb = l.getBoundingClientRect(), b = box.getBoundingClientRect(), f = figure.getBoundingClientRect(), t = token.getBoundingClientRect(), words = document.createRange(); // prettier-ignore
        words.selectNodeContents(l);
        const over = (selector) => { const input = document.querySelector(selector), name = input?.closest(".fld")?.querySelector(":scope > span")?.getBoundingClientRect(), its = input?.closest(".inp")?.getBoundingClientRect(); return !!name && !!its && name.height > 0 && name.bottom <= its.top + 0.5; }; // prettier-ignore
        return {
            says: l.textContent, whole: lb.width > 0 && words.getBoundingClientRect().width <= lb.width + 0.5, inBox: lb.left >= b.left && lb.right <= b.right && lb.top >= b.top && lb.bottom <= b.bottom,
            inOrder: lb.left - b.left <= 16 && lb.right <= f.left + 0.5 && f.right <= t.left + 0.5, alone: Math.abs(field.getBoundingClientRect().height - b.height) <= 0.5, over: lb.bottom <= b.top + 0.5, others: over("#amount") && over("#total"),
        };
    }); // prettier-ignore
    for (const form of ["margin", "spot"]) {
        if (form === "spot") {
            await w.press("#form #modes button:first-child");
            await w.until("the spot form", async () => (await mode()) === "spot");
        }
        await w.press("#form .types button:first-child");
        await w.until(`the ${form} form's limit order, its price's field`, async () => (await w.count("#form #f-price #price")) === 1);
        const l = await label();
        ok(!!l && l.says === "Price" && l.whole && l.others && (narrow ? l.inBox && l.inOrder && l.alone : l.over && !l.inBox), `the ${form} form: ${narrow ? "on a phone the price's label does not stand inside its box at the left, whole, the figure after it and the token last, with no line over the box" : "in a wide window the price's label does not stand over its box"}, or the amount's and the total's do not stand over theirs: ${JSON.stringify(l)}`);
        if (narrow) await shot(w, `${tag} price label ${form}`);
    }
    await done(w, `${tag} by the window`);
}

// ------------------------------------------------ the margin form's head with nothing owed
/**
 * THE MARGIN FORM'S HEAD WITH NOTHING OWED (src/components/margin.tsx `Balance`, `balanceLines`).
 * IN A SHORT PHONE WINDOW (lower than 730 px) IT IS THE BALANCE AND NOTHING ELSE, 44 px high: the balance's name and
 * what the account holds. IT HAS NO PRESS AND NO CHEVRON: nothing in it takes the focus or says that it opens
 * anything; the head's last 44 px, the chevron's room, are painted as the head's ground and nothing stands in them;
 * and a press there, or on the name, changes nothing on the page.
 * HOW THE BALANCE STANDS, at the window's width and at 390, 360 and 320 (the window made narrower in place): ON ONE LINE
 * WHEREVER ONE LINE HOLDS IT; else on the head's two lines, the second amount under the first, or, where the first
 * does not stand beside the name, under the name. Worked out here from what the pieces take when nothing gives way
 * (10 px after the name, 12 between two amounts), against the room: what the page draws must be that. Everything is
 * in its room and in the head's 44 px; NO FIGURE IS CUT, and no token's name; THE NAME IS CUT ONLY WHERE TWO LINES
 * CANNOT HOLD EVERYTHING. The states, each reached by presses (the form's own Transfer) from an address of the
 * sample: one small amount, two small, the two longest the sample can hold, one longest, an account that holds
 * nothing, one that is not known (nobody signed in), and the same with a token named by eight letters; and a long
 * amount with a small one, down to 300 wide, where the two stand side by side under the name.
 * A LOAN OPENED AND PAID BACK BY PRESSES: the head becomes the line of the margin level and the liq. price, closed,
 * with its chevron drawn and its press at the chevron its own, in the same box (the same height, at the same place,
 * and what stands under the head where it stood); opened by that press and left open, then the loan paid back: the
 * balance alone again, 44 px, no chevron, nothing to press; and a loan opened again finds the head closed.
 * IN ANY OTHER WINDOW the head with nothing owed is its four names in their order, a dash where there is nothing to
 * say, both tokens of the market a line each (a 0 for the one not held), and nothing to press.
 */
async function headAlone(context, narrow, [width, height], tag) {
    const NAME_GAP = 10, GAP = 12, EDGE = 0.5; // prettier-ignore
    let w, page;
    const start = async (query) => {
        w = await open(context, `tick=off&tab=order&${query}`, narrow);
        page = w.page;
        await w.until("the margin form with its head", async () => (await w.attr("#form", "data-mode")) === "margin" && (await w.count("#mhead #mcoll")) === 1);
    };
    /** The head as it is drawn: its box and what stands under it (both from the form's own corner), what it holds, and the balance piece by piece. */
    const read = () => page.evaluate((nameGap) => {
        const r1 = (v) => Math.round(v * 10) / 10;
        const form = document.querySelector("#form").getBoundingClientRect(), h = document.querySelector("#form #mhead"), b = h.getBoundingClientRect(), bal = h.querySelector("#mcoll"), press = h.querySelector("#mfold"); // prettier-ignore
        const shown = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0; }; // prettier-ignore
        const range = (node) => { const r = document.createRange(); r.selectNodeContents(node); return r.getBoundingClientRect(); }; // prettier-ignore
        const box = (r) => ({ left: r1(r.left), right: r1(r.right), top: r1(r.top), bottom: r1(r.bottom), mid: r1((r.top + r.bottom) / 2) });
        const pieces = [];
        for (const line of shown(bal) ? bal.children : []) {
            const name = line.firstElementChild, amount = line.lastElementChild, token = amount.querySelector(".tok"), nm = token?.querySelector(".nm"); // prettier-ignore
            if (name !== amount && name.textContent && shown(name)) {
                const words = range(name), nb = name.getBoundingClientRect(); // prettier-ignore
                pieces.push({ kind: "name", says: name.textContent, ...box(nb), natural: r1(words.width + nameGap), cut: words.width > nb.width - parseFloat(getComputedStyle(name).paddingRight) + 0.5 });
            }
            // (an amount's box: its own where it is a box of the line, else what its figure and its token take)
            const figure = [...amount.childNodes].find((n) => n.nodeType === 3 && n.textContent.trim()), fb = figure ? range(figure) : null, ab = shown(amount) ? amount.getBoundingClientRect() : range(amount); // prettier-ignore
            // (a figure is cut where something that clips its own content ends before the figure does)
            const clips = [amount, line, bal, h].filter((e) => getComputedStyle(e).overflowX !== "visible").map((e) => e.getBoundingClientRect());
            pieces.push({
                kind: "amount", says: amount.textContent.replace(/\s+/g, " ").trim(), ...box(ab), natural: r1(ab.width + (nm ? nm.scrollWidth - nm.clientWidth : 0)),
                figureCut: !!fb && (fb.left < ab.left - 0.5 || clips.some((c) => fb.left < c.left - 0.5 || fb.right > c.right + 0.5)), tokenCut: !!nm && nm.scrollWidth > nm.clientWidth,
            });
        }
        // (the chevron's place: 16 px before the head's right edge, at the middle of its first 44 px)
        const x = b.right - 16, y = b.top + 22, on = document.elementFromPoint(x, y), rb = bal.getBoundingClientRect(); // prettier-ignore
        return {
            wide: innerWidth, only: h.getAttribute("data-only"), fold: h.getAttribute("data-fold"), high: r1(b.height),
            box: [b.left - form.left, b.top - form.top, b.right - form.left, b.bottom - form.top].map(r1),
            under: ["#form .types", "#form #amount"].map((selector) => r1(document.querySelector(selector).getBoundingClientRect().top - form.top)),
            edges: { left: r1(b.left), right: r1(b.right), top: r1(b.top), bottom: r1(b.bottom) },
            room: { left: r1(rb.left), right: r1(rb.right) }, pieces,
            // (what of the head, itself or a piece of it, can be pressed, takes the focus, or says of itself that it opens something)
            can: [h, ...h.querySelectorAll("*")].filter((e) => shown(e) && (e.tabIndex >= 0 || e.matches("button, a, [role=button], [aria-expanded], [aria-controls]"))).map((e) => e.id || e.tagName.toLowerCase()),
            press: press && { open: press.getAttribute("aria-expanded"), own: !!on && press.contains(on) }, chevron: { x, y, head: on === h },
            says: [...h.children].filter((e) => e !== press && shown(e)).map((e) => e.textContent.replace(/\s+/g, "")),
            // (where what the head writes ends at the right: its lines' own content, the press apart)
            text: r1(Math.max(...[...h.children].filter((e) => e !== press && shown(e)).map((e) => range(e).right))),
            focus: h.contains(document.activeElement), sheet: !!document.querySelector("dialog[open]"), page: document.documentElement.scrollHeight, address: location.search,
        };
    }, NAME_GAP);
    /** Two pictures of the page drawn: what a press changed is on the page by then. */
    const drawn = () => page.evaluate(() => new Promise((next) => requestAnimationFrame(() => requestAnimationFrame(next))));
    /**
     * WHETHER A CHEVRON IS DRAWN IN THE HEAD'S LAST 44 PX, read from pictures of three rows of points about the head's
     * middle (from 2 px inside that room to 3 px before the head's edge, clear of its border): true where a point
     * of a row is not painted as the row's first, the head's ground. Null: pictures the walk cannot read.
     * WITH A LOAN the head's line may end nearer its edge than 44 px (the two pairs on one line end where the chevron
     * begins), and a figure's last letters are ink too: the rows are then read from `from`, 2 px after the end of what
     * the head writes, so that what is found there is the chevron and nothing the head writes.
     */
    const chevron = async (at, from = at.edges.right - 42) => {
        let ink = false;
        for (const dy of [-3, 0, 3]) {
            const light = await lightAlong(page, from, Math.round((at.edges.top + at.edges.bottom) / 2) + dy, Math.max(1, at.edges.right - 3 - from));
            if (!light) return null;
            ink ||= light.some((v) => Math.abs(v - light[0]) > 12);
        }
        return ink;
    };
    const same = (a, b) => a.every((v, i) => Math.abs(v - b[i]) <= EDGE);
    /** What a press could change: the head's box and what it holds, what stands under it, a sheet opened, the page's height, the address. */
    const state = (at) => JSON.stringify([at.box, at.under, at.only, at.fold, at.says, at.can, at.sheet, at.page, at.address]);

    /**
     * THE HEAD IS THE BALANCE ALONE, AS THE RULE HAS IT: `says`, the amounts it must write, in their order. Answers
     * what was read.
     */
    const stands = async (where, says) => {
        const at = await read(), told = `${where}, ${at.wide} wide`, all = JSON.stringify(at.pieces); // prettier-ignore
        ok(at.only === "balance" && at.fold === null && at.press === null && Math.abs(at.high - 44) <= EDGE, `${told}: the head is not the balance alone, 44 px high: ${JSON.stringify({ only: at.only, fold: at.fold, press: at.press, high: at.high })}`);
        const names = at.pieces.filter((p) => p.kind === "name"), amounts = at.pieces.filter((p) => p.kind === "amount"), [name] = names, [first, second] = amounts; // prettier-ignore
        ok(names.length === 1 && name.says === "Margin balance" && at.pieces[0] === name && amounts.map((a) => a.says).join(" | ") === says.join(" | "), `${told}: the head does not say "Margin balance" once and then ${says.join(", ")}: ${all}`);
        const room = at.room.right - at.room.left;
        ok(Math.abs(at.room.right - (at.edges.right - 44)) <= EDGE && at.pieces.every((p) => p.left >= at.room.left - EDGE && p.right <= at.room.right + EDGE), `${told}: something of the balance stands outside its room (${at.room.left} to ${at.room.right}; the head's last 44 px, the chevron's room, begin at ${at.edges.right - 44}): ${all}`);
        ok(at.pieces.every((p) => p.top >= at.edges.top - EDGE && p.bottom <= at.edges.bottom + EDGE), `${told}: something of the balance stands outside the head's 44 px (${at.edges.top} to ${at.edges.bottom}): ${all}`);
        ok(amounts.every((a) => !a.figureCut), `${told}: a figure is cut: ${all}`);
        ok(amounts.every((a) => !a.tokenCut), `${told}: a token's name is cut: ${all}`);
        // (how it stands: every piece on the name's line; or the second amount a line under; or every amount a line under the name)
        const onLine = (p) => Math.abs(p.mid - name.mid) <= 1, under = (p) => Math.abs(p.mid - name.mid - 19) <= 1; // prettier-ignore
        const as = amounts.every(onLine) ? "one" : second && onLine(first) && under(second) ? "under" : amounts.every(under) ? "over" : "none of the three";
        // (the name gives way only where two lines cannot hold everything: two amounts too wide for one line, the first too wide to stand beside the name)
        ok(!name.cut || (!!second && name.natural + first.natural > room - EDGE && first.natural + GAP + second.natural > room - EDGE), `${told}: the balance's name is cut where two lines hold everything: ${all}`);
        // (how the rule has it, in this room: and, within half a pixel of a limit, either side of it)
        const rule = (has) => {
            const n = name.natural, a = first.natural, b = second?.natural; // prettier-ignore
            if (b === undefined) return n + a <= has ? "one" : "over";
            return n + a + GAP + b <= has ? "one" : n + a <= has ? "under" : a + GAP + b <= has ? "over" : "under";
        };
        const may = [...new Set([rule(room - EDGE), rule(room + EDGE)])];
        ok(may.includes(as), `${told}: the balance stands as "${as}", and by what its pieces take when nothing gives way (the name ${name.natural}, the amounts ${amounts.map((a) => a.natural).join(" and ")}, ${GAP} between two) in a room of ${tenth(room)} it is to stand as "${may.join('" or "')}": ${all}`);
        const middle = (at.edges.top + at.edges.bottom) / 2, lowest = Math.max(...at.pieces.map((p) => p.mid)); // prettier-ignore
        ok(Math.abs((name.mid + lowest) / 2 - middle) <= 1, `${told}: the balance's line${as === "one" ? " is" : "s are"} not at the middle of the head (${tenth(middle)}): ${all}`);
        // (the name from the room's left end; each line's last amount to its right end; two amounts on one line the gap apart at least)
        const ends = [...new Set(amounts.map((a) => a.mid))].map((mid) => Math.max(...amounts.filter((a) => a.mid === mid).map((a) => a.right)));
        ok(Math.abs(name.left - at.room.left) <= EDGE && ends.every((end) => Math.abs(end - at.room.right) <= EDGE) && (!second || first.mid !== second.mid || second.left - first.right >= GAP - EDGE), `${told}: the name does not begin at the room's left end, or a line's last amount does not end at its right end, or two amounts on one line are closer than ${GAP} px: ${all}`);
        return at;
    };
    /** NOTHING OF THE HEAD CAN BE PRESSED, NO CHEVRON IS DRAWN, AND A PRESS ON IT CHANGES NOTHING. */
    const noPress = async (where) => {
        const at = await read(), told = `${where}, ${at.wide} wide`; // prettier-ignore
        ok(at.can.length === 0 && at.press === null, `${told}: with nothing owed something of the head can be pressed, takes the focus, or says that it opens something: ${at.can.join(", ")}`);
        ok(at.chevron.head, `${told}: at the chevron's place stands something other than the head's own ground: ${JSON.stringify([at.edges, at.chevron])}`);
        const ink = await chevron(at);
        ok(ink === false, `${told}: with nothing owed ${ink === null ? "the walk cannot read the picture of the chevron's room" : "something is drawn in the head's last 44 px, the chevron's room"}`);
        const name = at.pieces.find((p) => p.kind === "name");
        // (one press, then what it left; then the other: two presses could undo each other)
        for (const [place, x, y] of [["at the chevron's place", at.chevron.x, at.chevron.y], ["on the balance's name", name.left + 8, name.mid]]) {
            await page.mouse.click(x, y);
            await drawn();
            const after = await read();
            ok(state(after) === state(at) && !after.focus, `${told}: a press ${place} changed something, or left the focus in the head: before ${state(at)}, after ${state(after)}, focus in the head: ${after.focus}`);
        }
    };
    /** At each width, the window made narrower in place (and put back at the end): the balance as the rule has it in that room, nothing to press. */
    const atWidths = async (where, says, widths = [390, 360, 320]) => {
        for (const wide of [width, ...widths].filter((v, i, all) => v <= width && all.indexOf(v) === i)) {
            await page.setViewportSize({ width: wide, height });
            await w.until(`the window ${wide} wide`, async () => (await page.evaluate(() => innerWidth)) === wide);
            await drawn();
            await stands(where, says);
            await noPress(where);
            if (wide <= 320) await shot(w, `${tag} head alone ${where} ${wide}`);
        }
        await page.setViewportSize({ width, height });
        await w.until(`the window ${width} wide again`, async () => (await page.evaluate(() => innerWidth)) === width);
        await drawn();
    };
    /** By the form's own Transfer: so much of a token into the margin account, from the wallet or from Spot. */
    const moveIn = async (base, amount, from = "Wallet") => {
        await w.press("#form #mmove");
        await w.until("the Transfer dialog", async () => (await w.count("dialog[open] #mv-amt")) === 1);
        const place = `dialog[open] #mv-place button:has-text("${from}")`, token = `dialog[open] #mv-token button:nth-child(${base ? 2 : 1})`; // prettier-ignore
        if ((await w.count(place)) && (await w.attr(place, "aria-pressed")) !== "true") await w.press(place);
        if ((await w.attr(token, "aria-pressed")) !== "true") await w.press(token);
        await w.type("#mv-amt", amount);
        await w.until(`the Transfer dialog's button on for ${amount}`, async () => !(await page.isDisabled("dialog[open] #ok")));
        await w.press("dialog[open] #ok");
        await w.until("the Transfer dialog gone", async () => (await w.count("dialog[open]")) === 0);
    };
    /** The amounts the head's balance writes, in their order; and the wait for the ones named. */
    const written = () => page.evaluate(() => [...document.querySelectorAll("#mhead #mcoll > div > :last-child")].map((e) => e.textContent.replace(/\s+/g, " ").trim()));
    const holds = (says) => w.until(`the head says ${says.join(", ")}`, async () => (await written()).join(" | ") === says.join(" | "));
    /** The wait for an account as the sample opens with it: what it holds is written (until it is known the head says a dash). */
    const known = () => w.until("the account's balance written in the head", async () => (await w.count("#mhead #mcoll .of")) > 0);
    /** An order at the market, typed and sent by the form's own button. */
    const order = async (side, amount) => {
        await w.press(`#form .sides .${side}`);
        await w.type("#amount", amount);
        await w.until(`the form's button on for ${amount}`, async () => !(await page.isDisabled("#go")));
        await w.press("#go");
    };

    if (!(narrow && height < 730)) {
        // ANY OTHER WINDOW: its four names, both tokens
        await start("margin=none");
        await known();
        await drawn();
        const at = await read(), amounts = at.pieces.filter((p) => p.kind === "amount"); // prettier-ignore
        ok(at.only === null && at.fold === null && at.press === null && at.can.length === 0 && at.says.join(" | ") === "Borrowed— | Marginbalance0BTC1,000USD | Marginlevel— | Liq.price—" && amounts.length === 2 && amounts[1].mid - amounts[0].mid >= 17, `in a window that is not a short phone window the head with nothing owed is not its four names in their order, a dash where there is nothing to say and both tokens of the market a line each, with nothing to press: ${JSON.stringify(at)}`);
        await done(w, `${tag} head, nothing owed`);
        return;
    }

    // ---- ONE SMALL AMOUNT; and a loan opened and paid back by presses
    await start("margin=none&type=market");
    await known();
    await atWidths("one small amount", ["1,000 USD"]);
    const alone = await stands("before the loan", ["1,000 USD"]);
    await noPress("before the loan");
    await shot(w, `${tag} head alone`);
    // (a purchase of more than the account's 1,000 USD pays for: the rest is borrowed)
    await order("b", "0.02");
    await w.until("the head changed by the order", async () => (await w.attr("#mhead", "data-fold")) !== null || (await written()).join(" | ") !== "1,000 USD");
    await drawn();
    let at = await read();
    ok(at.only === null && at.fold === "closed" && (await w.count("#mhead #mowed")) === 1, `a loan opened: the head is not the line of the margin level and the liq. price, closed, with what is borrowed in it: ${JSON.stringify([at.only, at.fold, at.says])}`);
    ok(Math.abs(at.high - 44) <= EDGE && same(at.box, alone.box) && same(at.under, alone.under), `a loan opened: the head is not 44 px high in the box it had, or what stands under it has moved: ${JSON.stringify([at.high, at.box, alone.box, at.under, alone.under])}`);
    ok(at.press?.open === "false" && at.press.own && at.can.includes("mfold") && (await chevron(at, at.text + 2)) === true, `a loan opened: the head's chevron is not drawn, or a press at it is not the head's own: ${JSON.stringify([at.press, at.can, at.text, at.edges.right])}`);
    // (opened by a press at its chevron, and left open; then half of what was bought is sold, which pays the loan back and leaves some of both tokens)
    await page.mouse.click(at.chevron.x, at.chevron.y);
    await drawn();
    ok((await w.attr("#mhead", "data-fold")) === "open", "a loan opened: a press at the head's chevron does not open the head");
    await order("s", "0.01");
    await w.until("the loan gone from the head, and two amounts written", async () => (await w.count("#mhead #mowed")) === 0 && (await written()).length === 2);
    await drawn();
    const left = await written();
    ok(/^0\.0\d+ BTC$/.test(left[0]) && /^[\d,.]+ USD$/.test(left[1]), `the loan paid back: the head does not write what is left of the base token and then of the other: ${left.join(", ")}`);
    await stands("after the loan is paid back", left);
    await noPress("after the loan is paid back");
    // (a loan again: the head that was open when the last was paid back is closed)
    await order("b", "0.02");
    await w.until("a loan in the head again", async () => (await w.count("#mhead #mowed")) === 1);
    await drawn();
    at = await read();
    ok(at.fold === "closed" && at.press?.open === "false" && Math.abs(at.high - 44) <= EDGE && same(at.box, alone.box) && same(at.under, alone.under), `a loan opened after the head had been open: the head is not closed, 44 px high in the box it had: ${JSON.stringify([at.fold, at.press, at.high, at.box, alone.box, at.under, alone.under])}`);
    await done(w, `${tag} head alone, a loan and back`);

    // ---- TWO SMALL AMOUNTS, then THE TWO LONGEST THE SAMPLE CAN HOLD (all the wallet's of both, but its last unit, and all of Spot's)
    const LONGEST = async () => {
        await moveIn(true, "0.19999999");
        await moveIn(false, "81999.9999");
        await moveIn(false, "25000", "Spot");
    };
    await start("margin=none");
    await moveIn(true, "0.05");
    await holds(["0.05 BTC", "1,000 USD"]);
    await atWidths("two small amounts", ["0.05 BTC", "1,000 USD"]);
    await LONGEST();
    await holds(["0.24999999 BTC", "107,999.9999 USD"]);
    await atWidths("the two longest amounts", ["0.24999999 BTC", "107,999.9999 USD"]);
    await done(w, `${tag} head alone, two amounts`);
    // ---- ONE LONGEST AMOUNT
    await start("margin=none");
    await moveIn(false, "81999.9999");
    await moveIn(false, "25000", "Spot");
    await holds(["107,999.9999 USD"]);
    await atWidths("one longest amount", ["107,999.9999 USD"]);
    await done(w, `${tag} head alone, one long amount`);
    // ---- AN ACCOUNT THAT HOLDS NOTHING; ONE THAT IS NOT KNOWN
    await start("margin=empty");
    await known();
    await atWidths("an account that holds nothing", ["0 BTC", "0 USD"]);
    await done(w, `${tag} head alone, empty`);
    await start("margin=none&show=signedout");
    await atWidths("an account that is not known", ["—"]);
    await done(w, `${tag} head alone, not known`);
    // ---- A LONG AMOUNT AND A SMALL ONE (the account of 20 USD): at 300 wide the first does not stand beside the name, and the two fit one line under it
    await start("margin=small");
    await moveIn(true, "0.24999999");
    await holds(["0.24999999 BTC", "20 USD"]);
    await atWidths("a long amount and a small one", ["0.24999999 BTC", "20 USD"], [320, 300]);
    await done(w, `${tag} head alone, long and small`);
    // ---- A TOKEN NAMED BY EIGHT LETTERS (and the other by the person's own label): two small amounts, the two longest, and that token alone
    await start("margin=none&tokens=long");
    const names = ["BTCONPSI", "My dollar savings"];
    await moveIn(true, "0.05");
    await holds([`0.05 ${names[0]}`, `1,000 ${names[1]}`]);
    await atWidths("eight letters, two small amounts", [`0.05 ${names[0]}`, `1,000 ${names[1]}`]);
    await LONGEST();
    await holds([`0.24999999 ${names[0]}`, `107,999.9999 ${names[1]}`]);
    await atWidths("eight letters, the two longest amounts", [`0.24999999 ${names[0]}`, `107,999.9999 ${names[1]}`]);
    await done(w, `${tag} head alone, eight letters`);
    await start("margin=empty&tokens=long");
    await moveIn(true, "0.24999999");
    await holds([`0.24999999 ${names[0]}`]);
    await atWidths("eight letters, that token alone", [`0.24999999 ${names[0]}`]);
    await done(w, `${tag} head alone, eight letters alone`);
}
/** A measure as it is said in a line of the walk: to a tenth of a pixel. */
function tenth(v) {
    return Math.round(v * 10) / 10;
}

// ------------------------------------------------------ the new market sheet's foot
/**
 * THE NEW MARKET SHEET'S FOOT STAYS IN VIEW: as the sheet opens and in every state it is filled into, its primary
 * action and Cancel are whole inside the window, the sheet itself and the page not scrolled, and a press at the
 * middle and just inside the four corners of each is its own. The line that says why stands whole over them, and so
 * do its words, however many they are.
 * THE WALK SCROLLS NOTHING OF THE SHEET TO SEE THEM: a field is pressed where it stands as the sheet opens, a list of
 * tokens is brought into view by the page itself as it opens (whole, and clear of the foot), and only an entry far
 * down a list is scrolled to, inside its list.
 * WHILE ROWS ARE UNDER THE FOOT A SIGN STANDS OVER THE LINE, read from a picture of a row of its points: most of that
 * row is darker than the panel, in both schemes, and so is every point of its first 8 (it begins at the sheet's
 * edge). Where the sheet's last row is in view every point of that row is the panel's own: no sign stands. (The last
 * 16 points of the row are not read: a scroll bar may be drawn there.) IN A WIDE WINDOW every state shows all its
 * rows.
 * AS IT OPENS THE FOCUS STANDS ON THE SHEET'S FIRST CONTROL, whether its rows scroll or not (a browser gives rows
 * that scroll the opening focus, and the page passes it on).
 * THE STATES: a pair a market prices already, its proposal typed over, the reason the button is off, the fee, the
 * wallet's question closed at Create and Details opened under it (the tallest the sheet gets; on a phone its rows
 * are then scrolled to their end as a person does); the wallet not shown and "Other…" declined; a pair a pool
 * prices, and more than there is; the sheet of a network with no market, the wallet's question closed.
 */
async function sheetFoot(context, narrow, scheme, tag) {
    let w, page;
    const read = () => page.evaluate(() => {
        const d = document.querySelector("dialog[open]#dlg"), rows = d.querySelector(".body"), line = d.querySelector("#dmsg"), list = d.querySelector(".tokens"), primary = d.querySelector("#ok"); // prettier-ignore
        const box = (e) => e.getBoundingClientRect();
        const whole = (e) => { const b = box(e); return b.width > 0 && b.height > 0 && b.left >= -0.5 && b.top >= -0.5 && b.right <= innerWidth + 0.5 && b.bottom <= innerHeight + 0.5; }; // prettier-ignore
        const own = (e, points) => points.every(([x, y]) => { const on = document.elementFromPoint(x, y); return !!on && e.contains(on); }); // prettier-ignore
        const button = (e) => { const b = box(e); return { says: e.textContent, seen: whole(e) && own(e, [[b.left + b.width / 2, b.top + b.height / 2], [b.left + 3, b.top + 3], [b.right - 3, b.top + 3], [b.left + 3, b.bottom - 3], [b.right - 3, b.bottom - 3]]), from: Math.round(b.top * 10) / 10, to: Math.round(b.bottom * 10) / 10 }; }; // prettier-ignore
        const s = box(d), l = box(line), r = box(rows), f = box(d.querySelector(".foot")); // prettier-ignore
        return {
            // (a row of points of the sign's two, which end a point over the line; and one of the panel's own under the buttons: each from inside the sheet's left edge to 16 px before its right)
            row: { x: s.left + 1, wide: s.width - 18, over: Math.round(l.top) - 2, panel: Math.round(f.bottom) - 6 },
            window: innerHeight, scrolled: scrollY + d.scrollTop, ok: button(primary), cancel: button(d.querySelector(".foot .ghost")), // prettier-ignore
            // (its words end inside its own box: each part of it but "Details", whose press reaches over the line's edges by design)
            line: { says: line.textContent.slice(0, 40), seen: whole(line) && l.bottom <= box(primary).top + 0.5 && own(line, [[l.left + 2, l.bottom - 2]]), words: [...line.childNodes].filter((part) => !(part.nodeType === 1 && part.matches(".det"))).every((part) => { const all = document.createRange(); all.selectNodeContents(part); const b = all.getBoundingClientRect(); return b.height === 0 || b.bottom <= l.bottom + 0.5; }) },
            under: Math.round(rows.scrollHeight - rows.clientHeight - rows.scrollTop),
            list: list ? box(list).top >= r.top - 0.5 && box(list).bottom <= l.top - 1.5 : null,
        };
    });
    const stands = async (state, list = false) => {
        const at = await read(), where = `the new market sheet, ${scheme}, ${state}`; // prettier-ignore
        ok(at.ok.seen && at.cancel.seen && at.scrolled === 0, `${where}: with nothing scrolled its primary action, or Cancel, is not whole inside the window with a press of its own: ${JSON.stringify(at)}`);
        ok(at.line.seen, `${where}: the line that says why is not whole in the window, its own, over the buttons: ${JSON.stringify(at)}`);
        ok(at.line.words, `${where}: the words of the line that says why reach under its own box, toward the buttons: ${JSON.stringify(at)}`);
        const over = await lightAlong(page, at.row.x, at.row.over, at.row.wide), panel = (await lightAlong(page, at.row.x, at.row.panel, at.row.wide))?.[4] ?? null; // prettier-ignore
        const most = over ? [...over].sort((p, q) => p - q)[over.length >> 1] : null, drawn = { panel, most, first: over?.slice(0, 8), other: over?.filter((v) => Math.abs(v - panel) > 2).length }; // prettier-ignore
        if (at.under > 1) {
            ok(most !== null && panel !== null && most <= panel - 5, `${where}: rows are under the foot, and no sign darker than the panel stands over the line: ${JSON.stringify({ ...drawn, under: at.under })}`);
            ok(over.slice(0, 8).every((v) => v <= panel - 5), `${where}: the sign over the line does not begin at the sheet's edge: ${JSON.stringify(drawn)}`);
        } else ok(most !== null && panel !== null && drawn.other === 0, `${where}: the sheet's last row is in view, and something of a sign is drawn over the line: ${JSON.stringify(drawn)}`);
        if (!narrow) ok(at.under <= 1, `${where}: in a wide window the sheet's rows scroll: ${JSON.stringify(at)}`);
        if (list) ok(at.list === true, `${where}: the list of tokens that opened is not whole in view over the foot: ${JSON.stringify(at)}`);
        return at;
    };
    /** Where the focus stands: the control of the sheet it is on. */
    const focus = () => page.evaluate(() => { const at = document.activeElement; return at && at.closest("dialog[open]") && at.matches("button,input,select") ? `${at.tagName.toLowerCase()}#${at.id}` : "no control of the sheet"; }); // prettier-ignore
    const says = (what, test) => w.until(what, async () => test(await page.evaluate(() => ({ ok: document.querySelector("#ok")?.textContent ?? "", off: document.querySelector("#ok")?.disabled ?? true, line: document.querySelector("#dmsg")?.textContent ?? "", list: !!document.querySelector("dialog .tokens"), raw: !!document.querySelector("#dmsg .raw"), other: document.querySelector("#m-q")?.value ?? "", off2: !!document.querySelector("#m-off"), now: !!document.querySelector("#m-now") })))); // prettier-ignore

    // ---- a pair a market prices already, to the wallet's question closed at Create with Details open: the tallest
    w = await open(context, `tick=off&scheme=${scheme}&sheet=new&tokens=long&fail=closed`, narrow);
    page = w.page;
    await page.waitForSelector("dialog[open] #m-base");
    ok((await focus()) === "button#m-base", `the new market sheet, ${scheme}: as it opens the focus stands on ${await focus()}, not on its first control, the Token's row`);
    await stands("as it opens");
    await w.press("#m-quote");
    await says("the lower row's list", (s) => s.list);
    await stands("the lower row's list open", true);
    await w.press('#m-quote-list [data-v="3"]');
    await says("a pair a market prices", (s) => !s.list && s.now);
    await stands("a pair a market prices");
    await w.type("#m-b", "5000");
    await says("the other amount proposed", (s) => s.other !== "");
    await stands("an amount typed, the other proposed");
    await w.type("#m-q", "0.09");
    await says("how far the price made is from the market's, and that this market exists", (s) => s.off2 && s.off && s.line !== "");
    await stands("the proposal typed over, the reason the button is off");
    await w.type("#m-fee", "0.3");
    await says("at another fee the market can be made", (s) => !s.off && s.line === "");
    await stands("the fee typed");
    await w.press("#ok");
    await says("the wallet's question closed", (s) => s.line.startsWith("Not approved") && !s.off);
    await stands("the wallet's question closed");
    await w.press("#dmsg .det");
    await says("Details open", (s) => s.raw);
    await stands("Details open under the wallet's closed question");
    if (narrow) {
        // (as a person does: the wheel over the rows, to their end)
        const rows = await page.locator("dialog[open] .body").boundingBox();
        await page.mouse.move(rows.x + rows.width / 2, rows.y + rows.height / 2);
        await page.mouse.wheel(0, 4000);
        await w.until("the sheet's rows at their end", async () => (await read()).under <= 1);
        await stands("its rows scrolled to their end");
    }
    await shot(w, `${tag} new market sheet tallest`);
    await done(w, `${tag} sheet foot, a pair a market prices`);

    // ---- the wallet not shown: the upper row's list ends with "Other…", which asks it; declined
    w = await open(context, `tick=off&scheme=${scheme}&sheet=new&show=nowallet&fail=declined`, narrow);
    page = w.page;
    await page.waitForSelector("dialog[open] #m-base");
    await stands("the wallet not shown, as it opens");
    await w.press("#m-base");
    await says("the upper row's list", (s) => s.list);
    await stands("the upper row's list open", true);
    await w.press('#m-base-list [data-v="other"]');
    await says("the wallet's question declined", (s) => s.line === "Declined");
    await stands("Other… declined", true);
    await done(w, `${tag} sheet foot, other`);

    // ---- a pair a pool prices; and more than there is
    w = await open(context, `tick=off&scheme=${scheme}&sheet=new&shares=1`, narrow);
    page = w.page;
    await page.waitForSelector("dialog[open] #m-b");
    ok((await focus()) === "input#m-base-name", `the new market sheet of a pool's shares, ${scheme}: as it opens the focus stands on ${await focus()}, not on its first control, the shares' short name`);
    await stands("a pair a pool prices, as it opens");
    await w.type("#m-b", "0.4");
    await says("the other amount filled", (s) => s.other === "0.8" && !s.off);
    await stands("a pair a pool prices, filled");
    await w.type("#m-b", "40");
    await says("more than there is", (s) => s.off && s.line.startsWith("Not enough"));
    await stands("more than there is");
    await done(w, `${tag} sheet foot, a pair a pool prices`);

    // ---- a network with no market, the wallet not shown and its question closed: the one thing to press is Show wallet
    page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(BASE + `?tick=off&scheme=${scheme}&markets=none&show=nowallet&fail=closed`);
    await page.waitForSelector("#firstmarket");
    w = walker(page, narrow);
    w.errors = errors;
    await w.press("#firstmarket");
    await says("the wallet's question closed as the sheet opened", (s) => s.ok === "Show wallet" && s.line.startsWith("Not approved"));
    await stands("no tokens to list, the wallet's question closed");
    await w.press("#dmsg .det");
    await says("Details open", (s) => s.raw);
    await stands("no tokens to list, Details open");
    await done(w, `${tag} sheet foot, show wallet`);
}

// --------------------------------------------------------------------- run
const server = spawn(process.execPath, [SERVE, FILE, String(PORT)], { stdio: ["ignore", "pipe", "inherit"] });
const results = [];
let failed = 0;
// EVERY WAY OUT CLOSES WHAT THE WALK OPENED: the browser, with its contexts and pages, and the server; an error thrown
// outside a walk and a stop from outside too (each walk closes its own context, pass or fail).
let browser = null;
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => void Promise.resolve(browser?.close()).catch(() => {}).finally(() => (server.kill(), process.exit(130)))); // prettier-ignore
try {
    await new Promise((up, no) => {
        server.stdout.on("data", (d) => String(d).includes("up ") && up());
        server.on("exit", (code) => no(new Error(`the server stopped (${code}): is port ${PORT} free?`)));
        setTimeout(() => no(new Error("the server did not start")), 5000);
    });
    for (const engine of ENGINES) {
        browser = await pw[engine].launch({ headless: true });
        const sizes = [...SIZES.map((s) => [...s, false]), ...(process.env.EX_POOL === "off" ? [] : POOL_SIZES.map((s) => [...s, true]))];
        for (const [width, height, pool] of sizes) {
            const narrow = width <= 700;
            const run = async (name, device, walk, touch = false) => {
                if (WALKS && !WALKS.some((word) => name.includes(word))) return;
                const context = await browser.newContext({ viewport: { width, height }, ignoreHTTPSErrors: true, colorScheme: device, hasTouch: touch, timezoneId: ZONE, locale: "en-US" });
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
            if (pool) {
                await run("the pool tab", "light", (c) => poolTab(c, `${width}x${height}`));
                continue;
            }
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
            await run("a young market's chart", "light", (c) => young(c, narrow, tag));
            await run("a press that failed", "dark", (c) => failures(c, narrow, tag));
            await run("two markets of one pair", "light", (c) => twins(c, narrow, tag));
            for (const scheme of SCHEMES) await run(`tokens, ${scheme}`, scheme === "dark" ? "light" : "dark", (c) => tokens(c, narrow, scheme, `${tag}-${scheme}`));
            await run("stage 2 switch on", "light", (c) => stage2(c, narrow, tag));
            for (const scheme of SCHEMES) {
                const device = scheme === "dark" ? "light" : "dark";
                await run(`a stop asks: the one question in its form, ${scheme}`, device, (c) => askedInTheStopForm(c, narrow, scheme, `${tag}-${scheme}`));
                await run(`a stop asks: the one question over the open orders, ${scheme}`, device, (c) => askedOverTheOrders(c, narrow, scheme, `${tag}-${scheme}`));
                await run(`an order's time asks: the one question beside it, ${scheme}`, device, (c) => askedBesideATime(c, narrow, scheme, `${tag}-${scheme}`));
                await run(`a stop that waits on another device, ${scheme}`, device, (c) => onAnotherDevice(c, narrow, scheme, `${tag}-${scheme}`));
                await run(`open orders with no room for a market's names, ${scheme}`, device, (c) => noRoomForTheNames(c, narrow, scheme, `${tag}-${scheme}`));
            }
            await run("the address says the view", "light", (c) => address(c, narrow, tag));
            await run("the price's label and the margin form's head, by the window", "light", (c) => byWindow(c, narrow, height, tag));
            await run("the margin form's head with nothing owed", "light", (c) => headAlone(c, narrow, [width, height], tag));
            for (const scheme of SCHEMES) await run(`the new market sheet's foot, ${scheme}`, scheme === "dark" ? "light" : "dark", (c) => sheetFoot(c, narrow, scheme, `${tag}-${scheme}`));
            if (!narrow) await run("a wide device that is touched", "light", (c) => touched(c, tag), true);
        }
        await browser.close();
        browser = null;
    }
} finally {
    await browser?.close().catch(() => {});
    server.kill();
}
console.log(results.join("\n"));
console.log(`${results.length} walks, ${failed} failed, ${checks} checks`);
process.exit(failed ? 1 : 0);
