// Walks Home's question BEFORE AN APP LOWERS HOW MUCH HISTORY THIS DEVICE KEEPS on the dummy hooks
// (mock-dist/index.html, built by `yarn mock`), headless, as a person would.
//
//   node e2e/signed-keep-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]
//
// ONE ENGINE A RUN. The page is loaded from file:// (no server, no port); anything else it asks for, of anywhere, is a
// fault. What is expected of the sample (the apps' names, the figures, every sentence) is written HERE, not read from
// the page or from the sources. The states are the page's own addresses (src/launcher-mock.tsx): #signed-keep,
// #signed-keep-days, #signed-keep-space, #signed-keep-nothing, #signed-keep-long, #signed-keep-again,
// #signed-keep-twice, #signed-keep-refused, #signed-keep-silent, #signed-keep-after, #signed-keep-two. A question nobody answered in the
// supervisor's time is the strip's "Ends" at the foot of the page, an app that asks to act in the background its "Ask".
//
// A check that fails is counted and the walk GOES ON ("== part n" is said where a part begins: the planted-fault
// run, signed-keep-faults.mjs, reads every red). WALK_STOP=1: each part ends at its first check that fails instead.
// PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is installed or downloaded).
//
// THE WALK PRESSES ONLY WHAT IS IN SIGHT, AND EACH PRESS IS HEARD BY THE PAGE WHERE IT WAS AIMED (heard-press.mjs
// `pressOn`: a press that was not is a FAIL). NOTHING HERE WAITS ON A CLOCK OF ITS OWN: the
// moment in which the two answers take no press is waited for by what the page draws (the answers dim, then whole),
// and what the page drew when a press reached it is noted by the page itself (`walkPressed`), so that "pressed while
// dim" is what happened and not what the walk hoped for.
//
// WHAT THIS CANNOT SHOW: the supervisor (the dummy answers in its place, in the supervisor's own order of refusals;
// how the question is carried between an app's page and the supervisor's frame is the carry's, held by its unit
// tests); a question that comes from a real app's page; a page the person is really not looking at; a real finger;
// real Safari (Playwright's WebKit is not Safari).
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { hearPresses, pressAt, pressOn } from "./heard-press.mjs";
import { icon, seen, until } from "./launcher-steps.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, file = path.join(here, "..", "mock-dist", "index.html"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/signed-keep-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]");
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

// ---- the sample as the walk expects it, written here on its own (src/launcher-mock.tsx, src/hooks-dummy.ts) ----
const MB = 1024 * 1024;
const HOLD_MS = 1200;
/** Home's own sentences. */
const ASKS = "Keep less history on this device?";
const YES = "Keep less";
const NO = "Not now";
const AGAIN = "The figures changed. Nothing has been removed.";
const NOT_KEPT = "Your history is kept as it was.";
const KEEPS_NOTHING = "This browser is not letting Home keep settings on this device. A private window, or blocked site data, can cause this.";
const NO_ANSWER = "No answer came. Close this, then choose again in the app.";
/** The apps as Home names them, and the letter of each one's mark. */
const READER = { title: "@activity", mark: "A" };
const LONG_READER = { title: `@tool-library-cooperative ("Neighbourhood Tool Library and Community")`, mark: "N" };
const SECOND = { title: "@mail", mark: "M" };
/** The other sheet of Home's that asks about the record: its question for the sample's app that has no line. */
const OTHER_TITLE = "Let @explorer see your activity?";
const NO_LIMITS = { keepDays: 0, quota: 0 };
const LESS = { keepDays: 90, quota: 50 * MB };
const LESS_LINES = ["Keep for 90 days (now: no limit)", "Use at most 50 MB (now: no limit)"];
const LESS_TODAY = "Today 12 transactions would be kept in a shorter form and 3 only as the date they were sent. That frees 4.2 MB.";
const MORE_TODAY = "Today 14 transactions would be kept in a shorter form and 5 only as the date they were sent. That frees 6.8 MB.";
/** Each state of the question: who asks, the settings that hold and those asked for, and every line the sheet says of them. */
const STATES = {
    "#signed-keep": { ...READER, was: NO_LIMITS, asked: LESS, lines: LESS_LINES, today: LESS_TODAY },
    "#signed-keep-days": { ...READER, was: NO_LIMITS, asked: { keepDays: 30, quota: 0 }, lines: ["Keep for 30 days (now: no limit)"], today: "Today 7 transactions would be kept only as the date they were sent. That frees 1.1 MB." },
    "#signed-keep-space": { ...READER, was: { keepDays: 0, quota: 256 * MB }, asked: { keepDays: 0, quota: 100 * MB }, lines: ["Use at most 100 MB (now: 256 MB)"], today: "Today 5 transactions would be kept in a shorter form. That frees 38.6 MB." },
    "#signed-keep-nothing": { ...READER, was: NO_LIMITS, asked: { keepDays: 7, quota: 0 }, lines: ["Keep for 7 days (now: no limit)"], today: "Nothing would be removed today." },
    "#signed-keep-long": {
        ...LONG_READER,
        was: { keepDays: 3650, quota: 1024 * MB },
        asked: { keepDays: 1, quota: MB },
        lines: ["Keep for 1 day (now: 3,650 days)", "Use at most 1 MB (now: 1 GB)"],
        today: "Today 12,480 transactions would be kept in a shorter form and 1,204,377 only as the date they were sent. That frees 987 MB.",
    },
    "#signed-keep-again": { ...READER, was: NO_LIMITS, asked: LESS, lines: LESS_LINES, today: MORE_TODAY, again: true },
};
/** The second app's question in the state of two (it asks for fewer days only). */
const SECOND_STATE = { ...SECOND, was: NO_LIMITS, asked: { keepDays: 30, quota: 0 }, lines: ["Keep for 30 days (now: no limit)"], today: "Today 1 transaction would be kept only as the date it was sent. That frees 161 KB." };
/** Home's palette (dock.css): the sheet's ground and the accent, in each scheme. */
const LOOK = { light: { ground: "rgb(255, 255, 255)", accent: "rgb(58, 75, 209)" }, dark: { ground: "rgb(21, 25, 35)", accent: "rgb(124, 140, 255)" } };
const CLEAR = "rgba(0, 0, 0, 0)";
/** This question's sheet (the frame is the one Home's other question about the record is asked on: `#signed-ask`). */
const KEEP = '#signed-ask[data-asks="keep"]';
const X = `${KEEP} #signed-ask-x`;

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
/** The sheet that is up (null: none): who asks, every word of its body in order, and its presses. */
const sheetNow = (page) =>
    page.evaluate((keep) => {
        const sheet = document.querySelector(keep);
        if (!sheet) return null;
        const body = sheet.querySelector("#signed-ask-body");
        const text = (selector) => body.querySelector(selector)?.textContent.replace(/\s+/g, " ").trim() ?? null;
        return {
            title: sheet.querySelector("#signed-ask-title")?.textContent ?? null,
            mark: sheet.querySelector("header .mark")?.textContent ?? null,
            asks: text("#signed-keep-asks"),
            again: text("#signed-keep-again"),
            lines: [...body.querySelectorAll("#signed-keep-changes li")].map((line) => line.textContent.replace(/\s+/g, " ").trim()),
            first: [...body.querySelectorAll("#signed-keep-changes li")].map((line) => line.firstElementChild?.textContent ?? null),
            today: text("#signed-keep-today"),
            refused: text("#signed-keep-refused"),
            all: body.textContent.replace(/\s+/g, " ").trim(),
            presses: [...sheet.querySelectorAll("button")].map((press) => ({ id: press.id, says: press.textContent.trim(), ground: getComputedStyle(press).backgroundColor, tall: press.getBoundingClientRect().height, top: Math.round(press.getBoundingClientRect().top) })),
        };
    }, KEEP);
