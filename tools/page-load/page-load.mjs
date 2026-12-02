#!/usr/bin/env node
// Page-load baseline for gofractally/psibase#2315 ("every page loads in 2 s").
//
// Signs in once (virtual authenticator, PRF on), then loads every page in
// PAGES cold and warm, N times each, and reports the time from the start of
// navigation to the page's first content that came from the chain, to Largest
// Contentful Paint and to network idle, with request count, bytes and the
// number of sequential request waves. See README.md beside this file.
//
//   node page-load.mjs --target https://psibase.localhost:8553 --commit <node commit>
//
import { chromium } from "playwright-core";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import https from "node:https";
import tls from "node:tls";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

// ---------------------------------------------------------------- options
const HERE = path.dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const opt = (name, fallback) => {
    const i = args.indexOf("--" + name);
    return i < 0 ? fallback : args[i + 1];
};
const flag = (name) => args.includes("--" + name);
if (flag("help")) {
    console.log(fs.readFileSync(path.join(HERE, "README.md"), "utf8"));
    process.exit(0);
}
// The chain is named by whoever runs this: there is no default target.
if (!opt("target", "")) {
    console.error("usage: --target https://psibase.localhost:<port> is required (there is no default)");
    process.exit(2);
}
const target = new URL(opt("target", ""));
const ROOT = target.host; // host[:port]; apps live at <app>.<ROOT>
const LOCAL = /(^|\.)localhost$/.test(target.hostname) || target.hostname === "127.0.0.1";
const REPEATS = Number(opt("repeats", LOCAL ? 5 : 3));
const PROFILES = opt("profile", "desktop").split(",").flatMap((p) => (p === "both" ? ["desktop", "mobile"] : [p]));
// The fixed delay is a property of the *desktop* reference profile on a local
// node. A remote target has its own latency, so nothing is added there.
const DELAY = Number(opt("delay", LOCAL ? 150 : 0));
const DELAY_METHOD = opt("delay-method", "proxy"); // proxy | route
const ONLY = opt("pages", "")
    .split(",")
    .filter(Boolean);
const OUT = opt("out", path.join(HERE, "results"));
const NODE_COMMIT = opt("commit", "unknown");
const ACCOUNT = opt("account", undefined);
const KEY_FILE = opt("key-file", undefined);
const HOME_APP = opt("home-app", LOCAL ? "network" : undefined);
const TIMEOUT = Number(opt("timeout", 90)) * 1000;
const NOTE = opt("note", ""); // anything about this run that the reader of the table must know
const TLS_CERT = opt("tls-cert", path.join(os.homedir(), ".psibase-dev-ca/psibase.localhost.pem"));
const TLS_KEY = opt("tls-key", path.join(os.homedir(), ".psibase-dev-ca/psibase.localhost.key"));
// What a COLD context holds of the supervisor's prepared-plugin cache (IndexedDB
// `psibase-plugin-cache` on the supervisor's origin: the parsed interface and the
// transpiled modules of every plugin, keyed by the hash of its bytes):
//   seeded - whatever sign-in left there (what this script has always done), or
//   empty  - nothing, as on a device that has never run a plugin.
const PREPARED = opt("prepared", "seeded");
const SHOTS = opt("shots", ""); // a directory: a screenshot of each page's first cold load, to check the marker by eye
const WARM_GAP = Number(opt("warm-gap", 6000)); // ms between the end of a cold load and its warm load (see where it is used)
const MAX_LOAD = Number(opt("max-load", 3)); // 1-minute load average above which a batch waits (up to 5 minutes)
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const WAVE_GAP = 60; // ms between request starts that begins a new wave (as profile-waves.mjs)
const IDLE_QUIET = 500; // ms with nothing in flight that counts as network idle
const IDLE_CAP = 15000; // ms after the content marker to wait for idle before giving up

// ---------------------------------------------------------------- profiles
// desktop: a desktop viewport, no CPU throttling, and a fixed delay added to
//   every request that reaches the network (the measure #2315 calls repeatable).
// mobile: "Slow 4G" as Lighthouse 13.6 / Chrome DevTools define it
//   (devtools-frontend front_end/models/trace/lantern/simulation/Constants.ts,
//   mobileSlow4G, read 2026-11-28): RTT 150 ms and 1.6 Mbit/s, which applied at
//   the request level are 150 x 3.75 = 562.5 ms per request, 1.6 x 1024 x 0.9 =
//   1474.56 kbit/s down, 750 x 0.9 = 675 kbit/s up; CPU slowed 4x; the screen
//   Lighthouse emulates for mobile (412 x 823 at 1.75, lighthouse
//   core/config/constants.js). No proxy delay is added on top: the 562.5 ms is
//   the per-request latency.
const PROFILE = {
    desktop: {
        label: DELAY > 0 ? `desktop, +${DELAY} ms per request (${DELAY_METHOD}), no CPU throttle` : "desktop, the line as it is (no delay added), no CPU throttle",
        context: { viewport: { width: 1280, height: 1000 } },
        delay: DELAY,
        cpu: 1,
        net: null,
    },
    mobile: {
        label: "mid-tier mobile: Slow 4G (562.5 ms per request, 1474.56 kbit/s down, 675 kbit/s up), CPU 4x, 412x823",
        context: {
            viewport: { width: 412, height: 823 },
            deviceScaleFactor: 1.75,
            isMobile: true,
            hasTouch: true,
            userAgent:
                "Mozilla/5.0 (Linux; Android 11; moto g power (2022)) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Mobile Safari/537.36",
        },
        delay: 0,
        cpu: 4,
        net: { offline: false, latency: 562.5, downloadThroughput: (1474.56 * 1024) / 8, uploadThroughput: (675 * 1024) / 8 },
    },
};

