// ANOTHER APP'S QUESTION IN HOME'S WINDOW, AND HOW IT ENDS, WALKED AS A PERSON DOES IT (src/question-ends.ts,
// src/question-window.ts): the window's title and close stay in sight and pressable whatever the bar says, the bar
// takes no keys, and the page that asked is handed HOW its question ended (closed, blocked), by what it shows itself.
//
// The steps are given the page by their runner (`t`: the page and `check`), and the page that asks by `asker`:
//   asker.ask(t)       the asking page's own press that makes a call which needs another app's answer
//   asker.answers(t)   what each of its calls was answered, in order, AS THE PAGE SHOWS IT: the word it was handed
//                      ("closed", "busy", "blocked", "cannot-show"), or null while the call is held
//   asker.app          the app whose page asks (asker.long: the one that asks in the states with long words), and
//                      asker.other: an app with an icon on the home screen that is not open
//   asker.front(t)     the app in front, as the runner says it of the page (null: one of Home's own screens)
// Here: the dummy-hooks page's stand-in (src/question-mock.ts), run by approvals-mock.mjs. Home itself on a chain has
// the same window and bar by the same ids; its asking page is an app's own.
//
// A CONTROL IS PRESSED ONLY WHERE A PERSON CAN SEE IT: `pressOn` (launcher-steps.mjs) finds it whole in the window,
// at rest, with nothing over it, and presses it there with the pointer.
import { icon, pressOn, toScreenOf, until } from "./launcher-steps.mjs";

/** What is drawn of `selector`: its box, whether it is shown, whole inside the window, and itself what a pointer at its middle meets; its ground and words. */
const sight = (page, selector) =>
    page.evaluate((sel) => {
        const node = document.querySelector(sel);
        if (!node) return null;
        const box = node.getBoundingClientRect();
        const style = getComputedStyle(node);
        const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
        return {
            left: box.left,
            top: box.top,
            right: box.right,
            bottom: box.bottom,
            shown: box.width > 0 && box.height > 0 && style.visibility !== "hidden" && style.display !== "none",
            inside: box.left >= -0.5 && box.top >= -0.5 && box.right <= innerWidth + 0.5 && box.bottom <= innerHeight + 0.5,
            met: !!hit && (hit === node || node.contains(hit)),
            under: hit ? `${hit.tagName.toLowerCase()}${hit.id ? `#${hit.id}` : ""}` : "nothing",
            ground: style.backgroundColor,
            text: (node.textContent ?? "").replace(/\s+/g, " ").trim(),
        };
    }, selector);
/** In sight and pressable: shown, whole inside the window, and nothing over its middle. */
const clear = (of) => !!of && of.shown && of.inside && of.met;
const apart = (a, b) => !!a && !!b && (a.right <= b.left + 0.5 || b.right <= a.left + 0.5 || a.bottom <= b.top + 0.5 || b.bottom <= a.top + 0.5);
const NONE = "rgba(0, 0, 0, 0)";
const windowUp = (page) => page.evaluate(() => !document.getElementById("ask").hidden && document.getElementById("ask").getBoundingClientRect().height > 0);
const barUp = (page) => page.evaluate(() => !document.getElementById("bar").hidden && document.getElementById("bar").getBoundingClientRect().height > 0);
/** The window is up (or gone), as the page draws it: waited for, five seconds at the most. */
// (It slides down from under the dock's bar: it is looked at where it has come to rest.)
const comesUp = (page) => until(page, () => !document.getElementById("ask").hidden && ["#ask > header", "#ask-body"].every((part) => (document.querySelector(part)?.getAnimations().length ?? 0) === 0));
const goes = (page) => until(page, () => document.getElementById("ask").hidden);

/** What the runner is asked comes to be so (asked again until it is, five seconds at the most): whether it did. */
const comes = async (ask) => {
    for (const end = Date.now() + 5000; ; ) {
        if (await ask()) return true;
        if (Date.now() > end) return false;
        await new Promise((next) => setTimeout(next, 40));
    }
};

