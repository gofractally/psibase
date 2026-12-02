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
// A second app, for what an app sees of the visitor's other accounts:
// one that asks which account to use (the home page and the wallet are
// entered as whoever is signed in, with nothing asked).
const other = process.env.OTHER_APP ?? "explorer";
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
            navigator.credentials[m] = (o) => {
                if (o && o.publicKey && o.uiMode !== "immediate") {
                    // Which passkeys the page asked for, if it named any.
                    const url = (id) => btoa(String.fromCharCode(...new Uint8Array(id.buffer ?? id))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
                    console.log("PASSKEY_PROMPT " + m + " allow=" + (o.publicKey.allowCredentials ?? []).map((c) => url(c.id)).join(","));
                }
                return orig(o);
            };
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
        // What the browser holds on the sign-in page's origin (never the token itself).
        const kept = await p.page.evaluate(() => ({ now: Math.floor(Date.now() / 1000), session: JSON.parse(localStorage.getItem("psibase.guest-session.v1") ?? "null"), device: JSON.parse(localStorage.getItem("psibase.accounts.v1") ?? "null") })).catch(() => null);
        console.log("     kept: " + JSON.stringify(kept, (k, v) => (k === "token" ? "(token)" : v)).slice(0, 900));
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

// On a network that bills, a new account's first fuel is bought by the
// account that creates it. The command line reads the balances; the
// helper is beside the wallet's scripts, and CHAIN_CLI names it when this
// script is run from a copy.
const { findCli } = await import(process.env.CHAIN_CLI ?? new URL("../../../Tokens2/ui/e2e/chain-cli.mjs", import.meta.url).href);
const cli = findCli(port);
const billed = cli?.networkToken() || 0;
// A balance is told to its own account and to the token's owner, nobody
// else. The network's token is owned by the genesis service, which the
// command line can act as on a local chain; it is given fuel for that.
if (billed) cli.fuel("genesis");
/** What an account can spend of the network's token, in its smallest unit. */
const balance = (who) => Number(cli.pushed([{ sender: "genesis", service: "tokens2", method: "getBalance", data: { token_id: billed, account: who } }], "tokens2", "getBalance")?.value ?? -1);
// A name that is never created: its would-be creator cannot pay.
const A4 = A.slice(0, -1) + "x";

const a = await person("A");
await signUp(a, A);

await step(a, "new device: the name and the passkey sign in as the account", async (page) => {
    await a.context.clearCookies();
    for (const host of ["supervisor", app, other, "homepage", "x-signup"]) {
        await a.cdp.send("Storage.clearDataForOrigin", { origin: `${S}://${host}.${root}`, storageTypes: "all" });
    }
    await page.goto(`${S}://${app}.${root}/`);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 30000 });
    await page.fill("#start-name", A);
    await page.click("#btn-create");
    await onApp(page);
    return `${await expectSub(a, A)}`;
});

await step(a, "manage view shows the account, its partner and usage", async (page) => {
    await manage(page, A);
    await snap(a, "manage");
    const text = (await page.innerText("#mg-body")).replace(/\s+/g, " ");
    for (const want of ["In use", "Sign out other devices", "Requests"]) if (!text.includes(want)) throw new Error(`missing "${want}" in: ${text.slice(0, 300)}`);
    if (text.includes("Freeze this account")) throw new Error("freeze is shown outside the Security tab");
    await page.click(".si-tab >> text=Security");
    await page.waitForSelector("text=Freeze this account");
    await snap(a, "security");
    const sec = (await page.innerText("#mg-body")).replace(/\s+/g, " ");
    if (!sec.includes("Recovery partner")) throw new Error("no recovery partner on the Security tab");
    await page.click(".si-tab >> text=Account");
    await page.waitForSelector("text=Sign out other devices");
    return text.slice(0, 120);
});

await step(a, "sign out other devices: the active key is replaced and this browser still signs", async (page) => {
    await page.click("text=Sign out other devices");
    await until("active seq 1", async () => (await record(a, A)).active.seq == 1);
    await page.waitForSelector("#mg-notice:not([hidden])", { timeout: 30000 });
    const notice = await page.textContent("#mg-notice");
    await page.goto(`${S}://supervisor.${root}/sign-in.html?step=account&app=${app}&path=/`);
    await page.click(`text=Continue as ${A}`);
    await onApp(page); await idle(page);
    return `${await expectSub(a, A)}; ${notice.slice(0, 60)}`;
});