// ---------------------------------------------------------------- pages
// One row per page. `app` is the subdomain; `home` stands for the network's
// home app (HOME_APP: "network" on a local chain).
//
// `marker` is the condition that is true only once the page's first content
// that came from the chain is on screen. It is checked inside the page on
// every DOM change (see inPage below): `selector` must exist (and be visible /
// enabled when asked), its text must match `text`, and `absent` must not match
// the page's text. No app is modified; each marker is something the app
// already renders only after a query has answered. Each accepts both the empty
// and the populated state, so the same table works on a fresh chain and a busy
// one. Where a page has nothing from the chain, `marker` is null and the
// primary number is LCP.
const PAGES = [
    {
        id: "sign-in",
        title: "Sign-in page",
        signedIn: false,
        app: "supervisor",
        path: () => `/sign-in.html?app=${HOME_APP}&path=/`,
        // Not chain content: "form usable". The welcome view is hidden in the
        // HTML and shown by the page's script once it has decided what this
        // browser holds (sign-in/main.ts show("welcome")); the name field in it
        // is then visible and enabled.
        marker: { selector: "#view-welcome:not([hidden]) #start-name", visible: true, enabled: true },
        what: "form usable (name field shown and enabled)",
    },
    {
        id: "redirect",
        title: "Signed-out app visit → sign-in",
        signedIn: false,
        app: "home",
        path: () => "/",
        // The same condition, reached through the node's redirect of a
        // signed-out visit: measured from the start of the navigation to the
        // app, on whatever document the browser ends on.
        marker: { url: "/sign-in\\.html", selector: "#view-welcome:not([hidden]) #start-name", visible: true, enabled: true },
        what: "redirected, sign-in form usable",
    },
    {
        id: "home",
        title: "Home / dashboard",
        signedIn: true,
        app: "home",
        path: () => "/",
        // The first thing on the dashboard that needs the chain: the hero
        // heading (display name, or the account name when no profile is
        // published) is a skeleton until the profile query has answered, then
        // an <h1 title=…> (Homepage components/home/passport-hero.tsx). The
        // network cards and activity lists below it arrive later.
        marker: { selector: "h1[title]" },
        what: "the account's name from its profile (the hero heading); the rest of the dashboard fills in later, see network idle",
    },
    {
        id: "wallet",
        title: "Wallet (tokens)",
        signedIn: true,
        app: "home",
        path: () => "/tokens",
        // The wallet renders "Loading wallet…" until the account's balances
        // have loaded, then the stats row whose first card is "Available"
        // (apps/tokens/layout.tsx, components/wallet-stats.tsx).
        marker: { text: "Available", flags: "i", absent: "Loading wallet" },
        what: "the account's balances (or their empty state)",
    },
    {
        id: "wallet-activity",
        title: "Wallet (tokens): activity of the selected token",
        signedIn: true,
        app: "home",
        path: () => "/tokens",
        // The old wallet has no history page: the "Activity" panel under the
        // send form lists the selected token's balance changes. It shows
        // skeleton rows while its query (balChanges) is pending, then a table
        // whose header has "Counterparty", or "No activity yet"
        // (apps/tokens/components/credit-table.tsx). It has no paging.
        marker: { text: "Counterparty|No activity yet", absent: "Loading wallet" },
        what: "the selected token's activity table (all rows its query returns; there is no paging)",
        rows: "tbody tr",
    },
    {
        id: "tokens2",
        title: "Tokens2 wallet",
        signedIn: true,
        app: "tokens2",
        path: () => "/",
        // The "Your tokens" card is rendered from the wallet the plugin's
        // live.start returned: a row per balance ("Token #<id>" and the
        // amount) or "You have no tokens yet" (Tokens2 ui/src/pages/balances.tsx).
        // The sidebar also says "Your tokens", so only <main> is looked at.
        marker: { selector: "main", text: "Your tokens[\\s\\S]*?(Token #\\d+|You have no tokens yet)" },
        what: "the account's balances (a row per token, or the empty state)",
    },
    {
        // The same first content as `tokens2`, drawn from tokens2's CLIENT
        // PLUGIN through the host in the supervisor's frame (the fixture
        // fixtures/host-balances.html, uploaded to the measurement chain by
        // hand; a chain without it records a failure). It is the data path
        // that is compared, not the two pages' frameworks.
        id: "tokens2-host",
        title: "Tokens2 balances from the client plugin (fixture)",
        signedIn: true,
        app: "tokens2",
        path: () => "/host-balances.html",
        marker: { selector: "main", text: "Your tokens[\\s\\S]*?(Token #\\d+|You have no tokens yet)" },
        what: "the account's balances (a row per token, or the empty state), from the client plugin",
    },
    {
        // Profiles' own page, a view of the profiles client plugin through
        // the host. Its first content from the plugin is the list of apps
        // the user let read profiles (a table the plugin keeps) or its
        // empty state; the profile itself fills two inputs, which a text
        // marker cannot see.
        id: "profiles",
        title: "Profile (client plugin)",
        signedIn: true,
        app: "profiles",
        path: () => "/",
        marker: { selector: "#granted", text: "No app reads profiles for you|since " },
        what: "the apps the user let read profiles (or the empty state), from the client plugin",
    },
    {
        // The exchange's page. Its first content from the chain is the open
        // market's price: written by the page that is a view from its client
        // plugin's `open(market)` (Exchange ui/src/app.js), and by the legacy
        // page before it from its query service's REST after the legacy
        // plugin answered who is signed in.
        id: "exchange",
        title: "Exchange (the open market)",
        signedIn: true,
        app: "exchange",
        path: () => "/",
        marker: { selector: "#ticker-price", text: "\\d" },
        // Who is signed in: the account list of the account dialog has an
        // account. (The legacy page draws the price from a public read
        // before its plugin has loaded; this is when it knows the user.)
        marks: { account: '#account option:not([value=""])' },
        what: "the open market's price",
    },
    {
        id: "tokens2-history",
        title: "Tokens2 history (first page of 25)",
        signedIn: true,
        app: "tokens2",
        path: () => "/history",
        // The History card shows three skeletons while the plugin's
        // queries.history is pending, then a row per entry (each names its
        // token, "Token #<id>") or "Nothing has happened here yet"
        // (Tokens2 ui/src/pages/history.tsx).
        marker: { selector: "main", text: "History[\\s\\S]*?(Token #\\d+|Nothing has happened here yet)" },
        what: "the first page of history rows (or the empty state)",
        // then: one "Load more" (the next 25)
        more: { button: "Load more", rows: "main ul.divide-y > li" },
    },
    {
        id: "www",
        title: "Home page (www.<root>)",
        signedIn: true,
        app: "www",
        // The Tokens card is drawn from what the tokens2 plugin gives the
        // supervisor, and the supervisor asks the node for it with the
        // account's session for tokens2: the account must have entered
        // tokens2 on this device too.
        needs: ["tokens2"],
        path: () => "/",
        // The page paints a static shell and fills it in from the
        // supervisor's live-apps feed (Www ui/src/main.ts). The card of an
        // installed app carries data-filled once the app's plugin has given
        // its card (for tokens2: a line per balance), and data-state="ready"
        // when that card is current.
        marker: { selector: '#apps [data-app="tokens2"][data-state="ready"][data-filled]' },
        // Further moments of the same load, timed the same way (see inPage).
        marks: { live: '#status[data-connection="live"]' },
        what: "the Tokens card filled in by the tokens2 plugin (the account's balances)",
    },
    {
        id: "tokens-root",
        title: "tokens.<root>/ (the old service's own subdomain)",
        signedIn: true,
        app: "tokens",
        path: () => "/",
        marker: null, // recorded to show what is there: the service publishes no page
        what: "LCP of whatever the service's subdomain serves (it has no wallet page)",
    },
    {
        id: "contacts",
        title: "Contacts / profile",
        signedIn: true,
        app: "home",
        path: () => "/contacts",
        // The contact list is kept on the device, not on the chain; it is read
        // through the supervisor and the contacts plugin, the same path chain
        // data takes. "Loading contacts…" is replaced by the list, whose header
        // counts the contacts "· stored locally on this device", or by the
        // empty state "Contacts are stored locally…" (apps/contacts/page.tsx).
        // The public profile beside it comes from the chain, but an
        // unpublished profile renders the same before and after its query.
        marker: { text: "stored locally", absent: "Loading contacts" },
        what: "contact list (device data read through the supervisor; not chain data)",
    },
    {
        id: "mail",
        title: "Mail",
        signedIn: true,
        app: "home",
        path: () => "/chainmail",
        // The conversation list shows skeleton rows while the query is
        // pending, then either rows (each with a time) or "No chats yet"
        // (apps/chainmail/components/conversation-list.tsx).
        marker: { text: "No chats yet|Search chats" },
        what: "conversation list (or its empty state)",
    },
    {
        id: "name-market",
        title: "Name market",
        signedIn: true,
        app: "home",
        path: () => "/account-marketplace",
        // Either "Purchases are disabled" (decided from the system token and
        // can-buy queries) or the buy form, whose price line appears when the
        // markets query has answered (apps/accounts-marketplace/buy-page.tsx).
        marker: { text: "Purchases are disabled|Current price|Price" },
        what: "market state (or 'purchases are disabled')",
    },
    {
        id: "swap",
        title: "Swap",
        signedIn: true,
        app: "home",
        path: () => "/tokens/swap",
        // The pools panel shows skeletons while the pools query is pending,
        // then "No pools yet" or a table headed Pool / Pair / Reserves
        // (apps/token-swap/page.tsx).
        marker: { text: "No pools yet|Reserves", absent: "Loading wallet" },
        what: "liquidity pools (or their empty state)",
    },
    {
        id: "explorer",
        title: "Explorer",
        signedIn: true,
        app: "explorer",
        path: () => "/",
        // The "Head block" card shows "#<height>" once the live chain feed has
        // delivered a head block (Explorer pages/dashboard.tsx).
        marker: { text: "Head block\\s*#[\\d,]+", flags: "i" },
        what: "head block number",
    },
    {
        id: "workshop",
        title: "Workshop",
        signedIn: true,
        app: "workshop",
        path: () => "/",
        // "Add an app to continue" replaces "Login to continue" when the
        // supervisor has answered who is signed in (Workshop pages/loader.tsx);
        // an account that owns apps is sent on to /app/<name> instead.
        marker: { text: "Add an app to continue|Support requests|Settings" },
        what: "signed-in state from the supervisor (the app list is empty on a new account)",
    },
    {
        id: "docs",
        title: "Docs",
        signedIn: true,
        app: "docs",
        path: () => "/",
        marker: null, // a static book; nothing on it comes from the chain
        what: "static page: LCP",
    },
];
// Listed in #2315 but not measured here, with the reason; printed with the table.
const NOT_MEASURED = [
    ["Wallet transfer confirmation prompt", "needs a token balance to reach; a new account on a freshly booted chain has none, and this script sends no transactions"],
    ["Exchange", "not in the DevDefault package set"],
    ["Bitcoin bridge", "not in the DevDefault package set"],
];

