// Walks "THE KEYBOARD COMES BACK TO HOME WHEN IT STOPS SHOWING AN APP'S PAGE" (src/keys-back.ts says the rule;
// gofractally/psibase#3025) on HOME'S MOCK PAGE (mock-dist/index.html: the home screen, the Network panel and
// Settings on the dummy hooks, src/launcher-mock.tsx), headless, from its file: no node, no chain, no port.
//
// An open app's page is a stand-in there, with A FIELD IN A FRAME OF ITS OWN, as an app's page is in one. The mock
// page applies the rule at the same two places as Home's page: where the stage is drawn, and before a frame is taken
// away. The walk brings an app to the front by real presses, puts the caret in its field BY A REAL PRESS, types, and
// then Home stops showing that page: THE HOME SCREEN comes up, by the app's own "Home".
//
// HOW "HOME" IS PRESSED. A pointer's press on a button takes the keyboard out of a frame by itself in both engines
// here, before Home does anything (e2e/keys-back.mjs, part 1, sees that on Home's own page), and then the rule has
// nothing to do. So this walk presses AS A BROWSER THAT LEAVES THE KEYBOARD WHERE IT IS AT A PRESS ON A BUTTON
// WOULD: the control is looked at first (it is in view, and it is what a finger at its middle would meet), and then
// its click is delivered with no pointer. No run here shows that any browser presses so; the walk shows what Home
// does IF one does.
//
// NOT WALKED: SETTINGS, which takes the keyboard to its own title when it opens (src/settings.ts: seen on this page,
// opened by its address with the caret in an app's field), so that the rule has nothing left to do there; and ANOTHER
// APP, for which this mock page gives its own "Home" button the keyboard as the app opens (src/launcher-mock.tsx); and
// AN APP THAT IS CLOSED (its close in the Network panel), whose page is taken out of Home's: both engines leave the
// keyboard with nothing by themselves then, so no check could tell the rule from its absence.
//
// What is held, by what the browser itself says AT THE MOMENT HOME STOPPED DRAWING THE PAGE (the walk's ears in Home's
// document are told of each change to the page before the browser draws it again; an engine tidies up by itself once it
// has, see e2e/keys-back.mjs, and a later reading could not tell the rule from its absence):
//
//   the keyboard is not in that page        Home's document does not name the page's frame as what has the keyboard
//   where the keyboard is                   with nothing of Home's page (its document says: the body)
//   its document does not have the focus    the field's own document, `document.hasFocus()`
//   the caret is no longer in its field     the field's own document, `document.activeElement`
//
// What both documents say after the next two pictures is said, and is no check. And then A PRESS ON THE BARE STAGE
// LEAVES THE KEYBOARD WITH NOTHING: the stage was able to take the keyboard only while Home moved it.
//
//   node e2e/keys-back-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]
//
// Build first: `yarn mock` (it writes mock-dist/index.html). ONE ENGINE A RUN, one size. A check that fails is counted
// and the walk GOES ON ("== part n" where a part begins; WALK_STOP=1: a part ends at its first check that fails).
// PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is installed or downloaded).
// WALK_MAY_RUN: a command that is run, and waited for, before the browser is started; if it does not end well the walk
// is NOT run, says so, and ends with 3 (where a machine has rules of its own for when a walk may start). It writes
// nothing but the pictures it is asked for.
//
// EVERY CHECK HERE IS TURNED RED BY A FAULT PLANTED IN THE PAGE: keys-back-mock-faults.mjs plants them and says which
// fault turns which check red. What the walk only stands on is no check (`need`).
//
// WHAT THIS CANNOT SHOW: Home's own page (main.ts; e2e/keys-back.mjs walks it for somebody who is not signed in), a
// page of another origin in the frame, a real finger, real Safari (Playwright's WebKit is not Safari), and the
// browser's own list over a field, which neither engine draws here.
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, file = path.join(here, "..", "mock-dist", "index.html"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/keys-back-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]");
    process.exit(2);
}
if (!existsSync(file)) {
    console.error(`no ${file}: run  yarn mock  first`);
    process.exit(2);
}
if (process.env.WALK_MAY_RUN) {
    const may = spawnSync(process.env.WALK_MAY_RUN, { shell: true, encoding: "utf8", timeout: 3_600_000 });
    if (may.status !== 0) {
        console.log(`NOT WALKED: the walk may not be run now (${process.env.WALK_MAY_RUN} ended ${may.status}: ${`${may.stdout}${may.stderr}`.trim().split("\n").slice(-2).join(" | ")})`);
        process.exit(3);
    }
}
const shots = shotsArg === "none" ? null : path.resolve(shotsArg);
if (shots) mkdirSync(shots, { recursive: true });
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const address = pathToFileURL(path.resolve(file)).href;
const STOP = process.env.WALK_STOP === "1";
const T = 10000;

