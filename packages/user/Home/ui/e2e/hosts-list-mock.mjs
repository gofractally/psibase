// Walks Home's QUESTION ABOUT A LIST OF SERVERS AN APP WANTS TO CONTACT (src/hosts-list.tsx, on the rule of
// src/hosts-list-core.ts), on the dummy hooks (mock-dist/index.html, built by `yarn mock`), headless, as a person
// would.
//
//   node e2e/hosts-list-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]
//
// ONE ENGINE A RUN. The page is loaded from file:// (no server, no port); anything else it asks for, of anywhere, is a
// fault. What is expected of the sample (the app, the servers, who registered which) is written HERE, not read from
// the page. The states are the page's own addresses (src/hosts-list-mock.ts): #host-list, #host-list-mix,
// #host-list-one, #host-list-inside, #host-list-again, and each with -390. The address stands for the person's press
// in the app; the app's page has a press of its own, "Connect", that asks again. What the supervisor would be told to
// write, what is kept as "Don't allow", and what the app was answered, the page notes (`data-hosts`).
//
// THE HOLD AFTER AN ANSWER (src/hosts-core.ts `ANSWER_HOLD_MS`) is walked in #host-list-again: the page itself asks
// again with NO press, at once and just after the hold, and notes what the browser said of a press each time and how
// long it went on counting the press on the answer. Between the answer and the second of those asks THIS WALK DOES
// NOT TOUCH THE PAGE: a script run from here counts, to the browser, as a press.
//
// A check that fails is counted and the walk GOES ON ("== part n" is said where a part begins: the planted-fault
// runs, hosts-list-faults.mjs, read every red). WALK_STOP=1: each part ends at its first check that fails instead.
// PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is installed or downloaded).
//
// WHAT THIS CANNOT SHOW: the supervisor and the Hosts registry (the dummy answers in their place); an ask that
// comes from a real app's page in its own frame, and whose press was made there; Home's own page (main.ts), which
// holds the same rule and the same sheet by glue of its own; a real finger; real Safari (Playwright's WebKit is not
// Safari).
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { pressOn, seen, until } from "./launcher-steps.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, file = path.join(here, "..", "mock-dist", "index.html"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/hosts-list-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]");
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

/** The sample as the walk expects it, written here on its own (src/hosts-list-mock.ts). */
const APP = '@pocket-eth ("Pocket Wallet")';
const FIVE = ["ethereum-rpc.publicnode.com", "eth.drpc.org", "1rpc.io", "ethereum-beacon-api.publicnode.com", "lodestar-mainnet.chainsafe.io"];
const LONG = "mainnet.a-long-name-of-a-server.of-sixty-letters.example.org";
/** The mixed list, as the app hands it: the fourth has its line already, the fifth was kept as "Don't allow" before, and the sixth is a numbered host, which nobody is asked about. */
const MIX = ["rpc.hosting-co.example", "node.example.org:8545", LONG, "eth.already.example", "stats.refused-before.example", "10.0.0.7:8545", "rpc.hosting-co.example:8443"];
const INSIDE = ["rpc.psibase.example", "files.example.org", "eth.drpc.org", "1rpc.io"];
/** Home's own words. */
const TITLE = (servers) => `Let ${APP} contact ${servers}?`;
const NOBODY = "Nobody here vouches for it.";
const KEPT = "This is for this device and browser. You can take it back in Settings.";
const MEANS_EACH = `The app can send each server you allow anything it knows about you here. Each learns which network you came from and sees your network address. ${KEPT}`;
const MEANS_ONE = `The app can send that host anything it knows about you here. The host learns which network you came from and sees your network address. ${KEPT}`;
const NO_TICK = "No server is ticked.";
/** For this long after the sheet appears its answers take no press; and for this long after an answer no question is put. */
const HOLD_MS = 1200;
const ANSWER_HOLD_MS = 5500;
/** Home's palette (dock.css): the sheet's ground and the accent, in each scheme. */
const LOOK = { light: { ground: "rgb(255, 255, 255)", accent: "rgb(58, 75, 209)" }, dark: { ground: "rgb(21, 25, 35)", accent: "rgb(124, 140, 255)" } };
const CLEAR = "rgba(0, 0, 0, 0)";

let bad = 0;
let where = "";
class Stopped extends Error {}
const check = (ok, what) => {
    if (!ok) bad++;
    console.log(`${ok ? "ok  " : "FAIL"} ${where}: ${what}`);
    if (!ok && STOP) throw new Stopped();
    return ok;
};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

