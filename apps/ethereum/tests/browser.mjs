// The Ethereum bridge's page IN HOME'S FRAME, end to end, and the money flow
// with it; then the app's terminal view beside the page. Against a running
// chain that has the app, the Ethereum relay and the signing app deployed
// and the bridge bound to its vault (tests/walk.sh does that and then runs
// this; `tools/check-app ethereum` is the short way).
//
// It does what a new person does: makes the account `alicesmith` at the
// network's landing page, adds the app from the store, and uses it inside
// the network's home page. The name is fixed because the walk's Ethereum
// side is fixtures: the deposit that is proven is a deposit for
// `alicesmith`.
//
// WHAT IS A TEST OF THE PAGE HERE. Everybody else is played by
// tests/side.sh, one step at a time, between looks: Ethereum's finality
// moving on, the publisher's proofs, whoever makes the batch, the
// providers' daemons. After each such step THE PAGE IS LOOKED AT WITH
// NOTHING PRESSED AND NO RELOAD: every press goes through `press`, which
// counts them, and a look that follows the chain holds that the count is
// what it was when side.sh was asked; a mark is put in the page's window
// (and in Home's) when the page first opens, and every step from there to
// the last two holds that both are still there. What alicesmith does (a
// move out, its cancel) she does on the page.
//
// THE COMMAND LINE'S OWN CHECKS of what the chain holds stay where they
// were in the flow (side.sh: credited, deposit-again, too-much, settled,
// complete-again), each a step of its own with the words it always had.
//
// WHAT THE QUERY SERVICE ANSWERS is asked at the same three points as
// before the page was there (after the deposit, after the batch is signed,
// after it is settled), by this browser's own request context at the app's
// host, in the client plugin's own words:
//   - what is everybody's (the bridge's terms and totals, the batches) and
//     batch 0 are answered to anybody, and held to what the walk did
//     (`side.sh held`), as before;
//   - WHAT IS THE ACCOUNT'S OWN (`mine`) is answered to that account alone.
//     The command line asked it at those three points signed in as the
//     depositor; she is a person now, and in Home her browser holds no
//     session at an app's own host (Home's README, "The dock's session
//     serves every app"): asked there with what the browser holds, the
//     query service answers "this is the account's own: only that account
//     may read it". The walk holds THAT at the first point (the rule, seen
//     from a real browser), and at the three points it holds the page's
//     own figures to the same numbers: what is held (999000, then 198000
//     units), the deposit (1000000, 999000 credited), the withdrawal (its
//     address, 800000, the fee of 1000, in batch 0, then paid). AT THE
//     WALK'S END the browser does hold her session at the app's host (the
//     step before: the app's own address typed as a tab, where the network
//     asks which account goes on to eth), and the query service is asked
//     then what is hers, whole (`side.sh own`): her deposit with its
//     number, bounty, publisher and block, every withdrawal the walk made,
//     and what is held.
//
// THE BROWSER AND THE WINDOW. Chromium with a virtual passkey device, at
// 1280x800. `VIEW=390x844` is another window's size. Where the browser
// has no passkey device a walk can give it (`WALK_BROWSER=webkit`,
// Playwright's WebKit, which is not Safari), or where it is asked for
// (`SIGN_UP=key`), the person signs up with the account's secret key,
// typed on the vault's page (Home's e2e secret-key-steps.mjs); a narrow
// window is then a touch device's, pressed by taps; and the terminal's
// part is not run (tests/terminal.mjs says why).
//
// WHAT IS PLAYED: lib.sh says it. There is no Ethereum node; the chain, the
// relay's check of every finality proof, the bridge's check of every
// receipt, the three providers' daemons, Home, the store, the wallet, the
// app's client plugin and (in Chromium) clpsi and its vault are the real
// ones.
//
//   PSIBASE_HOST=<the network's name> PSIBASE_CA=<the CA's directory> NODE_EXTRA_CA_CERTS=<ca.pem> SHOTS=<dir> \
//   SIDE=<tests/side.sh> WALK_DIR=<where side.sh keeps its files> FIXTURE=<relay-fixture.json> CLPSI=<clpsi> \
//   [WALK_BROWSER=webkit] [SIGN_UP=key] [VIEW=390x844] node ethereum-browser.mjs <port>
//   (beside copies of Home's e2e lib.mjs, in-home.mjs and secret-key-steps.mjs, the Supervisor's e2e
//   first-contact.mjs, tests/terminal.mjs as ethereum-terminal.mjs, and playwright-core)
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

import { besideThePage, signedIn } from "./ethereum-terminal.mjs";
import { appIn } from "./in-home.mjs";
import { ENGINE, HOME, T, browser, carryOn, check, done, originOf, person, pressSignInAtWww, rand, root, shots, signUpAtWww, step } from "./lib.mjs";
import { newSecretKey, signUpWithSecretKey } from "./secret-key-steps.mjs";

const APP = "eth";
const ME = "alicesmith";
const FIXTURE = JSON.parse(fs.readFileSync(process.env.FIXTURE, "utf8")).evm;
const DIR = process.env.WALK_DIR;
/** Where the fixture's batch pays (40 hex digits), and that address as an Ethereum wallet shows it (EIP-55). */
const TO = FIXTURE.payments[0].address;
const TO_SHOWN = "0xFFcf8FDEE72ac11b5c542428B35EEF5769C409f0";
check(TO_SHOWN.toLowerCase() === `0x${TO}` && FIXTURE.payments[0].amount === 800000, "the fixture's batch is not the one this walk was written for");
const BLOCK = (name) => ({ number: String(FIXTURE[name].block.number), hash: `0x${FIXTURE[name].block.hash}` });

const SIZE = /^(\d+)x(\d+)$/.exec(process.env.VIEW ?? "1280x800");
if (!SIZE) {
    console.error(`VIEW is ${process.env.VIEW}: a window's width and height, as 390x844`);
    process.exit(2);
}
const WINDOW = { width: Number(SIZE[1]), height: Number(SIZE[2]) };
const NARROW = { width: 390, height: 844 };
const IS_NARROW = WINDOW.width <= 480;
/** No passkey device (WebKit), or asked for: the person signs up with the account's secret key. */
const WITH_KEY = ENGINE === "webkit" || process.env.SIGN_UP === "key";
const TOUCH = WITH_KEY && IS_NARROW;
const AS = `[${ENGINE} ${WINDOW.width}x${WINDOW.height}${TOUCH ? ", touch" : ""}]`;

// ------------------------------------------------- everybody else's part

let presses = 0;
let pressesAtSide = 0;
/** One step of tests/side.sh: its line of JSON. From here to the next press, nothing was pressed. */
const side = (...args) => {
    pressesAtSide = presses;
    let out;
    try {
        out = execFileSync("bash", [process.env.SIDE, ...args], { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });
    } catch (e) {
        throw new Error(`side.sh ${args.join(" ")} ended with ${e.status} (see walk-steps.log)`);
    }
    return JSON.parse(out.trim().split("\n").pop());
};

