// THE ACCOUNT BUTTON'S PULSE WHEN A TRANSACTION GOES OUT, IN A BROWSER, on the dummy-hooks page
// (src/sent-pulse-mock.ts: Home's own pulse, listener and style sheets on the mock's bar). What a unit test cannot
// hold: that style starts the animation the attribute names, on the button itself; that a send during a pulse starts
// a new one; that the animation's own end takes the attribute off; that the bar's draw does not cut it; what reduced
// motion makes of it; that the ring stands out from the bar, light and dark and in a role; and that the line for a
// screen reader is spoken and not drawn.
//
//   node e2e/sent-pulse-mock.mjs <chromium|webkit> [the page: mock-dist/index.html] [a folder for pictures | none]
//
// THE STRIP'S PRESSES SAY THE WORD (the mock's own: "Send", "Background send", "2 sends", "Redraw"), each pressed
// only once the walk's own look says it is in sight (launcher-steps.mjs `seen`). NO SLEEP ANYWHERE: the walk waits
// on the animation's own `finished`, and where it looks at a moment inside the second it holds the animation still
// and sets its time. A wide window (1280x800): at a phone's width the strip has no room for its presses.
// WebKit here is Playwright's WebKit: NOT Safari. PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core.
// The checks are held against planted faults by sent-pulse-faults.mjs (a check goes on after one that failed;
// WALK_STOP=1: a part ends at its first red).
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

import { pressOn, until } from "./launcher-steps.mjs";

const [engine, file = "mock-dist/index.html", shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/sent-pulse-mock.mjs <chromium|webkit> [page] [a folder for pictures | none]");
    process.exit(2);
}
const shots = shotsArg === "none" ? undefined : path.resolve(shotsArg);
if (shots) mkdirSync(shots, { recursive: true });
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const address = pathToFileURL(path.resolve(file)).href;
const STOP = process.env.WALK_STOP === "1";
class Stopped extends Error {}
let bad = 0;
let parts = 0;

const WORDS = "Transaction sent";
const SEND = ["#mock-sent", `"Send", in the strip,`];
const BACKGROUND = ["#mock-sent-bg", `"Background send", in the strip,`];
const TWO = ["#mock-sent-two", `"2 sends", in the strip,`];
const REDRAW = ["#mock-sent-redraw", `"Redraw", in the strip,`];

/**
 * What is on the account button just now: its attribute, the animations that run ON IT (not under it), each with
 * its keyframes' name; the spoken line's words and the box it has on the screen; the button's text, its accessible
 * name, and how many elements the bar holds.
 */
const now = (page) =>
    page.evaluate(() => {
        const me = document.getElementById("me");
        const line = document.getElementById("sent-said");
        const box = line?.getBoundingClientRect();
        return {
            sent: me.getAttribute("data-sent"),
            runs: me.getAnimations().map((a) => ({ name: a.animationName ?? "", state: a.playState })),
            line: line ? line.textContent : null,
            // (What of the line could be seen: its box, and whether what is outside a point is cut away.)
            box: box ? { wide: box.width, tall: box.height, cut: getComputedStyle(line).clipPath !== "none" && getComputedStyle(line).overflow === "hidden" } : null,
            text: me.textContent,
            name: me.getAttribute("aria-label"),
            inBar: document.getElementById("top").querySelectorAll("*").length,
            // (For what a red says: the animation style names for the button, and what the page got of the presses.)
            styled: getComputedStyle(me).animationName,
            got: window.walkGot ?? null,
        };
    });
/** How the animation that runs on the button ends: "finished" by itself, "cancelled", or "none" where none runs. Waits for nothing but that. (One the walk held still is let go first.) */
const itsEnd = (page) =>
    page.evaluate(() => {
        const [a] = document.getElementById("me").getAnimations();
        if (!a) return "none";
        if (a.playState === "paused") a.play();
        return a.finished.then(
            () => "finished",
            () => "cancelled",
        );
    });
/** The attribute has come off the button (the end's event is handed over in a frame of its own). */
const off = (page) => until(page, () => !document.getElementById("me").hasAttribute("data-sent"));
/** The one animation on the button, by its attribute's keyframes: is it so? */
const one = (seen, value) => seen.sent === value && seen.runs.length === 1 && seen.runs[0].name === `sent-${value}` && seen.runs[0].state === "running";

