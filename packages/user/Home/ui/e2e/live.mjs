// live.mjs: WHAT HOME SHOWS OF THE APP STORE AND OF THE NETWORK, AS A PERSON SEES IT, AND SEES IT CHANGE. The
// account's apps, the store's list and its featured apps are each the answer of ONE LIVE QUERY of the App Store's
// plugin (hooks-live.ts): Home asks once, the plugin answers again when the thing changes, and nothing is asked by
// a call (`my_apps`, `apps`, `featured`, `app`, `categories`; Contacts' `contact`) or read again on a clock.
//
//   1. a person signs up by the host's invitation and is in Home;
//   2. ONE APP'S PLUGIN CANNOT START (WALK_BLOCK: the App Store's host is refused from before the browser first asked
//      for it, so its plugin's file cannot be had): the place of the account's apps (there is nothing to show: the
//      home screen is not drawn, and the store's list is behind an icon of it) says "Can't reach the App Store" with
//      "Try again", AND THE REST OF HOME SHOWS (Home's own page, the bar,
//      the account's button and its menu): the page is not blank. The host is let through again, "Try again" is
//      pressed once, and the account's apps come.
//   3. Home's front page: the account's apps are the icons of its home screen, and BEHIND THE APP STORE'S ICON the
//      store's categories and list ARE WHAT THE STORE'S OWN SERVICE SAYS (asked by the walk, apart from the browser);
//      it all came by live queries: none of the old calls;
//   4. AN APP ADDED IN A SECOND TAB (the store's "Add" there) is one of the first tab's icons BY ITSELF, and
//      its row in the store's list says "Open": the first tab asked nothing and was not loaded again;
//   5. THE STORE'S LIST FOLLOWS A CATEGORY PRESS AND A SEARCH with no reload: each is the service's own list for
//      that category, for that search; by a live query each, and no call.
//
// "BY ITSELF": the walk waits on what is drawn, with a limit, and presses nothing meanwhile. THE DOCK'S REQUESTS ARE
// COUNTED WHERE THE SUPERVISOR'S FRAME HEARS THEM (every message of a `dock/<app>` channel from the dock's page).
//
// One engine and one size a run. Presses are made where the thing is drawn: one that is not in the window, or that
// something is drawn over, is a RED. WebKit is Playwright's WebKit with a software passkey: NOT Safari. Run on an
// lvh.me-shaped name, never *.localhost: to WebKit every *.localhost host is a site of its own, and the sign-up's
// last step (from the vault's window into Home) does not end there.
//
// FAULTS IT IS KNOWN TO CATCH, each planted in the package installed on the chain (2026-12-18, Chromium):
//   Home, the account's apps asked by the old call `my_apps` (hooks-live.ts `myApps`)                   -> 2
//   Home, a store that failed leaves the stage plain (main.ts `draw`: `storeFailed`, `storeSilent` false) -> 1
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [WALK_BROWSER=webkit] [VIEW=1280x800] [SHOTS=<dir>]
//   [PLAYWRIGHT_CORE=<dir>] [CHROME=<executable>]
//       node with-proxy.mjs live.mjs <https-port>
// ./with-proxy.mjs brings up the walks' proxy (./walk-proxy.mjs) for the run, stops it when the walk has ended, and
// sets what the walk reads of it:
//   WALK_BLOCK=<the file the proxy reads: the hosts it refuses, a line each; "*": all> and, WebKit:
//   WALK_PROXY=http://127.0.0.1:<port>; Chromium: WALK_RELAYS="*=<port>,appstore.<host>=<port>" (the proxy's relays)

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import path from "node:path";
import { createRequire } from "node:module";
import { atRest, press as pressByTheLibrary, reds } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../Supervisor/ui/e2e/first-contact.mjs";