// ---------------------------------------------------------------- in-page probe
// Runs at document start in every document of the measured tab. Records, as
// wall-clock times so that a navigation spanning several documents (a
// redirect) is measured on one clock: the first moment the marker condition
// holds, checked in the animation frame after any DOM change; and the latest
// Largest Contentful Paint candidate of the current document.
const inPage = (m) => {
    if (window !== window.top) return;
    const pl = (window.__pl = { marker: null, lcp: null, paint: {}, marks: {} });
    try {
        // First paint and first contentful paint of the current document.
        new PerformanceObserver((list) => {
            for (const e of list.getEntries()) pl.paint[e.name] = performance.timeOrigin + e.startTime;
        }).observe({ type: "paint", buffered: true });
    } catch {}
    try {
        new PerformanceObserver((list) => {
            for (const e of list.getEntries())
                pl.lcp = {
                    at: performance.timeOrigin + e.startTime,
                    size: e.size,
                    el: e.element ? e.element.tagName.toLowerCase() + ": " + (e.element.textContent || e.url || "").trim().slice(0, 60) : e.url || "",
                };
        }).observe({ type: "largest-contentful-paint", buffered: true });
    } catch {}
    if (!m) return;
    const re = m.text ? new RegExp(m.text, m.flags || "") : null;
    const absent = m.absent ? new RegExp(m.absent) : null;
    const url = m.url ? new RegExp(m.url) : null;
    let obs, iv;
    const check = () => {
        if (pl.marker) return true;
        // The row's further marks: a selector each, timed when it first matches.
        for (const [name, selector] of Object.entries(m.marks ?? {})) if (pl.marks[name] == null && document.querySelector(selector)) pl.marks[name] = Date.now();
        if (url && !url.test(location.href)) return false;
        const root = m.selector ? document.querySelector(m.selector) : document.body;
        if (!root) return false;
        if (m.visible && root.getClientRects().length === 0) return false;
        if (m.enabled && root.disabled) return false;
        if (re && !re.test(root.textContent)) return false;
        if (absent && absent.test(document.body.textContent)) return false;
        pl.marker = Date.now();
        if (obs) obs.disconnect();
        clearInterval(iv);
        if (typeof window.__plMarker === "function") window.__plMarker(pl.marker);
        return true;
    };
    let queued = false;
    obs = new MutationObserver(() => {
        if (queued || pl.marker) return;
        queued = true;
        requestAnimationFrame(() => {
            queued = false;
            check();
        });
    });
    obs.observe(document, { subtree: true, childList: true, characterData: true, attributes: true });
    iv = setInterval(check, 100);
};

// ---------------------------------------------------------------- delay proxy
// The fixed delay, for a local node. A TLS-terminating pass-through on a spare
// loopback port holds every request for DELAY ms before forwarding it to the
// node unchanged; the browser is pointed at it with --host-resolver-rules, so
// URLs, Host headers and cookies are exactly those of the node. Unlike
// context.route (which the earlier profile scripts used, and which makes
// Playwright switch the browser's HTTP cache off), the browser's cache, memory
// cache and workers behave as they do for a user, and only requests that
// really reach the network are delayed.
const startProxy = async (delay, upstreamPort) => {
    const agent = new https.Agent({ keepAlive: true, maxSockets: 256, rejectUnauthorized: false });
    const stats = { requests: 0, bytes: 0 };
    // Every request as the proxy saw it arrive. It sees what the page's own
    // DevTools session does not: the requests of a SHARED WORKER (the host of
    // client plugins fetches supervisor.wasm, the client plugin and its
    // queries there), with their preflights and the event socket.
    const seen = [];
    const note = (req, kind) => seen.push({ t: Date.now(), method: req.method, host: (req.headers.host ?? "").split(":")[0], url: req.url, ...(kind ? { kind } : {}) });
    const server = https.createServer({ cert: fs.readFileSync(TLS_CERT), key: fs.readFileSync(TLS_KEY) }, (req, res) => {
        stats.requests++;
        note(req);
        setTimeout(() => {
            const up = https.request({ host: "127.0.0.1", port: upstreamPort, method: req.method, path: req.url, headers: req.headers, agent, setHost: false }, (r) => {
                res.writeHead(r.statusCode, r.statusMessage, r.rawHeaders);
                r.on("data", (c) => (stats.bytes += c.length));
                r.pipe(res);
            });
            up.on("error", () => res.destroy());
            req.pipe(up);
        }, delay);
    });
    server.on("upgrade", (req, socket, head) => {
        note(req, "socket");
        setTimeout(() => {
            const up = tls.connect({ host: "127.0.0.1", port: upstreamPort, rejectUnauthorized: false, servername: req.headers.host?.split(":")[0] }, () => {
                let h = `${req.method} ${req.url} HTTP/1.1\r\n`;
                for (let i = 0; i < req.rawHeaders.length; i += 2) h += `${req.rawHeaders[i]}: ${req.rawHeaders[i + 1]}\r\n`;
                up.write(h + "\r\n");
                if (head?.length) up.write(head);
                socket.pipe(up).pipe(socket);
            });
            up.on("error", () => socket.destroy());
            socket.on("error", () => up.destroy());
        }, delay);
    });
    await new Promise((r) => server.listen(0, "127.0.0.1", r));
    return { port: server.address().port, stats, seen, close: () => new Promise((r) => { server.closeAllConnections(); agent.destroy(); server.close(r); }) };
};

// ---------------------------------------------------------------- helpers
const appHost = (app) => `${app === "home" ? HOME_APP : app}.${ROOT}`;
const pageUrl = (p) => `https://${appHost(p.app)}${p.path()}`;

const AUTHENTICATOR = { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true };
const addAuthenticator = async (cdp, credentials = []) => {
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", { options: AUTHENTICATOR });
    for (const credential of credentials) await cdp.send("WebAuthn.addCredential", { authenticatorId, credential });
    return authenticatorId;
};
const launch = (extra = []) => chromium.launch({ channel: "chromium", headless: true, args: extra });
const median = (xs) => {
    const s = xs.filter((x) => x != null).sort((a, b) => a - b);
    if (!s.length) return null;
    return s.length % 2 ? s[(s.length - 1) / 2] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2;
};
const summary = (loads, key) => {
    const xs = loads.map((l) => l[key]).filter((x) => x != null);
    return xs.length ? { median: median(xs), min: Math.min(...xs), max: Math.max(...xs), n: xs.length, of: loads.length } : { median: null, min: null, max: null, n: 0, of: loads.length };
};
const git = (...a) => {
    try {
        return execFileSync("git", ["-C", HERE, ...a], { encoding: "utf8" }).trim();
    } catch {
        return "unknown";
    }
};

