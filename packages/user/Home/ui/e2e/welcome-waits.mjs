// A WELCOME THAT WAITS, AND SETTINGS (gofractally/psibase#3293; Home's README, decision 21: "One that waits, waits for
// the first page, and Settings is not it"), in Chromium with a virtual passkey against a running node.
//
// A new account that was on its way somewhere when it signed up is taken there first, and its welcome WAITS for the
// next time the person is at the dock's own first page (desk.ts `welcomeLater`). Settings is at the dock's own address
// with a fragment and no app in front, as the first page is, and was taken for it: a press on "Settings" showed the
// welcome's first step and never Settings.
//
//   1. A visitor opens Home's address of the wallet, signed out: the dock takes the tab to the network's sign-in page.
//      They sign up there (the development provider, the invite's own page, the vault's window), and that window ends
//      in Home as the new account. BEFORE ANYTHING IS PRESSED THERE, Home has said whether a welcome applies to this
//      arrival (`window.__home.welcomeKnown`: the invite's record has answered by then), waited for as that state.
//      HELD: Home keeps a welcome that waits.
//   2. The account menu's "Settings", pressed while it waits. HELD: Settings is shown (the dock's own frame, at its
//      own address, no app in front), and the welcome still waits. Where a step of the welcome is in front instead,
//      the line says whose page it is and what it says.
//   3. The bar's network button, then "Home": Settings is left for the first page. HELD: a step of the welcome comes
//      in front, its page drawn. The line says which step, and what its page says.
//
// NOT COVERED: the welcome's own pages and their answers (home.mjs walks them); the browser's Back and Forward out of
// and into Settings, and a reload at Settings' address, while a welcome waits (desk.test.ts holds the rule they
// share, `waitingWelcomeFires`; no browser has walked them); a welcome that is borne out only while the person is at
// Settings (desk.ts `borneOutWelcomeDoes`: which comes first there is not a walk's to decide); a phone's width; WebKit.
//
//   PSIBASE_HOST=<host> [PLAYWRIGHT_CORE=<dir>] [CHROME=<executable>] [SHOTS=<dir>] node welcome-waits.mjs <https-port>
//
// PLAYWRIGHT_CORE: a directory that holds node_modules/playwright-core (none: the one this is run from). The browser
// must trust the node's certificate as the machine does: no certificate is pinned here. The chain must have sign-up
// open (the development provider). Headless Chromium only. It changes nothing of the chain but the one account it makes.
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { menuDrawnForGood, press, reds } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { carryOn } from "../../../Supervisor/ui/e2e/signup-steps.mjs";

const port = process.argv[2];
const host = process.env.PSIBASE_HOST;
if (!/^\d+$/.test(port ?? "") || !host) {
    console.error("usage: PSIBASE_HOST=<host> node welcome-waits.mjs <https-port>   (the chain to test against; there are no defaults)");
    process.exit(2);
}
// NOTHING ENDS THIS PROGRAM WITHOUT A LINE: a rejection that nobody awaited is said in a line of its own and counted
// as a failure. (Only its first line: under it Playwright's "Call log" repeats what the page was sent.)
const firstLine = (e) => String(e?.message ?? e).split("\n")[0].slice(0, 300);
let stray = 0;
process.on("unhandledRejection", (e) => {
    stray += 1;
    console.log(`FAIL a rejection that nobody awaited — ${firstLine(e)}`);
});
const { chromium } = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
// (A free name: letters and a digit.)
const rand = () => Array.from({ length: 5 }, () => "aeinorst"[Math.floor(Math.random() * 8)]).join("");
const A = `ww${rand()}${Math.floor(Math.random() * 10)}`;
const root = `${host}:${port}`;
const HOME = `https://home.${root}`;
/** Where the visitor is going when they sign up: an app every new account has. */
const WALLET = "tokens";
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true, args: ["--disable-features=LocalNetworkAccessChecks"] });
const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
// (The tab the person is on. A sign-up moves them to the vault's window, which is their tab from then on.)
let page = await context.newPage();

