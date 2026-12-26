// What the sign-in suites share: a visitor with a device of virtual
// passkeys, the steps a visitor takes through sign-up and log-in, and what
// the chain and the browser say afterwards. Lifted from sign-in-flow.mjs.
//
// A script that uses this is run from a directory that holds it, the script
// and signup-steps.mjs:
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node <script>.mjs <port>
//
// THE BROWSER LIBRARY: PLAYWRIGHT_CORE names a directory that holds node_modules/playwright-core, as signed-log.mjs
// takes it. Where it is not set the library is looked for from where THIS FILE stands (a directory that holds this
// file and node_modules/playwright-core, or one above it), as an import by name finds it.
//
// A NODE WHOSE CERTIFICATE IS OF A CA THAT IS IN NO KEYCHAIN: PSIBASE_CA names that CA's DIRECTORY (the one that
// holds ca.pem), as signed-log.mjs takes it, and production-signed-log.mjs can then run a script that uses this as
// its WALK. Without PSIBASE_CA the browser is started as before and trusts what the machine trusts.
import { HOW, NAME_FORM, S, T, carryOn as carry, equip, openVault, promptedAt, visible } from "./signup-steps.mjs";
import { createHash } from "node:crypto";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import tls from "node:tls";

const { chromium } = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : import.meta.url)("playwright-core");

// (The way through a sign-up and a sign-in is signup-steps.mjs's, for a script with a browser of its own too.)
export { HOW, NAME_FORM, S, T, equip, openVault, promptedAt, visible };
export const rand = () =>
    Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// The chain under test is named by whoever runs this: there is no default
