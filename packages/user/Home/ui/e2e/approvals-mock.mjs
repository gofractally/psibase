// WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE, AS A PERSON SEES IT, on the dummy-hooks page (src/approvals-mock.ts:
// pictures drawn by the builders Home's page uses, src/approvals.ts, with Home's own style sheets). Issue 2701: the
// dock's own fixed words say what is approved, IN SIGHT, and what an app, a service or a page supplied is SET APART
// as its own. What is checked is what is drawn: where a thing is, that nothing lies over it, that it is inside the
// window, how it is marked. Nothing is pressed (the pictures answer no press) but where A HOLD is walked (issue 3037;
// src/hold.ts): the two answers of the question about a host, which are off for a moment after it appears and then
// take one press; and, over an app's question, the "Not now" of the dock's small bar and the window's own close,
// which is off for a moment after the bar moved the window (src/second-ask-mock.ts), by the pointer and by the
// keyboard; and THE APP'S OWN PAGE IN THAT WINDOW, whose answers are not the dock's to turn off: its frame is held as
// the window comes up and whenever the bar moves it, and no press and no key reaches the page meanwhile, though the
// page put the keyboard on its own "Approve" as it loaded, and though the keyboard stood on an answer of the page's
// when the window was moved; when the moment is over the keyboard is the page's, on no button of it, where the dock
// took it out or the window had just come up and nothing was pressed. The words themselves are held by the unit
// tests (src/approvals.test.ts).
//
//   node e2e/approvals-mock.mjs <chromium|webkit> [the page: mock-dist/index.html] [a folder for pictures | none]
//
// Each state at 1280 wide (light) and at 390 wide (dark, touch), with short and with long words. AN APP THAT ASKED
// AGAIN AT ONCE (issue 3212: the small bar that offers to block it lay over the window's title bar, the dock's line of
// who asks) at 1280, 768, 402 and 320 wide, and with long names and a page taller than the stage. WebKit here is
// Playwright's WebKit: NOT Safari. PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core. The checks
// are held against planted faults by approvals-faults.mjs (a check goes on after one that failed; WALK_STOP=1: a part
// ends at its first red).
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

import { allOff, allOn, answersAre, answersOn, boxesOf, frameFree, frameHeld, frameIs, middleOf, pageOn } from "./held-steps.mjs";

const [engine, file = "mock-dist/index.html", shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/approvals-mock.mjs <chromium|webkit> [page] [a folder for pictures | none]");
    process.exit(2);
}
const shots = shotsArg === "none" ? undefined : path.resolve(shotsArg);
if (shots) mkdirSync(shots, { recursive: true });
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const address = pathToFileURL(path.resolve(file)).href;
const STOP = process.env.WALK_STOP === "1";
/** The key that takes the keyboard to the next thing that can be pressed (WebKit, as Safari on a Mac is set: with Option). */
const TAB = engine === "webkit" ? "Alt+Tab" : "Tab";
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
class Stopped extends Error {}
let bad = 0;
let parts = 0;

/** What is drawn of `selector`: its box, whether all of it is inside the window, whether it is itself what is drawn at its middle, and how it is marked. */
const drawn = (page, selector) =>
    page.evaluate((sel) => {
        const node = document.querySelector(sel);
        if (!node) return null;
        const box = node.getBoundingClientRect();
        const at = document.elementFromPoint(box.left + box.width / 2, box.top + Math.min(box.height / 2, 12));
        const style = getComputedStyle(node);
        // (The ground it is drawn on: its own, or the nearest one under it that has any.)
        let ground = "";
        for (let up = node.parentElement; up && !ground; up = up.parentElement) if (getComputedStyle(up).backgroundColor !== "rgba(0, 0, 0, 0)") ground = getComputedStyle(up).backgroundColor;
        return {
            text: (node.textContent ?? "").replace(/\s+/g, " ").trim(),
            top: box.top,
            bottom: box.bottom,
            left: box.left,
            right: box.right,
            height: box.height,
            shown: box.width > 0 && box.height > 0 && style.visibility !== "hidden" && Number(style.opacity) > 0.5,
            inside: box.left >= -0.5 && box.top >= -0.5 && box.right <= innerWidth + 0.5 && box.bottom <= innerHeight + 0.5,
            onTop: !!at && (at === node || node.contains(at) || at.contains(node)),
            // (A press there is its own: not one of what it stands in.)
            takes: !!at && (at === node || node.contains(at)),
            edge: parseFloat(style.borderLeftWidth),
            own: style.backgroundColor,
            ground,
            size: parseFloat(style.fontSize),
        };
    }, selector);
