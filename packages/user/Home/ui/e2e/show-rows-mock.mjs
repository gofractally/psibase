// HOME'S ROWS FOR STORED ACTIONS THAT AN APP'S PAGE HAS SHOWN, IN A BROWSER, on the dummy-hooks page
// (src/show-rows-mock.ts: Home's own rule, mount and style sheets; the page that asked and the owners' pages are
// stand-ins of the mock's). What a unit test cannot hold: where the rows are and that the page that asked ends
// where they begin; that a row that opens nothing is no button and takes no press; that one owner's frame is in the
// document and no more; that nothing of a frame is drawn before its page said hello; that the rows scroll and the
// page that asked keeps its half; that the rows are moved to a row once, when its page is first shown under the
// page in front, and stay where the person scrolled them otherwise, also where the person scrolled on while that
// page was waited for; that each page's rows keep their own place while another page is in front; where the
// keyboard is (`document.activeElement`) once the row's button or the owner's page that held it is taken out of the
// document, that it stays where it is otherwise, and that the rows stay where the person scrolled them when it is
// put on a button that is out of sight; that a row whose kind changes under the person's eyes is a
// button exactly while it opens, and carries `aria-expanded` only then; that a row carries `aria-busy` while its
// page is waited for, and stops carrying it before a sentence's words are written; that the place of the sentence
// under a line has the role "status" and is in the document before its words are, not hidden, with nothing in it
// and taking no room, and that the words come into that same element and are written once; a phone's width, light
// and dark. WHAT A SCREEN READER SAYS IS NOT HELD HERE: the checks read attributes and elements.
//
//   node e2e/show-rows-mock.mjs <chromium|webkit> [the page: mock-dist/index.html] [a folder for pictures | none]
//
// A PRESS ONLY ON WHAT IS IN SIGHT (launcher-steps.mjs `seen`; in a frame, `pressIn` below): a row, a press of the
// strip (the mock's own: "Show again", "Later", "Page says hello", "Wait runs out", "Show nothing", "Page goes",
// "Page says 200 tall", "Other page in front", "Hello from elsewhere", "An app is removed", "It can be checked now",
// "The show is over", "Removed, nobody told", "One fewer"), a press of a stand-in page's own. THE KEYBOARD IS BROUGHT
// TO A CONTROL BY ITS OWN KEY, the one that goes from a control to the next (`keysTo`), or is where a press of a
// stand-in page's own left it; a press of the strip leaves it where it is. NO SLEEP ANYWHERE: the mock's clock
// stands still until "Later", Home's wait runs out at "Wait runs out", and the walk waits on what the page shows.
// Parts at 1280 wide (light) and at 390 wide (dark, touch), with short and with long names. THE SENTENCES ARE
// WRITTEN HERE, not read from the page.
// WebKit here is Playwright's WebKit: NOT Safari. PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core.
// The checks are held against planted faults by show-rows-faults.mjs (a check goes on after one that failed;
// WALK_STOP=1: a part ends at its first red).
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

import { pressOn } from "./launcher-steps.mjs";

