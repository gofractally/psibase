// Walks Home's WARNING OF A BROWSER TAB on the dummy hooks (mock-dist/index.html, built by `yarn mock`), headless, as a
// person would: the one offer "Improve your experience" (the bar's item on a wide window, the first row of the
// network's panel on a narrow one), the sheet it opens, and in that sheet the line that says the history kept on this
// device may be lost in a tab, with the two ways out under it.
//
//   node e2e/improve-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]
//
// ONE ENGINE A RUN. The page is loaded from file:// (no server, no port); anything else it asks for, of anywhere, is a
// fault. Every sentence expected of Home is written HERE, not read from the page or from the sources. The states are
// the page's own addresses (src/launcher-mock.tsx): #improve, #improve-sheet, #improve-asked, #improve-installed,
// #improve-node, #improve-sheet-installed.
//
// A check that fails is counted and the walk GOES ON ("== part n" is said where a part begins: the planted-fault
// run, improve-faults.mjs, reads every red). WALK_STOP=1: each part ends at its first check that fails instead.
// PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is installed or downloaded).
//
// THE WALK PRESSES ONLY WHAT IS IN SIGHT, AND EACH PRESS IS HEARD BY THE PAGE WHERE IT WAS AIMED (heard-press.mjs
// `pressOn`: a press that was not is a FAIL). NOTHING HERE WAITS ON A CLOCK OF ITS OWN: the
// moment in which a question's answers take no press is waited for by what the page draws, and times are the page's
// own, read at the walk's presses.
//
// WHAT IS NOT CHECKED WORD FOR WORD: the installed app's card (its title and its first reason are the browser's and
// the device's own, so they differ by engine: held by the unit tests of pwa-core.ts), and the two boxes that are the
// mock's stand-ins (how to install; the desktop app's download).
// WHAT THIS CANNOT SHOW: Home's own page (pwa.ts decides there when the offer is shown, from the browser's word of
// how it is used; here that is the address's state); the installed app or the desktop app themselves; a real finger;
// real Safari (Playwright's WebKit is not Safari).
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { hearPresses, pressOn } from "./heard-press.mjs";
import { seen, until } from "./launcher-steps.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, file = path.join(here, "..", "mock-dist", "index.html"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/improve-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]");
    process.exit(2);
}
if (!existsSync(file)) {
    console.error(`no ${file}: run  yarn mock  first`);
    process.exit(2);
}
const shots = shotsArg === "none" ? null : path.resolve(shotsArg);
if (shots) mkdirSync(shots, { recursive: true });
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const address = pathToFileURL(path.resolve(file)).href;
const STOP = process.env.WALK_STOP === "1";

// ---- what Home says, written here on its own (src/ways-core.ts, src/pwa-core.ts; the sample: src/launcher-mock.tsx) ----
const IMPROVE = "Improve your experience";
const NETWORK = "Psibase";
const HERE = "You are here: Web, a browser tab. It works, but you take the word of the provider (psibase.example) for everything.";
const WARNING = "Your history on this device may be lost in a browser tab. Install the app or use the desktop app to keep it.";
const NEXT = "Next step";
const DESKTOP = "Desktop app";
const MODES = ["Light", "Full State", "Full Validator"];
/** What the installed app's card says first, where no warning stands over it: its line in bold, and what that comes to. */
const KEEPS = "Keeps what is yours.";
const KEPT = /keeps your settings and data on this device\.$/;
/** Anything that says what is kept on this device may go: the warning says it, and nothing else of the sheet's top does. */
const MAY_GO = /may be (lost|cleared)/g;
/** The room the bar's item keeps clear on each side (src/pwa-core.ts). */
const BAR_GAP = 12;
/** Home's palette (dock.css): the page's ground and the colour of a warning, in each scheme. */
const LOOK = { light: { ground: "rgb(244, 245, 248)", warn: "rgb(133, 86, 0)" }, dark: { ground: "rgb(11, 13, 18)", warn: "rgb(233, 180, 76)" } };
/** Home's question before an app keeps less history (the state #improve-asked asks it): its sheet and its sentences. */
const KEEP = '#signed-ask[data-asks="keep"]';
const KEEP_ASKS = "Keep less history on this device?";
const HOLD_MS = 1200;
const LESS = { keepDays: 90, quota: 50 * 1024 * 1024 };

