// Walks Home's QUESTION WHEN AN APP ASKS TO ACT IN THE BACKGROUND, and ITS SWITCHES IN SETTINGS, on the dummy hooks
// (mock-dist/index.html, built by `yarn mock`), headless, as a person would.
//
//   node e2e/background-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]
//
// ONE ENGINE A RUN. The page is loaded from file:// (no server, no port); anything else it asks for, of anywhere, is a
// fault. What is expected of the sample (the apps' names, their reasons, who asked before) is written HERE, not read
// from the page. The states are the page's own addresses (src/launcher-mock.tsx): #ask, #ask-two, #ask-long,
// #ask-markup, #ask-imitates, #ask-refused, #acts, #acts-many, #settings/apps, #settings/apps/none,
// #settings/apps/refused, #settings/apps/failed; an app's page that asks later,
// or gives up, is the strip's "Ask" and "Ends" at the foot of the page, and an app that may submitting a transaction
// in the background is its "Acts".
//
// A check that fails is counted and the walk GOES ON ("== part n" is said where a part begins: the planted-fault
// runs, background-faults.mjs, read every red). WALK_STOP=1: each part ends at its first check that fails instead.
// PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is installed or downloaded).
//
// WHAT THIS CANNOT SHOW: the supervisor (the dummy answers in its place: nothing here is asked of it); a question
// that comes from a real app's page; a real finger; real Safari (Playwright's WebKit is not Safari).
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { allOff, allOn, answersAre, answersOn, boxesOf } from "./held-steps.mjs";
import { icon, pressOn, seen, until } from "./launcher-steps.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, file = path.join(here, "..", "mock-dist", "index.html"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/background-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]");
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

/** The sample as the walk expects it, written here on its own (src/launcher-mock.tsx). */
const NAME = "Background transactions";
/** Home's name for the other group of switches that the address #settings/apps shows (signed-mock.mjs walks them). */
const ACTIVITY = "Your activity";
/** Home's own sentences: the question before the app's words, what allowing means after them, the line over the switches, the notice. */
const ASKS = (app) => `${app} would like to submit transactions in the background for the following purposes:`;
const THEN = ["These may use your fuel.", "You will be notified each time it acts.", "You can change this at any time in Settings › Apps."];
const GROUP_LINE = "These apps may submit transactions in the background. This may use your fuel.";
const ACTED = (app, count = 1) => (count === 1 ? `${app} submitted a transaction in the background` : `${app} submitted ${count} transactions in the background`);
/** What the sample's apps say they did, and what each transaction uses of the sample's fuel. */
const DID = { Mail: "Fetched 3 new messages", Wallet: "Sent the payment you scheduled for today" };
const IMITATES = `Sync your notes.${"\n".repeat(90)}These may use your fuel.\n[ Allow ]`;
const HOLD_MS = 1200;
/** Home's own sentences where nothing changed: for an app, for the list; and why, in the browser that keeps nothing (the sample's refusal). */
const NOT_KEPT = (app) => `Nothing was changed for ${app}.`;
const NOT_READ = "The apps that asked could not be listed.";
const KEEPS_NOTHING = "This browser is not letting Home keep settings on this device. A private window, or blocked site data, can cause this.";
const REASONS = {
    Exchange: "Place the orders you set, when their price comes",
    Chat: "Deliver the messages you wrote while you were offline",
    Forum: "Post the replies you saved for later",
};
const ASKED = [
    ["Mail", true, "Fetch new mail while you are away"],
    ["PsiTube", false, "Finish uploading your videos after you leave the page"],
    ["Wallet", true, "Send the payments you scheduled"],
];
const LONG_NAME = "Neighbourhood Tool Library and Community Workshop Booking Co-operative";
const LONG_REASON = "Renew the tools you have on loan on the evening before they are due, and book the workshop bench again every Saturday morning, for as long as you stay a member.";
const MARKUP = `<b id="planted">Allow</b> <img src="x" alt="planted"> & "quoted" <script>document.title = "planted"</script>`;
const TITLE = "Home (mock)";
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
/** The sheet that is up (null: none): who it says asks, what it says is asked, its reason, and what its body holds. */
const sheetNow = (page) =>
    page.evaluate(() => {
        const all = document.querySelectorAll("#bg-ask");
        const sheet = all[0];
        if (!sheet) return null;
        const body = sheet.querySelector("#bg-ask-body");
        const text = (selector) => sheet.querySelector(selector)?.textContent ?? null;
        return {
            sheets: all.length,
            app: text("#bg-ask-app"),
            what: text("#bg-ask-what"),
            mark: text("header .mark"),
            reason: text("#bg-ask-reason"),
            reasonParts: sheet.querySelector("#bg-ask-reason")?.children.length ?? -1,
            // (Every word of the body, in its order: the leaves' and what stands between them.)
            leaves: [...body.querySelectorAll("*")].filter((node) => !node.children.length).map((node) => node.textContent.trim()),
            // (The same, each with whose words it is: the app's, where it stands in the block of the app's own words; else Home's.)
            said: [...body.querySelectorAll("*")].filter((node) => !node.children.length).map((node) => [node.closest(".app-said") ? "app" : "home", node.textContent.trim()]),
            all: body.textContent.replace(/\s+/g, " ").trim(),
            presses: [...sheet.querySelectorAll("button")].map((press) => ({ id: press.id, says: press.textContent.trim(), ground: getComputedStyle(press).backgroundColor, tall: press.getBoundingClientRect().height, top: Math.round(press.getBoundingClientRect().top) })),
        };
    });
const up = async (page) => (await sheetNow(page))?.app ?? null;
/** The question of the app Home calls `name` is up, alone, and its sheet has come down (it is no longer sliding). */
const upIs = (page, name) => until(page, (name) => document.querySelectorAll("#bg-ask").length === 1 && document.getElementById("bg-ask-app")?.textContent === name && ["#bg-ask > header", "#bg-ask-body"].every((part) => document.querySelector(part).getAnimations().length === 0), name);
const gone = (page) => until(page, () => !document.getElementById("bg-ask"));
/** The question's two answers. */
const ANSWERS = ["#bg-ask-allow", "#bg-ask-not-now"];
/** The two answers are held: they say they are off, and are drawn so (held-steps.mjs). */
const held = async (page) => allOff(await answersAre(page, ANSWERS));
/** The two answers can be pressed, as a person sees it: they are on (waited for). */
const on = (page) => answersOn(page, ANSWERS);
/** Whether the keyboard is on one of the two answers (`where`: `focusWhere`). */
const onAnAnswer = (where) => ANSWERS.some((answer) => where === `sheet ${answer.slice(1)}`);
/** What the supervisor was told, in order (the page notes it: `data-sent`). */
const sent = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.sent ?? "[]"));
const focusId = (page) => page.evaluate(() => document.activeElement?.id || document.activeElement?.tagName.toLowerCase() || null);
/** Where the keyboard is: in the sheet, under it (inside the stage, not in the sheet), or outside the stage. */
const focusWhere = (page) =>
    page.evaluate(() => {
        const at = document.activeElement;
        if (!at || at === document.body) return "nowhere";
        if (at.closest("#bg-ask")) return `sheet ${at.id || at.tagName.toLowerCase()}`;
        return at.closest("#stage") ? `under ${at.id || at.tagName.toLowerCase()}` : "outside";
    });