const [engine, file = "mock-dist/index.html", shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/show-rows-mock.mjs <chromium|webkit> [page] [a folder for pictures | none]");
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

// ---------------------------------------------------------------------------------------------------------
// WHAT THE WALK EXPECTS, written here: the sample's apps as Home names them, and Home's sentences.
// ---------------------------------------------------------------------------------------------------------
/** The sample's apps, short and long: what the listings call the two whose pages ask; the two whose pages open (account, as Home names it, its picture's letter); the one that does not say; the one that is not the person's; the one Home could not check (and as Home names it once it can); and row 1's ticket. */
const SHORT = {
    long: false,
    askerCalled: "Proposals",
    alsoCalled: "Budgets",
    first: "accounts",
    firstNamed: "@accounts",
    firstLetter: "A",
    second: "tokens",
    secondNamed: '@tokens ("Wallet")',
    quietNamed: '@ipfs ("Files")',
    quietLetter: "F",
    other: "polls",
    unchecked: "calendar",
    uncheckedNamed: "@calendar",
    ticket: "1",
};
const LONG = {
    long: true,
    askerCalled: "Tool Library Co-operative",
    alsoCalled: "Village Hall Committee",
    first: "lathe-lessons",
    firstNamed: '@lathe-lessons ("Community Workshop Bench, Lathe and Kiln")',
    firstLetter: "C",
    second: "market-stalls",
    secondNamed: '@market-stalls ("Saturday Market")',
    quietNamed: '@the-toolshed ("Tool Shed")',
    quietLetter: "T",
    other: "member-roster",
    unchecked: "seed-sharers",
    uncheckedNamed: "@seed-sharers",
    ticket: "18446744073709551615",
};
const WORDS = {
    place: (i, n) => `Action ${i} of ${n} · `,
    doesNotSay: (named) => `${named} does not say what this does.`,
    notYours: (app) => `@${app} is not one of your apps, so its page is not opened here.`,
    unchecked: (app) => `Home could not check @${app} just now, so its page is not opened here.`,
    noName: "This action belongs to an account Home cannot name. Nothing says what it does.",
    failed: (app) => `@${app} could not show this here.`,
    title: (app) => `@${app}'s own page: what this action does`,
};
/** The bounds of a row's frame (px), the height an owner's page says at the strip's press, and the sandbox of an approval page's frame. */
const [LEAST, MOST] = [120, 480];
const SAID = 200;
const SANDBOX = "allow-scripts allow-same-origin allow-forms";
/** The strip of a state with one page that asked. */
const ONE_PAGE = ["Show again", "Later", "Page says hello", "Wait runs out", "Show nothing", "Page goes"];
/** The origin the mock made up for a sample app's pages. */
const ORIGIN = (app) => `https://${app}.mock.example`;

const ROW = (n) => `#shows > .shows-of:not([hidden]) > .show-row:nth-child(${n})`;
const LINE = (n) => `${ROW(n)} > .show-line`;
const FRAME = (n) => `${ROW(n)} iframe`;
const ASKER = "#stage > iframe.on";
const AGAIN = ["#mock-show-again", `"Show again", in the strip,`];
const LATER = ["#mock-show-later", `"Later", in the strip,`];
const HELLO = ["#mock-show-hello", `"Page says hello", in the strip,`];
const WAIT = ["#mock-show-wait", `"Wait runs out", in the strip,`];
const NOTHING = ["#mock-show-nothing", `"Show nothing", in the strip,`];
const GOES = ["#mock-show-goes", `"Page goes", in the strip,`];
const TALL = ["#mock-show-tall", `"Page says 200 tall", in the strip,`];
const OTHER = ["#mock-show-other", `"Other page in front", in the strip,`];
const ELSEWHERE = ["#mock-show-elsewhere", `"Hello from elsewhere", in the strip,`];
const REMOVED = ["#mock-show-removed", `"An app is removed", in the strip,`];
const CHECKED = ["#mock-show-checked", `"It can be checked now", in the strip,`];
const OVER = ["#mock-show-over", `"The show is over", in the strip,`];
const UNTOLD = ["#mock-show-untold", `"Removed, nobody told", in the strip,`];
const FEWER = ["#mock-show-fewer", `"One fewer", in the strip,`];
/** A row of a page that is not in front. */
const BACK = (n) => `#shows > .shows-of[hidden] > .show-row:nth-child(${n})`;

// ---------------------------------------------------------------------------------------------------------
// What the walk reads of the page (reading is not pressing).
// ---------------------------------------------------------------------------------------------------------
/**
 * The rows as they are drawn just now: the rows' place, the stage, the frame of the page that asked, and each row of
 * the list in front: its words, whether it is a button, what its turn says, its picture, its colours, its boxes,
 * the bar, the sentence under its line, and its owner's frame (with what the stand-in in it shows).
 */
const now = (page) =>
    page.evaluate(() => {
        const box = (node) => {
            const b = node.getBoundingClientRect();
            return { top: b.top, bottom: b.bottom, left: b.left, right: b.right, height: b.height, width: b.width };
        };
        const drawn = (node) => !!node && getComputedStyle(node).visibility !== "hidden" && node.getBoundingClientRect().height > 0 && node.getBoundingClientRect().width > 0;
        const shows = document.getElementById("shows");
        const list = shows?.querySelector(":scope > .shows-of:not([hidden])") ?? null;
        const noted = JSON.parse(document.documentElement.dataset.shows ?? "{}");
        const asker = document.querySelector("#stage > iframe.on");
        const rows = [...(shows?.querySelectorAll(":scope > .shows-of:not([hidden]) > .show-row") ?? [])].map((row) => {
            const line = row.querySelector(":scope > .show-line");
            const mark = line.firstElementChild;
            const bar = row.querySelector(":scope > .show-wait");
            const under = row.querySelector(":scope > .show-under");
            const holder = row.querySelector(":scope > .show-page");
            const frame = row.querySelector("iframe");
            const inside = frame?.contentDocument;
            return {
                ticket: row.dataset.ticket,
                busy: row.getAttribute("aria-busy"),
                // (The sentence's place itself: its role, whether it is hidden, and the room it takes.)
                region: { role: under.getAttribute("role"), shut: under.hidden || getComputedStyle(under).display === "none" || getComputedStyle(under).visibility === "hidden", tall: under.getBoundingClientRect().height },
                words: line.querySelector(".show-words").textContent,
                button: line.tagName === "BUTTON",
                open: line.getAttribute("aria-expanded"),
                turn: !!line.querySelector(".show-turn"),
                mark: { letter: mark.textContent, plain: mark.classList.contains("plain"), faint: Number(getComputedStyle(mark).opacity) },
                colour: getComputedStyle(line).color,
                box: box(row),
                line: box(line),
                label: box(line.querySelector(".show-words")),
                bar: drawn(bar) ? { ...box(bar), runs: bar.firstElementChild.getAnimations().map((a) => `${a.animationName ?? ""} ${a.playState}`) } : null,
                under: drawn(under) ? under.textContent : null,
                frame: frame
                    ? {
                          title: frame.title,
                          sandbox: frame.getAttribute("sandbox"),
                          inert: frame.hasAttribute("inert"),
                          drawn: drawn(holder) && drawn(frame),
                          box: box(holder),
                          tall: frame.getBoundingClientRect().height,
                          says: inside?.documentElement?.scrollHeight ?? null,
                          answered: inside?.documentElement?.dataset.answered ?? null,
                          for: inside?.getElementById("for")?.textContent ?? null,
                          key: inside?.getElementById("key") ? !inside.getElementById("key").hidden : null,
                      }
                    : null,
            };
        });
        return {
            shown: !!shows && !shows.hidden,
            place: shows && !shows.hidden ? box(shows) : null,
            ground: shows ? getComputedStyle(shows).backgroundColor : null,
            // (How far the rows in front are scrolled, as it is seen: how far their first row begins above the rows'
            // place; how tall they are in all; how much of them the place shows.)
            scroll: shows && list?.firstElementChild ? { top: shows.getBoundingClientRect().top + shows.clientTop - list.firstElementChild.getBoundingClientRect().top, all: list.scrollHeight, sees: shows.clientHeight } : null,
            stage: box(document.getElementById("stage")),
            asker: asker ? box(asker) : null,
            asked: asker?.contentDocument?.getElementById("said")?.textContent ?? null,
            rows,
            // (The rows of a page that is not in front: where each one's page is, and how tall its frame is made.)
            back: [...(shows?.querySelectorAll(":scope > .shows-of[hidden] > .show-row") ?? [])].map((row) => ({ at: row.dataset.at, tall: row.querySelector(":scope > .show-page")?.style.height ?? null })),
            frames: document.querySelectorAll("#shows iframe").length,
            told: noted.frames ?? [],
            posted: noted.posted ?? [],
            window: { wide: innerWidth, tall: innerHeight },
            launcher: !document.getElementById("desktop").hidden,
            here: document.querySelector("#here b")?.textContent ?? null,
            strip: [...document.querySelectorAll("#mock-foot .mock-show")].map((press) => press.textContent),
        };
    });
/** Waits until the page shows what `test` looks for; false: it did not within two and a half seconds (nothing of this page waits on a network). */
const until = (page, test, arg) =>
    page.waitForFunction(test, arg, { timeout: 2500 }).then(
        () => true,
        () => false,
    );
/** Each row's turn: "true" open, "false" closed, null for a row that is no button. */
const opens = (seen) => seen.rows.map((row) => row.open);
/** The row is at `value` (its page waits, is shown, failed; it is closed). */
const at = (page, n, value) => until(page, ([selector, value]) => document.querySelector(selector)?.dataset.at === value, [ROW(n), value]);
/** The frame a row's page said: how tall a frame is made for it, within the bounds. */
const held = (says) => Math.min(Math.max(Math.ceil(says), LEAST), MOST);
/** The row's frame is as tall as its page says, within the bounds. (What a page says is handed over after its hello.) */
const asTall = (page, n) =>
    until(
        page,
        ([selector, least, most]) => {
            const frame = document.querySelector(selector);
            const says = frame?.contentDocument?.documentElement?.scrollHeight;
            return !!frame && typeof says === "number" && frame.getBoundingClientRect().height === Math.min(Math.max(Math.ceil(says), least), most);
        },
        [FRAME(n), LEAST, MOST],
    );
/** Home answered the hello of the page in a row's frame (the stand-in notes it). */
const answered = (page, n) => until(page, (selector) => document.querySelector(selector)?.contentDocument?.documentElement?.dataset.answered === "1", FRAME(n));
/** What holds the keyboard (`document.activeElement`): "row n", the button of a row in front; "page n", the owner's page under that row's line; else that element's own id or tag. Rows are counted from 1. */
const keysOn = (page) =>
    page.evaluate(() => {
        const held = document.activeElement;
        const row = held?.closest("#shows > .shows-of:not([hidden]) > .show-row");
        if (!row) return held?.id || held?.tagName.toLowerCase() || "nothing";
        return `${held.tagName === "IFRAME" ? "page" : held.matches("button.show-line") ? "row" : held.tagName.toLowerCase()} ${[...row.parentElement.children].indexOf(row) + 1}`;
    });
/** The key that takes the keyboard from one control to the next (WebKit, as macOS sets it, gives Tab to fields only and Option-Tab to every control). */
const TAB = engine === "webkit" ? "Alt+Tab" : "Tab";
/** The keyboard is brought to a row's button or into the page under its line as a person brings it there: by that key, one control after another. False: it did not come there in sixty presses of the key. */
const keysTo = async (page, where) => {
    for (let n = 0; n < 60 && (await keysOn(page)) !== where; n++) await page.keyboard.press(TAB);
    return (await keysOn(page)) === where;
};
/** A colour as the browser writes a computed one: `rgb(r, g, b)`, `rgba(r, g, b, a)` or `color(srgb r g b / a)`; its channels from 0 to 1, and its alpha. */
const colour = (text) => {
    const srgb = /color\(srgb ([\d.]+) ([\d.]+) ([\d.]+)(?: \/ ([\d.]+))?\)/.exec(text ?? "");
    if (srgb) return { rgb: srgb.slice(1, 4).map(Number), alpha: srgb[4] === undefined ? 1 : Number(srgb[4]) };
    const rgb = /rgba?\(([\d.]+),? ([\d.]+),? ([\d.]+)(?:,? \/? ?([\d.]+))?\)/.exec(text ?? "");
    return rgb ? { rgb: rgb.slice(1, 4).map((c) => Number(c) / 255), alpha: rgb[4] === undefined ? 1 : Number(rgb[4]) } : null;
};
/** The contrast of two opaque colours as the browser wrote them (WCAG 2); 0 where one is not opaque or not a colour. */
const contrast = (one, other) => {
    const [a, b] = [colour(one), colour(other)];
    if (!a || !b || a.alpha !== 1 || b.alpha !== 1) return 0;
    const light = ({ rgb }) => rgb.map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)).reduce((sum, c, i) => sum + c * [0.2126, 0.7152, 0.0722][i], 0);
    const [hi, lo] = [light(a), light(b)].sort((x, y) => y - x);
    return Math.round(((hi + 0.05) / (lo + 0.05)) * 100) / 100;
};
/** How far apart two numbers are at the most, to be the same place on the screen. */
const NEAR = 0.6;