await step(a, "pause, then the sign-up service ends it after a provider sign-in", async (page) => {
    await manage(page, A); await page.click(".si-tab >> text=Security");
    await page.click("text=Pause this account"); await page.click("text=click again to confirm");
    await until("paused", async () => (await record(a, A)).state.toLowerCase() === "paused");
    await page.waitForSelector("text=End the pause now", { timeout: 30000 });
    await snap(a, "paused");
    await page.click("text=End the pause now");
    await page.waitForSelector("#acct-providers button", { timeout: 30000 });
    await page.click("#acct-providers button >> nth=0");
    await provider(page, A);
    await until("normal again", async () => (await record(a, A)).state.toLowerCase() === "normal", 60000);
    await onApp(page);
    return expectSub(a, A);
});

await step(a, "freeze, then recover with new keys through the sign-up service", async (page) => {
    await manage(page, A); await page.click(".si-tab >> text=Security");
    await page.click("text=Freeze this account"); await page.click("text=click again to confirm");
    await until("frozen", async () => (await record(a, A)).state.toLowerCase() === "frozen");
    await page.waitForSelector("text=Recover this account", { timeout: 30000 });
    await snap(a, "frozen");
    await page.click("text=Recover this account");
    await page.waitForSelector("#acct-providers button", { timeout: 30000 });
    await page.click("#acct-providers button >> nth=0");
    await provider(page, A);
    await onApp(page); await idle(page);
    const r = await record(a, A);
    if (r.state.toLowerCase() !== "normal" || r.owner.seq != 1) throw new Error("after recovery: " + JSON.stringify(r));
    return `${await expectSub(a, A)}; owner seq ${r.owner.seq}`;
});

// The passkeys on the visitor's device, by the account each says it is for.
const passkeyOf = async (p, name) => {
    const { credentials } = await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId });
    const mine = credentials.filter((c) => Buffer.from(c.userHandle ?? "", "base64").toString().split("@")[0] === name);
    if (mine.length !== 1) throw new Error(`${mine.length} passkeys on the device say they are for ${name}`);
    return Buffer.from(mine[0].credentialId, "base64").toString("base64url");
};
// The passkeys a page asked for since the log was cleared: one entry for each prompt.
const askedFor = (p) => p.log.filter((l) => l.includes("PASSKEY_PROMPT get")).map((l) => l.split("allow=")[1]?.trim() ?? "");
const newDevice = async (p) => {
    await p.context.clearCookies();
    for (const host of ["supervisor", app, other, "homepage", "x-signup"]) {
        await p.cdp.send("Storage.clearDataForOrigin", { origin: `${S}://${host}.${root}`, storageTypes: "all" });
    }
};

await step(a, "Create another account from the manage view: it is named on the first screen, gets a passkey of its own, and is created by the first", async (page) => {
    await manage(page, A);
    a.log.length = 0;
    await page.click("text=Create another account");
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 30000 });
    const title = (await page.textContent("#headline")).trim();
    if (await page.inputValue("#start-name")) throw new Error("a name is filled in");
    await page.fill("#start-name", A2);
    await snap(a, "second-account");
    await page.click("#btn-create");
    await page.waitForSelector(`#acct-list button:has-text("with ${A}")`, { timeout: 60000 });
    const asked = (await page.textContent("#acct-title")).trim();
    // Where the network bills, the page says what the creating account
    // pays for the new one's fuel before anything is confirmed.
    const lede = (await page.textContent("#acct-lede")).trim();
    const cost = lede.match(new RegExp(`${A} pays about ([\\d.]+) ([A-Z]+) for its fuel`));
    if (billed && !cost) throw new Error(`the page does not say what ${A} pays: ${lede}`);
    if (!billed && !lede.includes(`${A} pays for it`)) throw new Error(`on a network that does not bill the page says: ${lede}`);
    const had = billed ? balance(A) : 0;
    await page.click(`#acct-list button:has-text("with ${A}")`);
    await onApp(page);
    const r = await record(a, A2);
    if (r.partner !== A) throw new Error("partner of the second account is " + r.partner);
    let fuel = "";
    if (billed) {
        // The creator paid about what the page said (the price moves with
        // what the network's resources cost, and is taken when the account
        // is created: a hundredth either way is allowed here), and the new
        // account was given none of the token itself: what it has is fuel,
        // which the next step shows by having it send a transaction of its
        // own.
        const paid = had - balance(A);
        const said = Math.round(Number(cost[1]) * 10000);
        if (paid <= 0 || Math.abs(paid - said) > said / 100) throw new Error(`${A} paid ${(paid / 10000).toFixed(4)}, and the page said about ${cost[1]} ${cost[2]}`);
        if (balance(A2) !== 0) throw new Error(`${A2} was given ${balance(A2) / 10000} of the token`);
        fuel = `; ${A} paid ${(paid / 10000).toFixed(4)} ${cost[2]} for its fuel, and the page said about ${cost[1]}`;
    }
    const made = a.log.filter((l) => l.includes("PASSKEY_PROMPT create")).length;
    if (made !== 1) throw new Error(`${made} passkeys were created`);
    if ((await passkeyOf(a, A)) === (await passkeyOf(a, A2))) throw new Error("the two accounts share a passkey");
    await manage(page, A2);
    const names = await page.locator(".si-acct .si-dest-host").allTextContents();
    return `"${title}", then "${asked}"; ${await expectSub(a, A2)}; partner ${r.partner}; on this browser: ${names.join(", ")}${fuel}`;
});

