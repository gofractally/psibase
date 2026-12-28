// ONLY AN APP ON THE ACCOUNT'S HOME IS OPENED IN THE DOCK (Home's README, decision 45; src/arrive.ts).
//
// An outside page can send a browser to `home.<network>/@<app>/<path>?<query>#<fragment>`. For an account that is
// NOT on the person's Home the dock must load nothing of it: no frame, no request to its host, no entry as the
// account (the supervisor's device record). It says so in ONE PLAIN LINE of its own, which tells how the app is
// added: its account's name typed under "Add an app", and "Add". NOTHING BUT THE PERSON'S TYPING FILLS THAT FIELD,
// and an add opens nothing: the app is opened by the person, from the home screen, at its first page. The place a
// link named is not kept.
//
//   nobody signed in, at Home's own address   the welcome; "Add an app" is not shown
//   signed out, at the address       the app's frame is sent to the sign-in page by the node, and that page asks
//                                    the dock for the tab: the dock takes the tab to the network's sign-in page
//                                    itself, by the bar's own round, with the place to come back to (its fragment
//                                    stays in the tab)
//   sign-up from there               every new account enters by an invite (gofractally/psibase#2532): the name is
//                                    chosen on the invite's page and the passkey is made in the vault's window,
//                                    which ends in Home at /?welcome=<inviter>&invite=<id>, signed in. The app the
//                                    link named is not on a new account's Home: Home's own page, with the dock's
//                                    line about it; nothing of the app is loaded
//   the address again, signed in     it is read again there: the dock's line, no press and no link, "Add an app"
//                                    under it; no frame, no request, no record
//   the line and the row at 1280, 700 and 390 px, both schemes: they fit, the row is in view, and it reads top to
//                                    bottom: the label, the one line, the field with "Add" beside it
//   the row's own words              nothing typed; a name no account can have (nothing is asked); a name that is
//                                    on the Home already; a name no account has, with Enter as the press (ONE
//                                    asking; the page is not loaded anew); nothing jumps when a line comes
//   an address that says "add"       /?add=<app>, /#add=<app>, /@<app>?add=1: the field stays empty, the list as
//                                    it was
//   the chain cannot be asked        ONE asking for a press, the line says so and "Add" stays offered; the next
//                                    press asks once more
//   the name typed at the line, and "Add"   the tab is at "/", the icon is last on the home screen, the field is
//                                    empty, no frame was made and nothing was asked of the app's host; Back and
//                                    Forward bring no frame; its icon opens its FIRST page
//   the same address once it is on the Home   opens at once, at the place asked for
//   an app's page says "add" to the dock   the field stays empty, the list as it was
//   an app's page asks for another that is not on the Home (`open-app`)   the dock's line about it; no frame
//   the same by a link the page hands over (`open-link`)   the same; no tab is opened
//   an app's page hands over a link to ITS OWN address, for a tab of its own   the tab is at Home's address for
//                                    that place (`/@<app>/…`); no tab is ever at the app's own host
//   an app's page asks for the tab (`leave`) to a page of its own host   that place of the app, in the dock; the
//                                    tab stays Home's (only a host that keeps its own address gets the tab)
//   the supervisor says another app's plugin needs a decision (the approval page)   put up for an app on the
//                                    Home, NOT for one that is not: no frame of it, and the dock's bar says so
//                                    with "OK" alone
//   Back / Forward to an address of an app that is not on the Home   the dock's line, no frame
//   an app is open, then removed on the home screen   its frame is taken away; its address is the dock's line
//   an app is in front here when it is removed in another tab   its frame goes here too, the line in its place
//   the account is signed out in another tab while a name stands typed, and another account signs up there   the
//                                    field is empty; the first account's apps are not the second's
//   the network cannot be asked which apps it starts an account with   a name typed: "Can't load your apps" with
//                                    "Try again", "Add" not offered; "Try again" asks, and adds nothing
//   an account with no page, added and opened   the dock's note with "Try again" and "Remove from Home"; that
//                                    press: the home screen without it; Back: the dock's line
//   an address the dock frames nothing for   a name no account has: a plain line, no press, no link; the person's
//                                    own account: the line that says how it is added
//
//   node arrive.mjs <port> [app] [another] [a third]        (default: forum favor contacts)
//
// THE CHAIN IT NEEDS: each account named above EXISTS, IS NOT AMONG THE APPS A NEW ACCOUNT STARTS WITH (the rows of
// rust/psibase_client_plugin/apps.txt whose accounts the producers speak for), IS NOT ONE THE PRODUCERS SPEAK FOR
// (such a page is framed without being added), and has a page that comes up in a frame for an account. Sign-up is
// open (the development provider).
//
// A STEP WHOSE LABEL ENDS "(NOT RUN (written by reading))" was written from the dock's source and has not been seen
// on a chain (`unrun`, below); the others stand as they stood before the dock's own line took the place of another
// page.
//
// Environment as for front.mjs: PSIBASE_HOST, PSIBASE_SCHEME, PLAYWRIGHT_CORE, CHROME, SHOTS. Headless Chromium
// only. It changes nothing of the chain but the two accounts it makes and the apps they add and remove.
import { createRequire } from "node:module";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "agents/psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: node arrive.mjs <port> [app] [another app] [a third]   (there is no default port)");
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
/** A hold written from the dock's source and not yet seen on a chain: its label says so. */
const unrun = (ok, what, seen = "") => hold(ok, `${what} (NOT RUN (written by reading))`, seen);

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