// ---------------------------------------------------------------------------------------------------------
// What the walk presses.
// ---------------------------------------------------------------------------------------------------------
/**
 * A press with the mouse on something IN A FRAME that is in sight: the frame is what a pointer at that place hits
 * in the page, the thing is whole inside the frame's box and is what the pointer hits in the frame's own document.
 */
const pressIn = async (t, frame, inner, what) => {
    const found = await t.page.evaluate(
        ([frame, inner]) => {
            const outer = document.querySelector(frame);
            const node = outer?.contentDocument?.querySelector(inner);
            if (!outer || !node) return { why: "is not in the page" };
            const [around, box] = [outer.getBoundingClientRect(), node.getBoundingClientRect()];
            if (!box.width || !box.height || box.left < -0.5 || box.top < -0.5 || box.right > around.width + 0.5 || box.bottom > around.height + 0.5) return { why: "is not whole inside its frame" };
            const [x, y] = [around.left + box.left + box.width / 2, around.top + box.top + box.height / 2];
            if (x < 0 || y < 0 || x > innerWidth || y > innerHeight) return { why: "is not on the screen" };
            const hit = document.elementFromPoint(x, y);
            if (hit !== outer) return { why: `is under something else (${hit ? hit.tagName.toLowerCase() + (hit.id ? "#" + hit.id : "") : "nothing"})` };
            const within = outer.contentDocument.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
            if (!within || !(within === node || node.contains(within))) return { why: "is under something else in its frame" };
            return { x, y };
        },
        [frame, inner],
    );
    if (found.why) {
        t.check(false, `${what} ${found.why}`);
        return false;
    }
    await t.page.mouse.click(found.x, found.y);
    return true;
};
/** The rows are scrolled, as a person scrolls them (a wheel over them), until a row's line is whole in what the rows' place shows. */
const scrolledTo = async (t, selector) => {
    for (let n = 0; n < 12; n++) {
        const where = await t.page.evaluate((selector) => {
            const place = document.getElementById("shows").getBoundingClientRect();
            const box = document.querySelector(selector)?.getBoundingClientRect();
            return box ? { top: box.top, bottom: box.bottom, from: place.top, to: place.bottom, x: place.left + place.width / 2, y: place.top + place.height / 2 } : null;
        }, selector);
        if (!where) return false;
        if (where.top >= where.from - 0.5 && where.bottom <= where.to + 0.5) return true;
        await t.page.mouse.move(where.x, where.y);
        await t.page.mouse.wheel(0, where.bottom > where.to ? where.bottom - where.to + 8 : where.top - where.from - 8);
        await t.page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    }
    return false;
};