// ------------------------------------------------------------ the page

let a;
if (WITH_KEY) {
    const context = await browser.newContext(TOUCH ? { viewport: WINDOW, hasTouch: true, isMobile: true } : { viewport: WINDOW });
    a = { context, engine: ENGINE, log: [], navigations: [], page: await context.newPage() };
    context.on("console", (m) => a.log.push(`[console.${m.type()}] ${m.text().slice(0, 400)}`));
} else a = await person(WINDOW);
const { context } = a;
/** The tab the person is on (a sign-up ends in another window than it began in). */
let page = a.page;
// Every request for a passkey, by any page or frame of this browser, is heard.
await context.addInitScript(() => {
    const get = navigator.credentials?.get?.bind(navigator.credentials);
    if (get)
        navigator.credentials.get = (o) => {
            if (o && o.publicKey && o.mediation !== "conditional") console.log(`PASSKEY_PROMPT at=${location.host}`);
            return get(o);
        };
});
let prompted = 0;
context.on("console", (m) => {
    if (m.text().includes("PASSKEY_PROMPT")) prompted++;
});

/** The app's page, wherever it is: Home's frame of it (Home/ui/e2e/in-home.mjs). Made once the person is in Home. */
let eth;
const view = () => {
    const shown = eth.view();
    check(shown, `Home has no frame of the Ethereum app; the tab is at ${page.url()}`);
    return shown;
};
/**
 * A picture of the tab, once what just changed has settled. `whole`: of the whole page, not the window alone
 * (Home scrolls the app inside itself: the window is made tall for the picture, and put back; `also` is called
 * meanwhile, for a picture of one part).
 */
const shot = async (name, { whole = false, also } = {}) => {
    const size = page.viewportSize();
    if (whole) await page.setViewportSize({ width: size.width, height: 3200 });
    await page.waitForTimeout(400);
    await page.screenshot({ path: `${shots}/${name}.png` });
    if (also) await also();
    if (whole) await page.setViewportSize(size);
};
const text = async (locator) => ((await locator.innerText({ timeout: 1000 }).catch(() => "")) ?? "").replace(/\s+/g, " ").trim();
/** What the one part of the page with that mark says. */
const said = (testid) => text(eth.getByTestId(testid));
/** A press, by the person (a tap on a touch device): counted, so that a look can hold that there was none. */
const press = async (locator) => {
    presses++;
    await (TOUCH ? locator.tap({ timeout: T }) : locator.click({ timeout: T }));
};
/** Waits until `read()` gives `want` (a string, or a test of one). What it gave last is the failure. */
const shows = async (what, read, want, ms = T) => {
    const ok = (have) => (typeof want === "string" ? have === want : want(have));
    const end = Date.now() + ms;
    let have;
    for (;;) {
        have = await read().catch((e) => `(${e.message.split("\n")[0]})`);
        if (ok(have)) return have;
        if (Date.now() > end) throw new Error(`${what}: the page shows ${JSON.stringify(have)}${typeof want === "string" ? `, not ${JSON.stringify(want)}` : ""}`);
        await page.waitForTimeout(200);
    }
};
/** NOTHING WAS PRESSED since side.sh was asked: what the page shows now, the chain's word brought to it. */
const untouched = () => check(presses === pressesAtSide, `${presses - pressesAtSide} presses were made between the chain's step and this look`);

// THE MARK, AND WHAT THE PAGE SHOWED MEANWHILE. Put into the app's window once, when it first opens: the mark (a
// page that is loaded anew has none); a reader of "Under way" as a person reads it, one line a row; and every
// state of what is held and of those rows that the page drew, in order, so that a state that lasts a moment (a
// row marked as not yet said by the chain) is held to have been drawn, and before the one that followed it.
const MARK = `mark-${rand()}`;
const install = async () => {
    await view().evaluate((mark) => {
        const rows = () =>
            [...document.querySelectorAll('[data-testid="under-way"] > .flow')].map((row) => {
                const part = (selector) => (row.querySelector(selector)?.textContent ?? "").replace(/\s+/g, " ").trim();
                const title = part(".t > b");
                if (!title) return part("small");
                return [title, part('[data-testid="state"]'), row.querySelector('[data-testid="pending"]') ? "Pending" : "", row.querySelector('[data-testid="cancel"]') ? "Cancel" : ""].filter(Boolean).join(" | ");
            });
        const seen = [];
        const look = () => {
            const now = JSON.stringify({ held: (document.querySelector('[data-testid="held-amount"]')?.textContent ?? "").trim(), rows: rows() });
            if (seen[seen.length - 1] !== now) seen.push(now);
        };
        new MutationObserver(look).observe(document.documentElement, { subtree: true, childList: true, characterData: true, attributes: true });
        look();
        window.__walk = { mark, rows, seen };
    }, MARK);
    await page.evaluate((mark) => void (window.__walkMark = mark), MARK);
};
const unreloaded = async () => {
    const inApp = await view().evaluate(() => window.__walk?.mark).catch((e) => `(${e.message.split("\n")[0]})`);
    const inHome = await page.evaluate(() => window.__walkMark).catch((e) => `(${e.message.split("\n")[0]})`);
    check(inApp === MARK, `the app's page was loaded anew: the mark put in its window when it opened is now ${inApp}`);
    check(inHome === MARK, `Home's page was loaded anew: the mark put in its window is now ${inHome}`);
};
/** "Under way", one line a row, newest first. */
const rows = () => view().evaluate(() => window.__walk.rows());
const rowsAre = (what, want, ms = T) => shows(what, async () => JSON.stringify(await rows()), JSON.stringify(want), ms);
/** The vault's totals: what is in it, what is locked, the open batch. */
const totals = async () => `${await said("reserve")} | ${await said("locked")} | ${await said("open-batch")}`;
/** How many states the page has drawn so far, and those drawn since. */
const drawnSoFar = () => view().evaluate(() => window.__walk.seen.length);
const drawnSince = (from) => view().evaluate((from) => window.__walk.seen.slice(from).map((state) => JSON.parse(state)), from);
/** Holds that the page drew a state whose rows include `first` before one whose rows include `then`, since `from`. */
const drewInOrder = async (from, first, then) => {
    const states = await drawnSince(from);
    const at = states.findIndex((state) => state.rows.includes(first));
    const after = states.findIndex((state, index) => index > at && state.rows.includes(then) && !state.rows.includes(first));
    check(at >= 0 && after > at, `the page did not draw "${first}" and then "${then}"; it drew: ${states.map((state) => JSON.stringify(state.rows)).join(" -> ")}`);
};
/** One step from when the page is open: what it does, and that neither page was loaded anew by it. */
const look = (label, fn) =>
    step(a, label, async () => {
        const out = await fn();
        await unreloaded();
        return out;
    });
