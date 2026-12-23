// Walks SETTINGS, "GENERAL": how things look, kept as the account's settings record, in every state the record's file
// can be in, on the dummy hooks (mock-dist/index.html, built by `yarn mock`), headless, as a person would. And
// STARTING WITH NEW SETTINGS where what the file holds is no record: the one press, Home's question, and what each
// answer of the write shows. And WHAT HOME DOES OUTSIDE SETTINGS WHERE THE SETTINGS CANNOT BE CHANGED: the home
// screen is not arranged (a long press, a second button and Space start nothing: a line says why, and its press leads
// to Settings, "General"), and the bar says so before a press that could not be kept.
//
//   node e2e/settings-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]
//
// ONE ENGINE A RUN. The page is loaded from file:// (no server, no port); anything else it asks for, of anywhere, is a
// fault. The states are the page's own addresses (src/launcher-mock.tsx): #settings/general, and under it /retry,
// /outrun, /later, /refused, /refused-changed, /refused-failed, /refused-newer; the home screen at #fixed-later and
// #fixed-refused; the bar at #host-ask, #host-ask-unkept, #block-offer, #block-offer-off. What is expected (every
// word a person reads) is written HERE, not read from the page. Each state at 1280x800 (light) and at 390x844 (dark,
// touch); starting anew in all four of those looks. WHERE THE FILE IS WRITTEN FROM ELSEWHERE WHILE THE PERSON
// ARRANGES, the walk sets the page's address to the state the file is then in: that is the other writer, not a press.
//
// THE WALK PRESSES ONLY WHAT IS IN SIGHT (launcher-steps.mjs `pressOn`), and waits for the thing itself: the page's
// own note of its settings (`data-settings` on the document), never a time.
//
// A check that fails is counted and the walk GOES ON ("== part n" is said where a part begins: the planted-fault
// runs, settings-faults.mjs, read every red). WALK_STOP=1: each part ends at its first check that fails instead.
// PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is installed or downloaded).
//
// WHAT THIS CANNOT SHOW: Home's page on a network (the vault, the Files app's write and its fuel: the dummy answers in
// their place; and Home's own page, main.ts, which hands the launcher and the bar what the mock's page hands them
// here); a real finger (Chromium's here is an injected one; WebKit takes none, so its long press is a mouse's); real
// Safari (Playwright's WebKit is not Safari).
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { badgesShown, icon, inFolder, inFolderOrder, order, pressOn, screensOf, seen, toScreenOf, until as shows } from "./launcher-steps.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, file = path.join(here, "..", "mock-dist", "index.html"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/settings-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]");
    process.exit(2);
}
if (!existsSync(file)) {
    console.error(`no page at ${file}: build it first (yarn mock)`);
    process.exit(2);
}
const shots = shotsArg === "none" ? undefined : path.resolve(shotsArg);
if (shots) mkdirSync(shots, { recursive: true });
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const address = pathToFileURL(path.resolve(file)).href;
const STOP = process.env.WALK_STOP === "1";

// ---- every word a person reads, written here on its own ----
const LATER = "A newer version wrote what your Files keep as Home's settings, and this version cannot change them without losing what it does not know.";
const OUTRUN = "Not changed: what your Files keep as Home's settings was changed from somewhere else each of the 3 times this was written. Nothing was written: choose again.";
const NO_RECORD = "What your Files keep as Home's settings is not valid (pssz: record fixed region truncated). It is left as it is: nothing is shown and nothing is written.";
const NEWER = "What your Files keep as Home's settings is written by a newer version (2; this one knows 1). It is left as it is: nothing is shown and nothing is written.";
const ANEW = "Start with new settings";
const QUESTION = {
    title: "Start with new settings?",
    said: ["What was kept for this account cannot be read. New settings take its place:", "Your accounts, your apps and your files stay as they are."],
    goes: ["Appearance", "How your home screen is arranged", "Apps that may reach you when closed", "Apps that may use camera and microphone", "Apps blocked from asking for approvals", "Hosts you did not allow"],
    answers: ["Cancel", ANEW],
};
const CHANGED = "Your settings were changed from somewhere else just now, so nothing was started anew. They are shown as they are.";
const FAILED = "New settings were not started: Not enough fuel.";
/** Where nothing of the settings can be changed: the line over the home screen and under a folder's name, by what the file holds; and its press. */
const FIXED = { later: "Arranging is off: a newer version wrote your settings.", refused: "Arranging is off: your settings cannot be read." };
const WHOLE_REASON = { later: LATER, refused: NO_RECORD };
const GO = "Settings";
/** The bar, as the mock draws it: the app that asks is @psitube, "PsiTube Video". */
const UNKEPT = "“Don't allow” will not be remembered: a newer version wrote your settings.";
const OFFER = { wide: 'Block @psitube ("PsiTube Video") from making requests? You can re-enable it in Settings.', narrow: "Block @psitube? Re-enable in Settings." };
const OFFER_OFF = { wide: 'Blocking @psitube ("PsiTube Video") is off: your settings cannot be read.', narrow: "Blocking @psitube is off: your settings cannot be read." };
/** The mock's sample, as far as the walk names it: the first icons of the home screen, and its one folder. */
const NAMES = { tokens: "Wallet", mail: "Mail", chat: "Chat", "f:1": "Network" };
const FOLDER = "f:1";
/** Home's palette (dock.css): the ground of the page and of the question, in each scheme. */
const GROUND = { light: { page: "rgb(244, 245, 248)", card: "rgb(255, 255, 255)" }, dark: { page: "rgb(11, 13, 18)", card: "rgb(21, 25, 35)" } };

const PRESS = '#settings [data-do="settings-anew"]';
const ASK = "#settings-anew-ask";
const YES = `${ASK} [data-do="settings-anew-yes"]`;
const NO = `${ASK} [data-do="settings-anew-no"]`;
const look = (word) => `#settings [data-do="look-${word}"]`;
const GENERAL = "#settings/general";
const LINE = "#lx-fixed";