let bad = 0;
let where = "";
class Stopped extends Error {}
const check = (ok, what) => {
    if (!ok) bad++;
    console.log(`${ok ? "ok  " : "FAIL"} ${where}: ${what}`);
    if (!ok && STOP) throw new Stopped();
    return ok;
};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

// ---- what the page shows, read as a person reads it ----
/** The sheet "Improve your experience" as it is now (null: it is not open). */
const sheetNow = (page) =>
    page.evaluate(() => {
        const sheet = document.getElementById("improve");
        if (!sheet?.open) return null;
        const text = (node) => node?.textContent.replace(/\s+/g, " ").trim() ?? null;
        const box = (node) => {
            if (!node) return null;
            const at = node.getBoundingClientRect();
            return { left: at.left, right: at.right, top: at.top, bottom: at.bottom };
        };
        const one = (selector) => sheet.querySelector(selector);
        const warn = one("#improve-warn");
        return {
            head: text(one("#improve-head")),
            network: text(one("#improve-net")),
            here: text(one("#improve-here")),
            warn: text(warn),
            warnWords: text(warn?.querySelector("span")),
            warnMark: warn?.firstElementChild?.matches("svg.tri") ?? false,
            // (The installed app's card: the first of its reasons, and the line in bold over it where it has one.)
            lead: { says: text(one("#improve-installed .up-lead")), bold: text(one("#improve-installed .up-lead b")) },
            top: [...sheet.querySelector(".up").children].map((kid) => kid.id || kid.className),
            presses: [...sheet.querySelectorAll(".up-top button")].map((press) => press.textContent.trim()),
            cards: [...sheet.querySelectorAll(".up-card")].map((card) => ({ id: card.id, title: text(card.querySelector("h3")), tag: text(card.querySelector(".up-tag")), modes: [...card.querySelectorAll(".up-mode b")].map((mode) => mode.textContent), box: box(card) })),
            at: { bar: document.getElementById("top").getBoundingClientRect().bottom, sheet: box(one(".up")), here: box(one("#improve-here")), warn: box(warn), cards: box(one(".up-cards")) },
        };
    });
/** How often the page says, anywhere a person can read it, that what is kept here may go; and how often it says the warning. */
const saidTimes = (page, warning) => page.evaluate(([warning, source]) => ({ mayGo: (document.body.innerText.match(new RegExp(source, "g")) ?? []).length, warning: document.body.innerText.split(warning).length - 1 }), [warning, MAY_GO.source]);
const sheetOpen = (page) => until(page, () => document.getElementById("improve")?.open === true && document.querySelector("#improve .up").getAnimations().length === 0);
const sheetClosed = (page) => until(page, () => !document.getElementById("improve")?.open);
/** The offer in the bar (null: it is not shown): its words, its mark, where it stands and where the bar's own parts end and begin. */
const barOffer = (page) =>
    page.evaluate(() => {
        const up = document.getElementById("up");
        const shown = (node) => Boolean(node) && !node.hidden && getComputedStyle(node).display !== "none" && node.getBoundingClientRect().width > 0;
        if (!shown(up)) return null;
        const top = document.getElementById("top");
        const at = up.getBoundingClientRect();
        return {
            says: up.textContent.trim(),
            mark: Boolean(up.querySelector("svg.tri")),
            left: at.left,
            right: at.right,
            leftEnds: Math.max(...[...top.querySelectorAll(".l, .slash, #here")].filter(shown).map((part) => part.getBoundingClientRect().right)),
            rightBegins: top.querySelector(".r").getBoundingClientRect().left,
            middle: Math.abs((at.left + at.right) / 2 - innerWidth / 2),
        };
    });