/** The sample as the walk expects it, written here on its own (src/launcher-mock.tsx): an app that is open behind Home, and its name. */
const APP = "mail";
const NAME = "Mail";

let bad = 0;
let held = 0;
let where = "";
class Stopped extends Error {}
const check = (ok, what) => {
    if (ok) held++;
    else bad++;
    console.log(`${ok ? "ok  " : "FAIL"} ${where}: ${what}`);
    if (!ok && STOP) throw new Stopped();
    return !!ok;
};
/** What the walk itself stands on: said only where it does not hold, and no check of the list. */
const need = (ok, what) => {
    if (ok) return true;
    bad++;
    console.log(`FAIL ${where}: THE WALK COULD NOT GO ON: ${what}`);
    if (STOP) throw new Stopped();
    return false;
};
const say = (what) => console.log(`     ${where}: ${what}`);
/** Waits, asking again and again, until `got()` answers something: no fixed time is waited. Undefined: it never did. */
const until = async (got, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const now = await got();
        if (now) return now;
        if (Date.now() > end) return undefined;
        await new Promise((go) => setTimeout(go, 10));
    }
};

const STAND_IN = `#mock-frames .mock-frame[data-frame="${APP}"]`;

/** A person's browser at the mock page. */
const open = async (browser, tag) => {
    const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, colorScheme: "light" });
    // THE WALK'S EARS in Home's document, before any script of the page: EACH TIME AN APP'S PAGE THAT WAS DRAWN IS NO
    // LONGER, where the document said the keyboard was, and what the document of that page's field said of itself. They
    // are told of a change to the page as soon as the script that made it has ended, before the browser draws it again.
    await context.addInitScript(() => {
        if (window.top !== window) return;
        const ears = (window.__ears = { left: [] });
        const drawn = new WeakMap();
        new MutationObserver(() => {
            // (What has the keyboard, and what each field's document says, is read FIRST, before anything is asked of the page's looks.)
            const at = document.activeElement;
            const pages = [...document.querySelectorAll("#mock-frames .mock-frame")].map((page) => {
                const inner = page.querySelector("iframe.mock-field")?.contentDocument;
                return { page, field: inner ? { focused: inner.hasFocus(), at: inner.activeElement === inner.body ? "body" : (inner.activeElement?.id ?? "nothing") } : null };
            });
            for (const { page, field } of pages) {
                const now = getComputedStyle(page).display !== "none";
                if (drawn.get(page) && !now) ears.left.push({ app: page.dataset.frame ?? "?", in: !!at && page.contains(at), at: !at ? "nothing" : at === document.body ? "the body" : at.id ? `#${at.id}` : at instanceof HTMLIFrameElement ? "the frame of an app's field" : `a ${at.tagName.toLowerCase()}`, field });
                drawn.set(page, now);
            }
        }).observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ["class", "hidden", "style"] });
    });
    const page = await context.newPage();
    page.setDefaultTimeout(T);
    const errors = [];
    page.on("pageerror", (error) => errors.push(`a script of the page threw: ${String(error.message).slice(0, 200)}`));
    await page.goto(address);
    await page.waitForFunction(() => document.documentElement.dataset.ready === "1" && document.querySelector("#track .slot"), null, { timeout: T });
    /** What Home's document says: of the app's page, of where the keyboard is, and of what the stage shows. */
    const home = () =>
        page.evaluate((standIn) => {
            const frame = document.querySelector(standIn);
            const at = document.activeElement;
            const named = !at ? "nothing" : at === document.body ? "the body" : at.id ? `#${at.id}` : at instanceof HTMLIFrameElement ? "the frame of an app's field" : `a ${at.tagName.toLowerCase()}`;
            return {
                page: !!frame,
                drawn: !!frame && frame.getClientRects().length > 0,
                inPage: !!frame && !!at && frame.contains(at),
                at: named,
                front: JSON.parse(document.documentElement.dataset.open ?? "{}").front ?? null,
                launcher: !document.getElementById("launcher-root").hidden,
                left: [...(window.__ears?.left ?? [])],
            };
        }, STAND_IN);
    /** The field's own document, in the frame of the app's page. */
    const fieldFrame = async () => (await page.locator(`${STAND_IN} iframe.mock-field`).elementHandle({ timeout: T })).contentFrame();
    const picture = async (name) => {
        if (shots) await page.screenshot({ path: path.join(shots, `${engine}-${tag}-${name}.png`) }).catch(() => {});
    };
    return { context, errors, t: { page, home, fieldFrame, picture } };
};