let bad = 0;
let parts = 0;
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
/** The page's own note of its settings. */
const noted = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.settings ?? "null"));
/** Waits until the note holds (the thing itself: no fixed wait). False, and said: it never did. */
const until = async (t, holds, what) => {
    const came = await t.page
        .waitForFunction(`(() => { const s = JSON.parse(document.documentElement.dataset.settings ?? "null"); return !!s && (${holds}); })()`, undefined, { timeout: 15000 })
        .then(() => true, () => false);
    if (!came) t.check(false, `${what} never came`);
    return came;
};
/** The three choices: which is marked, which are off and named by the reason's line. */
const choices = (page) =>
    page.evaluate(() => {
        const all = [...document.querySelectorAll('#settings #me-appearance [role="radio"]')];
        return { order: all.map((one) => one.textContent).join(), marked: all.filter((one) => one.getAttribute("aria-checked") === "true").map((one) => one.textContent).join(), off: all.filter((one) => one.disabled && one.getAttribute("aria-describedby") === "settings-off").length };
    });
const reason = (page) => page.evaluate(() => document.querySelector("#settings #settings-off")?.textContent ?? null);
const said = (page) => page.evaluate(() => (document.getElementById("settings-said").hidden ? null : (document.querySelector("#settings-said p")?.textContent ?? "")));
/** The press that starts anew: how many there are, its words, whether it takes a press. */
const anew = (page) =>
    page.evaluate((sel) => {
        const all = [...document.querySelectorAll(sel)];
        return { count: all.length, words: all[0]?.textContent ?? null, off: all[0]?.disabled ?? null };
    }, PRESS);
/** Home's question (null: none is up): its words, where the keyboard is, how it is drawn. */
const question = (page) =>
    page.evaluate((sel) => {
        const all = document.querySelectorAll(sel);
        const ask = all[0];
        if (!ask) return null;
        const box = ask.getBoundingClientRect();
        const buttons = [...ask.querySelectorAll("button")];
        return {
            count: all.length,
            up: ask.open && ask.matches(":modal"),
            title: ask.querySelector("h2")?.textContent ?? null,
            named: ask.getAttribute("aria-labelledby") === ask.querySelector("h2")?.id,
            said: [...ask.querySelectorAll("p")].map((one) => one.textContent),
            goes: [...ask.querySelectorAll("li")].map((one) => one.textContent),
            answers: buttons.map((one) => one.textContent),
            primary: buttons.filter((one) => !one.classList.contains("quiet")).map((one) => one.textContent),
            keyboard: document.activeElement?.textContent ?? null,
            inside: box.left >= -0.5 && box.top >= -0.5 && box.right <= innerWidth + 0.5 && box.bottom <= innerHeight + 0.5,
            // (Each thing that goes on ONE line: all its letters at one height.)
            oneLine: [...ask.querySelectorAll("li")].every((one) => {
                const letters = document.createRange();
                letters.selectNodeContents(one);
                return new Set([...letters.getClientRects()].map((box) => Math.round(box.top))).size === 1;
            }),
            ground: getComputedStyle(ask).backgroundColor,
            sideBySide: buttons.length === 2 && Math.abs(buttons[0].getBoundingClientRect().top - buttons[1].getBoundingClientRect().top) < 1,
        };
    }, ASK);

const DESK = { width: 1280, height: 800, dark: false, touch: false };
const PHONE = { width: 390, height: 844, dark: true, touch: true };
const LOOKS = [DESK, { ...DESK, dark: true }, { ...PHONE, dark: false }, PHONE];
const named = (as) => `${as.width}x${as.height} ${as.dark ? "dark" : "light"}`;

let browser;
const part = async (name, as, at, steps) => {
    console.log(`== part ${++parts}`);
    where = `${engine} ${named(as)}, ${name}`;
    const context = await browser.newContext({ viewport: { width: as.width, height: as.height }, colorScheme: as.dark ? "dark" : "light", hasTouch: as.touch });
    const page = await context.newPage();
    const asked = [];
    const threw = [];
    page.on("request", (request) => void (request.url().startsWith("file:") || request.url().startsWith("data:") || asked.push(request.url())));
    page.on("pageerror", (error) => threw.push(String(error.message ?? error)));
    const t = { page, check, names: NAMES, picture: async (word) => void (shots && (await page.screenshot({ path: path.join(shots, `${engine}-${as.width}-${as.dark ? "dark" : "light"}-${word}.png`) }))) };
    try {
        await page.goto(`${address}${at}`);
        await page.waitForFunction(() => document.documentElement.dataset.ready === "1");
        await steps(t, as);
        check(asked.length === 0, `the page asks for nothing outside itself (${asked.join(", ") || "nothing"})`);
        check(threw.length === 0, `nothing is thrown in the page (${threw.join(" | ") || "nothing"})`);
    } catch (error) {
        if (!(error instanceof Stopped)) check(false, `the part could not be walked (${String(error?.message ?? error).split("\n")[0]})`);
    } finally {
        await context.close().catch(() => {});
    }
};