const part = async (browser, name, { width, height, dark = false, touch = false, reduced = false, state }, steps) => {
    console.log(`== part ${++parts}`);
    const label = `${engine} ${name}`;
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: dark ? "dark" : "light", reducedMotion: reduced ? "reduce" : "no-preference", deviceScaleFactor: 2, hasTouch: touch });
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
        if (!shots) return;
        // (A row's turn is pictured where it comes to rest, not while it still turns.)
        await page.evaluate(() => Promise.all(document.getAnimations().flatMap((a) => (a instanceof CSSTransition ? [a.finished.catch(() => undefined)] : []))));
        await page.screenshot({ path: path.join(shots, `show-rows-${engine}-${name.replace(/[^a-z0-9]+/gi, "-")}-${of}.png`) });
    };
    const t = { page, check, picture };
    try {
        await page.goto(`${address}${state}`);
        await page.waitForFunction(() => document.documentElement.dataset.ready === "1", null, { timeout: 5000 });
        // (A row is pressed where a person sees it: the rows are scrolled to it first, where they scroll.)
        const row = async (n, what) => {
            await scrolledTo(t, LINE(n));
            return pressOn(t, LINE(n), what);
        };
        await steps({ ...t, press: ([selector, what]) => pressOn(t, selector, what), row, inFrame: (frame, inner, what) => pressIn(t, frame, inner, what) });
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

// ---------------------------------------------------------------------------------------------------------
// THE STEPS.
// ---------------------------------------------------------------------------------------------------------
/** Where the rows are: under the page that asked, which ends where they begin. `when`: what the check's words begin with. */
const placed = (check, seen, when = "") =>
    check(
        seen.shown && !!seen.asker && Math.abs(seen.asker.top - seen.stage.top) < NEAR && Math.abs(seen.asker.bottom - seen.place.top) < NEAR && Math.abs(seen.place.bottom - seen.stage.bottom) < NEAR,
        `${when}the page that asked ends where the rows begin, and the rows end where the stage ends`,
        { asker: seen.asker, place: seen.place, stage: seen.stage },
    );
/** Every row of a list that is all in sight: whole inside the window, its label inside its line. */
const whole = (check, seen) =>
    check(
        seen.rows.length > 0 &&
            seen.rows.every((row) => row.box.left >= -0.5 && row.box.right <= seen.window.wide + 0.5 && row.box.top >= seen.stage.top - 0.5 && row.box.bottom <= seen.stage.bottom + 0.5 && row.label.left >= row.line.left - 0.5 && row.label.right <= row.line.right + 0.5),
        "every row is whole inside the window, its label inside its line",
        { rows: seen.rows.map((row) => [row.box, row.label]), stage: seen.stage, window: seen.window },
    );

/** Three stored actions: one whose owner's page opens, one whose owner does not say, one whose owner Home cannot name. */
const three =
    (cast, { resized = false } = {}) =>
    async ({ page, check, row, inFrame, picture }) => {
        const first = await now(page);
        await picture("1-closed");
        const lines = [`${WORDS.place(1, 3)}${cast.firstNamed}`, `${WORDS.place(2, 3)}${WORDS.doesNotSay(cast.quietNamed)}`, `${WORDS.place(3, 3)}${WORDS.noName}`];
        check(JSON.stringify(first.rows.map((one) => one.words)) === JSON.stringify(lines), "three rows, in the order they were shown: each its place, then the app as Home names it or Home's sentence", first.rows.map((one) => one.words));
        placed(check, first);
        whole(check, first);
        check(JSON.stringify(opens(first)) === JSON.stringify(["false", null, null]) && first.frames === 0, "no row is open, and no owner's page is in the document", { opens: opens(first), frames: first.frames });

        // ---- the rows that open nothing ----
        const [offered, quiet, nameless] = first.rows;
        check(!!offered?.button && offered.turn && !!quiet && !quiet.button && !quiet.turn && !!nameless && !nameless.button && !nameless.turn, "the row that opens is a button with its turn; the two that open nothing are no buttons and have none", first.rows.map((one) => [one.button, one.turn]));
        const [strong, pale] = [contrast(offered?.colour, first.ground), [quiet, nameless].map((one) => contrast(one?.colour, first.ground))];
        check(pale.every((one) => one > 0 && one < strong) && [quiet, nameless].every((one) => one?.mark.faint < 1) && offered?.mark.faint === 1, "the two that open nothing are drawn paler than the row that opens: their words and their picture", { strong, pale, faint: first.rows.map((one) => one.mark.faint) });
        check([strong, ...pale].every((one) => one >= 4.5), "every row's words stand out from the rows' ground: at least 4.5 to 1, the paler ones too", { strong, pale, ground: first.ground });
        check(
            offered?.mark.letter === cast.firstLetter && !offered.mark.plain && quiet?.mark.letter === cast.quietLetter && !quiet.mark.plain && nameless?.mark.letter === "" && nameless.mark.plain,
            "each row has its owner's picture; the one Home cannot name has a blank one",
            first.rows.map((one) => one.mark),
        );
        const pressed =(await row(2, "the row whose owner does not say")) && (await row(3, "the row whose owner Home cannot name"));
        const after = await now(page);
        check(pressed && JSON.stringify(opens(after)) === JSON.stringify(opens(first)) && after.frames === 0, "a press on each of the two changes nothing: no row is open and no owner's page is in the document", { opens: opens(after), frames: after.frames });

        // ---- row 1 pressed ----
        if (!(await row(1, "row 1"))) return;
        check((await now(page)).rows[0]?.open === "true", "row 1 pressed: its turn says that it is open");
        const greeted = await at(page, 1, "shown");
        const tall = await asTall(page, 1);
        const replied = await answered(page, 1);
        const open = await now(page);
        await picture("2-open");
        const frame = open.rows[0]?.frame;
        check(greeted && !!frame?.drawn && frame.box.top >= open.rows[0].line.bottom - NEAR && frame.box.bottom <= open.rows[0].box.bottom + NEAR && frame.box.left >= open.rows[0].box.left && frame.box.right <= open.rows[0].box.right, "its owner's page is drawn under its line, inside the row", { line: open.rows[0]?.line, frame: frame?.box, row: open.rows[0]?.box });
        check(tall && !!frame && frame.tall === held(frame.says) && frame.tall >= LEAST && frame.tall <= MOST && (!cast.long || frame.tall === MOST), cast.long ? "its page is taller than a row's frame may be: the frame is the most, and the page scrolls inside it" : "its frame is as tall as its page says it is", { tall: frame?.tall, says: frame?.says });
        check(frame?.title === WORDS.title(cast.first), "the frame has Home's title for it: whose own page it is", frame?.title ?? "no frame");
        check(frame?.sandbox === SANDBOX, "the frame is sandboxed as an approval page's is", frame?.sandbox ?? "no frame");
        check(replied && frame?.answered === "1", "Home answered its page's hello");
        if (cast.long) check(frame?.for === cast.ticket, "its page was started for the row's own stored action: every digit of the greatest ticket", frame?.for ?? "no frame");
        placed(check, open, "with a row open, ");
        const own =await inFrame(FRAME(1), "#more", "the owner's page's own press");
        const grew = own && (await until(page, (selector) => document.querySelector(selector)?.contentDocument?.getElementById("key")?.hidden === false, FRAME(1)));
        const taller = await asTall(page, 1);
        const more = (await now(page)).rows[0]?.frame;
        check(grew && more?.key === true, "the owner's page takes its own press, and answers it");
        check(taller && !!more && more.tall === held(more.says) && (cast.long || more.tall > frame.tall), cast.long ? "the page says another height: its frame stays the most" : "the page says that it is taller: its frame is made that tall", { before: frame?.tall, after: more?.tall, says: more?.says });
        const asked = await inFrame(ASKER, "#approve", "the page that asked's own press");
        const told = asked && (await until(page, (selector) => document.querySelector(selector)?.contentDocument?.getElementById("said")?.textContent.startsWith("You approved"), ASKER));
        check(told, "the page that asked takes its own press with the rows under it", (await now(page)).asked ?? "no page");

        // ---- the window is made narrow ----
        if (!resized) return;
        const wide = await now(page);
        await page.setViewportSize({ width: 390, height: 800 });
        await until(page, () => document.body.dataset.width === "narrow");
        const narrow = await now(page);
        check(
            !!narrow.place && Math.abs(narrow.place.height - wide.place.height) > 1 && Math.abs(narrow.asker.bottom - narrow.place.top) < NEAR,
            "the window is made narrow and the rows are another height: the page that asked still ends where they begin",
            { wide: wide.place?.height, narrow: narrow.place?.height, asker: narrow.asker?.bottom, place: narrow.place?.top },
        );
    };

/** Four: two that open, one of an app that is not the person's, one of an app Home could not check. And the keyboard's place when the row that holds it stops being a button. */
const mixed =
    (cast) =>
    async ({ page, check, press, row, picture }) => {
        const first = await now(page);
        const lines = [`${WORDS.place(1, 4)}${cast.firstNamed}`, `${WORDS.place(2, 4)}${cast.secondNamed}`, `${WORDS.place(3, 4)}${WORDS.notYours(cast.other)}`, `${WORDS.place(4, 4)}${WORDS.unchecked(cast.unchecked)}`];
        check(JSON.stringify(first.rows.map((one) => one.words)) === JSON.stringify(lines), "four rows: two apps as Home names them, one that is not one of the person's apps, one Home could not check", first.rows.map((one) => one.words));
        check(JSON.stringify(first.rows.map((one) => one.button)) === JSON.stringify([true, true, false, false]), "the two that open are buttons; the two that open nothing are not", first.rows.map((one) => one.button));
        const grounds = first.rows.map((one) => contrast(one.colour, first.ground));
        check(grounds.every((each) => each >= 4.5), "every row's words stand out from the rows' ground: at least 4.5 to 1", { grounds, ground: first.ground });
        placed(check, first);
        whole(check, first);

        // ---- row 1, then row 2 ----
        if (!(await row(1, "row 1"))) return;
        const firstUp = await at(page, 1, "shown");
        if (!(await row(2, "row 2"))) return;
        const secondUp = await at(page, 2, "shown");
        await answered(page, 2);
        const second = await now(page);
        await picture("row-2-open");
        check(firstUp && secondUp && JSON.stringify(opens(second)) === JSON.stringify(["false", "true", null, null]), "row 1 pressed, then row 2: ONE row is open, row 2", opens(second));
        check(second.frames === 1 && !second.rows[0]?.frame && !!second.rows[1]?.frame?.drawn, "ONE owner's page is in the document, row 2's: row 1's is gone", { frames: second.frames, rows: second.rows.map((each) => !!each.frame) });
        check(JSON.stringify(second.told) === JSON.stringify([`${cast.second} 2`]), "what is around the rows was told of each frame made and taken away: it holds row 2's and no other", second.told);
        check(second.rows[1]?.frame?.title === WORDS.title(cast.second) && second.rows[1].frame.for === "2", "row 2's page is its owner's, started for row 2's stored action", { title: second.rows[1]?.frame?.title, for: second.rows[1]?.frame?.for });
        check(JSON.stringify(second.posted) === JSON.stringify([ORIGIN(cast.first), ORIGIN(cast.second)]), "the word of each load was posted for its owner's origin, and for no other", second.posted);

        // ---- the rows that open nothing ----
        const pressed = (await row(3, "the row of an app that is not the person's")) && (await row(4, "the row of an app Home could not check"));
        const after = await now(page);
        check(pressed && JSON.stringify(opens(after)) === JSON.stringify(opens(second)) && after.frames === 1 && !!after.rows[1]?.frame, "a press on each of the two that open nothing makes no frame and closes nothing", { opens: opens(after), frames: after.frames });

        // ---- the keyboard is on row 1's button, and its app is removed: the row is made again, and is no button ----
        if (!(await keysTo(page, "row 1"))) throw new Error(`the keyboard could not be brought to row 1's button (it is on ${await keysOn(page)})`);
        if (!(await press(REMOVED))) return;
        const handed = await keysOn(page);
        const removed = await now(page);
        check(removed.rows[0]?.button === false && handed === "row 2", "an app is removed while the keyboard is on its row's button: the row is no button now, and the keyboard is on the next row that is one", { buttons: removed.rows.map((each) => each.button), keyboard: handed });
    };

/** The same four, and what Home may frame changes under them: the app Home could not check can be checked; an app is removed while its row is open; the row that opens now is pressed; another app is removed with the rows not told, and its closed row is pressed; the show is over. */
const changes =
    (cast) =>
    async ({ page, check, press, row, inFrame, picture }) => {
        // ---- row 1 open, and its owner's page pressed: what shows that the page is the same one later ----
        if (!(await row(1, "row 1"))) return;
        if (!(await at(page, 1, "shown")) || !(await asTall(page, 1))) throw new Error("row 1's page did not come up");
        if (!(await inFrame(FRAME(1), "#more", "the owner's page's own press"))) return;
        if (!(await until(page, (selector) => document.querySelector(selector)?.contentDocument?.getElementById("key")?.hidden === false, FRAME(1)))) throw new Error("the owner's page did not take its own press");
        // (The keyboard is in that page from here on, where the press left it or brought there by the key.)
        if (!(await keysTo(page, "page 1"))) throw new Error(`the keyboard could not be brought into row 1's page (it is on ${await keysOn(page)})`);

        // ---- the app Home could not check can be checked ----
        if (!(await press(CHECKED))) return;
        const stayed = await keysOn(page);
        const checked = await now(page);
        await picture("1-it-can-be-checked");
        const fourth = checked.rows[3];
        check(fourth?.words === `${WORDS.place(4, 4)}${cast.uncheckedNamed}` && fourth.button && fourth.turn && fourth.open === "false", "the app Home could not check can be checked: its row is the app as Home names it, a button with its turn, and its turn says closed", { words: fourth?.words, button: fourth?.button, turn: fourth?.turn, open: fourth?.open });
        check(
            checked.rows[0]?.open === "true" && checked.frames === 1 && checked.rows[0].frame?.drawn === true && checked.rows[0].frame.key === true && JSON.stringify(checked.posted) === JSON.stringify([ORIGIN(cast.first)]),
            "the open row is as it was: open, its owner's page the same document with what was pressed in it, and no page loaded anew",
            { open: checked.rows[0]?.open, frames: checked.frames, frame: checked.rows[0]?.frame, posted: checked.posted },
        );
        check(stayed === "page 1", "and the keyboard is in that page still: the rows were drawn again, and its frame was not taken", stayed);

        // ---- an app is removed while its row is open ----
        if (!(await press(REMOVED))) return;
        const left = await keysOn(page);
        const removed = await now(page);
        await picture("2-an-app-is-removed");
        const gone = removed.rows[0];
        check(gone?.words === `${WORDS.place(1, 4)}${WORDS.notYours(cast.first)}` && !gone.button && !gone.turn && gone.open === null, "an app is removed while its row is open: the row says that it is not one of the person's apps, and is no button: it has no turn, and nothing says of it that it is open or closed", { words: gone?.words, button: gone?.button, turn: gone?.turn, open: gone?.open });
        check(removed.frames === 0 && JSON.stringify(removed.told) === "[]", "its owner's page is gone from the document, and what is around the rows was told so", { frames: removed.frames, told: removed.told });
        check(!/^(row|page) /.test(left), "the keyboard was in that page, and its row is no button now: no other row takes the keyboard", left);
        if (!(await row(1, "the row that no longer opens"))) return;
        const pressed = await now(page);
        check(pressed.frames === 0 && JSON.stringify(opens(pressed)) === JSON.stringify([null, "false", null, "false"]), "a press on the row that no longer opens makes no frame and opens nothing: the two buttons say closed, and the two that open nothing say neither", { frames: pressed.frames, opens: opens(pressed) });

        // ---- the row that opens now is pressed ----
        if (!(await row(4, "the row that opens now"))) return;
        const up = (await at(page, 4, "shown")) && (await answered(page, 4));
        const open = await now(page);
        await picture("3-the-checked-row-open");
        check(
            up && JSON.stringify(opens(open)) === JSON.stringify([null, "false", null, "true"]) && open.frames === 1 && open.rows[3]?.frame?.title === WORDS.title(cast.unchecked) && open.rows[3].frame.for === "4",
            "the row that opens now is pressed: its turn says open, and its owner's own page is shown, started for its stored action",
            { opens: opens(open), frames: open.frames, title: open.rows[3]?.frame?.title, for: open.rows[3]?.frame?.for },
        );

        // ---- another app is removed and the rows are NOT told: its closed row, a button still, is pressed ----
        if (!(await press(UNTOLD))) return;
        if (!(await now(page)).rows[1]?.button) throw new Error("row 2 is no button, though the rows were not told that its app is removed");
        if (!(await row(2, "the row of the app that was removed with nobody told"))) return;
        const refused = await now(page);
        await picture("4-removed-nobody-told");
        check(
            refused.frames === 1 && !!refused.rows[3]?.frame && JSON.stringify(opens(refused)) === JSON.stringify([null, null, null, "true"]) && refused.rows[1]?.words === `${WORDS.place(2, 4)}${WORDS.notYours(cast.second)}`,
            "an app is removed and the rows are not told, and its closed row is pressed: nothing opens, no frame is made, and the row says that it is not one of the person's apps",
            { frames: refused.frames, opens: opens(refused), words: refused.rows[1]?.words },
        );

        // ---- the show is over ----
        if (!(await press(OVER))) return;
        const over = await now(page);
        await picture("5-the-show-is-over");
        check(
            !over.shown && over.rows.length === 0 && over.frames === 0 && JSON.stringify(over.told) === "[]" && !!over.asker && over.asked !== null && Math.abs(over.asker.bottom - over.stage.bottom) < NEAR,
            "the show is over: no rows, no owner's page, and the page that asked is still there, with the whole stage again",
            { shown: over.shown, rows: over.rows.length, frames: over.frames, told: over.told, asker: over.asker, stage: over.stage },
        );
    };

/** The same four, and the page that asked shows them again without the first while the keyboard is in the first one's page: another row's button stands at that page's place. (The three that stay keep their tickets: that is the dummy page's own, and one host's broker gives every show new ones.) */
const fewer = async ({ page, check, press, row, inFrame, picture }) => {
    // ---- row 1 open, and the keyboard in its owner's page: where its own press left it, or brought there by the key ----
    if (!(await row(1, "row 1"))) return;
    if (!(await at(page, 1, "shown")) || !(await asTall(page, 1))) throw new Error("row 1's page did not come up");
    if (!(await inFrame(FRAME(1), "#more", "the owner's page's own press"))) return;
    if (!(await until(page, (selector) => document.querySelector(selector)?.contentDocument?.getElementById("key")?.hidden === false, FRAME(1)))) throw new Error("the owner's page did not take its own press");
    if (!(await keysTo(page, "page 1"))) throw new Error(`the keyboard could not be brought into row 1's page (it is on ${await keysOn(page)})`);

    // ---- the same stored actions are shown again, without the first ----
    if (!(await press(FEWER))) return;
    const left = await keysOn(page);
    const after = await now(page);
    await picture("another-row-at-its-place");
    if (after.rows.length !== 3 || after.rows[0].ticket !== "2" || !after.rows[0].button || after.frames !== 0) throw new Error("the second stored action's row is not a button at the first place, with no owner's page in the document");
    // (WHAT THIS CHECK STANDS ON. Its own expression holds one thing: after the press the keyboard is on no row's button
    // and in no owner's page. That the keyboard was in row 1's page before the press is a throw above, and no check. So
    // the check is green also where the strip's press took the keyboard first, and where nothing hands the keyboard over
    // at all. That the hand-over was asked from the page is held by the twin: its fault that hands the rule the ticket of
    // the row at the keyboard's place now turns this check red.)
    check(!/^(row|page) /.test(left), "shown again without the first stored action while the keyboard is in that one's page: another row's button stands at its place now, and no row takes the keyboard", left);
};

/** One stored action, whose owner's page opens: open from the start; the two-second rule; a show of nothing; the page gone. */
const one =
    (cast) =>
    async ({ page, check, press, row, picture }) => {
        const first = await now(page);
        check(first.rows.length === 1 && first.rows[0].words === cast.firstNamed && first.rows[0].open === "true", "one row, open from the start with no press; its line is the app as Home names it, with no place", { words: first.rows.map((each) => each.words), opens: opens(first) });
        const greeted = (await at(page, 1, "shown")) && (await asTall(page, 1));
        const shown = await now(page);
        await picture("1-open-from-the-start");
        check(greeted && !!shown.rows[0]?.frame?.drawn && shown.frames === 1, "its owner's page is shown, with no press");
        if (cast.long) check(shown.rows[0]?.frame?.for === cast.ticket, "its page was started for the row's own stored action: every digit of the greatest ticket", shown.rows[0]?.frame?.for ?? "no frame");

        // ---- Home's wait runs out once the page is shown ----
        if (!(await press(WAIT))) return;
        const waited = await now(page);
        check(waited.rows[0]?.frame?.drawn === true && waited.rows[0].under === null, "Home's wait runs out once the page is shown: it stays shown", { under: waited.rows[0]?.under, frames: waited.frames });

        // ---- the same stored action shown again, with no time passed (the keyboard is in the owner's page by then) ----
        if (!(await keysTo(page, "page 1"))) throw new Error(`the keyboard could not be brought into the owner's page (it is on ${await keysOn(page)})`);
        if (!(await press(AGAIN))) return;
        const taken = await keysOn(page);
        const again = await now(page);
        await picture("2-shown-again-closed");
        check(again.rows.length === 1 && again.rows[0].open === "false" && again.frames === 0, "shown again a moment later: the one row is drawn CLOSED, and no owner's page is in the document", { opens: opens(again), frames: again.frames });
        check(taken === "row 1", "the keyboard was in the owner's page, whose frame is taken: it is on that row's button", taken);
        if (!(await row(1, "the closed row"))) return;
        check((await at(page, 1, "shown")) && (await now(page)).rows[0]?.open === "true", "the closed row pressed: open, its owner's page shown");

        // ---- two seconds later ----
        if (!(await press(LATER)) || !(await press(AGAIN))) return;
        const later = await now(page);
        check(later.rows[0]?.open === "true" && later.frames === 1 && (await at(page, 1, "shown")), "shown again two seconds later: open from the start", { opens: opens(later), frames: later.frames });

        // ---- a show of nothing ----
        if (!(await press(NOTHING))) return;
        const nothing = await now(page);
        await picture("3-nothing-shown");
        check(!nothing.shown && nothing.frames === 0 && !!nothing.asker && Math.abs(nothing.asker.bottom - nothing.stage.bottom) < NEAR, "the page shows no stored action: no rows, no owner's page, and the page that asked has the whole stage again", { shown: nothing.shown, frames: nothing.frames, asker: nothing.asker, stage: nothing.stage });

        // ---- the page that asked is gone ----
        if (!(await press(LATER)) || !(await press(AGAIN))) return;
        const back = await now(page);
        if (!back.shown || back.frames !== 1) throw new Error("the rows did not come back before the page that asked goes");
        if (!(await press(GOES))) return;
        const gone = await now(page);
        check(!gone.shown && gone.frames === 0 && JSON.stringify(gone.told) === "[]", "the page that asked is gone: no rows, and no owner's page is left in the document", { shown: gone.shown, frames: gone.frames, told: gone.told });
    };

/** One row, open, its owner's page silent: nothing of the frame is drawn; then the page speaks. `still`: reduced motion. */
const loading =
    (cast, { still = false } = {}) =>
    async ({ page, check, press, inFrame, picture }) => {
        const first = await now(page);
        await picture("1-waiting");
        const [row] = first.rows;
        check(first.rows.length === 1 && row.open === "true" && !!row.frame && !row.frame.drawn, "the row is open, and nothing of its owner's page is drawn", { opens: opens(first), frame: row?.frame });
        check(row?.frame?.inert === true, "its frame is given no press and no key");
        check(!!row?.bar && row.bar.top >= row.line.bottom - NEAR && row.bar.bottom <= row.box.bottom + NEAR && row.bar.height <= 4, "a thin bar is on the row, under its line", row?.bar);
        if (still) check(!!row?.bar && row.bar.runs.length === 0, "with reduced motion the bar stands still", row?.bar?.runs);
        else check(JSON.stringify(row?.bar?.runs) === JSON.stringify(["show-wait running"]), "the bar moves", row?.bar?.runs);
        check(row?.under === null && row.region.tall === 0, "nothing stands under its line: the place of a sentence is empty and takes no room", { under: row?.under, region: row?.region });
        check(row?.region.shut === false, "and that place is in the document all the same, and is not hidden", row?.region);
        check(row?.busy === "true", "the bar has no words: the row is marked busy while its page is waited for", row?.busy);

        // ---- its hello, with the word of its load, as said by a document of another origin ----
        if (!(await press(ELSEWHERE))) return;
        const handed = await until(page, () => JSON.parse(document.documentElement.dataset.shows ?? "{}").elsewhere === 1);
        const waits = await now(page);
        check(
            handed && waits.rows[0]?.open === "true" && waits.rows[0].frame?.drawn === false && waits.rows[0].frame.inert === true && !!waits.rows[0].bar && waits.rows[0].under === null,
            "its hello, with the word of its load, comes as said by a document of another origin: the row still waits, and nothing of its page is drawn",
            { handed, frame: waits.rows[0]?.frame, bar: waits.rows[0]?.bar, under: waits.rows[0]?.under },
        );

        // ---- the page speaks: it asks Home for the word of its load, and says hello ----
        if (!(await press(HELLO))) return;
        const greeted = (await at(page, 1, "shown")) && (await answered(page, 1));
        const shown = await now(page);
        await picture("2-the-page-spoke");
        check(greeted && shown.rows[0]?.frame?.drawn === true && shown.rows[0].frame.inert === false && shown.rows[0].bar === null, "the page says hello: it is drawn, the bar is gone, and Home answered it", { frame: shown.rows[0]?.frame, bar: shown.rows[0]?.bar });
        check(greeted && shown.rows[0]?.busy === null, "and the row is no longer marked busy", shown.rows[0]?.busy);
        const own = await inFrame(FRAME(1), "#more", "the owner's page's own press");
        const grew = own && (await until(page, (selector) => document.querySelector(selector)?.contentDocument?.getElementById("key")?.hidden === false, FRAME(1)));
        check(grew, "and the page takes its own press now");
    };

/** One row, open, its owner's page silent, and Home's wait runs out: the row says so, and opens anew at a press. */
const waitsOut =
    (cast) =>
    async ({ page, check, press, row, picture }) => {
        // (The place of the sentence while the page is waited for: this same element is looked at once the words are there.)
        const place = await page.$(`${ROW(1)} > .show-under`);
        if (!place) throw new Error("the waiting row has no place for a sentence");
        // (What is done to the row's `aria-busy` and inside the sentence's place from here on, in the order it is done.)
        const order = await place.evaluateHandle((node) => {
            const done = [];
            const seen = new MutationObserver((all) => done.push(...all.map((one) => (one.type === "attributes" ? `aria-busy was ${one.oldValue}` : "words"))));
            seen.observe(node.parentElement, { attributes: true, attributeFilter: ["aria-busy"], attributeOldValue: true });
            seen.observe(node, { childList: true, characterData: true, subtree: true });
            return done;
        });
        if (!(await press(WAIT))) return;
        const failed = await now(page);
        await picture("1-could-not-show");
        check(failed.rows[0]?.under === WORDS.failed(cast.first) && failed.rows[0].bar === null && failed.frames === 0, "Home's wait runs out: the row says under its line that its owner could not show this, and no frame is kept", { under: failed.rows[0]?.under, bar: failed.rows[0]?.bar, frames: failed.frames });
        check(failed.rows[0]?.region.role === "status", "the sentence stands in a status region", failed.rows[0]?.region);
        const same = await place.evaluate((node) => ({ inPage: node.isConnected, words: node.textContent }));
        check(same.inPage && same.words === WORDS.failed(cast.first), "its words came into the place that was there, empty, before them: the same element, not a new one", same);
        const did = await order.jsonValue();
        check(JSON.stringify(did) === JSON.stringify(["aria-busy was true", "words"]), "the row stopped being marked busy before the words were written into that place", did);
        check(failed.rows[0]?.button === true && failed.rows[0].open === "true" && failed.rows.length === 1, "the row is still a button, and still open; there is no other");

        // ---- the window is made another size: the rows are drawn again, and nothing of the sentence changes ----
        const said = await place.evaluateHandle((node) => node.firstChild);
        await page.setViewportSize({ width: 390, height: 800 });
        const again = await until(page, () => document.body.dataset.width === "narrow");
        const kept = await place.evaluate((node, was) => ({ texts: node.childNodes.length, same: node.firstChild === was, words: node.textContent }), said);
        check(again && kept.texts === 1 && kept.same && kept.words === WORDS.failed(cast.first), "the window is made another size and the rows are drawn again: the sentence is not written again, its words are the text that was there", kept);
        if (!(await row(1, "the row that failed"))) return;
        const shut = await now(page);
        check(shut.rows[0]?.open === "false" && shut.rows[0].under === null && shut.frames === 0, "the row pressed: closed, and the sentence is gone", { opens: opens(shut), under: shut.rows[0]?.under });
        if (!(await row(1, "the closed row"))) return;
        const anew = await now(page);
        check(anew.rows[0]?.open === "true" && anew.frames === 1 && !!anew.rows[0].bar && anew.rows[0].frame?.drawn === false, "pressed again: open, with a new frame, its page waited for", { opens: opens(anew), frames: anew.frames, bar: anew.rows[0]?.bar });
    };

/** Sixteen rows: the page that asked keeps its half, the rows scroll, a row far down is opened with its page in sight, and the rows stay where the person scrolls them after that, also when the keyboard is handed to a row's button that is out of sight. `phone`: a phone's width with short labels. */
const sixteen =
    (cast, { phone = false } = {}) =>
    async ({ page, check, press, row, inFrame, picture }) => {
        const first = await now(page);
        check(first.rows.length === 16 && first.rows[15].words === `${WORDS.place(16, 16)}${cast.secondNamed}`, "sixteen rows, the last of them the sixteenth", first.rows.map((each) => each.words).slice(-1));
        check(!!first.asker && first.asker.height >= first.stage.height / 2 - NEAR && Math.abs(first.asker.bottom - first.place.top) < NEAR, "the page that asked keeps at least half the stage, and ends where the rows begin", { asker: first.asker, place: first.place, stage: first.stage });
        if (phone) check(first.rows.every((each) => each.line.height >= 44), "at a phone's width each row is at least 44 tall", first.rows.map((each) => each.line.height));
        const reached = await scrolledTo({ page, check }, LINE(16));
        const scrolled = await now(page);
        check(reached && scrolled.scroll.top > 0 && scrolled.scroll.all > scrolled.scroll.sees, "the rows scroll: the last row is brought into sight", scrolled.scroll);
        if (!(await row(16, "the last row"))) return;
        const greeted = (await at(page, 16, "shown")) && (await asTall(page, 16));
        const open = await now(page);
        await picture("last-row-open");
        const frame = open.rows[15]?.frame;
        const inSight = frame ? Math.min(frame.box.bottom, open.place.bottom) - Math.max(frame.box.top, open.place.top) : 0;
        check(greeted && inSight >= LEAST - 1, "the last row pressed: its owner's page is shown, and is in sight in the rows' place", { frame: frame?.box, place: open.place, inSight });

        // ---- the person scrolls on, and the open row's page says another height ----
        if (!(await scrolledTo({ page, check }, LINE(6)))) throw new Error("the rows could not be scrolled back to row 6");
        const left = await now(page);
        if (!(left.scroll.top > 0)) throw new Error("row 6 is in sight with the rows not scrolled at all");
        if (!(await press(TALL))) return;
        const said = await until(page, ([selector, tall]) => document.querySelector(selector)?.getBoundingClientRect().height === tall, [FRAME(16), SAID]);
        const after = await now(page);
        check(said && Math.abs(after.scroll.top - left.scroll.top) < NEAR, "the person scrolled on, and the open row's page says another height: its frame is made that tall, and the rows stay where the person left them", { before: left.scroll, after: after.scroll, frame: after.rows[15]?.frame?.tall });

        // ---- the keyboard is in the open row's page, the person scrolls on, and the stored actions are shown again ----
        // (The keyboard is in that page once its own press is pressed: where the press left it, or brought there by the key.)
        if (!(await scrolledTo({ page, check }, FRAME(16)))) throw new Error("the rows could not be scrolled to the last row's page");
        if (!(await inFrame(FRAME(16), "#more", "the owner's page's own press"))) return;
        if (!(await keysTo(page, "page 16"))) throw new Error(`the keyboard could not be brought into the last row's page (it is on ${await keysOn(page)})`);
        if (!(await scrolledTo({ page, check }, LINE(6)))) throw new Error("the rows could not be scrolled back to row 6 again");
        const away = await now(page);
        if (!(away.scroll.top > 0)) throw new Error("row 6 is in sight again with the rows not scrolled at all");
        // (The check below is of a button that is out of sight: one in sight may take the keyboard with no move of the rows, whatever the mount does.)
        if (away.rows[15].line.bottom > away.place.top && away.rows[15].line.top < away.place.bottom) throw new Error("the last row's button is in sight before the stored actions are shown again");
        if (!(await press(AGAIN))) return;
        // (Two frames of the page: a browser that brings what takes the keyboard into sight has done so by then.)
        await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
        const taken = await keysOn(page);
        const again = await now(page);
        check(taken === "row 16" && Math.abs(again.scroll.top - away.scroll.top) < NEAR, "shown again while the keyboard is in the last row's page and the person has scrolled on: the keyboard is on that row's button, and the rows are where the person left them", { keyboard: taken, before: away.scroll, after: again.scroll });
    };

/**
 * Two pages have shown: the one in front sixteen rows, the one at the back twelve; every owner's page silent. EACH
 * PAGE'S ROWS KEEP THEIR OWN PLACE while the other page is in front; what comes of an open row at the back moves
 * nothing in front; and the page that comes to the front again is where the person left it. Then a row is opened
 * and the person scrolls on while its owner's page is waited for: its first showing moves nothing.
 */
const two =
    (cast) =>
    async ({ page, check, press, row, picture }) => {
        const first = await now(page);
        check(first.rows.length === 16 && first.back.length === 12 && first.frames === 0, "sixteen rows, those of the page in front; the twelve of the page at the back are not drawn", { rows: first.rows.length, back: first.back.length, frames: first.frames });
        check(first.here === cast.alsoCalled, "the bar names the app whose page is in front", first.here);
        if (!(await scrolledTo({ page, check }, LINE(16)))) throw new Error("the rows could not be scrolled to the last row");
        const left = await now(page);
        if (!(left.scroll.top > 0)) throw new Error("the last row is in sight with the rows not scrolled at all");
        await picture("1-front-scrolled");

        // ---- the page at the back comes to the front: its rows begin at their own top ----
        if (!(await press(OTHER))) return;
        const swapped = await now(page);
        check(
            swapped.rows.length === 12 && swapped.back.length === 16 && swapped.scroll.all > swapped.scroll.sees && Math.abs(swapped.scroll.top) < NEAR,
            "the other page comes to the front: its twelve rows begin at their own top, though the sixteen were left scrolled to their end; the sixteen are not drawn",
            { rows: swapped.rows.length, back: swapped.back.length, scroll: swapped.scroll, left: left.scroll },
        );
        check(swapped.here === cast.askerCalled, "the bar names the app whose page is in front now", swapped.here);

        // ---- its last row is opened there (its owner's page says nothing yet), and the sixteen come to the front again ----
        if (!(await row(12, "the last row of the other page"))) return;
        if (!(await at(page, 12, "waiting"))) throw new Error("the last row of the other page did not open");
        const own = await now(page);
        if (!(own.scroll.top > 0)) throw new Error("the last of the twelve is in sight with the rows not scrolled at all");
        await picture("2-other-page-in-front");
        if (!(await press(OTHER))) return;
        const back = await now(page);
        check(
            back.rows.length === 16 && Math.abs(back.scroll.top - left.scroll.top) < NEAR && back.back.length === 12 && back.back[11].at === "waiting" && back.frames === 1,
            "the sixteen come to the front again: they are where the person left them, at their end; the open row of the page at the back is not drawn, and its owner's frame is kept",
            { rows: back.rows.length, left: left.scroll, now: back.scroll, back: back.back[11], frames: back.frames },
        );

        // ---- the owner's page under the page at the back is first shown ----
        if (!(await press(HELLO))) return;
        const greeted = await until(page, (selector) => document.querySelector(selector)?.dataset.at === "shown", BACK(12));
        const shown = await now(page);
        check(greeted && Math.abs(shown.scroll.top - back.scroll.top) < NEAR, "the owner's page under the page at the back is first shown: the rows in front stay where the person scrolled them", { before: back.scroll, after: shown.scroll, back: shown.back[11] });

        // ---- it says another height (the rows in front scrolled to their end again, where they were moved) ----
        if (!(await scrolledTo({ page, check }, LINE(16)))) throw new Error("the rows could not be scrolled to the last row again");
        const again = await now(page);
        if (!(again.scroll.top > 0)) throw new Error("the last row is in sight with the rows not scrolled at all");
        if (!(await press(TALL))) return;
        const said = await until(page, ([selector, tall]) => document.querySelector(`${selector} > .show-page`)?.style.height === `${tall}px`, [BACK(12), SAID]);
        const after = await now(page);
        check(said && Math.abs(after.scroll.top - again.scroll.top) < NEAR, "it says another height: its frame is made that tall, and the rows in front do not move", { before: again.scroll, after: after.scroll, back: after.back[11] });

        // ---- the other page comes to the front once more ----
        if (!(await press(OTHER))) return;
        const last = await now(page);
        await picture("3-other-page-in-front-again");
        const frame = last.rows[11]?.frame;
        check(
            last.rows.length === 12 && last.rows[11].open === "true" && frame?.drawn === true && frame.tall === SAID && last.back.length === 16,
            "the other page comes to the front once more: its last row is open, its owner's page as tall as it said at the back; the sixteen are not drawn",
            { rows: last.rows.map((each) => [each.open, each.frame?.drawn, each.frame?.tall]).slice(-1), back: last.back.length },
        );
        check(Math.abs(last.scroll.top - own.scroll.top) < NEAR, "and its rows are where the person left them", { left: own.scroll, now: last.scroll });

        // ---- another row is opened, and the person scrolls on while its owner's page says nothing yet ----
        if (!(await row(11, "the row before the last"))) return;
        if (!(await at(page, 11, "waiting"))) throw new Error("the row before the last did not open");
        if (!(await scrolledTo({ page, check }, LINE(1)))) throw new Error("the rows could not be scrolled back to their first row");
        const on = await now(page);
        if (!(await press(HELLO))) return;
        const up = await at(page, 11, "shown");
        const stays = await now(page);
        check(up && Math.abs(stays.scroll.top - on.scroll.top) < NEAR, "a row is opened, and the person scrolls on before its owner's page is first shown: the rows stay where the person scrolled them", { before: on.scroll, after: stays.scroll });
    };

/** One state after another: nothing of a state before is left. */
const inTurn = async ({ page, check, press, row }) => {
    if (!(await row(2, "row 2"))) return;
    if (!(await at(page, 2, "shown"))) throw new Error("row 2's page did not come up before the state is left");
    // (And the state is left with an app removed: the next state's one row is that app's.)
    if (!(await press(REMOVED))) return;
    await page.evaluate(() => (location.hash = "#show-one"));
    await until(page, () => document.querySelectorAll("#shows .show-row").length === 1);
    // (Its owner's page is shown: the word of its load was posted by then.)
    await at(page, 1, "shown");
    const next = await now(page);
    check(next.rows.length === 1 && next.rows[0].open === "true" && next.frames === 1 && JSON.stringify(next.told) === JSON.stringify(["accounts 1"]), "another state is the same however the page was left: one row, open from the start, and one owner's page", { opens: opens(next), frames: next.frames, told: next.told });
    check(JSON.stringify(next.posted) === JSON.stringify([ORIGIN("accounts")]), "what the mock notes of a state is of that state alone: the one word that was posted in it", next.posted);
    check(JSON.stringify(next.strip) === JSON.stringify(ONE_PAGE), "the strip has that state's presses, and no other state's", next.strip);
    await page.evaluate(() => (location.hash = "#show-none"));
    await until(page, () => !document.querySelector("#mock-foot .mock-show"));
    const none = await now(page);
    check(!none.shown && none.frames === 0 && none.asker === null && none.launcher && none.strip.length === 0, "a fragment that names no such state: no rows, no page that asked, none of these presses, and Home's own page is back", { shown: none.shown, frames: none.frames, asker: none.asker, launcher: none.launcher, strip: none.strip });
};

const WIDE = { width: 1280, height: 800 };
const PHONE = { width: 390, height: 844, dark: true, touch: true };
let browser;
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, async () => (await browser?.close().catch(() => {}), process.exit(130)));
try {
    browser = await pw[engine].launch();
    await part(browser, "wide light, three", { ...WIDE, state: "#show-three" }, three(SHORT, { resized: true }));
    await part(browser, "phone dark, three, long", { ...PHONE, state: "#show-three-long" }, three(LONG));
    await part(browser, "wide light, mixed", { ...WIDE, state: "#show-mixed" }, mixed(SHORT));
    await part(browser, "phone dark, mixed, long", { ...PHONE, state: "#show-mixed-long" }, mixed(LONG));
    await part(browser, "wide light, mixed, what Home may frame changes", { ...WIDE, state: "#show-mixed" }, changes(SHORT));
    await part(browser, "phone dark, mixed, long, what Home may frame changes", { ...PHONE, state: "#show-mixed-long" }, changes(LONG));
    await part(browser, "wide light, mixed, shown again without the first", { ...WIDE, state: "#show-mixed" }, fewer);
    await part(browser, "phone dark, mixed, long, shown again without the first", { ...PHONE, state: "#show-mixed-long" }, fewer);
    await part(browser, "wide light, one", { ...WIDE, state: "#show-one" }, one(SHORT));
    await part(browser, "phone dark, one, long", { ...PHONE, state: "#show-one-long" }, one(LONG));
    await part(browser, "wide light, loading", { ...WIDE, state: "#show-loading" }, loading(SHORT));
    await part(browser, "phone dark, loading, long, reduced motion", { ...PHONE, reduced: true, state: "#show-loading-long" }, loading(LONG, { still: true }));
    await part(browser, "wide light, loading, the wait runs out", { ...WIDE, state: "#show-loading" }, waitsOut(SHORT));
    await part(browser, "wide light, sixteen, long", { ...WIDE, state: "#show-sixteen-long" }, sixteen(LONG));
    await part(browser, "phone dark, sixteen", { ...PHONE, state: "#show-sixteen" }, sixteen(SHORT, { phone: true }));
    await part(browser, "wide light, two pages", { ...WIDE, state: "#show-two" }, two(SHORT));
    await part(browser, "phone dark, two pages, long", { ...PHONE, state: "#show-two-long" }, two(LONG));
    await part(browser, "wide light, one state after another", { ...WIDE, state: "#show-mixed" }, inTurn);
} catch (error) {
    bad++;
    console.log(`FAIL ${engine}: the walk could not be run (${String(error?.message ?? error).split("\n")[0]})`);
} finally {
    await browser?.close().catch(() => {});
}
console.log(bad ? `\n${bad} RED` : `\nall ok (${parts} parts)`);
process.exit(bad ? 1 : 0);
