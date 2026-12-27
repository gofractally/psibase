// WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE, AS A PERSON SEES IT, on the dummy-hooks page (src/approvals-mock.ts:
// pictures drawn by the builders Home's page uses, src/approvals.ts, with Home's own style sheets). Issue 2701: the
// dock's own fixed words say what is approved, IN SIGHT, and what an app, a service or a page supplied is SET APART
// as its own. What is checked is what is drawn: where a thing is, that nothing lies over it, that it is inside the
// window, how it is marked. Nothing is pressed (the pictures answer no press); the words themselves are held by the
// unit tests (src/approvals.test.ts).
//
// AND THE BAR TOGETHER WITH A REQUEST WINDOW (issue 3421: the bar lay over the window's head, the "×" among it): with
// the offer to block, the question about a host and the line of a refused approval, neither covers the other.
//
//   node e2e/approvals-mock.mjs <chromium|webkit> [the page: mock-dist/index.html] [a folder for pictures | none]
//
// Each state at 1280 wide (light) and at 390 wide (dark, touch), with short and with long words. WebKit here is
// Playwright's WebKit: NOT Safari. PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core. The checks
// are held against planted faults by approvals-faults.mjs (a check goes on after one that failed; WALK_STOP=1: a part
// ends at its first red).
//
// WALK_WRONG=<under|own|inside|answers, or several: "a|b", or every>: that hold of the picture "an action another app
// added" EXPECTS THE WRONG THING and must go red at its own line, in each of the picture's parts. It shows what the run
// reached and read there, and nothing of the product: the faults planted in the product are approvals-faults.mjs's.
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
const HOLDS = ["under", "own", "inside", "answers"];
const WRONG = (process.env.WALK_WRONG ?? "").split("|").filter(Boolean);
if (WRONG.some((word) => word !== "every" && !HOLDS.includes(word))) {
    console.error(`WALK_WRONG names no hold of the picture "an action another app added": it is ${HOLDS.join(", ")} (several: "a|b") or every`);
    process.exit(2);
}
/** The hold called `word` expects the wrong thing in this run (WALK_WRONG). */
const wrong = (word) => WRONG.includes(word) || WRONG.includes("every");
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
/**
 * What lies over `selector`, looked for at its very middle and just inside each of its four corners (far enough along
 * the edge to be inside a rounded corner too): for each of those places where what is drawn on top is not the element
 * itself or something in it, the place and what is there. None: nothing lies over it there. Null: there is no such
 * element.
 */
const over = (page, selector, places = ["middle", "top left", "top right", "bottom left", "bottom right"]) =>
    page.evaluate(
        ([sel, where]) => {
            const node = document.querySelector(sel);
            if (!node) return null;
            const box = node.getBoundingClientRect();
            const at = { middle: [box.left + box.width / 2, box.top + box.height / 2], "top left": [box.left + 16, box.top + 3], "top right": [box.right - 16, box.top + 3], "bottom left": [box.left + 16, box.bottom - 3], "bottom right": [box.right - 16, box.bottom - 3] };
            return where.flatMap((place) => {
                const top = document.elementFromPoint(...at[place]);
                return top && (top === node || node.contains(top)) ? [] : [`${place}: ${top ? `${top.tagName.toLowerCase()}${top.id ? `#${top.id}` : ""}` : "nothing of the page"}`];
            });
        },
        [selector, places],
    );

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
/**
 * A send in a role that another app's plugin added an action to (two actions, the second is the added one): the
 * dock's own sheet, with the dock's line of who added it. Each hold's wrong expectation: WALK_WRONG, at the top.
 */