/** The network's panel is open and has come down; and its rows as a person reads them, top to bottom. */
const panelOpen = (page) => until(page, () => document.getElementById("panel-net").classList.contains("open") && document.getElementById("panel-net").getAnimations().length === 0 && getComputedStyle(document.getElementById("panel-net")).opacity === "1");
const panelRows = (page) => page.evaluate(() => [...document.getElementById("panel-net").children].filter((row) => row.matches("button, a, .rows, .grid")).map((row) => (row.id === "pwa-improve" ? { id: row.id, says: row.querySelector(".name")?.textContent ?? null, mark: Boolean(row.querySelector("svg.tri")) } : { id: row.id })));
const lightOf = (colour) => {
    const [r, g, b] = (String(colour ?? "").match(/[\d.]+/g) ?? []).slice(0, 3).map(Number);
    return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
};
/** Home's question before an app keeps less history: up alone and come down; gone; its answers dim, and drawn whole (the page's own state). */
const keepUp = (page) => until(page, (keep) => document.querySelectorAll("#bg-ask, #signed-ask").length === 1 && Boolean(document.querySelector(keep)) && ["header", "#signed-ask-body"].every((part) => document.querySelector(keep).querySelector(part).getAnimations().length === 0), KEEP);
const keepDim = (page) => page.evaluate(() => ["signed-keep-yes", "signed-keep-no"].every((id) => document.getElementById(id) && Number(getComputedStyle(document.getElementById(id)).opacity) < 0.9));
const keepWhole = (page) => until(page, () => ["signed-keep-yes", "signed-keep-no"].every((id) => document.getElementById(id) && getComputedStyle(document.getElementById(id)).opacity === "1"));
const keepTold = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.keepSaid ?? "[]"));
const keepHolds = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.keepHolds ?? "null"));
/** The page's own clock, read now. */
const clock = (page) => page.evaluate(() => performance.now());

const ready = (page) => page.waitForFunction(() => document.documentElement.dataset.ready === "1", null, { timeout: 5000 });
/** A person's browser at the page, at one of its addresses. */
const open = async (browser, { width, height, scheme = "light", touch = false, fragment = "", tag }) => {
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: 2, hasTouch: touch, isMobile: false });
    // (Every press the page hears is noted by the page, where it came and on what: heard-press.mjs.)
    await hearPresses(context);
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
    // (The page is one file: anything else asked for, of anywhere, is a fault.)
    page.on("request", (request) => {
        if (request.url().split("#")[0] !== address && !request.url().startsWith("data:")) errors.push(`a request went out: ${request.url()}`);
    });
    await page.goto(`${address}${fragment}`);
    await ready(page);
    const t = {
        page,
        engine,
        check,
        errors,
        scheme,
        touch,
        fragment,
        narrow: width <= 700,
        picture: async (name) => {
            if (shots) await page.screenshot({ path: path.join(shots, `improve-${tag}-${name}.png`) });
        },
    };
    return { context, page, t };
};
const noErrors = (t) => check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);