/** One step of the chain's side, with the words it has always had in this walk. */
const chain = (label, ...args) => look(label, async () => void side(...args));

// WHAT FITS A WINDOW. Of the app's own document: nothing is wider than the window, nothing scrolls sideways
// inside itself, and everything that can be pressed is at least 44 px high.
const measure = () =>
    view().evaluate(() => {
        const named = (el) => (el.getAttribute("data-testid") ?? el.textContent ?? el.tagName).trim().slice(0, 40);
        const seen = [...document.querySelectorAll("body *")].filter((el) => el.checkVisibility());
        return {
            window: window.innerWidth,
            wide: document.documentElement.scrollWidth,
            out: seen.filter((el) => el.getBoundingClientRect().right > window.innerWidth + 0.5 || el.getBoundingClientRect().left < -0.5).map(named),
            // (A field's own text is not a part of the page that scrolls: what is typed in it is the person's.)
            sideways: seen.filter((el) => !el.matches("input, textarea") && el.clientWidth > 0 && el.scrollWidth > el.clientWidth + 1 && getComputedStyle(el).overflowX !== "visible").map(named),
            low: seen
                .filter((el) => el.matches('a, button, input, select, textarea, [role="button"]'))
                .map((el) => ({ what: named(el), height: Math.round(el.getBoundingClientRect().height * 10) / 10 }))
                .filter((el) => el.height < 44),
        };
    });
const fits = async (where) => {
    const m = await measure();
    // FAULT CAUGHT: an address or a call's data that does not wrap, a row of buttons that does not fold, a part
    // that scrolls sideways, a press target sized for a pointer.
    check(m.window <= NARROW.width, `${where}: the app's window is ${m.window} wide in a ${NARROW.width} tab`);
    check(m.wide <= m.window && m.out.length === 0, `${where}: the page is ${m.wide} wide in a window of ${m.window}; out of it: ${m.out.join(", ")}`);
    check(m.sideways.length === 0, `${where}: scrolls sideways: ${m.sideways.join(", ")}`);
    check(m.low.length === 0, `${where}: lower than 44 px: ${m.low.map((el) => `${el.what} (${el.height})`).join(", ")}`);
    return m;
};

// --------------------------------- what the query service answers

/** The three queries the app's client plugin asks, as it writes them (client-plugin/src/queries.rs). */
let QUERIES;
/** What THIS BROWSER is answered at the app's own host, with what it really holds there (its request context). */
const asked = async (query) => {
    const reply = await context.request.post(`${originOf(APP)}/graphql`, { headers: { "Content-Type": "application/graphql" }, data: query, timeout: 30000 });
    const body = await reply.text();
    return { status: reply.status(), body };
};
/** What is everybody's and batch 0, asked by this browser, into read-<name>-{public,batch}.json; then side.sh holds them. */
const held = async (name) => {
    for (const part of ["public", "batch"]) {
        const got = await asked(QUERIES[part]);
        check(got.status === 200, `the query service answered ${got.status} to what is everybody's: ${got.body.replace(/\s+/g, " ").slice(0, 200)}`);
        fs.writeFileSync(path.join(DIR, `read-${name}-${part}.json`), got.body);
    }
    side("held", name);
};
const answerOf = (name, part) => JSON.parse(fs.readFileSync(path.join(DIR, `read-${name}-${part}.json`), "utf8")).data;

// ====================================================================== the walk

await step(a, `${AS} a person makes the account ${ME} at the network's landing page, ${WITH_KEY ? "with the account's secret key typed on the vault's page (this browser has no passkey device)" : "with a passkey"} (the command line made no such account and holds no key of hers), and the treasury gives her fuel as any new account here needs before a first transaction`, async () => {
    // FAULT CAUGHT: the name cannot be had at sign-up (a rule on names, its length): the invite's page never says
    // it is free, and what it says instead is in the lines under this step's FAIL.
    if (WITH_KEY) {
        await pressSignInAtWww(page);
        a.page = page = (await signUpWithSecretKey({ page, context, root, name: ME, secret: newSecretKey(), touch: TOUCH })).page;
    } else await signUpAtWww(a, ME);
    eth = appIn(page, APP, root);
    side("fuel", ME);
    QUERIES = side("queries", ME);
    return `signed in at Home as ${await page.evaluate(() => window.__home?.account)}`;
});

// (The terminal is signed in now, while the tab shows nothing that must stay open: tests/terminal.mjs.)
const term = WITH_KEY ? undefined : await signedIn({ a, step, check, root, name: ME, home: HOME });

await step(a, "Home does not show an app the account has not added: the store's page of it names it Ethereum bridge; Add app opens it in Home's frame, with its three places on the first line and no bar of its own", async () => {
    const atHome = async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account)) === ME;
    await page.goto(`${HOME}/@${APP}/`);
    if (!WITH_KEY) await carryOn(a, ME, atHome, 60000);
    // FAULT CAUGHT: the app's folder has no listing (profile.json, appstore/), or the walk's set-up did not list it:
    // the store has no page of it and no Add.
    const end = Date.now() + T;
    let store;
    for (;;) {
        store = page.frames().find((f) => f.parentFrame() === page.mainFrame() && new URL(f.url() || "about:blank").host === `appstore.${root}` && new URL(f.url()).pathname === `/app/${APP}`);
        if (store && (await store.getByTestId("add-app").isVisible().catch(() => false))) break;
        if (Date.now() > end) throw new Error(`the store's page of the app did not come up with Add; the tab is at ${page.url()}`);
        await page.waitForTimeout(250);
    }
    check(await atHome(), `the tab is at ${page.url()}, not Home as ${ME}`);
    check(eth.where() === undefined, "the app was framed before it was added");
    check(await store.getByText("Ethereum bridge", { exact: true }).first().isVisible(), `the store's page does not name the app "Ethereum bridge": ${(await text(store.locator("body"))).slice(0, 200)}`);
    await shot("01-store");
    await press(store.getByTestId("add-app"));
    // FAULT CAUGHT: the content policy does not name home.<network> as a frame ancestor, or the page's entry does
    // not start in Home's frame: the frame stays an empty box and the first line of the page never appears.
    await eth.shown({ ms: 90000 });
    await shows("the page's places", () => eth.locator('[data-testid="places"] a').evaluateAll((links) => links.map((l) => l.textContent.trim()).join(" | ")), "Bridge | Relay | About", 90000);
    check((await eth.locator("header").count()) === 0, "the page draws a bar of its own in Home");
    check(new URL(page.url()).host === `home.${root}` && eth.where() === "home", `the tab is at ${page.url()}`);
    await install();
    return `framed by Home at ${eth.at()?.origin}`;
});

