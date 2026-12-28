// ONLY AN APP THE PERSON HAS INSTALLED IS OPENED IN THE DOCK (src/arrive.ts `mayFrame`).
//
// An outside page can send a browser to `home.<network>/@<app>/<path>?<query>#<fragment>`. For an app the account
// has NOT installed the dock must load nothing of it: no frame, no request to its host, no entry as the account
// (the supervisor's device record). It shows that app's page in the App Store and keeps the place; the place is
// opened only after the person adds the app: in the store's page, or by the dock's own "Add to Home" in its line
// over that page.
//
//   signed out, at the address       the app's frame is sent to the sign-in page by the node, and that page asks
//                                    the dock for the tab: the dock takes the tab to the network's sign-in page
//                                    itself, by the bar's own round, with the place to come back to (its fragment
//                                    stays in the tab)
//   sign-up from there               every new account enters by an invite (gofractally/psibase#2532): the name is
//                                    chosen on the invite's page and the passkey is made in the vault's window,
//                                    which ends in Home at /?welcome=<inviter>&invite=<id>, signed in. The place
//                                    asked for before is not opened by that and nothing of the app is loaded
//   the address again, signed in     it is read again there: the store's page of the app, the dock's line with
//                                    the place as text, no frame, no request, no record
//   "Not now"                        the line goes, the store stays, nothing loads
//   again, then Home                 the place is let go, nothing loads
//   again, then the store's "Add"    the dock goes on to the app at the place asked for
//   the same address once installed  opens at once, as before
//   an installed app's page asks for another that is not installed (`open-app`)   the store's page of it, naming
//                                    who asked; no frame
//   the same by a link the page hands over (`open-link`)   the same; and the store's page takes no press at first
//   an installed app's page hands over a link to ITS OWN address, for a tab of its own   the tab is at Home's
//                                    address for that place (`/@<app>/…`); no tab is ever at the app's own host
//   an installed app's page asks for the tab (`leave`) to a page of its own host   that place of the app, in the
//                                    dock; the tab stays Home's (only a host that keeps its own address gets the tab)
//   the supervisor says another app's plugin needs a decision (the approval page)   put up for an installed app,
//                                    NOT for one that is not installed: no frame of it
//   Back / Forward to an address of an app that is not installed   the store's page, no frame
//   a row of the dock's own (the wallet's, in the account's panel) for an app that is not installed   the store's
//                                    page; the line does not say "You were sent"
//   ANOTHER app is added (in a second tab) while a place is kept   the place stays kept, nothing opens
//   an installed app is opened, then removed in the store's page   its frame is taken away at once
//   an app is in front here when it is removed in another tab   its frame goes here too; "no longer one of your apps"
//   this device's copy of the list still has an app that was removed   NO frame is made from the copy and nothing
//                                    is asked of the app's host: the dock waits for the store's answer
//   a place too long to show         not kept: the app's first page, and the line says so
//   the account is signed out in another tab, and another account signs up there   the place is let go; the
//                                    first account's installed apps are not the second's
//   an address the dock frames nothing for   a name no account can have or has: a plain line, no press, no link;
//                                    an account that is not an app: the line and "Open it"; no frame of any
//   the line at 1280, 700 and 390 px, both schemes: sizes, and the stage starting under it
//   "Add to Home", the dock's own press in the line (NOT RUN: written by reading)   before "Not now"; an address
//                                    with words of the press in it, Enter and Space as the tab arrives, and what
//                                    any frame says to the dock add nothing; not offered in the moment the line
//                                    comes up at a page's bidding; pressed, one write of the account's own list
//                                    with the app at its end, and the dock goes on to the place kept
//
//   node arrive.mjs <port> [app that is listed and not pre-added] [another such app] [a third]
//                                    (default: forum favor contacts; and `tokens` listed, not pre-added, for the row)
//
// THE CHAIN IT NEEDS IS NOT QUITE WHAT demo-chain.sh BOOTS (that chain pre-adds the wallet, Contacts and Favor;
// this walk then breaks at "the store's page of contacts is in front…"). It needs:
//   - each app named above, AND THE APP STORE ITSELF (`appstore`: the bar names it by its listing, with its icon),
//     LISTED in the store. A booted chain has that already: each app's package carries its listing and lists
//     itself, at a boot and at an install (packages/user/AppStore/STORE.md, "A package that lists itself");
//     nothing is uploaded or listed by hand;
//   - the store's pre-added list set to invite, vserver, appstore (appstore.setPreAdded, as `appstore`):
//     none of the apps named above, and not tokens.
//
// THE WALK SETS THAT LIST ITSELF when it is given the chain's command line: PSIBASE (<build>/rust/release/psibase)
// and CHAIN_DIR (the chain's directory: its socket, and psi-token). It first GIVES THE STORE'S ACCOUNT FUEL from the
// producer's own tokens, because a booted chain fuels only its first accounts and `appstore` is refused its own
// action without it ("appstore has insufficient resource balance"); then sets the list, and puts back the list it
// found when it ends. Both are chain-tool.mjs's, beside this file (home.mjs prepares its chain with the same).
// Without PSIBASE and CHAIN_DIR the list must have been set by whoever runs the walk.
//
// Environment as for front.mjs: PSIBASE_HOST, PSIBASE_SCHEME, PLAYWRIGHT_CORE, CHROME, SHOTS. The chain must have
// sign-up open (the development provider) and the App Store with the apps listed and NOT pre-added. Headless
// Chromium only. It changes nothing of the chain but the two accounts it makes and the apps they add and remove
// (and, given the command line, the store's fuel).
import { createRequire } from "node:module";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

import { chainTool } from "./chain-tool.mjs";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "agents/psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: node arrive.mjs <port> [app] [another app]   (there is no default port)");
    process.exit(2);
}
const APP = process.argv[3] ?? "forum";
const HOST = process.env.PSIBASE_HOST ?? "psibase.localhost";
const SCHEME = process.env.PSIBASE_SCHEME ?? "https";
const root = `${HOST}:${port}`;
const originOf = (app) => `${SCHEME}://${app}.${root}`;
const HOME = originOf("home");
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const T = 60000;
const PLACE = "/x?y=1#z";

let passed = 0;
let failed = 0;
const hold = (ok, what, seen = "") => {
    if (ok) passed++;
    else failed++;
    console.log(`${ok ? "ok  " : "FAIL"} ${what}${ok || seen === "" ? "" : `  [${typeof seen === "string" ? seen : JSON.stringify(seen)}]`}`);
};

const browser = await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
// (The tab the person is on. A sign-up moves them to the vault's window, which is their tab from then on.)
let page = await context.newPage();
const errors = [];
page.on("pageerror", (e) => errors.push(e.message.slice(0, 200)));
/** A virtual passkey device for a tab. */
const passkeys = async (tab) => {
    const cdp = await context.newCDPSession(tab);
    await cdp.send("WebAuthn.enable");
    await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
    });
};
await passkeys(page);
const visible = (loc) => loc.first().isVisible().catch(() => false);

