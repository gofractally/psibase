// Shared by the dock's browser scripts: a visitor with a virtual passkey, the steps through sign-up, and what a
// frame did.
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=<ca.pem> [PLAYWRIGHT_CORE=<dir>] node <script>.mjs <port>
// PLAYWRIGHT_CORE: a directory that holds node_modules/playwright-core (nothing is installed or downloaded), so that a
// walk is run from where it is kept. Not set: found from this file's own folder upwards, as an import is (a walk run
// from a flat copy beside a node_modules).
import fs from "node:fs";
import https from "node:https";
import os from "node:os";
import path from "node:path";
import tls from "node:tls";
import { createHash } from "node:crypto";
import { createRequire } from "node:module";

// (Required, not imported: the one object every file of a run takes its browsers from, wherever each file is kept. A
// file loaded before the walk that changes how a browser is launched, Vault/e2e/partitioned.mjs, changes this one.)
const { chromium, webkit } = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : import.meta.url)("playwright-core");

export const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
export const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
export const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
export const originOf = (app) => `https://${app}.${root}`;
export const WWW = originOf("www");
export const HOME = originOf("home");
/**
 * WHETHER THIS NODE MAKES NEW ACCOUNTS, as its sign-up service says to anybody (`x-signup`'s `/status`): a node whose
 * operator has not opened sign-up there (one that joined a network, say) does not, and a walk that needs a new
 * account cannot be walked on it. `{ open, providers, ... }`; `creates`: plainly open, with a way offered.
 */
export const signUpStatus = () =>
    new Promise((resolve, reject) => {
        const name = process.env.PSIBASE_HOST ?? "psibase.localhost";
        const ca = process.env.PSIBASE_CA ? fs.readFileSync(path.join(process.env.PSIBASE_CA, "ca.pem")) : undefined;
        https
            .get({ host: "127.0.0.1", port: Number(port), servername: `x-signup.${name}`, path: "/status", ca, headers: { Host: `x-signup.${root}`, Accept: "application/json" } }, (reply) => {
                let text = "";
                reply.on("data", (chunk) => (text += chunk));
                reply.on("end", () => {
                    try {
                        const status = JSON.parse(text);
                        resolve({ ...status, creates: status.open === true && Array.isArray(status.providers) && status.providers.length > 0 });
                    } catch {
                        reject(new Error(`the sign-up service's /status answered ${reply.statusCode}: ${text.slice(0, 200)}`));
                    }
                });
            })
            .on("error", (e) => reject(new Error(`the sign-up service's /status could not be asked: ${e.message}`)));
    });
/**
 * FOR A WALK WHOSE EVERY STEP NEEDS A NEW ACCOUNT, before its first step: on a node that makes none (`signUpStatus`)
 * the walk says so, that none of its steps was RUN here, and ends with 2 ("cannot be run here"), not with a failure
 * of a step that could never hold. (visitor.mjs has steps that need no account: it asks `signUpStatus` itself.)
 */
export const needsNewAccounts = async (walk) => {
    const status = await signUpStatus();
    if (status.creates) return;
    console.log(`SIGN-UP IS CLOSED ON THIS NODE (its sign-up service says ${JSON.stringify({ open: status.open, providers: status.providers })}): every step of ${walk} needs a new account, and NONE WAS RUN here.`);
    process.exit(2);
};