const port = process.argv[2];
const lacking = ["PSIBASE_HOST", "PSIBASE_CA"].filter((name) => !process.env[name]);
if (!/^\d+$/.test(port ?? "") || lacking.length) {
    console.error(`not started: ${lacking.length ? `not set: ${lacking.join(", ")}` : "the first argument is the chain's https port"} (see the top of this file)`);
    process.exit(2);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const [W, Hh] = (process.env.VIEW ?? "1280x800").split("x").map(Number);
const VIEW = `${W}x${Hh}`;
const host = process.env.PSIBASE_HOST;
const ca = process.env.PSIBASE_CA;
const root = `${host}:${port}`;
const T = 60000;
/** How long a figure is waited for once what moves it is on the chain. */
const MOVES_IN = 30000;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const HOME = `https://home.${root}`;
const WALLET_APP = "tokens", STORE_APP = "appstore", CONTACTS_APP = "contacts";
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// (Free names: four characters or more, with a digit.)
const A = `la${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const tag = `[${ENGINE} ${VIEW}]`;
const BLOCK = process.env.WALK_BLOCK;
/** The one app whose host the walk refuses for a while: the App Store's (nothing of a sign-up asks its plugin). */
const ONE_HOST = `${STORE_APP}.${host}`;

let failed = 0, passed = 0;
// (The reds are kept in the walks' library's list, `reds`: what its press says of a panel's row is among this walk's.)
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const red = (what) => {
    reds.push(what);
    console.log(`     RED  ${what}`);
};
let page, context, browser, soft;
const finish = async () => {
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED; prompts of the passkey: ${soft?.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`).join(", ")}`);
    await browser?.close().catch(() => {});
    process.exit(failed || reds.length ? 1 : 0);
};
let shotN = 0;
const shot = async (name, p = page) => {
    if (shots) await p.screenshot({ path: `${shots}/live-${ENGINE}-${VIEW}-${String(++shotN).padStart(2, "0")}-${name}.png` }).catch(() => {});
};
/** A step: a FAIL ends the walk (what follows stands on it). */
const step = async (label, fn) => {
    try {
        const said = await fn();
        passed += 1;
        console.log(`ok   ${tag} ${label}${said ? ` — ${said}` : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${tag} ${label} — ${String(e?.message ?? e).slice(0, 3000)}`);
        let n = 0;
        if (shots) for (const p of context?.pages() ?? []) await p.screenshot({ path: `${shots}/live-fail-${ENGINE}-${VIEW}-${failed}-${n++}.png` }).catch(() => {});
        for (const p of context?.pages() ?? []) console.log(`     at ${p.url().slice(0, 200)}: "${words(await p.locator("body").innerText().catch(() => "")).slice(0, 500)}"`);
        await finish();
    }
};


// ------------------------------------------------------------------ the browser
// (THE WALK CAN TAKE THE NETWORK, OR ONE APP'S HOST, AWAY FROM THE BROWSER: a line in WALK_BLOCK. WebKit goes through
// the walks' proxy (./walk-proxy.mjs), which is told each name. Chromium uses no proxy (through one it asks for its
// maker's hosts): it is told the chain's names itself, as ports of this machine where the proxy's relays pass each
// connection to the node as it is, the one app's host by a port of its own (WALK_RELAYS), and no other name is any
// address.)
check(BLOCK, "WALK_BLOCK is not set");
fs.writeFileSync(BLOCK, "");
if (ENGINE === "webkit") {
    check(process.env.WALK_PROXY, "WALK_PROXY is not set");
    browser = await pw.webkit.launch({ headless: true });
    context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: W, height: Hh }, proxy: { server: process.env.WALK_PROXY } });
    await firstContact(context, "webkit");
} else {
    const relays = Object.fromEntries((process.env.WALK_RELAYS ?? "").split(",").filter(Boolean).map((one) => one.split("=")));
    check(relays["*"] && relays[`${STORE_APP}.${host}`], `WALK_RELAYS does not name a relay for every host ("*") and one for ${STORE_APP}.${host}: "${process.env.WALK_RELAYS ?? ""}"`);
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    const only = `--host-resolver-rules=MAP ${STORE_APP}.${host} 127.0.0.1:${relays[`${STORE_APP}.${host}`]}, MAP ${host} 127.0.0.1:${relays["*"]}, MAP *.${host} 127.0.0.1:${relays["*"]}, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`;
    // (The node's own certificate is pinned: the leaf the CA signed.)
    const key = execFileSync("openssl", ["x509", "-in", path.join(ca, `${host}.pem`), "-pubkey", "-noout"]);
    const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks", only] });
    context = await browser.newContext({ viewport: { width: W, height: Hh } });
}
soft = await softPasskeys(context, { prf: true });

// ------------------------------------------------------------------ what the dock asks of plugins, heard at the supervisor
// EVERY REQUEST OF A DOCK'S OWN CHANNEL (`dock/<app>`: Home's carry.ts), as the supervisor's frame is handed it by the
// dock's page: which app's plugin, what (`call` with its method, `live`, `live-stop`, …), and from which tab's dock.
// Nothing is changed or held: the frame's own listener hears the same message.
const heard = [];
await context.exposeBinding("__walkHeard", (source, m) => void heard.push({ ...m, tab: source.page }));
await context.addInitScript(() => {
    if (!window.location.hostname.startsWith("supervisor.") || window.parent === window) return;
    window.addEventListener(
        "message",
        (e) => {
            const m = e.data;
            if (e.source !== window.parent || !m || m.type !== "CLIENT_PLUGIN_REQUEST" || typeof m.channel !== "string" || !m.channel.startsWith("dock/")) return;
            window.__walkHeard?.({ app: m.channel.slice(5), action: String(m.action), method: typeof m.method === "string" ? m.method : null });
        },
        true,
    );
});
/** The calls the dock made for these before they were live queries: none is made now, by any tab, ever. (`add` stays a call.) */
const OLD_CALLS = { [STORE_APP]: new Set(["my_apps", "apps", "featured", "app", "categories"]), [CONTACTS_APP]: new Set(["contact"]), [WALLET_APP]: new Set(["token", "balances"]) };
const oldCalls = (from = 0) => heard.slice(from).filter((m) => m.action === "call" && OLD_CALLS[m.app]?.has(m.method));
const noOldCalls = () => check(oldCalls().length === 0, `the dock made the old calls: ${said(oldCalls())}`);
/** What a tab's dock asked of an app's plugin from the `from`-th request heard: its calls and the live queries it opened. */
const askedOf = (app, tab, from = 0) => heard.slice(from).filter((m) => m.tab === tab && m.app === app && (m.action === "live" || m.action === "call"));
/** The live queries a tab's dock opened of an app's plugin, from the `from`-th request heard. */
const opened = (app, tab, from = 0) => heard.slice(from).filter((m) => m.tab === tab && m.app === app && m.action === "live").length;
/**
 * How many live queries of an app's plugin a tab's dock has OPEN, of those it opened from the `from`-th request heard:
 * each `live` is one more, each `live-stop` one fewer, and a channel that is closed has none (the account changed).
 */
const openNow = (app, tab, from = 0) =>
    heard
        .slice(from)
        .filter((m) => m.tab === tab && m.app === app)
        .reduce((n, m) => (m.action === "live" ? n + 1 : m.action === "live-stop" ? Math.max(0, n - 1) : m.action === "close" ? 0 : n), 0);
const said = (list) => list.map((m) => `${m.action} ${m.app}${m.method ? `.${m.method}` : ""}`).join(", ") || "none";

/** The window that was opened last (the vault's, in a sign-up). */
let lastOpened;
context.on("page", (p) => void (lastOpened = p));
page = await context.newPage();

// ------------------------------------------------------------------ looking, then pressing where it is drawn
const inWindow = (box, vp) => !!box && box.y >= 0 && box.y + box.height <= vp.height && box.x >= 0 && box.x + box.width <= vp.width;
// (WHERE A THING COMES TO REST, `atRest`, is the walks' library's (MultiAuth ui/e2e/press.mjs): a menu that slides in
// is drawn at its closed place for its first frames, and two looks that agree there are not rest.)
/**
 * A ROW OF ONE OF HOME'S PANELS is pressed by the library's own press: once its panel is at rest, where the row is
 * drawn then, and a row the dock drew anew under the look is found again. What it says as a RED is among this walk's.
 */
const pressRow = (p, selector, what) => pressByTheLibrary({ tag, presses: 0 }, p, p, selector, what);
/** `at`: "end" presses near the right end (the account's button: its left part, in a role, is the way back out of the role). */
const press = async (p, selector, what, at) => {
    const loc = typeof selector === "string" ? p.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || "(no words)";
    const vp = p.viewportSize();
    let box = await atRest(p, loc);
    if (!inWindow(box, vp)) {
        red(`NOT IN THE WINDOW without scrolling: ${what}: "${label}" — ${VIEW}: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await loc.boundingBox();
    }
    check(box, `${what}: "${label}" is not drawn`);
    const x = at === "end" ? box.x + box.width - 12 : box.x + box.width / 2, y = box.y + box.height / 2;
    // (WHAT IS AT THAT POINT: the thing, or something of it. The dock puts a panel's rows anew when what they say
    // changes (an answer came; never under a press, press-hold.ts): a row put anew in the instant it was looked at is
    // not in the page any more, and the row that is there now is asked about, AT THE SAME POINT: one that moved is
    // still a red.)
    const there = () => loc.evaluate((el, [x, y]) => {
        if (!el.isConnected) return "anew";
        const at = document.elementFromPoint(x, y);
        return !!at && (el === at || el.contains(at) || at.contains(el));
    }, [x, y]).catch(() => false);
    let seen = await there();
    for (let again = 0; seen === "anew" && again < 3; again++) seen = await there();
    if (seen !== true) red(`SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}"`);
    await p.mouse.click(x, y);
    return label;
};
/** A thing that is only looked at: it is drawn, with a size, inside the window. Its box. */
const inView = async (p, selector, what) => {
    const loc = p.locator(selector).first();
    check(await loc.isVisible().catch(() => false), `${what} is not drawn`);
    const box = await atRest(p, loc);
    check(box && box.width > 0 && box.height > 0, `${what} has no size`);
    check(inWindow(box, p.viewportSize()), `${what} is not in the window: at x ${Math.round(box.x)}, y ${Math.round(box.y)}, ${Math.round(box.width)}x${Math.round(box.height)}`);
    return box;
};
/**
 * A press in an app's page, in its frame under the dock: where the thing is drawn in the window, with nothing of the
 * dock drawn over the frame there and nothing of the app's own page drawn over the thing.
 */
