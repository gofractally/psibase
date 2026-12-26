// Runs any of the browser suites AS IN A BROWSER THAT KEEPS THE VAULT'S
// STORAGE APART UNDER EACH SITE (Safari: gofractally/psibase#2376), in
// Chromium, which does not. It is loaded before the suite:
//
//   VAULT_PARTITIONED=1 node --import ./partitioned.mjs <suite>.mjs <port>
//
// and changes nothing in the suite's file. What it does, to every browser
// context a suite makes:
//
// - VAULT_PARTITIONED=1: before any script of a page or frame of the
//   vault's origin runs, the vault's own test switch is set in that
//   origin's localStorage (Vault ui/src/place.ts `SWITCH`). The vault's
//   frames then keep what they store per top-level origin, as Safari makes
//   them, and do not see what the vault's own pages stored.
// - FRAMES_PARTITIONED=1 (with VAULT_PARTITIONED=1): the same for EVERY
//   origin's frames, the supervisor's among them: a frame under a page of
//   another origin keeps localStorage, IndexedDB, broadcast channels, locks
//   and shared workers apart per top-level origin, and apart from its own
//   origin's pages. Cookies stay one, as they are in Safari.
// - VAULT_APPROVE=1: where the vault's own page stops and asks whether an
//   app may use an account (`/grant.html`: it asks whenever the sign-in
//   page went on by itself), the control is pressed once it is active. The
//   suites written before that page existed do not know of it; the suite
//   that is about it (Supervisor ui/e2e/partition.mjs) does not use this.
// - VAULT_OLD_SUITE=1 (and with VAULT_APPROVE): for a suite that takes "on
//   the app's host" for "arrived at the app": see `notTheApp`, below.
// - VAULT_TRANSIT_STANDIN=1: `/common/transit/<slot>` on the vault's host
//   is answered here, from memory, per context: FOR A NODE THAT DOES NOT
//   HAVE THE ROUTES YET (gofractally/psibase#2380). It keeps the value
//   where no page's script can read it and gives it up once, as the node's
//   cookie does; it is not the node's code and proves nothing about it.
//
// - VAULT_ENTER_STANDIN=1: for the node's ENTERING PAGE on a test network
//   that is on a port of its own, where the node's does not work yet. The
//   page and its script are the node's own answers; what is put right in
//   them is said where it is done, below: the network's host with its
//   port, and the vault's frame's document, which the node refuses a page
//   of an app's host.
//
// - VAULT_PARTITIONED=1 or FRAMES_PARTITIONED=1: the browser is told to free
//   what its pages no longer use after every few page loads: see
//   `collectingGarbage`, below, for why a Chromium that plays Safari needs it.
//
// It changes how the suite's browser is launched, so it has to take the SAME
// `playwright-core` the suite uses. PLAYWRIGHT_CORE: a directory that holds
// node_modules/playwright-core, for a suite that takes that variable too
// (nothing is installed or downloaded). Not set: found from this file's own
// folder upwards, so the file is then beside the `node_modules` the suite
// uses. Required, not imported: the one object, whoever asks for it and
// however (a suite that imports the package gets the same one).
import { createRequire } from "node:module";
import path from "node:path";

const { chromium } = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : import.meta.url)("playwright-core");

const SWITCH = "psibase-vault.test.partitioned";
const on = (name) => process.env[name] === "1";

/**
 * FRAMES_PARTITIONED=1: every origin, when it is FRAMED under a page of another
 * origin, keeps its storage apart for each top-level origin, and apart from
 * what its own pages keep, as Safari does (gofractally/psibase#2376:
 * localStorage, IndexedDB, BroadcastChannel, Web Locks and shared workers
 * were seen apart there; cookies are one everywhere). The vault's own test
 * switch does this for the vault alone; this does it for the supervisor's
 * frame too. Runs in each frame before its scripts. It does not reach into
 * workers: what a worker stores itself is still shared.
 */