// ---- what the page shows, read as a person reads it ----
/** The sheet that is up (null: none): its question, its line for all, its rows (the host, what is known of it, its tick), what allowing means, its presses. */
const sheetNow = (page) =>
    page.evaluate(() => {
        const all = document.querySelectorAll("#hosts-ask");
        const sheet = all[0];
        if (!sheet) return null;
        const text = (selector) => sheet.querySelector(selector)?.textContent ?? null;
        return {
            sheets: all.length,
            title: text("#hosts-ask-title"),
            mark: text("header .mark"),
            outside: text("#hosts-ask-outside"),
            rows: [...sheet.querySelectorAll("#hosts-ask-rows > li")].map((row) => [row.querySelector(".hosts-host")?.textContent ?? null, row.querySelector(".hosts-known")?.textContent ?? null, row.querySelector("input")?.checked ?? null]),
            means: text("#hosts-ask-means"),
            why: text("#hosts-ask-why"),
            // (Every word of the body, in its order.)
            leaves: [...sheet.querySelectorAll("#hosts-ask-body *")].filter((node) => !node.children.length && node.textContent.trim()).map((node) => node.textContent.trim()),
            presses: [...sheet.querySelectorAll("button")].map((press) => ({ id: press.id, says: press.textContent.trim(), ground: getComputedStyle(press).backgroundColor, off: press.disabled, named: press.getAttribute("aria-label") })),
        };
    });
const ticks = async (page) => (await sheetNow(page))?.rows.map((row) => row[2]) ?? null;
/** The sheet is up, alone, and has come down (it is no longer sliding). (How many rows it has is for the checks to say.) */
const upIs = (page) => until(page, () => document.querySelectorAll("#hosts-ask").length === 1 && ["#hosts-ask > header", "#hosts-ask-body"].every((part) => document.querySelector(part).getAnimations().every((one) => one.playState === "finished")));
const gone = (page) => until(page, () => !document.getElementById("hosts-ask"));
const isUp = (page) => page.evaluate(() => Boolean(document.getElementById("hosts-ask")));
/** The two answers are drawn dim (true), whole (false). */
const dim = (page) => page.evaluate(() => ["hosts-ask-allow", "hosts-ask-deny"].every((id) => Number(getComputedStyle(document.getElementById(id)).opacity) < 0.9));
const whole = (page, ids = ["hosts-ask-allow", "hosts-ask-deny"]) => until(page, (ids) => ids.every((id) => document.getElementById(id) && getComputedStyle(document.getElementById(id)).opacity === "1"), ids);
/** What the page notes: the lines the supervisor would hold, what is kept as "Don't allow", and each ask of the app's. */
const noted = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.hosts ?? "null"));
/** What the app's own page shows it was answered, host by host, in the order it asked. */
const appSaid = (page) => page.evaluate(() => [...document.querySelectorAll("#mock-hosts-said li")].map((line) => [line.querySelector("span").textContent, line.querySelector("b").textContent]));
const answeredAs = (hosts, allowed) => hosts.map((host) => [host, allowed.includes(host) ? "allowed" : "not allowed"]);
/** Where the keyboard is: on a part of the sheet (a row by its number), under the sheet (inside the stage), or outside the stage. */
const focusWhere = (page) =>
    page.evaluate(() => {
        const at = document.activeElement;
        if (!at || at === document.body) return "nowhere";
        const sheet = at.closest("#hosts-ask");
        if (sheet) return at.matches(".hosts-row input") ? `row ${[...sheet.querySelectorAll(".hosts-row input")].indexOf(at) + 1}` : at.id || at.tagName.toLowerCase();
        return at.closest("#stage") ? `under ${at.id || at.tagName.toLowerCase()}` : "outside";
    });
const rowHost = (n) => `#hosts-ask-rows > li:nth-child(${n}) .hosts-host`;
const rowTick = (n) => `#hosts-ask-rows > li:nth-child(${n}) input`;
const lightOf = (colour) => {
    const [r, g, b] = (colour.match(/[\d.]+/g) ?? []).slice(0, 3).map(Number);
    return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
};
/** What the page says on its console, awaited WITHOUT touching the page (false: not within the time). */
const hears = (page, words, ms) =>
    page.waitForEvent("console", { predicate: (message) => message.text() === words, timeout: ms }).then(
        () => true,
        () => false,
    );

const ready = (page) => page.waitForFunction(() => document.documentElement.dataset.ready === "1", null, { timeout: 5000 });
/** A person's browser at the page, at one of its addresses. */
const open = async (browser, { width, height, scheme = "light", touch = false, reduced = false, fragment = "", tag }) => {
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: 2, hasTouch: touch, isMobile: false, reducedMotion: reduced ? "reduce" : "no-preference" });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
    // (The page is one file: anything else asked for, of anywhere, is a fault.)
    page.on("request", (request) => {
        if (request.url().split("#")[0] !== address && !request.url().startsWith("data:")) errors.push(`a request went out: ${request.url()}`);
    });
    await page.goto(`${address}${fragment}`);
    await ready(page);
    const t = {
        page,
        engine,
        check,
        errors,
        scheme,
        narrow: width <= 700,
        picture: async (name) => {
            if (shots) await page.screenshot({ path: path.join(shots, `hosts-list-${tag}-${name}.png`) });
        },
        tab: engine === "webkit" ? "Alt+Tab" : "Tab",
    };
    return { context, page, t };
};

