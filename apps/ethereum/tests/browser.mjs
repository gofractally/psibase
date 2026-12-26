// The Ethereum bridge's page IN HOME'S FRAME, end to end, and the money flow
// with it; then the account's own Ethereum wallet on the same page; then the
// app's terminal view beside the page. Against a running chain that has the
// app, the Ethereum relay and the signing app deployed and the bridge bound
// to its vault (tests/walk.sh does that and then runs this; `tools/check-app
// ethereum` is the short way).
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
// THE EVIDENCE'S OWN SCRIPT, WITH ITS TWO MORE COINS. The bridge's batches
// are the test evidence's three, payment for payment (a batch's execution
// is proven with the evidence's own proof of it): batch 0 pays 0.008 ETH;
// batch 1 pays 0.001 ETH, 3 of the standard coin and 200 of the Tether-like
// one; batch 2 pays 0.0005 ETH to an address that refuses it (the vault
// keeps it) and 1 of the standard coin. So the walk asks for exactly those
// six payments, in that order, and whatever else it asks for it cancels. A
// BATCH IS OF THREE (batch 1 is): batches 0 and 2 are made when their oldest
// request has waited five minutes, and the walk does other things meanwhile.
// In the first wait the vault's registration of each coin and its deposit
// are proven and the page lists each WITH NOTHING PRESSED, as eth.#N beside
// its contract; the bridge's account names one's token `usdt` and the page
// says eth.usdt, while the other stays eth.#N; Move in for a coin shows its
// two calls, and Bring another token the vault's register call. Of batch
// 1's three requests the coin's is asked on the page and seen in the
// terminal view, and the last is asked in the terminal view and seen on the
// page. The second wait is the wallet's part. The payment the vault kept
// shows as there to claim once her Wallet has read Ethereum (the
// development node serves the evidence's own chain: tests/lib.sh), with the
// call that sends it on.
//
// THE COMMAND LINE'S OWN CHECKS of what the chain holds stay where they
// were in the flow (side.sh: credited, deposit-again, too-much, settled,
// complete-again), each a step of its own with the words it always had.
//
// WHAT THE QUERY SERVICE ANSWERS is asked at the same three points as
// before the page was there (after the deposit, after the batch is signed,
// after it is settled) and at two more (the three coins; batch 1, of three
// coins), by this browser's own request context at the app's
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
//     own figures to the same numbers: what is held (990000, then 189000
//     units), the deposit (1000000, 990000 credited), the withdrawal (its
//     address, 800000, the fee of 1000, in batch 0, then paid). AT THE
//     WALK'S END the browser does hold her session at the app's host (the
//     step before: the app's own address typed as a tab, where the network
//     asks which account goes on to eth), and the query service is asked
//     then what is hers, whole (`side.sh own`): her deposit with its
//     number, bounty, publisher and block, every withdrawal the walk made,
//     and what is held.
//
// HER OWN ETHEREUM, after the bridge's flow, as the same person in the same
// page: the wallet's part (its own heading below says what plays Ethereum
// there: a development node, a TEST TOOL, behind an https front that counts
// what the app asks). Settings names no built-in node for this network; she
// types her own; the Wallet shows her address from her vault; the faucet
// gives her ETH and the two coins, and NOTHING IS READ UNTIL SHE PRESSES
// (the front sees no request for 72 seconds with the page open); she adds
// the two coins by their contracts, sends ETH and each coin with the quote
// first, and the node's own word of every balance is held to the page's;
// a host she never allowed is said to be not allowed, a node that stopped
// is said to be not answering, and nothing is lost either way. At the end,
// her address is held to the one this script makes of her vault's public
// key alone.
//
// HER OWN DEPOSITS, BROUGHT OVER BY HERSELF, inside the wallet's part (its
// own heading below): NOBODY ELSE PLAYS THERE, no relayer runs and side.sh
// proves nothing. She names the front as her beacon node in Settings (the
// development node answers a light client's two routes too: a TEST beacon
// chain, on the clock of the relay's own network, where a block is final
// 24 to 36 seconds after its date); moves 0.02 ETH in FROM THE WALLET (one
// review of the one Ethereum transaction, its fee and the bridge's fee; one
// press); the page then sits open for 72 seconds and the front sees no
// request; she comes back, the proof is made and checked on her device
// (the beacon node asked once), and nothing is published. The same for 50
// of the Tether-like coin (two transactions, one press; the allowance is
// spent): read at once it says its block, and after the wait both proofs
// are ready on the Bridge screen. A deposit named by its hash on the
// Bridge screen's Move in: what is no deposit says so, and the evidence's
// own says credited. In Chromium a third (0.03 ETH) is sent from the
// Wallet and named IN THE TERMINAL VIEW by its hash, where its proof is
// made too (tests/terminal.mjs). UP TO HERE NOTHING WAS PUBLISHED. Then
// each press of Bring it over publishes one proof, and the deposit is
// credited with nothing else pressed, the part of the fee for whoever
// brings a deposit over being hers: the first on the Bridge screen; the
// coin's after she comes back (the relay has moved on by her own proof,
// and the read makes the coin's proof anew); the third in the terminal
// view, with `o`. (A client whose host takes no evidence for an app's own
// validator, one from before gofractally/psibase#2954, stops at the first
// of these presses, and the step says so.) What her vault asks of her at
// each move in is counted (passkey prompts, a sheet of Home's) and said
// in the step's line. At the walk's end `side.sh own` holds each of these
// deposits to the query service's word: its amount, what was credited,
// the fee, the bounty, and that its publisher is she.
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
// WHAT IS PLAYED: lib.sh says it. No proof the bridge checks comes from an
// Ethereum node; for the wallet, Ethereum is the development node (in
// memory, chain 1337, the evidence's own chain).
// The chain, the relay's check of every finality proof, the bridge's check
// of every receipt, the three providers' daemons, Home, the store, the
// wallet, the app's client plugin, the client's host with its `outside`
// call and the person's list of hosts, her vault and (in Chromium) clpsi
// and its vault are the real ones.
//
//   PSIBASE_HOST=<the network's name> PSIBASE_CA=<the CA's directory> NODE_EXTRA_CA_CERTS=<ca.pem> SHOTS=<dir> \
//   SIDE=<tests/side.sh> WALK_DIR=<where side.sh keeps its files> FIXTURE=<relay-fixture.json> CLPSI=<clpsi> \
//   ETH_DEVNODE=<the development node's program> \
//   [WALK_BROWSER=webkit] [SIGN_UP=key] [VIEW=390x844] node ethereum-browser.mjs <port>
//   (beside copies of Home's e2e lib.mjs, in-home.mjs and secret-key-steps.mjs, the Supervisor's e2e
//   first-contact.mjs, tests/terminal.mjs as ethereum-terminal.mjs, and playwright-core)
import { execFileSync, spawn } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import https from "node:https";
import path from "node:path";

import { besideThePage, broughtOverInTheTerminal, coinAskedInTheTerminal, coinsInTheTerminal, depositNamedInTheTerminal, signedIn } from "./ethereum-terminal.mjs";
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
/** The evidence's two coins (their contracts, 40 hex digits): a standard one of 18 decimals, and one that behaves as Tether does, of 6. */
const COINS = { coin: FIXTURE.coins[0].contract, tether: FIXTURE.coins[1].contract };
/** Where batch 1 pays the Tether-like coin, and the address that refuses ETH (batch 2's first payment). */
const TO_2 = FIXTURE.mixed.payments[2].address;
const REFUSER = FIXTURE.refuser;
{
    const pays = (batch) => batch.payments.map((p) => `${p.coin} ${p.address} ${p.amount}`).join();
    const ETH = "0".repeat(40);
    check(
        pays(FIXTURE.mixed) === [`${ETH} ${TO} 100000`, `${COINS.coin} ${TO} 300000000`, `${COINS.tether} ${TO_2} 200000000`].join() && pays(FIXTURE.kept) === [`${ETH} ${REFUSER} 50000`, `${COINS.coin} ${TO} 100000000`].join(),
        "the fixture's batches 1 and 2 are not the ones this walk was written for",
    );
}
/** A contract's address that is no coin of the bridge's (nobody's: the second address of the published test phrase). */
const NOT_A_COIN = "0x70997970C51812dc3A010C7d01b50e0d17dc79C8";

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
/** What the part of the page with that mark says: the first, where each coin has one (ETH is the first coin). */
const said = (testid) => text(eth.getByTestId(testid).first());
/** A coin's row among what is held, and in the vault's card, by the label the page shows it by. */
const heldRow = (label) => eth.locator(`[data-testid="held"][data-coin="${label}"]`);
const vaultRow = (label) => eth.locator(`[data-testid="vault-coin"][data-coin="${label}"]`);
const heldOf = (label) => text(heldRow(label).getByTestId("held-amount"));
/** What is in the vault of a coin, and what of it is locked. */
const vaultOf = async (label) => `${await text(vaultRow(label).getByTestId("reserve"))} | ${await text(vaultRow(label).getByTestId("locked"))}`;
/** The coins the page lists as held for her, by their labels, in its order. */
const labels = () => eth.locator('[data-testid="held"]').evaluateAll((all) => all.map((row) => row.getAttribute("data-coin")));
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
// inside itself, no words run out of the part that holds them, and everything that can be pressed is at least
// 44 px high.
const measure = () =>
    view().evaluate(() => {
        const named = (el) => (el.getAttribute("data-testid") ?? el.textContent ?? el.tagName).trim().slice(0, 40);
        const seen = [...document.querySelectorAll("body *")].filter((el) => el.checkVisibility());
        // (Words that do not wrap leave their own part while the part, and the page, stay as wide as they were:
        // each run of text is held to the box that lays it out.)
        const holder = (node) => {
            let el = node.parentElement;
            while (el && ["inline", "contents"].includes(getComputedStyle(el).display)) el = el.parentElement;
            return el;
        };
        const spills = [];
        const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
        for (let node = texts.nextNode(); node; node = texts.nextNode()) {
            if (node.textContent.trim() === "") continue;
            const el = holder(node);
            if (!el || !el.checkVisibility() || el.closest("select, input, textarea, script, style") || getComputedStyle(el).overflowX !== "visible") continue;
            const range = document.createRange();
            range.selectNodeContents(node);
            const words = range.getBoundingClientRect();
            const within = el.getBoundingClientRect();
            if (words.width > 0 && (words.right > within.right + 1 || words.left < within.left - 1)) spills.push(`${named(el)} (to ${Math.round(words.right)}, its part ends at ${Math.round(within.right)})`);
        }
        return {
            spills,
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
    check(m.spills.length === 0, `${where}: words run out of their part: ${m.spills.join(", ")}`);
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
/** How many passkey prompts there had been when the app was added. */
let promptsBeforeApp = 0;

// ------------------------------- the wallet's Ethereum: a development node, and its https front
//
// THE WALLET'S PART has an Ethereum to read and send to: offchain/devnode, A TEST TOOL, started here on a free port
// IN ITS EVIDENCE MODE: chain 1337 as the evidence's generator runs it, with the vault the walk's bridge is bound
// to, the two coins and the three executed batches on it (its funded account is the generator's own deployer: no
// key is made, read or kept by the walk). The app's plugin reaches a node only
// through the client's `outside` call, which is https to a host BY NAME that the person has allowed: so the node
// gets an https front here. The front hands each request on to the node and COUNTS what it saw, with the JSON-RPC
// methods asked (and, of a GET, its path: a beacon node's routes, which the node answers too when she brings her
// own deposits over): that count is how the walk holds that nothing is read because time passed.
//
// THE FRONT'S NAME IS outside.<the network's name>:<a free port>, NOT outside.localhost. The walk's browser is
// Home's e2e lib.mjs's (`pinned`), which is launched with resolver rules under which every name under the
// network's is this machine AND NO OTHER NAME IS ANYWHERE: there, outside.localhost is net::ERR_NAME_NOT_RESOLVED
// (seen, in this walk's first run). A name under the network's is the one kind a server of the walk's own can
// have in that browser. Nothing of the network serves it: it is another origin (another port), reached only by
// the client's `outside` call, for the host she allowed.
//
// THE FRONT'S CERTIFICATE IS THE NETWORK'S OWN, with its key: the pair tools/page-load/boot-chain.sh gave the
// node (PSIBASE_TLS_CERT and PSIBASE_TLS_KEY, or <PSIBASE_CA>/<the network's name>.pem and .key). That
// certificate is for every name under the network's, so it is the front's too; and its public key is the one
// thing lib.mjs's browser is told to take (`pinned`), so the front is taken on ANY machine, whether or not its
// keychain holds the developer CA. Nothing is signed here and the CA's key is not touched. (An earlier form made
// a key and had the CA sign a certificate for it: that browser took it only where the machine trusted the CA.)

/** What the development node said when it listened: its port, the funded address, the two coins, the vault. */
let devnode;
const startDevnode = () =>
    new Promise((resolve, reject) => {
        // (`--beacon`: a TEST beacon chain around its blocks, on the clock of the relay's own network, which walk.sh
        // wrote: what she proves her own deposits with. See "her own deposits" below.)
        const child = spawn(process.env.ETH_DEVNODE, ["serve", "--evidence", "--beacon", path.join(DIR, "network.json")], { stdio: ["ignore", "pipe", "inherit"] });
        // (However this script ends, the node is stopped; walk.sh stops it too, by this number.)
        process.on("exit", () => child.kill());
        fs.writeFileSync(path.join(DIR, "devnode.pid"), `${child.pid}\n`);
        let out = "";
        child.stdout.on("data", (d) => {
            out += d;
            if (!out.includes("\n")) return;
            const line = out.split("\n")[0];
            // (side.sh's faucet steps read the port from this file.)
            fs.writeFileSync(path.join(DIR, "devnode.json"), `${line}\n`);
            resolve(JSON.parse(line));
        });
        child.on("error", reject);
        child.on("exit", (code) => reject(new Error(`the development node ended (${code}) before it listened`)));
    });
/** The node itself, asked by this script (not through the front: the front counts only what the app asked). */
const rpc = async (method, ...params) => {
    const reply = await fetch(`http://127.0.0.1:${devnode.port}/`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ jsonrpc: "2.0", id: 1, method, params }) });
    const answer = await reply.json();
    check(answer.result !== undefined, `the development node answered ${method} with ${JSON.stringify(answer).slice(0, 300)}`);
    return answer.result;
};
const bare = (address) => address.replace(/^0x/i, "").toLowerCase();
/** What the node says an address holds: wei, and the smallest units of a coin (`balanceOf`). */
const ethAt = async (address) => BigInt(await rpc("eth_getBalance", `0x${bare(address)}`, "latest"));
const coinAt = async (coin, address) => BigInt(await rpc("eth_call", { to: coin, data: `0x70a08231${bare(address).padStart(64, "0")}` }, "latest"));
/** A whole number of a coin's smallest part as a decimal with `places` places, by this script's own rule (not the page's function). */
const decimal = (units, places) => {
    const digits = units.toString().padStart(places + 1, "0");
    const whole = digits.slice(0, digits.length - places);
    const fraction = places ? digits.slice(-places).replace(/0+$/, "") : "";
    return fraction ? `${whole}.${fraction}` : whole;
};

/** The network's name, without its port; and the front's: a name under it (above). */
const NETWORK = root.split(":")[0];
const FRONT = `outside.${NETWORK}`;
/** The node's https front: `host`, every request it `saw` ({ method, asked: the JSON-RPC methods }), `stop()`. */
let front;
const startFront = async () => {
    const ca = process.env.PSIBASE_CA ?? "";
    const certFile = process.env.PSIBASE_TLS_CERT ?? path.join(ca, `${NETWORK}.pem`);
    const keyFile = process.env.PSIBASE_TLS_KEY ?? path.join(ca, `${NETWORK}.key`);
    // THE WALK'S PART STOPS HERE WITHOUT THEM: nothing is weakened to go on without a certificate.
    check(fs.existsSync(certFile) && fs.existsSync(keyFile), `the network's own certificate and key are not at ${certFile} and ${path.basename(keyFile)} (PSIBASE_TLS_CERT and PSIBASE_TLS_KEY, or PSIBASE_CA's directory): the node's https front cannot have a certificate, and the wallet's part of the walk is not run`);
    const cert = fs.readFileSync(certFile);
    check(new crypto.X509Certificate(cert).checkHost(FRONT) !== undefined, `the network's certificate (${certFile}) is not for ${FRONT}: the node's https front cannot use it`);
    const saw = [];
    const cors = { "Access-Control-Allow-Origin": "*", "Access-Control-Allow-Headers": "*", "Access-Control-Allow-Methods": "GET, POST" };
    const server = https.createServer({ key: fs.readFileSync(keyFile), cert }, (req, res) => {
        const parts = [];
        req.on("data", (d) => parts.push(d));
        req.on("end", () => {
            const body = Buffer.concat(parts);
            // (A request with no body, as the browser's own question before a POST, asked no method: counted all the same.)
            let asked = [];
            try {
                const calls = body.length ? JSON.parse(body.toString()) : [];
                asked = (Array.isArray(calls) ? calls : [calls]).map((call) => String(call?.method));
            } catch {
                /* not JSON: counted all the same */
            }
            saw.push({ method: req.method, host: req.headers.host, asked, path: req.url });
            if (req.method === "OPTIONS") return void res.writeHead(204, cors).end();
            const on = http.request({ host: "127.0.0.1", port: devnode.port, path: req.url, method: req.method, headers: { "content-type": req.headers["content-type"] ?? "application/json", "content-length": body.length } }, (answer) => {
                const said = [];
                answer.on("data", (d) => said.push(d));
                answer.on("end", () => res.writeHead(answer.statusCode ?? 502, { ...cors, "Content-Type": answer.headers["content-type"] ?? "application/json" }).end(Buffer.concat(said)));
            });
            on.on("error", () => res.writeHead(502, cors).end());
            on.end(body);
        });
    });
    await new Promise((listening) => server.listen(0, "127.0.0.1", listening));
    const port = server.address().port;
    return {
        port,
        host: `${FRONT}:${port}`,
        saw,
        /** The JSON-RPC methods the app asked since the front had seen `from` requests. */
        askedSince: (from) => saw.slice(from).flatMap((one) => one.asked),
        /** What the app asked by GET since then: a beacon node's routes, each with what was asked of it. */
        gotSince: (from) => saw.slice(from).filter((one) => one.method === "GET").map((one) => one.path),
        stop: () =>
            new Promise((closed) => {
                server.close(() => closed());
                server.closeAllConnections();
            }),
    };
};
process.on("exit", () => front?.stop());

