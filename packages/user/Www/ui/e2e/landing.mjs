// The network's front page for a visitor and for an account
// (gofractally/psibase#2329). In Chromium with a virtual passkey, against a
// running node that requires an identity, with `www` installed and the
// bare name pointed at it (tools/tokens2-demo/demo-chain.sh), whose
// sign-up service uses the development provider or a stand-in with a page
// (#login, #approve).
//
//   NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node landing.mjs <port> [name]
//
// The rules it holds the pages to:
//   - a visitor who is not signed in gets the landing page at www and at
//     the network's bare name: no sign-in page, no supervisor, no error;
//   - someone signed in on this browser who comes by the network's name
//     gets their home page with no prompt (Supervisor e2e/home-signed-in.mjs);
//   - an app that did not make itself public still sends them to sign in;
//   - the page's call to action signs them up and brings them back to
//     their home page, which then shows first on every visit;
//   - signing out of the browser brings the landing page back.
//
// SHOTS=<dir> also saves pictures of the landing page, wide and narrow.
// Every step prints "ok" or "FAIL"; the first failure ends the run.
import { chromium } from "playwright-core";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const S = "https";
const rand = () =>
    Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// The chain under test is named by whoever runs this: there is no default
// port, so that a script run without one never reaches a chain it was not
// meant for.
const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
const A = process.argv[3] ?? `la${rand()}1`;
// The network's host name: each test network has its own (PSIBASE_HOST).
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
const WWW = `${S}://www.${root}`;
const shots = process.env.SHOTS ?? "/tmp/landing-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(
        os.homedir(),
        "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
        "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    );
const browser = await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
const page = await context.newPage();
const log = [];
const visited = [];
const asked = [];
page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
page.on("request", (r) => asked.push(r.url()));
page.on("response", (r) => {
    if (r.status() >= 400) log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 150)}`);
});
page.on("framenavigated", (f) => f === page.mainFrame() && visited.push(f.url()));
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: {
        protocol: "ctap2",
        ctap2Version: "ctap2_1",
        transport: "internal",
        hasResidentKey: true,
        hasUserVerification: true,
        isUserVerified: true,
        hasPrf: true,
        hasLargeBlob: true,
        automaticPresenceSimulation: true,
    },
});

let passed = 0;
const step = async (label, fn) => {
    log.length = 0;
    visited.length = 0;
    asked.length = 0;
    try {
        const out = await fn();
        passed++;
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        const shot = `${shots}/fail.png`;
        await page.screenshot({ path: shot }).catch(() => {});
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        console.log(`     at ${page.url()}  (${shot})`);
        const text = await page.locator("body").innerText().catch(() => "");
        console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 400));
        console.log("     visited: " + visited.join(" -> ").slice(0, 900));
        for (const l of log.slice(-20)) console.log("     " + l);
        console.log(`\n${passed} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const T = 30000;
const visible = (sel) => page.locator(sel).first().isVisible().catch(() => false);
const session = async () => (await (await context.request.get(`${WWW}/common/whoami`)).json()).account;
const errors = () => log.filter((l) => l.startsWith("[pageerror]") || l.startsWith("[console.error]") || l.startsWith("[http"));

await step("a visitor gets the landing page at www: no sign-in page, no supervisor, no error", async () => {
    const started = Date.now();
    await page.goto(`${WWW}/`, { waitUntil: "load" });
    const took = Date.now() - started;
    check(new URL(page.url()).host === `www.${root}`, `sent to ${page.url()}`);
    check(await visible("#landing h1"), "the landing page is not showing");
    check(!(await visible("#home")), "the home page is showing to a visitor");
    await page.waitForTimeout(800);
    check(new URL(page.url()).host === `www.${root}`, `then sent to ${page.url()}`);
    // Of the supervisor only the small page that says whether this browser
    // is signed in: not the supervisor itself, its library or a plugin.
    const fromSupervisor = asked.filter((u) => new URL(u).host.startsWith("supervisor."));
    const heavy = fromSupervisor.filter((u) => {
        const p = new URL(u).pathname;
        return p === "/" || p.includes("common-lib") || p.endsWith(".wasm") || /\/assets\/(index|main|vendor)-/.test(p);
    });
    check(fromSupervisor.some((u) => u.endsWith("/signed-in.html")), "the page did not ask whether this browser is signed in");
    check(heavy.length === 0, `the supervisor was loaded for a visitor: ${heavy.join(" ")}`);
    check(errors().length === 0, `errors: ${errors().join(" | ")}`);
    check((await session()) === null, `the session says ${await session()}`);
    const href = await page.getAttribute("#landing [data-sign-in]", "href");
    check(href?.startsWith(`${S}://supervisor.${root}/sign-in.html?`), `the call to action goes to ${href}`);
    const requests = asked.filter((u) => !u.startsWith("data:")).length;
    return `${took} ms to load, ${requests} requests`;
});

await step("pictures of the landing page, wide and narrow", async () => {
    // Everything that arrives on scroll is brought in first.
    await page.evaluate(() => document.querySelectorAll("#landing .reveal").forEach((el) => el.classList.add("in")));
    await page.waitForTimeout(900);
    await page.screenshot({ path: `${shots}/landing-wide.png`, fullPage: true });
    await page.screenshot({ path: `${shots}/landing-hero.png` });
    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForTimeout(300);
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    await page.screenshot({ path: `${shots}/landing-narrow.png`, fullPage: true });
    await page.setViewportSize({ width: 1280, height: 900 });
    check(overflow <= 0, `the narrow page is ${overflow}px wider than the screen`);
    return shots;
});