// ---------------------------------------------------------------- sign-in
// Local chain: a new account through the sign-in page, with a passkey on a
// virtual authenticator (PRF on) and the sign-up service's development
// provider (boot-chain.sh turns it on). Then the account enters each app that
// will be measured ("Continue as <name>"), because the session cookie is per
// app. What is carried into the measured contexts is described at coldSeed.
const signIn = async (apps) => {
    const browser = await launch();
    const context = await browser.newContext({ viewport: { width: 1280, height: 1000 } });
    const page = await context.newPage();
    const cdp = await context.newCDPSession(page);
    const authenticatorId = await addAuthenticator(cdp);
    let name = ACCOUNT;
    try {
        if (KEY_FILE) {
            // An existing account with a key file (the way psiber-account.mjs signs in). No transaction is sent.
            const pem = fs.readFileSync(KEY_FILE, "utf8");
            await page.goto(`https://${appHost("home")}/`);
            await page.waitForSelector("#start-name", { state: "visible", timeout: 60000 });
            await page.fill("#start-name", name);
            await page.click("#btn-create");
            await page.waitForSelector('#below button:has-text("Sign in with a key file")', { timeout: 60000 });
            await page.click('#below button:has-text("Sign in with a key file")');
            await page.waitForSelector("#import-key", { timeout: 90000 });
            if (!(await page.inputValue("#import-name"))) await page.fill("#import-name", name);
            await page.fill("#import-key", pem);
            await page.click("#import-go");
        } else {
            name ??= "pl" + Date.now().toString(36).slice(-8).replace(/[^a-z0-9]/g, "a");
            await page.goto(`https://${appHost("home")}/`);
            await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 60000 });
            await page.fill("#start-name", name);
            await page.click("#btn-create");
            await page.waitForSelector("#acct-providers button", { timeout: 60000 });
            await page.click("#acct-providers button >> nth=0");
            // What follows depends on the build: a name form to confirm, or
            // (newer sign-in pages with the development provider) nothing.
            // Whatever is shown is answered until the app is reached.
            const end = Date.now() + 120000;
            let created = false;
            let approved = false;
            while (new URL(page.url()).host !== appHost("home") && Date.now() < end) {
                // A local chain's sign-up goes through a stand-in for the
                // identity provider, a page of its own that asks who and
                // has one button (tools/tokens2-demo): say who, approve.
                if (
                    !approved &&
                    (await page.locator("#login").isVisible().catch(() => false)) &&
                    (await page.locator("#approve").isVisible().catch(() => false))
                ) {
                    await page.fill("#login", name).catch(() => {});
                    await page.click("#approve").catch(() => {});
                    approved = true;
                }
                if (!created && (await page.locator("#acct-create:not([disabled])").isVisible().catch(() => false))) {
                    await page.click("#acct-create").catch(() => {});
                    created = true;
                }
                await sleep(250);
            }
        }
        await page.waitForURL((u) => u.host === appHost("home"), { timeout: 120000 });
        await page.waitForLoadState("networkidle").catch(() => {});
        for (const app of apps) {
            if (app === "home" || app === HOME_APP || app === "supervisor") continue;
            await page.goto(`https://supervisor.${ROOT}/sign-in.html?app=${app}&path=/`);
            // An app that is entered as the browser's account at once (the
            // wallet) shows no "Continue as": the app is simply reached.
            const end2 = Date.now() + 60000;
            while (new URL(page.url()).host !== appHost(app) && Date.now() < end2) {
                const go = page.locator(`text=Continue as ${name}`);
                if (await go.isVisible().catch(() => false)) await go.click().catch(() => {});
                await sleep(250);
            }
            await page.waitForURL((u) => u.host === appHost(app), { timeout: 60000 });
            await page.waitForLoadState("networkidle").catch(() => {});
        }
        await sleep(1000);
        const state = await context.storageState({ indexedDB: true });
        const { credentials } = await cdp.send("WebAuthn.getCredentials", { authenticatorId });
        const version = browser.version();
        return { name, state, credentials, version };
    } catch (e) {
        const text = (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300);
        throw new Error(`sign-in failed at ${page.url()}: ${e.message.split("\n")[0]} — page says: ${text}`);
    } finally {
        await browser.close();
    }
};

// What a COLD signed-in context starts with. A new browser context is a new
// profile: empty HTTP cache, empty memory and compiled-code caches, no service
// workers, no Cache Storage. Into it go only
//   - the cookies sign-in produced (the per-app session cookies and the
//     visitor cookie), and
//   - the supervisor origin's localStorage and IndexedDB as sign-in left them
//     (the account list, the passkey session, the device key and the
//     encrypted per-plugin data the supervisor keeps),
// minus `psibase.plugin-graph.v1`, the supervisor's record of which plugins
// each app used last time: that is a product of earlier visits to the app and
// drives the plugin prefetch, so a first visit does not have it.
// Nothing fetched or compiled during sign-in is carried over. (A real user
// who has just signed in has the supervisor's own files and a few plugins in
// the HTTP cache; this cold is colder than that, deliberately.)
const PREPARED_DB = "psibase-plugin-cache";
const coldSeed = (session) => ({
    cookies: session.state.cookies,
    origins: session.state.origins.map((o) => ({
        ...o,
        localStorage: o.localStorage.filter((l) => l.name !== "psibase.plugin-graph.v1"),
        ...(o.indexedDB ? { indexedDB: o.indexedDB.filter((db) => PREPARED !== "empty" || db.name !== PREPARED_DB) } : {}),
    })),
});
// How many plugins the seed's prepared cache holds (records of the `prepared` store).
const preparedInSeed = (seed) =>
    seed.origins.flatMap((o) => o.indexedDB ?? []).filter((db) => db.name === PREPARED_DB).flatMap((db) => db.stores ?? []).reduce((a, st) => a + (st.records?.length ?? 0), 0);
// The same, read from the supervisor's frame of a loaded page (null if there is no such frame).
const preparedInPage = async (page) => {
    const frame = page.frames().find((f) => f.url().startsWith(`https://supervisor.${ROOT}/`));
    if (!frame) return null;
    return frame
        .evaluate(async (name) => {
            if (!(await indexedDB.databases()).some((d) => d.name === name)) return 0;
            const db = await new Promise((res, rej) => { const r = indexedDB.open(name); r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error); });
            if (!db.objectStoreNames.contains("prepared")) { db.close(); return 0; }
            const n = await new Promise((res) => { const r = db.transaction("prepared").objectStore("prepared").count(); r.onsuccess = () => res(r.result); r.onerror = () => res(null); });
            db.close();
            return n;
        }, PREPARED_DB)
        .catch(() => null);
};

// What a request before the content was for. `doc` is the document that made it.
//   app      the page's own files: its document, scripts, styles, fonts, and images
//   loading  the supervisor and the plugins: the supervisor's frame and its
//            scripts, every plugin (.wasm), the component tools (parser, jco),
//            and what the supervisor itself asks the node in order to load
//            plugins (its fetch() calls: the dependency map of each service
//            from dyn-ld, the network name, the chain id)
//   query    calls for data: what a plugin asks (plugins run inside the
//            supervisor and call out with synchronous XHR) and what the page
//            itself asks a service (POSTs, and GETs that are not files)
//   preflight-loading / preflight-query
//            the CORS preflight the browser sends before a request of that
//            kind to another subdomain
const STATIC_TYPES = new Set(["Document", "Script", "Stylesheet", "Font", "Image", "Manifest", "Media"]);
const categorize = (x) => {
    const u = new URL(x.url);
    const fromSupervisor = (x.doc || "").startsWith(`https://supervisor.${ROOT}/`);
    const isFile = /\.(wasm|js|mjs|css|json|html|svg|png|jpg|woff2?|ico|map|txt)$/.test(u.pathname);
    const loading = u.pathname.endsWith(".wasm") || u.host === `supervisor.${ROOT}` || u.host === `dyn-ld.${ROOT}` || (fromSupervisor && (isFile || x.type === "Fetch" || STATIC_TYPES.has(x.type)));
    if (x.type === "Preflight" || x.method === "OPTIONS") return u.pathname.endsWith(".wasm") || u.host === `dyn-ld.${ROOT}` ? "preflight-loading" : "preflight-query";
    if (loading) return "loading";
    if (x.method === "GET" && (STATIC_TYPES.has(x.type) || isFile)) return "app";
    return "query";
};

// ---------------------------------------------------------------- one load
const describeRequest = (u, type, method) => {
    const url = new URL(u);
    const svc = url.host.split(".")[0];
    if (type === "Preflight" || method === "OPTIONS") return "preflight:" + svc;
    if (url.pathname.endsWith(".wasm")) return "wasm:" + svc;
    if (url.pathname.includes("graphql")) return "gql:" + svc;
    return (url.pathname.split("/").pop() || svc).slice(0, 24) + "@" + svc;
};

