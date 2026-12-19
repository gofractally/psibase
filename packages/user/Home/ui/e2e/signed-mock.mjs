// Walks Home's side of THE RECORD OF WHAT THIS BROWSER SENT on the dummy hooks (mock-dist/index.html, built by
// `yarn mock`), headless, as a person would: the question when an app's page reads the record, its switch in
// Settings, and the notice of a transaction that this browser did not send.
//
//   node e2e/signed-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]
//
// ONE ENGINE A RUN. The page is loaded from file:// (no server, no port); anything else it asks for, of anywhere, is a
// fault. What is expected of the sample (the apps' names, who has a line) is written HERE, not read from the page.
// The states are the page's own addresses (src/launcher-mock.tsx): #signed-ask, #signed-ask-long, #signed-ask-after,
// #signed-ask-refused, #settings/apps, #settings/apps/activity-refused, #settings/apps/activity-soon,
// #settings/apps/activity-failed, #settings/apps/activity-other, #settings/apps/activity-absent, #signed-ask-settings,
// #signed-elsewhere, #signed-elsewhere-many, #signed-elsewhere-none, #signed-elsewhere-long, #signed-elsewhere-role,
// #signed-elsewhere-role-left, #signed-missed, #signed-missed-many, #signed-missed-more, #signed-missed-asked. A page that
// gives up its question is the strip's "Ends" at the foot of the page, an app that asks to act in the background its
// "Ask", and one that submits a transaction in the background its "Acts".
//
// A check that fails is counted and the walk GOES ON ("== part n" is said where a part begins: the planted-fault
// runs, signed-faults.mjs, read every red). WALK_STOP=1: each part ends at its first check that fails instead.
// PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is installed or downloaded).
//
// THE WALK PRESSES ONLY WHAT IS IN SIGHT (launcher-steps.mjs `pressOn`), and counts its presses where a count is the
// point. TWO THINGS WAIT ON A CLOCK, and are marked: a switch's row has to have been in view for the supervisor's
// moment before "on" is taken, and the notice's line is drawn for longer than Home's moment where the walk shows that
// the supervisor is NOT told the person has seen it (`inViewFor`). Where it is told, the walk waits for the page's own
// note of it (`data-told`), and holds the note's time against Home's moment.
//
// WHAT THIS CANNOT SHOW: the supervisor (the dummy answers in its place: nothing here is asked of it; what its frame
// names, and that a notice without its row's name is dropped, are the carry's, held by its unit tests; so is which
// account's notice the dock keeps: the dummy tells every one that Home's reader reads, and the lines take their own);
// entering and leaving a role (a state says the role in use; Home's own menu of roles is not here); a question
// that comes from a real app's page; the device's own notification (a stand-in for the browser's `Notification` is
// put in the page, and what is raised on it is read); a page the person is really not looking at (a headless browser
// has none: one part tells the page it is hidden, until the walk says it is looked at); a real finger; real Safari
// (Playwright's WebKit is not Safari).
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { icon, pressOn, seen, until } from "./launcher-steps.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, file = path.join(here, "..", "mock-dist", "index.html"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/signed-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]");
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

/** The sample as the walk expects it, written here on its own (src/launcher-mock.tsx, src/hooks-dummy.ts). */
const ME = "alice1";
/** Home's own sentences: the question, what it would read, all or none, where it is changed. */
const TITLE_OF = (account) => `Let @${account} see your activity?`;
const ASKS = (app) => `${app} would like to read the record of every transaction you sent from this browser: which app you used and what it sent.`;
const ALL = "It sees all of it or none.";
const CHANGE = "You can change this at any time in Home / Settings / Apps.";
const SWITCH = "Can see your activity";
const GROUP = "Your activity";
const BACKGROUND_GROUP = "Background transactions";
const ELSEWHERE = (count) => (count === 1 ? `A transaction was applied as @${ME} that was not sent from this browser.` : `${count} transactions were applied as @${ME} that were not sent from this browser.`);
const MORE_THAN_LISTED = `More than 50 transactions were applied as @${ME} that were not sent from this browser.`;
/** The id of the sample's `n`th transaction that was applied while Home was closed (src/launcher-mock.tsx `SENT_MISSED`). */
const MISSED_ID = (n) => n.toString(16).padStart(64, "0");
/** The id of the sample's `n`th transaction that this browser did not send, as the page says it; the sample's account with the longest name the chain takes (24 characters); and the role the person acts in, in the state that says one. */
const ELSEWHERE_ID = (n) => String(n).repeat(64);
const LONG_PERSON = "maria-fernanda-castillo9";
const ROLE = "acme-treasury";
const AS = (account, count) => (count === 1 ? `A transaction was applied as @${account} that was not sent from this browser.` : `${count} transactions were applied as @${account} that were not sent from this browser.`);
const HOLD_MS = 1200;
/** The app whose page reads the record, and the one with the longest account and a long name: each as Home names it. */
const READER = "@activity";
const LONG_ACCOUNT = "tool-library-coop1";
const LONG_READER = `@${LONG_ACCOUNT} ("Neighbourhood Tool Library and Community")`;
/** Home's own sentences where nothing changed; and why, in the browser that keeps nothing (the sample's refusal). */
const NOT_KEPT = (app) => `Nothing was changed for ${app}.`;
const NOT_READ = "The apps that asked could not be listed.";
const KEEPS_NOTHING = "This browser is not letting Home keep settings on this device. A private window, or blocked site data, can cause this.";
const SWITCH_TOO_SOON = "That press came too soon after this switch appeared. Press again.";
/** Home's palette (dock.css): the sheet's ground and the accent, in each scheme. */
const LOOK = { light: { ground: "rgb(255, 255, 255)", accent: "rgb(58, 75, 209)" }, dark: { ground: "rgb(21, 25, 35)", accent: "rgb(124, 140, 255)" } };
const CLEAR = "rgba(0, 0, 0, 0)";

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
/** The sheet that is up (null: none): its title, its mark, every word of its body in order, and its presses. */
const sheetNow = (page) =>
    page.evaluate(() => {
        const sheet = document.getElementById("signed-ask");
        if (!sheet) return null;
        const body = sheet.querySelector("#signed-ask-body");
        return {
            title: sheet.querySelector("#signed-ask-title")?.textContent ?? null,
            mark: sheet.querySelector("header .mark")?.textContent ?? null,
            leaves: [...body.querySelectorAll("*")].filter((node) => !node.children.length).map((node) => node.textContent.trim()),
            all: body.textContent.replace(/\s+/g, " ").trim(),
            presses: [...sheet.querySelectorAll("button")].map((press) => ({ id: press.id, says: press.textContent.trim(), ground: getComputedStyle(press).backgroundColor, tall: press.getBoundingClientRect().height, top: Math.round(press.getBoundingClientRect().top) })),
        };
    });
/** Home's sheets that are up now, by what each asks about: one at a time is the rule. */
const sheetsUp = (page) => page.evaluate(() => [...document.querySelectorAll("#bg-ask, #signed-ask")].map((sheet) => sheet.id));
/** The question about `account` is up, alone, and its sheet has come down (it is no longer sliding). */
const upIs = (page, account) => until(page, (title) => document.querySelectorAll("#bg-ask, #signed-ask").length === 1 && document.getElementById("signed-ask-title")?.textContent === title && ["#signed-ask > header", "#signed-ask-body"].every((part) => document.querySelector(part).getAnimations().length === 0), TITLE_OF(account));
const gone = (page) => until(page, () => !document.getElementById("signed-ask"));
/** The other sheet (background transactions) is up for the app Home's mock calls `name`, alone, and has come down. */
const otherIs = (page, name) => until(page, (name) => document.querySelectorAll("#bg-ask, #signed-ask").length === 1 && document.getElementById("bg-ask-app")?.textContent === name && ["#bg-ask > header", "#bg-ask-body"].every((part) => document.querySelector(part).getAnimations().length === 0), name);
/** The two answers are drawn dim (true), whole (false). */
const dim = (page) => page.evaluate(() => ["signed-ask-allow", "signed-ask-not-now"].every((id) => Number(getComputedStyle(document.getElementById(id)).opacity) < 0.9));
const whole = (page) => until(page, () => ["signed-ask-allow", "signed-ask-not-now"].every((id) => document.getElementById(id) && getComputedStyle(document.getElementById(id)).opacity === "1"));
const otherWhole = (page) => until(page, () => ["bg-ask-allow", "bg-ask-not-now"].every((id) => document.getElementById(id) && getComputedStyle(document.getElementById(id)).opacity === "1"));
/** What the supervisor was told about the record, in order (the page notes it: `data-reads`); and about acting in the background (`data-sent`). */
const reads = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.reads ?? "[]"));
const sent = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.sent ?? "[]"));
const focusId = (page) => page.evaluate(() => document.activeElement?.id || document.activeElement?.tagName.toLowerCase() || null);
/** Where the keyboard is: in the sheet, under it (inside the stage, not in the sheet), or outside the stage. */
const focusWhere = (page) =>
    page.evaluate(() => {
        const at = document.activeElement;
        if (!at || at === document.body) return "nowhere";
        if (at.closest("#signed-ask")) return `sheet ${at.id || at.tagName.toLowerCase()}`;
        return at.closest("#stage") ? `under ${at.id || at.tagName.toLowerCase()}` : "outside";
    });