/** EVERY request this browser made, of any kind, by host: what "nothing of the app was loaded" is read from. */
const asked = [];
context.on("request", (r) => {
    try {
        asked.push({ host: new URL(r.url()).host, url: r.url(), type: r.resourceType() });
    } catch {
        // Not an address.
    }
});
const askedOf = (app) => asked.filter((r) => r.host === `${app}.${root}`);
/** The frames the dock made for `app` (the browser's own list of the tab's frames, not the dock's word). */
const framesOf = (app) => page.frames().filter((f) => f !== page.mainFrame() && f.url().startsWith(`${originOf(app)}/`));
const dock = (tab = page) => tab.evaluate(() => ({ account: window.__home.account, active: window.__home.active ?? null, carried: window.__home.carried, frames: window.__home.frames, open: window.__home.open, asking: window.__home.asking, stray: window.__home.stray ?? null, store: window.__home.store, at: `${location.pathname}${location.search}${location.hash}` }));
/** Who the supervisor's device record says each app is entered as (`rememberChoice`): read in the dock's one frame of the supervisor's host. */
const entered = async () => {
    const frame = page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(`${originOf("supervisor")}/`));
    if (!frame) return undefined;
    return frame.evaluate(() => {
        try {
            return JSON.parse(localStorage.getItem("psibase.accounts.v1") ?? "{}").apps ?? {};
        } catch {
            return {};
        }
    });
};
/** An OUTSIDE page (no origin of the network's) with a link to `url`, which is followed: a cross-site navigation of the tab. */
const fromOutside = async (url) => {
    await page.goto("about:blank");
    await page.setContent(`<a id="l" href="${url}">a link somewhere on the web</a>`);
    await Promise.all([page.waitForURL((u) => u.host === `home.${root}`, { timeout: T }), page.click("#l")]);
};
const until = async (fn, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        if (Date.now() > end) return undefined;
        await sleep(150);
    }
};
const atStoreFor = (app, place) => until(async () => {
    const d = await dock();
    return d.active === "appstore" && d.carried?.app === app && d.carried.path === place ? d : undefined;
});
/** How many transactions this browser has pushed (a request for a host's `push_transaction`): what "nothing was written" and "one write" are read from. */
const pushes = () => asked.filter((r) => new URL(r.url).pathname.endsWith("/push_transaction")).length;
/** The account's own list of apps as its settings hold it, as text ("null": it has none of its own yet). */
const ownList = () => page.evaluate(() => JSON.stringify(window.__home.settings.values?.apps ?? null));
/** "Add to Home", the dock's own press in its line over the store's page, as the line draws it now; `x`, `y`: its middle. */
const lineAdd = () =>
    page.evaluate(() => {
        const line = document.getElementById("carried");
        const add = line.querySelector('[data-do="carried-add"]');
        const no = line.querySelector('[data-do="carried-no"]');
        const box = add?.getBoundingClientRect();
        return {
            there: !!add && add.getClientRects().length > 0,
            says: add?.textContent ?? "",
            label: add?.getAttribute("aria-label") ?? "",
            offered: !!add && !add.disabled,
            pointer: add ? getComputedStyle(add).pointerEvents : "",
            beforeNo: !!add && !!no && (add.compareDocumentPosition(no) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0,
            focused: document.activeElement === add,
            why: line.querySelector("#carried-add-why")?.textContent ?? "",
            held: document.body.hasAttribute("data-carried-hold"),
            x: box ? box.left + box.width / 2 : 0,
            y: box ? box.top + box.height / 2 : 0,
        };
    });

/**
 * THE STORE'S OWN FRAME IS AT ITS PAGE OF `app`: the frame's own address, not the dock's word for it (`atStoreFor`
 * reads only what the dock holds). Held wherever the dock shows the store's page of an app, and it matters most where
 * the store's frame is ALREADY LOADED and the dock moves it in place: the dock tells the frame its new route
 * (main.ts `tell(app, { type: "route", path })`), the store's page has no handler for it, so the shared library
 * loads the address in the frame (common-lib dock.ts, `location.assign`), and that request is the store's own page's,
 * not the dock's. THE NODE'S IDENTITY GATE serves a frame's document without a session only when `home` asked for it
 * (HttpServer.cpp, `dockServed`): it answers this one with a redirect to the supervisor's sign-in page, which draws
 * nothing in a frame. THE DOCK THEN COVERS THE STORE'S PLACE (slot.ts: a load with no hello from the app's origin):
 * the person sees the dock's note, "App Store's page left for another page.", where the store's page should be.
 * (Diagnosed 2026-12-13; the fix is the node's or the store's, not the dock's. Until then these FAIL, and say which
 * of the two happened: the gate's redirect, and whether the dock's cover is over it.)
 */
const storeShows = async (app, where) => {
    const at = await until(async () => framesOf("appstore").find((f) => new URL(f.url()).pathname === `/app/${app}`), 8000);
    const held = page.frames().filter((f) => f.parentFrame() === page.mainFrame()).map((f) => f.url()).filter((url) => !url.startsWith(`${HOME}/`) && !url.includes("/host.html"));
    const gated = held.find((url) => url.startsWith(`${originOf("supervisor")}/sign-in.html`) && new URL(url).searchParams.get("app") === "appstore");
    // (WHAT THE PERSON SEES THEN: the dock covers a slot whose frame loaded a document that said no hello from the
    // app's own origin, slot.ts. The sign-in page is never drawn under the store's name; the dock's note is.)
    const cover = await page.evaluate(() => ({ left: window.__home.left ?? [], up: !document.getElementById("cover")?.hidden, note: document.getElementById("note")?.hidden ? "" : document.getElementById("note").innerText.replace(/\s+/g, " ").trim() }));
    const covered = cover.left.includes("appstore") && cover.up;
    hold(
        !!at && !cover.left.includes("appstore"),
        `${where}: the store's own frame is at /app/${app}, and the dock does not cover it`,
        gated
            ? `THE NODE'S GATE sent the store's frame to its sign-in page (${gated}): the store's page moved itself there in place, and a frame's document is served without a session only when home asked for it. ${covered ? `THE DOCK'S COVER is over the store's place ("${cover.note}"): nothing of the sign-in page is shown under the store's name, and the person sees the dock's note where the store's page of ${app} should be` : `AND THE DOCK DOES NOT COVER IT (${JSON.stringify(cover)}): the sign-in page is in the store's place, under the store's name`}`
            : `no frame of the store's host is at /app/${app}${covered ? `, and the dock's cover is over the store's place ("${cover.note}")` : ""}; the frames the dock holds: ${held.join(", ")}`,
    );
};

/**
 * Sign-up with the development provider, begun by the bar's own call ("Sign in") in `tab`. The sign-up service makes an
 * invite; the name is chosen on the invite's own page, whose button opens the vault's window for the passkey. THE
 * PERSON GOES ON IN THAT WINDOW: it ends in Home, signed in. The invite's page (what `tab` became) is closed.
 * Returns `{ tab, landed }`: the window, with its passkeys, and the first address of Home it was at.
 */
const signUp = async (name, tab) => {
    // (The bar's own call: with nobody signed in the account control is it, at the welcome and over an app alike.
    // Where the dock has taken the tab to the sign-in page already, a visitor at an app's place, there is none to press.)
    if (new URL(tab.url()).host !== `supervisor.${root}`) await tab.locator("#me").click({ timeout: T });
    await tab.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    await sleep(800);
    const end = Date.now() + 150000;
    let started = false, how = false, kept = false, continued = 0;
    let invitePage;
    let landed;
    for (;;) {
        if (Date.now() > end) throw new Error(`the sign-up did not end; at ${tab.url()}`);
        const host = new URL(tab.url()).host;
        if (host === `home.${root}` && invitePage) break;
        const signup = host.startsWith("x-signup.");
        const go = tab.locator("button.si-btn", { hasText: `Continue as ${name}` });
        if (host === `supervisor.${root}` && invitePage && continued < 3 && (await visible(go))) {
            await go.click().catch(() => {});
            continued++;
        } else if (!started && !signup && (await visible(tab.locator("#view-welcome:not([hidden]) #start-providers button")))) {
            await tab.locator("#start-providers button >> nth=0").click();
            started = true;
            await sleep(800);
        } else if (!started && host === `supervisor.${root}` && (await visible(tab.locator('#acct-list button[data-signup="provider"]')))) {
            // (A browser that already knows an account: the chooser's own "New account" with the sign-in provider.)
            await tab.locator('#acct-list button[data-signup="provider"] >> nth=0').click();
            started = true;
            await sleep(800);
        } else if (!how && signup && (await visible(tab.locator("#providers button")))) {
            await tab.locator("#providers button >> nth=0").click();
            how = true;
            await sleep(800);
        } else if (!invitePage && host.startsWith("invite.") && (await visible(tab.locator("form #handle:not([disabled])")))) {
            await tab.fill("#handle", name);
            await tab.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), name, { timeout: T });
            const [vault] = await Promise.all([context.waitForEvent("page", { timeout: T }), tab.click('form button[type="submit"]')]);
            vault.on("pageerror", (e) => errors.push(e.message.slice(0, 200)));
            vault.on("framenavigated", (f) => {
                if (f === vault.mainFrame() && landed === undefined && new URL(f.url()).host === `home.${root}` && !new URL(f.url()).pathname.startsWith("/common/")) landed = f.url();
            });
            await passkeys(vault);
            invitePage = tab;
            tab = vault;
            await sleep(1200);
        } else if (invitePage && host.startsWith("vault.") && (await visible(tab.locator("#act:not([hidden])")))) {
            // (A passkey asked for before this window had the device, or without a press: the page offers the press.)
            await tab.click("#act").catch(() => {});
        } else if (!kept && (await visible(tab.locator("#fb-keep:not([hidden]) #fb-kept")))) {
            await tab.click("#fb-kept");
            kept = true;
        }
        await sleep(300);
    }
    await invitePage.close().catch(() => {});
    await sleep(1500);
    return { tab, landed: landed ?? tab.url() };
};

