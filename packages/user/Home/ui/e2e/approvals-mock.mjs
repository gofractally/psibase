// WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE, AS A PERSON SEES IT, on the dummy-hooks page (src/approvals-mock.ts:
// pictures drawn by the builders Home's page uses, src/approvals.ts, with Home's own style sheets). Issue 2701: the
// dock's own fixed words say what is approved, IN SIGHT, and what an app, a service or a page supplied is SET APART
// as its own. What is checked is what is drawn: where a thing is, that nothing lies over it, that it is inside the
// window, how it is marked. Nothing of the pictures is pressed (they answer no press); the words themselves are held
// by the unit tests (src/approvals.test.ts).
//
// A QUESTION WITH ANSWERS OF THE DOCK'S OWN IS LIVE THERE, AND IS PRESSED (issue 2945; `asked`): its answers are held
// by what holds them in the dock's page (src/answer-hold.ts), and the page's own listener hears a press that came
// through. What is checked is the rule: an answer takes no press, and no Enter or Space, until it has stood where it
// is for the moment, from its drawing and from every move of it; held, it is drawn as a press that takes none; a
// hold takes the keys from nothing. THE CLOCK OF THE HOLD IS THIS WALK'S, as the played sheet's is. WHERE THE ANSWER
// IS A LINK (the landing page's line, `#stray-line`) what the browser itself did with it is checked too: the tabs it
// opened, at the pointer's middle button as at any press.
//
// AND THE DOCK'S TWO SHEETS THAT KEEP THEIR OWN HOLD (issue 2945; `keptMoved`: the question about background
// transactions, `#ask`, and the one about the record of what was sent, `#signed-ask`; the real sheets, on the
// dummy's supervisor): their answers are moved, and what is checked is that the hold starts anew there. (Their
// clock is the page's own: every wait there is on what is drawn, with a bound.)
//
// AND ANOTHER APP'S OWN PAGE IN THE DOCK'S SHEET, PLAYED (issue 2945; `#page-ask`): there the sheet and the frame are
// kept by what keeps them in the dock's page (src/ask-hold-frame.ts, by the rule of src/ask-hold.ts), and the page in
// the frame says its hello and its height when this walk has it say them, grows when this walk has it grow, and keeps
// every press and key it is given. What is checked is what a person sees and what the page is given: that the page
// is not drawn before the sheet has its height, that a press or a key made while the sheet is FIRST held reaches
// nobody (so too where the page put its keys on a button of its own meanwhile: the dock takes them back as it hears
// of it, and the keys are pressed after that), and that one made after it reaches the button under it. A SHEET THAT
// IS HELD AGAIN, for a height that changed after its page was free, HOLDS THE POINTER AND NOT THE KEYS: a press
// reaches nobody and takes the keys from nobody, and what had the keys has them while the sheet says wait and after
// (a person who types in a field of the page loses no letter; a key goes to what has the keys, and the page's own
// buttons are its own to hold). THE
// SHEET'S CLOCK IS THIS WALK'S (it stands still but for what the walk lets pass), so that "while it is held" is not
// how fast this machine is. A place is pressed only where it is in sight. A PRESS THAT IS TO REACH THE PAGE IS MADE
// ONLY ONCE `#ask` NO LONGER HAS THE CLASS `hold` (`free`): that is the one thing a walk of a sheet waits on, and it
// waits on that and on no time. The presses made while the sheet is held are this walk's other side: they are to
// reach nobody, neither the page nor a button of the dock's (what the dock's own page was given is kept too); they
// are made with the pointer itself at the button's place, for a walker's click on a button waits a hold out.
// THE REASON FOR THE WAIT (issue 2945): a walker's click on a frame under a box that is being moved (the sheet as it
// comes in) is made without asking what it will hit (Playwright 1.65.1), lands in the dock's own page, and is lost.
// One scene stands in the sheet's coming-in (this walk stops it near its end, and ends it). No passkey is asked for
// anywhere here: there is no prompt to count.
//
//   node e2e/approvals-mock.mjs <chromium|webkit> [the page: mock-dist/index.html] [a folder for pictures | none]
//
// Each state at 1280 wide (light) and at 390 wide (dark, touch), with short and with long words. WebKit here is
// Playwright's WebKit: NOT Safari. PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core. The checks
// are held against planted faults by approvals-faults.mjs (a check goes on after one that failed; WALK_STOP=1: a part
// ends at its first red).
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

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