await look("the Bridge screen reads the chain through the app's client plugin: nothing is held for alicesmith yet, written as an amount of the token eth; nothing is under way; nothing is in the vault; Move in and Move out are offered; and every change is followed (no \"not live\" mark)", async () => {
    await shows("the screen's heading", () => text(eth.locator("main h2").first().locator("span").first()), "On this network, held for you by @eth");
    // FAULT CAUGHT: the client plugin is not loaded or not answered in Home, or the query service has no door for
    // its queries: the screen says "Reading the bridge…" or what failed, and never a figure.
    await shows("what the bridge holds for her", () => said("held-amount"), "0", 90000);
    check((await text(eth.locator('[data-testid="held"] b').first())) === "eth", `the token is named ${await text(eth.locator('[data-testid="held"] b').first())}`);
    await rowsAre("nothing under way", ["Nothing under way."]);
    await shows("the vault's totals", totals, "0 | 0 | none");
    check((await said("open-in")) === "Move in" && (await said("open-out")) === "Move out", "the two Move buttons are not offered");
    // FAULT CAUGHT: the plugin answers a signed-in account as it answers a visitor (read once, followed by
    // nothing): everything below would then stand still.
    check((await eth.getByTestId("not-live").count()) === 0, "the Bridge screen says it is not live for a signed-in account");
    check((await eth.getByTestId("sign-in").count()) === 0, "the page asks a signed-in account to sign in");
    await shot("02-bridge-empty");
});

/** The blocks the Relay screen lists, newest first, each as "number hash". */
const headersShown = () => eth.locator('[data-testid="header"]').evaluateAll((all) => all.map((row) => `${row.querySelector("b").textContent.trim()} ${row.querySelector("code").textContent.trim()}`));
const blockSaid = (name) => `${BLOCK(name).number} ${BLOCK(name).hash}`;
/** "Blocks kept": how many, of the 32 it keeps. */
const keptShown = async () => {
    const kept = /^(\d+) of 32$/.exec(await said("kept"));
    check(kept, `Blocks kept says: ${await said("kept")}`);
    return Number(kept[1]);
};
let slotBefore;
let keptBefore;
await look("the Relay screen shows Ethereum as this network knows it: live, the relay's final slot and its time, the one block it holds (the block the vault was configured in) of the 32 it keeps", async () => {
    await press(eth.getByTestId("tab-relay"));
    await shows("the screen's heading", () => text(eth.locator("main h2").first().locator("span").first()), "Ethereum, as this network knows it");
    // FAULT CAUGHT: the relay's own plugin does not answer the app's plugin in Home, or is not followed: the
    // screen says "The relay has said nothing yet", or shows the "not live" mark in place of the dot.
    slotBefore = Number((await shows("the final slot", () => said("slot"), (have) => /^\d[\d,]*$/.test(have), 90000)).replace(/,/g, ""));
    await shows("the live dot", async () => String(await eth.getByTestId("live").count()), "1");
    check((await eth.getByTestId("not-live").count()) === 0, "the Relay screen says it is not live");
    // FAULT CAUGHT: a block's hash with its bytes in another order, or cut short.
    const headers = await headersShown();
    check(headers[0] === blockSaid("config"), `the newest block shown is ${headers[0]}, of ${headers.length}; the vault was configured in ${blockSaid("config")}`);
    keptBefore = await keptShown();
    check(keptBefore >= 1, `it keeps ${keptBefore} blocks`);
    check((await said("slot-time")).length > 0 && (await said("stale-at")).length > 0, "the slot's time or when it goes stale is not shown");
    await shot("03-relay");
    return `final slot ${slotBefore}`;
});

await chain("Ethereum's finality moves on to the block of alicesmith's deposit (a BLS sync-committee signature, checked on the chain)", "update", "deposit");

await look("WITH NOTHING PRESSED the Relay screen follows it: the final slot moves on, and the deposit's block is the newest of the blocks as they become final", async () => {
    // FAULT CAUGHT: the screen is read once (what the relay takes while it is open never appears), or the app's
    // plugin does not hand on what the relay's plugin says next.
    await shows("the two newest blocks", async () => (await headersShown()).slice(0, 2).join(" | "), `${blockSaid("deposit")} | ${blockSaid("config")}`);
    const slot = Number((await said("slot")).replace(/,/g, ""));
    check(slot > slotBefore, `the final slot was ${slotBefore} and is ${slot}`);
    const kept = await keptShown();
    check(kept === keptBefore + 1, `it kept ${keptBefore} blocks and keeps ${kept}`);
    check((await eth.getByTestId("live").count()) === 1, "the live dot is gone");
    untouched();
    await shot("04-relay-moved");
    // (The Bridge screen, for what comes next: a place of the same page, no load.)
    await press(eth.getByTestId("tab-bridge"));
    await shows("what the bridge holds for her, before the proof", () => said("held-amount"), "0");
    return `final slot ${slotBefore} -> ${slot}`;
});

await chain("publisher proves the deposit's receipt; the bridge issues the tokens and holds them for alicesmith", "deposit");

await look("WITH NOTHING PRESSED the Bridge screen shows the deposit: 0.00999 eth held for alicesmith, the deposit under way as credited (0.01, and 0.00999 after the fee), 0.01 in the vault and nothing locked", async () => {
    // FAULT CAUGHT: the bridge's word of the credit does not reach the page (no event followed, or applied to
    // another account's rows); what is held is not the wallet's word of it; an amount written at another scale.
    await shows("what the bridge holds for her", () => said("held-amount"), "0.00999");
    await rowsAre("the deposit under way", ["Move in 0.01 eth | credited"]);
    await shows("what was credited", () => text(eth.locator('[data-testid="deposit"] small')), "0.00999 after the fee");
    await shows("the vault's totals", totals, "0.01 | 0 | none");
    check((await eth.getByTestId("stopped").count()) === 0, "the page says the bridge is stopped");
    untouched();
    await shot("05-deposit-credited");
});

await chain("the bridge's reserve and what it has issued are both 1000000 units (0.01 ETH)", "credited");
await chain("the same deposit proven again is refused: it is credited once", "deposit-again");
await look("the bridge's query service (eth+1) answers this browser, at the app's own host, what its client plugin asks of what is everybody's: 1000000 units in the vault and none locked, the terms, the three signers, and no batch. What is alicesmith's own it does not answer there: the browser's cookies at an app's host are nobody's, and it says so", async () => {
    await held("deposit");
    // FAULT CAUGHT: what is one account's own answered to whoever asks. (And if a browser in Home is one day
    // answered as its account at an app's host, this fails: the three checks of what is the account's own, which
    // the command line made signed in as her, can then be made here again.)
    const own = await asked(QUERIES.mine);
    let said;
    try {
        said = JSON.parse(own.body);
    } catch {
        said = undefined;
    }
    check(own.status === 200 && said?.data && said.data.mine === null && (said.errors ?? []).some((error) => /only that account may read it/.test(error.message)), `asked what is ${ME}'s own, the query service answered this browser: ${own.status} ${own.body.replace(/\s+/g, " ").slice(0, 300)}`);
    return `of what is hers it says: "${said.errors[0].message}"`;
});

