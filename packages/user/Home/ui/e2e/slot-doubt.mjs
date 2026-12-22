// Walks "A LOAD AFTER THE FIRST PUTS A SLOT IN DOUBT" (src/slot.ts says the rule) in THE DOCK'S OWN BUILT PAGE, headless,
// ON A NETWORK THE WALK MAKES UP: no node, no chain, no port. Every address the browser asks for is answered here,
// from memory (as visitor-asks.mjs does):
//
//   home.<made-up network>     the dock's page as its build left it (`dist/`); `/common/whoami` answers that nobody is
//                              signed in; no worker
//   back7.<made-up network>    a made-up app, which carries THE LIBRARY'S OWN ACCOUNT MODULE as its build left it
//                              (common-lib `dist/account.js`, served as `/common/account.js`; it holds the library's
//                              part of the dock, `dock.ts`):
//                                `/`        a page with a button that pushes a place of its own into the browser's
//                                           history (`history.pushState`), and a field
//                                `/second`  another page of the app, with the library too
//                                `/bare`    a document WITHOUT the library, which says to the dock only what this
//                                           walk tells it to
//   other9.<made-up network>   `/elsewhere`: a document of ANOTHER origin, which says what this walk tells it to
//
// SO WHAT IS WALKED IS HOME'S PAGE AND THE LIBRARY, AS BUILT, IN A REAL ENGINE, and the frame is of another origin
// than the dock, as an app's is. Nobody is signed in: the dock frames a visitor's app under the same rule as an
// account's (main.ts `showVisitor`, `frameFor`).
//
// WHAT BRINGS THE LATER LOAD is the browser itself: the page pushes a place, the tab steps back (`history.back()` in
// the dock's window), and the browser fires a `load` on the frame's ELEMENT with the same document in it (recorded
// first on a chain, gofractally/psibase#3020; why it does so is not known). A part that needs that load says so, and
// says "COULD NOT GO ON" if this browser does not fire it here: that is no check.
//
//   1  the tab steps back over a place the page pushed: the page is STILL WHAT IS SHOWN, and still works: its next
//      press is its own and what it says is taken again. Several times over, on the browser's own clock, with the
//      time from the frame's load to the answer measured each time.
//   2  IN DOUBT (the page is kept from answering by the walk, and the dock's wait is held by the walk, so that a real
//      press and a real key land inside the doubt): the frame stays painted, takes no press and no key, and what it
//      says is not taken; when the word comes back with the challenge it is as before, and what it said meanwhile is
//      taken then.
//   3  the frame REALLY goes to another page of its app (which carries the library): covered, in the dock's words,
//      when the wait has run out; that page was given no word and no hello, and what it says is not taken.
//   4  the frame goes to a document of its app's origin that ANSWERS the challenge without the word: another
//      challenge lifts nothing; the right challenge with a made-up word ends it at once.
//   5  the frame goes to a document of ANOTHER origin: it hears nothing of the dock's at all, gets no press, and
//      nothing it says is taken; covered when the wait has run out.
//   6  the page says MORE IN ONE DOUBT THAN THE DOCK KEEPS (src/slot.ts `slotHeld`): 64 things are kept, and taken in
//      the order they were said when the answer comes; in the next doubt of the same page 64 are kept again, and the
//      65th ends that doubt at once.
//
// THE DOCK'S WAIT, HELD (parts 2, 4, 5, 6): the walk wraps `setTimeout` in the dock's window so that a wait the dock asks
// for DURING THE FRAME'S LATER LOAD is kept back until the walk lets it go; it then runs its own length. Nothing of
// the dock's page is changed: a browser that is slow to run a timer does the same. Parts 1 and 3 hold nothing.
//
//   node e2e/slot-doubt.mjs <chromium|webkit> [the built page's folder] [a folder for pictures | none]
//
// Build first: in common-lib `vite build --config vite.preferences.config.ts` and `vite build --config
// vite.account.config.ts`, then in this package `vite build` (it writes `dist/`). ONE ENGINE A RUN, one size. A check
// that fails is counted and the walk GOES ON ("== part n" where a part begins; WALK_STOP=1: a part ends at its first
// check that fails; WALK_PARTS="1,3": only those). WALK_ROUNDS: how many times part 1 steps back (8). PLAYWRIGHT_CORE:
// a folder that holds node_modules/playwright-core (nothing is installed or downloaded). It writes nothing but the
// pictures it is asked for.
//
// EVERY CHECK HERE IS TURNED RED BY A FAULT PLANTED IN THE DOCK'S PAGE OR IN THE LIBRARY: slot-doubt-faults.mjs plants
// them and says which fault turns which check red. What the walk only stands on is no check (`need`).
//
// WHAT THIS CANNOT SHOW: an account (who is signed in is this walk's word: nobody), so nothing that is carried to a
// supervisor, and NOT THE APPROVAL WINDOW'S FRAME, which is under the same rule by the same functions (main.ts
// `askProof`, `doubtHears`) and is put up only for an account's app. An app's real page. A real finger. Real Safari:
// Playwright's WebKit is not Safari.
import { existsSync, mkdirSync, readFileSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, distArg = path.join(here, "..", "dist"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/slot-doubt.mjs <chromium|webkit> [the built page's folder] [a folder for pictures | none]");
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
const shots = shotsArg === "none" ? null : path.resolve(shotsArg);
if (shots) mkdirSync(shots, { recursive: true });
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const STOP = process.env.WALK_STOP === "1";
const ONLY = process.env.WALK_PARTS ? new Set(process.env.WALK_PARTS.split(",").map(Number)) : null;
const ROUNDS = Math.max(1, Number(process.env.WALK_ROUNDS ?? 8));
const T = 15000;

/** The made-up network, and what is on it. */
const NETWORK = "walk.test";
const originOf = (app) => `https://${app}.${NETWORK}`;
const HOME = originOf("home");
const APP = "back7";
const OWN = originOf(APP);
const OTHER = originOf("other9");
const PLACE = `/@${APP}/`;
/** The dock's words over a slot whose page went elsewhere (src/slot.ts `leftWords`), written here on their own. */
const LEFT = `${APP}'s page left for another page.`;
const RELOAD = `Reload ${APP}`;

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json", ".webmanifest": "application/manifest+json", ".png": "image/png", ".svg": "image/svg+xml", ".ico": "image/x-icon", ".txt": "text/plain" };
const page = (title, body) => `<!doctype html><html lang="en"><head><meta charset="utf-8" /><meta name="viewport" content="width=device-width, initial-scale=1" /><meta name="color-scheme" content="dark light" /><title>${title}</title></head><body>${body}</body></html>`;
/** The made-up app's page: the library, a button that pushes a place of the page's own, and a field. */
const APP_PAGE = page(
    "A made-up app",
    `<p id="own">A made-up app's page.</p><p><button id="push" type="button">To a place</button> <input id="field" type="text" aria-label="A field" /></p>
<script type="module">
import { account } from "/common/account.js";
let place = 0;
document.getElementById("push").addEventListener("click", () => history.pushState(null, "", "#place=" + ++place));
await account.ready;
document.body.dataset.who = String(account.current);
</script>`,
);
/** Another page of the app, with the library. */
const SECOND_PAGE = page(
    "The made-up app's second page",
    `<p id="second">Another page of the made-up app.</p><p><button id="push" type="button">A button</button></p>
<script type="module">
import { account } from "/common/account.js";
await account.ready;
document.body.dataset.who = String(account.current);
</script>`,
);
/** A document with no library: it says what the walk tells it to (the ears, below, give it `__say`). */
const BARE_PAGE = (what) => page(what, `<p id="bare">${what}: a document that says no hello of its own.</p><p><button id="push" type="button">A button</button></p>`);
const EMPTY = page("nothing", "");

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
 * IN THE DOCK'S DOCUMENT: each `load` of an app's frame element (heard on the way down, so before the dock's own
 * listener), each word of the dock's protocol a window sent it (with the origin the browser reports, the slot whose
 * own frame window sent it, and whether that slot was in doubt as it arrived), each press and key the dock's own
 * document took, each time the dock's cover came up, and each wait of the dock's that the walk held and let go.
 * AND THE HOLD OF THE DOCK'S WAIT (`__holdWait`): a `setTimeout` the dock asks for while a LATER load of an app's frame
 * is being handled is kept back until `__letWaitsGo()`; it then runs its own length.
 *
 * IN A FRAME'S DOCUMENT: the presses and keys it took, each word the dock's window sent it, and `__say` (to the top of
 * the tab, as they are). AND THE HOLD OF THE CHALLENGE (`__holdChallenge`): the dock's `challenge` is kept from the
 * page's library until `__letChallengeGo()`, as a page that is slow to answer would.
 */
const ears = async (context, heard) => {
    await context.exposeBinding("__walkHeard", (_source, what) => void heard.push(what));
    await context.addInitScript(() => {
        const tell = (what) => {
            try {
                window.__walkHeard?.({ ...what, t: performance.now() });
            } catch {
                // (Not told.)
            }
        };
        if (window.top !== window) {
            const got = (window.__got = { presses: 0, keys: 0, heard: [], challenge: undefined, kept: undefined });
            window.addEventListener("pointerdown", () => void got.presses++, true);
            window.addEventListener("keydown", () => void got.keys++, true);
            window.addEventListener(
                "message",
                (event) => {
                    if (event.source !== window.parent) return;
                    const m = event.data;
                    if (!m || m.dock !== 1 || typeof m.type !== "string") return;
                    got.heard.push(m.type);
                    if (m.type !== "challenge") return;
                    got.challenge = m.challenge;
                    if (!window.__holdChallenge) return;
                    event.stopImmediatePropagation();
                    got.kept = { data: m, origin: event.origin };
                },
                true,
            );
            window.__letChallengeGo = () => {
                const kept = got.kept;
                got.kept = undefined;
                window.__holdChallenge = false;
                if (kept) window.dispatchEvent(new MessageEvent("message", { data: kept.data, origin: kept.origin, source: window.parent }));
                return !!kept;
            };
            window.__say = (words) => window.top.postMessage(words, "*");
            return;
        }
        if (!window.location.host.startsWith("home.")) return;
        const slotOf = (source) => {
            for (const f of document.querySelectorAll("#stage > iframe")) if (f.contentWindow === source) return f.dataset.app ?? "";
            return null;
        };
        const doubted = (app) => (app ? (window.__home?.slots?.[app]?.doubted ?? null) : null);
        // (The dock's waits, held: only those it asks for while a later load of an app's frame is handled.)
        const set = window.setTimeout.bind(window);
        let taking = false;
        let waits = [];
        window.setTimeout = (run, ms, ...rest) => {
            if (!taking || typeof run !== "function") return set(run, ms, ...rest);
            waits.push({ run, ms, rest });
            tell({ waitHeld: ms });
            return 0;
        };
        window.__letWaitsGo = () => {
            const go = waits;
            waits = [];
            window.__holdWait = false;
            for (const wait of go)
                set(() => {
                    wait.run(...wait.rest);
                    tell({ waitRan: wait.ms });
                }, wait.ms);
            return go.length;
        };
        const loads = new WeakMap();
        document.addEventListener(
            "load",
            (event) => {
                const frame = event.target;
                if (!(frame instanceof HTMLIFrameElement) || !frame.dataset.app) return;
                const count = (loads.get(frame) ?? 0) + 1;
                loads.set(frame, count);
                tell({ load: frame.dataset.app, count, trusted: event.isTrusted });
                if (count > 1 && window.__holdWait) taking = true;
            },
            true,
        );
        window.addEventListener(
            "message",
            (event) => {
                const m = event.data;
                if (!m || m.dock !== 1 || typeof m.type !== "string") return;
                const slot = slotOf(event.source);
                tell({ said: m.type, origin: event.origin, slot, path: typeof m.path === "string" ? m.path : null, doubted: doubted(slot) });
            },
            true,
        );
        window.addEventListener("pointerdown", (event) => tell({ press: event.target?.id || event.target?.tagName || "", doubted: doubted(window.__home?.active) }), true);
        window.addEventListener("keydown", (event) => tell({ key: event.key, doubted: doubted(window.__home?.active) }), true);
        const watch = () => {
            const stage = document.getElementById("stage");
            const cover = document.getElementById("cover");
            if (!stage || !cover) return;
            // (After the dock's own listener of the same load, which the dock added as it made the frame: the taking ends.)
            const see = (frame) => frame instanceof HTMLIFrameElement && frame.addEventListener("load", () => void (taking = false));
            stage.querySelectorAll("iframe").forEach(see);
            new MutationObserver((changes) => changes.forEach((change) => change.addedNodes.forEach(see))).observe(stage, { childList: true });
            new MutationObserver(() => !cover.hidden && tell({ covered: window.__home?.active ?? "" })).observe(cover, { attributes: true, attributeFilter: ["hidden"] });
        };
        if (document.readyState === "loading") window.addEventListener("DOMContentLoaded", watch);
        else watch();
    });
};

/** A person's browser on the made-up network, at the made-up app's place, with nobody signed in. */
const open = async (browser, tag) => {
    const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, colorScheme: "light" });
    const heard = [];
    const errors = [];
    await ears(context, heard);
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
        if (name === "other9") return url.pathname === "/elsewhere" ? html(BARE_PAGE("Another origin")) : none();
        if (name !== APP) return html(EMPTY);
        if (url.pathname === "/common/account.js") return route.fulfill({ status: 200, contentType: "text/javascript", body: readFileSync(LIBRARY) });
        if (url.pathname.startsWith("/common/")) return none();
        if (url.pathname === "/") return html(APP_PAGE);
        if (url.pathname === "/second") return html(SECOND_PAGE);
        if (url.pathname === "/bare") return html(BARE_PAGE("The app's origin"));
        return none();
    });
    const tab = await context.newPage();
    tab.setDefaultTimeout(T);
    tab.on("pageerror", (error) => errors.push(`a script of a page threw: ${String(error.message).slice(0, 200)}`));
    /** The slot's own frame, whatever document is in it now. */
    const slotFrame = async () => (await tab.locator(`#stage > iframe[data-app="${APP}"]`).elementHandle({ timeout: T })).contentFrame();
    /** The app's place as the dock's document has it now. */
    const spot = () =>
        tab.evaluate((app) => {
            const frame = document.querySelector(`#stage > iframe[data-app="${app}"]`);
            const note = document.getElementById("note");
            const cover = document.getElementById("cover");
            const slot = window.__home?.slots?.[app];
            return {
                frame: !!frame,
                drawn: !!frame && getComputedStyle(frame).visibility !== "hidden" && getComputedStyle(frame).display !== "none",
                inert: !!frame?.inert,
                keys: !!frame && document.activeElement === frame,
                covered: !!cover && !cover.hidden,
                cover: slot?.cover ?? null,
                loads: slot?.loads ?? null,
                worded: slot?.worded ?? null,
                greeted: slot?.greeted ?? null,
                doubted: slot?.doubted ?? null,
                left: (window.__home?.left ?? []).includes(app),
                note: !note || note.hidden ? "" : note.innerText.replace(/\s+/g, " ").trim(),
                reload: !note || note.hidden ? "" : (note.querySelector('[data-do="slot-reload"]')?.textContent ?? ""),
                at: `${location.pathname}${location.search}${location.hash}`,
            };
        }, APP);
    const picture = async (name) => {
        if (!shots) return;
        await tab.screenshot({ path: path.join(shots, `${engine}-${tag}-${name}.png`) }).catch(() => {});
    };
    return { context, errors, t: { page: tab, heard, slotFrame, spot, picture } };
};