const pressIn = async (frame, selector, what) => {
    const loc = frame.locator(selector).first();
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || (await loc.getAttribute("aria-label").catch(() => "")) || "(no words)";
    let box = await atRest(page, loc);
    if (!inWindow(box, page.viewportSize())) {
        red(`NOT IN THE WINDOW without scrolling: ${what}: "${label}" — ${VIEW}: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${page.viewportSize().height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await loc.boundingBox();
    }
    check(box, `${what}: "${label}" is not drawn`);
    const x = box.x + box.width / 2, y = box.y + box.height / 2;
    const frameThere = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.tagName === "IFRAME", [x, y]);
    const onTop = await loc.evaluate((el) => {
        const r = el.getBoundingClientRect();
        const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
        return !!at && (el === at || el.contains(at) || at.contains(el));
    }).catch(() => false);
    if (!frameThere || !onTop) red(`SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}"`);
    await page.mouse.click(x, y);
    return label;
};
const hostOf = (p) => {
    try {
        return new URL(p.url()).host;
    } catch {
        return "";
    }
};
const homeState = (p = page) => p.evaluate(() => ({ account: window.__home?.account ?? null, active: window.__home?.active ?? null, known: window.__home?.welcomeKnown ?? null })).catch(() => ({}));
const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    let last;
    for (;;) {
        const got = await fn().catch((e) => void (last = e?.message));
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s${last ? ` (${String(last).slice(0, 200)})` : ""}`);
        await new Promise((next) => setTimeout(next, 100));
    }
};
const openMe = async () => {
    if (!(await page.locator("#panel-me.open").isVisible().catch(() => false))) await press(page, "#me", "the bar's account button", "end");
    await page.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
};

/**
 * A NEW ACCOUNT BY THE HOST'S INVITATION, from Home in `tab`: `toSignIn` presses Home's way to the sign-in page
 * (nobody signed in: Home's own call; somebody: the menu's "Log in to another account"), then the sign-in page's way
 * to a new account (its first page for a browser that knows nobody; the chooser's "New account" for one that does),
 * the sign-up service, the invite's page where the name is chosen, and the vault's window, to its end: Home as the
 * new account. The page that is Home as `name` (`not`: a tab that is not it, whoever it comes to be).
 */
const signUp = async (tab, name, toSignIn, not, arrived) => {
    lastOpened = undefined;
    await toSignIn();
    await tab.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    const first = tab.locator("#view-welcome:not([hidden]) #start-providers button").first();
    const known = tab.locator('#acct-list button[data-signup="provider"]').first();
    await until("the sign-in page's way to a new account", async () => (await first.isVisible()) || (await known.isVisible()));
    if (await first.isVisible()) await press(tab, first, "the sign-in page, New here?");
    else await press(tab, known, "the sign-in page's list of accounts, a new account");
    await tab.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
    await press(tab, "#providers button >> nth=0", "the sign-up service's page");
    await tab.waitForURL((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/"), { timeout: T });
    await tab.locator("form #handle:not([disabled])").waitFor({ state: "visible", timeout: T });
    const field = await tab.locator("form #handle").first().boundingBox();
    await tab.mouse.click(field.x + field.width / 2, field.y + field.height / 2);
    await tab.keyboard.type(name, { delay: 15 });
    await tab.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), name, { timeout: T });
    await press(tab, 'form button[type="submit"]', "the invite's page");
    // (The vault's window, to its end: Home as the new account, with the welcome's first page in front or none to come.)
    let home, acted = "", decidedAt = 0;
    for (const end = Date.now() + 150000; !home; ) {
        check(Date.now() < end, `did not end in Home as ${name} in 150 s`);
        for (const p of context.pages()) {
            if (p.isClosed() || p === not || hostOf(p) !== `home.${root}`) continue;
            const st = await homeState(p);
            if (st.account !== name) continue;
            // (`arrived`: the walk's own word for "in Home", where the welcome cannot be decided: the store is out of reach.)
            if (arrived) {
                if (await arrived(p)) home = p;
                continue;
            }
            if (st.known === "decided") decidedAt ||= Date.now();
            if (st.active || (decidedAt && Date.now() - decidedAt > 15000)) home = p;
        }
        const v = lastOpened && !lastOpened.isClosed() ? lastOpened : undefined;
        if (!home && v && hostOf(v) === `vault.${root}`) {
            const title = words(await v.locator("#title").innerText().catch(() => ""));
            if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                const label = words(await v.locator("#act").innerText().catch(() => ""));
                if (`${title}/${label}` !== acted) {
                    acted = `${title}/${label}`;
                    await press(v, "#act", `the vault's window, "${title}"`);
                }
            } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(v, "#fb-kept", "the vault's window: the passkey is kept");
        }
        if (!home) await tab.waitForTimeout(100);
    }
    if (tab !== home) await tab.close().catch(() => {});
    lastOpened = undefined;
    return home;
};