// THE CHAIN'S PRE-ADDED LIST, set by the walk where it has the chain's command line (see the header).
const PRE_ADDED = ["invite", "vserver", "appstore"];
if (process.env.PSIBASE && process.env.CHAIN_DIR) {
    const { fuel, setPreAdded } = chainTool({ cli: process.env.PSIBASE, chainDir: process.env.CHAIN_DIR, host: HOST });
    /** The store's answer at the node's own socket (nobody is signed in yet). */
    const preAdded = () =>
        new Promise((ok, no) => {
            const request = http.request({ socketPath: path.join(process.env.CHAIN_DIR, "socket"), path: "/graphql", method: "POST", headers: { Host: `appstore.${HOST}`, "Content-Type": "application/graphql" } }, (reply) => {
                let text = "";
                reply.on("data", (chunk) => (text += chunk));
                reply.on("end", () => {
                    try {
                        ok(JSON.parse(text).data.preAdded);
                    } catch {
                        no(new Error(`the store answered ${reply.statusCode}: ${text.slice(0, 200)}`));
                    }
                });
            });
            request.on("error", no);
            request.end("{ preAdded }");
        });
    try {
        const before = await preAdded();
        // (The store's account pays for its own action.)
        fuel("appstore");
        setPreAdded(PRE_ADDED);
        const now = await preAdded();
        hold(JSON.stringify(now) === JSON.stringify(PRE_ADDED), `the chain's pre-added list is set for the walk (it was ${before.join(", ")})`, now);
        // (Put back however the walk ends.)
        process.on("exit", () => {
            try {
                setPreAdded(before);
            } catch (e) {
                console.log(`THE CHAIN'S PRE-ADDED LIST WAS NOT PUT BACK (${String(e.message).split("\n")[0]}); it was: ${JSON.stringify(before)}`);
            }
        });
    } catch (e) {
        hold(false, `the chain's pre-added list could not be set: ${e.message.split("\n")[0]}`);
        await browser.close();
        process.exit(1);
    }
}

