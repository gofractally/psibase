#!/usr/bin/env node
// Page-load baseline for gofractally/psibase#2315 ("every page loads in 2 s").
//
// Signs in once (virtual authenticator, PRF on), then loads every page in
// PAGES cold and warm, N times each, and reports the time from the start of
// navigation to the page's first content that came from the chain, to Largest
// Contentful Paint and to network idle, with request count, bytes and the
// number of sequential request waves. See README.md beside this file.
//
//   node page-load.mjs --target https://mynet.localhost:8553 --commit <node commit>
//
import { chromium } from "playwright-core";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import https from "node:https";
import tls from "node:tls";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { claimWelcome } from "../../packages/user/Tokens2/ui/e2e/welcome.mjs";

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
// Every host name comes from --target: the apps' subdomains, the delay proxy's
// certificate, the result files' names. There is no default network.
if (!opt("target")) {
    console.error("give the network to measure: --target https://<host>:<port>   (--help for the rest)");
    process.exit(1);
}
const target = new URL(opt("target"));
const ROOT = target.host; // host[:port]; apps live at <app>.<ROOT>
const LOCAL = /(^|\.)localhost$/.test(target.hostname) || target.hostname === "127.0.0.1";
const REPEATS = Number(opt("repeats", LOCAL ? 5 : 3));
const PROFILES = opt("profile", "desktop").split(",").flatMap((p) => (p === "both" ? ["desktop", "mobile"] : [p]));
// The fixed delay is a property of the *desktop* reference profile on a local
// node. A remote target has its own latency, so nothing is added there.
const DELAY = Number(opt("delay", LOCAL ? 150 : 0));
const DELAY_METHOD = opt("delay-method", "proxy"); // proxy | route
const ONLY = opt("pages", "") // page ids; "none" = no page (flows only)
    .split(",")
    .filter(Boolean);
// Flows: sign-up, log-in and a transfer, timed step by step after the pages
// (see FLOWS). "all" on a local chain where the script makes its own account,
// "none" otherwise, or a list of flow ids.
const FLOWS_WANTED = opt("flows", "default").split(",").filter(Boolean);
const TRANSFER_TO = opt("transfer-to", "prod"); // who the transfer flow pays (1 of the network token each time)
// Hosts no load may reach: the Bitcoin wallet's public Esplora servers. Their
// names are made unresolvable in the browser, so nothing leaves this machine;
// the wallet sees a failed request, as it would with the servers down.
const BLOCKED_HOSTS = opt("block-hosts", "mempool.space,blockstream.info").split(",").filter(Boolean);
const OUT = opt("out", path.join(HERE, "results"));
const NODE_COMMIT = opt("commit", "unknown");
const ACCOUNT = opt("account", undefined);
const KEY_FILE = opt("key-file", undefined);
const HOME_APP = opt("home-app", LOCAL ? "network" : undefined);
const TIMEOUT = Number(opt("timeout", 90)) * 1000;
const NOTE = opt("note", ""); // anything about this run that the reader of the table must know
// The certificate the delay proxy serves is the node's own: by default the one
// boot-chain.sh makes for the target's host name (~/.psibase-dev-ca/<host>.pem).
const TLS_CERT = opt("tls-cert", path.join(os.homedir(), `.psibase-dev-ca/${target.hostname}.pem`));
const TLS_KEY = opt("tls-key", path.join(os.homedir(), `.psibase-dev-ca/${target.hostname}.key`));
// What a COLD context holds of the supervisor's prepared-plugin cache (IndexedDB
// `psibase-plugin-cache` on the supervisor's origin: the parsed interface and the
// transpiled modules of every plugin, keyed by the hash of its bytes):
//   seeded - whatever sign-in left there (what this script has always done), or
//   empty  - nothing, as on a device that has never run a plugin.
const PREPARED = opt("prepared", "seeded");
const SHOTS = opt("shots", ""); // a directory: a screenshot of each page's first cold load, to check the marker by eye
const MAX_LOAD = Number(opt("max-load", 3)); // 1-minute load average at or above which the next timed load waits
const MAX_WAIT = Number(opt("max-wait", 300)); // … for at most this many seconds, each time
const WARM_GAP = Number(opt("warm-gap", 6000)); // ms between the end of a cold load and its warm load (see where it is used)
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
        id: "btcwallet",
        title: "Bitcoin wallet (btcwallet.<root>)",
        signedIn: true,
        optional: true, // only where the package is installed (it needs the vault, #2334/#2335)
        app: "btcwallet",
        path: () => "/",
        // The wallet shows skeletons until the vault has said what state the
        // account's keys are in (BtcWallet components/gate.tsx), then either a
        // card ("Set up your wallet" / "Unlock your vault") or the wallet
        // itself, whose overview is headed "Balance" (components/overview.tsx).
        // A new browser context holds the vault's storage but not its unlocked
        // keys, so a cold load ends on "Unlock your vault": that card is the
        // first content that came from the vault. Getting from there to the
        // wallet takes the passkey, and the wallet with its vault unlocked cannot
        // be had in a seeded context at all: both are in the flow `btcwallet`.
        marker: { selector: "main, #root", text: "Unlock your vault|Set up your wallet|Balance" },
        // Once per device: the vault makes this app's keys with the passkey
        // ("Continue with your passkey": a hop to the vault's page and back).
        setup: async (page, name) => {
            const button = page.getByRole("button", { name: /Continue with your passkey|Unlock with your passkey/ });
            if (!(await button.waitFor({ state: "visible", timeout: 15000 }).then(() => true, () => false))) return;
            await button.click();
            // the vault's page and back; anything it asks is answered
            await answerSignIn(page, name, () => false, { timeout: 4000 });
            await page.waitForURL((u) => u.host === appHost("btcwallet"), { timeout: 60000 });
            await page.waitForLoadState("networkidle").catch(() => {});
            await sleep(3000);
        },
        what: "what the vault says of the account's keys: the card \"Unlock your vault\" in a browser that has not unlocked it (every cold load here), or the wallet itself",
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
        const tell = window[m.binding || "__plMarker"];
        if (typeof tell === "function") tell(pl.marker);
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
const isOurs = (u) => {
    const h = new URL(u).host;
    return h === ROOT || h.endsWith("." + ROOT);
};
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
// --host-resolver-rules entries that make BLOCKED_HOSTS unresolvable (ERR_NAME_NOT_RESOLVED, at once).
const blockRules = () => BLOCKED_HOSTS.flatMap((h) => [`MAP ${h} ~NOTFOUND`, `MAP *.${h} ~NOTFOUND`]);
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
// The sign-in page comes in two orders, and the script finds out which one the
// target has from its first screen:
//   name-first      type a name, "Sign up" (#btn-create); the passkey is made
//                   there and then, on the supervisor's origin; then a provider
//                   (#acct-providers) proves the visitor is a person.
//   provider-first  (the vault, #2334) the provider's button is on the first
//                   screen (#start-providers); after the provider the name is
//                   chosen (#acct-create); the passkey is made on the vault's
//                   own page, vault.<root>/passkey.html, a top-level hop there
//                   and back. #btn-create on the first screen only logs in,
//                   and is disabled until the name typed is an account.
// Either way a provider with a page of its own (the local stand-in for GitHub:
// #login, #approve) is answered with the account's name; the development
// provider has no page.
const signInFlowOf = async (page) => {
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 60000 });
    return (await page.locator("#start-providers").count()) ? "provider-first" : "name-first";
};
// Answers whatever the sign-in pages (and the provider's, and the vault's) ask
// until `until()` holds: each kind of question once, the moment it is on
// screen. `log` receives what was pressed and when.
const answerSignIn = async (page, name, until, { timeout = 120000, log = [] } = {}) => {
    const done = new Set();
    const end = Date.now() + timeout;
    const once = async (what, run) => {
        if (done.has(what)) return;
        done.add(what);
        log.push({ t: Date.now(), what });
        await run().catch(() => done.delete(what));
    };
    while (!until() && Date.now() < end) {
        const s = await page
            .evaluate(() => {
                const on = (sel) => {
                    const e = document.querySelector(sel);
                    return !!e && e.getClientRects().length > 0 && !e.disabled;
                };
                return { host: location.host, approve: on("#approve") && on("#login"), providers: on("#acct-providers button"), create: on("#acct-create"), acctName: document.querySelector("#acct-name")?.value, act: on("#act") };
            })
            .catch(() => null);
        if (s) {
            const ours = s.host === ROOT || s.host.endsWith("." + ROOT);
            if (!ours && s.approve)
                await once("provider's page: name typed, approved", async () => {
                    await page.fill("#login", name);
                    await page.click("#approve");
                });
            else if (ours && s.providers) await once("provider chosen (#acct-providers)", () => page.click("#acct-providers button >> nth=0", { timeout: 5000 }));
            else if (ours && s.create && (s.acctName ?? name) !== name) await once("name typed (#acct-name)", () => page.fill("#acct-name", name));
            else if (ours && s.create) await once("name confirmed (#acct-create)", () => page.click("#acct-create", { timeout: 5000 }));
            else if (s.host === `vault.${ROOT}` && s.act) await once("vault's page: its button pressed (#act)", () => page.click("#act", { timeout: 5000 }));
        }
        await sleep(20);
    }
    return until();
};
// Starts a sign-up from the first screen; returns when the starting click has
// been made. name-first: the name is typed and the button waited for (it says
// "Sign up" once the page has asked whether the name is free) BEFORE the click.
const startSignup = async (page, flow, name) => {
    let lookupMs = null;
    if (flow === "provider-first") {
        await page.waitForSelector("#start-providers button", { state: "visible", timeout: 60000 });
    } else {
        const f0 = Date.now();
        await page.fill("#start-name", name);
        await page.waitForFunction(() => /^Sign up$/.test(document.querySelector("#btn-create-label")?.textContent.trim() ?? "") && !document.querySelector("#btn-create").disabled, null, { timeout: 10000 }).catch(() => {});
        lookupMs = Date.now() - f0;
    }
    const t0 = Date.now();
    await page.click(flow === "provider-first" ? "#start-providers button >> nth=0" : "#btn-create");
    return { t0, lookupMs };
};
// The signed-in account enters another app (the session cookie is per app).
// "Continue as <name>" is pressed if the page asks; a page that knows the
// account may go on to the app by itself. Returns the status of the app's
// document: an app the target does not have answers 404 on its subdomain.
const enterApp = async (page, name, app, patience = 60000) => {
    await page.goto(`https://supervisor.${ROOT}/sign-in.html?app=${app}&path=/`);
    const until = Date.now() + patience;
    let pressed = false;
    while (new URL(page.url()).host !== appHost(app) && Date.now() < until) {
        if (!pressed && (await page.locator(`text=Continue as ${name}`).isVisible().catch(() => false))) {
            pressed = true;
            await page.click(`text=Continue as ${name}`, { timeout: 5000 }).catch(() => (pressed = false));
        }
        await sleep(50);
    }
    if (new URL(page.url()).host !== appHost(app)) throw new Error(`${app} was not entered in ${patience / 1000} s`);
    await page.waitForLoadState("networkidle").catch(() => {});
    return page.evaluate(() => performance.getEntriesByType("navigation")[0]?.responseStatus).catch(() => undefined);
};
const newName = (prefix) => prefix + Date.now().toString(36).slice(-8).replace(/[^a-z0-9]/g, "a");

