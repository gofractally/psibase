// Signing a terminal in from the browser, in Chromium with a virtual passkey
// and a stand-in sign-in provider, against the REAL listener of the terminal
// client in its test mode (`clpsi sign-in --test-key`): the link and the
// code are the ones that program prints, and what it unsealed is what it
// says arrived. THE TERMINAL IS TOLD THE ACCOUNT FIRST, and its code is of
// its one-time key and that account: the page takes the account and the
// code typed, before the passkey, and hands nothing over for a link whose
// key is another terminal's.
//
// The link names `supervisor.<root>/cli-login.html`, which only sends the
// visitor on to the vault's page (`vault.<root>/cli-login.html`), where the
// account's signing key is (gofractally/psibase#2334). Every step that
// opens a link goes that way.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node cli-login.mjs <port> [name]
//   CLPSI      the terminal client (default ~/clpsi-signin-test/clpsi)
//   CLPSI_KEY  a one-time P-256 private key for it, PKCS #8 PEM (default: one is made with openssl)
//   SHOTS      where a picture of each screen is saved (default /tmp/sign-in-flow-shots)
import { execFileSync, spawn } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";

import { S, accounts, app, chainId, check, done, newAccount, readableName, root, snap, step } from "./signin-lib.mjs";

const A = process.argv[3] ?? readableName("cl1");
accounts({ A });
const work = fs.mkdtempSync(path.join(os.tmpdir(), "cli-login-"));
const VAULT = `${S}://vault.${root}/cli-login.html`;
const FORWARDER = `${S}://supervisor.${root}/cli-login.html`;

const children = [];
process.on("exit", () => children.forEach((c) => c.kill()));

const prompts = (p) => p.log.filter((l) => l.includes("PASSKEY_PROMPT")).length;
const visible = (page, id) => page.waitForSelector(`#${id}:not([hidden])`, { timeout: 30000 });
const text = async (page, id) => ((await page.textContent(`#${id}`)) ?? "").replace(/\s+/g, " ").trim();
/** Opens a terminal's link from a blank tab, and waits for where it leads. */
const open = async (page, link) => {
    await page.goto("about:blank");
    await page.goto(link);
    await page.waitForURL((u) => u.host === `vault.${root}` && u.pathname === "/cli-login.html", { timeout: 30000 });
};

const record = async (p, name) => {
    const r = await p.context.request.post(`${S}://auth-sig.${root}/graphql`, {
        headers: { "Content-Type": "application/graphql" },
        data: `{ account(name: "${name}") { state owner { key seq } active { key seq } } }`,
    });
    if (!r.ok()) throw new Error("record query " + r.status() + " " + (await r.text()).slice(0, 120));
    return (await r.json()).data?.account;
};
// A public key however it is written (PEM, or the hex of its DER), as its point.
const pointOf = (key) => {
    const k = key.includes("BEGIN") ? crypto.createPublicKey(key) : crypto.createPublicKey({ key: Buffer.from(key, "hex"), format: "der", type: "spki" });
    const jwk = k.export({ format: "jwk" });
    return `${jwk.crv}:${jwk.x}:${jwk.y}`;
};
/** What the vault's origin keeps, by record: every record of its store but the bytes of secrets. */
const vaultRecords = (page) =>
    page.evaluate(async () => {
        const db = await new Promise((ok, no) => {
            const r = indexedDB.open("psibase-vault");
            r.onsuccess = () => ok(r.result);
            r.onerror = () => no(r.error);
        });
        const all = await new Promise((ok, no) => {
            const q = db.transaction("vaults").objectStore("vaults").getAll();
            q.onsuccess = () => ok(q.result);
            q.onerror = () => no(q.error);
        });
        db.close();
        return Object.fromEntries(all.map((r) => [r.id, r.id.startsWith("terminal:") ? r : Object.keys(r).sort().join()]));
    });
const pageStorage = (page) =>
    page.evaluate(() => JSON.stringify([Object.entries(localStorage).sort(), Object.entries(sessionStorage).sort()]));

// ------------------------------------------------ the terminal's side

const clpsi = process.env.CLPSI ?? path.join(os.homedir(), "clpsi-signin-test/clpsi");
const keyFile = process.env.CLPSI_KEY ?? path.join(work, "onetime.pem");
if (!process.env.CLPSI_KEY) {
    const ec = execFileSync("openssl", ["ecparam", "-name", "prime256v1", "-genkey", "-noout"]);
    fs.writeFileSync(keyFile, execFileSync("openssl", ["pkcs8", "-topk8", "-nocrypt"], { input: ec }), { mode: 0o600 });
}
const freePort = () =>
    new Promise((resolve, reject) => {
        const s = net.createServer();
        s.on("error", reject);
        s.listen(0, "127.0.0.1", () => {
            const { port } = s.address();
            s.close(() => resolve(port));
        });
    });