const proxyWavesOf = (seen, t0, content) => {
    const name = (x) => `${x.kind === "socket" ? "socket " : x.method === "GET" ? "" : x.method + " "}${x.url.split("?")[0].split("/").pop().slice(0, 28) || "/"}${/[?&]v=/.test(x.url) ? "?v" : ""}@${x.host.replace(`.${ROOT}`, "")}`;
    const before = seen.filter((x) => content == null || x.t - t0 <= content);
    const waves = [];
    let last = -1e9;
    for (const x of before) {
        if (x.t - last > WAVE_GAP) waves.push({ at: x.t - t0, items: [] });
        last = x.t;
        waves[waves.length - 1].items.push(name(x));
    }
    return { proxyWaves: waves.length, proxyRequestsBeforeContent: before.length, proxyWaveList: waves, proxyList: seen.map((x) => ({ at: x.t - t0, what: name(x) })) };
};

const load = async (context, p, profile, credentials, proxy) => {
    const page = await context.newPage();
    const cdp = await context.newCDPSession(page);
    if (credentials) await addAuthenticator(cdp, credentials);
    if (profile.cpu > 1) await cdp.send("Emulation.setCPUThrottlingRate", { rate: profile.cpu });
    await page.addInitScript(inPage, p.marker && { ...p.marker, marks: p.marks });
    let markerAt = null;
    context.__onMarker = (t) => (markerAt ??= t);
    // Requests are taken from the DevTools protocol rather than Playwright's
    // request events: those leave out CORS preflights, and on these pages
    // nearly every query to another service's subdomain is preceded by one.
    const reqs = [];
    const byId = new Map();
    let inFlight = 0,
        lastZero = Date.now();
    const finish = (id, bytes, failed) => {
        const e = byId.get(id);
        if (!e || e.end) return;
        e.end = Date.now();
        e.bytes = bytes ?? 0;
        e.failed = failed;
        if (--inFlight === 0) lastZero = e.end;
    };
    await cdp.send("Network.enable");
    cdp.on("Network.requestWillBeSent", (ev) => {
        if (/^(data|blob|about|chrome)/.test(ev.request.url)) return;
        if (ev.redirectResponse) finish(ev.requestId, ev.redirectResponse.encodedDataLength, false);
        const e = { id: ev.requestId, url: ev.request.url, method: ev.request.method, type: ev.type, start: Date.now(), doc: ev.documentURL, post: ev.request.postData?.slice(0, 600) };
        byId.set(ev.requestId, e);
        reqs.push(e);
        inFlight++;
    });
    cdp.on("Network.requestServedFromCache", (ev) => byId.get(ev.requestId) && (byId.get(ev.requestId).cached = true));
    cdp.on("Network.responseReceived", (ev) => {
        const e = byId.get(ev.requestId);
        if (!e) return;
        e.status = ev.response.status;
        if (ev.response.fromDiskCache || ev.response.fromPrefetchCache) e.cached = true;
    });
    // The decoded size of each answer to a query (POST), which is what a page has to parse.
    const bodies = [];
    cdp.on("Network.loadingFinished", (ev) => {
        finish(ev.requestId, ev.encodedDataLength, false);
        const e = byId.get(ev.requestId);
        if (e && e.method === "POST" && e.type !== "Preflight")
            bodies.push(cdp.send("Network.getResponseBody", { requestId: ev.requestId }).then((r) => (e.bodyLen = r.base64Encoded ? Math.floor((r.body.length * 3) / 4) : Buffer.byteLength(r.body))).catch(() => {}));
    });
    // WebSockets: opened, and frames each way
    const sockets = new Map();
    cdp.on("Network.webSocketCreated", (ev) => sockets.set(ev.requestId, { url: ev.url, at: Date.now(), out: [], in: [] }));
    cdp.on("Network.webSocketFrameSent", (ev) => sockets.get(ev.requestId)?.out.push({ t: Date.now(), n: ev.response.payloadData.length }));
    cdp.on("Network.webSocketFrameReceived", (ev) => sockets.get(ev.requestId)?.in.push({ t: Date.now(), n: ev.response.payloadData.length }));
    cdp.on("Network.loadingFailed", (ev) => {
        if (byId.get(ev.requestId)) byId.get(ev.requestId).error = ev.errorText;
        finish(ev.requestId, 0, true);
    });
    if (profile.net) await cdp.send("Network.emulateNetworkConditions", profile.net);
    const errors = [];
    page.on("pageerror", (e) => errors.push("pageerror: " + e.message.slice(0, 200)));
    page.on("console", (m) => m.type() === "error" && errors.push("console: " + m.text().slice(0, 200)));
    let workers = 0;
    page.on("worker", () => workers++);

    const url = pageUrl(p);
    const proxied0 = proxy?.stats.requests;
    const t0 = Date.now();
    lastZero = t0;
    const nav = page.goto(url, { waitUntil: "load", timeout: TIMEOUT }).catch((e) => ({ error: e.message.split("\n")[0] }));
    let note;
    if (p.marker) {
        while (markerAt == null && Date.now() - t0 < TIMEOUT) await sleep(20);
        if (markerAt == null) note = `content marker not seen in ${TIMEOUT / 1000} s (ended at ${page.url().slice(0, 100)})`;
    } else {
        const r = await nav;
        if (r?.error) note = r.error;
    }
    // network idle: nothing in flight for IDLE_QUIET, looked for from the marker (or load) onwards
    const from = Date.now();
    let idleAt = null;
    while (Date.now() - from < IDLE_CAP) {
        if (inFlight === 0 && Date.now() - lastZero >= IDLE_QUIET) {
            idleAt = lastZero;
            break;
        }
        await sleep(25);
    }
    const proxied = proxy ? proxy.stats.requests - proxied0 : undefined;
    const proxySeen = proxy ? proxy.seen.filter((x) => x.t >= t0) : undefined;
    await sleep(200);
    const probe = await page.evaluate(() => window.__pl).catch(() => null);
    const end = idleAt ?? Date.now();
    const counted = reqs.filter((x) => x.start <= end);
    // A request answered from the browser's cache is not a round trip and transfers nothing.
    const network = counted.filter((x) => !x.cached);
    const content = markerAt != null ? markerAt - t0 : null;
    const before = network.filter((x) => content == null || x.start - t0 <= content);
    // A page that paints a static shell first (a row with `marks`): when the
    // shell was painted (first contentful paint), and what had been asked for
    // by then: the page's own files (category app) or anything else (the
    // supervisor's frame and scripts, plugins, queries, preflights).
    const paintAt = probe?.paint?.["first-contentful-paint"] ?? null;
    const firstPaint = paintAt != null ? Math.round(paintAt - t0) : null;
    const beforePaint = firstPaint == null ? [] : network.filter((x) => x.start - t0 <= firstPaint);
    let paintWaves = 0;
    {
        let last = -1e9;
        for (const x of beforePaint) {
            if (x.start - last > WAVE_GAP) paintWaves++;
            last = x.start;
        }
    }
    const waves = [];
    let last = -1e9;
    for (const x of before) {
        if (x.start - last > WAVE_GAP) waves.push({ at: x.start - t0, items: [] });
        last = x.start;
        waves[waves.length - 1].items.push(describeRequest(x.url, x.type, x.method));
    }
    for (const w of waves) {
        const c = {};
        for (const i of w.items) c[i] = (c[i] || 0) + 1;
        w.count = w.items.length;
        w.items = Object.entries(c).map(([k, v]) => (v > 1 ? `${k}×${v}` : k));
    }
    const preparedAfter = await preparedInPage(page);
    if (SHOTS && context.__shot) {
        fs.mkdirSync(SHOTS, { recursive: true });
        await page.screenshot({ path: path.join(SHOTS, `${context.__shot}.png`), fullPage: true }).catch(() => {});
    }
    await Promise.all(bodies);
    const rel = (x) => ({ at: x.start - t0, ms: x.end ? x.end - x.start : null, method: x.method, type: x.type, url: x.url.replace(`.${ROOT}`, "").replace("https://", ""), from: x.doc ? new URL(x.doc).host.split(".")[0] : "", cat: categorize(x), kb: +((x.bytes || 0) / 1024).toFixed(1), ...(x.bodyLen != null ? { body: x.bodyLen } : {}), ...(x.post ? { post: x.post.replace(/\s+/g, " ") } : {}), ...(x.cached ? { cached: true } : {}) });
    const categories = {};
    for (const x of before) categories[categorize(x)] = (categories[categorize(x)] || 0) + 1;
    // waves per category: a wave is counted for a category when it holds a request of that category
    const catWaves = {};
    {
        let last = -1e9, seen = new Set();
        const flush = () => { for (const c of seen) catWaves[c] = (catWaves[c] || 0) + 1; seen = new Set(); };
        for (const x of before) {
            if (x.start - last > WAVE_GAP) flush();
            last = x.start;
            seen.add(categorize(x));
        }
        flush();
    }
    const queries = before.filter((x) => categorize(x) === "query").map(rel);
    const socketsBefore = [...sockets.values()].filter((sk) => content == null || sk.at - t0 <= content).map((sk) => ({ url: sk.url.replace(`.${ROOT}`, ""), at: sk.at - t0, framesOutBeforeContent: sk.out.filter((f) => content == null || f.t - t0 <= content).length, framesInBeforeContent: sk.in.filter((f) => content == null || f.t - t0 <= content).length }));
    const rowsOnPage = p.rows ? await page.locator(p.rows).count().catch(() => null) : undefined;
    // One further step on the loaded page (history: "Load more")
    let more;
    if (p.more && markerAt != null) {
        const rows0 = await page.locator(p.more.rows).count();
        const from = reqs.length;
        const button = page.getByRole("button", { name: p.more.button });
        if (await button.count()) {
            const m0 = Date.now();
            await button.click();
            await page.waitForFunction(([sel, n]) => document.querySelectorAll(sel).length > n, [p.more.rows, rows0], { timeout: 30000 }).catch(() => {});
            const ms = Date.now() - m0;
            await sleep(600);
            await Promise.all(bodies);
            const made = reqs.slice(from).filter((x) => !x.cached);
            more = { rowsBefore: rows0, rowsAfter: await page.locator(p.more.rows).count(), ms, requests: made.length, list: made.map(rel).map((r) => ({ ...r, at: r.at - (m0 - t0) })) };
        } else more = { rowsBefore: rows0, note: `no "${p.more.button}" button` };
    }
    const requestList = network.map(rel);
    await page.close();
    return {
        categories,
        categoryWaves: catWaves,
        queriesBeforeContent: queries,
        socketsBeforeContent: socketsBefore,
        preparedPluginsAfter: preparedAfter,
        rows: p.more ? more?.rowsBefore : rowsOnPage,
        more,
        requestList,
        content,
        ...(p.marks
            ? {
                  firstPaint,
                  ...Object.fromEntries(Object.keys(p.marks).map((name) => [name, probe?.marks?.[name] != null ? probe.marks[name] - t0 : null])),
                  paintRequests: beforePaint.length,
                  paintWaves,
                  paintOwn: beforePaint.filter((x) => categorize(x) === "app").length,
                  paintOther: beforePaint.filter((x) => categorize(x) !== "app").length,
                  paintBytes: beforePaint.reduce((a, x) => a + (x.bytes || 0), 0),
                  paintList: beforePaint.map((x) => `${describeRequest(x.url, x.type, x.method)} ${x.bytes || 0} B`),
              }
            : {}),
        lcp: probe?.lcp ? Math.round(probe.lcp.at - t0) : null,
        lcpElement: probe?.lcp?.el,
        idle: idleAt != null ? idleAt - t0 : null,
        requests: network.length,
        cached: counted.length - network.length,
        bytes: network.reduce((a, x) => a + (x.bytes || 0), 0),
        preflights: network.filter((x) => x.type === "Preflight" || x.method === "OPTIONS").length,
        wasm: network.filter((x) => x.method === "GET" && x.url.split("?")[0].endsWith(".wasm")).length,
        requestsBeforeContent: before.length,
        waves: waves.length,
        waveList: waves,
        workers,
        failedRequests: counted.filter((x) => x.failed).map((x) => `${x.method} ${x.url.slice(0, 120)} after ${x.end - x.start} ms: ${x.error}`).slice(0, 10),
        errors: errors.slice(0, 10),
        // self-check: requests that finished sooner than the profile's per-request latency, by kind
        undelayed: network
            .filter((x) => x.end && !x.failed && x.end - x.start < (profile.net?.latency ?? profile.delay) - 5)
            .map((x) => `${x.type} ${x.status} ${x.url.slice(0, 100)} ${x.end - x.start} ms`)
            .slice(0, 8),
        requestsSeenByProxy: proxied, // cross-check of `requests` when the delay proxy is in use
        // The same waves from the PROXY's side (arrival times; the same 60 ms rule), which include
        // what a shared worker asked: the true number of round trips before the content of a page
        // whose data comes from the host of client plugins.
        ...(proxySeen ? proxyWavesOf(proxySeen, t0, content) : {}),
        note,
    };
};