// ------------------------------------------------------------------ ears
const log = [];
const short = (url) => {
    try {
        const u = new URL(url);
        return `${u.host.split(".")[0]}${u.pathname}`;
    } catch {
        return String(url).slice(0, 60);
    }
};
const watch = (p) => {
    p.on("console", (m) => (m.type() === "error" || m.type() === "warning") && log.push(`[console.${m.type()} at ${short(p.url())}] ${m.text().slice(0, 300)}`));
    p.on("pageerror", (e) => log.push(`[page error at ${short(p.url())}] ${String(e?.message ?? e).slice(0, 300)}`));
};
watch(page);
context.on("page", watch);

// ------------------------------------------------------------------ steps
let passed = 0;
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
/** One step: "ok" with what it says, or "FAIL" with why, where each tab is and what it shows; the first failure ends the walk. */
const step = async (label, fn) => {
    const from = log.length;
    try {
        const out = await fn();
        passed += 1;
        console.log(`ok   ${label}${out ? ` — ${out}` : ""}`);
    } catch (e) {
        console.log(`FAIL ${label} — ${String(e?.message ?? e).slice(0, 2000)}`);
        let n = 0;
        for (const p of context.pages()) {
            if (shots) await p.screenshot({ path: `${shots}/fail-${n++}.png` }).catch(() => {});
            // (Home's own address is said whole: its fragment is Settings'. Any other page's fragment is not said.)
            const at = p.url().startsWith(`${HOME}/`) ? p.url() : p.url().replace(/#.*/, "#<fragment>");
            console.log(`     at ${at.slice(0, 200)}: "${(await p.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300)}"`);
        }
        for (const line of log.slice(from).slice(-25)) console.log(`     ${line}`);
        console.log(`\n${passed} passed, ${1 + stray} failed`);
        await browser.close();
        process.exit(1);
    }
};

// ------------------------------------------------------------------ Home, as a person uses it
/**
 * A PRESS, made where the thing is drawn, once it is at rest: the rules Home's walks press by
 * (packages/system/MultiAuth/ui/e2e/press.mjs). `scope`: the window's page, or an app's frame in Home. What those
 * rules say of a press in a line of their own (the thing was not in the window, or something else was drawn over it)
 * is the step's failure here. Answers what the thing says.
 */
const pressing = { tag: A, presses: 0 };
const pressSeen = async (scope, selector, what) => {
    const before = reds.length;
    const label = await press(pressing, page, scope, selector, what);
    check(reds.length === before, `a person could not have pressed it as it was drawn: ${reds.at(-1)}`);
    return label;
};
/** What a page, a frame or one thing in it says, as a person reads it: its words, a space between them. */
const wordsOf = async (scope, selector = "body") => (await scope.locator(selector).first().innerText()).replace(/\s+/g, " ").trim();
/** What Home has, in its own words (`window.__home`) and as its page is drawn: for a line that says why a wait ran out. */
const homeHas = () =>
    page.evaluate(() => {
        const h = window.__home;
        const drawn = (id) => {
            const made = document.getElementById(id);
            return !!made && !made.hidden && made.getClientRects().length > 0;
        };
        return JSON.stringify({ account: h?.account ?? null, welcome: h?.welcome ?? null, welcomeKnown: h?.welcomeKnown, active: h?.active ?? null, frames: h?.frames ?? [], settings: drawn("settings"), landing: drawn("desktop"), at: location.pathname + location.hash });
    });
/** A wait that ran out is the step's failure, in a line that says what was waited for and what Home has. */
const orSay = (wait, what) =>
    wait.catch(async (e) => {
        throw new Error(`${what} (${firstLine(e)}); Home has ${await homeHas().catch(() => "(not read)")}`);
    });
/** Home's frame of an app's page, once Home has drawn it (a frame is not drawn until its page has said hello). */
const drawnFrameOf = async (app, ms) => (await page.locator(`#stage > iframe[data-app="${app}"]:not([data-waiting])`).elementHandle({ timeout: ms })).contentFrame();
/** The tab's address in Home: its path and fragment. */
const addressNow = () => page.evaluate(() => location.pathname + location.hash);

// ------------------------------------------------------------------ the passkey
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
});