export const shots = process.env.SHOTS ?? "/tmp/home-dock/shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
// (A page this suite serves itself at another host, to frame an app's page from, is "public" to Chromium while the
// node is on this machine; its request to the node would be stopped by the browser before the node could refuse it.)
// A NODE WHOSE CERTIFICATE IS OF A CA THAT IS IN NO KEYCHAIN (PSIBASE_CA: that CA's DIRECTORY, which holds its
// certificate as ca.pem: the one meaning the name has in every tool here, boot-chain.sh, check-app,
// psicl-drivers.sh, production-walk.mjs. A file is not taken in its place.) The node's
// own certificate is asked of the node and CHECKED AGAINST THAT CA here (node's TLS; a certificate the CA did not sign
// ends the run); this headless browser alone is then told that certificate's public key, and that every name under
// the network's is this machine and no other name is anywhere (nothing is asked of a name server).
const pinned = async () => {
    const dir = process.env.PSIBASE_CA;
    if (!dir) return [];
    const ca = path.join(dir, "ca.pem");
    if (!fs.existsSync(ca) || !fs.statSync(ca).isFile()) throw new Error(`PSIBASE_CA is ${dir}, and there is no certificate at ${ca}: PSIBASE_CA names the DIRECTORY of the certificate authority (the one that holds ca.pem), not a file`);
    const name = process.env.PSIBASE_HOST ?? "psibase.localhost";
    // (Checked by node's own TLS, against that CA alone and for the name asked: the `openssl` of macOS is
    // LibreSSL, whose s_client has no -verify_hostname.)
    const der = await new Promise((resolve, reject) => {
        const socket = tls.connect({ host: "127.0.0.1", port: Number(port), servername: `home.${name}`, ca: fs.readFileSync(ca) }, () => {
            const key = socket.getPeerX509Certificate().publicKey.export({ type: "spki", format: "der" });
            socket.end();
            resolve(key);
        });
        socket.on("error", (e) => reject(new Error(`the node's certificate is not of the CA ${ca} for home.${name}: ${e.message}`)));
    });
    return [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, `--host-resolver-rules=MAP ${name} 127.0.0.1, MAP *.${name} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`];
};
/**
 * The engine of the walk's MAIN browser: Chromium, or (WALK_BROWSER=webkit) Playwright's WebKit from its offline cache.
 * That is not Safari. The environment names only this default: a walk that needs another browser of a named engine
 * beside it (a visitor with a virtual passkey device, which only Chromium has) asks for it (`browserOf`, `person`).
 */
export const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const ENGINES = ["chromium", "webkit"];
/** The engine asked for (none: the walk's own, `ENGINE`). Any other word ends the walk with a sentence. */
const engineOf = (engine) => {
    if (engine === undefined || engine === null) return ENGINE;
    if (!ENGINES.includes(engine)) throw new Error(`a browser was asked for in the engine ${JSON.stringify(engine)}: it is "chromium" or "webkit"`);
    return engine;
};
// (WebKit takes no pinned certificate and no resolver rules: its contexts are told to accept the node's certificate,
// which `pinned` has checked against the CA all the same, and the network's names are looked up as the machine does.)
const launched = async (engine) => {
    const args = await pinned();
    if (engine !== "webkit") return chromium.launch({ executablePath: exe, headless: true, args: ["--disable-features=LocalNetworkAccessChecks", ...args] });
    const wk = await webkit.launch({ headless: true });
    // (Nor does WebKit under Playwright extend that acceptance to a shared worker's first request of a host: the
    // host of client plugins is one. Supervisor's e2e/first-contact.mjs has a document ask the host first; it is
    // beside this file where a walk is run from a flat copy.)
    // THE FILE BESIDE THIS ONE IS TAKEN ONLY WHERE THE TREE'S IS NOT THERE (the import's own code for a module that
    // is not found): any other failure of the first import is thrown as it came. (first-contact.mjs imports nothing.)
    const { firstContact } = await import("../../../Supervisor/ui/e2e/first-contact.mjs").catch((e) => {
        if (e?.code !== "ERR_MODULE_NOT_FOUND") throw e;
        return import("./first-contact.mjs");
    });
    const newContext = wk.newContext.bind(wk);
    wk.newContext = async (options = {}) => {
        const context = await newContext({ ignoreHTTPSErrors: true, ...options });
        await firstContact(context, engine);
        return context;
    };
    return wk;
};
const open = new Map();
/**
 * THE BROWSER OF AN ENGINE, launched once for the walk. `engine`: "chromium" or "webkit"; none: the walk's own
 * (`ENGINE`). Every browser opened here is closed when the walk ends (`done`, or a step that ends the run).
 */