const storagePerTopLevelPage = () => {
    try {
        if (window.top === window) return;
    } catch {
        // A frame may always compare itself with the top: nothing to catch in practice.
    }
    // (The vault keeps itself apart by its own switch, which its workers follow; this script does not reach workers.)
    if (location.hostname.startsWith("vault.")) return;
    const above = location.ancestorOrigins;
    const top = above && above.length ? above[above.length - 1] : "unknown";
    if (top === location.origin) return;
    const mark = `{${top}}`;
    const ls = window.localStorage;
    const S = Storage.prototype;
    const mine = (k) => typeof k === "string" && k.startsWith(mark);
    // The vault's own test switch is read by its frame as it is (its workers
    // store things themselves, where this script does not reach, and the
    // switch is what keeps those apart).
    const m = (k) => (String(k).startsWith("psibase-vault.test.") ? "" : mark) + k;
    const { getItem, setItem, removeItem, key, clear } = S;
    const length = Object.getOwnPropertyDescriptor(S, "length").get;
    const keys = (st) => Array.from({ length: length.call(st) }, (_, i) => key.call(st, i)).filter(mine);
    S.getItem = function (k) { return this === ls ? getItem.call(this, m(k)) : getItem.call(this, k); };
    S.setItem = function (k, v) { return this === ls ? setItem.call(this, m(k), v) : setItem.call(this, k, v); };
    S.removeItem = function (k) { return this === ls ? removeItem.call(this, m(k)) : removeItem.call(this, k); };
    S.key = function (i) { return this === ls ? (keys(this)[i] ?? null)?.slice(mark.length) ?? null : key.call(this, i); };
    S.clear = function () { if (this !== ls) return clear.call(this); for (const k of keys(this)) removeItem.call(this, k); };
    Object.defineProperty(S, "length", { configurable: true, get() { return this === ls ? keys(this).length : length.call(this); } });
    const F = IDBFactory.prototype;
    const { open, deleteDatabase, databases } = F;
    F.open = function (name, ...rest) { return open.call(this, mark + name, ...rest); };
    F.deleteDatabase = function (name, ...rest) { return deleteDatabase.call(this, mark + name, ...rest); };
    if (databases) F.databases = async function () { return (await databases.call(this)).filter((d) => mine(d.name)).map((d) => ({ ...d, name: d.name.slice(mark.length) })); };
    const BC = window.BroadcastChannel;
    // Not the channel of the walks' own helper for Playwright's WebKit (Supervisor ui/e2e/first-contact.mjs, and
    // the same lines in Home ui/e2e/safari-walk.mjs): there the supervisor's shared worker gets no answer from a
    // host no document has asked, and the helper has a document ask it, told over that channel by lines put before
    // the worker's script. This script does not reach workers, so with the name kept apart here and not there the
    // frame never hears the worker, the worker's request fails again after the helper's wait, and the page says it
    // cannot reach the app whose plugin that was (Home: "Can't reach the App Store"). The channel is a walk's tool
    // and no page's: nothing of a page is shared by leaving its name as it is. (This file runs Chromium, where
    // the helper does nothing; the script is what a WebKit rig borrows to play Safari's storage.)
    const walks = (name) => name === "walk-first-contact";
    if (BC) window.BroadcastChannel = class extends BC { constructor(name) { super(walks(name) ? name : mark + name); } };
    const SW = window.SharedWorker;
    if (SW) window.SharedWorker = class extends SW { constructor(url, o) { super(url, typeof o === "string" ? mark + o : { ...(o ?? {}), name: mark + (o?.name ?? "") }); } };
    const L = window.LockManager?.prototype;
    if (L) {
        const { request } = L;
        // Not the lock a supervisor frame holds for its host of client plugins to see that the frame
        // lives (Supervisor host/frame.ts `shared`): the host is a shared worker, which this script
        // does not reach, and it asks for that lock by the name the frame told it. Kept apart here
        // and not there, the host is granted it at once, takes the frame for gone, and signs nothing
        // for its pages ("the page that asked for this is gone"). The name is a random one of the
        // frame's own, so nothing is shared by leaving it as it is; in Safari the worker and the
        // lock are in the same partition.
        const whole = (name) => typeof name === "string" && name.startsWith("psibase-client-host-frame:");
        L.request = function (name, ...rest) { return request.call(this, whole(name) ? name : mark + name, ...rest); };
    }
};