/** The dummy-hooks page's asking page: "Withdraw", and the list of what each call was answered. */
export const mockAsker = {
    ask: (t) => pressOn(t, "#mock-withdraw", "the asking page's Withdraw"),
    answers: (t) => t.page.evaluate(() => [...document.querySelectorAll("#mock-calls li")].map((line) => line.dataset.undecided || null)),
    app: "exchange",
    long: "tool-library-cooperative",
    other: "chat",
    front: (t) => t.page.evaluate(() => JSON.parse(document.documentElement.dataset.open).front),
};
/** The network's button is pressed and its panel has come down, at rest. */
const panelDown = async (t) =>
    (await pressOn(t, "#net", "the bar's network button")) &&
    (await until(t.page, () => {
        const panel = document.getElementById("panel-net");
        const style = getComputedStyle(panel);
        return panel.classList.contains("open") && style.opacity === "1" && style.visibility === "visible" && (style.transform === "none" || style.transform === "matrix(1, 0, 0, 1, 0, 0)");
    }));

/**
 * THE WINDOW IS UP WITH THE BAR'S OFFER (the app's second question at once): nothing of the window is under the bar,
 * neither press of the bar is the filled one, and the keys are where the window put them. Then the offer is put away
 * (`away`: by Escape, or by its own "Not now") and the question stays; the window's close ends it `closed`; and what
 * was under the window takes a press again.
 */
const withBar = (away) => (asker) => async (t) => {
    const { page, check } = t;
    const [title, close, head, bar, offer, body] = [await sight(page, "#ask-app"), await sight(page, "#ask-x"), await sight(page, "#ask > header"), await sight(page, "#bar"), await sight(page, "#block-offer"), await sight(page, "#ask-body")];
    check(clear(title), "the window's title is in sight and nothing lies over it", title);
    check(clear(close), "the window's close is in sight, and a press at its middle meets the close itself", close);
    check(
        clear(offer) && !!bar && !!head && !!body && bar.top >= head.bottom - 0.5 && body.top >= bar.bottom - 0.5 && apart(bar, head) && apart(bar, close),
        "the bar's offer is in sight under the window's title bar and over the owning app's page: its box meets neither the title bar nor the close",
        { bar: bar && [bar.top, bar.bottom], head: head && [head.top, head.bottom], body: body?.top, offer: offer?.under },
    );
    const [block, no] = [await sight(page, '#bar [data-do="block-yes"]'), await sight(page, '#bar [data-do="block-no"]')];
    check(clear(block) && clear(no) && block.ground === NONE && no.ground === NONE, "neither of the bar's two presses is the filled one, and both are in sight", { block: block?.ground, no: no?.ground });
    const keys = await page.evaluate(() => ({ onTitle: document.activeElement === document.querySelector("#ask > header"), at: `${document.activeElement?.tagName.toLowerCase()}#${document.activeElement?.id ?? ""}` }));
    check(keys.onTitle, "the keys are where the window put them, on its title bar: drawing the bar took none", keys.at);
    const before = await asker.answers(t);
    if (away === "Escape") {
        await page.keyboard.press("Escape");
        await until(page, () => document.getElementById("bar").hidden);
        check(!(await barUp(page)) && (await windowUp(page)) && JSON.stringify(await asker.answers(t)) === JSON.stringify(before), "Escape puts the bar's offer away and leaves the question up, its call still held", await asker.answers(t));
    } else {
        await pressOn(t, '#bar [data-do="block-no"]', `the bar's "Not now"`);
        await until(page, () => document.getElementById("bar").hidden);
        check(!(await barUp(page)) && (await windowUp(page)) && JSON.stringify(await asker.answers(t)) === JSON.stringify(before), `"Not now" puts the bar's offer away and leaves the question up, its call still held`, await asker.answers(t));
    }
    await pressOn(t, "#ask-x", "the window's close");
    await goes(page);
    const closed = await asker.answers(t);
    check(!(await windowUp(page)) && closed.at(-1) === "closed", "a press on the window's close ends the question: the window is gone and the page that asked is handed `closed`", closed);
    await asker.ask(t);
    await comesUp(page);
    check((await windowUp(page)) && (await asker.answers(t)).length === closed.length + 1, "what was under the window takes a press again: the asking page asks, and its question comes up", await asker.answers(t));
};