await look("About says the bridge's terms as the chain has them: 0.1% to move in, 0.00001 eth to move out, a batch of 1, Ethereum chain 1337, the vault's address whole, the treasury and the three signers by name", async () => {
    await press(eth.getByTestId("tab-about"));
    const terms = {};
    for (const term of ["in", "out", "batch", "network", "vault", "treasury", "signers"]) terms[term] = await shows(`the term ${term}`, () => said(`term-${term}`), (have) => have.length > 0);
    // FAULT CAUGHT: terms written into the page (they are the chain's, and another network's differ), a fee at
    // another scale, an address cut short, an account's name without its @.
    check(terms.in.includes("0.1%"), `to move in: ${terms.in}`);
    check(terms.out.includes("0.00001 eth"), `to move out: ${terms.out}`);
    check(/\b1\b/.test(terms.batch), `the batch: ${terms.batch}`);
    check(terms.network.includes("1337"), `the network: ${terms.network}`);
    check(terms.vault.toLowerCase().includes(`0x${FIXTURE.vault}`), `the vault: ${terms.vault}`);
    check(terms.treasury.includes("@treasury"), `the treasury: ${terms.treasury}`);
    check(["@sigone", "@sigtwo", "@sigtri"].every((name) => terms.signers.includes(name)), `the signers: ${terms.signers}`);
    await shot("06-about");
    await press(eth.getByTestId("tab-bridge"));
    await shows("what the bridge holds for her", () => said("held-amount"), "0.00999");
});

await chain("an account cannot withdraw more than the bridge holds for it after the fee (asked of the chain as publisher, for whom the bridge holds the proof's bounty: alicesmith is a person now, and the command line cannot sign for her)", "too-much");

await look("Move in shows the call that deposits 0.01 for alicesmith, for an Ethereum wallet of her own: the network, the vault's address, the ETH to send and the data, each whole; and says that nothing was sent", async () => {
    await press(eth.getByTestId("open-in"));
    await eth.getByTestId("in-amount").fill("0.01");
    await shows("what she gets", () => said("in-get"), "eth, one for one, less 0.1%");
    await press(eth.getByTestId("in-ask"));
    // FAULT CAUGHT: the plugin's answer read with other names than it gives (an empty address, "undefined"), the
    // amount handed over at another scale (the ETH to send is not what was typed), the vault's address cut short.
    await shows("what the call does, in the plugin's words", () => said("call-text"), `Deposit 0.01000000 ETH into the vault, to be credited to ${ME}`);
    await shows("the network", () => said("call-network"), "Ethereum chain 1337");
    const to = await said("call-to");
    check(/^0x[0-9a-fA-F]{40}$/.test(to) && to.toLowerCase() === `0x${FIXTURE.vault}`, `the call is to ${to}; the vault is 0x${FIXTURE.vault}`);
    await shows("the ETH to send", () => said("call-value"), "0.01");
    const data = await said("call-data");
    check(/^0x[0-9a-f]{8,}$/.test(data), `the call's data is ${data}`);
    await shows("what happens next", () => said("in-next"), "Nothing was sent. Send this from an Ethereum wallet of your own; the deposit shows here once its proof is published on this network.");
    await shot("07-move-in");
    await press(eth.locator('[data-testid="move-in"] button[type="button"]').last());
    check((await eth.getByTestId("move-in").count()) === 0, "the Move in form did not close");
    return `to ${to}, data ${data.slice(0, 18)}…`;
});

/** A move out asked on the page: the form, the fee and what will be taken before the press, the press. */
const moveOut = async (amount, taken, to) => {
    await press(eth.getByTestId("open-out"));
    await eth.getByTestId("out-amount").fill(amount);
    await eth.getByTestId("out-to").fill(to);
    await shows("the fee, before the press", () => said("out-fee"), "0.00001 eth");
    await shows("what will be taken, before the press", () => said("out-taken"), `${taken} eth`);
    await press(eth.getByTestId("out-ask"));
};
/** The row of "Under way" at that place (0: the newest), by its mark. */
const withdrawal = (at) => eth.locator('[data-testid="withdrawal"]').nth(at);

let request;
await look("ON THE PAGE alicesmith asks to move out 0.008 to the fixture's address. What is not an address is refused in the plugin's words. Then: the fee and what will be taken before the press; her row AT ONCE, marked as not yet said by the chain; then, by the chain's word, waiting for a batch with Cancel, 0.00198 held and 0.00801 locked", async () => {
    await moveOut("0.008", "0.00801", "0x1234");
    // FAULT CAUGHT: the page judging an address itself, in words of its own; or a refusal of the plugin's lost.
    const notAnAddress = await shows("why not", () => said("out-refused"), (have) => have.includes("an Ethereum address is 0x and 40 hex digits"));
    await rowsAre("under way, as it was", ["Move in 0.01 eth | credited"]);
    await eth.getByTestId("out-to").fill(`0x${TO}`);
    const before = await drawnSoFar();
    const promptsBefore = prompted;
    await press(eth.getByTestId("out-ask"));
    // FAULT CAUGHT: the withdrawal sent with another address or at another scale (the chain's row is not this
    // one); the service's word of the request not reaching the page (the mark stays for ever); what is held not
    // following the wallet's word.
    await rowsAre("her request, by the chain's word", ["Move out 0.008 eth | waiting for a batch | Cancel", "Move in 0.01 eth | credited"], 90000);
    // FAULT CAUGHT: the row shown only once the chain has said it (nothing for the person to see meanwhile), or
    // shown from the first as if the chain had.
    await drewInOrder(before, "Move out 0.008 eth | waiting for a batch | Pending", "Move out 0.008 eth | waiting for a batch | Cancel");
    await shows("what the bridge holds for her", () => said("held-amount"), "0.00198");
    await shows("the vault's totals", totals, "0.01 | 0.00801 | none");
    await shows("where it goes and its fee", () => text(withdrawal(0).locator("small").first()), `to ${TO_SHOWN} · fee 0.00001`);
    // (The row carries the request's number as the chain gave it: the first request of a new bridge is 1.)
    request = await withdrawal(0).getAttribute("data-request");
    check(request === "1", `the row's request is ${request}; the first request of this bridge is 1`);
    await shows("the Move out form, closed once the request is made", async () => String(await eth.getByTestId("move-out").count()), "0");
    await shot("08-move-out-waiting");
    return `request ${request}; what is not an address was refused with "${notAnAddress}"; ${prompted - promptsBefore} passkey prompts`;
});