/** What the field's document says of itself. */
const fieldOf = (frame) =>
    frame.evaluate(() => ({
        value: document.getElementById("field")?.value ?? null,
        focused: document.hasFocus(),
        at: document.activeElement === document.body ? "body" : (document.activeElement?.id ?? "nothing"),
    }));

/**
 * The app is brought to the front BY REAL PRESSES (the Network button, then the app's row in its panel), and the caret
 * put in its page's field BY A REAL PRESS; a letter is typed. The field's own frame; undefined: it could not be done.
 */
const inField = async (t) => {
    await t.page.locator("#net").click({ timeout: T });
    await t.page.locator(`#panel-net [data-open="${APP}"]`).click({ timeout: T });
    const front = await until(async () => {
        const now = await t.home();
        return now.front === APP && now.drawn;
    });
    if (!need(!!front, `${NAME} did not come to the front at a press on its row in the Network panel (${JSON.stringify(await t.home())})`)) return undefined;
    const frame = await t.fieldFrame();
    await frame.locator("#field").click({ timeout: T });
    await t.page.keyboard.type("a");
    const field = await fieldOf(frame);
    const home = await t.home();
    return need(field.value === "a" && field.at === "field" && field.focused && home.inPage, `the caret did not go into the field of ${NAME}'s page at a press there (the field holds "${field.value}", its document says the keyboard is at its ${field.at}, Home says at ${home.at})`) ? frame : undefined;
};

/**
 * A PRESS THAT LEAVES THE KEYBOARD WHERE IT IS (see the top of this file): the control is in view and is what stands
 * at its own middle, and its click is delivered. False: it is not in view, or something lies over it.
 */
const pressedLeavingKeys = (t, selector) =>
    t.page.evaluate((selector) => {
        const control = document.querySelector(selector);
        if (!control) return false;
        const box = control.getBoundingClientRect();
        const x = box.left + box.width / 2;
        const y = box.top + box.height / 2;
        const met = document.elementFromPoint(x, y);
        if (!(box.width > 0 && box.height > 0 && x >= 0 && y >= 0 && x <= window.innerWidth && y <= window.innerHeight && met && (met === control || control.contains(met)))) return false;
        // (A click of a pointer, not of a key: `detail` 1.)
        control.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, composed: true, view: window, detail: 1, clientX: x, clientY: y }));
        return true;
    }, selector);

/** A place on the stage where a press meets nothing that takes the keyboard or a press (the stage itself aside). Null: there is none where it was looked. */
const bareSpot = (t) =>
    t.page.evaluate(() => {
        const stage = document.getElementById("stage");
        const box = stage.getBoundingClientRect();
        const takes = (met) => {
            for (let at = met; at && at !== stage; at = at.parentElement) if (at.matches("a[href], button, input, select, textarea, summary, iframe, [tabindex], [contenteditable]")) return true;
            return false;
        };
        for (const [across, down] of [[0.5, 0.97], [0.03, 0.97], [0.97, 0.97], [0.03, 0.5], [0.97, 0.5], [0.03, 0.03], [0.97, 0.03]]) {
            const x = Math.round(box.left + box.width * across);
            const y = Math.round(box.top + box.height * down);
            const met = document.elementFromPoint(x, y);
            if (met && stage.contains(met) && !takes(met)) return { x, y };
        }
        return null;
    });