/** EVERY request this browser made, of any kind, by host, with what it posted: what "nothing of the app was loaded" is read from. */
const asked = [];
context.on("request", (r) => {
    try {
        asked.push({ host: new URL(r.url()).host, url: r.url(), type: r.resourceType(), post: r.postData() ?? "" });
    } catch {
        // Not an address.
    }
});
const askedOf = (app) => asked.filter((r) => r.host === `${app}.${root}`);
/** The dock's question of the chain about ONE account, as this browser sent it: the requests of the dock's own host that ask the accounts service about that very name. */
const askedAbout = (account) => asked.filter((r) => r.host === `home.${root}` && r.post.includes(`getAccount(accountName: "${account}")`));
/** The frames the dock made for `app` (the browser's own list of the tab's frames, not the dock's word). */
const framesOf = (app) => page.frames().filter((f) => f !== page.mainFrame() && f.url().startsWith(`${originOf(app)}/`));
const dock = (tab = page) => tab.evaluate(() => ({ account: window.__home.account, active: window.__home.active ?? null, frames: window.__home.frames, open: window.__home.open, asking: window.__home.asking, stray: window.__home.stray ?? null, grid: window.__home.grid, at: `${location.pathname}${location.search}${location.hash}` }));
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

/** THE DOCK'S LINE about an account that is not on the person's Home (src/arrive.ts `strayWords`). */
const LINE = (app) => `@${app} is not on your Home. To add it, type ${app} under "Add an app".`;
/** Waits until the dock's line about `app` is up (the chain has said where its account stands) and gives the dock as it is then. */
const atLine = (app, tab = page) =>
    until(async () => {
        const d = await dock(tab);
        return d.stray === app && (await visible(tab.locator("#stray"))) ? d : undefined;
    });
/** The line as the person reads it, and every press or link that stands beside it. */
const lead = async (tab = page) => ({ line: (await tab.locator("#stray").innerText().catch(() => "")).trim(), presses: await tab.locator("#lead a, #lead button").evaluateAll((all) => all.map((b) => ({ id: b.id, says: b.textContent.trim(), href: b.getAttribute("href") }))) });
/** "ADD AN APP" as the person sees it: whether the row is shown, the field's text, the line above the field, whether "Try again" stands beside the line, and whether "Add" is not offered. */
const rowOf = (tab = page) =>
    tab.evaluate(() => {
        const part = (id) => document.getElementById(id);
        const form = part("add-app");
        return { shown: !form.hidden && form.getClientRects().length > 0, text: part("add-app-field").value, line: part("add-app-said").textContent ?? "", again: !part("add-app-again").hidden, off: part("add-app-go").disabled };
    });
/** The row's line, once it reads `line`. */
const rowSays = (line, tab = page, ms = 30000) =>
    until(async () => {
        const now = await rowOf(tab);
        return now.line === line ? now : undefined;
    }, ms);