export const browserOf = (engine) => {
    const which = engineOf(engine);
    if (!open.has(which)) open.set(which, launched(which));
    return open.get(which);
};
const closeAll = async () => {
    for (const one of open.values()) await (await one.catch(() => undefined))?.close().catch(() => {});
};
/** The walk's main browser, in the engine the environment names. */
export const browser = await browserOf();
export const T = 60000;

/**
 * What a page of a visitor is given: this suite's ears on it, and the device's passkeys (a virtual passkey device is
 * one page's). `from`: another page's passkey device, whose passkeys this one is to have too.
 */
const equip = async (p, page, from) => {
    page.on("console", (m) => p.log.push(`[console.${m.type()}] ${m.text().slice(0, 400)}`));
    page.on("pageerror", (e) => p.log.push(`[pageerror] ${e.message.slice(0, 300)}`));
    page.on("response", (r) => {
        if (r.status() >= 400) p.log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 160)}`);
    });
    page.on("requestfailed", (r) => p.log.push(`[failed] ${r.url().slice(0, 160)} ${r.failure()?.errorText}`));
    page.on("framenavigated", (f) => p.navigations.push({ top: f === page.mainFrame(), depth: depthOf(f), url: f.url() }));
    // (The virtual passkey device is Chromium's own, spoken to over CDP. WebKit has none: said here in a sentence,
    // before the engine's own refusal.)
    const engine = page.context().browser()?.browserType().name();
    if (engine !== "chromium")
        throw new Error(`a visitor with a virtual passkey device (CDP) was asked for in ${engine}: only Chromium has one. Ask for it by name, person(viewport, { engine: "chromium" }), whatever WALK_BROWSER says; a walk in WebKit takes the software passkey (Vault e2e/soft-passkey.mjs) on a context of its own.`);
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
    });
    if (from)
        for (const credential of (await from.cdp.send("WebAuthn.getCredentials", { authenticatorId: from.authenticatorId })).credentials)
            await cdp.send("WebAuthn.addCredential", { authenticatorId, credential });
    return { cdp, authenticatorId };
};

/**
 * THE PAGE A VISITOR IS ON, under one name for the whole walk. A sign-up moves the visitor to another window (the
 * vault's, which ends in Home: every new account enters by an invite, gofractally/psibase#2532), and a walk holds
 * `page` from before that. So `p.page` is a stand-in that passes everything on to the window the visitor is on now;
 * `carryOn` moves it. (A listener a walk put on the page itself with `page.on` stays with the window it was put on.)
 */
const MOVE = Symbol("the visitor goes on in another window");
const NOW = Symbol("the window the visitor is on");
const following = (first) => {
    let now = first;
    return new Proxy(
        {},
        {
            get: (_, key) => {
                if (key === MOVE) return (to) => void (now = to);
                if (key === NOW) return now;
                const value = now[key];
                return typeof value === "function" ? value.bind(now) : value;
            },
        },
    );
};

/** One visitor: a browser profile, one page, the passkeys of one device, and everything the page and its frames said. */
/**
 * WHAT THE DOCK SAYS TO A FRAME, KEPT IN THE FRAME FOR THE WALK, and what a page must answer, spoken by hand.
 * In every framed document of a context (`window.__dockSaid`): each `word`, `keys-open` and `refused` its parent
 * posted to it. A document of an origin the dock did not post for is handed nothing by the browser, and its list
 * stays empty: that is how a walk holds that a word never arrived.
 *
 *   - LIB_WORD_SHIM=1: `keys-open` is answered with `keys-ready` and the same word, as "Account & keys" answers
 *     it (Home's slot.ts); a supervisor's page from before that does not, and this stands in for it. And every
 *     framed page also does what the page library is to do (common-lib dock.ts, on its own
 *     branch): asks for the word as it starts (`ask-word`), and says ONE hello with the first word it is given and
 *     its own path. WITHOUT IT (the default) an app page built against the library of today brings no word back
 *     and STAYS COVERED: the walk is then red at the first real app, for want of the library and nothing else.
 *     With it the walk shows everything else holds. (With the real library in the pages both speak; the dock
 *     takes the same word twice as once.)
 *   - `walk.keys.mute` (session storage, set by a walk): no stand-in answers; the walk speaks by hand. And never
 *     at `/page/mute…`, a test page that says only what its walk tells it to.
 *
 * Nothing of this is in the dock or in any package: it is put into the browser's pages by the walk.
 */
export const SHIM = process.env.LIB_WORD_SHIM === "1";
export const dockEars = (context) =>
    context.addInitScript((shim) => {
        if (window.top === window) return;
        window.__dockSaid = [];
        const muted = () => sessionStorage.getItem("walk.keys.mute") === "1" || window.location.pathname.startsWith("/page/mute");
        // (The path the document LOADED with, read before any script of the page: what the library says in its hello,
        // whatever the page has made of its address since.)
        const loadedAt = `${window.location.pathname}${window.location.search}${window.location.hash}`;
        let greeted = false;
        window.addEventListener("message", (e) => {
            const m = e.data;
            if (e.source !== window.parent || !m || m.dock !== 1) return;
            if (m.type === "word" || m.type === "keys-open" || m.type === "refused") window.__dockSaid.push(m);
            // (Only a page: what a host answers a refusal with, an error's text, has no library and says nothing.)
            if (m.type === "word" && shim && !greeted && !muted() && document.contentType === "text/html" && document.scripts.length > 0) {
                greeted = true;
                window.parent.postMessage({ dock: 1, type: "hello", word: m.word, path: loadedAt }, e.origin);
            }
            if (shim && m.type === "keys-open" && !muted()) window.parent.postMessage({ dock: 1, type: "keys-ready", word: m.word }, e.origin);
        });
        if (shim) window.parent.postMessage({ dock: 1, type: "ask-word" }, "*");
    }, SHIM);

/**
 * `engine`: the engine this visitor's browser is, by name ("chromium" | "webkit"); none: the walk's own (`ENGINE`).
 * A visitor has a virtual passkey device, which is Chromium's: asked for in WebKit, the answer is a sentence that
 * says so (`equip`). So a walk whose main browser is WebKit names Chromium here for a visitor beside it.
 */
export const person = async (viewport = { width: 1280, height: 900 }, { engine } = {}) => {
    const which = engineOf(engine);
    const context = await (await browserOf(which)).newContext({ viewport });
    await dockEars(context);
    const first = await context.newPage();
    const p = { context, engine: which, log: [], navigations: [] };
    Object.assign(p, await equip(p, first));
    p.page = following(first);
    return p;
};
const depthOf = (f) => {
    let d = 0;
    for (let p = f.parentFrame(); p; p = p.parentFrame()) d++;
    return d;
};

let passed = 0;
let failed = 0;
export const counts = () => ({ passed, failed });
export const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
/** One step: prints "ok" or "FAIL". `fatal` (the default): the first failure ends the run. */
export const step = async (p, label, fn, fatal = true) => {
    p.log.length = 0;
    try {
        const out = await fn();
        passed++;
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
        return true;
    } catch (e) {
        failed++;
        const shot = `${shots}/fail-${passed + failed}.png`;
        await p.page.screenshot({ path: shot }).catch(() => {});
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        console.log(`     at ${p.page.url()}  (${shot})`);
        const text = await p.page.locator("body").innerText().catch(() => "");
        console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 400));
        for (const l of p.log.slice(-25)) console.log("     " + l);
        if (fatal) {
            console.log(`\n${passed} passed, ${failed} failed`);
            await closeAll();
            process.exit(1);
        }
        return false;
    }
};

const hostOf = (page) => new URL(page.url()).host;

/**
 * Whatever the sign-in pages and the development provider show is answered until `until()` holds: a new name is
 * signed up; "Continue as <name>" (or "Log in as <name>", after a sign-out) is pressed where the network asks which
 * account an app is opened as. `p.did`: what the last round pressed, in order.
 *
 * A SIGN-UP: the sign-up service makes an invite, and the name is chosen on the invite's own page. Its button opens
 * the vault's window for the passkey, and the visitor goes on in THAT window: it ends in Home, signed in, at
 * /?welcome=<inviter>&invite=<id>. `p.page` follows them there (see `following`), the invite's page is closed, and
 * where they arrived is kept as `p.arrived`. `to`: where the visitor then goes, as the account they now are.
 */
export const carryOn = async (p, name, until, ms = 90000, to) => {
    const { page } = p;
    const visible = (sel) => page.locator(sel).isVisible().catch(() => false);
    const end = Date.now() + ms;
    const did = [];
    let started = false, approved = false, created = false, how = false, named = false, kept = false, landed = false, continued = 0, switched = 0;
    let invitePage;
    p.did = did;
    while (!(await until().catch(() => false))) {
        if (Date.now() > end) throw new Error(`the round did not end (did: ${did.join(", ") || "nothing"})`);
        const signup = hostOf(page).startsWith("x-signup.");
        const sup = hostOf(page) === `supervisor.${root}`;
        // ("Log in as <name>": the row of an account that signed out of this app and is still this browser's, the
        // passkey's. "Continue as <name>" otherwise.)
        const go = page.locator("button.si-btn", { hasText: new RegExp(`^\\s*(Continue|Log in) as ${name}\\s*$`) });
        if (sup && continued < 3 && (await go.isVisible().catch(() => false))) {
            const label = (await go.innerText().catch(() => `Continue as ${name}`)).trim();
            await go.click().catch(() => {});
            continued++;
            did.push(`pressed "${label}"`);
            await page.waitForTimeout(600);
        } else if (sup && switched < 3 && (await page.locator("button", { hasText: `Switch to ${name}` }).last().isVisible().catch(() => false))) {
            // The supervisor's switching page (an app that is entered as another account of this browser's): its own question.
            await page.locator("button", { hasText: `Switch to ${name}` }).last().click().catch(() => {});
            switched++;
            did.push(`pressed "Switch to ${name}"`);
            await page.waitForTimeout(600);
        } else if (sup && !started && (await visible('#view-welcome:not([hidden]) #start-new[data-state="closed"] #start-said'))) {
            // THIS NODE MAKES NO NEW ACCOUNT, and its sign-in page says so: there is no "Create an account" to wait
            // for. The round ends here, with the page's own words (a walk that holds them: visitor.mjs).
            const words = (await page.locator("#start-said").innerText()).trim();
            throw Object.assign(new Error(`sign-up is closed on this node; its sign-in page says: "${words}"`), { signUpClosed: true, words });
        } else if (!started && !signup && (await visible("#view-welcome:not([hidden]) #start-providers button"))) {
            await page.click("#start-providers button >> nth=0");
            started = true;
            did.push("chose the development sign-in");
        } else if (!approved && (await visible("#login"))) {
            await page.fill("#login", name);
            await page.click("#approve");
            approved = true;
        } else if (!created && (await visible("#acct-create:not([disabled])"))) {
            await page.click("#acct-create");
            created = true;
        } else if (!how && signup && (await visible("#providers button"))) {
            await page.click("#providers button >> nth=0");
            how = true;
        } else if (!named && hostOf(page).startsWith("invite.") && (await visible("form #handle:not([disabled])"))) {
            // The invite's own page: the name, and the button that opens the vault's window for the passkey.
            // (WHAT THE INVITE'S PAGE SAYS to the visitor before they answer it, its tab's title with it: kept for a
            // walk that holds the words, home.mjs. `shared`: the title a link to it is shown with elsewhere; `picture`:
            // the address of the picture shown with it.)
            const meta = (name) => page.locator(`meta[property="og:${name}"]`).getAttribute("content").catch(() => null);
            p.inviteSaid = { title: await page.title(), words: (await page.locator("#invite").innerText()).replace(/\s+/g, " ").trim(), shared: await meta("title"), picture: await meta("image") };
            await page.fill("#handle", name);
            await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), name, { timeout: T });
            const context = page.context();
            const [vault] = await Promise.all([context.waitForEvent("page", { timeout: T }), page.click('form button[type="submit"]')]);
            invitePage = page[NOW] ?? page;
            const had = p.cdp ? { cdp: p.cdp, authenticatorId: p.authenticatorId } : undefined;
            Object.assign(p, await equip({ log: p.log ?? [], navigations: p.navigations ?? [] }, vault, had));
            // (A walk that gave a bare page and no visitor: the visitor's page is the window from here on.)
            if (page[MOVE]) page[MOVE](vault);
            else p.page = vault;
            named = true;
            did.push(`made the account ${name}`);
        } else if (named && !landed && hostOf(p.page) === `home.${root}` && !new URL(p.page.url()).pathname.startsWith("/common/enter")) {
            // The sign-up landed in Home. The invite's page, which says the account is made, is closed.
            landed = true;
            p.arrived = p.page.url();
            await invitePage?.close().catch(() => {});
            if (to) await p.page.goto(to);
        } else if (named && hostOf(p.page).startsWith("vault.") && (await p.page.locator("#act:not([hidden])").isVisible().catch(() => false))) {
            // (A passkey asked for before this window had the device, or without a press: the page offers the press.)
            await p.page.click("#act").catch(() => {});
        } else if (!kept && (await visible("#fb-keep:not([hidden]) #fb-kept"))) {
            await page.click("#fb-kept");
            kept = true;
        }
        await page.waitForTimeout(250);
    }
    return did;
};

/**
 * The front page's "Sign in", pressed as a visitor finds it: the first one that is drawn inside the window as the
 * page loads, with nothing scrolled. It is the sign-in FOR HOME (Www ui/src/sign-in-home.ts): the tab leaves www.
 */
export const pressSignInAtWww = async (page) => {
    await page.goto(`${WWW}/`);
    await page.waitForFunction(() => [...document.querySelectorAll("[data-sign-in]")].some((a) => a.href.includes("/sign-in.html?")), null, { timeout: T });
    const size = page.viewportSize();
    const links = await page.locator("[data-sign-in]").evaluateAll(
        (all, size) =>
            all.map((a) => {
                const box = a.getBoundingClientRect();
                return { href: a.href, shown: a.checkVisibility() && box.width > 0 && window.scrollY === 0 && box.top >= 0 && box.left >= 0 && box.bottom <= size.height && box.right <= size.width };
            }),
        size,
    );
    const first = links.findIndex((link) => link.shown);
    check(first >= 0, `the front page has no "Sign in" inside the window (${size.width}x${size.height}) without scrolling`);
    const to = new URL(links[first].href);
    check(to.host === `supervisor.${root}` && to.searchParams.get("app") === "home" && to.searchParams.get("path") === "/", `the front page's "Sign in" goes to ${links[first].href}`);
    await page.locator("[data-sign-in]").nth(first).click();
    await page.waitForURL((u) => u.host !== `www.${root}`, { timeout: T });
};

