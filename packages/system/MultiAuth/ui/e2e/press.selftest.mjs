// THE RULES OF A PRESS (./press.mjs), CHECKED WITHOUT A CHAIN. The pages are strings (nothing is listened on and
// nothing leaves the machine); what is pressed is pressed by the library's own `press`, as the walks press.
//
// WHAT IT IS ABOUT. A thing that slides in is drawn at its CLOSED place for its first frames after it is told to
// open, and for as long as its transition's delay. Home's network panel stood so for 10 to 13 ms on a node: two
// looks that found its row "Home" at the same place called that rest, and the row was pressed above the window
// (once in two runs in Playwright's WebKit at 390x844). Here the panels are Home's own (its rules, copied below)
// and their motion is made to begin 400 ms late, which makes that happen every time.
//
//   1-5    Home's two panels, in a narrow window and a wide one, late, and one as it is: the row is pressed once
//          its panel has come to rest;
//   6      an app's frame that comes down late: the same for a press in a frame;
//   7      a drawer moved by a script, frame by frame (no animation to ask about): pressed at rest all the same;
//   8-9    a row that never comes into the window (the page's fault), and one whose motion has not begun when the
//          wait's limit runs out: pressed all the same, and said, once: a RED;
//   10-12  what is NOT waited for: an animation that never ends, one that has ended and is kept, a paused one.
//
// AND A ROW THAT ITS PAGE DRAWS ANEW (gofractally/psibase#2758). Home puts the rows of its account menu anew whenever
// what they say changes. A row that was found and is then put anew is in the page no longer: asked where it is, it
// says the window's corner, and the bar that is drawn there was called "over it" (a red that was the walk's, once in
// seven openings on a node).
//
//   13-14  a row put anew between its finding and the asking, at any one asking a press makes, and at any two in a
//          row (`underTheLook` makes it happen): pressed once, where the new row is, and nothing is said;
//   15-16  a menu drawn anew again and again: its row is pressed once the menu is drawn for good
//          (`menuDrawnForGood`), and one that never is ends the wait at its limit, said;
//   17     a row with something really drawn over it: a RED all the same, once;
//   18     a row taken out for good: "not drawn", said once, after one limit, and nothing else.
//
// AND A BUTTON THAT TAKES NO PRESS YET (gofractally/psibase#2945). A page that asks a person to decide draws its
// answering buttons disabled until they have stood still for a moment. A person waits for such a button; a press that
// asked once whether it is enabled, and gave up, failed its walk at a button that was about to take the press.
//
//   19     a button in an app's frame, drawn disabled, that takes a press a while later: waited for, and pressed
//          once, when it does;
//   20     a button that never takes a press: said, in words that say so, when the wait handed in runs out, and
//          nothing is pressed.
//
//   PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core> [ENGINE=webkit] node press.selftest.mjs
//   CHROME=<path> for another Chromium. Run it in both engines (Playwright's WebKit is not Safari).
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { REST_MS, T, check, menuDrawnForGood, press, reds } from "./press.mjs";

if (!process.env.PLAYWRIGHT_CORE || !fs.existsSync(path.join(process.env.PLAYWRIGHT_CORE, "node_modules/playwright-core"))) {
    console.error("not started: PLAYWRIGHT_CORE names a directory that holds node_modules/playwright-core (see the top of this file)");
    process.exit(2);
}
const { chromium, webkit } = createRequire(path.join(process.env.PLAYWRIGHT_CORE, "/"))("playwright-core");
const ENGINE = process.env.ENGINE === "webkit" ? "webkit" : "chromium";
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const NARROW = { width: 390, height: 844 }, WIDE = { width: 1280, height: 800 }; // prettier-ignore
/** How late the motion is made to begin (ms): the time a panel is drawn at its closed place after it is told to open. */
const LATE = 400;
/** A case that has not ended by then has failed (the longest takes two of the library's limits). */
const CASE_MS = 20000;
/** A menu that is drawn anew again and again is drawn anew at every so many drawn frames: one that has been the same for fewer is not drawn for good. */
const ANEW_EVERY = 6;
/** How many askings of a press are each made the one at which the row is put anew (a press makes fewer). */
const ASKINGS = 8;
/** For how long a button that takes no press yet is drawn disabled (ms), counted from when the case tells its page. */
const HELD = 600;