// ------------------------------------------------------------------ what the store's own service says, asked apart from the browser
/** A query of the App Store's service, by the walk itself (straight to the node, as the chain's CA vouches for it): what the store says to anybody. */
const storeSays = (query) =>
    new Promise((resolve, reject) => {
        const asking = https.request({ method: "POST", host: "127.0.0.1", port: Number(port), servername: `${STORE_APP}.${host}`, path: "/graphql", ca: fs.readFileSync(path.join(ca, "ca.pem")), headers: { Host: `${STORE_APP}.${root}`, "Content-Type": "application/graphql" } }, (reply) => {
            let text = "";
            reply.on("data", (chunk) => (text += chunk));
            reply.on("end", () => {
                try {
                    const said = JSON.parse(text);
                    if (!said.data || said.errors) throw new Error("no data");
                    resolve(said.data);
                } catch {
                    reject(new Error(`the store's service answered ${reply.statusCode}: ${text.slice(0, 200)}`));
                }
            });
        });
        asking.on("error", (e) => reject(new Error(`the store's service could not be asked: ${e.message}`)));
        asking.end(query);
    });
/** The accounts of the store's list as its service says it: all, of one category, or for a search (Home asks for the first 24). */
const listSays = async ({ category = "", search = "" } = {}) => (await storeSays(`{ apps(first: 24, category: ${JSON.stringify(category)}, search: ${JSON.stringify(search)}) { edges { node { account } } } }`)).apps.edges.map((edge) => edge.node.account);