// ---- the states that were there before starting anew ----
const noFile = async (t) => {
    const { page } = t;
    if (!(await until(t, 's.state === "own"', "the settings, read"))) return;
    const first = await choices(page);
    check(first.order === "Dark,Auto,Light", `three choices in their order (${first.order})`);
    const before = await noted(page);
    check(first.marked === "Auto" && before.chosen === null && before.writes === 0, `with no file Auto holds, nothing was chosen and nothing was written (${first.marked}, ${before.chosen}, ${before.writes})`);
    check(first.off === 0 && (await reason(page)) === null && (await anew(page)).count === 0, `every choice can be pressed, with no reason and no press to start anew (${first.off} off)`);
    if (!(await pressOn(t, look("light"), "Light"))) return;
    if (!(await until(t, "s.writes === 1 && s.unwritten === false", "the write of the choice"))) return;
    const after = await noted(page);
    check((await choices(page)).marked === "Light" && after.chosen === "light" && after.said === null, `Light is chosen and written once, and nothing is said (${(await choices(page)).marked}, ${after.writes})`);
};
const retry = async (t) => {
    const { page } = t;
    if (!(await until(t, 's.state === "own" && s.chosen === "dark"', "the file's Dark"))) return;
    if (!(await pressOn(t, look("light"), "Light"))) return;
    if (!(await until(t, "s.writes === 2 && s.unwritten === false", "the second write"))) return;
    const after = await noted(page);
    check((await choices(page)).marked === "Light" && after.chosen === "light" && (await said(page)) === null, `written from elsewhere meanwhile: Light is kept at the second write, and nothing is said (${(await choices(page)).marked}, ${after.writes}, ${await said(page)})`);
};
const outrun = async (t) => {
    const { page } = t;
    if (!(await until(t, 's.state === "own" && s.chosen === "dark"', "the file's Dark"))) return;
    if (!(await pressOn(t, look("light"), "Light"))) return;
    if (!(await until(t, "s.said !== null", "what is said of a change that was outrun"))) return;
    const after = await noted(page);
    check((await said(page)) === OUTRUN, `outrun each time: the person is told (${await said(page)})`);
    check(after.writes === 3 && (await choices(page)).marked === "Dark" && after.unwritten === false, `after three writes what the file holds is shown again, and nothing waits (${after.writes}, ${(await choices(page)).marked}, ${after.unwritten})`);
    if (!(await pressOn(t, '#settings-said [data-do="settings-said-ok"]', "OK"))) return;
    if (!(await until(t, "s.said === null", "the line taken away"))) return;
    check((await said(page)) === null, `OK takes the line away (${await said(page)})`);
};
const laterBuild = async (t) => {
    const { page } = t;
    if (!(await until(t, 's.state === "later"', "a later version's settings"))) return;
    const now = await choices(page);
    check(now.marked === "Light" && now.off === 3, `a later version's settings are shown, and each choice is off and names the reason (${now.marked}, ${now.off} off)`);
    check((await reason(page)) === LATER, `the reason stands beside them (${await reason(page)})`);
    check((await anew(page)).count === 0, `a later version's settings have no press to start anew (${(await anew(page)).count})`);
    await seen(t, look("light"), "the choice that holds", false);
};

// ---- starting with new settings ----
/** What is no record, as a person meets it: nothing shown, the reason, and the one press under it. */
const refusedShown = async (t, why) => {
    const { page } = t;
    if (!(await until(t, 's.state === "refused"', "what the file holds, read"))) return false;
    const now = await choices(page);
    check(now.marked === "Auto" && now.off === 3 && (await noted(page)).chosen === null, `nothing of the file is shown, and each choice is off and names the reason (${now.marked}, ${now.off} off)`);
    check((await reason(page)) === why, `the reason says what the file holds (${await reason(page)})`);
    return true;
};
/** The press, and Home's question that it brings up. */
const asks = async (t, as) => {
    const { page } = t;
    const press = await anew(page);
    check(press.count === 1 && press.words === ANEW && press.off === false, `under the reason is ONE press, "${ANEW}", that can be pressed (${press.count}, ${press.words}, off ${press.off})`);
    if (!(await pressOn(t, PRESS, `"${ANEW}"`))) return false;
    await page.waitForSelector(ASK, { timeout: 15000 }).catch(() => {});
    const ask = await question(page);
    if (!check(!!ask && ask.count === 1 && ask.up, `the press brings up Home's question, one, over everything (${ask ? `${ask.count}, up ${ask.up}` : "none"})`)) return false;
    check(ask.title === QUESTION.title && ask.named, `the question is named by its title (${ask.title}, named ${ask.named})`);
    check(same(ask.goes, QUESTION.goes), `it lists what goes: everything the settings hold (${ask.goes.join(" | ")})`);
    check(ask.oneLine, `each thing that goes is on one line (${ask.oneLine})`);
    check(same(ask.said, QUESTION.said), `it says why, and what stays (${ask.said.join(" | ")})`);
    check(same(ask.answers, QUESTION.answers) && same(ask.primary, [ANEW]), `its answers are Cancel and the one primary press (${ask.answers.join(", ")}; primary ${ask.primary.join(", ")})`);
    check(ask.keyboard === "Cancel", `the keyboard is on Cancel when it comes (${ask.keyboard})`);
    check(ask.inside && ask.sideBySide, `the question is whole inside the window, its answers side by side (inside ${ask.inside}, side by side ${ask.sideBySide})`);
    check(ask.ground === GROUND[as.dark ? "dark" : "light"].card, `the question is drawn in the device's scheme (${ask.ground})`);
    check((await noted(page)).writes === 0, `nothing is written while the question stands (${(await noted(page)).writes})`);
    return true;
};
const gone = async (t, how) => {
    const { page } = t;
    await page.waitForSelector(ASK, { state: "detached", timeout: 15000 }).catch(() => {});
    const now = await noted(page);
    check((await question(page)) === null && now.writes === 0 && now.state === "refused" && (await anew(page)).count === 1, `${how} takes the question away: nothing is written and the press is still there (${now.writes}, ${now.state}, ${(await anew(page)).count})`);
};
const startsAnew = async (t, as) => {
    const { page } = t;
    if (!(await refusedShown(t, NO_RECORD))) return;
    await t.picture("refused");
    // Cancel; then Escape; then yes.
    if (!(await asks(t, as))) return;
    await t.picture("question");
    if (!(await pressOn(t, NO, "Cancel"))) return;
    await gone(t, "Cancel");
    if (!(await pressOn(t, PRESS, `"${ANEW}"`))) return;
    await page.waitForSelector(ASK, { timeout: 15000 }).catch(() => {});
    await page.keyboard.press("Escape");
    await gone(t, "Escape");
    if (!(await pressOn(t, PRESS, `"${ANEW}"`))) return;
    await page.waitForSelector(ASK, { timeout: 15000 }).catch(() => {});
    if (!(await pressOn(t, YES, `the question's "${ANEW}"`))) return;
    if (!(await until(t, 's.state === "own" && s.busy === false', "the new settings"))) return;
    const [now, shown] = [await noted(page), await choices(page)];
    check(now.writes === 1 && (await question(page)) === null, `a yes writes once, and the question is gone (${now.writes})`);
    check(shown.marked === "Auto" && shown.off === 0 && (await reason(page)) === null, `the new settings are shown: Auto, every choice can be pressed, no reason (${shown.marked}, ${shown.off} off, ${await reason(page)})`);
    check((await anew(page)).count === 0 && (await said(page)) === null, `the press to start anew is gone, and nothing is said (${(await anew(page)).count}, ${await said(page)})`);
    await t.picture("started");
};
const changedMeanwhile = async (t) => {
    const { page } = t;
    if (!(await refusedShown(t, NO_RECORD))) return;
    if (!(await pressOn(t, PRESS, `"${ANEW}"`))) return;
    await page.waitForSelector(ASK, { timeout: 15000 }).catch(() => {});
    if (!(await pressOn(t, YES, `the question's "${ANEW}"`))) return;
    if (!(await until(t, "s.said !== null && s.busy === false", "what is said where somebody wrote meanwhile"))) return;
    const [now, shown] = [await noted(page), await choices(page)];
    check((await said(page)) === CHANGED, `somebody wrote meanwhile: one line says so (${await said(page)})`);
    check(now.state === "own" && shown.marked === "Dark" && shown.off === 0, `what is there now is shown, and can be changed (${now.state}, ${shown.marked}, ${shown.off} off)`);
    check(now.writes === 1 && (await question(page)) === null && (await anew(page)).count === 0, `one write was asked for, no second question is up, and the press is gone (${now.writes}, ${(await anew(page)).count})`);
    await seen(t, '#settings-said [data-do="settings-said-ok"]', "the line's OK");
    await t.picture("changed");
};
const notTaken = async (t) => {
    const { page } = t;
    if (!(await refusedShown(t, NO_RECORD))) return;
    if (!(await pressOn(t, PRESS, `"${ANEW}"`))) return;
    await page.waitForSelector(ASK, { timeout: 15000 }).catch(() => {});
    if (!(await pressOn(t, YES, `the question's "${ANEW}"`))) return;
    if (!(await until(t, "s.said !== null && s.busy === false", "what is said where the write was not taken"))) return;
    const [now, press] = [await noted(page), await anew(page)];
    check((await said(page)) === FAILED, `the write was not taken: one line says why (${await said(page)})`);
    check(now.state === "refused" && press.count === 1 && press.off === false && press.words === ANEW, `the file is as it was, and the press is there again (${now.state}, ${press.count}, off ${press.off}, ${press.words})`);
};
const newerVersion = async (t) => {
    const { page } = t;
    if (!(await refusedShown(t, NEWER))) return;
    check((await anew(page)).count === 0, `a newer version's file has no press to start anew (${(await anew(page)).count})`);
};
/** The page is drawn in the device's scheme (the ground under Settings). */
const scheme = async (t, as) => {
    const ground = await t.page.evaluate(() => getComputedStyle(document.getElementById("stage")).backgroundColor);
    check(ground === GROUND[as.dark ? "dark" : "light"].page, `the page is drawn in the device's scheme (${ground})`);
};

