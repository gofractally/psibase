// Profiles' page (profiles.<root>), a view of the profiles service's client
// plugin, end to end in Chromium with a virtual passkey against a running
// node whose Supervisor has the host of client plugins, with this page and
// profiles' /client/client-plugin.wasm on the profiles site.
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> node profile.mjs [port]
//
// Prints what it saw at each step and FAIL with the reason; exits 1 on a failure.
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");
const port = process.argv[2] ?? "8733"; const root = `psibase.localhost:${port}`;
const A = "prof" + Array.from({ length: 5 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const exe = path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 900, height: 1000 } });
const page = await context.newPage();
const log = [];
page.on("console", (m) => log.push(`[${m.type()}] ${m.text().slice(0, 240)}`));
page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 240)}`));
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
await cdp.send("WebAuthn.addVirtualAuthenticator", { options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true } });
const say = (...a) => console.log(...a);
let failed = false;
const expect = (cond, text) => { if (!cond) throw new Error(text); };
try {
    await page.goto(`https://profiles.${root}/`);
    await page.waitForTimeout(4000);
    say("first visit lands at", page.url().slice(0, 110));
    if (page.url().includes("sign-in.html")) {
        await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 60000 });
        await page.fill("#start-name", A);
        await page.click("#btn-create");
        await page.waitForSelector("#acct-providers button", { timeout: 60000 });
        await page.click("#acct-providers button >> nth=0");
        const provider = await page.waitForSelector("#login", { timeout: 4000 }).catch(() => null);
        if (provider) { await page.fill("#login", A); await page.click("#approve"); }
        await page.waitForURL((u) => u.host === `profiles.${root}`, { timeout: 60000 });
        say("signed up as", A, "back at", page.url());
    }
    await page.waitForFunction(() => document.getElementById("who").textContent !== "Connecting", null, { timeout: 30000 });
    say("who:", await page.textContent("#who"), "| banner hidden:", await page.isHidden("#banner"));
    expect((await page.textContent("#who")) === `@${A}`, "the page is not signed in as the account");
    await page.waitForFunction(() => !document.getElementById("display-name").disabled, null, { timeout: 20000 });
    await page.fill("#display-name", "Alice of the Host");
    await page.fill("#bio", "written through the client plugin");
    await page.click("#save");
    await page.waitForFunction(() => /Saved|Not saved/.test(document.getElementById("save-status").textContent), null, { timeout: 40000 });
    say("save:", await page.textContent("#save-status"));
    expect((await page.textContent("#save-status")) === "Saved", "the profile was not saved");
    await page.reload();
    await page.waitForFunction(() => document.getElementById("display-name").value !== "", null, { timeout: 30000 });
    say("after reload:", await page.inputValue("#display-name"), "/", await page.inputValue("#bio"));
    expect((await page.inputValue("#display-name")) === "Alice of the Host" && (await page.inputValue("#bio")) === "written through the client plugin", "what was saved is not what is shown after a reload");
    say("requests:", (await page.textContent("#requests")).trim(), "| granted:", (await page.textContent("#granted")).trim());
    say("PASS");
} catch (e) {
    failed = true;
    say("FAIL", e.message.slice(0, 300), "at", page.url().slice(0, 120));
}
for (const l of log.filter((l) => /error|pageerror|client host|profiles:/i.test(l)).slice(-12)) say("   ", l);
await browser.close();
process.exit(failed ? 1 : 0);