/**
 * CHROMIUM PLAYING SAFARI RUNS OUT OF ROOM FOR COMPILED CODE, and a tab dies:
 * "Page crashed", and in the browser's log `V8 javascript OOM
 * (CALL_AND_RETRY_LAST)` from a script engine 0.7 s old with half a megabyte
 * of heap. flows.mjs's x4-stale-tab-send ended so in three full runs of five;
 * switching the wallet's account over and over in one tab ends so at the 49th
 * switch, every time. What was measured (Chromium 1255, arm64):
 *
 * - Every page a tab leaves is garbage its process keeps until the page's
 *   script engine next collects: for one switch of account, 23 MB of heap,
 *   15 MB of buffers and about 10 MB of COMPILED CODE. Nothing is leaked: one
 *   collection takes 540 MB of heap back to 34 MB.
 * - A tab's pages and frames are all of one site (the network's root), so one
 *   process and one engine serve every page the tab loads, and the engine
 *   collects by itself only when its heap passes about 520 MB.
 * - In Chromium the engines of a process (the page's, and each worker's)
 *   share ONE region for compiled code, which holds about 250 MB here (a page
 *   that does nothing but make code stops at 252 MB). At 20 switches the
 *   page's engine holds 198 MB of code: the region fills at about the time
 *   the heap reaches its own limit.
 * - The page's engine, finding either full, collects and goes on (the 23rd
 *   switch). A WORKER that starts when the region is full cannot be given
 *   room for code, has nothing of its own to collect, and the browser ends
 *   the whole process. That is the browser's, with nothing of psibase loaded:
 *   a page holding 252 MB of code that starts a worker which calls into a
 *   wasm module dies at once (`V8 process OOM
 *   (WasmTurboshaftWrapperCompilationJob::FinalizeJobImpl)`).
 * - Where a framed origin's storage is kept apart, every page of an app has
 *   the vault's frame, and that frame starts a worker: a new engine in the
 *   tab's process with every load. As any browser (storage shared) an app's
 *   page has no vault frame and no worker, and the same ninety switches
 *   pass, the page's engine collecting by itself three times on the way.
 *
 * So it is this file's making: Chromium, with what the product does only in a
 * browser that is not Chromium. What is done about it: after every few loads
 * of a tab, that tab's engine is told to collect. With it the ninety switches
 * pass with the heap at 38 MB and 7 MB of code throughout. The pages are not
 * touched, and nothing is tried twice.
 *
 * NOT SHOWN BY THIS: that Safari itself keeps a tab alive through as many
 * loads (that needs Safari), and that no Chromium-based browser ever takes
 * the product's kept-apart path, where a tab would die as above after about a
 * hundred page loads without a collection.
 */
const COLLECT_EVERY = 6;
const collectingGarbage = (context) => (page) => {
    let session;
    let loads = 0;
    page.on("framenavigated", (frame) => {
        if (frame !== page.mainFrame() || !frame.url().startsWith("https://")) return;
        if (++loads % COLLECT_EVERY) return;
        // (One session for the page's life, never detached: a session that is detached takes a
        // suite's passkey device with it.)
        session ??= context.newCDPSession(page);
        void session.then((cdp) => cdp.send("HeapProfiler.collectGarbage")).catch(() => undefined);
    });
};