// ------------------------------------------------------------------ the pages
// HOME'S OWN RULES for what its bar opens, COPIED from packages/user/Home/ui/src/dock.css: the bar's height
// (`--bar-h`, `--top`), `.panel`, `.panel.open`, `#panel-net`, `#panel-me` (both rules), and the two rules of a
// narrow window (`body[data-width="narrow"] #panel-net, …` and the same with `.open`); `#panel-intro` is left out
// of their selectors. The bar itself, the rows and the colours are stand-ins.
const HOME = `
:root { --bar-h: 44px; --top: calc(var(--bar-h) + env(safe-area-inset-top, 0px)); --bar: #fff; --line: #d5d9df; --shadow: 0 8px 30px rgba(0, 0, 0, .2); }
.panel { position: fixed; z-index: 26; top: calc(var(--top) + 4px); width: 270px; max-width: calc(100vw - 16px); max-height: calc(100% - var(--top) - 12px); overflow: auto; overscroll-behavior: contain; padding: 6px;
    background: var(--bar); border: 1px solid var(--line); border-radius: 12px; box-shadow: var(--shadow);
    transform: translateY(-10px); opacity: 0; visibility: hidden; transition: transform .16s ease-out, opacity .16s ease-out, visibility 0s .16s; }
.panel.open { transform: none; opacity: 1; visibility: visible; transition: transform .16s ease-out, opacity .16s ease-out; }
#panel-net { left: calc(8px + env(safe-area-inset-left, 0px)); }
#panel-me { right: calc(8px + env(safe-area-inset-right, 0px)); width: 290px; }
#panel-me { width: 300px; }
body[data-width="narrow"] #panel-net, body[data-width="narrow"] #panel-me { top: var(--top); left: 0; right: 0; width: auto; max-width: none; max-height: calc(100% - var(--top) - env(safe-area-inset-bottom, 0px)); padding: 8px calc(8px + env(safe-area-inset-right, 0px)) 8px calc(8px + env(safe-area-inset-left, 0px));
    border: 0; border-bottom: 1px solid var(--line); border-radius: 0 0 16px 16px; transform: translateY(-105%); opacity: 1; transition: transform .18s ease-out, visibility 0s .18s; }
body[data-width="narrow"] #panel-net.open, body[data-width="narrow"] #panel-me.open { transform: none; transition: transform .18s ease-out; }
`;
const STAND_INS = `
body { margin: 0; font: 15px system-ui, sans-serif; }
#top { position: fixed; z-index: 30; top: 0; left: 0; right: 0; height: var(--top); display: flex; justify-content: space-between; background: var(--bar); }
#top button { height: 44px; min-width: 44px; }
.row { display: block; width: 100%; min-height: 36px; }
body[data-width="narrow"] .row { min-height: 84px; }
`;
/**
 * A PAGE AS HOME'S: the bar with its two buttons, each of which gives its panel `open` when pressed, and the two
 * panels with their rows. `late`: the panels' motion begins that many ms after they are told to open. `open`: the
 * panel that is open from the start (it has not moved). `more`: rules after Home's. `window.seen`: each press of a
 * panel's row, with how its panel was drawn at that moment, which drawing of the rows the row was of (`drawn`: 0,
 * the first) and whether the rows were still being drawn anew (`drawing`).
 * THE ROWS OF A PANEL ARE PUT ANEW by `window.anew(id, above)`, as Home's `fillPanel` puts them when what they say
 * changes: every row is a new element, and the ones before are in the page no longer (`above`: so many rows more
 * over "Home", which moves it down). `window.again(id, times, every)`: anew at every `every`-th drawn frame,
 * `times` times, each time with one row more. `window.gone(id)`: the row "Home" is taken out, and none is put back.
 */
