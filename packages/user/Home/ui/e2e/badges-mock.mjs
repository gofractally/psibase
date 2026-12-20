// Walks THE APPS' BADGES on the dummy hooks (mock-dist/index.html, built by `yarn mock`), headless, as a person would:
// the count on each icon, the bell by the account's name, the list it opens ("Alerts") and a press on one of its rows,
// at a wide window and on a phone, in light and in dark; then blocks in which nobody says anything, the list standing
// open (how long ago goes on by itself); then with nobody signed in, and where no app says a badge;
// then at a node that tells the page of no block: one that comes to while the page is open and later tells it again,
// and one the page starts at (each at a wide window and on a phone, by an account of each kind of name).
//
//   node e2e/badges-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]
//
// ONE ENGINE A RUN. The page is loaded from file:// (no server, no port); anything else it asks for, of anywhere, is a
// fault. The steps are badges-steps.mjs; what they expect of the sample (which app counts what, which notices, how
// long ago each is) is written HERE, not read from the page.
//
// WHO IS SIGNED IN is made anew at each run (names.mjs): the wide window in light and the phone in dark are walked by
// an account whose name is READABLE from its number, the wide window in dark and the phone in light by one whose name
// is HASHED, so that every step is played by both kinds. The names are said in the first lines, and stand in no check's
// words. An account is held to be the same as another BY ITS NUMBER.
//
// The apps and the chain are played by the strip at the page's foot ("Badges": "Notice", "Count", "Block", "Read";
// and "Ask", "Ends", "Acts", and "Network": Home's own host saying whether it is connected): those presses are the
// world's, not a person's in Home, and are not counted as such.
//
// A check that fails is counted and the walk GOES ON: every check that a fault turns red is said (the planted-fault
// runs, badges-faults.mjs, read them all; "== part n" is said where a part begins). WALK_STOP=1: each part ends at its
// first check that fails instead. PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is
// installed or downloaded); not set, it is looked for from the folder the walk is started in.
//
// WHAT THIS CANNOT SHOW: Home's page on a network (an app's own client plugin answering as that app's view, the
// chain's time as a node's blocks say it, an app's real page at the notice's place): the page here holds stand-ins.
// A notice with no place inside its app (the reader refuses such a value whole, so none is ever listed here). The
// system's own notifications and their switches: this walk's browser has no such notifications (taken away before the
// page's own code runs, the same in both engines), and notify-mock.mjs walks them. A real finger. Real Safari:
// Playwright's WebKit is not Safari.
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { hashedName, kindOf, numberText, readableName } from "../../../Tokens/ui/e2e/names.mjs";
import { agesAlone, notLive, nothingSaid, signedOut, startsNotLive, walk } from "./badges-steps.mjs";
import { intoSight, pressOn, until } from "./launcher-steps.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, file = path.join(here, "..", "mock-dist", "index.html"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/badges-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]");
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
const NAMES = { tokens: "Wallet", mail: "Mail", chat: "Chat", ipfs: "Files", forum: "Forum", exchange: "Exchange", appstore: "App Store", profiles: "Profile", contacts: "Contacts", psitube: "PsiTube", vserver: "Resources", accounts: "Accounts", config: "Config", teams: "Teams", invite: "Invite", activity: "Activity", names: "Names", "f:1": "Network" };
const BIG = "9007199254740993";
const SAMPLE = {
    /** The person's apps: each is asked for its badge. */
    apps: ["tokens", "mail", "chat", "ipfs", "forum", "exchange", "appstore", "profiles", "contacts", "psitube", "vserver", "accounts", "config", "teams", "invite", "activity"],
    /** How many of them say a count when the sample is first shown: the page has heard them all when it holds as many. */
    counting: 7,
    /** What stands on the icons of the first screen. Files says a count of none, Forum what is not a badge, the others nothing. */
    counts: { tokens: "3", chat: "12", exchange: "1", mail: "999+" },
    none: ["ipfs", "forum", "appstore", "profiles", "contacts", "psitube"],
    /** The folder (Resources 2, Accounts 1, Config nothing): its sum, and its sum once Accounts says one more. */
    folder: { key: "f:1", count: "3", later: "4" },
    inside: { vserver: "2", accounts: "1", config: null },
    /** The notices nobody has seen, and the list as it is first opened: the newest first across the apps. */
    unseen: 6,
    rows: [
        { app: "tokens", id: "41", ago: "now", title: "12.00 USD from carol3", text: "Waiting for you to accept" },
        { app: "chat", id: BIG, ago: "2m", title: "bob22", text: "Are we still on for Thursday?" },
        { app: "accounts", id: "7", ago: "5m", title: "bakery5 needs your signature", text: "bob22 asks you to approve a payment" },
        { app: "mail", id: "7", ago: "1h", title: "erin5", text: "Invoice for November" },
        { app: "teams", id: "3", ago: "3h", title: "Design", text: "3 new messages" },
        { app: "tokens", id: "38", ago: "3d", title: "5.0000 psi from bob22", text: "Waiting for you to accept" },
    ],
    /** What arrives at "Notice", each in a block 45 seconds after the one before: the third is written as markup, the fourth is two lines of 80 characters. */
    arrivals: [
        { app: "tokens", title: "3.50 USD from dave4", text: "Waiting for you to accept", count: "4" },
        { app: "accounts", title: "choir7 needs your signature", text: "carol3 asks you to approve a payment" },
        { app: "contacts", title: `<b id="planted">Allow</b>`, text: `<img src="x" alt="planted"> <script>document.title = "planted"</script>` },
        { app: "psitube", title: "Your upload “Harvest day at the community garden, part two of three” is now live", text: "It took eleven minutes to prepare, and the people who follow you were told of it" },
    ],
    /** The list opened after the first of them (the chain's time is 45 seconds on): each [app, id, how long ago]. */
    opened: [
        ["tokens", "100", "now"],
        ["tokens", "41", "1m"],
        ["chat", BIG, "2m"],
        ["accounts", "7", "5m"],
        ["mail", "7", "1h"],
        ["teams", "3", "3h"],
        ["tokens", "38", "3d"],
    ],
    /** Exchange's notice is stamped ten minutes after the sample's time: held back until the chain's time has reached it. */
    held: { app: "exchange", title: "Order filled" },
    /** The list after all four arrivals and ten minutes of blocks (the chain's time is 13 minutes on). */
    later: [
        ["exchange", "9", "3m"],
        ["psitube", "103", "10m"],
        ["contacts", "102", "10m"],
        ["accounts", "101", "11m"],
        ["tokens", "100", "12m"],
        ["tokens", "41", "13m"],
        ["chat", BIG, "15m"],
        ["accounts", "7", "18m"],
        ["mail", "7", "1h"],
        ["teams", "3", "3h"],
        ["tokens", "38", "3d"],
    ],
    /** The rows that are pressed: an app that is open behind Home, and one that is not; and the place inside the app each notice names. */
    pressed: [
        { app: "tokens", id: "41", title: "12.00 USD from carol3", place: "/pending/41" },
        { app: "chat", id: BIG, title: "bob22", place: "/with/bob22" },
    ],
    /** The app whose count "Count" changes, and what its icon carries after each. */
    counted: { app: "ipfs", says: ["1", "12", "999", "999+", null] },
    /** An app of the store's list that is not the person's. */
    added: "names",
    /**
     * At a node that tells the page of no block: after the first arrival the list opened is `opened`; then ten minutes
     * of blocks, and the list as it is opened after the next moment (the chain's time is 10 minutes 45 seconds on:
     * Exchange's notice, stamped at ten minutes, is given).
     */
    notLive: {
        second: [
            ["exchange", "9", "now"],
            ["tokens", "100", "10m"],
            ["tokens", "41", "11m"],
            ["chat", BIG, "12m"],
            ["accounts", "7", "15m"],
            ["mail", "7", "1h"],
            ["teams", "3", "3h"],
            ["tokens", "38", "3d"],
        ],
    },
    /**
     * Blocks in which nobody says anything, the list standing open: after ten minutes of them (Exchange's notice,
     * stamped at ten minutes, comes with those), and after ten minutes more, with which nothing comes.
     */
    alone: {
        first: [
            ["exchange", "9", "now"],
            ["tokens", "41", "10m"],
            ["chat", BIG, "12m"],
            ["accounts", "7", "15m"],
            ["mail", "7", "1h"],
            ["teams", "3", "3h"],
            ["tokens", "38", "3d"],
        ],
        second: [
            ["exchange", "9", "10m"],
            ["tokens", "41", "20m"],
            ["chat", BIG, "22m"],
            ["accounts", "7", "25m"],
            ["mail", "7", "1h"],
            ["teams", "3", "3h"],
            ["tokens", "38", "3d"],
        ],
    },
};