/** In sight: drawn, all of it inside the window, and nothing over it. */
const inSight = (of) => !!of && of.shown && of.inside && of.onTop;
/** Set apart: a rule down its left edge and a ground of its own, other than the one it stands on. */
const setApart = (of) => !!of && of.edge >= 2 && of.own !== "rgba(0, 0, 0, 0)" && of.own !== of.ground;

const part = async (browser, name, { width, height, dark = false, touch = false, state }, steps) => {
    console.log(`== part ${++parts}`);
    const label = `${engine} ${name}`;
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: dark ? "dark" : "light", deviceScaleFactor: 2, hasTouch: touch });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error.message ?? error)));
    const check = (ok, what, found = "") => {
        if (ok) return void console.log(`ok   ${label}: ${what}`);
        bad++;
        console.log(`FAIL ${label}: ${what}${found === "" ? "" : ` (${typeof found === "string" ? found : JSON.stringify(found)})`}`);
        if (STOP) throw new Stopped();
    };
    try {
        await page.goto(`${address}${state}`);
        await page.waitForFunction(() => document.documentElement.dataset.ready === "1", null, { timeout: 5000 });
        // (What comes down from under the dock's bar is measured, and pictured, where it stays: not while it still moves.)
        await page.waitForFunction(() => ["#bar", "#ask > header"].every((part) => (document.querySelector(part)?.getAnimations().length ?? 0) === 0), null, { timeout: 5000 });
        if (shots) await page.screenshot({ path: path.join(shots, `approvals-${engine}-${name.replace(/[^a-z0-9]+/gi, "-")}.png`) });
        await steps({ page, check });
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

/** The two answers of the question about a host. What the page noted of the answers it took, in order. And where the keyboard is. */
const HOST_ANSWERS = ['#bar [data-do="host-yes"]', '#bar [data-do="host-no"]'];
const hostAnswered = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.hostAnswered ?? "[]"));
const keyboardOn = (page) =>
    page.evaluate(() => {
        const at = document.activeElement;
        return at?.dataset?.do || at?.id || at?.tagName?.toLowerCase() || null;
    });
