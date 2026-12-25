// WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE, AS A PERSON SEES IT, on the dummy-hooks page (src/approvals-mock.ts:
// pictures drawn by the builders Home's page uses, src/approvals.ts, with Home's own style sheets). Issue 2701: the
// dock's own fixed words say what is approved, IN SIGHT, and what an app, a service or a page supplied is SET APART
// as its own. What is checked is what is drawn: where a thing is, that nothing lies over it, that it is inside the
// window, how it is marked. Nothing is pressed (the pictures answer no press); the words themselves are held by the
// unit tests (src/approvals.test.ts).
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
/**
 * A send in a role: the dock's own sheet, on the road the state is of (issue 3031). `sends`: what the line of who
 * sends reads like on that road; `waits`: whether what is asked can wait as a proposal there.
 */
const SIGNS = "Approve signs the actions below on this device.";
const sheet = (sends, waits) => async ({ page, check }) => {
    const [sender, says, named, line, approve, cancel] = [await drawn(page, "#ask-approve-sender"), await drawn(page, "#ask-approve-says"), await drawn(page, "#ask-approve-named"), await drawn(page, "#ask-approve-list li:last-child .what"), await drawn(page, "#ask-role-approve"), await drawn(page, "#ask-role-close")];
    check(inSight(sender) && sends.test(sender.text), "the line of who sends is the road's own, in sight", sender);
    check(inSight(says) && says.text.startsWith(SIGNS), "the dock's own sentence says what Approve does, in sight", says);
    check(!!sender && !!says && sender.bottom <= says.top + 0.5, "the line of who sends stands over the dock's sentence", { sender: sender?.bottom, says: says?.top });
    check(!!says && !/\bsends? them\b|\bsent\b/i.test(says.text), "who sends is said once: the dock's sentence does not say it again", says?.text);
    check(!!says && (waits ? /^Approve signs the actions below on this device\. If .+ needs more approvals, they wait as a proposal\.$/.test(says.text) : says.text === SIGNS), waits ? "where another sends for the account, the sentence says that what is asked may wait as a proposal" : "where the account itself sends, nothing is said of a proposal: none can come of it", says?.text);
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
    // (The way to the account's page belongs to a send that went out and was not sent. Here the account's own
    // service said no, and its reason is the answer: Close is the one press.)
    const presses = await page.locator("#ask-role-foot button").allInnerTexts();
    check((await page.locator("#ask-role-page").count()) === 0 && presses.length === 1, "where the account's service said no, Close is the one press: no way to the account's page is offered", presses);
};
/** A send as the account in use that the node refused because that account, which pays for it, is out of fuel (issue 3031). */
const outOfFuel = async ({ page, check }) => {
    const [title, close, toPage] = [await drawn(page, "#ask-app"), await drawn(page, "#ask-role-close"), await drawn(page, "#ask-role-page")];
    check(inSight(title) && /^It was not sent: .+ is out of fuel$/.test(title.text), "the title is the dock's plain line of why it was not sent, in sight", title);
    check(!!title && !/insufficient|resource balance|out-of-fuel|roles:/.test(title.text), "nothing of the node's words, or of the host's code, is in the title", title?.text);
    check((await page.locator("#ask-said").count()) === 0, "the line is the dock's own: nobody's reason is quoted under it");
    const named = title?.text.replace(/^It was not sent: | is out of fuel$/g, "");
    check(inSight(toPage) && toPage.text === `See ${named}'s page`, "the way to the page of the account that is out of fuel is in sight, and names that account", { toPage, named });
    check(inSight(close), "Close is in sight", close);
    check((await page.locator("#ask-role-foot .press:not(.quiet)").count()) === 1, "one press of the two is the primary one");
};

let browser;
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, async () => (await browser?.close().catch(() => {}), process.exit(130)));
try {
    browser = await pw[engine].launch();
    const desk = { width: 1280, height: 900 };
    const phone = { width: 390, height: 844, dark: true, touch: true };
    for (const [name, state, steps] of [
        ["a host for files", "#host-ask", host],
        ["a send in a role, the dock's sheet, the account itself sends", "#role-approve", sheet(/^Sent by (?!you\b)[^,]+(?:, (?!for )[^,]+)*$/, false)],
        ["a send in a role, the dock's sheet, the person sends for it", "#role-approve-person", sheet(/^Sent by you, for .+$/, true)],
        ["a send in a role, the dock's sheet, an account between sends for it", "#role-approve-rung", sheet(/^Sent by (?!you,).+, for .+$/, true)],
        ["a send in a role, a layer's page", "#role-layer", layer],
        ["a send in a role, refused", "#role-refused", refused],
        ["a send as the account in use, not sent: the account is out of fuel", "#role-out-of-fuel", outOfFuel],
    ]) {
        await part(browser, `1280, ${name}`, { ...desk, state }, steps);
        await part(browser, `390 dark, ${name}`, { ...phone, state }, steps);
        await part(browser, `1280, ${name}, long words`, { ...desk, state: `${state}-long` }, steps);
        await part(browser, `390 dark, ${name}, long words`, { ...phone, state: `${state}-long` }, steps);
    }
} catch (error) {
    bad++;
    console.log(`FAIL ${engine}: the walk could not be run (${String(error?.message ?? error).split("\n")[0]})`);
} finally {
    await browser?.close().catch(() => {});
}
console.log(bad ? `\n${bad} RED` : `\nall ok (${parts} parts)`);
process.exit(bad ? 1 : 0);