const prepare = async (context) => {
    if (on("FRAMES_PARTITIONED")) await context.addInitScript(storagePerTopLevelPage);
    if (on("VAULT_PARTITIONED"))
        await context.addInitScript((key) => {
            if (!location.hostname.startsWith("vault.")) return;
            try {
                localStorage.setItem(key, "1");
            } catch {
                // No storage here.
            }
        }, SWITCH);
    if (on("VAULT_APPROVE") || on("VAULT_OLD_SUITE")) {
        context.pages().forEach(notTheApp);
        context.on("page", notTheApp);
    }
    if (on("VAULT_APPROVE")) {
        const watch = (page) =>
            page.on("framenavigated", (frame) => {
                if (frame !== page.mainFrame()) return;
                let at;
                try {
                    at = new URL(frame.url());
                } catch {
                    return;
                }
                if (!at.hostname.startsWith("vault.") || at.pathname !== "/grant.html") return;
                page.locator("#act:not([hidden]):not([disabled])")
                    .click({ timeout: 20000 })
                    .catch(() => undefined);
            });
        context.pages().forEach(watch);
        context.on("page", watch);
    }
    if (on("VAULT_TRANSIT_STANDIN")) {
        const kept = new Map();
        // (As the node does: ending the vault's host's session clears what is in transit for it.)
        await context.route(/^https:\/\/vault\.[^/]+\/common\/end-session$/, (route) => {
            kept.clear();
            return route.continue();
        });
        await context.route(/^https:\/\/vault\.[^/]+\/common\/transit\/[a-z]{1,16}(\/take)?$/, async (route) => {
            const request = route.request();
            const url = new URL(request.url());
            const [, , , slot, take] = url.pathname.split("/");
            if (request.headers()["origin"] !== url.origin) return route.fulfill({ status: 403, body: "" });
            if (!take && request.method() === "PUT") {
                kept.set(slot, request.postData() ?? "");
                return route.fulfill({ status: 204, body: "" });
            }
            if (take && request.method() === "POST") {
                const value = kept.get(slot);
                kept.delete(slot);
                return value === undefined
                    ? route.fulfill({ status: 404, body: "" })
                    : route.fulfill({ status: 200, contentType: "text/plain", headers: { "Cache-Control": "no-store" }, body: value });
            }
            return route.fulfill({ status: 405, body: "" });
        });
    }
    if (on("VAULT_ENTER_STANDIN")) {
        // What the node gets wrong on a network that is not on the default
        // port, put right in its own answer: the network's host in the page
        // (`data-root`, from which the page's script makes the vault's and
        // the sign-in page's addresses) and in its content policy
        // (`frame-src`) lack the port.
        const attr = (v) => v.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
        const parts = (url) => {
            const [app, ...rest] = url.host.split(".");
            return { app, root: rest.join(".") };
        };
        const withPort = async (reply, root) => {
            const bare = root.replace(/:\d+$/, "");
            const headers = {};
            for (const h of reply.headersArray()) {
                const name = h.name.toLowerCase();
                if (name === "content-length" || name === "content-encoding") continue;
                const value = name === "content-security-policy" ? h.value.replace(`frame-src vault.${bare};`, `frame-src vault.${root};`) : h.value;
                headers[name] = name in headers ? `${headers[name]}\n${value}` : value;
            }
            const body = (await reply.text()).replace(`data-root="${attr(bare)}"`, `data-root="${attr(root)}"`);
            return { status: reply.status(), headers, body };
        };
        // The entering page, asked for by its address (the page's own "Try
        // again", the sign-in page sending a visitor round) or posted to (the
        // sign-in page's last step): the node's answer, with the port.
        await context.route(/^https:\/\/[a-z][a-z0-9-]*\.[^/]+\/common\/enter(\?.*)?$/, async (route) => {
            const url = new URL(route.request().url());
            const reply = await route.fetch({ maxRedirects: 0 });
            if (reply.status() !== 200) return route.fulfill({ response: reply });
            return route.fulfill(await withPort(reply, parts(url).root));
        });
        // The vault's frame in the entering page. The node refuses a page of
        // one subdomain asking another's host (gofractally/psibase#2328), and
        // the entering page is on the app's: the frame's document is asked
        // for here without the label that says where the request came from.
        await context.route(/^https:\/\/vault\.[^/]+\/enter\.html$/, async (route) => {
            const headers = { ...route.request().headers() };
            delete headers["sec-fetch-site"];
            return route.fulfill({ response: await route.fetch({ headers }) });
        });
        // The gate's redirect to the entering page. (A request that follows a
        // redirect is not offered to a route, so the node's page, which has
        // to be put right, would pass unseen.)
        await context.route(
            (url) => /^[a-z][a-z0-9-]*\./.test(url.host) && !/^(vault|supervisor)\./.test(url.host) && !url.pathname.startsWith("/common/"),
            async (route) => {
                const request = route.request();
                if (!request.isNavigationRequest() || request.method() !== "GET") return route.fallback();
                const framed = request.frame().parentFrame() !== null;
                const url = new URL(request.url());
                // (Asked first without following a redirect: a session cookie may be there and no longer be taken.)
                // A browser the node takes for somebody on this host is not sent to the entering page:
                // nothing to stand in for, and its request is let go as it is. (The node is asked who it
                // takes the browser for: a session cookie may be there and no longer be taken.)
                if ((await context.cookies(url.origin)).some((c) => c.name === "__Host-SESSION" && c.value)) {
                    const who = await context.request.get(`${url.origin}/common/whoami`, { timeout: 10000 }).then((r) => r.json()).catch(() => undefined);
                    if (who?.account) return route.continue();
                }
                const reply = await route.fetch({ maxRedirects: 0, timeout: 15000 }).catch(() => undefined);
                const to = reply?.headers()["location"] ?? "";
                // (Anything else is the node's to answer, asked again as the browser asks it.)
                if (!reply || reply.status() !== 302 || !to.startsWith("/common/enter?")) return route.continue();
                // The redirect, made by the page instead of by the answer: the
                // address it leads to is then asked for as a request of its own,
                // which the route above answers.
                // AN APP'S PAGE IN A FRAME (Supervisor's prompt page frames the app that asks): the node
                // sends that to the entering page too, which refuses to be framed, so the frame stays
                // empty. Here it is sent where the gate sent it before there was an entering page: the
                // sign-in page, with the app and the path.
                const target = framed
                    ? `https://supervisor.${parts(url).root}/sign-in.html?${new URLSearchParams({ app: parts(url).app, path: new URLSearchParams(to.slice(to.indexOf("?") + 1)).get("path") ?? "/" })}`
                    : to;
                if (!framed) request.frame().page().standsInAt = url.href;
                const cookies = reply.headersArray().filter((h) => h.name.toLowerCase() === "set-cookie").map((h) => h.value);
                return route.fulfill({
                    status: 200,
                    contentType: "text/html",
                    headers: { "Cache-Control": "no-store", ...(cookies.length ? { "set-cookie": cookies.join("\n") } : {}) },
                    body: `<!doctype html><meta charset="utf-8"><meta http-equiv="refresh" content="0;url=${attr(target)}"><title>Signing in</title>`,
                });
            },
        );
    }
};