/** The dock's page is up for nobody with the made-up app in front and its page come up: greeted, drawn, told. */
const shown = async (t) => {
    await t.page.goto(`${HOME}${PLACE}`);
    const up = await t.page
        .waitForFunction((app) => window.__home?.account === null && window.__home.active === app && window.__home.slots?.[app]?.greeted === true, APP, { timeout: T })
        .then(() => true)
        .catch(() => false);
    if (!need(up, `the page of @${APP} did not come up for somebody who is not signed in (it said no hello to the dock)`)) return undefined;
    const frame = await t.slotFrame();
    await frame.waitForFunction(() => document.body?.dataset.who !== undefined, null, { timeout: T }).catch(() => undefined);
    const spot = await t.spot();
    if (!need(spot.drawn && !spot.inert && !spot.covered && spot.note === "" && spot.at === PLACE && spot.loads === 1, `the page is not what is shown at ${PLACE} after its one load (${JSON.stringify(spot)})`)) return undefined;
    return frame;
};

/** The page's own button is pressed (a real press), and the place it pushed is the dock's address: what the page says is taken. */
const pushed = async (t, frame, n) => {
    await frame.locator("#push").click({ timeout: T });
    return until(async () => (await t.spot()).at === `${PLACE}#place=${n}`, 5000);
};

