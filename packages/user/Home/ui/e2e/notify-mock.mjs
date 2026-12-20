// Walks THE SYSTEM'S NOTIFICATIONS AND THE SWITCHES on the dummy hooks (mock-dist/index.html, built by `yarn mock`),
// headless, as a person would: the switch "Notifications" at the top of the list of alerts while they were never
// asked, the browser's own question, the same switch in Settings with one switch for each app under it, and what is
// raised while the window is out of sight; at a wide window and on a phone, in light and in dark. Then a person who
// refuses the browser's question, and a browser that has no such notifications. And where every app REFUSED Home's
// question at first (the page's `#badges-none`): what an app says after it has said what it holds is raised.
//
//   node e2e/notify-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]
//
// ONE ENGINE A RUN. The page is loaded from file:// (no server, no port); anything else it asks for, of anywhere, is a
// fault. The steps are notify-steps.mjs; what they expect of the sample is written HERE, not read from the page.
//
// THE BROWSER AND THE SYSTEM AROUND THE PAGE ARE PLAYED (`played`, put in before the page's own code runs), the same in
// both engines: the browser's `Notification` (its word for the permission, which it keeps across loads as a browser
// does; its own question, which stays up until the walk answers it as the person would; and what was raised), and
// whether the window is in sight (`document.visibilityState`, with the browser's own event when it changes). No real
// notification is raised, and no display is touched. A press on a notification is played by calling what the page
// hung on it.
//
// WHO IS SIGNED IN is made anew at each run (names.mjs): each kind of part is walked by an account whose name is
// READABLE from its number and by one whose name is HASHED. The names are said in the first lines, and stand in no
// check's words.
//
// The apps and the chain are played by the strip at the page's foot ("Badges": "Notice", "Block", "Away"; and
// "Settings", this page's way to Home's settings): those presses are the world's, not a person's in Home, and are not
// counted as such.
//
// A check that fails is counted and the walk GOES ON (the planted-fault runs, notify-faults.mjs, read them all; "== part
// n" is said where a part begins). WALK_STOP=1: each part ends at its first check that fails instead. PLAYWRIGHT_CORE:
// a folder that holds node_modules/playwright-core (nothing is installed or downloaded).
//
// WHAT THIS CANNOT SHOW: the browser's real question and the system's real notification (how each looks, and that a
// press on a real one brings the window forward: the page calls `window.focus()`, which is counted, and a browser may
// do with it what it will). A browser that raises notifications only through its service worker (Chrome on Android):
// the page raises none there. Home's page on a network. Real Safari: Playwright's WebKit is not Safari.
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { hashedName, kindOf, numberText, readableName } from "../../../Tokens/ui/e2e/names.mjs";
import { pressOn, until } from "./launcher-steps.mjs";
import { none, refused, unanswered, walk } from "./notify-steps.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, file = path.join(here, "..", "mock-dist", "index.html"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/notify-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]");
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
const NAMES = { tokens: "Wallet", mail: "Mail", chat: "Chat", ipfs: "Files", forum: "Forum", exchange: "Exchange", appstore: "App Store", profiles: "Profile", contacts: "Contacts", psitube: "PsiTube", vserver: "Resources", accounts: "Accounts", config: "Config", teams: "Teams", invite: "Invite", activity: "Activity" };
const BIG = "9007199254740993";
const SAMPLE = {
    /** The person's apps, in the order the store lists them: each has a switch. */
    apps: ["tokens", "mail", "chat", "ipfs", "forum", "exchange", "appstore", "profiles", "contacts", "psitube", "vserver", "accounts", "config", "teams", "invite", "activity"],
    /** How many of them say a count when the sample is first shown. */
    counting: 7,
    /** What stands on the icons of the first screen. */
    counts: { tokens: "3", chat: "12", exchange: "1", mail: "999+" },
    /** The notices nobody has seen, and the list as it is first opened. */
    unseen: 6,
    rows: [
        ["tokens", "41"],
        ["chat", BIG],
        ["accounts", "7"],
        ["mail", "7"],
        ["teams", "3"],
        ["tokens", "38"],
    ],
    /** What arrives at "Notice" (and at "Away"), each in its turn, in a block 45 seconds after the one before; then the four again, with the next ids. The third is written as markup, the fourth is two lines of 80 characters. */
    arrivals: [
        { app: "tokens", id: "100", title: "3.50 USD from dave4", text: "Waiting for you to accept", path: "/pending" },
        { app: "accounts", id: "101", title: "choir7 needs your signature", text: "carol3 asks you to approve a payment", path: "/requests" },
        { app: "contacts", id: "102", title: `<b id="planted">Allow</b>`, text: `<img src="x" alt="planted"> <script>document.title = "planted"</script>`, path: "/added" },
        { app: "psitube", id: "103", title: "Your upload “Harvest day at the community garden, part two of three” is now live", text: "It took eleven minutes to prepare, and the people who follow you were told of it", path: "/watch" },
    ],
    /** Exchange's notice is stamped ten minutes after the sample's time: held back until the chain's time has reached it ("Block" is ten minutes of blocks). */
    held: { app: "exchange", title: "Order filled", text: "Sold 10.0000 psi at 2.10" },
    /** Not seen once the list was opened and five more came: the four arrivals and the one held back. */
    raisedUnseen: 5,
    /** The name over the apps' switches. */
    group: "Badges and alerts",
    /** The seventh arrival, which is raised once the device's switch is on again. */
    again: { app: "contacts" },
    /**
     * The app that is switched off, after the first four arrivals, the one held back, and then three more (its own
     * 104, Accounts' 105, Contacts' 106): what the bell says without it; the list without it, the newest first; and,
     * once it is on again, its count (3 and its two arrivals), how many of its notices were not seen (its two
     * arrivals), and its rows.
     */
    switched: {
        app: "tokens",
        unseenWithout: 6,
        listWithout: [
            ["contacts", "106"],
            ["accounts", "105"],
            ["exchange", "9"],
            ["psitube", "103"],
            ["contacts", "102"],
            ["accounts", "101"],
            ["chat", BIG],
            ["accounts", "7"],
            ["mail", "7"],
            ["teams", "3"],
        ],
        countAgain: "5",
        unseenAgain: 2,
        rowsAgain: ["104", "100", "41", "38"],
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

/**
 * THE BROWSER AND THE SYSTEM, PLAYED (it runs in the page, before the page's own code, at every load). `permission`:
 * the browser's word when the walk begins ("default": never asked); `none`: a browser with no such notifications.
 * What the walk reads and does is `window.__played`.
 */
const played = ({ permission, none }) => {
    const play = (window.__played = { hidden: false, prompts: 0, raised: [], forward: 0, reply: null });
    Object.defineProperty(Document.prototype, "visibilityState", { configurable: true, get: () => (play.hidden ? "hidden" : "visible") });
    Object.defineProperty(Document.prototype, "hidden", { configurable: true, get: () => play.hidden });
    play.sight = (hidden) => {
        play.hidden = hidden;
        document.dispatchEvent(new Event("visibilitychange"));
    };
    const focus = window.focus.bind(window);
    window.focus = () => {
        play.forward++;
        focus();
    };
    if (none) {
        delete window.Notification;
        return;
    }
    // (A browser keeps its word for a site across loads: here, beside what the page itself keeps.)
    const KEPT = "walk.played.permission";
    class Played {
        static get permission() {
            return localStorage.getItem(KEPT) ?? permission;
        }
        static requestPermission() {
            play.prompts++;
            return new Promise((done) => {
                play.reply = (word) => {
                    play.reply = null;
                    if (word !== "default") localStorage.setItem(KEPT, word);
                    done(Played.permission);
                };
            });
        }
        constructor(title, options = {}) {
            this.title = title;
            this.body = options.body;
            this.tag = options.tag;
            this.onclick = null;
            this.closed = false;
            play.raised.push(this);
        }
        close() {
            this.closed = true;
        }
    }
    window.Notification = Played;
};

const noted = (page) => page.evaluate(() => JSON.parse(document.documentElement.dataset.badges));
/** The page is loaded, and has heard every app that says a count. */
const ready = async (page, counting) => {
    await page.waitForFunction(() => document.documentElement.dataset.ready === "1", null, { timeout: 5000 });
    await until(page, (counting) => Object.keys(JSON.parse(document.documentElement.dataset.badges).counts).length >= counting && Boolean(document.querySelector("#track .slot")), counting);
};
/** A person's browser at the page, and what the steps need of this runner. */
const open = async (browser, { width, height, scheme = "light", touch = false, tag, who, device, state = "", counting = SAMPLE.counting }) => {
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: 2, hasTouch: touch, isMobile: false });
    await context.addInitScript(played, device);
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
    await page.goto(`${address}#${state}as/${encodeURIComponent(who.me)}`);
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
        meAgain: numberText(who.me),
        picture: async (name) => {
            if (shots) await page.screenshot({ path: path.join(shots, `${engine}-${tag}-${name}.png`) });
        },
        badges: () => noted(page),
        state: () => page.evaluate(() => JSON.parse(document.documentElement.dataset.open)),
        sentTo: (app) => page.evaluate((selector) => document.querySelector(`${selector} .mock-place`)?.textContent ?? "", frame(app)),
        homeShown: () => until(page, () => !document.getElementById("launcher-root").hidden && document.getElementById("mock-app").hidden && document.getElementById("store-screen").hidden && !!document.querySelector("#track .slot .launch")),
        goHome: async () => (await pressOn(t, "#mock-app-back", `the way back ("Home")`)) && (await t.homeShown()),
        // (Loaded anew, whatever the address was: the same address with another fragment is not a new page by itself.)
        again: async (account, counting) => {
            await page.goto(`${address}#as/${encodeURIComponent(account)}`);
            await page.reload();
            await ready(page, counting);
        },
        asked: async () => dialogs + (context.pages().length - 1) + (await page.evaluate(() => document.querySelectorAll("#bg-ask, #signed-ask").length)),
        world: {
            notice: () => strip("badges", "mock-notice", "Notice"),
            block: () => strip("badges", "mock-block", "Block"),
            away: () => strip("badges", "mock-away", "Away"),
            settings: () => strip("page", "mock-settings", "Settings"),
        },
        device: {
            prompts: () => page.evaluate(() => window.__played.prompts),
            waiting: () => page.evaluate(() => typeof window.__played.reply === "function"),
            answer: (word) => page.evaluate((word) => window.__played.reply?.(word), word),
            raised: () => page.evaluate(() => window.__played.raised.map((one) => ({ title: one.title, body: one.body, tag: one.tag, closed: one.closed }))),
            pressRaised: (n) => page.evaluate((n) => window.__played.raised[n]?.onclick?.(new Event("click")), n),
            hide: () => page.evaluate(() => window.__played.sight(true)),
            show: () => page.evaluate(() => window.__played.sight(false)),
            forward: () => page.evaluate(() => window.__played.forward),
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

/** Who walks: an account whose name its number reads back, and one whose number is a hash of its name. */
const readable = { me: readableName("nf5") };
const hashed = { me: hashedName("nf5") };
const [DESK, PHONE] = [{ width: 1280, height: 900 }, { width: 390, height: 844, touch: true }];
const NEVER_ASKED = { permission: "default", none: false };
const HAS_NONE = { permission: "default", none: true };
/** A browser the person allowed before, and Home's switch never turned off: on. */
const ALLOWED = { permission: "granted", none: false };
/** The page where no app says a badge when Home asks: each refuses the question, and no icon has a count. */
const UNANSWERED = { state: "badges-none/", counting: 0 };

/** The parts of the walk: each a person's browser of its own, that has kept nothing. */
const parts = [
    part("1280 light, a readable name", { ...DESK, scheme: "light", tag: "desk-light", who: readable, device: NEVER_ASKED }, walk),
    part("390 dark, a hashed name", { ...PHONE, scheme: "dark", tag: "phone-dark", who: hashed, device: NEVER_ASKED }, walk),
    part("1280 dark, a hashed name", { ...DESK, scheme: "dark", tag: "desk-dark", who: hashed, device: NEVER_ASKED }, walk),
    part("390 light, a readable name", { ...PHONE, scheme: "light", tag: "phone-light", who: readable, device: NEVER_ASKED }, walk),
    part("1280 dark, refused, a readable name", { ...DESK, scheme: "dark", tag: "desk-dark-refused", who: readable, device: NEVER_ASKED }, refused),
    part("390 light, refused, a hashed name", { ...PHONE, scheme: "light", tag: "phone-light-refused", who: hashed, device: NEVER_ASKED }, refused),
    part("1280 light, a browser with no notifications, a hashed name", { ...DESK, scheme: "light", tag: "desk-light-none", who: hashed, device: HAS_NONE }, none),
    part("390 dark, a browser with no notifications, a readable name", { ...PHONE, scheme: "dark", tag: "phone-dark-none", who: readable, device: HAS_NONE }, none),
    part("1280 dark, every app refused Home's question at first, a readable name", { ...DESK, scheme: "dark", tag: "desk-dark-unanswered", who: readable, device: ALLOWED, ...UNANSWERED }, unanswered),
    part("390 light, every app refused Home's question at first, a hashed name", { ...PHONE, scheme: "light", tag: "phone-light-unanswered", who: hashed, device: ALLOWED, ...UNANSWERED }, unanswered),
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
    for (const who of [readable, hashed]) console.log(`== ${kindOf(who.me)}`);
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
