// Walks "THE KEYBOARD COMES BACK TO THE DOCK WHEN IT STOPS SHOWING AN APP'S FRAME" (src/keys-back.ts says the rule;
// gofractally/psibase#3025) in THE DOCK'S OWN BUILT PAGE, headless, ON A NETWORK THE WALK MAKES UP: no node, no chain,
// no port. Every address the browser asks for is answered here, from memory:
//
//   home.<made-up network>      the dock's page as its build left it (`dist/`); `/common/whoami` answers that nobody is
//                               signed in; no worker
//   back7, other9, appstore     made-up apps (the last at the name the dock's welcome leads to), each one page that
//   .<made-up network>          carries THE LIBRARY'S OWN ACCOUNT MODULE as its build left it (common-lib
//                               `dist/account.js`, served as `/common/account.js`) and A FIELD. Enter in the field asks
//                               the dock for the app whose name the field holds (`home`: the dock's own first page),
//                               as a box that leads to what is typed in it would.
//
// SO WHAT IS WALKED IS HOME'S PAGE AND THE LIBRARY, AS BUILT, IN A REAL ENGINE, and each frame is of another origin
// than the dock, as an app's is. Nobody is signed in: the dock frames a visitor's app as it does an account's.
//
// Each part puts the caret in the field of the app in front BY A REAL PRESS and types into it, and then the dock
// stops showing that frame, in parts 1 to 3 WITH NOTHING OF THE DOCK'S OWN PRESSED:
//
//   1  for the dock's first page, which the app's own page asked for (Enter in its field)
//   2  by the browser's Back, to the dock's first page. And Forward again: the app that is in front again has the
//      keyboard
//   3  for another app, which the app's own page asked for. And Back to the first app
//   4  by a press on the dock's own control (the bar's first button, which takes a visitor to the dock's first
//      page): the browser takes the keyboard out of the frame at that press, and the dock moves it nowhere
//
// and what is held each time, by what the browser itself says:
//
//   the keyboard is not in that frame       the dock's document does not name the frame as what has the keyboard
//   where the keyboard is                   with nothing of the dock's page (its document says: the body); or in the
//                                           frame of the app that came to the front
//   its document does not have the focus    the page's own `document.hasFocus()`
//   the caret is no longer in its field     the page's own `document.activeElement`
//   the page was told nothing new           of the dock's words it heard only that it is not shown, which it is told
//                                           anyway
//
// and once, in part 1: A PRESS ON THE BARE STAGE AFTERWARDS LEAVES THE KEYBOARD WITH NOTHING (the stage was able to take
// the keyboard only while the dock moved it).
//
// WHEN THESE ARE READ. The first two AT THE MOMENT THE DOCK STOPPED DRAWING THE FRAME, by the walk's ears in the dock's
// document (they are told of each change to the page before the browser draws it again); the next two AT THE MOMENT THE
// PAGE HEARD THAT IT IS NOT SHOWN, by the walk's ears in its document. Not later, because AN ENGINE TIDIES UP BY ITSELF
// ONCE THE PAGE IS DRAWN AGAIN, and a later reading could not tell the rule from its absence (seen on the dock's page
// before this rule, each of three times: in Chromium 159 the keyboard was in the frame that was no longer drawn at
// once, and with nothing after the next two pictures, the caret gone from the field too; in Playwright's WebKit 27.2
// the dock's document said the body by then as well, and THE CARET STAYED IN THE FIELD for as long as was looked, 150
// pictures). What both documents say after the next two pictures is said for each part, and is no check.
//
// WHAT THE PAGE ITSELF SAW (its window's and its field's `blur`), who took a key typed afterwards, and where the next
// Tab went, are said for each part as they were, and are no checks.
//
// NOT WALKED: A FRAME THAT IS TAKEN OUT OF THE DOCK'S PAGE with the keyboard in it (the dock loads another page of the
// app in its place; an app is closed). Both engines leave the keyboard with nothing by themselves then (seen on the
// dock's page before this rule), so no check could tell the rule from its absence there.
//
//   node e2e/keys-back.mjs <chromium|webkit> [the built page's folder] [a folder for pictures | none]
//
// Build first: in common-lib `vite build --config vite.preferences.config.ts` and `vite build --config
// vite.account.config.ts`, then in this package `vite build` (it writes `dist/`). ONE ENGINE A RUN, one size. A check
// that fails is counted and the walk GOES ON ("== part n" where a part begins; WALK_STOP=1: a part ends at its first
// check that fails; WALK_PARTS="1,3": only those). PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core
// (nothing is installed or downloaded). WALK_MAY_RUN: a command that is run, and waited for, before the browser is
// started; if it does not end well the walk is NOT run, says so, and ends with 3 (where a machine has rules of its own
// for when a walk may start). It writes nothing but the pictures it is asked for.
//
// EVERY CHECK HERE IS TURNED RED BY A FAULT PLANTED IN THE DOCK'S PAGE: keys-back-faults.mjs plants them and says
// which fault turns which check red, in which engine. What the walk only stands on is no check (`need`).
//
// WHAT THIS CANNOT SHOW: an account (who is signed in is this walk's word: nobody), so not the home screen, the
// Network menu's close, Settings, a role, signing out (keys-back-mock.mjs walks the home screen on Home's mock page).
// A real finger. REAL SAFARI: Playwright's WebKit is not Safari, and THE BROWSER'S OWN LIST OVER A FIELD (saved
// sign-ins) IS DRAWN BY NEITHER ENGINE HERE: whether it goes away is for a person to see.
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, distArg = path.join(here, "..", "dist"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/keys-back.mjs <chromium|webkit> [the built page's folder] [a folder for pictures | none]");
    process.exit(2);
}
const dist = path.resolve(distArg);
const LIBRARY = path.resolve(process.env.ACCOUNT_JS ?? path.join(here, "../../../CommonApi/common/packages/common-lib/dist/account.js"));
for (const [file, how] of [
    [path.join(dist, "index.html"), "vite build  (in packages/user/Home/ui)"],
    [LIBRARY, "vite build --config vite.account.config.ts  (in common-lib)"],
]) {
    if (!existsSync(file)) {
        console.error(`no ${file}: run  ${how}  first`);
        process.exit(2);
    }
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
const STOP = process.env.WALK_STOP === "1";
const ONLY = process.env.WALK_PARTS ? new Set(process.env.WALK_PARTS.split(",").map(Number)) : null;
const T = 15000;

/** The made-up network, and what is on it. */
const NETWORK = "walk.test";
const originOf = (app) => `https://${app}.${NETWORK}`;
const HOME = originOf("home");
const APP = "back7";
const OTHER = "other9";
/** The app the dock's welcome leads a visitor to ("Browse the apps"): here a made-up page at its name. */
const WELCOME_LEADS_TO = "appstore";
const APPS = [APP, OTHER, WELCOME_LEADS_TO];
/** The name an app's page asks the dock's own first page by (common-lib `DOCK_APP`). */
const DOCK = "home";
const placeOf = (app) => `/@${app}/`;

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json", ".webmanifest": "application/manifest+json", ".png": "image/png", ".svg": "image/svg+xml", ".ico": "image/x-icon", ".txt": "text/plain" };
/** A made-up app's page: the library, and a field. Enter in the field asks the dock for the app the field names. */
const appPage = (app) => `<!doctype html><html lang="en"><head><meta charset="utf-8" /><meta name="viewport" content="width=device-width, initial-scale=1" /><meta name="color-scheme" content="dark light" /><title>A made-up app</title></head><body>
<p id="own">The page of the made-up app ${app}.</p><p><input id="field" type="text" aria-label="An app to go to" /></p>
<script type="module">
import { account, dock } from "/common/account.js";
const field = document.getElementById("field");
field.addEventListener("keydown", (event) => {
    if (event.key === "Enter") dock.open(field.value, "/");
});
await account.ready;
document.body.dataset.who = String(account.current);
</script></body></html>`;
const EMPTY = `<!doctype html><html lang="en"><head><meta charset="utf-8" /><title>nothing</title></head><body></body></html>`;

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
/** Something measured or seen that is no check: said as it is. */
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

/**
 * THE WALK'S EARS, in every document of the context, before any script of the page.
 *
 * IN A FRAME'S DOCUMENT: how many keys it took; each `blur` and `focus` of its window and of its field, and each time
 * it was told by its browser that it is hidden or shown, in the order they came; each word of the dock's protocol
 * the dock's window sent it; and, AT EACH WORD THAT SAYS WHETHER IT IS SHOWN, whether its document had the focus and
 * where it said the keyboard was (`told`).
 * IN THE DOCK'S DOCUMENT: how many keys it took; how often its stage was given the keyboard; and, EACH TIME A FRAME OF
 * THE STAGE THAT WAS DRAWN IS NO LONGER, where the document said the keyboard was (`left`). The ears are told of a
 * change to the page as soon as the script that made it has ended, before the browser draws the page again.
 */
const ears = async (context) => {
    await context.addInitScript(() => {
        if (window.top !== window) {
            const got = (window.__got = { keys: 0, saw: [], heard: [], told: [] });
            window.addEventListener("keydown", () => void got.keys++, true);
            for (const type of ["blur", "focus"])
                window.addEventListener(
                    type,
                    (event) => {
                        if (event.target === window) got.saw.push(`its window: ${type}`);
                        else if (event.target?.id) got.saw.push(`its ${event.target.id}: ${type}`);
                    },
                    true,
                );
            document.addEventListener("visibilitychange", () => got.saw.push(`its document: ${document.visibilityState}`));
            window.addEventListener(
                "message",
                (event) => {
                    if (event.source !== window.parent) return;
                    const m = event.data;
                    if (!m || m.dock !== 1 || typeof m.type !== "string") return void got.heard.push("something that is no word of the dock's");
                    got.heard.push(m.type === "shown" ? `shown: ${m.shown}` : m.type);
                    if (m.type === "shown") got.told.push({ shown: m.shown, focused: document.hasFocus(), at: document.activeElement === document.body ? "body" : (document.activeElement?.id ?? "nothing") });
                },
                true,
            );
            return;
        }
        if (!window.location.host.startsWith("home.")) return;
        const top = (window.__top = { keys: 0, stage: 0, left: [] });
        window.addEventListener("keydown", () => void top.keys++, true);
        window.addEventListener("focus", (event) => void (event.target instanceof Element && event.target.id === "stage" && top.stage++), true);
        const drawn = new WeakMap();
        new MutationObserver(() => {
            // (What has the keyboard is read FIRST, before anything is asked of the page's looks.)
            const at = document.activeElement;
            for (const frame of document.querySelectorAll("#stage > iframe")) {
                const now = getComputedStyle(frame).display !== "none";
                if (drawn.get(frame) && !now) top.left.push({ app: frame.dataset.app ?? "?", in: at === frame, at: !at ? "nothing" : at === document.body ? "the body" : at.id ? `#${at.id}` : at instanceof HTMLIFrameElement ? `the frame of ${at.dataset.app ?? "?"}` : `a ${at.tagName.toLowerCase()}` });
                drawn.set(frame, now);
            }
        }).observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ["class", "hidden", "style"] });
    });
};