// ---- outside Settings, where the settings cannot be changed: the home screen ----
/** A line that says why nothing can be arranged (null: none by that name): how many such lines the page holds, its words, its presses, how its words stand. */
const fixedLine = (page, id = "lx-fixed") =>
    page.evaluate((id) => {
        const line = document.getElementById(id);
        if (!line) return null;
        const why = line.querySelector('[role="status"]');
        const letters = document.createRange();
        if (why) letters.selectNodeContents(why);
        const [box, words] = [line.getBoundingClientRect(), why?.getBoundingClientRect()];
        return {
            all: document.querySelectorAll(".lx-fixed").length,
            why: why?.textContent ?? null,
            presses: [...line.querySelectorAll("button")].map((one) => one.textContent),
            // (All its letters at one height, and none of them outside the line's own box.)
            oneLine: !!why && new Set([...letters.getClientRects()].map((one) => Math.round(one.top))).size === 1,
            held: !!words && words.left >= box.left - 0.5 && words.right <= box.right + 0.5,
        };
    }, id);
/** The home screen, as the page has it. */
const home = (page) =>
    page.evaluate(() => {
        const launcher = document.getElementById("launcher");
        return {
            front: !document.getElementById("launcher-root").hidden,
            mode: launcher.dataset.mode,
            done: !document.getElementById("done").hidden,
            opened: !document.getElementById("mock-app").hidden || !document.getElementById("store-screen").hidden,
            keeps: Number(document.documentElement.dataset.keeps),
            air: document.querySelectorAll(".lx-air .ghost").length + launcher.querySelectorAll(".slot.lifted, .slot.held").length + (launcher.dataset.drag ? 1 : 0),
            confirm: !document.getElementById("confirm").hidden,
            folder: !document.getElementById("folder").hidden,
        };
    });
/** The page has drawn what the last press brought. */
const painted = (page) => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
/** What a try to arrange brings: the line, or arranging. False: neither came. */
const brought = (page) => shows(page, () => Boolean(document.getElementById("lx-fixed")) || document.getElementById("launcher").dataset.mode === "edit");
const lineGone = (page) => page.waitForSelector(LINE, { state: "detached", timeout: 5000 }).then(() => true, () => false);
/** A place of the home screen where nothing stands. */
const emptyPlace = (page) =>
    page.evaluate(() => {
        const pager = document.getElementById("pager").getBoundingClientRect();
        const x = pager.left + pager.width / 2;
        for (let y = pager.bottom - 30; y > pager.top + 30; y -= 30) {
            const hit = document.elementFromPoint(x, y);
            if (hit?.closest("#pager") && !hit.closest(".slot")) return { x, y };
        }
        return null;
    });