await step("the network's bare name arrives at the landing page", async () => {
    await page.goto(`${S}://${root}/`);
    await page.waitForSelector("#landing h1", { timeout: T });
    check(new URL(page.url()).host === `www.${root}`, `it arrived at ${page.url()}`);
});

await step("an app that did not make itself public still sends a visitor to sign in", async () => {
    await page.goto(`${S}://tokens2.${root}/`);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    check(page.url().includes("/sign-in.html?app=tokens2"), `it arrived at ${page.url()}`);
});

await step(`the call to action signs ${A} up and brings them back to their home page`, async () => {
    await page.goto(`${WWW}/`);
    await page.click("#landing .lp-hero [data-sign-in]");
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    // A first account: the provider's button, then the username, then its passkey.
    await page.click("#start-providers button >> nth=0");
    const did = [];
    const once = async (what, run) => {
        if (did.includes(what)) return;
        did.push(what);
        await run();
    };
    const end = Date.now() + 90000;
    for (;;) {
        if (Date.now() > end) throw new Error(`did not get back to www; did: ${did.join(", ") || "nothing"}`);
        if (new URL(page.url()).host === `www.${root}`) break;
        if (await visible("#login"))
            await once("provider-page", async () => {
                await page.fill("#login", A);
                await page.click("#approve");
            });
        else if (await visible("#acct-name-form:not([hidden]) #acct-create:not([disabled])")) await once("create", () => page.click("#acct-create"));
        await page.waitForTimeout(300);
    }
    await page.waitForSelector("#home #account-button", { timeout: T });
    check(!(await visible("#landing")), "the landing page is still showing");
    check((await session()) === A, `the session says ${await session()}`);
    const who = await page.getAttribute("#account-button", "data-user");
    check(who === A, `the home page's account is ${who}`);
    // The account menu: who, and the entries every app's menu has.
    await page.click("#account-button");
    const menu = (await page.locator("#account-menu").innerText()).replace(/\s+/g, " ");
    for (const entry of [A, `@${A}`, "Profile", "Accounts & keys", "Theme", "Switch account", "Log out"])
        check(menu.includes(entry), `the account menu lacks "${entry}": ${menu}`);
    await page.click('#account-menu [data-theme-choice="dark"]');
    check((await page.evaluate(() => document.documentElement.dataset.theme)) === "dark", "choosing Dark did not set the theme");
    await page.waitForTimeout(300); // the menu has faded in
    await page.screenshot({ path: `${shots}/home-menu.png` });
    await page.click('#account-menu [data-theme-choice="system"]');
    await page.keyboard.press("Escape");
    check((await page.locator("#account-menu").count()) === 0, "Escape did not close the menu");
    await page.waitForTimeout(1500);
    await page.screenshot({ path: `${shots}/home-signed-in.png`, fullPage: true });
});

await step("the next visit shows the home page first, not the landing page", async () => {
    await page.goto(`${WWW}/`, { waitUntil: "commit" });
    await page.waitForSelector("#home", { state: "visible", timeout: T });
    const first = await page.evaluate(() => document.documentElement.dataset.view);
    check(first === "home", `the first view was ${first}`);
    check(!(await visible("#landing")), "the landing page showed");
});

await step("Log out in the account menu ends at the landing page, not at a request to sign in", async () => {
    await page.goto(`${WWW}/`);
    await page.click("#account-button");
    await page.click('#account-menu .menu-item:has-text("Log out")');
    await page.waitForSelector("#landing h1", { state: "visible", timeout: T });
    await page.waitForTimeout(1200);
    check(new URL(page.url()).host === `www.${root}`, `it ended at ${page.url()}`);
    check(await visible("#landing h1"), "the landing page is not showing");
    check((await session()) === null, `the session still says ${await session()}`);
});

await step("signing in again from the landing page needs no passkey: the browser is still signed in", async () => {
    await page.click("#landing .lp-hero [data-sign-in]");
    const end = Date.now() + T;
    while (new URL(page.url()).host !== `www.${root}` || !(await visible("#account-button"))) {
        if (Date.now() > end) throw new Error(`still at ${page.url()}`);
        if (await visible(`#acct-list button:has-text("${A}")`)) await page.click(`#acct-list button:has-text("${A}")`);
        await page.waitForTimeout(300);
    }
    check((await session()) === A, `the session says ${await session()}`);
});

await step("signing out of the browser brings the landing page back", async () => {
    await page.goto(`${S}://supervisor.${root}/sign-in.html?step=manage&app=www&path=/`);
    await page.waitForSelector("#btn-forget:not([hidden])", { timeout: T });
    await page.click("#btn-forget");
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    check((await session()) === null, `the session still says ${await session()}`);
    await page.goto(`${WWW}/`);
    await page.waitForSelector("#landing h1", { state: "visible", timeout: T });
    await page.waitForTimeout(800);
    check(new URL(page.url()).host === `www.${root}`, `sent to ${page.url()}`);
    check(await visible("#landing h1"), "the landing page is not showing");
});

console.log(`\n${passed} passed, 0 failed`);
await browser.close();