await chain("anyone (publisher) makes the batch: the bridge fixes the payments and asks the providers to sign their digest", "batch", "0");

await look("WITH NOTHING PRESSED her row says it is in batch 0, signed 0 of 3; Cancel is gone; the vault's open batch is 0", async () => {
    // FAULT CAUGHT: the batch not read from the chain's word (the row stays "waiting"), or Cancel still offered
    // for a withdrawal the bridge has committed to (the chain would refuse it).
    await rowsAre("her request, in the batch", ["Move out 0.008 eth | in batch 0, signed 0 of 3", "Move in 0.01 eth | credited"]);
    await shows("the vault's open batch", () => said("open-batch"), "0");
    untouched();
});

await chain("two providers' daemons sign the digest once it is final, and the two signatures are gathered and checked against the vault's signers", "gather", "0");

await look("WITH NOTHING PRESSED her row says signed 2 of 3; 0.00198 is held for her, 0.01 is in the vault, 0.00801 is locked and the open batch is 0", async () => {
    // FAULT CAUGHT: the count is of something else than the gathered signatures (the signing requests, which are
    // three from the first), or the bridge's word of each gathering does not reach the page.
    await rowsAre("her request, signed", ["Move out 0.008 eth | in batch 0, signed 2 of 3", "Move in 0.01 eth | credited"]);
    await shows("the vault's totals", totals, "0.01 | 0.00801 | 0");
    check((await said("held-amount")) === "0.00198", `what is held is ${await said("held-amount")}`);
    await shows("where it goes and its fee", () => text(withdrawal(0).locator("small").first()), `to ${TO_SHOWN} · fee 0.00001`);
    untouched();
    await shot("09-signed");
});

await look("the query service answers that 1000000 units are in the vault, 801000 are locked, the open batch is 0, and batch 0 pays 800000 units to that address, has two signatures gathered and its call to the vault", () => held("batch"));

/** The open batch's part of the page: what it pays, as "amount to address" a payment; its signers, as "@name state". */
const sheetPays = (sheet) => sheet.locator('[data-testid="batch-payments"] li').evaluateAll((all) => all.map((li) => [...li.children].map((part) => part.textContent.replace(/\s+/g, " ").trim()).join(" ")).join(" | "));
const sheetSigners = (sheet) => sheet.locator('[data-testid="batch-signers"] li').evaluateAll((all) => all.map((li) => [...li.children].map((part) => part.textContent.trim()).join(" ")));

await look("her row opens the batch, in place: it pays 0.008 eth to that address; @sigone and @sigtwo are gathered; and the call that executes it on the vault is shown whole, the very data the query service says and the test evidence's vault executed", async () => {
    await press(withdrawal(0).getByTestId("state"));
    const sheet = eth.getByTestId("batch");
    await shows("which batch", () => text(sheet.locator("h3")), "Batch 0");
    await shows("the batch's signatures", () => text(sheet.getByTestId("batch-signed")), "signed 2 of 3");
    // FAULT CAUGHT: another batch's payments, an amount at another scale, an address cut short.
    await shows("what it pays", () => sheetPays(sheet), `0.008 eth to ${TO_SHOWN}`);
    const signers = await sheetSigners(sheet);
    check(signers.length === 3 && signers[0] === "@sigone gathered" && signers[1] === "@sigtwo gathered" && /^@sigtri (published|not yet)$/.test(signers[2]), `the signers are ${JSON.stringify(signers)}`);
    // FAULT CAUGHT: the call asked for before two have signed and never again; its data not the bridge's.
    await shows("what the call does, in the plugin's words", () => text(sheet.getByTestId("call-text")), "Execute batch 0: 0.00800000 ETH to 1 recipient(s)", 90000);
    const to = await text(sheet.getByTestId("call-to"));
    check(to.toLowerCase() === `0x${FIXTURE.vault}`, `the call is to ${to}`);
    check((await text(sheet.getByTestId("call-network"))) === "Ethereum chain 1337" && (await text(sheet.getByTestId("call-value"))) === "0", "the call's network or value is not the vault's");
    const data = await text(sheet.getByTestId("call-data"));
    const service = answerOf("batch", "batch").batch.call;
    check(data === `0x${service.replace(/^0x/i, "").toLowerCase()}`, `the call's data on the page is ${data.slice(0, 40)}… (${data.length - 2} digits); the query service says ${service.slice(0, 38)}… (${service.length} digits)`);
    // (And it is the very call the test evidence's vault executed in the block proven next: the fixture's.)
    check(data === `0x${FIXTURE.calldata}`, `the call's data on the page is not the call the fixture's vault executed (${data.length - 2} digits; the fixture's ${FIXTURE.calldata.length})`);
    await shot("10-batch");
    return `the call's data is ${(data.length - 2) / 2} bytes`;
});

await chain("Ethereum's finality moves on to the block in which the vault executed the batch", "update", "completed");
await chain("publisher proves the vault's BatchExecuted event: the paid tokens are retired", "complete");

await look("WITH NOTHING PRESSED her row says paid; the open batch says it is settled, and in which Ethereum block; 0.00198 is still held for her, 0.002 is in the vault, nothing is locked and no batch is open", async () => {
    // FAULT CAUGHT: the settlement's word not reaching the page; the call still offered for a batch that is
    // paid (sending it again would fail on Ethereum).
    await rowsAre("her request, paid", ["Move out 0.008 eth | paid", "Move in 0.01 eth | credited"]);
    const sheet = eth.getByTestId("batch");
    await shows("which batch", () => text(sheet.locator("h3")), "Batch 0");
    await shows("the batch's signatures", () => text(sheet.getByTestId("batch-signed")), "settled");
    await shows("where its execution is proven", () => text(sheet.getByTestId("batch-settled")), `Its execution is proven in the Ethereum block ${BLOCK("completed").hash}`);
    check((await sheet.getByTestId("call").count()) === 0, "the call is still offered for a settled batch");
    await shows("the vault's totals", totals, "0.002 | 0 | none");
    check((await said("held-amount")) === "0.00198", `what is held is ${await said("held-amount")}`);
    untouched();
    await shot("11-paid");
});

await chain("what the vault holds and what the bridge has issued are both 200000 units, and nothing is locked", "settled");
await chain("the same execution proven again is refused: a batch is settled once", "complete-again");
await look("the query service answers that batch 0 is settled in the proven block, 200000 units are in the vault and nothing is locked", () => held("settled"));