// ---------------------------------------------------------------------------------------------------------
// WHAT THE SHEET SAYS IN A BROWSER TAB, AND HOW IT STANDS: its name and "Done", where the person is, the warning (its
// words, once), the two ways out under it, nothing cut or pushed out, in the device's scheme.
// ---------------------------------------------------------------------------------------------------------
async function warns(t) {
    const { page, check, scheme, narrow } = t;
    const now = await sheetNow(page);
    check(now?.head === IMPROVE && now.network === NETWORK && same(now.presses, ["Done"]) && now.at.sheet.top >= now.at.bar - 0.5, `the sheet is open under the bar, by its name, "${IMPROVE}", with the network's name and one press at its top, "Done" (${JSON.stringify([now?.head, now?.network, now?.presses])})`);
    check(now?.here === HERE, `it says where the person is, and that line says nothing of what may be lost (${now?.here})`);
    const inSight = Boolean(await seen(t, "#improve-warn", "the warning", false));
    check(now?.warn === WARNING && now.warnWords === WARNING && now.warnMark && inSight, `then THE WARNING, in Home's words, after the mark of a warning, whole in sight: "${WARNING}" (${now?.warn}; mark ${now?.warnMark})`);
    const times = await saidTimes(page, WARNING);
    check(times.warning === 1 && times.mayGo === 1, `it is said once: the page says once that what is kept here may be lost, and that is the warning (${JSON.stringify(times)})`);
    const lead = now?.lead ?? {};
    check(
        lead.bold === null && typeof lead.says === "string" && /\bclears?\b/.test(lead.says) && !/keeps (your|what)/i.test(lead.says),
        `and THE CARD UNDER IT DOES NOT SAY IT A SECOND TIME: its first line has no line in bold over it, and says only how this browser clears what a tab has stored, not again that installing keeps it (${JSON.stringify(lead)})`,
    );
    const [first, second] = now?.cards ?? [];
    const beside = Boolean(first && second) && (narrow ? first.box.bottom <= second.box.top + 0.5 && Math.abs(first.box.left - second.box.left) < 1 : first.box.right <= second.box.left + 0.5 && Math.abs(first.box.top - second.box.top) < 1);
    check(
        same(now?.top, ["up-top", "improve-net", "improve-here", "improve-warn", "up-cards"]) && now.at.here.bottom <= now.at.warn.top + 0.5 && now.at.warn.bottom <= now.at.cards.top + 0.5 && now.cards.length === 2 && first.id === "improve-installed" && first.tag === NEXT && /^Install /.test(first.title ?? "") && second.id === "improve-app" && second.title === DESKTOP && same(second.modes, MODES) && beside,
        `it stands between where the person is and the two ways out it names, which follow in its order: installing, marked "${NEXT}", then the "${DESKTOP}" with its modes, ${narrow ? "one under the other" : "side by side"} (${JSON.stringify([now?.top, now?.cards.map((card) => [card.title, card.tag, card.modes])])})`,
    );
    const fits = await page.evaluate(() => {
        const sheet = document.getElementById("improve");
        const cut = (node) => Boolean(node) && node.scrollWidth > node.clientWidth + 1;
        const out = [...sheet.querySelectorAll(".up, .up-top, #improve-here, #improve-warn, .up-cards, .up-card")].filter((node) => node.getBoundingClientRect().left < -0.5 || node.getBoundingClientRect().right > innerWidth + 0.5).map((node) => node.id || node.className);
        return { sideways: document.documentElement.scrollWidth > innerWidth || cut(sheet) || cut(sheet.querySelector(".up-room")), cut: ["#improve-head", "#improve-here", "#improve-warn", "#improve-warn span", ".up", ".up-cards"].filter((selector) => cut(sheet.querySelector(selector))), out };
    });
    check(!fits.sideways && fits.cut.length === 0 && fits.out.length === 0, `nothing needs scrolling sideways, and nothing is cut or pushed out of the window: the warning runs over as many lines as it needs (${JSON.stringify(fits)})`);
    const as = await page.evaluate(() => {
        const sheet = document.getElementById("improve");
        const of = (selector) => (sheet.querySelector(selector) ? getComputedStyle(sheet.querySelector(selector)) : {});
        return { ground: of(".up").backgroundColor, words: of("#improve-warn span").color, mark: of("#improve-warn svg").stroke, here: of("#improve-here").color, size: of("#improve-warn span").fontSize, hereSize: of("#improve-here").fontSize };
    });
    const out = (colour) => Math.abs(lightOf(as.ground) - lightOf(colour));
    check(
        as.ground === LOOK[scheme].ground && as.mark === LOOK[scheme].warn && out(as.words) > 0.5 && out(as.words) > out(as.here) && parseFloat(as.size) >= parseFloat(as.hereSize),
        `the sheet is in the device's scheme, ${scheme}: the warning's words stand out from it, more than the line before them and no smaller, and its mark is in the colour of a warning (${[as.ground, out(as.words).toFixed(2), out(as.here).toFixed(2), as.mark, as.size].join(", ")})`,
    );
}
/** "Done" is in sight, and closes the sheet. */
async function done(t) {
    const { page, check } = t;
    const inSight = await pressOn(t, "#improve .up-done", `"Done"`);
    const closed = inSight && (await sheetClosed(page));
    check(Boolean(closed), `"Done" is whole in sight, and a press on it closes the sheet (${JSON.stringify([inSight, closed])})`);
}