/** Home's sheets that are up now, by what each asks about: one at a time is the rule. */
const sheetsUp = (page) => page.evaluate(() => [...document.querySelectorAll("#bg-ask, #signed-ask")].map((sheet) => (sheet.dataset.asks ? `${sheet.id} ${sheet.dataset.asks}` : sheet.id)));
/** This question's sheet is up, alone, and has come down (it is no longer sliding). Who asks is read apart. */
const upIs = (page) =>
    until(
        page,
        (keep) => {
            const up = [...document.querySelectorAll("#bg-ask, #signed-ask")];
            const sheet = document.querySelector(keep);
            return up.length === 1 && up[0] === sheet && ["header", "#signed-ask-body"].every((part) => sheet.querySelector(part).getAnimations().length === 0);
        },
        KEEP,
    );
const gone = (page) => until(page, (keep) => !document.querySelector(keep), KEEP);
/** The sheet says what would go today in these words (the same sheet, with other figures, is known by them). */
const todayIs = (page, today) => until(page, (today) => document.getElementById("signed-keep-today")?.textContent === today, today);
/** Home's other question about the record is up, alone, and has come down; and its two answers are drawn whole. */
const otherIs = (page, title) => until(page, (title) => document.querySelectorAll("#bg-ask, #signed-ask").length === 1 && document.querySelector("#signed-ask:not([data-asks]) #signed-ask-title")?.textContent === title && ["#signed-ask > header", "#signed-ask-body"].every((part) => document.querySelector(part).getAnimations().length === 0), title);
const otherWhole = (page) => until(page, () => ["signed-ask-allow", "signed-ask-not-now"].every((id) => document.getElementById(id) && getComputedStyle(document.getElementById(id)).opacity === "1"));
/** The sheet that asks about background transactions is up for the app the mock calls `name`, alone. */
const backgroundIs = (page, name) => until(page, (name) => document.querySelectorAll("#bg-ask, #signed-ask").length === 1 && document.getElementById("bg-ask-app")?.textContent === name, name);
/** The two answers are drawn dim (true); and the wait for them to be drawn whole: THE PAGE'S OWN STATE, no clock of the walk's. */
const dim = (page) => page.evaluate(() => ["signed-keep-yes", "signed-keep-no"].every((id) => document.getElementById(id) && Number(getComputedStyle(document.getElementById(id)).opacity) < 0.9));
const whole = (page) => until(page, () => ["signed-keep-yes", "signed-keep-no"].every((id) => document.getElementById(id) && getComputedStyle(document.getElementById(id)).opacity === "1"));
/** How the page drew the answer that the last press reached, as the page noted it when the press came (null: no press reached an answer). */
const lastPress = (page) => page.evaluate(() => window.walkPressed.at(-1) ?? null);
/** What the supervisor was told of the question, in order (the page notes it: `data-keep-said`), and the settings it holds (`data-keep-holds`). */
const told = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.keepSaid ?? "[]"));
const holds = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.keepHolds ?? "null"));
const focusId = (page) => page.evaluate(() => document.activeElement?.id || document.activeElement?.tagName.toLowerCase() || null);
/** Where the keyboard is: in the sheet, under it (inside the stage, not in the sheet), or outside the stage. */
const focusWhere = (page) =>
    page.evaluate(() => {
        const at = document.activeElement;
        if (!at || at === document.body) return "nowhere";
        if (at.closest("#signed-ask")) return `sheet ${at.id || at.tagName.toLowerCase()}`;
        return at.closest("#stage") ? `under ${at.id || at.tagName.toLowerCase()}` : "outside";
    });
