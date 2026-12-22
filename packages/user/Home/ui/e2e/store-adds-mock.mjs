// Walks THE ADDS UNDER WAY IN THE STORE'S LIST on the dummy hooks (mock-dist/index.html, built by `yarn mock`),
// headless, as a person would: "Add" beside three apps in a row, the line on each of their rows and the ring where
// the word of its press was, the other rows' "Add" still a press, one add refused; at a wide window and a phone's
// width, dark and light. And NO ROW MOVES OR GROWS BECAUSE OF AN ADD: each row's top, its height, the room of its
// words and the box of its press are the same before the press, while the add is under way, and after ("Open", or
// "Not added"). AN ADD UNDER WAY IS READ BY WHAT ITS PRESS IS CALLED ("Adding" and the app's name): no word says so.
// And it is SAID ONCE to a screen reader: of the row's nodes one is called so, the press; the line is a drawing only.
// That is read as Playwright reads the page by the ARIA rules (both engines), and in Chromium also from the browser's
// own accessibility tree.
//
//   node e2e/store-adds-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]
//
// ONE ENGINE A RUN. The page is loaded from file:// (no server, no port); anything else it asks for, of anywhere, is a
// fault. What the walk expects of the sample (its names, which apps the person has, which add the sample's store
// refuses) is written HERE, not read from the page.
//
// NOTHING WAITS ON A CLOCK. In most parts the sample's store answers an add when the mock's own "Ends" is pressed
// (`#adds-held`), so every state is looked at for as long as it takes; where the store answers by itself (`#adds-slow`,
// `#adds-refused`, with one or two seconds an add) the walk waits for what the page then shows, and what it reads of
// three adds under way at once it reads in one look, which says whether they all still were. The one thing timed is
// WHEN a press is made, where a line is to be seen to go on from where the clock is: the press waits for the middle
// of a crossing.
//
// A check that fails is counted and the walk GOES ON: every check that a fault turns red is said (the planted-fault
// runs, store-adds-faults.mjs, read them all; "== part n" is said where a part begins). WALK_STOP=1: each part ends at
// its first check that fails instead. PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is
// installed or downloaded); not set, it is looked for from the folder the walk is started in.
//
// WHAT THIS CANNOT SHOW: Home's own page on a network (the store's plugin, the supervisor, a transaction, how long an
// add really takes, a role); a real finger; a screen reader's own words; WebKit's own accessibility tree (nothing
// here can ask it for one); real Safari: Playwright's WebKit is not Safari.
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { icon, intoSight, order, pressOn, seen, toScreenOf } from "./launcher-steps.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, file = path.join(here, "..", "mock-dist", "index.html"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/store-adds-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]");
    process.exit(2);
}
if (!existsSync(file)) {
    console.error(`no ${file}: run  yarn mock  first`);
    process.exit(2);
}
const shots = shotsArg === "none" ? null : path.resolve(shotsArg);
if (shots) mkdirSync(shots, { recursive: true });
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const address = pathToFileURL(path.resolve(file)).href;
const STOP = process.env.WALK_STOP === "1";

/** The sample as the walk expects it, written here on its own (src/hooks-dummy.ts and src/launcher-mock.tsx). */
const STORE = "appstore";
const NAMES = { appstore: "App Store", names: "Names", hosts: "Hosts", explorer: "Explorer", polls: "Polls", notes: "Notes", calendar: "Calendar", mining: "Mining" };
/** The apps of the store's list the person does not have, in the list's order. */
const ADDABLE = ["mining", "names", "hosts", "explorer", "polls", "notes", "calendar"];
/** The add the sample's store refuses, where the address says it refuses one. */
const REFUSED = "hosts";
/** How long the line takes to cross its row once (src/store-adds.ts `ADD_BAR_MS`, src/dock.css `.add-bar i`). */
const CROSSING_MS = 1400;

let bad = 0;
let where = "";
/** A check of the part that is walked has failed. */
let red = false;
/** How long the part's store takes to answer an add by itself, in milliseconds (0: it answers at a press of the walk's, or at once). */
let takes = 0;
class Stopped extends Error {}
const check = (ok, what) => {
    if (!ok) bad++;
    if (!ok) red = true;
    console.log(`${ok ? "ok  " : "FAIL"} ${where}: ${what}`);
    if (!ok && STOP) throw new Stopped();
    return ok;
};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
/**
 * What the page comes to show is waited for: five seconds, as the other walks of this page wait. AFTER A PART'S FIRST
 * RED, two (and as long again as the part's store takes to answer an add, where it answers by itself): what follows a
 * red may only follow from it, and the planted-fault runs, which read every red, would spend most of their time
 * waiting for what a fault has made impossible. A walk with no red never waits the less.
 */
const until = (page, test, arg) =>
    page.waitForFunction(test, arg, { timeout: red ? 2000 + takes : 5000 }).then(
        () => true,
        () => false,
    );

const row = (app) => `#store-list [data-store-app="${app}"]`;
/**
 * What a person meets at the end of each of the rows named: the word of its press ("": none stands there), whether
 * the press is called "Adding" and the app's name (`adding`: how an add under way is said to whoever does not see the
 * ring), the ring, whether the press is off, the row's line, "Not added".
 */