/** HOME'S FRONT PAGE AS IT IS DRAWN NOW: the account's apps, the store's categories (and the one chosen), its featured apps and its list, every reason shown in a value's place, and the notice dot of the account's button. */
const front = (p = page) =>
    p.evaluate(() => {
        const text = (node) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
        const seen = (node) => !!node && node.getClientRects().length > 0;
        const all = (selector, attr) => [...document.querySelectorAll(selector)].filter(seen).map((node) => (attr ? node.getAttribute(attr) : text(node)));
        return {
            account: window.__home?.account ?? null,
            shown: seen(document.getElementById("desktop")),
            // (The account's apps: the icons of the home screen, launcher.tsx. Drawn, or behind the store's list where that is up. Not the way to the store, and not a folder.)
            mine:
                seen(document.getElementById("desktop")) && (!document.getElementById("launcher-root").hidden || !document.getElementById("store-screen").hidden)
                    ? [...document.querySelectorAll("#track .slot")].map((slot) => slot.dataset.key).filter((key) => !key.includes(":") && key !== "appstore")
                    : [],
            // (The store's list is up: the screen behind the store's icon.)
            store: seen(document.getElementById("store-screen")),
            cats: all("#store-cats [data-cat]", "data-cat"),
            on: document.querySelector("#store-cats .chip.on")?.getAttribute("data-cat") ?? null,
            featured: all("#store-featured [data-store-app]", "data-store-app"),
            list: all("#store-list [data-store-app]", "data-store-app"),
            opens: all("#store a.app-open[data-open]", "data-open"),
            said: all("#store-said"),
            // (Each reason shown in a value's place, as its two parts: the reason, and what its press says.)
            cant: [...document.querySelectorAll(".item.cant")].filter(seen).map((node) => `${text(node.querySelector(".why"))} | ${text(node.querySelector(".again"))}`),
            dot: all("#me .dot.notice").length,
            title: document.getElementById("me")?.title ?? null,
            doc: (window.__walkDoc ??= `${performance.timeOrigin}/${Math.random()}`),
        };
    });
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
/** Home's own page in front, by the bar where an app is in front: the network's button, then its own first row. */
const toFront = async (p = page) => {
    if (!(await p.locator("#desktop:not([hidden])").isVisible().catch(() => false))) {
        await press(p, "#net", "the bar's network button");
        await p.locator("#panel-net.open").waitFor({ state: "visible", timeout: T });
        await pressRow(p, p.locator('#panel-net.open [data-do="desktop"]:visible').first(), "the network's menu, Home's own page");
    }
    await p.locator("#desktop:not([hidden])").waitFor({ state: "visible", timeout: T });
    await p.waitForFunction(() => window.__home?.store?.read === true, null, { timeout: T });
};
/** The store's list, the screen behind the App Store's icon on Home's home screen: up, by a press on that icon where it is not. */
const toStore = async (p = page) => {
    await toFront(p);
    if (!(await p.locator("#store-screen:not([hidden])").isVisible().catch(() => false))) await press(p, '#track .slot[data-key="appstore"] .launch', "the home screen, the App Store's icon");
    await p.locator("#store-screen:not([hidden])").waitFor({ state: "visible", timeout: T });
};
/** A thing of Home's front page that may be below the window's edge is brought into it as a person does (the page is scrolled), then pressed where it is drawn. */
const pressOnFront = async (p, loc, what) => {
    await loc.waitFor({ state: "visible", timeout: T });
    if (!inWindow(await loc.boundingBox(), p.viewportSize())) await loc.scrollIntoViewIfNeeded();
    return press(p, loc, what);
};
/** What the dock's page said where somebody looking can read it (its console), kept for the reasons it gives. */
const consoleSaid = [];
context.on("console", (line) => void (/^(dock|home):/.test(line.text()) && consoleSaid.push(line.text().slice(0, 300))));