// ------------------------------------------------------------------ the walk
await step(`${A} SIGNS UP ON THE WAY TO THE WALLET: the sign-up ends in Home, and once Home has said whether a welcome applies it keeps one that waits`, async () => {
    // (The address as a link brings it: the tab is Home's once the browser has it, and Home goes on from there.)
    await page.goto(`${HOME}/@${WALLET}/`, { waitUntil: "commit" });
    // THE DOCK TAKES A VISITOR TO THE NETWORK'S SIGN-IN PAGE ITSELF (main.ts `sendVisitor`), with the place to come back to.
    await page.waitForURL((u) => u.host === `supervisor.${root}` && u.pathname === "/sign-in.html", { timeout: 60000 });
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 60000 });
    const way = await pressSeen(page, "#start-new:not([hidden]) #start-providers button >> nth=0", "the sign-in page: the way to a new account");
    // (Supervisor's e2e/signup-steps.mjs answers each page of a sign-up as a visitor does, to its end: the vault's
    // window, in Home. `visited`: every address that window was at.)
    const visitor = { context, page, cdp, authenticatorId, log: [], visited: [], hasPrf: true };
    await carryOn(visitor, A, { host: `home.${root}` });
    page = visitor.page;
    // (The invite's page, which says the account is made, is closed.)
    await visitor.invitePage?.close().catch(() => {});
    // HOME HAS SAID WHETHER A WELCOME APPLIES: the invite's record has answered, and a welcome that waits is kept.
    // Waited for as that state, for no longer than 30 s, with nothing pressed meanwhile. (Pressed sooner, whether Home
    // had kept it yet was a race.)
    await orSay(
        page.waitForFunction((who) => window.__home?.account === who && window.__home.welcomeKnown === "decided", A, { timeout: 30000 }),
        "the sign-up ended in Home, and in 30 s Home did not say whether a welcome applies",
    );
    const held = await page.evaluate(() => {
        const h = window.__home;
        return { front: h.active ?? null, welcome: h.welcome ? { later: h.welcome.later === true, step: h.welcome.step?.app ?? null } : null };
    });
    // HELD: a welcome that waits. (Without one there is nothing for the next step to press "Settings" over.)
    check(
        held.welcome?.later === true,
        `once Home had said whether a welcome applies, it kept ${held.welcome ? `a welcome under way${held.welcome.step ? `, at ${held.welcome.step}` : ""}` : "no welcome"}, and not one that waits; Home has ${await homeHas()}`,
    );
    // (Where the vault's window was sent: whether the arrival named where the visitor was going. Said, not held.)
    const arrival = visitor.visited.find((url) => url.startsWith(`${HOME}/`) && new URL(url).searchParams.has("welcome"));
    const next = arrival ? new URL(arrival).searchParams.get("next") : null;
    if (shots) await page.screenshot({ path: `${shots}/welcome-waits.png` });
    return `pressed: "${way}"; the arrival ${next ? `named where they were going (next=${next})` : "named no place they were going"}; in Home ${held.front ? `${held.front} is in front` : "no app is in front"}, at ${await addressNow()}, and Home keeps a welcome that waits`;
});