const rows = (page, apps) =>
    page.evaluate(
        ([apps, names]) =>
            Object.fromEntries(
                apps.map((app) => {
                    const row = document.querySelector(`#store-list [data-store-app="${app}"]`);
                    const press = row?.querySelector(".app-open");
                    return [app, !row ? null : { press: press?.textContent ?? null, adding: press?.getAttribute("aria-label") === `Adding ${names[app]}`, ring: !!press?.querySelector(".add-ring"), kind: press?.tagName.toLowerCase() ?? null, off: press?.getAttribute("aria-disabled") === "true" || press?.hasAttribute("disabled") === true, line: !!row.querySelector(".add-bar"), busy: row.getAttribute("aria-busy") === "true", not: row.querySelector(".add-not")?.textContent ?? null }];
                }),
            ),
        [apps, NAMES],
    );
const ADD = { press: "Add", adding: false, ring: false, kind: "button", off: false, line: false, busy: false, not: null };
/** An add under way: no word on the press, the ring in its place; the press is off and is called "Adding" and the app's name; the row has its line and says it is busy. */
const ADDING = { press: "", adding: true, ring: true, kind: "button", off: true, line: true, busy: true, not: null };
const OPEN = { press: "Open", adding: false, ring: false, kind: "button", off: false, line: false, busy: false, not: null };
const NOT_ADDED = { ...ADD, not: "Not added" };
/** The rows named read as `as` says (waited for: the page draws them when its store has answered). */
const read = (page, as) =>
    until(
        page,
        ([as, names]) =>
            Object.entries(as).every(([app, want]) => {
                const row = document.querySelector(`#store-list [data-store-app="${app}"]`);
                const press = row?.querySelector(".app-open");
                if (!row || !press) return false;
                const is = { press: press.textContent, adding: press.getAttribute("aria-label") === `Adding ${names[app]}`, ring: !!press.querySelector(".add-ring"), kind: press.tagName.toLowerCase(), off: press.getAttribute("aria-disabled") === "true" || press.hasAttribute("disabled"), line: !!row.querySelector(".add-bar"), busy: row.getAttribute("aria-busy") === "true", not: row.querySelector(".add-not")?.textContent ?? null };
                return Object.keys(want).every((key) => is[key] === want[key]);
            }),
        [as, NAMES],
    );
/**
 * WHERE EACH ROW OF THE LIST IS, THE ROOM ITS WORDS HAVE, AND THE BOX OF ITS PRESS: its top (from the list's own, so
 * that scrolling the list says nothing), its height, the width of its words, and how wide and tall its press is, to
 * a tenth of a pixel. `under`: the apps whose add is to be under way in the same look (`all`: they all were).
 */
const places = (page, under = []) =>
    page.evaluate(
        ([under, names]) => {
            const list = document.getElementById("store-list");
            const from = list.getBoundingClientRect().top;
            const tenth = (n) => Math.round(n * 10) / 10;
            return {
                all: under.every((app) => list.querySelector(`[data-store-app="${app}"] .app-open`)?.getAttribute("aria-label") === `Adding ${names[app]}`),
                rows: [...list.querySelectorAll("[data-store-app]")].map((row) => {
                    const box = row.getBoundingClientRect();
                    const words = row.querySelector(".store-about")?.getBoundingClientRect();
                    const press = row.querySelector(".app-open")?.getBoundingClientRect();
                    return { app: row.dataset.storeApp, top: tenth(box.top - from), tall: tenth(box.height), words: words ? tenth(words.width) : null, press: press ? `${tenth(press.width)} x ${tenth(press.height)}` : null };
                }),
            };
        },
        [under, NAMES],
    );
/** The rows that are not where they were, not as tall, or whose words have another room: each said, for a check's brackets ("none": every row is as it was). */
const movedSince = (before, now) =>
    now.rows.length !== before.rows.length
        ? `${now.rows.length} rows, ${before.rows.length} before`
        : now.rows
              .map((row, n) => [before.rows[n], row])
              .filter(([was, is]) => !same(was, is))
              .map(([was, is]) => `${is.app}: ${["top", "tall", "words", "press"].filter((key) => was[key] !== is[key]).map((key) => `${key} ${was[key]} -> ${is[key]}`).join(", ") || `was ${was.app}`}`)
              .join("; ") || "none";
/** THE RING of the add under way of `app`: how big it is drawn, whether it is inside its press, how far from the press's middle, whether it turns, and what word stands in the press with it. Null: no ring. */
const ringOf = (page, app) =>
    page.evaluate((selector) => {
        const press = document.querySelector(`${selector} .app-open`);
        const ring = press?.querySelector(".add-ring");
        if (!press || !ring) return null;
        const [r, p, style] = [ring.getBoundingClientRect(), press.getBoundingClientRect(), getComputedStyle(ring)];
        const tenth = (n) => Math.round(n * 10) / 10;
        return {
            size: [tenth(r.width), tenth(r.height)],
            inside: r.left >= p.left && r.right <= p.right && r.top >= p.top && r.bottom <= p.bottom,
            off: [tenth(Math.abs((r.left + r.right - p.left - p.right) / 2)), tenth(Math.abs((r.top + r.bottom - p.top - p.bottom) / 2))],
            drawn: style.display !== "none" && style.visibility !== "hidden" && parseFloat(style.borderTopWidth) >= 1 && !/, 0\)$|transparent/.test(style.borderTopColor),
            turns: ring.getAnimations().filter((one) => one.playState === "running").length,
            word: press.textContent,
        };
    }, row(app));
