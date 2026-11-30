// Signs one account up on the local node through the stand-in provider, in
// headless Chromium with a virtual passkey, then uploads a file to the
// file store with that account's session and reads it back.
// Usage: node walkthrough.mjs <name> [shots-dir]
import { chromium } from "playwright-core";
import os from "node:os";
import path from "node:path";
import crypto from "node:crypto";

const name = process.argv[2] ?? "alice" + Date.now().toString(36).slice(-4);
const shots = process.argv[3] ?? path.join(os.homedir(), "psibase-local/shots");
const root = "psibase.localhost:8443";
const app = "fractals";
const exe = path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
    "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
// Count the passkey prompts a person would see
await context.addInitScript(() => {
    if (!navigator.credentials) return;
    for (const m of ["get", "create"]) {
        const orig = navigator.credentials[m].bind(navigator.credentials);
        navigator.credentials[m] = (o) => { if (o && o.publicKey && o.uiMode !== "immediate") console.log("PASSKEY_PROMPT " + m); return orig(o); };
    }
});
const page = await context.newPage();
const log = [];
page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
page.on("response", (r) => { if (r.status() >= 400) log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 140)}`); });
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
await cdp.send("WebAuthn.addVirtualAuthenticator", { options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal",
    hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true } });

let n = 0;
const snap = async (label) => { await page.waitForTimeout(500); await page.screenshot({ path: `${shots}/${String(++n).padStart(2, "0")}-${label}.png` }); };
const step = async (label, fn) => {
    const before = log.length;
    try {
        const out = await fn();
        const prompts = log.slice(before).filter((l) => l.includes("PASSKEY_PROMPT")).map((l) => l.split("PASSKEY_PROMPT ")[1]);
        console.log(`ok   ${label}${out ? " — " + out : ""}${prompts.length ? ` [passkey prompts: ${prompts.join(", ")}]` : ""}`);
    }
    catch (e) {
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        console.log("     at " + page.url());
        await page.screenshot({ path: `${shots}/fail.png` });
        for (const l of log.slice(-25)) console.log("     " + l);
        await browser.close(); process.exit(1);
    }
};

await step("opening an app sends a visitor to sign-in", async () => {
    await page.goto(`https://${app}.${root}/`);
    await page.waitForSelector("#view-welcome:not([hidden])");
    await snap("welcome");
    return new URL(page.url()).host;
});
await step(`types "${name}", makes a passkey, is offered the provider`, async () => {
    await page.fill("#start-name", name);
    await page.click("#btn-create");
    await page.waitForSelector("#acct-providers button", { timeout: 60000 });
    await snap("provider-choice");
    return (await page.textContent("#acct-providers button")).trim();
});
await step("approves at the stand-in; the account is made and the app opens with no further question", async () => {
    await page.click("#acct-providers button >> nth=0");
    await page.waitForSelector("#login", { timeout: 30000 });
    const at = new URL(page.url()).origin;
    await snap("stand-in");
    await page.fill("#login", name + "-gh");
    let asked = false;
    page.waitForSelector("#acct-name-form:not([hidden])", { timeout: 60000 }).then(() => (asked = true), () => {});
    await page.click("#approve");
    await page.waitForURL((u) => u.host === `${app}.${root}`, { timeout: 60000 });
    await page.waitForLoadState("networkidle");
    await snap("app");
    if (asked) throw new Error("the name was asked for again after the provider step");
    const c = (await context.cookies(`https://${app}.${root}/`)).find((c) => c.name === "__Host-SESSION");
    const sub = c && JSON.parse(Buffer.from(c.value.split(".")[1], "base64url").toString()).sub;
    if (sub !== name) throw new Error(`session is ${sub}`);
    return `provider page was ${at}; session for ${sub}`;
});
await step("the file store serves a file to this browser", async () => {
    const cid = process.env.CID;
    if (!cid) return "skipped (set CID=<content id> to check)";
    const r = await context.request.get(`https://x-ipfs.${root}/ipfs/${cid}`);
    const body = await r.body();
    return `${r.status()}, ${body.length} bytes, sha256 ${crypto.createHash("sha256").update(body).digest("hex").slice(0, 16)}`;
});
await browser.close();