// A second one-time key: another terminal's (somebody else's link).
const otherKeyFile = path.join(work, "another.pem");
{
    const ec = execFileSync("openssl", ["ecparam", "-name", "prime256v1", "-genkey", "-noout"]);
    fs.writeFileSync(otherKeyFile, execFileSync("openssl", ["pkcs8", "-topk8", "-nocrypt"], { input: ec }), { mode: 0o600 });
}
/** The name the terminals of this walk say their machine has. */
const MACHINE = "walk-machine.local";
// The terminal client's listener, as it runs for a person, with a given
// one-time key, for the account it was told (`account`, else A): its first
// line is the link and the code, its second what arrived (or why nothing did).
const terminal = async (chain, options = {}) => {
    const p = options.port ?? (await freePort());
    const args = ["sign-in", "--test-key", options.key ?? keyFile, "--account", options.account ?? A, "--machine", MACHINE, "--port", String(p), "--chain", chain, "--root", root, "--json"];
    // As one argument: a nonce is base64url and may begin with "-", which
    // the terminal client would otherwise read as an option (one run in 64
    // failed with "unexpected argument '-N' found").
    if (options.nonce) args.push(`--nonce=${options.nonce}`);
    const child = spawn(clpsi, args, { env: { ...process.env, CLPSI_TEST_SIGN_IN: "1", CLPSI_SIGNIN_TIMEOUT_S: "120" }, stdio: ["ignore", "pipe", "pipe"] });
    children.push(child);
    const lines = [];
    const waiting = [];
    let pending = "",
        errors = "";
    child.stdout.on("data", (d) => {
        pending += d;
        for (let at; (at = pending.indexOf("\n")) >= 0; pending = pending.slice(at + 1)) {
            const line = pending.slice(0, at).trim();
            if (!line) continue;
            const value = JSON.parse(line);
            const w = waiting.shift();
            if (w) w.resolve(value);
            else lines.push(value);
        }
    });
    child.stderr.on("data", (d) => (errors += d));
    child.on("exit", () => {
        for (const w of waiting.splice(0)) w.reject(new Error("the terminal client ended: " + errors.trim().slice(-300)));
    });
    const next = () =>
        new Promise((resolve, reject) => {
            if (lines.length) return resolve(lines.shift());
            if (child.exitCode !== null) return reject(new Error("the terminal client ended: " + errors.trim().slice(-300)));
            waiting.push({ resolve, reject });
            setTimeout(() => reject(new Error("the terminal client said nothing in 60 s")), 60000);
        });
    const offer = await next();
    return { ...offer, next, stop: () => child.kill() };
};

// ------------------------------------------------------------- the run

const a = await newAccount("A", A);
const chain = await chainId(a);

await step(a, `${A} signed up with a passkey: its vault keeps its signing key`, async () => {
    const r = await record(a, A);
    return `state ${r.state}, signing key number ${r.active.seq}`;
});

await step(a, "the vault's page has a content policy of its own: a form may be posted to this computer only, nothing may be fetched from it, and nothing may frame the page; the rest of the vault's site is as it was", async () => {
    const policy = async (url) => {
        const r = await a.context.request.get(url);
        check(r.ok(), `${url} is not served: ${r.status()}`);
        return r.headers()["content-security-policy"] ?? "";
    };
    const csp = await policy(VAULT);
    for (const part of ["form-action http://127.0.0.1:*", "frame-ancestors 'none'", "script-src 'self';", "connect-src 'self';", "default-src 'none'"])
        check(csp.includes(part), `the policy lacks "${part}": ${csp}`);
    check(!/connect-src[^;]*127\.0\.0\.1/.test(csp), "the page may fetch from this computer");
    const elsewhere = await policy(`${S}://vault.${root}/passkey.html`);
    check(elsewhere.includes("form-action 'none'") && !elsewhere.includes("127.0.0.1"), `the vault's other pages may post a form: ${elsewhere}`);
    const forwarder = await policy(FORWARDER);
    check(forwarder.includes("form-action 'none'") && forwarder.includes("frame-ancestors 'none'") && !forwarder.includes("127.0.0.1"), `the supervisor's address may do more than send the visitor on: ${forwarder}`);
    return csp;
});

await step(a, "the address the terminal's link names sends the visitor to the vault's page with the fragment as it came, and shows, asks and stores nothing itself", async (page) => {
    const t = await terminal(chain);
    t.stop();
    check(t.link.startsWith(`${FORWARDER}#`), `the terminal's link is ${t.link}`);
    // What the supervisor's origin keeps, read from a plain document of its own.
    const supervisorKeeps = async () => {
        await page.goto(`${S}://supervisor.${root}/common/chainid`);
        return pageStorage(page);
    };
    const before = await supervisorKeeps();
    await open(page, t.link);
    check(page.url() === `${VAULT}${new URL(t.link).hash}`, `it led to ${page.url()}`);
    await visible(page, "view-start");
    check((await supervisorKeeps()) === before, "the supervisor's address stored something");
    return `${new URL(t.link).host} → ${new URL(VAULT).host}`;
});