/**
 * The suites written before the entering page existed take "the tab is on
 * the app's host" for "the visitor has arrived at the app". The entering
 * page is on the app's host. For them (VAULT_APPROVE, the same suites),
 * `page.url()` says the entering page's address with the host of no app
 * while the tab is there, so that they go on waiting as they did while the
 * tab was on the sign-in page.
 */
const notTheApp = (page) => {
    const url = page.url.bind(page);
    page.on("framenavigated", (frame) => {
        if (frame === page.mainFrame() && frame.url() !== page.standsInAt) page.standsInAt = undefined;
    });
    page.url = () => {
        const at = url();
        try {
            const u = new URL(at);
            // (And while it shows this file's own redirecting page, which is at the address that was asked for.)
            if (u.pathname === "/common/enter" || page.standsInAt === at) return `${u.protocol}//entering.invalid${u.pathname}${u.search}`;
        } catch {
            // Not an address.
        }
        return at;
    };
};

const launch = chromium.launch.bind(chromium);
chromium.launch = async (...args) => {
    // (A page answered by this file has no network address for the browser
    // to place: its frame of the vault, on this computer, would be refused
    // as a public page reaching into a local network. Only for the stand-in.)
    if (on("VAULT_ENTER_STANDIN"))
        args[0] = { ...(args[0] ?? {}), args: [...(args[0]?.args ?? []), "--disable-features=LocalNetworkAccessChecks,BlockInsecurePrivateNetworkRequests"] };
    const browser = await launch(...args);
    const newContext = browser.newContext.bind(browser);
    browser.newContext = async (...options) => {
        const context = await newContext(...options);
        await prepare(context);
        if (on("VAULT_PARTITIONED") || on("FRAMES_PARTITIONED")) {
            const collect = collectingGarbage(context);
            context.pages().forEach(collect);
            context.on("page", collect);
        }
        return context;
    };
    return browser;
};
