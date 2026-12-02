// Passkey accounts end to end (gofractally/psibase#2275), in Chromium with
// virtual passkeys and a stand-in sign-in provider.
// Usage: node renamed-network.mjs <port> <nameA> <nameB>
// It renames the network and cannot name it back (see the end): use a
// chain that is thrown away afterwards.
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
    const context = await browser.newContext({ viewport: { width: 1280, height: 1000 }, colorScheme: "dark" });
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

const signUp = async (p, name) => {
    await step(p, `${name}: types a free name, makes a passkey and is taken to verify`, async (page) => {
        await page.goto(`${S}://${app}.${root}/`);
        await page.waitForSelector("#view-welcome:not([hidden])");
        await page.fill("#start-name", "abc");
        await page.click("#btn-create");
        await page.waitForSelector("#notice:not([hidden])", { timeout: 30000 });
        const hint = await page.textContent("#notice");
        await page.fill("#start-name", name);
        await snap(p, "start");
        await page.click("#btn-create");
        await page.waitForSelector("#acct-providers button", { timeout: 60000 });
        if (await sessionSub(p)) throw new Error("the app was given a session before there was an account");
        // Signed in with a passkey but no account: the node does not serve an app's page.
        const tab = await p.context.newPage();
        await tab.goto(`${S}://${app}.${root}/`);
        await tab.waitForLoadState("domcontentloaded");
        const landed = new URL(tab.url());
        await tab.close();
        if (!landed.host.startsWith("supervisor.") || !landed.pathname.endsWith("/sign-in.html")) throw new Error("without an account the app's page was served: " + landed.href);
        // Nor does the node answer an app's API for the passkey-only session's token, beyond what signing up needs.
        const token = await page.evaluate(() => JSON.parse(window.localStorage.getItem("psibase.guest-session.v1") ?? "{}").token);
        if (!token) throw new Error("no passkey session token on the sign-in page");
        const ask = async (svc, path, method = "POST") => (await p.context.request.fetch(`${S}://${svc}.${root}${path}`, { method, headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/graphql" }, data: method === "POST" ? "{ __typename }" : undefined })).status();
        const refused = [await ask("tokens", "/graphql"), await ask(app, "/markets", "GET"), await ask("explorer", "/graphql")];
        const allowed = [await ask("auth-sig", "/graphql"), await ask("dyn-ld", "/graphql"), await ask("tokens", "/plugin.wasm", "GET")];
        if (refused.some((c) => c !== 401)) throw new Error("a passkey-only token was answered by an app's API: " + refused.join(","));
        if (allowed.some((c) => c === 401)) throw new Error("what signing up needs was refused: " + allowed.join(","));
        const creds = (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials;
        return `short name: ${hint}; passkeys on the device: ${creds.length}`;
    });
    await step(p, `${name}: verifies with the provider, and the account is created under the name typed without asking again, with owner and active keys`, async (page) => {
        p.log.length = 0;
        await page.click("#acct-providers button >> nth=0");
        await provider(page, name);
        await onApp(page); await idle(page);
        const r = await record(p, name);
        const prompts = p.log.filter((l) => l.includes("PASSKEY_PROMPT")).length;
        const puts = p.log.filter((l) => l.includes("LIST_PUT")).length;
        // What the passkey unlocked on the first screen is still held: no second prompt.
        if (prompts !== 0) throw new Error(`the passkey was asked for ${prompts} more time(s)`);
        return `${await expectSub(p, name)}; state ${r.state}, partner ${r.partner}, seqs ${r.owner.seq}/${r.active.seq}; passkey prompts ${prompts}; writes to the node's list ${puts}`;
    });
};


import fs from "node:fs";
import { execFileSync } from "node:child_process";
// The command-line client, pointed at the node under test through its socket.
//   PSIBASE    the client (default ~/psibase-tokens2-build/rust/release/psibase)
//   CHAIN_DIR  the node's directory, which holds its `socket`
const psibase = process.env.PSIBASE ?? path.join(os.homedir(), "psibase-tokens2-build/rust/release/psibase");
const chainDir = process.env.CHAIN_DIR ?? "/tmp/tokens2-chain-c";
fs.mkdirSync("/tmp/pw-signin", { recursive: true });
const rename = (name) => {
    const f = "/tmp/pw-signin/rename.json";
    fs.writeFileSync(f, JSON.stringify([{ sender: "branding", service: "branding", method: "setNetworkName", data: { name } }]));
    try {
        return execFileSync(psibase, ["push", "-a", "http://psibase.localhost/", "--proxy", `unix:${chainDir}/socket`, f], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim().split("\n").pop();
    } catch (e) {
        return "FAILED " + (e.stderr || e.message).trim().split("\n").slice(-2).join(" | ");
    }
};
// Where a host sends a stranger's request, if anywhere (asked through the node's socket).
const redirectOf = (label) => {
    try {
        return execFileSync("curl", ["-s", "-o", "/dev/null", "-w", "%{redirect_url}", "--unix-socket", `${chainDir}/socket`, `http://${label}.psibase.localhost/common/rootdomain`], { encoding: "utf8" }).trim() || "(itself)";
    } catch {
        return "(not asked)";
    }
};
// The home page is entered, at the host the network is named after now, as
// the account, and stays entered: the host accepts the session it is given.
const entersHome = async (p, page, from, name, account) => {
    await page.goto(from);
    const end = Date.now() + 60000;
    let clicked = false;
    while (!(new URL(page.url()).host === `${name}.${root}` && new URL(page.url()).pathname !== "/common/accept-session")) {
        if (Date.now() > end) throw new Error(`did not reach ${name}.${root}; at ${page.url().slice(0, 140)}`);
        const choice = page.locator(`text=Continue as ${account}`).first();
        if (!clicked && (await choice.isVisible().catch(() => false))) { clicked = true; await choice.click().catch(() => {}); }
        await page.waitForTimeout(300);
    }
    await idle(page); await page.waitForTimeout(3000);
    const at = new URL(page.url());
    if (at.host !== `${name}.${root}`) throw new Error(`${name}.${root} sent the visitor on to ${at.href.slice(0, 140)}`);
    const sub = await sessionSub(p, name);
    if (sub !== account) throw new Error(`the session at ${name}.${root} is ${sub}`);
    return `at ${at.host} as ${sub}`;
};
// The network's bare name is its front page, `www`, whatever the network
// is called: the app that lives under the network's name is the older
// homepage, reached by that name.
const frontPage = async (page) => {
    await page.goto(`${S}://${root}/`);
    await page.waitForURL((u) => u.host === `www.${root}`, { timeout: 60000 });
    return "the bare name leads to www";
};
// Renaming the network is the branding service acting as its own account
// (governance, in a real network): on a network that bills it needs fuel
// for that, which the script gives it. The helper is beside the wallet's
// scripts; CHAIN_CLI names it when this one is run from a copy.
const { findCli } = await import(process.env.CHAIN_CLI ?? new URL("../../../Tokens2/ui/e2e/chain-cli.mjs", import.meta.url).href);
findCli(port)?.fuel("branding");
const a = await person("A");
await signUp(a, A);
try {
    await step(a, "a network that was never named: the app under the network's name is entered at its host and stays entered", async (page) => {
        const landed = await entersHome(a, page, `${S}://supervisor.${root}/sign-in.html?app=network&path=/`, "network", A);
        return `${landed}; ${await frontPage(page)}`;
    });
    await step(a, "named once: an old address signs the account in at the new host, where it stays; the old name leads to the new", async (page) => {
        const out = rename("renamed1");
        if (out.startsWith("FAILED")) throw new Error(out);
        await page.waitForTimeout(2500);
        const landed = await entersHome(a, page, `${S}://supervisor.${root}/sign-in.html?app=network&path=/`, "renamed1", A);
        return `${landed}; homepage -> ${redirectOf("homepage")}; network -> ${redirectOf("network")}`;
    });
    await step(a, "renamed again: the first new name leads to the newest host, entered as the account, and the bare name is still the front page", async (page) => {
        const out = rename("renamed2");
        if (out.startsWith("FAILED")) throw new Error(out);
        await page.waitForTimeout(2500);
        const old = await entersHome(a, page, `${S}://supervisor.${root}/sign-in.html?app=renamed1&path=/`, "renamed2", A);
        return `by the first new name: ${old}; ${await frontPage(page)}; homepage -> ${redirectOf("homepage")}; renamed1 -> ${redirectOf("renamed1")}`;
    });
} finally {
    // The name the chain started under cannot be given back: a name set
    // by setNetworkName needs 8 characters, and "network" has 7. So this
    // script leaves its chain renamed. Run it on a chain that is thrown
    // away afterwards.
    const out = rename("network");
    console.log(out.startsWith("FAILED") ? "left renamed: the chain's first name cannot be set again (" + out.slice(0, 140) + ")" : "restored: " + out);
}
await browser.close();