// ---------------------------------------------------------------------------------------------------------
// WHERE THE SHEET IS, HOW IT LOOKS in the scheme the device is set to, and that nothing of it is cut or runs out.
// ---------------------------------------------------------------------------------------------------------
async function sheetLook(t) {
    const { page, check, scheme, narrow } = t;
    const head = await seen(t, "#hosts-ask > header", "the question's title bar");
    const place = await page.evaluate(() => {
        const box = (selector) => document.querySelector(selector).getBoundingClientRect();
        return { bar: box("#top").bottom, stage: box("#stage").top, head: box("#hosts-ask > header").top, inBar: Boolean(document.querySelector("#top #hosts-ask")), wide: box("#hosts-ask-body").width, window: innerWidth };
    });
    check(Boolean(head) && !place.inBar && Math.abs(place.head - place.stage) < 1 && place.head >= place.bar - 1, `the question is a sheet over the stage: its title bar hangs from the bar's lower edge, and nothing of it is in the bar (${Math.round(place.head)} at ${Math.round(place.stage)})`);
    check(narrow ? Math.abs(place.wide - place.window) < 1 : Math.abs(place.wide - 520) < 1, `the sheet is ${narrow ? "as wide as the screen" : "520 wide, in the middle"} (${Math.round(place.wide)} of ${place.window})`);
    const as = await page.evaluate(() => {
        const of = (selector) => getComputedStyle(document.querySelector(selector));
        return { ground: of("#hosts-ask-body").backgroundColor, head: of("#hosts-ask > header").backgroundColor, title: of("#hosts-ask-title").color, frame: of("#hosts-ask-rows").backgroundColor, host: of(".hosts-host").color, known: of(".hosts-known").color, means: of("#hosts-ask-means").color, allow: of("#hosts-ask-allow").backgroundColor, deny: of("#hosts-ask-deny").backgroundColor };
    });
    check(as.ground === LOOK[scheme].ground && as.head === LOOK[scheme].ground, `the sheet is in the device's scheme, ${scheme} (${as.ground})`);
    check(as.frame !== as.ground && as.frame !== CLEAR, `the rows stand in a frame with a ground of its own (${as.frame})`);
    const apart = [Math.abs(lightOf(as.head) - lightOf(as.title)), Math.abs(lightOf(as.frame) - lightOf(as.host)), Math.abs(lightOf(as.frame) - lightOf(as.known)), Math.abs(lightOf(as.ground) - lightOf(as.means))];
    check(apart[0] > 0.5 && apart[1] > 0.5 && apart[2] > 0.25 && apart[3] > 0.25, `the question and each host stand out from their ground, and the smaller lines can be read on theirs (${apart.map((one) => one.toFixed(2)).join(", ")})`);
    check(as.allow === LOOK[scheme].accent && as.deny !== as.allow, `ONE PRIMARY PRESS: "Allow" alone is filled with the accent (${as.allow}; "Don't allow" ${as.deny})`);
    const out = await page.evaluate(() => {
        const wrong = [];
        if (document.documentElement.scrollWidth > innerWidth) wrong.push(`the page scrolls sideways by ${document.documentElement.scrollWidth - innerWidth}px`);
        const body = document.querySelector("#hosts-ask-body");
        if (body.scrollWidth > body.clientWidth) wrong.push(`the sheet's body scrolls sideways by ${body.scrollWidth - body.clientWidth}px`);
        const bounds = body.getBoundingClientRect();
        const headBounds = document.querySelector("#hosts-ask > header").getBoundingClientRect();
        for (const node of document.querySelectorAll("#hosts-ask-title, #hosts-ask-x, #hosts-ask-outside, #hosts-ask-rows, .hosts-row, .hosts-row input, .hosts-host, .hosts-known, #hosts-ask-means, #hosts-ask .row .press")) {
            const box = node.getBoundingClientRect();
            const within = node.closest("header") ? headBounds : bounds;
            const name = node.id ? `#${node.id}` : `${node.className || node.tagName.toLowerCase()} "${node.textContent.slice(0, 24)}"`;
            if (!box.width || !box.height) wrong.push(`${name} is not drawn`);
            if (box.left < within.left - 0.5 || box.right > within.right + 0.5) wrong.push(`${name} runs out of the sheet sideways`);
            if (box.left < -0.5 || box.right > innerWidth + 0.5 || box.bottom > innerHeight + 0.5) wrong.push(`${name} runs out of the window`);
            // (A host is never cut: it wraps, and nothing of it is hidden.)
            if (node.matches(".hosts-host, .hosts-known, #hosts-ask-title") && node.scrollWidth > node.clientWidth + 1 && getComputedStyle(node).display !== "inline") wrong.push(`${name} is cut`);
        }
        return wrong;
    });
    check(out.length === 0, `nothing of the sheet is cut, runs out of it or out of the window: the question, every host whole, what is known of each, the presses ${out.join(" | ")}`);
    if (narrow) {
        const sizes = await page.evaluate(() => {
            const tall = (selector) => [...document.querySelectorAll(selector)].map((node) => Math.round(node.getBoundingClientRect().height));
            return { rows: Math.min(...tall(".hosts-row")), presses: Math.min(...tall("#hosts-ask .row .press")), x: Math.min(...tall("#hosts-ask-x")), tick: Math.min(...tall(".hosts-row input")), host: parseFloat(getComputedStyle(document.querySelector(".hosts-host")).fontSize) };
        });
        check(sizes.rows >= 44 && sizes.presses >= 44 && sizes.x >= 44 && sizes.tick >= 22 && sizes.host >= 16, `on a narrow screen a finger finds each: a row, a press and the × are 44 tall at the least, a tick 22, a host in letters of 16 or more (${JSON.stringify(sizes)})`);
    }
    await t.picture(`sheet-${scheme}`);
}