/** Settings, section Apps, as it is drawn: the groups' names, and every row of every frame in order, each with what it says and shows. */
const paneNow = (page) =>
    page.evaluate(() => {
        const pane = document.querySelector('#settings .st-pane[data-section="apps"]');
        if (!pane) return null;
        return {
            groups: [...pane.querySelectorAll(".st-group")].map((group) => group.textContent),
            rows: [...pane.querySelectorAll(".st-card > *")].map((row) => {
                const words = row.querySelector(":scope > div");
                const mark = row.querySelector(".mark");
                return {
                    kind: row.classList.contains("signed-row") ? "activity" : row.classList.contains("switch-row") ? "background" : row.tagName.toLowerCase(),
                    app: row.dataset.app ?? null,
                    name: words?.firstChild?.textContent ?? null,
                    under: words?.querySelector("small")?.textContent ?? null,
                    on: row.getAttribute("aria-checked") === "true",
                    role: row.getAttribute("role"),
                    label: row.getAttribute("aria-label"),
                    mark: mark && getComputedStyle(mark).visibility !== "hidden" ? mark.textContent : null,
                    track: getComputedStyle(row.querySelector(".switch") ?? row).backgroundColor,
                    frame: [...pane.querySelectorAll(".st-card")].indexOf(row.closest(".st-card")),
                };
            }),
            said: [...pane.querySelectorAll("[role=alert]")].map((note) => ({ id: note.id, says: note.textContent, after: note.previousElementSibling?.lastElementChild?.dataset?.app ?? null, kind: note.previousElementSibling?.lastElementChild?.classList.contains("signed-row") ? "activity" : "other" })),
            presses: [...pane.querySelectorAll("button:not(.switch-row)")].map((press) => press.textContent.trim()),
        };
    });
const activityRow = (app) => `#settings .signed-row[data-app="${app}"]`;
const backgroundRow = (app) => `#settings .switch-row:not(.signed-row)[data-app="${app}"]`;
/** The switch "Can see your activity" of `app` says `on`, and is drawn so (its track has come to its colour). */
const rowIs = (page, app, on, accent) =>
    until(
        page,
        ([selector, on, accent]) => {
            const row = document.querySelector(selector);
            return Boolean(row) && row.getAttribute("aria-checked") === String(on) && (getComputedStyle(row.querySelector(".switch")).backgroundColor === accent) === on;
        },
        [activityRow(app), on, accent],
    );
/**
 * THE ONE WAIT ON A CLOCK: the thing has been in the page, seen by this walk, for `ms`. (The supervisor takes "on"
 * for a switch only once its row has been in view that long; no fixed pause: the walk goes on the moment it has.)
 */
const inViewFor = (page, selector, ms) =>
    until(
        page,
        ([selector, ms]) => {
            if (!document.querySelector(selector)) return false;
            const since = ((window.walkSaw ??= {})[selector] ??= performance.now());
            return performance.now() - since >= ms;
        },
        [selector, ms],
    );
const lightOf = (colour) => {
    const [r, g, b] = (String(colour ?? "").match(/[\d.]+/g) ?? []).slice(0, 3).map(Number);
    return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
};
/** Home's own line in the list of notices (null: none), and every line of the list by what it is about. */
const noticeNow = (page) =>
    page.evaluate(() => {
        const line = document.getElementById("signed-elsewhere");
        const box = line?.getBoundingClientRect();
        return {
            lines: [...document.querySelectorAll("#bg-notices .bg-notice")].map((one) => one.id || one.dataset.app),
            line: line && {
                what: line.querySelector(".bg-notice-what")?.textContent ?? null,
                facts: line.querySelector(".bg-notice-facts")?.textContent ?? null,
                count: line.dataset.count,
                opens: line.querySelector(".signed-open-app")?.textContent ?? null,
                presses: [...line.querySelectorAll("button")].map((press) => press.id || press.getAttribute("aria-label")),
                top: box.top,
                right: box.right,
                ground: getComputedStyle(line).backgroundColor,
                words: getComputedStyle(line.querySelector(".bg-notice-what")).color,
            },
        };
    });
const noticeIs = (page, count) => until(page, (count) => document.getElementById("signed-elsewhere")?.dataset.count === String(count), count);
const noticeGone = (page) => until(page, () => !document.getElementById("signed-elsewhere"));
/**
 * What Home asked and said of what the person has seen (the page notes it): each time the supervisor was asked what was
 * missed, by when (the page's own ms: `data-missed`); and each call that said the person has seen transactions, with
 * their ids and when (`data-told`).
 */
const missedAsked = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.missed ?? "[]"));
const toldSeen = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.told ?? "[]"));
const toldIs = (page, calls) => until(page, (calls) => JSON.parse(document.documentElement.dataset.told ?? "[]").length >= calls, calls);
/** The person looks at the page (it was told it is hidden: `open`, `hidden`): the page's ms then. */
const looksAt = (page) =>
    page.evaluate(() => {
        window.walkLooked = true;
        document.dispatchEvent(new Event("visibilitychange"));
        return performance.now();
    });
/** What the page shows in front: Home's launcher, Settings, or an open app by its name. */
const inFront = (page) => page.evaluate(() => (document.getElementById("mock-app").hidden ? (document.getElementById("settings").hidden ? "home" : "settings") : document.querySelector("#mock-app-body h1")?.textContent));
/** What was raised on the device, and how often its permission was asked for (the stand-in the walk put in the page). */
const device = (page) => page.evaluate(() => ({ raised: window.walkRaised ?? null, asked: window.walkAsked ?? null }));