// port, so that a script run without one never reaches a chain it was not
// meant for.
export const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
// The app the visitor is on their way to, and the network's wallet (which
// is entered as whoever is signed in, without asking).
export const app = process.env.APP ?? "profiles";
export const wallet = process.env.WALLET ?? "tokens";
// The network's host name: each test network has its own (PSIBASE_HOST).
const host = process.env.PSIBASE_HOST ?? "psibase.localhost";
export const root = `${host}:${port}`;
export const SIGN_IN = `${S}://supervisor.${root}/sign-in.html`;
export const shots = process.env.SHOTS ?? "/tmp/sign-in-flow-shots";
fs.mkdirSync(shots, { recursive: true });
export const exe =
    process.env.CHROME ??
    path.join(
        os.homedir(),
        "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
        "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    );
// PSIBASE_CA, as signed-log.mjs does it: the node's own certificate is asked of the node and CHECKED AGAINST THAT CA
// here (Node's TLS: a certificate the CA did not sign ends the run before a browser is started); the browser is then
// told that certificate's public key, and that every name under the network's is this machine and no other name is
// anywhere.
const pinned = async () => {
    const dir = process.env.PSIBASE_CA;
    if (!dir) return [];
    const ca = path.join(dir, "ca.pem");
    if (!fs.existsSync(ca) || !fs.statSync(ca).isFile()) throw new Error(`PSIBASE_CA is ${dir}, and there is no certificate at ${ca}: PSIBASE_CA names the DIRECTORY of the certificate authority (the one that holds ca.pem), not a file`);
    const der = await new Promise((resolve, reject) => {
        const socket = tls.connect({ host: "127.0.0.1", port: Number(port), servername: `supervisor.${host}`, ca: fs.readFileSync(ca) }, () => {
            const key = socket.getPeerX509Certificate().publicKey.export({ type: "spki", format: "der" });
            socket.end();
            resolve(key);
        });
        socket.on("error", (e) => reject(new Error(`the node's certificate is not of the CA ${ca} for supervisor.${host}: ${e.message}`)));
    });
    return [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, `--host-resolver-rules=MAP ${host} 127.0.0.1, MAP *.${host} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`];
};
const pins = await pinned().catch((e) => {
    console.error(`signin-lib.mjs: ${String(e?.message ?? e).split("\n")[0].slice(0, 300)}. Nothing was started.`);
    process.exit(2);
});
// (With a pinned certificate the browser is started as signed-log.mjs starts it; without one, as before.)
export const browser = await chromium.launch({ executablePath: exe, headless: true, ...(pins.length ? { args: ["--disable-features=LocalNetworkAccessChecks", ...pins] } : {}) });

export const people = [];
/** One visitor: a browser profile, one page, and the passkeys of one device. */
export const person = async (label, hasPrf, { userAgent } = {}) => {
    const context = await browser.newContext({ viewport: { width: 1280, height: 1000 }, ...(userAgent ? { userAgent } : {}) });
    await context.addInitScript(() => {
        if (!navigator.credentials) return;
        for (const m of ["get", "create"]) {
            const orig = navigator.credentials[m].bind(navigator.credentials);
            navigator.credentials[m] = (o) => {
                if (o && o.publicKey && o.uiMode !== "immediate")
                    console.log(
                        `PASSKEY_PROMPT ${m} allow=${o.publicKey.allowCredentials?.length ?? 0} at=${location.host}`,
                    );
                return orig(o);
            };
        }
    });
    const page = await context.newPage();
    const log = [];
    const visited = [];
    // What has been asked and not answered: when a page stops responding, this is what it waits for.
    const unanswered = new Map();
    context.on("request", (r) => unanswered.set(r, { at: Date.now(), what: `${r.method()} ${r.resourceType()} ${r.url().slice(0, 140)}` }));
    context.on("requestfinished", (r) => unanswered.delete(r));
    context.on("requestfailed", (r) => unanswered.delete(r));
    const { cdp, authenticatorId } = await equip({ context, log, visited }, page, hasPrf);
    const one = { context, page, log, visited, unanswered, cdp, label, authenticatorId, hasPrf };
    people.push(one);
    return one;
};

let n = 0;
export const results = [];
/**
 * A picture of the visitor's page. `fullPage: false` for a page with a menu open: Chromium takes a full page's
 * picture by resizing the window for a moment (1 px wide, seen in the vault's window a sign-up ends in), and a
 * sidebar that has a narrow form (shared-ui `useIsMobile`) changes to it and back, which takes its open menu away.
 */
export const snap = async (p, name, { fullPage = true } = {}) => {
    const file = `${shots}/${String(++n).padStart(2, "0")}-${name}.png`;
    await p.page.screenshot({ path: file, fullPage }).catch(() => {});
    return file;
};
export const step = async (p, label, fn) => {
    p.log.length = 0;
    p.visited.length = 0;
    try {
        const out = await fn(p.page);
        results.push(true);
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        // First, before anything that waits on the page: what it had asked for and not been answered.
        const now = Date.now();
        const waited = [...(p.unanswered?.values() ?? [])].filter((o) => now - o.at > 3000).sort((x, y) => x.at - y.at);
        for (const o of waited.slice(0, 12)) console.log(`     unanswered for ${now - o.at} ms: ${o.what}`);
        for (const f of p.page.frames()) console.log("     frame " + f.url().slice(0, 110));
        console.log("     at " + p.page.url() + "  (" + (await snap(p, "fail")) + ")");
        const text = await p.page.locator("body").innerText().catch(() => "");
        console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 500));
        for (const l of p.log.slice(-25)) console.log("     " + l);
        console.log(`\n${results.length} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};
export const check = (ok, what) => {
    if (!ok) throw new Error(what);
};

// ------------------------------------------------------------ the chain

export const chainId = async (p) =>
    (await (await p.context.request.get(`${S}://supervisor.${root}/common/chainid`)).json()).toLowerCase();
export const record = async (p, name) => {
    const r = await p.context.request.post(`${S}://auth-sig.${root}/graphql`, {
        headers: { "Content-Type": "application/graphql" },
        data: `{ account(name: "${name}") { state partner owner { seq } active { seq } } }`,
    });
    if (!r.ok()) throw new Error("record query " + r.status() + " " + (await r.text()).slice(0, 120));
    return (await r.json()).data?.account;
};

// ----------------------------------------------------------- the device

/** The passkeys on the visitor's device, with the account each says it is for. */
export const passkeys = async (p) =>
    (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials.map(
        (c) => ({ ...c, says: Buffer.from(c.userHandle ?? "", "base64").toString() }),
    );
export const prompts = (p) => ({
    create: p.log.filter((l) => l.includes("PASSKEY_PROMPT create")).length,
    get: p.log.filter((l) => l.includes("PASSKEY_PROMPT get")).length,
    // How many of the "get" prompts named the passkey wanted.
    narrowed: p.log.filter((l) => /PASSKEY_PROMPT get allow=[1-9]/.test(l)).length,
});
/** What the browser remembers on the supervisor's origin. */
export const remembered = (p) =>
    p.page.evaluate(() => ({
        accounts: JSON.parse(localStorage.getItem("psibase.accounts.v1") ?? "null"),
        session: !!localStorage.getItem("psibase.guest-session.v1"),
        passkey: localStorage.getItem("psibase.has-passkey.v1"),
    }));
export const sessionSub = async (p, host = app) => {
    const c = (await p.context.cookies(`${S}://${host}.${root}/`)).find((c) => c.name === "__Host-SESSION");
    if (!c || !c.value) return undefined;
    return JSON.parse(Buffer.from(c.value.split(".")[1], "base64url").toString()).sub;
};

// ------------------------------------------------------------- the page

export const welcome = (page) => page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
export const buttonSays = (page, text) =>
    page.waitForFunction(
        (want) => document.getElementById("btn-create-label")?.textContent?.trim() === want,
        text,
        { timeout: T },
    );
export const notice = async (page) => ((await page.locator("#notice").innerText().catch(() => "")) ?? "").trim();
/** Going to the app without being signed in: wherever the sign-in page puts them. */
export const toFirstScreenOrStep = async (page) => {
    await page.goto(`${S}://${app}.${root}/`);
    await page.waitForSelector("#signin", { timeout: T });
};
/** The first screen for someone on their way to the app. */
export const toFirstScreen = async (page) => {
    await page.goto(`${S}://${app}.${root}/`);
    await welcome(page);
};
/** signup-steps.mjs `carryOn`, on the way to the app unless the script says where. */
export const carryOn = (p, name, options = {}) => carry(p, name, { host: `${app}.${root}`, ...options });
/** "New here?": the first screen's button for the sign-in provider. */
export const PROVIDER = "#start-new:not([hidden]) #start-providers button >> nth=0";
/** Signs up from the first screen: the provider, the username, its passkey, in. */
export const signUp = async (p, name, options) => {
    await p.page.click(PROVIDER);
    return carryOn(p, name, options);
};
/** From the first screen through the provider to the screen that asks for the username. */
export const toNameScreen = async (p, handle) => {
    await p.page.click(PROVIDER);
    // The sign-up service's own page (gofractally/psibase#2390): the ways it offers, its provider; then the invite
    // it made, on the invite's own page, which asks for the name (gofractally/psibase#2532).
    await p.page.waitForSelector(HOW, { timeout: T });
    await p.page.click(HOW);
    // (A provider with a page of its own, #login and #approve, is told the handle. The development provider has no
    // page, and every sign-up through it is an identity of its own.)
    await p.page.waitForSelector(`#login, ${NAME_FORM} #handle`, { timeout: T });
    if (await visible(p.page, "#login")) {
        await p.page.fill("#login", handle);
        await p.page.click("#approve");
    }
    await p.page.waitForSelector(`${NAME_FORM} #handle:not([disabled])`, { timeout: T });
};
export const nameHint = async (page) => ((await page.locator("#handle-says").innerText().catch(() => "")) ?? "").trim();
export const acctNotice = async (page) => ((await page.locator("#notice").innerText().catch(() => "")) ?? "").trim();
/** What a sign-up keeps for itself while it has no passkey (signup.ts): for this tab, on the supervisor's origin. */
export const signUpKept = (p) => p.page.evaluate(() => sessionStorage.getItem("psibase.sign-up.v1"));
export const signOutEverywhere = async (p) => {
    await p.page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/`);
    await p.page.waitForSelector("#btn-forget:not([hidden])", { timeout: T });
    await p.page.click("#btn-forget");
    await welcome(p.page);
};
/** Ends a suite: the count, and the browser closed. */
export const done = async (note = "") => {
    console.log(`\n${results.length} passed, 0 failed`);
    if (note) console.log(note);
    await browser.close();
};

/** Signs a new visitor up as `name` on the way to the app, and returns them. */
export const newAccount = async (label, name, hasPrf = true) => {
    const p = await person(label, hasPrf);
    await toFirstScreen(p.page);
    await signUp(p, name);
    return p;
};

/** The vault origin's records of the key store: the names of the public keys it keeps keys for. */
export const vaultKeys = async (p) => {
    const tab = await p.context.newPage();
    await tab.goto(`${S}://vault.${root}/frame.html`);
    const ids = await tab.evaluate(async () => {
        // (Opening a database that is not there would make an empty one in the vault's place.)
        if (!(await indexedDB.databases()).some((d) => d.name === "psibase-vault")) return [];
        const db = await new Promise((ok, no) => {
            const r = indexedDB.open("psibase-vault");
            r.onsuccess = () => ok(r.result);
            r.onerror = () => no(r.error);
        });
        if (!db.objectStoreNames.contains("vaults")) return [];
        return new Promise((ok, no) => {
            const q = db.transaction("vaults").objectStore("vaults").getAll();
            q.onsuccess = () => ok(q.result.filter((x) => String(x.id).startsWith("key:")).map((x) => ({ id: x.id.slice(4), account: x.account })));
            q.onerror = () => no(q.error);
        });
    });
    await tab.close();
    return ids;
};