// Local chain: a new account through the sign-in page, with a passkey on a
// virtual authenticator (PRF on) and whichever provider the sign-up service
// offers first. Then the account enters each app that will be measured
// ("Continue as <name>"), because the session cookie is per app. What is
// carried into the measured contexts is described at coldSeed.
const signIn = async (apps, optionalApps = new Set()) => {
    const browser = await launch(blockRules().length ? [`--host-resolver-rules=${blockRules().join(", ")}`] : []);
    const context = await browser.newContext({ viewport: { width: 1280, height: 1000 } });
    const page = await context.newPage();
    const cdp = await context.newCDPSession(page);
    const authenticatorId = await addAuthenticator(cdp);
    let name = ACCOUNT;
    let flow = null;
    const missing = [];
    try {
        if (KEY_FILE) {
            // An existing account with a key file (the way psiber-account.mjs signs in). No transaction is sent.
            const pem = fs.readFileSync(KEY_FILE, "utf8");
            await page.goto(`https://${appHost("home")}/`);
            await page.waitForSelector("#start-name", { state: "visible", timeout: 60000 });
            flow = await signInFlowOf(page);
            await page.fill("#start-name", name);
            await page.click("#btn-create"); // provider-first: enabled once the name is found to be an account
            await page.waitForSelector('#below button:has-text("Sign in with a key file")', { timeout: 60000 });
            await page.click('#below button:has-text("Sign in with a key file")');
            await page.waitForSelector("#import-key", { timeout: 90000 });
            if (!(await page.inputValue("#import-name"))) await page.fill("#import-name", name);
            await page.fill("#import-key", pem);
            await page.click("#import-go");
        } else {
            name ??= newName("pl");
            await page.goto(`https://${appHost("home")}/`);
            flow = await signInFlowOf(page);
            await startSignup(page, flow, name);
            await answerSignIn(page, name, () => new URL(page.url()).host === appHost("home"));
        }
        await page.waitForURL((u) => u.host === appHost("home"), { timeout: 120000 });
        await page.waitForLoadState("networkidle").catch(() => {});
        for (const app of apps) {
            if (app === "home" || app === HOME_APP || app === "supervisor") continue;
            try {
                const status = await enterApp(page, name, app, optionalApps.has(app) ? 30000 : 60000);
                if (optionalApps.has(app) && status === 404) {
                    missing.push(app);
                    continue;
                }
            } catch (e) {
                if (!optionalApps.has(app)) throw e;
                missing.push(app);
                continue;
            }
            // What a page needs done once per device before it shows its content (see PAGES `setup`).
            for (const p of PAGES) if (p.app === app && p.setup) await p.setup(page, name);
        }
        await sleep(1000);
        const state = await context.storageState({ indexedDB: true });
        const { credentials } = await cdp.send("WebAuthn.getCredentials", { authenticatorId });
        const version = browser.version();
        return { name, state, credentials, version, flow, missing };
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
        // requests to a host that is not the target's (a third party, or a blocked one: see BLOCKED_HOSTS)
        externalRequests: counted.filter((x) => !isOurs(x.url)).map((x) => `${x.method} ${x.url.slice(0, 100)}: ${x.failed ? x.error : x.status}`).slice(0, 20),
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

// ---------------------------------------------------------------- flows
// Things a person does that are more than one page load: signing up, logging
// in, sending a transaction. Each is timed from the click that starts it to
// the moment its result is on screen, through the same delay as the pages,
// and split by where the time was spent: every top-level document the tab
// asked for starts a step, and a step belongs to the origin of that document
// (the sign-in page, the provider's page, the sign-up service's callback, the
// vault's page, the app).
//
// The passkey is a virtual authenticator that answers at once and the script
// presses each button the moment it is usable: these are MACHINE times, the
// floor under what a person would see. A person adds the time to read, to
// type, and to touch the fingerprint reader at every passkey prompt.
const FLOWS = [
    {
        id: "signup",
        title: "Sign-up: starting click → home page's first chain content",
        what: "a new visitor (empty browser) on the first screen; name-first: the name is typed, then the clock starts at \"Sign up\"; provider-first: the clock starts at the provider's button, and the name is confirmed on the way. Ends at the home page's first chain content (the hero heading).",
    },
    {
        id: "login",
        title: "Log-in: \"Log in\" click → home page's first chain content",
        what: "an account made a moment before in the same tab (untimed), after which everything the browser holds of the network is deleted (cookies, storage of every origin, HTTP cache) and only the passkey is left, as on a new device the passkey has been synced to. The name is typed on the first screen; the clock starts at \"Log in\". Ends at the home page's first chain content.",
    },
    {
        id: "transfer",
        title: "Transfer in the tokens2 wallet: \"Send\" click → the wallet shows it sent",
        what: `an account made a moment before in the same tab (untimed) enters tokens2, accepts the network's token and claims the 100 a sign-up is sent (untimed); the HTTP cache is emptied and tokens2.<root>/send loaded (first column) and left to go idle; 1 token to ${TRANSFER_TO}; the clock runs from the click on "Send" to the wallet moving to the token's screen, which it does when the plugin's call has returned (the transaction was accepted). Then back to the form and the same again at once.`,
    },
    {
        id: "btcwallet",
        title: "Bitcoin wallet (btcwallet.<root>)",
        optional: true,
        what: "an account made a moment before in the same tab (untimed) enters the wallet. First visit: the card \"Set up your wallet\"; from the click on its button, through the vault's page, to the wallet's overview (Balance, Receive, Send) on screen. Then, the vault unlocked (it stays so for 12 hours): the HTTP cache is emptied and the wallet loaded, navigation → overview on screen, and when its Wasm library had arrived. Then, the vault locked as when the 12 hours have run out (its unlocked cache deleted from the vault's own IndexedDB): HTTP cache emptied, load → the card \"Unlock your vault\", and from the click on its button to the overview. The wallet's public Esplora servers are blocked, so no balance arrives.",
    },
];

const classOf = (u) => {
    const h = new URL(u).host;
    if (h === `vault.${ROOT}`) return "vault";
    if (h === `supervisor.${ROOT}`) return "sign-in";
    if (h === `x-signup.${ROOT}`) return "sign-up service";
    if (isOurs(u)) return "app";
    return "provider";
};
const FLOW_CLASSES = ["sign-in", "provider", "sign-up service", "vault", "app"];

// Everything a tab asks for, on the DevTools protocol (as `load` does), the
// top-level documents among it, and the passkey's use.
const watchTab = async (context, page, profile, credentials) => {
    const cdp = await context.newCDPSession(page);
    await addAuthenticator(cdp, credentials ?? []);
    if (profile.cpu > 1) await cdp.send("Emulation.setCPUThrottlingRate", { rate: profile.cpu });
    const w = { cdp, reqs: [], docs: [], passkeys: [], inFlight: 0, lastZero: Date.now() };
    const byId = new Map();
    const finish = (id, bytes, failed) => {
        const e = byId.get(id);
        if (!e || e.end) return;
        e.end = Date.now();
        e.bytes = bytes ?? 0;
        e.failed = failed;
        if (--w.inFlight === 0) w.lastZero = e.end;
    };
    await cdp.send("Page.enable");
    const mainFrame = (await cdp.send("Page.getFrameTree")).frameTree.frame.id;
    await cdp.send("Network.enable");
    cdp.on("Network.requestWillBeSent", (ev) => {
        if (/^(data|blob|about|chrome)/.test(ev.request.url)) return;
        if (ev.redirectResponse) finish(ev.requestId, ev.redirectResponse.encodedDataLength, false);
        const e = { url: ev.request.url, method: ev.request.method, type: ev.type, start: Date.now(), doc: ev.documentURL };
        byId.set(ev.requestId, e);
        w.reqs.push(e);
        w.inFlight++;
        if (ev.type === "Document" && ev.frameId === mainFrame) {
            w.docs.push({ t: e.start, url: e.url });
            // What the document being left still had in flight is abandoned with
            // it, and the protocol does not always say so: it would be counted
            // as in flight for ever and the tab would never be seen idle.
            for (const [id, old] of byId) if (!old.end && old !== e && id !== ev.requestId) finish(id, 0, false);
        }
    });
    cdp.on("Network.requestServedFromCache", (ev) => byId.get(ev.requestId) && (byId.get(ev.requestId).cached = true));
    cdp.on("Network.responseReceived", (ev) => {
        const e = byId.get(ev.requestId);
        if (!e) return;
        e.status = ev.response.status;
        if (ev.response.fromDiskCache || ev.response.fromPrefetchCache) e.cached = true;
    });
    cdp.on("Network.loadingFinished", (ev) => finish(ev.requestId, ev.encodedDataLength, false));
    cdp.on("Network.loadingFailed", (ev) => {
        if (byId.get(ev.requestId)) byId.get(ev.requestId).error = ev.errorText;
        finish(ev.requestId, 0, true);
    });
    cdp.on("WebAuthn.credentialAdded", () => w.passkeys.push({ t: Date.now(), what: "made" }));
    cdp.on("WebAuthn.credentialAsserted", () => w.passkeys.push({ t: Date.now(), what: "used" }));
    if (profile.net) await cdp.send("Network.emulateNetworkConditions", profile.net);
    // nothing in flight for IDLE_QUIET, looked for from now on; the time of the last answer, or null
    w.idle = async (cap = IDLE_CAP) => {
        const from = Date.now();
        while (Date.now() - from < cap) {
            if (w.inFlight === 0 && Date.now() - w.lastZero >= IDLE_QUIET) return w.lastZero;
            await sleep(25);
        }
        return null;
    };
    return w;
};
const wavesOf = (xs) => {
    let n = 0,
        last = -1e9;
    for (const x of xs) {
        if (x.start - last > WAVE_GAP) n++;
        last = x.start;
    }
    return n;
};
const waveListOf = (xs, t0) => {
    const waves = [];
    let last = -1e9;
    for (const x of xs) {
        if (x.start - last > WAVE_GAP) waves.push({ at: x.start - t0, items: [] });
        last = x.start;
        waves[waves.length - 1].items.push(describeRequest(x.url, x.type, x.method));
    }
    for (const wv of waves) {
        const c = {};
        for (const i of wv.items) c[i] = (c[i] || 0) + 1;
        wv.count = wv.items.length;
        wv.items = Object.entries(c).map(([k, v]) => (v > 1 ? `${k}×${v}` : k));
    }
    return waves;
};
// What happened between t0 and t1: the steps (one per top-level document asked
// for; the first is the document the click was made on), the time and the
// requests of each origin, the passkey's use.
const account = (w, t0, t1, startUrl) => {
    const marks = [{ t: t0, url: startUrl }, ...w.docs.filter((d) => d.t > t0 && d.t <= t1)];
    const within = w.reqs.filter((x) => x.start >= t0 && x.start <= t1 && !x.cached);
    const steps = marks.map((m, i) => {
        const end = marks[i + 1]?.t ?? t1;
        const mine = within.filter((x) => x.start >= m.t && x.start < (marks[i + 1]?.t ?? Infinity));
        return { at: m.t - t0, ms: end - m.t, origin: classOf(m.url), url: m.url.replace(/[?#].*/, "").replace("https://", "").replace(`.${ROOT}`, ""), requests: mine.length, waves: wavesOf(mine), kb: +(mine.reduce((a, x) => a + (x.bytes || 0), 0) / 1024).toFixed(1) };
    });
    const by = Object.fromEntries(FLOW_CLASSES.map((c) => [c, { ms: 0, requests: 0, waves: 0, visits: 0 }]));
    let prev = null;
    for (const st of steps) {
        const b = by[st.origin];
        b.ms += st.ms;
        b.requests += st.requests;
        b.waves += st.waves;
        if (prev !== st.origin) b.visits++;
        prev = st.origin;
    }
    const toVault = within.filter((x) => new URL(x.url).host === `vault.${ROOT}`);
    return {
        ms: t1 - t0,
        steps,
        by,
        requests: within.length,
        waves: wavesOf(within),
        preflights: within.filter((x) => x.type === "Preflight" || x.method === "OPTIONS").length,
        kb: +(within.reduce((a, x) => a + (x.bytes || 0), 0) / 1024).toFixed(1),
        vaultRequests: toVault.length, // requests to the vault's origin, wherever they were made from (its page, or its hidden frame)
        vaultKb: +(toVault.reduce((a, x) => a + (x.bytes || 0), 0) / 1024).toFixed(1),
        passkeyMade: w.passkeys.filter((k) => k.what === "made" && k.t >= t0 && k.t <= t1 + 50).length,
        passkeyUsed: w.passkeys.filter((k) => k.what === "used" && k.t >= t0 && k.t <= t1 + 50).length,
        waveList: waveListOf(within, t0),
        failed: within.filter((x) => x.failed).map((x) => `${x.method} ${x.url.slice(0, 100)}: ${x.error}`).slice(0, 8),
    };
};
const HOME_MARKER = () => ({ selector: "h1[title]", url: `^https://${appHost("home").replace(/\./g, "\\.")}/` });
const bodyText = (page) => page.locator("body").innerText().then((t) => t.replace(/\s+/g, " ").slice(0, 200), () => "");

// A flow that needs the account's keys cannot run in a context seeded from
// saved storage, as the page loads do: what unlocks the keys is not in it. The
// browser will not export the CryptoKey objects kept in IndexedDB (the vault's
// 12-hour unlocked cache; the supervisor's device key), and a passkey copied
// to another tab's virtual authenticator loses its PRF secret, so the page
// falls back to asking for a password. So each run of such a flow makes an
// account of its own first, in the tab it then measures in (untimed), and
// what is called cold there is: the HTTP cache emptied, storage as sign-up
// left it.
const liveAccount = async (page, w) => {
    await page.goto(`https://${appHost("home")}/`, { timeout: TIMEOUT });
    const order = await signInFlowOf(page);
    const name = newName("pf");
    await startSignup(page, order, name);
    if (!(await answerSignIn(page, name, () => new URL(page.url()).host === appHost("home"), { timeout: 120000 }))) throw new Error("the sign-up before the flow did not reach the app");
    await page.waitForLoadState("networkidle").catch(() => {});
    await w.idle();
    return { name, order };
};
const emptyHttpCache = (w) => w.cdp.send("Network.clearBrowserCache");
// Everything this browser holds of the network, except the passkey (it is in
// the authenticator): as on a new device the passkey has been synced to.
const forgetNetwork = async (context, page, w) => {
    const origins = [...new Set(w.reqs.filter((x) => isOurs(x.url)).map((x) => new URL(x.url).origin))];
    await page.goto("about:blank");
    for (const origin of origins) await w.cdp.send("Storage.clearDataForOrigin", { origin, storageTypes: "all" });
    await context.clearCookies();
    await emptyHttpCache(w);
};
const frameHosts = (page) => [...new Set(page.frames().map((fr) => { try { return new URL(fr.url()).host.replace(`.${ROOT}`, ""); } catch { return ""; } }).filter(Boolean))];

// One run of a flow in a new context. Returns { ms, … } or { note } on failure.
const runFlow = async (f, newContext, profile) => {
    const context = await newContext(null);
    let markerAt = null,
        marker2At = null;
    context.__onMarker = (t) => (markerAt ??= t);
    context.__onMarker2 = (t) => (marker2At ??= t);
    const page = await context.newPage();
    const within = async (ms, done) => {
        const end = Date.now() + ms;
        while (!done() && Date.now() < end) await sleep(20);
        return done();
    };
    try {
        const w = await watchTab(context, page, profile, []);
        const clicks = [];
        const pressed = (t0) => clicks.map((c) => ({ at: c.t - t0, what: c.what }));
        if (f.id === "signup" || f.id === "login") {
            await page.addInitScript(inPage, HOME_MARKER());
            let name, order;
            if (f.id === "login") {
                ({ name } = await liveAccount(page, w));
                await forgetNetwork(context, page, w);
                markerAt = null;
            } else name = newName("pf");
            await page.goto(`https://${appHost("home")}/`, { timeout: TIMEOUT });
            order = await signInFlowOf(page);
            await w.idle();
            let t0, lookupMs;
            const startUrl = page.url();
            if (f.id === "signup") ({ t0, lookupMs } = await startSignup(page, order, name));
            else {
                // The name is typed and the button waited for (provider-first: it is
                // disabled until the page has found the name to be an account).
                const f0 = Date.now();
                await page.fill("#start-name", name);
                await page.waitForFunction(() => /^Log in$/.test(document.querySelector("#btn-create-label")?.textContent.trim() ?? "") && !document.querySelector("#btn-create").disabled, null, { timeout: 10000 }).catch(() => {});
                lookupMs = Date.now() - f0;
                t0 = Date.now();
                await page.click("#btn-create");
            }
            await answerSignIn(page, name, () => markerAt != null, { timeout: TIMEOUT, log: clicks });
            if (markerAt == null) return { note: `home page's content not seen in ${TIMEOUT / 1000} s (ended at ${page.url().slice(0, 90)}: ${await bodyText(page)})` };
            const a = account(w, t0, markerAt, startUrl);
            const idleAt = await w.idle();
            return { order, account: name, lookupMs, ...a, idle: idleAt != null ? idleAt - t0 : null, pressed: pressed(t0) };
        }
        if (f.id === "transfer") {
            // The form with the balance in it ("You have 100.0000"): the wallet has loaded.
            await page.addInitScript(inPage, { selector: "form", text: "You have\\s*[\\d.,]+" });
            // When the app moves to another screen without a new document.
            await page.addInitScript(() => {
                if (window !== window.top) return;
                window.__plMoves = [];
                for (const k of ["pushState", "replaceState"]) {
                    const orig = history[k];
                    history[k] = function (...a) {
                        const r = orig.apply(this, a);
                        window.__plMoves.push({ t: Date.now(), path: location.pathname });
                        return r;
                    };
                }
            });
            const { name } = await liveAccount(page, w);
            await enterApp(page, name, "tokens2");
            // Untimed: a new account has nothing of its own to send. The
            // sign-up accepts nothing for it (gofractally/psibase#2404):
            // its 100 of the network's token wait, held by genesis, until
            // it accepts the token and claims them, here, in the wallet.
            const psiRow = page.locator('main [data-testid="token-row"]', { hasText: "PSI" }).first();
            await psiRow.waitFor({ timeout: TIMEOUT });
            await claimWelcome(page, { root: ROOT, psi: Number(await psiRow.getAttribute("data-token")) });
            await w.idle();
            await emptyHttpCache(w);
            markerAt = null;
            const n0 = Date.now();
            await page.goto(`https://${appHost("tokens2")}/send`, { timeout: TIMEOUT }).catch(() => {});
            if (!(await within(TIMEOUT, () => markerAt != null))) return { note: `the send form with a balance was not seen in ${TIMEOUT / 1000} s (ended at ${page.url().slice(0, 90)}: ${await bodyText(page)})` };
            const loadMs = markerAt - n0;
            const sendOnce = async () => {
                await w.idle();
                await page.fill("#send-to", TRANSFER_TO);
                await page.fill("#send-amount", "1");
                await page.waitForSelector('form button[type="submit"]:not([disabled])', { timeout: 30000 });
                const framesBefore = frameHosts(page);
                const moves0 = await page.evaluate(() => window.__plMoves.length);
                const startUrl = page.url();
                const press = [];
                const t0 = Date.now();
                await page.click('form button[type="submit"]');
                // Sent: the wallet moves to /token/<id>. A hop to the vault's page (a
                // passkey a frame may not use) is answered on the way.
                let at = null;
                const end = Date.now() + TIMEOUT;
                while (at == null && Date.now() < end) {
                    at = await page.evaluate((n) => window.__plMoves?.slice(n).find((x) => /^\/token\/\d+/.test(x.path))?.t ?? null, moves0).catch(() => null);
                    if (at != null) break;
                    if (new URL(page.url()).host === `vault.${ROOT}`) await answerSignIn(page, name, () => new URL(page.url()).host !== `vault.${ROOT}`, { timeout: 30000, log: press });
                    if (/Could not send/.test(await page.locator("body").innerText().catch(() => ""))) break;
                    await sleep(10);
                }
                if (at == null) return { note: `not sent: ${await bodyText(page)}` };
                return { ...account(w, t0, at, startUrl), framesBefore, framesAfter: frameHosts(page), pressed: press.map((c) => ({ at: c.t - t0, what: c.what })) };
            };
            const first = await sendOnce();
            if (first.note) return { loadMs, note: "first transfer " + first.note };
            await w.idle();
            await page.goBack();
            await page.waitForSelector("#send-to", { state: "visible", timeout: 30000 });
            const second = await sendOnce();
            return { account: name, loadMs, ms: first.ms, first, second, secondMs: second.ms ?? null, firstVaultRequests: first.vaultRequests, secondVaultRequests: second.vaultRequests ?? null, firstRequests: first.requests, secondRequests: second.requests ?? null, firstPasskeyUsed: first.passkeyUsed, secondPasskeyUsed: second.passkeyUsed ?? null, ...(second.note ? { note: "second transfer " + second.note } : {}) };
        }
        if (f.id === "btcwallet") {
            const host = appHost("btcwallet");
            const here = `^https://${host.replace(/\./g, "\\.")}/`;
            // a card in place of the wallet (marker), or the wallet itself (marker 2)
            await page.addInitScript(inPage, { selector: "#root, main, body", text: "Unlock your vault|Set up your wallet", url: here });
            await page.addInitScript(inPage, { binding: "__plMarker2", selector: "#root, main, body", text: "Balance[\\s\\S]*Receive|Receive[\\s\\S]*Balance", absent: "Unlock your vault|Set up your wallet", url: here });
            const { name } = await liveAccount(page, w);
            markerAt = marker2At = null;
            const status = await enterApp(page, name, "btcwallet");
            if (status === 404) return { note: "this target has no btcwallet app" };
            const out = { account: name };
            // from a click on the card's button to the wallet being on screen
            const throughVault = async () => {
                await w.idle();
                const button = page.getByRole("button", { name: /Unlock with your passkey|Continue with your passkey/ });
                await button.waitFor({ state: "visible", timeout: 15000 });
                const startUrl = page.url();
                const log = [];
                marker2At = null;
                const t0 = Date.now();
                await button.click();
                await answerSignIn(page, name, () => marker2At != null, { timeout: TIMEOUT, log });
                if (marker2At == null) return { note: `the wallet was not on screen ${TIMEOUT / 1000} s after the click (ended at ${page.url().slice(0, 90)}: ${await bodyText(page)})` };
                return { ...account(w, t0, marker2At, startUrl), pressed: log.map((c) => ({ at: c.t - t0, what: c.what })) };
            };
            const wasmSince = (t) => {
                const xs = w.reqs.filter((x) => x.start >= t && !x.cached && new URL(x.url).host === host && new URL(x.url).pathname.endsWith(".wasm"));
                return { ms: xs.length && xs.every((x) => x.end) ? Math.max(...xs.map((x) => x.end)) - t : null, kb: Math.round(xs.reduce((s, x) => s + (x.bytes || 0), 0) / 1024) };
            };
            // 1. The first visit: "Set up your wallet" (the vault has no keys for this app yet).
            if (!(await within(TIMEOUT, () => markerAt != null || marker2At != null))) return { note: `neither a card nor the wallet was seen in ${TIMEOUT / 1000} s (${await bodyText(page)})` };
            if (marker2At == null) {
                out.firstCard = (await bodyText(page)).match(/Unlock your vault|Set up your wallet/)?.[0];
                const s = await throughVault();
                if (s.note) return { ...out, note: "first visit: " + s.note };
                out.setup = s;
                out.setupMs = s.ms;
                out.setupVaultMs = s.by.vault.ms;
            }
            // 2. The vault unlocked (it stays so for 12 hours): the wallet loaded with an empty HTTP cache.
            await w.idle();
            await emptyHttpCache(w);
            markerAt = marker2At = null;
            let n0 = Date.now();
            await page.goto(`https://${host}/`, { timeout: TIMEOUT }).catch(() => {});
            await within(TIMEOUT, () => markerAt != null || marker2At != null);
            if (marker2At == null) return { ...out, note: `after a reload the wallet was not shown (${await bodyText(page)})` };
            const shown = marker2At;
            out.ms = shown - n0;
            const idle1 = await w.idle();
            const all = w.reqs.filter((x) => x.start >= n0 && !x.cached);
            const before = all.filter((x) => x.start <= shown);
            Object.assign(out, { idle: idle1 != null ? idle1 - n0 : null, requests: before.length, waves: wavesOf(before), kb: +(before.reduce((s, x) => s + (x.bytes || 0), 0) / 1024).toFixed(1), vaultRequests: before.filter((x) => new URL(x.url).host === `vault.${ROOT}`).length, wasmMs: wasmSince(n0).ms, wasmKb: wasmSince(n0).kb, passkeyUsed: w.passkeys.filter((k) => k.t >= n0).length, frames: frameHosts(page), waveList: waveListOf(before, n0), external: w.reqs.filter((x) => !isOurs(x.url) && x.start >= n0).map((x) => `${x.method} ${x.url.slice(0, 80)}: ${x.failed ? x.error : x.status}`).slice(0, 12) });
            // 3. The vault locked, as when the 12 hours have run out: its unlocked
            // cache is deleted from the vault's own storage (IndexedDB psibase-vault),
            // the HTTP cache emptied, the wallet loaded: "Unlock your vault"; then the click.
            await page.goto(`https://vault.${ROOT}/frame.html`, { timeout: TIMEOUT }).catch(() => {});
            const locked = await page
                .evaluate(async () => {
                    const db = await new Promise((res, rej) => { const r = indexedDB.open("psibase-vault"); r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error); });
                    let n = 0;
                    await new Promise((res, rej) => {
                        const tx = db.transaction("vaults", "readwrite");
                        const c = tx.objectStore("vaults").openCursor();
                        c.onsuccess = () => {
                            const cur = c.result;
                            if (!cur) return;
                            if (cur.value.cache) {
                                const v = cur.value;
                                delete v.cache;
                                cur.update(v);
                                n++;
                            }
                            cur.continue();
                        };
                        tx.oncomplete = res;
                        tx.onerror = () => rej(tx.error);
                    });
                    db.close();
                    return n;
                })
                .catch((e) => "failed: " + e.message.split("\n")[0]);
            out.lockedVaults = locked;
            await emptyHttpCache(w);
            markerAt = marker2At = null;
            n0 = Date.now();
            await page.goto(`https://${host}/`, { timeout: TIMEOUT }).catch(() => {});
            await within(TIMEOUT, () => markerAt != null || marker2At != null);
            if (markerAt == null) return { ...out, note: `with its cache deleted (${locked}) the vault did not show as locked (${await bodyText(page)})` };
            out.lockedLoadMs = markerAt - n0;
            const u = await throughVault();
            if (u.note) return { ...out, note: "unlock: " + u.note };
            out.unlock = u;
            out.unlockMs = u.ms;
            out.unlockVaultMs = u.by.vault.ms;
            out.unlockPasskeyUsed = u.passkeyUsed;
            out.lockedTotalMs = out.lockedLoadMs + u.ms;
            return out;
        }
        return { note: "unknown flow" };
    } catch (e) {
        return { note: `${e.message.split("\n")[0]} (at ${page.url().slice(0, 90)}: ${await bodyText(page)})` };
    } finally {
        await context.close();
    }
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
// Before every repeat of a page and every run of a flow: wait for the machine
// to be quiet (the 1-minute load average under --max-load), for up to
// --max-wait seconds. A machine shared with builds is quiet in windows; the
// loads are taken in them. What the load average was at the start, and how
// much of the CPU was idle while the repeat ran, are kept with each load.
const settle = async () => {
    let waited = 0;
    for (; os.loadavg()[0] >= MAX_LOAD && waited < MAX_WAIT; waited += 5) await sleep(5000);
    return { load: +os.loadavg()[0].toFixed(2), waited, cpu: cpuTimes() };
};
const cpu0 = cpuTimes();
await sleep(1000);
meta.cpuIdleBeforePct = idleSince(cpu0);
if (meta.cpuIdleBeforePct < 50 && !flag("force")) {
    console.error(`only ${meta.cpuIdleBeforePct}% of the CPU is idle: the machine is busy and the figures would not be repeatable. Wait, or pass --force (the output will say so).`);
    process.exit(2);
}
const cpuRun = cpuTimes();

const SELF_MADE = LOCAL && !KEY_FILE; // the script signs its own account up
const flows = FLOWS.filter((f) => (FLOWS_WANTED.includes("default") ? SELF_MADE : FLOWS_WANTED.includes("all") || FLOWS_WANTED.includes(f.id)));
const optionalApps = new Set(pages.filter((p) => p.optional).map((p) => p.app));
let session = null;
const needSignIn = pages.some((p) => p.signedIn);
if (needSignIn && (LOCAL || (ACCOUNT && KEY_FILE))) {
    console.error(`signing in on ${target.origin} …`);
    session = await signIn([...new Set(pages.filter((p) => p.signedIn).flatMap((p) => [p.app, ...(p.needs ?? [])]))], optionalApps);
    meta.account = session.name;
    meta.signInOrder = session.flow;
    if (session.missing.length) console.error(`not on this target: ${session.missing.join(", ")}`);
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
    await settle();
    meta.loadAverage1m = { ...(meta.loadAverage1m ?? {}), [profileName]: +os.loadavg()[0].toFixed(2) };
    console.error(`${profileName}: 1-minute load average ${os.loadavg()[0].toFixed(2)} at the start`);
    let proxy = null,
        launchArgs = [];
    if (profile.delay > 0 && DELAY_METHOD === "proxy") {
        if (!LOCAL) throw new Error("--delay with the proxy method needs a local node (the proxy must hold the node's certificate); use --delay 0 for a remote target");
        proxy = await startProxy(profile.delay, Number(target.port || 443));
        launchArgs = [`MAP ${target.hostname} 127.0.0.1:${proxy.port}`, `MAP *.${target.hostname} 127.0.0.1:${proxy.port}`];
    }
    launchArgs = [...launchArgs, ...blockRules()];
    launchArgs = launchArgs.length ? [`--host-resolver-rules=${launchArgs.join(", ")}`] : [];
    const browser = await launch(launchArgs);
    meta.browser ??= "Chromium " + browser.version();
    const newContext = async (seed) => {
        const context = await browser.newContext({ ...profile.context, ...(seed ? { storageState: seed } : {}) });
        await context.exposeBinding("__plMarker", (_src, t) => context.__onMarker?.(t));
        await context.exposeBinding("__plMarker2", (_src, t) => context.__onMarker2?.(t)); // a flow's second condition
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
    const loadSeen = [], // the 1-minute load average at the start of each repeat of a page and each run of a flow
        idleSeen = []; // the share of the CPU that was idle while it ran
    let startedBusy = 0;
    for (const p of pages) {
        if (p.signedIn && !session) {
            rows.push({ id: p.id, title: p.title, skipped: "needs an account" });
            continue;
        }
        if (session?.missing.includes(p.app)) {
            rows.push({ id: p.id, title: p.title, skipped: `this target has no ${p.app} app` });
            continue;
        }
        const cold = [],
            warm = [];
        for (let i = 0; i < REPEATS; i++) {
            const quiet = await settle();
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
            c.loadAverage1m = w.loadAverage1m = quiet.load;
            c.cpuIdlePct = w.cpuIdlePct = idleSince(quiet.cpu);
            loadSeen.push(quiet.load);
            idleSeen.push(c.cpuIdlePct);
            if (quiet.load >= MAX_LOAD) startedBusy++;
            console.error(`${profileName} ${p.id} #${i + 1}: cold content ${c.content ?? "-"} lcp ${c.lcp ?? "-"} idle ${c.idle ?? "-"} req ${c.requests} (${(c.bytes / 1024) | 0} KB) waves ${c.waves} (proxy's: ${c.proxyWaves ?? "-"}, ${c.proxyRequestsBeforeContent ?? "-"} req) before-content ${c.requestsBeforeContent} ${JSON.stringify(c.categories)} prepared ${c.preparedPluginsBefore}->${c.preparedPluginsAfter} proxy ${c.requestsSeenByProxy ?? '-'} undelayed ${c.undelayed.length}${c.note ? " [" + c.note + "]" : ""} | warm content ${w.content ?? "-"} lcp ${w.lcp ?? "-"} idle ${w.idle ?? "-"} req ${w.requests} cached ${w.cached} waves ${w.waves} (proxy's: ${w.proxyWaves ?? "-"}, ${w.proxyRequestsBeforeContent ?? "-"} req) proxy ${w.requestsSeenByProxy ?? '-'}${w.note ? " [" + w.note + "]" : ""}`);
        }
        const sum = (loads) => {
            const flat = loads.map((l) => ({ ...l, catApp: l.categories.app ?? 0, catLoading: l.categories.loading ?? 0, catQuery: l.categories.query ?? 0, catPreflightLoading: l.categories["preflight-loading"] ?? 0, catPreflightQuery: l.categories["preflight-query"] ?? 0, queryWaves: l.categoryWaves.query ?? 0, moreMs: l.more?.ms, moreRequests: l.more?.requests }));
            return Object.fromEntries(["content", "lcp", "idle", "requests", "preflights", "cached", "bytes", "waves", "requestsBeforeContent", "wasm", "catApp", "catLoading", "catQuery", "catPreflightLoading", "catPreflightQuery", "queryWaves", "preparedPluginsBefore", "preparedPluginsAfter", "moreMs", "moreRequests", "rows", "firstPaint", "live", "paintRequests", "paintWaves", "paintOwn", "paintOther", "paintBytes"].map((k) => [k, summary(flat, k)]));
        };
        rows.push({ id: p.id, title: p.title, url: pageUrl(p), signedIn: p.signedIn, primary: p.marker ? "content" : "lcp", marker: p.marker, marks: p.marks, what: p.what, cold: { summary: sum(cold), loads: cold }, warm: { summary: sum(warm), loads: warm } });
    }
    // The flows, after the pages (the transfers change the account's balance and history).
    const flowRows = [];
    for (const f of flows) {
        const runs = [];
        for (let i = 0; i < REPEATS; i++) {
            const quiet = await settle();
            const r = await runFlow(f, newContext, profile);
            r.loadAverage1m = quiet.load;
            r.cpuIdlePct = idleSince(quiet.cpu);
            loadSeen.push(quiet.load);
            idleSeen.push(r.cpuIdlePct);
            if (quiet.load >= MAX_LOAD) startedBusy++;
            runs.push(r);
            if (/^this target has no /.test(r.note ?? "")) break;
            console.error(`${profileName} flow ${f.id} #${i + 1}: ${r.ms ?? "-"} ms${f.id === "btcwallet" ? ` (unlocked, cold HTTP cache → wallet), wasm in by ${r.wasmMs} ms (${r.wasmKb} KB), first visit ${r.setupMs ?? "-"} ms (vault ${r.setupVaultMs ?? "-"}), locked: card ${r.lockedLoadMs ?? "-"} ms + unlock ${r.unlockMs ?? "-"} ms (vault ${r.unlockVaultMs ?? "-"}), external: ${(r.external ?? []).join("; ") || "none"}` : ""}${r.secondMs != null ? `, second ${r.secondMs} ms` : ""}${r.loadMs != null ? `, page ${r.loadMs} ms` : ""}${r.by ? " " + FLOW_CLASSES.filter((c) => r.by[c].ms).map((c) => `${c} ${r.by[c].ms}`).join(", ") : ""}${r.requests != null ? ` req ${r.requests}` : ""}${r.first ? ` req ${r.first.requests}/${r.second.requests ?? "-"} to-vault ${r.first.vaultRequests}/${r.second.vaultRequests ?? "-"} passkey ${r.first.passkeyUsed}/${r.second.passkeyUsed ?? "-"}` : ""}${r.note ? " [" + r.note + "]" : ""}`);
        }
        if (/^this target has no /.test(runs[0]?.note ?? "")) {
            flowRows.push({ id: f.id, title: f.title, skipped: runs[0].note });
            continue;
        }
        const flat = runs.map((r) => ({ ...r, ...(r.by ? Object.fromEntries(FLOW_CLASSES.flatMap((c) => [[`ms:${c}`, r.by[c].ms], [`req:${c}`, r.by[c].requests]])) : {}) }));
        const keys = ["ms", "idle", "lookupMs", "requests", "waves", "preflights", "kb", "vaultRequests", "passkeyMade", "passkeyUsed", "loadMs", "secondMs", "firstRequests", "secondRequests", "firstVaultRequests", "secondVaultRequests", "firstPasskeyUsed", "secondPasskeyUsed", "wasmMs", "wasmKb", "setupMs", "setupVaultMs", "lockedLoadMs", "unlockMs", "unlockVaultMs", "unlockPasskeyUsed", "lockedTotalMs", ...FLOW_CLASSES.flatMap((c) => [`ms:${c}`, `req:${c}`])];
        flowRows.push({ id: f.id, title: f.title, what: f.what, summary: Object.fromEntries(keys.map((k) => [k, summary(flat, k)])), runs });
    }
    await browser.close();
    if (proxy) await proxy.close();
    if (loadSeen.length) {
        meta.loadAverage1mDuring = { ...(meta.loadAverage1mDuring ?? {}), [profileName]: { min: +Math.min(...loadSeen).toFixed(2), median: +median(loadSeen).toFixed(2), max: +Math.max(...loadSeen).toFixed(2), startedBusy, of: loadSeen.length } };
        meta.cpuIdleDuringLoadsPct = { ...(meta.cpuIdleDuringLoadsPct ?? {}), [profileName]: { min: Math.min(...idleSeen), median: median(idleSeen), max: Math.max(...idleSeen) } };
    }
    results.push({ profile: profileName, label: profile.label, delayMs: profile.delay, delayMethod: profile.delay ? DELAY_METHOD : null, cpuSlowdown: profile.cpu, network: profile.net, rows, flows: flowRows });
}

meta.cpuIdleDuringPct = idleSince(cpuRun);
meta.busy = Object.values(meta.cpuIdleDuringLoadsPct ?? {}).some((v) => v.median < 50);

// ---------------------------------------------------------------- report
const secs = (ms) => (ms == null ? "—" : (ms / 1000).toFixed(2));
const range = (s, f = secs) => (s.median == null ? "—" : `${f(s.median)} (${f(s.min)}–${f(s.max)})${s.n < s.of ? ` [${s.n}/${s.of}]` : ""}`);
const int = (x) => String(Math.round(x));
const kb = (x) => String(Math.round(x / 1024));
let md = `# Page load: ${meta.target} (${meta.kind})\n\n`;
md += `- node commit: \`${meta.nodeCommit}\`; script commit: \`${meta.scriptCommit}\`; date: ${meta.date}\n`;
md += `- machine: ${meta.machine}; CPU idle ${meta.cpuIdleBeforePct}% before the run; ${meta.browser}, headless\n`;
if (meta.busy) md += `- **the machine was busy with other work during this run: treat these figures as upper bounds, not as a reference**\n`;
if (meta.loadAverage1m) md += `- 1-minute load average at the start of each profile: ${Object.entries(meta.loadAverage1m).map(([k, v]) => `${k} ${v}`).join(", ")} \n- every repeat of a page and every run of a flow waits while the 1-minute load average is ${MAX_LOAD} or more (up to ${MAX_WAIT} s). At their starts it was: ${Object.entries(meta.loadAverage1mDuring ?? {}).map(([k, v]) => `${k} ${v.min}–${v.max}, median ${v.median}; ${v.startedBusy} of ${v.of} started at ${MAX_LOAD} or more after waiting`).join("; ")}. Share of the CPU idle while they ran: ${Object.entries(meta.cpuIdleDuringLoadsPct ?? {}).map(([k, v]) => `${k} ${v.min}–${v.max}%, median ${v.median}%`).join("; ")} (each load has both figures in the JSON)\n`;
if (meta.account) md += `- account: \`${meta.account}\`${KEY_FILE ? " (signed in by importing its key file)" : " (signed up by this script: a new account)"}; sign-in order of this target: ${meta.signInOrder ?? "?"}; prepared-plugin cache of a cold context: ${PREPARED}\n`;
if (BLOCKED_HOSTS.length) md += `- hosts made unresolvable in the browser (nothing was sent to them): ${BLOCKED_HOSTS.join(", ")}\n`;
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
    if (r.flows?.length) {
        const n = (x) => (x.median == null ? "—" : x.min === x.max ? int(x.median) : `${int(x.median)} (${int(x.min)}–${int(x.max)})`);
        const nearest = (fl, key = "ms") => [...fl.runs].filter((x) => x[key] != null).sort((a, b) => Math.abs(a[key] - fl.summary[key].median) - Math.abs(b[key] - fl.summary[key].median))[0];
        md += `\n### Flows\n\nSeconds, median (min–max) of ${meta.repeats} runs, each in a new browser context, through the same delay as the pages. **Machine time**: the passkey is a virtual authenticator that answers at once and every button is pressed the moment it is usable; a person adds reading, typing and a touch at each passkey prompt. A step is the time from one top-level document being asked for to the next, and belongs to the origin of that document.\n\n`;
        const signs = r.flows.filter((fl) => !fl.skipped && (fl.id === "signup" || fl.id === "login"));
        if (signs.length) {
            md += `| Flow | Total | Worst | on the sign-in pages | on the provider's page | sign-up service's callback | on the vault's page | the app, to its content | then network idle | requests / waves | requests on the vault's page | passkey made / used |\n|---|---|---|---|---|---|---|---|---|---|---|---|\n`;
            for (const fl of signs) {
                const q = fl.summary;
                md += `| ${fl.title} | **${range(q.ms)}** | ${secs(q.ms.max)} | ${range(q["ms:sign-in"])} | ${range(q["ms:provider"])} | ${range(q["ms:sign-up service"])} | ${range(q["ms:vault"])} | ${range(q["ms:app"])} | ${range(q.idle)} | ${n(q.requests)} / ${n(q.waves)} | ${n(q["req:vault"])} | ${n(q.passkeyMade)} / ${n(q.passkeyUsed)} |\n`;
            }
            md += `\nSign-in order found on this target: **${meta.signInOrder ?? signs[0].runs[0]?.order ?? "?"}**. Time before the clock starts, from the name being typed to the button being ready (the page asks whether the name is an account): ${signs.map((fl) => `${fl.id} ${fl.summary.lookupMs.median == null ? "none (the click comes first)" : n(fl.summary.lookupMs) + " ms"}`).join("; ")}.\n`;
            for (const fl of signs) {
                const pick = nearest(fl);
                if (!pick) continue;
                md += `\n**${fl.title}** — the run nearest the median (${secs(pick.ms)} s), step by step (start ms, duration ms, origin, document, requests / waves):\n\n\`\`\`\n`;
                for (const st of pick.steps) md += `@${String(st.at).padStart(6)} ms ${String(st.ms).padStart(6)} ms  ${st.origin.padEnd(16)} ${st.url.slice(0, 60).padEnd(60)} ${st.requests} / ${st.waves}\n`;
                md += `pressed: ${pick.pressed.map((c) => `@${c.at} ${c.what}`).join("; ") || "nothing after the first click"}\n\`\`\`\n`;
            }
        }
        const tx = r.flows.find((fl) => !fl.skipped && fl.id === "transfer");
        if (tx) {
            const q = tx.summary;
            md += `\n| Flow | /send cold, to the form with the balance | First transfer | Worst | Second transfer | Worst | requests: first / second | of them to the vault's origin: first / second | passkey used: first / second |\n|---|---|---|---|---|---|---|---|---|\n`;
            md += `| ${tx.title} | ${range(q.loadMs)} | **${range(q.ms)}** | ${secs(q.ms.max)} | **${range(q.secondMs)}** | ${secs(q.secondMs.max)} | ${n(q.firstRequests)} / ${n(q.secondRequests)} | ${n(q.firstVaultRequests)} / ${n(q.secondVaultRequests)} | ${n(q.firstPasskeyUsed)} / ${n(q.secondPasskeyUsed)} |\n`;
            const pick = nearest(tx);
            if (pick?.first) {
                md += `\nFrames in the tab before the first transfer: ${pick.first.framesBefore.join(", ")}; after it: ${pick.first.framesAfter.join(", ")}.\n`;
                for (const [label, a] of [["first", pick.first], ["second", pick.second]]) {
                    if (!a?.waveList) continue;
                    md += `\n**The ${label} transfer** of the run nearest the median (${secs(a.ms)} s), wave by wave:\n\n\`\`\`\n`;
                    for (const wv of a.waveList) md += `@${String(wv.at).padStart(6)} ms  ${String(wv.count).padStart(3)}  ${wv.items.join(" ").slice(0, 260)}\n`;
                    md += "```\n";
                }
            }
        }
        const btc = r.flows.find((fl) => !fl.skipped && fl.id === "btcwallet");
        if (btc) {
            const q = btc.summary;
            md += `\n**${btc.title}**\n\n| State of the vault | What is timed | Median (min–max) | Worst | of it on the vault's page |\n|---|---|---|---|---|\n`;
            if (q.setupMs.median != null) md += `| no keys for this app yet (first visit) | click on "Continue with your passkey" → the wallet on screen | ${range(q.setupMs)} | ${secs(q.setupMs.max)} | ${range(q.setupVaultMs)} |\n`;
            else md += `| as sign-up left it (first visit) | no card was shown: the vault made at sign-up was unlocked and the wallet came up at once | | | |\n`;
            md += `| unlocked (within 12 hours of the passkey's last use) | navigation, HTTP cache empty → the wallet on screen | **${range(q.ms)}** | ${secs(q.ms.max)} | no visit; ${n(q.vaultRequests)} requests to the vault's origin (its frame) |\n`;
            md += `| unlocked | … → its Wasm library (${n(q.wasmKb)} KB) in | ${range(q.wasmMs)} | ${secs(q.wasmMs.max)} | |\n`;
            md += `| unlocked | … → network idle | ${range(q.idle)} | ${secs(q.idle.max)} | |\n`;
            md += `| locked (the 12 hours over) | navigation, HTTP cache empty → the card "Unlock your vault" | ${range(q.lockedLoadMs)} | ${secs(q.lockedLoadMs.max)} | |\n`;
            md += `| locked | click on "Unlock with your passkey" → the wallet on screen (passkey used ${n(q.unlockPasskeyUsed)}×) | ${range(q.unlockMs)} | ${secs(q.unlockMs.max)} | ${range(q.unlockVaultMs)} |\n`;
            md += `| locked | the two together | **${range(q.lockedTotalMs)}** | ${secs(q.lockedTotalMs.max)} | |\n`;
            md += `\nUnlocked load: ${n(q.requests)} requests in ${n(q.waves)} waves, ${n(q.kb)} KB before the wallet was on screen; passkey used ${n(q.passkeyUsed)}× during it.\n`;
            const pick = nearest(btc);
            if (pick) {
                md += `\nThe unlocked load nearest the median (${secs(pick.ms)} s), wave by wave (frames in the tab afterwards: ${pick.frames.join(", ")}):\n\n\`\`\`\n`;
                for (const wv of pick.waveList) md += `@${String(wv.at).padStart(6)} ms  ${String(wv.count).padStart(3)}  ${wv.items.join(" ").slice(0, 260)}\n`;
                md += "```\n";
                for (const [label, a] of [["first visit, after the click", pick.setup], ["unlock, after the click", pick.unlock]]) {
                    if (!a?.steps) continue;
                    md += `\nThe same run's ${label}, step by step (start ms, duration ms, origin, document, requests / waves):\n\n\`\`\`\n`;
                    for (const st of a.steps) md += `@${String(st.at).padStart(6)} ms ${String(st.ms).padStart(6)} ms  ${st.origin.padEnd(16)} ${st.url.slice(0, 60).padEnd(60)} ${st.requests} / ${st.waves}\n`;
                    md += `pressed: ${a.pressed.map((c) => `@${c.at} ${c.what}`).join("; ") || "nothing after the click"}\n\`\`\`\n`;
                }
                md += `\nRequests to hosts outside the target during that unlocked load (blocked hosts fail at once, nothing is sent): ${pick.external.join("; ") || "none"}\n`;
            }
        }
        const failed = r.flows.filter((fl) => !fl.skipped).flatMap((fl) => fl.runs.filter((x) => x.note).map((x) => `${fl.id}: ${x.note}`));
        if (failed.length) md += `\nRuns that did not complete: ${failed.join("; ")}\n`;
        md += `\nWhat each flow is:\n\n`;
        for (const fl of r.flows) md += `- ${fl.title}: ${fl.skipped ? "not measured: " + fl.skipped : fl.what}\n`;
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