/** A person's browser on the made-up network, with nobody signed in. */
const open = async (browser, tag) => {
    const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, colorScheme: "light" });
    const errors = [];
    await ears(context);
    await context.route("**/*", async (route) => {
        const url = new URL(route.request().url());
        const name = url.host.split(".")[0];
        const html = (body) => route.fulfill({ status: 200, contentType: "text/html", body });
        const none = () => route.fulfill({ status: 404, contentType: "text/plain", body: "none" });
        // (The page is on a made-up network: anything asked of anywhere else is a fault.)
        if (!url.host.endsWith(`.${NETWORK}`)) {
            errors.push(`something was asked of another network: ${url.href.slice(0, 160)}`);
            return route.abort();
        }
        if (name === "home") {
            if (url.pathname === "/common/whoami") return route.fulfill({ status: 200, contentType: "application/json", headers: { "cache-control": "no-store" }, body: JSON.stringify({ account: null }) });
            if (url.pathname === "/" || url.pathname.startsWith("/@")) return html(readFileSync(path.join(dist, "index.html")));
            const file = path.join(dist, path.normalize(url.pathname));
            // (No worker on this network: the page goes on without one.)
            if (url.pathname !== "/sw.js" && file.startsWith(dist + path.sep) && existsSync(file) && statSync(file).isFile()) return route.fulfill({ status: 200, contentType: TYPES[path.extname(file)] ?? "application/octet-stream", body: readFileSync(file) });
            return none();
        }
        if (!APPS.includes(name)) return html(EMPTY);
        if (url.pathname === "/common/account.js") return route.fulfill({ status: 200, contentType: "text/javascript", body: readFileSync(LIBRARY) });
        if (url.pathname.startsWith("/common/")) return none();
        if (url.pathname === "/") return html(appPage(name));
        return none();
    });
    const tab = await context.newPage();
    tab.setDefaultTimeout(T);
    tab.on("pageerror", (error) => errors.push(`a script of a page threw: ${String(error.message).slice(0, 200)}`));
    /** The frame the dock made for `app`, whatever is drawn of it. */
    const frameOf = async (app) => (await tab.locator(`#stage > iframe[data-app="${app}"]`).elementHandle({ timeout: T })).contentFrame();
    /** What the dock's document says: of `app`'s frame, of where the keyboard is, and of what is in front. */
    const dock = (app) =>
        tab.evaluate((app) => {
            const frame = document.querySelector(`#stage > iframe[data-app="${app}"]`);
            const at = document.activeElement;
            const named = !at ? "nothing" : at === document.body ? "the body" : at.id ? `#${at.id}` : at instanceof HTMLIFrameElement ? `the frame of ${at.dataset.app ?? "?"}` : `a ${at.tagName.toLowerCase()}${at.dataset.do ? ` (${at.dataset.do})` : ""}`;
            return {
                frame: !!frame,
                drawn: !!frame && getComputedStyle(frame).display !== "none" && getComputedStyle(frame).visibility !== "hidden",
                inFrame: !!frame && at === frame,
                at: named,
                front: window.__home?.active ?? null,
                greeted: window.__home?.slots?.[app]?.greeted === true,
                keys: window.__top?.keys ?? 0,
                stage: window.__top?.stage ?? 0,
                left: [...(window.__top?.left ?? [])],
                address: `${location.pathname}${location.search}${location.hash}`,
            };
        }, app);
    const picture = async (name) => {
        if (!shots) return;
        await tab.screenshot({ path: path.join(shots, `${engine}-${tag}-${name}.png`) }).catch(() => {});
    };
    return { context, errors, t: { page: tab, frameOf, dock, picture } };
};