/** THE BAR'S BLOCK: the question that is up ends `blocked`, and so is the app's next request answered, with no window. */
const blocks = (asker) => async (t) => {
    const { page, check } = t;
    await pressOn(t, '#bar [data-do="block-yes"]', "the bar's Block");
    await goes(page);
    const ended = await asker.answers(t);
    check(!(await windowUp(page)) && ended.at(-1) === "blocked", "Block ends the question that is up: the window is gone and the page that asked is handed `blocked`", ended);
    await asker.ask(t);
    await comes(async () => (await asker.answers(t)).length > ended.length && (await asker.answers(t)).at(-1) !== null);
    const next = await asker.answers(t);
    check(next.length === ended.length + 1 && next.at(-1) === "blocked" && !(await windowUp(page)), "the app's next request is answered `blocked` at once, and no window comes up", next);
};

/** THE ASKING PAGE'S FIRST QUESTION: the owning app's page comes up in Home's window, with no bar. */
const asksFirst = (asker) => async (t) => {
    const { page, check } = t;
    await asker.ask(t);
    await comesUp(page);
    const title = await sight(page, "#ask-app");
    check((await windowUp(page)) && clear(title) && !(await barUp(page)) && JSON.stringify(await asker.answers(t)) === "[null]", "the asking page's press brings the owning app's page up in Home's window, its call held, and the bar offers nothing", { title: title?.text, answers: await asker.answers(t) });
};

/**
 * THE PERSON LEAVES THE PAGE THAT ASKED WITH ITS QUESTION UP, by the network's panel, for the home screen: the question
 * ends (its window is gone), the home screen takes a press at once (an icon opens its app), and back at the page that
 * asked its call was answered `closed` and a new press asks again.
 */
const leaves = (asker) => async (t) => {
    const { page, check } = t;
    await asker.ask(t);
    await comesUp(page);
    const held = await asker.answers(t);
    if (!(await panelDown(t))) return check(false, "with the question up the network's button brings its panel down");
    await pressOn(t, '#panel-net [data-do="desktop"]', "Home, in the network's panel");
    await comes(async () => (await asker.front(t)) === null);
    await goes(page);
    check((await asker.front(t)) === null && !(await windowUp(page)), "with a question up, Home in the network's panel brings the home screen, and the question's window is gone with the page that asked", await asker.front(t));
    // (By its icon, once the home screen has drawn it, on the screen it stands on, pressed where a person sees it:
    // under a cover it would meet no press.)
    await until(page, (selector) => !!document.querySelector(selector), icon(asker.other));
    if (await toScreenOf({ ...t, names: {} }, asker.other)) await pressOn(t, icon(asker.other), "an icon on the home screen");
    await comes(async () => (await asker.front(t)) === asker.other);
    check((await asker.front(t)) === asker.other, "the home screen takes a press at once: a press on an app's icon opens that app", await asker.front(t));
    if (!(await panelDown(t))) return check(false, "from the app that was opened the network's button brings its panel down");
    await pressOn(t, `#panel-net [data-open="${asker.app}"]`, "the row of the app that asked, in the network's panel");
    await comes(async () => (await asker.front(t)) === asker.app);
    const back = await asker.answers(t);
    check((await asker.front(t)) === asker.app && back.length === held.length && back.at(-1) === "closed" && !(await windowUp(page)), "back at the page that asked: its call was answered `closed`, and no window is up", back);
    await asker.ask(t);
    await comesUp(page);
    const again = await asker.answers(t);
    check((await windowUp(page)) && again.length === back.length + 1 && again.at(-1) === null && !(await barUp(page)), "a new press asks again: its question comes up, its call held, and the bar offers nothing", again);
};

/** The bar is shown and has come to rest (it comes down from under Home's header): it is looked at where it stays. */
const barDown = (page) => until(page, () => !document.getElementById("bar").hidden && document.getElementById("bar").getAnimations().length === 0);
/** Home's line over a blocked app that asked, as it is drawn: its words, its press, and whether both are in sight. */
const lineNow = async (page) => ({ said: await sight(page, "#blocked-said"), allow: await sight(page, '#bar [data-do="asks-allow"]') });
/** The asking page's press, and its call answered (not held): what its calls were answered. */
const asksAndIsAnswered = async (t, asker) => {
    const before = (await asker.answers(t)).length;
    await asker.ask(t);
    await comes(async () => (await asker.answers(t)).length > before && (await asker.answers(t)).at(-1) !== null);
    return asker.answers(t);
};

/**
 * A BLOCKED APP IS NOT SILENT: its first request since the page loaded is answered `blocked` with no window, and
 * Home says so in one line of its own over the app, with "Allow again" (not the filled press). A press elsewhere in
 * Home's page takes the line away, and the app's next request is not said again.
 */