// HER ADDRESS FROM HER PUBLIC KEY, BY THIS SCRIPT: Keccak-256 (Ethereum's hash: not the SHA-3 that node:crypto
// has), an address's checksum form (EIP-55), and Base58Check, each written out here and held to published
// answers before it is used.
const MASK = (1n << 64n) - 1n;
const turn = (word, by) => (by === 0 ? word : ((word << BigInt(by)) | (word >> BigInt(64 - by))) & MASK);
const ROUNDS = [
    0x0000000000000001n, 0x0000000000008082n, 0x800000000000808an, 0x8000000080008000n, 0x000000000000808bn, 0x0000000080000001n, 0x8000000080008081n, 0x8000000000008009n,
    0x000000000000008an, 0x0000000000000088n, 0x0000000080008009n, 0x000000008000000an, 0x000000008000808bn, 0x800000000000008bn, 0x8000000000008089n, 0x8000000000008003n,
    0x8000000000008002n, 0x8000000000000080n, 0x000000000000800an, 0x800000008000000an, 0x8000000080008081n, 0x8000000000008080n, 0x0000000080000001n, 0x8000000080008008n,
];
const keccak256 = (bytes) => {
    const RATE = 136;
    const padded = Buffer.alloc((Math.floor(bytes.length / RATE) + 1) * RATE);
    Buffer.from(bytes).copy(padded);
    padded[bytes.length] ^= 0x01;
    padded[padded.length - 1] ^= 0x80;
    const state = Array(25).fill(0n);
    for (let block = 0; block < padded.length; block += RATE) {
        for (let lane = 0; lane < RATE / 8; lane++) state[lane] ^= padded.readBigUInt64LE(block + 8 * lane);
        for (const constant of ROUNDS) {
            const column = [0, 1, 2, 3, 4].map((x) => state[x] ^ state[x + 5] ^ state[x + 10] ^ state[x + 15] ^ state[x + 20]);
            for (let x = 0; x < 5; x++) {
                const mix = column[(x + 4) % 5] ^ turn(column[(x + 1) % 5], 1);
                for (let y = 0; y < 25; y += 5) state[x + y] ^= mix;
            }
            let [x, y] = [1, 0];
            let moving = state[1];
            for (let t = 0; t < 24; t++) {
                [x, y] = [y, (2 * x + 3 * y) % 5];
                const next = state[x + 5 * y];
                state[x + 5 * y] = turn(moving, (((t + 1) * (t + 2)) / 2) % 64);
                moving = next;
            }
            for (let row = 0; row < 25; row += 5) {
                const lanes = state.slice(row, row + 5);
                for (let at = 0; at < 5; at++) state[row + at] = lanes[at] ^ (~lanes[(at + 1) % 5] & MASK & lanes[(at + 2) % 5]);
            }
            state[0] ^= constant;
        }
    }
    const out = Buffer.alloc(32);
    for (let lane = 0; lane < 4; lane++) out.writeBigUInt64LE(state[lane], 8 * lane);
    return out;
};
/** 40 hex digits in Ethereum's checksum form. */
const checksummed = (digits) => {
    const lower = bare(digits);
    const hash = keccak256(Buffer.from(lower, "ascii")).toString("hex");
    return `0x${[...lower].map((digit, at) => (parseInt(hash[at], 16) >= 8 ? digit.toUpperCase() : digit)).join("")}`;
};
/** The address of a public key on secp256k1 (33 bytes, as a vault says it): the last 20 bytes of Keccak-256 of its two coordinates. */
const addressOfKey = (key) => checksummed(keccak256(crypto.ECDH.convertKey(key, "secp256k1", undefined, undefined, "uncompressed").subarray(1)).subarray(12).toString("hex"));
const BASE58 = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
/** The bytes of a Base58Check text, its four bytes of checksum held and left off. */
const base58check = (written) => {
    let number = 0n;
    for (const letter of written) {
        check(BASE58.includes(letter), "that is not Base58");
        number = number * 58n + BigInt(BASE58.indexOf(letter));
    }
    let hex = number.toString(16);
    if (hex.length % 2) hex = `0${hex}`;
    const bytes = Buffer.concat([Buffer.alloc([...written].findIndex((letter) => letter !== "1")), Buffer.from(hex, "hex")]);
    const sum = crypto.createHash("sha256").update(crypto.createHash("sha256").update(bytes.subarray(0, -4)).digest()).digest();
    check(sum.subarray(0, 4).equals(bytes.subarray(-4)), "that Base58Check text's checksum does not hold");
    return bytes.subarray(0, -4);
};
// (Held to published answers: Keccak-256 of nothing and of "abc"; and the address of the key 1, whose public key
// is the curve's own base point.)
check(keccak256(Buffer.alloc(0)).toString("hex") === "c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470" && keccak256(Buffer.from("abc")).toString("hex") === "4e03657aea45a94fc7d47ba826c8d667c0d1e6e33a64a036ec44f58fa12d6c45", "this script's Keccak-256 is not Keccak-256");
check(addressOfKey(Buffer.from("0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798", "hex")) === "0x7E5F4552091A69125d5DfCb7b8C2659029395Bdf", "this script's address of a public key is not Ethereum's");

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

await step(a, "Home does not show an app the account has not added: the store's page of it names it Ethereum bridge; Add app opens it in Home's frame, with its four places on the first line (Wallet, Bridge, Relay and a gear, Settings) and no bar of its own", async () => {
    const atHome = async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account)) === ME;
    promptsBeforeApp = prompted;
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
    // (The gear has no words on it: its name is its label.)
    await shows("the page's places", () => eth.locator('[data-testid="places"] a').evaluateAll((links) => links.map((l) => l.textContent.trim() || l.getAttribute("aria-label")).join(" | ")), "Wallet | Bridge | Relay | Settings", 90000);
    check((await eth.locator("header").count()) === 0, "the page draws a bar of its own in Home");
    check(new URL(page.url()).host === `home.${root}` && eth.where() === "home", `the tab is at ${page.url()}`);
    await install();
    return `framed by Home at ${eth.at()?.origin}`;
});

/** Her own Ethereum address, as the Wallet screen first showed it. */
let HERS;
await look("the app opens on her own Ethereum, on the network the bridge is bound to (Ethereum chain 1337): her vault answers with nothing asked of her (no passkey prompt, no note of a locked vault), her address is shown whole in the checksum form, and of what it holds the page says that no Ethereum node is set for this network: nothing was read", async () => {
    await shows("the screen's heading", () => text(eth.locator("main h2").first().locator("span").first()), "Your own Ethereum");
    await shows("the network", () => said("network"), "Ethereum chain 1337", 90000);
    // FAULT CAUGHT: the vault does not answer the app's plugin under Home (the screen then says it is locked, or
    // that it could not be asked, and shows no address); an address in another form than Ethereum's.
    HERS = await shows("her address", () => said("address"), (have) => /^0x[0-9a-fA-F]{40}$/.test(have), 90000);
    check(HERS !== HERS.toLowerCase() && HERS !== `0x${HERS.slice(2).toUpperCase()}`, `her address is not in the checksum form: ${HERS}`);
    check((await eth.getByTestId("vault").count()) === 0, `the page says of her vault: ${await said("vault-said")}`);
    // FAULT CAUGHT: a node asked that she never chose (this network has none built in), or the words of it lost.
    await shows("what the page says of the read", () => said("read-said"), "No Ethereum node is set for this network. Give your own in Settings.");
    await shows("when it was read", () => said("as-of"), "not read yet");
    await shot("02-wallet-no-node");
    check(prompted === promptsBeforeApp, `${prompted - promptsBeforeApp} passkey prompts were made as the app opened`);
    return `her address is ${HERS}; no passkey prompt since the app was added`;
});