// ---------------------------------------------------------------------------------------------------------
// THE SHEET, OPENED BY ITS ADDRESS.
// ---------------------------------------------------------------------------------------------------------
const sheet = (name) => async (t) => {
    await sheetOpen(t.page);
    await warns(t);
    await t.picture(name);
    await done(t);
    noErrors(t);
};

// ---------------------------------------------------------------------------------------------------------
// A WIDE WINDOW: THE OFFER IN THE BAR. Nothing is said until it is pressed; it touches nothing the bar holds.
// ---------------------------------------------------------------------------------------------------------
async function fromBar(t) {
    const { page, check } = t;
    const offer = await barOffer(page);
    const inSight = Boolean(await seen(t, "#up", "the bar's offer"));
    check(offer?.says === IMPROVE && offer.mark && inSight, `in a browser tab the bar has the offer, in sight: the mark of a warning and "${IMPROVE}" (${JSON.stringify([offer?.says, offer?.mark])})`);
    check(Boolean(offer) && offer.left - offer.leftEnds >= BAR_GAP - 0.5 && offer.rightBegins - offer.right >= BAR_GAP - 0.5 && offer.middle < 1, `it stands at the bar's middle and touches nothing the bar holds: clear of the network and of the account on either side (${JSON.stringify(offer && [Math.round(offer.left - offer.leftEnds), Math.round(offer.rightBegins - offer.right), offer.middle])})`);
    await t.picture("offer");
    await pressOn(t, "#up", `"${IMPROVE}"`);
    const opened = await sheetOpen(page);
    const now = await sheetNow(page);
    const doneSeen = Boolean(await seen(t, "#improve .up-done", `"Done"`));
    check(opened && now?.warn === WARNING && doneSeen, `a press on it opens the sheet with the warning, and "Done" is in sight (${JSON.stringify([opened, now?.warn])})`);
    await done(t);
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// A NARROW WINDOW: THE OFFER IS THE FIRST ROW OF THE NETWORK'S PANEL.
// ---------------------------------------------------------------------------------------------------------
async function fromPanel(t) {
    const { page, check } = t;
    await pressOn(t, "#net", "the network's button");
    await panelOpen(page);
    const rows = await panelRows(page);
    const inSight = Boolean(await seen(t, "#pwa-improve", "the panel's offer"));
    check(rows[0]?.id === "pwa-improve" && rows[0].says === IMPROVE && rows[0].mark && inSight, `on a narrow window the offer is the first row of the network's panel, in sight: the mark of a warning and "${IMPROVE}" (${JSON.stringify(rows.slice(0, 2))})`);
    await t.picture("offer");
    await pressOn(t, "#pwa-improve", `"${IMPROVE}"`);
    const opened = await sheetOpen(page);
    const now = await sheetNow(page);
    const doneSeen = Boolean(await seen(t, "#improve .up-done", `"Done"`));
    check(opened && now?.warn === WARNING && doneSeen, `a press on it opens the sheet with the warning, and "Done" is in sight (${JSON.stringify([opened, now?.warn])})`);
    await done(t);
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// NOT IN A BROWSER TAB (the installed app; a node of the person's own): no offer, and nothing is warned of.
// ---------------------------------------------------------------------------------------------------------
const noOffer = (what) => async (t) => {
    const { page, check } = t;
    const inBar = await barOffer(page);
    await pressOn(t, "#net", "the network's button");
    await panelOpen(page);
    const rows = await panelRows(page);
    check(inBar === null && rows.length > 0 && rows.every((row) => row.id !== "pwa-improve"), `${what} there is no offer, in the bar or in the network's panel: nothing leads to the warning (${JSON.stringify([inBar, rows.map((row) => row.id)])})`);
    await t.picture("none");
    noErrors(t);
};

// ---------------------------------------------------------------------------------------------------------
// THE SHEET ONCE THE APP WAS INSTALLED WHILE IT WAS OPEN: it says where the person now is, and warns of nothing.
// ---------------------------------------------------------------------------------------------------------
async function installedSheet(t) {
    const { page, check } = t;
    await sheetOpen(page);
    const now = await sheetNow(page);
    check(
        /^You are here: Installed .+\.$/.test(now?.here ?? "") && now.warn === null && same(now.top, ["up-top", "improve-net", "improve-here", "up-cards"]) && now.cards[0]?.tag === null,
        `once the app is installed the sheet says where the person now is, and the warning is not there: nothing between that line and the two cards, and installing is no longer marked "${NEXT}" (${JSON.stringify([now?.here, now?.warn, now?.top, now?.cards[0]?.tag])})`,
    );
    check(now?.lead.bold === KEEPS && KEPT.test(now.lead.says ?? ""), `with no warning over it, the installed app's card says its first reason whole: "${KEEPS}", how this browser clears a tab's, and that the app keeps what is here (${JSON.stringify(now?.lead)})`);
    await t.picture("sheet");
    await done(t);
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// A QUESTION OF HOME'S WAITS WHILE THE SHEET IS OPEN: not drawn under it, asked again when it is closed, and its
// moment of taking no answer starts then.
// ---------------------------------------------------------------------------------------------------------
async function questionWaits(t) {
    const { page, check } = t;
    const first = await keepUp(page);
    await keepWhole(page);
    const offer = await barOffer(page);
    check(first && (await page.evaluate((keep) => document.querySelector(`${keep} #signed-keep-asks`)?.textContent, KEEP)) === KEEP_ASKS && offer?.says === IMPROVE, `in a browser tab an app asks to keep less history: Home's question is up, and the bar still has its offer (${JSON.stringify([first, offer?.says])})`);
    await pressOn(t, "#up", `"${IMPROVE}"`);
    const opened = await sheetOpen(page);
    const under = await page.evaluate(() => document.querySelectorAll("#bg-ask, #signed-ask").length);
    const told = await keepTold(page);
    check(opened && under === 0 && told.length === 0 && (await sheetNow(page))?.warn === WARNING, `the sheet opens over it, and the question waits: it is not drawn while the sheet is open, where it could be neither read nor answered, and nothing was answered for the person (${JSON.stringify([opened, under, told])})`);
    await t.picture("question-waits");
    // (The page's clock, read before the press that closes the sheet: the question cannot have come back before it.)
    const closedAt = await clock(page);
    await pressOn(t, "#improve .up-done", `"Done"`);
    const back = (await sheetClosed(page)) && (await keepUp(page));
    const dim = await keepDim(page);
    check(back && dim, `when the sheet is closed the question is asked again, and its two answers are drawn dim for a moment, as when it first came (${JSON.stringify([back, dim])})`);
    const whole = await keepWhole(page);
    await pressOn(t, "#signed-keep-yes", `"Keep less"`);
    const pressedAt = await clock(page);
    const gone = await until(page, (keep) => !document.querySelector(keep), KEEP);
    const said = await keepTold(page);
    const holds = await keepHolds(page);
    const { yes, shown_ms: shown } = said[0] ?? {};
    check(
        whole && gone && said.length === 1 && yes === true && shown >= HOLD_MS && shown <= pressedAt - closedAt && same(holds, LESS),
        `then they are whole, and "Keep less" is taken: the supervisor is told yes once, with the time the question was in view counted from when it came back, not from before the sheet covered it (${JSON.stringify([said, Math.round(pressedAt - closedAt), holds])})`,
    );
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// A SHORT WINDOW: the warning and "Done" are in sight without scrolling; what is under them scrolls up and down only.
// ---------------------------------------------------------------------------------------------------------
async function shortWindow(t) {
    const { page, check } = t;
    await sheetOpen(page);
    const warnSeen = Boolean(await seen(t, "#improve-warn", "the warning", false));
    const doneSeen = Boolean(await seen(t, "#improve .up-done", `"Done"`));
    const room = await page.evaluate(() => {
        const room = document.querySelector("#improve .up-room");
        return { sideways: room.scrollWidth > room.clientWidth + 1 || document.documentElement.scrollWidth > innerWidth };
    });
    check(warnSeen && doneSeen && !room.sideways, `in a window 420 points tall the warning and "Done" are whole in sight before anything is scrolled, and nothing needs scrolling sideways (${JSON.stringify([warnSeen, doneSeen, room])})`);
    await t.picture("sheet");
    await done(t);
    noErrors(t);
}

const part = (name, size, does) => async (browser) => {
    where = `${engine} ${name}`;
    const { context, t } = await open(browser, size);
    try {
        await does(t);
    } finally {
        await context.close();
    }
};
const WIDE = { width: 1280, height: 900 };
const PHONE = { width: 390, height: 844, touch: true };
const parts = [
    part("1280, the sheet", { ...WIDE, fragment: "#improve-sheet", tag: "1280-light" }, sheet("sheet")),
    part("1280 dark, the sheet", { ...WIDE, scheme: "dark", fragment: "#improve-sheet", tag: "1280-dark" }, sheet("sheet")),
    part("390, the sheet", { ...PHONE, fragment: "#improve-sheet", tag: "390-light" }, sheet("sheet")),
    part("390 dark, the sheet", { ...PHONE, scheme: "dark", fragment: "#improve-sheet", tag: "390-dark" }, sheet("sheet")),
    part("1280 dark, the offer in the bar", { ...WIDE, scheme: "dark", fragment: "#improve", tag: "1280-dark" }, fromBar),
    part("1280, the offer in the bar", { ...WIDE, fragment: "#improve", tag: "1280-light" }, fromBar),
    part("390, the offer in the panel", { ...PHONE, fragment: "#improve", tag: "390-light" }, fromPanel),
    part("390 dark, the offer in the panel", { ...PHONE, scheme: "dark", fragment: "#improve", tag: "390-dark" }, fromPanel),
    part("1280, the installed app", { ...WIDE, fragment: "#improve-installed", tag: "1280-light-installed" }, noOffer("in the installed app")),
    part("390 dark, the installed app", { ...PHONE, scheme: "dark", fragment: "#improve-installed", tag: "390-dark-installed" }, noOffer("in the installed app")),
    part("1280 dark, a node of the person's own", { ...WIDE, scheme: "dark", fragment: "#improve-node", tag: "1280-dark-node" }, noOffer("on a node of the person's own")),
    part("390, a node of the person's own", { ...PHONE, fragment: "#improve-node", tag: "390-light-node" }, noOffer("on a node of the person's own")),
    part("1280, the sheet once the app is installed", { ...WIDE, fragment: "#improve-sheet-installed", tag: "1280-light-installed" }, installedSheet),
    part("390 dark, the sheet once the app is installed", { ...PHONE, scheme: "dark", fragment: "#improve-sheet-installed", tag: "390-dark-installed" }, installedSheet),
    part("1280, a question waits", { ...WIDE, fragment: "#improve-asked", tag: "1280-light" }, questionWaits),
    part("390 by 420, a short window", { width: 390, height: 420, touch: true, scheme: "dark", fragment: "#improve-sheet", tag: "390-short" }, shortWindow),
];

let browser;
const tooLong = setTimeout(async () => {
    console.log("\nFAIL the walk took more than five minutes: stopped");
    await browser?.close().catch(() => {});
    process.exit(1);
}, 300_000);
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, async () => (await browser?.close().catch(() => {}), process.exit(130)));

const from = Date.now();
try {
    browser = await pw[engine].launch();
    console.log(`== ${engine} ${browser.version()}  ${address}`);
    for (const [n, walked] of parts.entries()) {
        console.log(`== part ${n + 1}`);
        try {
            await walked(browser);
        } catch (error) {
            if (error instanceof Stopped) continue;
            check(false, `the walk could not go on: ${String(error?.stack ?? error).split("\n").slice(0, 3).join(" | ")}`);
        }
    }
} finally {
    clearTimeout(tooLong);
    await browser?.close().catch(() => {});
}
console.log(`\n${bad ? `${bad} FAILED` : "all ok"} (${((Date.now() - from) / 1000).toFixed(1)} s)`);
process.exit(bad ? 1 : 0);