const home = ({ narrow, late = 0, open = "", more = "" }) => `<!doctype html><meta charset="utf-8"><style>${HOME}${STAND_INS}${more}</style>
<body data-width="${narrow ? "narrow" : "wide"}">
<div id="top"><button id="net" type="button">Network</button><button id="me" type="button">Me</button></div>
${["net", "me"].map((id) => `<div class="panel${open === id ? " open" : ""}" id="panel-${id}"${late ? ` style="transition-delay: ${late}ms !important"` : ""}><button class="row" type="button" data-do="first">Home</button><button class="row" type="button" data-do="second">Another</button><button class="row" type="button" data-do="third">A third</button></div>`).join("\n")}
<script>
    window.seen = [];
    for (const id of ["net", "me"]) document.getElementById(id).addEventListener("click", () => document.getElementById("panel-" + id).classList.add("open"));
    document.addEventListener("click", (e) => {
        const row = e.target.closest(".panel [data-do]");
        if (!row) return;
        const drawn = getComputedStyle(row.closest(".panel"));
        window.seen.push({ row: row.dataset.do, transform: drawn.transform, opacity: drawn.opacity, drawn: Number(row.dataset.drawn ?? 0), drawing: window.drawing === true });
    }, true);
    window.drawn = 0;
    window.anew = (id, above) => {
        window.drawn += 1;
        const panel = document.getElementById("panel-" + id);
        const rows = [...panel.querySelectorAll("[data-do]")].map((row) => row.cloneNode(true));
        for (const row of rows) row.dataset.drawn = window.drawn;
        panel.replaceChildren(...Array.from({ length: above ?? 0 }, (_, n) => Object.assign(document.createElement("div"), { className: "row", textContent: "Role " + (n + 1) })), ...rows);
    };
    window.again = (id, times, every) => {
        window.drawing = true;
        let frames = 0, done = 0;
        const frame = () => {
            frames += 1;
            if (frames % every === 0) window.anew(id, ++done);
            if (done < times) requestAnimationFrame(frame);
            else window.drawing = false;
        };
        requestAnimationFrame(frame);
    };
    window.gone = (id) => document.querySelector("#panel-" + id + ' [data-do="first"]').remove();
</script>`;
/** An app's frame that comes down from under the bar as Home's narrow panels do (the same transform and transition), `late` ms after it is told to. Its page's `window.seen`: how the frame was drawn at each press of its button. */
const FRAMED = `<!doctype html><meta charset="utf-8"><style>
body { margin: 0; }
#top { position: fixed; z-index: 30; top: 0; left: 0; right: 0; height: 44px; background: #fff; }
#top button { height: 44px; }
#app { position: fixed; top: 44px; left: 0; width: 100%; height: 300px; border: 0; transform: translateY(-105%); transition: transform .18s ease-out ${LATE}ms; }
#app.open { transform: none; }
</style>
<div id="top"><button id="show" type="button">Show the app</button></div>
<iframe id="app" name="app" srcdoc="<body style='margin: 0'><button id='go' type='button' style='height: 44px'>Go</button><script>window.seen = []; document.getElementById('go').addEventListener('click', () => window.seen.push(getComputedStyle(frameElement).transform));</script>"></iframe>
<script>document.getElementById("show").addEventListener("click", () => document.getElementById("app").classList.add("open"));</script>`;
/** A drawer that a script moves down from above the window, a step at each of 30 frames. `window.seen`: whether it was moving at each press of its row. */
const SCRIPTED = `<!doctype html><meta charset="utf-8"><style>
body { margin: 0; }
#top { position: fixed; z-index: 30; top: 0; left: 0; right: 0; height: 44px; background: #fff; }
#top button { height: 44px; }
#drawer { position: fixed; left: 0; right: 0; top: -400px; height: 200px; background: #eee; }
#row { display: block; width: 100%; height: 44px; }
</style>
<div id="top"><button id="show" type="button">Show the drawer</button></div>
<div id="drawer"><button id="row" type="button">Home</button></div>
<script>
    window.seen = [];
    let moving = false;
    document.getElementById("show").addEventListener("click", () => {
        let n = 0;
        moving = true;
        const step = () => {
            n += 1;
            document.getElementById("drawer").style.top = (-400 + (444 * n) / 30) + "px";
            if (n < 30) requestAnimationFrame(step);
            else moving = false;
        };
        requestAnimationFrame(step);
    });
    document.getElementById("row").addEventListener("click", () => window.seen.push(moving ? "moving" : "at rest"));
</script>`;
/**
 * A page that asks: a button in an app's frame, both at rest, the button DRAWN DISABLED. `live(ms)` in the frame: it
 * takes a press `ms` from then (never, unless told). The frame's `window.seen`: each press its button took.
 */