// ---------------------------------------------------------------- run
const pages = PAGES.filter((p) => !ONLY.length || ONLY.includes(p.id));
const meta = {
    issue: "gofractally/psibase#2315",
    target: target.origin,
    kind: LOCAL ? "local node" : "REAL NETWORK (figures vary with the line that day)",
    nodeCommit: NODE_COMMIT,
    scriptCommit: git("rev-parse", "--short", "HEAD"),
    date: new Date().toISOString(),
    machine: `${os.cpus()[0]?.model}, ${os.cpus().length} cores, ${Math.round(os.totalmem() / 2 ** 30)} GB, ${os.type()} ${os.release()}`,
    repeats: REPEATS,
    note: NOTE,
    waveGapMs: WAVE_GAP,
    idleQuietMs: IDLE_QUIET,
};

// Stopping the script (kill <pid>) closes its browser and proxy with it.
for (const sig of ["SIGINT", "SIGTERM"]) process.on(sig, () => process.exit(130));
// These are wall-clock timings: a machine busy with other work makes them
// longer and erratic. The share of CPU time that was idle is sampled for a
// second before starting and again over the whole run (the run itself uses a
// few cores' worth); below half, the figures are not a reference.
const cpuTimes = () => os.cpus().reduce((a, c) => ({ idle: a.idle + c.times.idle, all: a.all + c.times.user + c.times.sys + c.times.idle + c.times.nice + c.times.irq }), { idle: 0, all: 0 });
const idleSince = (t) => {
    const n = cpuTimes();
    return Math.round((100 * (n.idle - t.idle)) / Math.max(1, n.all - t.all));
};
const cpu0 = cpuTimes();
await sleep(1000);
meta.cpuIdleBeforePct = idleSince(cpu0);
if (meta.cpuIdleBeforePct < 50 && !flag("force")) {
    console.error(`only ${meta.cpuIdleBeforePct}% of the CPU is idle: the machine is busy and the figures would not be repeatable. Wait, or pass --force (the output will say so).`);
    process.exit(2);
}
const cpuRun = cpuTimes();

let session = null;
const needSignIn = pages.some((p) => p.signedIn);
if (needSignIn && (LOCAL || (ACCOUNT && KEY_FILE))) {
    console.error(`signing in on ${target.origin} …`);
    session = await signIn([...new Set(pages.filter((p) => p.signedIn).flatMap((p) => [p.app, ...(p.needs ?? [])]))]);
    meta.account = session.name;
    meta.browser = "Chromium " + session.version;
    console.error(`signed in as ${session.name}`);
} else if (needSignIn) {
    console.error("no account: only the signed-out pages are measured (give --account and --key-file for the rest)");
}