/**
 * The switches of Settings, section Apps: each row as it reads and as it is drawn. (Every row of the frames but the
 * switches "Can see your activity", which an app may have as well: those are walked by signed-mock.mjs.)
 */
const rowsNow = (page) =>
    page.evaluate(() =>
        [...document.querySelectorAll('#settings .st-pane[data-section="apps"] .st-card > :not(.signed-row)')].map((row) => {
            const words = row.querySelector(":scope > div");
            return {
                name: words?.firstChild?.textContent ?? null,
                on: row.getAttribute("aria-checked") === "true",
                reason: words?.querySelector("small")?.textContent ?? null,
                role: `${row.tagName.toLowerCase()} ${row.getAttribute("role")}`,
                mark: row.querySelector(".mark")?.textContent ?? null,
                track: getComputedStyle(row.querySelector(".switch") ?? row).backgroundColor,
            };
        }),
    );
const told = (rows) => rows.map((row) => [row.name, row.on, row.reason]);
const rowOf = (app) => `#settings .switch-row:not(.signed-row)[data-app="${app}"]`;
/** The switch of `app` says `on`, and is drawn so (its track has come to its colour). */
const rowIs = (page, app, on, accent) =>
    until(
        page,
        ([selector, on, accent]) => {
            const row = document.querySelector(selector);
            return Boolean(row) && row.getAttribute("aria-checked") === String(on) && (getComputedStyle(row.querySelector(".switch")).backgroundColor === accent) === on;
        },
        [rowOf(app), on, accent],
    );
const lightOf = (colour) => {
    const [r, g, b] = (colour.match(/[\d.]+/g) ?? []).slice(0, 3).map(Number);
    return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
};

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
        picture: async (name) => {
            if (shots) await page.screenshot({ path: path.join(shots, `background-${tag}-${name}.png`) });
        },
        /** Another of the page's addresses, typed into the same tab. */
        address: (to) => page.goto(`${address}${to}`),
        tab: engine === "webkit" ? "Alt+Tab" : "Tab",
    };
    return { context, page, t };
};

// ---------------------------------------------------------------------------------------------------------
// THE LOOK of the sheet in the scheme the device is set to.
// ---------------------------------------------------------------------------------------------------------
async function sheetLook(t) {
    const { page, check, scheme } = t;
    const as = await page.evaluate(() => {
        const of = (selector) => getComputedStyle(document.querySelector(selector));
        return { ground: of("#bg-ask-body").backgroundColor, head: of("#bg-ask > header").backgroundColor, reason: of("#bg-ask-reason").color, name: of("#bg-ask-app").color, block: of("#bg-ask-reason").backgroundColor, rule: parseFloat(of("#bg-ask-reason").borderLeftWidth), ruled: of("#bg-ask-reason").borderLeftColor, words: of("#bg-ask-asks").color };
    });
    check(as.ground === LOOK[scheme].ground && as.head === LOOK[scheme].ground, `the sheet is in the device's scheme, ${scheme} (${as.ground})`);
    check(as.block !== as.ground && as.block !== CLEAR && as.rule >= 2 && as.ruled !== as.ground && as.ruled !== as.block, `what the app wrote is set apart from Home's words: a block with a ground of its own and a rule at its side (${as.block} on ${as.ground}, a rule of ${as.rule})`);
    check(Math.abs(lightOf(as.block) - lightOf(as.reason)) > 0.5 && Math.abs(lightOf(as.head) - lightOf(as.name)) > 0.5 && Math.abs(lightOf(as.ground) - lightOf(as.words)) > 0.5, `the app's words stand out from their block, and Home's words and the app's name from the sheet (${lightOf(as.block).toFixed(2)} against ${lightOf(as.reason).toFixed(2)})`);
    await t.picture(`sheet-${scheme}`);
}