const ASKING = `<!doctype html><meta charset="utf-8"><style>
body { margin: 0; }
#app { position: fixed; top: 44px; left: 0; width: 100%; height: 300px; border: 0; }
</style>
<iframe id="app" name="app" srcdoc="<body style='margin: 0'><button id='go' type='button' disabled style='height: 44px'>Continue</button><script>window.seen = []; const go = document.getElementById('go'); go.addEventListener('click', () => window.seen.push('pressed')); window.live = (ms) => setTimeout(() => (go.disabled = false), ms);</script>"></iframe>`;

// ------------------------------------------------------------------ the cases
const counts = { ok: 0, fail: 0 };
const browser = ENGINE === "webkit" ? await webkit.launch({ headless: true }) : await chromium.launch({ executablePath: exe, headless: true });
/** One case: a window of its own, a page, and no longer than CASE_MS. */
const run = async (name, viewport, fn) => {
    const context = await browser.newContext({ viewport, reducedMotion: "no-preference" });
    const p = { tag: `[${ENGINE} ${viewport.width}x${viewport.height}]`, presses: 0 };
    const from = Date.now();
    let timer;
    try {
        const work = fn(await context.newPage(), p);
        work.catch(() => {});
        const said = await Promise.race([work, new Promise((_, late) => (timer = setTimeout(() => late(new Error(`not ended in ${CASE_MS / 1000} s`)), CASE_MS)))]);
        counts.ok += 1;
        console.log(`ok   ${p.tag} ${name} — ${said} (${((Date.now() - from) / 1000).toFixed(1)} s)`);
    } catch (e) {
        counts.fail += 1;
        console.log(`FAIL ${p.tag} ${name} — ${String(e?.message ?? e).split("\n")[0].slice(0, 600)}`);
    } finally {
        clearTimeout(timer);
        await context.close().catch(() => {});
    }
};
/** As the library's `homeScreen` and `fromAccountMenu` go: the bar's button, its panel `open`, then the panel's row. How long the press of the row took. */
const byThePanel = async (p, page, id) => {
    await press(p, page, page, `#${id}`, "the bar's button");
    await page.waitForSelector(`#panel-${id}.open`, { timeout: T });
    const from = Date.now();
    await press(p, page, page, `#panel-${id}.open [data-do="first"]:visible`, "the panel's row");
    return Date.now() - from;
};
/** The panel's row was pressed, once, with its panel drawn open and at rest at that moment, and no RED was said since `before`. */
const pressedAtRest = async (page, before) => {
    check(reds.length === before, `a RED was said: ${reds.slice(before).join(" | ")}`);
    const seen = await page.evaluate(() => window.seen);
    check(seen.length === 1 && seen[0].row === "first", `what was pressed in the panel is ${JSON.stringify(seen)}, not its row "Home" once`);
    check(seen[0].transform === "none" && seen[0].opacity === "1", `the row was pressed with its panel drawn at transform ${seen[0].transform}, opacity ${seen[0].opacity}: not at rest`);
};
/**
 * The panel's row was said NOT IN THE WINDOW since `before`, once, before anything else was. (A second RED follows
 * it by the same rule: at the row's centre, outside the window, nothing of the page is on top.)
 */
