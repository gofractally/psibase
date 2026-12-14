// walk-lib.mjs: what the walks of this directory share: a headless Chromium, a device (a browser context with a
// virtual passkey device), sign-up, sign-in on a second device, and "open an app in the Home dock".
//
// THE WAY THROUGH A SIGN-UP IS THE TREE'S ONE: Supervisor/ui/e2e/signup-steps.mjs (`carryOn`): the sign-up
// service's page, its development provider, the invite's own page where the name is chosen, the vault's window
// where the passkey is made, Home (gofractally/psibase#2532: every new account enters by an invite). Nothing of
// that way is written a second time here.
//
// The chain: https on loopback (signup-steps.mjs's `S`), named by whoever runs the walk; there is no default port,
// so that a walk run without one never reaches a chain it was not meant for.
//   PSIBASE_HOST=<the network's name> PSIBASE_PORT=<its TLS port> CHROME=<a Chromium that trusts the chain's
//   certificate> NODE_EXTRA_CA_CERTS=<its CA> PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>
//   node <walk>.mjs
//
// WHAT IS AUTOMATED INSTEAD OF A PERSON (everything else is pressed as a person presses it):
//   - THE PASSKEY. Each device has Chromium's VIRTUAL AUTHENTICATOR (signup-steps.mjs `equip`), so no passkey
//     sheet is ever shown.
//   - PRF. By default a device's passkey is WITHOUT PRF. Reason: the only way to give a SECOND device the same
//     passkey is CDP's WebAuthn.getCredentials / addCredential, and that copy does not carry a credential's PRF
//     secret. The vault's own answer to a passkey without PRF is "the passkey's password": a random secret it
//     makes at sign-up and hands to the person's password manager, and asks for on a device that has the passkey
//     and not the vault. This module plays the password manager: `carryOn` reads that password at sign-up, it is
//     kept with the passkey in ACCOUNTS_FILE, and typed on the account's other devices. So every device of an
//     account derives THE SAME VAULT, which is what an app's keys come from.
//     newDevice(browser, { prf: true }) gives a PRF passkey: that account can have no second device here.
//
// A DEVICE is one browser context with ONE page that has the passkey device: `device.page`. A SIGN-UP CHANGES
// WHICH PAGE THAT IS: the passkey is made in the vault's window, which ends in Home, and that window is the
// device's page from then on (read `device.page` after signUp, never a page held from before it).
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { S, carryOn, equip } from "../../Supervisor/ui/e2e/signup-steps.mjs";

const pwHome = process.env.PLAYWRIGHT_CORE;
if (!pwHome) {
    console.error("PLAYWRIGHT_CORE: a directory that holds node_modules/playwright-core (there is no default)");
    process.exit(2);
}
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

export const HOST = process.env.PSIBASE_HOST ?? "psibase.localhost";
export const PORT = process.env.PSIBASE_PORT;
if (!/^\d+$/.test(PORT ?? "")) {
    console.error("PSIBASE_PORT: the TLS port of the chain under test (there is no default)");
    process.exit(2);
}
export const root = `${HOST}:${PORT}`;
export const originOf = (app) => `${S}://${app}.${root}`;
/** The passkeys (private keys of throwaway test accounts) and passkey passwords the walks made, for a later device or walk. */
export const ACCOUNTS_FILE = process.env.WALK_ACCOUNTS ?? path.join(os.tmpdir(), `keynotes-walk-accounts-${HOST}.json`);
const CHROME =
    process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const until = async (what, fn, ms = 60000, every = 300) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await Promise.resolve().then(fn).catch(() => undefined);
        if (got) return got;
        if (Date.now() > end) throw new Error(`waited ${ms / 1000}s for: ${what}`);
        await sleep(every);
    }
};
const vis = (l) => l.first().isVisible().catch(() => false);

const readAccounts = () => {
    try {
        return JSON.parse(fs.readFileSync(ACCOUNTS_FILE, "utf8"));
    } catch {
        return {};
    }
};
const writeAccount = (name, record) => {
    const all = readAccounts();
    all[name] = record;
    fs.writeFileSync(ACCOUNTS_FILE, JSON.stringify(all, null, 1), { mode: 0o600 });
};
/** What is kept of an account a walk made: `{ credentials, password, prf }`, or undefined. */
export const known = (name) => readAccounts()[name];