await look("ON THE PAGE alicesmith asks to move out 0.0005 more: her row at once, marked as not yet said by the chain; then waiting for a batch with Cancel, 0.00147 held and 0.00051 locked", async () => {
    // (The batch's part is closed first: its Close.)
    await press(eth.locator('[data-testid="batch"] button', { hasText: "Close" }));
    check((await eth.getByTestId("batch").count()) === 0, "the batch's part did not close");
    const before = await drawnSoFar();
    await moveOut("0.0005", "0.00051", TO_SHOWN);
    await rowsAre("her second request, by the chain's word", ["Move out 0.0005 eth | waiting for a batch | Cancel", "Move out 0.008 eth | paid", "Move in 0.01 eth | credited"], 90000);
    await drewInOrder(before, "Move out 0.0005 eth | waiting for a batch | Pending", "Move out 0.0005 eth | waiting for a batch | Cancel");
    await shows("what the bridge holds for her", () => said("held-amount"), "0.00147");
    await shows("the vault's totals", totals, "0.002 | 0.00051 | none");
});

await look("ON THE PAGE she presses its Cancel: the row says cancelled at once, marked as not yet said by the chain; then cancelled by the chain's word, with no Cancel; 0.00198 is held for her again and nothing is locked, on the page and on the chain", async () => {
    const before = await drawnSoFar();
    await press(withdrawal(0).getByTestId("cancel"));
    // FAULT CAUGHT: Cancel sends another request's number (the chain refuses, or cancels the wrong one); the
    // chain's word of it not reaching the page (the mark stays, or what is held stays short).
    await rowsAre("her second request, cancelled", ["Move out 0.0005 eth | cancelled", "Move out 0.008 eth | paid", "Move in 0.01 eth | credited"], 90000);
    await drewInOrder(before, "Move out 0.0005 eth | cancelled | Pending", "Move out 0.0005 eth | cancelled");
    await shows("what the bridge holds for her again", () => said("held-amount"), "0.00198");
    await shows("the vault's totals", totals, "0.002 | 0 | none");
    check((await eth.getByTestId("not-cancelled").count()) === 0, `the page says: ${await said("not-cancelled")}`);
    const state = side("state");
    check(Number(state.escrow) === 0 && Number(state.reserve) === 200000 && Number(state.liability) === 200000, `the bridge's state is ${JSON.stringify(state)}`);
    await shot("12-cancelled");
});

// ------------------------------------------------ a row in each state, and a narrow window

await look("ON THE PAGE she asks to move out 0.0005 again, and it is left to wait: 0.00147 held and 0.00051 locked", async () => {
    await moveOut("0.0005", "0.00051", TO_SHOWN);
    await rowsAre("her third request", ["Move out 0.0005 eth | waiting for a batch | Cancel", "Move out 0.0005 eth | cancelled", "Move out 0.008 eth | paid", "Move in 0.01 eth | credited"], 90000);
    await shows("the vault's totals", totals, "0.002 | 0.00051 | none");
});
await chain("anyone (publisher) makes the next batch: batch 1", "batch", "1");
await chain("two providers' daemons sign batch 1's digest, and the two signatures are gathered", "gather", "1");
const EVERY_STATE = ["Move out 0.0003 eth | waiting for a batch | Cancel", "Move out 0.0005 eth | in batch 1, signed 2 of 3", "Move out 0.0005 eth | cancelled", "Move out 0.008 eth | paid", "Move in 0.01 eth | credited"];
await look("WITH NOTHING PRESSED her third request says it is in batch 1, signed 2 of 3; then ON THE PAGE she asks to move out 0.0003, which waits: a row in each state there is (waiting, in a batch, cancelled, paid, and the deposit credited), 0.00116 held, 0.00082 locked, the open batch 1", async () => {
    await rowsAre("her third request, signed", ["Move out 0.0005 eth | in batch 1, signed 2 of 3", "Move out 0.0005 eth | cancelled", "Move out 0.008 eth | paid", "Move in 0.01 eth | credited"]);
    untouched();
    await moveOut("0.0003", "0.00031", TO_SHOWN);
    await rowsAre("a row in each state", EVERY_STATE, 90000);
    await shows("what the bridge holds for her", () => said("held-amount"), "0.00116");
    await shows("the vault's totals", totals, "0.002 | 0.00082 | 1");
    await shows("the Move out form, closed once the request is made", async () => String(await eth.getByTestId("move-out").count()), "0");
    // FAULT CAUGHT: rows numbered by their place on the page and not by the chain (a Cancel would then name another).
    const numbers = await eth.locator('[data-testid="withdrawal"]').evaluateAll((all) => all.map((row) => row.getAttribute("data-request")).join(" "));
    check(numbers === "4 3 2 1", `the rows' requests are ${numbers}; the chain numbered them 1 to 4 as they were asked`);
});

await look(`the Bridge screen at ${NARROW.width} wide${IS_NARROW ? "" : " (the same page: the window is made narrow, and nothing is loaded anew)"}, with a row in each state: no part of it is wider than the window or scrolls sideways, every row is whole, and everything that can be pressed is at least 44 px high`, async () => {
    if (!IS_NARROW) await page.setViewportSize(NARROW);
    await page.waitForTimeout(1000);
    await eth.shown();
    await rowsAre("a row in each state", EVERY_STATE);
    const bridge = await fits("the Bridge screen");
    // (Each row's words are inside the row, and the row inside the window: nothing is cut off or laid over.)
    const cut = await view().evaluate(() =>
        [...document.querySelectorAll('[data-testid="under-way"] > .flow')].flatMap((row) => {
            const box = row.getBoundingClientRect();
            return [...row.querySelectorAll("*")].filter((el) => el.checkVisibility() && (el.getBoundingClientRect().right > box.right + 0.5 || el.getBoundingClientRect().left < box.left - 0.5)).map((el) => (el.textContent ?? "").trim().slice(0, 30));
        }),
    );
    check(cut.length === 0, `parts of a row run out of it: ${cut.join(", ")}`);
    await shot("13-bridge-390-a-row-in-each-state", { whole: true });
    return `the app's window is ${bridge.window} wide`;
});