const oneRed = (before) => {
    const said = reds.slice(before);
    const out = said.filter((one) => one.includes("NOT IN THE WINDOW without scrolling:"));
    check(out.length === 1 && said[0] === out[0] && out[0].includes(': the panel\'s row: "Home" at y -') && out[0].endsWith(" of 844"), `said as RED: ${said.length ? said.join(" | ") : "nothing"}`);
    return `said: ${out[0]}`;
};
/**
 * A ROW THAT ITS PAGE PUTS ANEW UNDER THE LOOK, MADE TO HAPPEN. Whatever is asked of an element in two steps (it is
 * found, then it is asked: a locator's `evaluate`, `boundingBox` and `elementHandle(s)` are each that) can have its
 * page draw between the two. On a node that is a round trip wide; here the press is handed a locator that stands in
 * for the row's own (`row`) and makes each of those askings in its two steps, and between the two, at the askings
 * numbered `from` to `from + times - 1`, has the page do `window[does]("me")`. Everything else is the row's own
 * locator's. `told`: how many such askings the press made, and how often the page did it.
 */
const underTheLook = (page, loc, { from, times = 1, does = "anew" }) => {
    const told = { asked: 0, did: 0 };
    const between = async () => {
        told.asked += 1;
        if (told.asked < from || told.asked >= from + times) return;
        await page.evaluate((does) => window[does]("me"), does);
        told.did += 1;
    };
    const found = async () => {
        const one = await loc.elementHandle();
        await between();
        return one;
    };
    const twoSteps = {
        elementHandle: found,
        elementHandles: async () => {
            const all = await loc.elementHandles();
            await between();
            return all;
        },
        evaluate: async (fn, arg) => (await found()).evaluate(fn, arg),
        boundingBox: async () => (await found()).boundingBox(),
    };
    return { row: new Proxy(loc, { get: (real, name) => twoSteps[name] ?? (typeof real[name] === "function" ? real[name].bind(real) : real[name]) }), told };
};
/** Home's account menu, open from the start and at rest, in a wide window: the page, and the locator of its row "Home". */
const menuOpen = async (page, more = "") => {
    await page.setContent(home({ narrow: false, open: "me", more }));
    return page.locator('#panel-me.open [data-do="first"]:visible').first();
};

for (const [n, viewport, id] of [[1, NARROW, "net"], [2, NARROW, "me"], [3, WIDE, "net"], [4, WIDE, "me"]]) // prettier-ignore
    await run(`${n}. Home's #panel-${id}, its motion begun ${LATE} ms late: its row is pressed once the panel is at rest`, viewport, async (page, p) => {
        await page.setContent(home({ narrow: viewport === NARROW, late: LATE }));
        const before = reds.length;
        const took = await byThePanel(p, page, id);
        await pressedAtRest(page, before);
        return `pressed at rest after ${took} ms, no RED`;
    });