/** A host for an app's files: the dock's question, in its bar. */
const host = async ({ page, check }) => {
    // ---- FOR A MOMENT AFTER THE QUESTION APPEARS ITS TWO ANSWERS ARE OFF (looked at first: the moment is short) ----
    const off = await answersAre(page, HOST_ANSWERS);
    const asked = (await drawn(page, "#host-ask"))?.height;
    // (The keyboard: the bar's answers are the last things of Home's in the page, a few stops back from where the page begins: back past the dummy-hooks page's own controls, which come after them. A key answers from an answer and from nowhere else: where the keyboard did come to stand on one, it is pressed there.)
    let stop = null;
    for (let n = 0; n < 12 && (stop === null || String(stop).startsWith("mock-")); n++) {
        await page.keyboard.press(`Shift+${TAB}`);
        stop = await keyboardOn(page);
    }
    if (stop === "host-yes" || stop === "host-no") await page.keyboard.press("Enter");
    const at = await middleOf(page, HOST_ANSWERS[0]);
    if (at) await page.mouse.click(at.x, at.y);
    const after = await answersAre(page, HOST_ANSWERS);
    check(allOff(off), "for a moment after the question appears its two answers are off: they say so, and are drawn pale with no hand over them", off.map((one) => [one.off, one.pale, one.hand]));
    check(
        allOff(after) && stop !== "host-yes" && stop !== "host-no" && (await hostAnswered(page)).length === 0 && (await page.locator("#host-ask").count()) === 1,
        `while they are off nothing answers: walked back to where the answers stand, the keyboard is not on one; a press of the pointer on "Allow" is not taken; and the button says it is off`,
        { stop, off: after.map((one) => one.off), answered: await hostAnswered(page) },
    );
    const cameOn = await answersOn(page, HOST_ANSWERS);
    const cameAs = await answersAre(page, HOST_ANSWERS);
    check(
        cameOn && allOn(cameAs) && same(boxesOf(cameAs), boxesOf(off)) && (await drawn(page, "#host-ask"))?.height === asked,
        "the two answers come on by themselves: they no longer say they are off, they are drawn whole with the hand over them, and each stands where it stood and is as big as it was",
        { off: boxesOf(off), on: boxesOf(cameAs) },
    );
    const [who, means, yes, no] = [await drawn(page, "#host-ask b"), await drawn(page, "#host-means"), await drawn(page, '#bar [data-do="host-yes"]'), await drawn(page, '#bar [data-do="host-no"]')];
    check(inSight(who) && who.text.startsWith("@"), "the question names the app by its account first, in sight", who);
    check(inSight(means) && means.size >= 12 && means.text.startsWith("The app can send that host anything it knows about you here."), "what allowing means is said in the question itself, in sight, in letters of 12 at the least", means);
    check(inSight(yes) && inSight(no), "both answers are in sight", { yes, no });
    check((await page.locator("#bar .press:not(.quiet)").count()) === 1 && (await page.locator("#bar .press.quiet").count()) === 1, "one of the two answers is the primary one");
    check((await page.locator("#bar .info").count()) === 0, "nothing of the question is behind a press");
    // (A phone has no room for the question beside its answers.)
    const ask = await drawn(page, "#host-ask");
    if (page.viewportSize().width <= 700) check(!!ask && !!yes && !!no && yes.top >= ask.bottom - 0.5 && no.top >= ask.bottom - 0.5 && Math.abs(yes.top - no.top) < 1, "on a phone the question has the bar's width to itself, and its two answers stand under it, side by side", { ask: ask?.bottom, yes: yes?.top, no: no?.top });
    // ---- ONE PRESS, NOW THAT IT IS ON: taken once, and the question goes ----
    const to = await middleOf(page, HOST_ANSWERS[0]);
    if (to) await page.mouse.click(to.x, to.y);
    const answered = await hostAnswered(page);
    check(cameOn && same(answered, ["host-yes"]) && (await page.locator("#host-ask").count()) === 0, `the same button, once it is on, takes one press: "Allow" is answered once, and the question goes`, answered);
};
/** A send in a role: the dock's own sheet. */
const sheet = async ({ page, check }) => {
    const [says, named, line, approve, cancel] = [await drawn(page, "#ask-approve-says"), await drawn(page, "#ask-approve-named"), await drawn(page, "#ask-approve-list li:last-child .what"), await drawn(page, "#ask-role-approve"), await drawn(page, "#ask-role-close")];
    check(inSight(says) && says.text.startsWith("Approve signs the actions below on this device and sends them as "), "the dock's own sentence says what Approve does, in sight", says);
    check(inSight(named) && !!says && !!line && says.bottom <= named.top + 0.5 && named.bottom <= line.top + 0.5, "the sentence stands over the line that says whose naming follows, and that over the list", { says: says?.bottom, named, line: line?.top });
    check(inSight(line) && setApart(line), "an action's line is set apart as the app's own: a rule down its left edge and a ground of its own", line);
    check(!!line && !!says && !says.text.includes(line.text.split(" · ")[1] ?? "?"), "what the app named is not in the dock's sentence", { says: says?.text, line: line?.text });
    check(inSight(approve) && inSight(cancel), "Approve and Cancel are in sight", { approve, cancel });
    check((await page.locator("#ask-approve-list details[open]").count()) === 0, "every argument is behind a closed Details");
};
/** A send in a role: a layer's own page. */
const layer = async ({ page, check }) => {
    const [app, why, head, frame, foot, cancel] = [await drawn(page, "#ask-app"), await drawn(page, "#ask-why"), await drawn(page, "#ask > header"), await drawn(page, "#ask-layer"), await drawn(page, "#ask-role-foot"), await drawn(page, "#ask-role-close")];
    check(inSight(app) && app.text.startsWith("@"), "the title bar names the service by its account first, in sight", app);
    check(inSight(why) && why.text.startsWith("What follows is @auth-sig's own page. It asks for "), "the dock's own sentence says whose page follows and for whom it asks, in sight", why);
    check(!!frame && !!head && frame.shown && frame.top >= head.bottom - 0.5, "the service's own page is under the dock's title bar, not in it", { frame: frame?.top, head: head?.bottom });
    // (However many lines the dock's sentence runs to: the page gives way, and what it gives way to does not lie over its end.)
    check(!!frame && !!foot && frame.height >= 100 && frame.bottom <= foot.top + 0.5, "the service's page ends where the dock's foot begins: none of it is under the foot, and it is 100 high at the least", { frame: frame && [frame.top, frame.bottom], foot: foot?.top });
    check(inSight(cancel), "Cancel is in sight", cancel);
};
/** A send in a role that was refused. */
const refused = async ({ page, check }) => {
    const [title, by, text, close] = [await drawn(page, "#ask-app"), await drawn(page, "#ask-said-by"), await drawn(page, "#ask-said-text"), await drawn(page, "#ask-role-close")];
    check(inSight(title) && /^Nothing was sent: .* said no$/.test(title.text), "the title is the dock's own line, in sight", title);
    // (A long reason is shown cut: it is known by how it begins.)
    check(!!title && !!text && text.text.length > 0 && !title.text.includes(text.text.slice(0, 15)), "the reason that was given is not in the title", { title: title?.text, text: text?.text });
    check(inSight(by) && by.text.endsWith("gave this reason:") && !!text && by.bottom <= text.top + 0.5, "the dock's line of who gave the reason stands over it, in sight", { by, text: text?.top });
    check(inSight(text) && setApart(text), "the reason is set apart as somebody else's: a rule down its left edge and a ground of its own", text);
    check(inSight(close), "Close is in sight", close);
};