let bad = 0;
let where = "";
class Stopped extends Error {}
const check = (ok, what) => {
    if (!ok) bad++;
    console.log(`${ok ? "ok  " : "FAIL"} ${where}: ${what}`);
    if (!ok && STOP) throw new Stopped();
    return ok;
};

const noted = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.badges));
/** The page is loaded, and (where the sample's apps say counts) has heard every app that says one. */
const ready = async (page, counting) => {
    await page.waitForFunction(() => document.documentElement.dataset.ready === "1", null, { timeout: 5000 });
    if (counting) await until(page, (counting) => Object.keys(JSON.parse(document.documentElement.dataset.badges).counts).length >= counting && Boolean(document.querySelector("#track .slot")), counting);
};
/** A person's browser at the page, in the state its address opens (`hash`), and what the steps need of this runner. */
const open = async (browser, { width, height, scheme = "light", touch = false, hash = "", counting = 0, tag, who = {} }) => {
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: 2, hasTouch: touch, isMobile: false });
    // (A browser with no notifications of the system's: the list of alerts then has no switch for them, in either engine.)
    await context.addInitScript(() => {
        delete window.Notification;
    });
    const page = await context.newPage();
    const errors = [];
    let dialogs = 0;
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
    page.on("dialog", (dialog) => (dialogs++, dialog.dismiss().catch(() => {})));
    // (The page is one file: anything else asked for, of anywhere, is a fault.)
    page.on("request", (request) => {
        if (request.url().split("#")[0] !== address && !request.url().startsWith("data:")) errors.push(`a request went out: ${request.url()}`);
    });
    await page.goto(`${address}${hash}`);
    await ready(page, counting);
    const frame = (app) => `#mock-frames .mock-frame[data-frame="${app}"]`;
    /** A press on the strip at the page's foot (the world's, not a person's in Home): its other presses are turned to first, where the one wanted is not shown. */
    const strip = async (set, id, what) => {
        const badges = await page.evaluate(() => document.getElementById("mock-badges").getAttribute("aria-pressed") === "true");
        if (badges !== (set === "badges")) await pressOn(t, "#mock-badges", `the strip's "Badges"`);
        return pressOn(t, `#${id}`, `the strip's "${what}"`);
    };
    const t = {
        page,
        engine,
        check,
        errors,
        names: NAMES,
        sample: SAMPLE,
        narrow: width < 700,
        scheme,
        me: who.me,
        meAgain: who.me === undefined ? undefined : numberText(who.me),
        other: who.other,
        sameAccount: (a, b) => numberText(a) === numberText(b),
        picture: async (name) => {
            if (shots) await page.screenshot({ path: path.join(shots, `${engine}-${tag}-${name}.png`) });
        },
        badges: () => noted(page),
        state: () => page.evaluate(() => JSON.parse(document.documentElement.dataset.open)),
        sentTo: (app) => page.evaluate((selector) => document.querySelector(`${selector} .mock-place`)?.textContent ?? "", frame(app)),
        homeShown: () => until(page, () => !document.getElementById("launcher-root").hidden && document.getElementById("mock-app").hidden && document.getElementById("store-screen").hidden && !!document.querySelector("#track .slot .launch")),
        goHome: async () => (await pressOn(t, "#mock-app-back", `the way back ("Home")`)) && (await t.homeShown()),
        // (Loaded anew, whatever the address was: the same address with another fragment is not a new page by itself.)
        again: async (account) => {
            await page.goto(`${address}#as/${encodeURIComponent(account)}`);
            await page.reload();
            await ready(page, counting);
        },
        asked: async () => dialogs + (context.pages().length - 1) + (await page.evaluate(() => document.querySelectorAll("#bg-ask, #signed-ask").length)),
        effects: async () => {
            const badges = await noted(page);
            const said = await page.evaluate(() => ({ sent: document.documentElement.dataset.sent, read: document.documentElement.dataset.reads, layouts: document.documentElement.dataset.keeps }));
            return `${badges.asked.length} asks of the apps, sent ${said.sent}, read ${said.read}, ${said.layouts} layouts kept, seen ${badges.kept}`;
        },
        world: {
            notice: () => strip("badges", "mock-notice", "Notice"),
            count: () => strip("badges", "mock-count", "Count"),
            block: () => strip("badges", "mock-block", "Block"),
            read: () => strip("badges", "mock-read", "Read"),
            asks: () => strip("page", "mock-ask", "Ask"),
            ends: () => strip("page", "mock-over", "Ends"),
            acts: () => strip("page", "mock-acts", "Acts"),
            network: () => strip("page", "mock-net", "Network"),
            add: async (app) => {
                const add = `[data-store-app="${app}"] .app-add`;
                if (!(await pressOn(t, "#net", "the bar's network button")) || !(await pressOn(t, "#net-store", `"Get more apps"`))) return false;
                await until(page, () => !document.getElementById("store-screen").hidden && !!document.querySelector("#store-list .store-row"));
                if (!(await intoSight(t, add)) || !(await pressOn(t, add, `"Add" beside ${NAMES[app]}`))) return false;
                await until(page, (app) => document.querySelector(`[data-store-app="${app}"] .app-open`)?.textContent === "Open", app);
                return (await pressOn(t, "#store-back", `the way back ("Home")`)) && (await t.homeShown());
            },
        },
    };
    return { context, page, t };
};
const part = (name, options, steps) => async (browser) => {
    where = `${engine} ${name}`;
    const { context, t } = await open(browser, options);
    try {
        await steps(t);
    } finally {
        await context.close();
    }
};

