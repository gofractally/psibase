// Walks the demo store (store.sh) in a browser, as a new visitor: signs up
// at the store, accepts psi and claims the 100.0000 psi every sign-up is
// sent (it waits until then: the visitor's own balance starts at 0), pays
// an invoice at the wallet, lets the store take
// payments, buys without the wallet's page, and is refused what is over
// the limit.
//
//   node store-check.mjs [port] [store account]
//
//   PLAYWRIGHT_CORE  a directory whose node_modules has playwright-core
//   CHROME           the browser to drive
//   SHOTS            where screenshots go (default /tmp/store-shots)
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { claimWelcome, welcomeWaits } from "../../packages/user/Tokens/ui/e2e/welcome.mjs";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");
// The chain under test is named by whoever runs this: there is no default
// port, so that a script run without one never reaches a chain it was not
// meant for.
const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
const STORE = process.argv[3] ?? "storeapp";
const shots = process.env.SHOTS ?? "/tmp/store-shots";
fs.mkdirSync(shots, { recursive: true });
const name = `shop${Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("")}`;
const root = `psibase.localhost:${port}`;
const SITE = `https://${STORE}.${root}`;
const WALLET = `https://tokens.${root}`;
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1100, height: 900 }, colorScheme: "dark" });
const page = await context.newPage();
const log = [];
page.on("console", (m) => log.push(`${m.type()} ${m.text().slice(0, 300)}`));
page.on("pageerror", (e) => log.push(`pageerror ${e.message.slice(0, 300)}`));
if (process.env.DEBUG) page.on("framenavigated", (f) => f === page.mainFrame() && console.log(`  nav ${f.url().slice(0, 200)}`));
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
});
let n = 0;
const shot = async (what) => {
    await page.waitForTimeout(400);
    const file = `${shots}/${String(++n).padStart(2, "0")}-${what}.png`;
    await page.screenshot({ path: file, fullPage: true });
    return file;
};
const T = 60000;
const host = () => new URL(page.url()).host;
const main = () => page.locator("main");
/** Answers whatever the sign-in app asks until the browser is on `to`. */
const through = async (to) => {
    const visible = (sel) => page.locator(sel).first().isVisible().catch(() => false);
    const did = new Set();
    const once = async (what, run) => {
        if (!did.has(what)) {
            did.add(what);
            await run();
        }
    };
    const end = Date.now() + 120000;
    while (host() !== to || (await visible("#signin"))) {
        if (Date.now() > end) throw new Error(`did not reach ${to}; did: ${[...did].join(", ")}`);
        if (await visible(`#acct-list button:has-text("${name}")`)) await once("choose", () => page.click(`#acct-list button:has-text("${name}")`));
        else if ((await visible("#view-welcome:not([hidden]) #start-name")) && !did.has("start"))
            await once("start", async () => {
                await page.fill("#start-name", name);
                await page.click("#btn-create");
            });
        else if (await visible("#acct-providers button")) await once("provider", () => page.click("#acct-providers button >> nth=0"));
        else if (await visible("#login"))
            await once("login", async () => {
                await page.fill("#login", name);
                await page.click("#approve");
            });
        else if (await visible("#acct-create:not([disabled])")) await once("create", () => page.click("#acct-create"));
        await page.waitForTimeout(300);
    }
};
const storeSays = (text) => page.locator("#note", { hasText: text }).waitFor({ timeout: T });
// The token the store is paid in: its number, from the store's own site
// (store.sh puts it there), and what it is called, as the store shows it
// (the wallet's word for it). Read once the visitor is signed in.
let TOKEN;
let UNIT;
// The visitor's balance of it, asked in a tab of the wallet: balances are private,
// and the store asking for them would have the visitor asked whether to
// trust it with them.
let walletTab;
const balance = async () => {
    if (!walletTab) {
        walletTab = await context.newPage();
        await walletTab.goto(`${WALLET}/`);
        await walletTab.locator("main").getByText("Your tokens").first().waitFor({ timeout: T });
    }
    const got = await walletTab.evaluate(async () => {
        const lib = await import("/common/common-lib.js");
        return lib.getSupervisor().functionCall({ service: "tokens", plugin: "plugin", intf: "helpers", method: "getUserBalances", params: [] });
    });
    return got.find((line) => line.tokenId === TOKEN)?.balance ?? "0";
};