await step(a, "without a terminal's link, or with one that was changed, the page offers nothing", async (page) => {
    await page.goto(VAULT);
    await visible(page, "view-bad");
    const none = await text(page, "bad-title");
    const t = await terminal(chain);
    t.stop();
    const said = [];
    for (const [what, link] of [
        ["a port the terminal never uses", t.link.replace(/&p=\d+/, "&p=443")],
        ["a member more", t.link + "&account=" + A],
        ["a key cut short", t.link.replace(/k=([^&]{20})[^&]*/, "k=$1")],
        ["another version", t.link.replace("v=3", "v=2")],
        ["a machine's name that is words", t.link.replace(/&m=[^&]*/, "&m=my%20bank")],
        ["no machine's name", t.link.replace(/&m=[^&]*/, "")],
    ]) {
        await open(page, link);
        await visible(page, "view-bad");
        check(!(await page.isVisible("#cl-name")), `with ${what} the form is shown`);
        said.push(what);
    }
    await snap(a, "cli-bad-link");
    // A link of another version is said to be one, with which side to update.
    await open(page, t.link.replace("v=3", "v=2"));
    await visible(page, "view-bad");
    const versions = `${await text(page, "bad-title")}: ${await text(page, "bad-text")}`;
    check(/different versions/.test(versions) && /version 2 of the sign-in/.test(versions) && /Update the older one/.test(versions), "a link of another version: " + versions);
    return `no link: "${none}"; refused: ${said.join(", ")}; another version: "${versions.slice(0, 60)}…"`;
});