/**
 * A long press on an icon in sight: a finger's where one can be injected (a phone, in Chromium), the mouse's
 * elsewhere. Held until it brings the line or arranging, then let go. Says how long that took (null: the icon is not
 * in sight).
 */
const longPress = async (t, as, key) => {
    const { page } = t;
    const at = await seen(t, icon(key), `${NAMES[key] ?? key}'s icon`);
    if (!at) return null;
    const cdp = as.touch && engine === "chromium" ? await page.context().newCDPSession(page) : null;
    const from = Date.now();
    if (cdp) await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: at.x, y: at.y, id: 1 }] });
    else {
        await page.mouse.move(at.x, at.y);
        await page.mouse.down();
    }
    const came = await brought(page);
    const took = Date.now() - from;
    if (cdp) {
        await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
        await cdp.detach();
    } else await page.mouse.up();
    await painted(page);
    return { came, took, finger: Boolean(cdp) };
};
/** From Settings back to the home screen (the mock's own way there). */
const backHome = async (t) => (await pressOn(t, "#mock-settings", `the mock's "Settings" (it leads back to the home screen)`)) && (await shows(t.page, () => !document.getElementById("launcher-root").hidden));
/** Settings, "General", is in front with the whole reason beside the choices it turns off. */
const wholeReason = async (t, kind) => {
    const { page } = t;
    await shows(page, () => !document.getElementById("settings").hidden);
    const [shown, why] = [await choices(page), await reason(page)];
    return (await page.evaluate(() => !document.getElementById("settings").hidden)) && shown.order === "Dark,Auto,Light" && shown.off === 3 && why === WHOLE_REASON[kind] && Boolean(await seen(t, "#settings #settings-off", "the whole reason", false));
};

/**
 * THE HOME SCREEN WHERE THE SETTINGS CANNOT BE CHANGED (`kind`: a later version wrote them, or what the file holds is
 * no record). `whole`: all of it; otherwise the long press and its line alone.
 */