/**
 * The animation on the button is held still at `at` milliseconds of its second, and the ring and the bar are read
 * there. The ring: the colour of the button's inset shadow, as the browser computes it. Null: no animation runs.
 */
const ringAt = (page, at) =>
    page.evaluate((at) => {
        const me = document.getElementById("me");
        const [a] = me.getAnimations();
        if (!a) return null;
        a.pause();
        a.currentTime = at;
        const style = getComputedStyle(me);
        return { shadow: style.boxShadow, timing: style.animationTimingFunction, bar: getComputedStyle(document.getElementById("top")).backgroundColor, chip: document.getElementById("role-level") ? getComputedStyle(document.getElementById("role-level")).backgroundColor : null };
    }, at);
/** A colour as the browser writes a computed one: `rgb(r, g, b)`, `rgba(r, g, b, a)` or `color(srgb r g b / a)`; its channels from 0 to 1, and its alpha. */
const colour = (text) => {
    const srgb = /color\(srgb ([\d.]+) ([\d.]+) ([\d.]+)(?: \/ ([\d.]+))?\)/.exec(text ?? "");
    if (srgb) return { rgb: srgb.slice(1, 4).map(Number), alpha: srgb[4] === undefined ? 1 : Number(srgb[4]) };
    const rgb = /rgba?\(([\d.]+),? ([\d.]+),? ([\d.]+)(?:,? \/? ?([\d.]+))?\)/.exec(text ?? "");
    return rgb ? { rgb: rgb.slice(1, 4).map((c) => Number(c) / 255), alpha: rgb[4] === undefined ? 1 : Number(rgb[4]) } : null;
};
/** The contrast of two opaque colours (WCAG 2: the lighter's luminance over the darker's, each with 0.05 added). */
const contrast = (a, b) => {
    const light = ({ rgb }) => rgb.map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)).reduce((sum, c, i) => sum + c * [0.2126, 0.7152, 0.0722][i], 0);
    const [hi, lo] = [light(a), light(b)].sort((x, y) => y - x);
    return (hi + 0.05) / (lo + 0.05);
};