/** A headless Chromium (never a browser window). `args`: more switches. */
export const launch = async ({ args = [] } = {}) => chromium.launch({ executablePath: CHROME, headless: true, args });

/**
 * One device: a fresh isolated browser context with one page and a virtual passkey device (see the top).
 * `prf`: whether its passkeys have PRF (default false, so that the account can have a second device).
 * (Its members are what signup-steps.mjs calls a visitor: context, page, cdp, authenticatorId, log, visited, hasPrf.)
 */
export const newDevice = async (browser, { width = 1280, height = 800, prf = false, label = "" } = {}) => {
    const context = await browser.newContext({ viewport: { width, height } });
    const page = await context.newPage();
    const device = { label, context, page, log: [], visited: [], hasPrf: prf, prf, account: null, close: () => context.close() };
    Object.assign(device, await equip(device, page, prf));
    return device;
};

/** Who the dock's page says is signed in (null: nobody, or the page is not the dock). */
export const dockAccount = (device) => device.page.evaluate(() => window.__home?.account ?? null).catch(() => null);

const pressSignIn = async (page) => {
    await page.goto(`${originOf("home")}/`);
    await page.locator('#welcome button[data-do="sign-in"], button[data-do="sign-in"]').first().click({ timeout: 60000 });
    await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: 60000 });
    await page.waitForTimeout(800);
};
const settleAtHome = async (device, name) => {
    await until(`the dock to show ${name}`, async () => (await dockAccount(device)) === name, 60000);
    device.account = name;
};

/**
 * Makes the account `name` as a person does from Home: Sign in, the sign-in page's button for a new account, then
 * the tree's way through a sign-up (signup-steps.mjs `carryOn`). Ends at the dock (home.<host>), signed in, IN
 * THE VAULT'S WINDOW, which is `device.page` from here on. The passkey and, for a passkey without PRF, the
 * vault's passkey password are kept in ACCOUNTS_FILE so that `signIn` can bring the account to another device, in
 * this process or a later one. Returns `{ account, password }` (password undefined for a PRF device).
 */
export const signUp = async (device, name) => {
    await pressSignIn(device.page);
    const page = device.page;
    // The first screen's button for the sign-in provider ("New here?"); a browser that knows an account already
    // has a press of its own for a new one.
    const first = page.locator("#start-new:not([hidden]) #start-providers button").first();
    const another = page.locator('button:has-text("New account: Create an account")').first();
    await until("the sign-in page's button for a new account", async () => (await vis(first)) || (await vis(another)), 60000);
    await ((await vis(first)) ? first : another).click();
    try {
        await carryOn(device, name, { host: `home.${root}` });
    } catch (e) {
        const at = device.page;
        throw new Error(`${e.message}; at ${at.url().slice(0, 140)}: ${(await at.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300)}`);
    }
    await device.invitePage?.close().catch(() => {});
    await settleAtHome(device, name);
    const { credentials } = await device.cdp.send("WebAuthn.getCredentials", { authenticatorId: device.authenticatorId });
    writeAccount(name, { credentials, password: device.password ?? null, prf: device.prf, made: new Date().toISOString(), host: root });
    return { account: name, password: device.password };
};

/**
 * Signs the EXISTING account `name` in on another device (a fresh one from newDevice): the account's passkey is
 * put into this device's passkey device (CDP addCredential, from ACCOUNTS_FILE), then the sign-in is pressed as a
 * person presses it from Home: Sign in, the name, the passkey (answered by the virtual device), and the passkey's
 * password typed where the vault asks (the password manager's part). Ends at the dock, signed in.
 * Works for accounts made by `signUp` on a device WITHOUT PRF (the default); see the top for why.
 */