// ------------------------------------------------------------------ 1: a new person
await step(`1. ${A} signs up by the host's invitation with the App Store's host refused from the start, and is in Home`, async () => {
    fs.writeFileSync(BLOCK, `${ONE_HOST}\n`);
    await page.goto(`${HOME}/`);
    const first = page;
    // (In Home: as the account, with Home's own page drawn. The welcome is not decided while the store cannot say the account's apps.)
    page = await signUp(first, A, () => press(first, first.getByText("Sign in", { exact: true }).first(), "Home, signed out"), undefined, (p) => front(p).then((now) => now.shown, () => false));
    return `in Home as ${A}`;
});

// ------------------------------------------------------------------ 2: one app's plugin cannot start
await step("2. ONE APP'S PLUGIN CANNOT START (the App Store's host is refused from before the browser first asked for it): the place of the account's apps says \"Can't reach the App Store\" with \"Try again\", and THE REST OF HOME SHOWS (its own page, the bar, the account's menu); let through again, one press brings the account's apps", async () => {
    // THE PAGE IS NOT BLANK: Home's own page, with the store's reason in the place of the account's apps. (Nothing is known of them, so no home screen is drawn; the store's list is the screen behind an icon of it, and is not reached.)
    const f = await until("\"Can't reach the App Store\" with \"Try again\" in the place of the account's apps", async () => {
        const now = await front();
        return now.shown && now.cant.length === 1 && now.cant.every((says) => says === "Can't reach the App Store | Try again") ? now : undefined;
    }, MOVES_IN).catch(async (e) => {
        throw new Error(`${e.message}; drawn: ${JSON.stringify(await front())}; the dock said: ${JSON.stringify(consoleSaid.slice(-6))}`);
    });
    check(f.mine.length === 0 && f.list.length === 0 && !f.store && !(await page.locator("#launcher-root").isVisible()), `apps are shown with the store out of reach: ${JSON.stringify({ mine: f.mine, list: f.list, store: f.store })}`);
    await inView(page, "#tiles .item.cant", "the reason in the place of the account's apps");
    await inView(page, "#tiles .item.cant .dot.notice", "the notice dot in the place of the account's apps");
    // THE REST OF HOME: the bar, with the network's button and the account's own, which says who is signed in; its menu opens.
    await inView(page, "#net", "the bar's network button");
    await inView(page, "#me", "the bar's account button");
    check(f.title === `Signed in as ${A}` && f.dot === 0, `the account's button says "${f.title}" with ${f.dot} notice dot(s): no row of its menu failed`);
    await openMe();
    await inView(page, "#panel-me.open #me-who", "the account's menu, who is signed in");
    await shot("cannot-start");
    await press(page, "#me", "the bar's account button", "end");
    await page.locator("#panel-me.open").waitFor({ state: "hidden", timeout: T });
    const why = consoleSaid.filter((line) => line.includes("the app store")).at(-1) ?? "(the dock's console said nothing of the store)";
    // LET THROUGH AGAIN, and the one press, in the place of the account's apps.
    fs.writeFileSync(BLOCK, "");
    const pressed = heard.length;
    await press(page, "#tiles .item.cant", "the place of the account's apps: Try again");
    const list = await listSays();
    // (The store's word also decides the welcome: its page may come to the front. Then the dock holds the apps, and step 3 looks at Home's own page.)
    const got = await until("the account's apps, after the one press, and no reason left", async () => {
        const [now, store] = [await front(), await page.evaluate(() => window.__home?.store ?? null)];
        return store?.read === true && store.apps.length > 0 && now.cant.length === 0 && (!now.shown || now.mine.length > 0) ? { ...now, mine: store.apps } : undefined;
    }, MOVES_IN).catch(async (e) => {
        throw new Error(`${e.message}; drawn: ${JSON.stringify(await front())}; the dock said: ${JSON.stringify(consoleSaid.slice(-4))}`);
    });
    const asked = askedOf(STORE_APP, page, pressed);
    check(asked.length > 0 && asked.every((m) => m.action === "live"), `after the press the dock asked the store: ${said(asked)}; live queries only were expected`);
    noOldCalls();
    await shot("try-again");
    return `"Can't reach the App Store" + "Try again" in the place of the account's apps, the bar and the account's menu shown, no dot on the account's button (${why}); after one press: ${got.mine.length} of the account's apps (the store's service lists ${list.length}); the dock asked the store: ${said(asked)}`;
});