const part = async (browser, name, { dark = false, reduced = false, state }, steps) => {
    console.log(`== part ${++parts}`);
    const label = `${engine} ${name}`;
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, colorScheme: dark ? "dark" : "light", reducedMotion: reduced ? "reduce" : "no-preference", deviceScaleFactor: 2 });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error.message ?? error)));
    const check = (ok, what, found = "") => {
        if (ok) return void console.log(`ok   ${label}: ${what}`);
        bad++;
        console.log(`FAIL ${label}: ${what}${found === "" ? "" : ` (${typeof found === "string" ? found : JSON.stringify(found)})`}`);
        if (STOP) throw new Stopped();
    };
    const picture = async (of) => {
        if (shots) await page.screenshot({ path: path.join(shots, `sent-pulse-${engine}-${name.replace(/[^a-z0-9]+/gi, "-")}-${of}.png`) });
    };
    const t = { page, check, picture };
    try {
        await page.goto(`${address}${state}`);
        await page.waitForFunction(() => document.documentElement.dataset.ready === "1", null, { timeout: 5000 });
        // (For what a red says, and for nothing else: how many presses the strip got, where the page's last press
        // arrived, and how many words were said to the page. A press that the engine puts somewhere else than where
        // the walk aimed it is told so from a pulse that did not start.)
        await page.evaluate(() => {
            window.walkGot = { presses: 0, words: 0, down: null };
            document.getElementById("mock-foot").addEventListener("click", () => window.walkGot.presses++, true);
            window.addEventListener("message", () => window.walkGot.words++, true);
            document.addEventListener("mousedown", (event) => (window.walkGot.down = `${Math.round(event.clientX)},${Math.round(event.clientY)} on ${event.target.tagName?.toLowerCase() ?? "?"}${event.target.id ? `#${event.target.id}` : ""}`), true);
        });
        await steps({ ...t, press: ([selector, what]) => pressOn(t, selector, what) });
        check(errors.length === 0, "no error in the page", errors.join(" | "));
    } catch (error) {
        if (!(error instanceof Stopped)) {
            bad++;
            console.log(`FAIL ${label}: the walk could not go on (${String(error?.message ?? error).split("\n")[0]})`);
        }
    } finally {
        await context.close();
    }
};

/** A send, a second during it, three in one task, and a background send: what runs on the button, and what the line says. */
const pulses = async ({ page, check, press, picture }) => {
    const before = await now(page);
    if (before.sent !== null || before.runs.length) throw new Error("the button pulses before anything was sent");

    // ---- one send ----
    if (!(await press(SEND))) return;
    const during = await now(page);
    await picture("during");
    check(one(during, "a"), "a send: one animation runs on the account button itself, by the keyframes its attribute names", { sent: during.sent, runs: during.runs, styled: during.styled, got: during.got });
    check(during.text === before.text && during.inBar === before.inBar, "the button's text is as it was, and the bar holds no element more", { text: [before.text, during.text], inBar: [before.inBar, during.inBar] });
    check(during.name === before.name, "the button's accessible name is as it was", [before.name, during.name]);
    check(during.line === WORDS, `the spoken line holds "${WORDS}" while the pulse runs`, during.line);
    check(during.box !== null && during.box.wide <= 1 && during.box.tall <= 1 && during.box.cut, "the spoken line is not drawn: with its words in it, it has no box on the screen", during.box);
    check((await itsEnd(page)) === "finished", "the pulse comes to its own end");
    check(await off(page), "after its end the attribute is gone from the button", (await now(page)).sent);
    check((await now(page)).line === "", "and the spoken line is empty again", (await now(page)).line);

    // ---- a second send during a pulse ----
    if (!(await press(SEND))) return;
    // (The first is held still in the middle of its second: whenever the second send comes, it comes during the first.)
    const first = await page.evaluate(() => {
        const [a] = document.getElementById("me").getAnimations();
        if (!a) return null;
        a.pause();
        a.currentTime = 400;
        window.walkFirst = a;
        return { name: a.animationName, held: document.timeline.currentTime };
    });
    if (!(await press(SEND))) return;
    const second = await page.evaluate(() => {
        const runs = document.getElementById("me").getAnimations();
        const [a] = runs;
        return { count: runs.length, fresh: Boolean(a) && a !== window.walkFirst, name: a?.animationName ?? "", began: a ? (a.startTime ?? document.timeline.currentTime) : null, at: a?.currentTime ?? null };
    });
    check(first !== null && second.count === 1 && second.fresh && second.name !== first.name && second.began >= first.held && second.at < 400, "a second send during a pulse: a new animation runs on the button, from its beginning", { first, second });
    check((await itsEnd(page)) === "finished" && (await off(page)), "the second pulse comes to its own end, and the attribute is gone", (await now(page)).sent);

    // ---- three sends: one whose pulse is drawn, then two in one task ----
    // (The third sets the value the first had. The first pulse, drawn and held still, is ended by the second send,
    // and its cancel is told at the next frame: by then its own value is the one in use again, for the third.
    // An animation that is made and ended within one task tells nothing, so the first is drawn before the two.)
    if (!(await press(SEND))) return;
    const drawn = await page.evaluate(() => {
        const [a] = document.getElementById("me").getAnimations();
        if (!a) return null;
        a.pause();
        a.currentTime = 400;
        window.walkFirst = a;
        return a.animationName;
    });
    if (!(await press(TWO))) return;
    const third = await page.evaluate(() => {
        const me = document.getElementById("me");
        const runs = me.getAnimations();
        const [a] = runs;
        return { sent: me.getAttribute("data-sent"), count: runs.length, fresh: Boolean(a) && a !== window.walkFirst, name: a?.animationName ?? "" };
    });
    const ended = await itsEnd(page);
    check(drawn !== null && third.count === 1 && third.fresh && third.name === drawn && third.name === `sent-${third.sent}` && ended === "finished" && (await off(page)), "three sends, the first drawn and then two in one task: one animation runs on the button, and comes to its own end", { drawn, ...third, ended });

    // ---- a background send ----
    if (!(await press(BACKGROUND))) return;
    const behind = await now(page);
    check(behind.sent !== null && behind.runs.length === 1 && behind.runs[0].name === `sent-${behind.sent}`, "a background send: the pulse runs", { sent: behind.sent, runs: behind.runs });
    check(behind.line === "", "a background send: the spoken line stays empty", behind.line);
    await itsEnd(page);
    await off(page);
};

/** The bar is drawn again in the middle of a pulse. */
const redrawn = async ({ page, check, press }) => {
    if (!(await press(SEND))) return;
    await page.evaluate(() => {
        const me = document.getElementById("me");
        [window.walkRuns] = me.getAnimations();
        window.walkKid = me.firstElementChild;
        window.walkRuns?.pause();
    });
    if (!(await press(REDRAW))) return;
    const after = await page.evaluate(() => {
        const me = document.getElementById("me");
        const [a] = me.getAnimations();
        return { anew: me.firstElementChild !== window.walkKid, same: Boolean(a) && a === window.walkRuns, state: a?.playState ?? "none", sent: me.getAttribute("data-sent") };
    });
    if (!after.anew) throw new Error("the mock's draw made nothing of the button anew");
    check(after.same && after.state === "paused" && after.sent === "a", "the bar is drawn again in the middle of a pulse: the same animation is still on the button, where it was", after);
};

/** Reduced motion: the tint and the ring stand steady for the second, and then go. */
const steady = async ({ page, check, press }) => {
    if (!(await press(SEND))) return;
    const start = await ringAt(page, 0);
    const middle = await ringAt(page, 500);
    check(start !== null && /^(step-end|steps\(1(, (end|jump-end))?\))$/.test(start.timing), "reduced motion: the pulse's timing is one step", start?.timing ?? "no animation");
    check(start !== null && middle !== null && colour(start.shadow) !== null && start.shadow === middle.shadow, "reduced motion: the ring in the middle of the second is as at its start", [start?.shadow ?? null, middle?.shadow ?? null]);
    check((await itsEnd(page)) === "finished" && (await off(page)), "reduced motion: the pulse comes to its own end all the same, and the attribute is gone", (await now(page)).sent);
};

/** The ring at the pulse's start, against the bar. `role`: the button says a role, and the ring is the role's colour. */
const stands =
    (role) =>
    async ({ page, check, press, picture }) => {
        if (!(await press(SEND))) return;
        const at = await ringAt(page, 0);
        await picture("ring");
        const [ring, bar] = [colour(at?.shadow), colour(at?.bar)];
        const ratio = ring && bar && ring.alpha === 1 && bar.alpha === 1 ? contrast(ring, bar) : 0;
        check(ratio >= 3, "the ring at the pulse's start stands out from the bar: at least 3 to 1", { ring: at?.shadow ?? null, bar: at?.bar ?? null, ratio: Math.round(ratio * 100) / 100 });
        if (!role) return;
        const chip = colour(at?.chip);
        check(Boolean(ring && chip) && ring.rgb.join() === chip.rgb.join(), "in a role the ring is the role's colour: the colour of the level's chip", { ring: at?.shadow ?? null, chip: at?.chip ?? null });
    };

let browser;
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, async () => (await browser?.close().catch(() => {}), process.exit(130)));
try {
    browser = await pw[engine].launch();
    await part(browser, "light, the account's own", { state: "#sent" }, pulses);
    await part(browser, "light, the bar drawn again", { state: "#sent" }, redrawn);
    await part(browser, "light, reduced motion", { reduced: true, state: "#sent" }, steady);
    await part(browser, "light, the ring", { state: "#sent" }, stands(false));
    await part(browser, "dark, the ring", { dark: true, state: "#sent" }, stands(false));
    await part(browser, "light, a role, the ring", { state: "#sent-role" }, stands(true));
    await part(browser, "dark, a role, the ring", { dark: true, state: "#sent-role" }, stands(true));
} catch (error) {
    bad++;
    console.log(`FAIL ${engine}: the walk could not be run (${String(error?.message ?? error).split("\n")[0]})`);
} finally {
    await browser?.close().catch(() => {});
}
console.log(bad ? `\n${bad} RED` : `\nall ok (${parts} parts)`);
process.exit(bad ? 1 : 0);