const lightOf = (colour) => {
    const [r, g, b] = (String(colour ?? "").match(/[\d.]+/g) ?? []).slice(0, 3).map(Number);
    return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
};
/** What the page shows in front: Home's launcher, Settings, or an open app by its name. */
const inFront = (page) => page.evaluate(() => (document.getElementById("mock-app").hidden ? (document.getElementById("settings").hidden ? "home" : "settings") : document.querySelector("#mock-app-body h1")?.textContent));

const ready = (page) => page.waitForFunction(() => document.documentElement.dataset.ready === "1", null, { timeout: 5000 });
/** A person's browser at the page, at one of its addresses. */
const open = async (browser, { width, height, scheme = "light", touch = false, fragment = "", tag }) => {
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: 2, hasTouch: touch, isMobile: false });
    // (Every press the page hears is noted by the page, where it came and on what: heard-press.mjs.)
    await hearPresses(context);
    // (How an answer was drawn when a press reached it is noted by the page at that press: the walk reads it after.)
    await context.addInitScript(() => {
        window.walkPressed = [];
        window.addEventListener(
            "mousedown",
            (event) => {
                const press = event.target instanceof Element ? event.target.closest("#signed-ask .row button") : null;
                if (press) window.walkPressed.push({ id: press.id, dim: Number(getComputedStyle(press).opacity) < 0.9 });
            },
            true,
        );
    });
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
            if (shots) await page.screenshot({ path: path.join(shots, `keep-${tag}-${name}.png`) });
        },
        /** Another of the page's addresses, typed into the same tab (by way of an address that is no state's, so that the same one opens its state anew). */
        address: async (to) => {
            await page.goto(`${address}#again`);
            await page.goto(`${address}${to}`);
        },
        tab: engine === "webkit" ? "Alt+Tab" : "Tab",
    };
    return { context, page, t };
};
const noErrors = (t) => check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);

// ---------------------------------------------------------------------------------------------------------
// WHAT THE SHEET SAYS AND HOW IT STANDS, for a state: who asks, every word of the body, the one primary press, that
// nothing is cut or pushed out, that its presses are in sight, and that it is in the device's scheme.
// ---------------------------------------------------------------------------------------------------------
async function says(t, state) {
    const { page, check, scheme } = t;
    const now = await sheetNow(page);
    check(now?.title === state.title && now.mark === state.mark && Boolean(await seen(t, `${KEEP} header .mark`, "the app's mark", false)), `the title bar says who asks: the app as Home names it, beside the app's mark (${now?.title}, ${now?.mark})`);
    const body = [ASKS, ...(state.again ? [AGAIN] : []), ...state.lines, state.today, YES, NO];
    const newFirst = same(now?.first, state.lines.map((line) => line.slice(0, line.indexOf(" (now: "))));
    check(
        now?.asks === ASKS && now.again === (state.again ? AGAIN : null) && same(now.lines, state.lines) && newFirst && now.today === state.today && now.all === body.join(""),
        `the body, in its order: Home's question,${state.again ? " that the figures changed," : ""} a line for each setting that changes and for no other, the new value first and the present one after it, what would go today, the two answers, and nothing else (${JSON.stringify([now?.again, now?.lines, now?.today])})`,
    );
    const filled = (now?.presses ?? []).filter((press) => press.ground !== CLEAR).map((press) => press.says);
    check(same((now?.presses ?? []).map((press) => press.says), ["×", YES, NO]) && same(filled, [YES]), `two answers, "${YES}" and "${NO}", and one primary press: "${YES}" alone is filled (${JSON.stringify(filled)})`);
    const fits = await page.evaluate((keep) => {
        const sheet = document.querySelector(keep);
        const cut = (selector) => {
            const node = selector ? sheet.querySelector(selector) : sheet;
            return Boolean(node) && node.scrollWidth > node.clientWidth + 1;
        };
        const body = sheet.querySelector("#signed-ask-body").getBoundingClientRect();
        return { sideways: document.documentElement.scrollWidth > innerWidth || cut(""), cut: ["#signed-ask-title", "#signed-keep-asks", "#signed-keep-again", "#signed-keep-changes", "#signed-keep-today", "#signed-ask-body"].filter(cut), left: body.left, right: body.right, foot: body.bottom, stage: document.getElementById("stage").getBoundingClientRect().bottom, window: innerWidth };
    }, KEEP);
    check(!fits.sideways && fits.cut.length === 0 && fits.left >= -0.5 && fits.right <= fits.window + 0.5 && fits.foot <= fits.stage + 0.5, `nothing needs scrolling sideways, and nothing is cut or pushed out of the window: the words run over as many lines as they need (${JSON.stringify(fits)})`);
    const x = await seen(t, X, "the ×");
    const yes = await seen(t, "#signed-keep-yes", `"${YES}"`);
    const no = await seen(t, "#signed-keep-no", `"${NO}"`);
    const tall = (now?.presses ?? []).map((press) => Math.round(press.tall));
    check(Boolean(x && yes && no) && now.presses[1].top === now.presses[2].top && (!t.touch || tall.every((height) => height >= 44)), `the ×, "${YES}" and "${NO}" are whole in sight and nothing stands over them, the two answers side by side${t.touch ? ", each at least 44 points tall" : ""} (${tall.join(", ")})`);
    const as = await page.evaluate((keep) => {
        const sheet = document.querySelector(keep);
        const of = (selector) => (sheet.querySelector(selector) ? getComputedStyle(sheet.querySelector(selector)) : {});
        return { ground: of("#signed-ask-body").backgroundColor, head: of("header").backgroundColor, title: of("#signed-ask-title").color, asks: of("#signed-keep-asks").color, to: of("#signed-keep-changes b").color, now: of("#signed-keep-changes span").color, today: of("#signed-keep-today").color, again: of("#signed-keep-again").color ?? null, yes: of("#signed-keep-yes").backgroundColor };
    }, KEEP);
    const out = (colour) => Math.abs(lightOf(as.ground) - lightOf(colour));
    check(
        as.ground === LOOK[scheme].ground && as.head === LOOK[scheme].ground && as.yes === LOOK[scheme].accent && [as.title, as.asks, as.to, as.today].every((colour) => out(colour) > 0.5) && out(as.now) > 0.25 && out(as.now) < out(as.to) && (!state.again || out(as.again) > 0.25),
        `the sheet is in the device's scheme, ${scheme}: its question, the new values and what would go today stand out from it, the present values quieter after them${state.again ? ", and the line that says the figures changed can be read" : ""} (${[as.ground, as.asks, as.to, as.now, as.today, ...(state.again ? [as.again] : [])].map((colour) => (colour === as.ground ? colour : out(colour).toFixed(2))).join(", ")})`,
    );
    check(await flatUnderBar(page), `the title bar casts no shadow on the body, in ${scheme}: the body's ground right under the bar is drawn as it is near the body's foot`);
}