try {
    const name = `arr${rand()}`;

    // ---- signed out, at the app's address ----
    await fromOutside(`${HOME}/@${APP}${PLACE}`);
    // (A VISITOR IS SHOWN AN APP AS ANYBODY IS, README "Somebody who is not signed in": the app's frame is made, and
    // for an app that is not public the node sends it to the sign-in page, which says no hello. visitor.mjs walks a
    // public one.)
    // THE DOCK TAKES THE TAB TO THE NETWORK'S SIGN-IN PAGE ITSELF (main.ts `sendVisitor`; the owner, 2026-12-19), by
    // the bar's own round, with the place asked for to come back to (without its fragment, which stays in the tab).
    await page.waitForURL((u) => u.host === `supervisor.${root}` && u.pathname === "/sign-in.html", { timeout: 20000 }).catch(() => undefined);
    const taken = new URL(page.url());
    hold(taken.host === `supervisor.${root}` && taken.pathname === "/sign-in.html", `signed out at /@${APP}${PLACE}: the dock takes the tab to the network's sign-in page, with no press`, page.url().slice(0, 120));
    hold(taken.searchParams.get("app") === "home" && taken.searchParams.get("path") === `/@${APP}${PLACE.split("#")[0]}`, "signed out: the round is the bar's own: asked for home, to come back to the place asked for, without its fragment", `${taken.search.slice(0, 200)}`);
    hold(taken.hash === "" && !(taken.searchParams.get("path") ?? "").includes("#"), "signed out: the private part of the link is not in the sign-in page's address", `${taken.hash} ${taken.searchParams.get("path")}`);
    const loads = askedOf(APP);
    hold(loads.length === 1 && loads[0].type === "document", `signed out: one thing was asked of ${APP}'s host, the frame's own document (which the node sent to sign in)`, loads.slice(0, 3));
    // (That one request was the visitor's frame's, counted above. What an ACCOUNT's dock asks of the app's host is
    // counted from here: every "nothing was asked of the app" below is about the account.)
    asked.length = 0;

    // ---- sign-up from there: by an invite, into the vault's window, which ends in Home ----
    const inviter = (await (await context.request.get(`${originOf("x-signup")}/status`)).json()).inviter;
    const made = await signUp(name, page);
    page = made.tab;
    const landed = new URL(made.landed);
    hold(
        landed.host === `home.${root}` && landed.pathname === "/" && landed.searchParams.get("welcome") === inviter && (landed.searchParams.get("invite") ?? "") !== "",
        `the sign-up ends in the vault's window, in Home at /?welcome=${inviter}&invite=<id>`,
        made.landed,
    );
    // `next`: WHERE THE VISITOR WAS GOING when they chose to sign up, as the sign-up service kept it: the dock's own
    // address of the app and the place, WITHOUT ITS FRAGMENT (a fragment is never sent to a server, and the service
    // cuts one that is written into the value). One value, every byte but letters, digits and -._~/ percent-encoded.
    const carriedNext = `home/@${APP}${PLACE.split("#")[0]}`;
    hold(landed.searchParams.get("next") === carriedNext && landed.search.endsWith(`&next=${carriedNext.replace(/[^A-Za-z0-9._~/-]/g, (c) => `%${c.charCodeAt(0).toString(16).toUpperCase().padStart(2, "0")}`)}`), `the arrival carries where the visitor was going, without the fragment: next=${carriedNext}`, made.landed);
    await page.waitForFunction((who) => window.__home?.account === who, name, { timeout: T }).catch(() => {});
    let d = await dock();
    hold(d.account === name, "the dock there is the new account's", d.account);
    // A NEW PERSON ENDS WHERE THE LINK LED (0fc035a0ef): the arrival's `next`, with the private part the tab kept. The
    // app is listed and is not one of a new account's, so that is the store's page of it with the place kept whole;
    // the app itself is not opened (the next line: nothing of it is framed or asked for).
    d = (await until(async () => ((await dock()).carried ? await dock() : undefined), 20000)) ?? (await dock());
    hold(d.carried?.app === APP && d.carried.path === PLACE && d.active === "appstore" && d.at === `/@appstore/app/${APP}`, `a new person ends where the link led: the store's page of ${APP} (listed, not theirs yet), the place kept whole with its private part`, d);
    hold(framesOf(APP).length === 0 && askedOf(APP).length === 0, `through the whole sign-up nothing of ${APP} was framed or asked for`, askedOf(APP).slice(0, 3));

    // ---- the address again, as the new account: read again ----
    await fromOutside(`${HOME}/@${APP}${PLACE}`);
    d = await atStoreFor(APP, PLACE);
    await storeShows(APP, `the store for ${APP}, at ${PLACE}`);
    hold(!!d, `signed in as a new account: the address is read again, and the dock shows the App Store with the place kept`, await dock());
    d = await dock();
    hold(d.account === name, "the dock is the new account's", d.account);
    hold(!d.store.apps.includes(APP), `${APP} is not installed for the new account (the chain under test must not pre-add it)`, d.store.apps);
    const storeFrame = await until(async () => framesOf("appstore").find((f) => new URL(f.url()).pathname === `/app/${APP}`));
    hold(!!storeFrame, `the frame in front is the store's page of ${APP}`, framesOf("appstore").map((f) => f.url()));
    hold(d.at === `/@appstore/app/${APP}`, "the tab's address is the store's page of the app: a reload or Back does not ask for the app again", d.at);
    await sleep(2500);
    hold(framesOf(APP).length === 0 && !(await dock()).frames.includes(APP), `no frame of ${APP}`);
    hold(askedOf(APP).length === 0, `nothing was asked of ${APP}'s host`, askedOf(APP).slice(0, 3));
    const record = await entered();
    hold(record !== undefined && !(APP in record), `the supervisor's device record enters ${APP} as nobody (no login-for)`, record);
    const line = await page.locator("#carried").textContent().catch(() => "");
    hold(await visible(page.locator("#carried")), "the dock's line is shown over the store's page");
    // (The place is behind "Details", read as the text that is there; its fragment is a link's private part and is NOT written.)
    hold(line.includes(`@${APP}`) && line.includes(PLACE.split("#")[0]) && !line.includes(PLACE) && line.includes("a private part of the link") && line.includes("Nothing of it has been loaded"), "the line names the account and the place without its fragment, as text", line);
    hold((await page.locator("#here").innerText()).trim() === "App Store", "the bar says App Store: nothing of the app is in it", await page.locator("#here").innerText());
    {
        const box = await page.evaluate(() => {
            const line = document.getElementById("carried").getBoundingClientRect();
            const stage = document.getElementById("stage").getBoundingClientRect();
            return { lineBottom: line.bottom, stageTop: stage.top };
        });
        hold(Math.abs(box.lineBottom - box.stageTop) <= 1, "the stage starts under the line: nothing of the store's page is covered", box);
    }
    if (shots) await page.screenshot({ path: `${shots}/arrive-1280-store.png` });

    // ---- the line at three widths, both schemes ----
    for (const [width, scheme] of [[1280, "dark"], [1280, "light"], [700, "dark"], [700, "light"], [390, "dark"], [390, "light"]]) {
        await page.setViewportSize({ width, height: 844 });
        await page.emulateMedia({ colorScheme: scheme });
        await sleep(400);
        const m = await page.evaluate(() => {
            const line = document.getElementById("carried");
            const no = line.querySelector('[data-do="carried-no"]').getBoundingClientRect();
            const add = line.querySelector('[data-do="carried-add"]')?.getBoundingClientRect();
            const box = line.getBoundingClientRect();
            const stage = document.getElementById("stage").getBoundingClientRect();
            const code = line.querySelector("code").getBoundingClientRect();
            return { width: document.body.dataset.width, noH: no.height, noW: no.width, addH: add?.height ?? 0, addW: add?.width ?? 0, addRight: add?.right ?? 0, right: box.right, codeRight: code.right, vw: innerWidth, gap: Math.abs(box.bottom - stage.top), font: parseFloat(getComputedStyle(line).fontSize), bg: getComputedStyle(line).backgroundColor, sw: document.documentElement.scrollWidth };
        });
        const narrow = width <= 700;
        hold(m.width === (narrow ? "narrow" : "wide"), `${width} px ${scheme}: the ${narrow ? "narrow" : "wide"} layout`, m);
        hold(narrow ? m.noH >= 44 && m.noW >= 44 && m.font >= 15 : m.noH >= 28, `${width} px ${scheme}: "Not now" is ${narrow ? "at least 44 pt, the text at least 15" : "a button of the bar's size"}`, m);
        hold((narrow ? m.addH >= 44 && m.addW >= 44 : m.addH >= 28) && m.addRight <= m.vw + 0.5, `NOT RUN (written by reading). ${width} px ${scheme}: "Add to Home" is ${narrow ? "at least 44 pt" : "a button of the bar's size"}, and inside the window`, m);
        hold(m.codeRight <= m.vw + 0.5 && m.sw <= m.vw && m.gap <= 1, `${width} px ${scheme}: the place fits the window, and the stage starts under the line`, m);
        if (shots) await page.screenshot({ path: `${shots}/arrive-${width}-${scheme}.png` });
    }
    {
        const dark = await page.evaluate(() => getComputedStyle(document.getElementById("carried")).backgroundColor);
        await page.emulateMedia({ colorScheme: "dark" });
        await sleep(300);
        const other = await page.evaluate(() => getComputedStyle(document.getElementById("carried")).backgroundColor);
        hold(dark !== other, "the line follows the person's scheme (Auto: the device's)", { light: dark, dark: other });
    }
    await page.emulateMedia({ colorScheme: null });
    await page.setViewportSize({ width: 1280, height: 900 });
    await sleep(300);

    // ---- "Add to Home" in the line: no address adds an app, and no key that arrives with the tab ----
    // NOT RUN: written by reading; the first take that walks these steps takes this line and the labels' mark out.
    {
        const listBefore = (await dock()).store.apps;
        const ownBefore = await ownList();
        const pushedBefore = pushes();
        // (An address that says all an address can say of the press: its words in the path's query, its id as the fragment.)
        const SAYS = "/x?add=1&do=carried-add&carried-add=1#carried-add";
        await fromOutside(`${HOME}/@${APP}${SAYS}`);
        d = await atStoreFor(APP, SAYS);
        // (Keys that arrive with the tab: pressed at once, while the line is new.)
        await page.keyboard.press("Enter");
        await page.keyboard.press("Space");
        const early = await lineAdd();
        hold(
            !!d && early.there && early.says === "Add to Home" && early.label.startsWith(`Add @${APP}`) && early.label.endsWith(" to Home") && early.beforeNo,
            `NOT RUN (written by reading). the address again, with words of the press after the app's path: the line comes up with the dock's own press, "Add to Home", before "Not now"; for somebody who hears the page it names the account`,
            early,
        );
        hold(!early.focused, `NOT RUN (written by reading). the dock does not hand "Add to Home" the focus as the line comes up`, early);
        // (The press is offered once the moment after the arrival is over: waited for, not timed.)
        const late = await until(async () => {
            const now = await lineAdd();
            return now.offered ? now : undefined;
        }, 8000);
        hold(!!late && late.why === "" && !late.focused, `NOT RUN (written by reading). a moment later the press is offered, nothing says it cannot be pressed, and it still does not have the focus`, late ?? (await lineAdd()));
        await page.keyboard.press("Enter");
        await page.keyboard.press("Space");
        await sleep(2000);
        d = await dock();
        hold(
            JSON.stringify(d.store.apps) === JSON.stringify(listBefore) && (await ownList()) === ownBefore && pushes() === pushedBefore,
            `NOT RUN (written by reading). nothing was written, by the address or by Enter and Space pressed as the tab arrived and again after: the account's list is as it was and no transaction was pushed`,
            { apps: d.store.apps, own: await ownList(), pushed: pushes() - pushedBefore },
        );
        hold(d.active === "appstore" && d.carried?.app === APP && d.carried.path === SAYS && framesOf(APP).length === 0, `NOT RUN (written by reading). and nothing was gone on to: the store's page, the place kept, no frame of ${APP}`, d);
    }

    // ---- "Not now" ----
    await page.click('#carried [data-do="carried-no"]');
    await sleep(600);
    d = await dock();
    hold(d.carried === null && !(await visible(page.locator("#carried"))), `"Not now": the place is let go and the line is gone`, d);
    hold(d.active === "appstore", `"Not now": the person stays in the store`, d.active);
    hold(framesOf(APP).length === 0 && askedOf(APP).length === 0, `"Not now": nothing of ${APP} was loaded`);

    // ---- again from outside, then Home: declined by going elsewhere ----
    await fromOutside(`${HOME}/@${APP}${PLACE}`);
    hold(!!(await atStoreFor(APP, PLACE)), "the same link again, signed in: the store's page, the place kept");
    await storeShows(APP, `the store for ${APP}, at ${PLACE}`);
    await page.click("#net");
    await sleep(300);
    await page.locator('#panel-net [data-do="desktop"]:visible').first().click();
    await sleep(800);
    d = await dock();
    hold(d.active === null && d.carried === null, "Home: the place is let go", d);
    await sleep(1500);
    hold(framesOf(APP).length === 0 && askedOf(APP).length === 0, `declined: nothing of ${APP} was ever loaded`, askedOf(APP).slice(0, 3));
    hold(!(APP in ((await entered()) ?? {})), `declined: ${APP} is still entered as nobody on this device`);

    // ---- again, and the person adds the app in the store's own page ----
    await fromOutside(`${HOME}/@${APP}${PLACE}`);
    hold(!!(await atStoreFor(APP, PLACE)), "the same link a third time: the store's page, the place kept");
    await storeShows(APP, `the store for ${APP}, at ${PLACE}`);
    const store = await until(async () => framesOf("appstore").find((f) => new URL(f.url()).pathname === `/app/${APP}`));
    await store.locator('[data-testid="add-app"]').click({ timeout: T });
    hold(askedOf(APP).length === 0, "at the press of Add: still nothing asked of the app's host");
    d = await until(async () => {
        const now = await dock();
        return now.active === APP ? now : undefined;
    }, 90000);
    hold(!!d, `after the store's "Add app": the dock goes on to ${APP}`, await dock());
    d = await dock();
    hold(d.store.apps.includes(APP), `${APP} is in the account's list, as the store says it`, d.store.apps);
    hold(d.carried === null && !(await visible(page.locator("#carried"))), "the place is no longer kept and the line is gone", d.carried);
    const appFrame = await until(async () => framesOf(APP)[0]);
    const firstAsked = askedOf(APP).find((r) => r.type === "document");
    hold(!!appFrame && firstAsked?.url === `${originOf(APP)}${PLACE.split("#")[0]}`, `the app's frame was loaded at the place asked for (${PLACE})`, { first: firstAsked?.url, frame: appFrame?.url() });
    hold((await page.evaluate((app) => document.querySelector(`#stage iframe[data-app="${app}"]`)?.getAttribute("src"), APP)) === `${originOf(APP)}${PLACE}`, "the frame's address is the app's origin and exactly the place the dock kept");
    hold(d.at === `/@${APP}${PLACE}` || d.at.startsWith(`/@${APP}/`), "the tab's address is the app's", d.at);

    // ---- installed: the address opens at once ----
    const PLACE2 = "/?q=2#w";
    await fromOutside(`${HOME}/@${APP}${PLACE2}`);
    d = await until(async () => {
        const now = await dock();
        return now.active === APP ? now : undefined;
    });
    hold(!!d && d.carried === null, `installed: an outside link to /@${APP}${PLACE2} opens the app at once`, await dock());
    hold((await page.evaluate((app) => document.querySelector(`#stage iframe[data-app="${app}"]`)?.getAttribute("src"), APP)) === `${originOf(APP)}${PLACE2}`, "installed: at the place asked for");

    // ---- an installed app's page asks for another app that is not installed ----
    d = await dock();
    const other = process.argv[4] ?? "favor";
    const third = process.argv[5] ?? "contacts";
    const ROW = "tokens";
    /** Brings an installed app to the front by the person's own press: its row among the open apps in the network's panel; one that is not open, by "Home" there and its icon on the home screen. */
    const toFront = async (app) => {
        await page.click("#net");
        await sleep(300);
        const row = page.locator(`#panel-net [data-open="${app}"]:visible`).first();
        if (await row.isVisible().catch(() => false)) await row.click({ timeout: T });
        else {
            await page.locator('#panel-net [data-do="desktop"]:visible').first().click({ timeout: T });
            await page.locator(`#track .slot[data-key="${app}"] .launch`).click({ timeout: T });
        }
        const got = await until(async () => ((await dock()).active === app && framesOf(app)[0] ? true : undefined));
        await page.waitForFunction((a) => !document.querySelector(`#stage iframe[data-app="${a}"]`)?.dataset.waiting, app, { timeout: T }).catch(() => {});
        return !!got;
    };
    const held = () => page.evaluate(() => ({ attr: document.body.hasAttribute("data-carried-hold"), pointer: getComputedStyle(document.querySelector("#stage iframe.on") ?? document.body).pointerEvents }));
    const notNow = async () => {
        await page.click('#carried [data-do="carried-no"]');
        await sleep(300);
    };
    if (d.store.apps.includes(other) || d.store.apps.includes(third) || d.store.apps.includes(ROW)) hold(false, `${other}, ${third} and ${ROW} are listed and not installed for a new account (the chain under test must not pre-add them)`, d.store.apps);
    else {
        const frame = await until(async () => framesOf(APP)[0]);
        await page.waitForFunction((app) => !document.querySelector(`#stage iframe[data-app="${app}"]`)?.dataset.waiting, APP, { timeout: T }).catch(() => {});
        let before = askedOf(other).length;
        // (Nobody pressed anything: the page asks by itself, which a page can.)
        await frame.evaluate(({ app }) => window.parent.postMessage({ dock: 1, type: "open-app", app, path: "/pay?to=mallory" }, "*"), { app: other });
        d = await atStoreFor(other, "/pay?to=mallory");
        await storeShows(other, `the store for ${other}, at /pay?to=mallory`);
        hold(!!d, `${APP}'s page asks for ${other} (not installed): the store's page of ${other}, the place kept`, await dock());
        hold((await dock()).carried?.asker === APP, "the dock knows who asked, by the frame that said it", (await dock()).carried);
        let said = await page.locator("#carried").textContent().catch(() => "");
        hold(said.startsWith(`@${APP}`) && said.includes("wants to open") && said.includes(`@${other}`) && said.includes("/pay?to=mallory"), "the line names who asked BY ITS ACCOUNT, first, then the app by its account, and the place", said);
        // ---- no message adds an app: whatever a frame says to the dock while the line is up ----
        // NOT RUN: written by reading; the first take that walks these steps takes this line and the labels' mark out.
        {
            const listBefore = (await dock()).store.apps;
            const pushedBefore = pushes();
            const says = [
                { dock: 1, type: "add-app", app: other },
                { dock: 1, type: "add-app", app: other, path: "/pay?to=mallory" },
                { dock: 1, type: "carried-add" },
                { dock: 1, type: "carried-add", app: other },
                { dock: 1, type: "press", do: "carried-add" },
                { type: "carried-add", app: other },
            ];
            // (The page that asked, the store's own page, and the supervisor's frame: each says them all to the dock.)
            const from = [frame, framesOf("appstore")[0], page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(`${originOf("supervisor")}/`))].filter(Boolean);
            for (const one of from) for (const word of says) await one.evaluate((m) => window.parent.postMessage(m, "*"), word);
            await sleep(2000);
            d = await dock();
            hold(
                from.length === 3 && JSON.stringify(d.store.apps) === JSON.stringify(listBefore) && pushes() === pushedBefore,
                `NOT RUN (written by reading). ${APP}'s page, the store's page and the supervisor's frame each tell the dock to add ${other}, in every form the walk knows: nothing is written, the account's list is as it was`,
                { frames: from.length, apps: d.store.apps, pushed: pushes() - pushedBefore },
            );
            hold(d.active === "appstore" && d.carried?.app === other && d.carried.path === "/pay?to=mallory" && (await visible(page.locator("#carried"))), `NOT RUN (written by reading). and the line stays, the place kept: only the person's press adds`, d);
        }
        await sleep(2000);
        hold(framesOf(other).length === 0 && askedOf(other).length === before, `no frame of ${other}, and nothing asked of its host`, askedOf(other).slice(before, before + 3));
        hold(!(other in ((await entered()) ?? {})), `${other} is entered as nobody on this device`);
        await notNow();

        // ---- the same page asks for the same place again: the line is drawn again, whole ----
        // NOT RUN: written by reading; the first take that walks these steps takes this line and the labels' mark out.
        hold(await toFront(APP), `NOT RUN (written by reading). ${APP} is in front again, to ask for the same place once more`, await dock());
        await framesOf(APP)[0].evaluate(({ app }) => window.parent.postMessage({ dock: 1, type: "open-app", app, path: "/pay?to=mallory" }, "*"), { app: other });
        d = await atStoreFor(other, "/pay?to=mallory");
        said = await page.locator("#carried").textContent().catch(() => "");
        hold(
            !!d && said.startsWith(`@${APP}`) && said.includes("wants to open") && said.includes("Not now") && (await lineAdd()).there,
            `NOT RUN (written by reading). the very same words as before "Not now": the line is drawn again, with its sentence and both presses`,
            said,
        );
        // (A line that came up empty has no "Not now" to press: the step after this one brings the asking app to the front either way.)
        if (await visible(page.locator('#carried [data-do="carried-no"]'))) await notNow();

        // ---- the same by a link the page hands over (`open-link`) ----
        hold(await toFront(APP), `${APP} is in front again (its row in the network's panel)`, await dock());
        before = askedOf(other).length;
        await framesOf(APP)[0].evaluate(({ href }) => window.parent.postMessage({ dock: 1, type: "open-link", href }, "*"), { href: `${originOf(other)}/link?to=mallory#f` });
        d = await atStoreFor(other, "/link?to=mallory#f");
        await storeShows(other, `the store for ${other}, at /link?to=mallory#f`);
        const holding = await held();
        // ("Add to Home" in the line, in that same moment, and a whole press on it where a person sees it. NOT RUN:
        // written by reading; the first take that walks these steps takes this line and the labels' mark out.)
        const addHeld = await lineAdd();
        const pushedHeld = pushes();
        if (addHeld.there && addHeld.held) await page.mouse.click(addHeld.x, addHeld.y);
        const pressedHeld = addHeld.there && addHeld.held && (await lineAdd()).held;
        hold(!!d && d.carried.asker === APP, `${APP}'s page hands over a link to ${other}'s own address: the store's page of ${other}, the place kept, who asked known`, await dock());
        hold(holding.attr && holding.pointer === "none", "the store's page takes no press as it comes up at a page's bidding", holding);
        hold(addHeld.there && addHeld.held && !addHeld.offered && addHeld.pointer === "none" && addHeld.why === "", `NOT RUN (written by reading). nor does "Add to Home" in the line: drawn as not offered, no pointer reaches it, and nothing is said of it`, addHeld);
        await sleep(1800);
        const after = await held();
        hold(!after.attr && after.pointer !== "none", "and takes presses a moment later", after);
        const addAfter = await lineAdd();
        hold(addAfter.offered && addAfter.pointer !== "none" && !addAfter.focused, `NOT RUN (written by reading). and "Add to Home" is offered a moment later, without the focus`, addAfter);
        if (!pressedHeld) console.log(`NOT RUN: the press on "Add to Home" in the moment the line came up (that moment was over before the walk had pressed, or the press was not drawn)`);
        else {
            d = await dock();
            hold(!d.store.apps.includes(other) && pushes() === pushedHeld && d.active === "appstore" && d.carried?.app === other, `NOT RUN (written by reading). a press on "Add to Home" in that moment adds nothing: nothing is written, the line stays and the place is kept`, { d, pushed: pushes() - pushedHeld });
        }
        hold(framesOf(other).length === 0 && askedOf(other).length === before && context.pages().length === 1, `by a link: no frame of ${other}, nothing asked of its host, no tab opened`, { asked: askedOf(other).slice(before, before + 3), tabs: context.pages().length });
        hold(!(other in ((await entered()) ?? {})), `by a link: ${other} is entered as nobody on this device`);
        await notNow();

        // ---- an app's own address is never opened: a tab of its own is A TAB OF HOME at that place (`open-link`) ----
        // (Posted as the step above posts, with no press. A browser that opens no window without a press opens none
        // here: that is said and not held; what is held either way is that no tab is at the app's own host.)
        hold(await toFront(APP), `${APP} is in front again, for a link to its own address`, await dock());
        {
            const opens = context.waitForEvent("page", { timeout: 8000 }).catch(() => undefined);
            await framesOf(APP)[0].evaluate(({ href }) => window.parent.postMessage({ dock: 1, type: "open-link", href }, "*"), { href: `${originOf(APP)}/own/place?x=1#f` });
            const second = await opens;
            if (second) {
                await second.waitForLoadState("domcontentloaded").catch(() => {});
                hold(second.url() === `${HOME}/@${APP}/own/place?x=1#f`, `${APP}'s page asks for a tab of its own at its own address: the tab is at Home's address for that place`, second.url());
                await second.close();
            } else console.log(`NOT RUN: the tab for ${APP}'s own address (this browser opened no window without a press)`);
            hold(context.pages().every((tab) => !tab.url().startsWith(`${originOf(APP)}/`)), `no tab is at ${APP}'s own host`, context.pages().map((tab) => tab.url()));
        }
        // ---- the app asks for the tab (`leave`) to a page of its own host: its place in the dock; the tab stays in Home ----
        {
            const tops = [];
            const went = (f) => f === page.mainFrame() && tops.push(f.url());
            page.on("framenavigated", went);
            const entries = await page.evaluate(() => history.length);
            await framesOf(APP)[0].evaluate(({ href }) => window.parent.postMessage({ dock: 1, type: "leave", href }, "*"), { href: `${originOf(APP)}/left/place` });
            // (The dock shows the place as a new entry of the tab's history: waited for, not timed.)
            const shown = await page.waitForFunction((n) => history.length > n, entries, { timeout: T }).then(() => true, () => false);
            page.off("framenavigated", went);
            hold(shown && (await dock()).active === APP && new URL(page.url()).host === `home.${root}`, `${APP}'s page asks for the tab, to a page of its own host: the dock shows that place of ${APP}, and the tab is Home's`, { url: page.url(), ...(await dock()) });
            hold(tops.every((u) => new URL(u).host === `home.${root}`), `the tab was never at ${APP}'s own host`, tops);
        }

        // ---- the approval page: the supervisor says another app's plugin needs the person's decision ----
        // THE SUPERVISOR'S WORD IS STOOD IN FOR BY THIS WALK: `dock-present` is posted FROM THE SUPERVISOR'S OWN FRAME
        // (the dock takes it from that window at that origin and from nowhere else), on a channel the installed
        // app's page really opened. What is under test is the dock's answer to that word, not the supervisor.
        hold(await toFront(APP), `${APP} is in front for the approval step`, await dock());
        await framesOf(APP)[0].evaluate(() => window.parent.postMessage({ type: "CLIENT_PLUGIN_REQUEST", channel: "walk", action: "open" }, "*"));
        await sleep(600);
        const sup = page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(`${originOf("supervisor")}/`));
        const present = (app, request) =>
            sup.evaluate(({ asker, app, request }) => {
                // (The dock numbers the frames it makes; the walk does not know this one's number, and only one such channel exists.)
                for (let id = 1; id < 200; id++) window.parent.postMessage({ type: "CLIENT_PLUGIN_MESSAGE", channel: `${asker}:${id}:walk`, payload: { kind: "dock-present", app, request } }, "*");
            }, { asker: APP, app, request });
        const approvals = (app) => page.frames().filter((f) => f !== page.mainFrame() && f.url().startsWith(`${originOf(app)}/approve.html`));
        const control = (await dock()).store.apps.find((a) => a !== APP && a !== "appstore") ?? "appstore";
        await present(control, "walkcontrol1");
        const up = await until(async () => ((await dock()).asking?.app === control && approvals(control).length === 1 ? true : undefined), 15000);
        hold(!!up && approvals(control).length === 1, `control: for ${control}, which IS installed, the dock puts its approval page on top (the walk's stand-in reaches the dock's rule)`, { asking: (await dock()).asking, frames: approvals(control).map((f) => f.url()) });
        {
            const over = { app: await page.locator("#ask-app").innerText().catch(() => ""), why: await page.locator("#ask-why").innerText().catch(() => "") };
            hold(over.app.startsWith(`@${APP}`) && over.app.includes(` wants to act through @${control}`) && over.why.includes(`@${control}'s own page`), "control: the window's title bar names the asking app and the owning app by their accounts, first", over);
            // (The page under them does not exist for this app: the dock says that too, by the accounts.)
            const none = await until(async () => ((await visible(page.locator("#ask-body .waiting"))) ? (await page.locator("#ask-body .waiting").innerText()).replace(/\s+/g, " ") : undefined), 9000);
            if (none) hold(none.includes(`@${control} could not show its question here`) && none.includes(`Back to @${APP}`), "control: no approval page came up for it, said by the accounts", none);
            else console.log(`note ${control} answered /approve.html with a page that said hello: the "could not show" words were not seen`);
        }
        await page.evaluate(() => document.querySelector('#ask [data-do="ask-close"]')?.click());
        await until(async () => ((await dock()).asking === null ? true : undefined), 8000);
        hold((await dock()).asking === null && approvals(control).length === 0, "control: closed, the page is gone", (await dock()).asking);
        before = askedOf(other).length;
        await present(other, "walkother1");
        await sleep(2500);
        d = await dock();
        hold(d.asking === null && !(await visible(page.locator("#ask"))), `for ${other}, which the store lists and the account has NOT installed: no approval page is put up`, d.asking);
        hold(approvals(other).length === 0 && framesOf(other).length === 0 && askedOf(other).length === before, `no frame of ${other} and nothing asked of its host`, { frames: framesOf(other).map((f) => f.url()), asked: askedOf(other).slice(before, before + 3) });
        hold(!(other in ((await entered()) ?? {})), `${other} is still entered as nobody on this device`);
        // THE PERSON IS TOLD, in the dock's own bar over the app that asked.
        said = (await page.locator("#bar").innerText().catch(() => "")).replace(/\s+/g, " ");
        hold((await visible(page.locator("#bar"))) && said.startsWith(`@${APP}`) && said.includes(`asked @${other}`) && said.includes(`@${other} is not one of your apps`), "the dock says so: who asked and whose answer was needed, by their accounts, and that nothing was done", said);
        await page.locator('#bar [data-do="refused-ok"]').click();
        await sleep(300);
        hold(!(await visible(page.locator("#bar"))) && (await page.evaluate(() => window.__home.refused)) === null, "OK: the note is gone");
        await present(other, "walkother2");
        await until(async () => ((await page.evaluate(() => window.__home.refused)) ? true : undefined), 8000);
        await page.locator(`#bar [data-open="appstore"]`).click();
        d = await until(async () => {
            const now = await dock();
            return now.active === "appstore" && now.at === `/@appstore/app/${other}` ? now : undefined;
        });
        hold(!!d && d.carried === null && (await page.evaluate(() => window.__home.refused)) === null, `"See it in the App Store": the store's page of ${other} (the person's own press: no place is kept), and the note is gone`, await dock());
        await sleep(1000);
        hold(framesOf(other).length === 0 && askedOf(other).length === before, `still no frame of ${other} and nothing asked of its host`);
        hold(await toFront(APP), `${APP} is in front again`, await dock());
        await framesOf(APP)[0].evaluate(() => window.parent.postMessage({ type: "CLIENT_PLUGIN_REQUEST", channel: "walk", action: "close" }, "*"));

        // ---- Back / Forward to an address that names an app that is not installed ----
        before = askedOf(other).length;
        await page.evaluate((to) => {
            history.pushState(null, "", to);
            history.pushState(null, "", "/@appstore/");
        }, `/@${other}/back?x=1`);
        await page.evaluate(() => history.back());
        d = await atStoreFor(other, "/back?x=1");
        await storeShows(other, `the store for ${other}, at /back?x=1`);
        hold(!!d && d.carried.asker === null, `Back to /@${other}/back?x=1: the store's page of ${other}, the place kept`, await dock());
        hold((await dock()).at === `/@appstore/app/${other}`, "that entry of the history is now the store's page of it", (await dock()).at);
        await page.evaluate(() => history.forward());
        await sleep(1200);
        await page.evaluate(() => history.back());
        await sleep(1500);
        d = await dock();
        hold(d.active === "appstore" && !d.frames.includes(other) && framesOf(other).length === 0 && askedOf(other).length === before, `Forward and Back again: still the store, no frame of ${other}, nothing asked of its host`, { d, asked: askedOf(other).slice(before, before + 3) });
        if (d.carried) await notNow();

        // ---- a row of the dock's own for an app that is not installed (the wallet's row in the account's panel) ----
        await page.click("#me");
        await sleep(400);
        const row = page.locator(`#panel-me [data-open="${ROW}"]:visible`).first();
        if (!(await visible(row))) hold(false, `the account's panel has a row for ${ROW} (listed in the store, not installed)`, await page.locator("#panel-me").innerText().catch(() => ""));
        else {
            const docs = () => askedOf(ROW).filter((r) => r.type === "document").length;
            const docsBefore = docs();
            await row.click();
            d = await atStoreFor(ROW, "/");
            await storeShows(ROW, `the store for ${ROW}, at /`);
            const rowHeld = await held();
            hold(!!d && d.carried.how === "pressed", `the dock's own row for ${ROW} (not installed): the store's page of it`, await dock());
            said = await page.locator("#carried").textContent().catch(() => "");
            hold(said.startsWith(`@${ROW}`) && said.includes("is not one of your apps") && !said.includes("sent"), `the line does not say the person was sent: they pressed the dock's own row`, said);
            hold(!rowHeld.attr, "the person's own press: the store's page takes presses at once", rowHeld);
            // (NOT RUN: written by reading; the first take that walks this step takes this line and the label's mark out.)
            const rowAdd = await lineAdd();
            hold(rowAdd.there && rowAdd.offered && rowAdd.pointer !== "none" && !rowAdd.focused, `NOT RUN (written by reading). and so does "Add to Home" in the line: offered at once, without the focus`, rowAdd);
            await sleep(1500);
            // (The dock itself reads the balance of the wallet's plugin, through the supervisor: only a PAGE of it is looked for.)
            hold(framesOf(ROW).length === 0 && docs() === docsBefore, `no frame of ${ROW} and no page of its host loaded`);
            await notNow();
        }

        // ---- ANOTHER app is added while a place is kept ----
        await fromOutside(`${HOME}/@${other}/keep?z=9`);
        hold(!!(await atStoreFor(other, "/keep?z=9")), `a link to ${other} again: the store's page, the place kept`, await dock());
        await storeShows(other, `the store for ${other}, at /keep?z=9`);
        before = askedOf(other).length;
        const second = await context.newPage();
        await second.goto(`${HOME}/`);
        await second.waitForFunction(() => window.__home?.store.read === true, null, { timeout: T });
        // (The store's list is the screen behind the App Store's icon on the home screen.)
        await second.locator('#track .slot[data-key="appstore"] .launch').click({ timeout: T });
        await second.locator(`#store [data-add="${third}"]`).first().click({ timeout: T });
        const added = await until(async () => ((await dock(second)).store.apps.includes(third) ? true : undefined), 90000);
        hold(!!added, `in a second tab the account adds ${third}`, (await dock(second)).store);
        // THE FIRST TAB LEARNS OF IT BY THE STORE'S OWN `changed` (the dock asks the store for the list again when its
        // plugin says so: main.ts, `carry.on(STORE_APP, "changed")`). Nothing of the walk's makes it read: it waits.
        const crossed = await until(async () => ((await dock()).store.apps.includes(third) ? true : undefined), 30000);
        hold(!!crossed, `the first tab hears of it by the store's own "changed", with nothing loaded again`, (await dock()).store.apps);
        d = await dock();
        hold(d.store.apps.includes(third) && !d.store.apps.includes(other), `the first tab's list now has ${third} and not ${other}`, d.store.apps);
        hold(d.active === "appstore" && d.carried?.app === other && d.carried.path === "/keep?z=9" && (await visible(page.locator("#carried"))), `the place for ${other} is still kept and nothing opened: adding ANOTHER app is not the person's word for this one`, d);
        hold(framesOf(other).length === 0 && !d.frames.includes(other) && !d.frames.includes(third) && askedOf(other).length === before, `no frame of ${other} (or of ${third}), nothing asked of ${other}'s host`, d.frames);
        await second.close();
        await notNow();

        // ---- an installed app is open, and the person removes it in the store's page ----
        hold(await toFront(third), `${third} is opened: its frame is loaded`, await dock());
        await page.click("#net");
        await sleep(300);
        await page.locator('#panel-net [data-do="desktop"]:visible').first().click();
        await sleep(500);
        await page.locator('#track .slot[data-key="appstore"] .launch').click({ timeout: T });
        await page.locator(`#store [data-store-app="${third}"] a.store-about`).first().click({ timeout: T });
        const listing = await until(async () => framesOf("appstore").find((f) => new URL(f.url()).pathname === `/app/${third}` || f.url().includes(`/app/${third}`)));
        d = await dock();
        hold(!!listing && d.active === "appstore" && d.frames.includes(third) && framesOf(third).length === 1, `the store's page of ${third} is in front, and ${third}'s page is still loaded behind it`, d);
        await storeShows(third, `the store's page of ${third}, from the landing page's own link`);
        await page.frameLocator('#stage iframe[data-app="appstore"]').locator('[data-testid="remove-app"]').click({ timeout: T });
        const removed = await until(async () => (!(await dock()).store.apps.includes(third) ? true : undefined), 90000);
        hold(!!removed, `the person removes ${third} in the store's page: it leaves the account's list`, (await dock()).store.apps);
        d = await dock();
        hold(!d.frames.includes(third) && framesOf(third).length === 0, `REMOVED: ${third}'s frame is taken away at once (nothing of it goes on running)`, { frames: d.frames, real: framesOf(third).map((f) => f.url()) });
        hold(!d.open.includes(third) && d.active === "appstore", "the desk keeps nothing of it, and the person stays in the store", d);
        const afterRemove = askedOf(third).length;
        await fromOutside(`${HOME}/@${third}/again`);
        hold(!!(await atStoreFor(third, "/again")), `its address afterwards: the store's page of ${third}, like any app that is not installed`, await dock());
        await storeShows(third, `the store for ${third}, at /again`);
        await sleep(1500);
        hold(framesOf(third).length === 0 && askedOf(third).length === afterRemove, `no frame of ${third}, nothing asked of its host`);
        await notNow();

        // ---- the app is IN FRONT in this tab when it is removed in another tab ----
        // (The store's page of it is in front here, with its place kept: the person adds it again, and it opens.)
        await fromOutside(`${HOME}/@${third}/front?f=1`);
        hold(!!(await atStoreFor(third, "/front?f=1")), `a link to ${third} (removed): the store's page of it`, await dock());
        await storeShows(third, `the store for ${third}, at /front?f=1`);
        await page.frameLocator('#stage iframe[data-app="appstore"]').locator('[data-testid="add-app"]').click({ timeout: T });
        hold(!!(await until(async () => ((await dock()).active === third && framesOf(third)[0] ? true : undefined), 90000)), `${third} is added again and is in front, loaded`, await dock());
        const elsewhere = await context.newPage();
        await elsewhere.goto(`${HOME}/@appstore/app/${third}`);
        await elsewhere.frameLocator('#stage iframe[data-app="appstore"]').locator('[data-testid="remove-app"]').click({ timeout: T });
        d = await until(async () => {
            const now = await dock();
            return !now.store.apps.includes(third) && now.active === "appstore" && now.carried?.app === third ? now : undefined;
        }, 90000);
        hold(!!d, `removed in ANOTHER tab while it is in front here: this tab hears of it and is at the store's page of ${third}`, await dock());
        d = await dock();
        hold(!d.frames.includes(third) && framesOf(third).length === 0, `its frame is taken away here, with nothing loaded again`, { frames: d.frames, real: framesOf(third).map((f) => f.url()) });
        said = await page.locator("#carried").textContent().catch(() => "");
        hold(d.carried?.how === "removed" && said.startsWith(`@${third}`) && said.includes("is no longer one of your apps"), "the line says the app is no longer one of the account's", { carried: d.carried, said });
        await elsewhere.close();
        await notNow();

        // ---- THIS DEVICE'S COPY of the list still has an app that was removed (as on another device) ----
        // (The dock DRAWS its list from the device's copy until the store answers, so that a visit is not held up. It
        // frames nothing from it: an app's frame waits for the store's answer.)
        await page.evaluate(({ who, app }) => {
            const all = JSON.parse(localStorage.getItem("home.dock.v1") ?? "{}");
            all[who] = [...(all[who] ?? []), { app, name: "Stale", about: "" }];
            localStorage.setItem("home.dock.v1", JSON.stringify(all));
        }, { who: name, app: third });
        const staleBefore = askedOf(third).length;
        /** Every frame of the app the tab ever had from here on (the browser's own word), not only what is there at the end. */
        const everFramed = [];
        const sawFrame = (f) => f.url().startsWith(`${originOf(third)}/`) && everFramed.push(f.url());
        page.on("framenavigated", sawFrame);
        await fromOutside(`${HOME}/@${third}/stale?s=1`);
        d = await atStoreFor(third, "/stale?s=1");
        await storeShows(third, `the store for ${third}, at /stale?s=1`);
        hold(!!d && d.store.read, `a stale copy that still has ${third}: the dock waits for the store's answer and is then at the store's page of ${third}, the place kept`, await dock());
        await sleep(2000);
        page.off("framenavigated", sawFrame);
        d = await dock();
        hold(everFramed.length === 0 && !d.frames.includes(third) && framesOf(third).length === 0, `NO frame of ${third} was ever made from the stale copy`, { ever: everFramed, frames: d.frames });
        hold(askedOf(third).length === staleBefore, `and NOTHING was asked of ${third}'s host, before the store answered or after`, askedOf(third).slice(staleBefore, staleBefore + 3));
        hold(!JSON.stringify(await page.evaluate((who) => JSON.parse(localStorage.getItem("home.dock.v1") ?? "{}")[who] ?? [], name)).includes(`"${third}"`), "and the device's copy is the store's answer again");
        await notNow();

        // ---- an INSTALLED app on a visit after the first: framed once the store has answered, at its place ----
        const PLACE3 = "/?q=3#v";
        await fromOutside(`${HOME}/@${APP}${PLACE3}`);
        d = await until(async () => {
            const now = await dock();
            return now.active === APP && framesOf(APP)[0] ? now : undefined;
        });
        hold(!!d && d.store.read && d.carried === null, `installed, with a copy on the device: /@${APP}${PLACE3} opens the app once the store has answered`, await dock());
        hold((await page.evaluate((app) => document.querySelector(`#stage iframe[data-app="${app}"]`)?.getAttribute("src"), APP)) === `${originOf(APP)}${PLACE3}`, "at the place asked for");

        // ---- a place too long to be shown whole is not kept ----
        const long = `/${"a".repeat(200)}?to=mallory`;
        await fromOutside(`${HOME}/@${other}${long}`);
        d = await atStoreFor(other, "/");
        await storeShows(other, `the store for ${other}, at /`);
        hold(!!d && d.carried.cut === long.length, `a link to ${other} with a ${long.length}-character place: the place is NOT kept (the app's first page is)`, (await dock()).carried);
        said = await page.locator("#carried").textContent().catch(() => "");
        hold(said.includes("too long to show") && said.includes(`${long.length} characters`) && !said.includes("mallory") && !said.includes("aaaa"), "the line says so, and shows nothing of it", said);
        hold((await page.locator("#carried-where").textContent()) === "/", "the place it would open at is shown whole: /");

        // ---- the account is signed out in ANOTHER tab, and another account signs up there ----
        before = askedOf(other).length;
        const tab = await context.newPage();
        await passkeys(tab);
        await tab.goto(`${HOME}/`);
        await tab.waitForFunction((who) => window.__home?.account === who, name, { timeout: T });
        await tab.click("#me");
        await sleep(400);
        await tab.locator('#panel-me [data-do="sign-out"]:visible').first().click({ timeout: T });
        const out = await until(async () => {
            const now = await dock();
            return now.account !== name ? now : undefined;
        }, 45000);
        hold(!!out, "signed out in another tab: the first tab follows without being loaded again", await dock());
        d = await dock();
        hold(d.carried === null && !(await visible(page.locator("#carried"))), "the place that was kept for the account that left is let go, and the line is gone", d);
        hold(framesOf(other).length === 0 && askedOf(other).length === before, `nothing of ${other} was loaded by it`);
        const name2 = `arr${rand()}`;
        await until(async () => (new URL(tab.url()).host === `home.${root}` && (await visible(tab.locator('#welcome button[data-do="sign-in"]'))) ? true : undefined), 30000);
        // (That sign-up ends in the vault's window; `tab` became the invite's page, which signUp closes.)
        await (await signUp(name2, tab)).tab.close();
        // (The first tab, at an address of the app the FIRST account installed.)
        await fromOutside(`${HOME}/@${APP}/second?a=2`);
        d = await atStoreFor(APP, "/second?a=2");
        await storeShows(APP, `the store for ${APP}, at /second?a=2`);
        hold(!!d && d.account === name2, `the second account, at an address of ${APP} (which only the first account installed): the store's page, the place kept`, await dock());
        await sleep(1500);
        hold(framesOf(APP).length === 0 && !(await dock()).frames.includes(APP), `no frame of ${APP} for the second account: the list is each account's own`);
        await notNow();

        // ---- "Add to Home": the person's press on the dock's own line adds the app, by one write, and the dock goes on ----
        // NOT RUN: written by reading; the first take that walks these steps takes this line and the labels' mark out.
        {
            const PLACE4 = "/add?h=1#k";
            await fromOutside(`${HOME}/@${APP}${PLACE4}`);
            d = await atStoreFor(APP, PLACE4);
            await storeShows(APP, `the store for ${APP}, at ${PLACE4}`);
            // (The press is offered once the moment after the arrival is over: waited for, not timed.)
            const offered = await until(async () => {
                const now = await lineAdd();
                return now.offered ? now : undefined;
            }, 8000);
            const listBefore = (await dock()).store.apps;
            const pushedBefore = pushes();
            hold(!!d && !!offered && !listBefore.includes(APP), `NOT RUN (written by reading). a link to ${APP}, which the second account has not added: the line, with "Add to Home" offered`, { d, add: await lineAdd() });
            await page.click('#carried [data-do="carried-add"]');
            d = await until(async () => {
                const now = await dock();
                return now.active === APP && framesOf(APP)[0] ? now : undefined;
            }, 90000);
            hold(!!d, `NOT RUN (written by reading). "Add to Home", pressed: the dock goes on to ${APP}`, await dock());
            d = await dock();
            hold((await ownList()) === JSON.stringify([...listBefore, APP]), `NOT RUN (written by reading). what the press made is the account's own list: the apps it had, in their order, and ${APP} at the end`, { own: await ownList(), listBefore });
            const written = await until(async () => ((await page.evaluate(() => window.__home.settings.synced && !window.__home.settings.unwritten)) ? true : undefined), 90000);
            hold(!!written && pushes() - pushedBefore === 1, `NOT RUN (written by reading). by one write: the settings are the account's file's again, and one transaction was pushed`, { written: !!written, pushed: pushes() - pushedBefore });
            hold(d.carried === null && !(await visible(page.locator("#carried"))), `NOT RUN (written by reading). the place is no longer kept and the line is gone`, d.carried);
            hold((await page.evaluate((app) => document.querySelector(`#stage iframe[data-app="${app}"]`)?.getAttribute("src"), APP)) === `${originOf(APP)}${PLACE4}`, `NOT RUN (written by reading). the app's frame is at the app's origin and exactly the place the dock kept`);
        }
    }

    // ---- an address the dock frames nothing for: a name no account can have; a name no account has; an account that is not an app ----
    const strayAt = async (app) => {
        await fromOutside(`${HOME}/@${app}/x?y`);
        // (The line with something to read in it: a line that says it is asking again is not the answer.)
        return await until(async () => {
            const d = await dock();
            return d.stray === app && (await visible(page.locator("#stray"))) ? d : undefined;
        });
    };
    const lead = async () => ({ line: (await page.locator("#stray").innerText().catch(() => "")).trim(), presses: await page.locator("#lead a, #lead button").evaluateAll((all) => all.map((b) => ({ id: b.id, says: b.textContent.trim(), href: b.getAttribute("href") }))) });
    const hosted = async (app) => page.locator(`a[href^="${originOf(app)}"]`).count();
    // (13 characters: the dock's own pattern for an address lets it through, and no account of the chain can be named so.)
    const never = `nosuchapp${rand().slice(0, 4)}`;
    let stray = await strayAt(never);
    hold(!!stray && stray.active === null && stray.carried === null, "a name no account can have: the dock's plain line, no store page, nothing kept", await dock());
    let drawn = await lead();
    hold(drawn.line === `You were sent a link to "${never}", which is not an app on this network.` && drawn.presses.length === 0 && (await hosted(never)) === 0, "the line says it is not an app on this network: no press, and no link to a host that is not there", drawn);
    hold(page.frames().every((f) => f === page.mainFrame() || !f.url().includes(never)), "no frame of it");
    // (A name an account could have, and none does: the accounts service says so.)
    const nobody = `nsx${rand().slice(0, 4)}7`;
    stray = await strayAt(nobody);
    drawn = await lead();
    hold(!!stray && drawn.line === `You were sent a link to "${nobody}", which is not an app on this network.` && drawn.presses.length === 0 && (await hosted(nobody)) === 0, "a name no account has: the same plain line, no press, no link", drawn);
    // (An account there is, which is not an app: the person's own. The link they were sent can be opened, in a tab of its own.)
    const mine = (await dock()).account;
    stray = await strayAt(mine);
    drawn = await lead();
    hold(
        !!stray && drawn.line === `You were sent a link to ${mine}.${HOST}.` && drawn.presses.length === 1 && drawn.presses[0].id === "stray-open" && drawn.presses[0].says === "Open it" && drawn.presses[0].href === `${originOf(mine)}/x?y`,
        `an account that is not an app (@${mine}): the line says where the link leads, and one press, "Open it", to that very address`,
        drawn,
    );
    hold(page.frames().every((f) => f === page.mainFrame() || !f.url().startsWith(originOf(mine))), "no frame of it");

    hold(errors.length === 0, "no page raised an error", errors.slice(0, 3));
} catch (e) {
    hold(false, `the walk stopped: ${e.message.split("\n")[0]}`, page.url());
    if (shots) await page.screenshot({ path: `${shots}/arrive-stopped.png` }).catch(() => {});
}
console.log(`\n${passed} held, ${failed} broken`);
await browser.close();
process.exit(failed ? 1 : 0);