/** What an app's page says of itself: its field, the keys it took, whether its document has the focus, where it says the keyboard is, what it saw and heard, and what it said when it was told whether it is shown. */
const pageOf = (frame) =>
    frame.evaluate(() => ({
        value: document.getElementById("field")?.value ?? null,
        keys: window.__got.keys,
        focused: document.hasFocus(),
        at: document.activeElement === document.body ? "body" : (document.activeElement?.id ?? "nothing"),
        saw: [...window.__got.saw],
        heard: [...window.__got.heard],
        told: [...window.__got.told],
    }));

/** `app` is what the dock shows, its page come up: greeted and drawn. Its frame; undefined: it did not. */
const inFront = async (t, app) => {
    const up = await until(async () => {
        const now = await t.dock(app);
        return now.front === app && now.greeted && now.drawn;
    });
    if (!need(!!up, `the page of @${app} did not come up in front for somebody who is not signed in (${JSON.stringify(await t.dock(app))})`)) return undefined;
    const frame = await t.frameOf(app);
    const ready = await frame
        .waitForFunction(() => document.body?.dataset.who !== undefined && !!window.__got, null, { timeout: T })
        .then(() => true)
        .catch(() => false);
    return need(ready, `the page of @${app} did not finish starting`) ? frame : undefined;
};