await step(a, "the terminal's link opens the vault's page, which names the network, and of the address only the machine's name, as the terminal's own word; an account this browser has no vault of is refused without a passkey prompt", async (page) => {
    const t = await terminal(chain, { account: "nobodyhere" });
    t.stop();
    a.log.length = 0;
    await open(page, t.link);
    await visible(page, "view-start");
    const shown = await page.locator("main").innerText();
    check(shown.includes(root.replace(/:\d+$/, "")), "the network is not named");
    check(/Vault/i.test(shown), "the page does not say it is the vault's");
    check((await page.inputValue("#cl-name")) === "", "an account was filled in");
    check((await page.inputValue("#cl-code")) === "" && !shown.includes(t.code), "the terminal's code is on the page before anybody typed it");
    const claim = await text(page, "cl-machine");
    check(claim.includes(`"${MACHINE}"`) && /the terminal's own word/.test(claim) && /cannot check it/.test(claim), "the machine's name is not shown as the terminal's claim: " + claim);
    for (const part of ["what reads everything sealed to that account in every app", "started that terminal yourself and are looking at it now"]) check(shown.replace(/\s+/g, " ").includes(part), `the first screen lacks "${part}"`);
    await snap(a, "cli-start");
    await page.fill("#cl-name", "nobodyhere");
    await page.fill("#cl-code", t.code);
    await page.click("#cl-approve");
    await visible(page, "notice");
    const said = await text(page, "notice");
    check(/keeps nothing for an account named nobodyhere/.test(said), "said: " + said);
    check(!prompts(a), "the passkey was asked for");
    await snap(a, "cli-refused-no-vault");
    return said.slice(0, 90);
});

await step(a, `${A} is typed and approved with its passkey, asked for anew though the vault is unlocked: a new tab posts to the terminal, which opens the record and has ${A}'s signing key`, async (page) => {
    const t = await terminal(chain);
    a.log.length = 0;
    await open(page, t.link);
    await visible(page, "view-start");
    await page.fill("#cl-name", A);
    const stored = await pageStorage(page);
    const before = await vaultRecords(page);
    const what = await text(page, "cl-what");
    for (const part of [`act as ${A} until you replace the account's signing key`, `read everything sealed to ${A} on this network, in every app, including apps you have not opened yet`, `It is handed your passkey's secret for ${A}: while the terminal's vault is unlocked it can open your apps' sealed data and settings, and your wallets could be derived from that secret.`, "it is gone when that vault stops or you sign the terminal out."])
        check(what.includes(part), `the page does not say what is granted ("${part}"): ` + what);
    await page.fill("#cl-code", t.code);
    await snap(a, "cli-start-account-typed");
    // Nothing is fetched from this computer: the one request to it is the form's, in the new tab.
    const fetched = [];
    page.on("request", (r) => r.url().startsWith("http://127.0.0.1") && fetched.push(r.url()));
    const [tab] = await Promise.all([a.context.waitForEvent("page", { timeout: 60000 }), page.click("#cl-approve")]);
    const arrived = await t.next();
    check(arrived.ok, "the terminal refused it: " + arrived.error);
    await tab.waitForLoadState("domcontentloaded");
    const tabUrl = tab.url();
    const tabText = (await tab.locator("body").innerText()).replace(/\s+/g, " ");
    check(tabUrl === `http://127.0.0.1:${t.port}/cli-login`, "the new tab is at " + tabUrl);
    check(tabText.includes(`signed in as ${A}`), "the terminal's page says: " + tabText.slice(0, 200));
    await tab.screenshot({ path: `${process.env.SHOTS ?? "/tmp/sign-in-flow-shots"}/cli-the-terminals-tab.png` }).catch(() => {});
    check(await tab.evaluate(() => window.opener === null), "the terminal's tab was given a handle on this page");
    await tab.close();
    await visible(page, "view-send");
    await snap(a, "cli-sent");
    check(prompts(a) === 1, `the passkey was asked for ${prompts(a)} times`);
    check(fetched.length === 0, `the page fetched ${fetched.join(", ")}`);
    const r = await record(a, A);
    check(arrived.account === A && arrived.keyType === "secp256k1" && arrived.chain.toLowerCase() === chain, "the record is " + JSON.stringify(arrived));
    check(pointOf(arrived.publicKey) === pointOf(r.active.key), "the key that arrived is not the account's signing key");
    const life = arrived.expires - Math.floor(Date.now() / 1000);
    check(life >= 200 && life <= 300, `the record is good for ${life} s`);
    // What the vault keeps of all this is one note on the account, and nothing else: no key more, no record.
    check((await pageStorage(page)) === stored, "the page's own storage changed");
    const after = await vaultRecords(page);
    const changed = [...new Set([...Object.keys(before), ...Object.keys(after)])].filter((k) => JSON.stringify(before[k]) !== JSON.stringify(after[k]));
    const noteId = `terminal:${chain}:${A}`;
    // (Opening the vault with its passkey renews its unlocked hours: its own record.)
    check(changed.every((k) => k === noteId || /^[0-9a-f]+:[a-z0-9-]+$/.test(k) || k.startsWith("unlocked:")), "the vault's records changed in: " + changed.join(", "));
    const note = after[noteId];
    check(note && Object.keys(note).sort().join() === "at,id,publicKey", "the vault's note is " + JSON.stringify(note));
    check(pointOf(note.publicKey) === pointOf(r.active.key), "the note names another key");
    return `code ${t.code}; passkey prompts ${prompts(a)}; the tab: "${tabText.slice(0, 70)}"; the page: "${await text(page, "send-title")}"; good for ${life} s`;
});

await step(a, "the terminal took that one delivery and listens no more: sending it again reaches nobody", async (page) => {
    const [tab] = await Promise.all([a.context.waitForEvent("page", { timeout: 30000 }), page.click("#cl-send-again")]);
    await tab.waitForLoadState("domcontentloaded").catch(() => {});
    const url = tab.url();
    await tab.close();
    check(!url.startsWith("http://127.0.0.1"), "somebody answered at " + url);
    return "the new tab: " + url;
});

await step(a, "left and come back to (Back), the page starts again: it shows nothing of what was approved", async (page) => {
    const link = page.url();
    await page.goto(`${S}://vault.${root}/`);
    await page.goBack();
    await page.waitForURL(link, { timeout: 30000 });
    await visible(page, "view-start");
    check(!(await page.isVisible("#view-send")) && (await text(page, "cl-text")) === "", "what was approved is still shown");
    check((await page.inputValue("#cl-name")) === "", "the account is still filled in");
    return "the first screen, empty";
});

await step(a, "the account's settings say its signing key was handed to a terminal, and how that is taken back", async (page) => {
    await page.goto(`${S}://supervisor.${root}/sign-in.html?step=manage&app=${app}&path=/&account=${A}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: 30000 });
    await page.waitForSelector("text=Sign out other devices", { timeout: 30000 });
    const shown = (await page.locator("#mg-body").innerText()).replace(/\s+/g, " ");
    // The settings say what this browser knows (a key was handed over), not that a terminal signed in.
    check(/Terminal\s*Key handed over/.test(shown) && shown.includes("If it reached that terminal"), "the settings say: " + shown.slice(0, 300));
    const r = await record(a, A);
    const noted = await page.evaluate((name) => JSON.parse(localStorage.getItem("psibase.accounts.v1")).accounts.find((e) => e.name === name)?.terminal, A);
    check(noted && noted.activeSeq === String(r.active.seq) && Object.keys(noted).sort().join() === "activeSeq,at", "the hand-off is noted as " + JSON.stringify(noted));
    await snap(a, "cli-settings");
    return shown.match(/Terminal\s*Key handed over[^.]*?(?= This signing key)/)?.[0] ?? "";
});

// ------------------------------------------------ the approval is bound to the terminal
//
// FAULTS THESE STEPS CATCH: a page that asks for the passkey, or seals, without comparing the code typed with
// the code of the link it was opened with (seen failing with the comparison taken out of the page and out of
// `sealForTerminal`); a page that shows the code it worked out; a page that can be pressed inside another page
// or for a page that opened it.

await step(a, `somebody else's link (another one-time key, his own listener) with the code of ${A}'s own terminal typed: refused before the passkey, nothing is sealed, nothing is sent to either listener; and the same for the right link with another account's name`, async (page) => {
    const mine = await terminal(chain);
    const his = await terminal(chain, { key: otherKeyFile });
    check(mine.code !== his.code && new URL(mine.link).hash !== new URL(his.link).hash, "the two terminals show the same code");
    const tabs = a.context.pages().length;
    const refusedFor = async (link, name, code) => {
        a.log.length = 0;
        await open(page, link);
        await visible(page, "view-start");
        await page.fill("#cl-name", name);
        await page.fill("#cl-code", code);
        await page.click("#cl-approve");
        await visible(page, "notice");
        const said = await text(page, "notice");
        check(!(await page.isVisible("#view-send")) && !(await page.isVisible("#view-working")), "the page went on");
        check(prompts(a) === 0, `the passkey was asked for (${prompts(a)})`);
        check(a.context.pages().length === tabs, "a tab was opened");
        check(!(await page.locator("main").innerText()).includes(his.code) && !(await page.locator("main").innerText()).includes(mine.code), "the page shows a code");
        return said;
    };
    // His link, her terminal's code.
    const wrongKey = await refusedFor(his.link, A, mine.code);
    check(/not the code of the terminal this link is from/.test(wrongKey) && /Nothing was handed over/.test(wrongKey), "said: " + wrongKey);
    await snap(a, "cli-code-of-another-terminal");
    // Her link, her code, another account typed: the code is of the account too.
    const wrongAccount = await refusedFor(mine.link, "prod", mine.code);
    check(/not the code of the terminal this link is from, for prod/.test(wrongAccount), "said: " + wrongAccount);
    // No code at all.
    const none = await refusedFor(mine.link, A, "");
    check(/Type the code your terminal shows/.test(none), "said: " + none);
    // Neither listener was sent anything: both still wait.
    const waited = await Promise.race([mine.next().then(() => "mine"), his.next().then(() => "his"), new Promise((r) => setTimeout(() => r("nobody"), 1500))]).catch(() => "ended");
    check(waited === "nobody", `a record reached ${waited}`);
    mine.stop();
    his.stop();
    return `"${wrongKey.slice(0, 70)}…"; passkey prompts 0`;
});

await step(a, "inside another page the terminal's link shows nothing (neither address may be framed); opened BY another page it shows why not and has nothing to press", async (page) => {
    const t = await terminal(chain);
    t.stop();
    // A page of an app of this network frames the link, both addresses.
    await page.goto(`${S}://${app}.${root}/common/chainid`);
    const framed = await page.evaluate(
        async (links) => {
            const out = [];
            for (const src of links) {
                const frame = document.createElement("iframe");
                frame.src = src;
                document.body.append(frame);
                await new Promise((r) => setTimeout(r, 2500));
                let sees = "";
                try {
                    sees = frame.contentDocument?.body?.innerText ?? "(no document)";
                } catch {
                    sees = "(another origin's)";
                }
                out.push(sees);
            }
            return out;
        },
        [t.link, `${VAULT}${new URL(t.link).hash}`],
    );
    for (const frame of page.frames().filter((f) => f !== page.mainFrame())) {
        const shows = await frame.locator("#cl-approve").count().catch(() => 0);
        check(shows === 0, `a framed page has the form: ${frame.url()}`);
    }
    // The same link opened by that page, which keeps a handle on what it opened.
    const [popup] = await Promise.all([a.context.waitForEvent("page", { timeout: 30000 }), page.evaluate((link) => void window.open(link), t.link)]);
    await popup.waitForURL((u) => u.host === `vault.${root}` && u.pathname === "/cli-login.html", { timeout: 30000 });
    await popup.waitForSelector("#view-bad:not([hidden])", { timeout: 30000 });
    const said = ((await popup.textContent("#bad-title")) ?? "").trim();
    check(/Open the link from your terminal yourself/.test(said), "opened by a page, it says: " + said);
    check(!(await popup.isVisible("#cl-name")) && (await popup.locator("#cl-approve").isDisabled()), "opened by a page, the form can be pressed");
    await popup.close();
    return `framed: ${framed.join(" / ")}; opened by a page: "${said}"`;
});

let pasted;
await step(a, "a terminal the new tab cannot reach: the page waits for one more press when the browser no longer counts the first, then offers the text to paste; a wrong name shows nothing, the right one shows the text under a warning that says what it gives away", async (page) => {
    const t = await terminal(chain);
    // Nothing listens: as when the terminal is on another machine.
    t.stop();
    await new Promise((r) => setTimeout(r, 500));
    a.log.length = 0;
    await open(page, t.link);
    await visible(page, "view-start");
    // A passkey prompt that took longer than the browser remembers a click.
    await page.evaluate(() => Object.defineProperty(navigator, "userActivation", { value: { isActive: false }, configurable: true }));
    await page.fill("#cl-name", A);
    await page.fill("#cl-code", t.code.replace(/-/g, "").toLowerCase());
    const before = a.context.pages().length;
    await page.click("#cl-approve");
    await visible(page, "cl-send");
    check(a.context.pages().length === before, "a tab was opened without a press");
    check(!(await page.isVisible("#cl-paste")), "the text to paste is offered before the delivery was tried");
    const waitingTitle = await text(page, "send-title");
    await snap(a, "cli-approved-one-more-step");
    const [tab] = await Promise.all([a.context.waitForEvent("page", { timeout: 30000 }), page.click("#cl-send")]);
    await tab.waitForLoadState("domcontentloaded").catch(() => {});
    await tab.close();
    await visible(page, "cl-paste");
    check(!(await page.isVisible("#cl-text")), "the text is shown up front");
    await page.click("#cl-paste");
    await visible(page, "view-paste");
    const warning = await text(page, "paste-warning");
    for (const part of [`act as ${A} until its signing key is replaced, and read everything sealed to ${A}, in every app, which cannot be taken back`, `It carries your passkey's secret for ${A}: your apps' sealed data opens with it, and your wallets could be derived from it.`, "Paste it only into the terminal that showed you the code", "is trying to take the account", "If a website, a message or a person gave you the link or the code, stop: only a terminal you started yourself shows them."])
        check(warning.includes(part), `the warning lacks "${part}"`);
    check(!(await page.isVisible("#cl-text")), "the text is shown before the account was typed");
    check((await text(page, "cl-text")) === "", "the text is in the page before the account was typed");
    await snap(a, "cli-paste-warning");
    await page.fill("#cl-confirm", "nobodyhere");
    await page.click("#paste-form button[type=submit]");
    await visible(page, "paste-bad");
    check(!(await page.isVisible("#cl-text")), "another name showed the text");
    await page.fill("#cl-confirm", A);
    await page.click("#paste-form button[type=submit]");
    await visible(page, "cl-text");
    await snap(a, "cli-paste-text");
    const b = await text(page, "cl-text");
    check((await text(page, "paste-hint")).includes("stays on your clipboard"), "the page does not say a copy stays on the clipboard");
    check(/^[A-Za-z0-9_-]{200,}$/.test(b), "the text is not base64url: " + b.slice(0, 40));
    check(prompts(a) === 1, `the passkey was asked for ${prompts(a)} times`);
    pasted = { b, nonce: t.nonce, port: t.port };
    return `"${waitingTitle}"; passkey prompts ${prompts(a)}; the text is ${b.length} characters`;
});

await step(a, "that text, given to the terminal that made the link (the same one-time key and nonce), opens as the same account and key; given to a terminal of another sign-in it does not", async () => {
    const send = (to, n) =>
        new Promise((resolve, reject) => {
            const body = `b=${pasted.b}&n=${n}`;
            const req = http.request(
                { host: "127.0.0.1", port: to, path: "/cli-login", method: "POST", headers: { "Content-Type": "application/x-www-form-urlencoded", "Content-Length": Buffer.byteLength(body) } },
                (res) => {
                    res.resume();
                    res.on("end", () => resolve(res.statusCode));
                },
            );
            req.on("error", reject);
            req.end(body);
        });
    // Another sign-in of the same terminal key: its own nonce.
    const other = await terminal(chain);
    await send(other.port, other.nonce);
    const refused = await other.next();
    check(!refused.ok, "a terminal of another sign-in opened it");
    const same = await terminal(chain, { port: pasted.port, nonce: pasted.nonce });
    await send(same.port, same.nonce);
    const arrived = await same.next();
    check(arrived.ok, "the terminal refused it: " + arrived.error);
    const r = await record(a, A);
    check(arrived.account === A && pointOf(arrived.publicKey) === pointOf(r.active.key), "the record is " + JSON.stringify(arrived));
    return `its own terminal: ${arrived.account}, ${arrived.keyType}; another sign-in: "${refused.error}"`;
});

/** Opens a terminal's link, names the account and approves: what the page then shows, and the listener's tab if one opened. */
const approve = async (t, name) => {
    const { page } = a;
    a.log.length = 0;
    await open(page, t.link);
    await visible(page, "view-start");
    await page.fill("#cl-name", name);
    // (The code of the terminal the link is from, for the account it was told: `terminal(chain, { account })`.)
    await page.fill("#cl-code", t.code);
    const opened = a.context.waitForEvent("page", { timeout: 20000 }).catch(() => null);
    await page.click("#cl-approve");
    await page.waitForFunction(() => !document.querySelector("#view-send").hidden || !document.querySelector("#notice").hidden, null, { timeout: 60000 });
    const sent = await page.isVisible("#view-send");
    const tab = sent ? await opened : null;
    if (tab) {
        await tab.waitForLoadState("domcontentloaded").catch(() => {});
        await tab.close();
    }
    return { sent, said: sent ? "" : await text(page, "notice"), prompts: prompts(a) };
};
/** The vault's record of the signing key it keeps for `name`: taken out (and given back), or read. */
const vaultKey = (page, name, change) =>
    page.evaluate(
        async ([name, change]) => {
            const db = await new Promise((ok, no) => {
                const r = indexedDB.open("psibase-vault");
                r.onsuccess = () => ok(r.result);
                r.onerror = () => no(r.error);
            });
            const run = (mode, fn) =>
                new Promise((ok, no) => {
                    const q = fn(db.transaction("vaults", mode).objectStore("vaults"));
                    q.onsuccess = () => ok(q.result);
                    q.onerror = () => no(q.error);
                });
            try {
                const kept = (await run("readonly", (s) => s.getAll())).filter((r) => String(r.id).startsWith("key:") && r.account === name);
                if (change === "remove") for (const k of kept) await run("readwrite", (s) => s.delete(k.id));
                return kept.map((k) => k.id);
            } finally {
                db.close();
            }
        },
        [name, change],
    );
// A vault's key record is named `key:k1:<compressed point>`.
const pointOfRecord = (id) => pointOf("3036301006072a8648ce3d020106052b8104000a032200" + id.split(":")[2]);

await step(a, "the vault keeps NO key for the account (its vault is there): the page reads the account's present key from the chain, has the passkey used once, puts the key back in the vault and hands it over", async (page) => {
    await page.goto(VAULT);
    const removed = await vaultKey(page, A, "remove");
    check(removed.length === 1, `the vault kept ${JSON.stringify(removed)}`);
    const t = await terminal(chain);
    const did = await approve(t, A);
    check(did.sent, "nothing was handed over: " + did.said);
    check(did.prompts === 1, `the passkey was asked for ${did.prompts} times`);
    const arrived = await t.next();
    const r = await record(a, A);
    check(arrived.ok && pointOf(arrived.publicKey) === pointOf(r.active.key), "the key that arrived is not the account's signing key");
    const kept = await vaultKey(page, A);
    check(kept.length === 1 && pointOfRecord(kept[0]) === pointOf(r.active.key), `the vault keeps ${JSON.stringify(kept)}`);
    return `handed over signing key number ${r.active.seq}; the vault keeps it again`;
});

await step(a, "the chain's record is read through the vault's own host, and nothing else on the network is asked", async (page) => {
    const asked = [];
    // What the vault's page itself asks for (the link first passes the address that sends the visitor on).
    const note = (r) => {
        try {
            if (new URL(r.frame().url()).host === `vault.${root}`) asked.push(r.url());
        } catch {
            // A request with no frame is not the page's.
        }
    };
    page.on("request", note);
    const t = await terminal(chain);
    const did = await approve(t, A);
    page.off("request", note);
    check(did.sent, "nothing was handed over: " + did.said);
    await t.next();
    const hosts = [...new Set(asked.map((u) => new URL(u).host))];
    check(hosts.length === 1 && hosts[0] === `vault.${root}`, `the page asked ${hosts.join(", ")}`);
    check(asked.some((u) => new URL(u).pathname === "/proxy/auth-sig/graphql"), "the account's record was not read");
    return `${asked.length} requests, all to vault.${root}; the record at /proxy/auth-sig/graphql`;
});

await step(a, "an account of this network that this browser has no vault of (one signed in from a key file is such) is not handed on, and no passkey is asked for", async () => {
    const t = await terminal(chain, { account: "prod" });
    t.stop();
    const did = await approve(t, "prod");
    check(!did.sent && /keeps nothing for an account named prod/.test(did.said) && /key file/.test(did.said), "said: " + did.said);
    check(did.prompts === 0, "the passkey was asked for");
    await snap(a, "cli-refused-key-file");
    return did.said.slice(0, 100);
});

await step(a, `a passkey that does not make the keys the chain has for ${A} (here: the node's answer is given the keys of another account): refused in words after the passkey, nothing is handed over and the vault's key stays`, async (page) => {
    // Another account, made in a browser of its own: its keys are what the node is made to answer.
    const B = readableName("cm1");
    accounts({ B });
    const b = await newAccount("B", B);
    const theirs = await record(b, B);
    const kept = await vaultKey(page, A);
    const mine = await record(a, A);
    await a.context.route("**/proxy/auth-sig/graphql", (route) =>
        route.fulfill({
            status: 200,
            contentType: "application/json",
            body: JSON.stringify({ data: { account: { state: "normal", owner: { key: theirs.owner.key, seq: "0" }, active: { key: theirs.active.key, seq: String(theirs.active.seq) } } } }),
        }),
    );
    try {
        const t = await terminal(chain);
        t.stop();
        const before = a.context.pages().length;
        const did = await approve(t, A);
        check(!did.sent && new RegExp(`That passkey does not open ${A}`).test(did.said), "said: " + did.said);
        check(did.prompts === 1, `the passkey was asked for ${did.prompts} times`);
        check(a.context.pages().length === before, "a tab was opened");
        const after = await vaultKey(page, A);
        check(JSON.stringify(after) === JSON.stringify(kept) && pointOfRecord(after[0]) === pointOf(mine.active.key), `the vault keeps ${JSON.stringify(after)}`);
        await snap(a, "cli-refused-not-its-passkey");
        return did.said;
    } finally {
        await a.context.unroute("**/proxy/auth-sig/graphql");
    }
});

// THE READ FAILS CLOSED. The page hands over the key the chain names, so it
// hands over nothing when the chain cannot be asked: there is no falling
// back to the key the vault keeps. Each answer below is given to the page in
// place of the node's (at `/proxy/auth-sig/graphql` on the vault's host);
// the link is a real terminal's, whose port is then listened on here, so
// that anything sent to it would be seen.
const unread = [
    ["401, as for a browser the node does not know", { status: 401, contentType: "application/json", body: '{"error":"sign-in required"}' }, /is not signed in to .*nothing was handed over/],
    ["403", { status: 403, contentType: "application/json", body: '{"error":"forbidden"}' }],
    ["500", { status: 500, contentType: "text/plain", body: "internal error" }],
    ["503 with a good record in its body", { status: 503, contentType: "application/json", body: "RECORD" }],
    ["the request aborted", "abort"],
    ["200 with errors (the query refused)", { status: 200, contentType: "application/json", body: '{"errors":[{"message":"sign-in required"}]}' }],
    ["200 with errors beside a good record", { status: 200, contentType: "application/json", body: "RECORD+ERRORS" }],
    ["200 that is not JSON", { status: 200, contentType: "text/html", body: "<html>sign in</html>" }],
    ["200 with nothing in it (the query answers nothing)", { status: 200, contentType: "application/json", body: "{}" }],
    ["200 with data and no account", { status: 200, contentType: "application/json", body: '{"data":{}}' }],
    ["200 with an account that is no record", { status: 200, contentType: "application/json", body: `{"data":{"account":{"name":"${A}"}}}` }],
];
for (const [what, answer, says] of unread) {
    await step(a, `the account's record cannot be read (${what}): the page says so, asks for no passkey, sends the terminal nothing and leaves the vault's key as it was`, async (page) => {
        const mine = await record(a, A);
        const good = { data: { account: { state: "normal", owner: { key: mine.owner.key, seq: String(mine.owner.seq) }, active: { key: mine.active.key, seq: String(mine.active.seq) } } } };
        const kept = await vaultKey(page, A);
        check(kept.length === 1 && pointOfRecord(kept[0]) === pointOf(mine.active.key), `before: the vault keeps ${JSON.stringify(kept)}`);
        // A real terminal's link; then this test listens where that terminal did.
        const t = await terminal(chain);
        const port = Number(new URL(t.link).hash.match(/[#&]p=(\d+)/)?.[1] ?? t.port);
        check(port > 0, "the link names no port: " + t.link);
        t.stop();
        let reached = 0;
        const listener = http.createServer((_req, res) => {
            ++reached;
            res.end("no");
        });
        listener.on("connection", () => ++reached);
        for (let tries = 0; ; ++tries) {
            try {
                await new Promise((ok, no) => listener.once("error", no).listen(port, "127.0.0.1", ok));
                break;
            } catch (e) {
                if (tries > 20) throw e;
                await new Promise((ok) => setTimeout(ok, 250));
            }
        }
        // Whatever the browser sends to this computer, by fetch, form or tab.
        const local = [];
        const note = (r) => /^https?:\/\/(127\.0\.0\.1|localhost)[:/]/.test(r.url()) && local.push(`${r.method()} ${r.url()}`);
        a.context.on("request", note);
        let asked = 0;
        await a.context.route("**/proxy/auth-sig/graphql", (route) => {
            ++asked;
            if (answer === "abort") return route.abort("failed");
            const body = answer.body === "RECORD" ? JSON.stringify(good) : answer.body === "RECORD+ERRORS" ? JSON.stringify({ ...good, errors: [{ message: "partly" }] }) : answer.body;
            return route.fulfill({ ...answer, body });
        });
        try {
            const before = a.context.pages().length;
            const did = await approve(t, A);
            check(asked === 1, `the record was asked for ${asked} times`);
            check(!did.sent, "the page went on to hand the key over");
            check((says ?? new RegExp(`Could not check ${A} with the network, so nothing was handed over`)).test(did.said), "said: " + did.said);
            check(did.prompts === 0, `the passkey was asked for ${did.prompts} times`);
            // Nothing follows later either.
            await page.waitForTimeout(1500);
            check(await page.isHidden("#view-send"), "the page offers to send");
            check(prompts(a) === 0, "the passkey was asked for afterwards");
            check(a.context.pages().length === before, "a tab was opened");
            check((await page.evaluate(() => document.forms.length)) === 0 || !(await page.evaluate(() => [...document.forms].some((f) => /127\.0\.0\.1/.test(f.action)))), "a form for the terminal is on the page");
            check(local.length === 0, `the browser sent ${local.join(", ")}`);
            check(reached === 0, `the terminal's port was reached ${reached} times`);
            const after = await vaultKey(page, A);
            check(JSON.stringify(after) === JSON.stringify(kept), `the vault keeps ${JSON.stringify(after)}, and kept ${JSON.stringify(kept)}`);
            check(new URL(page.url()).host === `vault.${root}` && new URL(page.url()).pathname === "/cli-login.html", "the page left: " + page.url());
            if (what.startsWith("401") || what === "500") await snap(a, `cli-refused-unread-${what.slice(0, 3)}`);
            return `"${did.said}"; port ${port} saw nothing`;
        } finally {
            await a.context.unroute("**/proxy/auth-sig/graphql");
            a.context.off("request", note);
            await new Promise((ok) => listener.close(ok));
        }
    });
}

await step(a, `${A} is paused: the page says so and hands nothing over, and no passkey is asked for`, async (page) => {
    await page.goto(`${S}://supervisor.${root}/sign-in.html?step=manage&app=${app}&path=/&account=${A}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: 30000 });
    await page.click('#view-manage .si-tab:has-text("Security")');
    await page.locator('#view-manage button:has-text("Pause this account")').first().click({ timeout: 30000 });
    await page.locator('#view-manage button:has-text("click again to confirm")').first().click({ timeout: 30000 });
    await page.waitForFunction(() => (document.getElementById("mg-notice")?.textContent ?? "").includes("is paused") && !document.getElementById("view-manage").hidden, null, { timeout: 60000 });
    const t = await terminal(chain);
    t.stop();
    const did = await approve(t, A);
    check(!did.sent && new RegExp(`${A} is paused`).test(did.said), "said: " + did.said);
    check(did.prompts === 0, "the passkey was asked for");
    await snap(a, "cli-refused-paused");
    return did.said;
});

await done(`account: ${A}`);