const notArranged = async (t, as, kind, whole) => {
    const { page } = t;
    if (!(await until(t, `s.state === "${kind}"`, "the settings, read"))) return;
    const [a, b] = await order(page);
    let now = await home(page);
    check(now.front && now.mode === "normal" && (await fixedLine(page)) === null, `the home screen is in front as ever, and nothing is said before the person tries to arrange (${now.mode})`);

    // ---- a long press ----
    const pressed = await longPress(t, as, a);
    if (!pressed) return;
    let line = await fixedLine(page);
    now = await home(page);
    check(pressed.came && now.mode === "normal" && !now.done && same(await badgesShown(page), []), `a long press on an icon starts no arranging: no "Done", no badge on an icon (${now.mode}, ${(await badgesShown(page)).length} badges)`);
    check(!!line && line.all === 1 && line.why === FIXED[kind], `it says why, once (${line ? `${line.all}: ${line.why}` : "nothing"})`);
    check(!!line && line.oneLine && line.held, `in ONE line, inside its own box (${line ? `one line ${line.oneLine}, inside ${line.held}` : "nothing"})`);
    check(!!line && same(line.presses, [GO]), `with ONE press beside it, "${GO}" (${line ? line.presses.join(", ") : "nothing"})`);
    check(pressed.took >= 400, `it comes with the long press, not at the touch (${pressed.took} ms)`);
    check(Boolean(await seen(t, `${LINE} [role="status"]`, "the line", false)) && Boolean(await seen(t, `${LINE} button`, `the line's "${GO}"`)), "the line and its press are in sight, whole");
    // (A finger that is lifted after a long press makes no press of it in any case: said of the mouse's alone.)
    if (!pressed.finger) check(!now.opened, `the long press opened nothing (${now.opened})`);
    await t.picture(`fixed-${kind}`);
    if (!whole) return;

    // ---- a press on empty space takes the line away ----
    const space = await emptyPlace(page);
    if (space) await page.mouse.click(space.x, space.y);
    await lineGone(page);
    now = await home(page);
    check(!!space && (await fixedLine(page)) === null && now.mode === "normal" && !now.opened, `a press on empty space takes the line away, and does nothing else (${now.mode})`);

    if (!as.touch) {
        // ---- the mouse's second button; Escape ----
        const second = await seen(t, icon(b), `${NAMES[b]}'s icon`);
        if (!second) return;
        await page.mouse.click(second.x, second.y, { button: "right" });
        await brought(page);
        await painted(page);
        [line, now] = [await fixedLine(page), await home(page)];
        check(line?.why === FIXED[kind] && line.all === 1 && now.mode === "normal" && !now.opened, `the mouse's second button on an icon: the same line, nothing arranged, nothing opened (${line?.why ?? "nothing"}, ${now.mode})`);
        await page.keyboard.press("Escape");
        await lineGone(page);
        check((await fixedLine(page)) === null && (await home(page)).front, "Escape takes the line away, and the home screen stays in front");

        // ---- the Space bar on an icon ----
        if (!(await pressOn(t, "#find", "the search field"))) return;
        // (WebKit, as macOS sets it, gives Tab to fields only and Option-Tab to every control.)
        await page.keyboard.press(engine === "webkit" ? "Alt+Tab" : "Tab");
        const on = await page.evaluate(() => document.activeElement?.closest(".slot")?.dataset.key ?? null);
        await page.keyboard.press("Space");
        await brought(page);
        await painted(page);
        [line, now] = [await fixedLine(page), await home(page)];
        check(on === a && line?.why === FIXED[kind] && now.mode === "normal" && now.air === 0 && !now.opened, `the Space bar on an icon: the same line; nothing is picked up, nothing opened (on ${on}: ${line?.why ?? "nothing"}, ${now.mode}, ${now.air} in the air)`);
    }

    // ---- a folder opens as ever; its name is no field, and the line stands under it ----
    if (!(await toScreenOf(t, FOLDER)) || !(await pressOn(t, icon(FOLDER), "the folder"))) return;
    await shows(page, () => !document.getElementById("folder").hidden && document.getElementById("folder-panel").getAnimations().length === 0);
    check(Boolean(await seen(t, "#folder-panel", "the open folder", false)), "a press opens a folder as ever");
    const name = await page.evaluate(() => {
        const field = document.getElementById("folder-name");
        return { off: field.disabled, value: field.value, says: document.getElementById(field.getAttribute("aria-describedby") ?? "")?.textContent ?? null };
    });
    line = await fixedLine(page, "folder-fixed");
    check(name.off && name.value === NAMES[FOLDER] && name.says === FIXED[kind], `the folder's name is off, and names the reason (${name.value}, off ${name.off}: ${name.says})`);
    check(!!line && line.all === 1 && line.why === FIXED[kind] && same(line.presses, [GO]), `under the name the same line stands, once, with its one press (${line ? `${line.all}: ${line.why}; ${line.presses.join(", ")}` : "nothing"})`);
    check(Boolean(await seen(t, '#folder-fixed [role="status"]', "the line under the folder's name", false)) && Boolean(await seen(t, "#folder-fixed button", `its "${GO}"`)), "that line and its press are in sight, whole");
    await t.picture(`fixed-${kind}-folder`);
    // (A person who presses the name and types: nothing takes it.)
    if (!(await pressOn(t, "#folder-name", "the folder's name"))) return;
    await page.keyboard.type("x");
    const typed = await page.evaluate(() => document.getElementById("folder-name").value);
    check(typed === NAMES[FOLDER], `typing changes nothing of the name (${typed})`);
    if (!as.touch) {
        const [inner] = await inFolderOrder(page);
        const app = await seen(t, inFolder(inner), "an app in the folder");
        if (!app) return;
        await page.mouse.click(app.x, app.y, { button: "right" });
        await painted(page);
        now = await home(page);
        check(now.mode === "normal" && now.folder && !now.opened, `the second button on an app in the folder starts no arranging either (${now.mode})`);
    }
    // (The folder is closed as ever: by Escape where the person just tried to arrange in it, so that no press comes
    // between that try and the screen under the folder; by a press beside it on a phone.)
    if (as.touch) await page.mouse.click(8, as.height / 2);
    else await page.keyboard.press("Escape");
    await shows(page, () => document.getElementById("folder").hidden);
    await painted(page);
    now = await home(page);
    check(now.keeps === 0 && (await fixedLine(page)) === null, `with the folder closed again nothing was handed to be kept, and no line is over the screen (${now.keeps} kept)`);

    // ---- the line's press leads to Settings, "General" ----
    if (!(await toScreenOf(t, a))) return;
    if (!(await longPress(t, as, a))) return;
    if (!(await pressOn(t, `${LINE} button`, `the line's "${GO}"`))) return;
    check(await wholeReason(t, kind), `the line's press leads to Settings, "General": the whole reason is there, in sight, beside the choices it turns off (${await reason(page)})`);
    if (kind === "later") {
        if (!(await backHome(t))) return;
        await painted(page);
        check((await fixedLine(page)) === null && (await home(page)).mode === "normal", "back on the home screen the line is not up any more");
        return;
    }
    // ---- no record: started anew there, and the home screen is arranged as ever ----
    if (!(await pressOn(t, PRESS, `"${ANEW}"`))) return;
    await page.waitForSelector(ASK, { timeout: 15000 }).catch(() => {});
    if (!(await pressOn(t, YES, `the question's "${ANEW}"`))) return;
    if (!(await until(t, 's.state === "own" && s.busy === false', "the new settings"))) return;
    if (!(await backHome(t))) return;
    const again = await longPress(t, as, a);
    if (!again) return;
    now = await home(page);
    check(again.came && now.mode === "edit" && (await fixedLine(page)) === null && Boolean(await seen(t, "#done", `"Done"`)), `with new settings a long press starts arranging as ever: "Done" is in sight, and no line (${now.mode})`);
};