const results = [];
const step = async (label, run) => {
    try {
        const out = await run();
        results.push(true);
        console.log(`PASS ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        results.push(false);
        console.log(`FAIL ${label} — ${String(e.message ?? e).split("\n")[0]}`);
        console.log(`     at ${page.url()}`);
        console.log("     text: " + (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 400));
        for (const l of [...new Set(log)].filter((l) => !l.includes("Function call")).slice(-6)) console.log("     " + l);
        await page.screenshot({ path: `${shots}/fail-${results.length}.png`, fullPage: true }).catch(() => {});
        throw e;
    }
};

try {
    await step(`a new visitor signs up as ${name} at the store and is shown as signed in`, async () => {
        await page.goto(`${SITE}/`);
        await through(`${STORE}.${root}`);
        await page.locator("#who", { hasText: `Signed in as ${name}` }).waitFor({ timeout: T });
        await page.locator("#standing", { hasText: "asks you at your wallet each time" }).waitFor({ timeout: T });
        TOKEN = (await page.evaluate(() => fetch("/token.json").then((r) => r.json()))).token;
        UNIT = (await page.locator(".unit").first().innerText()).trim();
        if (!Number.isInteger(TOKEN) || !UNIT) throw new Error(`the store names no token: ${TOKEN} "${UNIT}"`);
        return await shot("store");
    });

    await step("the visitor has 0.0000 psi of their own and has not accepted psi: 100.0000 waits from genesis; they accept psi and claim it in the wallet, and then have 100.0000 with nothing waiting", async () => {
        await page.goto(`${WALLET}/`);
        await through(`tokens.${root}`);
        const row = main().locator('[data-testid="token-row"]', { hasText: UNIT });
        // (The wallet's row shows one short number and carries the amounts in full only where they are not zero,
        // gofractally/psibase#2848: none of the visitor's own psi, and what waits from genesis as "held for you".)
        await row.locator('[data-testid="token-total"][data-held-for-you]').waitFor({ timeout: T });
        if (await row.locator('[data-testid="token-total"][data-yours]').count()) throw new Error(`the visitor's row shows psi of their own before they accepted it: "${(await row.innerText()).replace(/\s+/g, " ")}"`);
        if ((await balance()) !== "0" && (await balance()) !== "0.0000") throw new Error(`the visitor has ${await balance()} psi before accepting it`);
        await row.click();
        const psi = Number(new URL(page.url()).pathname.split("/").pop());
        const said = await welcomeWaits(page, { root, psi });
        await claimWelcome(page, { root, psi });
        if ((await balance()) !== "100.0000") throw new Error(`the visitor has ${await balance()} psi`);
        return said;
    });

    await step("Pay at the wallet: the wallet shows the store, 1.25 psi and the order; paid, the visitor is back at the store, which says so", async () => {
        await page.goto(`${SITE}/`);
        await page.locator("#buy-invoice:not([disabled])").click({ timeout: T });
        await page.waitForURL((u) => u.host === `tokens.${root}` && u.pathname === "/invoice", { timeout: T });
        await main().locator('[data-testid="invoice-amount"]', { hasText: `1.2500 ${UNIT}` }).waitFor({ timeout: T });
        await main().locator('[data-testid="invoice"]').getByText(STORE, { exact: true }).waitFor({ timeout: T });
        await main().locator('[data-testid="invoice-memo"]', { hasText: "Coffee, order" }).waitFor({ timeout: T });
        const file = await shot("invoice");
        await main().getByRole("button", { name: /^Pay 1\.25/ }).click();
        await page.waitForURL((u) => u.host === `${STORE}.${root}`, { timeout: T });
        await storeSays("Your wallet says you paid for order");
        if ((await balance()) !== "98.7500") throw new Error(`the visitor has ${await balance()} psi`);
        return file;
    });

    await step("Buying without the wallet's page is not offered before the visitor allows it; asked, the wallet shows the limits; allowed, the visitor is back at the store", async () => {
        if (await page.locator("#buy-now").isVisible()) throw new Error("Buy now is offered with no permission");
        await page.locator("#ask").click({ timeout: T });
        await page.waitForURL((u) => u.host === `tokens.${root}` && u.pathname === "/permission-request", { timeout: T });
        await main().locator('[data-testid="permission-each"]', { hasText: `2.0000 ${UNIT}` }).waitFor({ timeout: T });
        await main().locator('[data-testid="permission-total"]', { hasText: `10.0000 ${UNIT}` }).waitFor({ timeout: T });
        const file = await shot("permission-request");
        await main().getByRole("button", { name: "Allow", exact: true }).click();
        await page.waitForURL((u) => u.host === `${STORE}.${root}`, { timeout: T });
        await storeSays("You let this store take payments");
        await page.locator("#standing", { hasText: "10.0000 is left for now" }).waitFor({ timeout: T });
        return file;
    });

    await step("Buy now: paid with the wallet never opened; a crate, which is more than one payment may be, is refused by the wallet and nothing is taken", async () => {
        const visits = [];
        const seen = (frame) => frame === page.mainFrame() && visits.push(new URL(frame.url()).host);
        page.on("framenavigated", seen);
        await page.locator("#buy-now").click();
        await storeSays(`Paid 1.25 ${UNIT} for a coffee`);
        await page.locator("#standing", { hasText: "It has taken 1.2500, and 8.7500 is left for now" }).waitFor({ timeout: T });
        await page.locator("#buy-large").click();
        await storeSays("One payment may be at most 2.0000");
        await page.locator("#standing", { hasText: "It has taken 1.2500, and 8.7500 is left for now" }).waitFor({ timeout: T });
        page.off("framenavigated", seen);
        if (visits.length) throw new Error(`the tab went to ${visits.join(" > ")}`);
        const end = Date.now() + T;
        while ((await balance()) !== "97.5000") {
            if (Date.now() > end) throw new Error(`the visitor has ${await balance()} psi, not 97.5000`);
            await page.waitForTimeout(500);
        }
        return await shot("bought");
    });

    await step("the wallet's Settings lists the store with what it took, and takes the permission back; the store is back to asking each time", async () => {
        await page.goto(`${WALLET}/settings`);
        const row = main().locator('[data-testid="standing-row"]', { hasText: STORE });
        await row.locator('[data-testid="standing-taken"]', { hasText: `Taken: 1.2500 ${UNIT}` }).waitFor({ timeout: T });
        const file = await shot("settings");
        await row.getByRole("button", { name: "Take back" }).click();
        await row.waitFor({ state: "detached", timeout: T });
        await page.goto(`${SITE}/`);
        await page.locator("#standing", { hasText: "asks you at your wallet each time" }).waitFor({ timeout: T });
        if (await page.locator("#buy-now").isVisible()) throw new Error("Buy now is still offered");
        return file;
    });
} catch {
    // Said by the step that failed.
}
const failed = results.filter((ok) => !ok).length;
console.log(`\n${results.length - failed} passed, ${failed} failed; visitor ${name}; screenshots in ${shots}`);
await browser.close();
process.exit(failed ? 1 : 0);
