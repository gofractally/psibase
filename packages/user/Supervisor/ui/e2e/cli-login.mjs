// Signing a terminal in from the browser (cli-login.html), in Chromium with a
// virtual passkey and a stand-in sign-in provider, against the REAL listener
// of the terminal client in its test mode (`clpsi sign-in --test-key`): the
// link and the code are the ones that program prints, and what it unsealed
// is what it says arrived.
// Usage: node cli-login.mjs <port> <nameA>
//   CLPSI      the terminal client (default ~/clpsi-signin-test/clpsi)
//   CLPSI_KEY  a one-time P-256 private key for it, PKCS #8 PEM (default: one is made with openssl)
//   SHOTS      where a picture of each screen is saved, cl-NN-<screen>.png (default /tmp/pw-signin/shots)
import { chromium } from "playwright-core";
import { execFileSync, spawn } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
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
// The app the visitor is on their way to when signing up. It has to have a
// page on the chain under test: set APP where "exchange" is not installed.
const app = process.env.APP ?? "exchange";
const root = `psibase.localhost:${port}`;
const shots = process.env.SHOTS ?? "/tmp/pw-signin/shots";
const work = "/tmp/pw-signin/cli-login";
fs.mkdirSync(shots, { recursive: true });
fs.mkdirSync(work, { recursive: true });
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
    page.on("response", (r) => { if (r.status() >= 400) log.push(`[${label} http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 150)}`); });
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", { options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal",
        hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true } });
    return { context, page, log, cdp, label, authenticatorId };
};

let n = 0;
const children = [];
const snap = async (page, label) => { await page.waitForTimeout(400); await page.screenshot({ path: `${shots}/cl-${String(++n).padStart(2, "0")}-${label}.png`, fullPage: true }); };
const finish = async (code) => { for (const c of children) c.kill(); await browser.close(); process.exit(code); };
const step = async (p, label, fn) => {
    try { const out = await fn(p.page); console.log(`ok   ${label}${out ? " — " + out : ""}`); }
    catch (e) {
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        await p.page.screenshot({ path: `${shots}/cl-fail.png`, fullPage: true });
        console.log("     at " + p.page.url());
        console.log("     text: " + (await p.page.locator(".si-card, main").first().innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 500));
        for (const l of p.log.slice(-40)) console.log("     " + l);
        await finish(1);
    }
};

const idle = (page) => page.waitForLoadState("networkidle", { timeout: 8000 }).catch(() => {});
const onApp = async (page) => { await page.waitForURL((u) => u.host === `${app}.${root}` && u.pathname === "/", { timeout: 60000 }); await idle(page); await page.waitForTimeout(500); };
const provider = async (page, handle) => { await page.waitForSelector("#login", { timeout: 30000 }); await page.fill("#login", handle); await page.click("#approve"); };
const prompts = (p) => p.log.filter((l) => l.includes("PASSKEY_PROMPT")).length;
const visible = (page, id) => page.waitForSelector(`#${id}:not([hidden])`, { timeout: 30000 });
const text = async (page, id) => ((await page.textContent(`#${id}`)) ?? "").replace(/\s+/g, " ").trim();

const record = async (p, name) => {
    const r = await p.context.request.post(`${S}://auth-sig.${root}/graphql`, { headers: { "Content-Type": "application/graphql" },
        data: `{ account(name: "${name}") { state active { key seq } } }` });
    if (!r.ok()) throw new Error("record query " + r.status() + " " + (await r.text()).slice(0, 120));
    return (await r.json()).data?.account;
};
// A public key however it is written (PEM, or the hex of its DER), as its point.
const pointOf = (key) => {
    const k = key.includes("BEGIN") ? crypto.createPublicKey(key) : crypto.createPublicKey({ key: Buffer.from(key, "hex"), format: "der", type: "spki" });
    const jwk = k.export({ format: "jwk" });
    return `${jwk.crv}:${jwk.x}:${jwk.y}`;
};

// ------------------------------------------------ the terminal's side