/** A real press in the app's field, and `text` typed over what it held: the caret is there, and the dock's document says the frame has the keyboard. */
const typedIn = async (t, app, frame, text) => {
    await frame.locator("#field").click({ timeout: T });
    await frame.locator("#field").fill("");
    await t.page.keyboard.type(text);
    const after = await pageOf(frame);
    const dock = await t.dock(app);
    return need(after.value === text && after.at === "field" && after.focused && dock.inFrame, `the caret did not go into the field of @${app} at a press there (the field holds "${after.value}", the page says the keyboard is at its ${after.at}, the dock says at ${dock.at})`);
};

/** The dock shows no app, or another: `app`'s frame is not drawn. */
const putAway = (t, app, front) =>
    until(async () => {
        const now = await t.dock(app);
        return now.front === front && !now.drawn;
    });

/** The dock's page has been drawn twice more: what an engine does by itself at its next picture has happened. */
const drawnAgain = (t) => t.page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));

/** What is noted just before the dock stops showing `app`'s frame: what its page says, and how often the walk's ears in the dock's document saw a frame put away. */
const before = async (t, app, frame) => ({ ...(await pageOf(frame)), left: (await t.dock(app)).left.length });

/**
 * WHAT IS HELD OF A FRAME THE DOCK STOPPED SHOWING (`app`, its `frame`; `was`: what was noted just before the dock
 * did). `front`: the app that came to the front in its place, if one did.
 */