/**
 * WHAT A PERSON SEES RIGHT UNDER THE TITLE BAR, as the browser drew it: two small squares of the body's bare ground, in
 * its left margin where no word stands, one right under the bar and one near the body's foot, are the same picture.
 * (A shadow of the bar's on the body makes the first darker, and uneven.)
 */
async function flatUnderBar(page) {
    const at = await page.evaluate((keep) => {
        const sheet = document.querySelector(keep);
        const head = sheet?.querySelector("header")?.getBoundingClientRect();
        const body = sheet?.querySelector("#signed-ask-body")?.getBoundingClientRect();
        if (!head || !body) return null;
        const x = Math.ceil(body.left) + 3;
        return { tall: body.height, under: { x, y: Math.ceil(head.bottom) + 1, width: 8, height: 8 }, foot: { x, y: Math.floor(body.bottom) - 40, width: 8, height: 8 } };
    }, KEEP);
    // (A body too short for the two squares to be apart shows nothing.)
    if (!at || at.tall < 120) return false;
    const under = await page.screenshot({ clip: at.under });
    const foot = await page.screenshot({ clip: at.foot });
    return under.equals(foot);
}

/** A press on an answer in the moment after the question came up, and what came of it: the answer as the page drew it when the press reached it. */
async function pressedEarly(t, selector, what) {
    const before = (await told(t.page)).length;
    await pressOn(t, selector, `${what}, still dim`);
    const press = await lastPress(t.page);
    return { dim: press?.id === selector.slice(1) && press.dim, stays: Boolean(await sheetNow(t.page)), nothing: (await told(t.page)).length === before };
}

// ---------------------------------------------------------------------------------------------------------
// A STATE OF THE QUESTION, START TO YES: off for a moment, then on; what it says; what a yes does.
// ---------------------------------------------------------------------------------------------------------
const asked = (name) => async (t) => {
    const { page, check } = t;
    const state = STATES[t.fragment];
    await upIs(page);
    // ---- "Keep less" is off for a moment, and drawn so ----
    const drawnDim = await dim(page);
    const early = await pressedEarly(t, "#signed-keep-yes", `"${YES}"`);
    check(drawnDim && early.dim && early.stays && early.nothing, `for a moment after the question comes up its two answers are drawn dim, and "${YES}" pressed then is not taken: the sheet stays and nothing is answered (${JSON.stringify({ drawnDim, ...early })})`);
    await says(t, state);
    // ---- then it is on ----
    const drawnWhole = await whole(page);
    await t.picture(name);
    await pressOn(t, "#signed-keep-yes", `"${YES}"`);
    const went = await gone(page);
    const said = await told(page);
    const kept = await holds(page);
    check(
        drawnWhole && went && said.length === 1 && said[0].yes === true && said[0].shown_ms >= HOLD_MS && same(kept, state.asked),
        `pressed once it is drawn whole, "${YES}" is taken: the sheet goes, the supervisor is told yes with how long the question was in view, and the settings asked for hold (${JSON.stringify([said, kept])})`,
    );
    noErrors(t);
};