await look(`the batch's part at ${NARROW.width} wide, opened from the row in batch 1: what it pays, its signers, and the call that executes it with its data whole; the data wraps inside the window (no sideways scroll, in the page or in the part), and Copy and Close are at least 44 px high`, async () => {
    await press(withdrawal(1).getByTestId("state"));
    const sheet = eth.getByTestId("batch");
    await shows("which batch", () => text(sheet.locator("h3")), "Batch 1");
    await shows("what it pays", () => sheetPays(sheet), `0.0005 eth to ${TO_SHOWN}`);
    await shows("what the call does, in the plugin's words", () => text(sheet.getByTestId("call-text")), "Execute batch 1: 0.00050000 ETH to 1 recipient(s)", 90000);
    const data = await text(sheet.getByTestId("call-data"));
    check(/^0x[0-9a-f]+$/.test(data) && data.length > 200, `the call's data is ${data.slice(0, 40)}… (${data.length} characters)`);
    // FAULT CAUGHT: the data on one line, cut off by the window or scrolled sideways; a Copy the size of a word.
    const hex = await sheet.getByTestId("call-data").evaluate((el) => {
        const box = el.getBoundingClientRect();
        const part = el.closest('[data-testid="batch"]').getBoundingClientRect();
        // (Its lines, as drawn: one box a line.)
        return { left: box.left, right: box.right, width: Math.round(box.width), part: Math.round(part.width), lines: el.getClientRects().length, window: window.innerWidth };
    });
    check(hex.left >= 0 && hex.right <= hex.window + 0.5 && hex.lines >= 2, `the call's data is drawn from ${hex.left} to ${hex.right} in a window of ${hex.window}, on ${hex.lines} line(s)`);
    // FAULT CAUGHT: the data squeezed into a column beside its Copy (at 390 it then ran to some 50 lines).
    check(hex.width >= 0.8 * hex.part, `the call's data is ${hex.width} wide in a part of ${hex.part}: it does not take the line`);
    await fits("the batch's part");
    await shot("14-batch-390-whole-page", { whole: true, also: () => sheet.screenshot({ path: `${shots}/15-batch-390-its-call.png` }) });
    await press(eth.locator('[data-testid="batch"] button', { hasText: "Close" }));
    return `the call's data, ${(data.length - 2) / 2} bytes, is ${hex.width} wide in a part of ${hex.part}, on ${hex.lines} lines`;
});

await look(`at ${NARROW.width} wide: no part of the Move out form, the Relay screen or About is wider than the window, and everything that can be pressed is at least 44 px high; and with the device set to dark the page is drawn dark`, async () => {
    await press(eth.getByTestId("open-out"));
    await eth.getByTestId("out-amount").fill("0.0001");
    await eth.getByTestId("out-to").fill(TO_SHOWN);
    await fits("the Move out form");
    await shot("16-move-out-390", { whole: true });
    await press(eth.locator('[data-testid="move-out"] button[type="button"]'));
    await press(eth.getByTestId("tab-relay"));
    await eth.getByTestId("slot").waitFor({ timeout: T });
    await fits("the Relay screen");
    await shot("17-relay-390", { whole: true });
    await press(eth.getByTestId("tab-about"));
    await eth.getByTestId("term-vault").waitFor({ timeout: T });
    await fits("About");
    const light = await view().evaluate(() => getComputedStyle(document.body).backgroundColor);
    await page.emulateMedia({ colorScheme: "dark" });
    const dark = await shows("the page's ground, with the device set to dark", () => view().evaluate(() => getComputedStyle(document.body).backgroundColor), (have) => have !== light, 10000);
    const sum = (colour) => (colour.match(/\d+/g) ?? []).slice(0, 3).reduce((total, part) => total + Number(part), 0);
    check(sum(light) > 600 && sum(dark) < 200, `the ground is ${light} in light and ${dark} in dark`);
    await shot("18-about-390-dark", { whole: true });
    await press(eth.getByTestId("tab-bridge"));
    await rowsAre("the Bridge screen, dark", EVERY_STATE);
    await shot("19-bridge-390-dark", { whole: true });
    await page.emulateMedia({ colorScheme: "light" });
    if (!IS_NARROW) await page.setViewportSize(WINDOW);
    return `ground ${light} / ${dark}`;
});

// ------------------------------------------------ the terminal view beside the page

if (!term) console.log(`not run: the terminal view beside the page (tests/terminal.mjs). The account was made with a secret key (${ENGINE === "webkit" ? "this browser has no passkey device" : "SIGN_UP=key"}): there is no passkey to hand its key to a terminal with.`);
else
    await besideThePage(term, {
        a,
        step,
        check,
        name: ME,
        to: `0x${TO}`,
        rows,
        said,
        press,
        presses: () => presses,
        cancelOf: (at) => withdrawal(at).getByTestId("cancel"),
        unreloaded,
    });

let continued = 0;
await step(a, `opened at its own address (a typed address, a bookmark, a link), the app does not start there: eth.<network>/relay typed as a tab is asked which account goes on to eth, she continues as ${ME}, and the tab ends at home.<network>/@eth/relay, with the Relay screen in Home's frame`, async () => {
    check(eth.at()?.pathname !== "/relay", `the app is already at ${eth.at()?.pathname}`);
    // FAULT CAUGHT: the page's entry starts at the app's own address (gofractally/psibase#2892): the app draws
    // there, outside Home. (The tab is loaded anew by this step: the mark is held no further.)
    await eth.open("/relay", {
        ms: 90000,
        // (The network's own question, at its sign-in page: this browser has no session at the app's host yet.)
        between: async (tab) => {
            const go = tab.locator("button.si-btn", { hasText: new RegExp(`^\\s*Continue as ${ME}\\s*$`) });
            if (continued < 3 && new URL(tab.url()).host === `supervisor.${root}` && (await go.isVisible().catch(() => false))) {
                continued++;
                await press(go).catch(() => {});
            }
        },
    });
    await shows("where the tab is", async () => `${new URL(page.url()).origin}${new URL(page.url()).pathname}`, `${HOME}/@${APP}/relay`);
    check(eth.where() === "home", `the app's page is ${eth.where() === "tab" ? "the tab itself" : "not shown"}`);
    // FAULT CAUGHT: Home is reached, but with the app at its first screen: the place the person asked for is lost.
    await shows("where the app's frame is", async () => `${eth.at()?.origin}${eth.at()?.pathname}`, `${originOf(APP)}/relay`);
    await shows("the Relay screen's heading", () => text(eth.locator("main h2").first().locator("span").first()), "Ethereum, as this network knows it", 90000);
    await shows("the newest block there", async () => (await headersShown())[0], blockSaid("completed"), 90000);
    await shot("20-own-address-is-home");
    return `"Continue as ${ME}" pressed ${continued} time(s); the tab is at ${page.url()}`;
});

const made = term ? 5 : 4;
await step(a, `the bridge's query service answers ${ME} what is her own, asked by this browser now that it holds her session at the app's own host (she continued to eth as herself there): 116000 units held; her deposit of 1000000 units (999000 credited, a fee of 1000, a bounty of 500 to publisher, in the proven block); her ${made} withdrawals as the walk left them (800000 paid in batch 0, 50000 cancelled, 50000 in batch 1, 30000 waiting${term ? ", 20000 cancelled" : ""}), each to that address with a fee of 1000`, async () => {
    const own = await asked(QUERIES.mine);
    check(own.status === 200, `the query service answered ${own.status}: ${own.body.replace(/\s+/g, " ").slice(0, 300)}`);
    fs.writeFileSync(path.join(DIR, "read-own-mine.json"), own.body);
    side("own", String(made));
});

await done();