const clpsi = process.env.CLPSI ?? path.join(os.homedir(), "clpsi-signin-test/clpsi");
const keyFile = process.env.CLPSI_KEY ?? path.join(work, "onetime.pem");
if (!process.env.CLPSI_KEY) {
    const ec = execFileSync("openssl", ["ecparam", "-name", "prime256v1", "-genkey", "-noout"]);
    fs.writeFileSync(keyFile, execFileSync("openssl", ["pkcs8", "-topk8", "-nocrypt"], { input: ec }), { mode: 0o600 });
}
const freePort = () => new Promise((resolve, reject) => {
    const s = net.createServer();
    s.on("error", reject);
    s.listen(0, "127.0.0.1", () => { const { port } = s.address(); s.close(() => resolve(port)); });
});
// The terminal client's listener, as it runs for a person, with a given
// one-time key: its first line is the link and the code, its second what
// arrived (or why nothing did).
const terminal = async (chain, options = {}) => {
    const p = options.port ?? (await freePort());
    const args = ["sign-in", "--test-key", keyFile, "--port", String(p), "--chain", chain, "--root", root, "--json"];
    // As one argument: a nonce is base64url and may begin with "-", which
    // the terminal client would otherwise read as an option (one run in 64
    // failed with "unexpected argument '-N' found").
    if (options.nonce) args.push(`--nonce=${options.nonce}`);
    const child = spawn(clpsi, args, { env: { ...process.env, CLPSI_TEST_SIGN_IN: "1", CLPSI_SIGNIN_TIMEOUT_S: "120" }, stdio: ["ignore", "pipe", "pipe"] });
    children.push(child);
    const lines = [];
    const waiting = [];
    let pending = "", errors = "";
    child.stdout.on("data", (d) => {
        pending += d;
        for (let at; (at = pending.indexOf("\n")) >= 0; pending = pending.slice(at + 1)) {
            const line = pending.slice(0, at).trim();
            if (!line) continue;
            const value = JSON.parse(line);
            const w = waiting.shift();
            if (w) w.resolve(value); else lines.push(value);
        }
    });
    child.stderr.on("data", (d) => (errors += d));
    child.on("exit", () => { for (const w of waiting.splice(0)) w.reject(new Error("the terminal client ended: " + errors.trim().slice(-300))); });
    const next = () => new Promise((resolve, reject) => {
        if (lines.length) return resolve(lines.shift());
        if (child.exitCode !== null) return reject(new Error("the terminal client ended: " + errors.trim().slice(-300)));
        waiting.push({ resolve, reject });
        setTimeout(() => reject(new Error("the terminal client said nothing in 60 s")), 60000);
    });
    const offer = await next();
    return { ...offer, next, stop: () => child.kill() };
};

// ------------------------------------------------------------- the run

const a = await person("A");

await step(a, `${A}: signs up with a passkey`, async (page) => {
    await page.goto(`${S}://${app}.${root}/`);
    await page.waitForSelector("#view-welcome:not([hidden])");
    await page.fill("#start-name", A);
    await page.click("#btn-create");
    await page.waitForSelector("#acct-providers button", { timeout: 60000 });
    await page.click("#acct-providers button >> nth=0");
    await provider(page, A);
    await onApp(page);
    const r = await record(a, A);
    return `state ${r.state}, signing key number ${r.active.seq}`;
});

const chain = (await (await a.context.request.get(`${S}://supervisor.${root}/common/chainid`)).json()).toLowerCase();
const pageUrl = `${S}://supervisor.${root}/cli-login.html`;

await step(a, "the page has a content policy of its own: a form may be posted to this computer only, and nothing may frame it", async () => {
    const r = await a.context.request.get(pageUrl);
    if (!r.ok()) throw new Error("the page is not served: " + r.status());
    const csp = r.headers()["content-security-policy"] ?? "";
    for (const part of ["form-action http://127.0.0.1:*", "frame-ancestors 'none'", "script-src 'self';"]) {
        if (!csp.includes(part)) throw new Error(`the policy lacks "${part}": ${csp}`);
    }
    return csp.split(";").filter((d) => /form-action|frame-ancestors|script-src/.test(d)).join("; ");
});