// ---------------------------------------------------------------------------------------------------------
// THE KEYBOARD, AND WHAT IS UNDER THE SHEET (1280, a mouse and a keyboard).
// ---------------------------------------------------------------------------------------------------------
async function keyboard(t) {
    const { page, check } = t;
    // (The keyboard is somewhere of the person's own before anything asks: the search field.)
    await pressOn(t, "#find", "the search field");
    await t.address("#signed-keep");
    await upIs(page);
    check((await focusWhere(page)) === "sheet header", `when the question comes up the keyboard is on the sheet's title bar, not on an answer (${await focusWhere(page)})`);
    const head = await seen(t, `${KEEP} > header`, "the question's title bar");
    const place = await page.evaluate((keep) => {
        const box = (selector) => document.querySelector(selector).getBoundingClientRect();
        return { bar: box("#top").bottom, stage: box("#stage").top, head: box(`${keep} > header`).top, foot: box(keep).bottom, floor: box("#stage").bottom, inBar: Boolean(document.querySelector(`#top ${keep}`)) };
    }, KEEP);
    check(Boolean(head) && !place.inBar && Math.abs(place.head - place.stage) < 1 && place.head >= place.bar - 1 && Math.abs(place.foot - place.floor) < 1, `the question is a sheet over the stage: its title bar hangs from the bar's lower edge, its dimmed ground covers the stage to its foot, and nothing of it is in the bar (${Math.round(place.head)} under ${Math.round(place.bar)})`);

    // ---- Tab stays out of what is under the sheet ----
    const stops = [];
    for (let n = 0; n < 5; n++) {
        await page.keyboard.press(t.tab);
        stops.push(await focusWhere(page));
    }
    check(same(stops.slice(0, 3), ["sheet signed-ask-x", "sheet signed-keep-yes", "sheet signed-keep-no"]) && !stops.some((stop) => stop.startsWith("under")), `Tab goes over the sheet's own presses, the × then "${YES}" then "${NO}", and never to what is under the sheet (${stops.join(", ")})`);

    // ---- a press on the dimmed ground, over an icon of the launcher: nothing ----
    const under = await page.evaluate((selector) => {
        const box = document.querySelector(selector).getBoundingClientRect();
        return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
    }, icon("contacts"));
    // (THE PRESS IS HEARD BY THE PAGE, at that point and on the sheet's ground itself: only then does "nothing
    // happened" say anything of the page. heard-press.mjs.)
    const ground = await pressAt(t, under, KEEP);
    check(
        ground.there && ground.onGround && Boolean(await sheetNow(page)) && (await told(page)).length === 0 && (await inFront(page)) === "home",
        `a press on the dimmed ground beside the sheet, over an icon, comes to the ground and does nothing: the sheet stays, the icon under it is not opened, nothing is answered (aimed at ${Math.round(under.x)},${Math.round(under.y)}; the page heard ${ground.on})`,
    );

    // ---- Escape: the sheet goes at once, that is a no, and the keyboard is back where it was ----
    await page.keyboard.press("Escape");
    const went = await gone(page);
    const said = await told(page);
    check(went && said.length === 1 && said[0].yes === false && (await inFront(page)) === "home" && same(await holds(page), NO_LIMITS), `Escape closes the sheet at once: the supervisor is told no, nothing is changed, and the key is no key of what is under the sheet (${JSON.stringify(said)})`);
    check((await focusId(page)) === "find", `the sheet gone, the keyboard is back where it was (${await focusId(page)})`);
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// "NOT NOW", THE ×, AND A QUESTION NOBODY ANSWERED: nothing is changed.
// ---------------------------------------------------------------------------------------------------------
async function saysNo(t) {
    const { page, check } = t;
    await upIs(page);
    const early = await pressedEarly(t, "#signed-keep-no", `"${NO}"`);
    check(early.dim && early.stays && early.nothing, `pressed in the moment its answers are dim, "${NO}" is not taken either: the sheet stays and nothing is answered (${JSON.stringify(early)})`);
    const drawnWhole = await whole(page);
    await pressOn(t, "#signed-keep-no", `"${NO}"`);
    let said = await told(page);
    check(drawnWhole && (await gone(page)) && said.length === 1 && said[0].yes === false && same(await holds(page), NO_LIMITS), `"${NO}", once it is drawn whole: the sheet goes, the supervisor is told no, and the settings are as they were (${JSON.stringify(said)})`);

    // ---- the ×, at once ----
    await t.address("#signed-keep");
    await upIs(page);
    await pressOn(t, X, "the ×, while the answers are still dim");
    const went = await gone(page);
    said = await told(page);
    check(went && said.length === 2 && said[1].yes === false && said[1].ask !== said[0].ask && same(await holds(page), NO_LIMITS), `the × closes the sheet at once, with no moment to wait for, and the supervisor is told no for that question (${JSON.stringify(said[1])})`);

    // ---- nobody answers in the supervisor's time: the question is over ----
    await t.address("#signed-keep");
    await upIs(page);
    await pressOn(t, "#mock-over", `the mock's "Ends"`);
    const over = await gone(page);
    check(over && (await told(page)).length === 2 && same(await holds(page), NO_LIMITS), "a question that is over goes: nothing is answered for it, and nothing is changed");
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// THE QUESTION COMES AGAIN AFTER A YES: the supervisor found that more would go than the sheet showed.
// ---------------------------------------------------------------------------------------------------------
async function comesAgain(t) {
    const { page, check } = t;
    const first = STATES["#signed-keep"];
    await upIs(page);
    const before = await sheetNow(page);
    await whole(page);
    // (The sheet that is up, and anything of it that starts to slide down from here on, are noted by the page.)
    await page.evaluate((keep) => {
        const sheet = document.querySelector(keep);
        window.walkSheet = { parts: [sheet, sheet?.querySelector("header"), sheet?.querySelector("#signed-ask-body")], slid: [] };
        document.addEventListener("animationstart", (event) => event.animationName === "signed-sheet-down" && window.walkSheet.slid.push(event.target.id || event.target.tagName.toLowerCase()), true);
    }, KEEP);
    await pressOn(t, "#signed-keep-yes", `"${YES}"`);
    const came = await todayIs(page, MORE_TODAY);
    // (Had the sheet come down anew, its answer would be pressed once it has come down, where a person can press it.)
    await upIs(page);
    const stays = await page.evaluate((keep) => {
        const sheet = document.querySelector(keep);
        const now = [sheet, sheet?.querySelector("header"), sheet?.querySelector("#signed-ask-body")];
        return { same: now.every((part, n) => part instanceof Element && part === window.walkSheet.parts[n]), slid: window.walkSheet.slid };
    }, KEEP);
    check(stays.same && stays.slid.length === 0, `the sheet stays where it is when the question comes again: its title bar and its ground are the ones that were there and nothing of it slides down anew, only what it says changes (${JSON.stringify(stays)})`);
    const drawnDim = await dim(page);
    let said = await told(page);
    const kept = await holds(page);
    const early = await pressedEarly(t, "#signed-keep-yes", `"${YES}", for the new figures`);
    check(before?.today === LESS_TODAY && before.again === null && came && same(kept, NO_LIMITS) && said.length === 1 && said[0].yes === true, `a yes where more would go than was shown changes nothing: the same sheet stays up with the new figures (${JSON.stringify([before?.today?.slice(0, 20), said, kept])})`);
    check(drawnDim && early.dim && early.stays && early.nothing, `the new figures have a moment of their own: the two answers are drawn dim again, and "${YES}" pressed then is not taken (${JSON.stringify({ drawnDim, ...early })})`);
    await says(t, { ...first, today: MORE_TODAY, again: true });
    const drawnWhole = await whole(page);
    await t.picture("came-again");
    await pressOn(t, "#signed-keep-yes", `"${YES}", once more`);
    const went = await gone(page);
    said = await told(page);
    check(drawnWhole && went && said.length === 2 && said[1].yes === true && said[1].ask !== said[0].ask && said[1].shown_ms >= HOLD_MS && same(await holds(page), first.asked), `a yes to the new figures is told for the new question, with how long THEY were in view, and now the settings asked for hold (${JSON.stringify([said, await holds(page)])})`);
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// THE YES COULD NOT BE TAKEN (the supervisor refuses: this browser keeps nothing; or no answer comes): the sheet says
// so, one press. `why`: Home's sentence for it; `name`: the picture's.
// ---------------------------------------------------------------------------------------------------------
const notTaken = (why, name) => async (t) => {
    const { page, check, scheme } = t;
    await upIs(page);
    await whole(page);
    await pressOn(t, "#signed-keep-yes", `"${YES}"`);
    const refused = await until(page, () => Boolean(document.getElementById("signed-keep-refused")));
    const now = await sheetNow(page);
    // (The sheet has one press. Whatever it says the person can do is that press, or is done elsewhere: never a second press the sheet does not have.)
    check(refused && !/try again\.?$/i.test(now?.refused ?? "try again"), `"${YES}" could not be taken: the sheet stays and says so, and its sentence does not end by telling the person to try again, for which the sheet has no press (${JSON.stringify(now?.refused)})`);
    check(now?.title === READER.title && now.refused === `${NOT_KEPT} ${why}` && now.all === `${NOT_KEPT} ${why}Close`, `it says, in Home's own words, that the history is kept as it was and why, and nothing else (${JSON.stringify(now?.all)})`);
    check(Boolean(await seen(t, "#signed-keep-refused", "Home's sentence", false)) && (await page.evaluate(() => document.getElementById("signed-keep-refused")?.getAttribute("role"))) === "alert", "the sentence is in sight, and is announced");
    const presses = now?.presses ?? [];
    const filled = presses.filter((press) => press.ground !== CLEAR).map((press) => press.says);
    const close = await seen(t, "#signed-keep-done", `"Close"`);
    check(same(presses.map((press) => press.says), ["×", "Close"]) && same(filled, ["Close"]) && Boolean(close), `one press, "Close" (and the ×), whole in sight: no "${YES}" is left to press again (${JSON.stringify(presses.map((press) => press.says))})`);
    const look = await page.evaluate(() => {
        const of = (selector) => (document.querySelector(selector) ? getComputedStyle(document.querySelector(selector)) : {});
        const body = document.getElementById("signed-ask-body");
        return { ground: of("#signed-ask-body").backgroundColor, words: of("#signed-keep-refused").color, close: Number(of("#signed-keep-done").opacity), cut: body.scrollWidth > body.clientWidth + 1 || document.documentElement.scrollWidth > innerWidth };
    });
    check(look.ground === LOOK[scheme].ground && Math.abs(lightOf(look.ground) - lightOf(look.words)) > 0.5 && look.close === 1 && !look.cut, `in the device's scheme, ${scheme}: the sentence stands out from the sheet and is not cut, and "Close" is drawn whole at once (${look.ground}, ${look.words})`);
    check((await focusWhere(page)) === "sheet header", `the keyboard is on the sheet's title bar (${await focusWhere(page)})`);
    await t.picture(name);
    await pressOn(t, "#signed-keep-done", `"Close"`);
    const went = await gone(page);
    const said = await told(page);
    check(went && same(said.map((one) => one.yes), [true, false]) && said[1].ask === said[0].ask && same(await holds(page), NO_LIMITS), `"Close" takes the sheet down and tells the supervisor no for that question, so that the page that asked is not left waiting; the settings are as they were (${JSON.stringify(said)})`);
    noErrors(t);
};

// ---------------------------------------------------------------------------------------------------------
// ONE SHEET OF HOME'S AT A TIME, the question that came first.
// ---------------------------------------------------------------------------------------------------------
async function takesTurns(t) {
    const { page, check } = t;
    // ---- another app's page read the record first: that sheet is up, and this one waits ----
    await otherIs(page, OTHER_TITLE);
    check(same(await sheetsUp(page), ["signed-ask"]), `an app's page read the record, then another asked to keep less: one sheet is up, the first that came (${(await sheetsUp(page)).join(", ")})`);
    await otherWhole(page);
    await pressOn(t, "#signed-ask-not-now", `the other sheet's "Not now"`);
    const next = await upIs(page);
    const drawnDim = await dim(page);
    const early = await pressedEarly(t, "#signed-keep-yes", `"${YES}"`);
    check(next && same(await sheetsUp(page), ["signed-ask keep"]) && drawnDim, "answered, the question that waited comes up, and its moment starts then: its answers are drawn dim");
    check(early.dim && early.stays && early.nothing, `pressed in that moment "${YES}" is not taken, though the question had waited longer than the moment (${JSON.stringify(early)})`);
    await whole(page);
    await pressOn(t, "#signed-keep-yes", `"${YES}"`);
    const said = await told(page);
    check((await gone(page)) && said.length === 1 && said[0].yes === true && said[0].shown_ms >= HOLD_MS, `once drawn whole it is (${JSON.stringify(said)})`);

    // ---- this question is up first: an app that asks to act in the background waits ----
    await t.address("#signed-keep");
    await upIs(page);
    await pressOn(t, "#mock-ask", `the mock's "Ask"`);
    await seen(t, X, "the ×");
    check(same(await sheetsUp(page), ["signed-ask keep"]), `an app asks to act in the background while this question is up: this sheet stays, and that one waits (${(await sheetsUp(page)).join(", ")})`);
    await pressOn(t, X, "the ×");
    check((await backgroundIs(page, "Exchange")) && same(await sheetsUp(page), ["bg-ask"]), "closed, the sheet that waited comes up");
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// TWO APPS ASK, ONE AFTER THE OTHER: one question at a time, the first app first.
// ---------------------------------------------------------------------------------------------------------
async function twoApps(t) {
    const { page, check } = t;
    const first = STATES["#signed-keep"];
    await upIs(page);
    const now = await sheetNow(page);
    check(same(await sheetsUp(page), ["signed-ask keep"]) && now?.title === first.title && same(now.lines, first.lines), `two apps asked to keep less: one sheet is up, for the app that asked first, with its own figures (${now?.title})`);
    await whole(page);
    await pressOn(t, "#signed-keep-no", `"${NO}"`);
    const next = await todayIs(page, SECOND_STATE.today);
    const drawnDim = await dim(page);
    const early = await pressedEarly(t, "#signed-keep-yes", `"${YES}", for the second app`);
    check(next && drawnDim && early.dim && early.stays && early.nothing, `answered, the second app's question comes up, with a moment of its own: its answers are drawn dim, and "${YES}" pressed then is not taken (${JSON.stringify({ next, drawnDim, ...early })})`);
    await says(t, SECOND_STATE);
    const drawnWhole = await whole(page);
    await t.picture("second-app");
    await pressOn(t, "#signed-keep-yes", `"${YES}"`);
    const went = await gone(page);
    const said = await told(page);
    check(drawnWhole && went && same(said.map((one) => one.yes), [false, true]) && said[1].ask !== said[0].ask && same(await holds(page), SECOND_STATE.asked), `each answer is told for its own question: no for the first app's, yes for the second's, and what holds is what the second asked for (${JSON.stringify([said, await holds(page)])})`);
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// A WINDOW TOO SHORT FOR WHAT THE SHEET SAYS: the words scroll, and the two answers stay in sight at its foot.
// ---------------------------------------------------------------------------------------------------------
async function shortWindow(t) {
    const { page, check } = t;
    const state = STATES[t.fragment];
    await upIs(page);
    const sizes = await page.evaluate((keep) => {
        const body = document.querySelector(`${keep} #signed-ask-body`);
        // (The words scroll inside the sheet: an answer that scrolled with them would be cut off at the sheet's foot, in
        // part or wholly, while its middle may still be in the window. So each answer is held to the sheet's own edges.)
        const edges = body.getBoundingClientRect();
        const within = (id) => {
            const box = document.getElementById(id).getBoundingClientRect();
            return box.top >= edges.top - 0.5 && box.bottom <= edges.bottom + 0.5;
        };
        return {
            scrolls: body.scrollHeight > body.clientHeight + 1,
            foot: edges.bottom,
            stage: document.getElementById("stage").getBoundingClientRect().bottom,
            sideways: document.documentElement.scrollWidth > innerWidth || body.scrollWidth > body.clientWidth + 1,
            answersWithin: within("signed-keep-yes") && within("signed-keep-no"),
        };
    }, KEEP);
    const yes = await seen(t, "#signed-keep-yes", `"${YES}"`);
    const no = await seen(t, "#signed-keep-no", `"${NO}"`);
    const x = await seen(t, X, "the ×");
    check(sizes.scrolls && sizes.foot <= sizes.stage + 0.5 && !sizes.sideways && sizes.answersWithin && Boolean(yes && no && x), `in a window too short for what the sheet says, its words scroll up and down and never sideways, and the ×, "${YES}" and "${NO}" stay whole in sight (${JSON.stringify(sizes)})`);
    await whole(page);
    await t.picture("short-window");
    await pressOn(t, "#signed-keep-yes", `"${YES}"`);
    check((await gone(page)) && same(await holds(page), state.asked), `and "${YES}" is pressed there, with nothing scrolled first (${JSON.stringify(await holds(page))})`);
    noErrors(t);
}

/** The parts of the walk: each a person's browser of its own. */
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
    part("1280, fewer days and less space", { ...WIDE, fragment: "#signed-keep", tag: "1280-light" }, asked("both")),
    part("390 dark, fewer days and less space", { ...PHONE, scheme: "dark", fragment: "#signed-keep", tag: "390-dark" }, asked("both")),
    part("390, fewer days only", { ...PHONE, fragment: "#signed-keep-days", tag: "390-light" }, asked("days")),
    part("1280 dark, fewer days only", { ...WIDE, scheme: "dark", fragment: "#signed-keep-days", tag: "1280-dark" }, asked("days")),
    part("1280 dark, less space only", { ...WIDE, scheme: "dark", fragment: "#signed-keep-space", tag: "1280-dark" }, asked("space")),
    part("390, less space only", { ...PHONE, fragment: "#signed-keep-space", tag: "390-light" }, asked("space")),
    part("390 dark, nothing would go today", { ...PHONE, scheme: "dark", fragment: "#signed-keep-nothing", tag: "390-dark" }, asked("nothing-today")),
    part("1280, nothing would go today", { ...WIDE, fragment: "#signed-keep-nothing", tag: "1280-light" }, asked("nothing-today")),
    part("1280, a long name and large figures", { ...WIDE, fragment: "#signed-keep-long", tag: "1280-light" }, asked("long")),
    part("390 dark, a long name and large figures", { ...PHONE, scheme: "dark", fragment: "#signed-keep-long", tag: "390-dark" }, asked("long")),
    part("1280 dark, asked again", { ...WIDE, scheme: "dark", fragment: "#signed-keep-again", tag: "1280-dark" }, asked("again")),
    part("390, asked again", { ...PHONE, fragment: "#signed-keep-again", tag: "390-light" }, asked("again")),
    part("1280, the keyboard", { ...WIDE, tag: "1280-keyboard" }, keyboard),
    part("1280 dark, no", { ...WIDE, scheme: "dark", fragment: "#signed-keep", tag: "1280-no" }, saysNo),
    part("390, a yes that makes it come again", { ...PHONE, fragment: "#signed-keep-twice", tag: "390-light" }, comesAgain),
    part("1280 dark, a yes that makes it come again", { ...WIDE, scheme: "dark", fragment: "#signed-keep-twice", tag: "1280-dark" }, comesAgain),
    part("1280 dark, the yes cannot be taken", { ...WIDE, scheme: "dark", fragment: "#signed-keep-refused", tag: "1280-dark" }, notTaken(KEEPS_NOTHING, "refused")),
    part("390, the yes cannot be taken", { ...PHONE, fragment: "#signed-keep-refused", tag: "390-light" }, notTaken(KEEPS_NOTHING, "refused")),
    part("1280 dark, no answer comes to the yes", { ...WIDE, scheme: "dark", fragment: "#signed-keep-silent", tag: "1280-dark" }, notTaken(NO_ANSWER, "no-answer")),
    part("390, no answer comes to the yes", { ...PHONE, fragment: "#signed-keep-silent", tag: "390-light" }, notTaken(NO_ANSWER, "no-answer")),
    part("1280, two sheets", { ...WIDE, fragment: "#signed-keep-after", tag: "1280-turns" }, takesTurns),
    part("390 dark, two apps", { ...PHONE, scheme: "dark", fragment: "#signed-keep-two", tag: "390-dark" }, twoApps),
    part("390 by 420, a short window", { width: 390, height: 420, touch: true, fragment: "#signed-keep-long", tag: "390-short" }, shortWindow),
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
    // ---- A PICTURE OF THE MOMENT in which the answers take no press (no check: what is drawn then is held above, by what the page itself noted at a press) ----
    if (shots)
        for (const [tag, size] of [
            ["1280-light", WIDE],
            ["390-dark", { ...PHONE, scheme: "dark" }],
        ]) {
            const { context, page } = await open(browser, { ...size, fragment: "#signed-keep", tag });
            await upIs(page);
            // (The answers' drawing is stopped where it is, dim, for as long as the picture takes.)
            const held = await page.evaluate(() => {
                const moving = ["signed-keep-yes", "signed-keep-no"].flatMap((id) => document.getElementById(id).getAnimations());
                for (const one of moving) one.pause();
                return moving.length === 2 && ["signed-keep-yes", "signed-keep-no"].every((id) => Number(getComputedStyle(document.getElementById(id)).opacity) < 0.9);
            });
            if (held) await page.screenshot({ path: path.join(shots, `keep-${tag}-both-in-the-moment.png`) });
            else console.log(`(no picture of the moment at ${tag}: the answers were whole before it could be taken)`);
            await context.close();
        }
} finally {
    clearTimeout(tooLong);
    await browser?.close().catch(() => {});
}
console.log(`\n${bad ? `${bad} FAILED` : "all ok"} (${((Date.now() - from) / 1000).toFixed(1)} s)`);
process.exit(bad ? 1 : 0);
