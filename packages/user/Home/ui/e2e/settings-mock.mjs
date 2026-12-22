// Walks SETTINGS, "GENERAL": how things look, kept as the account's settings record, in every state the record's file
// can be in, on the dummy hooks (mock-dist/index.html, built by `yarn mock`), headless, as a person would. And
// STARTING WITH NEW SETTINGS where what the file holds is no record: the one press, Home's question, and what each
// answer of the write shows.
//
//   node e2e/settings-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]
//
// ONE ENGINE A RUN. The page is loaded from file:// (no server, no port); anything else it asks for, of anywhere, is a
// fault. The states are the page's own addresses (src/launcher-mock.tsx): #settings/general, and under it /retry,
// /outrun, /later, /refused, /refused-changed, /refused-failed, /refused-newer. What is expected (every word a
// person reads) is written HERE, not read from the page. Each state at 1280x800 (light) and at 390x844 (dark, touch);
// starting anew in all four of those looks.
//
// THE WALK PRESSES ONLY WHAT IS IN SIGHT (launcher-steps.mjs `pressOn`), and waits for the thing itself: the page's
// own note of its settings (`data-settings` on the document), never a time.
//
// A check that fails is counted and the walk GOES ON ("== part n" is said where a part begins: the planted-fault
// runs, settings-faults.mjs, read every red). WALK_STOP=1: each part ends at its first check that fails instead.
// PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is installed or downloaded).
//
// WHAT THIS CANNOT SHOW: Home's page on a network (the vault, the Files app's write and its fuel: the dummy answers in
// their place); a real finger; real Safari (Playwright's WebKit is not Safari).
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { pressOn, seen } from "./launcher-steps.mjs";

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
/** Home's palette (dock.css): the ground of the page and of the question, in each scheme. */
const GROUND = { light: { page: "rgb(244, 245, 248)", card: "rgb(255, 255, 255)" }, dark: { page: "rgb(11, 13, 18)", card: "rgb(21, 25, 35)" } };

const PRESS = '#settings [data-do="settings-anew"]';
const ASK = "#settings-anew-ask";
const YES = `${ASK} [data-do="settings-anew-yes"]`;
const NO = `${ASK} [data-do="settings-anew-no"]`;
const look = (word) => `#settings [data-do="look-${word}"]`;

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
const part = async (name, as, state, steps) => {
    console.log(`== part ${++parts}`);
    where = `${engine} ${named(as)}, ${name}`;
    const context = await browser.newContext({ viewport: { width: as.width, height: as.height }, colorScheme: as.dark ? "dark" : "light", hasTouch: as.touch });
    const page = await context.newPage();
    const asked = [];
    const threw = [];
    page.on("request", (request) => void (request.url().startsWith("file:") || request.url().startsWith("data:") || asked.push(request.url())));
    page.on("pageerror", (error) => threw.push(String(error.message ?? error)));
    const t = { page, check, picture: async (word) => void (shots && (await page.screenshot({ path: path.join(shots, `${engine}-${as.width}-${as.dark ? "dark" : "light"}-${word}.png`) }))) };
    try {
        await page.goto(`${address}#settings/general${state}`);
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

const started = Date.now();
try {
    browser = await pw[engine].launch();
    for (const as of [DESK, PHONE]) {
        await part("no file", as, "", noFile);
        await part("written from elsewhere once", as, "/retry", retry);
        await part("written from elsewhere each time", as, "/outrun", outrun);
        await part("a later version's", as, "/later", laterBuild);
        await part("no record, somebody writes meanwhile", as, "/refused-changed", changedMeanwhile);
        await part("no record, the write is not taken", as, "/refused-failed", notTaken);
        await part("a newer version's", as, "/refused-newer", newerVersion);
    }
    for (const as of LOOKS)
        await part("no record, started anew", as, "/refused", async (t) => {
            await scheme(t, as);
            await startsAnew(t, as);
        });
} catch (error) {
    bad++;
    console.log(`FAIL ${engine}: the walk could not be run (${String(error?.message ?? error).split("\n")[0]})`);
} finally {
    await browser?.close().catch(() => {});
}
console.log(bad ? `\n${bad} RED` : `\nall ok (${((Date.now() - started) / 1000).toFixed(1)} s)`);
process.exit(bad ? 1 : 0);