await step(a, "without a terminal's link, or with one that was changed, the page offers nothing", async (page) => {
    await page.goto(pageUrl);
    await visible(page, "view-bad");
    const none = await text(page, "bad-title");
    const t = await terminal(chain);
    t.stop();
    const said = [];
    for (const [what, link] of [
        ["a port the terminal never uses", t.link.replace(/&p=\d+/, "&p=443")],
        ["a member more", t.link + "&account=" + A],
        ["a key cut short", t.link.replace(/k=([^&]{20})[^&]*/, "k=$1")],
        ["another version", t.link.replace("v=1", "v=2")],
    ]) {
        await page.goto("about:blank");
        await page.goto(link);
        await visible(page, "view-bad");
        if (await page.isVisible("#cl-name")) throw new Error(`with ${what} the form is shown`);
        said.push(what);
    }
    await snap(page, "bad-link");
    return `no link: "${none}"; refused: ${said.join(", ")}; "${await text(page, "bad-title")}"`;
});

await step(a, "the terminal's link opens the page, which names the network and nothing from the address; an account this browser is not signed in to is refused without a passkey prompt", async (page) => {
    const t = await terminal(chain);
    t.stop();
    a.log.length = 0;
    await page.goto("about:blank");
    await page.goto(t.link);
    await visible(page, "view-start");
    const shown = await page.locator(".si-card").innerText();
    if (!shown.includes(root.replace(/:\d+$/, ""))) throw new Error("the network is not named");
    if ((await page.inputValue("#cl-name")) !== "") throw new Error("an account was filled in");
    await snap(page, "start");
    await page.fill("#cl-name", "nobodyhere");
    await page.click("#cl-approve");
    await visible(page, "notice");
    const said = await text(page, "notice");
    if (!/not signed in to an account named nobodyhere/.test(said)) throw new Error("said: " + said);
    if (prompts(a)) throw new Error("the passkey was asked for");
    await snap(page, "refused-not-signed-in");
    return said.slice(0, 90);
});

let delivered;
await step(a, `${A} is typed and approved with its passkey: a new tab posts to the terminal, which opens the record and has ${A}'s signing key`, async (page) => {
    const t = await terminal(chain);
    a.log.length = 0;
    await page.goto("about:blank");
    await page.goto(t.link);
    await visible(page, "view-start");
    await page.fill("#cl-name", A);
    const stored = () => page.evaluate(() => ({ ...Object.fromEntries(Object.entries(localStorage)), ...Object.fromEntries(Object.entries(sessionStorage).map(([k, v]) => ["session:" + k, v])) }));
    const before = await stored();
    const what = await text(page, "cl-what");
    if (!what.includes(`act as ${A}`)) throw new Error("the page does not say what is granted: " + what);
    await snap(page, "start-account-typed");
    const [tab] = await Promise.all([a.context.waitForEvent("page", { timeout: 60000 }), page.click("#cl-approve")]);
    const arrived = await t.next();
    if (!arrived.ok) throw new Error("the terminal refused it: " + arrived.error);
    await tab.waitForLoadState("domcontentloaded");
    const tabUrl = tab.url();
    const tabText = (await tab.locator("body").innerText()).replace(/\s+/g, " ");
    if (tabUrl !== `http://127.0.0.1:${t.port}/cli-login`) throw new Error("the new tab is at " + tabUrl);
    if (!tabText.includes(`signed in as ${A}`)) throw new Error("the terminal's page says: " + tabText.slice(0, 200));
    await snap(tab, "the-terminals-tab");
    const opener = await tab.evaluate(() => window.opener === null);
    if (!opener) throw new Error("the terminal's tab was given a handle on this page");
    await tab.close();
    await visible(page, "view-send");
    await snap(page, "sent");
    const r = await record(a, A);
    if (arrived.account !== A || arrived.keyType !== "secp256k1" || arrived.chain.toLowerCase() !== chain) throw new Error("the record is " + JSON.stringify(arrived));
    if (pointOf(arrived.publicKey) !== pointOf(r.active.key)) throw new Error("the key that arrived is not the account's signing key");
    const life = arrived.expires - Math.floor(Date.now() / 1000);
    if (life < 200 || life > 300) throw new Error(`the record is good for ${life} s`);
    // What the page keeps of all this is one note on the account, and nothing else: no key, no record.
    const after = await stored();
    const DEVICE = "psibase.accounts.v1";
    const changed = [...new Set([...Object.keys(before), ...Object.keys(after)])].filter((k) => before[k] !== after[k]);
    if (changed.join() !== DEVICE) throw new Error("the page's storage changed in: " + (changed.join(", ") || "nothing"));
    const noted = JSON.parse(after[DEVICE]).accounts.find((e) => e.name === A)?.terminal;
    if (!noted || noted.activeSeq !== String(r.active.seq)) throw new Error("the hand-off is not noted on the account: " + JSON.stringify(noted));
    const without = JSON.parse(after[DEVICE]);
    without.accounts = without.accounts.map((e) => { const { terminal: _, ...rest } = e; return rest; });
    if (JSON.stringify(without) !== JSON.stringify(JSON.parse(before[DEVICE]))) throw new Error("more than the note changed in the device record");
    if (Object.keys(noted).sort().join() !== "activeSeq,at") throw new Error("the note holds " + Object.keys(noted));
    delivered = t;
    return `code ${t.code}; passkey prompts ${prompts(a)}; the tab: "${tabText.slice(0, 70)}"; the page: "${await text(page, "send-title")}"; good for ${life} s; noted for signing key ${noted.activeSeq}`;
});