const part = async (browser, name, { width, height, dark = false, touch = false, state, comingIn = false }, steps) => {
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
        // (`comingIn`: THE SHEET'S COMING-IN IS THIS WALK'S TO END. It is stopped as it starts, near its end: the sheet is
        // nearly in its place, and still moved.)
        if (comingIn)
            await page.addInitScript(() =>
                document.addEventListener(
                    "animationstart",
                    (event) => {
                        if (event.animationName !== "sheet-down") return;
                        for (const one of event.target.getAnimations()) {
                            one.pause();
                            one.currentTime = 150;
                        }
                    },
                    true,
                ),
            );
        await page.goto(`${address}${state}`);
        await page.waitForFunction(() => document.documentElement.dataset.ready === "1", null, { timeout: 5000 });
        // (What comes down from under the dock's bar is measured, and pictured, where it stays: not while it still moves.)
        if (comingIn) await page.waitForFunction(() => document.getElementById("ask-body")?.getAnimations().some((one) => one.playState === "paused"), null, { timeout: 5000 });
        else await page.waitForFunction(() => ["#bar", "#ask > header"].every((part) => (document.querySelector(part)?.getAnimations().length ?? 0) === 0), null, { timeout: 5000 });
        const picture = (more = "") => (shots ? page.screenshot({ path: path.join(shots, `approvals-${engine}-${`${name} ${more}`.trim().replace(/[^a-z0-9]+/gi, "-")}.png`) }) : undefined);
        await picture();
        await steps({ page, check, touch, picture });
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

/** A host for an app's files: the dock's question, in its bar. */
const host = async ({ page, check }) => {
    const [who, means, yes, no] = [await drawn(page, "#host-ask b"), await drawn(page, "#host-means"), await drawn(page, '#bar [data-do="host-yes"]'), await drawn(page, '#bar [data-do="host-no"]')];
    check(inSight(who) && who.text.startsWith("@"), "the question names the app by its account first, in sight", who);
    check(inSight(means) && means.size >= 12 && means.text.startsWith("The app can send that host anything it knows about you here."), "what allowing means is said in the question itself, in sight, in letters of 12 at the least", means);
    check(inSight(yes) && inSight(no), "both answers are in sight", { yes, no });
    check((await page.locator("#bar .press:not(.quiet)").count()) === 1 && (await page.locator("#bar .press.quiet").count()) === 1, "one of the two answers is the primary one");
    check((await page.locator("#bar .info").count()) === 0, "nothing of the question is behind a press");
    // (A phone has no room for the question beside its answers.)
    const ask = await drawn(page, "#host-ask");
    if (page.viewportSize().width <= 700) check(!!ask && !!yes && !!no && yes.top >= ask.bottom - 0.5 && no.top >= ask.bottom - 0.5 && Math.abs(yes.top - no.top) < 1, "on a phone the question has the bar's width to itself, and its two answers stand under it, side by side", { ask: ask?.bottom, yes: yes?.top, no: no?.top });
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


// ---- a question of the dock's own, live and played (issue 2945; src/answer-hold.ts) ----
/**
 * THE DOCK'S OWN QUESTIONS, each with what a walk needs to know of it: the state it is in, the element it is drawn
 * in, its ANSWERS by what the dock's page hears of a press on each (`data-do`), which of them is the primary one,
 * its closes where it has any (nothing is decided by one), and HOW LONG ITS ANSWERS MUST HAVE STOOD: the pages' own
 * moment, 1000 ms (common-lib `STANDING_MS`), or the dock's own figure where the question kept one (1200 ms,
 * src/ask-hold.ts `ASK_HOLD_MS`). `typed`: a field of the page that the keys are in while the question comes up
 * (a person was typing). `keys`: the dock's own place for the keys while the question is first held (they go to the
 * primary answer when that hold ends), and words that stand on it (`ground`). `opens`: a thing of the question's own that a person opens, and the answers
 * stand lower for it.
 * `long`: the long names an app's listing gives move its answers when the dock's page draws again with them ("wide":
 * in a wide window only; a phone's sentence names the account alone, and its answer stands where it stood).
 */
const QUESTIONS = {
    host: { what: "the question about a host", within: "#bar", answers: { "host-yes": '#bar [data-do="host-yes"]', "host-no": '#bar [data-do="host-no"]' }, primary: "host-yes", ms: 1200, typed: "#find", long: true },
    outside: { what: "the question about a page of another network", within: "#bar", answers: { "outside-open": '#bar [data-do="outside-open"]', "outside-no": '#bar [data-do="outside-no"]' }, primary: "outside-open", ms: 1000, typed: "#find", long: true },
    block: { what: "the offer to block an app", within: "#bar", answers: { "block-yes": '#bar [data-do="block-yes"]' }, primary: "block-yes", closes: [{ what: '"Not now"', does: "block-no", at: '#bar [data-do="block-no"]' }], ms: 1000, typed: "#find", long: "wide" },
    role: {
        what: "the dock's own sheet of a send in a role",
        within: "#ask",
        answers: { "role-approve": "#ask-role-approve" },
        primary: "role-approve",
        closes: [
            { what: '"Cancel"', does: "ask-close", at: "#ask-role-close" },
            { what: "the window's close", does: "ask-close", at: "#ask-x" },
        ],
        ms: 1000,
        keys: { from: "the title bar", at: "#ask > header", ground: "#ask-app" },
        long: true,
        opens: { what: 'the "Details" of an action', at: "#ask-approve-list summary" },
    },
    // (Its "Continue as …" presses are named by their place: the accounts they name are samples, long or short.)
    apart: {
        what: "the note that this browser and this page are entered as two accounts",
        within: "#note",
        answers: { "continue-1": "#note .row > [data-continue]:nth-child(1)", "continue-2": "#note .row > [data-continue]:nth-child(2)", "sign-out": '#note [data-do="sign-out"]' },
        primary: "continue-1",
        ms: 1000,
        typed: "#find",
        long: true,
    },
    // (`stays`: an answer does not take it down. `follows`: its answer is a link, which the browser itself follows, to a tab of its own.)
    stray: { what: "the line about an account's own address", within: "#lead", answers: { "stray-open": "#stray-open" }, primary: "stray-open", ms: 1000, typed: "#find", long: true, stays: true, follows: true },
    left: { what: "the notice that a role was left", within: "#role-left", answers: { "role-left-ok": "#role-left-ok" }, primary: "role-left-ok", ms: 1000, keys: { from: "the notice", at: "#role-left .card", ground: "#role-left-words" }, long: true },
};
/** The question that is up (src/approvals-mock.ts `played`), and the ways this walk plays it and reads it. */
const answering = (page, touch, q) => {
    const play = (what, ...given) => page.evaluate(([what, given]) => void window.answerPlay[what](...given), [what, given]);
    /** How a control is drawn and marked; null: it is not drawn. */
    const look = (selector) =>
        page.evaluate((sel) => {
            const node = document.querySelector(sel);
            const box = node?.getBoundingClientRect();
            if (!node || !box.width || !box.height) return null;
            const style = getComputedStyle(node);
            const at = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
            return {
                mark: node.getAttribute("aria-disabled"),
                disabled: node.hasAttribute("disabled"),
                through: Number(style.opacity),
                pointer: style.cursor,
                box: [box.left, box.top, box.width, box.height].map((n) => Math.round(n * 10) / 10),
                moving: node.getAnimations().length,
                inSight: box.left >= -0.5 && box.top >= -0.5 && box.right <= innerWidth + 0.5 && box.bottom <= innerHeight + 0.5 && !!at && (at === node || node.contains(at)),
            };
        }, selector);
    /** A press as the device makes it: a finger's on a phone, the pointer's otherwise. NOT a walker's click on the control, which waits a hold out. */
    const press = (at) => (touch ? page.touchscreen.tap(at.x, at.y) : page.mouse.click(at.x, at.y));
    return {
        /** The clock of the hold stands still from here on, but for what this walk lets pass. */
        stop: () => page.evaluate(() => window.answerPlay.clock.stop()),
        pass: (ms) => page.evaluate((ms) => window.answerPlay.clock.pass(ms), ms),
        /**
         * The question comes up anew: another question, drawn where this one is. Gone on with once nothing of the
         * element moves any more (the bar drops in from under the dock's top bar): what is measured, and pressed,
         * stands where it stays. (What never comes to rest is not waited for: the checks say what they find.)
         */
        async ask() {
            await play("ask");
            await page.waitForFunction((within) => (document.querySelector(within)?.getAnimations({ subtree: true }).length ?? 0) === 0, q.within, { timeout: 3000 }).catch(() => undefined);
        },
        /** The dock's page draws again, with the long words or the short ones. */
        draw: (words) => play("draw", words),
        /** What the dock's own page heard pressed since this was last asked. */
        got: () => page.evaluate(() => window.answerPlay.got.splice(0)),
        look,
        press,
        /** The middle of what was looked at. */
        middle: (seen) => ({ x: seen.box[0] + seen.box[2] / 2, y: seen.box[1] + seen.box[3] / 2 }),
        /**
         * A press on a control, at its middle. ONLY WHERE ALL OF IT IS IN SIGHT (a place nobody could see is not
         * pressed): whether it was made, AND BEGAN ON THAT CONTROL, as the page itself says (what the device's press
         * began on, heard at the window before anybody else hears it). A press the engine delivered elsewhere than
         * where it was asked for is not taken for one that answered nothing.
         */
        async tap(selector) {
            const seen = await look(selector);
            if (!seen?.inSight) return false;
            await page.evaluate((sel) => {
                if (!window.pressBegan) {
                    window.pressBegan = { on: null, aimed: null };
                    for (const type of ["pointerdown", "touchstart", "mousedown"]) addEventListener(type, (event) => (window.pressBegan.on ??= event.target), true);
                }
                window.pressBegan.on = null;
                window.pressBegan.aimed = document.querySelector(sel);
            }, selector);
            await press({ x: seen.box[0] + seen.box[2] / 2, y: seen.box[1] + seen.box[3] / 2 });
            return page.evaluate(() => {
                const { on, aimed } = window.pressBegan;
                return !!on && !!aimed && (on === aimed || aimed.contains(on));
            });
        },
        /**
         * The tabs the browser opened beside this page since this was last asked: how many, and each is shut. (A
         * tab is opened a little after the press that opens it: wait for the one that is to come, `opening`, first.)
         */
        async tabs() {
            const more = page.context().pages().filter((one) => one !== page);
            for (const one of more) await one.close();
            return more.length;
        },
        /** Whether the browser opens a tab from here on, within a bound: asked for BEFORE the press that is to open it. */
        opening: (bound = 3000) => page.context().waitForEvent("page", { timeout: bound }).then(() => true, () => false),
        /** A press with the pointer's middle button, at the middle of what was looked at. */
        otherButton: (seen) => page.mouse.click(seen.box[0] + seen.box[2] / 2, seen.box[1] + seen.box[3] / 2, { button: "middle" }),
        /** What has the keys. */
        keys: () =>
            page.evaluate(() => {
                const on = document.activeElement;
                return !on || on === document.body ? "nobody" : on.matches("#ask > header") ? "the title bar" : on.matches("#role-left .card") ? "the notice" : on.getAttribute("data-do") || (on.hasAttribute("data-continue") ? `continue-${[...document.querySelectorAll("[data-continue]")].indexOf(on) + 1}` : "") || on.id || on.tagName.toLowerCase();
            }),
        /** The keys are put on a thing, as a person's Tab puts them there. */
        keysTo: (selector) => page.evaluate((sel) => document.querySelector(sel)?.focus({ preventScroll: true }), selector),
        value: (selector) => page.evaluate((sel) => document.querySelector(sel)?.value ?? null, selector),
    };
};
const sameBox = (a, b) => !!a && !!b && a.box.every((n, i) => Math.abs(n - b.box[i]) < 0.5);

/**
 * ONE OF THE DOCK'S OWN QUESTIONS, FROM ITS COMING UP TO ITS ANSWER. THE RULE: an answer takes no press, and no Enter
 * or Space, until it has stood where it is for the moment, counted from its drawing and from every move of it; held,
 * it is drawn as a press that takes none, and nothing of it moves or changes its size; a hold takes the keys from
 * nothing; the question's close stays live. THE CLOCK OF THE HOLD IS THIS WALK'S: "a millisecond before the moment is
 * over" is that, however fast this machine is. Each round begins with the question coming up anew. A press is made
 * with the device itself, at the middle of what is pressed, and only where that is in sight: a check that says a
 * press was made says so only where it could be, and where the page says the press began on that control.
 */
const asked = (kind) => async ({ page, check, touch, picture }) => {
    const q = QUESTIONS[kind];
    const play = answering(page, touch, q);
    const names = Object.keys(q.answers);
    const other = names.find((name) => name !== q.primary);
    const looks = async () => Object.fromEntries(await Promise.all(names.map(async (name) => [name, await play.look(q.answers[name])])));
    const all = (seen, is) => names.every((name) => !!seen[name] && is(seen[name]));
    const held = (seen) => all(seen, (one) => one.mark === "true");
    const free = (seen) => all(seen, (one) => one.mark === null);
    const up = async () => all(await looks(), () => true);
    /** A press on the answer `name`: whether it could be made. */
    const tap = (name) => play.tap(q.answers[name]);
    /** A press on every answer in turn: whether each could be made. */
    const tapEach = async () => {
        let made = true;
        for (const name of names) made = (await tap(name)) && made;
        return made;
    };
    const finger = touch ? "a finger" : "the pointer";
    await play.stop();

    // ---- IT COMES UP: held from its drawing, and drawn so ----
    if (q.typed) {
        await play.keysTo(q.typed);
        await page.keyboard.type("ab");
    }
    await play.ask();
    const first = await looks();
    await picture("held");
    check(held(first) && all(first, (one) => !one.disabled), `as ${q.what} comes up every answer of it is marked as taking no press, and none is disabled`, first);
    check(all(first, (one) => one.inSight && one.through >= 0.55 && one.through <= 0.65 && one.pointer === "default" && one.moving === 0), "a held answer is in sight, drawn as the dock draws a press that takes none (paler, under the plain pointer), and nothing of it moves", first);
    const keysWere = await play.keys();
    let made = await tapEach();
    let got = await play.got();
    check(made && got.length === 0 && (await up()), `${finger} on each answer while it is held: nothing is answered, and the question stays`, got);
    if (q.follows) {
        // (A LINK. A pointer has a middle button, which follows one to a tab of its own: pressed while the link is held, too.)
        const early = play.opening(1500);
        if (!touch) await play.otherButton(first[q.primary]);
        // (THE ONE WAIT OF THIS WALK THAT RUNS TO ITS BOUND WHEN ALL IS WELL: that the browser opens NO tab has no
        // moment of its own to wait for. And it cannot be left to a count further on. Seen on 21 Dec 2026 with
        // Playwright's WebKit 27.2, on a build in which the middle button was not held: a tab is told of some 120 ms
        // after the press that opens it, and of a held middle press and a press that was taken 40 ms later ONE tab
        // was told of, not two. So what a held press opened is waited for here, before anything else is pressed.)
        check(!(await early) && (await play.tabs()) === 0, `the browser followed the held link at none of those presses: it opened no tab${touch ? "" : ", at the pointer's middle button either"}`);
    }
    check((await play.keys()) === keysWere, `those presses took the keys from nothing: ${keysWere} had them and has them`, await play.keys());
    if (q.typed) {
        await page.keyboard.type("c");
        check((await play.value(q.typed)) === "abc", "what a person was typing elsewhere as the question came up goes on: every letter is in the field", await play.value(q.typed));
    }
    for (const name of names) {
        await play.keysTo(q.answers[name]);
        await page.keyboard.press("Enter");
        await page.keyboard.press("Space");
        got = await play.got();
        check(got.length === 0 && (await up()) && (await play.keys()) === name, `Enter and Space on the held answer ${name}, where the keys were put: nothing is answered, and it keeps the keys`, { got, keys: await play.keys() });
    }
    await play.pass(q.ms - 1);
    const almost = await looks();
    made = await tap(q.primary);
    got = await play.got();
    check(held(almost) && made && got.length === 0, `a millisecond before the moment is over (${q.ms - 1} ms) every answer is held still, and a press answers nothing`, { almost, got });
    await play.pass(1);
    const whole = await looks();
    await picture("free");
    // (A LINK'S POINTER IS THE BROWSER'S OWN: Playwright's WebKit 27.2 computes `auto` for one, and shows the hand over it.)
    const hand = (one) => one.pointer === "pointer" || (!!q.follows && one.pointer === "auto");
    check(free(whole) && all(whole, (one) => one.through === 1 && hand(one)), `once they have stood for the moment (${q.ms} ms) the answers carry no mark and are drawn whole`, whole);
    check(names.every((name) => sameBox(first[name], whole[name])), "held or free, an answer has the same place and the same size: nothing moved, and no word came or went", { first, whole });
    const opening = q.follows ? play.opening() : undefined;
    made = await tap(q.primary);
    got = await play.got();
    check(made && got.join() === q.primary && (await up()) === !!q.stays, `${finger} on ${q.primary}, once it has stood: the dock's page hears that press, and the question ${q.stays ? "stays (the browser follows the link)" : "is taken down"}`, got);
    if (q.follows) {
        // (WHAT THE BROWSER ITSELF DID WITH THE LINK, from the question's coming up to here.)
        const came = await opening;
        const tabs = await play.tabs();
        check(came && tabs === 1, "the browser followed the link at that press: one tab was opened", { came, tabs });
        if (!touch) {
            await play.ask();
            await play.pass(q.ms);
            const other = play.opening();
            await play.otherButton(await play.look(q.answers[q.primary]));
            const followed = await other;
            check(followed && (await play.tabs()) === 1, "the pointer's middle button on the link, once it has stood: the browser follows it, to a tab of its own");
        }
    }

    // ---- ITS CLOSES, by which nothing is decided: never held ----
    for (const close of q.closes ?? []) {
        await play.ask();
        const [answer, shut] = [await looks(), await play.look(close.at)];
        check(held(answer) && !!shut && shut.inSight && shut.mark === null && !shut.disabled && shut.through === 1, `while the answer is held ${close.what} carries no mark and is drawn whole, in sight`, { answer, shut });
        made = await play.tap(close.at);
        got = await play.got();
        check(made && got.join() === close.does && !(await up()), `${finger} on ${close.what} while the answer is held: the dock's page hears it at once, and the question is taken down`, got);
        await play.ask();
        await play.keysTo(close.at);
        await page.keyboard.press("Enter");
        got = await play.got();
        check(got.join() === close.does && !(await up()), `Enter on ${close.what} while the answer is held: heard at once`, got);
    }

    // ---- THE KEYS, AS IT COMES UP: on the dock's own place until the first hold is over, and no key that was down before answers ----
    if (q.keys) {
        const shut = q.closes?.[0];
        await play.ask();
        const came = await play.keys();
        await play.pass(q.ms - 1);
        const almostThere = await play.keys();
        check(came === q.keys.from && almostThere === q.keys.from, `as ${q.what} comes up the keys are on ${q.keys.from}, and a millisecond before the moment is over they are there still: no answer has them`, { came, almostThere });
        await play.pass(1);
        check((await play.keys()) === q.primary, `once the moment is over the keys go to ${q.primary}`, await play.keys());
        await page.keyboard.press("Enter");
        got = await play.got();
        check(got.join() === q.primary, `and Enter pressed there then is heard`, got);
        // (A KEY THAT WAS DOWN AS THE QUESTION CAME UP, pressed for something else: let go once the answer has the
        // keys, and let go after it repeated there.)
        for (const key of ["Enter", "Space"]) {
            const heard = [];
            for (const repeats of [false, true]) {
                await play.ask();
                await page.keyboard.down(key);
                await play.pass(q.ms);
                heard.push(await play.keys());
                if (repeats) await page.keyboard.down(key);
                await page.keyboard.up(key);
                heard.push(...(await play.got()), (await up()) ? "up" : "taken down");
            }
            check(heard.join() === [q.primary, "up", q.primary, "up"].join(), `${key} was down since before ${q.primary} had the keys: it answers nothing, neither let go there at once nor after it repeated there`, heard);
        }
        if (shut) {
            await play.ask();
            await play.keysTo(shut.at);
            await play.pass(q.ms);
            check((await play.keys()) === shut.does, `the person put the keys on ${shut.what} while the answer was first held: they are there when the moment is over`, await play.keys());
        }
        await play.ask();
        await page.evaluate(() => document.activeElement?.blur());
        const none = await play.keys();
        await play.pass(q.ms);
        check(none === "nobody" && (await play.keys()) === q.primary, `nothing had the keys when the moment was over: they go to ${q.primary}`, { none, keys: await play.keys() });
    }

    // ---- each other answer, and Enter ----
    if (other) {
        await play.ask();
        await play.pass(q.ms);
        made = await tap(other);
        got = await play.got();
        check(made && got.join() === other, `${finger} on ${other}, once it has stood: heard`, got);
    }
    await play.ask();
    await play.pass(q.ms);
    await play.keysTo(q.answers[q.primary]);
    await page.keyboard.press("Enter");
    got = await play.got();
    check(got.join() === q.primary, `Enter on ${q.primary}, once it has stood: heard`, got);

    // ---- ANOTHER QUESTION, drawn exactly where this one's answers stand ----
    await play.ask();
    await play.pass(q.ms);
    const before = await looks();
    await play.ask();
    const anew = await looks();
    check(free(before) && names.every((name) => sameBox(before[name], anew[name])) && held(anew), "asked again while its answers stand free: the new question's answers, drawn where the last one's stood, are held from their own drawing", { before, anew });
    made = await tap(q.primary);
    got = await play.got();
    check(made && got.length === 0, "and a press on one answers nothing", got);
    await play.pass(q.ms - 1);
    made = await tap(q.primary);
    got = await play.got();
    check(made && got.length === 0, "nor a millisecond before its own moment is over", got);
    await play.pass(1);
    made = await tap(q.primary);
    got = await play.got();
    check(made && got.join() === q.primary, "and once that is over, it is heard", got);

    // ---- THE DOCK'S PAGE DRAWS AGAIN, and nothing moved: the moment does not start again ----
    await play.ask();
    await play.pass(q.ms);
    const drawnOnce = await looks();
    await play.draw();
    const drawnTwice = await looks();
    made = await tap(q.primary);
    got = await play.got();
    check(free(drawnOnce) && free(drawnTwice) && names.every((name) => sameBox(drawnOnce[name], drawnTwice[name])) && made && got.join() === q.primary, "drawn again with the same words, the answers stand where they stood: they stay free, and a press is heard", { drawnOnce, drawnTwice, got });

    // ---- THE DOCK'S PAGE DRAWS AGAIN, with longer words: the answers stand elsewhere ----
    if (q.long === true || (q.long === "wide" && page.viewportSize().width > 700)) {
        await play.ask();
        await play.pass(q.ms);
        // (Where the keys rest meanwhile: the field a person types in; or the dock's own place, where the person put them back.)
        if (q.typed ?? q.keys?.at) await play.keysTo(q.typed ?? q.keys.at);
        const stood = await looks();
        await play.draw("long");
        const moved = await looks();
        await picture("held again, drawn with long words");
        check(free(stood) && names.some((name) => !sameBox(stood[name], moved[name])) && held(moved) && all(moved, (one) => one.through >= 0.55 && one.through <= 0.65), "drawn again with the long names, the answers stand elsewhere than they stood: they are held again from that drawing, and drawn so at once", { stood, moved });
        // (WHERE THE PERSON AIMED: whatever stands there now.)
        if (stood[q.primary]) await play.press(play.middle(stood[q.primary]));
        made = !!stood[q.primary] && (await tapEach());
        got = await play.got();
        check(made && got.length === 0 && (await up()), `${finger} where ${q.primary} stood before, and on each answer where it stands now: nothing is answered`, got);
        if (q.typed) {
            await page.keyboard.type("d");
            check((await play.keys()) !== "nobody" && (await play.value(q.typed)) === "abcd", "the keys are where they were, and what is typed there goes on", { keys: await play.keys(), value: await play.value(q.typed) });
        }
        if (q.keys) check((await play.keys()) === q.keys.from, `the keys are where the person had put them, on ${q.keys.from}: those presses took them from nothing`, await play.keys());
        await play.pass(q.ms - 1);
        const still = await looks();
        made = await tap(q.primary);
        got = await play.got();
        check(held(still) && made && got.length === 0, "a millisecond before the moment after that move is over, they are held still", { still, got });
        await play.pass(1);
        const again = await looks();
        if (q.keys) check(free(again) && (await play.keys()) === q.keys.from, `a later hold gives the keys to nothing: when it is over they are on ${q.keys.from} still`, { again, keys: await play.keys() });
        made = await tap(q.primary);
        got = await play.got();
        check(free(again) && made && got.join() === q.primary, "and once it is over they are free, and a press is heard", { again, got });
        await play.draw("short");
    }

    // ---- A THING OF THE QUESTION'S OWN IS OPENED, and the answers stand lower: nobody draws, nobody presses an answer ----
    if (q.opens) {
        await play.ask();
        await play.pass(q.ms);
        const stood = await looks();
        made = await play.tap(q.opens.at);
        const heldAtOnce = await page
            .waitForFunction((answers) => answers.every((sel) => document.querySelector(sel)?.getAttribute("aria-disabled") === "true"), Object.values(q.answers), { timeout: 3000 })
            .then(() => true, () => false);
        const lower = await looks();
        await picture("held again, a thing of its own opened");
        check(free(stood) && made && names.some((name) => !sameBox(stood[name], lower[name])) && heldAtOnce && all(lower, (one) => one.through >= 0.55 && one.through <= 0.65), `${q.opens.what} was opened and the answers stand elsewhere: they are held again by that alone, and drawn so, before anybody presses one`, { stood, lower });
        made = await tap(q.primary);
        got = await play.got();
        check(made && got.length === 0 && (await up()), "a press on one then answers nothing", got);
        await play.pass(q.ms - 1);
        const still = await looks();
        await play.pass(1);
        const again = await looks();
        made = await tap(q.primary);
        got = await play.got();
        check(held(still) && free(again) && made && got.join() === q.primary, "a millisecond before the moment after that is over they are held still; once it is over a press is heard", { still, again, got });
    }

    // ---- THE WINDOW CHANGES ITS SIZE: nobody draws, the window's own word holds the answers ----
    // (ITS WIDTH ALONE. Seen on 21 Dec 2026 with Playwright's WebKit 27.2: the first press after the window's HEIGHT
    // was changed by 60 was delivered 60 higher than it was asked for (asked at y 399.75, begun at y 339, on the
    // words over the button). That is the walker's, and a press that misses says nothing of a hold.)
    await play.ask();
    await play.pass(q.ms);
    const size = page.viewportSize();
    const keysThen = await play.keys();
    await page.setViewportSize({ width: size.width - 40, height: size.height });
    const heldAgain = await page
        .waitForFunction((answers) => answers.every((sel) => document.querySelector(sel)?.getAttribute("aria-disabled") === "true"), Object.values(q.answers), { timeout: 3000 })
        .then(() => true, () => false);
    check(heldAgain, "the window was made smaller: every answer is held again, with nobody having drawn anything", await looks());
    made = await tap(q.primary);
    got = await play.got();
    check(made && got.length === 0 && (await play.keys()) === keysThen, `a press answers nothing, and the keys are where they were (${keysThen})`, { got, keys: await play.keys() });
    if (q.keys) {
        // (THE DOCK'S OWN PLACE FOR THE KEYS IS THE QUESTION'S GROUND: only a script gives it the keys, and a press on it while the answers are held takes them from nothing.)
        const ground = await play.look(q.keys.ground);
        if (ground?.inSight) await play.press(play.middle(ground));
        check(!!ground?.inSight && (await play.keys()) === keysThen, `nor does a press on ${q.keys.from} itself take the keys while the answer is held: they are where they were (${keysThen})`, { ground, keys: await play.keys() });
    }
    await play.pass(q.ms - 1);
    check(held(await looks()), "a millisecond before the moment after it is over, they are held still");
    await play.pass(1);
    made = await tap(q.primary);
    got = await play.got();
    check(made && got.join() === q.primary, "and once it is over a press is heard", got);
    await page.setViewportSize(size);
};

// ---- a sheet of the dock's that keeps its own hold: its answers moved (issue 2945) ----
/**
 * THE DOCK'S TWO SHEETS THAT KEEP THEIR OWN HOLD (src/background-core.ts, src/signed-core.ts: counted from when the
 * sheet came into view, and told to the supervisor), each with what a walk needs to know of it: the sheet, its parts
 * that come down moving, its two answers, its close, where the page notes what the supervisor was told
 * (`data-…` of the document), and what the supervisor is told when the sheet is closed with nothing decided.
 */
const KEPT = {
    background: { what: "the question about background transactions", sheet: "#bg-ask", parts: ["#bg-ask > header", "#bg-ask-body"], allow: "#bg-ask-allow", no: "#bg-ask-not-now", close: "#bg-ask-x", told: "sent", closed: "undecided" },
    signed: { what: "the question about the record of what was sent", sheet: "#signed-ask", parts: ["#signed-ask > header", "#signed-ask-body"], allow: "#signed-ask-allow", no: "#signed-ask-not-now", close: "#signed-ask-x", told: "reads", closed: "deny" },
};
/** The hold of those sheets: Home's one figure (src/ask-hold.ts `ASK_HOLD_MS`). */
const KEPT_HOLD_MS = 1200;
/**
 * ONE OF THOSE SHEETS, ITS ANSWERS MOVED. THE RULE: "Allow" and "Not now" take no press until they have stood where
 * they are for the sheet's moment, counted from when it came into view AND FROM EVERY MOVE OF THEM; held anew, they
 * are drawn so (as the sheet draws its hold); the keys are taken from nothing; the sheet's close stays live. The
 * sheet's clock is the page's own here, so every wait is on what is drawn, with a bound, and a press that is to come
 * "in that moment" says how long after the move it came.
 */
const keptMoved = (kind) => async ({ page, check, touch }) => {
    const k = KEPT[kind];
    const play = answering(page, touch, { within: k.sheet });
    const finger = touch ? "a finger" : "the pointer";
    const bound = { timeout: 5000 };
    const yes = () => true;
    const no = () => false;
    /** The sheet is up, alone, and has come to rest (it comes down moving). */
    const atRest = () => page.waitForFunction(([sheet, parts]) => document.querySelectorAll(sheet).length === 1 && parts.every((part) => document.querySelector(part)?.getAnimations().length === 0), [k.sheet, k.parts], bound).then(yes, no);
    /** Its two answers are drawn held (dim), or whole: waited for. When they were first seen so, by the page's clock. */
    const drawnAs = (dim) =>
        page
            .waitForFunction(
                ([answers, dim]) =>
                    answers.every((sel) => {
                        const one = document.querySelector(sel);
                        return !!one && Number(getComputedStyle(one).opacity) < 0.9 === dim;
                    }) && performance.now(),
                [[k.allow, k.no], dim],
                bound,
            )
            .then((at) => at.jsonValue(), no);
    const up = () => page.evaluate((sheet) => !!document.querySelector(sheet), k.sheet);
    const gone = () => page.waitForFunction((sheet) => !document.querySelector(sheet), k.sheet, bound).then(yes, no);
    /** What the supervisor was told of a question, in order. */
    const told = () => page.evaluate((key) => JSON.parse(document.documentElement.dataset[key] ?? "[]").filter((one) => "answer" in one), k.told);
    const size = page.viewportSize();

    // ---- the answers move while the keys are on the sheet's close: held anew, the keys stay, the close is live ----
    let rested = await atRest();
    let whole = await drawnAs(false);
    check(rested && !!whole, `${k.what} is up and has come to rest, and its two answers come to be drawn whole`);
    await play.keysTo(k.close);
    const keysWere = await play.keys();
    let before = await told();
    await page.setViewportSize({ width: size.width - 40, height: size.height });
    let dim = await drawnAs(true);
    check(!!dim, "the window was made narrower and the answers stand elsewhere: they are drawn held anew, by that alone");
    check((await play.keys()) === keysWere, `the keys are where they were, on the sheet's close: the hold that started anew took them from nothing (${keysWere})`, await play.keys());
    await page.keyboard.press("Enter");
    let went = await gone();
    let after = await told();
    check(went && after.length === before.length + 1 && after[after.length - 1].answer === k.closed, "Enter on the close while the answers are held anew: the sheet goes at once, with nothing decided", after);

    // ---- asked again; the answers move: a press in that moment is not taken, and one after it is ----
    await page.reload();
    await page.waitForFunction(() => document.documentElement.dataset.ready === "1", null, bound);
    rested = await atRest();
    whole = await drawnAs(false);
    before = await told();
    await page.setViewportSize(size);
    dim = await drawnAs(true);
    check(rested && !!whole && !!dim, "asked again, come to rest and drawn whole; the window was made wider: the answers are drawn held anew");
    let made = await play.tap(k.no);
    const pressedAfter = Math.round((await page.evaluate(() => performance.now())) - dim);
    after = await told();
    check(made && pressedAfter < KEPT_HOLD_MS && (await up()) && after.length === before.length, `${finger} on "Not now" in that moment: not taken, the sheet stays and the supervisor is told nothing`, { pressedAfter, after });
    whole = await drawnAs(false);
    made = await play.tap(k.allow);
    went = await gone();
    after = await told();
    const last = after[after.length - 1];
    check(!!whole && made && went && after.length === before.length + 1 && last?.answer === "allow" && last.shown_ms >= KEPT_HOLD_MS, `${finger} on "Allow" once they are drawn whole again: taken, and the supervisor is told how long they had stood (${KEPT_HOLD_MS} ms at the least)`, after);
};

// ---- another app's own page in the dock's sheet, played ----
/** What the page was given, in words: "click on decline", "keydown Enter on approve". */
const told = (got) => got.map((one) => `${one.type}${one.key ? ` ${one.key === " " ? "Space" : one.key}` : ""} on ${one.on}`);
/** The page was given a press (a click) on its button `id`, and nothing on anything else. */
const pressed = (got, id) => got.some((one) => one.type === "click" && one.on === id) && got.every((one) => one.on === id);
/** Two boxes are the same box. */
const same = (a, b) => ["top", "bottom", "left", "right"].every((side) => Math.abs(a[side] - b[side]) < 0.5);
/** The sheet's played page (src/approvals-mock.ts), and the ways this walk plays it and reads it. */
const playing = async (page, touch) => {
    const frameAt = await page.waitForSelector("#ask-body iframe", { state: "attached", timeout: 5000 });
    const frame = await frameAt.contentFrame();
    // (What the dock's OWN page is given of a press: a press the page in the frame takes is not heard of here.)
    await page.evaluate(() => {
        window.dockGot = [];
        addEventListener(
            "click",
            (event) => {
                const on = event.target instanceof Element ? event.target : null;
                const control = on?.closest("button, a, input, select, textarea, summary, [role=button], [data-do]");
                window.dockGot.push(control ? `a control (${control.id || control.getAttribute("data-do") || control.tagName.toLowerCase()})` : on?.closest("#ask-body") ? "the sheet's body" : on?.closest("#ask") ? "the sheet" : "what is under the sheet");
            },
            true,
        );
    });
    let heard = 0;
    /** The dock's page has heard one more thing of the frame (what a page says is not there the moment it is said). */
    const hears = () => page.waitForFunction((n) => window.askPlay.heard.length >= n, ++heard, { timeout: 5000 });
    const does = (what, ...given) => frame.evaluate(([what, given]) => void window.played[what](...given), [what, given]);
    const says = async (what, ...given) => {
        await does(what, ...given);
        await hears();
    };
    return {
        frame,
        /** How long a sheet must have stood still before its page takes a press or a key: the page's own figure (src/ask-hold.ts `ASK_HOLD_MS`, which the unit tests hold). */
        hold: await page.evaluate(() => window.askPlay.holdMs),
        hears,
        /** The played page does a thing of its own that the dock's page hears nothing of (its keys go to one of its buttons). */
        does,
        /** The played page says a thing (its hello, its height, its height after it grew), and the dock's page has heard it. */
        says,
        /**
         * The same, WATCHED: the frame's height, and whether the page is drawn, on every picture from before the
         * page says it until 200 ms after the dock's page heard it.
         */
        async watched(what, ...given) {
            const watching = page.evaluate(
                (n) =>
                    new Promise((done) => {
                        const frame = document.querySelector("#ask-body iframe");
                        const seen = [];
                        let since;
                        // (A browser that draws no pictures: said, and the check that asked is red.)
                        const never = setTimeout(() => done({ seen, late: true }), 4000);
                        const picture = () => {
                            seen.push([Math.round(frame.getBoundingClientRect().height * 10) / 10, getComputedStyle(frame).visibility === "visible"]);
                            if (since === undefined && window.askPlay.heard.length >= n) since = performance.now();
                            if (since !== undefined && performance.now() - since >= 200) return void (clearTimeout(never), done({ seen }));
                            requestAnimationFrame(picture);
                        };
                        requestAnimationFrame(picture);
                    }),
                heard + 1,
            );
            await says(what, ...given);
            return watching;
        },
        /**
         * The played page puts its keys on a button of its own, and the dock's page has heard that the keys left its
         * own document (its window's blur, a task later: src/approvals-mock.ts, as main.ts `keysWent`).
         */
        async takesKeys(id) {
            const before = await page.evaluate(() => window.askPlay.went.times);
            await does("keysTo", id);
            await page.waitForFunction((n) => window.askPlay.went.times > n, before, { timeout: 5000 });
        },
        /** The sheet's clock stands still from here on, but for what this walk lets pass. */
        stop: () => page.evaluate(() => window.askPlay.clock.stop()),
        pass: (ms) => page.evaluate((ms) => window.askPlay.clock.pass(ms), ms),
        /** What the page was given since this was last asked. */
        got: () => frame.evaluate(() => window.played.got.splice(0)),
        /** Where in the dock's own page the presses since this was last asked landed. */
        dockGot: () => page.evaluate(() => window.dockGot.splice(0)),
        /** THE ONE THING A WALK OF A SHEET WAITS ON before a press that is to reach the page: the sheet no longer says wait. */
        free: () => page.waitForFunction(() => !document.getElementById("ask").classList.contains("hold"), null, { timeout: 2000 }),
        /** The page's field to type in: what is in it, and whether it has the keys (the page's keys are on it, and the page's window has the focus). */
        field: () => frame.evaluate(() => ({ value: document.getElementById("note").value, keys: document.activeElement?.id === "note" && document.hasFocus() })),
        /** What of the page has the keys: a button's or the field's name; "nothing of it" where the page's window has not the focus. */
        keysOn: () => frame.evaluate(() => (document.hasFocus() ? document.activeElement?.id || "the page's body" : "nothing of it")),
        /** How tall the page is by itself. */
        own: () => frame.evaluate(() => window.played.own()),
        /** The middle of a button of the page, in the window. ONLY WHERE ALL OF IT IS IN SIGHT: inside its frame and inside the window. */
        async where(id) {
            const [box, around, { width, height }] = [await frame.locator(`#${id}`).boundingBox(), await frameAt.boundingBox(), page.viewportSize()];
            if (!box || !around || box.x < around.x - 0.5 || box.y < around.y - 0.5 || box.x + box.width > Math.min(around.x + around.width, width) + 0.5 || box.y + box.height > Math.min(around.y + around.height, height) + 0.5) throw new Error(`the page's ${id} is not all in sight: ${JSON.stringify({ box, around })}`);
            return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
        },
        /** A press as the device makes it: a finger's on a phone, the pointer's otherwise. */
        press: (at) => (touch ? page.touchscreen.tap(at.x, at.y) : page.mouse.click(at.x, at.y)),
        /** The sheet as it is drawn: whether its page is drawn, what has the keys, where its parts are, and what is scrolled. */
        sheet: () =>
            page.evaluate(() => {
                const box = (node) => {
                    const { top, bottom, left, right, height } = node.getBoundingClientRect();
                    return { top, bottom, left, right, height };
                };
                const ask = document.getElementById("ask");
                const frame = ask.querySelector("#ask-body iframe");
                const on = document.activeElement;
                return {
                    drawn: getComputedStyle(frame).visibility === "visible" && frame.getBoundingClientRect().height > 0,
                    held: ask.classList.contains("hold"),
                    // (THE SIGN OF THE HOLD: what the sheet's body lays over the page.)
                    sign: ((over) => ({
                        there: over.content !== "none",
                        through: Number(over.opacity),
                        ground: over.backgroundColor,
                        own: getComputedStyle(document.getElementById("ask-body")).backgroundColor,
                        over: over.position === "absolute" && [over.top, over.right, over.bottom, over.left].every((side) => side === "0px"),
                        moving: document.getElementById("ask-body").getAnimations({ subtree: true }).length,
                    }))(getComputedStyle(document.getElementById("ask-body"), "::after")),
                    keys: on === frame ? "the page" : !on || on === document.body ? "nobody" : on.id || (on === ask.querySelector("header") ? "the title bar" : on.tagName.toLowerCase()),
                    header: box(ask.querySelector("header")),
                    body: box(document.getElementById("ask-body")),
                    frame: box(frame),
                    stage: box(document.getElementById("stage")),
                    scrolled: [document.scrollingElement, document.body, document.getElementById("stage"), ask, document.getElementById("ask-body")].map((node) => node.scrollTop),
                    window: [innerWidth, innerHeight],
                };
            }),
    };
};

/**
 * What was reached since this was last asked: of the page in the frame, and of the dock's own page. `nobody`: nothing
 * of the page, and of the dock's own page nothing but the sheet's body, which answers no press. `presses`: how many
 * presses were made meanwhile (each is to have landed on the sheet's body).
 */
const reached = async (play, presses = 0) => {
    const [got, dock] = [await play.got(), await play.dockGot()];
    return { got, found: { page: told(got), dock }, nobody: got.length === 0 && dock.length === presses && dock.every((on) => on === "the sheet's body"), onlyThePage: dock.length === 0 };
};

/** The sign of a hold as it is to be seen: the sheet's own ground over all of the page, half through (the page is neither whole nor gone), and standing still. */
const dimmed = (sign) => sign.there && sign.over && sign.ground === sign.own && sign.through >= 0.35 && sign.through <= 0.65 && sign.moving === 0;

/** The page says hello, then LATE how tall it is; it is pressed while the sheet is new, and after; then it GROWS by 52 px, which puts its Approve where its Decline stood. */
const lateAndGrown = async ({ page, check, touch, picture }) => {
    const play = await playing(page, touch);
    const HOLD = play.hold;
    // (Its frame's load.)
    await play.hears();
    await play.stop();
    const first = await play.sheet();
    await play.says("hello");
    await play.pass(10_000);
    let at = await play.sheet();
    check(!at.drawn, "the page said hello and not how tall it is: it is not drawn, however long that lasts", { drawn: at.drawn, frame: at.frame.height });
    const own = await play.own();
    const coming = await play.watched("height");
    at = await play.sheet();
    check(at.drawn && at.frame.top >= at.header.bottom - 0.5 && at.frame.bottom <= at.window[1] + 0.5, "once it has said how tall it is too the page is drawn, under the dock's title bar and inside the window", { drawn: at.drawn, frame: at.frame, header: at.header.bottom });
    const drawnAs = [...new Set(coming.seen.filter(([, drawn]) => drawn).map(([tall]) => tall))];
    check(drawnAs.length === 1 && Math.abs(drawnAs[0] - own) < 1, "from the first picture the page is drawn in its frame is as tall as the page said, and never any other height", { seen: drawnAs, said: own, pictures: coming.seen.length, ...(coming.late ? { late: true } : {}) });
    await picture("drawn");
    // THE SIGN THAT THE PAGE IS NOT YET TO BE PRESSED, for a finger as for a pointer: it is seen dimmed.
    const held = at;
    check(dimmed(held.sign), "while the sheet is held its page is seen dimmed: the sheet's own ground lies over all of it, half through, and nothing of it moves", held.sign);
    // WHILE THE SHEET IS NEW (the clock stands still: no time has passed since the page was drawn).
    await page.keyboard.press("Enter");
    const keyed = await play.got();
    check(held.keys === "the title bar" && keyed.length === 0, "and while it is first held the keys are not the page's: they are on the sheet's title bar, as it came up, and Enter reaches nobody in the page", { keys: held.keys, page: told(keyed) });
    const decline = await play.where("decline");
    await play.press(decline);
    let to = await reached(play, 1);
    check(to.nobody, "a press at Decline, made as the page is first drawn, reaches nobody: not the page, and of the dock's own page only the sheet's body", to.found);
    await play.pass(HOLD - 1);
    await play.press(decline);
    to = await reached(play, 1);
    check(to.nobody, "a millisecond before the sheet has stood still for the hold's time, a press at Decline still reaches nobody", to.found);
    await play.pass(1);
    at = await play.sheet();
    check(!at.held && at.keys === "the page" && (await play.frame.evaluate(() => document.hasFocus())), "when the sheet has stood still for the hold's time it no longer says wait, and the keys are in the page", { held: at.held, keys: at.keys });
    check(!at.sign.there && same(held.frame, at.frame), "and nothing lies over the page any more: it is whole at one step, where it was and as large as it was while it was dimmed", { sign: at.sign, held: held.frame, free: at.frame });
    await picture("free");
    await play.free();
    await play.press(decline);
    to = await reached(play);
    check(pressed(to.got, "decline") && to.onlyThePage, "and a press at Decline reaches Decline, and nothing of the dock's own", to.found);
    // (The page has its keys on its Decline: a page puts them where it likes while it may have them.)
    await play.does("keysTo", "decline");

    // THE PAGE GROWS BY 52 PX OVER ITS BUTTONS, as a line that came late does: its Approve now stands where its Decline stood.
    const before = await play.sheet();
    const growing = await play.watched("grow", 52);
    const grown = await play.sheet();
    check(dimmed(grown.sign), "held again for its new height, the page is seen dimmed again", grown.sign);
    check(same(first.header, grown.header) && Math.abs(first.body.top - grown.body.top) < 0.5, "from before the page was drawn until it had grown, the sheet's title bar and the top of its body stayed where they were", { first: [first.header, first.body.top], grown: [grown.header, grown.body.top], scrolled: grown.scrolled });
    const approve = await play.where("approve");
    if (Math.abs(approve.x - decline.x) > 1 || Math.abs(approve.y - decline.y) > 1) throw new Error(`the played page is not what this walk takes it for: Approve does not stand where Decline stood (${JSON.stringify({ approve, decline })})`);
    await picture("grown");
    // THE SHEET IS HELD AGAIN: THE POINTER, NOT THE KEYS. A key goes to what has the keys wherever that stands (the
    // page's own buttons are its own to hold: common-lib `standing` does it for a page that uses it; this played page
    // holds nothing), so the keys are where they were and Enter reaches the button that has them.
    const on = await play.keysOn();
    await page.keyboard.press("Enter");
    to = await reached(play);
    check(grown.keys === "the page" && on === "decline" && pressed(to.got, "decline") && to.onlyThePage, "the page grew by 52 px while it had the keys on its Decline: they are still there while the sheet is held again, and Enter reaches what has the keys", { keys: grown.keys, on, ...to.found });
    await play.press(decline);
    to = await reached(play, 1);
    check(to.nobody, "Approve stands where Decline stood: a press at that place reaches nobody, neither the page nor a button of the dock's", to.found);
    const lower = await play.where("decline");
    await play.press(lower);
    to = await reached(play, 1);
    check(to.nobody, "nor does a press at Decline where it stands now", to.found);
    at = await play.sheet();
    const still = await play.keysOn();
    check(at.keys === "the page" && still === "decline", "and neither press took the keys from the page's Decline", { keys: at.keys, on: still });
    const steps = [...new Set(growing.seen.map(([tall]) => tall))];
    check(steps.length <= 2 && Math.abs(steps.at(-1) - (before.frame.height + 52)) < 1 && (steps.length === 1 || Math.abs(steps[0] - before.frame.height) < 1), "the sheet takes its new height in one step: on every picture its frame is as tall as before or as tall as the page now says", { seen: steps, before: before.frame.height, pictures: growing.seen.length, ...(growing.late ? { late: true } : {}) });

    // IT GROWS AGAIN WHILE IT IS HELD: the hold is counted from the LAST change.
    await play.pass(HOLD - 200);
    await play.says("grow", 20);
    await play.pass(200);
    await play.press(await play.where("decline"));
    to = await reached(play, 1);
    check(to.nobody, "the page grew again while the sheet was held: where the hold of the first change would have ended, a press at Decline reaches nobody", to.found);
    await play.pass(HOLD - 201);
    await play.press(await play.where("approve"));
    to = await reached(play, 1);
    check(to.nobody, "nor does a press at Approve a millisecond before the hold's time since the last change", to.found);
    await play.pass(1);
    at = await play.sheet();
    check(!at.held && at.keys === "the page" && (await play.frame.evaluate(() => document.hasFocus())), "when the sheet has stood still for the hold's time again it no longer says wait, and the keys are in the page as before", { held: at.held, keys: at.keys });
    await play.free();
    await play.press(await play.where("decline"));
    to = await reached(play);
    check(pressed(to.got, "decline") && to.onlyThePage, "and a press at Decline, where it stands now, reaches Decline", to.found);
};

/** Three heights within 20 ms of first sight, as a page says them while it lays itself out (the third is what counts). */
const threeAtFirstSight = async ({ page, check, touch }) => {
    const play = await playing(page, touch);
    const HOLD = play.hold;
    await play.hears();
    await play.stop();
    await play.says("hello");
    const own = await play.own();
    await play.says("height", own);
    await play.pass(2);
    await play.says("height", own + 17);
    await play.pass(16);
    await play.says("height", own + 18);
    const decline = await play.where("decline");
    // (A page that puts its keys on its first button as it comes up.)
    await play.takesKeys("approve");
    const taken = await play.sheet();
    await page.keyboard.press("Enter");
    await page.keyboard.press("Space");
    let to = await reached(play);
    check(taken.keys === "the title bar" && to.nobody, "the page puts its keys on Approve as it is first drawn: the dock takes them back to its title bar, and Enter and Space then reach nobody", { keys: taken.keys, ...to.found });
    await play.pass(HOLD - 18);
    await play.press(decline);
    to = await reached(play, 1);
    check(to.nobody, "three heights within 20 ms of first sight: where the hold of the first would have ended, a press at Decline reaches nobody", to.found);
    await play.pass(17);
    await play.press(decline);
    to = await reached(play, 1);
    check(to.nobody, "nor a millisecond before the hold's time since the third", to.found);
    await play.pass(1);
    const at = await play.sheet();
    check(!at.held, "the hold's time after the third the sheet no longer says wait", { held: at.held });
    await play.free();
    await play.press(decline);
    to = await reached(play);
    check(pressed(to.got, "decline") && to.onlyThePage, "and a press at Decline reaches Decline", to.found);
    check(Math.abs(at.frame.height - (own + 18)) < 1, "and the sheet has the last of the three heights", { frame: at.frame.height, said: own + 18 });
};

/** THE SHEET IS STILL COMING IN, long after the hold's time: pressed at once, with the pointer and as a walker's click; then it has come in. */
const pressedAsItComesIn = async ({ page, check, touch, picture }) => {
    const play = await playing(page, touch);
    const HOLD = play.hold;
    await play.hears();
    await play.stop();
    await play.says("hello");
    await play.says("height");
    await play.pass(HOLD + 60_000);
    let at = await play.sheet();
    await picture("coming in");
    check(at.drawn && at.held && at.sign.moving > 0, "the hold's time is long past and the sheet is still coming in: its page is drawn, and the sheet still says wait", { drawn: at.drawn, held: at.held, moving: at.sign.moving });
    await play.press(await play.where("decline"));
    let to = await reached(play, 1);
    check(to.nobody, "a press at Decline, made while the sheet comes in, reaches no button of the page, and of the dock's own page only the sheet's body", to.found);
    // (THE WALKER'S OWN WAY OF PRESSING A BUTTON, which is what a walk that does not wait on `hold` does.)
    const way = await play.frame
        .locator("#decline")
        .click({ timeout: 2000 })
        .then(
            () => "it returned as if the press were made",
            () => "it waited and gave up",
        );
    // (What the walker did is said, whichever it was: it is the walker's own doing, and this walk holds only what the page was given.)
    console.log(`note: a walker's click on a button of the held page, made while the sheet comes in: ${way}`);
    to = await reached(play, way.startsWith("it returned") ? 1 : 0);
    check(to.nobody, "nor does a walker's click on Decline made then: the page is given nothing of it", { click: way, ...to.found });
    // THE COMING-IN ENDS.
    await page.evaluate(() => document.querySelectorAll("#ask > header, #ask-body").forEach((part) => part.getAnimations().forEach((one) => one.finish())));
    await page.waitForFunction(() => document.getElementById("ask-body").getAnimations().length === 0, null, { timeout: 2000 });
    at = await play.sheet();
    check(!at.held && at.sign.moving === 0 && !at.sign.there, "the moment the sheet has come in it no longer says wait, and nothing lies over its page", { held: at.held, sign: at.sign });
    await play.free();
    await play.press(await play.where("decline"));
    to = await reached(play);
    check(pressed(to.got, "decline") && to.onlyThePage, "and a press at Decline reaches Decline", to.found);
};

/** The person's keys on the sheet's close while the sheet is first held; and a page taller than the room under the bar. */
const tallAndClosed = async ({ page, check, touch, picture }) => {
    const play = await playing(page, touch);
    const HOLD = play.hold;
    await play.hears();
    await play.stop();
    await play.says("hello");
    await play.says("height");
    // THE PERSON PUTS THE KEYS ON THE SHEET'S CLOSE WHILE THE SHEET IS FIRST HELD: when that hold ends the keys go to the
    // page only from where nobody has them, and these stay.
    // (A person's Tab or Shift+Tab, said by where it leaves the keys: which controls Tab stops at is the engine's.)
    await page.evaluate(() => document.getElementById("ask-x").focus({ preventScroll: true }));
    await play.pass(HOLD);
    const first = await play.sheet();
    check(!first.held && first.keys === "ask-x", "the keys the person put on the sheet's close while it was first held are still there when the hold ends", { held: first.held, keys: first.keys });
    await play.says("grow", 3000);
    await play.pass(HOLD);
    const at = await play.sheet();
    const inside = await play.frame.evaluate(() => [document.documentElement.scrollHeight, innerHeight]);
    await picture("tall");
    check(
        at.body.bottom <= at.stage.bottom + 0.5 && at.body.bottom <= at.window[1] + 0.5 && same(first.header, at.header) && inside[0] > inside[1] + 1000,
        "a page taller than the room under the bar: the sheet ends inside the stage, its title bar is where it was, and the page scrolls inside its frame",
        { body: at.body.bottom, stage: at.stage.bottom, window: at.window[1], header: [first.header, at.header], scrolled: at.scrolled, page: inside },
    );
    await page.keyboard.press("Enter");
    const got = await play.got();
    check(got.length === 0, "and Enter on the sheet's close reaches nobody in the page", told(got));
};

/**
 * THE PERSON TYPES IN A FIELD OF THE PAGE, AND THE PAGE GROWS IN THE MIDDLE OF THE TYPING. A sheet that is held AGAIN
 * holds the pointer and not the keys: what had the keys has them while the sheet says wait and after it, wherever
 * that is (the page's field; the sheet's title bar, where the person put them), and a page may take them as it could
 * while it was free.
 */
const typedAsItGrows = async ({ page, check, touch, picture }) => {
    const play = await playing(page, touch);
    const HOLD = play.hold;
    await play.hears();
    await play.stop();
    await play.says("hello");
    await play.says("height");
    await play.pass(HOLD);
    await play.free();
    // THE PERSON PRESSES IN THE FIELD AND TYPES.
    await play.press(await play.where("note"));
    await page.keyboard.type("lunch");
    // THE PAGE GROWS BY 52 PX IN THE MIDDLE OF THE TYPING, as a line that came late does.
    await play.says("grow", 52);
    let at = await play.sheet();
    await page.keyboard.type(" on");
    let field = await play.field();
    await picture("typing, held again");
    check(at.held && dimmed(at.sign) && field.value === "lunch on" && field.keys, "the page grew by 52 px in the middle of the typing: the sheet says wait, and every letter typed since is in the field, which has the keys", { held: at.held, field });
    // THE POINTER IS HELD ALL THE SAME: a press at a button reaches nobody, and takes the keys from nobody.
    await play.got();
    await play.press(await play.where("decline"));
    let to = await reached(play, 1);
    check(to.nobody, "a press at Decline while the sheet is held again reaches nobody: not the page, and of the dock's own page only the sheet's body", to.found);
    await page.keyboard.type(" Friday");
    field = await play.field();
    check(field.value === "lunch on Friday" && field.keys, "and that press took the keys from nobody: what is typed after it is in the field too", field);
    await play.pass(HOLD - 1);
    await page.keyboard.type(",");
    await play.pass(1);
    at = await play.sheet();
    await page.keyboard.type(" at noon");
    field = await play.field();
    check(!at.held && field.value === "lunch on Friday, at noon" && field.keys, "when that hold ends nothing was done about the keys: the field has them as before, and what is typed goes on where it was", { held: at.held, field });

    // THE PERSON HAS THE KEYS ELSEWHERE AS THE PAGE GROWS AGAIN: on the sheet's title bar, by a press on it. They are
    // there while the sheet says wait and after: nothing gives them to the page.
    const bar = await page.locator("#ask-app").boundingBox();
    await play.press({ x: bar.x + bar.width / 2, y: bar.y + bar.height / 2 });
    await play.dockGot();
    at = await play.sheet();
    if (at.keys !== "the title bar") throw new Error(`the dummy-hooks page is not what this walk takes it for: a press on the sheet's title bar leaves the keys on ${at.keys}`);
    await play.says("grow", 20);
    const during = await play.sheet();
    await play.pass(HOLD);
    at = await play.sheet();
    await play.got();
    await page.keyboard.type("x");
    const typed = await play.got();
    field = await play.field();
    check(
        during.held && during.keys === "the title bar" && !at.held && at.keys === "the title bar" && typed.length === 0 && field.value === "lunch on Friday, at noon",
        "the person's keys were on the sheet's title bar as the page grew again: they are there while the sheet says wait and after it, and a letter typed then is not given to the page",
        { during: [during.held, during.keys], after: [at.held, at.keys], page: told(typed), field: field.value },
    );
    // A PAGE MAY PUT THE KEYS ON A BUTTON OF ITS OWN while its sheet is held again, as it could while it was free: the
    // dock takes them back only from a page that is FIRST held.
    await play.says("grow", 20);
    await play.takesKeys("approve");
    at = await play.sheet();
    const on = await play.keysOn();
    check(at.held && at.keys === "the page" && on === "approve", "the page puts its keys on its Approve while the sheet is held again: they stay there (the dock takes the keys back only while a sheet is first held)", { held: at.held, keys: at.keys, on });
    await play.pass(HOLD);
    await play.free();
    await play.got();
    await play.press(await play.where("decline"));
    to = await reached(play);
    check(pressed(to.got, "decline") && to.onlyThePage, "and once the sheet no longer says wait a press at Decline reaches Decline", to.found);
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
    // (Another app's own page in the dock's sheet, played: each scene at 1280x800 and at 390x844.)
    for (const [name, state, steps] of [
        ["a played page in the sheet, its height said late, then grown", "#page-ask", lateAndGrown],
        ["a played page in the sheet, three heights at first sight", "#page-ask", threeAtFirstSight],
        ["a played page in the sheet, long words, taller than the room", "#page-ask-long", tallAndClosed],
        ["a played page in the sheet, typed in as it grows", "#page-ask", typedAsItGrows],
    ]) {
        await part(browser, `1280x800, ${name}`, { width: 1280, height: 800, state }, steps);
        await part(browser, `390x844 dark, ${name}`, { ...phone, state }, steps);
    }
    await part(browser, "1280x800, a played page in the sheet, pressed as the sheet comes in", { width: 1280, height: 800, state: "#page-ask", comingIn: true }, pressedAsItComesIn);
    await part(browser, "390x844 dark, a played page in the sheet, pressed as the sheet comes in", { ...phone, state: "#page-ask", comingIn: true }, pressedAsItComesIn);
    // (The dock's own questions, live: each from its coming up to its answer, at 1280x800 and at 390x844.)
    for (const [name, state, kind] of [
        ["the question about a host, answered", "#host-ask", "host"],
        ["the question about a page of another network, answered", "#outside-ask", "outside"],
        ["the offer to block an app, answered", "#block-offer", "block"],
        ["the note that this browser and this page are entered as two accounts, answered", "#apart-note", "apart"],
        ["the line about an account's own address, its link followed", "#stray-line", "stray"],
        ["a send in a role, the dock's sheet, answered", "#role-approve", "role"],
        ["the notice that a role was left, answered", "#role-left", "left"],
    ]) {
        await part(browser, `1280x800, ${name}`, { width: 1280, height: 800, state }, asked(kind));
        await part(browser, `390x844 dark, ${name}`, { ...phone, state }, asked(kind));
    }
    // (The dock's two sheets that keep their own hold, their answers moved: at 1280x800 and at 390x844.)
    for (const [name, state, kind] of [
        ["the question about background transactions, its answers moved", "#ask", "background"],
        ["the question about the record of what was sent, its answers moved", "#signed-ask", "signed"],
    ]) {
        await part(browser, `1280x800, ${name}`, { width: 1280, height: 800, state }, keptMoved(kind));
        await part(browser, `390x844 dark, ${name}`, { ...phone, state }, keptMoved(kind));
    }
} catch (error) {
    bad++;
    console.log(`FAIL ${engine}: the walk could not be run (${String(error?.message ?? error).split("\n")[0]})`);
} finally {
    await browser?.close().catch(() => {});
}
console.log(bad ? `\n${bad} RED` : `\nall ok (${parts} parts)`);
process.exit(bad ? 1 : 0);