export const signIn = async (device, name) => {
    const record = known(name);
    if (!record) throw new Error(`${name} was not made by a walk (no passkey for it in ${ACCOUNTS_FILE})`);
    if (record.prf) throw new Error(`${name} was made with a PRF passkey: its PRF secret cannot be copied to another virtual device (make it on newDevice(browser) without { prf: true })`);
    if (device.prf) throw new Error("this device makes PRF passkeys; a carried passkey has no PRF secret: use newDevice(browser) without { prf: true }");
    const { page } = device;
    const have = (await device.cdp.send("WebAuthn.getCredentials", { authenticatorId: device.authenticatorId })).credentials.map((c) => c.credentialId);
    for (const credential of record.credentials) if (!have.includes(credential.credentialId)) await device.cdp.send("WebAuthn.addCredential", { authenticatorId: device.authenticatorId, credential });
    await pressSignIn(page);
    const end = Date.now() + 120000;
    let named = false, typed = false, continued = 0;
    for (;;) {
        if (Date.now() > end) throw new Error(`the sign-in of ${name} did not end; at ${page.url().slice(0, 140)}: ${(await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300)}`);
        const host = new URL(page.url()).host;
        if (host === `home.${root}` && named) break;
        const go = page.locator("button.si-btn", { hasText: `Continue as ${name}` });
        if (host === `supervisor.${root}` && named && continued < 3 && (await vis(go))) {
            await go.click().catch(() => {});
            continued++;
        } else if (!named && (await vis(page.locator("#view-welcome:not([hidden]) #start-name")))) {
            await page.fill("#start-name", name);
            await page.waitForSelector("#btn-create:not([disabled])", { timeout: 60000 });
            await page.click("#btn-create");
            named = true;
        } else if (host === `vault.${root}` && !typed && record.password && (await vis(page.locator("#fb-ask:not([hidden]) #fb-input")))) {
            await page.fill("#fb-name", name);
            await page.fill("#fb-input", record.password);
            await page.locator("#fb-form button[type=submit], #fb-form button.primary").first().click();
            typed = true;
        } else if (host === `vault.${root}`) {
            const gesture = page.locator("button:visible", { hasText: /Use your passkey|Try again/ });
            if (await vis(gesture)) await gesture.first().click().catch(() => {});
        }
        await sleep(300);
    }
    await settleAtHome(device, name);
    return { account: name, typedPassword: typed };
};

/** The frame of `service`'s page in the dock, if it is there (a direct child of the dock's page, not an approval page). */
export const appFrame = (device, service) =>
    device.page.frames().find((f) => f.parentFrame() === device.page.mainFrame() && f.url().startsWith(`${originOf(service)}/`) && !f.url().includes("/approve.html"));

/**
 * Opens the installed app `service` in the Home dock, by the dock's own address https://home.<host>/@<service><path>,
 * and returns the app's Frame. The dock frames ONLY an app the app store lists: for any other account it shows a
 * line with a link and no frame, and this throws with what the dock says.
 * `ready(frame)`: an extra condition to wait for (default: the frame's document has a body with something in it).
 */
export const openApp = async (device, service, { path: at = "/", ready, timeout = 60000 } = {}) => {
    const { page } = device;
    if (!device.account) throw new Error("nobody is signed in on this device (signUp or signIn first)");
    await page.goto(`${originOf("home")}/@${service}${at}`);
    const isReady = ready ?? (async (f) => ((await f.locator("body").innerText().catch(() => "")).trim().length > 0 ? true : (await f.locator("body *").count()) > 3));
    try {
        return await until(
            `${service} in the dock`,
            async () => {
                const frame = appFrame(device, service);
                if (frame && !frame.isDetached() && (await isReady(frame))) return frame;
                // (The dock's own press that enters an app as the account, where a dock still asks for one.)
                const connect = page.locator('#note:not([hidden]) [data-do="connect"]');
                if (await vis(connect)) await connect.click().catch(() => {});
                return undefined;
            },
            timeout,
        );
    } catch (e) {
        const said = (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300);
        throw new Error(`${e.message}; the dock (${page.url()}) says: ${said}`);
    }
};

/** A random obviously-test name of 10 characters: `prefix` (cut to 7) and random letters after it. A name can be made once on a chain. */
export const testName = (prefix) => {
    const head = prefix.slice(0, 7);
    return head + Array.from({ length: 10 - head.length }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
};
