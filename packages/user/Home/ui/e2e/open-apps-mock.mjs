// Walks THE OPEN APPS IN THE NETWORK'S PANEL on the dummy hooks (mock-dist/index.html, built by `yarn mock`), headless,
// as a person would: the bar's first button, the list of the open apps and their closes, at a wide window and on a
// phone; and the order of a home screen that was never arranged, for somebody who had starred apps before.
//
//   node e2e/open-apps-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]
//
// ONE ENGINE A RUN. The page is loaded from file:// (no server, no port); anything else it asks for, of anywhere, is a
// fault. The steps are open-apps-steps.mjs; what they expect of the sample (its names, which apps are open, the
// orders) is written HERE, not read from the page.
//
// A check that fails is counted and the walk GOES ON: every check that a fault turns red is said (the planted-fault
// runs, open-apps-faults.mjs, read them all; "== part n" is said where a part begins). WALK_STOP=1: each part ends at
// its first check that fails instead. PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is
// installed or downloaded); not set, it is looked for from the folder the walk is started in.
//
// WHAT THIS CANNOT SHOW: Home's page on a network (the dock's own frames, an approval or a window on top of an app
// that is closed, what an app that was sending loses): the page here holds stand-ins. A real finger. Real Safari:
// Playwright's WebKit is not Safari.
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { pressOn, until } from "./launcher-steps.mjs";
import { phone, placed, wide } from "./open-apps-steps.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, file = path.join(here, "..", "mock-dist", "index.html"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/open-apps-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]");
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
const NETWORK = "Psibase";
const NAMES = { tokens: "Wallet", mail: "Mail", forum: "Forum" };
/** The apps that are open behind Home when the sample is first shown, the one most recently in front first. */
const OPEN = ["mail", "forum", "tokens"];
/** Never arranged, by somebody who had starred PsiTube, Activity and Forum, in that order: those, then the rest in the store's order. */
const STARRED = ["psitube", "activity", "forum", "tokens", "mail", "chat", "ipfs", "exchange", "appstore", "profiles", "contacts", "vserver", "accounts", "config", "teams", "invite"];
/** Arranged (the sample's layout), by somebody who had starred Polls first of all and got Names and Polls since: the layout, then the two in the store's order. */
const ARRANGED = ["tokens", "mail", "chat", "ipfs", "forum", "exchange", "appstore", "profiles", "contacts", "psitube", "f:1", "teams", "invite", "activity", "names", "polls"];

let bad = 0;
let where = "";
class Stopped extends Error {}
const check = (ok, what) => {
    if (!ok) bad++;
    console.log(`${ok ? "ok  " : "FAIL"} ${where}: ${what}`);
    if (!ok && STOP) throw new Stopped();
    return ok;
};

const ready = (page) => page.waitForFunction(() => document.documentElement.dataset.ready === "1" && document.querySelector("#track .slot"), null, { timeout: 5000 });
/** A person's browser at the page, in the state its address opens (`hash`), and what the steps need of this runner. */
const open = async (browser, { width, height, scheme = "light", touch = false, hash = "", tag }) => {
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: 2, hasTouch: touch, isMobile: false });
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
    const frame = (app) => `#mock-frames .mock-frame[data-frame="${app}"]`;
    const t = {
        page,
        engine,
        check,
        errors,
        names: NAMES,
        network: NETWORK,
        firstPlace: () => "Page 1",
        picture: async (name) => {
            if (shots) await page.screenshot({ path: path.join(shots, `${engine}-${tag}-${name}.png`) });
        },
        // (What the page holds of the open apps, as it notes it; `frames`: the stand-ins that are in the document.)
        state: () => page.evaluate(() => JSON.parse(document.documentElement.dataset.open)),
        place: (app) => page.evaluate((selector) => document.querySelector(`${selector} .mock-page`)?.textContent ?? "", frame(app)),
        moveOn: async (app) => {
            const was = await t.place(app);
            await pressOn(t, `${frame(app)} .mock-next`, `"Next page" in ${NAMES[app]}'s page`);
            await until(page, ([selector, was]) => (document.querySelector(`${selector} .mock-page`)?.textContent ?? was) !== was, [frame(app), was]);
        },
        homeShown: () => until(page, () => !document.getElementById("launcher-root").hidden && document.getElementById("mock-app").hidden && document.getElementById("store-screen").hidden && document.getElementById("here").textContent === "⌂Home" && !!document.querySelector("#track .slot .launch")),
        storeShown: () => until(page, () => !document.getElementById("store-screen").hidden && !!document.querySelector("#store-list .store-row")),
    };
    return { context, page, t };
};
const part = (name, options, steps) => async (browser) => {
    where = `${engine} ${name}`;
    const { context, page, t } = await open(browser, options);
    try {
        await steps(t, page);
    } finally {
        await context.close();
    }
};

/** The parts of the walk: each a person's browser of its own. */
const parts = [
    part("1280", { width: 1280, height: 900, tag: "1280" }, (t) => wide(t, OPEN)),
    part("390", { width: 390, height: 844, scheme: "dark", touch: true, tag: "390" }, (t) => phone(t, OPEN)),
    part("1280, starred and never arranged", { width: 1280, height: 900, hash: "#starred", tag: "starred" }, async (t) => {
        const order = await placed(t);
        check(JSON.stringify(order) === JSON.stringify(STARRED), `a home screen that was never arranged starts with the apps the person had starred, in their starred order, then the rest (${order.join(", ")})`);
        await t.picture("home-screen");
    }),
    part("1280, starred and arranged", { width: 1280, height: 900, hash: "#starred-arranged", tag: "arranged" }, async (t) => {
        const order = await placed(t);
        check(JSON.stringify(order) === JSON.stringify(ARRANGED), `a home screen the person arranged is as they arranged it, and the apps they got since stand at its end in the store's order, whatever was starred (${order.join(", ")})`);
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