const added = async ({ page, check }) => {
    // (Every action of the list, in order: where its own line ends, and each line of who added it that stands in it.)
    const rows = await page.evaluate(() =>
        [...document.querySelectorAll("#ask-approve-list > li")].map((li) => ({
            what: li.querySelector(".what")?.getBoundingClientRect().bottom ?? null,
            by: [...li.querySelectorAll(".added-by")].map((line) => ({ text: (line.textContent ?? "").replace(/\s+/g, " ").trim(), top: line.getBoundingClientRect().top })),
        })),
    );
    const [what, by, approve, cancel] = [await drawn(page, "#ask-approve-list li:last-child .what"), await drawn(page, "#ask-approve-list li:last-child .added-by"), await drawn(page, "#ask-role-approve"), await drawn(page, "#ask-role-close")];
    const at = wrong("under") ? 0 : 1;
    check(
        rows.length === 2 && rows.every((row, n) => row.by.length === (n === at ? 1 : 0)) && rows[at].by[0].text.startsWith("Added by @") && rows[at].what !== null && rows[at].by[0].top >= rows[at].what - 0.5,
        "the dock's line of who added an action stands under the action that was added, and under no other",
        rows,
    );
    check(!!what && !!by && setApart(what) && setApart(by) === wrong("own"), "the added action's line is set apart as the app's, and the line of who added it is not: it is the dock's own", { what, by });
    check(!!by && inSight(by) === !wrong("inside"), "the line of who added it is in sight: inside the window, with nothing over it", by);
    check(!!approve && !!cancel && (inSight(approve) && inSight(cancel)) === !wrong("answers"), "under the line of who added it, Approve and Cancel are still in sight", { approve, cancel });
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
/**
 * THE BAR TOGETHER WITH A REQUEST WINDOW (issue 3421): the bar lay over the window's head. Neither covers the other:
 * the bar stands in the window's own column, over its head, as wide as the window. `line`: the bar's sentence here.
 */
const together = (line) => async ({ page, check }) => {
    const [bar, head, app, why, x, said] = [await drawn(page, "#bar"), await drawn(page, "#ask > header"), await drawn(page, "#ask-app"), await drawn(page, "#ask-why"), await drawn(page, "#ask-x"), await drawn(page, `#bar ${line}`)];
    const [overX, overBar] = [await over(page, "#ask-x", ["middle"]), await over(page, "#bar")];
    check(!!x && x.shown && x.inside && !!overX && overX.length === 0, `the window's "×" is in the window, and at its middle it is the "×" that is drawn: nothing lies over it`, { x, over: overX });
    check(!!bar && !!head && bar.shown && head.shown && bar.bottom <= head.top + 0.5, "the bar ends where the window's head begins: the head is under it, not behind it", { bar: bar && [bar.top, bar.bottom], head: head && [head.top, head.bottom] });
    check(inSight(app) && inSight(why), "both lines of the window's head are in sight: who asks, and why", { app, why });
    const answers = await page.locator("#bar > button").count();
    const hidden = [];
    for (let n = 0; n < answers; n++) if (!inSight(await drawn(page, `#bar > button:nth-of-type(${n + 1})`))) hidden.push(n + 1);
    check(inSight(said) && said.text.length > 0 && answers > 0 && hidden.length === 0, "the bar's own sentence and each of its answers are in sight", { said, answers, hidden });
    check(!!bar && bar.inside && !!overBar && overBar.length === 0, "nothing lies over the bar: at its middle and in its four corners it is the bar that is drawn", { bar: bar && [bar.left, bar.top, bar.right, bar.bottom], over: overBar });
    check(!!bar && !!head && Math.abs(bar.left - head.left) < 0.5 && Math.abs(bar.right - head.right) < 0.5, "the bar is as wide as the window: its edges are the head's", { bar: bar && [bar.left, bar.right], head: head && [head.left, head.right] });
};
/**
 * ON A SHORT PHONE, the line of a refused approval WITH ITS PRESS TO THE STORE (issue 3421): beside its two answers
 * the sentence had a column a few words wide, and the bar was taller than the phone; the window's head stands under
 * the bar, and was out of sight. (The bar's padding and its edge: 15 on each side.)
 */
const shortPhone = async ({ page, check }) => {
    const [bar, said, store, ok, head] = [await drawn(page, "#bar"), await drawn(page, "#bar #refused"), await drawn(page, "#bar [data-open]"), await drawn(page, '#bar [data-do="refused-ok"]'), await drawn(page, "#ask > header")];
    const overHead = await over(page, "#ask > header");
    const wide = !!bar && !!said && said.left - bar.left <= 15.5 && bar.right - said.right <= 15.5;
    // (Side by side: the one beside the other on one row. The press to the store runs to two lines at this width, and "OK" stands at its middle.)
    const under = !!said && !!store && !!ok && store.top >= said.bottom - 0.5 && ok.top >= said.bottom - 0.5 && ok.left >= store.right && ok.top < store.bottom && store.top < ok.bottom;
    const whole = !!head && head.shown && head.inside && !!overHead && overHead.length === 0;
    check(wide && under && whole, "on a short phone the sentence has the bar's width to itself, its two answers stand under it side by side, and the window's head is whole in view under the bar", { bar: bar && [bar.left, bar.top, bar.right, bar.bottom], said: said && [said.left, said.right, said.bottom], store: store && [store.left, store.top, store.right, store.bottom], ok: ok && [ok.left, ok.top, ok.right, ok.bottom], head: head && [head.top, head.bottom, head.inside], over: overHead });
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
        ["a send in a role, an action another app added", "#role-added", added],
        ["a send in a role, a layer's page", "#role-layer", layer],
        ["a send in a role, refused", "#role-refused", refused],
        ["the bar with a request window, the offer to block", "#bar-block", together("#block-offer")],
        ["the bar with a request window, a host for files", "#bar-host", together("#host-ask")],
        ["the bar with a request window, an approval refused", "#bar-refused", together("#refused")],
    ]) {
        await part(browser, `1280, ${name}`, { ...desk, state }, steps);
        await part(browser, `390 dark, ${name}`, { ...phone, state }, steps);
        await part(browser, `1280, ${name}, long words`, { ...desk, state: `${state}-long` }, steps);
        await part(browser, `390 dark, ${name}, long words`, { ...phone, state: `${state}-long` }, steps);
    }
    // (A SHORT PHONE, 390 by 664: what a phone of 390 by 844 leaves a page between its browser's own bars.)
    await part(browser, "390 by 664 dark, the bar with a request window, an approval refused with its press to the store", { ...phone, height: 664, state: "#bar-refused" }, shortPhone);
} catch (error) {
    bad++;
    console.log(`FAIL ${engine}: the walk could not be run (${String(error?.message ?? error).split("\n")[0]})`);
} finally {
    await browser?.close().catch(() => {});
}
console.log(bad ? `\n${bad} RED` : `\nall ok (${parts} parts)`);
process.exit(bad ? 1 : 0);