await step('"SETTINGS" WHILE THE WELCOME WAITS (gofractally/psibase#3293): the account menu\'s "Settings" shows Settings, and the welcome goes on waiting', async () => {
    // HOME'S ACCOUNT MENU, drawn for good (Home draws its rows anew whenever what they say changes), then "Settings".
    if (!(await page.locator("#panel-me.open").count())) await pressSeen(page, "#me", "Home's bar: the account's button");
    await page.waitForSelector("#panel-me.open", { timeout: 30000 });
    await menuDrawnForGood(page, "#panel-me.open", "Home's account menu");
    const pressed = await pressSeen(page, '#panel-me.open [data-do="me-settings"]:visible', 'the account menu: "Settings"');
    // ONE OF TWO, waited for as a state of Home and never as a time. SETTINGS: the dock's own frame is drawn, at its
    // own address, with no app in front, and the welcome still waits; answered as "". Or A STEP OF THE WELCOME: Home's
    // itinerary stands at an app, and that app is in front with a frame; answered as the app.
    const stands = await orSay(
        page.waitForFunction(
            () => {
                const h = window.__home;
                const at = h?.welcome?.step?.app;
                if (at) return h.active === at && h.frames.includes(at) ? { step: at } : null;
                const frame = document.getElementById("settings");
                return h && !h.active && h.welcome?.later === true && !!frame && !frame.hidden && frame.getClientRects().length > 0 && location.pathname === "/" && /^#settings(\/|$)/.test(location.hash) ? { step: "" } : null;
            },
            null,
            { timeout: 30000 },
        ),
        'in 30 s after "Settings" was pressed, neither Settings (with the welcome still waiting) nor a step of the welcome stood in front',
    );
    const { step: instead } = await stands.jsonValue();
    // (For the line of a failure: what the page that came in place of Settings says, where Home draws it in 20 s.)
    const says = instead
        ? await drawnFrameOf(instead, 20000).then(
              (shown) => wordsOf(shown),
              () => "(Home drew no frame of it in 20 s)",
          )
        : "";
    // HELD: Settings, and not the welcome.
    check(!instead, `"Settings" was pressed while a welcome waited, and Home shows ${instead}'s page of the welcome in place of Settings, at ${await addressNow()}: "${says.slice(0, 240)}"`);
    // (The account menu goes with a fade: what is pressed next is pressed with the menu gone.)
    await page.waitForFunction(() => getComputedStyle(document.getElementById("panel-me")).visibility === "hidden", null, { timeout: 20000 });
    const head = await wordsOf(page, "#settings #st-top, #settings #st-title");
    if (shots) await page.screenshot({ path: `${shots}/settings-while-welcome-waits.png` });
    return `pressed: "${pressed}"; Settings is shown ("${head}"), at ${await addressNow()}, with no app in front; the welcome still waits`;
});

await step('HOME, FROM SETTINGS: the bar\'s network button, then "Home"; the welcome that waited for the first page comes, a step of it in front', async () => {
    if (!(await page.locator("#panel-net.open").count())) await pressSeen(page, "#net", "Home's bar: the network's button");
    await page.waitForSelector("#panel-net.open", { timeout: 30000 });
    await menuDrawnForGood(page, "#panel-net.open", "Home's network menu");
    const pressed = await pressSeen(page, '#panel-net.open [data-do="desktop"]:visible', 'the network menu: "Home"');
    // HELD, waited for as a state of Home: its itinerary stands at an app, and that app is in front with a frame.
    const stands = await orSay(
        page.waitForFunction(
            () => {
                const h = window.__home;
                const at = h?.welcome?.step?.app;
                return at && h.active === at && h.frames.includes(at) ? { app: at, index: h.welcome.at } : null;
            },
            null,
            { timeout: 30000 },
        ),
        '"Home" was pressed at Settings while a welcome waited, and in 30 s no step of the welcome came in front',
    );
    const { app, index } = await stands.jsonValue();
    // AND ITS PAGE IS DRAWN: Home draws an app's frame once its page has said hello, and the page is whole once the
    // browser has loaded it, with its answer that skips (`#skip` in each app's welcome.html). Two states.
    const shown = await orSay(drawnFrameOf(app, 30000), `Home's welcome stands at ${app}, and in 30 s Home drew no frame of its page`);
    await orSay(shown.waitForFunction(() => document.readyState === "complete" && !!document.getElementById("skip"), null, { timeout: 30000 }), `${app}'s page of the welcome was not loaded whole, with its answer that skips, in 30 s`);
    // (The network menu goes with a fade.)
    await page.waitForFunction(() => getComputedStyle(document.getElementById("panel-net")).visibility === "hidden", null, { timeout: 20000 });
    const says = await wordsOf(shown);
    if (shots) await page.screenshot({ path: `${shots}/welcome-after-settings.png` });
    return `pressed: "${pressed}"; ${index === 0 ? "the welcome's first step" : `step ${index + 1} of the welcome`}, ${app}'s page, is in front at ${await addressNow()}: "${says.slice(0, 200)}"; ${pressing.presses} presses, each where the thing was drawn`;
});

console.log(`\n${passed} passed, ${stray} failed`);
console.log(`account: ${A}`);
await browser.close();
if (stray) process.exit(1);