/** The other writer: what the file holds is no record from now on (the page's address is that state's). */
const writtenElsewhere = async (t, to, state) => {
    await t.page.evaluate((to) => void (location.hash = to), to);
    return until(t, `s.state === "${state}"`, "what the file holds now, read");
};
/** The first icon is picked up by a long press with the mouse (the button stays down). Null: arranging did not start. */
const pickedUp = async (t, key) => {
    const { page } = t;
    const at = await seen(t, icon(key), `${NAMES[key]}'s icon`);
    if (!at) return null;
    await page.mouse.move(at.x, at.y);
    await page.mouse.down();
    if (await shows(page, () => document.getElementById("launcher").dataset.mode === "edit")) return at;
    check(false, "arranging never started where the settings can be changed");
    return null;
};
const turnsWhileArranged = async (t) => {
    const { page } = t;
    if (!(await until(t, 's.state === "own"', "the settings, read"))) return;
    const start = await screensOf(page);
    const [a, b] = await order(page);
    // (The first icon is moved past the second, and the question about removing an app is brought up: arranged, and not kept.)
    const at = await pickedUp(t, a);
    if (!at) return;
    const to = await page.evaluate((key) => document.querySelector(`#track .slot[data-key="${key}"]`).getBoundingClientRect().toJSON(), b);
    await page.mouse.move(to.left + to.width * 0.86, at.y, { steps: 12 });
    await shows(page, ([key, left]) => Math.abs(document.querySelector(`#track .slot[data-key="${key}"]`).getBoundingClientRect().left - left) < 1, [b, at.x - to.width / 2]);
    await page.mouse.up();
    await shows(page, () => !document.querySelector(".lx-air .ghost"));
    if (!(await pressOn(t, `#track .slot[data-key="${b}"] .badge`, `the badge on ${NAMES[b]}'s icon`))) return;
    await shows(page, () => !document.getElementById("confirm").hidden);
    let now = await home(page);
    if ((await order(page))[0] !== b || !now.confirm || now.keeps !== 0) return void check(false, `the icons could not be arranged to begin with (${(await order(page)).slice(0, 2)}, ${now.confirm}, ${now.keeps})`);

    if (!(await writtenElsewhere(t, "#fixed-refused", "refused"))) return;
    await page.waitForSelector(LINE, { timeout: 5000 }).catch(() => {});
    await painted(page);
    now = await home(page);
    let line = await fixedLine(page);
    check(now.mode === "normal" && !now.done && same(await badgesShown(page), []), `arranging ends there: no "Done", no badge on an icon (${now.mode})`);
    check(!now.confirm, `the question about removing an app is gone with it (${now.confirm})`);
    check(same(await screensOf(page), start) && now.keeps === 0, `what was arranged and not kept is let go: the icons stand as they were, and nothing is handed to be kept (${(await order(page)).slice(0, 2)}, ${now.keeps} kept)`);
    check(!!line && line.all === 1 && line.why === FIXED.refused, `and the line says why (${line?.why ?? "nothing"})`);
    // (To Settings by the line's press and back: the line does not come again by itself.)
    if (!(await pressOn(t, `${LINE} button`, `the line's "${GO}"`))) return;
    check(await wholeReason(t, "refused"), `the line's press leads to Settings, "General", with the whole reason (${await reason(page)})`);
    if (!(await backHome(t))) return;
    await painted(page);
    check((await fixedLine(page)) === null, "back on the home screen the line does not come again by itself");
    // (The line is up, and the file is written from elsewhere once more: settings that can be changed.)
    if (!(await longPress(t, DESK, a))) return;
    line = await fixedLine(page);
    if (!(await writtenElsewhere(t, "#fixed", "own"))) return;
    await lineGone(page);
    check(line?.why === FIXED.refused && (await fixedLine(page)) === null, `once the settings can be changed again the line goes by itself (it was: ${line?.why ?? "nothing"})`);
    // (And no record once more: the line that was up before is not up again by itself.)
    if (!(await writtenElsewhere(t, "#fixed-refused", "refused"))) return;
    await painted(page);
    check((await fixedLine(page)) === null && (await home(page)).mode === "normal", "where the settings cannot be changed once more, nothing is said before the person tries again");
};
const turnsInTheAir = async (t) => {
    const { page } = t;
    if (!(await until(t, 's.state === "own"', "the settings, read"))) return;
    const start = await screensOf(page);
    const [a] = await order(page);
    const at = await pickedUp(t, a);
    if (!at) return;
    await page.mouse.move(at.x + 60, at.y + 40, { steps: 6 });
    if (!(await shows(page, () => Boolean(document.querySelector(".lx-air .ghost"))))) return void check(false, "the icon could not be taken into the air to begin with");

    if (!(await writtenElsewhere(t, "#fixed-refused", "refused"))) return;
    await page.waitForSelector(LINE, { timeout: 5000 }).catch(() => {});
    await painted(page);
    let now = await home(page);
    check(now.mode === "normal" && now.air === 0, `the icon in the air is let go where it stood, and arranging ends (${now.mode}, ${now.air} in the air)`);
    // (The hand moves on and lets go: there is nothing in it.)
    await page.mouse.move(at.x + 260, at.y + 120, { steps: 8 });
    await page.mouse.up();
    await painted(page);
    now = await home(page);
    const line = await fixedLine(page);
    check(same(await screensOf(page), start) && now.air === 0 && !now.opened && line?.why === FIXED.refused, `letting go moves nothing and opens nothing; the line says why (${(await order(page)).slice(0, 2)}, ${line?.why ?? "nothing"})`);
};
const turnsWhileNamed = async (t) => {
    const { page } = t;
    if (!(await until(t, 's.state === "own"', "the settings, read"))) return;
    if (!(await toScreenOf(t, FOLDER)) || !(await pressOn(t, icon(FOLDER), "the folder"))) return;
    await shows(page, () => !document.getElementById("folder").hidden && document.getElementById("folder-panel").getAnimations().length === 0);
    if (!(await pressOn(t, "#folder-name", "the folder's name"))) return;
    await page.keyboard.type("x");
    // (Enter ends the typing; the folder stays open, named as typed, and nothing is handed to be kept before it closes.)
    await page.keyboard.press("Enter");
    const typed = await page.evaluate(() => document.getElementById("folder-name").value);
    if (typed === NAMES[FOLDER] || (await home(page)).keeps !== 0) return void check(false, `the folder could not be named to begin with (${typed})`);

    if (!(await writtenElsewhere(t, "#fixed-refused", "refused"))) return;
    await page.waitForSelector("#folder-fixed", { timeout: 5000 }).catch(() => {});
    await painted(page);
    const name = await page.evaluate(() => ({ off: document.getElementById("folder-name").disabled, value: document.getElementById("folder-name").value }));
    const line = await fixedLine(page, "folder-fixed");
    check(name.value === NAMES[FOLDER] && name.off, `the name that was typed and not kept is let go: the folder is named as it was, and its name is off (${name.value}, off ${name.off})`);
    check(line?.why === FIXED.refused && line.all === 1, `the line under it says why, and none is over the folder (${line ? `${line.all}: ${line.why}` : "nothing"})`);
    // (Closed by Escape: no press comes between the turn and the screen under the folder.)
    await page.keyboard.press("Escape");
    await shows(page, () => document.getElementById("folder").hidden);
    await painted(page);
    const now = await home(page);
    check(now.keeps === 0 && (await fixedLine(page)) === null, `with the folder closed nothing was handed to be kept, and no line comes over the screen (${now.keeps} kept)`);
};