const ready = (page) => page.waitForFunction(() => document.documentElement.dataset.ready === "1", null, { timeout: 5000 });
/** A person's browser at the page, at one of its addresses. `notify`: the permission the device's notifications have there (none: the engine's own). */
const open = async (browser, { width, height, scheme = "light", touch = false, reduced = false, fragment = "", tag, notify, hidden = false }) => {
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: 2, hasTouch: touch, isMobile: false, reducedMotion: reduced ? "reduce" : "no-preference" });
    // (A page the person is not looking at: a headless browser has none, so the page is told it is hidden until the walk says it is looked at, `looksAt`.)
    if (hidden)
        await context.addInitScript(() => {
            window.walkLooked = false;
            Object.defineProperty(document, "visibilityState", { configurable: true, get: () => (window.walkLooked ? "visible" : "hidden") });
            Object.defineProperty(document, "hidden", { configurable: true, get: () => !window.walkLooked });
        });
    // (The device's own notification cannot be read from a page: a stand-in takes its place, and keeps what was raised.)
    if (notify)
        await context.addInitScript((permission) => {
            window.walkRaised = [];
            window.walkAsked = 0;
            const standIn = class {
                static permission = permission;
                static requestPermission() {
                    window.walkAsked++;
                    return Promise.resolve(permission);
                }
                constructor(title, options) {
                    window.walkRaised.push({ title, body: options?.body ?? null, tag: options?.tag ?? null });
                }
            };
            Object.defineProperty(window, "Notification", { configurable: true, writable: true, value: standIn });
        }, notify);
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
        picture: async (name) => {
            if (shots) await page.screenshot({ path: path.join(shots, `activity-${tag}-${name}.png`) });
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
// THE LOOK of the sheet in the scheme the device is set to.
// ---------------------------------------------------------------------------------------------------------
async function sheetLook(t) {
    const { page, check, scheme } = t;
    const as = await page.evaluate(() => {
        const of = (selector) => getComputedStyle(document.querySelector(selector));
        return { ground: of("#signed-ask-body").backgroundColor, head: of("#signed-ask > header").backgroundColor, title: of("#signed-ask-title").color, words: of("#signed-ask-asks").color, allow: of("#signed-ask-allow").backgroundColor };
    });
    check(as.ground === LOOK[scheme].ground && as.head === LOOK[scheme].ground && as.allow === LOOK[scheme].accent, `the sheet is in the device's scheme, ${scheme}, and its one filled press is in Home's accent (${as.ground}, ${as.allow})`);
    check(Math.abs(lightOf(as.head) - lightOf(as.title)) > 0.5 && Math.abs(lightOf(as.ground) - lightOf(as.words)) > 0.5, `the title and Home's words stand out from the sheet (${lightOf(as.ground).toFixed(2)} against ${lightOf(as.words).toFixed(2)})`);
    await t.picture(`sheet-${scheme}`);
}

// ---------------------------------------------------------------------------------------------------------
// AN APP'S PAGE READS THE RECORD (1280, a mouse and a keyboard): what the sheet is, what its presses do, what is kept.
// ---------------------------------------------------------------------------------------------------------
async function onePageReads(t) {
    const { page, check, scheme } = t;
    // (The keyboard is somewhere of the person's own before anything asks: the search field.)
    await pressOn(t, "#find", "the search field");
    await t.address("#signed-ask");
    await upIs(page, "activity");
    check((await focusWhere(page)) === "sheet header" && (await dim(page)), `the keyboard is on the sheet's title bar, not on an answer, and for a moment after the question comes up its two answers are drawn dim (${await focusWhere(page)})`);
    const head = await seen(t, "#signed-ask > header", "the question's title bar");
    const place = await page.evaluate(() => {
        const box = (selector) => document.querySelector(selector).getBoundingClientRect();
        return { bar: box("#top").bottom, stage: box("#stage").top, head: box("#signed-ask > header").top, inBar: Boolean(document.querySelector("#top #signed-ask")) };
    });
    check(Boolean(head) && !place.inBar && Math.abs(place.head - place.stage) < 1 && place.head >= place.bar - 1, `the question is a sheet over the stage: its title bar hangs from the bar's lower edge, and nothing of it is in the bar (${Math.round(place.head)} under ${Math.round(place.bar)})`);
    let now = await sheetNow(page);
    check(now.title === TITLE_OF("activity") && now.mark === "A" && Boolean(await seen(t, "#signed-ask header .mark", "the app's mark", false)), `the title bar asks Home's question, naming the app by its account, beside the app's mark (${now.title})`);
    const body = [ASKS(READER), ALL, CHANGE, "Allow", "Not now"];
    /** Where the sheet said this is changed: held against where the switch is found, below. */
    const toldWay = now.leaves[2];
    check(same(now.leaves, body) && now.all === body.join("").replace(/\s+/g, " "), `the body, in its order: Home's three fixed sentences and the two presses, and nothing else: no word of the app's (${JSON.stringify(now.leaves.map((one) => one.slice(0, 24)))})`);
    const filled = now.presses.filter((press) => press.ground !== CLEAR).map((press) => press.says);
    check(same(now.presses.map((press) => press.says), ["×", "Allow", "Not now"]) && same(filled, ["Allow"]), `two answers, "Allow" and "Not now", and one primary press: "Allow" alone is filled (${JSON.stringify(filled)})`);
    await sheetLook(t);

    // ---- the keyboard: Tab stays out of what is under the sheet ----
    const stops = [];
    for (let n = 0; n < 5; n++) {
        await page.keyboard.press(t.tab);
        stops.push(await focusWhere(page));
    }
    check(same(stops.slice(0, 3), ["sheet signed-ask-x", "sheet signed-ask-allow", "sheet signed-ask-not-now"]) && !stops.some((stop) => stop.startsWith("under")), `Tab goes over the sheet's own presses and never to what is under the sheet (${stops.join(", ")})`);

    // ---- a press on the dimmed ground, over an icon of the launcher: nothing ----
    const under = await page.evaluate((selector) => {
        const box = document.querySelector(selector).getBoundingClientRect();
        return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
    }, icon("contacts"));
    await page.mouse.click(under.x, under.y);
    check((await sheetNow(page))?.title === TITLE_OF("activity") && (await reads(page)).length === 0 && (await inFront(page)) === "home", "a press on the dimmed ground beside the sheet does nothing: the sheet stays, the icon under it is not opened, nothing is answered");

    // ---- "Allow" ----
    const drawnWhole = await whole(page);
    await pressOn(t, "#signed-ask-allow", `"Allow"`);
    const went = await gone(page);
    let said = await reads(page);
    check(drawnWhole && went && said.length === 1 && said[0].answer === "allow" && said[0].shown_ms >= HOLD_MS, `pressed once it is drawn whole, "Allow" is taken: the sheet goes, and the supervisor is told to write the line that gives leave, with how long the question was in view (${JSON.stringify(said)})`);
    check((await focusId(page)) === "find", `the sheet gone, the keyboard is back where it was (${await focusId(page)})`);

    // ---- what was kept, in Settings: the app has a switch now, on, where Home's sentence said ----
    await pressOn(t, "#mock-settings", `the mock's "Settings"`);
    await rowIs(page, "activity", true, LOOK[scheme].accent);
    const pane = await paneNow(page);
    const mine = pane.rows.filter((row) => row.kind === "activity");
    check(same(pane.groups, [BACKGROUND_GROUP, GROUP]) && same(mine.map((row) => [row.app, row.name, row.under, row.on]), [["activity", READER, SWITCH, true]]), `in Settings the app has its switch, on, under Home's name for it (${JSON.stringify(mine.map((row) => [row.name, row.under, row.on]))})`);
    const way = await page.evaluate(() => ({ frame: document.querySelector("#here b")?.textContent ?? null, section: document.getElementById("st-title")?.textContent ?? null }));
    check(toldWay === `You can change this at any time in Home / ${way.frame} / ${way.section}.`, `the way the sheet gave is where the switch is (${toldWay} | ${way.frame}, section ${way.section})`);
    await t.picture("settings-after-allow");
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// "NOT NOW", AND CLOSED WITH NOTHING PRESSED: both write a line that says no; the app has a switch, off.
// ---------------------------------------------------------------------------------------------------------
async function saysNo(t) {
    const { page, check, scheme } = t;
    const accent = LOOK[scheme].accent;
    await upIs(page, "activity");
    await pressOn(t, "#signed-ask-not-now", `"Not now", still dim`);
    check((await sheetNow(page))?.title === TITLE_OF("activity") && (await reads(page)).length === 0, `pressed in the moment its answers are dim, "Not now" is not taken: the sheet stays and nothing is answered`);
    await whole(page);
    await pressOn(t, "#signed-ask-not-now", `"Not now"`);
    let said = await reads(page);
    check((await gone(page)) && said.length === 1 && said[0].answer === "deny" && said[0].shown_ms >= HOLD_MS, `"Not now", once it is drawn whole: the sheet goes, and the supervisor is told to write a line that says no (${JSON.stringify(said)})`);
    await pressOn(t, "#mock-settings", `the mock's "Settings"`);
    check(await rowIs(page, "activity", false, accent), "in Settings the app has its switch, off");

    // ---- the ×, at once: a line that says no as well ----
    await t.address("#signed-ask");
    await upIs(page, "activity");
    await pressOn(t, "#signed-ask-x", "the ×, while the answers are still dim");
    said = await reads(page);
    check((await gone(page)) && said.length === 2 && said[1].answer === "deny" && said[1].ask !== said[0].ask, `the × closes the sheet at once, and the supervisor is told to write a line that says no for that question (${JSON.stringify(said[1])})`);

    // ---- Escape, the same ----
    await t.address("#signed-ask");
    await upIs(page, "activity");
    await page.keyboard.press("Escape");
    said = await reads(page);
    check((await gone(page)) && said.length === 3 && said[2].answer === "deny" && (await inFront(page)) === "home", `Escape closes it the same way, and is no key of what is under the sheet (${JSON.stringify(said[2])})`);

    // ---- the page that asked gives up, or nobody answers in the supervisor's time: no line at all ----
    await t.address("#signed-ask");
    await upIs(page, "activity");
    await pressOn(t, "#mock-over", `the mock's "Ends"`);
    const over = await gone(page);
    await pressOn(t, "#mock-settings", `the mock's "Settings"`);
    await until(page, () => Boolean(document.querySelector('#settings .st-pane[data-section="apps"] .st-card')));
    const pane = await paneNow(page);
    check(over && (await reads(page)).length === 3 && same(pane.groups, [BACKGROUND_GROUP]) && !pane.rows.some((row) => row.kind === "activity"), `a question that is over goes: nothing is answered for it, and the app has no line, so no switch (${JSON.stringify(pane.groups)})`);
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// ONE SHEET OF HOME'S AT A TIME, the question that came first.
// ---------------------------------------------------------------------------------------------------------
async function takesTurns(t) {
    const { page, check } = t;
    // ---- an app asked to act in the background first: that sheet is up, and this one waits ----
    await otherIs(page, "Exchange");
    check(same(await sheetsUp(page), ["bg-ask"]), `an app asked to act in the background, then another's page read the record: one sheet is up, the first that came (${(await sheetsUp(page)).join(", ")})`);
    await otherWhole(page);
    await pressOn(t, "#bg-ask-not-now", `the other sheet's "Not now"`);
    const next = await upIs(page, "activity");
    check(next && same(await sheetsUp(page), ["signed-ask"]) && (await dim(page)), "answered, the question that waited comes up, and its moment starts then: its answers are drawn dim");
    await pressOn(t, "#signed-ask-allow", `"Allow", still dim`);
    check((await reads(page)).length === 0 && (await sheetNow(page)) !== null, "pressed in that moment it is not taken, though the question had waited longer than the moment");
    await whole(page);
    await pressOn(t, "#signed-ask-allow", `"Allow"`);
    const said = await reads(page);
    check((await gone(page)) && said.length === 1 && said[0].answer === "allow" && said[0].shown_ms >= HOLD_MS, `once drawn whole it is (${JSON.stringify(said)})`);

    // ---- this question is up first: an app that asks to act in the background waits ----
    await t.address("#signed-ask");
    await upIs(page, "activity");
    await pressOn(t, "#mock-ask", `the mock's "Ask"`);
    await seen(t, "#signed-ask-x", "the ×");
    check(same(await sheetsUp(page), ["signed-ask"]), `an app asks to act in the background while this question is up: this sheet stays, and that one waits (${(await sheetsUp(page)).join(", ")})`);
    await pressOn(t, "#signed-ask-x", "the ×");
    check((await otherIs(page, "Exchange")) && same(await sheetsUp(page), ["bg-ask"]), "closed, the sheet that waited comes up");
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// THE LONGEST ACCOUNT AND A LONG NAME, AT 390: the sheet, and then the row in Settings.
// ---------------------------------------------------------------------------------------------------------
async function longAt390(t) {
    const { page, check, scheme } = t;
    await upIs(page, LONG_ACCOUNT);
    const now = await sheetNow(page);
    check(now.title === TITLE_OF(LONG_ACCOUNT) && now.leaves[0] === ASKS(LONG_READER), `the title has the whole account, and Home's sentence the app as Home names it: its account first, then what its listing calls it (${now.leaves[0]?.slice(0, 70)})`);
    const fits = await page.evaluate(() => {
        const cut = (selector) => {
            const node = document.querySelector(selector);
            return node.scrollWidth > node.clientWidth + 1;
        };
        const sheet = document.getElementById("signed-ask-body").getBoundingClientRect();
        return { sideways: document.documentElement.scrollWidth > innerWidth, cut: ["#signed-ask-title", "#signed-ask-asks", "#signed-ask-body"].filter(cut), foot: sheet.bottom, stage: document.getElementById("stage").getBoundingClientRect().bottom, wide: sheet.width, window: innerWidth };
    });
    check(!fits.sideways && fits.cut.length === 0 && fits.foot <= fits.stage + 0.5, `nothing is pushed out of the window or cut: the title and the sentence run over as many lines as they need (${JSON.stringify(fits)})`);
    check(Math.abs(fits.wide - fits.window) < 1, `at 390 the sheet is as wide as the window (${fits.wide} of ${fits.window})`);
    const x = await seen(t, "#signed-ask-x", "the ×");
    const allow = await seen(t, "#signed-ask-allow", `"Allow"`);
    const not = await seen(t, "#signed-ask-not-now", `"Not now"`);
    const tall = now.presses.map((press) => Math.round(press.tall));
    check(Boolean(x && allow && not) && tall.every((height) => height >= 44) && now.presses[1].top === now.presses[2].top, `the ×, "Allow" and "Not now" are whole in sight, the two answers side by side, each at least 44 points tall (${tall.join(", ")})`);
    await sheetLook(t);

    await whole(page);
    await pressOn(t, "#signed-ask-allow", `"Allow"`);
    await gone(page);
    await pressOn(t, "#mock-settings", `the mock's "Settings"`);
    await rowIs(page, LONG_ACCOUNT, true, LOOK[scheme].accent);
    const row = activityRow(LONG_ACCOUNT);
    const mine = (await paneNow(page)).rows.find((one) => one.app === LONG_ACCOUNT);
    const sideways = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth || document.getElementById("stage").scrollWidth > document.getElementById("stage").clientWidth + 1);
    const cut = await page.evaluate((selector) => {
        const words = document.querySelector(`${selector} > div`);
        return !words || words.scrollWidth > words.clientWidth + 1;
    }, row);
    const knob = await seen(t, `${row} .switch`, "the switch of the app with the long name", false);
    check(mine?.name === LONG_READER && mine.under === SWITCH && Boolean(knob) && !sideways && !cut, "in Settings at 390 the long name is whole in its row, and the switch beside it is whole in sight");
    await t.picture("settings-long");
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// THE LINE COULD NOT BE WRITTEN (the supervisor refuses: this browser keeps nothing): the sheet says so, one press.
// ---------------------------------------------------------------------------------------------------------
async function nothingKept(t) {
    const { page, check, scheme } = t;
    await upIs(page, "activity");
    await whole(page);
    await pressOn(t, "#signed-ask-allow", `"Allow"`);
    const said = await until(page, () => Boolean(document.getElementById("signed-ask-refused")));
    const now = await sheetNow(page);
    check(said && now?.title === TITLE_OF("activity") && same(now.leaves, [`${NOT_KEPT(READER)} ${KEEPS_NOTHING}`, "Close"]), `"Allow" could not be kept: the sheet stays and says, in Home's own words, that nothing was changed for the app and why (${JSON.stringify(now?.leaves)})`);
    check(Boolean(await seen(t, "#signed-ask-refused", "Home's sentence", false)) && (await page.evaluate(() => document.getElementById("signed-ask-refused")?.getAttribute("role"))) === "alert", "the sentence is in sight, and is announced");
    const presses = now?.presses ?? [];
    const filled = presses.filter((press) => press.ground !== CLEAR).map((press) => press.says);
    check(same(presses.map((press) => press.says), ["×", "Close"]) && same(filled, ["Close"]), `one press, "Close" (and the ×): no "Allow" is left to press again (${JSON.stringify(presses.map((press) => press.says))})`);
    const look = await page.evaluate(() => {
        const of = (selector) => (document.querySelector(selector) ? getComputedStyle(document.querySelector(selector)) : {});
        return { ground: of("#signed-ask-body").backgroundColor, words: of("#signed-ask-refused").color, close: Number(of("#signed-ask-done").opacity) };
    });
    check(look.ground === LOOK[scheme].ground && Math.abs(lightOf(look.ground) - lightOf(look.words)) > 0.5 && look.close === 1, `in the device's scheme, ${scheme}: the sentence stands out from the sheet, and "Close" is drawn whole at once (${look.ground}, ${look.words})`);
    check((await focusWhere(page)) === "sheet header", `the keyboard is on the sheet's title bar (${await focusWhere(page)})`);
    await t.picture(`refused-${scheme}`);
    await pressOn(t, "#signed-ask-done", `"Close"`);
    const told = await reads(page);
    check((await gone(page)) && told.length === 1 && told[0].answer === "allow", `"Close" takes the sheet down, and nothing more is told to the supervisor (${JSON.stringify(told)})`);
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// SETTINGS, AS THE ADDRESS OPENS IT: an app with both switches, an app with only this one.
// ---------------------------------------------------------------------------------------------------------
async function settings(t) {
    const { page, check, scheme } = t;
    const accent = LOOK[scheme].accent;
    await rowIs(page, "activity", true, accent);
    // (From here on this walk has seen Mail's switch: how long it has been in view is counted from now, below.)
    await inViewFor(page, activityRow("mail"), 0);
    let pane = await paneNow(page);
    const order = pane.rows.map((row) => `${row.kind} ${row.app}`);
    check(same(pane.groups, [BACKGROUND_GROUP, GROUP]) && same(order, ["background mail", "activity mail", "background psitube", "background tokens", "activity activity"]), `every app that has a line has the switch, and no other app: under its other switch where it has both, in a row of its own under Home's name for it where it has only this one (${order.join(", ")})`);
    const beside = pane.rows[1] ?? {};
    const alone = pane.rows[4] ?? {};
    check(beside.frame === pane.rows[0].frame && beside.name === SWITCH && beside.mark === null && beside.on && beside.track === accent, `under Mail's other switch, in the same frame: the switch's words, no second mark, on (${JSON.stringify([beside.name, beside.mark, beside.on])})`);
    check(alone.frame !== beside.frame && alone.name === READER && alone.under === SWITCH && alone.mark === "A" && alone.on && alone.track === accent, `an app with only this switch: its mark, its name as Home names it, the switch's words under it, on (${JSON.stringify([alone.name, alone.under, alone.mark, alone.on])})`);
    check(same([beside.role, beside.label, alone.role, alone.label], ["switch", `@mail: ${SWITCH}`, "switch", `${READER}: ${SWITCH}`]), `each is a switch named for its app to whoever cannot see the rows (${beside.label} | ${alone.label})`);
    const whole = [];
    for (const row of [activityRow("mail"), activityRow("activity"), backgroundRow("mail")]) whole.push(Boolean(await seen(t, row, `the row ${row}`, false)));
    check(whole.every(Boolean), `Mail's two switches and the other app's switch are each whole in the window: nothing of a row is pushed out of it (${whole.join(", ")})`);
    await t.picture(`settings-${scheme}`);

    // ---- off: asked of the supervisor, and shown when its list says so; the app's other switch is not touched ----
    await pressOn(t, activityRow("mail"), `Mail's "${SWITCH}"`);
    const off = await rowIs(page, "mail", false, accent);
    let said = await reads(page);
    pane = await paneNow(page);
    check(off && said.length === 1 && same([said[0].app, said[0].allowed], ["mail", false]) && pane.rows[0]?.on && (await sent(page)).length === 0, `one press on a switch that is on: the supervisor is asked for the line that says no, the switch shows it, and the app's other switch is as it was (${JSON.stringify(said)})`);

    // ---- on again, once the row has been in view for the supervisor's moment (since this walk first saw it: not since the list last changed) ----
    await inViewFor(page, activityRow("mail"), HOLD_MS);
    await pressOn(t, activityRow("mail"), `Mail's "${SWITCH}", again`);
    const on = await rowIs(page, "mail", true, accent);
    said = await reads(page);
    check(on && said.length === 2 && same([said[1].app, said[1].allowed], ["mail", true]) && said[1].shown_ms >= HOLD_MS, `pressed again: asked for the line that gives leave, with how long the row had been in view, and it is on (${JSON.stringify(said[1])})`);

    // ---- by the keyboard: from an app's other switch, Tab is on this one; Space turns it; the keyboard stays ----
    await pressOn(t, "#st-title", "the section's title");
    await page.keyboard.press(t.tab);
    await page.keyboard.press(t.tab);
    await page.keyboard.press("Space");
    const turned = await rowIs(page, "mail", false, accent);
    const keys = await page.evaluate(() => [document.activeElement?.dataset?.do ?? null, document.activeElement?.dataset?.app ?? null]);
    said = await reads(page);
    check(turned && same(keys, ["signed", "mail"]) && said.length === 3, `by the keyboard: from the section's title Tab is on Mail's other switch, Tab again on this one; Space turns it, and the keyboard stays on it (${keys.join(" ")})`);
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// SETTINGS, WHERE NOTHING CHANGED: a switch that cannot be turned, one pressed too soon, a list that cannot be read.
// ---------------------------------------------------------------------------------------------------------
async function settingsRefused(t) {
    const { page, check, scheme } = t;
    const accent = LOOK[scheme].accent;
    await rowIs(page, "activity", true, accent);
    await pressOn(t, activityRow("activity"), `the app's "${SWITCH}"`);
    await until(page, () => Boolean(document.getElementById("signed-refused")));
    let pane = await paneNow(page);
    check(same(pane.said, [{ id: "signed-refused", says: `${NOT_KEPT(READER)} ${KEEPS_NOTHING}`, after: "activity", kind: "activity" }]), `a switch that could not be turned: Home says so under that app's row and under no other, announced (${JSON.stringify(pane.said)})`);
    check(Boolean(await seen(t, "#signed-refused", "Home's sentence under the row", false)) && (await rowIs(page, "activity", true, accent)) && pane.rows.length === 5, "the sentence is in sight, the switch is as it was, on, and every switch is still there");
    await t.picture(`switch-refused-${scheme}`);
    // (And the switch under an app's other switch: the sentence stands under it, not under the other.)
    await pressOn(t, activityRow("mail"), `Mail's "${SWITCH}"`);
    await until(page, () => document.getElementById("signed-refused")?.textContent.includes("@mail"));
    pane = await paneNow(page);
    check(same(pane.said, [{ id: "signed-refused", says: `${NOT_KEPT("@mail")} ${KEEPS_NOTHING}`, after: "mail", kind: "activity" }]), `refused for an app that has both switches: said under this switch, of that app, and the earlier sentence is gone (${JSON.stringify(pane.said)})`);

    // ---- pressed too soon after it appeared: Home's own sentence for a switch ----
    await t.address("#settings/apps/activity-soon");
    await rowIs(page, "activity", true, accent);
    await pressOn(t, activityRow("activity"), `the app's "${SWITCH}"`);
    await until(page, () => Boolean(document.getElementById("signed-refused")));
    pane = await paneNow(page);
    check(pane.said[0]?.says === `${NOT_KEPT(READER)} ${SWITCH_TOO_SOON}`, `refused as too soon: Home says that of a switch, and to press again (${pane.said[0]?.says})`);

    // ---- the app's OTHER switch could not be turned: Home's sentence for that stands under it, and ends the frame; this switch, in the frame after, says whose it is ----
    await t.address("#settings/apps/activity-other");
    await rowIs(page, "activity", true, accent);
    await pressOn(t, backgroundRow("mail"), `Mail's "${BACKGROUND_GROUP}"`);
    await until(page, () => Boolean(document.getElementById("bg-refused")));
    pane = await paneNow(page);
    const split = pane.rows.find((row) => row.kind === "activity" && row.app === "mail");
    check(
        same(pane.said.map((note) => [note.id, note.after, note.kind]), [["bg-refused", "mail", "other"]]) && split?.frame === pane.rows[0].frame + 1 && same([split.name, split.under, split.mark], ["@mail", SWITCH, "M"]),
        `an app's other switch could not be turned: Home's sentence for that stands under that switch, and this one, in the frame after it, says whose it is with the app's mark and name (${JSON.stringify([split?.name, split?.under, split?.mark])})`,
    );
    await seen(t, activityRow("mail"), "the app's switch in the frame after");
    await t.picture(`other-refused-${scheme}`);

    // ---- the list cannot be read: said under Home's name for it, with the press that reads it again ----
    await t.address("#settings/apps/activity-failed");
    const failed = await until(page, () => Boolean(document.getElementById("signed-failed")));
    pane = await paneNow(page);
    check(failed && same(pane.groups, [BACKGROUND_GROUP, GROUP]) && same(pane.said.map((note) => note.says), [`${NOT_READ} ${KEEPS_NOTHING}`]) && !pane.rows.some((row) => row.kind === "activity") && same(pane.presses, ["Try again"]), `the list could not be read: under Home's name for it Home says so, no such switch is drawn, and the one press is "Try again" (${JSON.stringify(pane.said)})`);
    check(Boolean(await seen(t, "#signed-failed", "Home's sentence", false)) && pane.rows.filter((row) => row.kind === "background").length === 3, "the sentence is in sight, and the other switches are as they were");
    await t.picture(`list-failed-${scheme}`);
    await pressOn(t, "#signed-again", `"Try again"`);
    await rowIs(page, "activity", true, accent);
    pane = await paneNow(page);
    check(pane.rows.filter((row) => row.kind === "activity").length === 2 && pane.said.length === 0 && pane.presses.length === 0, `"Try again" reads it again: the two switches are there, and the sentence and its press are gone`);
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// THE NOTICE: a transaction was applied as the account that this browser did not send.
// ---------------------------------------------------------------------------------------------------------
async function oneElsewhere(t) {
    const { page, check, scheme } = t;
    await noticeIs(page, 1);
    let now = await noticeNow(page);
    const when = await page.evaluate(() => document.querySelector("#signed-elsewhere .bg-notice-facts")?.textContent ?? "");
    check(same(now.lines, ["signed-elsewhere"]) && now.line?.what === ELSEWHERE(1) && /\d/.test(when), `Home's notice says so at once, in Home's own sentence with the account, and when it was heard of (${now.line?.what} | ${when})`);
    const place = await page.evaluate(() => ({ bar: document.getElementById("top").getBoundingClientRect().bottom, stage: document.getElementById("stage").getBoundingClientRect(), inBar: Boolean(document.querySelector("#top #bg-notices")), keys: document.activeElement?.closest("#bg-notices") ? "in the notice" : "elsewhere" }));
    const whole = await seen(t, "#signed-elsewhere", "the notice", false);
    check(Boolean(whole) && !place.inBar && now.line?.top >= place.bar && now.line.top < place.bar + 40 && now.line.right <= place.stage.right && place.keys === "elsewhere", `the notice hangs under the bar and covers nothing of it, and the keyboard is not taken to it (${Math.round(now.line?.top)} under ${Math.round(place.bar)}, the keyboard ${place.keys})`);
    check(now.line?.ground === LOOK[scheme].ground && Math.abs(lightOf(now.line.ground) - lightOf(now.line.words)) > 0.5, `in the device's scheme, ${scheme}, its words standing out from it (${now.line?.ground})`);
    check(now.line?.opens === `Open ${READER}` && same(now.line.presses, ["signed-elsewhere-open", "Close"]), `two apps may read the record: the line is the press that opens the one whose leave is newest, named by its account (${now.line?.opens})`);
    await t.picture(`notice-${scheme}`);
    check(same(await device(page), { raised: [], asked: 0 }), `the device's own notifications were not allowed to Home before: none is raised, and the permission is not asked for (${JSON.stringify(await device(page))})`);

    // ---- one press on the line: the app opens in Home, and the line is gone ----
    await pressOn(t, "#signed-elsewhere-open", "the notice");
    check((await noticeGone(page)) && (await inFront(page)) === "Activity", `one press on the notice opens that app in Home, and the notice goes (${await inFront(page)})`);

    // ---- with an app's own notice: Home's line is first; its × closes it alone ----
    await t.address("#signed-elsewhere");
    await noticeIs(page, 1);
    await pressOn(t, "#mock-acts", `the mock's "Acts"`);
    await until(page, () => document.querySelectorAll("#bg-notices .bg-notice").length === 2);
    now = await noticeNow(page);
    check(same(now.lines, ["signed-elsewhere", "mail"]), `an app submits in the background meanwhile: its notice stands under Home's own line (${now.lines.join(", ")})`);
    await pressOn(t, "#signed-elsewhere > .ask-x", "the × of Home's line");
    now = await noticeNow(page);
    check((await noticeGone(page)) && same(now.lines, ["mail"]) && (await inFront(page)) === "home", "the × closes Home's line and nothing else: the app's notice stays, and nothing is opened");
    noErrors(t);
}

async function manyElsewhere(t) {
    const { page, check, scheme } = t;
    const three = await noticeIs(page, 3);
    const now = await noticeNow(page);
    check(three && same(now.lines, ["signed-elsewhere"]) && now.line?.what === ELSEWHERE(3), `three were applied, one of them told twice, and one more as another account: one line, with the count of this account's, each counted once (${now.line?.what})`);
    const sideways = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth);
    const whole = await seen(t, "#signed-elsewhere", "the notice", false);
    const press = await seen(t, "#signed-elsewhere-open", "the notice's press");
    const x = await seen(t, "#signed-elsewhere > .ask-x", "the notice's ×");
    const tall = await page.evaluate(() => ["#signed-elsewhere-open", "#signed-elsewhere > .ask-x"].map((selector) => Math.round(document.querySelector(selector).getBoundingClientRect().height)));
    check(Boolean(whole && press && x) && !sideways && tall.every((height) => height >= 44), `at 390 the line is whole in the window, and its press and its × are each at least 44 points tall (${tall.join(", ")})`);
    check(now.line?.ground === LOOK[scheme].ground && Math.abs(lightOf(now.line.ground) - lightOf(now.line.words)) > 0.5, `in the device's scheme, ${scheme} (${now.line?.ground})`);
    await t.picture(`notice-many-${scheme}`);
    const raised = await device(page);
    check(same(raised, { raised: [1, 2, 3].map((count) => ({ title: "Home", body: ELSEWHERE(count), tag: `signed-elsewhere ${ME}` })), asked: 0 }), `the device's own notifications were allowed to Home before: each count is raised there too, in the same sentence, one notification for the account; the permission is never asked for (${JSON.stringify(raised.raised?.map((one) => one.body.slice(0, 16)))}, asked ${raised.asked})`);
    noErrors(t);
}

async function nobodyReads(t) {
    const { page, check } = t;
    await noticeIs(page, 1);
    const now = await noticeNow(page);
    check(now.line?.what === ELSEWHERE(1) && now.line.opens === null && same(now.line.presses, ["Close"]), `no app may read the record: the notice is words and its × only (${JSON.stringify(now.line?.presses)})`);
    const words = await seen(t, "#signed-elsewhere .bg-notice-what", "the notice's words", false);
    await page.mouse.click(words.x, words.y);
    check((await noticeNow(page)).line !== null && (await inFront(page)) === "home", "a press on its words does nothing: nothing opens, and the line stays");
    await pressOn(t, "#signed-elsewhere > .ask-x", "the ×");
    check(await noticeGone(page), "the × closes it");
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// WHOSE IT WAS: an account of any length the chain takes; and, in a role, the role's account in a line of its own.
// ---------------------------------------------------------------------------------------------------------
/** The lines of Home's own in the list of notices, top to bottom: each one's id, its sentence, its count, where it stands and its presses. */
const ownLines = (page) =>
    page.evaluate(() =>
        [...document.querySelectorAll("#bg-notices .signed-notice")].map((line) => ({
            id: line.id,
            what: line.querySelector(".bg-notice-what")?.textContent ?? null,
            count: line.dataset.count,
            top: line.getBoundingClientRect().top,
            bottom: line.getBoundingClientRect().bottom,
            presses: [...line.querySelectorAll("button")].map((press) => press.id || press.getAttribute("aria-label")),
        })),
    );

async function longAccount(t) {
    const { page, check } = t;
    const up = await noticeIs(page, 1);
    const now = await noticeNow(page);
    const who = await page.evaluate(() => document.querySelector("#me .acct")?.textContent ?? null);
    check(
        up && LONG_PERSON.length === 24 && who === `@${LONG_PERSON}` && same(now.lines, ["signed-elsewhere"]) && now.line?.what === AS(LONG_PERSON, 1),
        `signed in as an account whose name is 24 characters, the longest the chain takes: a transaction applied as it that this browser did not send has Home's line, with the name whole (${who} | ${now.line?.what})`,
    );
    const whole = await seen(t, "#signed-elsewhere", "the notice", false);
    const press = await seen(t, "#signed-elsewhere-open", "the notice's press");
    const x = await seen(t, "#signed-elsewhere > .ask-x", "the notice's ×");
    const fits = await page.evaluate(() => {
        const words = document.querySelector("#signed-elsewhere .bg-notice-what");
        const [line, box] = [document.getElementById("signed-elsewhere").getBoundingClientRect(), words.getBoundingClientRect()];
        return { sideways: document.documentElement.scrollWidth > innerWidth, cut: words.scrollWidth > words.clientWidth + 1, inside: box.left >= line.left && box.right <= line.right, tall: ["#signed-elsewhere-open", "#signed-elsewhere > .ask-x"].map((selector) => Math.round(document.querySelector(selector).getBoundingClientRect().height)) };
    });
    check(Boolean(whole && press && x) && !fits.sideways && !fits.cut && fits.inside && fits.tall.every((height) => height >= 44), `at 390 the line is whole in the window with that name in it: nothing of the sentence is cut or runs out of the line, the page does not scroll sideways, and the press and the × are each at least 44 points tall (${JSON.stringify(fits)})`);
    await t.picture("notice-long-account");
    const said = await toldIs(page, 1);
    const told = await toldSeen(page);
    check(said && same(told.map((call) => call.ids), [[ELSEWHERE_ID(1)]]), `in view for Home's moment, the supervisor is told the person has seen that transaction (${told.length} call(s))`);
    await pressOn(t, "#signed-elsewhere > .ask-x", "the ×");
    check(await noticeGone(page), "the × closes it");
    noErrors(t);
}

async function inRole(t) {
    const { page, check, scheme } = t;
    await until(page, () => document.querySelectorAll("#bg-notices .signed-notice").length === 2);
    let lines = await ownLines(page);
    check(
        same(lines.map((line) => [line.id, line.what]), [
            ["signed-elsewhere", AS(ME, 1)],
            ["signed-elsewhere-role", AS(ROLE, 2)],
        ]) && lines[1]?.top >= lines[0]?.bottom - 1,
        `the person acts in a role; one was applied as them, two as the role's account and one as an account that is neither: Home's line for the person, and under it a line of the role's own, which says the role's account and counts only its two (${lines.map((line) => line.what).join(" | ")})`,
    );
    const whole = [await seen(t, "#signed-elsewhere", "the person's line", false), await seen(t, "#signed-elsewhere-role", "the role's line", false), await seen(t, "#signed-elsewhere-role-open", "the role's line's press"), await seen(t, "#signed-elsewhere-role > .ask-x", "the role's line's ×")];
    const look = await page.evaluate(() => {
        const line = document.getElementById("signed-elsewhere-role");
        return line && { ground: getComputedStyle(line).backgroundColor, words: getComputedStyle(line.querySelector(".bg-notice-what")).color };
    });
    check(whole.every(Boolean) && same(lines[1]?.presses, ["signed-elsewhere-role-open", "Close"]) && look?.ground === LOOK[scheme].ground && Math.abs(lightOf(look.ground) - lightOf(look.words)) > 0.5, `both lines are whole in the window, the role's with a press and a × of its own, in the device's scheme, ${scheme} (${JSON.stringify(lines[1]?.presses)}, ${look?.ground})`);
    await t.picture(`notice-role-${scheme}`);
    // ---- in view for Home's moment: the supervisor is told of each line's own, and was asked what was missed once ----
    const said = await toldIs(page, 2);
    const [told, asked] = [await toldSeen(page), await missedAsked(page)];
    const calls = told.map((call) => call.ids.join()).sort();
    check(said && same(calls, [ELSEWHERE_ID(1), [ELSEWHERE_ID(2), ELSEWHERE_ID(3)].join()].sort()) && asked.length === 1, `in view for Home's moment, the supervisor is told the person has seen each line's transactions, a call for each line; what was missed was asked for once, for the person, and the role asked nothing (${told.length} call(s), asked ${asked.length} time(s))`);
    // ---- the × of the role's line closes it alone ----
    await pressOn(t, "#signed-elsewhere-role > .ask-x", "the × of the role's line");
    await until(page, () => !document.getElementById("signed-elsewhere-role"));
    lines = await ownLines(page);
    check(same(lines.map((line) => [line.id, line.what]), [["signed-elsewhere", AS(ME, 1)]]) && (await inFront(page)) === "home", `the × of the role's line closes that line and nothing else: the person's stays, and nothing is opened (${lines.map((line) => line.id).join(", ")})`);
    // ---- THE ROLE IS LEFT WHILE HOME IS OPEN: its line goes; the person's is the same line, and nothing is asked anew ----
    await t.address("#signed-elsewhere-role");
    await until(page, () => document.querySelectorAll("#bg-notices .signed-notice").length === 2);
    await toldIs(page, 2);
    const before = { lines: (await ownLines(page)).map((line) => line.id), asked: (await missedAsked(page)).length, told: (await toldSeen(page)).length };
    await page.goto(`${address}#signed-elsewhere-role-left`);
    const left = await until(page, () => !document.getElementById("signed-elsewhere-role"));
    lines = await ownLines(page);
    const after = { asked: (await missedAsked(page)).length, told: (await toldSeen(page)).length };
    check(
        left && same(before, { lines: ["signed-elsewhere", "signed-elsewhere-role"], asked: 1, told: 2 }) && same(lines.map((line) => [line.id, line.what]), [["signed-elsewhere", AS(ME, 1)]]) && same(after, { asked: 1, told: 2 }),
        `the person leaves the role while Home is open: the role's line goes, the person's stays as it was, and the supervisor is asked and told nothing anew (${before.lines.join(", ")} → ${lines.map((line) => line.id).join(", ")}; asked ${after.asked}, said ${after.told})`,
    );
    // ---- the × of the person's line closes it alone: the role's line stands by itself ----
    await t.address("#signed-elsewhere-role");
    await until(page, () => document.querySelectorAll("#bg-notices .signed-notice").length === 2);
    await pressOn(t, "#signed-elsewhere > .ask-x", "the × of the person's line");
    await until(page, () => !document.getElementById("signed-elsewhere"));
    lines = await ownLines(page);
    const alone = await seen(t, "#signed-elsewhere-role", "the role's line", false);
    check(same(lines.map((line) => [line.id, line.what]), [["signed-elsewhere-role", AS(ROLE, 2)]]) && Boolean(alone), `the × of the person's line closes that line and nothing else: the role's line stays, alone in the list, whole in the window (${lines.map((line) => line.id).join(", ")})`);
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// HOME IS OPENED AFTER TRANSACTIONS WERE APPLIED WHILE IT WAS CLOSED: the same line, and what the supervisor is told
// the person has seen.
// ---------------------------------------------------------------------------------------------------------
async function oneMissed(t) {
    const { page, check, scheme } = t;
    await noticeIs(page, 1);
    let now = await noticeNow(page);
    const day = await page.evaluate(() => new Date(Date.now() - 3 * 24 * 60 * 60 * 1000 - 60_000).toLocaleDateString([], { day: "numeric", month: "short" }));
    check(
        same(now.lines, ["signed-elsewhere"]) && now.line?.what === ELSEWHERE(1) && now.line.facts?.startsWith(`${day}, `) && /\d/.test(now.line.facts.slice(day.length)) && now.line.opens === `Open ${READER}`,
        `Home is opened after a transaction was applied while it was closed, three days ago: Home's line says so in the sentence for one, with the day and the time it was heard of, and is the press that opens the app that may read the record (${now.line?.what} | ${now.line?.facts})`,
    );
    // ---- THE CLOCK: the line is drawn for longer than Home's moment, in a page the person is not looking at ----
    await inViewFor(page, "#signed-elsewhere", HOLD_MS + 300);
    let [asked, told, raised] = [await missedAsked(page), await toldSeen(page), await device(page)];
    check(same(raised, { raised: [{ title: "Home", body: ELSEWHERE(1), tag: `signed-elsewhere ${ME}` }], asked: 0 }), `the device's own notifications were allowed to Home before: what was missed is raised there too, once, in the same sentence (${JSON.stringify(raised.raised?.map((one) => one.body))})`);
    check(asked.length === 1 && told.length === 0, `the page is not the one the person is looking at: the supervisor is not told they have seen the line, however long it is drawn and though the device raised it (asked what was missed ${asked.length} time(s), said ${told.length})`);
    // ---- the person looks at the page ----
    const looked = await looksAt(page);
    const said = await toldIs(page, 1);
    told = await toldSeen(page);
    check(said && same(told.map((call) => call.ids), [[MISSED_ID(1)]]) && told[0].at - looked >= HOLD_MS - 2, `the person looks at the page: when the line has been in view for Home's moment, and not before, the supervisor is told they have seen that transaction, by its id (${Math.round(told[0]?.at - looked)} ms after they looked)`);
    now = await noticeNow(page);
    check(same(now.lines, ["signed-elsewhere"]) && now.line?.what === ELSEWHERE(1), `told so, the line stays as it was (${now.line?.what})`);
    await t.picture(`missed-${scheme}`);
    // ---- one press on the line: as before, the app that may read the record opens ----
    await pressOn(t, "#signed-elsewhere-open", "the notice");
    const opened = (await noticeGone(page)) && (await inFront(page)) === "Activity";
    [asked, told] = [await missedAsked(page), await toldSeen(page)];
    check(opened && told.length === 1 && asked.length === 1, `one press on the line opens that app in Home, and the line goes; the supervisor is not told a second time of what it was told, and what was missed is not asked for again (said ${told.length}, asked ${asked.length})`);
    noErrors(t);
}

async function manyMissed(t) {
    const { page, check } = t;
    const ids = [1, 2, 3, 4].map(MISSED_ID);
    /** Whether what was said came before the line could have been in view for Home's moment: at the press, then, and not by the wait. */
    const how = (told, asked) => (told[0]?.at - asked[0] < HOLD_MS ? `at the press: ${told[0].at - asked[0]} ms after Home asked what was missed` : `this walk pressed too late to show that it is at the press: ${told[0]?.at - asked[0]} ms after Home asked`);
    const four = await noticeIs(page, 4);
    const now = await noticeNow(page);
    // ---- the ×, pressed at once ----
    await pressOn(t, "#signed-elsewhere > .ask-x", "the × of Home's line");
    const went = await noticeGone(page);
    let [asked, told] = [await missedAsked(page), await toldSeen(page)];
    const raised = await device(page);
    check(four && same(now.lines, ["signed-elsewhere"]) && now.line?.what === ELSEWHERE(4), `three were applied while Home was closed, and two are told of now, one of them one of the three: one line, each counted once (${now.line?.what})`);
    check(same(raised.raised?.map((one) => one.body), [ELSEWHERE(1), ELSEWHERE(2), ELSEWHERE(4)]), `on the device: the two that are told of now as each comes, then what was missed in one sentence for the line's count (${JSON.stringify(raised.raised?.map((one) => one.body.slice(0, 16)))})`);
    check(went && same(told.flatMap((call) => call.ids).sort(), ids) && asked.length === 1, `the × closes the line and says to the supervisor that the person has seen what it counted: the four ids, each once (${told.length} call(s), ${how(told, asked)})`);
    // ---- opened anew: a press on the line, at once ----
    await t.address("#signed-missed-many");
    await noticeIs(page, 4);
    await pressOn(t, "#signed-elsewhere-open", "the notice");
    const opened = (await noticeGone(page)) && (await inFront(page)) === "Activity";
    [asked, told] = [await missedAsked(page), await toldSeen(page)];
    check(opened && same(told.flatMap((call) => call.ids).sort(), ids) && asked.length === 1, `opened anew, a press on the line opens the app that may read the record and says the same to the supervisor: the four ids, each once (${told.length} call(s), ${how(told, asked)})`);
    noErrors(t);
}

async function moreMissed(t) {
    const { page, check, scheme } = t;
    const all = await noticeIs(page, 70);
    let now = await noticeNow(page);
    check(all && same(now.lines, ["signed-elsewhere"]) && now.line?.what === MORE_THAN_LISTED, `more were applied while Home was closed than the supervisor lists, and twenty are told of now: one line, which says more than 50 (${now.line?.what})`);
    const whole = await seen(t, "#signed-elsewhere", "the notice", false);
    check(Boolean(whole) && now.line?.ground === LOOK[scheme].ground && Math.abs(lightOf(now.line.ground) - lightOf(now.line.words)) > 0.5, `the line is whole in the window, in the device's scheme, ${scheme} (${now.line?.ground})`);
    const twice = await toldIs(page, 2);
    const told = await toldSeen(page);
    const said = told.flatMap((call) => call.ids);
    const counted = [...Array.from({ length: 50 }, (_, i) => i + 1), ...Array.from({ length: 20 }, (_, i) => 121 + i)].map(MISSED_ID).sort();
    check(twice && same(told.map((call) => call.ids.length), [64, 6]) && same([...said].sort(), counted), `in view for Home's moment: the supervisor is told the person has seen the seventy the line counts, 64 ids a call at the most, each id once (${told.map((call) => call.ids.length).join(" + ")})`);
    now = await noticeNow(page);
    check(now.line?.what === MORE_THAN_LISTED && now.line.count === "70", `told so, the line still says more than 50 (${now.line?.what})`);
    await t.picture(`missed-more-${scheme}`);
    await pressOn(t, "#signed-elsewhere > .ask-x", "the ×");
    const went = await noticeGone(page);
    const [calls, asked] = [(await toldSeen(page)).length, (await missedAsked(page)).length];
    check(went && calls === 2 && asked === 1, `the × closes it: nothing is said to the supervisor that was said before, and what was missed was asked for once (said ${calls}, asked ${asked})`);
    noErrors(t);
}

async function missedUnderSheet(t) {
    const { page, check } = t;
    await upIs(page, "explorer");
    const one = await noticeIs(page, 1);
    // ---- THE CLOCK: the line is drawn for longer than Home's moment, under Home's question ----
    await inViewFor(page, "#signed-elsewhere", HOLD_MS + 300);
    let told = await toldSeen(page);
    check(one && told.length === 0 && same(await sheetsUp(page), ["signed-ask"]), `an app's page reads the record while the line of what was applied while Home was closed is up: under Home's question the line is not in view, and the supervisor is not told the person has seen it, however long (said ${told.length})`);
    await whole(page);
    const pressed = await page.evaluate(() => performance.now());
    await pressOn(t, "#signed-ask-not-now", `"Not now"`);
    await gone(page);
    const said = await toldIs(page, 1);
    told = await toldSeen(page);
    check(said && same(told.map((call) => call.ids), [[MISSED_ID(1)]]) && told[0].at - pressed >= HOLD_MS - 2, `the question answered and gone, the line is in view: the supervisor is told once it has been for Home's moment (${Math.round(told[0]?.at - pressed)} ms after the press)`);
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// SETTINGS UNDER A SUPERVISOR THAT HAS NO LEAVE TO GIVE (its frame names no such call).
// ---------------------------------------------------------------------------------------------------------
async function settingsAbsent(t) {
    const { page, check, scheme } = t;
    await until(page, (selector) => Boolean(document.querySelector(selector)), backgroundRow("mail"));
    let pane = await paneNow(page);
    const words = await page.evaluate(() => document.getElementById("settings").textContent);
    check(
        same(pane.groups, [BACKGROUND_GROUP]) && same(pane.rows.map((row) => `${row.kind} ${row.app}`), ["background mail", "background psitube", "background tokens"]) && !words.includes(SWITCH) && !words.includes(GROUP) && pane.said.length === 0 && pane.presses.length === 0,
        `under a supervisor whose frame names no such call: no switch "${SWITCH}", no group "${GROUP}", and nothing said in their place; the other switches are as they are (${pane.groups.join(", ")}: ${pane.rows.map((row) => `${row.kind} ${row.app}`).join(", ")})`,
    );
    await t.picture(`settings-absent-${scheme}`);
    await t.address("#settings/apps");
    const there = await rowIs(page, "activity", true, LOOK[scheme].accent);
    pane = await paneNow(page);
    check(there && same(pane.groups, [BACKGROUND_GROUP, GROUP]) && pane.rows.filter((row) => row.kind === "activity").length === 2, `the same apps under a supervisor that names it: the two switches and their group are there (${pane.groups.join(", ")})`);
    noErrors(t);
}

// ---------------------------------------------------------------------------------------------------------
// THE SHEET OVER A PAGE THAT IS SCROLLED: Settings in a window too short for it (a phone held sideways).
// ---------------------------------------------------------------------------------------------------------
async function overScrolled(t) {
    const { page, check } = t;
    await until(page, (selector) => Boolean(document.querySelector(selector)), backgroundRow("mail"));
    await page.mouse.move(300, 200);
    await page.mouse.wheel(0, 400);
    const scrolled = await until(page, () => document.getElementById("stage").scrollTop > 40);
    // (An app's page reads the record while the person is here, in Settings.)
    await t.address("#signed-ask-settings");
    await upIs(page, "activity");
    const head = await seen(t, "#signed-ask > header", "the question's title bar");
    const allow = await seen(t, "#signed-ask-allow", `"Allow"`);
    const place = await page.evaluate(() => ({ stage: document.getElementById("stage").getBoundingClientRect(), head: document.querySelector("#signed-ask > header").getBoundingClientRect(), ground: document.getElementById("signed-ask").getBoundingClientRect(), at: document.getElementById("stage").scrollTop, front: document.getElementById("settings").hidden ? "home" : "settings" }));
    check(scrolled && place.at > 40 && place.front === "settings" && Boolean(head && allow) && Math.abs(place.head.top - place.stage.top) < 1 && Math.abs(place.ground.bottom - place.stage.bottom) < 1, `with what is under it scrolled down (Settings in a short window), the sheet still hangs from the bar, whole in sight, and its dimmed ground covers the stage to its foot (scrolled by ${Math.round(place.at)})`);
    await t.picture("over-scrolled");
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
const parts = [
    part("1280", { width: 1280, height: 900, tag: "1280" }, onePageReads),
    part("1280 dark, no", { width: 1280, height: 900, scheme: "dark", fragment: "#signed-ask", tag: "1280-no" }, saysNo),
    part("1280, two sheets", { width: 1280, height: 900, fragment: "#signed-ask-after", tag: "1280-turns" }, takesTurns),
    part("390 dark, long", { width: 390, height: 844, scheme: "dark", touch: true, fragment: "#signed-ask-long", tag: "390-long" }, longAt390),
    part("390, nothing can be kept", { width: 390, height: 844, touch: true, fragment: "#signed-ask-refused", tag: "390-refused" }, nothingKept),
    part("1280 dark, nothing can be kept", { width: 1280, height: 900, scheme: "dark", fragment: "#signed-ask-refused", tag: "1280-refused" }, nothingKept),
    part("1280, settings", { width: 1280, height: 900, fragment: "#settings/apps", tag: "1280-settings" }, settings),
    part("390 dark, settings", { width: 390, height: 844, scheme: "dark", touch: true, fragment: "#settings/apps", tag: "390-settings" }, settings),
    part("1280, settings refused", { width: 1280, height: 900, fragment: "#settings/apps/activity-refused", tag: "1280-settings-refused" }, settingsRefused),
    part("390 dark, settings refused", { width: 390, height: 844, scheme: "dark", touch: true, fragment: "#settings/apps/activity-refused", tag: "390-settings-refused" }, settingsRefused),
    part("700 by 380, a scrolled page", { width: 700, height: 380, touch: true, fragment: "#settings/apps", tag: "short" }, overScrolled),
    part("1280, a transaction not sent here", { width: 1280, height: 900, fragment: "#signed-elsewhere", tag: "1280-elsewhere", notify: "default" }, oneElsewhere),
    part("390 dark, several not sent here", { width: 390, height: 844, scheme: "dark", touch: true, fragment: "#signed-elsewhere-many", tag: "390-elsewhere", notify: "granted" }, manyElsewhere),
    part("390, nobody may read", { width: 390, height: 844, touch: true, fragment: "#signed-elsewhere-none", tag: "390-none" }, nobodyReads),
    part("390, an account of 24 characters", { width: 390, height: 844, touch: true, fragment: "#signed-elsewhere-long", tag: "390-long-account" }, longAccount),
    part("1280 dark, acting in a role", { width: 1280, height: 900, scheme: "dark", fragment: "#signed-elsewhere-role", tag: "1280-role" }, inRole),
    part("1280, one applied while Home was closed", { width: 1280, height: 900, fragment: "#signed-missed", tag: "1280-missed", notify: "granted", hidden: true }, oneMissed),
    part("390 dark, several while closed", { width: 390, height: 844, scheme: "dark", touch: true, fragment: "#signed-missed-many", tag: "390-missed", notify: "granted" }, manyMissed),
    part("1280 dark, more than are listed", { width: 1280, height: 900, scheme: "dark", fragment: "#signed-missed-more", tag: "1280-missed-more" }, moreMissed),
    part("390, missed under a question", { width: 390, height: 844, touch: true, fragment: "#signed-missed-asked", tag: "390-missed-asked" }, missedUnderSheet),
    part("1280, settings with no leave to give", { width: 1280, height: 900, fragment: "#settings/apps/activity-absent", tag: "1280-settings-absent" }, settingsAbsent),
    part("1280, motion reduced", { width: 1280, height: 900, reduced: true, fragment: "#signed-ask", tag: "calm" }, async (t) => {
        await upIs(t.page, "activity");
        const slides = await t.page.evaluate(() => ["#signed-ask > header", "#signed-ask-body"].map((selector) => getComputedStyle(document.querySelector(selector)).animationName));
        check(same(slides, ["none", "none"]), `on a device set to reduce motion the sheet does not slide down (${slides.join(", ")})`);
        noErrors(t);
    }),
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