const results = [];
for (const profileName of PROFILES) {
    const profile = PROFILE[profileName];
    if (!profile) throw new Error("unknown profile " + profileName);
    // Timed loads start only on a settled machine: the 1-minute load average
    // must be under --max-load (waits up to 5 minutes; the value seen is recorded).
    for (let waited = 0; os.loadavg()[0] >= MAX_LOAD && waited < 300; waited += 5) await sleep(5000);
    meta.loadAverage1m = { ...(meta.loadAverage1m ?? {}), [profileName]: +os.loadavg()[0].toFixed(2) };
    console.error(`${profileName}: 1-minute load average ${os.loadavg()[0].toFixed(2)} at the start`);
    let proxy = null,
        launchArgs = [];
    if (profile.delay > 0 && DELAY_METHOD === "proxy") {
        if (!LOCAL) throw new Error("--delay with the proxy method needs a local node (the proxy must hold the node's certificate); use --delay 0 for a remote target");
        proxy = await startProxy(profile.delay, Number(target.port || 443));
        launchArgs = [`--host-resolver-rules=MAP ${target.hostname} 127.0.0.1:${proxy.port}, MAP *.${target.hostname} 127.0.0.1:${proxy.port}`];
    }
    const browser = await launch(launchArgs);
    meta.browser ??= "Chromium " + browser.version();
    const newContext = async (seed) => {
        const context = await browser.newContext({ ...profile.context, ...(seed ? { storageState: seed } : {}) });
        await context.exposeBinding("__plMarker", (_src, t) => context.__onMarker?.(t));
        // The earlier profile scripts' method, kept for comparison: note that
        // Playwright disables the HTTP cache while a route is installed.
        if (profile.delay > 0 && DELAY_METHOD === "route")
            await context.route("**/*", async (route) => {
                await sleep(profile.delay);
                await route.continue();
            });
        return context;
    };
    const rows = [];
    for (const p of pages) {
        if (p.signedIn && !session) {
            rows.push({ id: p.id, title: p.title, skipped: "needs an account" });
            continue;
        }
        const cold = [],
            warm = [];
        for (let i = 0; i < REPEATS; i++) {
            // COLD: a new context (see coldSeed); WARM: the same page again in
            // that context, in a new tab, straight after the cold load went idle.
            const seed = p.signedIn ? coldSeed(session) : null;
            const context = await newContext(seed);
            try {
                context.__shot = i === 0 ? `${profileName}-${p.id}-cold` : null;
                cold.push({ preparedPluginsBefore: seed ? preparedInSeed(seed) : 0, ...(await load(context, p, profile, p.signedIn ? session.credentials : null, proxy)) });
                context.__shot = null;
                // The warm load is taken WARM_GAP after the cold one ended: Chromium keeps a CORS preflight for 5 s
                // when the node names no Access-Control-Max-Age, so a warm load taken sooner is spared preflights
                // that a returning visitor pays.
                if (WARM_GAP > 0) await sleep(WARM_GAP);
                warm.push({ preparedPluginsBefore: cold.at(-1).preparedPluginsAfter, ...(await load(context, p, profile, p.signedIn ? session.credentials : null, proxy)) });
            } finally {
                await context.close();
            }
            const c = cold.at(-1),
                w = warm.at(-1);
            console.error(`${profileName} ${p.id} #${i + 1}: cold content ${c.content ?? "-"} lcp ${c.lcp ?? "-"} idle ${c.idle ?? "-"} req ${c.requests} (${(c.bytes / 1024) | 0} KB) waves ${c.waves} (proxy's: ${c.proxyWaves ?? "-"}, ${c.proxyRequestsBeforeContent ?? "-"} req) before-content ${c.requestsBeforeContent} ${JSON.stringify(c.categories)} prepared ${c.preparedPluginsBefore}->${c.preparedPluginsAfter} proxy ${c.requestsSeenByProxy ?? '-'} undelayed ${c.undelayed.length}${c.note ? " [" + c.note + "]" : ""} | warm content ${w.content ?? "-"} lcp ${w.lcp ?? "-"} idle ${w.idle ?? "-"} req ${w.requests} cached ${w.cached} waves ${w.waves} (proxy's: ${w.proxyWaves ?? "-"}, ${w.proxyRequestsBeforeContent ?? "-"} req) proxy ${w.requestsSeenByProxy ?? '-'}${w.note ? " [" + w.note + "]" : ""}`);
        }
        const sum = (loads) => {
            const flat = loads.map((l) => ({ ...l, catApp: l.categories.app ?? 0, catLoading: l.categories.loading ?? 0, catQuery: l.categories.query ?? 0, catPreflightLoading: l.categories["preflight-loading"] ?? 0, catPreflightQuery: l.categories["preflight-query"] ?? 0, queryWaves: l.categoryWaves.query ?? 0, moreMs: l.more?.ms, moreRequests: l.more?.requests }));
            return Object.fromEntries(["content", "lcp", "idle", "requests", "preflights", "cached", "bytes", "waves", "requestsBeforeContent", "wasm", "catApp", "catLoading", "catQuery", "catPreflightLoading", "catPreflightQuery", "queryWaves", "preparedPluginsBefore", "preparedPluginsAfter", "moreMs", "moreRequests", "rows", "firstPaint", "live", "paintRequests", "paintWaves", "paintOwn", "paintOther", "paintBytes"].map((k) => [k, summary(flat, k)]));
        };
        rows.push({ id: p.id, title: p.title, url: pageUrl(p), signedIn: p.signedIn, primary: p.marker ? "content" : "lcp", marker: p.marker, marks: p.marks, what: p.what, cold: { summary: sum(cold), loads: cold }, warm: { summary: sum(warm), loads: warm } });
    }
    await browser.close();
    if (proxy) await proxy.close();
    results.push({ profile: profileName, label: profile.label, delayMs: profile.delay, delayMethod: profile.delay ? DELAY_METHOD : null, cpuSlowdown: profile.cpu, network: profile.net, rows });
}

meta.cpuIdleDuringPct = idleSince(cpuRun);
meta.busy = meta.cpuIdleBeforePct < 50 || meta.cpuIdleDuringPct < 50;