await step(a, "an owner action on each account asks for that account's own passkey, and no other", async (page) => {
    const out = [];
    for (const name of [A2, A]) {
        const before = Number((await record(a, name)).active.seq);
        await manage(page, name);
        a.log.length = 0;
        await page.click("text=Sign out other devices");
        await until(`${name}'s signing key replaced`, async () => Number((await record(a, name)).active.seq) === before + 1);
        await page.waitForSelector("#mg-notice:not([hidden])", { timeout: 30000 });
        const asked = askedFor(a);
        const own = await passkeyOf(a, name);
        if (asked.length !== 1 || asked[0] !== own) throw new Error(`for ${name} the page asked for [${asked.join(" | ")}], and its passkey is ${own}`);
        out.push(`${name}: one prompt, for its own passkey; active seq ${before + 1}`);
    }
    return out.join("; ");
});

await step(a, "an account that cannot pay for a new account's fuel is not offered as its creator, and the page says why", async (page) => {
    if (!billed) return "this network does not bill";
    // The second account has fuel and none of the token.
    await manage(page, A2);
    await page.click("text=Create another account");
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 30000 });
    await page.fill("#start-name", A4);
    await page.click("#btn-create");
    const rich = page.locator(`#acct-list button[data-creator="${A}"]`);
    await rich.waitFor({ timeout: 60000 });
    const poor = page.locator(`#acct-list button[data-creator="${A2}"]`);
    if (!(await poor.isDisabled())) throw new Error(`${A2}, which has none of the token, is offered as the creator`);
    const why = (await poor.textContent()).trim();
    if (!new RegExp(`^${A2} has too little to fuel a new account: about [\\d.]+ [A-Z]+ is needed\\.$`).test(why)) throw new Error(`the page says: ${why}`);
    if (await rich.isDisabled()) throw new Error(`${A}, which can pay, is not offered`);
    await snap(a, "creator-too-poor");
    if (await record(a, A4)) throw new Error(`${A4} was created`);
    // The passkey made for the name that was not created is taken off the
    // device again: the steps after this count on which passkeys it has.
    const { credentials } = await a.cdp.send("WebAuthn.getCredentials", { authenticatorId: a.authenticatorId });
    for (const c of credentials)
        if (Buffer.from(c.userHandle ?? "", "base64").toString().split("@")[0] === A4)
            await a.cdp.send("WebAuthn.removeCredential", { authenticatorId: a.authenticatorId, credentialId: c.credentialId });
    return why;
});

await step(a, "new device again, one that has only the first account's passkey: the name and the passkey sign in as that account, and it does not bring the other one along", async (page) => {
    // (A browser that does not know which passkey is an account's lets the
    // person pick among those on the device. A virtual device picks for
    // them, either one, so this device is given one to pick. Signing in
    // with the wrong one of two is in sign-in-flow.mjs.)
    const { credentials } = await a.cdp.send("WebAuthn.getCredentials", { authenticatorId: a.authenticatorId });
    const second = credentials.find((c) => Buffer.from(c.userHandle ?? "", "base64").toString().split("@")[0] === A2);
    await a.cdp.send("WebAuthn.removeCredential", { authenticatorId: a.authenticatorId, credentialId: second.credentialId });
    await newDevice(a);
    a.log.length = 0;
    await page.goto(`${S}://${app}.${root}/`);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 30000 });
    await page.fill("#start-name", A);
    await page.click("#btn-create");
    await onApp(page);
    const listReads = a.log.filter((l) => l.includes("/list/")).length;
    const sub = await expectSub(a, A);
    // Only the account that was signed in to is here: another app is offered that one.
    await page.goto(`${S}://supervisor.${root}/sign-in.html?app=${other}&path=/`);
    await page.waitForSelector(`text=Continue as ${A}`, { timeout: 60000 });
    const offered = (await page.locator("#acct-list button").allTextContents()).join(" / ");
    if (offered.includes(A2)) throw new Error(`${A2} came along with ${A}'s passkey: ${offered}`);
    if (/guest/i.test(offered + (await page.locator("#view-account").innerText()))) throw new Error("a guest option is still offered");
    return `${sub}; another app was offered: ${offered}; requests to the node's list: ${listReads}`;
});