const heldOf = async (t, app, frame, was, front) => {
    // (What the dock said to the page as it put it away has arrived.)
    const told = await until(async () => (await pageOf(frame)).told.slice(was.told.length).find((one) => one.shown === false), 5000);
    const left = (await t.dock(app)).left.slice(was.left).filter((one) => one.app === app);
    if (!need(left.length === 1, `the walk's ears did not see the dock stop drawing the frame of @${app} once (they saw it ${left.length} times)`)) return;
    const [then] = left;
    check(!then.in, `when the dock stopped drawing the frame of @${app} the keyboard was not in it (the dock's document said it was at ${then.at})`);
    if (front) check(then.at === NOTHING || then.at === `the frame of ${front}`, `when the dock stopped drawing the frame of @${app} the keyboard was with nothing of the dock's page, or in the frame of @${front}, which came to the front (the dock's document said it was at ${then.at})`);
    else check(then.at === NOTHING, `when the dock stopped drawing the frame of @${app} the keyboard was with nothing of the dock's page: its document said ${NOTHING} (it said ${then.at})`);
    check(!!told && !told.focused, `when the page of @${app} heard that it is not shown, its document did not have the focus`);
    check(!!told && told.at !== "field", `when the page of @${app} heard that it is not shown, the caret was no longer in its field (its document said the keyboard was at its ${told?.at ?? "?"})`);
    const now = await pageOf(frame);
    const heard = now.heard.slice(was.heard.length);
    check(heard.length === 1 && heard[0] === "shown: false", `of the dock's words the page of @${app} heard only that it is not shown (it heard: ${heard.join(", ") || "nothing"})`);
    say(`what the page of @${app} saw as it was put away: ${now.saw.slice(was.saw.length).join(", ") || "nothing"}`);
    await drawnAgain(t);
    const later = await pageOf(frame);
    say(`after the next two pictures the dock's document says the keyboard is at ${(await t.dock(app)).at}; the document of @${app} ${later.focused ? "has" : "does not have"} the focus and says the keyboard is at its ${later.at}`);
};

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

/** A key is typed: how many keys the dock's own document took, and how many each of `frames`' pages. */
const keyTo = async (t, frames) => {
    const count = async () => [(await t.dock(APP)).keys, ...(await Promise.all(frames.map(async (frame) => (await pageOf(frame)).keys)))];
    const before = await count();
    await t.page.keyboard.type("k");
    const after = await count();
    return after.map((n, i) => n - before[i]);
};

// ---------------------------------------------------------------------
// The parts.

/** What the dock's document says has the keyboard when nothing of its page has. */
const NOTHING = "the body";