/**
 * What is held of the app's page that Home stopped showing (`frame`: its field's own; `was`: how often the walk's ears
 * had seen an app's page put away before).
 */
const heldOf = async (t, frame, was) => {
    const left = (await t.home()).left.slice(was).filter((one) => one.app === APP);
    if (!need(left.length === 1, `the walk's ears did not see Home stop drawing ${NAME}'s page once (they saw it ${left.length} times)`)) return;
    const [then] = left;
    check(!then.in, `when Home stopped drawing ${NAME}'s page the keyboard was not in it (Home's document said it was at ${then.at})`);
    check(then.at === "the body", `when Home stopped drawing ${NAME}'s page the keyboard was with nothing of Home's page: its document said the body (it said ${then.at})`);
    check(!!then.field && !then.field.focused, `when Home stopped drawing ${NAME}'s page the document of its field did not have the focus`);
    check(!!then.field && then.field.at !== "field", `when Home stopped drawing ${NAME}'s page the caret was no longer in its field (its document said the keyboard was at its ${then.field?.at ?? "?"})`);
    await t.page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    const field = await fieldOf(frame);
    say(`after the next two pictures Home's document says the keyboard is at ${(await t.home()).at}; the document of the field ${field.focused ? "has" : "does not have"} the focus and says the keyboard is at its ${field.at}`);
};

// ---------------------------------------------------------------------
// The parts.

/** 1. THE HOME SCREEN, BY THE APP'S OWN "HOME". */
const toHomeScreen = async (t) => {
    const frame = await inField(t);
    if (!frame) return;
    const was = (await t.home()).left.length;
    if (!need(await pressedLeavingKeys(t, "#mock-app-back"), `"Home", over ${NAME}'s page, is not in view`)) return;
    const up = await until(async () => {
        const now = await t.home();
        return now.launcher && !now.drawn;
    });
    if (!need(!!up, `the home screen did not come up at a press on "Home" (${JSON.stringify(await t.home())})`)) return;
    await t.picture("1-home-screen");
    await heldOf(t, frame, was);
    // A PRESS ON THE BARE STAGE: the stage does not take the keyboard.
    const spot = await bareSpot(t);
    if (!need(!!spot, "no bare place was found on the stage, the home screen up")) return;
    await t.page.mouse.click(spot.x, spot.y);
    const pressed = await t.home();
    check(pressed.at === "the body", `a press on the bare stage afterwards leaves the keyboard with nothing: the stage does not take it (Home's document says it is at ${pressed.at})`);
};

const PARTS = [
    [1, "the home screen", toHomeScreen],
];

let browser;
const tooLong = setTimeout(async () => {
    console.log("\nFAIL the walk took more than five minutes: stopped");
    await browser?.close().catch(() => {});
    process.exit(1);
}, 300_000);
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, async () => (await browser?.close().catch(() => {}), process.exit(130)));

const started = Date.now();
let threw = 0;
try {
    browser = await pw[engine].launch({ headless: true });
    console.log(`the keyboard comes back to Home (the mock page): ${engine} ${browser.version()}`);
    for (const [n, name, part] of PARTS) {
        where = `${n} ${name}`;
        console.log(`== part ${n}: ${name}`);
        const { context, errors, t } = await open(browser, `part${n}`);
        try {
            await part(t);
        } catch (e) {
            if (!(e instanceof Stopped)) {
                threw++;
                bad++;
                console.log(`FAIL ${where}: THE WALK THREW: ${String(e?.message ?? e).split("\n")[0].slice(0, 300)}`);
            }
        }
        for (const error of errors) {
            bad++;
            console.log(`FAIL ${where}: ${error}`);
        }
        await context.close();
    }
} finally {
    clearTimeout(tooLong);
    await browser?.close().catch(() => {});
}
console.log(`${bad ? "FAILED" : "held"}: ${held} held, ${bad} did not${threw ? ` (${threw} part${threw === 1 ? "" : "s"} threw)` : ""}; ${engine}; ${((Date.now() - started) / 1000).toFixed(1)} s`);
process.exit(bad ? 1 : 0);