await step(a, "the terminal took that one delivery and listens no more: sending it again reaches nobody", async (page) => {
    const [tab] = await Promise.all([a.context.waitForEvent("page", { timeout: 30000 }), page.click("#cl-send-again")]);
    await tab.waitForLoadState("domcontentloaded").catch(() => {});
    const url = tab.url();
    await tab.close();
    if (url.startsWith("http://127.0.0.1")) throw new Error("somebody answered at " + url);
    return "the new tab: " + url;
});

await step(a, `the account's settings say its signing key was handed to a terminal, and how that is taken back`, async (page) => {
    await page.goto(`${S}://supervisor.${root}/sign-in.html?step=manage&app=${app}&path=/&account=${A}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: 30000 });
    await page.waitForSelector("text=Sign out other devices", { timeout: 30000 });
    const shown = (await page.locator("#mg-body").innerText()).replace(/\s+/g, " ");
    // The settings say what this browser knows (a key was handed over), not that a terminal signed in.
    if (!/Terminal\s*Key handed over/.test(shown) || !shown.includes("If it reached that terminal")) throw new Error("the settings say: " + shown.slice(0, 300));
    await snap(page, "settings");
    return shown.match(/Terminal\s*Key handed over[^.]*?(?= This signing key)/)?.[0] ?? "";
});

let pasted;
await step(a, "a terminal the new tab cannot reach: the page waits for one more press when the browser no longer counts the first, then asks for the terminal's code; a wrong code and a wrong name show nothing, the right ones show the text under the warning", async (page) => {
    const t = await terminal(chain);
    // Nothing listens: as when the terminal is on another machine.
    t.stop();
    await new Promise((r) => setTimeout(r, 500));
    a.log.length = 0;
    await page.goto("about:blank");
    await page.goto(t.link);
    await visible(page, "view-start");
    // A passkey prompt that took longer than the browser remembers a click.
    await page.evaluate(() => Object.defineProperty(navigator, "userActivation", { value: { isActive: false }, configurable: true }));
    await page.fill("#cl-name", A);
    const before = a.context.pages().length;
    await page.click("#cl-approve");
    await visible(page, "cl-send");
    if (a.context.pages().length !== before) throw new Error("a tab was opened without a press");
    if (await page.isVisible("#cl-code")) throw new Error("the code is asked for before the delivery was tried");
    const waitingTitle = await text(page, "send-title");
    await snap(page, "approved-one-more-step");
    const [tab] = await Promise.all([a.context.waitForEvent("page", { timeout: 30000 }), page.click("#cl-send")]);
    await tab.waitForLoadState("domcontentloaded").catch(() => {});
    await tab.close();
    await visible(page, "code-form");
    if (await page.isVisible("#cl-text")) throw new Error("the text is shown up front");
    await page.fill("#cl-code", "2222-2222");
    await page.click("#cl-code-ok");
    await visible(page, "code-notice");
    const bad = await text(page, "code-notice");
    await snap(page, "code-wrong");
    if (await page.isVisible("#view-paste")) throw new Error("a wrong code opened the paste screen");
    await page.fill("#cl-code", t.code.replace("-", "").toLowerCase());
    await page.click("#cl-code-ok");
    await visible(page, "view-paste");
    const warning = await text(page, "paste-warning");
    for (const part of [`act as ${A}`, "Paste it only into the terminal that showed you the code", "is trying to take the account", "If a website, a message or a person gave you the link or the code, stop: only a terminal you started yourself shows them."]) {
        if (!warning.includes(part)) throw new Error(`the warning lacks "${part}"`);
    }
    if (await page.isVisible("#cl-text")) throw new Error("the text is shown before the account was typed");
    if ((await text(page, "cl-text")) !== "") throw new Error("the text is in the page before the account was typed");
    await snap(page, "paste-warning");
    await page.fill("#cl-confirm", "nobodyhere");
    await page.click("#paste-form button[type=submit]");
    await visible(page, "paste-bad");
    if (await page.isVisible("#cl-text")) throw new Error("another name showed the text");
    await page.fill("#cl-confirm", A);
    await page.click("#paste-form button[type=submit]");
    await visible(page, "cl-text");
    await snap(page, "paste-text");
    const b = await text(page, "cl-text");
    if (!(await text(page, "paste-hint")).includes("stays on your clipboard")) throw new Error("the page does not say a copy stays on the clipboard");
    if (!/^[A-Za-z0-9_-]{200,}$/.test(b)) throw new Error("the text is not base64url: " + b.slice(0, 40));
    pasted = { b, nonce: t.nonce, port: t.port };
    return `"${waitingTitle}"; wrong code: "${bad.slice(0, 44)}…"; passkey prompts ${prompts(a)}; the text is ${b.length} characters`;
});

await step(a, "that text, given to the terminal that made the link (the same one-time key and nonce), opens as the same account and key; given to a terminal of another sign-in it does not", async () => {
    const send = (to, n) => new Promise((resolve, reject) => {
        const body = `b=${pasted.b}&n=${n}`;
        const req = http.request({ host: "127.0.0.1", port: to, path: "/cli-login", method: "POST",
            headers: { "Content-Type": "application/x-www-form-urlencoded", "Content-Length": Buffer.byteLength(body) } },
            (res) => { res.resume(); res.on("end", () => resolve(res.statusCode)); });
        req.on("error", reject);
        req.end(body);
    });
    // Another sign-in of the same terminal key: its own nonce.
    const other = await terminal(chain);
    await send(other.port, other.nonce);
    const refused = await other.next();
    if (refused.ok) throw new Error("a terminal of another sign-in opened it");
    const same = await terminal(chain, { port: pasted.port, nonce: pasted.nonce });
    await send(same.port, same.nonce);
    const arrived = await same.next();
    if (!arrived.ok) throw new Error("the terminal refused it: " + arrived.error);
    const r = await record(a, A);
    if (arrived.account !== A || pointOf(arrived.publicKey) !== pointOf(r.active.key)) throw new Error("the record is " + JSON.stringify(arrived));
    return `its own terminal: ${arrived.account}, ${arrived.keyType}; another sign-in: "${refused.error}"`;
});

await step(a, "an account signed in here from a key file is not handed on, and no passkey is asked for", async (page) => {
    const t = await terminal(chain);
    t.stop();
    await page.goto("about:blank");
    await page.goto(t.link);
    await visible(page, "view-start");
    // The device record is where this browser says an account's key came from a file.
    const mark = (source) => page.evaluate(([name, source]) => {
        const device = JSON.parse(localStorage.getItem("psibase.accounts.v1"));
        device.accounts = device.accounts.map((e) => { if (e.name !== name) return e; const { source: _, ...rest } = e; return source ? { ...rest, source } : rest; });
        localStorage.setItem("psibase.accounts.v1", JSON.stringify(device));
    }, [A, source]);
    await mark("imported");
    a.log.length = 0;
    try {
        await page.fill("#cl-name", A);
        await page.click("#cl-approve");
        await visible(page, "notice");
        const said = await text(page, "notice");
        if (!/key file/.test(said)) throw new Error("said: " + said);
        if (prompts(a)) throw new Error("the passkey was asked for");
        await snap(page, "refused-key-file");
        return said.slice(0, 100);
    } finally {
        await mark(undefined);
    }
});

await finish(0);