// ---------------------------------------------------------------- report
const secs = (ms) => (ms == null ? "—" : (ms / 1000).toFixed(2));
const range = (s, f = secs) => (s.median == null ? "—" : `${f(s.median)} (${f(s.min)}–${f(s.max)})${s.n < s.of ? ` [${s.n}/${s.of}]` : ""}`);
const int = (x) => String(Math.round(x));
const kb = (x) => String(Math.round(x / 1024));
let md = `# Page load: ${meta.target} (${meta.kind})\n\n`;
md += `- node commit: \`${meta.nodeCommit}\`; script commit: \`${meta.scriptCommit}\`; date: ${meta.date}\n`;
md += `- machine: ${meta.machine}; CPU idle ${meta.cpuIdleBeforePct}% before the run and ${meta.cpuIdleDuringPct}% during it; ${meta.browser}, headless\n`;
if (meta.busy) md += `- **the machine was busy with other work during this run: treat these figures as upper bounds, not as a reference**\n`;
if (meta.loadAverage1m) md += `- 1-minute load average at the start of each profile: ${Object.entries(meta.loadAverage1m).map(([k, v]) => `${k} ${v}`).join(", ")} (a batch waits while it is ${MAX_LOAD} or more)\n`;
if (meta.account) md += `- account: \`${meta.account}\`${KEY_FILE ? " (signed in by importing its key file)" : " (signed up by this script: an empty account)"}; prepared-plugin cache of a cold context: ${PREPARED}\n`;
if (meta.note) md += `- note: ${meta.note}\n`;
md += `- ${meta.repeats} cold and ${meta.repeats} warm loads per page; each cell is **median (min–max)**; times in seconds from the start of navigation\n`;
md += `- cold = new browser context holding only the sign-in session; warm = the same page again in that context (README.md has the exact definition)\n\n`;
for (const r of results) {
    md += `## Profile: ${r.label}\n\n`;
    md += `| Page | Cold: first chain content | Cold: LCP | Cold: network idle | Cold: requests / KB / waves | Warm: first chain content | Warm: LCP | Warm: network idle | Warm: requests / KB / waves |\n|---|---|---|---|---|---|---|---|---|\n`;
    for (const row of r.rows) {
        if (row.skipped) {
            md += `| ${row.title} | not measured: ${row.skipped} | | | | | | | |\n`;
            continue;
        }
        const cell = (m) => {
            const s = m.summary;
            const first = row.primary === "content" ? `**${range(s.content)}**` : "none on this page (see LCP)";
            return `${first} | ${row.primary === "lcp" ? `**${range(s.lcp)}**` : range(s.lcp)} | ${range(s.idle)} | ${int(s.requests.median)} / ${kb(s.bytes.median)} / ${int(s.waves.median)}`;
        };
        md += `| ${row.title} | ${cell(row.cold)} | ${cell(row.warm)} |\n`;
    }
    // pages that paint a static shell first: the shell, the further marks, and what was asked for before the shell
    const shells = r.rows.filter((row) => !row.skipped && row.marks);
    if (shells.length) {
        const n = (s) => (s.median == null ? "—" : `${int(s.median)} (${int(s.min)}–${int(s.max)})`);
        md += `\n### Pages that paint a static shell first\n\nSeconds, median (min–max). "First paint of the shell" is the document's first contentful paint. "Live" is when the status strip first said the supervisor's socket was open. "Before the first paint" counts the requests that had STARTED by then (not served from cache): "own files" are the page's own static files, "supervisor / plugins / queries" everything else. KB = bytes transferred for those requests.\n\n`;
        md += `| Page | | First paint of the shell | Status strip live | First chain content | Before the first paint: requests / KB / waves | own files | supervisor / plugins / queries |\n|---|---|---|---|---|---|---|---|\n`;
        for (const row of shells)
            for (const [name, q] of [["cold", row.cold.summary], ["warm", row.warm.summary]])
                md += `| ${row.title} | ${name} | **${range(q.firstPaint)}** | ${range(q.live)} | ${range(q.content)} | ${n(q.paintRequests)} / ${(q.paintBytes.median / 1024).toFixed(1)} / ${n(q.paintWaves)} | ${n(q.paintOwn)} | ${n(q.paintOther)} |\n`;
        for (const row of shells) {
            const pick = row.cold.loads.find((l) => l.firstPaint != null);
            if (pick) md += `\n${row.title}, a cold load's requests before the first paint: ${pick.paintList.join("; ") || "none"}\n`;
        }
    }
    // before the content: what the requests were for
    const m = (x) => (x.median == null ? "—" : x.min === x.max ? int(x.median) : `${int(x.median)} (${int(x.min)}–${int(x.max)})`);
    md += `\n### Requests before the content, by purpose\n\nMedian (min–max) over the loads. app = the page's own files; loading = the supervisor's frame and scripts, the plugins (.wasm), and what the supervisor asks the node in order to load them (dependency maps from dyn-ld, network name, chain id); query = calls for data, by a plugin or by the page; "+ preflight" = the CORS preflights sent before requests of that kind. "waves with a query" = how many of the waves held at least one query. "prepared" = plugins in the supervisor's prepared-plugin cache before → after the load (a cold context starts with that cache \`${PREPARED}\`).\n\n`;
    md += `| Page | | before content | app | loading | + preflight | query | + preflight | waves | waves with a query | .wasm fetched (whole load) | prepared |\n|---|---|---|---|---|---|---|---|---|---|---|---|\n`;
    for (const row of r.rows) {
        if (row.skipped) continue;
        for (const [name, k] of [["cold", row.cold], ["warm", row.warm]]) {
            const q = k.summary;
            md += `| ${row.title} | ${name} | ${m(q.requestsBeforeContent)} | ${m(q.catApp)} | ${m(q.catLoading)} | ${m(q.catPreflightLoading)} | ${m(q.catQuery)} | ${m(q.catPreflightQuery)} | ${m(q.waves)} | ${m(q.queryWaves)} | ${m(q.wasm)} | ${m(q.preparedPluginsBefore)} → ${m(q.preparedPluginsAfter)} |\n`;
        }
    }
    const withRows = r.rows.filter((row) => !row.skipped && row.cold.summary.rows.median != null);
    if (withRows.length) md += `\nRows on screen when the page had gone quiet: ${withRows.map((row) => `${row.title}: ${m(row.cold.summary.rows)}`).join("; ")}\n`;
    const withMore = r.rows.filter((row) => !row.skipped && row.cold.loads.some((l) => l.more));
    if (withMore.length) {
        md += `\n### One "Load more" on the loaded page\n\n| Page | rows before → after | time to the new rows, s | requests | the requests (cold load 1) |\n|---|---|---|---|---|\n`;
        for (const row of withMore) {
            const l = row.cold.loads.find((l) => l.more);
            md += `| ${row.title} | ${l.more.rowsBefore} → ${l.more.rowsAfter ?? "—"} | ${range(row.cold.summary.moreMs)} | ${m(row.cold.summary.moreRequests)} | ${(l.more.list ?? []).map((x) => `${x.method} ${x.url.slice(0, 60)}${x.body != null ? ` (${x.body} B answer)` : ""}`).join("; ") || l.more.note || ""} |\n`;
        }
    }
    md += `\n### Queries before the content, in the cold load nearest the median\n\n\`at\` is ms from the start of navigation, \`ms\` how long it took, \`answer\` its decoded size.\n\n`;
    for (const row of r.rows) {
        if (row.skipped || row.primary !== "content") continue;
        const t = row.cold.summary.content.median;
        const pick = [...row.cold.loads].filter((l) => l.content != null).sort((a, b) => Math.abs(a.content - t) - Math.abs(b.content - t))[0];
        if (!pick) continue;
        md += `**${row.title}** (${pick.queriesBeforeContent.length} queries; sockets opened before content: ${pick.socketsBeforeContent.map((k) => `${k.url} at ${k.at} ms, ${k.framesOutBeforeContent} frames out / ${k.framesInBeforeContent} in`).join("; ") || "none"})\n\n\`\`\`\n`;
        for (const q of pick.queriesBeforeContent) md += `@${String(q.at).padStart(6)} ms ${String(q.ms ?? "?").padStart(5)} ms  answer ${String(q.body ?? "?").padStart(7)} B  ${q.method.padEnd(4)} ${q.type.padEnd(5)} from ${q.from.padEnd(10)} ${q.url.slice(0, 44).padEnd(44)} ${(q.post ?? "").slice(0, 130)}\n`;
        md += "```\n\n";
    }
    md += `\nWhat "first chain content" is on each page:\n\n`;
    for (const row of r.rows) if (!row.skipped) md += `- ${row.title} (\`${row.url.replace("https://", "")}\`): ${row.what}\n`;
    md += "\n";
    // where the time goes on the three slowest cold pages: the request waves of the median cold load
    const ranked = r.rows
        .filter((row) => !row.skipped)
        .map((row) => ({ row, t: row.cold.summary[row.primary].median }))
        .filter((x) => x.t != null)
        .sort((a, b) => b.t - a.t)
        .slice(0, 3);
    md += `### Three slowest cold loads, wave by wave\n\nEach line is one wave: the time its first request started, how many requests, and what they were (\`wasm:x\` = a plugin or component file of service x, \`gql:x\` = a query to x, otherwise file@service). Taken from the cold load nearest the median.\n\n`;
    for (const { row, t } of ranked) {
        const pick = [...row.cold.loads].filter((l) => l[row.primary] != null).sort((a, b) => Math.abs(a[row.primary] - t) - Math.abs(b[row.primary] - t))[0];
        md += `**${row.title}** — ${secs(pick[row.primary])} s, ${pick.requestsBeforeContent} requests in ${pick.waves} waves before the content (${pick.wasm} .wasm files in the whole load)\n\n\`\`\`\n`;
        for (const w of pick.waveList) md += `@${String(w.at).padStart(6)} ms  ${String(w.count).padStart(3)}  ${w.items.join(" ").slice(0, 260)}\n`;
        md += "```\n\n";
    }
}
if (LOCAL) {
    md += `## Not measured\n\n`;
    for (const [what, why] of NOT_MEASURED) md += `- ${what}: ${why}\n`;
}
fs.mkdirSync(OUT, { recursive: true });
const stamp = `${meta.date.slice(0, 10)}-${target.hostname.replace(/[^a-z0-9]+/gi, "-")}-${NODE_COMMIT}-${PROFILES.join("+")}${opt("tag", "") ? "-" + opt("tag") : ""}`;
fs.writeFileSync(path.join(OUT, stamp + ".json"), JSON.stringify({ meta, notMeasured: LOCAL ? NOT_MEASURED : [], results }, null, 1));
fs.writeFileSync(path.join(OUT, stamp + ".md"), md);
console.log(md);
console.error(`written: ${path.join(OUT, stamp)}.{md,json}`);