/** What is drawn of `selector` in the page of the window's own frame, in the window's measure. */
const drawnInFrame = (page, selector) =>
    page.evaluate((sel) => {
        const frame = document.querySelector("#ask-body iframe");
        const node = frame?.contentDocument?.querySelector(sel);
        if (!frame || !node) return null;
        const [of, box] = [frame.getBoundingClientRect(), node.getBoundingClientRect()];
        return { top: of.top + box.top, bottom: of.top + box.bottom, left: of.left + box.left, right: of.left + box.right };
    }, selector);
/** The window's own close; how often the page noted it was pressed; and whether the window is up. */
const CLOSE = ["#ask-x"];
const closed = (page) => page.evaluate(() => Number(document.documentElement.dataset.closed ?? "0"));
const windowUp = (page) => page.evaluate(() => Boolean(document.querySelector("#ask")));
/**
 * The window as it stays: its page has said how tall it is and the body has taken that height, and the moment in
 * which a window that was moved takes no press is over, AS A PERSON SEES THAT: the window's own close is on.
 */
const stays = (page) =>
    page
        .waitForFunction(() => document.querySelector("#ask-body iframe")?.dataset.sized === "1" && (document.querySelector("#ask-body")?.getAnimations().length ?? 0) === 0 && document.querySelector("#ask-x")?.disabled === false, null, { timeout: 5000 })
        .then(
            () => true,
            () => false,
        );
/** The keyboard is brought to the thing called `id` as a person brings it: a stop back at a time, until it is there (false: it never came there). */
const keyboardTo = async (page, id) => {
    for (let n = 0; n < 80; n++) {
        if ((await keyboardOn(page)) === id) return true;
        await page.keyboard.press(`Shift+${TAB}`);
    }
    return false;
};
/** An app asked again at once: the dock's small bar and the window under it. What both parts of the walk look at first. */
const underBar = async ({ page, check }) => {
    check(await stays(page), "the window that came up with the bar takes presses once its moment is over");
    const [bar, head, app, why] = [await drawn(page, "#bar"), await drawn(page, "#ask > header"), await drawn(page, "#ask-app"), await drawn(page, "#ask-why")];
    check(inSight(app) && inSight(why), "the dock's line of who asks is whole and in sight: nothing lies over it", { app, why });
    check(!!bar && !!head && bar.shown && head.shown && bar.bottom <= head.top + 0.5, "the small bar has room of its own: it ends where the window's title bar begins", { bar: bar && [bar.top, bar.bottom], head: head && [head.top, head.bottom] });
    return { head };
};
/**
 * An app asked again at once: the window of its question, and over it the dock's small bar that offers to block it.
 * `last`: what the window's close is pressed with at the end, once it is on ("key": Enter, the keyboard on it; else the pointer).
 */