await run("5. Home's #panel-net as it is (no delay): its row is pressed once the panel is at rest", NARROW, async (page, p) => {
    await page.setContent(home({ narrow: true }));
    const before = reds.length;
    const took = await byThePanel(p, page, "net");
    await pressedAtRest(page, before);
    return `pressed at rest after ${took} ms, no RED`;
});
await run(`6. an app's frame that comes down ${LATE} ms late: a button of its page is pressed once the frame is at rest`, NARROW, async (page, p) => {
    await page.setContent(FRAMED);
    const frame = page.frame({ name: "app" });
    await frame.waitForSelector("#go", { timeout: T });
    const before = reds.length;
    await press(p, page, page, "#show", "the bar's button");
    await press(p, page, frame, "#go", "the app's page: its button");
    check(reds.length === before, `a RED was said: ${reds.slice(before).join(" | ")}`);
    const seen = await frame.evaluate(() => window.seen);
    check(seen.length === 1 && seen[0] === "none", `the button was pressed ${seen.length} time(s), its frame drawn at transform ${seen.join(", ") || "(none)"}: not once at rest`);
    return "pressed at rest, no RED";
});
await run("7. a drawer a script moves down frame by frame: its row is pressed once it has stopped", NARROW, async (page, p) => {
    await page.setContent(SCRIPTED);
    const before = reds.length;
    await press(p, page, page, "#show", "the bar's button");
    await press(p, page, page, "#row", "the drawer's row");
    check(reds.length === before, `a RED was said: ${reds.slice(before).join(" | ")}`);
    const seen = await page.evaluate(() => window.seen);
    check(seen.length === 1 && seen[0] === "at rest", `the row was pressed ${seen.length} time(s) (${seen.join(", ")}): not once at rest`);
    return "pressed at rest, no RED";
});
await run("8. a panel that is open and stays above the window (the page's fault): its row is pressed all the same, and that is a RED", NARROW, async (page, p) => {
    await page.setContent(home({ narrow: true, more: 'body[data-width="narrow"] #panel-net.open { transform: translateY(-105%); transition: none; }' }));
    const before = reds.length;
    await byThePanel(p, page, "net");
    return oneRed(before);
});
await run(`9. a panel whose motion has not begun when the wait's limit (${REST_MS / 1000} s) runs out: its row is pressed all the same, and that is a RED`, NARROW, async (page, p) => {
    await page.setContent(home({ narrow: true, late: 60000 }));
    const before = reds.length;
    await byThePanel(p, page, "net");
    return oneRed(before);
});
// WHAT IS NOT WAITED FOR. A row at rest in the window, in a panel that was open from the start, with an animation of
// the panel that will never be "finished" by itself. The press is made by the rule, not by the limit running out:
// it takes less than the limit.
for (const [n, what, more, ready] of [
    // (Home's `#intro .dot`: its animation and keyframes.)
    [10, "an animation that never ends", "#panel-net { animation: intro-dot 1.6s ease-in-out infinite; } @keyframes intro-dot { 50% { opacity: .35; } }", () => document.getElementById("panel-net").getAnimations().some((one) => one.playState === "running")],
    // (Home's `drop` keyframes, kept at their end by `forwards`.)
    [11, "an animation that has ended and is kept", "#panel-net { animation: drop .05s ease-out forwards; } @keyframes drop { from { transform: translateY(-100%); } to { transform: none; } }", () => document.getElementById("panel-net").getAnimations().some((one) => one.playState === "finished")],
    [12, "a paused animation", "#panel-net { animation: intro-dot 1.6s ease-in-out paused; } @keyframes intro-dot { 50% { opacity: .35; } }", () => document.getElementById("panel-net").getAnimations().some((one) => one.playState === "paused")],
])
    await run(`${n}. ${what} of a panel at rest is not waited for: its row is pressed before the wait's limit (${REST_MS / 1000} s)`, WIDE, async (page, p) => {
        await page.setContent(home({ narrow: false, open: "net", more }));
        await page.waitForFunction(ready, null, { timeout: T });
        const before = reds.length;
        const from = Date.now();
        await press(p, page, page, '#panel-net.open [data-do="first"]:visible', "the panel's row");
        const took = Date.now() - from;
        check(reds.length === before, `a RED was said: ${reds.slice(before).join(" | ")}`);
        const seen = await page.evaluate(() => window.seen);
        check(seen.length === 1 && seen[0].row === "first", `what was pressed in the panel is ${JSON.stringify(seen)}, not its row "Home" once`);
        check(took < REST_MS, `the press took ${took} ms: it waited for ${what} until the limit ran out`);
        return `pressed after ${took} ms, no RED`;
    });