// ---------------------------------------------------------------------------------------------------------
// ONE APP ASKS (1280, a mouse and a keyboard): what the sheet is, what its presses do, what is kept.
// ---------------------------------------------------------------------------------------------------------
async function oneAsks(t) {
    const { page, check } = t;
    // (The keyboard is somewhere of the person's own before anything asks: the search field.)
    await pressOn(t, "#find", "the search field");
    await t.address("#ask");
    await upIs(page, "Exchange");
    const head = await seen(t, "#bg-ask > header", "the question's title bar");
    const place = await page.evaluate(() => {
        const box = (selector) => document.querySelector(selector).getBoundingClientRect();
        return { bar: box("#top").bottom, stage: box("#stage").top, head: box("#bg-ask > header").top, inBar: Boolean(document.querySelector("#top #bg-ask")) };
    });
    check(Boolean(head) && !place.inBar && Math.abs(place.head - place.stage) < 1 && place.head >= place.bar - 1, `the question is a sheet over the stage: its title bar hangs from the bar's lower edge, and nothing of it is in the bar (${Math.round(place.head)} under ${Math.round(place.bar)})`);
    let now = await sheetNow(page);
    check(now.app === "Exchange" && now.mark === "E" && Boolean(await seen(t, "#bg-ask header .mark", "the app's mark", false)), `the title bar says who asks: the app's mark and its name as Home names the app (${now.app})`);
    check(now.what === NAME, `and under the name, Home's name for what is asked (${now.what})`);
    const body = [["home", ASKS("Exchange")], ["app", REASONS.Exchange], ...THEN.map((words) => ["home", words]), ["home", "Allow"], ["home", "Not now"]];
    check(same(now.said, body) && now.all === body.map((one) => one[1]).join("").replace(/\s+/g, " "), `the body, in its order: Home's sentence that names the app, the app's own words in their block, Home's three sentences of what allowing means, and the two presses: nothing else (${JSON.stringify(now.said.map((one) => `${one[0]}: ${one[1].slice(0, 20)}`))})`);
    const gave = now.said[4]?.[1];
    const filled = now.presses.filter((press) => press.ground !== CLEAR).map((press) => press.says);
    check(same(now.presses.map((press) => press.says), ["×", "Allow", "Not now"]) && same(filled, ["Allow"]), `two answers, "Allow" and "Not now", and one primary press: "Allow" alone is filled (${JSON.stringify(filled)})`);
    await sheetLook(t);

    // ---- the keyboard: on the title bar; and, the answers on, Tab stays out of what is under the sheet ----
    check((await focusWhere(page)) === "sheet header", `the keyboard is on the sheet's title bar, not on an answer (${await focusWhere(page)})`);
    await on(page);
    const stops = [];
    for (let n = 0; n < 5; n++) {
        await page.keyboard.press(t.tab);
        stops.push(await focusWhere(page));
    }
    check(same(stops.slice(0, 3), ["sheet bg-ask-x", "sheet bg-ask-allow", "sheet bg-ask-not-now"]) && !stops.some((stop) => stop.startsWith("under")), `the answers on, Tab goes over the sheet's own presses and never to what is under the sheet (${stops.join(", ")})`);

    // ---- a press on the dimmed ground, over an icon of the launcher: nothing ----
    const under = await page.evaluate((selector) => {
        const box = document.querySelector(selector).getBoundingClientRect();
        return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
    }, icon("contacts"));
    await page.mouse.click(under.x, under.y);
    check((await up(page)) === "Exchange" && (await sent(page)).length === 0 && (await page.evaluate(() => document.getElementById("mock-app").hidden)), "a press on the dimmed ground beside the sheet does nothing: the sheet stays, the icon under it is not opened, nothing is answered");

    // ---- the ×: nothing decided, nothing kept ----
    await pressOn(t, "#bg-ask-x", "the ×");
    let said = await sent(page);
    check((await gone(page)) && said.length === 1 && said[0].answer === "undecided", `the × closes the sheet, and the supervisor is told nothing was decided (${JSON.stringify(said)})`);
    check((await focusId(page)) === "find", `the sheet gone, the keyboard is back where it was (${await focusId(page)})`);

    // ---- asked again; an answer pressed too soon is not taken; "Allow" ----
    await pressOn(t, "#mock-ask", `the mock's "Ask"`);
    check(await upIs(page, "Exchange"), `closed with nothing decided, nothing was kept: the app's page asks again, and the person is asked again (${await up(page)})`);
    const off = await answersAre(page, ANSWERS);
    check(allOff(off), `for a moment after a question comes up its two answers are off: they say so, and are drawn pale with no hand over them (${JSON.stringify(off.map((one) => [one.off, one.pale, one.hand]))})`);
    // ---- inside the hold, the keyboard: a key that was on its way, then Tab towards the answers ----
    await page.keyboard.press("Enter");
    const towards = [];
    for (let n = 0; n < 2; n++) {
        await page.keyboard.press(t.tab);
        towards.push(await focusWhere(page));
    }
    // (A key answers from an answer and from nowhere else. Where the keyboard did come to stand on one, it is pressed there.)
    if (onAnAnswer(towards[1])) {
        await page.keyboard.press("Enter");
        await page.keyboard.press("Space");
    }
    check(
        (await held(page)) && towards[0] === "sheet bg-ask-x" && !towards.some(onAnAnswer) && (await up(page)) === "Exchange" && (await sent(page)).length === 1,
        `while its answers are off no key answers: Enter the moment the sheet is up does nothing, Tab takes the keyboard to the × and on past both answers, never onto one, and nothing is answered (${towards.join(", ")}; told ${(await sent(page)).length})`,
    );
    // ---- inside the hold, the pointer ----
    await pressOn(t, "#bg-ask-allow", `"Allow", while it is off`);
    check((await up(page)) === "Exchange" && (await sent(page)).length === 1 && (await held(page)), `pressed while it is off, "Allow" is not taken: the sheet stays, nothing is answered, and the button says it is off`);
    // ---- on again by itself, and nothing moves: one press, taken once ----
    const cameOn = await on(page);
    const cameAs = await answersAre(page, ANSWERS);
    check(cameOn && allOn(cameAs) && same(boxesOf(cameAs), boxesOf(off)), `the two answers come on by themselves: they no longer say they are off, they are drawn whole with the hand over them, and each stands where it stood and is as big as it was (${JSON.stringify(boxesOf(off))} then ${JSON.stringify(boxesOf(cameAs))})`);
    await pressOn(t, "#bg-ask-allow", `"Allow"`);
    const went = await gone(page);
    said = await sent(page);
    const last = said[said.length - 1];
    check(cameOn && went && said.length === 2 && last.answer === "allow" && last.shown_ms >= HOLD_MS, `the same button, once it is on, takes one press: the sheet goes, and the supervisor is told once, "allow" and how long the question was up (${JSON.stringify(last)})`);

    // ---- what was kept, in Settings ----
    await pressOn(t, "#mock-settings", `the mock's "Settings"`);
    await until(page, (selector) => Boolean(document.querySelector(selector)), rowOf("exchange"));
    const rows = told(await rowsNow(page));
    check(same(rows, [["Exchange", true, REASONS.Exchange], ...ASKED]), `in Settings the app is among the switches, on, with the reason it gave (${JSON.stringify(rows[0])})`);
    const here = await page.evaluate(() => ({ frame: document.querySelector("#here b")?.textContent ?? null, section: document.getElementById("st-title")?.textContent ?? null }));
    check(gave === `You can change this at any time in ${here.frame} › ${here.section}.`, `the way Home's sentence gave is where the switches are: ${here.frame}, section ${here.section} (${gave})`);
    await t.picture("settings-after-allow");
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// SEVERAL APPS ASK (1280): one sheet at a time, a question that ends before it is answered, "Not now", Escape; then
// the switches: by a press, by the keyboard, and an app that is allowed while Settings is in front.
// ---------------------------------------------------------------------------------------------------------
async function severalAsk(t) {
    const { page, check, scheme } = t;
    await upIs(page, "Exchange");
    let now = await sheetNow(page);
    check(now?.sheets === 1 && now.app === "Exchange" && now.reason === REASONS.Exchange, `two apps asked: one sheet, the first app's (${now?.app})`);
    await sheetLook(t);

    // ---- the page whose question is up gives up (once that question's own moment is over: the next one's is seen to start anew) ----
    await on(page);
    await pressOn(t, "#mock-over", `the mock's "Ends"`);
    const next = await upIs(page, "Chat");
    now = await sheetNow(page);
    check(next && now.sheets === 1 && now.reason === REASONS.Chat && (await sent(page)).length === 0, `the page whose question was up gave up: its question goes, nothing is answered for it, and the app that waited is asked about (${now?.app})`);
    check(await held(page), "the answers of the question that came up are off anew, and drawn so: its moment is its own");
    await pressOn(t, "#bg-ask-not-now", `"Not now", while it is off`);
    check((await up(page)) === "Chat" && (await sent(page)).length === 0 && (await held(page)), `pressed in that moment, "Not now" is not taken either`);
    const cameOn = await on(page);
    await pressOn(t, "#bg-ask-not-now", `"Not now"`);
    const went = await gone(page);
    let said = await sent(page);
    check(cameOn && went && said.length === 1 && said[0].answer === "not-now" && said[0].shown_ms >= HOLD_MS, `"Not now", once it is on, takes one press: the sheet goes and the supervisor is told once, "not-now" (${JSON.stringify(said)})`);

    // ---- an app asks while another's question is up: it waits ----
    await pressOn(t, "#mock-ask", `the mock's "Ask"`);
    await upIs(page, "Exchange");
    await pressOn(t, "#mock-ask", `the mock's "Ask", again`);
    now = await sheetNow(page);
    check(now?.sheets === 1 && now.app === "Exchange", `another app asks while a question is up: the sheet stays the first app's (${now?.app})`);
    await on(page);
    await pressOn(t, "#bg-ask-allow", `"Allow"`);
    check(await upIs(page, "Forum"), `answered, the app that waited is asked about (${await up(page)})`);
    await page.keyboard.press("Escape");
    said = await sent(page);
    check((await gone(page)) && said.length === 3 && said[1].answer === "allow" && said[2].answer === "undecided" && said[2].ask !== said[1].ask, `Escape closes the sheet: the supervisor is told nothing was decided for that question (${JSON.stringify(said.slice(1))})`);

    // ---- the switches ----
    await pressOn(t, "#mock-settings", `the mock's "Settings"`);
    await until(page, (selector) => Boolean(document.querySelector(selector)), rowOf("chat"));
    let rows = told(await rowsNow(page));
    check(same(rows, [["Chat", false, REASONS.Chat], ["Exchange", true, REASONS.Exchange], ...ASKED]), `in Settings: the app answered "Not now" is off, the one allowed is on, and the two whose questions ended or were closed are not listed (${JSON.stringify(rows.map((row) => row.slice(0, 2)))})`);
    const accent = LOOK[scheme].accent;
    await pressOn(t, rowOf("psitube"), "PsiTube's switch");
    said = await sent(page);
    check((await rowIs(page, "psitube", true, accent)) && same(said[said.length - 1], { app: "psitube", on: true }), `a press on a switch that is off: the supervisor is asked to turn it on, and the switch shows it, on (${JSON.stringify(said[said.length - 1])})`);
    await pressOn(t, rowOf("psitube"), "PsiTube's switch, again");
    said = await sent(page);
    check((await rowIs(page, "psitube", false, accent)) && same(said[said.length - 1], { app: "psitube", on: false }), `pressed again, it is off again (${JSON.stringify(said[said.length - 1])})`);
    // (By the keyboard: from the section's title, Tab is on the first switch; Space turns it; the keyboard stays on it.)
    await pressOn(t, "#st-title", "the section's title");
    await page.keyboard.press(t.tab);
    await page.keyboard.press("Space");
    const turned = await rowIs(page, "chat", true, accent);
    said = await sent(page);
    const keys = await page.evaluate(() => document.activeElement?.dataset?.app ?? null);
    check(turned && same(said[said.length - 1], { app: "chat", on: true }) && keys === "chat", `by the keyboard: Tab from the section's title is on the first switch, Space turns it, and the keyboard stays on it (${keys}, ${JSON.stringify(said[said.length - 1])})`);

    // ---- an app is allowed while Settings is in front ----
    await pressOn(t, "#mock-ask", `the mock's "Ask"`);
    await upIs(page, "Forum");
    await on(page);
    await pressOn(t, "#bg-ask-allow", `"Allow"`);
    await gone(page);
    const there = await until(page, (selector) => Boolean(document.querySelector(selector)), rowOf("forum"));
    rows = told(await rowsNow(page));
    check(there && same(rows.map((row) => row.slice(0, 2)), [["Chat", true], ["Exchange", true], ["Forum", true], ["Mail", true], ["PsiTube", false], ["Wallet", true]]), `allowed while Settings is in front: the app is among the switches at once, in its place (${JSON.stringify(rows.map((row) => row[0]))})`);
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// A LONG NAME AND THE LONGEST REASON, AT 390: the sheet, and then their row in Settings.
// ---------------------------------------------------------------------------------------------------------
async function longAt390(t) {
    const { page, check } = t;
    await upIs(page, LONG_NAME);
    const head = await seen(t, "#bg-ask > header", "the question's title bar");
    const fits = await page.evaluate(() => {
        const box = (selector) => document.querySelector(selector).getBoundingClientRect();
        const cut = (selector) => {
            const node = document.querySelector(selector);
            return node.scrollWidth > node.clientWidth + 1 || node.scrollHeight > node.clientHeight + 1;
        };
        const body = document.getElementById("bg-ask-body");
        return {
            left: box("#bg-ask > header").left,
            right: box("#bg-ask > header").right,
            wide: innerWidth,
            nameCut: cut("#bg-ask-app"),
            nameLines: Math.round(box("#bg-ask-app").height / parseFloat(getComputedStyle(document.getElementById("bg-ask-app")).lineHeight)),
            reasonCut: cut("#bg-ask-reason") || body.scrollHeight > body.clientHeight + 1,
            sideways: document.documentElement.scrollWidth > innerWidth || body.scrollWidth > body.clientWidth + 1,
        };
    });
    check(Boolean(head) && fits.left < 0.5 && fits.right > fits.wide - 0.5, `at 390 the sheet is as wide as the screen (${Math.round(fits.left)}..${Math.round(fits.right)} of ${fits.wide})`);
    let now = await sheetNow(page);
    check(now.app === LONG_NAME && !fits.nameCut && fits.nameLines > 1 && Boolean(await seen(t, "#bg-ask-app", "the app's name", false)), `a long name is whole in the title bar: it goes on to the next line, and nothing of it is cut (${fits.nameLines} lines)`);
    check(now.reason === LONG_REASON && now.reason.length === 160 && !fits.reasonCut && !fits.sideways && Boolean(await seen(t, "#bg-ask-reason", "the reason", false)), "the longest reason an app can give is whole in sight, word for word, and nothing runs past the screen's edge");
    const x = await seen(t, "#bg-ask-x", "the ×");
    const allow = await seen(t, "#bg-ask-allow", `"Allow"`);
    const not = await seen(t, "#bg-ask-not-now", `"Not now"`);
    const tall = now.presses.map((press) => Math.round(press.tall));
    check(Boolean(x && allow && not) && tall.every((height) => height >= 44) && now.presses[1].top === now.presses[2].top, `the ×, "Allow" and "Not now" are whole in sight, the two answers side by side, each at least 44 points tall (${tall.join(", ")})`);
    await sheetLook(t);

    await on(page);
    await pressOn(t, "#bg-ask-allow", `"Allow"`);
    await gone(page);
    await pressOn(t, "#mock-settings", `the mock's "Settings"`);
    const row = rowOf("tool-library1");
    await until(page, (selector) => Boolean(document.querySelector(selector)), row);
    const rows = await rowsNow(page);
    const mine = rows[rows.length - 1];
    const sideways = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth || document.getElementById("stage").scrollWidth > document.getElementById("stage").clientWidth + 1);
    // (Cut: the words are wider than the place they have in the row, whatever hides the rest.)
    const cut = await page.evaluate((selector) => {
        const words = document.querySelector(`${selector} > div`);
        return words.scrollWidth > words.clientWidth + 1;
    }, row);
    const knob = await seen(t, `${row} .switch`, "the switch of the app with the long name", false);
    const words = await seen(t, `${row} small`, "its reason", false);
    check(mine?.name === LONG_NAME && mine.reason === LONG_REASON && mine.on && Boolean(knob && words) && !sideways && !cut, "in Settings at 390 the long name and the longest reason are whole in their row, and the switch beside them is whole in sight");
    await t.picture("settings-long");
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// A REASON WRITTEN AS MARKUP; and the one question there is ends before it is answered.
// ---------------------------------------------------------------------------------------------------------
async function markup(t) {
    const { page, check } = t;
    await upIs(page, "Exchange");
    const now = await sheetNow(page);
    const made = await page.evaluate(() => ({ planted: Boolean(document.getElementById("planted")), pictures: document.querySelectorAll("#bg-ask img").length, title: document.title }));
    check(now.reason === MARKUP && now.reasonParts === 0 && !made.planted && made.pictures === 0 && made.title === TITLE, `a reason written as markup is shown as its characters: none of it became an element, a picture or a script (${JSON.stringify(made)})`);

    // ---- the only question there is ends before it is answered: the sheet goes, and what was under it is the person's again ----
    await pressOn(t, "#mock-over", `the mock's "Ends"`);
    const went = await gone(page);
    const said = await sent(page);
    check(went && said.length === 0, `the page that asked gave up before anything was pressed: the sheet goes, and nothing is answered (${JSON.stringify(said)})`);
    await pressOn(t, icon("contacts"), "an icon that was under the sheet");
    const opened = await until(page, () => !document.getElementById("mock-app").hidden);
    check(opened, "the sheet gone, what was under it takes a press again: an icon opens its app");
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// THE SHEET OVER A PAGE THAT IS SCROLLED: Settings in a window too short for it (a phone held sideways).
// ---------------------------------------------------------------------------------------------------------
async function overScrolled(t) {
    const { page, check } = t;
    await until(page, (selector) => Boolean(document.querySelector(selector)), rowOf("mail"));
    await page.mouse.move(300, 200);
    await page.mouse.wheel(0, 400);
    const scrolled = await until(page, () => document.getElementById("stage").scrollTop > 40);
    await pressOn(t, "#mock-ask", `the mock's "Ask"`);
    await upIs(page, "Exchange");
    const head = await seen(t, "#bg-ask > header", "the question's title bar");
    const allow = await seen(t, "#bg-ask-allow", `"Allow"`);
    const place = await page.evaluate(() => ({ stage: document.getElementById("stage").getBoundingClientRect(), head: document.querySelector("#bg-ask > header").getBoundingClientRect(), ground: document.getElementById("bg-ask").getBoundingClientRect(), at: document.getElementById("stage").scrollTop }));
    check(scrolled && Boolean(head && allow) && Math.abs(place.head.top - place.stage.top) < 1 && Math.abs(place.ground.bottom - place.stage.bottom) < 1, `with what is under it scrolled down (Settings in a short window, by ${Math.round(place.at)}), the sheet still hangs from the bar, whole in sight, and its dimmed ground covers the stage to its foot`);
    await t.picture("over-scrolled");
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// SETTINGS, AS THE ADDRESS OPENS IT: three apps that asked (the same address also shows the switches "Can see your
// activity", in a group of their own after these and under the row of an app that has both); and nobody.
// ---------------------------------------------------------------------------------------------------------
async function settings(t) {
    const { page, check, scheme } = t;
    await until(page, (selector) => Boolean(document.querySelector(selector)), rowOf("mail"));
    const pane = await page.evaluate(() => {
        const pane = document.querySelector('#settings .st-pane[data-section="apps"]');
        return { groups: [...pane.querySelectorAll(".st-group")].map((group) => group.textContent), order: [...pane.children].map((kid) => kid.className), cards: pane.querySelectorAll(".st-card").length, lines: [...pane.querySelectorAll(".said")].map((line) => line.textContent) };
    });
    check(same(pane.groups, [NAME, ACTIVITY]) && same(pane.order, ["st-group", "said", "st-card", "st-group", "st-card"]) && Boolean(await seen(t, "#settings .st-group", "the group's name", false)), `the switches are in Settings, section Apps, in one card under their group's name, before the other group there (${JSON.stringify(pane.groups)})`);
    check(same(pane.lines, [GROUP_LINE]) && Boolean(await seen(t, "#settings .st-pane .said", "Home's line under the group's name", false)), `under the group's name, Home's one line of what these switches allow (${JSON.stringify(pane.lines)})`);
    const apart = await page.evaluate(() =>
        [...document.querySelectorAll("#settings .switch-row:not(.signed-row)")].map((row) => {
            const said = row.querySelector(".app-said");
            const as = said && getComputedStyle(said);
            return Boolean(said) && parseFloat(as.borderLeftWidth) >= 2 && as.backgroundColor !== "rgba(0, 0, 0, 0)" && as.backgroundColor !== getComputedStyle(row.closest(".st-card")).backgroundColor;
        }),
    );
    check(apart.length === 3 && apart.every(Boolean), `in each row what the app wrote is set apart as the app's own words (${apart.join(", ")})`);
    const rows = await rowsNow(page);
    check(same(told(rows), ASKED) && rows.every((row) => row.role === "button switch") && same(rows.map((row) => row.mark), ["M", "P", "W"]), `the three apps that asked and no other app, by name, each a switch with the app's mark, its name as Home names it and the reason it gave: on, off, on (${JSON.stringify(told(rows).map((row) => row.slice(0, 2)))})`);
    const accent = LOOK[scheme].accent;
    check(same(rows.map((row) => row.track === accent), [true, false, true]), `a switch that is on is drawn on (its track is the accent's colour), and one that is off is not (${rows.map((row) => row.track).join(" | ")})`);
    for (const app of ["mail", "psitube", "tokens"]) await seen(t, rowOf(app), `the switch of ${app}`);
    await t.picture(`settings-${scheme}`);

    await t.address("#settings/apps/none");
    const empty = await until(page, () => document.querySelector('#settings .st-pane[data-section="apps"]')?.children.length === 0);
    const left = await page.evaluate(() => ({ rows: document.querySelectorAll("#settings .switch-row").length, groups: document.querySelectorAll("#settings .st-group").length, lines: document.querySelectorAll("#settings .st-pane .said").length }));
    check(empty && left.rows === 0 && left.groups === 0 && left.lines === 0, `nobody asked: nothing is listed, not even the group's name or Home's line (${JSON.stringify(left)})`);
    await t.picture("settings-none");
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// AN APP THAT WRITES AS IF IT WERE HOME (390): ninety line breaks, Home's own sentence, a press of its own.
// ---------------------------------------------------------------------------------------------------------
async function imitates(t) {
    const { page, check } = t;
    await upIs(page, "Exchange");
    const now = await sheetNow(page);
    const homes = now.said.filter((one) => one[0] === "home").map((one) => one[1]);
    check(now.reason === IMITATES && same(homes, [ASKS("Exchange"), ...THEN, "Allow", "Not now"]) && now.said.filter((one) => one[0] === "app").length === 1, `an app that writes as Home does (line breaks, Home's own sentence, "Allow"): every character of it is inside the block of the app's words, and outside the block are Home's sentences and presses alone (${JSON.stringify(homes.map((words) => words.slice(0, 14)))})`);
    const fits = await page.evaluate(() => {
        const block = document.getElementById("bg-ask-reason");
        const body = document.getElementById("bg-ask-body");
        return { cut: block.scrollWidth > block.clientWidth + 1 || block.scrollHeight > block.clientHeight + 1, scrolls: body.scrollHeight > body.clientHeight + 1, tall: Math.round(block.getBoundingClientRect().height) };
    });
    const last = await seen(t, "#bg-ask-change", "Home's last sentence", false);
    const allow = await seen(t, "#bg-ask-allow", `"Allow"`);
    const not = await seen(t, "#bg-ask-not-now", `"Not now"`);
    await t.picture("imitates");
    check(Boolean(last && allow && not) && !fits.cut && !fits.scrolls, `its line breaks push nothing away: at 390 Home's sentences and the two presses are all in sight under the block of its words (the block is ${fits.tall} points tall)`);
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// THE NOTICE: an app that may submitted a transaction in the background.
// ---------------------------------------------------------------------------------------------------------
/** The notices that are up: each as it reads (Home's sentence, Home's facts, the app's words) and as it is drawn. */
const noticesNow = (page) =>
    page.evaluate(() =>
        [...document.querySelectorAll("#bg-notices .bg-notice")].map((line) => {
            const said = line.querySelector(".app-said");
            const as = said && getComputedStyle(said);
            const box = line.getBoundingClientRect();
            return {
                what: line.querySelector(".bg-notice-what")?.textContent ?? null,
                facts: line.querySelector(".bg-notice-facts")?.textContent ?? null,
                mark: line.querySelector(".mark")?.textContent ?? null,
                said: said?.textContent ?? null,
                apart: Boolean(said) && parseFloat(as.borderLeftWidth) >= 2 && as.backgroundColor !== "rgba(0, 0, 0, 0)" && as.backgroundColor !== getComputedStyle(line).backgroundColor,
                // (Every word of the line that is not in the block of the app's own words.)
                homes: [...line.querySelectorAll("*")].filter((node) => !node.children.length && !node.closest(".app-said")).map((node) => node.textContent.trim()),
                ground: getComputedStyle(line).backgroundColor,
                top: box.top,
                left: box.left,
                right: box.right,
                x: Math.round(line.querySelector(".ask-x").getBoundingClientRect().height),
            };
        }),
    );
const linesAre = (page, count) => until(page, (count) => document.querySelectorAll("#bg-notices .bg-notice").length === count, count);
/** What the apps submitted, as the page noted it, each with its moment said as the device says moments. */
const submitted = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.acted ?? "[]").map((one) => ({ ...one, time: new Date(one.at).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" }) })));

async function actsOnce(t) {
    const { page, check } = t;
    await linesAre(page, 1);
    let lines = await noticesNow(page);
    let did = await submitted(page);
    check(lines.length === 1 && lines[0].what === ACTED("Mail") && lines[0].mark === "M", `an app that may submitted a transaction in the background: Home's notice says so in Home's own words, with the app's mark and its name as Home names it (${lines[0]?.what})`);
    check(did.length === 1 && lines[0]?.facts === `${did[0].time} · 0.4% of your fuel`, `under it Home's facts: when, and the fuel it used (${lines[0]?.facts})`);
    check(lines[0]?.said === DID.Mail && lines[0].apart && same(lines[0].homes, ["M", ACTED("Mail"), lines[0].facts, "×"]), `the app's words for what it did are set apart as the app's own, and nothing else in the notice is the app's (${JSON.stringify(lines[0]?.homes)})`);
    const place = await page.evaluate(() => ({ bar: document.getElementById("top").getBoundingClientRect().bottom, stage: document.getElementById("stage").getBoundingClientRect(), inBar: Boolean(document.querySelector("#top #bg-notices")), keys: document.activeElement?.closest("#bg-notices") ? "in the notice" : "elsewhere" }));
    const whole = await seen(t, "#bg-notices .bg-notice", "the notice", false);
    check(Boolean(whole) && !place.inBar && lines[0].top >= place.bar && lines[0].top < place.bar + 40 && lines[0].right <= place.stage.right && place.keys === "elsewhere", `the notice hangs under the bar and covers nothing of it, and the keyboard is not taken to it (${Math.round(lines[0]?.top)} under ${Math.round(place.bar)}, the keyboard ${place.keys})`);

    await t.picture("notice");

    // ---- by the keyboard: Tab comes to the notice's ×, and Enter closes the notice ----
    let reached = false;
    for (let n = 0; n < 14 && !reached; n++) {
        await page.keyboard.press(t.tab);
        reached = await page.evaluate(() => Boolean(document.activeElement?.matches("#bg-notices .bg-notice .ask-x")));
    }
    await page.keyboard.press("Enter");
    check(reached && (await linesAre(page, 0)), "by the keyboard: Tab comes to the notice's ×, and Enter closes the notice");

    // ---- the mock's "Acts": an app that may submits another ----
    await pressOn(t, "#mock-acts", `the mock's "Acts"`);
    await linesAre(page, 1);
    lines = await noticesNow(page);
    did = await submitted(page);
    check(did.length === 2 && lines[0]?.what === ACTED("Mail") && lines[0].facts === `${did[1].time} · 0.4% of your fuel`, `closed, the notice comes again when the app submits again, counting from one (${lines[0]?.what})`);
    await pressOn(t, "#bg-notices .bg-notice .ask-x", "the notice's ×");
    check(await linesAre(page, 0), "a press on the × closes the notice");
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

async function actsMany(t) {
    const { page, check, scheme } = t;
    await linesAre(page, 2);
    let lines = await noticesNow(page);
    const did = await submitted(page);
    check(same(lines.map((line) => line.what), [ACTED("Mail", 3), ACTED("Wallet")]), `one app submitted three and another one: each app has one line, the first with its count (${JSON.stringify(lines.map((line) => line.what))})`);
    check(did.length === 4 && lines[0]?.facts === `${did[2].time} · 1.2% of your fuel · 1 was refused` && lines[1]?.facts === `${did[3].time} · 0.4% of your fuel`, `the facts of a line that stands for several: when the last was, the fuel they used together, and that one was refused (${lines[0]?.facts})`);
    check(lines[0]?.said === DID.Mail && lines[1]?.said === DID.Wallet && lines.every((line) => line.apart), "each line has its own app's words, set apart");
    const sideways = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth);
    const first = await seen(t, '#bg-notices .bg-notice[data-app="mail"]', "the first notice", false);
    const second = await seen(t, '#bg-notices .bg-notice[data-app="tokens"]', "the second notice", false);
    const bar = await page.evaluate(() => document.getElementById("top").getBoundingClientRect().bottom);
    check(Boolean(first && second) && !sideways && lines[0].top >= bar && lines[1].top > lines[0].top && lines.every((line) => line.x >= 44), `at 390 the notices are whole on the screen, one under the other under the bar, and each × is at least 44 points (${lines.map((line) => line.x).join(", ")})`);
    check(lines.every((line) => line.ground === LOOK[scheme].ground), `the notices are in the device's scheme, ${scheme} (${lines[0]?.ground})`);
    await t.picture("notices");

    // ---- one line is closed: the other stays ----
    await pressOn(t, '#bg-notices .bg-notice[data-app="mail"] .ask-x', "the × of Mail's notice");
    await linesAre(page, 1);
    lines = await noticesNow(page);
    check(same(lines.map((line) => line.what), [ACTED("Wallet")]), `a line that is closed goes, and the other app's stays (${JSON.stringify(lines.map((line) => line.what))})`);

    // ---- an app that is switched off submits nothing: the mock's "Acts" is only ever an app that may ----
    await pressOn(t, "#mock-settings", `the mock's "Settings"`);
    await until(page, (selector) => Boolean(document.querySelector(selector)), rowOf("mail"));
    await pressOn(t, rowOf("mail"), "Mail's switch");
    await rowIs(page, "mail", false, LOOK[scheme].accent);
    await pressOn(t, "#mock-acts", `the mock's "Acts"`);
    await pressOn(t, "#mock-acts", `the mock's "Acts", again`);
    await until(page, () => JSON.parse(document.documentElement.dataset.acted ?? "[]").length === 6);
    lines = await noticesNow(page);
    check(same(lines.map((line) => line.what), [ACTED("Wallet", 3)]), `with Mail switched off, two more are submitted: both by the app that may, and Mail has no notice (${JSON.stringify(lines.map((line) => line.what))})`);
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// NOTHING COULD BE KEPT (the supervisor refuses: this browser keeps nothing). The sheet says so and has one press; a
// switch says so under its row; a list that cannot be read says so, with the press that reads it again.
// ---------------------------------------------------------------------------------------------------------
async function nothingKept(t) {
    const { page, check, scheme } = t;
    // ---- the answer is refused: the sheet says so, in Home's words ----
    await upIs(page, "Exchange");
    await on(page);
    await pressOn(t, "#bg-ask-allow", `"Allow"`);
    const said = await until(page, () => Boolean(document.getElementById("bg-ask-refused")));
    let now = await sheetNow(page);
    const words = `${NOT_KEPT("Exchange")} ${KEEPS_NOTHING}`;
    check(said && now.app === "Exchange" && same(now.said, [["home", words], ["home", "Close"]]), `"Allow" could not be kept: the sheet stays and says, in Home's own words, that nothing was changed for the app and why; nothing of the app's is in it any more (${JSON.stringify(now?.said)})`);
    check(Boolean(await seen(t, "#bg-ask-refused", "Home's sentence", false)) && (await page.evaluate(() => document.getElementById("bg-ask-refused").getAttribute("role"))) === "alert", "the sentence is in sight, and is announced");
    const filled = now.presses.filter((press) => press.ground !== CLEAR).map((press) => press.says);
    check(same(now.presses.map((press) => press.says), ["×", "Close"]) && same(filled, ["Close"]), `one press, "Close" (and the ×): no "Allow" is left to press again (${JSON.stringify(now.presses.map((press) => press.says))})`);
    const look = await page.evaluate(() => {
        const of = (selector) => getComputedStyle(document.querySelector(selector));
        return { ground: of("#bg-ask-body").backgroundColor, words: of("#bg-ask-refused").color };
    });
    check(look.ground === LOOK[scheme].ground && Math.abs(lightOf(look.ground) - lightOf(look.words)) > 0.5, `in the device's scheme, ${scheme}: the sentence stands out from the sheet (${look.ground}, ${look.words})`);
    check((await focusWhere(page)) === "sheet header", `the keyboard is on the sheet's title bar (${await focusWhere(page)})`);
    let sentNow = await sent(page);
    check(sentNow.length === 1 && sentNow[0].answer === "allow" && sentNow[0].shown_ms >= HOLD_MS, `the supervisor was told once (${JSON.stringify(sentNow)})`);
    await t.picture(`refused-${scheme}`);
    await pressOn(t, "#bg-ask-done", `"Close"`);
    sentNow = await sent(page);
    check((await gone(page)) && sentNow.length === 1, `"Close" takes the sheet down, and nothing more is told to the supervisor (${sentNow.length})`);

    // ---- a switch that cannot be turned: said under its row ----
    await t.address("#settings/apps/refused");
    await until(page, (selector) => Boolean(document.querySelector(selector)), rowOf("psitube"));
    const accent = LOOK[scheme].accent;
    await pressOn(t, rowOf("psitube"), "the switch of PsiTube");
    const line = await until(page, () => Boolean(document.getElementById("bg-refused")));
    const under = await page.evaluate((selector) => {
        const note = document.getElementById("bg-refused");
        const row = document.querySelector(selector);
        const card = note?.previousElementSibling;
        return { says: note?.textContent ?? null, role: note?.getAttribute("role") ?? null, afterItsRow: Boolean(card) && card.lastElementChild === row, notes: document.querySelectorAll("#settings [role=alert]").length, rows: document.querySelectorAll("#settings .switch-row").length };
    }, rowOf("psitube"));
    check(line && under.says === `${NOT_KEPT("PsiTube")} ${KEEPS_NOTHING}` && under.role === "alert" && under.afterItsRow && under.notes === 1 && under.rows === 3, `a switch that could not be turned: Home says so under that app's row and under no other, and every switch is still there (${JSON.stringify(under)})`);
    check(Boolean(await seen(t, "#bg-refused", "Home's sentence under the row", false)) && (await rowIs(page, "psitube", false, accent)), "the sentence is in sight, and the switch is as it was: off");
    sentNow = await sent(page);
    check(same(sentNow[sentNow.length - 1], { app: "psitube", on: true }), `the supervisor was asked to turn it on (${JSON.stringify(sentNow[sentNow.length - 1])})`);
    await t.picture(`switch-refused-${scheme}`);

    // ---- the list cannot be read: said in the rows' place, with the press that reads it again ----
    await t.address("#settings/apps/failed");
    const failed = await until(page, () => Boolean(document.getElementById("bg-failed")));
    const pane = await page.evaluate(() => {
        const pane = document.querySelector('#settings .st-pane[data-section="apps"]');
        return { groups: [...pane.querySelectorAll(".st-group")].map((group) => group.textContent), lines: [...pane.querySelectorAll(".said")].map((one) => one.textContent), rows: pane.querySelectorAll(".switch-row").length, presses: [...pane.querySelectorAll("button")].map((press) => press.textContent.trim()) };
    });
    check(failed && same(pane.groups, [NAME]) && same(pane.lines, [`${NOT_READ} ${KEEPS_NOTHING}`]) && pane.rows === 0 && same(pane.presses, ["Try again"]), `the list could not be read: under the group's name Home says so, no switch is drawn, and the one press is "Try again" (${JSON.stringify(pane)})`);
    check(Boolean(await seen(t, "#bg-failed", "Home's sentence", false)), "the sentence is in sight");
    await t.picture(`list-failed-${scheme}`);
    await pressOn(t, "#bg-again", `"Try again"`);
    await until(page, (selector) => Boolean(document.querySelector(selector)), rowOf("mail"));
    const back = await page.evaluate(() => ({ failed: Boolean(document.getElementById("bg-failed")), again: Boolean(document.getElementById("bg-again")) }));
    check(same(told(await rowsNow(page)), ASKED) && !back.failed && !back.again, `"Try again" reads it again: the three switches are there, and the sentence and its press are gone (${JSON.stringify(back)})`);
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
    part("1280", { width: 1280, height: 900, tag: "1280" }, oneAsks),
    part("1280 dark, several ask", { width: 1280, height: 900, scheme: "dark", fragment: "#ask-two", tag: "1280-two" }, severalAsk),
    part("390 dark, long", { width: 390, height: 844, scheme: "dark", touch: true, fragment: "#ask-long", tag: "390-long" }, longAt390),
    part("390", { width: 390, height: 844, touch: true, fragment: "#ask", tag: "390" }, async (t) => {
        await upIs(t.page, "Exchange");
        await seen(t, "#bg-ask > header", "the question's title bar");
        await sheetLook(t);
        check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
    }),
    part("1280, markup", { width: 1280, height: 900, fragment: "#ask-markup", tag: "1280-markup" }, markup),
    part("390, an app imitates Home", { width: 390, height: 844, touch: true, fragment: "#ask-imitates", tag: "390-imitates" }, imitates),
    part("1280, an app acts", { width: 1280, height: 900, fragment: "#acts", tag: "1280-acts" }, actsOnce),
    part("390 dark, apps act", { width: 390, height: 844, scheme: "dark", touch: true, fragment: "#acts-many", tag: "390-acts" }, actsMany),
    part("700 by 380, a scrolled page", { width: 700, height: 380, touch: true, fragment: "#settings/apps", tag: "short" }, overScrolled),
    part("1280, settings", { width: 1280, height: 900, fragment: "#settings/apps", tag: "1280-settings" }, settings),
    part("390 dark, settings", { width: 390, height: 844, scheme: "dark", touch: true, fragment: "#settings/apps", tag: "390-settings" }, settings),
    part("1280, nothing can be kept", { width: 1280, height: 900, fragment: "#ask-refused", tag: "1280-refused" }, nothingKept),
    part("390 dark, nothing can be kept", { width: 390, height: 844, scheme: "dark", touch: true, fragment: "#ask-refused", tag: "390-refused" }, nothingKept),
    part("1280, motion reduced", { width: 1280, height: 900, reduced: true, fragment: "#ask", tag: "calm" }, async (t) => {
        await upIs(t.page, "Exchange");
        const slides = await t.page.evaluate(() => ["#bg-ask > header", "#bg-ask-body"].map((selector) => getComputedStyle(document.querySelector(selector)).animationName));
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