const again = (last) => async ({ page, check }) => {
    const { head } = await underBar({ page, check });
    const [yes, no] = [await drawn(page, '#bar [data-do="block-yes"]'), await drawn(page, '#bar [data-do="block-no"]')];
    check(inSight(yes) && inSight(no), "both of the bar's answers are whole in sight", { yes, no });
    const [body, stage, first] = [await drawn(page, "#ask-body"), await drawn(page, "#stage"), await drawnInFrame(page, "#approve")];
    check(
        !!head && !!body && !!stage && !!first && body.top >= head.bottom - 0.5 && body.bottom <= stage.bottom + 0.5 && first.top >= body.top - 0.5 && first.bottom <= body.bottom + 0.5,
        "the app's own page stands under the title bar, and its own first answer is whole in sight",
        { head: head?.bottom, body: body && [body.top, body.bottom], stage: stage?.bottom, first },
    );
    // ---- the bar's "Not now": the bar goes, and the window stands where it stands without one ----
    if (!inSight(no)) return;
    await page.locator('#bar [data-do="block-no"]').click({ timeout: 3000 });
    // (What a pointer over the app's page would press at the moment the window's close is seen to be off: one look, so that the moment cannot pass between two.)
    const held = await page
        .waitForFunction(
            () => {
                const [close, frame] = [document.querySelector("#ask-x"), document.querySelector("#ask-body iframe")];
                if (!document.querySelector("#bar")?.hidden || !close?.disabled || !frame) return false;
                const box = frame.getBoundingClientRect();
                return { pageTakes: document.elementFromPoint(box.left + box.width / 2, box.top + Math.min(box.height / 2, 40)) === frame };
            },
            null,
            { timeout: 3000 },
        )
        .then(
            (seen) => seen.jsonValue(),
            () => null,
        );
    const off = await answersAre(page, CLOSE);
    const at = await middleOf(page, CLOSE[0]);
    if (at) await page.mouse.click(at.x, at.y);
    const after = await answersAre(page, CLOSE);
    check(
        !!held && allOff(off) && allOff(after) && (await closed(page)) === 0 && (await windowUp(page)),
        "the bar gone at its own press, the window it moved takes no press for a moment: its own close is off (it says so, and is drawn pale with no hand over it), and a press of the pointer on it is not taken",
        { off: off.map((one) => [one.off, one.pale, one.hand]), after: after.map((one) => one.off), closed: await closed(page) },
    );
    check(!!held && !held.pageTakes, "and the app's own page in the window is kept from the pointer meanwhile", held);
    const [up, top] = [await drawn(page, "#ask > header"), await drawn(page, "#stage")];
    check(!!up && !!top && Math.abs(up.top - top.top) <= 0.5, "and the window stands at the stage's top again: no room is left for a bar that is gone", { head: up?.top, stage: top?.top });
    const over = await stays(page);
    const cameAs = await answersAre(page, CLOSE);
    check(over && allOn(cameAs) && same(boxesOf(cameAs), boxesOf(off)), "once that moment is over the close is on again by itself, drawn whole with the hand over it, where it stood and as big as it was", { off: boxesOf(off), on: boxesOf(cameAs) });
    // ---- THE KEYBOARD ON THE WINDOW'S CLOSE, AND THE APP ASKS ONCE MORE: the bar comes, the window is moved ----
    const reached = await keyboardTo(page, "ask-x");
    await page.evaluate(() => void window.dispatchEvent(new Event("mock-asks-again")));
    const moved = await page.waitForFunction(() => document.querySelector("#bar")?.hidden === false && document.querySelector("#ask-x")?.disabled === true, null, { timeout: 3000 }).then(
        () => true,
        () => false,
    );
    await page.keyboard.press("Enter");
    await page.keyboard.press("Space");
    const keyed = await answersAre(page, CLOSE);
    check(
        reached && moved && allOff(keyed) && (await closed(page)) === 0 && (await windowUp(page)),
        "the keyboard on the window's close when the app asks once more and the bar comes: the close is off, and Enter and Space on it are not taken",
        { reached, moved, off: keyed.map((one) => one.off), closed: await closed(page) },
    );
    // ---- ON AGAIN: ONE PRESS, taken once ----
    const back = await stays(page);
    const kept = await keyboardOn(page);
    if (last === "key") await page.keyboard.press("Enter");
    else {
        const to = await middleOf(page, CLOSE[0]);
        if (to) await page.mouse.click(to.x, to.y);
    }
    check(
        back && kept === "ask-x" && (await closed(page)) === 1 && !(await windowUp(page)),
        last === "key" ? "on again, the keyboard is still on the close, and Enter is taken: the window goes, once" : "on again, the keyboard is still on the close, and one press of the pointer on it is taken: the window goes, once",
        { back, keyboard: kept, closed: await closed(page) },
    );
};
/** The same with long names, and a page of the app's that is taller than the stage. */
const againTall = async ({ page, check }) => {
    const { head } = await underBar({ page, check });
    const [body, stage] = [await drawn(page, "#ask-body"), await drawn(page, "#stage")];
    // (What gives way is the app's page, which scrolls in its frame: never the bar, and never the dock's line of who asks.)
    check(!!head && !!body && !!stage && body.top >= head.bottom - 0.5 && body.bottom <= stage.bottom + 0.5 && body.height >= 100, "a page taller than the room gives way: it ends where the stage ends, under the whole title bar, and is 100 high at the least", { head: head?.bottom, body: body && [body.top, body.bottom], stage: stage?.bottom });
    // ---- THE WINDOW JUST COME UP, AND NOTHING PRESSED: the keyboard is its page's when the moment is over (src/hold.ts `holdFrame`, (d)) ----
    const on = await pageCameOn(page);
    const keyboard = await keyboardAt(page);
    check(on && keyboard === "page:body", "the window just come up and nothing pressed: once its moment is over the keyboard is its page's, on no button of the page", { on, keyboard });
};