/** The person empties the field and types `text` into it. */
const typeName = async (text, tab = page) => {
    const field = tab.locator("#add-app:not([hidden]) #add-app-field");
    await field.click({ timeout: T });
    await field.fill("");
    await tab.keyboard.type(text, { delay: 10 });
};
const pressAdd = (tab = page) => tab.locator("#add-app-go").click({ timeout: T });
/** The bar's Home: the network's button, then "Home". */
const toHome = async (tab = page) => {
    await tab.click("#net");
    await tab.locator('#panel-net [data-do="desktop"]:visible').first().click({ timeout: T });
    await tab.waitForSelector("#desktop:not([hidden])", { timeout: T });
};
/** THE PERSON PUTS AN APP ON THEIR HOME: its account's name typed under "Add an app", and "Add". Waited for: its icon, and the one write of the account's list. */
const addByName = async (app, tab = page) => {
    await typeName(app, tab);
    await pressAdd(tab);
    await tab.waitForFunction((app) => window.__home.grid.apps.includes(app) && !!document.querySelector(`#track .slot[data-key="${app}"]`), app, { timeout: T });
    await tab.waitForFunction(() => window.__home.settings.unwritten === false, null, { timeout: T });
};
/** THE PERSON TAKES AN APP OFF THEIR HOME: a press held still on its icon (the icons can be changed then), the badge at its corner, "Remove", and "Done". */
const removeFromHome = async (app, tab = page) => {
    await toHome(tab);
    const slot = `#track .slot[data-key="${app}"]`;
    await tab.locator(`${slot} .launch`).scrollIntoViewIfNeeded({ timeout: T });
    const box = await tab.locator(`${slot} .launch`).boundingBox();
    await tab.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await tab.mouse.down();
    await tab.waitForFunction(() => document.getElementById("launcher").dataset.mode === "edit", null, { timeout: T });
    await tab.mouse.up();
    await tab.locator(`${slot} .badge`).click({ timeout: T });
    await tab.locator("#confirm-go").click({ timeout: T });
    await tab.waitForFunction((app) => !window.__home.grid.apps.includes(app), app, { timeout: T });
    await tab.locator("#done").click({ timeout: T });
    await tab.waitForFunction(() => window.__home.settings.unwritten === false, null, { timeout: T });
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

try {
    const name = `arr${rand()}`;

    // ---- nobody signed in, at Home's own address ----
    await page.goto(`${HOME}/`);
    await page.waitForFunction(() => window.__home?.account === null, null, { timeout: T });
    {
        const row = await rowOf();
        unrun((await visible(page.locator("#welcome"))) && !row.shown, `nobody signed in, at Home's own address: the welcome, and "Add an app" is not shown`, row);
    }

    // ---- signed out, at the app's address ----
    await fromOutside(`${HOME}/@${APP}${PLACE}`);
    // (A VISITOR IS SHOWN AN APP AS ANYBODY IS, README "Somebody who is not signed in": the app's frame is made, and
    // for an app that is not public the node sends it to the sign-in page, which says no hello. visitor.mjs walks a
    // public one.)
    // THE DOCK TAKES THE TAB TO THE NETWORK'S SIGN-IN PAGE ITSELF (main.ts `sendVisitor`), by the bar's own round, with
    // the place asked for to come back to (without its fragment, which stays in the tab).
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
    // A NEW PERSON IS TAKEN WHERE THE LINK LED, and the app it named is not on a new account's Home: Home's own page
    // (the arrival's address became "/"), with the dock's line about the app. The app itself is not opened (the last
    // line: nothing of it is framed or asked for).
    d = (await atLine(APP, page)) ?? (await dock());
    let drawn = await lead();
    unrun(d.stray === APP && d.active === null && d.at === "/", `a new person whose link named ${APP} (not on a new account's Home): Home's own page at "/", with the dock's line about ${APP}`, d);
    unrun(drawn.line === LINE(APP) && drawn.presses.length === 0, "the line says that it is not on their Home and how it is added, with no press and no link", drawn);
    hold(framesOf(APP).length === 0 && askedOf(APP).length === 0, `through the whole sign-up nothing of ${APP} was framed or asked for`, askedOf(APP).slice(0, 3));

    // ---- the address again, as the new account: read again ----
    await fromOutside(`${HOME}/@${APP}${PLACE}`);
    d = (await atLine(APP)) ?? (await dock());
    drawn = await lead();
    unrun(d.stray === APP && d.active === null && drawn.line === LINE(APP), `signed in as a new account at /@${APP}${PLACE}: the address is read again, and the dock's line says ${APP} is not on their Home and how it is added`, { d, drawn });
    unrun(drawn.presses.length === 0 && (await page.locator(`a[href^="${originOf(APP)}"]`).count()) === 0, `the line has no press and no link, and nothing on the page leads to ${APP}'s own host`, drawn);
    hold(d.account === name, "the dock is the new account's", d.account);
    unrun(d.grid.read && !d.grid.apps.includes(APP), `${APP} is not among a new account's apps (the chain under test must not start an account with it)`, d.grid);
    unrun(d.at.startsWith(`/@${APP}/x`), "the tab's address still names the app and the place: nothing took it elsewhere", d.at);
    /** A new account's apps, before it adds anything. */
    const START = d.grid.apps;
    const sameAsStart = async () => JSON.stringify((await dock()).grid.apps) === JSON.stringify(START);
    await sleep(2500);
    unrun(framesOf(APP).length === 0 && !(await dock()).frames.includes(APP), `no frame of ${APP}`);
    unrun(askedOf(APP).length === 0, `nothing was asked of ${APP}'s host`, askedOf(APP).slice(0, 3));
    const record = await entered();
    unrun(record !== undefined && !(APP in record), `the supervisor's device record enters ${APP} as nobody (no login-for)`, record);
    if (shots) await page.screenshot({ path: `${shots}/arrive-1280-line.png` });

    // ---- the line and "Add an app" at three widths, both schemes ----
    const measured = () =>
        page.evaluate(() => {
            const box = (el) => el.getBoundingClientRect();
            const part = (id) => document.getElementById(id);
            const line = box(part("stray")), form = box(part("add-app")), label = box(document.querySelector('#add-app label[for="add-app-field"]')), said = box(part("add-app-line")), field = box(part("add-app-field")), go = box(part("add-app-go"));
            return {
                width: document.body.dataset.width, vw: innerWidth, vh: innerHeight, sw: document.documentElement.scrollWidth, sy: scrollY,
                lineRight: line.right, lineBottom: line.bottom, formTop: form.top, formBottom: form.bottom, labelTop: label.top, saidTop: said.top, saidHeight: said.height,
                fieldTop: field.top, fieldBottom: field.bottom, fieldRight: field.right, fieldHeight: field.height, goLeft: go.left, goTop: go.top, goBottom: go.bottom, goRight: go.right, goHeight: go.height,
            };
        });
    for (const [width, scheme] of [[1280, "dark"], [1280, "light"], [700, "dark"], [700, "light"], [390, "dark"], [390, "light"]]) {
        const narrow = width <= 700;
        await page.setViewportSize({ width, height: 844 });
        await page.emulateMedia({ colorScheme: scheme });
        const m = (await until(async () => {
            const now = await measured();
            return now.width === (narrow ? "narrow" : "wide") && now.vw === width ? now : undefined;
        }, 5000)) ?? (await measured());
        unrun(m.width === (narrow ? "narrow" : "wide"), `${width} px ${scheme}: the ${narrow ? "narrow" : "wide"} layout`, m);
        unrun(m.lineRight <= m.vw + 0.5 && m.sw <= m.vw, `${width} px ${scheme}: the dock's line fits the window, and nothing scrolls sideways`, m);
        unrun(m.formTop >= m.lineBottom - 0.5 && m.formBottom <= m.vh && m.sy === 0, `${width} px ${scheme}: "Add an app" stands under the line, in view without scrolling`, m);
        unrun(
            m.labelTop < m.saidTop && m.saidHeight >= 24 && m.saidTop + m.saidHeight <= m.fieldTop + 0.5 && m.goLeft >= m.fieldRight - 0.5 && m.goTop < m.fieldBottom && m.goBottom > m.fieldTop && m.goRight <= m.vw + 0.5,
            `${width} px ${scheme}: the row reads top to bottom: the label, the place of its one line (kept while it is empty), the field with "Add" beside it`,
            m,
        );
        if (narrow) unrun(m.fieldHeight >= 44 && m.goHeight >= 44, `${width} px ${scheme}: the field and "Add" are at least 44 pt high`, m);
        if (shots) await page.screenshot({ path: `${shots}/arrive-${width}-${scheme}.png` });
    }
    await page.emulateMedia({ colorScheme: null });
    await page.setViewportSize({ width: 1280, height: 900 });
    await until(async () => ((await measured()).vw === 1280 ? true : undefined), 5000);

    // ---- the row's own words (src/add-field.ts `ADD_WORDS`) ----
    // (A name no account can have, by the chain's own rule for a name: two hyphens together.)
    const cannot = "no--such";
    // (Names an account could have, and none of this chain does: the accounts service says so. One of 13 characters, one shorter.)
    const never = `nosuchapp${rand().slice(0, 4)}`;
    const nobody = `nsx${rand().slice(0, 4)}7`;
    {
        let row = await rowOf();
        const words = await page.evaluate(() => ({ label: document.querySelector('#add-app label[for="add-app-field"]').textContent.trim(), go: document.getElementById("add-app-go").textContent.trim() }));
        unrun(row.shown && row.text === "" && row.line === "" && !row.again && row.off && words.label === "Add an app" && words.go === "Add", `"Add an app", nothing typed: the field is empty, no line stands, and "Add" is not offered`, { row, words });
        const fieldAt = (await measured()).fieldTop;
        await typeName(cannot);
        row = await rowOf();
        unrun(row.text === cannot && row.line === `"${cannot}" is not an account on this network.` && row.off, `a name no account can have ("${cannot}"), typed: the line says it is not an account on this network, and "Add" is not offered`, row);
        unrun(askedAbout(cannot).length === 0, "nothing was asked about it of anybody", askedAbout(cannot).slice(0, 3));
        unrun(Math.abs((await measured()).fieldTop - fieldAt) <= 0.5, "nothing jumps when the line comes: the field is where it was", { before: fieldAt, after: (await measured()).fieldTop });
        const have = START[0];
        if (have === undefined) console.log(`NOT WALKED: a name that is on the Home already (this network starts an account with no app)`);
        else {
            await typeName(have);
            row = await rowOf();
            unrun(row.line === `@${have} is already on your Home.` && row.off, `a name that is on their Home already, typed: the line says so, and "Add" is not offered`, row);
        }
        // ENTER IN THE FIELD IS THE PRESS, and the page is not loaded anew by it (the walk's own mark on the page stays).
        await page.evaluate(() => void (window.__walkMark = 1));
        const at = (await dock()).at;
        await typeName(nobody);
        row = await rowOf();
        unrun(row.line === "" && !row.off, `a name an account could have, typed: no line, and "Add" is offered`, row);
        await page.keyboard.press("Enter");
        row = (await rowSays(`"${nobody}" is not an account on this network.`)) ?? (await rowOf());
        unrun(row.line === `"${nobody}" is not an account on this network.` && row.off && row.text === nobody, `Enter in the field is the press: the chain is asked, says there is no such account, the line says so and "Add" is no longer offered for that name`, row);
        unrun(askedAbout(nobody).length === 1, "ONE asking of the chain for that press", askedAbout(nobody).map((r) => r.url));
        unrun((await page.evaluate(() => window.__walkMark)) === 1 && (await dock()).at === at, "the page was not loaded anew by Enter, and the tab's address is as it was", (await dock()).at);
        unrun(await sameAsStart(), "the list is as it was", (await dock()).grid.apps);
    }

    // ---- the chain cannot be asked: ONE asking for a press ----
    // (The walk cuts the dock's own question about one name, in the browser, and counts what the browser sent.)
    {
        const cutName = `nsy${rand().slice(0, 4)}7`;
        const unasked = `The network could not be asked about "${cutName}" just now.`;
        const cut = (route) => ((route.request().postData() ?? "").includes(`getAccount(accountName: "${cutName}")`) ? route.abort() : route.continue());
        await page.route(`${HOME}/**`, cut);
        await typeName(cutName);
        await pressAdd();
        let row = (await rowSays(unasked)) ?? (await rowOf());
        unrun(row.line === unasked && !row.off, `the chain cannot be asked about a name: the line says so, concludes nothing, and "Add" stays offered`, row);
        unrun(askedAbout(cutName).length === 1, "ONE asking for that press", askedAbout(cutName).length);
        await pressAdd();
        await until(async () => (askedAbout(cutName).length >= 2 ? true : undefined), 30000);
        row = (await rowSays(unasked)) ?? (await rowOf());
        unrun(row.line === unasked && askedAbout(cutName).length === 2, "the next press asks once more, and nothing asked by itself in between", askedAbout(cutName).length);
        await page.unroute(`${HOME}/**`, cut);
        await pressAdd();
        row = (await rowSays(`"${cutName}" is not an account on this network.`)) ?? (await rowOf());
        unrun(row.line === `"${cutName}" is not an account on this network.` && askedAbout(cutName).length === 3 && (await sameAsStart()), "the chain can be asked again: the same press asks once, the answer is said, and nothing was added", { row, asked: askedAbout(cutName).length });
    }

    // ---- an address that says "add": nothing but the person's typing fills the field ----
    const other = process.argv[4] ?? "favor";
    const third = process.argv[5] ?? "contacts";
    for (const at of [`/?add=${other}`, `/#add=${other}`]) {
        await fromOutside(`${HOME}${at}`);
        await page.waitForFunction(() => window.__home?.grid.read === true, null, { timeout: T });
        const row = await rowOf();
        unrun(row.shown && row.text === "" && row.line === "" && (await sameAsStart()), `an outside link to ${at}: the field is empty and the list as it was`, { row, apps: (await dock()).grid.apps });
    }
    await fromOutside(`${HOME}/@${other}?add=1`);
    d = (await atLine(other)) ?? (await dock());
    {
        const row = await rowOf();
        unrun(d.stray === other && (await lead()).line === LINE(other) && row.text === "" && (await sameAsStart()), `an outside link to /@${other}?add=1: the dock's line about ${other}, the field empty and the list as it was`, { d, row });
    }

    // ---- at the app's address, with the line showing: its name typed, and "Add" ----
    await fromOutside(`${HOME}/@${APP}${PLACE}`);
    await atLine(APP);
    await typeName(APP);
    await pressAdd();
    await page.waitForFunction((app) => window.__home.grid.apps.includes(app) && !!document.querySelector(`#track .slot[data-key="${app}"]`), APP, { timeout: T }).catch(() => {});
    d = await dock();
    {
        const row = await rowOf();
        unrun(d.grid.apps.includes(APP) && d.grid.apps[d.grid.apps.length - 1] === APP && JSON.stringify(d.grid.apps.slice(0, -1)) === JSON.stringify(START), `"${APP}" typed and "Add": ${APP} is the last of their apps, and the others are as they were`, d.grid.apps);
        unrun(d.at === "/" && d.stray === null && d.active === null && (await visible(page.locator(`#track .slot[data-key="${APP}"] .launch`))), `the tab is at "/", the dock's line is gone, and the home screen shows ${APP}'s icon`, d);
        unrun(row.text === "" && row.line === `@${APP} is on your Home now.` && row.off, "the field is empty, and the line says it is on their Home now", row);
        unrun(framesOf(APP).length === 0 && !d.frames.includes(APP) && askedOf(APP).length === 0, `NO frame of ${APP} was made by the add, and nothing was asked of its host`, askedOf(APP).slice(0, 3));
    }
    // (The one write of the account's list has left before the tab goes anywhere.)
    await page.waitForFunction(() => window.__home.settings.unwritten === false, null, { timeout: T }).catch(() => {});
    if (shots) await page.screenshot({ path: `${shots}/arrive-1280-added.png` });
    // (A phone's size: the row is in view on the home screen without scrolling.)
    await page.setViewportSize({ width: 390, height: 844 });
    {
        const m = (await until(async () => {
            const now = await page.evaluate(() => ({ vw: innerWidth, vh: innerHeight, sy: scrollY, bottom: document.getElementById("add-app").getBoundingClientRect().bottom, top: document.getElementById("add-app").getBoundingClientRect().top }));
            return now.vw === 390 ? now : undefined;
        }, 5000)) ?? {};
        unrun(m.top >= 0 && m.bottom <= m.vh && m.sy === 0, `390 px: "Add an app" is in view under the home screen's icons, without scrolling`, m);
    }
    await page.setViewportSize({ width: 1280, height: 900 });
    // BACK AND FORWARD: the entry that named the app's place became "/" in place, so nothing of the tab's history brings
    // that place up, framed or not.
    await page.goBack();
    await page.goForward();
    await page.waitForFunction(() => window.__home?.grid.read === true, null, { timeout: T }).catch(() => {});
    d = await dock();
    unrun(d.at === "/" && d.active === null && d.stray === null && framesOf(APP).length === 0 && askedOf(APP).length === 0, `Back and Forward: the tab is at "/" again, no frame of ${APP}, and still nothing asked of its host`, d);
    // THE PERSON OPENS IT, FROM THE HOME SCREEN: its first page. The place the link named was not kept.
    await page.locator(`#track .slot[data-key="${APP}"] .launch`).click({ timeout: T });
    const appFrame = await until(async () => framesOf(APP)[0]);
    const firstAsked = askedOf(APP).find((r) => r.type === "document");
    unrun(!!appFrame && firstAsked?.url === `${originOf(APP)}/`, `its icon pressed: ${APP}'s frame is loaded at its first page, not at the place the link named`, { first: firstAsked?.url, frame: appFrame?.url() });
    unrun((await page.evaluate((app) => document.querySelector(`#stage iframe[data-app="${app}"]`)?.getAttribute("src"), APP)) === `${originOf(APP)}/`, "the frame's address is the app's origin and its first page");
    d = await dock();
    hold(d.active === APP && d.at.startsWith(`/@${APP}`), "the tab's address is the app's", d.at);

    // ---- on the Home: the address opens at once ----
    const PLACE2 = "/?q=2#w";
    await fromOutside(`${HOME}/@${APP}${PLACE2}`);
    d = await until(async () => {
        const now = await dock();
        return now.active === APP ? now : undefined;
    });
    hold(!!d && d.stray === null, `on their Home: an outside link to /@${APP}${PLACE2} opens the app at once`, await dock());
    hold((await page.evaluate((app) => document.querySelector(`#stage iframe[data-app="${app}"]`)?.getAttribute("src"), APP)) === `${originOf(APP)}${PLACE2}`, "on their Home: at the place asked for");

    // ---- an app's page asks the dock to add, and asks for another app that is not on the Home ----
    d = await dock();
    /** Brings an app on the Home to the front by the person's own press: its row among the open apps in the network's panel; one that is not open, by "Home" there and its icon on the home screen. */
    const toFront = async (app) => {
        await page.click("#net");
        await page.waitForSelector("#panel-net.open", { timeout: T });
        const row = page.locator(`#panel-net.open [data-open="${app}"]:visible`).first();
        if (await row.isVisible().catch(() => false)) await row.click({ timeout: T });
        else {
            await page.locator('#panel-net.open [data-do="desktop"]:visible').first().click({ timeout: T });
            await page.locator(`#track .slot[data-key="${app}"] .launch`).click({ timeout: T });
        }
        const got = await until(async () => ((await dock()).active === app && framesOf(app)[0] ? true : undefined));
        await page.waitForFunction((a) => !document.querySelector(`#stage iframe[data-app="${a}"]`)?.dataset.waiting, app, { timeout: T }).catch(() => {});
        return !!got;
    };
    if (d.grid.apps.includes(other) || d.grid.apps.includes(third)) hold(false, `${other} and ${third} are not on a new account's Home (the chain under test must not start an account with them)`, d.grid.apps);
    else {
        const HAD = d.grid.apps;
        const sameAsHad = async () => JSON.stringify((await dock()).grid.apps) === JSON.stringify(HAD);
        const frame = await until(async () => framesOf(APP)[0]);
        await page.waitForFunction((app) => !document.querySelector(`#stage iframe[data-app="${app}"]`)?.dataset.waiting, APP, { timeout: T }).catch(() => {});
        let before = askedOf(other).length;
        // A PAGE SAYS "add" TO THE DOCK, in every form it might: the dock knows no such word. (Nobody pressed anything: a
        // page can say what it likes. What it says next, the dock does act on, and a window's messages come in order:
        // by the time the line about the other app is up, these were heard.)
        for (const said of [{ app: other }, { account: other }, { name: other }, { app: other, account: other, name: other }]) await frame.evaluate((m) => window.parent.postMessage(m, "*"), { dock: 1, type: "add", ...said });
        await frame.evaluate(({ app }) => window.parent.postMessage({ dock: 1, type: "open-app", app, path: "/pay?to=mallory" }, "*"), { app: other });
        d = (await atLine(other)) ?? (await dock());
        drawn = await lead();
        unrun(d.stray === other && d.active === null && drawn.line === LINE(other) && drawn.presses.length === 0, `${APP}'s page asks for ${other} (not on their Home): the dock's line about ${other}, no press and no link`, { d, drawn });
        {
            const row = await rowOf();
            unrun(row.text === "" && (await sameAsHad()), `${APP}'s page said "add" four ways, and asked for ${other}: the field is empty and the list as it was`, { row, apps: (await dock()).grid.apps });
        }
        await sleep(2000);
        unrun(framesOf(other).length === 0 && askedOf(other).length === before, `no frame of ${other}, and nothing asked of its host`, askedOf(other).slice(before, before + 3));
        unrun(!(other in ((await entered()) ?? {})), `${other} is entered as nobody on this device`);

        // ---- the same by a link the page hands over (`open-link`) ----
        hold(await toFront(APP), `${APP} is in front again (its row in the network's panel)`, await dock());
        before = askedOf(other).length;
        await framesOf(APP)[0].evaluate(({ href }) => window.parent.postMessage({ dock: 1, type: "open-link", href }, "*"), { href: `${originOf(other)}/link?to=mallory#f` });
        d = (await atLine(other)) ?? (await dock());
        drawn = await lead();
        unrun(d.stray === other && d.active === null && drawn.line === LINE(other) && drawn.presses.length === 0, `${APP}'s page hands over a link to ${other}'s own address: the dock's line about ${other}, no press and no link`, { d, drawn });
        {
            const row = await rowOf();
            unrun(row.text === "" && (await sameAsHad()), "by a link: the field is empty and the list as it was", { row, apps: (await dock()).grid.apps });
        }
        await sleep(1800);
        unrun(framesOf(other).length === 0 && askedOf(other).length === before && context.pages().length === 1, `by a link: no frame of ${other}, nothing asked of its host, no tab opened`, { asked: askedOf(other).slice(before, before + 3), tabs: context.pages().length });
        unrun(!(other in ((await entered()) ?? {})), `by a link: ${other} is entered as nobody on this device`);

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
        // (the dock takes it from that window at that origin and from nowhere else), on a channel the app's page
        // really opened. What is under test is the dock's answer to that word, not the supervisor.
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
        const control = HAD.find((a) => a !== APP);
        if (control === undefined) console.log(`NOT WALKED: the approval page of an app that is on their Home (this network starts an account with no app, and ${APP} is the only one on it)`);
        else {
            await present(control, "walkcontrol1");
            const up = await until(async () => ((await dock()).asking?.app === control && approvals(control).length === 1 ? true : undefined), 15000);
            hold(!!up && approvals(control).length === 1, `control: for ${control}, which IS on their Home, the dock puts its approval page on top (the walk's stand-in reaches the dock's rule)`, { asking: (await dock()).asking, frames: approvals(control).map((f) => f.url()) });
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
        }
        before = askedOf(other).length;
        await present(other, "walkother1");
        // THE PERSON IS TOLD, in the dock's own bar over the app that asked: who asked and whose answer was needed, that
        // it is not on their Home, and that nothing was done. ONE PRESS, "OK".
        const refusedNow = await until(async () => ((await page.evaluate(() => window.__home.refused)) && (await visible(page.locator("#bar"))) ? true : undefined), 15000);
        d = await dock();
        unrun(!!refusedNow && d.asking === null && !(await visible(page.locator("#ask"))), `for ${other}, which is NOT on their Home: no approval page is put up`, d.asking);
        unrun(approvals(other).length === 0 && framesOf(other).length === 0 && askedOf(other).length === before, `no frame of ${other} and nothing asked of its host`, { frames: framesOf(other).map((f) => f.url()), asked: askedOf(other).slice(before, before + 3) });
        unrun(!(other in ((await entered()) ?? {})), `${other} is still entered as nobody on this device`);
        {
            const said = (await page.locator("#bar").innerText().catch(() => "")).replace(/\s+/g, " ");
            const presses = await page.locator("#bar button, #bar a").evaluateAll((all) => all.map((b) => ({ does: b.dataset.do ?? "", says: b.textContent.trim() })));
            unrun(said.includes(`@${APP} asked @${other} for something that needs your answer.`) && said.includes(`@${other} is not on your Home, so it was not asked and nothing was done.`), "the dock says so: who asked and whose answer was needed, by their accounts, that it is not on their Home, and that nothing was done", said);
            unrun(presses.length === 1 && presses[0].does === "refused-ok" && presses[0].says === "OK", `the bar has one press, "OK"`, presses);
        }
        await page.locator('#bar [data-do="refused-ok"]').click();
        await until(async () => ((await page.evaluate(() => window.__home.refused)) === null ? true : undefined), 8000);
        hold(!(await visible(page.locator("#bar"))) && (await page.evaluate(() => window.__home.refused)) === null, "OK: the note is gone");
        await framesOf(APP)[0].evaluate(() => window.parent.postMessage({ type: "CLIENT_PLUGIN_REQUEST", channel: "walk", action: "close" }, "*"));

        // ---- Back / Forward to an address that names an app that is not on the Home ----
        before = askedOf(other).length;
        await page.evaluate((to) => {
            history.pushState(null, "", to);
            history.pushState(null, "", "/");
        }, `/@${other}/back?x=1`);
        await page.evaluate(() => history.back());
        d = (await atLine(other)) ?? (await dock());
        unrun(d.stray === other && d.active === null && d.at === `/@${other}/back?x=1` && (await lead()).line === LINE(other), `Back to /@${other}/back?x=1: the dock's line about ${other}, at that address`, d);
        await page.evaluate(() => history.forward());
        await until(async () => ((await dock()).at === "/" && (await dock()).stray === null ? true : undefined), 15000);
        await page.evaluate(() => history.back());
        d = (await atLine(other)) ?? (await dock());
        unrun(d.stray === other && !d.frames.includes(other) && framesOf(other).length === 0 && askedOf(other).length === before, `Forward and Back again: the line again, no frame of ${other}, nothing asked of its host`, { d, asked: askedOf(other).slice(before, before + 3) });

        // ---- an app on the Home is open, and the person removes it on the home screen ----
        await toHome();
        await addByName(third);
        hold(await toFront(third), `${third} is added by its name and opened from the home screen: its frame is loaded`, await dock());
        await removeFromHome(third);
        d = await dock();
        unrun(!d.grid.apps.includes(third) && !d.frames.includes(third) && framesOf(third).length === 0, `the person removes ${third} on the home screen: it is off their list, and its frame is taken away (nothing of it goes on running)`, { apps: d.grid.apps, frames: d.frames, real: framesOf(third).map((f) => f.url()) });
        unrun(!d.open.includes(third) && d.active === null, "the desk keeps nothing of it, and the person is at the home screen", d);
        const afterRemove = askedOf(third).length;
        await fromOutside(`${HOME}/@${third}/again`);
        d = (await atLine(third)) ?? (await dock());
        unrun(d.stray === third && (await lead()).line === LINE(third) && framesOf(third).length === 0 && askedOf(third).length === afterRemove, `its address afterwards: the dock's line about ${third}, like any account that is not on their Home; no frame, nothing asked of its host`, d);

        // ---- the app is IN FRONT in this tab when it is removed in another tab ----
        // (At the line about it: added again by its name, and opened from the home screen.)
        await addByName(third);
        hold(await toFront(third), `${third} is added again and is in front, loaded`, await dock());
        const elsewhere = await context.newPage();
        await elsewhere.goto(`${HOME}/`);
        await elsewhere.waitForFunction(() => window.__home?.grid.read === true, null, { timeout: T });
        await removeFromHome(third, elsewhere);
        // (This tab reads the account's settings again, as coming back to the page does.)
        await page.evaluate(() => window.__home.syncSettings());
        d = await until(async () => {
            const now = await dock();
            return !now.grid.apps.includes(third) && now.stray === third ? now : undefined;
        }, 90000);
        unrun(!!d, `removed in ANOTHER tab while it is in front here: once this tab has read the account's settings again, ${third} is off its list and the dock's line stands where its page was`, await dock());
        d = await dock();
        unrun(!d.frames.includes(third) && framesOf(third).length === 0 && (await lead()).line === LINE(third), `its frame is taken away here, and the line says how it is added`, { frames: d.frames, real: framesOf(third).map((f) => f.url()) });
        await elsewhere.close();

        // ---- an app on the Home on a visit after the first: framed once the list has been read, at its place ----
        const PLACE3 = "/?q=3#v";
        await fromOutside(`${HOME}/@${APP}${PLACE3}`);
        d = await until(async () => {
            const now = await dock();
            return now.active === APP && framesOf(APP)[0] ? now : undefined;
        });
        hold(!!d && d.grid.read && d.stray === null, `on their Home, on a visit after the first: /@${APP}${PLACE3} opens the app once the account's list has been read`, await dock());
        hold((await page.evaluate((app) => document.querySelector(`#stage iframe[data-app="${app}"]`)?.getAttribute("src"), APP)) === `${originOf(APP)}${PLACE3}`, "at the place asked for");

        // ---- the account is signed out in ANOTHER tab while a name stands typed, and another account signs up there ----
        await toHome();
        await typeName(other);
        before = askedOf(other).length;
        const tab = await context.newPage();
        await passkeys(tab);
        await tab.goto(`${HOME}/`);
        await tab.waitForFunction((who) => window.__home?.account === who, name, { timeout: T });
        await tab.click("#me");
        await tab.locator('#panel-me [data-do="sign-out"]:visible').first().click({ timeout: T });
        const out = await until(async () => {
            const now = await dock();
            return now.account !== name ? now : undefined;
        }, 45000);
        hold(!!out, "signed out in another tab: the first tab follows without being loaded again", await dock());
        {
            const row = await rowOf();
            unrun(!row.shown && row.text === "" && row.line === "", `"${other}" stood typed under "Add an app" when the account left: the field is empty, no line stands, and the row is not shown to nobody`, row);
        }
        hold(framesOf(other).length === 0 && askedOf(other).length === before, `nothing of ${other} was loaded by it`);
        const name2 = `arr${rand()}`;
        await until(async () => (new URL(tab.url()).host === `home.${root}` && (await visible(tab.locator('#welcome button[data-do="sign-in"]'))) ? true : undefined), 30000);
        // (That sign-up ends in the vault's window; `tab` became the invite's page, which signUp closes.)
        await (await signUp(name2, tab)).tab.close();
        // (The first tab, at an address of the app the FIRST account added.)
        await fromOutside(`${HOME}/@${APP}/second?a=2`);
        d = (await atLine(APP)) ?? (await dock());
        unrun(d.account === name2 && d.stray === APP && (await lead()).line === LINE(APP) && !d.grid.apps.includes(APP), `the second account, at an address of ${APP} (which only the first account added): the dock's line about ${APP}`, d);
        unrun(framesOf(APP).length === 0 && !d.frames.includes(APP), `no frame of ${APP} for the second account: the list is each account's own`);

        // ---- the network cannot be asked which apps it starts an account with ----
        // (The second account never added or removed an app: its apps are the network's starting grid, asked of the chain
        // at each load. The walk cuts that one question in the browser.)
        {
            const cutStart = (route) => ((route.request().postData() ?? "").includes("a0: getAccount(") ? route.abort() : route.continue());
            await page.route(`${HOME}/**`, cutStart);
            await page.goto(`${HOME}/`);
            const cant = await until(async () => ((await page.evaluate(() => window.__home?.grid?.list)) === "unasked" ? true : undefined));
            unrun(!!cant, "the question for the starting grid is cut: after a few askings the dock holds that the network could not be asked", await page.evaluate(() => window.__home?.grid));
            if (!(await rowOf()).shown) console.log(`NOT WALKED: "Can't load your apps" beside the name field (this device kept no app to show, so the home screen's own place says it and the row is not shown)`);
            else {
                await typeName(other);
                let row = await rowOf();
                unrun(row.line === "Can't load your apps" && row.again && row.off, `a name typed while the apps could not be loaded: the line says "Can't load your apps", "Try again" stands beside it, and "Add" is not offered`, row);
                await page.unroute(`${HOME}/**`, cutStart);
                const had = (await dock()).grid.apps;
                await page.locator("#add-app-again").click({ timeout: T });
                await page.waitForFunction(() => window.__home.grid.read === true, null, { timeout: T }).catch(() => {});
                row = await rowOf();
                unrun(row.text === other && row.line === "" && !row.again && !row.off, `"Try again": the apps are asked for again and are known; the name typed stands, and "Add" is offered`, row);
                unrun(!(await dock()).grid.apps.includes(other) && JSON.stringify((await dock()).grid.apps.filter((app) => had.includes(app))) === JSON.stringify(had), `"Try again" added nothing`, { had, now: (await dock()).grid.apps });
            }
            await page.unroute(`${HOME}/**`, cutStart);
        }

        // ---- an account with no page: added by its name, opened, and taken off from the dock's note ----
        // (The person's own account: there is such an account, the producers do not speak for it, and it has no site.)
        await page.goto(`${HOME}/`);
        await page.waitForFunction(() => window.__home?.grid.read === true, null, { timeout: T });
        await addByName(name2);
        unrun((await rowOf()).line === `@${name2} is on your Home now.`, `the second account types its own name and "Add": it is on their Home`, await rowOf());
        await page.locator(`#track .slot[data-key="${name2}"] .launch`).click({ timeout: T });
        const noted = await until(async () => ((await visible(page.locator("#note-remove"))) ? true : undefined), 30000);
        {
            const note = await page.evaluate(() => {
                const all = document.getElementById("note");
                const again = all.querySelector('[data-do="slot-again"]');
                const remove = all.querySelector("#note-remove");
                return { said: all.querySelector("p")?.textContent ?? "", details: all.querySelector("#note-details summary")?.textContent ?? "", again: again?.textContent ?? "", againQuiet: again?.classList.contains("quiet") ?? null, remove: remove?.textContent ?? "", removeQuiet: remove?.classList.contains("quiet") ?? null, removeOff: remove?.disabled ?? null, why: !!all.querySelector("#note-remove-why") };
            });
            unrun(!!noted && note.said === `${name2} cannot open inside this page.` && note.details === "Details" && note.again === "Try again" && note.remove === "Remove from Home", `its icon pressed: no page comes up, and the dock's note says it cannot open inside this page, with "Details", "Try again" and "Remove from Home"`, note);
            unrun(note.againQuiet === false && note.removeQuiet === true && note.removeOff === false && !note.why, `"Try again" is the filled press; "Remove from Home" is offered, with no reason against it`, note);
        }
        await page.locator("#note-remove").click({ timeout: T });
        await until(async () => (!(await dock()).grid.apps.includes(name2) ? true : undefined));
        d = await dock();
        unrun(d.at === "/" && d.active === null && (await visible(page.locator("#desktop"))) && (await page.locator(`#track .slot[data-key="${name2}"]`).count()) === 0, `"Remove from Home": the tab is at "/", and the home screen is up without its icon`, d);
        unrun(!d.grid.apps.includes(name2) && !d.frames.includes(name2) && framesOf(name2).length === 0 && !((await page.evaluate(() => window.__home.settings.values?.apps)) ?? []).includes(name2), "it is off their list (their settings as this page has them), and no frame of it is left", { apps: d.grid.apps, frames: d.frames });
        await page.waitForFunction(() => window.__home.settings.unwritten === false, null, { timeout: T }).catch(() => {});
        await page.evaluate(() => history.back());
        d = (await atLine(name2)) ?? (await dock());
        unrun(d.stray === name2 && d.at.startsWith(`/@${name2}`) && (await lead()).line === LINE(name2) && framesOf(name2).length === 0, "Back: its address, with the dock's line for an account that is not on their Home; nothing framed", d);
    }

    // ---- an address the dock frames nothing for: two names no account has; the person's own account ----
    const strayAt = async (app) => {
        await fromOutside(`${HOME}/@${app}/x?y`);
        // (The line with something to read in it: a line that says it is asking again is not the answer.)
        return await atLine(app);
    };
    const hosted = async (app) => page.locator(`a[href^="${originOf(app)}"]`).count();
    let stray = await strayAt(never);
    hold(!!stray && stray.active === null, "a name of 13 characters that no account has: the dock's plain line", await dock());
    drawn = await lead();
    hold(drawn.line === `You were sent a link to "${never}", which is not an app on this network.` && drawn.presses.length === 0 && (await hosted(never)) === 0, "the line says it is not an app on this network: no press, and no link to a host that is not there", drawn);
    hold(page.frames().every((f) => f === page.mainFrame() || !f.url().includes(never)), "no frame of it");
    stray = await strayAt(nobody);
    drawn = await lead();
    hold(!!stray && drawn.line === `You were sent a link to "${nobody}", which is not an app on this network.` && drawn.presses.length === 0 && (await hosted(nobody)) === 0, "a shorter name no account has: the same plain line, no press, no link", drawn);
    // (An account there is, which is not on their Home: the person's own. The line says how it is added, and nothing leads to its host.)
    const mine = (await dock()).account;
    stray = await strayAt(mine);
    drawn = await lead();
    unrun(!!stray && drawn.line === LINE(mine) && drawn.presses.length === 0 && (await hosted(mine)) === 0, `the person's own account (@${mine}), which is not on their Home: the line that says how it is added, no press, and no link to its host`, drawn);
    unrun(page.frames().every((f) => f === page.mainFrame() || !f.url().startsWith(originOf(mine))), "no frame of it");

    hold(errors.length === 0, "no page raised an error", errors.slice(0, 3));
} catch (e) {
    hold(false, `the walk stopped: ${e.message.split("\n")[0]}`, page.url());
    if (shots) await page.screenshot({ path: `${shots}/arrive-stopped.png` }).catch(() => {});
}
console.log(`\n${passed} held, ${failed} broken`);
await browser.close();
process.exit(failed ? 1 : 0);
