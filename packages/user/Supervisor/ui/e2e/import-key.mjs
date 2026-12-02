// Passkey accounts end to end (gofractally/psibase#2275), in Chromium with
// virtual passkeys and a stand-in sign-in provider.
// Usage: node accounts.mjs <port> <nameA> <nameB>
import { chromium } from "playwright-core";
import os from "node:os";
import path from "node:path";

const S = "https";
// The chain under test is named by whoever runs this: there is no default
// port, so that a script run without one never reaches a chain it was not
// meant for.
const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
const A = process.argv[3] ?? "alicetest1";
const B = process.argv[4] ?? "bobtester1";
const A2 = process.argv[5] ?? A.slice(0, -1) + "z";
const A3 = A.slice(0, -1) + "y";
// The app the visitor is on their way to. It has to have a page on the
// chain under test: set APP where "exchange" is not installed.
const app = process.env.APP ?? "exchange";
const root = `psibase.localhost:${port}`;
const shots = process.env.SHOTS ?? "/tmp/pw-signin/shots";
const exe = path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
    "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });

const person = async (label) => {
    const context = await browser.newContext({ acceptDownloads: true, viewport: { width: 1280, height: 1000 }, colorScheme: "dark" });
    await context.addInitScript(() => {
        if (!navigator.credentials) return;
        for (const m of ["get", "create"]) {
            const orig = navigator.credentials[m].bind(navigator.credentials);
            navigator.credentials[m] = (o) => { if (o && o.publicKey && o.uiMode !== "immediate") console.log("PASSKEY_PROMPT " + m); return orig(o); };
        }
    });
    const page = await context.newPage();
    const log = [];
    page.on("console", (m) => log.push(`[${label} console.${m.type()}] ${m.text().slice(0, 400)}`));
    page.on("pageerror", (e) => log.push(`[${label} pageerror] ${e.message.slice(0, 300)}`));
    page.on("request", (r) => { if (r.method() === "PUT" && r.url().includes("/list/")) log.push(`[${label} LIST_PUT]`); });
    page.on("response", (r) => { if (r.status() >= 400) log.push(`[${label} http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 150)}`); });
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", { options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal",
        hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true } });
    return { context, page, log, cdp, label, authenticatorId };
};

let n = 0, current;
const snap = async (p, label) => { await p.page.waitForTimeout(600); await p.page.screenshot({ path: `${shots}/pk-${String(++n).padStart(2, "0")}-${label}.png`, fullPage: true }); };
const step = async (p, label, fn) => {
    current = p;
    try { const out = await fn(p.page); console.log(`ok   ${label}${out ? " — " + out : ""}`); }
    catch (e) {
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        await p.page.screenshot({ path: `${shots}/pk-fail.png`, fullPage: true });
        console.log("     at " + p.page.url());
        console.log("     text: " + (await p.page.locator(".si-card, main").first().innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 500));
        for (const l of p.log.slice(-40)) console.log("     " + l);
        await browser.close(); process.exit(1);
    }
};

const record = async (p, name) => {
    const r = await p.context.request.post(`${S}://auth-sig.${root}/graphql`, { headers: { "Content-Type": "application/graphql" },
        data: `{ account(name: "${name}") { state partner owner { seq } active { seq } pending { kind partner } } }` });
    if (!r.ok()) throw new Error("record query " + r.status() + " " + (await r.text()).slice(0, 120));
    return (await r.json()).data?.account;
};

const sessionSub = async (p, host = app) => {
    const c = (await p.context.cookies(`${S}://${host}.${root}/`)).find((c) => c.name === "__Host-SESSION");
    if (!c) return undefined;
    return JSON.parse(Buffer.from(c.value.split(".")[1], "base64url").toString()).sub;
};
const expectSub = async (p, name) => { const sub = await sessionSub(p); if (sub !== name) throw new Error(`app session is ${sub}, expected ${name}`); return "sub=" + sub; };
// (An app with no page of its own is served a placeholder that keeps asking the network, and is never idle.)
const idle = (page) => page.waitForLoadState("networkidle", { timeout: 8000 }).catch(() => {});
const onApp = async (page) => { await page.waitForURL((u) => u.host === `${app}.${root}` && u.pathname === "/", { timeout: 60000 }); await idle(page); await page.waitForTimeout(500); };
const manage = async (page, name) => { await page.goto(`${S}://supervisor.${root}/sign-in.html?step=manage&app=${app}&path=/&account=${name}`); await page.waitForSelector("#view-manage:not([hidden])", { timeout: 30000 }); };
const provider = async (page, handle) => { await page.waitForSelector("#login", { timeout: 30000 }); await page.fill("#login", handle); await page.click("#approve"); };
const until = async (what, fn, ms = 30000) => { const end = Date.now() + ms; let last; while (Date.now() < end) { last = await fn(); if (last) return last; await new Promise((r) => setTimeout(r, 700)); } throw new Error("timed out: " + what); };