/** The frame of the app's own page in the window. */
const PAGE = "#ask-body iframe";
/** What reached the app's page, as the dummy-hooks page kept it: the answers of the page's own that were pressed, in order; how many keys the page was given; how often the keyboard came to stand on its "Approve". */
const reached = (page) =>
    page.evaluate(() => {
        const kept = document.documentElement.dataset;
        return { pressed: JSON.parse(kept.pagePressed ?? "[]"), keys: Number(kept.pageKeys ?? "0"), took: Number(kept.pageTook ?? "0") };
    });
/** Where the keyboard stands: in the app's page ("page:" and the thing of the page's own it stands on, "page:body" where on none), or on a thing of the dock's. */
const keyboardAt = (page) =>
    page.evaluate(() => {
        const at = document.activeElement;
        if (at?.tagName !== "IFRAME") return at?.dataset?.do || at?.id || at?.tagName?.toLowerCase() || null;
        const inner = at.contentDocument?.activeElement;
        return `page:${inner?.id || inner?.tagName?.toLowerCase() || ""}`;
    });
const onAnAnswer = (stop) => stop === "page:approve" || stop === "page:deny";
/** The middle of the page's own "Approve", where a pointer presses it. */
const approveAt = (page) =>
    page.evaluate((sel) => {
        const frame = document.querySelector(sel);
        const approve = frame?.contentDocument?.querySelector("#approve");
        if (!frame || !approve) return null;
        const [of, box] = [frame.getBoundingClientRect(), approve.getBoundingClientRect()];
        return { x: of.left + box.left + box.width / 2, y: of.top + box.top + box.height / 2 };
    }, PAGE);
const pressApprove = async (page) => {
    const at = await approveAt(page);
    if (at) await page.mouse.click(at.x, at.y);
    return !!at;
};
/** The page can be pressed (held-steps.mjs `pageOn`); false: that never came. */
const pageCameOn = (page) =>
    pageOn(page).then(
        () => true,
        () => false,
    );
/** Still inside the moment: the frame says so one way or the other. */
const inside = (frame) => !!frame && (frame.inert || frame.marked);
/**
 * AN APP'S OWN PAGE THAT PUTS THE KEYBOARD ON ITS OWN "Approve" AS IT LOADS, in the window of its question (issue 3037;
 * src/hold.ts `holdFrame`). The page's answers are not the dock's to turn off: the page's frame is held, and the
 * keyboard kept out of it. Twice: as the window comes up, and when the dock's small bar moves the window while the
 * keyboard stands on an answer of the page's.
 */