/** A ring as a person is to see it: not of zero size and no bigger than a word, inside its press and in its middle, drawn, with no word beside it. */
const ringRight = (ring) => !!ring && ring.size.every((n) => n >= 10 && n <= 28) && ring.inside && Math.max(...ring.off) <= 1 && ring.drawn && ring.word === "";
/**
 * How far the word of each press of the list stands from the middle of its press, across and down, in pixels: the
 * presses that read one of `words`, and of each word the one that is furthest out.
 */
const offMiddle = (page, words) =>
    page.evaluate((words) => {
        const worst = {};
        for (const press of document.querySelectorAll("#store-list .app-open")) {
            const reads = press.textContent;
            if (!words.includes(reads)) continue;
            // (The word the press shows: its own text. The words it holds unseen are not the word's place.)
            const shown = [...press.childNodes].find((node) => node.nodeType === Node.TEXT_NODE);
            if (!shown) continue;
            const range = document.createRange();
            range.selectNode(shown);
            const [word, box] = [range.getBoundingClientRect(), press.getBoundingClientRect()];
            const off = [(word.left + word.right - box.left - box.right) / 2, (word.top + word.bottom - box.top - box.bottom) / 2].map((n) => Math.round(Math.abs(n) * 10) / 10);
            if (!worst[reads] || Math.max(...off) > Math.max(...worst[reads])) worst[reads] = off;
        }
        return worst;
    }, words);
const inMiddle = (off, words) => words.every((reads) => off[reads] && Math.max(...off[reads]) <= 1);
/**
 * WHAT A SCREEN READER IS GIVEN OF THE ROW OF `app`, by two readings.
 * `named`, `bars`: as Playwright reads the page by the ARIA rules, in both engines: the row's nodes that have a role
 * and a name, each `role "name"`; and how many of the row's nodes are progress bars.
 * `own` (Chromium only; null elsewhere): the browser's own accessibility tree, asked of the browser: by which roles
 * its nodes called `called` go, and how many progress bars the whole tree holds.
 */
const treeOf = async (page, app, called) => {
    const lines = (await page.locator(row(app)).ariaSnapshot()).split("\n").map((line) => line.trim().replace(/^- '?/, ""));
    const named = lines.map((line) => /^(\w+) "((?:[^"\\]|\\.)*)"/.exec(line)).filter(Boolean).map(([, role, name]) => `${role} "${name}"`);
    const bars = lines.filter((line) => /^progressbar\b/.test(line)).length;
    if (engine !== "chromium") return { named, bars, own: null };
    const cdp = await page.context().newCDPSession(page);
    try {
        const nodes = (await cdp.send("Accessibility.getFullAXTree")).nodes.filter((node) => !node.ignored);
        return { named, bars, own: { called: nodes.filter((node) => node.name?.value === called).map((node) => node.role?.value ?? ""), bars: nodes.filter((node) => node.role?.value === "progressbar").length } };
    } finally {
        await cdp.detach().catch(() => {});
    }
};
/** What the mock notes of its store: the adds it was handed, in order; those it refused; those under way. */
const noted = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.adds ?? "{}"));
const storeShown = (page) => until(page, () => !document.getElementById("store-screen").hidden && document.getElementById("mock-app").hidden && !!document.querySelector("#store-list .store-row"));
const homeShown = (page) => until(page, () => !document.getElementById("launcher-root").hidden && document.getElementById("store-screen").hidden && document.getElementById("mock-app").hidden);
const pageShown = (page, app) => until(page, (app) => !document.getElementById("mock-app").hidden && document.getElementById("store-screen").hidden && document.getElementById("mock-store-page")?.dataset.app === app, app);