/** The tab steps back, and the browser fires the frame's next `load` (the `count`-th of its element). Undefined: it did not. */
const steppedBack = async (t, count, ms = 5000) => {
    await t.page.evaluate(() => history.back());
    return until(() => t.heard.find((h) => h.load === APP && h.count === count), ms);
};

/** `frame`'s document asks the dock for something it always answers (a `go` to what is no path: refused), and has heard the answer: whatever the dock sent it before has arrived. */
const answeredSince = async (frame, mark) => {
    await frame.evaluate((path) => window.__say({ dock: 1, type: "go", path }), `not a path ${mark}`);
    return until(() => frame.evaluate(() => window.__got.heard.includes("refused")), 5000);
};

/** The press at a point of the tab, as a person's: the pointer goes there and is pressed. */
const pressAt = async (t, box) => t.page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);

// ---------------------------------------------------------------------
// The parts.

/** 1. THE TAB STEPS BACK OVER A PLACE THE PAGE PUSHED: still shown, still works; several times, measured. */
const back = async (t) => {
    const frame = await shown(t);
    if (!frame) return;
    const box = await frame.locator("#push").boundingBox();
    if (!need(await pushed(t, frame, 1), `the page's own press did not put its place in the dock's address (${(await t.spot()).at})`)) return;
    // (The word as the page heard it for its one load: asked for as its library started, and posted at the frame's load.)
    const wordsAtFirst = await frame.evaluate(() => window.__got.heard.filter((word) => word === "word").length);
    const trips = [];
    /** What did not hold, with the step back it was seen at. The steps go on while the page is shown and works. */
    const notShown = [];
    const notCounted = [];
    const notWorking = [];
    let steps = 0;
    for (let round = 1; round <= ROUNDS; round++) {
        const from = t.heard.length;
        const load = await steppedBack(t, round + 1);
        if (!need(!!load, `step ${round}: this browser fired no later load of the frame's element within five seconds of the step back: what the rule does with one cannot be seen here`)) return;
        // (The dock has ruled: the answer came, or the wait ran out. On a build from before the rule there is no doubt to wait for.)
        await until(async () => (await t.spot()).doubted !== true, 5000);
        const spot = await t.spot();
        steps = round;
        if (!(spot.cover === "" && !spot.left && spot.drawn && !spot.covered && spot.note === "" && spot.greeted === true)) {
            notShown.push(`at step ${round}: ${JSON.stringify(spot)}`);
            break;
        }
        if (!(spot.loads === round + 1 && spot.worded === true)) notCounted.push(`at step ${round}: ${spot.loads} loads, word ${spot.worded}`);
        const proof = t.heard.slice(from).find((h) => h.said === "proof" && h.slot === APP && h.origin === OWN);
        if (proof) trips.push(proof.t - load.t);
        if (round === 1) {
            // FAULT CAUGHT: after the doubt the word is given to whoever asks (`slotAsked` opened), or posted again.
            const answered = await answeredSince(frame, "after the doubt");
            const words = await frame.evaluate(() => window.__got.heard.slice());
            if (need(!!answered, `the page was not answered by the dock after the doubt (${JSON.stringify(words)})`)) {
                await frame.evaluate(() => window.__say({ dock: 1, type: "ask-word" }));
                // (Answered after the asking: whatever the dock said to it has arrived by the second refusal.)
                await frame.evaluate((path) => window.__say({ dock: 1, type: "go", path }), "not a path after asking for the word");
                const twice = await until(() => frame.evaluate(() => window.__got.heard.filter((word) => word === "refused").length >= 2), 5000);
                const after = (await frame.evaluate(() => window.__got.heard.slice())).slice(words.length);
                check(!!twice && !after.includes("word") && words.filter((word) => word === "word").length === wordsAtFirst, `AFTER THE DOUBT THE WORD IS NOT GIVEN AGAIN: not posted at the later load, and a page that asks for it is answered nothing (after asking it heard ${JSON.stringify(after)}; before that ${JSON.stringify(words)})`);
            }
        }
        // (A real press at the button's place, and the place the page then pushed is the dock's address.)
        await pressAt(t, box);
        if (!(await until(async () => (await t.spot()).at === `${PLACE}#place=${round + 1}`, 5000))) {
            const now = await t.spot();
            notWorking.push(`at step ${round}: the dock is at ${now.at}, and the frame is ${now.inert ? "inert" : "not inert"}`);
            break;
        }
    }
    const of = (list) => `${list.length ? `${list[0]}; ` : ""}${steps} of ${ROUNDS} steps back`;
    // FAULT CAUGHT: the later load kills the word (the rule of before); the challenge is not posted; the library does
    // not answer it, or only once, or late; the answer is not taken.
    check(notShown.length === 0, `AFTER EACH STEP BACK AND THE FRAME'S LATER LOAD THE PAGE IS STILL WHAT IS SHOWN: not covered, drawn, nothing of the dock's over it (${of(notShown)})`);
    // FAULT CAUGHT: the later load is not counted (the word could be asked for again).
    check(notCounted.length === 0, `EACH LATER LOAD IS COUNTED, AND THE WORD LIVES (${of(notCounted)})`);
    // FAULT CAUGHT: the slot is shown again but its frame stays inert, or what its page says stays untaken.
    check(notShown.length === 0 && notWorking.length === 0, `AND THE PAGE STILL WORKS AFTER EACH: its button takes the next press, and the place it pushed is the dock's address (${of(notWorking)})`);
    if (notShown.length || notWorking.length) return;
    // FAULT CAUGHT: the document is asked more than once for a load (or on a clock).
    const asked = await frame.evaluate(() => window.__got.heard.filter((word) => word === "challenge").length);
    const loads = t.heard.filter((h) => h.load === APP).length;
    check(asked === loads - 1 && loads === ROUNDS + 1, `THE PAGE WAS ASKED ONCE AT EACH LATER LOAD OF ITS FRAME, and at no other time (${asked} times for ${loads - 1} later loads)`);
    if (trips.length) say(`MEASURED, from the frame's later load to the answer in the dock's window, ${trips.length} times: ${trips.map((ms) => ms.toFixed(1)).join(", ")} ms (slowest ${Math.max(...trips).toFixed(1)} ms)`);
    await t.picture("1-still-shown");
};