// A ROW PUT ANEW UNDER THE LOOK. Each asking a press makes of its row is in turn the one at which the page puts its
// rows anew between the finding and the asking (a press that makes fewer askings than are tried is not disturbed in
// the runs that are left). Whichever it is: no RED, one press, and the row pressed is the one of the last drawing.
for (const [n, times, what] of [[13, 1, "at any one asking of a press"], [14, 2, "at any two askings in a row"]]) // prettier-ignore
    await run(`${n}. a row its page puts anew between the finding and the asking, ${what}: pressed once, where the new row is, and nothing is said`, WIDE, async (page, p) => {
        const disturbed = [];
        for (let from = 1; from <= ASKINGS; from += 1) {
            const { row, told } = underTheLook(page, await menuOpen(page), { from, times });
            const before = reds.length;
            await press(p, page, page, row, "the panel's row");
            const where = `put anew at the asking${times > 1 ? "s" : ""} ${from}${times > 1 ? ` to ${from + times - 1}` : ""} of ${told.asked} (${told.did} time(s))`;
            check(reds.length === before, `${where}: a RED was said: ${reds.slice(before).join(" | ")}`);
            const seen = await page.evaluate(() => window.seen);
            check(seen.length === 1 && seen[0].row === "first", `${where}: what was pressed in the panel is ${JSON.stringify(seen)}, not its row "Home" once`);
            check(seen[0].drawn === told.did, `${where}: the row pressed was of drawing ${seen[0].drawn}, not of the last, ${told.did}`);
            if (told.did === times) disturbed.push(from);
        }
        // (A press looks at its row twice at the least: the first askings are disturbed whatever the press is made of.)
        check(disturbed.includes(1) && disturbed.includes(2), `the press was disturbed at the askings ${disturbed.join(", ") || "(none)"}: not at its first and its second`);
        return `one press of the new row and no RED, the rows put anew ${times > 1 ? `${times} times running from` : "at"} the asking ${disturbed.join(", ")} in turn`;
    });