const keen = async ({ page, check }) => {
    // ---- AS THE WINDOW COMES UP (looked at first: the moment is short) ----
    const first = await frameIs(page, PAGE);
    const stood = await keyboardAt(page);
    const took = (await reached(page)).took;
    await page.keyboard.press("Enter");
    await page.keyboard.press("Space");
    const keyed = await reached(page);
    const aimed = await pressApprove(page);
    const pressed = await reached(page);
    const still = await frameIs(page, PAGE);
    check(
        inside(still) && took >= 1 && keyed.pressed.length === 0 && keyed.keys === 0,
        `as the window comes up its page put the keyboard on its own "Approve"; Enter and Space in that moment are not taken, and no key reaches the page`,
        { took, keyboard: stood, pressed: keyed.pressed, keys: keyed.keys, still },
    );
    check(inside(still) && aimed && pressed.pressed.length === keyed.pressed.length, `nor is a press of the pointer on the page's "Approve" taken`, { before: keyed.pressed, after: pressed.pressed });
    check(frameHeld(first) && frameHeld(still), "the page's frame says it is held, and is seen to be: inert, drawn pale, and the pointer does not reach the page", { first, still });
    // ---- ON BY ITSELF: one Tab and one Enter, taken once ----
    const cameOn = await pageCameOn(page);
    const free = await frameIs(page, PAGE);
    check(cameOn && frameFree(free), "the frame is on again by itself: no longer inert, drawn whole, and the pointer reaches the page", free);
    const back = await keyboardAt(page);
    const before = await reached(page);
    await page.keyboard.press(TAB);
    const stop = await keyboardAt(page);
    if (onAnAnswer(stop)) await page.keyboard.press("Enter");
    const after = await reached(page);
    check(
        back === "page:body" && onAnAnswer(stop) && after.pressed.length === before.pressed.length + 1 && after.pressed.at(-1) === stop.slice(5) && after.keys >= before.keys + 2,
        "the keyboard is the page's again, on no button of it: one Tab stands on an answer of the page's, and one Enter there is taken once",
        { back, stop, before: before.pressed, after: after.pressed, keys: [before.keys, after.keys] },
    );
    // ---- THE KEYBOARD ON AN ANSWER OF THE PAGE'S, AND THE BAR MOVES THE WINDOW ----
    // (The bar goes at its own press, which moves the window once; when that moment is over the keyboard is walked
    // back into the page, and the app asks once more: the bar comes, by no press of the person's.)
    await page.locator('#bar [data-do="block-no"]').click({ timeout: 3000 });
    await page.waitForFunction((sel) => document.querySelector("#bar")?.hidden && document.querySelector(sel)?.inert === true, PAGE, { timeout: 3000 }).catch(() => {});
    await pageCameOn(page);
    let walked = await keyboardAt(page);
    for (let n = 0; n < 80 && !onAnAnswer(walked); n++) {
        await page.keyboard.press(`Shift+${TAB}`);
        walked = await keyboardAt(page);
    }
    const base = await reached(page);
    await page.evaluate(() => void window.dispatchEvent(new Event("mock-asks-again")));
    const moved = await page.waitForFunction((sel) => document.querySelector("#bar")?.hidden === false && document.querySelector(sel)?.inert === true, PAGE, { timeout: 3000 }).then(
        () => true,
        () => false,
    );
    const out = await keyboardAt(page);
    await page.keyboard.press("Enter");
    await page.keyboard.press("Space");
    const keyedAgain = await reached(page);
    const aimedAgain = await pressApprove(page);
    const pressedAgain = await reached(page);
    const stillAgain = await frameIs(page, PAGE);
    check(moved && frameHeld(stillAgain), "the keyboard on an answer of the page's when the app asks once more and the bar moves the window: the page's frame says it is held, and is seen to be, for that moment too", stillAgain);
    check(
        onAnAnswer(walked) && moved && inside(stillAgain) && keyedAgain.pressed.length === base.pressed.length && keyedAgain.keys === base.keys,
        "Enter and Space in that moment are not taken, and no key reaches the page",
        { stoodOn: walked, moved, keyboard: out, before: base.pressed, after: keyedAgain.pressed, keys: [base.keys, keyedAgain.keys] },
    );
    check(moved && inside(stillAgain) && aimedAgain && pressedAgain.pressed.length === keyedAgain.pressed.length, `nor is a press of the pointer on the page's "Approve" taken in that moment`, { before: keyedAgain.pressed, after: pressedAgain.pressed });
    // ---- ON AGAIN: ONE PRESS, taken once ----
    const cameBack = await pageCameOn(page);
    const freeAgain = await frameIs(page, PAGE);
    const backAgain = await keyboardAt(page);
    await pressApprove(page);
    const last = await reached(page);
    check(
        cameBack && frameFree(freeAgain) && backAgain === "page:body" && last.pressed.length === pressedAgain.pressed.length + 1 && last.pressed.at(-1) === "approve",
        `on again by itself, the keyboard is the page's again, and one press of the pointer on the page's "Approve" is taken once`,
        { frame: freeAgain, keyboard: backAgain, before: pressedAgain.pressed, after: last.pressed },
    );
    // ---- THE SAME MOMENT ONCE MORE, AND NOTHING PRESSED IN IT: the keyboard is kept on the window's title bar, and is the page's again after ----
    // (The bar goes at its own press; when that moment is over the keyboard is walked back into the page, and the app
    // asks once more: the bar comes, by no press of the person's, and this time nothing is pressed while the frame is held.)
    await page.locator('#bar [data-do="block-no"]').click({ timeout: 3000 });
    await page.waitForFunction((sel) => document.querySelector("#bar")?.hidden && document.querySelector(sel)?.inert === true, PAGE, { timeout: 3000 }).catch(() => {});
    await pageCameOn(page);
    let stoodLast = await keyboardAt(page);
    for (let n = 0; n < 80 && !onAnAnswer(stoodLast); n++) {
        await page.keyboard.press(`Shift+${TAB}`);
        stoodLast = await keyboardAt(page);
    }
    const baseLast = await reached(page);
    await page.evaluate(() => void window.dispatchEvent(new Event("mock-asks-again")));
    const movedLast = await page.waitForFunction((sel) => document.querySelector("#bar")?.hidden === false && document.querySelector(sel)?.inert === true, PAGE, { timeout: 3000 }).then(
        () => true,
        () => false,
    );
    const keptAt = await keyboardAt(page);
    const cameLast = await pageCameOn(page);
    const backLast = await keyboardAt(page);
    const afterLast = await reached(page);
    check(
        onAnAnswer(stoodLast) && movedLast && keptAt === "header" && cameLast && backLast === "page:body" && afterLast.pressed.length === baseLast.pressed.length && afterLast.keys === baseLast.keys,
        "the same moment once more with the keyboard on an answer of the page's, and nothing pressed in it: the keyboard is kept on the window's title bar meanwhile, and is the page's again when it is over, on no button of the page",
        { stoodOn: stoodLast, moved: movedLast, meanwhile: keptAt, after: backLast, pressed: [baseLast.pressed.length, afterLast.pressed.length] },
    );
};