const ready = (page) => page.waitForFunction(() => document.documentElement.dataset.ready === "1" && document.querySelector("#track .slot"), null, { timeout: 5000 });
/** A person's browser at the page, in the state its address opens (`hash`), and what the steps need of this runner. */
const open = async (browser, { width, height, scheme = "light", reduced = false, hash, tag }) => {
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: 2, hasTouch: false, isMobile: false, reducedMotion: reduced ? "reduce" : "no-preference" });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
    // (The page is one file: anything else asked for, of anywhere, is a fault.)
    page.on("request", (request) => {
        if (request.url().split("#")[0] !== address && !request.url().startsWith("data:")) errors.push(`a request went out: ${request.url()}`);
    });
    await page.goto(`${address}${hash}`);
    await ready(page);
    const t = {
        page,
        engine,
        check,
        errors,
        names: NAMES,
        tab: engine === "webkit" ? "Alt+Tab" : "Tab",
        picture: async (name) => {
            if (shots) await page.screenshot({ path: path.join(shots, `${engine}-${tag}-${name}.png`) });
        },
        /** The App Store's icon on the home screen is pressed, and the store's list is in front. */
        toStore: async () => (await toScreenOf(t, STORE)) && (await pressOn(t, icon(STORE), "the App Store's icon")) && (await storeShown(page)),
        /** "Add" beside an app, brought into sight as a person scrolls to it, and pressed with the mouse. */
        add: async (app) => (await intoSight(t, `${row(app)} .app-add`)) && (await pressOn(t, `${row(app)} .app-add`, `"Add" beside ${NAMES[app]}`)),
        /** The sample's store answers the add it holds: the mock's own "Ends", in its strip at the foot. */
        answer: async () => (await until(page, () => !document.getElementById("mock-over").disabled)) && (await pressOn(t, "#mock-over", `the mock's "Ends"`)),
        home: async () => (await pressOn(t, "#store-back", `the way back ("Home")`)) && (await homeShown(page)),
    };
    return { context, page, t };
};
const part = (name, options, steps) => async (browser) => {
    where = `${engine} ${name}`;
    red = false;
    takes = Number(/^#adds-(?:slow|refused)-(\d+(?:\.\d+)?)$/.exec(options.hash)?.[1] ?? 0) * 1000;
    const { context, page, t } = await open(browser, options);
    try {
        await steps(t, page);
        check(!t.errors.length, `the page said no error and asked for nothing (${t.errors.join(" | ") || "none"})`);
    } finally {
        await context.close();
    }
};

/** The line of a row is in sight: whole inside the window, with nothing over it. Where its middle is, or null. */
const lineSeen = (t, app) => seen(t, `${row(app)} .add-bar`, `the line on the row of ${NAMES[app]}`);

/**
 * THREE ADDS IN A ROW, as the owner asked for them: Names, Hosts, Explorer, one under the other in the list. The
 * sample's store answers when the mock's "Ends" is pressed, one add at each press, and refuses Hosts.
 */
const threeAdds = async (t, page) => {
    if (!check(await t.toStore(), "the App Store's icon opens the store's list")) return;
    check(same(await rows(page, ADDABLE), Object.fromEntries(ADDABLE.map((app) => [app, ADD]))), `every app the person does not have has "Add", a press that is on, and no line`);
    const before = await places(page);
    // (The progress bars the page has before any add: none is to come of one.)
    const bars = (await treeOf(page, "names", "Adding Names")).own?.bars;

    // ---- the first: its row says so at once ----
    await t.add("names");
    check(await read(page, { names: ADDING }), `"Add" beside Names is pressed: no word stands on its press, which is called "Adding Names" and is off; a ring stands there, and its row has a line`);
    const ring = await ringOf(page, "names");
    check(ringRight(ring), `the ring is drawn inside the press, in its middle: not of no size, and not outside it (${JSON.stringify(ring)})`);
    check(!!ring && ring.turns === 1, `the ring turns (${ring?.turns})`);
    check(Boolean(await lineSeen(t, "names")), "the line on the row of Names is in sight, along the row's lower edge");
    const form = await page.evaluate((selector) => {
        const line = document.querySelector(`${selector} .add-bar`);
        // (The fuel line the bar shows at this width: under the account's name, or under its picture.)
        const fuel = [...document.querySelectorAll("#top .fuel")].find((one) => one.getBoundingClientRect().height > 0);
        if (!line || !fuel || !line.firstElementChild || !fuel.firstElementChild) return null;
        const [l, li, f, fi, r] = [line, line.firstElementChild, fuel, fuel.firstElementChild, line.parentElement].map((node) => ({ box: node.getBoundingClientRect(), style: getComputedStyle(node) }));
        return {
            fuelPlain: !fuel.classList.contains("low") && !fuel.classList.contains("off"),
            track: [l.style.backgroundColor, f.style.backgroundColor],
            fill: [li.style.backgroundColor, fi.style.backgroundColor],
            tall: [Math.round(l.box.height), Math.round(f.box.height)],
            wide: [Math.round(l.box.width), Math.round(r.box.width)],
            under: Math.round(r.box.bottom - l.box.bottom),
        };
    }, row("names"));
    check(!!form && form.fuelPlain && form.track[0] === form.track[1] && form.fill[0] === form.fill[1] && form.tall[0] === form.tall[1], `the line has the form of the fuel line in the bar: its track, its green, its height (${JSON.stringify(form)})`);
    check(!!form && form.wide[0] === form.wide[1] && form.under === 0, `the line runs the whole width of its row, at the row's lower edge (${JSON.stringify(form && { wide: form.wide, under: form.under })})`);
    const says = await page.evaluate((selector) => {
        const line = document.querySelector(`${selector} .add-bar`);
        return line && { hidden: line.getAttribute("aria-hidden"), role: line.getAttribute("role"), name: line.getAttribute("aria-label"), amount: ["aria-valuenow", "aria-valuemin", "aria-valuemax", "aria-valuetext"].filter((one) => line.hasAttribute(one)), text: line.textContent, busy: line.closest("[data-store-app]").getAttribute("aria-busy") };
    }, row("names"));
    check(same(says, { hidden: "true", role: null, name: null, amount: [], text: "", busy: "true" }), `the line is a drawing only: kept from a screen reader, with no role, no name, no amount and no words; its row says it is busy (${JSON.stringify(says)})`);
    const tree = await treeOf(page, "names", "Adding Names");
    check(
        same(tree.named, [`button "Adding Names"`]) && tree.bars === 0 && (!tree.own || (same(tree.own.called, ["button"]) && tree.own.bars === bars)),
        `TO A SCREEN READER THE ADD UNDER WAY IS SAID ONCE: of the row's nodes one is called "Adding Names", the press, none twice, and none is a progress bar (${JSON.stringify(tree)}; progress bars before the press: ${bars ?? "not asked"})`,
    );
    const moved = await page.evaluate(async (selector) => {
        const part = document.querySelector(`${selector} .add-bar i`);
        if (!part) return false;
        const from = part.getBoundingClientRect().left;
        for (let n = 0; n < 120; n++) {
            await new Promise((done) => requestAnimationFrame(done));
            if (Math.abs(part.getBoundingClientRect().left - from) > 2) return true;
        }
        return false;
    }, row("names"));
    check(moved, "the line moves");

    // ---- the others' "Add" is a press meanwhile: a second, a third ----
    await t.add("hosts");
    check(await read(page, { names: ADDING, hosts: ADDING }), `with Names' add under way, "Add" beside Hosts is a press: pressed, its add is under way too`);
    // (Pressed in the middle of a crossing, so that a line that started over at this draw would be seen to.)
    await page.waitForFunction((ms) => performance.now() % ms > 0.35 * ms && performance.now() % ms < 0.55 * ms, CROSSING_MS, { timeout: 5000, polling: "raf" }).catch(() => {});
    await t.add("explorer");
    check(await read(page, { names: ADDING, hosts: ADDING, explorer: ADDING }), `"Add" beside Explorer is pressed: three adds are under way, and each of the three rows says so`);
    const lines = await page.evaluate(
        async ([apps, ms]) => {
            await new Promise((done) => requestAnimationFrame(done));
            const clock = document.timeline.currentTime % ms;
            return apps.map((app) => {
                const line = document.querySelector(`#store-list [data-store-app="${app}"] .add-bar`);
                const part = line?.firstElementChild;
                if (!line || !part) return null;
                const box = line.getBoundingClientRect();
                const into = (part.getAnimations()[0]?.effect?.getComputedTiming().progress ?? -1) * ms;
                const off = Math.abs(into - clock);
                return { inSight: box.top >= 0 && box.bottom <= innerHeight && box.left >= 0 && box.right <= innerWidth && box.height > 0, at: Math.round(part.getBoundingClientRect().left - box.left), behind: Math.round(Math.min(off, ms - off)) };
            });
        },
        [["names", "hosts", "explorer"], CROSSING_MS],
    );
    check(lines.every((line) => line?.inSight), `the lines of all three rows are in sight at once (${JSON.stringify(lines)})`);
    check(lines.every((line) => line && Math.abs(line.at - lines[0].at) <= 2), `the three lines move in step (${lines.map((line) => line?.at).join(", ")})`);
    check(lines.every((line) => line && line.behind < 200), `drawn again at the third press, the lines go on from where the clock is: none starts over (${lines.map((line) => line?.behind).join(", ")} ms off)`);
    const under = await places(page, ["names", "hosts", "explorer"]);
    check(under.all && movedSince(before, under) === "none", `with three adds under way no row of the list has moved or grown: each row's top, its height, the room of its words and the box of its press are as before the press (${movedSince(before, under)})`);
    await t.picture("three-under-way");

    // ---- and a fourth; the rows not pressed are as they were ----
    await t.add("polls");
    check(await read(page, { polls: ADDING }), `with three adds under way, "Add" beside Polls is still a press: pressed, its add is under way`);
    check(same(await rows(page, ["mining", "notes", "calendar"]), { mining: ADD, notes: ADD, calendar: ADD }), `the rows that were not pressed still read "Add", on, with no line`);
    const first = await noted(page);
    check(same(first.sent, ["names"]) && same(first.underWay, ["names", "hosts", "explorer", "polls"]), `one add is with the store, the first; the others wait their turn in the order pressed (${JSON.stringify(first)})`);

    // ---- each ends by itself ----
    await t.answer();
    check(await read(page, { names: OPEN }), `the store answers the first: the row of Names reads "Open", and has no ring and no line`);
    check((await read(page, { hosts: ADDING, explorer: ADDING, polls: ADDING })) && same((await noted(page)).sent, ["names", "hosts"]), "the others' adds go on, each row with its line, and the next is handed to the store");
    await t.answer();
    check(await read(page, { hosts: NOT_ADDED }), `the store refuses Hosts while others are under way: its row reads "Not added", its press is "Add" again, on, and it has no line`);
    check(Boolean(await seen(t, `${row(REFUSED)} .add-not`, `"Not added" on the row of Hosts`, false)) && Boolean(await seen(t, `${row(REFUSED)} .app-add`, `"Add" beside Hosts`)), `"Not added" and the row's "Add" are in sight`);
    const said = await page.evaluate((selector) => {
        const [not, name, words] = [".add-not", ".app-words b", ".store-about"].map((part) => document.querySelector(`${selector} ${part}`)?.getBoundingClientRect());
        return not && name && words ? { after: Math.round(not.left - name.right), level: Math.round(Math.abs((not.top + not.bottom) / 2 - (name.top + name.bottom) / 2)), inside: not.left >= words.left && not.right <= words.right + 0.5 } : null;
    }, row(REFUSED));
    check(!!said && said.after >= 0 && said.level <= 3 && said.inside, `"Not added" stands after the app's name, on its line, within the room of the row's words (${JSON.stringify(said)})`);
    check((await storeShown(page)) && (await read(page, { explorer: ADDING, polls: ADDING })), "nothing is put in front of the person: the store's list stays, and the adds after it go on");
    const refused = await places(page, ["explorer", "polls"]);
    check(refused.all && movedSince(before, refused) === "none", `"Open" on the row of Names, "Not added" on that of Hosts, two adds under way: no row has moved or grown, and each row's words have the room they had (${movedSince(before, refused)})`);
    const room = Object.fromEntries(refused.rows.map((one) => [one.app, one.words]));
    check(room.explorer !== null && room.explorer === room.names && room.polls === room.names, `the words of a row whose add is under way have the room of a row that reads "Open" (${JSON.stringify({ names: room.names, explorer: room.explorer, polls: room.polls })})`);
    const off = await offMiddle(page, ["Open", "Add"]);
    check(inMiddle(off, ["Open", "Add"]) && ringRight(await ringOf(page, "explorer")), `each press has its word in its middle, "Open" or "Add", as the ring of an add under way is in the middle of its own (${JSON.stringify(off)})`);
    await t.picture("one-refused");
    await t.answer();
    await read(page, { explorer: OPEN });
    await t.answer();
    check((await read(page, { names: OPEN, explorer: OPEN, polls: OPEN, hosts: NOT_ADDED })) && (await page.evaluate(() => !document.querySelector("#store-list .add-bar, #store-list .add-ring, #store-list [aria-busy]"))), `each add ends by itself: Explorer and Polls read "Open", and no row has a line, a ring, or says it is busy`);
    check(same((await noted(page)).sent, ["names", "hosts", "explorer", "polls"]) && same((await noted(page)).refused, [REFUSED]), `the store was handed each add once, in the order pressed, and refused one (${JSON.stringify(await noted(page))})`);
    const ended = await places(page);
    check(movedSince(before, ended) === "none", `every add has ended: each row's top, its height, the room of its words and the box of its press are as before the first press (${movedSince(before, ended)})`);

    // ---- the home screen has them; and "Not added", seen and left, is said no longer ----
    await t.home();
    const icons = await order(page);
    check(["names", "explorer", "polls"].every((app) => icons.includes(app)) && !icons.includes(REFUSED), `back on the home screen: Names, Explorer and Polls are there, and Hosts is not (${icons.slice(-4).join(", ")})`);
    await t.toStore();
    check(same(await rows(page, [REFUSED]), { [REFUSED]: ADD }), `"Not added" was seen and left: back in the store's list the row of Hosts reads "Add" alone`);
};

/** AN ADD THAT IS REFUSED ALONE: the app's page in the store where the person still looks at the list; a word on the row where they do not. */
const refusedAlone = async (t, page) => {
    if (!check(await t.toStore(), "the App Store's icon opens the store's list")) return;
    const before = await places(page);
    await t.add(REFUSED);
    await read(page, { [REFUSED]: ADDING });
    await t.answer();
    check((await pageShown(page, REFUSED)) && Boolean(await seen(t, "#mock-store-page", "the name on Hosts' page in the store", false)), "refused, the only add under way, the list in front: Hosts' page in the store is shown");
    await pressOn(t, "#mock-app-back", `the way back ("Home")`);
    await homeShown(page);
    await t.toStore();
    check(same(await rows(page, [REFUSED]), { [REFUSED]: ADD }), `and its row says nothing of it: "Add" alone`);

    await t.add(REFUSED);
    await read(page, { [REFUSED]: ADDING });
    await t.home();
    await t.answer();
    check((await until(page, () => JSON.parse(document.documentElement.dataset.adds).refused.length === 2)) && (await homeShown(page)), "refused while the person is on the home screen: no page is put in front of them");
    await t.toStore();
    check(same(await rows(page, [REFUSED]), { [REFUSED]: NOT_ADDED }), `back in the store's list its row reads "Not added", and its press is "Add"`);
    const refused = await places(page);
    check(movedSince(before, refused) === "none", `no row has moved or grown for it: each row's top, its height and the room of its words are as before the first press (${movedSince(before, refused)})`);
    const described = await page.evaluate((selector) => {
        const press = document.querySelector(`${selector} .app-add`);
        const by = press?.getAttribute("aria-describedby");
        return by ? (document.getElementById(by)?.textContent ?? null) : null;
    }, row(REFUSED));
    check(described === "Not added", `"Add" there is described by those words, for whoever does not see them (${described})`);
    await t.add(REFUSED);
    check(await read(page, { [REFUSED]: ADDING }), `"Add" pressed there again: its add is under way, and "Not added" is gone`);
};

/** THE KEYBOARD: the press that was pressed keeps it, the next row's is one Tab away, and it follows its row through each draw. The sample's store answers by itself here, a second an add. */
const byKeys = async (t, page) => {
    if (!check(await t.toStore(), "the App Store's icon opens the store's list")) return;
    // (Where the keyboard is: the row's app, and the word of what has it, or what that is called where no word stands on it.)
    const on = () => page.evaluate(() => ({ app: document.activeElement?.closest("[data-store-app]")?.dataset.storeApp ?? null, reads: (document.activeElement?.textContent || document.activeElement?.getAttribute("aria-label")) ?? null }));
    // (From the way back, where the page put the keyboard: Tab by Tab, to "Add" beside Names.)
    let there = false;
    for (let n = 0; n < 80 && !there; n++) {
        await page.keyboard.press(t.tab);
        there = same(await on(), { app: "names", reads: "Add" });
    }
    if (!check(there, `Tab leads to "Add" beside Names`)) return;
    await intoSight(t, `${row("names")} .app-add`);
    await page.keyboard.press("Enter");
    check((await read(page, { names: ADDING })) && same(await on(), { app: "names", reads: "Adding Names" }), `Enter on it: its add is under way, and the keyboard is still on that press, which is called "Adding Names" (${JSON.stringify(await on())})`);
    await page.keyboard.press(t.tab);
    check(same(await on(), { app: "hosts", reads: "Add" }), `the next row's "Add" is one Tab away (${JSON.stringify(await on())})`);
    await page.keyboard.press("Enter");
    check(await read(page, { hosts: ADDING }), `Enter on it while Names' add is under way: Hosts' is under way too`);
    // (The store answers Names by itself; the list is drawn again; the keyboard is where it was.)
    check((await read(page, { names: OPEN })) && (await on()).app === "hosts", `Names is added and the list drawn again: the keyboard is still on Hosts' press (${JSON.stringify(await on())})`);
    check((await read(page, { hosts: OPEN })) && same(await on(), { app: "hosts", reads: "Open" }), `Hosts is added: the keyboard is on its "Open" (${JSON.stringify(await on())})`);
};

/** WHERE MOVEMENT IS NOT WANTED the line stands still, striped from end to end, and the ring stands still. */
const still = async (t, page) => {
    if (!check(await t.toStore(), "the App Store's icon opens the store's list")) return;
    await t.add("names");
    await read(page, { names: ADDING });
    const line = await page.evaluate(async (selector) => {
        const bar = document.querySelector(`${selector} .add-bar`);
        const part = bar?.firstElementChild;
        if (!bar || !part) return null;
        const from = part.getBoundingClientRect().left;
        let moved = false;
        for (let n = 0; n < 40 && !moved; n++) {
            await new Promise((done) => requestAnimationFrame(done));
            moved = Math.abs(part.getBoundingClientRect().left - from) > 0.5;
        }
        return { moved, running: part.getAnimations().length, wide: [Math.round(part.getBoundingClientRect().width), Math.round(bar.getBoundingClientRect().width)], striped: getComputedStyle(part).backgroundImage.includes("gradient") };
    }, row("names"));
    check(Boolean(await lineSeen(t, "names")) && !!line && !line.moved && line.running === 0, `the row of an add under way has its line, and it does not move (${JSON.stringify(line)})`);
    check(!!line && line.striped && line.wide[0] === line.wide[1], "it is striped from end to end of the row");
    const ring = await ringOf(page, "names");
    check(ringRight(ring) && ring.turns === 0, `the ring is drawn in its press as ever, and stands still (${JSON.stringify(ring)})`);
    await t.picture("still");
};

/** NO NETWORK: nothing can be added, and an add under way is still said. Then, the network back, "Reset": another account's launcher. */
const darkThenAnother = async (t, page) => {
    if (!check(await t.toStore(), "the App Store's icon opens the store's list")) return;
    await t.add("names");
    await read(page, { names: ADDING });
    await pressOn(t, "#mock-net", `the mock's "Network"`);
    check((await until(page, () => !document.querySelector(`#store-list [data-store-app="hosts"] .app-open`))) && same(await rows(page, ["names"]), { names: ADDING }), `with no network no "Add" is offered, and the row of the add under way still says so, with its ring and its line`);
    await pressOn(t, "#mock-net", `the mock's "Network"`);
    await read(page, { hosts: ADD, names: ADDING });
    await t.add("hosts");
    await read(page, { hosts: ADDING });
    await pressOn(t, "#mock-reset", `the mock's "Reset"`);
    await homeShown(page);
    await t.toStore();
    check(same(await rows(page, ["names", "hosts"]), { names: ADD, hosts: ADD }) && same((await noted(page)).underWay, []), `"Reset" makes the launcher another account's: no add of the one before is under way, and no row says anything of one`);
    await t.add("explorer");
    check((await read(page, { explorer: ADDING })) && same((await noted(page)).sent, ["explorer"]), `and that account's first add is handed to the store at once, behind nobody's (${JSON.stringify((await noted(page)).sent)})`);
};

/** WHILE THE PERSON ACTS AS ANOTHER ACCOUNT the list adds nothing itself: "View", the way to the app's page in the store. */
const inRole = async (t, page) => {
    if (!check(await t.toStore(), "the App Store's icon opens the store's list")) return;
    const ends = await rows(page, ADDABLE);
    check(ADDABLE.every((app) => same(ends[app], { ...ADD, press: "View", kind: "a" })) && (await page.evaluate(() => !document.querySelector("#store-list [data-add]"))), `acting as another account, no row has "Add": "View" stands there, a link (${JSON.stringify(ends.names)})`);
    const wide = await page.evaluate(() => {
        const of = (reads) => [...new Set([...document.querySelectorAll("#store-list .app-open")].filter((press) => press.textContent === reads).map((press) => Math.round(press.getBoundingClientRect().width * 10) / 10))];
        return { view: of("View"), open: of("Open") };
    });
    check(wide.view.length === 1 && same(wide.view, wide.open), `"View" is as wide as the "Open" of the rows of the person's own apps: the rows' presses have one width (${JSON.stringify(wide)})`);
    const off = await offMiddle(page, ["View", "Open"]);
    check(inMiddle(off, ["View", "Open"]), `and each has its word in its middle (${JSON.stringify(off)})`);
    // (How much wider a press is than its word and its own padding: of all the presses, the least.)
    const spare = await page.evaluate(() =>
        Math.min(
            ...[...document.querySelectorAll("#store-list .app-open")].map((press) => {
                const shown = [...press.childNodes].find((node) => node.nodeType === Node.TEXT_NODE);
                if (!shown) return Infinity;
                const range = document.createRange();
                range.selectNode(shown);
                const style = getComputedStyle(press);
                return press.getBoundingClientRect().width - range.getBoundingClientRect().width - ["paddingLeft", "paddingRight", "borderLeftWidth", "borderRightWidth"].reduce((sum, side) => sum + parseFloat(style[side]), 0);
            }),
        ),
    );
    check(Math.abs(spare) <= 0.5, `that width is the widest word's and its padding, no more: the words a press holds unseen stand one under the other (${Math.round(spare * 10) / 10} px to spare)`);
    await intoSight(t, `${row("names")} .app-open`);
    await pressOn(t, `${row("names")} .app-open`, `"View" beside Names`);
    check(await pageShown(page, "names"), `"View" beside Names opens Names' page in the store`);
};

/**
 * BY THE CLOCK, as the mock is shown to a person: the store answers by itself, two seconds an add (`#adds-slow-2`), and
 * where `refuses` it refuses Hosts (`#adds-refused-2`). Three rows under way, and no row moves or grows for it.
 */
const byClock = (refuses) => async (t, page) => {
    if (!check(await t.toStore(), "the App Store's icon opens the store's list")) return;
    const before = await places(page);
    for (const app of ["names", "hosts", "explorer"]) await t.add(app);
    // (Read in one look: the three adds are under way, and where the rows are.)
    const under = await places(page, ["names", "hosts", "explorer"]);
    check(under.all && movedSince(before, under) === "none", `three adds pressed in a row are under way at once, and no row has moved or grown: each row's top, its height, the room of its words and the box of its press are as before the press (${under.all ? movedSince(before, under) : "not all three were under way"})`);
    const hosts = refuses ? NOT_ADDED : OPEN;
    check((await read(page, { names: OPEN })) && (await read(page, { hosts })) && (await read(page, { explorer: OPEN })), `they end by themselves, one after another: Names "Open", Hosts "${refuses ? "Not added" : "Open"}", Explorer "Open"`);
    check(same((await noted(page)).sent, ["names", "hosts", "explorer"]), `the store was handed them one at a time, in the order pressed (${JSON.stringify((await noted(page)).sent)})`);
    const ended = await places(page);
    check(movedSince(before, ended) === "none", `and when they have ended each row's top, its height, the room of its words and the box of its press are as before the press (${movedSince(before, ended)})`);
};

/** The parts of the walk: each a person's browser of its own. */
const parts = [
    part("1280 dark, three adds", { width: 1280, height: 800, scheme: "dark", hash: "#adds-held", tag: "1280-dark" }, threeAdds),
    part("1280 light, three adds", { width: 1280, height: 800, scheme: "light", hash: "#adds-held", tag: "1280-light" }, threeAdds),
    part("390 dark, three adds", { width: 390, height: 844, scheme: "dark", hash: "#adds-held", tag: "390-dark" }, threeAdds),
    part("390 light, three adds", { width: 390, height: 844, scheme: "light", hash: "#adds-held", tag: "390-light" }, threeAdds),
    part("390 dark, refused alone", { width: 390, height: 844, scheme: "dark", hash: "#adds-held", tag: "alone" }, refusedAlone),
    part("1280 light, the keyboard", { width: 1280, height: 800, hash: "#adds-slow-1", tag: "keys" }, byKeys),
    part("1280 dark, no movement wanted", { width: 1280, height: 800, scheme: "dark", reduced: true, hash: "#adds-held", tag: "still" }, still),
    part("1280 light, no network, then another account", { width: 1280, height: 800, hash: "#adds-held", tag: "another" }, darkThenAnother),
    part("390 light, acting as another account", { width: 390, height: 844, hash: "#adds-role", tag: "role" }, inRole),
    part("1280 dark, acting as another account", { width: 1280, height: 800, scheme: "dark", hash: "#adds-role", tag: "role-1280" }, inRole),
    part("1280 light, by the clock", { width: 1280, height: 800, hash: "#adds-slow-2", tag: "clock-1280" }, byClock(false)),
    part("390 dark, by the clock, one refused", { width: 390, height: 844, scheme: "dark", hash: "#adds-refused-2", tag: "clock-390" }, byClock(true)),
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
    browser = await pw[engine].launch();
    console.log(`== ${engine} ${browser.version()}  ${address}`);
    for (const [n, one] of parts.entries()) {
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
console.log(`\n${bad ? `${bad} FAILED` : "all ok"} (${((Date.now() - from) / 1000).toFixed(1)} s)`);
process.exit(bad ? 1 : 0);