import fs from "node:fs";
import { execFileSync } from "node:child_process";
const dir = "/tmp/pw-signin/adopt"; fs.mkdirSync(dir, { recursive: true });
// The command-line client, pointed at the node under test through its socket.
//   PSIBASE    the client (default ~/psibase-tokens2-build/rust/release/psibase)
//   CHAIN_DIR  the node's directory, which holds its `socket`
const psibase = process.env.PSIBASE ?? path.join(os.homedir(), "psibase-tokens2-build/rust/release/psibase");
const chainDir = process.env.CHAIN_DIR ?? "/tmp/tokens2-chain-c";
const cli = (args) => { try { return execFileSync(psibase, [args[0], "-a", "http://psibase.localhost/", "--proxy", `unix:${chainDir}/socket`, ...args.slice(1)], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }); } catch (e) { return "FAILED: " + (e.stderr || e.message).trim().split("\n").slice(-2).join(" | "); } };
const T = B;   // the existing account, held by a key file
execFileSync("openssl", ["genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:secp256k1", "-out", `${dir}/${T}.pem`]);
execFileSync("openssl", ["pkey", "-in", `${dir}/${T}.pem`, "-pubout", "-out", `${dir}/${T}.pub`]);
console.log("create:", cli(["create", "-k", `${dir}/${T}.pub`, T]).trim().split("\n").pop().slice(0, 120));
// On a network that bills, an account the command line made has no fuel
// and can send nothing: it is funded as a sign-up is. The helper is beside
// the wallet's scripts; CHAIN_CLI names it when this one is run from a copy.
const { findCli } = await import(process.env.CHAIN_CLI ?? new URL("../../../Tokens2/ui/e2e/chain-cli.mjs", import.meta.url).href);
findCli(port)?.fund(T);
const a = await person("A");
await step(a, "the account's name, no passkey that opens it: the page offers recovery and a key file", async (page) => {
    await page.goto(`${S}://${app}.${root}/`);
    await page.waitForSelector("#view-welcome:not([hidden])");
    await page.fill("#start-name", T);
    await page.click("#btn-create");
    await page.waitForSelector("#below button", { timeout: 60000 });
    const notice = await page.textContent("#notice");
    const offered = (await page.locator("#below button").allTextContents()).join(" / ");
    await page.click('#below button:has-text("Sign in with a key file")');
    await page.waitForURL((u) => u.searchParams.get("intent") === "import", { timeout: 60000 });
    await idle(page);
    return `"${notice}" offers: ${offered}`;
});

const pem = fs.readFileSync(`${dir}/${T}.pem`, "utf8");
import crypto from "node:crypto";
const toWif = (secret) => { const A58 = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"; const payload = Buffer.concat([Buffer.from([0x80]), secret, Buffer.from([1])]); const sum = crypto.createHash("sha256").update(crypto.createHash("sha256").update(payload).digest()).digest().subarray(0, 4); let n = BigInt("0x" + Buffer.concat([payload, sum]).toString("hex")); let out = ""; while (n > 0n) { out = A58[Number(n % 58n)] + out; n /= 58n; } return out; };
const wif = toWif(Buffer.from(crypto.createPrivateKey(pem).export({ format: "jwk" }).d, "base64url"));
execFileSync("openssl", ["genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:secp256k1", "-out", `${dir}/other.pem`]);
const importUrl = `${S}://supervisor.${root}/sign-in.html?step=account&intent=import&app=${app}&path=/`;
const profileAction = (bio) => { const f = `${dir}/${T}-p.json`; fs.writeFileSync(f, JSON.stringify([{ sender: T, service: "profiles", method: "setProfile", data: { display_name: "Vault", bio } }])); return f; };
await step(a, "a key that is not the account's is refused", async (page) => {
    await page.goto(importUrl);
    await page.waitForSelector("#import-key", { timeout: 30000 });
    await page.fill("#import-name", T); await page.fill("#import-key", fs.readFileSync(`${dir}/other.pem`, "utf8"));
    await page.click("#import-go");
    await page.waitForSelector("#acct-notice:not([hidden])", { timeout: 30000 });
    return await page.textContent("#acct-notice");
});
await step(a, "importing the account's key signs the browser in and leaves the account as it was", async (page) => {
    await page.fill("#import-name", T); await page.fill("#import-key", wif);   // the base58 form
    await snap(a, "import");
    await page.click("#import-go");
    await onApp(page);
    const r = await record(a, T);
    const stored = await page.evaluate(() => 0);
    if (r.active.seq != 0) throw new Error("the account was changed: " + JSON.stringify(r));
    const out = cli(["push", "-s", `${dir}/${T}.pem`, profileAction("still signs from the file")]);
    if (out.startsWith("FAILED")) throw new Error("the key file stopped working: " + out);
    return `${await expectSub(a, T)}; active seq ${r.active.seq}; key file still signs`;
});
await step(a, "the manage view says the key is imported and offers the passkey", async (page) => {
    await manage(page, T);
    const text = (await page.innerText("#mg-body")).replace(/\s+/g, " ");
    await snap(a, "imported-manage");
    if (!text.includes("Imported from a key file") || !text.includes("Change it to your passkey")) throw new Error(text.slice(0, 300));
    const leaked = await page.evaluate(() => JSON.stringify(Object.entries(localStorage)).includes("BEGIN PRIVATE KEY"));
    return `shown; private key readable in page storage: ${leaked}`;
});
await step(a, "Change it to your passkey: the owner key is used once and the passkey holds the signing key", async (page) => {
    await page.click("text=Change it to your passkey");
    await page.waitForSelector("#import-key", { timeout: 30000 });
    await page.fill("#import-key", pem);
    await page.click("#import-go");
    await onApp(page);
    const r = await record(a, T);
    if (r.active.seq != 1) throw new Error("signing key not replaced: " + JSON.stringify(r));
    await manage(page, T);
    const text = (await page.innerText("#mg-body")).replace(/\s+/g, " ");
    if (text.includes("Imported from a key file")) throw new Error("still marked imported");
    const out = cli(["push", "-s", `${dir}/${T}.pem`, profileAction("owner key after the change")]);
    return `${await expectSub(a, T)}; active seq ${r.active.seq}; owner key file afterwards: ${out.startsWith("FAILED") ? out.slice(0, 90) : "still authorizes an ordinary action"}`;
});
await browser.close();