await step(a, "another app: a new account is created for it by a chosen account, and the app sees only that one", async (page) => {
    const here = await sessionSub(a);
    await page.goto(`${S}://supervisor.${root}/sign-in.html?app=${other}&path=/`);
    await page.waitForSelector("text=Create a new account for this app", { timeout: 60000 });
    await page.click("text=Create a new account for this app");
    // A new account always starts the same way: its name, then its passkey.
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 30000 });
    await page.fill("#start-name", A3);
    await page.click("#btn-create");
    await page.waitForSelector(`#acct-list button:has-text("with ${A}")`, { timeout: 60000 });
    await snap(a, "which-creates");
    const asked = (await page.textContent("#acct-title")).trim();
    await page.click(`#acct-list button:has-text("with ${A}")`);
    await page.waitForURL((u) => u.host === `${other}.${root}`, { timeout: 60000 });
    await idle(page); await page.waitForTimeout(1500);
    // It stays there: the app's host accepted the session it was given.
    if (new URL(page.url()).host !== `${other}.${root}`) throw new Error(`${other} sent the visitor back to ${page.url()}`);
    const there = await sessionSub(a, other);
    const r = await record(a, A3);
    if (there !== A3) throw new Error(`${other}'s session is ${there}`);
    if (r.partner !== A) throw new Error("partner is " + r.partner);
    if ((await sessionSub(a)) !== here) throw new Error(`${app}'s session changed from ${here} to ${await sessionSub(a)}`);
    return `"${asked}"; ${other} sub=${there}, created by ${r.partner}; ${app} still has ${here}`;
});

const b = await person("B");
await signUp(b, B);

await step(a, `asks to make ${B} the recovery partner`, async (page) => {
    await manage(page, A); await page.click(".si-tab >> text=Security");
    await page.fill(".si-input", B);
    await page.click("text=Change recovery partner");
    await until("pending partner change", async () => { const r = await record(a, A); return r.pending && r.pending.partner === B; });
    await page.waitForSelector("#mg-notice:not([hidden])");
    await snap(a, "partner-requested");
    return (await page.textContent("#mg-notice")).slice(0, 90);
});

await step(b, "the current partner is the sign-up service; it approves after a provider sign-in", async () => {
    const page = a.page; current = a;
    await page.waitForSelector("text=Approve now", { timeout: 30000 });
    await page.click("text=Approve now");
    await page.waitForSelector("#acct-providers button", { timeout: 30000 });
    await page.click("#acct-providers button >> nth=0");
    await provider(page, A);
    await until("partner is B", async () => (await record(a, A)).partner === B, 60000);
    return "partner=" + (await record(a, A)).partner;
});

await step(a, `asks to change the partner again, which now waits for ${B}`, async (page) => {
    await onApp(page).catch(() => {});
    await manage(page, A); await page.click(".si-tab >> text=Security");
    await page.fill(".si-input", "signupsvc");
    await page.click("text=Change recovery partner");
    await until("pending partner change", async () => { const r = await record(a, A); return r.pending && r.pending.partner === "signupsvc"; });
});

await step(b, "recovery page lists the account and the request; approve it by hand", async (page) => {
    // The recovery page is the older homepage app's, under the network's
    // name. It is entered as whoever is signed in; where it asks which
    // account, B is chosen.
    await page.goto(`${S}://supervisor.${root}/sign-in.html?app=homepage&path=/recovery`);
    const there = (u) => u.pathname === "/recovery";
    const choice = page.locator(`text=Continue as ${B}`);
    await Promise.race([choice.waitFor({ timeout: 60000 }), page.waitForURL(there, { timeout: 60000 })]).catch(() => {});
    if (!there(new URL(page.url()))) await choice.click();
    await page.waitForURL(there, { timeout: 60000 });
    await page.waitForSelector(`text=${A}`, { timeout: 60000 });
    await page.waitForSelector("text=Approve", { timeout: 30000 });
    await snap(b, "recovery-page");
    const text = (await page.innerText("body")).replace(/\s+/g, " ").slice(0, 260);
    await page.click("button:has-text('Approve')");
    await until("partner back to sign-up service", async () => (await record(b, A)).partner === "signupsvc", 60000);
    await snap(b, "recovery-approved");
    return text;
});

for (const p of [a, b]) for (const l of [...new Set(p.log.filter((l) => !l.includes("404")))].slice(-12)) console.log("     " + l);
await browser.close();
