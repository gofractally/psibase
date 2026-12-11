// Shared by the dock's browser scripts: a visitor with a virtual passkey, the steps through sign-up, and what a
// frame did. Run from a directory that holds node_modules/playwright-core.
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=<ca.pem> node <script>.mjs <port>
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { chromium } from "playwright-core";

export const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
export const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
export const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
export const originOf = (app) => `https://${app}.${root}`;
export const WWW = originOf("www");
/** THE DOCK: a page of the supervisor's own host, `/dock/`, with the app in front and its route in the fragment. */
export const HOME = `${originOf("supervisor")}/dock`;
/** Where the old dock was: an address there is sent on to the dock. */
export const OLD_HOME = originOf("home");
/** Whether an address is the dock's. (The sign-in pages are on the same host: the path tells them apart.) */
export const atDock = (url) => {
    try {
        const u = new URL(url);
        return u.host === `supervisor.${root}` && (u.pathname === "/dock" || u.pathname.startsWith("/dock/"));
    } catch {
        return false;
    }
};
/** Goes to one of the dock's addresses WITH A LOAD: another fragment of the same page would not load it anew. */
export const loadDock = async (page, fragment = "") => {
    await page.goto("about:blank");
    await page.goto(`${HOME}/${fragment}`);
};
export const shots = process.env.SHOTS ?? "/tmp/home-dock/shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
// (A page this suite serves itself at another host, to frame an app's page from, is "public" to Chromium while the
// node is on this machine; its request to the node would be stopped by the browser before the node could refuse it.)
export const browser = await chromium.launch({ executablePath: exe, headless: true, args: ["--disable-features=LocalNetworkAccessChecks"] });
export const T = 60000;

/** One visitor: a browser profile, one page, the passkeys of one device, and everything the page and its frames said. */
export const person = async (viewport = { width: 1280, height: 900 }) => {
    const context = await browser.newContext({ viewport });
    const page = await context.newPage();
    const log = [];
    const navigations = [];
    page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 400)}`));
    page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
    page.on("response", (r) => {
        if (r.status() >= 400) log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 160)}`);
    });
    page.on("requestfailed", (r) => log.push(`[failed] ${r.url().slice(0, 160)} ${r.failure()?.errorText}`));
    page.on("framenavigated", (f) => navigations.push({ top: f === page.mainFrame(), depth: depthOf(f), url: f.url() }));
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
    });
    return { context, page, log, navigations };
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
            await browser.close();
            process.exit(1);
        }
        return false;
    }
};

const hostOf = (page) => new URL(page.url()).host;

/**
 * Whatever the sign-in pages and the development provider show is answered until `until()` holds: a new name is
 * signed up; "Continue as <name>" is pressed where the network asks which account an app is opened as.
 */
export const carryOn = async (p, name, until, ms = 90000) => {
    const { page } = p;
    const visible = (sel) => page.locator(sel).isVisible().catch(() => false);
    const end = Date.now() + ms;
    const did = [];
    let started = false, approved = false, created = false, how = false, named = false, kept = false, continued = 0, switched = 0, loggedOut = false;
    while (!(await until().catch(() => false))) {
        if (Date.now() > end) throw new Error(`the round did not end (did: ${did.join(", ") || "nothing"})`);
        const signup = hostOf(page).startsWith("x-signup.");
        const sup = hostOf(page) === `supervisor.${root}`;
        const go = page.locator("button.si-btn", { hasText: `Continue as ${name}` });
        if (sup && continued < 3 && (await go.isVisible().catch(() => false))) {
            await go.click().catch(() => {});
            continued++;
            did.push(`pressed "Continue as ${name}"`);
            await page.waitForTimeout(600);
        } else if (sup && switched < 3 && (await page.locator("button", { hasText: `Switch to ${name}` }).last().isVisible().catch(() => false))) {
            // The supervisor's switching page (an app that is entered as another account of this browser's): its own question.
            await page.locator("button", { hasText: `Switch to ${name}` }).last().click().catch(() => {});
            switched++;
            did.push(`pressed "Switch to ${name}"`);
            await page.waitForTimeout(600);
        } else if (sup && name === "" && !loggedOut && (await page.locator("button", { hasText: /^Log out$/ }).last().isVisible().catch(() => false))) {
            // Signing out (carried with no name): the sign-in page's own question, "Log out of <host>?".
            await page.locator("button", { hasText: /^Log out$/ }).last().click().catch(() => {});
            loggedOut = true;
            did.push('pressed "Log out"');
            await page.waitForTimeout(600);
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
        } else if (!named && signup && (await visible("#form:not([hidden]) #create"))) {
            if ((await page.inputValue("#name")) !== name) await page.fill("#name", name);
            await page.waitForSelector("#create:not([disabled])", { timeout: T });
            await page.click("#create");
            named = true;
            did.push(`made the account ${name}`);
        } else if (!kept && (await visible("#fb-keep:not([hidden]) #fb-kept"))) {
            await page.click("#fb-kept");
            kept = true;
        }
        await page.waitForTimeout(250);
    }
    return did;
};

/** Signs `name` up at the landing page and waits for its signed-in view. */
export const signUpAtWww = async (p, name) => {
    const { page } = p;
    await page.goto(`${WWW}/`);
    await page.locator("[data-sign-in]").first().click();
    await page.waitForURL((u) => u.host !== `www.${root}`, { timeout: T });
    await carryOn(p, name, async () => hostOf(page) === `www.${root}`);
    await page.waitForFunction(() => document.documentElement.dataset.view === "home", null, { timeout: T });
    await page.waitForSelector(`#account-button[data-user="${name}"]`, { timeout: T });
};

/** The frame of `app` in the dock (a Playwright Frame), or undefined. */
export const frameOf = (page, app) => page.frames().find((f) => f.parentFrame() === page.mainFrame() && new URL(f.url() || "about:blank").host === `${app}.${root}`);
/** What the dock says it has (`window.__home`). */
export const dockState = (page) => page.evaluate(() => JSON.parse(JSON.stringify({ account: window.__home.account, active: window.__home.active, open: window.__home.open, routes: window.__home.routes, frames: window.__home.frames, titles: window.__home.titles, heights: window.__home.heights, others: window.__home.others, oneSupervisor: window.__home.oneSupervisor })));
export const done = async () => {
    console.log(`\n${passed} passed, ${failed} failed`);
    await browser.close();
    process.exit(failed ? 1 : 0);
};