/** Who walks: an account whose name its number reads back, one whose number is a hash of its name, and for each another account of the same kind. */
const readable = { me: readableName("bd7"), other: readableName("ot4") };
const hashed = { me: hashedName("bd7"), other: hashedName("ot4") };
const as = (who, state = "") => ({ hash: `#${state}as/${encodeURIComponent(who.me)}`, who, counting: SAMPLE.counting });
const [DESK, PHONE] = [{ width: 1280, height: 900 }, { width: 390, height: 844, touch: true }];

/** The parts of the walk: each a person's browser of its own, that has kept nothing. */
const parts = [
    part("1280 light, a readable name", { ...DESK, scheme: "light", tag: "desk-light", ...as(readable) }, walk),
    part("390 dark, a hashed name", { ...PHONE, scheme: "dark", tag: "phone-dark", ...as(hashed) }, walk),
    part("1280 dark, a hashed name", { ...DESK, scheme: "dark", tag: "desk-dark", ...as(hashed) }, walk),
    part("390 light, a readable name", { ...PHONE, scheme: "light", tag: "phone-light", ...as(readable) }, walk),
    part("1280 dark, blocks in which nobody says anything, the list open, a readable name", { ...DESK, scheme: "dark", tag: "desk-dark", ...as(readable) }, agesAlone),
    part("390 light, blocks in which nobody says anything, the list open, a hashed name", { ...PHONE, scheme: "light", tag: "phone-light", ...as(hashed) }, agesAlone),
    part("1280, nobody signed in", { ...DESK, hash: "#signed-out", tag: "desk-signed-out" }, signedOut),
    part("390 dark, no app says a badge", { ...PHONE, scheme: "dark", hash: "#badges-none", tag: "phone-none" }, nothingSaid),
    part("1280 light, the node comes to tell the page of no block, a readable name", { ...DESK, scheme: "light", tag: "desk-light", ...as(readable) }, notLive),
    part("390 dark, the node comes to tell the page of no block, a hashed name", { ...PHONE, scheme: "dark", tag: "phone-dark", ...as(hashed) }, notLive),
    part("1280 dark, the page starts at such a node, a hashed name", { ...DESK, scheme: "dark", tag: "desk-dark", ...as(hashed, "not-live/") }, startsNotLive),
    part("390 light, the page starts at such a node, a readable name", { ...PHONE, scheme: "light", tag: "phone-light", ...as(readable, "not-live/") }, startsNotLive),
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
    for (const who of [readable, hashed]) console.log(`== ${kindOf(who.me)}; the other account: ${kindOf(who.other)}`);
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