let browser;
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, async () => (await browser?.close().catch(() => {}), process.exit(130)));
try {
    browser = await pw[engine].launch();
    const desk = { width: 1280, height: 900 };
    const phone = { width: 390, height: 844, dark: true, touch: true };
    for (const [name, state, steps] of [
        ["a host for files", "#host-ask", host],
        ["a send in a role, the dock's sheet", "#role-approve", sheet],
        ["a send in a role, a layer's page", "#role-layer", layer],
        ["a send in a role, refused", "#role-refused", refused],
    ]) {
        await part(browser, `1280, ${name}`, { ...desk, state }, steps);
        await part(browser, `390 dark, ${name}`, { ...phone, state }, steps);
        await part(browser, `1280, ${name}, long words`, { ...desk, state: `${state}-long` }, steps);
        await part(browser, `390 dark, ${name}, long words`, { ...phone, state: `${state}-long` }, steps);
    }
    for (const [name, size] of [
        ["1280", desk],
        ["768 dark", { width: 768, height: 1024, dark: true }],
        ["402 dark", { width: 402, height: 714, dark: true, touch: true }],
        ["320", { width: 320, height: 568, touch: true }],
    ])
        await part(browser, `${name}, an app asked again at once`, { ...size, state: "#second-ask" }, again(size.touch ? "pointer" : "key"));
    await part(browser, "1280, an app asked again at once, long names and a tall page", { ...desk, state: "#second-ask-long" }, againTall);
    await part(browser, "402 dark, an app asked again at once, long names and a tall page", { width: 402, height: 714, dark: true, touch: true, state: "#second-ask-long" }, againTall);
    await part(browser, "1280, an app's page that puts the keyboard on its own answer", { ...desk, state: "#second-ask-keen" }, keen);
    await part(browser, "402 dark, an app's page that puts the keyboard on its own answer", { width: 402, height: 714, dark: true, touch: true, state: "#second-ask-keen" }, keen);
} catch (error) {
    bad++;
    console.log(`FAIL ${engine}: the walk could not be run (${String(error?.message ?? error).split("\n")[0]})`);
} finally {
    await browser?.close().catch(() => {});
}
console.log(bad ? `\n${bad} RED` : `\nall ok (${parts} parts)`);
process.exit(bad ? 1 : 0);