const blockedOnce = (asker) => async (t) => {
    const { page, check } = t;
    const first = await asksAndIsAnswered(t, asker);
    await barDown(page);
    const line = await lineNow(page);
    const narrow = page.viewportSize().width <= 700;
    const words = narrow ? new RegExp(`^@${asker.app} is blocked\\.$`) : new RegExp(`^@${asker.app}( \\("[^"]+"\\))? is blocked from making requests\\.$`);
    check(JSON.stringify(first) === '["blocked"]' && !(await windowUp(page)), "a blocked app's request is answered `blocked` at once, and no window comes up", first);
    check(clear(line.said) && words.test(line.said.text), "Home says in one line of its own that the app is blocked, naming it by its account first, in sight", line.said?.text);
    check(clear(line.allow) && line.allow.text === "Allow again" && line.allow.ground === NONE, `the line has the press "Allow again", in sight, and it is not the filled one`, { text: line.allow?.text, ground: line.allow?.ground });
    // (A press elsewhere in Home's own page: the bar's network button, and again to put its panel away.)
    await panelDown(t);
    await until(page, () => document.getElementById("bar").hidden);
    check(!(await barUp(page)), "a press elsewhere in Home's page takes the line away");
    await pressOn(t, "#net", "the bar's network button, to put its panel away");
    await until(page, () => !document.getElementById("panel-net").classList.contains("open"));
    const second = await asksAndIsAnswered(t, asker);
    check(JSON.stringify(second) === '["blocked","blocked"]' && !(await barUp(page)) && !(await windowUp(page)), "the app's next request is answered `blocked` and is not said again: once since the page loaded", second);
};

/** "ALLOW AGAIN" ON THE LINE: the line goes, and the app's next request brings the owning app's page up in Home's window. */
const allowsAgain = (asker) => async (t) => {
    const { page, check } = t;
    const first = await asksAndIsAnswered(t, asker);
    await barDown(page);
    const line = await lineNow(page);
    check(clear(line.said) && clear(line.allow) && line.said.text.startsWith(`@${asker.long}`), "with the longest account there is the line and its press are whole in the window", { said: line.said?.text, at: line.said && [line.said.left, line.said.right], allow: line.allow && [line.allow.left, line.allow.right] });
    await pressOn(t, '#bar [data-do="asks-allow"]', `the line's "Allow again"`);
    await until(page, () => document.getElementById("bar").hidden);
    check(!(await barUp(page)), `"Allow again" takes the line away`);
    await asker.ask(t);
    await comesUp(page);
    const next = await asker.answers(t);
    check((await windowUp(page)) && next.length === first.length + 1 && next.at(-1) === null, "allowed again, the app's next request brings the owning app's page up in Home's window, its call held", next);
};

/** THE FOUR WAYS, as the asking page lists what it is handed for each. */
const lists = () => async (t) => {
    const { page, check } = t;
    const table = await sight(page, "#mock-reasons caption");
    const words = await page.evaluate(() => [...document.querySelectorAll("#mock-reasons tbody tr")].map((row) => [row.dataset.way, row.querySelector("code")?.textContent]));
    const want = ["closed", "busy", "blocked", "cannot-show"].map((way) => [way, `undecided: "${way}"`]);
    check(!!table && table.shown && JSON.stringify(words) === JSON.stringify(want), "the page that asked lists the word it is handed for each way a question ends with nothing decided: closed, busy, blocked, cannot-show", words);
};

/**
 * The parts of the walk: [its name, the state of the dummy-hooks page it starts at, its steps]. Each is walked wide
 * and on a phone by the runner.
 */
export const questionParts = (asker = mockAsker) => [
    ["a question with the bar", "#question-bar", withBar("Escape")(asker)],
    ["a question with the bar, long words", "#question-bar-long", withBar("Not now")(asker)],
    ["a question, and Block", "#question-bar", blocks(asker)],
    ["a first question", "#question", asksFirst(asker)],
    ["a question, and the person goes to the home screen", "#question", leaves(asker)],
    ["how a question ended, as the page is handed it", "#question-reasons", lists()],
    ["a blocked app asks", "#question-blocked", blockedOnce(asker)],
    ["a blocked app asks, long words, and Allow again", "#question-blocked-long", allowsAgain(asker)],
];