// ------------------------------------------------------------------ 3: the front page is the store's own word, by live queries
let all;
await step("3. Home's front page (by the bar, where the welcome's page came to the front): the account's apps are the icons of its home screen; behind the App Store's icon the store's categories and list are what the store's own service says; by live queries, and none of the old calls", async () => {
    await toFront();
    // (Where the welcome's page was in front, Home's own page came to the front this moment: its icons stand once
    // the screen has its size, a frame later. Waited for as a press waits for what it presses, then looked at.)
    await page.locator("#track .slot .launch").first().waitFor({ state: "visible", timeout: T });
    await inView(page, "#track .slot .launch", "the first of the account's apps, an icon of the home screen");
    await toStore();
    const says = await storeSays("{ categories featured { account } }");
    all = await listSays();
    check(all.length > 1, `the store's service lists ${all.length} app(s): the walk needs more than one`);
    const f = await until("the store's list and categories behind the App Store's icon, as the service says them", async () => {
        const now = await front();
        return same(now.list, all.filter((account) => !now.featured.includes(account))) && same(now.cats, ["", ...says.categories]) ? now : undefined;
    }, MOVES_IN).catch(async (e) => {
        throw new Error(`${e.message}; drawn: ${JSON.stringify(await front())}; the service: ${JSON.stringify({ all, categories: says.categories })}`);
    });
    check(same(f.featured, says.featured.map((card) => card.account)), `the featured apps drawn are ${JSON.stringify(f.featured)}; the service says ${JSON.stringify(says.featured)}`);
    check(f.mine.length > 0, "no app of the account's is an icon of the home screen");
    check(f.cant.length === 0 && f.dot === 0, `a reason is shown with nothing wrong: ${JSON.stringify(f.cant)}, ${f.dot} notice dot(s) on the account's button`);
    // (The account's apps, the list and the featured apps: three queries stay open. The categories' is let go of at its answer.)
    const open = openNow(STORE_APP, page);
    check(open === 3, `the dock has ${open} live queries of ${STORE_APP} open: 3 were expected (heard: ${said(heard.filter((m) => m.tab === page && m.app === STORE_APP))})`);
    const calls = heard.filter((m) => m.tab === page && m.app === STORE_APP && m.action === "call");
    check(calls.length === 0, `the dock asked the store by a call: ${said(calls)}`);
    noOldCalls();
    await shot("front");
    return `${f.mine.length} of the account's apps, ${f.list.length} in the store's list, ${says.categories.length} categories; 3 live queries of ${STORE_APP} open, no call`;
});

// ------------------------------------------------------------------ 4: an app added in a second tab
let added;
await step(`4. ${A} adds an app in a SECOND TAB (the store's "Add", behind the App Store's icon there): it is one of the FIRST tab's icons by itself, and its row in the store's list says Open`, async () => {
    const before = await front();
    const second = await context.newPage();
    await second.goto(`${HOME}/`);
    await second.waitForFunction((who) => window.__home?.account === who, A, { timeout: T });
    await toStore(second);
    const adds = second.locator("#store-screen [data-add]:visible");
    await adds.first().waitFor({ state: "visible", timeout: T });
    let pick;
    for (let i = 0; i < (await adds.count()) && !pick; i++) if (inWindow(await adds.nth(i).boundingBox(), second.viewportSize())) pick = adds.nth(i);
    pick ??= adds.first();
    added = await pick.getAttribute("data-add");
    check(!before.mine.includes(added), `${added} is one of the account's apps already`);
    const from = heard.length;
    await pressOnFront(second, pick, `the second tab: the store's list behind the App Store's icon, ${added}`);
    // (THE FIRST TAB: nothing is pressed in it.)
    const f = await until(`${added} among the first tab's icons, by itself, and "Open" in its row of the store's list`, async () => {
        const now = await front();
        return now.mine.includes(added) && now.opens.includes(added) ? now : undefined;
    }, MOVES_IN).catch(async (e) => {
        throw new Error(`${e.message}; the first tab draws ${JSON.stringify(await front())}; the second ${JSON.stringify(await front(second))}`);
    });
    check(f.doc === before.doc, "the first tab was loaded again");
    check(same(f.mine.filter((app) => app !== added), before.mine), `the first tab's other apps changed: ${JSON.stringify(before.mine)} then ${JSON.stringify(f.mine)}`);
    const again = askedOf(STORE_APP, page, from);
    check(again.length === 0, `the first tab's dock asked the store again meanwhile: ${said(again)}`);
    // (The tab the press was in shows it too, having asked nothing but the adding itself.)
    await until(`${added} among the second tab's icons`, async () => (await front(second)).mine.includes(added), MOVES_IN);
    const there = askedOf(STORE_APP, second, from);
    check(there.length === 1 && there[0].action === "call" && there[0].method === "add", `the second tab's dock asked the store: ${said(there)}; only the adding was expected`);
    noOldCalls();
    await shot("added");
    await second.close();
    return `${added}: in the first tab by itself (it asked nothing: same document), the second tab asked only \`add\``;
});