/**
 * Signs `name` up from the front page. THE SIGN-UP ENDS IN HOME, as the account (the front page's "Sign in" is the
 * sign-in for Home), and that is where this leaves the visitor: nothing goes back to www. A walk that wants another
 * page goes there next, as the account it now is.
 */
export const signUpAtWww = async (p, name) => {
    await pressSignInAtWww(p.page);
    p.arrived = undefined;
    // (`p.page` follows the visitor into the vault's window, which is the one that ends in Home: carryOn.)
    await carryOn(p, name, async () => p.arrived !== undefined && hostOf(p.page) === `home.${root}` && (await p.page.evaluate(() => window.__home?.account)) === name, 90000);
};

/** The frame of `app` in the dock (a Playwright Frame), or undefined. */
export const frameOf = (page, app) => page.frames().find((f) => f.parentFrame() === page.mainFrame() && new URL(f.url() || "about:blank").host === `${app}.${root}`);
/** What the dock says it has (`window.__home`). */
export const dockState = (page) => page.evaluate(() => JSON.parse(JSON.stringify({ account: window.__home.account, active: window.__home.active, open: window.__home.open, routes: window.__home.routes, frames: window.__home.frames, titles: window.__home.titles, heights: window.__home.heights, others: window.__home.others, oneSupervisor: window.__home.oneSupervisor })));
export const done = async () => {
    console.log(`\n${passed} passed, ${failed} failed`);
    await closeAll();
    process.exit(failed ? 1 : 0);
};
