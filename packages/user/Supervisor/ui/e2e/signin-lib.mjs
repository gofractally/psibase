// What the sign-in suites share: a visitor with a device of virtual
// passkeys, the steps a visitor takes through sign-up and log-in, and what
// the chain and the browser say afterwards. Lifted from sign-in-flow.mjs.
//
// A script that uses this is run from a directory that holds both files:
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node <script>.mjs <port>
import { chromium } from "playwright-core";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

export const S = "https";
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
export const app = process.env.APP ?? "exchange";
export const wallet = process.env.WALLET ?? "tokens";
// The network's host name: each test network has its own (PSIBASE_HOST).
export const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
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
export const browser = await chromium.launch({ executablePath: exe, headless: true });

/**
 * What a page of a visitor is given: this script's ears on it, and the device's passkeys (a virtual authenticator
 * is one page's). `from`: another page of the same visitor, whose passkeys this one is to have too.
 */
export const equip = async (p, page, hasPrf, from) => {
    page.on("console", (m) => {
        const at = /^PASSKEY_PROMPT .* at=(\S+)/.exec(m.text());
        if (at) promptedAt.push(at[1]);
        p.log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`);
    });
    page.on("pageerror", (e) => p.log.push(`[pageerror] ${e.message.slice(0, 300)}`));
    page.on("response", (r) => {
        if (r.status() >= 400) p.log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 150)}`);
    });
    page.on("framenavigated", (f) => f === page.mainFrame() && p.visited.push(f.url()));
    const cdp = await p.context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: {
            protocol: "ctap2",
            ctap2Version: "ctap2_1",
            transport: "internal",
            hasResidentKey: true,
            hasUserVerification: true,
            isUserVerified: true,
            hasPrf,
            hasLargeBlob: true,
            automaticPresenceSimulation: true,
        },
    });
    if (from)
        for (const credential of (await from.cdp.send("WebAuthn.getCredentials", { authenticatorId: from.authenticatorId })).credentials)
            await cdp.send("WebAuthn.addCredential", { authenticatorId, credential });
    return { cdp, authenticatorId };
};

/** Every host a passkey was asked for on, by anyone, in the whole run. */
export const promptedAt = [];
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

export const T = 30000;
export const visible = (page, sel) => page.locator(sel).first().isVisible().catch(() => false);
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
/**
 * Carries a sign-up or sign-in on from the first screen's button to the
 * app, doing what a visitor would at each screen, each thing once. Returns
 * what it did.
 *
 * `switching`: the supervisor's switching page, which asks before an app is
 * switched to another of its accounts, is answered too (one press).
 */