await look("the Bridge screen reads the chain through the app's client plugin: nothing is held for alicesmith yet, written as an amount of the token eth; nothing is under way; nothing is in the vault; Move in and Move out are offered; and every change is followed (no \"not live\" mark)", async () => {
    await press(eth.getByTestId("tab-bridge"));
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

await look("WITH NOTHING PRESSED the Bridge screen shows the deposit: 0.0099 eth held for alicesmith, the deposit under way as credited (0.01, and 0.0099 after the fee), 0.01 in the vault and nothing locked", async () => {
    // FAULT CAUGHT: the bridge's word of the credit does not reach the page (no event followed, or applied to
    // another account's rows); what is held is not the wallet's word of it; an amount written at another scale.
    await shows("what the bridge holds for her", () => said("held-amount"), "0.0099");
    await rowsAre("the deposit under way", ["Move in 0.01 eth | credited"]);
    await shows("what was credited", () => text(eth.locator('[data-testid="deposit"] small')), "0.0099 after the fee");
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

await look("About, reached from Settings (it is not one of the page's places), says the bridge's terms as the chain has them: 1% to move in, 0.00001 eth to move out, a batch of 3, Ethereum chain 1337, the vault's address whole, the treasury and the three signers by name", async () => {
    await press(eth.getByTestId("tab-settings"));
    await press(eth.getByTestId("open-about"));
    const terms = {};
    for (const term of ["in", "out", "batch", "network", "vault", "treasury", "signers"]) terms[term] = await shows(`the term ${term}`, () => said(`term-${term}`), (have) => have.length > 0);
    // FAULT CAUGHT: terms written into the page (they are the chain's, and another network's differ), a fee at
    // another scale, an address cut short, an account's name without its @.
    check(terms.in.startsWith("1% of the amount; 50% of that"), `to move in: ${terms.in}`);
    check(terms.out.includes("0.00001 eth"), `to move out: ${terms.out}`);
    check(/\b3\b/.test(terms.batch), `the batch: ${terms.batch}`);
    check(terms.network.includes("1337"), `the network: ${terms.network}`);
    check(terms.vault.toLowerCase().includes(`0x${FIXTURE.vault}`), `the vault: ${terms.vault}`);
    check(terms.treasury.includes("@treasury"), `the treasury: ${terms.treasury}`);
    check(["@sigone", "@sigtwo", "@sigtri"].every((name) => terms.signers.includes(name)), `the signers: ${terms.signers}`);
    await shot("06-about");
    await press(eth.getByTestId("tab-bridge"));
    await shows("what the bridge holds for her", () => said("held-amount"), "0.0099");
});

await chain("an account cannot withdraw more than the bridge holds for it after the fee (asked of the chain as publisher, for whom the bridge holds the proof's bounty: alicesmith is a person now, and the command line cannot sign for her)", "too-much");

await look("Move in shows the call that deposits 0.01 for alicesmith, for an Ethereum wallet of her own: the network, the vault's address, the ETH to send and the data, each whole; and says that nothing was sent", async () => {
    await press(eth.getByTestId("open-in"));
    await eth.getByTestId("in-amount").fill("0.01");
    await shows("what she gets", () => said("in-get"), "eth, one for one, less 1%");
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
    await shows("what happens next", () => said("in-next"), "Nothing was sent. Send this from an Ethereum wallet of your own; then give the deposit's transaction hash below.");
    check((await eth.getByTestId("in-fee-ahead").count()) === 0, `Move in says another fee is ahead, and none is announced: ${await said("in-fee-ahead")}`);
    await shot("07-move-in");
    await press(eth.locator('[data-testid="move-in"] button[type="button"]').last());
    check((await eth.getByTestId("move-in").count()) === 0, "the Move in form did not close");
    return `to ${to}, data ${data.slice(0, 18)}…`;
});

await look("THE BRIDGE'S ACCOUNT ANNOUNCES ANOTHER FEE on what is moved in: 0.5%, all of it for whoever publishes the proof, from a day later (nobody else may: publisher is refused). About, which is open, says it with nothing pressed, under what moving in costs today; and Move in says from when the bridge keeps 0.5%", async () => {
    await press(eth.getByTestId("tab-settings"));
    await press(eth.getByTestId("open-about"));
    await shows("what moving in costs", () => said("term-in"), (have) => have.startsWith("1% of the amount; 50% of that"));
    check((await eth.getByTestId("term-in-next").count()) === 0, `About says an announced fee, and none is announced: ${await said("term-in-next")}`);
    side("announce", "50", "10000");
    // FAULT CAUGHT: an announced fee that reaches a page only when it is loaded anew (the terms are said to
    // everybody when they change), the announced fee shown as the fee of today, a time that is not the chain's.
    const next = await shows("what moving in costs from the announced time", () => said("term-in-next"), (have) => have.length > 0);
    untouched();
    check(next === "0.5% of the amount; 100% of that goes to whoever publishes the proof", `the announced cost: ${next}`);
    const today = await said("term-in");
    check(today.startsWith("1% of the amount; 50% of that"), `what moving in costs today, after the announcement: ${today}`);
    // (The time is the chain's: what the query service answers anybody, written as this browser writes a time.)
    const got = await asked("query { bridge { feeBps publisherBps nextFeeBps nextPublisherBps nextFeeAt } }");
    const terms = JSON.parse(got.body).data.bridge;
    check(terms.feeBps === 100 && terms.publisherBps === 5000 && terms.nextFeeBps === 50 && terms.nextPublisherBps === 10000 && Number(terms.nextFeeAt) > 0, `the chain's terms after the announcement: ${got.body.replace(/\s+/g, " ").slice(0, 300)}`);
    const from = (await view().evaluate((seconds) => new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "medium" }).format(new Date(seconds * 1000)), Number(terms.nextFeeAt))).replace(/\s+/g, " ");
    await shows("from when", () => said("term-in-from"), `Brought over from ${from} on, it costs`);
    await shot("07b-about-fee-announced");
    await press(eth.getByTestId("tab-bridge"));
    await press(eth.getByTestId("open-in"));
    await eth.getByTestId("in-amount").fill("0.01");
    await shows("what she gets today", () => said("in-get"), "eth, one for one, less 1%");
    await shows("what Move in says is ahead", () => said("in-fee-ahead"), `From ${from} the bridge keeps 0.5% of what is brought over from then on.`);
    await shot("07c-move-in-fee-announced");
    await press(eth.locator('[data-testid="move-in"] button[type="button"]').last());
    check((await eth.getByTestId("move-in").count()) === 0, "the Move in form did not close");
    return `from ${from}: ${next}`;
});

/** A move out asked on the page, of ETH or of the coin the page shows by `label`: the form, the coin's own fee and what will be taken before the press, the press. */
const moveOut = async (amount, taken, to, label = "eth") => {
    await press(eth.getByTestId("open-out"));
    if (label !== "eth") {
        presses++;
        await eth.getByTestId("out-coin").selectOption({ label });
    }
    await eth.getByTestId("out-amount").fill(amount);
    await eth.getByTestId("out-to").fill(to);
    // FAULT CAUGHT: ETH's fee charged on (or shown for) another coin, or a coin's amount at ETH's scale.
    await shows("the fee, before the press", () => said("out-fee"), label === "eth" ? "0.00001 eth" : `0 ${label}`);
    await shows("what will be taken, before the press", () => said("out-taken"), `${taken} ${label}`);
    await press(eth.getByTestId("out-ask"));
};
/** When her first request, and her request to the address that refuses ETH, were made: a batch of fewer than three is made five minutes after its oldest. */
let asked1;
let asked6;
/** The labels the page shows the evidence's two coins by: eth.#N once registered; the second is eth.usdt once named. */
let C1;
let C2;
/** The rows under her requests: her three deposits, as credited, the newest first. */
/**
 * WHAT SHE BRINGS OVER HERSELF, late in the walk ("her own deposits"), for every look after it: the rows "Under
 * way" gains (newest first); what the query service must then say of each (`side.sh own`); what the bridge holds
 * for her and what is in the vault, of ETH and of the Tether-like coin, as the page writes them (as the bridge's
 * flow leaves them, until then); and the newest block the Relay screen lists (none: the last the publisher's
 * finality proof named).
 */
const OWN = { rows: [], deposits: [], held: "0.00037", vault: "0.0005", held2: "47.5", vault2: "50", newest: undefined };
const deposited = () => [...OWN.rows, `Move in 250 ${C2} | credited`, `Move in 5 ${C1} | credited`, "Move in 0.01 eth | credited"];
/** The row of "Under way" at that place (0: the newest), by its mark. */
const withdrawal = (at) => eth.locator('[data-testid="withdrawal"]').nth(at);

let request;
await look("ON THE PAGE alicesmith asks to move out 0.008 to the fixture's address. What is not an address is refused in the plugin's words. Then: the fee and what will be taken before the press; her row AT ONCE, marked as not yet said by the chain; then, by the chain's word, waiting for a batch with Cancel, 0.00189 held and 0.00801 locked", async () => {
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
    await shows("what the bridge holds for her", () => said("held-amount"), "0.00189");
    await shows("the vault's totals", totals, "0.01 | 0.00801 | none");
    await shows("where it goes and its fee", () => text(withdrawal(0).locator("small").first()), `to ${TO_SHOWN} · fee 0.00001`);
    // (The row carries the request's number as the chain gave it: the first request of a new bridge is 1.)
    request = await withdrawal(0).getAttribute("data-request");
    check(request === "1", `the row's request is ${request}; the first request of this bridge is 1`);
    await shows("the Move out form, closed once the request is made", async () => String(await eth.getByTestId("move-out").count()), "0");
    await shot("08-move-out-waiting");
    asked1 = Date.now();
    return `request ${request}; what is not an address was refused with "${notAnAddress}"; ${prompted - promptsBefore} passkey prompts`;
});

await chain('a batch is of three requests here, and hers is one: asked now, the chain makes no batch ("ETH batch waits five minutes or request threshold")', "batch-early");

await look("ON THE PAGE alicesmith asks to move out 0.0005 more: her row at once, marked as not yet said by the chain; then waiting for a batch with Cancel, 0.00138 held and 0.00852 locked", async () => {
    const before = await drawnSoFar();
    await moveOut("0.0005", "0.00051", TO_SHOWN);
    await rowsAre("her second request, by the chain's word", ["Move out 0.0005 eth | waiting for a batch | Cancel", "Move out 0.008 eth | waiting for a batch | Cancel", "Move in 0.01 eth | credited"], 90000);
    await drewInOrder(before, "Move out 0.0005 eth | waiting for a batch | Pending", "Move out 0.0005 eth | waiting for a batch | Cancel");
    await shows("what the bridge holds for her", () => said("held-amount"), "0.00138");
    await shows("the vault's totals", totals, "0.01 | 0.00852 | none");
});

await look("ON THE PAGE she presses its Cancel: the row says cancelled at once, marked as not yet said by the chain; then cancelled by the chain's word, with no Cancel; 0.00189 is held for her again and 0.00801 is locked, on the page and on the chain", async () => {
    const before = await drawnSoFar();
    await press(withdrawal(0).getByTestId("cancel"));
    // FAULT CAUGHT: Cancel sends another request's number (the chain refuses, or cancels the wrong one); the
    // chain's word of it not reaching the page (the mark stays, or what is held stays short).
    await rowsAre("her second request, cancelled", ["Move out 0.0005 eth | cancelled", "Move out 0.008 eth | waiting for a batch | Cancel", "Move in 0.01 eth | credited"], 90000);
    await drewInOrder(before, "Move out 0.0005 eth | cancelled | Pending", "Move out 0.0005 eth | cancelled");
    await shows("what the bridge holds for her again", () => said("held-amount"), "0.00189");
    await shows("the vault's totals", totals, "0.01 | 0.00801 | none");
    check((await eth.getByTestId("not-cancelled").count()) === 0, `the page says: ${await said("not-cancelled")}`);
    const state = side("state");
    check(Number(state.locked) === 801000 && Number(state.reserve) === 1000000 && Number(state.liability) === 1000000, `the bridge's coin of ETH is ${JSON.stringify(state)}`);
    await shot("12-cancelled");
});

// ------------------------------------------------ the evidence's two more coins

await look("publisher proves the vault's registration of the evidence's first coin (its Registered event, in a block the relay holds). WITH NOTHING PRESSED the page lists it under ETH: eth.#N by its token's number, beside its contract's address whole, marked as not named by the bridge; nothing is held of it and nothing is in the vault", async () => {
    const registered = side("register", "coin");
    C1 = `eth.#${registered.token}`;
    // FAULT CAUGHT: the bridge's word of a new coin not reaching the page (the list stays ETH's alone until a
    // reload); a coin shown by what its contract calls itself, or with no address to tell it by.
    await shows("the coins the page lists", async () => JSON.stringify(await labels()), JSON.stringify(["eth", C1]), 90000);
    await shows("its contract, and that nobody named it", () => text(heldRow(C1).getByTestId("coin-contract")), `${checksummed(COINS.coin)} Not named by the bridge.`);
    await shows("what is held of it", () => heldOf(C1), "0");
    await shows("what is in the vault of it", () => vaultOf(C1), "0 | 0");
    untouched();
    return `token ${registered.token}: ${C1}`;
});

await look("publisher proves the vault's registration of the Tether-like coin: WITH NOTHING PRESSED the page lists it too, as eth.#N of its own token", async () => {
    const registered = side("register", "tether");
    C2 = `eth.#${registered.token}`;
    check(C2 !== C1, `both coins are ${C1}`);
    await shows("the coins the page lists", async () => JSON.stringify(await labels()), JSON.stringify(["eth", C1, C2]), 90000);
    await shows("its contract, and that nobody named it", () => text(heldRow(C2).getByTestId("coin-contract")), `${checksummed(COINS.tether)} Not named by the bridge.`);
    untouched();
    return `token ${registered.token}: ${C2}`;
});

await look("publisher proves the two coins' deposits (5 of the first, 250 of the Tether-like one, both for alicesmith, in the block of her ETH deposit). WITH NOTHING PRESSED: 4.95 and 247.5 are held for her (each less 1%, each written with its coin's own places: eight and six), 5 and 250 are in the vault, both deposits are under way as credited, and ETH's figures are as they were", async () => {
    side("deposit", "coin");
    side("deposit", "tether");
    // FAULT CAUGHT: a coin's amount written with ETH's places (247.5 of a coin of six places would read 2.475);
    // a coin's credit added to what is held of ETH; what is held of a coin not following the wallet's word.
    await shows(`what is held of ${C1}`, () => heldOf(C1), "4.95", 90000);
    await shows(`what is held of ${C2}`, () => heldOf(C2), "247.5", 90000);
    await rowsAre("under way, with the two deposits", ["Move out 0.0005 eth | cancelled", "Move out 0.008 eth | waiting for a batch | Cancel", ...deposited()]);
    await shows(`what is in the vault of ${C1}`, () => vaultOf(C1), "5 | 0");
    await shows(`what is in the vault of ${C2}`, () => vaultOf(C2), "250 | 0");
    check((await heldOf("eth")) === "0.00189" && (await totals()) === "0.01 | 0.00801 | none", `ETH's figures moved: ${await heldOf("eth")} held, ${await totals()}`);
    untouched();
    await shot("12b-two-coins-credited", { whole: true });
});

await look("the query service answers that the bridge has three coins: ETH, and the two as the vault registered them (18 decimals counted in 8 places, with 500000000 units in the vault; 6 and 6, with 250000000)", () => held("coins"));

await look("the bridge's account names the Tether-like coin's token usdt, with the token service's own setName. WITH NOTHING PRESSED the page says eth.usdt wherever it said eth.#N for it (what is held, the vault's card, her deposit's row), with its contract still beside it and no mark of a coin not named; the other coin is still eth.#N, not named", async () => {
    const named = side("name", "tether", "usdt");
    const was = C2;
    C2 = "eth.usdt";
    // FAULT CAUGHT: the name taken once and never again (the coin stays eth.#N until a reload); a name from
    // anywhere but the token service (this coin's contract calls itself USDT whoever names its token).
    await shows("the coins the page lists", async () => JSON.stringify(await labels()), JSON.stringify(["eth", C1, C2]), 90000);
    await shows("what is held of it", () => heldOf(C2), "247.5");
    await shows("what is in the vault of it", () => vaultOf(C2), "250 | 0");
    await rowsAre("under way, with the coin's name", ["Move out 0.0005 eth | cancelled", "Move out 0.008 eth | waiting for a batch | Cancel", ...deposited()]);
    await shows("its contract, with no mark", () => text(heldRow(C2).getByTestId("coin-contract")), checksummed(COINS.tether));
    check((await heldRow(C1).getByTestId("coin-unnamed").count()) === 1, `${C1} is no longer marked as not named`);
    check(!(await text(eth.locator("main"))).includes(was), `the page still says ${was}`);
    untouched();
    await shot("12c-a-coin-named", { whole: true });
    return `token ${named.token} is eth.usdt; ${C1} is not named`;
});

/** What each call of a sheet says, by its mark, in the sheet's order. */
const callParts = (sheet, testid) => sheet.getByTestId(testid).evaluateAll((all) => all.map((one) => one.textContent.replace(/\s+/g, " ").trim()));
const word = (value) => BigInt(value).toString(16).padStart(64, "0");

await look("Move in for eth.usdt shows TWO calls, in their order, each in the plugin's words: the coin's own approve, to the coin's contract, which allows the vault (and nobody else) to take exactly 2.5; then the vault's deposit of 2.5 of that coin for alicesmith. Neither sends ETH; nothing was sent", async () => {
    await press(eth.getByTestId("open-in"));
    presses++;
    await eth.getByTestId("in-coin").selectOption({ label: C2 });
    await eth.getByTestId("in-amount").fill("2.5");
    await shows("what she gets", () => said("in-get"), "eth.usdt, one for one, less 1%");
    await press(eth.getByTestId("in-ask"));
    const sheet = eth.getByTestId("move-in");
    await shows("the two steps", async () => (await callParts(sheet, "in-step")).join(" | "), "1. Allow the vault | 2. Deposit");
    const words = await callParts(sheet, "call-text");
    // FAULT CAUGHT: the approve for another spender than the vault, or for more than was typed; the deposit of
    // another coin, at another scale, or for another account; the two in the wrong order.
    check(words[0].toLowerCase() === `allow the vault (0x${FIXTURE.vault}) to take 2.500000 eth.usdt from you: a call to the coin at 0x${COINS.tether}`, `the first call says: ${words[0]}`);
    check(words[1].toLowerCase().startsWith(`deposit 2.500000 eth.usdt (the coin at 0x${COINS.tether}) into the vault, to be credited to ${ME}`), `the second call says: ${words[1]}`);
    const tos = (await callParts(sheet, "call-to")).map((to) => to.toLowerCase());
    check(tos.join() === [`0x${COINS.tether}`, `0x${FIXTURE.vault}`].join(), `the calls are to ${tos.join(" and ")}`);
    const data = await callParts(sheet, "call-data");
    check(data[0] === `0x095ea7b3${FIXTURE.vault.padStart(64, "0")}${word(2500000)}`, `the approve's data is ${data[0]}`);
    check(data[1].startsWith(`0x7a203236${COINS.tether.padStart(64, "0")}${word(2500000)}`) && data[1].length === 2 + 8 + 3 * 64, `the deposit's data is ${data[1]}`);
    check((await callParts(sheet, "call-value")).join() === "0,0", "a coin's call sends ETH");
    await shows("what happens next", () => said("in-next"), (have) => have.startsWith("Nothing was sent. Send these, in this order, from an Ethereum wallet of your own"));
    await shot("12d-move-in-a-coin", { whole: true });
    await press(eth.locator('[data-testid="move-in"] button[type="button"]').last());
    check((await eth.getByTestId("move-in").count()) === 0, "the Move in form did not close");
});

await look("Bring another token: the address of a coin the bridge has already is refused in the plugin's words; another contract's address shows the vault's register call for it (to the vault, no ETH, the address in its data), and says that nothing was sent", async () => {
    await press(eth.getByTestId("open-bring"));
    const sheet = eth.getByTestId("bring");
    await eth.getByTestId("bring-contract").fill(checksummed(COINS.tether));
    await press(eth.getByTestId("bring-ask"));
    // FAULT CAUGHT: the page judging the address itself; a second registration offered for a coin that is here.
    await shows("why not", () => said("bring-refused"), "the bridge has that coin already: eth.usdt");
    await eth.getByTestId("bring-contract").fill(NOT_A_COIN);
    await press(eth.getByTestId("bring-ask"));
    const words = await shows("what the call does, in the plugin's words", () => text(sheet.getByTestId("call-text")), (have) => have.toLowerCase().startsWith(`register the coin at ${NOT_A_COIN.toLowerCase()} with the vault`));
    check((await text(sheet.getByTestId("call-to"))).toLowerCase() === `0x${FIXTURE.vault}` && (await text(sheet.getByTestId("call-value"))) === "0", "the register call is not the vault's, or sends ETH");
    const data = await text(sheet.getByTestId("call-data"));
    check(data === `0x4420e486${bare(NOT_A_COIN).padStart(64, "0")}`, `the register call's data is ${data}`);
    await shows("what happens next", () => said("bring-next"), (have) => have.startsWith("Nothing was sent."));
    await shot("12e-bring-another-token", { whole: true });
    await press(sheet.locator('button[type="button"]').last());
    check((await eth.getByTestId("bring").count()) === 0, "the Bring form did not close");
    return `"${words}"`;
});

/** What the Bridge screen shows of her and of the vault, whole. */
const bridgeShown = async () => JSON.stringify([await rows(), await totals(), await labels()]);
await look("WITH NOTHING PRESSED for what is left of five minutes since her first request, the page shows what it showed: her request waits (a batch of fewer than three is made only then)", async () => {
    const before = await bridgeShown();
    const pressesBefore = presses;
    const wait = Math.max(0, asked1 + 305000 - Date.now());
    await page.waitForTimeout(wait);
    check((await bridgeShown()) === before && presses === pressesBefore, `the page showed ${before} and shows ${await bridgeShown()}`);
    return `${Math.round(wait / 1000)} s more`;
});

await chain("anyone (publisher) makes the batch: the bridge fixes the payments and asks the providers to sign their digest", "batch", "0");

await look("WITH NOTHING PRESSED her row says it is in batch 0, signed 0 of 3; Cancel is gone; the vault's open batch is 0", async () => {
    // FAULT CAUGHT: the batch not read from the chain's word (the row stays "waiting"), or Cancel still offered
    // for a withdrawal the bridge has committed to (the chain would refuse it).
    await rowsAre("her request, in the batch", ["Move out 0.0005 eth | cancelled", "Move out 0.008 eth | in batch 0, signed 0 of 3", ...deposited()]);
    await shows("the vault's open batch", () => said("open-batch"), "0");
    untouched();
});

await chain("two providers' daemons sign the digest once it is final, and the two signatures are gathered and checked against the vault's signers", "gather", "0");

await look("WITH NOTHING PRESSED her row says signed 2 of 3; 0.00189 is held for her, 0.01 is in the vault, 0.00801 is locked and the open batch is 0", async () => {
    // FAULT CAUGHT: the count is of something else than the gathered signatures (the signing requests, which are
    // three from the first), or the bridge's word of each gathering does not reach the page.
    await rowsAre("her request, signed", ["Move out 0.0005 eth | cancelled", "Move out 0.008 eth | in batch 0, signed 2 of 3", ...deposited()]);
    await shows("the vault's totals", totals, "0.01 | 0.00801 | 0");
    check((await said("held-amount")) === "0.00189", `what is held is ${await said("held-amount")}`);
    await shows("where it goes and its fee", () => text(withdrawal(1).locator("small").first()), `to ${TO_SHOWN} · fee 0.00001`);
    untouched();
    await shot("09-signed");
});

await look("the query service answers that 1000000 units of ETH are in the vault, 801000 are locked, the open batch is 0, and batch 0 pays 800000 units of ETH to that address, has two signatures gathered and its call to the vault", () => held("batch"));

/** The open batch's part of the page: what it pays, as "amount to address" a payment; its signers, as "@name state". */
const sheetPays = (sheet) => sheet.locator('[data-testid="batch-payments"] li').evaluateAll((all) => all.map((li) => [...li.children].map((part) => part.textContent.replace(/\s+/g, " ").trim()).join(" ")).join(" | "));
const sheetSigners = (sheet) => sheet.locator('[data-testid="batch-signers"] li').evaluateAll((all) => all.map((li) => [...li.children].map((part) => part.textContent.trim()).join(" ")));

await look("her row opens the batch, in place: it pays 0.008 eth to that address; @sigone and @sigtwo are gathered; and the call that executes it on the vault is shown whole, the very data the query service says and the test evidence's vault executed", async () => {
    await press(withdrawal(1).getByTestId("state"));
    const sheet = eth.getByTestId("batch");
    await shows("which batch", () => text(sheet.locator("h3")), "Batch 0");
    await shows("the batch's signatures", () => text(sheet.getByTestId("batch-signed")), "signed 2 of 3");
    // FAULT CAUGHT: another batch's payments, an amount at another scale, an address cut short.
    await shows("what it pays", () => sheetPays(sheet), `0.008 eth to ${TO_SHOWN}`);
    const signers = await sheetSigners(sheet);
    check(signers.length === 3 && signers[0] === "@sigone gathered" && signers[1] === "@sigtwo gathered" && /^@sigtri (published|not yet)$/.test(signers[2]), `the signers are ${JSON.stringify(signers)}`);
    // FAULT CAUGHT: the call asked for before two have signed and never again; its data not the bridge's.
    await shows("what the call does, in the plugin's words", () => text(sheet.getByTestId("call-text")), "Execute batch 0: 0.00800000 eth to 1 recipient", 90000);
    const to = await text(sheet.getByTestId("call-to"));
    check(to.toLowerCase() === `0x${FIXTURE.vault}`, `the call is to ${to}`);
    check((await text(sheet.getByTestId("call-network"))) === "Ethereum chain 1337" && (await text(sheet.getByTestId("call-value"))) === "0", "the call's network or value is not the vault's");
    const data = await text(sheet.getByTestId("call-data"));
    // (Bytes of an answer: JSON has none, and a door writes a list of numbers or their hex digits.)
    const said = answerOf("batch", "batch").batch.call;
    const service = Array.isArray(said) ? Buffer.from(said).toString("hex") : String(said);
    check(data === `0x${service.replace(/^0x/i, "").toLowerCase()}`, `the call's data on the page is ${data.slice(0, 40)}… (${data.length - 2} digits); the query service says ${service.slice(0, 38)}… (${service.length} digits)`);
    // (And it is the very call the test evidence's vault executed in the block proven next: the fixture's.)
    check(data === `0x${FIXTURE.calldata}`, `the call's data on the page is not the call the fixture's vault executed (${data.length - 2} digits; the fixture's ${FIXTURE.calldata.length})`);
    await shot("10-batch");
    return `the call's data is ${(data.length - 2) / 2} bytes`;
});

await chain("Ethereum's finality moves on to the block in which the vault executed the batch", "update", "completed");
await chain("publisher proves the vault's BatchExecuted event: the paid tokens are retired", "complete");

await look("WITH NOTHING PRESSED her row says paid; the open batch says it is settled, and in which Ethereum block; 0.00189 is still held for her, 0.002 is in the vault, nothing is locked and no batch is open", async () => {
    // FAULT CAUGHT: the settlement's word not reaching the page; the call still offered for a batch that is
    // paid (sending it again would fail on Ethereum).
    await rowsAre("her request, paid", ["Move out 0.0005 eth | cancelled", "Move out 0.008 eth | paid", ...deposited()]);
    const sheet = eth.getByTestId("batch");
    await shows("which batch", () => text(sheet.locator("h3")), "Batch 0");
    await shows("the batch's signatures", () => text(sheet.getByTestId("batch-signed")), "settled");
    await shows("where its execution is proven", () => text(sheet.getByTestId("batch-settled")), `Its execution is proven in the Ethereum block ${BLOCK("completed").hash}`);
    check((await sheet.getByTestId("call").count()) === 0, "the call is still offered for a settled batch");
    await shows("the vault's totals", totals, "0.002 | 0 | none");
    check((await said("held-amount")) === "0.00189", `what is held is ${await said("held-amount")}`);
    untouched();
    await shot("11-paid");
});

await chain("what the vault holds and what the bridge has issued are both 200000 units, and nothing is locked", "settled");
await chain("the same execution proven again is refused: a batch is settled once", "complete-again");
await look("the query service answers that batch 0 is settled in the proven block, 200000 units are in the vault and nothing is locked", () => held("settled"));

/** The second address of batch 1, and the address that refuses ETH, as an Ethereum wallet shows them. */
const TO_2_SHOWN = checksummed(TO_2);
const REFUSER_SHOWN = checksummed(REFUSER);
/** What batch 1 pays, as its sheet lists it, and what its call does, in the plugin's words: each coin by its label, with its own places. */
let BATCH_1_PAYS;
let BATCH_1_CALL;

await look("ON THE PAGE she asks to move out 0.001 eth (the batch's part is closed first): her row, waiting for a batch; 0.00088 held and 0.00101 locked", async () => {
    await press(eth.locator('[data-testid="batch"] button', { hasText: "Close" }));
    check((await eth.getByTestId("batch").count()) === 0, "the batch's part did not close");
    await moveOut("0.001", "0.00101", TO_SHOWN);
    await rowsAre("her third request", ["Move out 0.001 eth | waiting for a batch | Cancel", "Move out 0.0005 eth | cancelled", "Move out 0.008 eth | paid", ...deposited()], 90000);
    await shows("what the bridge holds for her", () => said("held-amount"), "0.00088");
    await shows("the vault's totals", totals, "0.002 | 0.00101 | none");
});

await look("ON THE PAGE she asks to move out 3 of the coin nobody named, to the same address: the form shows the coin's own fee (none) and that exactly 3 will be taken; her row AT ONCE, of that coin, marked as not yet said by the chain; then waiting for a batch with Cancel, 1.95 of it held and 3 of the 5 in the vault locked. What is held of ETH does not move", async () => {
    const before = await drawnSoFar();
    await moveOut("3", "3", TO_SHOWN, C1);
    // FAULT CAUGHT: a coin's withdrawal sent with ETH's token, or listed under ETH; ETH's fee taken for it; the
    // pending row left of ETH, or left there once the chain has said the request.
    await rowsAre("her request of the coin, by the chain's word", [`Move out 3 ${C1} | waiting for a batch | Cancel`, "Move out 0.001 eth | waiting for a batch | Cancel", "Move out 0.0005 eth | cancelled", "Move out 0.008 eth | paid", ...deposited()], 90000);
    await drewInOrder(before, `Move out 3 ${C1} | waiting for a batch | Pending`, `Move out 3 ${C1} | waiting for a batch | Cancel`);
    await shows(`what is held of ${C1}`, () => heldOf(C1), "1.95");
    await shows(`what is in the vault of ${C1}`, () => vaultOf(C1), "5 | 3");
    await shows("where it goes and its fee", () => text(withdrawal(0).locator("small").first()), `to ${TO_SHOWN} · fee 0`);
    check((await heldOf("eth")) === "0.00088" && (await totals()) === "0.002 | 0.00101 | none", `ETH's figures moved: ${await heldOf("eth")} held, ${await totals()}`);
    await shows("the Move out form, closed once the request is made", async () => String(await eth.getByTestId("move-out").count()), "0");
    await shot("12f-a-coin-moved-out", { whole: true });
});

if (term) {
    // (Each figure with its coin's own places: eight for the coin nobody named, six for eth.usdt.)
    await coinsInTheTerminal(
        term,
        { a, step, check, name: ME, unreloaded },
        [
            { label: C1, held: "1.95000000", reserve: "5.00000000", locked: "3.00000000" },
            { label: C2, held: "247.500000", reserve: "250.000000", locked: "0.000000" },
        ],
        `3.00000000 ${C1}`,
    );
    // (ETH is the first coin of the terminal's list; the Tether-like coin, of the newest token, is the third.)
    await coinAskedInTheTerminal(term, { a, step, check, name: ME, rows, presses: () => presses, unreloaded }, { label: C2, down: 2, to: `0x${TO_2}`, amount: "200", row: `Move out 200 ${C2}` });
} else {
    console.log("not run: the coin's request seen in the terminal view, and the third request asked there (no terminal with this way of signing up): the third request is asked on the page.");
    await look("ON THE PAGE she asks to move out 200 eth.usdt to the second address", async () => {
        await moveOut("200", "200", TO_2_SHOWN, C2);
        await shows("her request of eth.usdt", async () => (await rows())[0], `Move out 200 ${C2} | waiting for a batch | Cancel`, 90000);
    });
}

await look("of the request of 200 eth.usdt the page shows: 47.5 held, 200 of the 250 in the vault locked, and where it goes, the second address, with no fee", async () => {
    await shows(`what is held of ${C2}`, () => heldOf(C2), "47.5", 90000);
    await shows(`what is in the vault of ${C2}`, () => vaultOf(C2), "250 | 200");
    await shows("where it goes and its fee", () => text(withdrawal(0).locator("small").first()), `to ${TO_2_SHOWN} · fee 0`);
});

await chain("three requests wait: anyone (publisher) makes batch 1 of them at once", "batch", "1");
await chain("two providers' daemons sign batch 1's digest, and the two signatures are gathered", "gather", "1");

const IN_BATCH_1 = () => [`Move out 200 ${C2} | in batch 1, signed 2 of 3`, `Move out 3 ${C1} | in batch 1, signed 2 of 3`, "Move out 0.001 eth | in batch 1, signed 2 of 3"];
await look("WITH NOTHING PRESSED her three requests, of three coins, say they are in batch 1, signed 2 of 3, and the open batch is 1. The query service says batch 1 pays those three, in the order she asked, and that its digest is the one the evidence's vault says of them", async () => {
    await rowsAre("her three requests, in batch 1", [...IN_BATCH_1(), "Move out 0.0005 eth | cancelled", "Move out 0.008 eth | paid", ...deposited()], 90000);
    await shows("the vault's open batch", () => said("open-batch"), "1");
    untouched();
    await held("mixed");
});

await look("a row of batch 1 opens it, in place: what it pays in all, coin by coin; each payment with its coin, its amount in the coin's own places and its address whole; and the call that executes it, which names each coin's sum in the plugin's words and whose data is the very call the evidence's vault executed", async () => {
    await press(withdrawal(0).getByTestId("state"));
    const sheet = eth.getByTestId("batch");
    // FAULT CAUGHT: the batch drawn under every row it pays (three of her rows are of this batch: it was drawn
    // three times, in this walk's first run). It opens once, under the row that was pressed.
    await shows("how many times the batch is drawn, and under which row", async () => `${await sheet.count()} ${await withdrawal(0).getByTestId("batch").count()}`, "1 1");
    await shows("which batch", () => text(sheet.locator("h3")), "Batch 1");
    BATCH_1_PAYS = `0.001 eth to ${TO_SHOWN} | 3 ${C1} to ${TO_SHOWN} | 200 ${C2} to ${TO_2_SHOWN}`;
    BATCH_1_CALL = `Execute batch 1: 0.00100000 eth to 1 recipient, 3.00000000 ${C1} to 1 recipient, 200.000000 ${C2} to 1 recipient`;
    // FAULT CAUGHT: every payment written as ETH's, or summed across coins; a coin's payment under another's name.
    await shows("what it pays in all", () => text(sheet.getByTestId("batch-sums")), `In all: 0.001 eth, 3 ${C1}, 200 ${C2}`);
    await shows("what it pays", () => sheetPays(sheet), BATCH_1_PAYS);
    await shows("what the call does, in the plugin's words", () => text(sheet.getByTestId("call-text")), BATCH_1_CALL, 90000);
    const data = await text(sheet.getByTestId("call-data"));
    check(data === `0x${FIXTURE.mixed.calldata}`, `the call's data on the page is not the call the fixture's vault executed for batch 1 (${data.length - 2} digits; the fixture's ${FIXTURE.mixed.calldata.length})`);
    await shot("12g-batch-of-three-coins", { whole: true });
    await press(eth.locator('[data-testid="batch"] button', { hasText: "Close" }));
    return `the call's data is ${(data.length - 2) / 2} bytes`;
});

// ------------------------------------------------ a row in each state, and a narrow window

const EVERY_STATE = () => ["Move out 0.0005 eth | waiting for a batch | Cancel", ...IN_BATCH_1(), "Move out 0.0005 eth | cancelled", "Move out 0.008 eth | paid", ...deposited()];
await look("ON THE PAGE she asks to move out 0.0005 eth to an address that refuses ETH (a contract of the evidence's), which waits: a row in each state there is (waiting, in a batch, cancelled, paid, and the deposits credited), of three coins; 0.00037 held, 0.00152 locked, the open batch 1", async () => {
    await moveOut("0.0005", "0.00051", REFUSER_SHOWN);
    await rowsAre("a row in each state", EVERY_STATE(), 90000);
    asked6 = Date.now();
    await shows("what the bridge holds for her", () => said("held-amount"), "0.00037");
    await shows("the vault's totals", totals, "0.002 | 0.00152 | 1");
    await shows("where it goes and its fee", () => text(withdrawal(0).locator("small").first()), `to ${REFUSER_SHOWN} · fee 0.00001`);
    await shows("the Move out form, closed once the request is made", async () => String(await eth.getByTestId("move-out").count()), "0");
    // FAULT CAUGHT: rows numbered by their place on the page and not by the chain (a Cancel would then name another).
    const numbers = await eth.locator('[data-testid="withdrawal"]').evaluateAll((all) => all.map((row) => row.getAttribute("data-request")).join(" "));
    check(numbers === "6 5 4 3 2 1", `the rows' requests are ${numbers}; the chain numbered them 1 to 6 as they were asked`);
});

await look(`the Bridge screen at ${NARROW.width} wide${IS_NARROW ? "" : " (the same page: the window is made narrow, and nothing is loaded anew)"}, with a row in each state: no part of it is wider than the window or scrolls sideways, every row is whole, and everything that can be pressed is at least 44 px high`, async () => {
    if (!IS_NARROW) await page.setViewportSize(NARROW);
    await page.waitForTimeout(1000);
    await eth.shown();
    await rowsAre("a row in each state", EVERY_STATE());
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

await look(`the batch's part at ${NARROW.width} wide, opened from a row in batch 1: what it pays of its three coins, its signers, and the call that executes it with its data whole; the data wraps inside the window (no sideways scroll, in the page or in the part), and Copy and Close are at least 44 px high`, async () => {
    await press(withdrawal(1).getByTestId("state"));
    const sheet = eth.getByTestId("batch");
    await shows("which batch", () => text(sheet.locator("h3")), "Batch 1");
    await shows("what it pays", () => sheetPays(sheet), BATCH_1_PAYS);
    await shows("what the call does, in the plugin's words", () => text(sheet.getByTestId("call-text")), BATCH_1_CALL, 90000);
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

await look(`at ${NARROW.width} wide: no part of the Move out form, of Move in for a coin with its two calls, of Bring another token with its call, of the Relay screen or of About is wider than the window, no words run out of their part, and everything that can be pressed is at least 44 px high; and with the device set to dark the page is drawn dark`, async () => {
    await press(eth.getByTestId("open-out"));
    await eth.getByTestId("out-amount").fill("0.0001");
    await eth.getByTestId("out-to").fill(TO_SHOWN);
    await fits("the Move out form");
    await shot("16-move-out-390", { whole: true });
    await press(eth.locator('[data-testid="move-out"] button[type="button"]'));
    // FAULT CAUGHT: what a call does, which names an Ethereum address in its words, drawn past the right edge of
    // its form (the form and the page stayed 390 wide, so only the words' own measure tells).
    await press(eth.getByTestId("open-in"));
    await eth.getByTestId("in-coin").selectOption({ label: C2 });
    await eth.getByTestId("in-amount").fill("2.5");
    await press(eth.getByTestId("in-ask"));
    await eth.getByTestId("move-in").getByTestId("call-text").nth(1).waitFor({ timeout: T });
    await fits("Move in for a coin, with its two calls");
    await shot("16a-move-in-a-coin-390", { whole: true });
    await press(eth.locator('[data-testid="move-in"] button[type="button"]').last());
    await press(eth.getByTestId("open-bring"));
    await eth.getByTestId("bring-contract").fill(NOT_A_COIN);
    await press(eth.getByTestId("bring-ask"));
    await eth.getByTestId("bring").getByTestId("call-text").waitFor({ timeout: T });
    await fits("Bring another token, with its call");
    await shot("16b-bring-another-token-390", { whole: true });
    await press(eth.getByTestId("bring").locator('button[type="button"]').last());
    await press(eth.getByTestId("tab-relay"));
    await eth.getByTestId("slot").waitFor({ timeout: T });
    await fits("the Relay screen");
    await shot("17-relay-390", { whole: true });
    await press(eth.getByTestId("tab-settings"));
    await press(eth.getByTestId("open-about"));
    await eth.getByTestId("term-vault").waitFor({ timeout: T });
    await fits("About");
    const light = await view().evaluate(() => getComputedStyle(document.body).backgroundColor);
    await page.emulateMedia({ colorScheme: "dark" });
    const dark = await shows("the page's ground, with the device set to dark", () => view().evaluate(() => getComputedStyle(document.body).backgroundColor), (have) => have !== light, 10000);
    const sum = (colour) => (colour.match(/\d+/g) ?? []).slice(0, 3).reduce((total, part) => total + Number(part), 0);
    check(sum(light) > 600 && sum(dark) < 200, `the ground is ${light} in light and ${dark} in dark`);
    await shot("18-about-390-dark", { whole: true });
    await press(eth.getByTestId("tab-bridge"));
    await rowsAre("the Bridge screen, dark", EVERY_STATE());
    await shot("19-bridge-390-dark", { whole: true });
    await page.emulateMedia({ colorScheme: "light" });
    if (!IS_NARROW) await page.setViewportSize(WINDOW);
    return `ground ${light} / ${dark}`;
});

await chain("publisher proves the vault's execution of batch 1 (its BatchExecuted event, in the block the relay holds since batch 0's)", "complete", "mixed");

await look("WITH NOTHING PRESSED her three requests of batch 1 say paid, each of its coin; her last still waits; 0.001 eth, 2 and 50 are in the vault, with 0.00051 eth locked and nothing of the coins; what is held is as it was", async () => {
    await rowsAre("batch 1's requests, paid", ["Move out 0.0005 eth | waiting for a batch | Cancel", `Move out 200 ${C2} | paid`, `Move out 3 ${C1} | paid`, "Move out 0.001 eth | paid", "Move out 0.0005 eth | cancelled", "Move out 0.008 eth | paid", ...deposited()], 90000);
    await shows("the vault's totals", totals, "0.001 | 0.00051 | none");
    await shows(`what is in the vault of ${C1}`, () => vaultOf(C1), "2 | 0");
    await shows(`what is in the vault of ${C2}`, () => vaultOf(C2), "50 | 0");
    check((await heldOf("eth")) === "0.00037" && (await heldOf(C1)) === "1.95" && (await heldOf(C2)) === "47.5", `what is held moved: ${await heldOf("eth")}, ${await heldOf(C1)}, ${await heldOf(C2)}`);
    untouched();
    await shot("19b-batch-of-three-coins-paid", { whole: true });
});

await look("ON THE PAGE she asks to move out 1 more of the coin nobody named: it waits beside her request to the address that refuses ETH (the two are the evidence's batch 2, which is made when the first has waited five minutes); 0.95 held, 1 of the 2 in the vault locked", async () => {
    await moveOut("1", "1", TO_SHOWN, C1);
    await shows("her two requests that wait", async () => (await rows()).slice(0, 2).join(" ; "), `Move out 1 ${C1} | waiting for a batch | Cancel ; Move out 0.0005 eth | waiting for a batch | Cancel`, 90000);
    await shows(`what is held of ${C1}`, () => heldOf(C1), "0.95");
    await shows(`what is in the vault of ${C1}`, () => vaultOf(C1), "2 | 1");
});

// ====================================================== her own Ethereum: the wallet's part
//
// After the bridge's flow, on the same chain, as the same person, in the same page (never loaded anew). The
// faucet and the node's own word of what an address holds are asked by this script of the node itself
// (tests/side.sh give-eth, give-coins; `rpc` above); everything the APP asks goes through the front, which counts.

const attr = (locator, name) => locator.getAttribute(name, { timeout: 1000 }).catch(() => null);
/** The Wallet's coins as the page lists them, "symbol amount" a row. */
const coinsShown = () => eth.locator('[data-testid="coin"]').evaluateAll((all) => all.map((row) => `${row.querySelector('[data-testid="coin-symbol"]').textContent.trim()} ${row.querySelector('[data-testid="coin-amount"]').textContent.trim()}`));
const coinsAre = (what, want, ms = T) => shows(what, async () => JSON.stringify(await coinsShown()), JSON.stringify(want), ms);
/** What the wallet sent, newest first, "what | state" a row. */
const sentShown = () => eth.locator('[data-testid="sent"]').evaluateAll((all) => all.map((row) => `${row.querySelector('[data-testid="sent-what"]').textContent.replace(/\s+/g, " ").trim()} | ${row.querySelector('[data-testid="state"]').textContent.trim()}`));
/** The node's row in Settings: its address, whose it is, what is said of it, and the two states as the plugin gives them. */
const nodeShown = async () => {
    const node = eth.locator('[data-testid="node"]');
    return { count: await node.count(), address: await attr(node, "data-address"), whose: await text(node.locator(".chip")), said: await text(node.getByTestId("node-said")), allowed: await attr(node, "data-allowed"), answering: await attr(node, "data-answering") };
};
/** Her own node, typed in Settings and taken with "Use it"; the screen is left on Settings. */
const useNode = async (address) => {
    await press(eth.getByTestId("tab-settings"));
    await eth.getByTestId("own-address").fill(address);
    await press(eth.getByTestId("own-save"));
};
/** Somebody else on that Ethereum (the second address of the published test phrase: nobody's, on a node in memory). */
const OTHER = "0x70997970C51812dc3A010C7d01b50e0d17dc79C8";
/** The hashes of what she sends to OTHER (0x and 64 digits), in order: transactions of hers that are no deposits. */
const SENT_HASHES = [];
/** What the faucet gives her, and what she then sends to OTHER: in each coin's smallest part. */
const GIVEN = { eth: 2n * 10n ** 18n, test: 1000n * 10n ** 18n, usdt: 250500000n };
const SENT = { eth: 25n * 10n ** 16n, test: 125n * 10n ** 17n, usdt: 100250000n };

await look(`the wallet's Ethereum, for this walk: a development node (offchain/devnode, a TEST TOOL: chain 1337, in memory) is started in its evidence mode, so that its chain is the test evidence's own, with the vault the bridge is bound to and the two coins; an https front for it listens at outside.<the network's name>:<a free port> with a certificate the developer CA signed (the walk's browser resolves no name outside the network's: not outside.localhost); and that host is put on ${ME}'s list of outside hosts for the app from the client's own frame, as the client's own walk does it (the page cannot ask Home for it yet: this tree's page library has no question for a list of hosts)`, async () => {
    devnode = await startDevnode();
    check(devnode.chainId === 1337 && [devnode.funded, devnode.coins?.TestCoin, devnode.coins?.TetherLike].every((address) => /^0x[0-9a-f]{40}$/.test(address ?? "")), `the development node said ${JSON.stringify(devnode)}`);
    check(BigInt(await rpc("eth_chainId")) === 1337n, "the development node is not chain 1337");
    // FAULT CAUGHT: a node that answers no light client's route (her own deposits could then be proven by a relayer only).
    check(devnode.beacon === true, `the development node does not say it serves the test beacon chain: ${JSON.stringify(devnode)}`);
    // FAULT CAUGHT: a node of another chain than the evidence's (its vault would keep nothing for anybody).
    check(devnode.evidence === true && bare(devnode.vault ?? "") === FIXTURE.vault && bare(devnode.coins.TestCoin) === COINS.coin && bare(devnode.coins.TetherLike) === COINS.tether && bare(devnode.refuser ?? "") === REFUSER, `the development node's chain is not the evidence's: ${JSON.stringify(devnode)}`);
    front = await startFront();
    const hostFrame = page.frames().find((f) => f.url().startsWith(`https://supervisor.${root}/host.html`));
    check(hostFrame, `the tab has no frame of the client's host (supervisor.${root}/host.html)`);
    const listed = async () => (await hostFrame.evaluate((user) => globalThis.outsideHosts.list(user), ME)).map((row) => `${row.app} ${row.via} ${row.host}`);
    // (Nothing was allowed before: what the app's own page did so far put no host on her list.)
    check((await listed()).length === 0, `her list of outside hosts was not empty: ${JSON.stringify(await listed())}`);
    await hostFrame.evaluate(([user, app, via, host, allowed]) => globalThis.outsideHosts.set(user, app, via, host, allowed), [ME, APP, APP, front.host, true]);
    check(JSON.stringify(await listed()) === JSON.stringify([`${APP} ${APP} ${front.host}`]), `her list of outside hosts is ${JSON.stringify(await listed())}`);
    check(front.saw.length === 0, `the front was asked ${front.saw.length} times before she named it`);
    return `the node is on 127.0.0.1:${devnode.port}; its front is https://${front.host}; her list: ${(await listed()).join(", ")}`;
});

await look(`Settings (the gear) says that no node is built in for this network. She types her own: plain http is refused in the plugin's words; the front's https address, with "Use it", is listed as her own, the one asked first, and not asked yet: SETTING IT ASKS IT NOTHING. Keys shows the one wallet of her vault, with its one address`, async () => {
    await press(eth.getByTestId("tab-settings"));
    await shows("the screen's heading", () => text(eth.locator("main h2").first().locator("span").first()), "Ethereum node");
    await shows("the network", () => said("network"), "Ethereum chain 1337");
    // FAULT CAUGHT: a node of another network offered for this one (Ethereum's own, for chain 1337).
    await shows("what it says of built-in nodes", () => said("no-nodes"), "No node is built in for Ethereum chain 1337. Give your own.");
    check((await eth.getByTestId("node").count()) === 0, `Settings lists ${await eth.getByTestId("node").count()} nodes for this network`);
    await eth.getByTestId("own-address").fill(`http://${front.host}`);
    await press(eth.getByTestId("own-save"));
    const refused = await shows("why plain http is not taken", () => said("settings-refused"), (have) => have.includes("begins https://"));
    check((await eth.getByTestId("node").count()) === 0, "a node was listed for an address that was refused");
    await eth.getByTestId("own-address").fill(`https://${front.host}`);
    await press(eth.getByTestId("own-save"));
    // FAULT CAUGHT: her node not kept, or kept and not asked first; a state claimed of a node nobody asked.
    await shows("her node, listed", async () => JSON.stringify(await nodeShown()), JSON.stringify({ count: 1, address: front.host, whose: "your own", said: "Not asked yet.", allowed: "null", answering: "null" }));
    check(await eth.locator('[data-testid="node"] input').isChecked(), "her node is not the one asked first");
    check((await eth.getByTestId("settings-refused").count()) === 0, `Settings still says: ${await said("settings-refused")}`);
    check((await eth.getByTestId("own-address").inputValue()) === `https://${front.host}`, `"Your own" shows ${await eth.getByTestId("own-address").inputValue()}`);
    // FAULT CAUGHT: a node asked because it was named (a "test" of it nobody pressed for).
    check(front.saw.length === 0, `setting her node asked it ${front.saw.length} times: ${front.askedSince(0).join(", ")}`);
    const wallets = await eth.locator('[data-testid="wallet-name"]').evaluateAll((all) => all.map((row) => row.textContent.replace(/\s+/g, " ").trim()));
    check(JSON.stringify(wallets) === JSON.stringify(["This vault's wallet1 address"]) || JSON.stringify(wallets) === JSON.stringify(["This vault's wallet 1 address"]), `Keys lists ${JSON.stringify(wallets)}`);
    await shot("21-settings-her-own-node", { whole: true });
    return `plain http was refused with "${refused}"`;
});

await look("the Wallet screen, opened, asks her node (her opening it is the event): the same address, 0 ETH, and when that was read, with nothing to say of the read. Receive says the address again, whole, with Copy and no picture", async () => {
    const sawBefore = front.saw.length;
    await press(eth.getByTestId("tab-wallet"));
    // FAULT CAUGHT: the client's `outside` call refused or not answered for a host she allowed (the page then
    // says "not allowed" or "not answering" for it); a node's answer not read.
    const asOf = await shows("when it was read", () => said("as-of"), (have) => have.startsWith("as of "), 90000);
    check((await eth.getByTestId("read-said").count()) === 0, `the page says of the read: ${await said("read-said")}`);
    check((await said("address")) === HERS, `her address was ${HERS} and is ${await said("address")}`);
    await coinsAre("what she holds", ["ETH 0"]);
    const asked = front.askedSince(sawBefore);
    check(asked.includes("eth_chainId") && asked.includes("eth_getBalance"), `the front saw: ${asked.join(", ")}`);
    check(front.saw.every((one) => one.host === front.host), `the front was asked as ${[...new Set(front.saw.map((one) => one.host))].join(", ")}`);
    await press(eth.getByTestId("open-receive"));
    await shows("Receive's address", () => said("receive-address"), HERS);
    // (No QR code: the Bitcoin page's is a file of its own source. README, "No QR code".)
    check((await eth.locator('[data-testid="receive"] :is(canvas, svg, img)').count()) === 0, "Receive draws a picture");
    await shot("22-wallet-receive");
    await press(eth.locator('[data-testid="receive"] button', { hasText: "Close" }));
    return `${asOf}; the front saw ${front.saw.length - sawBefore} requests of the app: ${[...new Set(asked)].join(", ")}`;
});

await look(`the faucet gives her 2 ETH, 1000 of the test coin and 250.5 of the Tether-like one, on the node. WITH NOTHING PRESSED AND THE PAGE OPEN FOR 72 SECONDS the app asks the node nothing (the front sees no request at all) and the page shows what it showed: nothing is read because time passed`, async () => {
    const before = { saw: front.saw.length, shown: JSON.stringify([await coinsShown(), await said("as-of"), await sentShown()]) };
    side("give-eth", HERS, String(GIVEN.eth));
    side("give-coins", devnode.coins.TestCoin, HERS, String(GIVEN.test));
    side("give-coins", devnode.coins.TetherLike, HERS, String(GIVEN.usdt));
    check((await ethAt(HERS)) === GIVEN.eth && (await coinAt(devnode.coins.TestCoin, HERS)) === GIVEN.test && (await coinAt(devnode.coins.TetherLike, HERS)) === GIVEN.usdt, "the node does not say she holds what the faucet gave");
    const began = Date.now();
    await page.waitForTimeout(72000);
    // FAULT CAUGHT: a timer in the plugin or the page, a read on a block's arrival, a poll of any kind.
    check(front.saw.length === before.saw, `the front saw ${front.saw.length - before.saw} requests in ${Math.round((Date.now() - began) / 1000)} s with nothing pressed: ${front.askedSince(before.saw).join(", ")}`);
    const shown = JSON.stringify([await coinsShown(), await said("as-of"), await sentShown()]);
    check(shown === before.shown, `the page showed ${before.shown} and shows ${shown}`);
    untouched();
    return `${Math.round((Date.now() - began) / 1000)} s; the front has seen ${front.saw.length} requests in all, none of them in that time`;
});

await look("she presses Read again: 2 ETH, as the node says. The two coins are not on her list, and are not shown", async () => {
    const sawBefore = front.saw.length;
    await press(eth.getByTestId("read-again"));
    await coinsAre("what she holds", ["ETH 2"]);
    check(front.saw.length > sawBefore, "the front saw nothing of that read");
    check((await eth.getByTestId("read-said").count()) === 0, `the page says of the read: ${await said("read-said")}`);
    return `the front saw ${front.askedSince(sawBefore).length} calls of that read`;
});

/** A coin added by its contract's address: what the contract says of itself, shown before it is added; then on the list. */
const addCoin = async (contract, says, held) => {
    const listed = await coinsShown();
    await press(eth.getByTestId("open-token"));
    await eth.getByTestId("token-contract").fill(contract);
    check((await eth.getByTestId("token-said").count()) === 0 && (await eth.getByTestId("token-add").count()) === 0, "Add is offered before the contract was asked");
    await press(eth.getByTestId("token-ask"));
    // FAULT CAUGHT: a contract's words shown as the app's own (no quotes), or the coin added before she saw them.
    await shows("what the contract calls itself", () => said("token-symbol"), `“${says.symbol}”`);
    await shows("what it says its name is", () => said("token-name"), `“${says.name}”`);
    await shows("what it says its decimals are", () => said("token-decimals"), String(says.decimals));
    check((await text(eth.locator('[data-testid="token-said"] code').first())) === checksummed(contract), `the contract shown is ${await text(eth.locator('[data-testid="token-said"] code').first())}`);
    check(JSON.stringify(await coinsShown()) === JSON.stringify(listed), `the list changed before Add was pressed: ${JSON.stringify(await coinsShown())}`);
    if (says.shot) await shot(says.shot);
    await press(eth.getByTestId("token-add"));
    await coinsAre(`the list with “${says.symbol}”`, [...listed, `“${says.symbol}” ${held}`]);
    await shows("the form, closed once the coin is added", async () => String(await eth.getByTestId("add-token").count()), "0");
};

await look("she adds the two coins by their contracts' addresses. What each contract says of itself is shown IN QUOTES, beside its address, BEFORE it is added: “TEST”, “Test Coin”, 18; “USDT”, “Tether USD”, 6 (a stranger's words: any contract may say USDT). Added, each is on her list with what she holds of it, exact in its own decimals: 1000 and 250.5", async () => {
    await addCoin(devnode.coins.TestCoin, { symbol: "TEST", name: "Test Coin", decimals: 18, shot: "23-add-a-token" }, "1000");
    await addCoin(devnode.coins.TetherLike, { symbol: "USDT", name: "Tether USD", decimals: 6 }, "250.5");
    const names = await eth.locator('[data-testid="coin"] [data-testid="coin-name"]').evaluateAll((all) => all.map((one) => one.textContent.trim()));
    check(JSON.stringify(names) === JSON.stringify(["calls itself “Test Coin”", "calls itself “Tether USD”"]), `the coins' names are shown as ${JSON.stringify(names)}`);
    const addresses = await eth.locator('[data-testid="coin"] code').evaluateAll((all) => all.map((one) => one.textContent.trim()));
    check(JSON.stringify(addresses) === JSON.stringify([checksummed(devnode.coins.TestCoin), checksummed(devnode.coins.TetherLike)]), `the coins' contracts are shown as ${JSON.stringify(addresses)}`);
    await shot("24-wallet-coins");
});

/** One send on the page: the quote before the press, the row "sent" at once, "in block N" after Read again. */
const send = async (label, amount, row, picture) => {
    const listed = await coinsShown();
    const sentBefore = await sentShown();
    const promptsBefore = prompted;
    await press(eth.getByTestId("open-send"));
    presses++;
    await eth.getByTestId("send-coin").selectOption({ label });
    await eth.getByTestId("send-to").fill(OTHER);
    await eth.getByTestId("send-amount").fill(amount);
    check((await eth.getByTestId("send-quote").count()) === 0 && (await eth.getByTestId("send-go").count()) === 0, "Send is offered before a review");
    const atReview = front.saw.length;
    await press(eth.getByTestId("send-review"));
    // FAULT CAUGHT: a send with no quote before it; a quote of the page's own making (the node was not asked).
    const fee = await shows("Ethereum's fee, before the press", () => said("send-fee"), (have) => /^about 0\.\d+ ETH$/.test(have), 60000);
    const most = await said("send-fee-most");
    check(/^0\.\d+ ETH$/.test(most) && Number(most.split(" ")[0]) >= Number(fee.split(" ")[1]), `the most it can cost is shown as ${most}, with a fee of ${fee}`);
    await shows("which node said so", () => said("send-server"), front.host);
    const quoted = front.askedSince(atReview);
    check(quoted.includes("eth_estimateGas") && !quoted.includes("eth_sendRawTransaction"), `for the quote the front saw: ${quoted.join(", ")}`);
    check(JSON.stringify(await sentShown()) === JSON.stringify(sentBefore), "something was sent by the review");
    if (picture) await shot(picture);
    const atSend = front.saw.length;
    await press(eth.getByTestId("send-go"));
    // FAULT CAUGHT: the row shown only once a block has it (nothing for her to see meanwhile).
    await shows("her send's row, at once", async () => JSON.stringify(await sentShown()), JSON.stringify([`${row} | sent`, ...sentBefore]), 60000);
    await shows("the form, closed once it is sent", async () => String(await eth.getByTestId("send").count()), "0");
    await page.waitForTimeout(1500);
    // FAULT CAUGHT: more than one transaction sent for one press; a read made by the send (nobody pressed for one).
    const sending = front.askedSince(atSend);
    check(sending.filter((method) => method === "eth_sendRawTransaction").length === 1 && sending.at(-1) === "eth_sendRawTransaction", `for the send the front saw: ${sending.join(", ")}`);
    check(JSON.stringify(await coinsShown()) === JSON.stringify(listed), `what she holds changed on the page with no read: ${JSON.stringify(await coinsShown())}`);
    const hash = `0x${bare((await attr(eth.locator('[data-testid="sent"]').first(), "data-hash")) ?? "")}`;
    const receipt = await rpc("eth_getTransactionReceipt", hash);
    check(receipt && receipt.status === "0x1", `the node's receipt of ${hash} is ${JSON.stringify(receipt)}`);
    SENT_HASHES.push(hash);
    const block = Number(BigInt(receipt.blockNumber));
    await press(eth.getByTestId("read-again"));
    await shows("her send's row, after a read", async () => (await sentShown())[0], `${row} | in block ${block}`, 60000);
    return `${row}: ${fee}, at most ${most}; ${hash.slice(0, 12)}… in block ${block}; ${prompted - promptsBefore} passkey prompts`;
};

await look("she sends 0.25 ETH to another address. Review asks her node what it costs and shows Ethereum's fee, the most it can cost and which node said so BEFORE anything is sent; Send signs with her vault (no passkey prompt) and sends exactly one transaction; the row says \"sent\" at once, with no read; after Read again it says the block the node put it in", () => send("ETH", "0.25", "Sent 0.25 ETH", "25-send-eth-reviewed"));
await look("she sends 12.5 of the test coin, the same way: its quote first, its row \"sent\" at once, \"in block N\" after a read", () => send("“TEST”", "12.5", "Sent 12.5 “TEST”"));
await look("she sends 100.25 of the Tether-like coin (6 decimals; its transfer answers nothing, as Tether's), the same way", () => send("“USDT”", "100.25", "Sent 100.25 “USDT”"));

await look("WHAT THE NODE ITSELF SAYS is what the page says: asked directly, her address holds 987.5 and 150.25 of the two coins and the ETH the page shows to the last wei (2, less 0.25 and the three fees); the other address holds exactly 0.25 ETH, 12.5 and 100.25; and her address has sent three transactions", async () => {
    const hers = { eth: await ethAt(HERS), test: await coinAt(devnode.coins.TestCoin, HERS), usdt: await coinAt(devnode.coins.TetherLike, HERS) };
    const others = { eth: await ethAt(OTHER), test: await coinAt(devnode.coins.TestCoin, OTHER), usdt: await coinAt(devnode.coins.TetherLike, OTHER) };
    // FAULT CAUGHT: another amount sent than was typed (a scale, a coin's decimals); a balance of another address.
    check(others.eth === SENT.eth && others.test === SENT.test && others.usdt === SENT.usdt, `the other address holds ${JSON.stringify(others, (_, value) => (typeof value === "bigint" ? String(value) : value))}`);
    check(hers.test === GIVEN.test - SENT.test && hers.usdt === GIVEN.usdt - SENT.usdt, `she holds ${hers.test} and ${hers.usdt} of the coins`);
    const fees = GIVEN.eth - SENT.eth - hers.eth;
    check(fees > 0n && fees < 10n ** 16n, `the three fees came to ${decimal(fees, 18)} ETH`);
    // (The page's last read was after the last send: what it shows is the node's word now.)
    await coinsAre("what the page says she holds", [`ETH ${decimal(hers.eth, 18)}`, `“TEST” ${decimal(hers.test, 18)}`, `“USDT” ${decimal(hers.usdt, 6)}`]);
    check(decimal(hers.test, 18) === "987.5" && decimal(hers.usdt, 6) === "150.25", "this script's own decimals are off");
    check(BigInt(await rpc("eth_getTransactionCount", HERS.toLowerCase(), "latest")) === 3n, "her address has not sent three transactions");
    const sent = await sentShown();
    check(sent.length === 3 && sent.every((row) => / \| in block \d+$/.test(row)), `what she sent is shown as ${JSON.stringify(sent)}`);
    await shot("26-wallet-sent", { whole: true });
    return `she holds ${decimal(hers.eth, 18)} ETH (the three fees: ${decimal(fees, 18)} ETH), on the node and on the page`;
});

await look(`her own Ethereum at ${NARROW.width} wide${IS_NARROW ? "" : " (the same page, made narrow)"}: the Wallet with its coins and what it sent, Receive, Send with its quote, Add a token with what a contract says (the Tether-like coin is removed from her list and added again there), and Settings: no part is wider than the window or scrolls sideways, and everything that can be pressed is at least 44 px high; with the device set to dark, the Wallet and Settings are drawn dark`, async () => {
    if (!IS_NARROW) await page.setViewportSize(NARROW);
    await page.waitForTimeout(1000);
    await eth.shown();
    const listed = await coinsShown();
    await fits("the Wallet screen");
    await shot("27-wallet-390", { whole: true });
    await press(eth.getByTestId("open-receive"));
    await eth.getByTestId("receive-address").waitFor({ timeout: T });
    await fits("Receive");
    await press(eth.locator('[data-testid="receive"] button', { hasText: "Close" }));
    await press(eth.getByTestId("open-send"));
    presses++;
    await eth.getByTestId("send-coin").selectOption({ label: "“USDT”" });
    await eth.getByTestId("send-to").fill(OTHER);
    await eth.getByTestId("send-amount").fill("1.5");
    await press(eth.getByTestId("send-review"));
    await eth.getByTestId("send-fee").waitFor({ timeout: T });
    await fits("the Send form, reviewed");
    await shot("28-send-390", { whole: true });
    // (Reviewed and not sent: Cancel.)
    await press(eth.locator('[data-testid="send"] button[type="button"]', { hasText: "Cancel" }));
    check((await sentShown()).length === 3, "the send that was only reviewed was sent");
    // FAULT CAUGHT: a coin that cannot be taken off the list, or one that comes back by itself.
    await press(eth.locator('[data-testid="coin"]').nth(2).getByTestId("coin-remove"));
    await coinsAre("her list without the Tether-like coin", listed.slice(0, 2));
    await press(eth.getByTestId("open-token"));
    await eth.getByTestId("token-contract").fill(devnode.coins.TetherLike);
    await press(eth.getByTestId("token-ask"));
    await shows("what the contract calls itself", () => said("token-symbol"), "“USDT”");
    await fits("Add a token, with what the contract says");
    await shot("29-add-a-token-390", { whole: true });
    await press(eth.getByTestId("token-add"));
    await coinsAre("her list with the coin again", listed);
    await press(eth.getByTestId("tab-settings"));
    await eth.getByTestId("node").waitFor({ timeout: T });
    await fits("Settings");
    await shot("30-settings-390", { whole: true });
    const light = await view().evaluate(() => getComputedStyle(document.body).backgroundColor);
    await page.emulateMedia({ colorScheme: "dark" });
    const dark = await shows("the page's ground, with the device set to dark", () => view().evaluate(() => getComputedStyle(document.body).backgroundColor), (have) => have !== light, 10000);
    const sum = (colour) => (colour.match(/\d+/g) ?? []).slice(0, 3).reduce((total, part) => total + Number(part), 0);
    check(sum(light) > 600 && sum(dark) < 200, `the ground is ${light} in light and ${dark} in dark`);
    await shot("31-settings-390-dark", { whole: true });
    await press(eth.getByTestId("tab-wallet"));
    await coinsAre("the Wallet, dark", listed, 90000);
    await shot("32-wallet-390-dark", { whole: true });
    await page.emulateMedia({ colorScheme: "light" });
    if (!IS_NARROW) await page.setViewportSize(WINDOW);
    return `ground ${light} / ${dark}`;
});

// ------------------------------------------------ batch 2, and what the vault kept
//
// Her node is the evidence's own chain, on which the vault executed batch 2 long since and kept its first payment
// for the address that refused it. The BRIDGE learns of the execution only now, from its proof; and the plugin asks
// the vault what it keeps only for the addresses of payments the bridge says are paid, when her Wallet reads.

/** The rows under way at the walk's end: every request paid or cancelled. */
const SETTLED = () => [`Move out 1 ${C1} | paid`, "Move out 0.0005 eth | paid", `Move out 200 ${C2} | paid`, `Move out 3 ${C1} | paid`, "Move out 0.001 eth | paid", "Move out 0.0005 eth | cancelled", "Move out 0.008 eth | paid", ...deposited()];

await look("WITH NOTHING PRESSED for what is left of five minutes since her request to the address that refuses ETH (most of it went by in the wallet's part), the front sees no request", async () => {
    const sawBefore = front.saw.length;
    const wait = Math.max(0, asked6 + 305000 - Date.now());
    await page.waitForTimeout(wait);
    check(front.saw.length === sawBefore, `the front saw ${front.saw.length - sawBefore} requests with nothing pressed: ${front.askedSince(sawBefore).join(", ")}`);
    return `${Math.round(wait / 1000)} s more`;
});
await chain("anyone (publisher) makes batch 2: her two requests that waited, of two coins", "batch", "2");
await chain("two providers' daemons sign batch 2's digest, and the two signatures are gathered", "gather", "2");
await chain("publisher proves the vault's execution of batch 2: its BatchExecuted event (the vault paid the coin, and KEPT the ETH for the address that refused it)", "complete", "kept");

await look("the Bridge screen: both requests of batch 2 say paid (to the bridge a payment the vault kept is paid: its part is done); 0.0005 eth, 1 and 50 are in the vault and nothing is locked. NOTHING IS SHOWN AS KEPT YET: what the vault keeps is Ethereum's to say, and her Wallet has not read Ethereum since", async () => {
    const sawBefore = front.saw.length;
    await press(eth.getByTestId("tab-bridge"));
    await rowsAre("every request, settled", SETTLED(), 90000);
    await shows("the vault's totals", totals, "0.0005 | 0 | none");
    await shows(`what is in the vault of ${C1}`, () => vaultOf(C1), "1 | 0");
    await shows(`what is in the vault of ${C2}`, () => vaultOf(C2), "50 | 0");
    check((await heldOf("eth")) === "0.00037" && (await heldOf(C1)) === "0.95" && (await heldOf(C2)) === "47.5", `what is held: ${await heldOf("eth")}, ${await heldOf(C1)}, ${await heldOf(C2)}`);
    // FAULT CAUGHT: a node asked because the bridge said something (nobody pressed for a read of Ethereum).
    await page.waitForTimeout(3000);
    check((await eth.getByTestId("kept-list").count()) === 0, `the Bridge screen shows as kept: ${await text(eth.getByTestId("kept-list"))}`);
    check(front.saw.length === sawBefore, `the front saw ${front.saw.length - sawBefore} requests when the Bridge screen opened: ${front.askedSince(sawBefore).join(", ")}`);
});

await look("she opens the Wallet (which reads her node: her opening it is the event) and goes back to the Bridge screen: under \"Kept by the vault\" it shows 0.0005 eth there to claim, for the address that refused it, whole. Claim shows the call that sends it on, in the plugin's words: to the vault, no ETH, for that coin and that address. What her other paid requests went to, the vault keeps nothing for", async () => {
    const sawBefore = front.saw.length;
    await press(eth.getByTestId("tab-wallet"));
    await shows("the front, asked", async () => String(front.askedSince(sawBefore).includes("eth_call")), "true", 60000);
    await press(eth.getByTestId("tab-bridge"));
    const keptRows = () => eth.locator('[data-testid="kept"]').evaluateAll((all) => all.map((row) => `${row.getAttribute("data-coin")} | ${row.querySelector('[data-testid="kept-amount"]').textContent.replace(/\s+/g, " ").trim()} | ${row.querySelector("small").textContent.replace(/\s+/g, " ").trim()}`));
    // FAULT CAUGHT: what the vault keeps never asked, or asked for another coin or address than the payment's; a
    // kept payment of ETH shown as another coin's; an amount at Ethereum's scale (wei) and not the bridge's.
    await shows("what the vault keeps", async () => JSON.stringify(await keptRows()), JSON.stringify([`eth | 0.0005 eth | there to claim, for ${REFUSER_SHOWN}`]), 90000);
    await rowsAre("every request, as it was", SETTLED());
    const row = eth.locator('[data-testid="kept"]').first();
    await press(row.getByTestId("claim"));
    const words = await shows("what the call does, in the plugin's words", () => text(row.getByTestId("call-text")), (have) => have.length > 0, 60000);
    // FAULT CAUGHT: a claim call for another coin than the one kept, or for another address.
    check(words.toLowerCase() === `send on what the vault keeps of eth for 0x${REFUSER}`, `the call says: ${words}`);
    check((await text(row.getByTestId("call-to"))).toLowerCase() === `0x${FIXTURE.vault}` && (await text(row.getByTestId("call-value"))) === "0" && (await text(row.getByTestId("call-network"))) === "Ethereum chain 1337", "the claim's call is not the vault's, or sends ETH");
    const data = await text(row.getByTestId("call-data"));
    check(data === `0xb4ba9e11${"0".repeat(64)}${REFUSER.padStart(64, "0")}`, `the claim's data is ${data}`);
    check((await eth.getByTestId("claim-refused").count()) === 0, `the page says: ${await said("claim-refused")}`);
    await shot("32b-kept-by-the-vault", { whole: true });
    // (The call is put away, and she is on the Wallet again, read, for what follows.)
    await press(row.getByTestId("claim"));
    check((await row.getByTestId("call").count()) === 0, "the claim's call did not close");
    await press(eth.getByTestId("tab-wallet"));
    await shows("the Wallet, with her coins", async () => String((await coinsShown()).length), "3", 90000);
    await shows("the Wallet, read", async () => `${await eth.getByTestId("read-said").count()} ${(await said("as-of")).startsWith("as of ")}`, "0 true", 60000);
    await page.waitForTimeout(2000);
    return `"${words}"; the front saw ${front.saw.length - sawBefore} requests of the app`;
});

// ====================================================== her own deposits: she brings them over herself
//
// NOBODY ELSE PLAYS IN THIS PART: no relayer runs, and side.sh proves nothing. She moves coins in FROM HER WALLET
// (one review, one press: the app sends the Ethereum transactions itself, each signed by her vault), and when
// Ethereum has made a deposit final SHE PUBLISHES ITS PROOF HERSELF with one press ("Bring it over"); the part of
// the bridge's fee that goes to whoever brings a deposit over is then hers. A deposit sent from any wallet is
// brought over the same way, named by its transaction's hash: on the page (the Bridge screen's Move in), and in
// the terminal view, which has no vault and so sends none.
//
// WHAT PLAYS ETHEREUM'S CONSENSUS is the development node's TEST BEACON CHAIN (offchain/devnode/src/beacon.rs: one
// known key signs as the whole sync committee, on the clock of the relay's own network; a block is final there 24
// to 36 seconds after its date, where Ethereum takes about a quarter of an hour). It is answered through the same
// https front as the node, which she names as her own beacon node in Settings: the second kind of host the app
// asks. EVERY PROOF IS REALLY CHECKED: the finality update's signature by the relay's validator on the chain, each
// header against its child's parent hash and the receipt's trie against the header's root both in the plugin, on
// her device, before anything is published, and again by the relay and the bridge.
//
// NOTHING IS READ BECAUSE TIME PASSED: the front counts every request, and sees none while the page sits open on
// a deposit that is on its way. A read is hers: she opens a screen, comes back to it, or presses Read again.

/** Her own deposits as the page lists them under "Moving in", newest first: "what | state" a row. */
const movesShown = () => eth.locator('[data-testid="own-deposit"]').evaluateAll((all) => all.map((row) => `${row.querySelector('[data-testid="own-what"]').textContent.replace(/\s+/g, " ").trim()} | ${row.querySelector('[data-testid="own-state"]').textContent.trim()}`));
const movesAre = (what, want, ms = T) => shows(what, async () => JSON.stringify(await movesShown()), JSON.stringify(want), ms);
/** One of them, by its Ethereum transaction's hash (0x and 64 digits), and the plugin's sentence of it. */
const moveRow = (hash) => eth.locator(`[data-testid="own-deposit"][data-hash="${bare(hash)}"]`);
const moveSaid = (hash) => text(moveRow(hash).getByTestId("own-said"));
/** The beacon node's row in Settings, as `nodeShown` reads an Ethereum node's. */
const beaconShown = async () => {
    const node = eth.locator('[data-testid="beacon"]');
    return { count: await node.count(), address: await attr(node, "data-address"), whose: await text(node.locator(".chip")), said: await text(node.getByTestId("beacon-said")), allowed: await attr(node, "data-allowed"), answering: await attr(node, "data-answering") };
};
/**
 * The beacon routes, as a light client asks them. ONE READ THAT PROVES FINALITY ASKS BOTH, ONCE EACH: the newest
 * finality update, and the updates of the period before the one it was signed in and of that period itself
 * (`updates?start_period=..`). The first names the committee that signed: its keys are part of the proof, and are
 * held to the root the relay keeps. The second names the NEXT committee, and is what is published where the relay
 * has not been shown it.
 */
const FINALITY = "/eth/v1/beacon/light_client/finality_update";
const UPDATES = "/eth/v1/beacon/light_client/updates?";
/** Of the paths the front was asked with GET: how many finality updates, how many periods' updates, and whether there was anything else. */
const beaconAsked = (paths) => `${paths.filter((one) => one === FINALITY).length} finality, ${paths.filter((one) => one.startsWith(UPDATES)).length} updates, ${paths.filter((one) => one !== FINALITY && !one.startsWith(UPDATES)).length} other`;
/** The newest block the TEST beacon chain says is final now, asked of the node ITSELF (not through the front, which counts only what the app asked). */
const finalBlock = async () => {
    const reply = await fetch(`http://127.0.0.1:${devnode.port}${FINALITY}`);
    return Number((await reply.json()).data.finalized_header.execution.block_number);
};
/** Waits, with nothing pressed, until the test beacon chain has made `block` final; holds that the app asked nothing meanwhile. */
const untilFinal = async (block, ms = 120000) => {
    const sawBefore = front.saw.length;
    const began = Date.now();
    for (;;) {
        if ((await finalBlock()) >= block) break;
        check(Date.now() - began < ms, `the test beacon chain did not make block ${block} final in ${ms / 1000} s: it says ${await finalBlock()}`);
        await page.waitForTimeout(2000);
    }
    check(front.saw.length === sawBefore, `the front saw ${front.saw.length - sawBefore} requests while she waited, with nothing pressed: ${front.askedSince(sawBefore).join(", ")} ${front.gotSince(sawBefore).join(", ")}`);
    return Math.round((Date.now() - began) / 1000);
};
/** What the bridge holds of ETH, asked of the query service by this browser (what is everybody's): its units in the vault. */
const reserveNow = async () => {
    const got = await asked(QUERIES.public);
    check(got.status === 200, `the query service answered ${got.status}`);
    const coins = JSON.parse(got.body).data.coins;
    const hex = (v) => (typeof v === "string" ? v.toLowerCase() : Buffer.from(v).toString("hex"));
    return coins.map((coin) => `${hex(coin.contract)} ${coin.reserve}`).join(", ");
};
/** The ready sentence, and how many proof steps and transactions it says. */
const READY = /^Final on Ethereum, and its proof is checked on this device\. Bring it over sends (\d+) proof steps? in (\d+) transactions? of this network\.$/;
const WAIT_WORDS = "Ethereum makes this final about 15 minutes after it is in a block: come back then.";

/**
 * ONE MOVE IN FROM THE WALLET (she is on the Wallet screen): the review before the press (every Ethereum
 * transaction, in the plugin's words and in order, each with the most its fee can be; the bridge's fee, the part
 * of it that goes to whoever brings the deposit over, what she gets; which node said so); ONE press; exactly those
 * transactions sent, each once, and nothing read; the row "sent" at once. `texts`: a test of each transaction's
 * words. Answers the deposit's transaction hash, its block on the node, and what her vault asked of her.
 */
const moveIn = async ({ label, amount, row, texts, fee, part, get, then, picture }) => {
    const listed = await movesShown();
    const held = JSON.stringify(await coinsShown());
    const promptsBefore = prompted;
    await press(eth.getByTestId("open-move-in"));
    presses++;
    await eth.getByTestId("movein-coin").selectOption({ label });
    await eth.getByTestId("movein-amount").fill(amount);
    check((await eth.getByTestId("movein-review").count()) === 0 && (await eth.getByTestId("movein-go").count()) === 0, "Move in is offered before a review");
    const atReview = front.saw.length;
    await press(eth.getByTestId("movein-review-press"));
    const parts = (testid) => eth.locator(`[data-testid="${testid}"]`).evaluateAll((all) => all.map((one) => one.textContent.replace(/\s+/g, " ").trim()));
    // FAULT CAUGHT: a move in with no review before it; a transaction it will send that the review does not list
    // (an allowance the person never saw); the transactions in another order.
    await shows("how many Ethereum transactions the review lists", async () => String((await parts("movein-tx-text")).length), String(texts.length), 60000);
    const words = await parts("movein-tx-text");
    words.forEach((one, at) => check(texts[at](one), `transaction ${at + 1} of the review says: ${one}`));
    const fees = await parts("movein-tx-fee");
    check(fees.length === texts.length && fees.every((one) => /^fee at most 0\.\d+ ETH$/.test(one)), `the transactions' fees are shown as ${JSON.stringify(fees)}`);
    const most = await said("movein-fee-most");
    const sum = fees.reduce((total, one) => total + Number(one.split(" ")[3]), 0);
    check(/^0\.\d+ ETH$/.test(most) && Math.abs(Number(most.split(" ")[0]) - sum) < 1e-12, `Ethereum's fees are at most ${most}; the transactions' come to ${sum}`);
    // FAULT CAUGHT: the bridge's fee at another scale or of another coin; the publisher's part not said.
    check((await said("movein-bridge-fee")) === fee && (await said("movein-publisher")) === part && (await said("movein-credited")) === get, `the review says the bridge's fee is ${await said("movein-bridge-fee")}, of which ${await said("movein-publisher")} to whoever brings it over, and that she gets ${await said("movein-credited")}`);
    // FAULT CAUGHT: an announced fee the review does not say (she is credited at the fee of the moment her deposit
    // is brought over, which may be after that fee begins), or what she gets today said for then as well.
    const from = await said("movein-next-from");
    check(/^If it is brought over from .+ on, you get$/.test(from) && (await said("movein-next-credited")) === then, `of the announced fee the review says: ${from} ${await said("movein-next-credited")}`);
    await shows("which node said so", () => said("movein-server"), front.host);
    const quoted = front.askedSince(atReview);
    check(quoted.includes("eth_estimateGas") && !quoted.includes("eth_sendRawTransaction"), `for the review the front saw: ${quoted.join(", ")}`);
    check(JSON.stringify(await movesShown()) === JSON.stringify(listed), "something was sent by the review");
    if (picture) await shot(picture, { whole: true });
    const atSend = front.saw.length;
    await press(eth.getByTestId("movein-go"));
    // WHAT HER VAULT ASKS OF HER beyond that press is seen here: a passkey prompt is heard by every page and
    // frame (`prompted`), and a question of Home's would be its sheet (#ask), over the app.
    let sheet = false;
    await shows(
        "her deposit's row, at once",
        async () => {
            sheet ||= await page.locator("#ask").isVisible().catch(() => false);
            return JSON.stringify(await movesShown());
        },
        JSON.stringify([`${row} | sent`, ...listed]),
        60000,
    );
    await shows("the form, closed once it is sent", async () => String(await eth.getByTestId("move-in-wallet").count()), "0");
    await page.waitForTimeout(1500);
    // FAULT CAUGHT: a transaction sent twice, or one the review did not list; a read made by the send (nobody
    // pressed for one).
    const sending = front.askedSince(atSend);
    check(sending.length === texts.length && sending.every((method) => method === "eth_sendRawTransaction") && front.gotSince(atSend).length === 0, `for the move in the front saw: ${sending.join(", ")} ${front.gotSince(atSend).join(", ")}`);
    check(JSON.stringify(await coinsShown()) === held, `what she holds changed on the page with no read: ${JSON.stringify(await coinsShown())}`);
    const hash = `0x${bare((await attr(eth.locator('[data-testid="own-deposit"]').first(), "data-hash")) ?? "")}`;
    await shows("what the row says of it", () => moveSaid(hash), "Sent to Ethereum. Come back in a minute: it is in a block then.");
    // (The node's own word: the transaction is the vault's, it did not fail, and the vault said Deposit in it.)
    const receipt = await rpc("eth_getTransactionReceipt", hash);
    check(receipt && receipt.status === "0x1" && bare(receipt.to ?? "") === FIXTURE.vault && receipt.logs.some((log) => bare(log.address) === FIXTURE.vault), `the node's receipt of ${hash} is ${JSON.stringify(receipt).slice(0, 400)}`);
    return { hash, block: Number(BigInt(receipt.blockNumber)), prompts: prompted - promptsBefore, sheet };
};
/**
 * THE RELAY'S NEWEST BLOCK, on the Relay screen (which is left open): at least `block`, and the node's own block of
 * that number. It is what the walk's last look at the Relay screen holds too.
 */
const relayNewest = async (block) => {
    await press(eth.getByTestId("tab-relay"));
    // FAULT CAUGHT: the bridge crediting from a block the relay does not hold (it cannot: this is the block her
    // proof brought it), or the relay holding a block that is not the node's.
    const newest = await shows("the newest block the relay holds", async () => (await headersShown())[0], (have) => typeof have === "string" && Number(have.split(" ")[0]) >= block, 90000);
    const [number, hash] = newest.split(" ");
    check((await rpc("eth_getBlockByNumber", `0x${Number(number).toString(16)}`, false)).hash === hash, `the relay's newest block ${newest} is not the node's block ${number}`);
    OWN.newest = newest;
    return number;
};
/**
 * Waits until NO READ IS UNDER WAY: the list does not say "reading…", and the front has seen nothing new for three
 * seconds. (Her coming back to a screen reads again, also where a proof is ready already: a look that then holds
 * "this press asked no node" waits for that read to be over first.)
 */
const readsOver = async () => {
    const began = Date.now();
    for (let quiet = 0, seen = front.saw.length; quiet < 3000; ) {
        check(Date.now() - began < 120000, "a read of her deposits did not end in two minutes");
        await page.waitForTimeout(500);
        const busy = (await attr(eth.getByTestId("moves-reading").first(), "aria-busy")) === "true";
        if (busy || front.saw.length !== seen) [quiet, seen] = [0, front.saw.length];
        else quiet += 500;
    }
};
/** One step: she waits, with nothing pressed, until the test beacon chain has made a block final. Answers the seconds. */
const untilFinalStep = async (block) => {
    let waited;
    await look(`she waits, with nothing pressed, until the test beacon chain has made block ${block} final: the front sees no request meanwhile`, async () => {
        waited = await untilFinal(block);
        return `${waited} s`;
    });
    return waited;
};
/** What her vault asked of her at a move in, in words, for the step's line. */
const vaultAsked = (sent, signatures) => `her vault signed ${signatures} transaction${signatures === 1 ? "" : "s"} for the one press: ${sent.prompts} passkey prompts, and ${sent.sheet ? "A SHEET OF HOME'S WAS SHOWN" : "no sheet of Home's"}`;

await look(`Settings lists THE BEACON NODES beside the Ethereum nodes: none is built in for this network. She gives her own: plain http is refused in the plugin's words; the front's https address (the development node answers a light client's two routes there too: a TEST beacon chain) is listed as her own, the one asked first, and not asked yet: NAMING IT ASKS IT NOTHING`, async () => {
    const sawBefore = front.saw.length;
    await press(eth.getByTestId("tab-settings"));
    await shows("what it says of built-in beacon nodes", () => said("no-beacons"), "No beacon node is built in for Ethereum chain 1337. Give your own.");
    check((await eth.getByTestId("beacon").count()) === 0, `Settings lists ${await eth.getByTestId("beacon").count()} beacon nodes for this network`);
    await eth.getByTestId("beacon-own-address").fill(`http://${front.host}`);
    await press(eth.getByTestId("beacon-own-save"));
    const refused = await shows("why plain http is not taken", () => said("beacons-refused"), (have) => have.includes("begins https://"));
    check((await eth.getByTestId("beacon").count()) === 0, "a beacon node was listed for an address that was refused");
    await eth.getByTestId("beacon-own-address").fill(`https://${front.host}`);
    await press(eth.getByTestId("beacon-own-save"));
    // FAULT CAUGHT: her beacon node not kept, or put on the list of Ethereum nodes; a state claimed of a node nobody asked.
    await shows("her beacon node, listed", async () => JSON.stringify(await beaconShown()), JSON.stringify({ count: 1, address: front.host, whose: "your own", said: "Not asked yet.", allowed: "null", answering: "null" }));
    check(await eth.locator('[data-testid="beacon"] input').isChecked(), "her beacon node is not the one asked first");
    check((await eth.getByTestId("node").count()) === 1 && (await nodeShown()).address === front.host, `the list of Ethereum nodes is now ${JSON.stringify(await nodeShown())}`);
    check((await eth.getByTestId("beacons-refused").count()) === 0, `Settings still says: ${await said("beacons-refused")}`);
    // FAULT CAUGHT: a node asked because it was named.
    check(front.saw.length === sawBefore, `naming her beacon node asked the front ${front.saw.length - sawBefore} times: ${front.askedSince(sawBefore).join(", ")} ${front.gotSince(sawBefore).join(", ")}`);
    await shot("37-settings-beacon-node", { whole: true });
    return `plain http was refused with "${refused}"`;
});

/** Her first deposit of this part: 0.02 ETH, moved in from the Wallet. */
let first;
await look(`MOVE IN FROM THE WALLET, 0.02 ETH. Review asks her node and lists THE ONE Ethereum transaction it will send, in the plugin's words (the vault's deposit, for ${ME}), with the most its fee can be, the bridge's fee (0.0002 eth, of which 0.0001 goes to whoever brings the deposit over) and what she gets (0.0198 eth), BEFORE anything is sent. Move in signs with her vault and sends exactly that one transaction; its row says "sent" at once, with no read, and says when to come back`, async () => {
    await press(eth.getByTestId("tab-wallet"));
    await shows("the Wallet, read", async () => `${await eth.getByTestId("read-said").count()} ${(await said("as-of")).startsWith("as of ")} ${(await coinsShown()).length}`, "0 true 3", 90000);
    check((await eth.getByTestId("own-deposits").count()) === 0, `the Wallet lists deposits she never made: ${JSON.stringify(await movesShown())}`);
    await page.waitForTimeout(1500);
    const vaultHeld = await ethAt(`0x${FIXTURE.vault}`);
    first = await moveIn({ label: "eth", amount: "0.02", row: "Move in 0.02 eth", texts: [(one) => one === `Deposit 0.02000000 ETH into the vault, to be credited to ${ME}`], fee: "0.0002 eth", part: "0.0001 eth", get: "0.0198 eth", then: "0.0199 eth", picture: "38-move-in-from-the-wallet-reviewed" });
    // FAULT CAUGHT: another amount sent than was reviewed (a scale: the bridge's eight places for Ethereum's eighteen).
    check((await ethAt(`0x${FIXTURE.vault}`)) - vaultHeld === 2n * 10n ** 16n, `on the node the vault held ${decimal(vaultHeld, 18)} ETH and holds ${decimal(await ethAt(`0x${FIXTURE.vault}`), 18)}`);
    await shot("39-wallet-a-deposit-sent", { whole: true });
    return `${first.hash.slice(0, 12)}… in block ${first.block} of the node; ${vaultAsked(first, 1)}`;
});

await look(`WITH NOTHING PRESSED AND THE PAGE OPEN FOR 72 SECONDS on a deposit that is on its way, the app asks neither node anything (the front sees no request at all) and the row says what it said: nothing is read because time passed. The test beacon chain makes her deposit's block final meanwhile, and nothing is published: the vault's ETH in the bridge is what it was`, async () => {
    const before = { saw: front.saw.length, shown: JSON.stringify([await movesShown(), await moveSaid(first.hash), await coinsShown(), await said("as-of")]), reserve: await reserveNow() };
    const began = Date.now();
    await page.waitForTimeout(72000);
    // FAULT CAUGHT: a timer in the plugin or the page that reads a deposit on its way; a read on a block's arrival.
    check(front.saw.length === before.saw, `the front saw ${front.saw.length - before.saw} requests in ${Math.round((Date.now() - began) / 1000)} s with nothing pressed: ${front.askedSince(before.saw).join(", ")} ${front.gotSince(before.saw).join(", ")}`);
    const shown = JSON.stringify([await movesShown(), await moveSaid(first.hash), await coinsShown(), await said("as-of")]);
    check(shown === before.shown, `the page showed ${before.shown} and shows ${shown}`);
    check((await finalBlock()) >= first.block, `the test beacon chain says block ${await finalBlock()} is final, and her deposit is in ${first.block}`);
    check((await reserveNow()) === before.reserve, `the bridge's vault went from ${before.reserve} to ${await reserveNow()} with nothing pressed`);
    return `${Math.round((Date.now() - began) / 1000)} s; the front has seen ${front.saw.length} requests in all, none of them in that time`;
});

/** How many proof steps the ready sentence of a row says, held to be in one transaction. */
const readySteps = async (hash) => {
    const words = await moveSaid(hash);
    const found = READY.exec(words);
    check(found && found[2] === "1", `the row says: ${words}`);
    return Number(found[1]);
};
await look(`SHE COMES BACK to the Wallet (from the Relay screen: her opening it is the event). The app reads ONCE: her node for the deposit's receipt and its block's, the beacon node for what Ethereum has made final (one finality update, and the one update that names the committee that signed it); the proof is made and checked ON HER DEVICE, and the row says it is ready and what "Bring it over" will send. NOTHING IS PUBLISHED by the read: the relay's newest block and the bridge's vault are what they were`, async () => {
    const reserve = await reserveNow();
    await press(eth.getByTestId("tab-relay"));
    await shows("the newest block the relay holds", async () => (await headersShown())[0], blockSaid("completed"), 90000);
    const sawBefore = front.saw.length;
    await press(eth.getByTestId("tab-wallet"));
    // FAULT CAUGHT: a deposit that is final never said to be; a proof that the relay or the bridge would refuse
    // offered as ready (the plugin checks each piece before it says so).
    await movesAre("her deposit, read", ["Move in 0.02 eth | proof ready"], 90000);
    const steps = await readySteps(first.hash);
    check((await moveRow(first.hash).getByTestId("bring-over").count()) === 1, "Bring it over is not offered for a proof that is ready");
    const got = front.gotSince(sawBefore);
    const methods = front.askedSince(sawBefore);
    // FAULT CAUGHT: finality taken on the Ethereum node's word (no beacon node asked); the beacon node asked
    // more than once for one read.
    check(beaconAsked(got) === "1 finality, 1 updates, 0 other", `of the beacon node the front saw: ${got.join(", ")}`);
    check(methods.includes("eth_getTransactionReceipt") && methods.some((method) => method.startsWith("eth_getBlockBy")), `of her node the front saw: ${[...new Set(methods)].join(", ")}`);
    await page.waitForTimeout(3000);
    check((await reserveNow()) === reserve, `the bridge's vault went from ${reserve} to ${await reserveNow()} by a read`);
    await press(eth.getByTestId("tab-relay"));
    await shows("the newest block the relay holds, after the read", async () => (await headersShown())[0], blockSaid("completed"), 90000);
    const sawAtReturn = front.saw.length;
    await press(eth.getByTestId("tab-wallet"));
    await movesAre("her deposit, on the Wallet again", ["Move in 0.02 eth | proof ready"], 90000);
    await readsOver();
    // FAULT CAUGHT: a proof left as it was made when she comes back (the row said "proof ready" before, too: that
    // it was read again is what her node was asked).
    check(front.askedSince(sawAtReturn).includes("eth_getTransactionReceipt"), `her coming back asked her node: ${[...new Set(front.askedSince(sawAtReturn))].join(", ") || "nothing"}`);
    await movesAre("her deposit, after that read", ["Move in 0.02 eth | proof ready"]);
    await shot("40-wallet-proof-ready", { whole: true });
    return `"${await moveSaid(first.hash)}" (${steps} steps); for the first read the front saw of the beacon node ${got.join(" and ")} and, of her node, ${[...new Set(methods)].join(", ")}`;
});

/** What a deposit's row says of how far it has come ("proof ready", "credited", ...). */
const stateOf = (hash) => text(moveRow(hash).getByTestId("own-state"));
/**
 * After Bring it over was pressed on a deposit's row: waits until the row says credited, and answers the
 * milliseconds. WHERE THE PRESS WAS REFUSED INSTEAD, the step fails with the plugin's words for it. (One refusal is
 * the client's own and not the app's: a host from before gofractally/psibase#2954 takes no evidence for an app's
 * validator, and says that "ethrelay+255" is not an account's name. No proof can be published through such a host,
 * by this app or by any.)
 */
const broughtOver = async (hash, ms = 180000) => {
    const began = Date.now();
    for (;;) {
        if ((await stateOf(hash)) === "credited") return Date.now() - began;
        const refused = (await eth.getByTestId("moves-refused").count()) > 0 ? await said("moves-refused") : "";
        const hosts = /"ethrelay\+255" is not an account's name/.test(refused) ? " THIS CLIENT'S HOST TAKES NO EVIDENCE FOR THE RELAY'S VALIDATOR (ethrelay+255): it is from before gofractally/psibase#2954, and no proof can be published through it." : "";
        check(!refused, `Bring it over was refused: "${refused}"; the row says "${await stateOf(hash)}": "${await moveSaid(hash)}".${hosts}`);
        check(Date.now() - began < ms, `the row did not say credited in ${ms / 1000} s: it says "${await stateOf(hash)}": "${await moveSaid(hash)}"`);
        await page.waitForTimeout(250);
    }
};

/** Her second: 50 of the Tether-like coin (an allowance, then the deposit). */
let second;
await look(`MOVE IN A COIN FROM THE WALLET, 50 eth.usdt (the Tether-like one), while her first deposit's proof waits. Review reads what the vault may already take of it (nothing) and lists TWO Ethereum transactions, in order, in the plugin's words: the coin's own approve, which allows the vault to take exactly 50; then the vault's deposit of 50 for ${ME}; each with the most its fee can be; the bridge's fee 0.5 eth.usdt, of which 0.25 for whoever brings it over; she gets 49.5. ONE press: her vault signs both, and exactly those two are sent, in that order. She presses Read again at once: the coin's row says the block it is in, and when to come back; her first deposit's proof is ready as before`, async () => {
    // (She is on the Wallet, and the read her coming back made is over.)
    await readsOver();
    await movesAre("her first deposit, still listed", ["Move in 0.02 eth | proof ready"]);
    const before = { hers: await coinAt(devnode.coins.TetherLike, HERS), vault: await coinAt(devnode.coins.TetherLike, `0x${FIXTURE.vault}`), nonce: BigInt(await rpc("eth_getTransactionCount", HERS.toLowerCase(), "latest")) };
    second = await moveIn({
        label: "eth.usdt",
        amount: "50",
        row: "Move in 50 eth.usdt",
        texts: [
            (one) => one.toLowerCase() === `allow the vault (0x${FIXTURE.vault}) to take 50.000000 eth.usdt from you: a call to the coin at 0x${COINS.tether}`,
            (one) => one.toLowerCase().startsWith(`deposit 50.000000 eth.usdt (the coin at 0x${COINS.tether}) into the vault, to be credited to ${ME}`),
        ],
        fee: "0.5 eth.usdt",
        part: "0.25 eth.usdt",
        get: "49.5 eth.usdt",
        then: "49.75 eth.usdt",
        picture: "41-move-in-a-coin-reviewed",
    });
    // FAULT CAUGHT: another amount taken than was reviewed; the allowance left open (the vault could take more later).
    const after = { hers: await coinAt(devnode.coins.TetherLike, HERS), vault: await coinAt(devnode.coins.TetherLike, `0x${FIXTURE.vault}`), nonce: BigInt(await rpc("eth_getTransactionCount", HERS.toLowerCase(), "latest")) };
    check(before.hers - after.hers === 50000000n && after.vault - before.vault === 50000000n && after.nonce - before.nonce === 2n, `on the node she holds ${after.hers} (it was ${before.hers}), the vault ${after.vault} (it was ${before.vault}), and she has sent ${after.nonce - before.nonce} transactions`);
    const allowance = BigInt(await rpc("eth_call", { to: devnode.coins.TetherLike, data: `0xdd62ed3e${bare(HERS).padStart(64, "0")}${FIXTURE.vault.padStart(64, "0")}` }, "latest"));
    check(allowance === 0n, `the vault may still take ${allowance} of her coin`);
    const sawBefore = front.saw.length;
    await press(eth.getByTestId("moves-read"));
    // FAULT CAUGHT: a deposit in a block that Ethereum has not made final offered as ready.
    await movesAre("her deposits, read at once", [`Move in 50 eth.usdt | in block ${second.block}`, "Move in 0.02 eth | proof ready"], 60000);
    const words = await moveSaid(second.hash);
    check(new RegExp(`^In Ethereum block ${second.block}\\. Ethereum has made final up to block \\d+\\. ${WAIT_WORDS.replaceAll(".", "\\.")}$`).test(words), `the row says: ${words}`);
    check((await moveRow(second.hash).getByTestId("bring-over").count()) === 0, "Bring it over is offered for a deposit that is not final");
    check(front.saw.length > sawBefore, "the front saw nothing of that read");
    await shot("42-wallet-a-coin-in-a-block", { whole: true });
    return `${second.hash.slice(0, 12)}… in block ${second.block}; ${vaultAsked(second, 2)}; "${words}"`;
});

await look(`she waits, with nothing pressed, until the test beacon chain has made the coin's deposit final (the front sees no request meanwhile), and COMES BACK by the Bridge screen, which lists her deposits too: read once (the beacon node is asked once for both), and each says its proof is ready, each to be sent in one transaction`, async () => {
    const waited = await untilFinal(second.block);
    const sawBefore = front.saw.length;
    await press(eth.getByTestId("tab-bridge"));
    await movesAre("her deposits, on the Bridge screen", ["Move in 50 eth.usdt | proof ready", "Move in 0.02 eth | proof ready"], 90000);
    await readsOver();
    const steps = [await readySteps(second.hash), await readySteps(first.hash)];
    // FAULT CAUGHT: the beacon node asked once for each deposit of one read.
    check(beaconAsked(front.gotSince(sawBefore)) === "1 finality, 1 updates, 0 other", `of the beacon node the front saw: ${front.gotSince(sawBefore).join(", ")}`);
    check((await eth.getByTestId("bring-over").count()) === 2, `Bring it over is offered ${await eth.getByTestId("bring-over").count()} times for two proofs that are ready`);
    await shot("43-bridge-two-proofs-ready", { whole: true });
    return `final after ${waited} s more; the coin's: "${await moveSaid(second.hash)}" (${steps[0]} steps); the first one's, further back now: ${steps[1]} steps`;
});

await look(`her own deposits at ${NARROW.width} wide${IS_NARROW ? "" : " (the same page, made narrow)"}: the Bridge screen with two proofs ready, each with its Bring it over; the Wallet with her deposits, and its Move in with a coin's two transactions reviewed (and not sent); Settings with the beacon node: no part is wider than the window or scrolls sideways, no words run out of their part, and everything that can be pressed is at least 44 px high`, async () => {
    const ready = ["Move in 50 eth.usdt | proof ready", "Move in 0.02 eth | proof ready"];
    if (!IS_NARROW) await page.setViewportSize(NARROW);
    await page.waitForTimeout(1000);
    await eth.shown();
    await movesAre("her deposits", ready, 90000);
    await fits("the Bridge screen, with two proofs ready");
    await shot("43b-bridge-proofs-ready-390", { whole: true });
    await press(eth.getByTestId("tab-wallet"));
    await shows("the Wallet, read", async () => `${await eth.getByTestId("read-said").count()} ${(await said("as-of")).startsWith("as of ")} ${(await coinsShown()).length}`, "0 true 3", 90000);
    await movesAre("her deposits, on the Wallet", ready, 90000);
    await fits("the Wallet, with her deposits");
    await press(eth.getByTestId("open-move-in"));
    presses++;
    await eth.getByTestId("movein-coin").selectOption({ label: "eth.usdt" });
    await eth.getByTestId("movein-amount").fill("1.5");
    await press(eth.getByTestId("movein-review-press"));
    await eth.getByTestId("movein-fee-most").waitFor({ timeout: T });
    await fits("Move in from the Wallet, reviewed");
    await shot("43c-move-in-from-the-wallet-390", { whole: true });
    // (Reviewed and not sent: Cancel.)
    await press(eth.locator('[data-testid="move-in-wallet"] button[type="button"]', { hasText: "Cancel" }));
    check((await movesShown()).length === 2, `a move in that was only reviewed is listed: ${JSON.stringify(await movesShown())}`);
    await press(eth.getByTestId("tab-settings"));
    await eth.getByTestId("beacon").waitFor({ timeout: T });
    await fits("Settings, with the beacon node");
    await shot("43d-settings-beacon-node-390", { whole: true });
    if (!IS_NARROW) await page.setViewportSize(WINDOW);
    await press(eth.getByTestId("tab-bridge"));
    await movesAre("her deposits, on the Bridge screen again", ready, 90000);
    // (Each screen she opened here read again: those reads are over before the next look.)
    await readsOver();
    await movesAre("her deposits, after those reads", ready);
});

await look(`A DEPOSIT NAMED BY ITS HASH, on the Bridge screen's Move in: what is no hash is refused in the plugin's words; the hash of a transaction that is no deposit (her send of 0.25 ETH) is followed, read, and said to be nothing to bring over, in the plugin's words; the hash of the evidence's own deposit for ${ME}, which the publisher proved long since, is followed, read from her node, its receipt proven on this device, and said to be credited (for @${ME}, 0.01 eth): nothing is published for it. Every row has its own press that takes it off the list (the plugin takes off whatever is not being brought over now); each of those two is taken off with its own`, async () => {
    const hers = ["Move in 50 eth.usdt | proof ready", "Move in 0.02 eth | proof ready"];
    await press(eth.getByTestId("open-in"));
    const sheet = eth.getByTestId("move-in");
    check(await eth.getByTestId("in-follow").isDisabled(), "Follow it can be pressed with no hash typed");
    await eth.getByTestId("in-hash").fill("0x1234");
    await press(eth.getByTestId("in-follow"));
    // FAULT CAUGHT: a refusal in words of the page's own, or any refusal taken for this one.
    const refused = await shows("why that is not followed", () => said("in-hash-refused"), (have) => have.includes("64 hex digits"), 60000);
    await movesAre("the list, as it was", hers);
    // (A transaction of hers that is no deposit: her first send.)
    await eth.getByTestId("in-hash").fill(SENT_HASHES[0]);
    await press(eth.getByTestId("in-follow"));
    await shows("what the form says", () => said("in-hash-followed"), "It is among your deposits, below.", 60000);
    // FAULT CAUGHT: any transaction taken for a deposit (the vault's Deposit event not looked for, or another contract's taken).
    await movesAre("the list, with what is no deposit", ["A deposit | nothing to bring over", ...hers], 60000);
    const nothing = await moveSaid(SENT_HASHES[0]);
    check(nothing.toLowerCase() === `this transaction is no deposit into the bridge's vault (0x${FIXTURE.vault}): there is nothing to bring over.`, `the row says: ${nothing}`);
    // (The evidence's own: the first transaction of the block the publisher's proof was of.)
    const evidence = (await rpc("eth_getBlockByNumber", `0x${Number(BLOCK("deposit").number).toString(16)}`, false)).transactions[0];
    await eth.getByTestId("in-hash").fill(evidence);
    await press(eth.getByTestId("in-follow"));
    // FAULT CAUGHT: a deposit the bridge has credited offered to be proven again (its proof would be refused, at her cost).
    await movesAre("the list, with the evidence's deposit", ["Move in 0.01 eth | credited", "A deposit | nothing to bring over", ...hers], 60000);
    check((await moveSaid(evidence)) === "Credited." && (await text(moveRow(evidence).getByTestId("own-account"))) === `· for @${ME}`, `the row says: ${await moveSaid(evidence)} ${await text(moveRow(evidence).getByTestId("own-account"))}`);
    check((await moveRow(evidence).getByTestId("bring-over").count()) === 0 && (await moveRow(SENT_HASHES[0]).getByTestId("bring-over").count()) === 0 && (await eth.getByTestId("bring-over").count()) === 2, "Bring it over is offered where nothing is ready, or not where a proof is");
    await shot("44-bridge-named-by-its-hash", { whole: true });
    await press(sheet.locator('button[type="button"]').last());
    check((await eth.getByTestId("move-in").count()) === 0, "the Move in form did not close");
    // FAULT CAUGHT: a row that cannot be taken off, or that comes back by itself; the page holding a press back by
    // a rule of its own (the plugin's is the one rule: whatever is not being brought over now).
    check((await eth.getByTestId("own-forget").count()) === 4, `Take off the list is offered ${await eth.getByTestId("own-forget").count()} times, for four rows none of which is being brought over`);
    for (let left = 4; left > 2; left--) {
        await press(eth.getByTestId("own-forget").first());
        await shows("how many are listed", async () => String((await movesShown()).length), String(left - 1));
    }
    await movesAre("the list, with her two again", hers);
    await rowsAre("every row under way, as it was", SETTLED());
    // (Each hash she named was read: those reads are over before the next look.)
    await readsOver();
    return `"0x1234" was refused with "${refused}"; of her send: "${nothing}"`;
});

/** Her third, where the terminal's part is run: 0.03 ETH, sent from the Wallet here and named IN THE TERMINAL VIEW by its hash. */
let third;
// (The terminal's part is Chromium's: tests/terminal.mjs says why. Where it is not run, she brings over two.)
if (term) {
    await look(`she moves in 0.03 ETH from the Wallet (reviewed: one transaction; the bridge's fee 0.0003 eth, of which 0.00015 for whoever brings it over; she gets 0.0297) and opens the Bridge screen at once, which reads: its row says the block it is in, and her other two are ready as before`, async () => {
        await press(eth.getByTestId("tab-wallet"));
        await shows("the Wallet, read", async () => `${await eth.getByTestId("read-said").count()} ${(await said("as-of")).startsWith("as of ")} ${(await coinsShown()).length}`, "0 true 3", 90000);
        await readsOver();
        third = await moveIn({ label: "eth", amount: "0.03", row: "Move in 0.03 eth", texts: [(one) => one === `Deposit 0.03000000 ETH into the vault, to be credited to ${ME}`], fee: "0.0003 eth", part: "0.00015 eth", get: "0.0297 eth", then: "0.02985 eth" });
        await press(eth.getByTestId("tab-bridge"));
        await movesAre("her deposits, on the Bridge screen", [`Move in 0.03 eth | in block ${third.block}`, "Move in 50 eth.usdt | proof ready", "Move in 0.02 eth | proof ready"], 60000);
        await readsOver();
        return `${third.hash.slice(0, 12)}… in block ${third.block}; ${vaultAsked(third, 1)}`;
    });
    await untilFinalStep(third.block);
    await depositNamedInTheTerminal(term, { a, step, check, name: ME, rows, said, presses: () => presses, unreloaded }, { hash: third.hash, host: front.host, amount: "0.03000000" });
}

// ------------------------------------------------------ what follows PUBLISHES: each is one press of hers
//
// Everything above made proofs and published none. From here each look presses Bring it over once, and the chain
// credits. (The first of these is where a client stops whose host takes no evidence for an app's own validator:
// `broughtOver` says so in words.)

await look(`BRING IT OVER, pressed on the Bridge screen for her first deposit: one press publishes its proof in one transaction of this network, as ${ME} (Ethereum's finality as the test beacon chain signed it, the headers back to her deposit's block, and her deposit's receipt), and asks no node: the proof was made by a read. WITH NOTHING ELSE PRESSED the row says credited, and every other row is as it was. The Bridge screen then: 0.02027 eth held for her (0.0198 credited, and the 0.0001 for whoever brings a deposit over, which is her), 0.0205 in the vault, and her deposit under way as credited`, async () => {
    await readsOver();
    const before = await movesShown();
    const steps = await readySteps(first.hash);
    const sawBefore = front.saw.length;
    const promptsBefore = prompted;
    await press(moveRow(first.hash).getByTestId("bring-over"));
    const pressesAfter = presses;
    // FAULT CAUGHT: a proof the chain refuses (a finality update the relay's validator does not take, a header
    // that is not its child's parent, a receipt the bridge does not find in the block); a row that says credited
    // before the chain does.
    const took = await broughtOver(first.hash);
    check(presses === pressesAfter, "something else was pressed before the row said credited");
    check((await moveSaid(first.hash)) === "Credited.", `the row says: ${await moveSaid(first.hash)}`);
    check((await eth.getByTestId("moves-refused").count()) === 0, `the page says: ${await said("moves-refused")}`);
    check(front.saw.length === sawBefore, `the press asked the front ${front.saw.length - sawBefore} times: ${front.askedSince(sawBefore).join(", ")} ${front.gotSince(sawBefore).join(", ")}`);
    // FAULT CAUGHT: a press on one row that changes another (its proof published too, or dropped).
    const want = before.map((row) => (row === "Move in 0.02 eth | proof ready" ? "Move in 0.02 eth | credited" : row));
    check(JSON.stringify(await movesShown()) === JSON.stringify(want), `her deposits were ${JSON.stringify(before)} and are ${JSON.stringify(await movesShown())}`);
    OWN.rows.unshift("Move in 0.02 eth | credited");
    OWN.deposits.unshift({ coin: "eth", amount: 2000000, credited: 1980000, fee: 20000, bounty: 10000 });
    Object.assign(OWN, { held: "0.02027", vault: "0.0205" });
    await shot("45-bridge-credited", { whole: true });
    await rowsAre("every row under way, with her own deposit", SETTLED(), 90000);
    await shows("what the bridge holds for her", () => said("held-amount"), OWN.held);
    await shows("the vault's totals", totals, `${OWN.vault} | 0 | none`);
    const number = await relayNewest(first.block);
    await shot("46-relay-her-own-proof");
    return `${steps} proof steps; credited ${took} ms after the press; the relay's newest block is ${number}, the node's own; ${prompted - promptsBefore} passkey prompts`;
});

await look(`SHE COMES BACK to the Bridge screen. The relay has moved on since the coin's proof was made (her own first proof moved it), and her coming back reads again: the coin's proof is made anew for the relay as it is now. BRING IT OVER, pressed for the coin: credited with nothing else pressed, and no node is asked; 97.25 eth.usdt is held for her (47.5, and 49.5, and the 0.25 for bringing it over), 100 is in the vault; and on her node she holds 100.25 of the coin`, async () => {
    const sawAtReturn = front.saw.length;
    await press(eth.getByTestId("tab-bridge"));
    await shows("the coin's deposit, on the Bridge screen", () => stateOf(second.hash), "proof ready", 90000);
    // (The read her coming back made is over: the proof on the row is the one that read made.)
    await readsOver();
    // FAULT CAUGHT: the proof left as it was made for the relay before it moved on (the row said "proof ready"
    // before, too: that it was made anew is what her node was asked).
    check(front.askedSince(sawAtReturn).includes("eth_getTransactionReceipt"), `her coming back asked her node: ${[...new Set(front.askedSince(sawAtReturn))].join(", ") || "nothing"}`);
    // (Her third, which the terminal will bring over, is final by now: that read proved its receipt on this device too.)
    if (third) await shows("her third deposit, read by her coming back", () => stateOf(third.hash), "proof ready", 90000);
    const steps = await readySteps(second.hash);
    const atPress = front.saw.length;
    await press(moveRow(second.hash).getByTestId("bring-over"));
    const pressesAfter = presses;
    const took = await broughtOver(second.hash);
    check(presses === pressesAfter && front.saw.length === atPress, `before the row said credited, ${presses - pressesAfter} more presses were made and the front saw ${front.saw.length - atPress} requests`);
    check((await eth.getByTestId("moves-refused").count()) === 0, `the page says: ${await said("moves-refused")}`);
    OWN.rows.unshift(`Move in 50 ${C2} | credited`);
    OWN.deposits.unshift({ coin: "tether", amount: 50000000, credited: 49500000, fee: 500000, bounty: 250000 });
    Object.assign(OWN, { held2: "97.25", vault2: "100" });
    await rowsAre("every row under way, with her two deposits", SETTLED(), 90000);
    await shows(`what is held of ${C2}`, () => heldOf(C2), OWN.held2);
    await shows(`what is in the vault of ${C2}`, () => vaultOf(C2), `${OWN.vault2} | 0`);
    await shows("what the bridge holds for her of ETH", () => said("held-amount"), OWN.held);
    check((await coinAt(devnode.coins.TetherLike, HERS)) === GIVEN.usdt - SENT.usdt - 50000000n, `on the node she holds ${await coinAt(devnode.coins.TetherLike, HERS)} of the Tether-like coin`);
    await shot("47-bridge-a-coin-credited", { whole: true });
    return `${steps} proof steps; credited ${took} ms after the press`;
});

if (term) {
    Object.assign(OWN, { held: "0.05012", vault: "0.0505" });
    await broughtOverInTheTerminal(term, { a, step, check, name: ME, rows, said, presses: () => presses, unreloaded }, { hash: third.hash, row: "Move in 0.03 eth | credited", held: OWN.held });
    OWN.rows.unshift("Move in 0.03 eth | credited");
    OWN.deposits.unshift({ coin: "eth", amount: 3000000, credited: 2970000, fee: 30000, bounty: 15000 });
    await look(`ON THE PAGE, her row of that deposit says credited BY ITSELF, with nothing pressed and no node asked: this device had proven that deposit's receipt (its row said proof ready), and the bridge says to her account that it credited it. Nothing is offered to be brought over. She presses Read again: it says credited still`, async () => {
        await rowsAre("every row under way, with her three deposits", SETTLED(), 90000);
        await shows("the vault's totals", totals, `${OWN.vault} | 0 | none`);
        const pressesBefore = presses;
        const sawBefore = front.saw.length;
        // FAULT CAUGHT: a deposit somebody else brought over (another device of hers, a relayer) still offered to
        // be proven again, at her cost, until she happens to read.
        await shows("her deposit, with nothing pressed", () => stateOf(third.hash), "credited", 60000);
        check(presses === pressesBefore && front.saw.length === sawBefore, `before the row said credited, ${presses - pressesBefore} presses were made and the front saw ${front.saw.length - sawBefore} requests`);
        check((await moveSaid(third.hash)) === "Credited." && (await eth.getByTestId("bring-over").count()) === 0, `the row says: ${await moveSaid(third.hash)}; Bring it over is offered ${await eth.getByTestId("bring-over").count()} times`);
        await press(eth.getByTestId("moves-read"));
        await readsOver();
        check((await stateOf(third.hash)) === "credited" && (await moveSaid(third.hash)) === "Credited.", `after Read again the row says: ${await stateOf(third.hash)}, ${await moveSaid(third.hash)}`);
        return "credited with nothing pressed, and Read again left it so";
    });
}

await look(`each deposit of hers is over, and is taken off the list with its own press: the list is gone, and what is under way on the Bridge screen is as it was`, async () => {
    const listed = (await movesShown()).length;
    check(listed === OWN.rows.length && (await eth.getByTestId("own-forget").count()) === listed, `${listed} deposits are listed, ${await eth.getByTestId("own-forget").count()} can be taken off, and she brought over ${OWN.rows.length}`);
    // FAULT CAUGHT: a row that cannot be taken off, or that comes back by itself.
    for (let left = listed; left > 0; left--) {
        await press(eth.getByTestId("own-forget").first());
        await shows("how many are listed", async () => String((await movesShown()).length), String(left - 1));
    }
    check((await eth.getByTestId("own-deposits").count()) === 0, "the list is drawn with nothing on it");
    await rowsAre("every row under way, as it was", SETTLED());
});

await look(`at the end of this part: the relay's newest block is the node's own block of her last proof; and the Wallet, opened, reads her node as before, with no deposit listed (each was taken off the list) and what she holds of the Tether-like coin as the node says it: 100.25`, async () => {
    const number = await relayNewest((third ?? second).block);
    const sawBefore = front.saw.length;
    await press(eth.getByTestId("tab-wallet"));
    await shows("the Wallet, with her coins", async () => String((await coinsShown()).length), "3", 90000);
    await shows("the Wallet, read", async () => `${await eth.getByTestId("read-said").count()} ${(await said("as-of")).startsWith("as of ")}`, "0 true", 60000);
    await shows("what she holds of the Tether-like coin", async () => (await coinsShown())[2], "“USDT” 100.25", 60000);
    check((await eth.getByTestId("own-deposits").count()) === 0, `the Wallet lists ${JSON.stringify(await movesShown())}`);
    // (No deposit is on its way: her opening the Wallet asked her node what she holds, and no beacon node.)
    await page.waitForTimeout(2000);
    check(front.gotSince(sawBefore).length === 0, `with no deposit on its way the front saw of the beacon node: ${front.gotSince(sawBefore).join(", ")}`);
    return `the relay's newest block is ${number}`;
});

/** What the Wallet shows that a failed read must not lose: the coins, what was sent, and when it was last read. */
const kept = async () => JSON.stringify([await coinsShown(), await sentShown(), await said("as-of")]);

await look(`A HOST SHE NEVER ALLOWED: she makes https://unasked.<the network's name>:<the front's port> her own node (a name that reaches the same front) and opens the Wallet. The page says that host is NOT ALLOWED, in the plugin's words, and never "not answering"; that allowing it is Home's to ask, and that this network cannot ask yet; the front sees no request; nothing she held or sent is lost. Settings says the same of the node. Then she makes the front her own node again, and the Wallet reads`, async () => {
    const before = { kept: await kept(), saw: front.saw.length };
    const unasked = `unasked.${NETWORK}:${front.port}`;
    await useNode(`https://${unasked}`);
    await shows("the node, named and not asked", async () => JSON.stringify(await nodeShown()), JSON.stringify({ count: 1, address: unasked, whose: "your own", said: "Not asked yet.", allowed: "null", answering: "null" }));
    await press(eth.getByTestId("tab-wallet"));
    // FAULT CAUGHT: "not allowed" said as a failure of the node's (she would look for a fault that is not there),
    // or a request made to a host she never allowed.
    const words = await shows("what the page says of the read", () => said("read-said"), (have) => have.length > 0, 60000);
    check(words === `${unasked} is not allowed: you have not allowed this app to reach it.`, `the page says: ${words}`);
    check(!/not answering/i.test(await text(eth.locator("main"))), `the page says "not answering" of a host that is not allowed: ${(await text(eth.locator("main"))).slice(0, 300)}`);
    await shows("which host is Home's to ask about", () => said("not-allowed-hosts"), unasked);
    await shows("whether Home can be asked here", () => said("cannot-ask"), "This network cannot ask yet.");
    check((await eth.getByTestId("ask-home").count()) === 0, "the page offers to ask Home, which this tree's page library cannot");
    check((await kept()) === before.kept, `the page showed ${before.kept} and shows ${await kept()}`);
    await shot("33-wallet-not-allowed", { whole: true });
    await press(eth.getByTestId("tab-settings"));
    await shows("the node in Settings", async () => JSON.stringify(await nodeShown()), JSON.stringify({ count: 1, address: unasked, whose: "your own", said: "Not allowed: you have not allowed this app to reach it.", allowed: "false", answering: "null" }));
    await shot("34-settings-not-allowed", { whole: true });
    check(front.saw.length === before.saw, `the front saw ${front.saw.length - before.saw} requests for a host she never allowed: ${JSON.stringify(front.saw.slice(before.saw))}`);
    await useNode(`https://${front.host}`);
    await shows("her node again", async () => (await nodeShown()).address, front.host);
    await press(eth.getByTestId("tab-wallet"));
    // (The Wallet screen, and the read that her opening it asked for, over: the front was asked, and the page says when.)
    await shows("the Wallet screen", () => text(eth.locator("main h2").first().locator("span").first()), "Your own Ethereum");
    await shows("the front, asked again", async () => String(front.saw.length > before.saw), "true", 60000);
    await shows("the Wallet, read again from her node", async () => `${await eth.getByTestId("read-said").count()} ${(await said("as-of")).startsWith("as of ")}`, "0 true", 60000);
    check((await eth.getByTestId("not-allowed").count()) === 0, `the page still says: ${await said("not-allowed")}`);
    check(JSON.stringify(JSON.parse(await kept()).slice(0, 2)) === JSON.stringify(JSON.parse(before.kept).slice(0, 2)), `the page showed ${before.kept} and shows ${await kept()}`);
    return `"${words}"`;
});

await look(`THE NODE STOPS ANSWERING: its front is stopped, and she presses Read again. The page says that her node is NOT ANSWERING, in words, and never "not allowed"; nothing is lost: the coins, what she holds of each, what she sent and when it was last read are as they were. Settings says the same of the node`, async () => {
    const before = await kept();
    await front.stop();
    await press(eth.getByTestId("read-again"));
    // FAULT CAUGHT: a read that fails blanks the screen, or shows zeros as if they were read; a failure said as
    // a refusal of hers ("not allowed"), or not said at all.
    const words = await shows("what the page says of the read", () => said("read-said"), (have) => have.length > 0, 90000);
    check(words.startsWith(`${front.host} is not answering: `), `the page says: ${words}`);
    check(!/not allowed/i.test(await text(eth.locator("main"))) && (await eth.getByTestId("not-allowed").count()) === 0, `the page says "not allowed" of a node that does not answer: ${(await text(eth.locator("main"))).slice(0, 300)}`);
    await shows("when it was read", () => said("as-of"), (have) => have.startsWith("as of "));
    check((await kept()) === before, `the page showed ${before} and shows ${await kept()}`);
    await shot("35-wallet-not-answering", { whole: true });
    await press(eth.getByTestId("tab-settings"));
    const node = await shows("the node in Settings", nodeShown, (have) => typeof have === "object" && have.answering === "false");
    check(node.address === front.host && node.said.startsWith("Not answering: ") && node.allowed === "true", `Settings says of the node: ${JSON.stringify(node)}`);
    await shot("36-settings-not-answering", { whole: true });
    return `"${words}"`;
});

await look(`Keys, in Settings: "Show the recovery phrase" asks her vault for a ticket (no phrase comes to the app's page) and offers the vault's own page as a link; pressed, Home opens a tab of its own at vault.<network>, for ${ME}, with the way back to the app's Settings in Home, and her tab stays where it is. (The walk stops that tab's request before the vault's page loads: no phrase is shown, read or kept here)`, async () => {
    const promptsBefore = prompted;
    await press(eth.getByTestId("show-phrase"));
    await shows("what the page says", () => text(eth.locator('[data-testid="vault-page"] span').first()), "Your vault's own page shows it, after your passkey.", 60000);
    const link = eth.getByTestId("open-vault-page");
    check((await attr(link, "target")) === "_blank", "the vault's page is not a link that opens a tab of its own");
    const isVaultPage = (url) => url.host === `vault.${root}` && url.searchParams.has("export");
    let asked;
    await context.route(isVaultPage, async (route) => {
        asked ??= new URL(route.request().url());
        await route.abort();
    });
    const tabs = context.pages().length;
    const opening = context.waitForEvent("page", { timeout: 30000 }).catch(() => undefined);
    await press(link);
    const opened = await opening;
    // FAULT CAUGHT: a framed app's page cannot take its tab to another app's page, and may open no window: with
    // no door in Home for such a link, the press does nothing and the phrase can never be shown.
    check(opened, "the press opened no tab");
    await shows("where the new tab was sent", async () => (asked ? "the vault's page" : "nowhere yet"), "the vault's page", 30000);
    await opened.close().catch(() => {});
    await context.unroute(isVaultPage);
    // (Of that address the walk reads who it is for, the names of its parts and the way back: never the ticket.)
    const parts = [...asked.searchParams.keys()].sort().join(", ");
    check(asked.origin === originOf("vault") && asked.pathname === "/" && asked.searchParams.get("account") === ME && parts === "account, export, return", `the tab was sent to ${asked.origin}${asked.pathname} with ${parts}`);
    check(asked.searchParams.get("return") === `${HOME}/@${APP}/settings`, `the way back is ${asked.searchParams.get("return")}`);
    check(context.pages().length === tabs && new URL(page.url()).host === `home.${root}`, `her tab is at ${page.url()}, of ${context.pages().length} tabs`);
    return `a tab of its own at ${asked.origin}${asked.pathname} (account, export, return; ${asked.href.length} characters); the way back is ${asked.searchParams.get("return")}; ${prompted - promptsBefore} passkey prompts`;
});

await look("the Bridge screen again: every row under way, what the bridge holds of each coin and what the vault kept are as they were (her node does not answer now: nothing is lost). Beside each coin's contract is now what that contract CALLS ITSELF, in quotes, as her Wallet's list has it since she added the two: a stranger's word. The coin whose contract says “USDT” is eth.usdt because the bridge named its token; the one whose contract says “TEST” is still eth.#N", async () => {
    await press(eth.getByTestId("tab-bridge"));
    await rowsAre("every request, settled", SETTLED(), 90000);
    await shows("what the bridge holds for her", () => said("held-amount"), OWN.held);
    await shows("the vault's totals", totals, `${OWN.vault} | 0 | none`);
    check((await heldOf(C1)) === "0.95" && (await heldOf(C2)) === OWN.held2, `what is held: ${await heldOf(C1)}, ${await heldOf(C2)}`);
    await shows("what the vault keeps", () => text(eth.locator('[data-testid="kept"] [data-testid="kept-amount"]')), "0.0005 eth");
    // FAULT CAUGHT: a contract's own symbol shown as the coin's name (the list would then say TEST and USDT, and
    // any contract may say USDT); or shown with no mark of whose word it is.
    await shows("the coins the page lists", async () => JSON.stringify(await labels()), JSON.stringify(["eth", C1, "eth.usdt"]));
    await shows(`beside ${C1}`, () => text(heldRow(C1).getByTestId("coin-contract")), `${checksummed(COINS.coin)} calls itself “TEST”. Not named by the bridge.`);
    await shows("beside eth.usdt", () => text(heldRow(C2).getByTestId("coin-contract")), `${checksummed(COINS.tether)} calls itself “USDT”.`);
    const called = await eth.locator('[data-testid="coin-label"]').evaluateAll((all) => [...new Set(all.map((one) => one.textContent.trim()))]);
    check(JSON.stringify(called) === JSON.stringify(["eth", C1, "eth.usdt"]), `the coins are called ${JSON.stringify(called)}`);
    await shot("36b-bridge-what-each-contract-calls-itself", { whole: true });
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
    // (The newest the relay holds: the block her last own proof brought it, where she brought any.)
    await shows("the newest block there", async () => (await headersShown())[0], OWN.newest ?? blockSaid("completed"), 90000);
    await shot("20-own-address-is-home");
    return `"Continue as ${ME}" pressed ${continued} time(s); the tab is at ${page.url()}`;
});

const made = term ? 8 : 7;
/** What the bridge holds for her of ETH at the end, in units: what its flow left, and of each deposit of ETH she brought over herself what was credited and the part for whoever brings it over. */
const heldAtEnd = 37000 + OWN.deposits.filter((one) => one.coin === "eth").reduce((sum, one) => sum + one.credited + one.bounty, 0);
await step(a, `the bridge's query service answers ${ME} what is her own, asked by this browser now that it holds her session at the app's own host (she continued to eth as herself there): ${heldAtEnd} units of ETH held (37000 as the bridge's flow left it, and what her own deposits of ETH credited her, with their publisher's parts); the ${OWN.deposits.length} deposits SHE BROUGHT OVER HERSELF, the newest first (${OWN.deposits.map((one) => `${one.amount} units of ${one.coin === "eth" ? "ETH" : "the Tether-like coin"}: ${one.credited} credited, a fee of ${one.fee}, a bounty of ${one.bounty} to ${ME}`).join("; ")}); then the three the publisher proved, of three coins (ETH's: 1000000 units, 990000 credited, a fee of 10000, a bounty of 5000 to publisher, in the proven block); her ${made} withdrawals as the walk left them, each with its coin's token (800000 of ETH paid in batch 0; 50000 cancelled; 100000 of ETH, 300000000 of the first coin and 200000000 of the Tether-like one paid in batch 1; 50000 of ETH and 100000000 of the first coin paid in batch 2${term ? "; 20000 of ETH cancelled" : ""}), ETH's with a fee of 1000 and a coin's with none`, async () => {
    const own = await asked(QUERIES.mine);
    check(own.status === 200, `the query service answered ${own.status}: ${own.body.replace(/\s+/g, " ").slice(0, 300)}`);
    fs.writeFileSync(path.join(DIR, "read-own-mine.json"), own.body);
    side("own", String(made), ME, JSON.stringify(OWN.deposits));
});

await step(a, `HER ADDRESS IS HER VAULT'S: asked by this script from the app's page in the older way (host:vault, for the app's seed "ethereum"), her vault gives the public key at m/44'/60'/0'/0/0; the address this script makes of that key alone (Keccak-256 of its two coordinates, the last 20 bytes, in the checksum form: written out in this script and held to published answers) is the address the Wallet showed from the first, and the one the faucet paid`, async () => {
    // FAULT CAUGHT: an address of another key than the vault's at Ethereum's path (another seed, another path, the
    // compressed key hashed): what is sent to it is at an address no wallet of hers finds again.
    // (THE WALK'S LAST STEP, after the app's own address was typed as a tab: asking in the older way frames the older
    // supervisor in the app's page, which leaves this browser with her session at the app's own host. Made before
    // that step, it took the network's question away from it: "Continue as" was then pressed 0 times.)
    const H = 0x80000000;
    const xpub = await view().evaluate(async (path) => {
        const lib = await import("/common/common-lib.js");
        return lib.getSupervisor().functionCall({ service: "host", plugin: "vault", intf: "keys", method: "extendedPublic", params: [{ seed: "ethereum", suite: "bip39-bip32-k1-v1", path, tweak: undefined, expected: undefined }] });
    }, [(H | 44) >>> 0, (H | 60) >>> 0, H >>> 0, 0, 0]);
    check(typeof xpub === "string" && xpub.startsWith("xpub"), "the older way did not answer a public key");
    // (BIP32's 78 bytes: 4 of version, the depth, 4 of the parent, 4 of the child's number, 32 of chain code, the key.)
    const bytes = base58check(xpub);
    check(bytes.length === 78 && bytes[4] === 5 && bytes.readUInt32BE(9) === 0 && (bytes[45] === 2 || bytes[45] === 3), "the vault's answer is not a public key at the fifth step of a path, child 0");
    const address = addressOfKey(bytes.subarray(45));
    check(address === HERS, `the Wallet showed ${HERS}; the vault's public key at m/44'/60'/0'/0/0 gives ${address}`);
    return `${address} by both ways`;
});

await done();