await run(`15. a menu drawn anew at every ${ANEW_EVERY}th drawn frame, twelve times, its row lower each time: the row is pressed once the menu is drawn for good`, WIDE, async (page, p) => {
    await page.setContent(home({ narrow: false }));
    const before = reds.length;
    await press(p, page, page, "#me", "the bar's button");
    await page.waitForSelector("#panel-me.open", { timeout: T });
    await page.evaluate((every) => window.again("me", 12, every), ANEW_EVERY);
    const from = Date.now();
    await menuDrawnForGood(page, "#panel-me.open", "the menu");
    await press(p, page, page, '#panel-me.open [data-do="first"]:visible', "the panel's row");
    await pressedAtRest(page, before);
    const [seen] = await page.evaluate(() => window.seen);
    check(seen.drawing === false && seen.drawn === 12, `the row was pressed ${seen.drawing ? "while its menu was still being drawn anew" : "with its menu drawn"}: the row of drawing ${seen.drawn} of 12`);
    return `pressed ${Date.now() - from} ms after the drawing began, the row of the twelfth drawing, no RED`;
});
await run(`16. a menu that is drawn anew at every ${ANEW_EVERY}th drawn frame and never stops: the wait for it ends at its limit, and says so`, WIDE, async (page) => {
    await menuOpen(page);
    await page.evaluate((every) => window.again("me", Infinity, every), ANEW_EVERY);
    const LIMIT = 1500, from = Date.now(); // prettier-ignore
    const said = await menuDrawnForGood(page, "#panel-me.open", "the menu", LIMIT).then(() => "", (e) => String(e?.message ?? e));
    const took = Date.now() - from;
    check(said.startsWith("the menu") && said.includes("drawn anew"), `the wait ${said ? `said "${said.slice(0, 200)}"` : `ended after ${took} ms as if the menu were drawn for good`}`);
    check(took >= LIMIT && took < 2 * LIMIT, `the wait ended after ${took} ms: its limit was ${LIMIT} ms`);
    return `said after ${took} ms: ${said}`;
});
await run("17. a row with something really drawn over it: pressed all the same, and that is a RED, once", WIDE, async (page, p) => {
    const row = await menuOpen(page, "#sheet { position: fixed; z-index: 40; top: 0; left: 0; width: 100%; height: 100%; }");
    await page.evaluate(() => document.body.append(Object.assign(document.createElement("div"), { id: "sheet" })));
    const before = reds.length;
    await press(p, page, page, row, "the panel's row");
    const said = reds.slice(before);
    check(said.length === 1 && said[0].endsWith('SOMETHING ELSE IS DRAWN OVER IT: the panel\'s row: "Home" (on top: div#sheet)'), `said as RED: ${said.length ? said.join(" | ") : "nothing"}`);
    check(p.presses === 1, `${p.presses} presses were made, not the one`);
    return `said: ${said[0]}`;
});
await run(`18. a row taken out for good under the first look: "not drawn", said once, after one limit (${REST_MS / 1000} s), and nothing else`, WIDE, async (page, p) => {
    const { row, told } = underTheLook(page, await menuOpen(page), { from: 1, does: "gone" });
    const before = reds.length, from = Date.now(); // prettier-ignore
    const said = await press(p, page, page, row, "the panel's row").then(() => "", (e) => String(e?.message ?? e));
    const took = Date.now() - from;
    check(told.did === 1, "the row was not taken out under the first look");
    check(said === 'the panel\'s row: "Home" is not drawn', `the press ${said ? `said "${said.slice(0, 200)}"` : "was made"}`);
    check(reds.length === before, `a RED was said as well: ${reds.slice(before).join(" | ")}`);
    check(took < 2 * REST_MS, `it was said after ${took} ms: more than one limit`);
    check(p.presses === 0 && (await page.evaluate(() => window.seen.length)) === 0, "something was pressed");
    return `said after ${took} ms, nothing pressed, no RED`;
});
await run(`19. a button in an app's frame, drawn disabled, that takes a press ${HELD} ms later: waited for, and pressed once, when it does`, NARROW, async (page, p) => {
    await page.setContent(ASKING);
    const frame = page.frame({ name: "app" });
    await frame.waitForSelector("#go", { timeout: T });
    const before = reds.length, from = Date.now(); // prettier-ignore
    await frame.evaluate((ms) => void window.live(ms), HELD);
    const said = await press(p, page, frame, "#go", "the question's button").then(() => "", (e) => String(e?.message ?? e));
    const took = Date.now() - from;
    check(said === "", `the press was not made: "${said.slice(0, 200)}"`);
    check(reds.length === before, `a RED was said: ${reds.slice(before).join(" | ")}`);
    const seen = await frame.evaluate(() => window.seen);
    check(seen.length === 1 && p.presses === 1, `the button took ${seen.length} press(es) of the ${p.presses} made: not the one`);
    return `pressed once after ${took} ms, no RED`;
});
await run("20. a button that never takes a press: said when the wait handed in runs out, and nothing is pressed", NARROW, async (page, p) => {
    await page.setContent(ASKING);
    const frame = page.frame({ name: "app" });
    await frame.waitForSelector("#go", { timeout: T });
    const LIMIT = 1500, before = reds.length, from = Date.now(); // prettier-ignore
    const said = await press(p, page, frame, "#go", "the question's button", LIMIT).then(() => "", (e) => String(e?.message ?? e));
    const took = Date.now() - from;
    check(said === `the question's button cannot be pressed: it is drawn disabled, and was for all of the ${LIMIT / 1000} s it was waited for`, `the press ${said ? `said "${said.slice(0, 200)}"` : "was made"}`);
    check(took >= LIMIT && took < 2 * LIMIT, `it was said after ${took} ms: the wait handed in was ${LIMIT} ms`);
    check(reds.length === before, `a RED was said as well: ${reds.slice(before).join(" | ")}`);
    check(p.presses === 0 && (await frame.evaluate(() => window.seen.length)) === 0, "something was pressed");
    return `said after ${took} ms, nothing pressed, no RED`;
});

await browser.close().catch(() => {});
console.log(`press.selftest ${ENGINE}: ${counts.ok} ok, ${counts.fail} failed`);
process.exitCode = counts.fail ? 1 : 0;