export const carryOn = async (p, name, { password, host = `${app}.${root}`, switching = false } = {}) => {
    // (The page the visitor is on: it becomes the vault's window when a sign-up's passkey is made there.)
    let page = p.page;
    const did = [];
    const once = async (what, run) => {
        if (did.includes(what)) return;
        did.push(what);
        await run();
    };
    const end = Date.now() + 90000;
    for (;;) {
        if (Date.now() > end) throw new Error(`did not reach ${host}; did: ${did.join(", ") || "nothing"}`);
        const at = new URL(page.url());
        // (The app's host also serves the entering page, which a visitor passes on the way in and
        // out: gofractally/psibase#2380. That is not the app.)
        const arrived = (u) => u.host === host && !u.pathname.startsWith("/common/enter");
        if (arrived(at) && !(await visible(page, "#signin"))) {
            await page.waitForTimeout(400);
            if (arrived(new URL(page.url()))) return did;
        }
        if (await visible(page, "#fb-keep:not([hidden]) #fb-kept")) {
            // A passkey that gives no secret: its password, shown once.
            await once("keep-password", async () => {
                p.password = await page.inputValue("#fb-key");
                p.keepForm = {
                    name: await page.inputValue("#fb-keep-name"),
                    readOnly: await page.locator("#fb-keep-name").evaluate((el) => el.readOnly),
                    autocomplete: await page.getAttribute("#fb-key", "autocomplete"),
                };
                await page.click("#fb-kept");
            });
        } else if (await visible(page, "#fb-ask:not([hidden]) #fb-input")) {
            await once("enter-password", async () => {
                p.askForm = { name: await page.inputValue("#fb-name") };
                await page.fill("#fb-input", password ?? p.password ?? "");
                await page.click('#fb-form button[type="submit"]');
            });
        } else if (await visible(page, "#acct-name-form:not([hidden]) #acct-create")) {
            // Back from the provider: the username, proposed from the
            // provider's handle, and the button that makes its passkey.
            await once("name", async () => {
                p.nameForm = { proposed: await page.inputValue("#acct-name") };
                if (p.nameForm.proposed !== name) await page.fill("#acct-name", name);
                await page.waitForSelector("#acct-create:not([disabled])", { timeout: T });
                p.nameForm.button = (await page.locator("#acct-create").innerText()).trim();
                await page.click("#acct-create");
            });
        } else if (new URL(page.url()).host.startsWith("x-signup.") && (await visible(page, "#providers button"))) {
            // The sign-up service's own first page: the ways it offers (gofractally/psibase#2390).
            await once("how", async () => {
                p.how = { said: (await page.locator("#lede").innerText()).trim(), ways: await page.locator("#providers button").allInnerTexts() };
                await page.click("#providers button >> nth=0");
            });
        } else if (new URL(page.url()).host.startsWith("invite.") && (await visible(page, "form #name:not([disabled])"))) {
            // EVERY NEW ACCOUNT ENTERS BY AN INVITE (gofractally/psibase#2532): the sign-up service made one, and
            // this is its own page. The name, and the button that opens the vault's window for the passkey. THE
            // VISITOR GOES ON IN THAT WINDOW (it ends in Home, signed in), so it is their page from here on; the
            // invite's page, which says the account is made, is closed.
            await once("name", async () => {
                p.nameForm = { proposed: await page.inputValue("#name"), said: (await page.locator("h1").innerText()).trim() };
                await page.fill("#name", name);
                await page.waitForFunction((want) => document.getElementById("name-says")?.textContent?.includes(`${want} is free`), name, { timeout: T });
                p.nameForm.button = (await page.locator('form button[type="submit"]').innerText()).trim();
                const invitePage = page;
                const { vault } = await openVault(p, page);
                p.page = page = vault;
                p.invitePage = invitePage;
            });
        } else if (new URL(page.url()).host.startsWith("vault.") && (await visible(page, "#act:not([hidden])"))) {
            // (A passkey asked for before this window had the device, or without a press: the page offers the press.)
            await page.click("#act").catch(() => {});
        } else if (p.invitePage && new URL(page.url()).host === `home.${root}` && !new URL(page.url()).pathname.startsWith("/common/enter") && host !== `home.${root}`) {
            // A sign-up lands in Home. The visitor then goes where they were going, as the account they now are.
            await once("to-app", async () => {
                await p.invitePage.close().catch(() => {});
                await page.goto(`${S}://${host}/`);
            });
        } else if (did.includes("to-app") && new URL(page.url()).host.startsWith("supervisor.") && (await visible(page, `text=Continue as ${name}`))) {
            // An app that is not the network's own asks which account it is to see (the sign-in page's account step):
            // the new account is on this device, and the visitor says so. (The wallet and Home ask nothing.)
            await once("continue", () => page.click(`text=Continue as ${name}`));
        } else if (switching && new URL(page.url()).pathname === "/switch.html" && (await visible(page, "#ask-switch:not([disabled])"))) {
            // The supervisor's switching page asks before an app is switched to another of its accounts (gofractally/psibase#2390).
            await once("switch", () => page.click("#ask-switch"));
        } else if (await visible(page, "#login")) {
            await once("provider-page", async () => {
                await page.fill("#login", p.handle ?? name);
                await page.click("#approve");
            });
        }
        await page.waitForTimeout(300);
    }
};
/**
 * On the invite's page, with a name that is free typed in: "Create passkey". Gives the vault's window, which that
 * press opens and where the passkey is made.
 *
 * THE DEVICE IS THAT WINDOW'S FROM HERE. A virtual authenticator is one page's, so the new window is given one with
 * the passkeys the visitor had; `p.cdp` and `p.authenticatorId` are then the window's. A PASSKEY COPIED TO ANOTHER
 * PAGE NO LONGER GIVES ITS SECRET (Chromium keeps that apart from what it lets a script copy): an account's passkey
 * opens the account only in the window it was made in. A script that logs in with a passkey later does it in that
 * window (after a sign-up through carryOn, `p.page`), and not after a further sign-up on the same device.
 *
 * `release()`: the device the visitor had before, for a window that closed having made no passkey.
 */
export const openVault = async (p, page = p.page) => {
    const [vault] = await Promise.all([p.context.waitForEvent("page", { timeout: T }), page.click(`${NAME_FORM} button[type="submit"]`)]);
    const had = { cdp: p.cdp, authenticatorId: p.authenticatorId };
    try {
        Object.assign(p, await equip(p, vault, p.hasPrf ?? true, had));
    } catch (e) {
        // (The window had gone already: the invite's page said the sign-up could not go on.)
        if (!vault.isClosed()) throw e;
    }
    return { vault, release: () => Object.assign(p, had) };
};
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
    await p.page.waitForSelector(`#login, ${NAME_FORM} #name`, { timeout: T });
    if (await visible(p.page, "#login")) {
        await p.page.fill("#login", handle);
        await p.page.click("#approve");
    }
    await p.page.waitForSelector(`${NAME_FORM} #name:not([disabled])`, { timeout: T });
};
/** The sign-up service's first page: its first way. And the form of the invite's page, where the name is chosen. */
export const HOW = "#providers button >> nth=0";
export const NAME_FORM = "main form";
export const nameHint = async (page) => ((await page.locator("#name-says").innerText().catch(() => "")) ?? "").trim();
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
