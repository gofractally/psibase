// Walks Home's launcher ON THE DUMMY HOOKS (mock-dist/index.html, built by `yarn mock`), headless, as a person would.
//
//   node e2e/launcher-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]
//
// ONE ENGINE A RUN. The page is loaded from file:// (no server, no port); anything else it asks for, of anywhere, is a
// fault. The steps are launcher-steps.mjs, the same that are walked in Home on a chain (launcher.mjs); what they
// expect of the sample (its names, its one lines, its order) is written HERE, not read from the page.
//
// A check that fails is counted and the walk GOES ON: every check that a fault turns red is said (the planted-fault
// runs, launcher-faults.mjs, read them all; "== part n" is said where a part begins, so that the first red of each
// part can be told from what followed it). WALK_STOP=1: each part ends at its first check that fails instead.
// PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is installed or downloaded); not set, it
// is looked for from the folder the walk is started in, as live.mjs looks for it.
//
// WHAT THIS CANNOT SHOW: how the wiggle and the drag feel; a real finger (Chromium's here is an injected one; WebKit
// takes none); real Safari (Playwright's WebKit is not Safari); anything of a network: this page has none.
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { calm, icon, intoSight, look, order, phone, pressOn, screensOf, seen, until, wide } from "./launcher-steps.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, file = path.join(here, "..", "mock-dist", "index.html"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/launcher-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]");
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
const NAMES = { tokens: "Wallet", mail: "Mail", chat: "Chat", ipfs: "Files", forum: "Forum", exchange: "Exchange", appstore: "App Store", profiles: "Profile", contacts: "Contacts", psitube: "PsiTube", vserver: "Resources", accounts: "Accounts", config: "Config", teams: "Teams", invite: "Invite", activity: "Activity", names: "Names" };
const LINES = { mail: "Letters to people on this network, sealed so that only the two of you can read them.", tokens: "Your tokens: send, receive, and what is waiting for you.", chat: "Private messages and small groups, sealed end to end." };
const PLAIN = ["tokens", "mail", "chat", "ipfs", "forum", "exchange", "appstore", "profiles", "contacts", "psitube", "vserver", "accounts", "config", "teams", "invite", "activity"];
const KEPT_START = [["tokens", "mail", "chat", "ipfs", "forum", "exchange", "appstore", "profiles", "contacts", "psitube", "f:1"], ["teams", "invite", "activity"]];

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
/** A person's browser at the page: the launcher in front, and what the steps need of this runner. */
const open = async (browser, { width, height, scheme = "light", touch = false, reduced = false, plain = true, tag }) => {
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: 2, hasTouch: touch, isMobile: false, reducedMotion: reduced ? "reduce" : "no-preference" });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
    // (The page is one file: anything else asked for, of anywhere, is a fault.)
    page.on("request", (request) => {
        if (request.url().split("#")[0] !== address && !request.url().startsWith("data:")) errors.push(`a request went out: ${request.url()}`);
    });
    await page.goto(`${address}${plain ? "#plain" : ""}`);
    await ready(page);
    const t = {
        page,
        engine,
        check,
        errors,
        store: STORE,
        names: NAMES,
        lines: LINES,
        start: PLAIN,
        addable: "names",
        picture: async (name) => {
            if (shots) await page.screenshot({ path: path.join(shots, `${tag}-${name}.png`) });
        },
        keeps: () => page.evaluate(() => Number(document.documentElement.dataset.keeps)),
        isOpen: (app) => until(page, (name) => !document.getElementById("mock-app").hidden && document.querySelector("#mock-app-body h1")?.textContent === name, NAMES[app]),
        anyOpen: () => page.evaluate(() => !document.getElementById("mock-app").hidden || !document.getElementById("store-screen").hidden),
        back: () => pressOn(t, "#mock-app-back", `the way back ("Home")`),
        storeOpen: async () => (await until(page, () => !document.getElementById("store-screen").hidden)) && Boolean(await seen(t, "#store-list .store-row", "the store's first row")) && (await page.evaluate(() => document.getElementById("here").textContent)) === "AApp Store",
        addInStore: async (app) => (await intoSight(t, `[data-store-app="${app}"] .app-add`)) && (await pressOn(t, `[data-store-app="${app}"] .app-add`, `"Add" beside ${NAMES[app]}`)) && (await until(page, (app) => document.querySelector(`[data-store-app="${app}"] .app-open`)?.textContent === "Open", app)),
        storeBack: async () => (await pressOn(t, "#store-back", `the way back ("Home")`)) && (await until(page, () => !document.getElementById("launcher-root").hidden)),
        // (The store's list says so: "Add" stands beside it again.)
        removed: (app) => until(page, (app) => document.querySelector(`[data-store-app="${app}"] .app-add`)?.textContent === "Add", app),
        offline: async (on) => {
            if ((await page.evaluate(() => document.getElementById("mock-net").getAttribute("aria-pressed"))) === String(on)) await pressOn(t, "#mock-net", `the mock's "Network"`);
        },
        reload: async () => {
            await page.reload();
            await ready(page);
        },
    };
    return { context, page, t };
};