// ---------------------------------------------------------------------------------------------------------
// FIVE SERVERS NOBODY HERE REGISTERED (1280, a mouse and a keyboard): the words, the ticks, "Allow".
// ---------------------------------------------------------------------------------------------------------
async function five(t) {
    const { page, check } = t;
    await upIs(page);
    check((await focusWhere(page)) === "header", `when the sheet comes the keyboard is on its title bar, not on a tick or an answer (${await focusWhere(page)})`);
    // ---- for a moment the answers take no press ----
    check(await dim(page), "for a moment after the sheet comes up its two answers are drawn dim");
    await pressOn(t, "#hosts-ask-allow", `"Allow", still dim`);
    let note = await noted(page);
    check((await isUp(page)) && note.lines.length === 0 && note.refused.length === 0 && note.asks[0].said === undefined, `pressed in that moment, "Allow" is not taken: the sheet stays, and nothing is written or kept (${JSON.stringify([note.lines, note.refused])})`);

    // ---- what it says ----
    let now = await sheetNow(page);
    check(now.sheets === 1 && now.title === TITLE("these servers") && now.mark === "P", `the title bar is the question itself, the app by its account first, beside the app's mark (${now.title})`);
    check(now.outside === "They are outside Psibase.", `one line for all the rows: they are outside the network, by its name (${now.outside})`);
    check(same(now.rows, FIVE.map((host) => [host, NOBODY, true])), `A ROW FOR EACH HOST, in the order the app asked: the host exactly as it will be requested, under it what the network knows of it, and its tick, on (${now.rows.map((row) => row[0]).join(", ")})`);
    check(now.means === MEANS_EACH, `what allowing means, for each server allowed, and that it is taken back in Settings (${now.means})`);
    check(same(now.leaves, [now.outside, ...FIVE.flatMap((host) => [host, NOBODY]), MEANS_EACH, "Allow", "Don't allow"]), `the body says that and nothing more, in this order: the line for all, the rows, what allowing means, the two answers (${now.leaves.length} pieces)`);
    check(same(now.presses.map((press) => [press.says, press.off]), [["×", false], ["Allow", false], ["Don't allow", false]]) && now.presses[0].named === "Close" && now.why === null, `two answers, "Allow" and "Don't allow", both on, no reason beside them; and the ×, named "Close" (${JSON.stringify(now.presses.map((press) => press.says))})`);
    await sheetLook(t);

    // ---- the keyboard: from the title bar Tab walks the ×, the rows and the answers, and never what is under the sheet ----
    await page.focus("#hosts-ask > header");
    const stops = [];
    for (let n = 0; n < 10; n++) {
        await page.keyboard.press(t.tab);
        stops.push(await focusWhere(page));
    }
    check(same(stops.slice(0, 8), ["hosts-ask-x", "row 1", "row 2", "row 3", "row 4", "row 5", "hosts-ask-allow", "hosts-ask-deny"]) && !stops.some((stop) => stop.startsWith("under")), `from the title bar Tab goes over the ×, each row's tick and the two answers, and never to what is under the sheet (${stops.join(", ")})`);

    // ---- the ticks: a press anywhere on a row, or Space on its tick ----
    await pressOn(t, rowHost(3), "the third row's host");
    await pressOn(t, rowTick(5), "the fifth row's tick");
    check(same(await ticks(page), [true, true, false, true, false]), `a press on a row's host, or on its tick, takes the tick off that row alone (${JSON.stringify(await ticks(page))})`);
    await page.focus(rowTick(1));
    await page.keyboard.press("Space");
    const spaced = await ticks(page);
    await page.keyboard.press("Space");
    check(same(spaced, [false, true, false, true, false]) && same(await ticks(page), [true, true, false, true, false]), `Space on a row's tick takes it off, and Space again puts it back (${JSON.stringify(spaced)})`);

    // ---- no row ticked: "Allow" is off, and says why ----
    for (const n of [1, 2, 4]) await pressOn(t, rowHost(n), `row ${n}'s host`);
    await whole(page, ["hosts-ask-deny"]);
    now = await sheetNow(page);
    const off = await page.evaluate(() => ({ dim: Number(getComputedStyle(document.getElementById("hosts-ask-allow")).opacity), told: document.getElementById("hosts-ask-allow").getAttribute("aria-describedby"), role: document.getElementById("hosts-ask-why")?.getAttribute("role") ?? null }));
    check(same(now.rows.map((row) => row[2]), [false, false, false, false, false]) && now.presses[1].off && off.dim < 0.6 && !now.presses[2].off, `WITH NO ROW TICKED "Allow" is off and drawn so, and "Don't allow" stays on (opacity ${off.dim})`);
    check(now.why === NO_TICK && off.told === "hosts-ask-why" && off.role === "status" && Boolean(await seen(t, "#hosts-ask-why", "the reason", false)), `and the reason is said beside it, in sight (${now.why})`);
    await pressOn(t, "#hosts-ask-allow", `"Allow", off`);
    await page.focus("#hosts-ask > header");
    await page.keyboard.press("Enter");
    note = await noted(page);
    check((await isUp(page)) && note.lines.length === 0 && note.refused.length === 0 && note.asks[0].said === undefined, `a press on it, or Enter, does nothing then: the sheet stays, and no row is kept as "Don't allow" (${JSON.stringify([note.lines, note.refused])})`);
    await t.picture("none-ticked");

    // ---- two rows ticked again: "Allow" ----
    await pressOn(t, rowHost(1), "the first row's host");
    await pressOn(t, rowHost(3), "the third row's host");
    now = await sheetNow(page);
    check(now.why === null && !now.presses[1].off && (await whole(page)), `a row ticked again: "Allow" is on, drawn whole, and the reason is gone (${JSON.stringify(now.rows.map((row) => row[2]))})`);
    await pressOn(t, "#hosts-ask-allow", `"Allow"`);
    const went = await gone(page);
    await until(page, () => Boolean(document.getElementById("mock-hosts-said")));
    note = await noted(page);
    check(went && same(note.lines, [FIVE[0], FIVE[2]]), `"Allow": the sheet goes, and EVERY TICKED HOST IS WRITTEN, each as a line of its own, and no other (${JSON.stringify(note.lines)})`);
    check(same(note.refused, [FIVE[1], FIVE[3], FIVE[4]]), `and EVERY HOST NOT TICKED IS KEPT AS "Don't allow", for exactly that host (${JSON.stringify(note.refused)})`);
    const said = await appSaid(page);
    check(same(said, answeredAs(FIVE, [FIVE[0], FIVE[2]])) && same(note.asks[0].allowed, [true, false, true, false, false]), `the app is answered for each host IN THE ORDER IT ASKED: yes for the two, no for the three (${JSON.stringify(note.asks[0].allowed)})`);
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// A MIXED LIST (1280, dark, the keyboard alone): a host that has its line and one kept as "Don't allow" are no rows.
// ---------------------------------------------------------------------------------------------------------
async function mixed(t) {
    const { page, check } = t;
    await upIs(page);
    // ---- Enter is the primary action, and is held as a press is ----
    await page.keyboard.press("Enter");
    let note = await noted(page);
    check((await isUp(page)) && same(note.lines, [MIX[3]]) && same(note.refused, [MIX[4]]), `Enter in the moment the answers take no press is not taken either: the sheet stays (${JSON.stringify([note.lines, note.refused])})`);
    let now = await sheetNow(page);
    const rows = [
        [MIX[0], "Registered as a host by hosting-co1.", true],
        [MIX[1], NOBODY, true],
        [LONG, NOBODY, true],
        [MIX[6], "rpc.hosting-co.example is registered as a host by hosting-co1.", true],
    ];
    check(same(now.rows, rows), `the rows: a name registered here says by whom; a port of such a name says the NAME is registered; the others that nobody vouches (${now.rows.map((row) => row[1]).join(" / ")})`);
    check(!now.rows.some((row) => [MIX[3], MIX[4], MIX[5]].includes(row[0])) && now.rows.length === 4, `A HOST THAT HAS ITS LINE ALREADY IS NOT ASKED ABOUT AGAIN, nor one kept as "Don't allow", nor a numbered host, which nobody is asked about: four rows of the seven hosts (${now.rows.map((row) => row[0]).join(", ")})`);
    check(now.outside === "They are outside Psibase." && now.title === TITLE("these servers"), `all four are outside the network: the one line says so (${now.outside})`);
    await sheetLook(t);
    await whole(page);
    await page.keyboard.press(t.tab);
    await page.keyboard.press(t.tab);
    const at = await focusWhere(page);
    await page.keyboard.press("Space");
    await page.keyboard.press(t.tab);
    await page.keyboard.press("Enter");
    const went = await gone(page);
    await until(page, () => Boolean(document.getElementById("mock-hosts-said")));
    note = await noted(page);
    check(at === "row 1" && went && same(note.lines, [MIX[3], MIX[1], LONG, MIX[6]]) && same(note.refused, [MIX[4], MIX[0]]), `by the keyboard alone: Tab to the first row, Space takes its tick off, and Enter on the next row is "Allow": the three ticked are written, a port with its host; the first is kept as "Don't allow" (${JSON.stringify([at, note.lines, note.refused])})`);
    check(same(await appSaid(page), answeredAs(MIX, [MIX[1], LONG, MIX[3], MIX[6]])), `the app is answered for all seven in the order it asked: the host that had its line yes, the one refused before and the numbered host no (${JSON.stringify(note.asks[0].allowed)})`);
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// ONE SERVER (1280): the words for one, and "Don't allow".
// ---------------------------------------------------------------------------------------------------------
async function one(t) {
    const { page, check } = t;
    await upIs(page);
    await pressOn(t, "#hosts-ask-deny", `"Don't allow", still dim`);
    let note = await noted(page);
    check((await isUp(page)) && note.refused.length === 0, `"Don't allow" pressed in the moment the answers take no press is not taken (${JSON.stringify(note.refused)})`);
    const now = await sheetNow(page);
    check(now.title === TITLE("this server") && now.outside === "It is outside Psibase." && same(now.rows, [["node.example.org:8545", NOBODY, true]]) && now.means === MEANS_ONE, `a list of one is asked about as one: "this server", "It is", and what allowing means as the question about one host says it (${now.title} ${now.outside})`);
    await whole(page);
    await pressOn(t, "#hosts-ask-deny", `"Don't allow"`);
    const went = await gone(page);
    await until(page, () => Boolean(document.getElementById("mock-hosts-said")));
    note = await noted(page);
    check(went && same(note.lines, []) && same(note.refused, ["node.example.org:8545"]) && same(await appSaid(page), [["node.example.org:8545", "not allowed"]]), `"Don't allow": the sheet goes, nothing is written, the host is kept as "Don't allow" with its port, and the app is answered no (${JSON.stringify([note.lines, note.refused])})`);
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// 390 WIDE, the mixed list with its name of 60 characters: nothing cut; and the × keeps nothing.
// ---------------------------------------------------------------------------------------------------------
async function narrowMixed(t) {
    const { page, check } = t;
    await upIs(page);
    await sheetLook(t);
    await pressOn(t, rowHost(2), "the second row's host");
    check(same(await ticks(page), [true, false, true, true]), `a finger on a row takes its tick off (${JSON.stringify(await ticks(page))})`);
    await pressOn(t, "#hosts-ask-x", "the ×");
    const went = await gone(page);
    await until(page, () => Boolean(document.getElementById("mock-hosts-said")));
    const note = await noted(page);
    check(went && same(note.lines, [MIX[3]]) && same(note.refused, [MIX[4]]), `THE × CLOSES THE SHEET AND KEEPS NOTHING: no line is written and no row is kept as "Don't allow", the row whose tick was off neither (${JSON.stringify([note.lines, note.refused])})`);
    check(same(await appSaid(page), answeredAs(MIX, [MIX[3]])), `the app is answered no for every row, and yes only for the host that had its line (${JSON.stringify(note.asks[0].allowed)})`);
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// 390 WIDE, a list that mixes a host of the network's own with servers outside it, one the person's own host.
// ---------------------------------------------------------------------------------------------------------
async function narrowInside(t) {
    const { page, check } = t;
    await upIs(page);
    const now = await sheetNow(page);
    const rows = [
        [INSIDE[0], "Registered as a host by hosting-co1.", true],
        [INSIDE[1], "Outside Psibase. To keep and read your files there. Registered as a host by my-own-host7.", true],
        [INSIDE[2], `Outside Psibase. ${NOBODY}`, true],
        [INSIDE[3], `Outside Psibase. ${NOBODY}`, true],
    ];
    check(now.outside === null && same(now.rows, rows), `A MIXED LIST HAS NO LINE FOR ALL: each row outside the network says so itself, the row of the network's own does not; the person's own host says what it is for (${now.rows.map((row) => row[1]).join(" / ")})`);
    await sheetLook(t);
    await whole(page);
    await pressOn(t, rowTick(3), "the third row's tick");
    await pressOn(t, "#hosts-ask-allow", `"Allow"`);
    const went = await gone(page);
    await until(page, () => Boolean(document.getElementById("mock-hosts-said")));
    const note = await noted(page);
    check(went && same(note.lines, [INSIDE[0], `x-files.${INSIDE[1]}`, INSIDE[3]]) && same(note.refused, [INSIDE[2]]), `"Allow": the three ticked are written, the person's own host as the address its files are kept at; the one not ticked is kept as "Don't allow" (${JSON.stringify([note.lines, note.refused])})`);
    check(same(await appSaid(page), answeredAs(INSIDE, [INSIDE[0], INSIDE[1], INSIDE[3]])), `and the app is answered in its own order, by the hosts as it named them (${JSON.stringify(note.asks[0].allowed)})`);
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// ESCAPE (1280): at any moment, and NOTHING IS KEPT. And a press in the app just after: no question.
// ---------------------------------------------------------------------------------------------------------
async function escape(t) {
    const { page, check } = t;
    await upIs(page);
    await pressOn(t, rowHost(2), "the second row's host");
    const held = await dim(page);
    await page.keyboard.press("Escape");
    const went = await gone(page);
    await until(page, () => Boolean(document.getElementById("mock-hosts-said")));
    let note = await noted(page);
    check(went && same(note.lines, []) && same(note.refused, []) && note.asks[0].said === "close", `ESCAPE CLOSES THE SHEET AND KEEPS NOTHING, also in the moment the answers take no press: no line, and no row kept as "Don't allow" (the answers were ${held ? "dim" : "whole"}; ${JSON.stringify([note.lines, note.refused])})`);
    check(same(await appSaid(page), answeredAs(FIVE, [])), `the app is answered no for every row (${JSON.stringify(note.asks[0].allowed)})`);
    // ---- the app asks again on a press the person makes at once: in the hold after an answer no question is put ----
    await pressOn(t, "#mock-hosts-connect", `the app's "Connect"`);
    await until(page, () => JSON.parse(document.documentElement.dataset.hosts).asks[1]?.came !== undefined);
    note = await noted(page);
    const again = note.asks[1] ?? {};
    check(again.how === "press" && again.pressed === true && again.after < ANSWER_HOLD_MS && again.came === "answered" && again.rows === undefined && !(await isUp(page)) && same(again.allowed, [false, false, false, false, false]), `A PRESS IN THE APP JUST AFTER AN ANSWER PUTS NO QUESTION: asked inside the hold on a press the browser counted, the app is answered no for each and no sheet comes (${again.after} ms after Escape; ${JSON.stringify({ pressed: again.pressed, came: again.came, rows: again.rows })})`);
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// THE HOLD AFTER AN ANSWER (1280): the app asks again with no press, at once and just after the hold; then on a
// real press. Between the answer and the second ask the walk does not touch the page.
// ---------------------------------------------------------------------------------------------------------
async function askedAgain(t) {
    const { page, check } = t;
    await upIs(page);
    const first = hears(page, "mock: asked again 2", 3000);
    const second = hears(page, "mock: asked again 3", ANSWER_HOLD_MS + 3000);
    await pressOn(t, "#hosts-ask-x", "the ×");
    const heard = [await first, await second];
    let note = await noted(page);
    const [, soon, late] = note.asks;
    check(heard[0] && soon?.how === "again" && soon.pressed === true && soon.after < ANSWER_HOLD_MS && soon.came === "answered" && soon.rows === undefined && same(soon.allowed, [false, false, false, false, false]), `the app asks again by itself at once after the answer, while the browser still counts the press on the × as a press: NO SHEET, and it is answered no for each (${soon?.after} ms after; ${JSON.stringify({ pressed: soon?.pressed, came: soon?.came, rows: soon?.rows })})`);
    check(heard[1] && late?.how === "again" && late.after >= ANSWER_HOLD_MS && late.pressed === false && late.came === "answered" && late.rows === undefined && !note.up && !(await isUp(page)), `and again just after the hold, with no new press: NO SHEET, for the browser no longer counts the press on the × (asked ${late?.after} ms after the answer; this browser stopped counting the press ${note.activeFor} ms after it; the hold is ${ANSWER_HOLD_MS} ms; ${JSON.stringify({ pressed: late?.pressed, came: late?.came, rows: late?.rows })})`);
    check(same(note.lines, []) && same(note.refused, []), `the × kept nothing (${JSON.stringify([note.lines, note.refused])})`);

    // ---- a real press, after the hold: the question is put ----
    await pressOn(t, "#mock-hosts-connect", `the app's "Connect"`);
    const back = await upIs(page);
    note = await noted(page);
    const asked = note.asks[3] ?? {};
    check(back && asked.how === "press" && asked.pressed === true && asked.after >= ANSWER_HOLD_MS && asked.rows === 5 && same(await ticks(page), [true, true, true, true, true]), `ON A NEW PRESS AFTER THE HOLD the question is put: the sheet, its five rows, every tick on anew (${asked.after} ms after the answer)`);

    // ---- "Allow" for four; the app asks again at once: the hosts that have their line are answered by it, in the hold too ----
    await pressOn(t, rowHost(2), "the second row's host");
    await whole(page);
    const third = hears(page, "mock: asked again 5", 3000);
    await pressOn(t, "#hosts-ask-allow", `"Allow"`);
    const heardThird = await third;
    note = await noted(page);
    const after = note.asks[4] ?? {};
    check(heardThird && after.how === "again" && after.after < ANSWER_HOLD_MS && after.came === "answered" && after.rows === undefined && same(after.allowed, [true, false, true, true, true]) && !(await isUp(page)), `IN THE HOLD A HOST THAT HAS ITS LINE IS STILL ANSWERED YES: asked again at once after "Allow", the app hears yes for the four and no for the one, and no sheet comes (${after.after} ms after; ${JSON.stringify(after.allowed)})`);
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// THE SAME STATE IN A FRAME 390 WIDE (the page's -390 addresses, for whoever looks at the mock on a desk).
// ---------------------------------------------------------------------------------------------------------
async function framed(t) {
    const { page, check } = t;
    const frame = await page.waitForSelector("#mock-phone iframe", { timeout: 5000 }).then((node) => node.contentFrame(), () => null);
    const inside = frame
        ? await frame
              .waitForFunction(() => document.documentElement.dataset.ready === "1" && Boolean(document.getElementById("hosts-ask-title")), null, { timeout: 5000 })
              .then(() => frame.evaluate(() => ({ wide: innerWidth, narrow: document.body.dataset.width, title: document.getElementById("hosts-ask-title").textContent, rows: document.querySelectorAll("#hosts-ask-rows > li").length })), () => null)
        : null;
    check(same(inside, { wide: 390, narrow: "narrow", title: TITLE("this server"), rows: 1 }), `the address with -390 shows the same state in a frame 390 wide: the question about the one server, drawn as on a narrow screen (${JSON.stringify(inside)})`);
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

/** The parts of the walk: each a person's browser of its own. */
const part = (name, size, does) => async (browser) => {
    where = `${engine} ${name}`;
    const { context, t } = await open(browser, size);
    try {
        await does(t);
    } finally {
        await context.close();
    }
};
const parts = [
    part("1280, five servers", { width: 1280, height: 900, fragment: "#host-list", tag: "1280-five" }, five),
    part("1280 dark, a mixed list by the keyboard", { width: 1280, height: 900, scheme: "dark", fragment: "#host-list-mix", tag: "1280-mix" }, mixed),
    part("1280, one server", { width: 1280, height: 900, fragment: "#host-list-one", tag: "1280-one" }, one),
    part("390 dark, a mixed list", { width: 390, height: 844, scheme: "dark", touch: true, fragment: "#host-list-mix", tag: "390-mix" }, narrowMixed),
    part("390, the network's own among them", { width: 390, height: 844, touch: true, fragment: "#host-list-inside", tag: "390-inside" }, narrowInside),
    part("1280, Escape", { width: 1280, height: 900, fragment: "#host-list", tag: "1280-escape" }, escape),
    part("1280, asked again", { width: 1280, height: 900, fragment: "#host-list-again", tag: "1280-again" }, askedAgain),
    part("1280, a frame 390 wide", { width: 1280, height: 900, fragment: "#host-list-one-390", tag: "1280-framed" }, framed),
    part("1280, motion reduced", { width: 1280, height: 900, reduced: true, fragment: "#host-list", tag: "calm" }, async (t) => {
        await upIs(t.page);
        const slides = await t.page.evaluate(() => ["#hosts-ask > header", "#hosts-ask-body"].map((selector) => getComputedStyle(document.querySelector(selector)).animationName));
        check(same(slides, ["none", "none"]), `on a device set to reduce motion the sheet does not slide down (${slides.join(", ")})`);
        check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
    }),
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
    for (const [n, walked] of parts.entries()) {
        console.log(`== part ${n + 1}`);
        try {
            await walked(browser);
        } catch (error) {
            if (error instanceof Stopped) continue;
            check(false, `the walk could not go on: ${String(error?.stack ?? error).split("\n").slice(0, 3).join(" | ")}`);
        }
    }
} finally {
    clearTimeout(tooLong);
    await browser?.close().catch(() => {});
}
console.log(`\n${bad ? `${bad} FAILED` : "all ok"} (${((Date.now() - from) / 1000).toFixed(1)} s)`);
process.exit(bad ? 1 : 0);