/** 1. FOR THE DOCK'S FIRST PAGE, which the app's own page asked for. */
const toFirstPage = async (t) => {
    await t.page.goto(`${HOME}${placeOf(APP)}`);
    const frame = await inFront(t, APP);
    if (!frame || !(await typedIn(t, APP, frame, DOCK))) return;
    const was = await before(t, APP, frame);
    // (Enter in the field: the page asks the dock for the dock's own first page. Nothing of the dock's is pressed.)
    await t.page.keyboard.press("Enter");
    if (!need(!!(await putAway(t, APP, null)), `the dock did not go to its first page when the page of @${APP} asked for it (${JSON.stringify(await t.dock(APP))})`)) return;
    await t.picture("1-first-page");
    await heldOf(t, APP, frame, was);
    const [dock, page] = await keyTo(t, [frame]);
    say(`a key typed then: the dock's own document took ${dock}, the page of @${APP} ${page}`);
    await t.page.keyboard.press("Tab");
    say(`a Tab pressed then put the keyboard at ${(await t.dock(APP)).at}`);
    // A PRESS ON THE BARE STAGE: the stage does not take the keyboard.
    const spot = await bareSpot(t);
    if (!need(!!spot, "no bare place was found on the stage of the dock's first page")) return;
    await t.page.mouse.click(spot.x, spot.y);
    const pressed = await t.dock(APP);
    check(pressed.at === NOTHING, `a press on the bare stage afterwards leaves the keyboard with nothing: the stage does not take it (the dock's document says it is at ${pressed.at})`);
};

/**
 * 4. BY THE DOCK'S OWN CONTROL, pressed with the pointer: the browser itself takes the keyboard out of the frame at
 * that press, and THE DOCK MOVES NOTHING that is not in a frame: its stage is not given the keyboard. (Where the press
 * left it is said, and is no check: Chromium gave it to the button, where it was at once and no longer after the next
 * two pictures (for a visitor the dock turns that button off on its first page); Playwright's WebKit gave it to
 * nothing.)
 */
const byControl = async (t) => {
    await t.page.goto(`${HOME}${placeOf(APP)}`);
    const frame = await inFront(t, APP);
    if (!frame || !(await typedIn(t, APP, frame, "a"))) return;
    const was = await t.dock(APP);
    await t.page.locator("#net").click({ timeout: T });
    if (!need(!!(await putAway(t, APP, null)), `the dock's first button did not take a visitor to the dock's first page (${JSON.stringify(await t.dock(APP))})`)) return;
    const pressed = await t.dock(APP);
    const left = pressed.left.slice(was.left.length).filter((one) => one.app === APP);
    check(pressed.stage === was.stage, `at a press on the dock's own control the dock moved the keyboard nowhere: its stage was not given it (it was given it ${pressed.stage - was.stage} times)`);
    say(`when the dock stopped drawing the frame of @${APP} at that press, its document said the keyboard was at ${left.map((one) => one.at).join(", ") || "(the walk's ears did not see it)"}`);
    await drawnAgain(t);
    const then = await pageOf(frame);
    say(`after the next two pictures the dock's document says the keyboard is at ${(await t.dock(APP)).at}; the document of @${APP} ${then.focused ? "has" : "does not have"} the focus and says the keyboard is at its ${then.at}`);
};

/** 2. BY THE BROWSER'S BACK, to the dock's first page; and Forward again. */
const byBack = async (t) => {
    await t.page.goto(`${HOME}/`);
    const way = t.page.locator('#welcome [data-do="welcome-store"]');
    const welcomed = await way.waitFor({ state: "visible", timeout: T }).then(
        () => true,
        () => false,
    );
    if (!need(welcomed, "the dock's welcome did not come up for somebody who is not signed in")) return;
    await way.click({ timeout: T });
    const frame = await inFront(t, WELCOME_LEADS_TO);
    if (!frame || !(await typedIn(t, WELCOME_LEADS_TO, frame, "a"))) return;
    const was = await before(t, WELCOME_LEADS_TO, frame);
    await t.page.goBack();
    if (!need(!!(await putAway(t, WELCOME_LEADS_TO, null)), `the browser's Back did not take the tab to the dock's first page (${JSON.stringify(await t.dock(WELCOME_LEADS_TO))})`)) return;
    await t.picture("2-back");
    await heldOf(t, WELCOME_LEADS_TO, frame, was);
    const [dock, page] = await keyTo(t, [frame]);
    say(`a key typed then: the dock's own document took ${dock}, the page of @${WELCOME_LEADS_TO} ${page}`);
    // FORWARD: the app is in front again, and has the keyboard.
    await t.page.goForward();
    if (!(await inFront(t, WELCOME_LEADS_TO))) return;
    const back = await until(async () => (await t.dock(WELCOME_LEADS_TO)).inFrame, 5000);
    check(!!back, `the app that is in front again has the keyboard (the dock's document says it is at ${(await t.dock(WELCOME_LEADS_TO)).at})`);
    const [, again] = await keyTo(t, [frame]);
    check(again === 1, `a key typed then is taken by the page of the app in front (it took ${again})`);
    const after = await pageOf(frame);
    say(`the page in front again says the keyboard is at its ${after.at}, and its field holds "${after.value}"`);
};