/**
 * THE LOOK, light and then dark, in a browser of its own that shows the mock's sample (a folder, two pages): what a
 * look checks does not hang on where the walk before it left the page, nor the dark look on the light one.
 */
const looks = (size, tag) => async (browser) => {
    where = `${engine} ${size.width} light`;
    const { context, page, t } = await open(browser, { ...size, plain: false, tag });
    try {
        try {
            await look(t, "light");
        } catch (error) {
            if (error instanceof Stopped) throw error;
            check(false, `the walk could not go on: ${String(error?.stack ?? error).split("\n").slice(0, 3).join(" | ")}`);
        }
        await page.emulateMedia({ colorScheme: "dark" });
        await t.reload();
        where = `${engine} ${size.width} dark`;
        await look(t, "dark");
    } finally {
        await context.close();
    }
};

/** The parts of the walk: each a person's browser of its own. */
const parts = [
    async (browser) => {
        where = `${engine} 1280`;
        const { context, t } = await open(browser, { width: 1280, height: 900, tag: "1280" });
        try {
            await wide(t);
        } finally {
            await context.close();
        }
    },
    looks({ width: 1280, height: 900 }, "1280"),
    async (browser) => {
        where = `${engine} 390`;
        const { context, t } = await open(browser, { width: 390, height: 844, touch: true, tag: "390" });
        try {
            await phone(t);
        } finally {
            await context.close();
        }
    },
    looks({ width: 390, height: 844, touch: true }, "390"),
    async (browser) => {
        where = `${engine} 1280, motion reduced`;
        const { context, t } = await open(browser, { width: 1280, height: 900, reduced: true, tag: "calm" });
        try {
            await calm(t);
            check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
        } finally {
            await context.close();
        }
    },
    // THE MOCK'S OWN: what the page shows a person who has kept nothing (the sample: a folder, two pages), the bar,
    // and "Reset".
    async (browser) => {
        where = `${engine} 1280, the mock's own`;
        const { context, page, t } = await open(browser, { width: 1280, height: 900, plain: false, tag: "sample" });
        try {
            check(JSON.stringify(await screensOf(page)) === JSON.stringify(KEPT_START), "with nothing kept the mock shows its sample: two pages, the folder Network the last of the first");
            check((await page.evaluate(() => document.getElementById("here").textContent)) === "⌂Home", "the bar says Home");
            await t.picture("normal");
            const [first, second] = await order(page);
            const to = await page.evaluate((key) => document.querySelector(`#track .slot[data-key="${key}"]`).getBoundingClientRect(), second);
            const at = await seen(t, icon(first), "the first icon");
            await page.mouse.move(at.x, at.y);
            await page.mouse.down();
            await until(page, () => document.getElementById("launcher").dataset.mode === "edit");
            await page.mouse.move(to.left + to.width * 0.86, at.y, { steps: 12 });
            // (Let go once the second icon has made room.)
            await until(page, ([key, left]) => Math.abs(document.querySelector(`#track .slot[data-key="${key}"]`).getBoundingClientRect().left - left) < 1, [second, at.x - to.width / 2]);
            await page.mouse.up();
            await pressOn(t, "#done", `"Done"`);
            check((await order(page))[0] === second && (await t.keeps()) === 1, "an icon is moved and the layout kept");
            await pressOn(t, "#mock-reset", `the mock's "Reset"`);
            check(JSON.stringify(await screensOf(page)) === JSON.stringify(KEPT_START) && (await t.keeps()) === 0 && (await page.evaluate(() => localStorage.getItem("home.launcher.mock.v1"))) === null, `"Reset" puts the sample back and keeps nothing`);
            check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
        } finally {
            await context.close();
        }
    },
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
    for (const [n, part] of parts.entries()) {
        console.log(`== part ${n + 1}`);
        try {
            await part(browser);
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