// ------------------------------------------------------------------ 5: a category, a search
await step("5. the store's list follows a category press and a search with no reload: each is the service's own list, by a live query, no call", async () => {
    const before = await front();
    const cards = (await storeSays("{ categories apps(first: 24, category: \"\", search: \"\") { edges { node { account name category } } } }"));
    const of = (category) => cards.apps.edges.filter((edge) => edge.node.category === category).length;
    // (A category that has some of the apps and not all, so that the list is seen to change.)
    const category = cards.categories.find((c) => of(c) > 1 && of(c) < all.length) ?? cards.categories.find((c) => of(c) > 0 && of(c) < all.length);
    check(category, `no category of the store has some of its apps and not all: ${JSON.stringify(cards.categories.map((c) => [c, of(c)]))}`);
    const wanted = await listSays({ category });
    let from = heard.length;
    const chip = await pressOnFront(page, page.locator(`#store-cats [data-cat="${category}"]`), `the store's category ${category}`);
    const inCat = await until(`the store's list of ${category}, as the service says it`, async () => {
        const now = await front();
        return now.on === category && same(now.list, wanted) ? now : undefined;
    }, MOVES_IN).catch(async (e) => {
        throw new Error(`${e.message}; drawn: ${JSON.stringify((await front()).list)} (chosen: ${(await front()).on}); the service: ${JSON.stringify(wanted)}`);
    });
    check(inCat.doc === before.doc, "the page was loaded again");
    let asked = askedOf(STORE_APP, page, from);
    check(asked.length === 1 && asked[0].action === "live", `for the category the dock asked the store: ${said(asked)}; one live query was expected`);
    await shot("category");
    // Back to all, by the first chip.
    await pressOnFront(page, page.locator('#store-cats [data-cat=""]'), "the store's category All");
    await until("the whole list again", async () => same((await front()).list, all.filter((account) => !before.featured.includes(account))), MOVES_IN);
    // A SEARCH: the first letters of an app's name that some of the apps begin with and not all.
    let search, found;
    for (const edge of cards.apps.edges) {
        const start = edge.node.name.toLowerCase().slice(0, 3);
        if (!/^[a-z]{3}$/.test(start)) continue;
        const list = await listSays({ search: start });
        if (list.length > 0 && list.length < all.length) [search, found] = [start, list];
        if (search) break;
    }
    check(search, "no app's name gives a search that finds some of the apps and not all");
    from = heard.length;
    const field = page.locator("#store-find");
    if (!inWindow(await field.boundingBox(), page.viewportSize())) await field.scrollIntoViewIfNeeded();
    await press(page, field, "the search field of the store's list");
    await page.keyboard.type(search, { delay: 30 });
    const sought = await until(`the store's list for "${search}", as the service says it`, async () => {
        const now = await front();
        return same([...now.featured, ...now.list], found) ? now : undefined;
    }, MOVES_IN).catch(async (e) => {
        throw new Error(`${e.message}; drawn: ${JSON.stringify((await front()).list)}; the service: ${JSON.stringify(found)}`);
    });
    check(sought.doc === before.doc, "the page was loaded again");
    asked = askedOf(STORE_APP, page, from);
    check(asked.length >= 1 && asked.every((m) => m.action === "live"), `for the search the dock asked the store: ${said(asked)}; live queries only were expected`);
    await shot("search");
    // (The field is emptied as a person does, and the whole list is back.)
    for (let i = 0; i < search.length; i++) await page.keyboard.press("Backspace");
    await until("the whole list again, the search emptied", async () => {
        const now = await front();
        return same(now.list, all.filter((account) => !now.featured.includes(account))) && same(now.mine, before.mine);
    }, MOVES_IN);
    noOldCalls();
    return `"${chip}": ${wanted.length} of ${all.length} apps; "${search}": ${found.length}; one live query for the category, ${asked.length} for the search, no call, same document`;
});

noOldCalls();
await finish();