/** 2. IN DOUBT: painted, no press, no key, nothing taken; then the answer, and all is as before. */
const doubt = async (t) => {
    const frame = await shown(t);
    if (!frame) return;
    if (!need(await pushed(t, frame, 1), `the page's own press did not put its place in the dock's address (${(await t.spot()).at})`)) return;
    // (The keys are in the page's field, as they are for somebody typing there.)
    await frame.locator("#field").click({ timeout: T });
    const box = await frame.locator("#push").boundingBox();
    const before = await frame.evaluate(() => ({ presses: window.__got.presses, keys: window.__got.keys, focus: document.activeElement?.id ?? "" }));
    await frame.evaluate(() => void (window.__holdChallenge = true));
    await t.page.evaluate(() => void (window.__holdWait = true));
    const from = t.heard.length;
    const load = await steppedBack(t, 2);
    if (!need(!!load, "this browser fired no later load of the frame's element within five seconds of the step back")) return;
    const inDoubt = await until(async () => (await t.spot()).doubted === true, 3000);
    const waitHeld = t.heard.slice(from).find((h) => h.waitHeld !== undefined);
    if (!need(!!inDoubt && !!waitHeld && (await frame.evaluate(() => !!window.__got.kept)), `the slot is not in doubt after the frame's later load, with its wait and the page's answer held by the walk (${JSON.stringify(await t.spot())}; wait ${JSON.stringify(waitHeld)})`)) return;
    // FAULT CAUGHT: the wait for the one answer is long (a document that cannot answer stays drawn under the app's name).
    check(waitHeld.waitHeld > 0 && waitHeld.waitHeld <= 500 && t.heard.slice(from).filter((h) => h.waitHeld !== undefined).length === 1, `THE DOCK WAITS ONCE, AND NOT ABOVE HALF A SECOND, for the one answer (it asked the browser for ${waitHeld.waitHeld} ms, ${t.heard.slice(from).filter((h) => h.waitHeld !== undefined).length} time)`);
    let spot = await t.spot();
    // FAULT CAUGHT: in doubt the frame is hidden, or the dock's cover is put over it (the page blinks at every step back).
    check(spot.drawn && !spot.covered && spot.note === "" && spot.cover === "" && !spot.left, `IN DOUBT THE FRAME STAYS PAINTED: not hidden, and neither the dock's cover nor its words are over it (${JSON.stringify(spot)})`);
    await t.picture("2-in-doubt");
    // FAULT CAUGHT: in doubt the frame still takes presses.
    await pressAt(t, box);
    const landed = await until(() => t.heard.slice(from).find((h) => h.press !== undefined), 1500);
    let now = await frame.evaluate(() => ({ presses: window.__got.presses, keys: window.__got.keys, field: document.getElementById("field").value }));
    spot = await t.spot();
    check(now.presses === before.presses && spot.doubted === true && spot.at === PLACE, `IN DOUBT A PRESS ON THE PAGE'S BUTTON IS NOT GIVEN TO THE PAGE (the page took ${now.presses - before.presses}; ${landed ? `the dock's own document took it, on ${landed.press || "its ground"}` : "no document took it"}; the dock is at ${spot.at})`);
    // FAULT CAUGHT: in doubt the keys stay in the frame.
    await t.page.keyboard.press("x");
    const keyed = await until(() => t.heard.slice(from).find((h) => h.key !== undefined), 1500);
    now = await frame.evaluate(() => ({ presses: window.__got.presses, keys: window.__got.keys, field: document.getElementById("field").value }));
    check(now.keys === before.keys && now.field === "" && !spot.keys, `IN DOUBT A KEY IS NOT GIVEN TO THE PAGE (the page took ${now.keys - before.keys}, its field holds "${now.field}"; ${keyed ? "the dock's own document took it" : "no document took it"})`);
    // FAULT CAUGHT: in doubt what the frame says is taken.
    await frame.evaluate(() => history.pushState(null, "", "#said-in-doubt"));
    const arrived = await until(() => t.heard.slice(from).find((h) => h.said === "route" && h.slot === APP && String(h.path).endsWith("#said-in-doubt")), 5000);
    if (need(!!arrived && arrived.doubted === true, `what the page said in doubt did not reach the dock's document while the slot was in doubt (${JSON.stringify(arrived)})`)) {
        spot = await t.spot();
        check(spot.at === PLACE && spot.doubted === true, `IN DOUBT WHAT THE PAGE SAYS IS NOT TAKEN: the place it said is not the dock's address (${spot.at})`);
    }
    // THE ANSWER: the page's library hears the challenge now.
    const let1 = await frame.evaluate(() => window.__letChallengeGo());
    const lifted = await until(async () => (await t.spot()).doubted === false, 5000);
    spot = await t.spot();
    // FAULT CAUGHT: the answer is not taken, or the slot is not as before after it.
    if (!check(let1 && !!lifted && spot.cover === "" && !spot.left && spot.drawn && !spot.inert && !spot.covered && spot.loads === 2, `WHEN THE WORD COMES BACK WITH THE CHALLENGE THE SLOT IS AS BEFORE: shown, pressable, the load counted (${JSON.stringify(spot)})`)) return;
    // FAULT CAUGHT: what the page said in doubt is dropped when the answer comes (a page's request is lost at every step back).
    const taken = await until(async () => (await t.spot()).at === `${PLACE}#said-in-doubt`, 5000);
    check(!!taken, `WHAT THE PAGE SAID IN DOUBT IS TAKEN WHEN THE ANSWER HAS COME: the place it said is the dock's address (${(await t.spot()).at})`);
    // FAULT CAUGHT: an answer is ruled on when no doubt is open (a second one, with a word that is not the word, kills a page that is shown).
    const second = t.heard.length;
    await frame.evaluate(() => window.__say({ dock: 1, type: "proof", word: "0".repeat(48), challenge: window.__got.challenge }));
    const again = await until(() => t.heard.slice(second).find((h) => h.said === "proof" && h.slot === APP), 5000);
    spot = await t.spot();
    if (need(!!again, "the page's second answer did not reach the dock's document")) check(spot.cover === "" && !spot.left && spot.drawn && !spot.inert && spot.worded === true, `A SECOND ANSWER, WHEN NO DOUBT IS OPEN, CHANGES NOTHING, whatever word it carries (${JSON.stringify({ cover: spot.cover, left: spot.left, drawn: spot.drawn, inert: spot.inert, worded: spot.worded })})`);
    // FAULT CAUGHT: the keys do not come back to a frame that had them (the person has to press in the page first).
    await t.page.keyboard.press("y");
    const keyedAfter = await until(async () => {
        const got = await frame.evaluate(() => ({ keys: window.__got.keys, field: document.getElementById("field").value, focus: document.activeElement?.id ?? "" }));
        return got.keys > now.keys ? got : undefined;
    }, 3000);
    check(!!keyedAfter, `AFTER THE ANSWER THE NEXT KEY IS THE PAGE'S, with no press in it first: the keys are where they were (the page took ${keyedAfter ? keyedAfter.keys - now.keys : 0} key)`);
    if (keyedAfter) say(`where the keys were when they came back to the page: ${before.focus === "field" ? `in its field before the doubt; after it ${keyedAfter.focus === "field" ? "in its field again" : `on its ${keyedAfter.focus || "body"} (the field holds "${keyedAfter.field}")`}` : `on ${before.focus || "its body"} before`}`);
    // FAULT CAUGHT: after the answer the frame stays inert.
    await pressAt(t, box);
    const pressedAfter = await until(async () => (await frame.evaluate(() => window.__got.presses)) > now.presses, 3000);
    check(!!pressedAfter, `AFTER THE ANSWER THE SAME PRESS IS THE PAGE'S AGAIN (the page took ${(await frame.evaluate(() => window.__got.presses)) - now.presses} press)`);
    // THE DOCK'S WAIT RUNS ITS LENGTH NOW, and finds no doubt.
    const ran = t.heard.length;
    await t.page.evaluate(() => window.__letWaitsGo());
    const over = await until(() => t.heard.slice(ran).find((h) => h.waitRan !== undefined), 5000);
    spot = await t.spot();
    // FAULT CAUGHT: the wait that runs out after the answer kills the slot all the same.
    check(!!over && spot.cover === "" && !spot.left && spot.drawn && !spot.inert, `THE WAIT THAT RUNS OUT AFTER THE ANSWER CHANGES NOTHING (${JSON.stringify({ ran: over?.waitRan, cover: spot.cover, left: spot.left, drawn: spot.drawn, inert: spot.inert })})`);
};

/** The dock's cover is over the app's place, in its words, with the one press; and the frame under it is not drawn and not pressable. */
const coveredLeft = (spot) => spot.left && spot.cover === "left" && spot.worded === false && !spot.drawn && spot.inert && spot.covered && spot.note.startsWith(LEFT) && spot.reload === RELOAD;

/** 3. THE FRAME REALLY GOES TO ANOTHER PAGE OF ITS APP, which carries the library: covered; given nothing; nothing taken. */
const leavesOwn = async (t) => {
    const frame = await shown(t);
    if (!frame) return;
    const from = t.heard.length;
    await frame.evaluate(() => window.location.assign("/second"));
    const load = await until(() => t.heard.find((h) => h.load === APP && h.count === 2));
    if (!need(!!load, "the frame's second load was not seen")) return;
    const gone = await until(async () => (await t.spot()).left, 5000);
    const spot = await t.spot();
    // FAULT CAUGHT: a document that cannot answer is left shown (no wait, or the wait ends nothing).
    if (!check(!!gone && coveredLeft(spot), `A FRAME THAT WENT TO ANOTHER PAGE OF ITS APP IS COVERED when the wait has run out, in the dock's words, with the one press ("${spot.note}"; ${JSON.stringify({ cover: spot.cover, left: spot.left, drawn: spot.drawn, inert: spot.inert, worded: spot.worded })})`)) return;
    const covered = t.heard.slice(from).find((h) => h.covered !== undefined);
    if (covered) say(`covered ${(covered.t - load.t).toFixed(0)} ms after the frame's second load (the dock's wait, on the browser's own clock)`);
    await t.picture("3-left");
    const second = await t.slotFrame();
    if (!need((await second.locator("#second").count()) === 1, "the document in the frame is not the app's second page")) return;
    const answered = await answeredSince(second, "from the second page");
    const got = await second.evaluate(() => ({ heard: window.__got.heard, word: window.__psibaseDock?.word, who: document.body.dataset.who }));
    if (need(!!answered && got.heard.includes("challenge"), `the second page was not asked by the dock, or not answered when it asked to go on (${JSON.stringify(got.heard)})`))
        // FAULT CAUGHT: a later document is posted the word, or given it when its library asks, or told who is signed in.
        check(!got.heard.includes("word") && !got.heard.includes("hello") && got.word === undefined, `THE PAGE THE DOCK DID NOT START WAS GIVEN NOTHING: no word (its library asked for it) and no hello; it was asked the challenge (it heard ${JSON.stringify(got.heard)}; it holds ${got.word === undefined ? "no word" : "A WORD"})`);
    // FAULT CAUGHT: a library that holds no word answers the challenge all the same.
    const answers = t.heard.slice(from).filter((h) => h.said === "proof");
    check(answers.length === 0, `AND IT ANSWERED NOTHING: its library holds no word to answer with (${answers.length} answer reached the dock)`);
    // FAULT CAUGHT: what a covered slot's document says is taken.
    const at = (await t.spot()).at;
    await second.evaluate(() => window.__say({ dock: 1, type: "route", path: "/said-after", title: "said after", how: "moved" }));
    const arrived = await until(() => t.heard.slice(from).find((h) => h.said === "route" && h.path === "/said-after"), 5000);
    if (need(!!arrived, "what the second page said did not reach the dock's document")) check((await t.spot()).at === at && !at.includes("said-after"), `WHAT IT SAYS IS NOT TAKEN: the dock's address is as it was (${(await t.spot()).at})`);
};

/** 4. A DOCUMENT OF THE APP'S ORIGIN THAT ANSWERS WITHOUT THE WORD: another challenge lifts nothing; the right one with a made-up word ends it at once. */
const answersWrong = async (t) => {
    const frame = await shown(t);
    if (!frame) return;
    await t.page.evaluate(() => void (window.__holdWait = true));
    const from = t.heard.length;
    await frame.evaluate(() => window.location.assign("/bare"));
    const inDoubt = await until(async () => (await t.spot()).doubted === true, T);
    const bare = await t.slotFrame();
    const asked = await until(() => bare.evaluate(() => window.__got?.challenge).catch(() => undefined), 5000);
    if (!need(!!inDoubt && typeof asked === "string" && asked.length > 0 && (await bare.locator("#bare").count()) === 1 && !!t.heard.slice(from).find((h) => h.waitHeld !== undefined), `the slot is not in doubt with the bare document asked the challenge and the dock's wait held (${JSON.stringify(await t.spot())}, asked ${JSON.stringify(asked)})`)) return;
    const made = "0".repeat(asked.length);
    // FAULT CAUGHT: an answer is taken for its word alone, or for being an answer.
    await bare.evaluate(([word, challenge]) => window.__say({ dock: 1, type: "proof", word, challenge }), [made, "1".repeat(asked.length)]);
    await bare.evaluate((challenge) => window.__say({ dock: 1, type: "proof", challenge }), asked.slice(0, -1));
    const first = await until(() => t.heard.slice(from).filter((h) => h.said === "proof").length >= 2, 5000);
    let spot = await t.spot();
    if (need(!!first, "the bare document's answers did not reach the dock's document")) check(spot.doubted === true && !spot.left && spot.cover === "", `AN ANSWER WITH ANOTHER CHALLENGE LIFTS NOTHING AND ENDS NOTHING: the slot is in doubt still (${JSON.stringify({ doubted: spot.doubted, left: spot.left, cover: spot.cover })})`);
    // FAULT CAUGHT: a window that is not the slot's own frame window is heard as the slot's (here a frame INSIDE the
    // document, of the app's origin, with the right challenge: ruled on, its made-up word would end the doubt).
    const inner = t.heard.length;
    await bare.evaluate(([word, challenge]) => {
        const within = document.createElement("iframe");
        within.srcdoc = `<script>top.postMessage(${JSON.stringify({ dock: 1, type: "proof", word, challenge })}, "*")</scr${""}ipt>`;
        document.body.append(within);
    }, [made, asked]);
    const fromWithin = await until(() => t.heard.slice(inner).find((h) => h.said === "proof" && h.slot === null && h.origin === OWN), 5000);
    spot = await t.spot();
    if (need(!!fromWithin, "the answer of the frame inside the document did not reach the dock's document from a window that is no slot's")) check(spot.doubted === true && !spot.left && spot.cover === "", `AN ANSWER FROM ANOTHER WINDOW THAN THE SLOT'S OWN FRAME IS NOT HEARD, with the right challenge too (${JSON.stringify({ doubted: spot.doubted, left: spot.left, cover: spot.cover })})`);
    // FAULT CAUGHT: a wrong word with the right challenge is let pass (it lifts the doubt), or is only ignored.
    await bare.evaluate(([word, challenge]) => window.__say({ dock: 1, type: "proof", word, challenge }), [made, asked]);
    const gone = await until(async () => (await t.spot()).left, 5000);
    spot = await t.spot();
    const ranOut = t.heard.slice(from).some((h) => h.waitRan !== undefined);
    check(!!gone && coveredLeft(spot) && !ranOut, `THE RIGHT CHALLENGE WITH A WORD THAT IS NOT THE WORD ENDS IT AT ONCE: covered, in the dock's words, while the dock's wait has not run (${JSON.stringify({ cover: spot.cover, left: spot.left, drawn: spot.drawn, inert: spot.inert, waitRan: ranOut })}; "${spot.note}")`);
    // (And the wait, let go, finds a dead slot.)
    const ran = t.heard.length;
    await t.page.evaluate(() => window.__letWaitsGo());
    await until(() => t.heard.slice(ran).find((h) => h.waitRan !== undefined), 5000);
    spot = await t.spot();
    need(coveredLeft(spot), `the slot is not covered after the dock's wait ran (${JSON.stringify(spot)})`);
};

/** 5. THE FRAME GOES TO A DOCUMENT OF ANOTHER ORIGIN: it hears nothing, gets no press, nothing it says is taken; covered when the wait has run. */
const leavesOther = async (t) => {
    const frame = await shown(t);
    if (!frame) return;
    const box = await frame.locator("#push").boundingBox();
    await t.page.evaluate(() => void (window.__holdWait = true));
    const from = t.heard.length;
    await frame.evaluate((to) => window.location.assign(to), `${OTHER}/elsewhere`);
    const inDoubt = await until(async () => (await t.spot()).doubted === true, T);
    const other = await t.slotFrame();
    if (!need(!!inDoubt && (await other.locator("#bare").count()) === 1 && (await other.evaluate(() => window.location.origin)) === OTHER && !!t.heard.slice(from).find((h) => h.waitHeld !== undefined), `the slot is not in doubt with the other origin's document in its frame and the dock's wait held (${JSON.stringify(await t.spot())})`)) return;
    let spot = await t.spot();
    say(`in doubt the other origin's document is ${spot.drawn ? "PAINTED in the app's place (no press, no key; for as long as the dock's wait)" : "not painted"}`);
    await t.picture("5-other-in-doubt");
    // FAULT CAUGHT: in doubt the frame takes presses (here they would be another site's).
    await pressAt(t, box);
    await until(() => t.heard.slice(from).find((h) => h.press !== undefined), 1500);
    const presses = await other.evaluate(() => window.__got.presses);
    check(presses === 0 && spot.inert && !spot.keys, `IN DOUBT THE OTHER ORIGIN'S DOCUMENT GETS NO PRESS (it took ${presses}; the frame is ${spot.inert ? "inert" : "NOT inert"})`);
    // FAULT CAUGHT: anything the other origin says is taken (an answer, a hello, a place).
    const at = spot.at;
    await other.evaluate(() => {
        window.__say({ dock: 1, type: "proof", word: "0".repeat(48), challenge: "0".repeat(48) });
        window.__say({ dock: 1, type: "hello", word: "0".repeat(48), path: "/" });
        window.__say({ dock: 1, type: "route", path: "/said-elsewhere", title: "elsewhere", how: "moved" });
    });
    const arrived = await until(() => t.heard.slice(from).find((h) => h.said === "route" && h.path === "/said-elsewhere" && h.origin === OTHER), 5000);
    spot = await t.spot();
    if (need(!!arrived, "what the other origin's document said did not reach the dock's document")) check(spot.doubted === true && !spot.left && spot.at === at, `NOTHING THE OTHER ORIGIN SAYS IS TAKEN OR ENDS THE DOUBT: an answer, a hello, a place (${JSON.stringify({ doubted: spot.doubted, left: spot.left, at: spot.at })})`);
    // THE DOCK'S WAIT RUNS ITS LENGTH NOW.
    const ran = t.heard.length;
    const let1 = await t.page.evaluate(() => performance.now());
    await t.page.evaluate(() => window.__letWaitsGo());
    const gone = await until(async () => (await t.spot()).left, 5000);
    spot = await t.spot();
    // FAULT CAUGHT: a document that cannot answer is left shown.
    check(!!gone && coveredLeft(spot), `A FRAME THAT WENT TO ANOTHER ORIGIN IS COVERED when the wait has run out, in the dock's words, with the one press ("${spot.note}"; ${JSON.stringify({ cover: spot.cover, left: spot.left, drawn: spot.drawn, inert: spot.inert })})`);
    const covered = t.heard.slice(ran).find((h) => h.covered !== undefined);
    if (covered) say(`covered ${(covered.t - let1).toFixed(0)} ms after the walk let the dock's wait go`);
    await t.picture("5-other-left");
    // FAULT CAUGHT: the challenge (or the word) is posted for any origin: the browser then hands it to this document.
    const got = await other.evaluate(() => ({ heard: window.__got.heard, presses: window.__got.presses }));
    check(got.heard.length === 0, `THE OTHER ORIGIN'S DOCUMENT HEARD NOTHING OF THE DOCK'S: no word, no hello, not the challenge (it heard ${JSON.stringify(got.heard)})`);
    await pressAt(t, box);
    await until(() => t.heard.slice(ran).find((h) => h.press !== undefined), 1500);
    need((await other.evaluate(() => window.__got.presses)) === 0, "the covered frame took a press");
};

/** The slot's later load, its `count`-th, with the page's answer and the dock's wait held by the walk: in doubt. False: it is not (said). */
const doubtHeld = async (t, frame, count) => {
    await frame.evaluate(() => void (window.__holdChallenge = true));
    await t.page.evaluate(() => void (window.__holdWait = true));
    if (!need(!!(await steppedBack(t, count)), "this browser fired no later load of the frame's element within five seconds of the step back")) return false;
    const inDoubt = await until(async () => (await t.spot()).doubted === true, 3000);
    return need(!!inDoubt && (await frame.evaluate(() => !!window.__got.kept)), `the slot is not in doubt after the frame's later load, with the page's answer held by the walk (${JSON.stringify(await t.spot())})`);
};

/** What the dock's document heard the slot's own window say, in doubt, since `from`. */
const saidInDoubt = (t, from) => t.heard.slice(from).filter((h) => h.said !== undefined && h.said !== "proof" && h.slot === APP && h.origin === OWN && h.doubted === true);

/**
 * The page's document says places to the dock, as its library does when the page moved (nothing is added to the
 * browser's history), UNTIL THE DOCK HAS HEARD `count` THINGS OF IT IN THIS DOUBT (whatever the page's library said by
 * itself in the doubt is among them). The last place it said, or undefined: the dock did not hear that many.
 */
const saysUpTo = async (t, frame, from, count, tag) => {
    const more = count - saidInDoubt(t, from).length;
    if (more < 1) return undefined;
    await frame.evaluate(([more, tag]) => {
        for (let n = 1; n <= more; n++) window.__say({ dock: 1, type: "route", path: `/${tag}-${n}`, title: "a place", how: "moved" });
    }, [more, tag]);
    return (await until(() => saidInDoubt(t, from).length === count, 5000)) ? `/${tag}-${more}` : undefined;
};

/** 6. MORE IS SAID IN ONE DOUBT THAN THE DOCK KEEPS: 64 things are kept, and taken in their order at the answer; the 65th ends the doubt. */
const saysMuch = async (t) => {
    const frame = await shown(t);
    if (!frame) return;
    const box = await frame.locator("#push").boundingBox();
    if (!need(await pushed(t, frame, 1), `the page's own press did not put its place in the dock's address (${(await t.spot()).at})`)) return;
    // THE FIRST DOUBT: 64 things.
    let from = t.heard.length;
    if (!(await doubtHeld(t, frame, 2))) return;
    const last = await saysUpTo(t, frame, from, 64, "kept");
    let spot = await t.spot();
    if (!need(!!last, `the dock's document did not hear 64 things of the page in this doubt (${saidInDoubt(t, from).length}; ${JSON.stringify(spot)})`)) return;
    // FAULT CAUGHT: the doubt is ended by fewer things than 64 (a page that says a few things as the tab steps back is covered).
    check(spot.doubted === true && !spot.left && spot.cover === "" && spot.at === PLACE, `64 THINGS THE PAGE SAYS IN ONE DOUBT ARE KEPT: the slot is in doubt still, and none of them is taken yet (${JSON.stringify({ doubted: spot.doubted, left: spot.left, cover: spot.cover, at: spot.at })})`);
    await frame.evaluate(() => window.__letChallengeGo());
    const lifted = await until(async () => (await t.spot()).doubted === false, 5000);
    const taken = await until(async () => (await t.spot()).at === `${PLACE}${last.slice(1)}`, 5000);
    spot = await t.spot();
    // FAULT CAUGHT: what was kept is not taken in the order it was said (the dock ends at a place the page had left).
    if (!check(!!lifted && !!taken && spot.cover === "" && !spot.left, `WHEN THE ANSWER HAS COME ALL THAT WAS KEPT IS TAKEN, IN THE ORDER IT WAS SAID: the dock's address is the last place the page said (${spot.at}; ${JSON.stringify({ doubted: spot.doubted, left: spot.left, cover: spot.cover })})`)) return;
    // THE NEXT DOUBT of the same page: 64 things again, and one more.
    await pressAt(t, box);
    if (!need(await until(async () => (await t.spot()).at === `${PLACE}#place=2`, 5000), `the page's next press did not put its place in the dock's address (${(await t.spot()).at})`)) return;
    from = t.heard.length;
    if (!(await doubtHeld(t, frame, 3))) return;
    const at = (await t.spot()).at;
    const again = await saysUpTo(t, frame, from, 64, "next");
    spot = await t.spot();
    // FAULT CAUGHT: what was kept in an earlier doubt is counted in the next (a page is covered at a later step back for what it said at an earlier one).
    if (!check(!!again && spot.doubted === true && !spot.left && spot.cover === "" && spot.at === at, `IN THE NEXT DOUBT 64 THINGS ARE KEPT AGAIN: what was said in an earlier doubt is not counted (the dock heard ${saidInDoubt(t, from).length} in this one; ${JSON.stringify({ doubted: spot.doubted, left: spot.left, cover: spot.cover, at: spot.at })})`)) return;
    await frame.evaluate(() => window.__say({ dock: 1, type: "route", path: "/one-more", title: "a place", how: "moved" }));
    const gone = await until(async () => (await t.spot()).left, 5000);
    spot = await t.spot();
    const ranOut = t.heard.slice(from).some((h) => h.waitRan !== undefined);
    // FAULT CAUGHT: there is no bound (a document in the frame makes the dock keep whatever it says, for the length of the wait).
    check(!!gone && coveredLeft(spot) && !ranOut && spot.at === at, `THE 65TH THING SAID IN ONE DOUBT ENDS IT AT ONCE: covered, in the dock's words, while the dock's wait has not run, and nothing of the 65 is taken (${JSON.stringify({ cover: spot.cover, left: spot.left, drawn: spot.drawn, inert: spot.inert, doubted: spot.doubted, waitRan: ranOut, at: spot.at })}; "${spot.note}")`);
    // (And the page's answer, come after, and the dock's two waits, let go, find a dead slot.)
    const answered = t.heard.length;
    await frame.evaluate(() => window.__letChallengeGo());
    const proof = await until(() => t.heard.slice(answered).find((h) => h.said === "proof" && h.slot === APP), 5000);
    await t.page.evaluate(() => window.__letWaitsGo());
    await until(() => t.heard.slice(answered).filter((h) => h.waitRan !== undefined).length >= 2, 5000);
    spot = await t.spot();
    if (gone) need(!!proof && coveredLeft(spot) && spot.at === at, `the slot is not covered still after the page's late answer and the dock's waits (${JSON.stringify(spot)})`);
};

const part = (name, steps) => async (browser) => {
    where = `${engine} ${name}`;
    const { context, t, errors } = await open(browser, name.replace(/[^a-z0-9]+/gi, "-"));
    try {
        await steps(t);
        // FAULT CAUGHT: the dock's page, or the library, throws on the way.
        check(errors.length === 0, `nothing threw, and nothing was asked of another network (${JSON.stringify(errors)})`);
    } finally {
        await context.close();
    }
};
const parts = [
    part("a step back over a place the page pushed", back),
    part("in doubt", doubt),
    part("the frame goes to another page of its app", leavesOwn),
    part("an answer without the word", answersWrong),
    part("the frame goes to another origin", leavesOther),
    part("more is said in one doubt than the dock keeps", saysMuch),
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
    browser = await pw[engine].launch({ headless: true });
    console.log(`== ${engine} ${browser.version()}  the dock's page of ${path.relative(process.cwd(), dist) || "."}  on the made-up network ${NETWORK}`);
    for (const [n, one] of parts.entries()) {
        if (ONLY && !ONLY.has(n + 1)) continue;
        console.log(`== part ${n + 1}`);
        try {
            await one(browser);
        } catch (error) {
            if (error instanceof Stopped) continue;
            check(false, `the walk could not go on: ${String(error?.stack ?? error).split("\n").slice(0, 3).join(" | ")}`);
        }
    }
} catch (error) {
    if (!(error instanceof Stopped)) throw error;
} finally {
    clearTimeout(tooLong);
    await browser?.close().catch(() => {});
}
console.log(`\n${bad ? `${bad} FAILED` : "all ok"}: ${held} held${bad ? `, ${bad} did not` : ""} (${engine}; ${((Date.now() - from) / 1000).toFixed(1)} s)`);
process.exit(bad ? 1 : 0);