// ---- outside Settings, where the settings cannot be changed: the bar ----
/** The bar's question or offer, as the mock draws it, once it has come down to its place (null: no bar). */
const bar = async (page) => {
    await shows(page, () => document.getElementById("bar")?.getAnimations().length === 0);
    return page.evaluate(() => {
        const bar = document.getElementById("bar");
        if (!bar) return null;
        const [means, unkept] = [bar.querySelector("#host-means"), bar.querySelector("#host-unkept")];
        const words = document.createRange();
        words.selectNodeContents(bar);
        return {
            offer: bar.querySelector("#block-offer")?.textContent ?? null,
            said: bar.querySelector("#block-offer")?.getAttribute("role") ?? null,
            unkept: unkept?.textContent ?? null,
            under: !!means && !!unkept && unkept.getBoundingClientRect().top >= means.getBoundingClientRect().bottom - 0.5,
            presses: [...bar.querySelectorAll("button")].map((one) => `${one.dataset.do}: ${one.getAttribute("aria-label") ?? one.textContent}${one.disabled ? " (off)" : ""}`),
            // (The bar, everything in it, and every line of its words, inside the window.)
            inside: [bar, ...bar.querySelectorAll("*")]
                .map((one) => one.getBoundingClientRect())
                .concat([...words.getClientRects()])
                .every((box) => box.left >= -0.5 && box.top >= -0.5 && box.right <= innerWidth + 0.5 && box.bottom <= innerHeight + 0.5),
        };
    });
};
const ANSWERS = ["host-yes: Allow", "host-no: Don't allow"];
const hostAsked = async (t) => {
    const now = await bar(t.page);
    check(!!now && now.unkept === null, `where a "Don't allow" is kept the question says nothing more (${now ? now.unkept : "no bar"})`);
};
const hostAskedUnkept = async (t) => {
    const now = await bar(t.page);
    check(!!now && now.unkept === UNKEPT, `where a "Don't allow" cannot be kept the question says so before the press (${now?.unkept ?? "nothing"})`);
    check(!!now && now.under && Boolean(await seen(t, "#bar #host-unkept", "that line", false)), "that line stands under what allowing means, in sight");
    check(!!now && same(now.presses, ANSWERS) && now.inside, `both answers are there to press as ever, and nothing of the bar runs out of the window (${now ? `${now.presses.join(", ")}; inside ${now.inside}` : "no bar"})`);
    await t.picture("host-unkept");
};
const blockOffered = async (t, as) => {
    const now = await bar(t.page);
    check(!!now && now.offer === OFFER[as.touch ? "narrow" : "wide"] && same(now.presses, ["block-yes: Block", "block-no: Not now"]), `where a block is kept the bar offers it: the question, "Block" and "Not now" (${now ? `${now.offer}; ${now.presses.join(", ")}` : "no bar"})`);
    await t.picture("block-offer");
};
const blockOff = async (t, as) => {
    const now = await bar(t.page);
    check(!!now && now.offer === OFFER_OFF[as.touch ? "narrow" : "wide"] && now.said === "status", `where no block is kept the bar says so, and why (${now ? `${now.offer}; ${now.said}` : "no bar"})`);
    check(!!now && same(now.presses, ["block-go: Settings", "block-no: Not now"]), `there is NO "Block" to press: one press leads to Settings, and "Not now" (${now ? now.presses.join(", ") : "no bar"})`);
    check(!!now && now.inside && Boolean(await seen(t, "#bar #block-offer", "the line", false)) && Boolean(await seen(t, '#bar [data-do="block-go"]', `"${GO}"`)), `the line and its press are in sight, and nothing of the bar runs out of the window (inside ${now?.inside})`);
    await t.picture("block-off");
};

const started = Date.now();
try {
    browser = await pw[engine].launch();
    for (const as of [DESK, PHONE]) {
        await part("no file", as, GENERAL, noFile);
        await part("written from elsewhere once", as, `${GENERAL}/retry`, retry);
        await part("written from elsewhere each time", as, `${GENERAL}/outrun`, outrun);
        await part("a later version's", as, `${GENERAL}/later`, laterBuild);
        await part("no record, somebody writes meanwhile", as, `${GENERAL}/refused-changed`, changedMeanwhile);
        await part("no record, the write is not taken", as, `${GENERAL}/refused-failed`, notTaken);
        await part("a newer version's", as, `${GENERAL}/refused-newer`, newerVersion);
    }
    for (const as of LOOKS)
        await part("no record, started anew", as, `${GENERAL}/refused`, async (t) => {
            await scheme(t, as);
            await startsAnew(t, as);
        });
    // ---- outside Settings, where the settings cannot be changed ----
    for (const as of LOOKS) {
        // (All of it in the two looks the other states are walked in; the other two for their pictures, and the line itself.)
        const whole = as === DESK || as === PHONE;
        await part("the home screen, a later version's settings", as, "#fixed-later", (t) => notArranged(t, as, "later", whole));
        await part("the home screen, no record", as, "#fixed-refused", (t) => notArranged(t, as, "refused", whole));
    }
    await part("the home screen, written from elsewhere while it is arranged", DESK, "", turnsWhileArranged);
    await part("the home screen, written from elsewhere with an icon in the air", DESK, "", turnsInTheAir);
    await part("the home screen, written from elsewhere while a folder is named", DESK, "", turnsWhileNamed);
    for (const as of LOOKS) {
        await part("the bar, a host asked for", as, "#host-ask", hostAsked);
        await part("the bar, a host asked for where no answer is kept", as, "#host-ask-unkept", hostAskedUnkept);
        await part("the bar, the offer to block an app", as, "#block-offer", (t) => blockOffered(t, as));
        await part("the bar, where no block is kept", as, "#block-offer-off", (t) => blockOff(t, as));
    }
} catch (error) {
    bad++;
    console.log(`FAIL ${engine}: the walk could not be run (${String(error?.message ?? error).split("\n")[0]})`);
} finally {
    await browser?.close().catch(() => {});
}
console.log(bad ? `\n${bad} RED` : `\nall ok (${((Date.now() - started) / 1000).toFixed(1)} s)`);
process.exit(bad ? 1 : 0);