/** 3. FOR ANOTHER APP, which the app's own page asked for; and Back to the first. */
const forAnother = async (t) => {
    await t.page.goto(`${HOME}${placeOf(APP)}`);
    const frame = await inFront(t, APP);
    if (!frame || !(await typedIn(t, APP, frame, OTHER))) return;
    const was = await before(t, APP, frame);
    // (Enter in the field: the page asks the dock for the other app. Nothing of the dock's is pressed.)
    await t.page.keyboard.press("Enter");
    if (!need(!!(await putAway(t, APP, OTHER)), `the dock did not bring @${OTHER} to the front when the page of @${APP} asked for it (${JSON.stringify(await t.dock(APP))})`)) return;
    const other = await inFront(t, OTHER);
    if (!other) return;
    await t.picture("3-another");
    await heldOf(t, APP, frame, was, OTHER);
    await until(async () => (await t.dock(OTHER)).inFrame, 5000);
    check((await t.dock(OTHER)).inFrame, `the keyboard is in the frame of @${OTHER}, the app that came to the front (the dock's document says it is at ${(await t.dock(OTHER)).at})`);
    const [, first, second] = await keyTo(t, [frame, other]);
    check(second === 1 && first === 0, `a key typed then is taken by the page of @${OTHER}, the app in front, and not by the page of @${APP} (they took ${second} and ${first})`);
    // BACK: the first app is in front again; the other's frame is not shown. The caret is put in the other's field first.
    if (!(await typedIn(t, OTHER, other, "x"))) return;
    const otherWas = await before(t, OTHER, other);
    await t.page.goBack();
    if (!need(!!(await putAway(t, OTHER, APP)), `the browser's Back did not bring @${APP} to the front again (${JSON.stringify(await t.dock(OTHER))})`)) return;
    await heldOf(t, OTHER, other, otherWas, APP);
    await until(async () => (await t.dock(APP)).inFrame, 5000);
    check((await t.dock(APP)).inFrame, `the keyboard is in the frame of @${APP}, the app that is in front again (the dock's document says it is at ${(await t.dock(APP)).at})`);
    const [, firstThen, secondThen] = await keyTo(t, [frame, other]);
    check(firstThen === 1 && secondThen === 0, `a key typed then is taken by the page of @${APP}, in front again, and not by the page of @${OTHER} (they took ${firstThen} and ${secondThen})`);
};

const PARTS = [
    [1, "for the dock's first page", toFirstPage],
    [2, "by the browser's Back", byBack],
    [3, "for another app", forAnother],
    [4, "by the dock's own control", byControl],
];

const browser = await pw[engine].launch({ headless: true });
const started = Date.now();
let threw = 0;
try {
    console.log(`the keyboard comes back to the dock: ${engine} ${browser.version()}, the dock's page of ${path.relative(process.cwd(), dist) || "."}`);
    for (const [n, name, part] of PARTS) {
        if (ONLY && !ONLY.has(n)) continue;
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
    await browser.close();
}
console.log(`${bad ? "FAILED" : "held"}: ${held} held, ${bad} did not${threw ? ` (${threw} part${threw === 1 ? "" : "s"} threw)` : ""}; ${engine}; ${((Date.now() - started) / 1000).toFixed(1)} s`);
process.exit(bad ? 1 : 0);
