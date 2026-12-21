// The bridge's page end to end, in Chromium with virtual passkeys, against
// TWO running chains: a person signs up on each, and a token goes from
// chain A to chain B and part of it back, every step from the page but the
// carrying, which the carrier program does (so that no outside-host
// allowance is needed). Every step asserts what it says and prints PASS or
// FAIL; console errors, page errors and HTTP >= 400 are listed at the end.
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   HOST_A=<chain A's host> HOST_B=<chain B's host> \
//   CARRY=<the carrier program> CARRY_AS_A=<account> CARRY_AS_B=<account> \
//   node bridge.mjs <port of chain A> <port of chain B> [nameA] [nameB]
//
// THE PAIR: packages/user/Bridge/live/two-chains.sh, then live/demo.sh with
// ENDORSE=1 ONLY_ENDORSE=1 (each chain's producers endorse the other's
// channel), then tools/signup/open-signup.sh on each chain (two-chains.sh
// does not open sign-up): the three steps of live/open-closed.sh, with names
// and ports of the run's own.
//
// THE DOCK PART (D1 to D8; DOCK=0 leaves it out) NEEDS THE BRIDGE IN THE APP
// STORE'S LIST: a new account's dock lists the account's apps and the
// store's, and the Bridge is opened in the dock only once it is added from
// there (D1). The Bridge's package lists itself (its `listing`, and
// `appstore.listIfReady` in its postinstall and postboot), so a pair as
// booted has it.
//
// A SIGN-UP ENDS IN THE VAULT'S WINDOW (every new account enters by an
// invite, gofractally/psibase#2532): a person's page changes once, at their
// sign-up; their account on the other chain is made in a tab of its own.
//
// THERE ARE NO DEFAULTS FOR THE CHAINS: the two ports are arguments and
// the two hosts are named in the environment, so that a script run
// without them never reaches a chain it was not meant for.
//
// Environment:
//   HOST_A, HOST_B   each chain's root host, without the port (as in
//                    chaina.lvh.me): the pages are https://bridge.<host>:<port>
//   CARRY            the carrier program (packages/user/Relay/carrier, `carry`)
//   CARRY_AS_A       the account ON CHAIN A the carrier posts and pays as
//                    when it carries to chain A; CARRY_AS_B likewise on B.
//                    Each must be able to post without a browser (an
//                    account that accepts any sender, or one whose key is
//                    CARRY_SIGN)
//   CARRY_SIGN       a private key the carrier signs with (optional)
//   CA               a certificate authority the carrier trusts besides
//                    the system's (the developer CA of the chains' names)
//   TOKEN            the token A sends, by its number or name, as the
//                    wallet takes it (default: the network's token, PSI_A)
//   PSI_A            the number of chain A's network token (default 1).
//                    A NEW ACCOUNT HOLDS NOTHING BUT ITS WELCOME PAYMENT of
//                    that token, which waits: the script has A accept the
//                    token and claim it in the wallet first (Tokens'
//                    e2e/welcome.mjs). CLAIM=0 skips that, for a TOKEN
//                    that A is given some other way before the run
//   AMOUNT           what A sends (default 10); BACK: what B sends back (default 4)
//   SEND_AS          an account ON CHAIN A that posts without a key and
//                    holds SEND_TOKEN (default 2), with PSIBASE (the
//                    psibase program) and DIR_A (chain A's directory,
//                    where its socket is): used ONLY while the browser's
//                    host does not sign the page's own send (step 2 then
//                    ends at the stated limit), so that B still has a
//                    transfer to receive: SEND_UNITS (default 1000) of it
//   SHOTS            where screenshots go (default /tmp/bridge/page-shots)
//   CHROME           the browser to run (default: Chrome for Testing 1255)
//   WAIT             seconds to wait for a chain to show what was carried (default 300)
//
// WHAT THE CHAINS MUST HAVE, checked before anything is opened (the run
// ends with one line that says which is missing, exit 2): the Bridge
// package with this page; each chain's producers' endorsement for the
// other; and SIGN-UP OPEN on both (the node's sign-up service says
// `"open": true` and offers a provider at https://x-signup.<host>/status,
// as tools/page-load/boot-chain.sh leaves a chain: the development
// provider, a sponsor account, and that sponsor named to `genesis`).
// Without it nobody can make an account from a browser, and every step
// after it would fail for a reason that looks like the page's.
//
// WHAT IS A STATED LIMIT, NOT A FAILURE: before the transfer is carried,
// B opens the page by the link and presses Receive. A page cannot yet ask
// the person to allow the other chain's hosts, so the relay app answers
// that no provider is entered, or that a host is not allowed. The script
// asserts that the page SHOWS that sentence and what to do, and counts the
// step as passed with "(the stated limit)".
//
// The page's load is measured (navigation start to the sections drawn)
// and held against 2 s.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { carryOn } from "../../../Supervisor/ui/e2e/signup-steps.mjs";
import { heldFor } from "../../../Tokens/ui/e2e/groups.mjs";
import { giftIsOwn } from "../../../Tokens/ui/e2e/welcome.mjs";

const need = (name, what) => {
    const value = process.env[name];
    if (!value) {
        console.error(`cannot run: set ${name} to ${what}`);
        process.exit(2);
    }
    return value;
};
const [portA, portB] = [process.argv[2], process.argv[3]];
if (!/^\d+$/.test(portA ?? "") || !/^\d+$/.test(portB ?? "") || portA === portB) {
    console.error("usage: bridge.mjs <port of chain A> <port of chain B> [nameA] [nameB]  (two different chains; there are no defaults)");
    process.exit(2);
}
const rootA = `${need("HOST_A", "chain A's root host, without the port")}:${portA}`;
const rootB = `${need("HOST_B", "chain B's root host, without the port")}:${portB}`;
const CARRY = need("CARRY", "the carrier program (packages/user/Relay/carrier's `carry`)");
if (!fs.existsSync(CARRY)) {
    console.error(`cannot run: there is no carrier program at ${CARRY}`);
    process.exit(2);
}
const CARRY_AS = { A: need("CARRY_AS_A", "the account on chain A the carrier posts as"), B: need("CARRY_AS_B", "the account on chain B the carrier posts as") };

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium, request } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const NAME = { A: process.argv[4] ?? `bra${rand()}`, B: process.argv[5] ?? `brb${rand()}` };
const ROOT = { A: rootA, B: rootB };
const APP = { A: `https://bridge.${rootA}`, B: `https://bridge.${rootB}` };
const PSI_A = Number(process.env.PSI_A ?? "1");
const TOKEN = process.env.TOKEN ?? String(PSI_A);
const AMOUNT = process.env.AMOUNT ?? "10";
const BACK = process.env.BACK ?? "4";
const WAIT = Number(process.env.WAIT ?? "300") * 1000;
// THE TRANSFER B RECEIVES, WHILE THE PAGE'S OWN SEND IS NOT SIGNED (step 2s): made with the psibase program.
const SEND_AS = process.env.SEND_AS ?? "";
const SEND_TOKEN = Number(process.env.SEND_TOKEN ?? "2");
const SEND_UNITS = Number(process.env.SEND_UNITS ?? "1000");
const PSIBASE = process.env.PSIBASE ?? "";
const DIR_A = process.env.DIR_A ?? "";
const HOST_A = process.env.HOST_A;
const TARGET_MS = 2000;
const DESK = { width: 1280, height: 1000 };
const PHONE = { width: 390, height: 844 };
const shots = process.env.SHOTS ?? "/tmp/bridge/page-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });
// Requests made from here and not from a page. Node does not know the
// developer CA the browser trusts, so the certificate is not checked.
const api = await request.newContext({ ignoreHTTPSErrors: true });

/** A public query of a service of a chain: its `data`. */
const ask = async (root, service, query) => {
    const r = await api.post(`https://${service}.${root}/graphql`, { headers: { "Content-Type": "application/graphql" }, data: `query { ${query} }`, maxRedirects: 0 });
    const answer = JSON.parse(await r.text());
    if (answer.errors) throw new Error(`${service} on ${root}: ${JSON.stringify(answer.errors).slice(0, 200)}`);
    return answer.data;
};

/**
 * THE CARRIER PROGRAM, as live/demo.sh's `carried` uses it: a transfer is
 * provable only from the checkpoint after its block, so one pass right
 * after the send often finds nothing to carry yet. The carrier is run
 * `--from-seq <the transfer's number> --once` AGAIN until relay on the
 * receiving chain says that number is processed (on the channel its
 * producers endorse for the sending chain), up to WAIT. Its last lines,
 * on success; on failure they are in what is thrown. (An older message
 * that the receiving chain refuses every time is not this one's failure.)
 */
const carry = async (from, to, link) => {
    const seq = new URLSearchParams(link.split("?")[1] ?? "").get("n");
    if (seq === null || !/^[0-9]+$/.test(seq)) throw new Error(`no transfer's number to carry: the link is ${link || "not known"}`);
    const ids = { A: idA, B: idB };
    const channel = (await ask(ROOT[to], "relay", `endorsed(chain: "${ids[from]}")`)).endorsed;
    if (!channel) throw new Error(`chain ${to}'s producers endorse no channel for chain ${from}`);
    const received = async () => (await ask(ROOT[to], "relay", `processed(channel: "${channel}", seq: "${seq}") { processed voided }`).catch(() => null))?.processed?.processed === true;
    const args = [`https://${ROOT[from]}/`, `https://${ROOT[to]}/`, "--as", CARRY_AS[to], "--from-seq", seq, "--once"];
    if (process.env.CARRY_SIGN) args.push("--sign", process.env.CARRY_SIGN);
    const env = { ...process.env, ...(process.env.CA ? { RELAY_CARRIER_CA: process.env.CA } : {}) };
    let last = "the carrier was not run";
    let passes = 0;
    for (const end = Date.now() + WAIT; ; ) {
        if (await received()) return `transfer ${seq} received on chain ${to} after ${passes} pass(es) of the carrier: ${last}`;
        if (Date.now() > end) throw new Error(`relay on chain ${to} does not show transfer ${seq} as received after ${passes} pass(es) of the carrier in ${WAIT / 1000} s; its last lines: ${last}`);
        try {
            last = execFileSync(CARRY, args, { encoding: "utf8", env, stdio: ["ignore", "pipe", "pipe"], timeout: 120000 }).trim().split("\n").slice(-3).join(" | ");
        } catch (e) {
            last = `the carrier failed: ${String(e.stderr || e.stdout || e.message).trim().split("\n").slice(-3).join(" | ")}`;
        }
        passes++;
        if (!(await received())) await new Promise((done) => setTimeout(done, 2000));
    }
};

// ---------------------------------------------------------------------
// People

const problems = [];
const noteProblem = (who, text) => problems.push(`[${who}] ${text}`);

const AUTHENTICATOR = { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true };

/** This script's ears on a page of a person (the page they start in, and the vault's window they go on in after a sign-up). */
const listen = (p, page) => {
    const label = p.label;
    page.on("console", (m) => {
        const text = m.text();
        p.log.push(`console.${m.type()} ${text.slice(0, 300)}`);
        // (With the address it is about: "Failed to load resource" names none itself.)
        if (m.type() === "error") noteProblem(label, `console.error ${text.slice(0, 300)}${m.location()?.url ? ` @ ${m.location().url.slice(0, 160)}` : ""}`);
    });
    page.on("pageerror", (e) => noteProblem(label, `pageerror ${e.message.slice(0, 300)}`));
    page.on("response", (r) => {
        if (r.status() >= 400) noteProblem(label, `http ${r.status()} ${r.request().method()} ${r.url().slice(0, 160)}`);
    });
};

const person = async (label) => {
    const context = await browser.newContext({ viewport: DESK, colorScheme: "dark" });
    await context.grantPermissions(["clipboard-read", "clipboard-write"]).catch(() => {});
    const p = { context, label, log: [], root: ROOT[label], app: APP[label], name: NAME[label] };
    const page = await context.newPage();
    p.page = page;
    listen(p, page);
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", { options: AUTHENTICATOR });
    p.cdp = cdp;
    p.authenticatorId = authenticatorId;
    return p;
};

/**
 * Another tab of a person's browser: it has the person's passkeys too (a virtual authenticator is a tab's): those of
 * the window their account was made in, and those of the window their account on the other chain was made in
 * (`p.there`, after `signUpThere`). The tab's device.
 */
const equip = async (p, tab) => {
    const session = await p.context.newCDPSession(tab);
    await session.send("WebAuthn.enable");
    const added = await session.send("WebAuthn.addVirtualAuthenticator", { options: AUTHENTICATOR });
    for (const from of [p, p.there].filter(Boolean)) {
        const { credentials } = await from.cdp.send("WebAuthn.getCredentials", { authenticatorId: from.authenticatorId }).catch(() => ({ credentials: [] }));
        for (const credential of credentials) await session.send("WebAuthn.addCredential", { authenticatorId: added.authenticatorId, credential }).catch(() => {});
    }
    return { cdp: session, authenticatorId: added.authenticatorId };
};

// ---------------------------------------------------------------------
// Steps

let shotNo = 0;
const snap = async (p, name) => {
    await p.page.waitForTimeout(400);
    const file = `${shots}/${String(++shotNo).padStart(2, "0")}-${p.label}-${name}.png`;
    await p.page.screenshot({ path: file, fullPage: true });
    return file;
};

const results = [];
/** ONLY=0,1a,…: the steps to run (the others are said to be skipped); for working on some of them. */
const ONLY = process.env.ONLY ? new Set(process.env.ONLY.split(",")) : null;
const step = async (id, label, p, fn) => {
    if (ONLY && !ONLY.has(id)) {
        console.log(`SKIP ${id}`);
        return true;
    }
    try {
        const out = await fn(p?.page);
        results.push({ id, label, ok: true, out });
        console.log(`PASS ${id} ${label}${out ? " — " + out : ""}`);
        return true;
    } catch (e) {
        const msg = e.message.split("\n")[0];
        results.push({ id, label, ok: false, out: msg });
        console.log(`FAIL ${id} ${label} — ${msg}`);
        if (p) {
            const file = `${shots}/fail-${id}-${p.label}.png`;
            await p.page.screenshot({ path: file, fullPage: true }).catch(() => {});
            console.log(`     at ${p.page.url()}  (${file})`);
            const text = await p.page.locator("body").innerText().catch(() => "");
            console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 2400));
            for (const l of [...new Set(p.log)].slice(-Number(process.env.LOG_LINES ?? 8))) console.log("     " + l);
        }
        return false;
    }
};

const T = 30000;
const flat = async (locator) => (await locator.innerText()).replace(/\s+/g, " ").trim();
const onBridge = (p) => new URL(p.page.url()).host === `bridge.${p.root}`;
/** A part of the page, by its test id. */
const part = (page, id) => page.locator(`main [data-testid="${id}"]`);
/** The page has drawn what the plugin answered. */
const drawn = (page, timeout = 60000) => page.locator('main[data-testid="bridge"][data-loaded="true"]').waitFor({ timeout });
/**
 * The same, FOR THE PERSON SIGNED IN: their name is in the header and
 * their own sections are there. A page that drew itself signed out is not
 * what a step about a person's transfers looks at.
 */
const drawnFor = async (p, timeout = 60000) => {
    await drawn(p.page, timeout);
    const who = p.page.locator('[data-testid="whoami"]');
    await who.waitFor({ timeout: 15000 }).catch(() => {
        throw new Error(`nobody is signed in on ${p.label}'s page (it shows no account's name)`);
    });
    if ((await flat(who)) !== p.name) throw new Error(`${await flat(who)} is signed in on ${p.label}'s page, not ${p.name}`);
    await part(p.page, "received").waitFor({ timeout: 15000 });
};

/**
 * Answers what the sign-in framework puts in the way of a call that needs
 * the person's permission (which account an app is to see, trusting an
 * app), wherever it is shown: on its own page, or in a frame.
 */
const answerPrompts = async (p, page = p.page) => {
    for (const frame of page.frames()) {
        for (const name of [/^Continue as /, /^Trust .* app$/, /^Allow$/]) {
            const button = frame.getByRole("button", { name }).first();
            if (await button.isVisible().catch(() => false)) {
                await button.click().catch(() => {});
                return true;
            }
        }
    }
    return false;
};

/** Waits for `done()` to be true, answering prompts meanwhile. */
const until = async (p, what, done, timeout = 90000) => {
    const end = Date.now() + timeout;
    for (;;) {
        if (await done().catch(() => false)) return;
        if (Date.now() > end) throw new Error(`${what} (after ${Math.round(timeout / 1000)} s)`);
        await answerPrompts(p);
        await p.page.waitForTimeout(300);
    }
};

/**
 * Signs a person up from the bridge's page: its "Sign in" leads to the
 * network's sign-in page, and "Create an account" there to the sign-up
 * service, its provider, the invite's own page, where the name is chosen,
 * the vault's window, where the passkey is made, Home, and back to the
 * bridge's page (Supervisor/ui/e2e/signup-steps.mjs; every new account
 * enters by an invite, gofractally/psibase#2532).
 *
 * THE PERSON'S PAGE IS THE VAULT'S WINDOW FROM THEN ON (`p.page`), and the
 * passkey is on that window's device (`p.cdp`, `p.authenticatorId`). For a
 * person given as `over(…)` (their account on the other chain) those are
 * the copy's: the person's own page stays the one they had.
 */
const signUp = async (p) => {
    const page = p.page;
    await page.goto(`${p.app}/send`);
    await drawn(page);
    await part(page, "sign-in").click();
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    await page.waitForSelector("#start-providers button", { timeout: 60000 });
    await page.click("#start-providers button >> nth=0");
    const visitor = { context: p.context, page, cdp: p.cdp, authenticatorId: p.authenticatorId, log: [], visited: [], hasPrf: true, handle: p.name };
    await carryOn(visitor, p.name, { host: `bridge.${p.root}` });
    if (visitor.page !== page) {
        p.page = visitor.page;
        p.cdp = visitor.cdp;
        p.authenticatorId = visitor.authenticatorId;
        listen(p, p.page);
    }
    // (On a network that lets a visitor see an app's page, the bridge's page comes back as a visitor's: its own
    // "Sign in" is pressed, once, and the sign-in page's "Continue as …" is answered by `until`.)
    const whoami = p.page.locator('[data-testid="whoami"]');
    let pressed = false;
    await until(
        p,
        `the bridge's page did not come back with ${p.name} signed in`,
        async () => {
            if (!onBridge(p)) return false;
            if (await whoami.isVisible()) return true;
            const signIn = part(p.page, "sign-in").first();
            if (!pressed && (await signIn.isVisible())) {
                pressed = true;
                await signIn.click();
            }
            return false;
        },
        90000,
    );
    const who = await flat(whoami);
    if (who !== p.name) throw new Error(`the page says ${who} is signed in, not ${p.name}`);
};

/**
 * Navigation start to the sections drawn WITH THE PERSON SIGNED IN (their
 * name in the header and their own sections there), on a load of the page
 * as it is. Signed out, the page draws less and sooner: that is not the
 * load a person waits for, and it fails the step.
 */
const measureLoad = async (p) => {
    const page = p.page;
    await page.goto(`${p.app}/send`, { waitUntil: "commit" });
    await page.locator('[data-testid="whoami"]').waitFor({ timeout: 60000 }).catch(() => {
        throw new Error(`nobody is signed in on ${p.label}'s page: the load of a signed-in page cannot be measured`);
    });
    await page.locator('main[data-testid="bridge"][data-loaded="true"] [data-testid="received"]').waitFor({ timeout: 60000 });
    return page.evaluate(() => Math.round(performance.now()));
};

/**
 * What the bridge's plugin itself answers a call, asked from the page (a
 * second client of the same plugin): for a step that failed, to say why.
 */
const askPlugin = (p, method, args = {}) =>
    p.page
        .evaluate(
            async ([m, a]) => {
                const lib = await import("/common/common-lib.js");
                const plugin = lib.clientPlugin();
                await new Promise((done) => {
                    const stop = plugin.onState((state) => state.status !== "starting" && (stop?.(), done()));
                    setTimeout(done, 15000);
                });
                try {
                    return `answered ${JSON.stringify(await plugin.call(m, a)).slice(0, 600)}`;
                } catch (e) {
                    return `failed: ${e?.message ?? e} (source ${e?.source ?? "?"}, code ${e?.code ?? "-"})`;
                }
            },
            [method, args],
        )
        .catch((e) => `could not be asked: ${e.message.split("\n")[0]}`);

/** The sentence said after a press, under `within`: its words, and whether it is a refusal. */
const said = async (within, timeout = 120000) => {
    const note = within.locator('[data-testid="note"]').first();
    await note.waitFor({ timeout });
    return { text: await flat(note.locator("p").first()), bad: (await note.getAttribute("data-bad")) === "true" };
};

/**
 * THE WALLET'S OWN SENTENCE where it has to ask the person, as the
 * bridge's page shows it. BOTH WORDINGS are taken: the wallet's
 * "<app> asks to …: that is yours to decide, in tokens", and its newer
 * "Wallet needs your OK: @<app> wants to …."
 */
const WALLET_ASKS = {
    holdOrMove: /^(bridge asks to (have you hold|move) .+: that is yours to decide, in tokens|Wallet needs your OK: @bridge wants to (have you hold|move) .+\.)$/,
    read: /^(bridge asks to read, on this device: your balances; which tokens you have accepted or rejected: that is yours to decide, in tokens|Wallet needs your OK: @bridge wants to read, on this device: your balances; .+)$/,
    move: /^(bridge asks to move [\d.,]+ .+: that is yours to decide, in tokens|Wallet needs your OK: @bridge wants to move [\d.,]+ .+\.)$/,
};

/**
 * THE WALLET NEEDS THE PERSON (the project's "Asking another app for
 * something", steps 3 to 6), as a person goes through it: under `within`
 * the page shows the wallet's own sentence and ONE button, "Decide in your
 * wallet"; pressed, THE SAME TAB goes to the wallet's approval page with
 * the request's id and the account and nothing else; that page says who
 * asks and what, from the wallet's own record; the person approves. What
 * the bridge's page said, what the wallet asked, and its button.
 * (A person who has not been on the wallet's host yet meets "Continue as
 * …" first: answered.) Where the wallet sends the person afterwards is the
 * caller's to check: a send's request returns by itself, a read grant's
 * does not.
 */
const decideInWallet = async (p, within, sentence, typed = true) => {
    const page = p.page;
    const note = await said(within);
    if (note.bad || !sentence.test(note.text)) throw new Error(`where the wallet has to ask, the page says: ${note.text}`);
    const box = within.locator('[data-testid="needs-you"]');
    const next = await flat(box.locator("p").first());
    // (A send's form was typed and is kept; a take or a read grant has nothing typed.)
    if (next !== `You are taken to your wallet to decide, and brought back here.${typed ? " What you entered is kept." : ""}`) throw new Error(`what happens next is said as: ${next}`);
    const button = within.locator('[data-testid="decide-in-wallet"]');
    if ((await button.count()) !== 1 || (await flat(button)) !== "Decide in your wallet") throw new Error(`the way to the wallet is ${await button.count()} button(s): ${(await button.allInnerTexts()).join(" | ")}`);
    const shotAsked = await snap(p, "wallet-needs-you");
    const tabs = p.context.pages().length;
    await button.click();
    // THE SAME TAB: no other is opened.
    const approve = page.locator("#approve");
    const end = Date.now() + 120000;
    while (!((await page.locator("#decide").isVisible().catch(() => false)) && (await approve.isVisible().catch(() => false)))) {
        if (Date.now() > end) throw new Error(`the wallet's approval page did not show its question; at ${page.url()}: ${(await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300)}`);
        for (const frame of page.frames()) {
            // (A person who was never on the wallet's host is asked which account it is to be open as.)
            for (const name of [/^Continue as /, /^Trust .* app$/, /^Choose the account$/]) {
                const b = frame.getByRole("button", { name }).first();
                if (await b.isVisible().catch(() => false)) await b.click().catch(() => {});
            }
        }
        await page.waitForTimeout(300);
    }
    if (p.context.pages().length !== tabs) throw new Error("another tab was opened: the wallet is gone to in this one");
    const at = new URL(page.url());
    if (at.host !== `tokens.${p.root}` || at.pathname !== "/approve.html") throw new Error(`the button went to ${page.url()}`);
    const carried = Object.fromEntries(at.searchParams);
    if (!carried.request || carried.user !== p.name || Object.keys(carried).length !== 2) throw new Error(`the address carries ${JSON.stringify(carried)}: it is the request's id and the account, and nothing else`);
    const question = await flat(page.locator("#decide"));
    const allow = await flat(approve);
    const shot = await snap(p, "wallet-asks");
    return { note: note.text, question, allow, approve, shots: `${shotAsked}; ${shot}` };
};

/** The same person on the other chain: the same browser, that chain's pages. */
const over = (p, label) => ({ ...p, root: ROOT[label], app: APP[label] });

/**
 * The person's account ON THE OTHER CHAIN, made in a tab of its own of the same browser: a sign-up ends in the
 * vault's window and closes the page it began in (the invite's), and the person's own page is to stay. The window
 * that sign-up ends in stays open, signed in on that chain (`p.there`): the passkey made there is that window's.
 */
const signUpThere = async (p, label) => {
    const there = over(p, label);
    there.page = await p.context.newPage();
    listen(p, there.page);
    Object.assign(there, await equip(p, there.page));
    await signUp(there);
    p.there = { page: there.page, cdp: there.cdp, authenticatorId: there.authenticatorId };
};

/**
 * THE OTHER CHAIN'S WINDOW of a person's browser: opened by `press` (and
 * only by a press), or the one already open, brought forward by it.
 */
const checkWindow = async (p, to, press) => {
    if (p.check && !p.check.isClosed()) {
        // (The window is a named one: the press brings the same one forward. Should the browser open another
        // instead, that one is the window from then on, and it is said.)
        const [other] = await Promise.all([p.context.waitForEvent("page", { timeout: 4000 }).catch(() => null), press()]);
        if (other && other !== p.check) {
            console.log("     (the press opened ANOTHER window instead of bringing the first forward)");
            await p.check.close().catch(() => {});
            await equip(p, other);
            p.check = other;
        }
    } else {
        const [tab] = await Promise.all([p.context.waitForEvent("page", { timeout: 30000 }), press()]).catch(() => {
            throw new Error("the press opened no window");
        });
        tab.on("console", (m) => {
            p.log.push(`window console.${m.type()} ${m.text().slice(0, 300)}`);
            if (m.type() === "error") noteProblem(p.label, `window console.error ${m.text().slice(0, 300)}`);
        });
        tab.on("pageerror", (e) => noteProblem(p.label, `window pageerror ${e.message.slice(0, 300)}`));
        await equip(p, tab);
        p.check = tab;
    }
    await p.check.waitForURL(`${APP[to]}/check.html`, { timeout: 30000 }).catch(() => {
        throw new Error(`the window is at ${p.check.url()}, not at the check page of chain ${to}'s bridge`);
    });
    return p.check;
};
/** Waits for `done()` in the other chain's window, answering what the sign-in framework asks there. */
const untilThere = async (p, what, done, timeout = 90000) => {
    const end = Date.now() + timeout;
    for (;;) {
        if (await done().catch(() => false)) return;
        if (Date.now() > end) throw new Error(`${what} (after ${Math.round(timeout / 1000)} s); the window shows: ${(await flat(p.check.locator("main, body").first()).catch(() => "nothing")).slice(0, 400)}`);
        await answerPrompts(p, p.check);
        await p.check.waitForTimeout(300);
    }
};
const windowShot = async (p, name) => {
    const file = `${shots}/${String(++shotNo).padStart(2, "0")}-${p.label}-window-${name}.png`;
    await p.check.screenshot({ path: file, fullPage: true });
    return file;
};

/**
 * WHERE A TRANSFER GOES, as a person goes through it (LANDING-FLOW.md):
 * the form is filled but for who receives it; `receiver` at chain `to`'s
 * provider is entered and Send pressed. NOTHING OPENS: the page shows the
 * provider large, and that this device has not sent there before (or the
 * chain it was used for). The person presses "Validate address": the
 * other chain's bridge's check window opens, shows who asks and what, and
 * answers (a site it has not answered before, only on a press). Back on
 * the sending page: for a provider not used before the chain it named is
 * shown and "Send to it" pressed. What each page showed.
 * `without`: the person has no account on chain `to`: its window offers
 * "Sign in" and "Answer without an account", and answers on that press.
 */
const checkAndSend = async (p, to, receiver, { without = false } = {}) => {
    const page = p.page;
    const send = part(page, "send");
    const provider = ROOT[to];
    await send.locator('[data-testid="send-to"]').fill(`${receiver}@${provider}`);
    const tabs = p.context.pages().length;
    const where = part(page, "where");
    // A NETWORK SENT TO BEFORE is offered under the field: for it the Send press itself opens its window and asks.
    const before = (await send.locator(`[data-testid="used-provider"][data-provider="${provider}"]`).count()) > 0;
    let tab;
    let first = "";
    let kept = "";
    let shotWhere = "";
    if (before) {
        tab = await checkWindow(p, to, () => send.locator('[data-testid="send-button"]').click());
        await where.waitFor({ timeout: 60000 });
        if (await where.locator('[data-testid="where-first"]').count()) throw new Error("a network sent to before is shown the first-time warning");
        if (await part(page, "check-button").count()) throw new Error("a network sent to before asks for a second press before its window is asked");
        kept = await flat(where.locator('[data-testid="where-chain"]'));
        shotWhere = await snap(p, "where-it-goes");
    } else {
        await send.locator('[data-testid="send-button"]').click();
        await where.waitFor({ timeout: 60000 }).catch(async () => {
            throw new Error(`Send pressed, the page does not show where it goes; it says: ${(await said(send, 1000).catch(() => ({ text: "nothing" }))).text}`);
        });
        if (p.context.pages().length !== tabs) throw new Error("a window was opened before the person pressed for one");
        const size = await where.locator('[data-testid="where-provider"]').evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
        if (!(size >= 22)) throw new Error(`the network's name is ${size} px: it is to be read first`);
        first = await flat(where.locator('[data-testid="where-first"]'));
        if (first !== `You have not sent to ${provider} before. Check the name: anyone can run a network with a name close to one you know.`) throw new Error(`the first-time warning reads: ${first}`);
        shotWhere = await snap(p, "where-it-goes");
        const button = part(page, "check-button");
        if ((await flat(button)) !== "Continue") throw new Error(`the button reads: ${await flat(button)}`);
        // (What the press does is under a closed "What happens next": opened, as a person who wants to read it does.)
        await where.locator('[data-testid="where-more"] summary').click();
        const need = await flat(where.locator('[data-testid="need-account"]'));
        if (need !== `To finish the transfer there you need an account on ${provider}.`) throw new Error(`the second step says: ${need}`);
        if (!(await flat(where.locator('[data-testid="no-account"]'))).startsWith(`No account on ${provider}? You can still send`)) throw new Error("the second step does not say what a person without an account there can do");
        tab = await checkWindow(p, to, () => button.click());
    }
    const large = await flat(where.locator('[data-testid="where-provider"]'));
    if (large !== provider) throw new Error(`where it goes is shown as ${large}, not ${provider}`);
    // WHAT IS SENT is said over it: the token by its own label, as the plugin read what was typed or chosen (never the typed text; a number is never shown for a token that has a label).
    const sending = await flat(where.locator('[data-testid="where-what"]'));
    if (!new RegExp(`^You are sending [\\d.,]+ (?![0-9#])\\S+ to ${receiver}\\.$`).test(sending)) throw new Error(`what is about to be sent is said as: ${sending}`);
    // IN THE OTHER CHAIN'S WINDOW: who asks, what, and from where.
    const what = tab.locator('[data-testid="check-what"]');
    await untilThere(p, "the other chain's window does not show what is asked", async () => (await what.isVisible()) && (await flat(what)).startsWith("Can "));
    const site = await flat(tab.locator('[data-testid="check-site"]'));
    if (site !== `bridge.${p.root}`) throw new Error(`the window says ${site} asks, not bridge.${p.root}`);
    const asks = await flat(what);
    if (!new RegExp(`^Can ${p.name} send [\\d.,]+ .+ to ${receiver} here\\?$`).test(asks)) throw new Error(`the window asks: ${asks}`);
    const from = await flat(tab.locator('[data-testid="check-from"]'));
    // ONE PLAIN LINE: the name that network confirmed here (or that none is confirmed yet); never an id.
    if (!/^From [a-z0-9][a-z0-9.:-]*( \(.*\))?(, whose name is not confirmed here yet)?$|^From a network whose name is not confirmed here yet$/.test(from) || from.includes(({ A: idA, B: idB })[p.label].slice(0, 8))) throw new Error(`where it would come from reads: ${from}`);
    // (And the question names the token as its home network calls it, also before it has a form here.)
    if (/send [\d.,]+ token to /.test(await flat(what))) throw new Error(`the question does not name the token: ${await flat(what)}`);
    const said_ = tab.locator('[data-testid="check-answer"]');
    const press = tab.locator('[data-testid="check-answer-it"]');
    const noAccount = tab.locator('[data-testid="check-without"]');
    const answered = async () => (await said_.isVisible()) && /^(Yes|No): /.test(await flat(said_));
    await untilThere(p, "the window neither answers nor offers to", async () => (await press.isVisible()) || (await noAccount.isVisible()) || (await answered()));
    let pressed = "";
    if (without) {
        // NOBODY IS SIGNED IN THERE: sign in, or answer without an account. Until a press the sending page waits.
        if (!(await noAccount.isVisible()) || !(await tab.locator('[data-testid="check-sign-in"]').isVisible())) throw new Error(`without an account the window offers: ${(await tab.locator("button:visible").allInnerTexts()).join(" | ")}`);
        const who = await flat(tab.locator('[data-testid="check-who"]'));
        if (who !== "Not signed in") throw new Error(`the window says of who is there: ${who}`);
        pressed = `${await flat(said_)} ${await flat(tab.locator('[data-testid="check-first"]'))}`;
        if (pressed !== "Sign in here to answer: the answer is given as you, on this network. No account here? It can still be answered, and the tokens can still be sent.") throw new Error(`without an account the window says: ${pressed}`);
        if ((await flat(noAccount)) !== "Answer without an account") throw new Error(`the button reads: ${await flat(noAccount)}`);
        if ((await where.getAttribute("data-stage")) !== "asking") throw new Error("the sending page went on before the window answered");
        await windowShot(p, "asked-no-account");
        await noAccount.click();
        await untilThere(p, "pressed, the window did not answer", answered);
    } else if (await noAccount.isVisible()) {
        throw new Error(`nobody is signed in on chain ${to} in the window: ${p.name} has an account there and signed in on its bridge's page`);
    } else if (await press.isVisible()) {
        // A SITE NOT ANSWERED BEFORE is answered only on a press: until then the sending page waits.
        pressed = await flat(tab.locator('[data-testid="check-first"]'));
        if (pressed !== `You have not answered this site before. It learns from the answer whether that account can receive this here. It uses a little of ${p.name}'s resources here.`) throw new Error(`before the first answer the window says: ${pressed}`);
        if ((await where.getAttribute("data-stage")) !== "asking") throw new Error("the sending page went on before the window answered");
        await windowShot(p, "asked");
        await press.click();
        await untilThere(p, "pressed, the window did not answer", answered);
    }
    const answer = await flat(said_);
    const shotWindow = await windowShot(p, "answered");
    await page.bringToFront();
    const told = `window: “${site} asks: ${asks}” ${from}${pressed ? " (answered on a press)" : " (answered at once: a site answered before)"} → “${answer}”`;
    if (answer.startsWith("No: ")) {
        const note = await said(send, 30000);
        return { ok: false, answer, note: note.text, told, shots: `${shotWhere}; ${shotWindow}` };
    }
    if (answer !== `Yes: ${receiver} can receive it here. Go back to bridge.${p.root} to send.${without ? " Once sent, it arrives when someone with an account here opens it." : ""}`) throw new Error(`the window answered: ${answer}`);
    let named = "";
    if (first) {
        // NOT USED BEFORE: the chain the window named is shown, and sending is one more press.
        await page.locator('main [data-testid="where"][data-stage="named"]').waitFor({ timeout: 30000 }).catch(() => {
            throw new Error("after yes from a provider not used before, the page does not show the chain it named");
        });
        named = await flat(where.locator('[data-testid="where-chain"]'));
        if (!named.startsWith(`${provider} can take it. This is the network you are sending to:`)) throw new Error(`the chain it named is shown as: ${named}`);
        if (named.includes(({ A: idA, B: idB })[to].slice(0, 8))) throw new Error(`the chain is shown by its id: ${named}`);
        const shot = await snap(p, "chain-named");
        await part(page, "send-to-it").click();
        return { ok: true, answer, told, named, shots: `${shotWhere}; ${shotWindow}; ${shot}` };
    }
    return { ok: true, answer, told, named: kept, shots: `${shotWhere}; ${shotWindow}` };
};

/**
 * TAKE INTO THE BALANCE, as a person goes through it: one press; where the
 * wallet has to ask (to hold a token not held yet: once per token; to
 * bring it home out of what the bridge holds: each time), the page shows
 * the wallet's sentence and "Decide in your wallet", the person approves
 * on the wallet's page and is returned, and the page takes again by
 * itself. What the page said at the end, and what the wallet asked.
 */
const takeIntoBalance = async (p) => {
    const page = p.page;
    const received = () => part(page, "received");
    await part(page, "take").first().click();
    const questions = [];
    for (let round = 0; round < 3; round++) {
        let note;
        await until(p, "the press was not answered", async () => ((note = await said(received(), 2000).catch(() => null)), !!note), 180000);
        if (!(await received().locator('[data-testid="needs-you"]').count())) return { note, questions };
        const asked = await decideInWallet(p, received(), WALLET_ASKS.holdOrMove, false);
        questions.push(`“${asked.question.slice(0, 330)}” [${asked.allow}]`);
        await asked.approve.click();
        await until(p, "the wallet did not return the person to the bridge's page", async () => onBridge(p), 60000);
        await drawnFor(p);
        if (new URL(page.url()).search !== "") await page.waitForFunction(() => window.location.search === "", null, { timeout: 30000 });
    }
    throw new Error(`the wallet asked more than twice: ${questions.join(" ; ")}`);
};

/** Opens "More" (a transfer by its link, the other networks, what is held), if it is closed. */
const openMore = async (page) => {
    const more = page.locator('main [data-testid="more"]');
    await more.waitFor({ timeout: T });
    if (!(await more.evaluate((el) => el.open))) await more.locator(":scope > summary").click();
};

/** The row of "On its way" that carries a link. */
const sentRow = (page, link) => page.locator('main [data-testid="sent-row"]', { has: page.locator('[data-testid="link"]', { hasText: link }) }).first();

/** The link shown after a send: read from the page, and copied by its button. */
const linkAfterSend = async (p) => {
    const receipt = part(p.page, "send-receipt");
    await until(p, "the page did not show the link of the transfer sent", () => receipt.isVisible(), 180000);
    // (With the plugin's own account of the send, under "Details".)
    if (!(await receipt.evaluate((el) => el.open))) await receipt.locator("summary").click();
    const link = await flat(receipt.locator('[data-testid="link"]'));
    if (!/^\/receive\?from=[0-9a-f]{64}&n=\d+&body=[A-Za-z0-9_-]+$/.test(link)) throw new Error(`the link shown is not a transfer's link: ${link.slice(0, 120)}`);
    await receipt.locator('[data-testid="copy-link"]').click();
    const copied = await p.page.evaluate(() => navigator.clipboard.readText()).catch(() => "");
    // AS IT IS: no host is put before the path.
    if (copied && copied !== link) throw new Error(`“Copy link” copied something else than the link shown: ${copied.slice(0, 120)}`);
    return link;
};

/** The deposit rows of "Received, not yet in your balance": what each says. */
const deposits = async (page) => {
    const rows = part(page, "deposit");
    const out = [];
    for (let i = 0; i < (await rows.count()); i++) out.push(await flat(rows.nth(i).locator("p").first()));
    return out;
};

/** Reads the page again until "Received, not yet in your balance" has a row; what it says. */
const arrives = async (p) => {
    const end = Date.now() + WAIT;
    for (;;) {
        await p.page.goto(`${p.app}/send`);
        await drawnFor(p);
        const rows = await deposits(p.page);
        if (rows.length) return rows;
        if (Date.now() > end) throw new Error(`nothing arrived for ${p.name} within ${WAIT / 1000} s`);
        await p.page.waitForTimeout(3000);
    }
};

/** Each section, alone, at the desk's width and at a phone's. */
const sections = async (p, tag) => {
    const files = [];
    await openMore(p.page);
    for (const [name, view] of [["desk", DESK], ["phone", PHONE]]) {
        await p.page.setViewportSize(view);
        await p.page.waitForTimeout(300);
        for (const id of ["received", "waiting", "send", "sent", "chains", "wrapped", "locked"]) {
            const el = part(p.page, id);
            if (!(await el.count())) continue;
            const file = `${shots}/${String(++shotNo).padStart(2, "0")}-${p.label}-${tag}-${id}-${name}.png`;
            await el.first().screenshot({ path: file });
            files.push(file);
        }
        // Nothing is wider than the screen: no button is lost off its edge.
        const over = await p.page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
        if (over > 1) throw new Error(`at ${view.width} px the page is ${over} px wider than the screen`);
        const cut = await p.page.evaluate(() =>
            Array.from(document.querySelectorAll("main button"))
                .filter((b) => b.getBoundingClientRect().width > 0)
                .filter((b) => b.getBoundingClientRect().right > window.innerWidth + 1 || b.getBoundingClientRect().left < -1)
                .map((b) => b.textContent.trim()),
        );
        if (cut.length) throw new Error(`at ${view.width} px these buttons are off the screen: ${cut.join(", ")}`);
    }
    await p.page.setViewportSize(DESK);
    return `${files.length} screenshots (${tag})`;
};

// ---------------------------------------------------------------------

/**
 * A TRANSFER MADE WITHOUT A BROWSER: SEND_AS on chain A sends NAME.B SEND_UNITS of SEND_TOKEN through the bridge,
 * with the psibase program. Its number and its link, as the plugin writes one.
 */
const sendWithoutBrowser = async () => {
    if (!SEND_AS || !PSIBASE || !DIR_A) throw new Error("nothing sends: name SEND_AS (an account on chain A that posts without a key and holds SEND_TOKEN), PSIBASE (the psibase program) and DIR_A (chain A's directory, with its socket)");
    const query = (service, text) => ask(rootA, service, text);
    const seq = Number((await query("relay", `sent(toChain: "${idB}")`)).sent ?? 0);
    const own = { trustee: SEND_AS, beneficiary: SEND_AS, kind: 0, tag: "0" };
    const held = { trustee: "bridge", beneficiary: SEND_AS, kind: 16, tag: "0" };
    const actions = [
        { sender: SEND_AS, service: "tokens", method: "transfer", data: { token_id: SEND_TOKEN, from: own, to: held, amount: { value: SEND_UNITS }, memo: "to send to chain B", data: "", flags: 0, terms: 0 } },
        { sender: SEND_AS, service: "bridge", method: "send", data: { token: SEND_TOKEN, amount: { value: SEND_UNITS }, toChain: idB, receiver: NAME.B, days: 1 } },
    ];
    const out = execFileSync(PSIBASE, ["push", "-", "-a", `http://${HOST_A}/`, "--proxy", `unix:${DIR_A}/socket`], { input: JSON.stringify(actions), encoding: "utf8", stdio: ["pipe", "pipe", "pipe"], timeout: 60000 });
    let body = "";
    for (const end = Date.now() + 60000; Date.now() < end && !body; ) {
        body = (await query("bridge", `relayBody(toChain: "${idB}", seq: "${seq}")`).catch(() => null))?.relayBody ?? "";
        if (!body) await new Promise((done) => setTimeout(done, 1500));
    }
    if (!body) throw new Error(`chain A's bridge does not answer what transfer ${seq} says; the push said: ${out.trim().split("\n").slice(-2).join(" | ")}`);
    // The link, as the plugin writes it: the id, the number, and what the transfer says in the URL's own base64.
    const link = `/receive?from=${idA}&n=${seq}&body=${Buffer.from(body, "hex").toString("base64url")}`;
    return { seq, link };
};

const a = await person("A");
const b = await person("B");
/**
 * A TRANSFER'S LINK OPENS B'S PAGE: the transfer is SHOWN under “Waiting for you”, with what the link says and that
 * a link brought it, and is NOT KEPT (at the page's own address it is not in the list); opened by the link again,
 * “Keep this transfer” is pressed: it is in the list, the address is the page's own, and it is there on a reload.
 * The kept row.
 */
const linkShownThenKept = async (link) => {
    const page = b.page;
    const asked = new URLSearchParams(link.split("?")[1]);
    const waiting = () => part(page, "waiting");
    const row = page.locator(`main [data-testid="waiting-row"][data-chain="${asked.get("from")}"][data-seq="${asked.get("n")}"]`).first();
    /** The page opened by the link: the transfer shown, with the words about the link and the button that keeps it. */
    const openedByLink = async () => {
        await page.goto(`${b.app}${link}`);
        await drawnFor(b);
        await until(b, "the transfer the link names is not under “Waiting for you”", () => row.isVisible(), 60000);
        const what = await flat(row);
        if (!what.includes(`for ${NAME.B}`)) throw new Error(`the row does not say who it is for: ${what.slice(0, 200)}`);
        const note = await said(waiting(), 30000);
        if (note.bad || note.text !== "A link brought you this transfer. It is not in your list yet.") throw new Error(`of a transfer a link brought the page says: ${note.text}`);
        const keep = row.locator('[data-testid="keep-link"]');
        if ((await keep.count()) !== 1 || (await flat(keep)) !== "Keep this transfer") throw new Error(`the row offers: ${(await row.locator("button").allInnerTexts()).join(" | ") || "no button"}`);
        // Shown, not kept: it cannot be received from this row yet.
        if (await row.locator('[data-testid="receive"]').count()) throw new Error("a transfer that is only shown offers Receive");
        return keep;
    };
    /** The page at its own address: how many transfers wait in the list. */
    const listed = async () => {
        await page.goto(`${b.app}/history`);
        await drawnFor(b);
        await openMore(page).catch(() => {});
        return row.count();
    };
    await openedByLink();
    const shotShown = await snap(b, "link-shown");
    // NOT KEPT BY THE ADDRESS: the page's own address shows a list without it.
    const before = await listed();
    if (before !== 0) throw new Error("the link was opened and nothing pressed, and the list at the page's own address has the transfer: the address kept it");
    // KEPT ON THE PRESS: in the list, and the address is the page's own again.
    const keep = await openedByLink();
    await keep.click();
    await keep.waitFor({ state: "detached", timeout: 60000 });
    await until(b, "kept, the address is still the link's", async () => new URL(page.url()).search === "", 30000);
    if (!["/history", "/send", "/"].includes(new URL(page.url()).pathname)) throw new Error(`kept, the address is ${page.url()}`);
    const after = await listed();
    if (after !== 1) throw new Error("after “Keep this transfer” and a reload the transfer that was kept is not in the list");
    await until(b, "the kept transfer is not under “Waiting for you” after a reload", () => row.isVisible(), 30000);
    const what = await flat(row);
    if (!what.includes(`for ${NAME.B}`)) throw new Error(`the kept row does not say who it is for: ${what.slice(0, 200)}`);
    return { row, shotShown };
};

let idA = "";
let idB = "";
let linkAB = "";
let linkBA = "";
/** The page's own send went through (the host signed a transaction of two apps). Until it does, the transfer B receives is made without a browser. */
let sentFromPage = false;
/** B has what arrived in the balance (the page's Take went through). */
let taken = false;
let wrappedName = "";

await step("0", "each chain answers its id, and the bridge on each is the one whose page this is", null, async () => {
    idA = (await ask(rootA, "relay", "chainId")).chainId;
    idB = (await ask(rootB, "relay", "chainId")).chainId;
    if (!/^[0-9a-f]{64}$/.test(idA) || !/^[0-9a-f]{64}$/.test(idB) || idA === idB) throw new Error(`the chains' ids: ${idA} and ${idB}`);
    for (const [label, root, other] of [["A", rootA, idB], ["B", rootB, idA]]) {
        const endorsed = (await ask(root, "bridge", `endorsed(chain: "${other}")`)).endorsed;
        if (endorsed !== true) throw new Error(`chain ${label}'s producers have endorsed nothing for the other chain: the bridge sends nothing to it and receives nothing from it`);
    }
    return `A ${idA.slice(0, 8)}…, B ${idB.slice(0, 8)}…`;
});

// NOBODY CAN SIGN UP FROM A BROWSER on a chain whose node is not making
// accounts: said here, in one line, before a page is opened.
for (const [label, root] of [["A", rootA], ["B", rootB]]) {
    let status;
    try {
        status = JSON.parse(await (await api.get(`https://x-signup.${root}/status`, { maxRedirects: 0 })).text());
    } catch (e) {
        status = { error: e.message.split("\n")[0] };
    }
    if (!(status.open === true && status.providers?.length)) {
        console.error(
            `cannot run: sign-up is not open on chain ${label} (https://x-signup.${root}/status says ${JSON.stringify(status).slice(0, 160)}). ` +
                "A new person is signed up through the node's sign-up service, which invites them: it must be open, with a provider and a funded inviting account " +
                "(tools/page-load/boot-chain.sh does it, with tools/signup/open-signup.sh).",
        );
        await browser.close();
        process.exit(2);
    }
}

await step("1a", `A signs up on chain A as ${NAME.A}, from the bridge's page`, a, async () => {
    await signUp(a);
    return await snap(a, "signed-up");
});
await step("1b", `B signs up on chain B as ${NAME.B}, from the bridge's page`, b, async () => {
    await signUp(b);
});
// Without two people signed in nothing that follows is about anything:
// the run ends here, and says so.
if (results.some((r) => !r.ok)) {
    console.log(`\n${results.filter((r) => r.ok).length} passed, ${results.filter((r) => !r.ok).length} failed: ${results.filter((r) => !r.ok).map((r) => r.id).join(", ")}; THE REST WAS NOT RUN: it needs both people signed in`);
    await browser.close();
    process.exit(1);
}

await step("1c", "the page loads (navigation start to the sections drawn) within 2 s, signed in", a, async () => {
    const times = [];
    for (let i = 0; i < 3; i++) times.push(await measureLoad(a));
    const best = Math.min(...times);
    const line = `loads: ${times.join(", ")} ms; best ${best} ms against a target of ${TARGET_MS} ms`;
    console.log(`     ${line}`);
    if (best > TARGET_MS) throw new Error(line);
    return line;
});

if (process.env.CLAIM !== "0") {
    await step("1d", "A's sign-up took the invite's gift: the wallet shows the network's token as A's own, with nothing waiting to be claimed: something to send", a, async (page) => {
        // (Every new account enters by an invite, and its sign-up accepts the network's token and takes the gift:
        // gofractally/psibase#2532. Before, the payment waited in the wallet and was claimed here.)
        // A signed up on the BRIDGE's page: the wallet's host has not seen
        // them. Its first page says "Log in to continue": pressed, and the
        // sign-in framework's "Continue as …" answered, until the wallet
        // shows the token's screen.
        await page.goto(`https://tokens.${rootA}/token/${PSI_A}`);
        const balance = page.locator('main [data-testid="token-balance"]');
        const end = Date.now() + 120000;
        while (!(await balance.isVisible().catch(() => false))) {
            if (Date.now() > end) throw new Error(`the wallet did not show ${NAME.A}'s token ${PSI_A}; at ${page.url()}`);
            const onWallet = new URL(page.url()).host === `tokens.${rootA}`;
            const logIn = page.getByRole("button", { name: "Log in", exact: true }).first();
            if (onWallet && (await logIn.isVisible().catch(() => false))) await logIn.click().catch(() => {});
            else if (!(await answerPrompts(a)) && onWallet && new URL(page.url()).pathname !== `/token/${PSI_A}` && (await page.locator('[data-testid="tabbar"]').isVisible().catch(() => false))) await page.goto(`https://tokens.${rootA}/token/${PSI_A}`);
            await page.waitForTimeout(400);
        }
        const out = await giftIsOwn(page, { root: rootA, psi: PSI_A, always: true });
        await page.goto(`${a.app}/send`);
        await drawnFor(a);
        return out;
    });
}

await step("1k", "ANOTHER APP'S LINK fills the Send form (who receives it, the token, the amount): the page says over the form that the link filled it and to check it; nothing is sent; the address is the page's own; a form opened without a link says nothing of one", a, async (page) => {
    const to = `${NAME.B}@${rootB}`;
    await page.goto(`${a.app}/?to=${encodeURIComponent(to)}&token=${encodeURIComponent(TOKEN)}&amount=2.5`);
    await drawnFor(a);
    const note = part(page, "filled-by-link");
    await note.waitFor({ timeout: T });
    const says = await flat(note);
    if (says !== "The link you opened filled in this form. Check who receives it and how much before you send.") throw new Error(`over the form the page says: ${says}`);
    const form = await page.evaluate(() => Object.fromEntries(["send-to", "send-amount"].map((id) => [id, document.querySelector(`main [data-testid="${id}"]`)?.value ?? null])));
    if (form["send-to"] !== to || form["send-amount"] !== "2.5") throw new Error(`the form holds ${JSON.stringify(form)}`);
    const at = new URL(page.url());
    if (at.pathname !== "/send" || at.search !== "") throw new Error(`the address is still the link's: ${page.url()}`);
    // Nothing was sent, and nothing asks to be decided: the link only filled the form.
    if ((await part(page, "send-receipt").count()) || (await part(page, "needs-you").count())) throw new Error("the link did more than fill the form: the page shows a receipt or a question");
    const shot = await snap(a, "filled-by-link");
    // The form as the person opens it themselves: no such line.
    await page.goto(`${a.app}/send`);
    await drawnFor(a);
    if (await part(page, "filled-by-link").count()) throw new Error("a form no link filled says a link filled it");
    return `“${says}”; To: ${form["send-to"]}, amount ${form["send-amount"]}; ${shot}`;
});

// THE TOKEN IS A CHOICE once the wallet lets the bridge see the person's
// balances. HOW THAT GOES IN A BROWSER, the first time from this page:
//   1. the Send form's Token field has the button "Choose from my
//      tokens";
//   2. the press has the bridge's plugin ask the wallet's plugin, which
//      puts its question on record and answers "needs-user"; the page
//      opens the wallet's own approval page in ANOTHER TAB
//      (https://tokens.<host>/approve.html?request=<id>&user=<account>)
//      and says "Decide in your wallet (opened in another tab), then
//      press the button again.";
//   3. in that tab (after the sign-in framework's "Continue as …", the
//      first time the wallet's host is visited) the wallet names @bridge
//      and what it would read, and the person presses "Let @bridge read
//      these";
//   4. back on the bridge's page the same button, pressed again, is
//      answered "granted": the line goes and the person's tokens are
//      listed, each with what they have of it.
await step("1e", "A lets the bridge see their balances: the wallet's own sentence and “Decide in your wallet”, the wallet's approval page in THIS tab; back on the bridge's page the tokens are a list to choose from, each with what A has of it", a, async (page) => {
    await page.goto(`${a.app}/send`);
    await drawnFor(a);
    const send = part(page, "send");
    const line = send.locator('[data-testid="balances-not-seen"]');
    await line.waitFor({ timeout: T }).catch(async () => {
        throw new Error(`the form does not say that the bridge cannot see the balances; the plugin's sendable ${await askPlugin(a, "sendable")}`);
    });
    if (!(await flat(line)).startsWith("Choose from my tokens")) throw new Error(`the Token field offers: ${await flat(line)}`);
    if (!(await send.locator('[data-testid="send-token"]').count())) throw new Error("until the balances are seen there is no field to name the token in");
    await send.locator('[data-testid="ask-balances"]').click();
    // THE SAME BUTTON AND THE SAME WAY as for a send: the wallet's own sentence, "Decide in your wallet", this tab.
    const asked = await decideInWallet(a, send, WALLET_ASKS.read, false);
    if (!asked.question.includes("@bridge") || !asked.question.includes("your balances")) throw new Error(`the wallet's question reads: ${asked.question.slice(0, 300)}`);
    if (asked.allow !== "Let @bridge read these") throw new Error(`the wallet's button reads: ${asked.allow}`);
    await asked.approve.click();
    await page.waitForFunction(() => !document.querySelector("#other")?.hidden, null, { timeout: T }).catch(() => {});
    const decided = await flat(page.locator("#other")).catch(() => "");
    // A read grant has no path back on record: the wallet offers the bridge's site as a link, which the person follows.
    const home = page.locator(`#other a[href^="${a.app}"]`).first();
    if (await home.isVisible().catch(() => false)) await home.click();
    else await page.goto(`${a.app}/send`);
    await until(a, "the person did not get back to the bridge's page", async () => onBridge(a), 60000);
    // (The wallet's link is to the bridge's site: its front page, which is the Send page.)
    await drawnFor(a);
    const allow = asked.allow;
    const shot = asked.shots;
    console.log(`     the bridge's page said: “${asked.note}”; the wallet asked: “${asked.question.slice(0, 260)}”; and then: “${decided.slice(0, 200)}”`);
    // (Granted: the page lists the tokens as it loads, and the line with its button is gone.)
    const choices = send.locator('[data-testid="token-choice"]');
    await until(a, "the person's tokens were not listed after the wallet let the bridge see them", async () => (await choices.count()) > 0, 60000);
    if (await line.count()) throw new Error("the line about balances is still there");
    const listed = [];
    for (let i = 0; i < (await choices.count()); i++) listed.push(`${await flat(choices.nth(i).locator("label"))}${(await choices.nth(i).getAttribute("data-can-send")) === "true" ? "" : " (cannot be sent)"}`);
    const mine = send.locator(`[data-testid="token-choice"][data-token="${PSI_A}"]`);
    if (!(await mine.count())) throw new Error(`the network's token (${PSI_A}) is not among: ${listed.join("; ")}`);
    if (!/ you have [\d.,]+$/.test(await flat(mine.locator("label")))) throw new Error(`its line reads: ${await flat(mine.locator("label"))}`);
    return `the wallet's button: “${allow}”; listed: ${listed.join("; ")}; ${shot}; ${await snap(a, "tokens-listed")}`;
});

/** A has a sub-account "rent" of the token: a second place the wallet lists to pay from. */
let subAccount = false;
if (TOKEN === String(PSI_A))
    await step("1g", "A puts 5 of it into a sub-account “rent”, in the wallet: a second place to pay from", a, async (page) => {
        await page.goto(`https://tokens.${rootA}/`);
        await page.locator("main").first().waitFor({ timeout: 60000 });
        const made = await askPlugin(a, "create_sub_account", { token: PSI_A, name: "rent", amount: "5", keep_when_empty: true });
        if (!made.startsWith("answered")) throw new Error(`the wallet did not make the sub-account: ${made}`);
        subAccount = true;
        return made.slice(0, 120);
    });

let linkNoAccount = "";
await step("2n", `WITHOUT AN ACCOUNT ON CHAIN B, A sends 1 of token ${TOKEN} to ${NAME.B}@${rootB}: the second step says an account there is needed to post the receipt and that the tokens can still be sent; chain B's window offers “Sign in” and “Answer without an account” and answers on that press; sent, the transfer is listed as sent, and chain B's window says an account is needed to post the receipt`, a, async (page) => {
    await page.goto(`${a.app}/send`);
    await drawnFor(a);
    const send = part(page, "send");
    const choice = send.locator(`[data-testid="token-choice"][data-token="${TOKEN}"] input`);
    await send.locator('[data-testid="token-choice"], [data-testid="send-token"]').first().waitFor({ timeout: T });
    if (await choice.count()) await choice.check();
    else await send.locator('[data-testid="send-token"]').fill(TOKEN);
    await send.locator('[data-testid="send-amount"]').fill("1");
    // WHERE IT IS PAID FROM: the wallet lists the sub-account beside the balance; this one is paid from the sub-account.
    let paidFrom = "the balance (the wallet lists no other place)";
    if (subAccount) {
        const places = send.locator('[data-testid="from-choice"]');
        await until(a, "the page does not offer where to pay from", async () => (await places.count()) >= 2, 60000);
        const listed = (await places.allInnerTexts()).map((t) => t.replace(/\s+/g, " ").trim());
        if (!/^Your balance · [\d.,]+$/.test(listed[0]) || listed[1] !== "Your sub-account rent · 5.0000") throw new Error(`the places to pay from are listed as: ${listed.join(" | ")}`);
        if (!(await places.nth(0).locator("input").isChecked())) throw new Error("the balance is not what is chosen before the person chooses");
        await places.nth(1).locator("input").check();
        paidFrom = `listed: ${listed.join(" | ")}; chosen: the sub-account`;
    } else if (await send.locator('[data-testid="send-from"]').count()) throw new Error("the page asks where to pay from with only the balance to pay from");
    const checked = await checkAndSend(a, "B", NAME.B, { without: true });
    console.log(`     ${checked.told}; the sending page then showed: “${checked.named}”; ${checked.shots}`);
    if (!checked.ok) throw new Error(`chain B's window said no: ${checked.answer}`);
    const asked = await decideInWallet(a, send, WALLET_ASKS.move);
    console.log(`     paid from: ${paidFrom}; the wallet asked: “${asked.question.slice(0, 300)}”`);
    await asked.approve.click();
    await until(a, "the wallet did not return the person to the bridge's page", async () => onBridge(a), 60000);
    await drawnFor(a);
    let note;
    await until(a, "back from the wallet the send was not asked again", async () => ((note = await said(part(page, "send"), 2000).catch(() => null)), !!note && note.text !== "Back from your wallet: sending now."), 240000);
    if (note.bad) throw new Error(`the send was refused: ${note.text}`);
    linkNoAccount = await linkAfterSend(a);
    if (subAccount) {
        // IT CAME OUT OF THE SUB-ACCOUNT: the wallet now lists 4 there.
        const places = part(page, "send").locator('[data-testid="from-choice"]');
        let listed = [];
        await until(a, "the sub-account does not show 1 less", async () => ((listed = (await places.allInnerTexts()).map((t) => t.replace(/\s+/g, " ").trim())), listed[1] === "Your sub-account rent · 4.0000"), 60000).catch((e) => {
            throw new Error(`${e.message}; the places are listed as: ${listed.join(" | ")}`);
        });
    }
    // LISTED AS SENT; from its row, chain B's window is handed it, and says what it needs.
    const row = sentRow(page, linkNoAccount);
    await row.waitFor({ timeout: T });
    if ((await row.getAttribute("data-state")) !== "sent") throw new Error(`under “On its way” its state is ${await row.getAttribute("data-state")}`);
    // (Back from the wallet, the page got chain B's window back from its own "here": no press.)
    const tab = a.check;
    const what = tab.locator('[data-testid="post-what"]');
    await untilThere(a, "the window does not show the transfer it was handed", async () => (await what.isVisible()) && / for /.test(await flat(what)));
    const needs = await flat(tab.locator('[data-testid="post-said"]'));
    if (needs !== "Sign in to receive it here: it is received as you, on this network. Anyone with an account here can do it. Until someone does, it has not arrived.") throw new Error(`without an account the window says of the receipt: ${needs}`);
    if (await tab.locator('[data-testid="post-receipt"]').isEnabled()) throw new Error("“Receive it here” can be pressed with nobody signed in");
    if (!(await tab.locator('[data-testid="post-sign-in"]').isVisible())) throw new Error("the window offers no way to sign in");
    const shot = await windowShot(a, "post-needs-account");
    await page.bringToFront();
    return `${note.text.slice(0, 80)}… ; the window: “${await flat(what)}”, “${needs}”; ${shot}; ${await snap(a, "sent-no-account")}`;
});

await step("1f", `A also has an account on chain B (${NAME.A}), and B on chain A (${NAME.B}): the other chain's window answers as the person, on that chain`, a, async () => {
    await signUpThere(a, "B");
    await signUpThere(b, "A");
    return `${await snap(a, "signed-up-there")}`;
});

await step("2", `A sends ${AMOUNT} of token ${TOKEN} to ${NAME.B}@${rootB} from the page: where it goes is shown before anything opens; chain B's window says who asks and what, and answers yes on a press; the chain it named is shown and “Send to it” pressed; the wallet asks (its approval page, in this tab), A approves, is returned, and the page asks again by itself`, a, async (page) => {
    await page.goto(`${a.app}/send`);
    await drawnFor(a);
    const send = part(page, "send");
    // Chosen from the list where the page has one; named, where it does not.
    const choice = send.locator(`[data-testid="token-choice"][data-token="${TOKEN}"] input`);
    await send.locator('[data-testid="token-choice"], [data-testid="send-token"]').first().waitFor({ timeout: T });
    if (await choice.count()) await choice.check();
    else await send.locator('[data-testid="send-token"]').fill(TOKEN);
    await send.locator('[data-testid="send-amount"]').fill(AMOUNT);
    const promise = await flat(send.locator('[data-testid="take-back-after"]'));
    if (promise !== "If it does not arrive in 7 days you can take it back.") throw new Error(`the form says: ${promise}`);
    // ONE BUTTON. No permission yet: the wallet has to ask the person.
    const buttons = await send.locator('button[type="submit"]').allInnerTexts();
    if (buttons.length !== 1 || buttons[0].trim() !== "Send") throw new Error(`the form's buttons are: ${buttons.join(" | ")}`);
    const checked = await checkAndSend(a, "B", NAME.B);
    console.log(`     ${checked.told}; the sending page then showed: “${checked.named}”; ${checked.shots}`);
    if (!checked.ok) throw new Error(`chain B's window said no: ${checked.answer}`);
    const asked = await decideInWallet(a, send, WALLET_ASKS.move);
    // THE WALLET'S QUESTION, from its own record: who asks, how much, from where to where.
    if (!/Move [\d.,]+ \S+ from your balance to your account at @bridge\./.test(asked.question)) throw new Error(`the wallet's question reads: ${asked.question.slice(0, 300)}`);
    if (!/^Approve [\d.,]+ \S+ for @bridge$/.test(asked.allow)) throw new Error(`the wallet's button reads: ${asked.allow}`);
    console.log(`     the bridge's page said: “${asked.note}”; the wallet asked: “${asked.question.slice(0, 400)}”; its button: “${asked.allow}”; ${asked.shots}`);
    await asked.approve.click();
    // THE WALLET RETURNS THE PERSON to the path it has on record, and the page ASKS AGAIN by itself, once.
    await until(a, "the wallet did not return the person to the bridge's page", async () => onBridge(a), 60000);
    await drawnFor(a);
    const back = part(page, "send");
    let note;
    await until(a, "back from the wallet the send was not asked again", async () => ((note = await said(back, 2000).catch(() => null)), !!note && note.text !== "Back from your wallet: sending now."), 240000);
    if (new URL(page.url()).search !== "") throw new Error(`back on the bridge's page the address still carries ${new URL(page.url()).search}`);
    const kept = [await back.locator('[data-testid="send-amount"]').inputValue(), await back.locator('[data-testid="send-to"]').inputValue()];
    if (kept[0] !== AMOUNT || kept[1] !== `${NAME.B}@${rootB}`) throw new Error(`back from the wallet the form holds ${JSON.stringify(kept)}`);
    if (note.bad) {
        // THE STATED LIMIT, until the host's rule for a transaction two apps add to lands.
        if (note.text !== "Your wallet approved it, but this browser cannot sign it yet: a transaction that two apps add to. It works in the terminal client today.") throw new Error(`back from the wallet the send was refused: ${note.text}`);
        if (await back.locator('[data-testid="decide-in-wallet"]').count()) throw new Error("the button to the wallet is offered again after the wallet approved");
        return `STATED LIMIT (the wallet approved; the browser host signs no transaction of two apps yet): “${note.text}”; the form kept ${JSON.stringify(kept)}; ${await snap(a, "approved-not-signed")}`;
    }
    sentFromPage = true;
    linkAB = await linkAfterSend(a);
    if (!new RegExp(`^Sent [\\d.,]+ \\S+ to ${NAME.B}@${rootB.replace(/\./g, "\\.")}\\.$`).test(note.text)) throw new Error(`after the send the page says: ${note.text}`);
    // It is listed under "On its way", sent, with the same link.
    const row = sentRow(page, linkAB);
    await row.waitFor({ timeout: T });
    if ((await row.getAttribute("data-state")) !== "sent") throw new Error(`under “On its way” its state is ${await row.getAttribute("data-state")}`);
    await row.locator('[data-testid="sent-details"] > summary').click();
    if ((await flat(row.locator('[data-testid="link"]'))) !== linkAB) throw new Error("the link under “Sent” is not the one shown after the send");
    const what = await flat(row.locator('[data-testid="sent-what"]'));
    if (!new RegExp(`^[\\d.,]+ \\S+ to ${NAME.B}@`).test(what) || !what.endsWith(`@${rootB}`)) throw new Error(`the row says: ${what}`);
    // UNTIL WHEN: seven days from now, to the minute, and said so.
    const untilLine = await flat(row.locator('[data-testid="until-when"]'));
    const stamp = /^It can be received until (\d{4}-\d\d-\d\d) (\d\d:\d\d) UTC\.$/.exec(untilLine);
    if (!stamp) throw new Error(`under “On its way” the time reads: ${untilLine}`);
    const off = Math.abs(Date.parse(`${stamp[1]}T${stamp[2]}:00Z`) - (Date.now() + 7 * 86400000));
    if (off > 10 * 60000) throw new Error(`it says ${untilLine}, which is not seven days from now`);
    if ((await flat(row.locator('[data-testid="open-it-there"]'))) !== "Open this on the other network's bridge page.") throw new Error("the line beside the link is not there");
    // The chain is shown by what it has proven and where it is reached, never by its id.
    const shown = await flat(row.locator('[data-testid="chain-name"]'));
    if (shown.includes(idB.slice(0, 8))) throw new Error(`the chain is shown by its id: ${shown}`);
    return `${note.text.slice(0, 90)}… ; ${untilLine} ; chain shown as “${shown}”; ${await snap(a, "sent")}`;
});

if (!sentFromPage)
    await step("2s", `NOT FROM THE PAGE (the stated limit of step 2): ${SEND_AS || "an account that posts without a browser"} on chain A sends ${NAME.B} a transfer with the psibase program, so that B has one to receive`, null, async () => {
        const sent = await sendWithoutBrowser();
        linkAB = sent.link;
        const seq = sent.seq;
        return `transfer ${seq} of ${SEND_UNITS} units of token ${SEND_TOKEN}; its link ${linkAB.slice(0, 90)}…`;
    });

/** B's transfer was received on chain B from chain B's window (“Post receipt?”), not by the carrier. */
let postedThere = false;
if (sentFromPage)
    await step("2p", "IT ARRIVES BY ITSELF: back from the wallet, A's page gets chain B's window back without a press, hands it the transfer and what shows that it was sent, and the window receives it on chain B (one transaction, nothing entered on chain B); A's page says “Arrived”", a, async (page) => {
        const tab = a.check;
        if (!tab || tab.isClosed()) throw new Error("chain B's window is not open");
        const started = Date.now();
        const result = tab.locator('[data-testid="post-said"]');
        const send = part(page, "send");
        const seen = new Set();
        let told;
        await until(a, "A's page does not say that it arrived", async () => {
            const notes = await send.locator('[data-testid="note"] p[role]').allInnerTexts().catch(() => []);
            for (const text of notes) seen.add(`A: ${text.replace(/\s+/g, " ").trim()}`);
            const there = await flat(result).catch(() => "");
            if (there) seen.add(`window: ${there}`);
            told = notes.map((t) => t.replace(/\s+/g, " ").trim()).find((t) => t === `Delivered on ${rootB} by ${NAME.A}.`);
            return !!told;
        }, WAIT).catch((e) => {
            throw new Error(`${e.message}; seen: ${[...seen].join(" | ")}`);
        });
        const took = Date.now() - started;
        const last = await flat(result);
        if ((await result.getAttribute("class")) !== "good" || last !== `Delivered by ${NAME.A}. ${NAME.B} can take it into their balance here.`) throw new Error(`the window says: ${last}`);
        // WHO DELIVERS is said in the window: the account signed in on chain B (the same person's account there).
        const as = await flat(tab.locator('[data-testid="check-as"]'));
        if (as !== `You are ${NAME.A} on ${rootB}. This account will deliver the transfer here.`) throw new Error(`the window says who delivers as: ${as}`);
        const shown = await flat(tab.locator('[data-testid="post-what"]'));
        if (!new RegExp(`^[\\d.,]+ .+ for ${NAME.B}$`).test(shown)) throw new Error(`the window shows: ${shown}`);
        // NO PRESS was made on either page since the wallet's approval: the row's button was never used.
        postedThere = true;
        // THE ROW SAYS SO from now on (the other page's word, kept on this device), and offers no button.
        const row = sentRow(page, linkAB);
        let rowSays = "";
        await until(a, "the transfer's row does not say that it arrived", async () => ((rowSays = await flat(row.locator('[data-testid="sent-note"]'))), rowSays === `Delivered on ${rootB} by ${NAME.A}.`), 30000).catch((e) => {
            throw new Error(`${e.message}; it says: ${rowSays}`);
        });
        if (await row.locator('[data-testid="post-receipt"]').count()) throw new Error("the row of a transfer that arrived still offers a button");
        const shot = await windowShot(a, "arrived");
        await page.bringToFront();
        const waits = seen;
        const from = "";
        const ready = took;
        // NOTHING WAS ENTERED ON CHAIN B for chain A: its bridge was given the proof.
        const provider = (await askPlugin({ ...a, page: tab }, "provider", { chain: idA })).replace(/^answered /, "");
        if (provider !== '""') throw new Error(`a provider of chain A is entered on chain B for this person: ${provider}`);
        // AND NOBODY LISTED AN OUTSIDE HOST, on either chain: this person's list is empty on both (read in each page's host frame).
        const lists = [];
        for (const [label, at, root, who] of [["A", page, rootA, NAME.A], ["B", tab, rootB, NAME.A]]) {
            const frame = at.frames().find((f) => f.url().startsWith(`https://supervisor.${root}/host.html`));
            if (!frame) throw new Error(`the page on chain ${label} has no host frame to read the outside-host list in`);
            const rows = await frame.evaluate((user) => globalThis.outsideHosts.list(user), who);
            if (rows.length) throw new Error(`${who}'s list of outside hosts on chain ${label} is not empty: ${rows.map((r) => `${r.app} ${r.via} ${r.host}`).join(", ")}`);
            lists.push(`chain ${label}: empty`);
        }
        return `no press after the wallet's approval; seen meanwhile: ${[...waits].map((w) => `“${w}”`).join(", ")}${from}; arrived within ${ready} ms of this step's start; the window: “${shown}”, “${last}”; A's page: “${told}”; no provider of chain A entered on chain B; outside-host lists: ${lists.join(", ")}; ${shot}; ${await snap(a, "posted")}`;
    });

if (sentFromPage)
    await step("2b", "A's page with a transfer on its way: each section on a desk and at 390 px", a, async () => {
        await a.page.goto(`${a.app}/send`);
        await drawnFor(a);
        await part(a.page, "sent-row").first().waitFor({ timeout: T });
        return sections(a, "on-its-way");
    });

if (postedThere)
    await step("2w", `${NAME.B}'s WALLET on chain B shows it: the token's screen lists what the bridge holds for them`, b, async (page) => {
        const token = (await ask(rootB, "bridge", `wrapped(homeChain: "${idA}", homeToken: ${PSI_A})`)).wrapped;
        if (token === null || token === undefined) throw new Error("chain B's bridge knows no token for what arrived");
        const at = `https://tokens.${rootB}/token/${token}`;
        await page.goto(at);
        const held = heldFor(page.locator("main"), "bridge");
        // (A person who has not been on the wallet's host yet logs in there first: "Log in", then "Continue as …".)
        let loggedIn = false;
        await until(b, "the wallet shows nothing held by the bridge for them", async () => {
            if (await held.first().isVisible().catch(() => false)) return true;
            const logIn = page.getByRole("button", { name: "Log in" }).first();
            if (!loggedIn && (await logIn.isVisible().catch(() => false))) {
                await logIn.click();
                loggedIn = true;
            } else if (loggedIn && new URL(page.url()).host === `tokens.${rootB}` && new URL(page.url()).pathname !== `/token/${token}` && !(await page.getByRole("button", { name: /^Continue as / }).first().isVisible().catch(() => false))) {
                await page.goto(at);
            }
            return false;
        }, 90000);
        const figure = (await held.first().locator('[data-testid="address-amount"], [data-testid="token-balance"]').first().innerText()).trim();
        if (!figure.startsWith(Number(AMOUNT).toFixed(0))) throw new Error(`the wallet shows ${figure} held by the bridge, and ${AMOUNT} was sent`);
        return `held for ${NAME.B} by @bridge: ${figure} of token ${token}; ${await snap(b, "wallet-held")}`;
    });

if (postedThere)
    await step("2x", "from the wallet's token page, “The issuer's terms for this token” opens the BRIDGE's page about it: a bridge token, what it stands for BY THE NAME AND ISSUER ITS HOME NETWORK'S BRIDGE SENT WITH IT, the chain by its name and provider and never its id (before the names travelled: “not known here” for what this chain does not hold", b, async (page) => {
        const token = (await ask(rootB, "bridge", `wrapped(homeChain: "${idA}", homeToken: ${PSI_A})`)).wrapped;
        if (new URL(page.url()).pathname !== `/token/${token}`) await page.goto(`https://tokens.${rootB}/token/${token}`);
        const link = page.locator('[data-testid="token-terms-link"]').first();
        if (!(await link.isVisible().catch(() => false))) await page.locator("main").getByRole("button", { name: "Details and settings" }).click();
        await link.waitFor({ timeout: T });
        const href = await link.getAttribute("href");
        // (The terms address names a token by the name its issuer gave it, where it has one: the last part of what
        // the wallet calls it, `bridge.<name>`; a token without a name is `bridge.#<number>`, and its address has the number.)
        const called = (await page.locator('[data-testid="token-title"]').first().innerText()).trim();
        const own = called.split(".").pop() ?? "";
        const inAddress = /^[a-z][a-z0-9-]{0,17}$/.test(own) ? own : String(token);
        if (!called.startsWith("bridge.") || href !== `https://bridge.${rootB}/token/${inAddress}/terms`) throw new Error(`the wallet calls the token ${called} and its link goes to ${href}`);
        const [about] = await Promise.all([b.context.waitForEvent("page", { timeout: 30000 }), link.click()]);
        await about.locator('main[data-testid="about"][data-loaded="true"]').waitFor({ timeout: 60000 });
        const read = async (id) => flat(about.locator(`[data-testid="${id}"]`));
        const title = await read("about-title");
        if (!/^\S+ is a bridge token$/.test(title)) throw new Error(`the page's title reads: ${title}`);
        const stands = await read("about-stands-for");
        // (The network's own token is called psi where it comes from: the transfer carried that name and its issuer there.)
        const namedThere = TOKEN === String(PSI_A);
        if (!stands.startsWith(namedThere ? `It stands for psi (token #${PSI_A}) of this network:` : "It stands for ")) throw new Error(`what it stands for reads: ${stands}`);
        const text = await flat(about.locator("main"));
        if (text.includes(idA.slice(0, 8))) throw new Error(`the page shows the chain by its id: ${text.slice(0, 300)}`);
        const [nameThere, issuer] = [await read("about-name-there"), await read("about-issuer-there")];
        if (namedThere ? nameThere !== "Its name there: psi." || !/^Its issuer there: @[a-z0-9-]+\.$/.test(issuer) : !nameThere.startsWith("Its name there: ")) throw new Error(`of its name and issuer there it says: ${nameThere} ${issuer}`);
        const back = await read("about-back");
        if (!/^You can send \S+ back through the bridge and get (psi|the original token) on that network, if you have an account there or name somebody who has\.$/.test(back)) throw new Error(`of sending it back it says: ${back}`);
        const file = `${shots}/${String(++shotNo).padStart(2, "0")}-B-about-token.png`;
        await about.screenshot({ path: file, fullPage: true });
        await about.close();
        return `“${title}”; “${stands}”; “${nameThere}” “${issuer}”; “${await Promise.resolve(back)}”; ${file}`;
    });

// (Received from chain B's window already: there is nothing left waiting to look at.)
if (!postedThere) await step("3", "BEFORE IT IS CARRIED, B opens the page by the link: the transfer is SHOWN under “Waiting for you”, with what the link says and that a link brought it, and is NOT KEPT (at the page's own address it is not in the list); opened by the link again, “Keep this transfer” is pressed: it is in the list, the address is the page's own, and it is there on a reload; Receive answers the relay app's sentence and what to do (the stated limit)", b, async (page) => {
    const { row, shotShown } = await linkShownThenKept(linkAB);
    console.log(`     shown by the link, not kept (${shotShown}); kept on the press`);
    const shot = await snap(b, "waiting");
    const receive = row.locator('[data-testid="receive"]');
    if (!(await receive.count())) return `no Receive is offered (state ${await row.getAttribute("data-state")}): ${await flat(row.locator('[data-testid="waiting-note"]'))} (the stated limit); ${shot}`;
    await receive.click();
    let note;
    await until(b, "the press was not answered", async () => ((note = await said(part(page, "waiting"), 2000).catch(() => null)), !!note), 120000);
    if (!note.bad) {
        // Somebody has entered a provider and allowed its hosts: then a page CAN receive.
        return `received from the page: ${note.text} (no limit met: a provider is entered and allowed)`;
    }
    const help = await part(page, "allow-help").count();
    const limit = /^no-provider:/.test(note.text) || help > 0 || /provider|not on your list|allow/i.test(note.text);
    if (!limit) throw new Error(`the page refused for another reason: ${note.text}`);
    if (help) {
        const commands = await part(page, "allow-command").allInnerTexts();
        if (commands.length !== 2 || !commands.every((c) => /^clpsi outside allow bridge (relay|merkle)\.\S+ --via relay$/.test(c.trim()))) throw new Error(`what to do is not the two commands: ${commands.join(" | ")}`);
    }
    return `the page says: “${note.text.slice(0, 140)}”${help ? ", with the two hosts to allow" : ""} (the stated limit); ${shot}; ${await snap(b, "receive-limit")}`;
});

if (!postedThere) await step("3b", "B's page with a transfer waiting: each section on a desk and at 390 px", b, async () => {
    await part(b.page, "waiting-row").first().waitFor({ timeout: T });
    return sections(b, "waiting");
});

await step("4", "received on chain B (from chain B's window, else carried by the carrier program), it shows on B's page under “Received, not yet in your balance”; THE ADDRESS STARTS NO TAKE (the wallet's return address for a take, opened with nothing pressed, takes nothing); one press, and the wallet's two questions (to hold the token, then to bring it home), take it into the balance", b, async (page) => {
    const carried = await carry("A", "B", linkAB);
    const rows = await arrives(b);
    const shot = await snap(b, "arrived");
    wrappedName = rows[0].replace(/^[\d.,]+ /, "");
    console.log(`     ${await sections(b, "arrived")}`);
    // THE ADDRESS STARTS NO TAKE: the address the wallet returns a person to after a take's question, opened with
    // no take pressed here, names this very token, and nothing is taken: the address is made the page's own, the
    // row stays with its button, the page asks nothing and says nothing. (Looked at for six seconds: a take that
    // had been started disables the button at once and is answered with the wallet's question within that.)
    const tokenThere = await part(page, "deposit").first().getAttribute("data-token");
    await page.goto(`${b.app}/?back=take-${tokenThere}&status=approved`);
    await drawnFor(b);
    await until(b, "the return address of a take was not made the page's own", async () => new URL(page.url()).search === "", 30000);
    for (const end = Date.now() + 6000; Date.now() < end; ) {
        const seen = await page.evaluate(() => {
            const received = document.querySelector('main [data-testid="received"]');
            const take = received?.querySelector('[data-testid="take"]');
            return { row: !!received?.querySelector('[data-testid="deposit"]'), disabled: take?.disabled ?? null, asks: !!received?.querySelector('[data-testid="needs-you"]'), says: received?.querySelector('[data-testid="note"]')?.textContent ?? "" };
        });
        if (!seen.row || seen.disabled !== false || seen.asks || seen.says) throw new Error(`opened at the return address of a take, with nothing pressed, the page started one: ${JSON.stringify(seen)}`);
        await page.waitForTimeout(200);
    }
    if (new URL(page.url()).host !== `bridge.${b.root}`) throw new Error(`the page left for ${page.url()} without a press`);
    // ONE PRESS, and the wallet asks: to hold the token (once), then to bring it home.
    if ((await flat(part(page, "take").first())) !== "Take into balance") throw new Error(`the button reads: ${await flat(part(page, "take").first())}`);
    const { note, questions } = await takeIntoBalance(b);
    if (note.bad) throw new Error(`taking it into the balance was refused: ${note.text}`);
    if (!/ is in your balance\.$/.test(note.text)) throw new Error(`after the take the page says: ${note.text}`);
    if (questions.length !== 2) throw new Error(`the wallet asked ${questions.length} time(s), not twice (to hold the token, then to bring it home): ${questions.join(" ; ")}`);
    taken = true;
    await part(page, "deposit").first().waitFor({ state: "detached", timeout: 60000 });
    // What arrived is a token of another chain: listed as one, with its home shown without an id.
    const wrapped = part(page, "wrapped-row").first();
    await wrapped.waitFor({ state: "attached", timeout: T });
    return `arrived: ${rows.join(", ")}; the wallet asked: ${questions.join(" ; ")}; then: ${note.text}; ${postedThere ? "received from chain B's window before" : `carrier: ${carried.slice(0, 200)}`}; ${shot}; ${await snap(b, "taken")}`;
});

// THE WAY BACK needs what arrived to be in B's balance and a send from B's
// page: both are transactions two apps add to. Run when the host signs them.
if (sentFromPage && taken) {
await step("5", `B sends ${BACK} of it back from the page (“Send back” fills the form in): the link is shown`, b, async (page) => {
    // (Of the token that arrived, which may not be the first token of another chain listed here.)
    const arrived = (await ask(rootB, "bridge", `wrapped(homeChain: "${idA}", homeToken: ${PSI_A})`)).wrapped;
    await openMore(page);
    await page.locator(`main [data-testid="wrapped-row"][data-token="${arrived}"] [data-testid="send-back"]`).click();
    const send = part(page, "send");
    // The token is filled in: named in the field, or chosen in the list where B's wallet lets the bridge see the balances.
    const named = send.locator('[data-testid="send-token"]');
    // (Pressed on History, it goes to Send's own page with the token filled in: waited for.)
    let filled = false;
    await until(b, "“Send back” did not fill the token in", async () => {
        if (!(await send.count())) return false;
        filled = (await named.count()) ? (await named.inputValue()) !== "" : (await send.locator('[data-testid="token-choice"] input:checked').count()) === 1;
        return filled;
    }, 30000);
    await send.locator('[data-testid="send-amount"]').fill(BACK);
    // Checked with chain A's window first, as A's send was with chain B's.
    const checked = await checkAndSend(b, "A", NAME.A);
    console.log(`     ${checked.told}; the sending page then showed: “${checked.named}”; ${checked.shots}`);
    if (!checked.ok) throw new Error(`chain A's window said no: ${checked.answer}`);
    // B has given the bridge no permission either: the wallet asks, B approves, and the page asks again.
    const asked = await decideInWallet(b, send, WALLET_ASKS.move);
    await asked.approve.click();
    await until(b, "the wallet did not return the person to the bridge's page", async () => onBridge(b), 60000);
    await drawnFor(b);
    const back = part(page, "send");
    let note;
    await until(b, "back from the wallet the send was not asked again", async () => ((note = await said(back, 2000).catch(() => null)), !!note && note.text !== "Back from your wallet: sending now."), 240000);
    if (note.bad) throw new Error(`the send was refused: ${note.text}`);
    const link = await linkAfterSend(b);
    linkBA = link;
    if (!new RegExp(`^Sent [\\d.,]+ .+ to ${NAME.A}@`).test(note.text)) throw new Error(`after the send the page says: ${note.text}`);
    if (!link.includes(`from=${idB}`)) throw new Error("the link does not name chain B as where it is from");
    return `${note.text.slice(0, 90)}… ; ${await snap(b, "sent-back")}`;
});

await step("6", "carried to chain A, it shows on A's page under “Received, not yet in your balance”; A takes it into the balance", a, async (page) => {
    const carried = await carry("B", "A", linkBA);
    const rows = await arrives(a);
    const shot = await snap(a, "came-home");
    const { note, questions } = await takeIntoBalance(a);
    if (note.bad) throw new Error(`taking it into the balance was refused: ${note.text}`);
    // (A holds this token already: the wallet asks only to bring it home.)
    if (questions.length !== 1) throw new Error(`the wallet asked ${questions.length} time(s), not once: ${questions.join(" ; ")}`);
    await part(page, "deposit").first().waitFor({ state: "detached", timeout: 60000 });
    // What is still locked on A for chain B is shown: the rest of what was sent.
    await part(page, "locked-row").first().waitFor({ state: "attached", timeout: T });
    return `arrived: ${rows.join(", ")}; ${note.text}; locked here: ${await flat(part(page, "locked-row").first())}; carrier: ${carried.slice(0, 300)}; ${shot}`;
});
} else console.log("NOT RUN 5, 6 (B sends part of it back; A takes it): the send from A's page or B's take did not go through (steps 2 and 4 say why)");

await step("6b", "a chain is shown by what it calls itself and its provider, never by its id; “Confirm its name” where no name is proven, which a browser cannot carry out yet (the stated limit: the relay app reaches the other chain's host)", b, async (page) => {
    await page.goto(`${b.app}/send`);
    await drawnFor(b);
    await openMore(page);
    const row = part(page, "chain-row").first();
    await row.waitFor({ timeout: T });
    const before = await flat(row.locator('[data-testid="chain-name"]').first());
    if (/[0-9a-f]{8}…/.test(before)) throw new Error(`the chain is shown by its id: ${before}`);
    const prove = row.locator('[data-testid="prove-name"]');
    if (!(await prove.count())) {
        if (!/calls itself \S+, as of \d{4}-\d{2}-\d{2}/.test(before)) throw new Error(`no name is proven and none can be: ${before}`);
        return `already proven: ${before}`;
    }
    if (!before.includes("name not confirmed yet")) throw new Error(`“Confirm its name” is offered beside: ${before}`);
    // WHERE THAT CHAIN IS REACHED is entered first, as a person would: without it the relay app has nobody to ask.
    await row.locator('[data-testid="provider-field"]').fill(rootA);
    await row.locator('[data-testid="keep-provider"]').click();
    const kept = await said(row, 60000);
    if (kept.bad || kept.text !== `Kept: that network is at ${rootA}.`) throw new Error(`entering where the chain is reached was answered: ${kept.text}`);
    await prove.click();
    await until(b, "the press was not answered", async () => (await said(row, 2000).catch(() => kept)).text !== kept.text, 180000);
    const note = await said(row, 180000);
    const shot = await snap(b, "prove-name");
    if (!note.bad) {
        const after = await flat(part(page, "chain-row").first().locator('[data-testid="chain-name"]').first());
        if (note.text !== "Its name is proven here now." || !/calls itself \S+, as of \d{4}-\d{2}-\d{2}/.test(after)) throw new Error(`after the press: “${note.text}”; the chain reads: ${after}`);
        return `proven from the page: ${after}; ${shot}`;
    }
    // THE STATED LIMIT: the page says which hosts to allow, and the command that allows them.
    const command = row.locator('[data-testid="allow-command"]');
    if (!(await command.count())) throw new Error(`the press was refused, and not for the hosts to allow: ${note.text}`);
    return `STATED LIMIT, not a pass of the proving: “${note.text}”; shown: ${(await command.allInnerTexts()).join(" | ")}; the chain reads: ${before}; ${shot}`;
});

// (Step 3 holds the same of the transfer B is to receive, and is not run where chain B's window received that one
// already: this step is run always, with a transfer of its own that nobody carries.)
await step("3k", `A TRANSFER'S LINK, opened by ${NAME.B} signed in (a transfer ${SEND_AS || "an account that posts without a browser"} made with the psibase program, not carried): it is SHOWN, with “A link brought you this transfer. It is not in your list yet.” and “Keep this transfer”, and NOT KEPT by the address; kept on the press, it is in the list at the page's own address and on a reload`, b, async () => {
    const sent = await sendWithoutBrowser();
    const { row, shotShown } = await linkShownThenKept(sent.link);
    return `transfer ${sent.seq}: shown and not kept (${shotShown}); kept on the press: ${(await flat(row)).slice(0, 120)}; ${await snap(b, "link-kept")}`;
});

await step("7", "each section, on a desk and at 390 px: nothing is wider than the screen and no button is off it", null, async () => {
    const out = [];
    for (const p of [a, b]) {
        await p.page.goto(`${p.app}/send`);
        await drawnFor(p);
        out.push(await sections(p, "end"));
    }
    return out.join("; ");
});

await step("8", "the page loads within 2 s with everything in it, on both chains", null, async () => {
    const out = [];
    for (const p of [a, b]) {
        const times = [];
        for (let i = 0; i < 3; i++) times.push(await measureLoad(p));
        const best = Math.min(...times);
        out.push(`${p.label}: ${times.join(", ")} ms (best ${best})`);
        console.log(`     ${p.label} loads: ${times.join(", ")} ms; best ${best} ms against a target of ${TARGET_MS} ms`);
        if (best > TARGET_MS) throw new Error(`${p.label}'s page: best of three ${best} ms, over the target of ${TARGET_MS} ms`);
    }
    return out.join("; ");
});


// ---------------------------------------------------------------------
// THE DOCK VARIANT (gofractally/psibase#2444; Supervisor/DOCK-APPS.md): the
// same people, with the bridge's page run as a FRAME of `home.<network>`.
// Nothing navigates the tab: another app's question comes up on top inside
// the dock, and the other network's window is opened by the dock, on a
// press in its own bar. DOCK=0 leaves it out.
const hostOfUrl = (url) => {
    try {
        return new URL(url).host;
    } catch {
        return "";
    }
};
/** An app's own page in the dock (not its approval page, which the dock puts on top). */
const dockFrame = (p, app) => p.page.frames().find((f) => f.parentFrame() === p.page.mainFrame() && hostOfUrl(f.url()) === `${app}.${p.root}` && new URL(f.url()).pathname !== "/approve.html");
/** The approval page the dock shows on top, whichever app's it is. */
const dockApproval = (p) => p.page.frames().find((f) => f.parentFrame() === p.page.mainFrame() && hostOfUrl(f.url()).endsWith(`.${p.root}`) && new URL(f.url()).pathname === "/approve.html");
const inDock = async (p) => hostOfUrl(p.page.url()) === `home.${p.root}` && (await p.page.evaluate(() => window.__home?.account).catch(() => null)) === p.name;
/** Every address the TAB was at since `watchTab`: a navigation of the top-level page, by anybody. */
const watchTab = (p) => {
    const went = [];
    // (The dock's own address follows the app in front, `/@<app>/…`, without loading anything: that is not leaving it.)
    p.page.on("framenavigated", (f) => f === p.page.mainFrame() && hostOfUrl(f.url()) !== `home.${p.root}` && went.push(f.url()));
    return went;
};
/** The dock, entered as the person: whatever the network's sign-in pages ask on the way is answered. */
const enterDock = async (p) => {
    await p.page.goto(`https://home.${p.root}/`);
    let pressed = false;
    const started = Date.now();
    await until(p, `the dock did not open as ${p.name}`, async () => {
        if (await inDock(p)) return true;
        // (Where the dock cannot see that this browser is signed in, its own Sign in is pressed, once.)
        const signIn = p.page.locator('#welcome:not([hidden]) [data-do="sign-in"]');
        if (!pressed && Date.now() - started > 8000 && (await signIn.isVisible().catch(() => false))) {
            pressed = true;
            await signIn.click().catch(() => {});
        }
        return false;
    }, 120000);
    // (The dock has read what the store says of the account's apps: its list, and the store's on the front page.)
    await p.page.waitForFunction(() => window.__home?.store?.read === true, null, { timeout: 60000 });
    await p.page.waitForSelector("#net", { timeout: 60000 });
    return pressed;
};
/** The dock's front page (the bar's Home): the network's button, then Home. */
const dockHome = async (p) => {
    if (await p.page.locator("#desktop").isVisible().catch(() => false)) return;
    await p.page.click("#net");
    await p.page.waitForSelector("#panel-net.open", { timeout: T });
    await p.page.locator('#panel-net.open [data-do="desktop"]:visible').first().click({ timeout: T });
    await p.page.waitForSelector("#desktop:not([hidden])", { timeout: T });
};
/**
 * The account's apps as the dock shows them (the icons of its home screen, which are in the page once that screen has
 * been in front: in sight, or behind the store's list): each app's account and its name.
 */
const dockApps = async (p) => {
    await dockHome(p);
    await p.page.waitForSelector("#track .slot", { state: "attached", timeout: T });
    return p.page.evaluate(() => Object.fromEntries([...document.querySelectorAll("#track .slot")].map((slot) => [slot.dataset.key, slot.querySelector(".name")?.textContent ?? ""])));
};
/**
 * An app that is not among the account's apps is added as a person adds one: "Add", in the store's list behind the
 * App Store's icon on the dock's home screen. Whether it was added now. (The Bridge is not among a new account's apps.)
 */
const addToDock = async (p, app) => {
    await p.page.waitForFunction(() => window.__home?.store?.read === true, null, { timeout: 60000 });
    if (app in (await dockApps(p))) return false;
    await dockHome(p);
    // (The store's list stays up where it was left; where it is not, the App Store's icon brings it.)
    if (!(await p.page.locator("#store-screen:not([hidden])").isVisible())) await p.page.locator('#track .slot[data-key="appstore"] .launch').click({ timeout: T });
    await p.page.waitForSelector("#store-screen:not([hidden])", { timeout: T });
    await p.page.waitForSelector(`#store-screen [data-store-app="${app}"]`, { timeout: T }).catch(() => {});
    const add = p.page.locator(`#store-screen [data-add="${app}"]`);
    if (!(await add.count())) throw new Error(`${app} is neither among ${p.name}'s apps (${Object.keys(await dockApps(p)).join(", ")}) nor in the store's list behind the App Store's icon`);
    await add.first().click();
    // (Added: its icon is on the home screen, behind the list.)
    await p.page.waitForSelector(`#track .slot[data-key="${app}"]`, { state: "attached", timeout: 60000 });
    return true;
};
/**
 * WHERE A PERSON PRESSES A THING of a page: its middle, once it is at rest, if it is IN VIEW (drawn, whole inside the window,
 * and on top at its middle); else why it is not. Looked at for 3 s: a menu that was closed fades over what is under it.
 */
const inView = async (page, selector) => {
    for (const end = Date.now() + 3000; ; await page.waitForTimeout(100)) {
        const at = await page.evaluate(async (selector) => {
            const node = document.querySelector(selector);
            if (!node) return { why: "it is not in the page" };
            let box = node.getBoundingClientRect();
            for (let still = 0, n = 0; still < 2 && n < 120; n += 1) {
                await new Promise((drawn) => (requestAnimationFrame(drawn), setTimeout(drawn, 100)));
                const now = node.getBoundingClientRect();
                still = now.left === box.left && now.top === box.top && now.width === box.width && now.height === box.height ? still + 1 : 0;
                box = now;
            }
            if (!box.width || !box.height) return { why: "it is not drawn" };
            if (box.left < 0 || box.top < 0 || box.right > innerWidth || box.bottom > innerHeight) return { why: `it is not whole inside the window (${Math.round(box.left)} to ${Math.round(box.right)} of ${innerWidth} across, ${Math.round(box.top)} to ${Math.round(box.bottom)} of ${innerHeight} down)` };
            const x = box.left + box.width / 2, y = box.top + box.height / 2; // prettier-ignore
            const top = document.elementFromPoint(x, y);
            return top && node.contains(top) ? { x, y } : { why: `${top ? `${top.tagName.toLowerCase()}${top.id ? `#${top.id}` : ""}` : "nothing of the page"} is drawn over it` };
        }, selector);
        if (at.why === undefined || Date.now() > end) return at;
    }
};
/**
 * Opens `app` as a person does: by its icon on the dock's home screen, and waits for `up` in its frame. An app that is
 * not among the account's apps is added from the store's list first (which then is left by its "‹ Home"). The icon is
 * pressed where it is drawn and ONLY IN VIEW: one that is not (on another page of the home screen, in a folder) stops
 * the walk with the reason; these people have few apps and arrange none. The dock's own "Open <app> as <account>",
 * where it still shows, is pressed once.
 */
const openInDock = async (p, app, up) => {
    const added = await addToDock(p, app);
    // (`addToDock` leaves the dock's own page in front: the home screen, or the store's list over it.)
    if (await p.page.locator("#store-screen:not([hidden]) #store-back").isVisible()) await p.page.click("#store-back");
    await p.page.locator("#launcher-root:not([hidden]) #track").waitFor({ state: "visible", timeout: T });
    const at = await inView(p.page, `#track .slot[data-key="${app}"] .launch`);
    if (at.why !== undefined) throw new Error(`the icon of ${app} is not in view on ${p.name}'s home screen: ${at.why}`);
    await p.page.mouse.click(at.x, at.y);
    let asked = added ? "added from the store's list first; nothing was asked" : "nothing was asked";
    await until(p, `${app} did not come up in its frame of the dock`, async () => {
        const f = dockFrame(p, app);
        if (f && (await inDock(p)) && (await f.evaluate(up).catch(() => false))) return true;
        const connect = p.page.locator('#note:not([hidden]) [data-do="connect"]');
        if (hostOfUrl(p.page.url()) === `home.${p.root}` && (await connect.isVisible().catch(() => false))) {
            asked = `the dock said “${(await flat(p.page.locator("#note"))).slice(0, 80)}”`;
            await connect.click().catch(() => {});
        }
        return false;
    }, 120000);
    return asked;
};
/**
 * Until `done()`: where the dock puts an app's approval page on top, what
 * the dock's bar over it says is kept and Approve is pressed ON THAT PAGE.
 */
const approvingInDock = async (p, what, done, timeout = 180000) => {
    const asked = [];
    let seen = null;
    await until(p, what, async () => {
        if (await done().catch(() => false)) return true;
        const f = dockApproval(p);
        const yes = f?.getByTestId("approve-yes");
        if (f && f !== seen && (await p.page.locator("#ask:not([hidden])").count()) && (await yes.isVisible().catch(() => false))) {
            seen = f;
            const bar = await flat(p.page.locator("#ask > header"));
            const question = await flat(f.locator("#decide")).catch(() => "");
            asked.push({ bar, question, app: hostOfUrl(f.url()).split(".")[0] });
            await p.page.screenshot({ path: `${shots}/${String(++shotNo).padStart(2, "0")}-${p.label}-dock-asked.png` }).catch(() => {});
            // (The wallet's page holds Approve for a moment after it comes into view.)
            await p.page.waitForTimeout(1500);
            await yes.click().catch(() => {});
        }
        return false;
    }, timeout);
    return asked;
};
// (The Bridge opens on its FRONT PAGE; the page with the send form and the person's transfers is one press from it.)
const bridgeFront = () => document.querySelector('main[data-testid="bridge"]')?.getAttribute("data-loaded") === "true";
const bridgeUp = () => document.querySelector('main[data-testid="bridge"]')?.getAttribute("data-loaded") === "true";
/** From the Bridge's front page in the dock to its Send page (already there: nothing). */
const toSendInDock = async (p) => {
    await until(p, "the Bridge's Send page did not come up in the dock", async () => {
        const f = dockFrame(p, "bridge");
        if (!f) return false;
        return f.evaluate(bridgeUp).catch(() => false);
    }, 90000);
};
const DOCK_AMOUNT = process.env.DOCK_AMOUNT ?? "3";

if (process.env.DOCK !== "0") {
    let tabA = [];
    await step("D1", `the dock of chain A opens as ${NAME.A} and lists the Wallet among the account's apps; the Bridge is in the store's list behind the App Store's icon, and “Add” puts it among them as Token Bridge; the Wallet, opened from the bar, runs in a frame and shows the account's tokens`, a, async (page) => {
        tabA = watchTab(a);
        const pressed = await enterDock(a);
        const before = Object.values(await dockApps(a));
        if (!before.includes("Wallet")) throw new Error(`the account's apps are ${before.join(", ")}: no Wallet`);
        await addToDock(a, "bridge");
        const names = Object.values(await dockApps(a));
        if (!names.includes("Token Bridge")) throw new Error(`with the Bridge added the account's apps are ${names.join(", ")}: no Token Bridge`);
        const who = await flat(page.locator("#me"));
        if (!who.includes(`@${NAME.A}`)) throw new Error(`the dock's header says ${who}`);
        const asked = await openInDock(a, "tokens", () => !!document.querySelector('[data-testid="token-row"]'));
        return `the dock: ${names.join(", ")}${pressed ? "; its Sign in was pressed once" : ""}; the Wallet: ${asked}; ${await snap(a, "dock-wallet")}`;
    });

    await step("D2", "the Bridge, opened from the dock: its page runs in a frame, signed in as the dock's account, without an account menu of its own (the dock shows the account), with the send form and the tokens to pay with", a, async (page) => {
        const asked = await openInDock(a, "bridge", bridgeFront);
        const front = dockFrame(a, "bridge");
        // (Its front page is the Send page: the form is there, and no network's card: those are the relay app's.)
        if (await front.locator('[data-testid="network-card"]').count()) throw new Error("the Token Bridge shows a network's card in the dock");
        await toSendInDock(a);
        const f = dockFrame(a, "bridge");
        const who = f.locator('[data-testid="whoami"]');
        await until(a, "the bridge's page in the dock does not know who is signed in", async () => (await who.count()) === 1 && (await who.innerText()).trim() === NAME.A, 60000);
        if (await who.isVisible()) throw new Error("the bridge's own account name and menu show inside the dock, beside the dock's");
        await f.locator('main [data-testid="send"]').waitFor({ timeout: T });
        // THE BRIDGE ASKS THE WALLET TO SEE THE BALANCES: in the dock the wallet's own page comes up on top, and the
        // bridge's call waits for it (no button to another page, nothing navigates).
        const let_ = f.locator('main [data-testid="ask-balances"]');
        let grant = "the bridge could see the balances already";
        if (await let_.count()) {
            await let_.click();
            const asked = await approvingInDock(a, "the tokens were not listed after the wallet let the bridge see them", async () => (await f.locator('main [data-testid="token-choice"]').count()) > 0);
            if (asked.length !== 1 || asked[0].app !== "tokens") throw new Error(`the dock showed ${asked.length} approval page(s): ${JSON.stringify(asked)}`);
            if (await f.locator('main [data-testid="needs-you"]').count()) throw new Error("the bridge's page in the dock offers a button to the wallet's page: in the dock the call waits");
            grant = `the dock over the wallet's page: “${asked[0].bar}”; the wallet asked “${asked[0].question.slice(0, 140)}”`;
        }
        await f.locator('main [data-testid="token-choice"], main [data-testid="send-token"]').first().waitFor({ timeout: 60000 });
        const state = await page.evaluate(() => ({ active: window.__home.active, open: window.__home.open }));
        if (state.active !== "bridge") throw new Error(`the dock says the app in front is ${state.active}`);
        if (hostOfUrl(page.url()) !== `home.${rootA}`) throw new Error(`the tab is at ${page.url()}`);
        return `${asked}; ${grant}; open in the dock: ${JSON.stringify(state.open)}; the address bar: ${page.url()}; ${await snap(a, "dock-bridge")}`;
    });

    let dockSent = false;
    await step("D3", `IN THE DOCK, A sends ${DOCK_AMOUNT} of token ${TOKEN} to ${NAME.B}@${rootB}: no window opens until the person presses Open in THE DOCK'S bar, which names the Bridge and chain B's bridge; chain B's window says who asks (chain A's bridge, through its home page) and who delivers there; the wallet's own approval page comes up on top INSIDE the dock; approved there, the page says Sent and then that it was delivered; the tab never left the dock`, a, async (page) => {
        const f = dockFrame(a, "bridge");
        const send = f.locator('main [data-testid="send"]');
        const choice = send.locator(`[data-testid="token-choice"][data-token="${TOKEN}"] input`);
        if (await choice.count()) await choice.check();
        else await send.locator('[data-testid="send-token"]').fill(TOKEN);
        await send.locator('[data-testid="send-amount"]').fill(DOCK_AMOUNT);
        await send.locator('[data-testid="send-to"]').fill(`${NAME.B}@${rootB}`);
        // (An earlier window of chain B from the steps above is closed: the dock opens one at a time, and it is the dock's.)
        if (a.check && !a.check.isClosed()) await a.check.close().catch(() => {});
        const tabs = a.context.pages().length;
        const from = tabA.length;
        // A network not sent to from this device before shows where it goes first, and asks on "Continue".
        const bar = page.locator("#bar:not([hidden])");
        const go = f.locator('main [data-testid="check-button"]');
        let first = false;
        /** Send (or, for a network new to this device, "Continue") until the dock's bar asks to open the window. */
        const askForWindow = async () => {
            await send.locator('[data-testid="send-button"]').click();
            await until(a, "neither the dock's bar nor the page's “Continue” showed after Send", async () => (await bar.isVisible().catch(() => false)) || (await go.isVisible().catch(() => false)), 60000);
            if (!(await bar.isVisible().catch(() => false))) {
                first = true;
                await go.click();
            }
            await bar.waitFor({ timeout: 30000 }).catch(async () => {
                throw new Error(`the dock's bar did not ask to open a window; the bridge's page says: ${(await said(send, 1000).catch(() => ({ text: "nothing" }))).text}`);
            });
        };
        // "NOT NOW" IN THE DOCK'S BAR: no window opens, and the bridge's page says so and that it can be asked again.
        await askForWindow();
        await page.click('#bar [data-do="outside-no"]');
        let refusedSays = "";
        await until(a, "after “Not now” the bridge's page does not say that the window was not opened", async () => {
            const note = await said(send, 1000).catch(() => null);
            refusedSays = note?.text ?? "";
            return !!note && note.bad && refusedSays === `${rootB}'s window was not opened. Press again when you want it.`;
        }, 30000).catch((e) => {
            throw new Error(`${e.message}; it says: ${refusedSays}`);
        });
        if (a.context.pages().length !== tabs) throw new Error("“Not now” in the dock's bar opened a window all the same");
        if (await f.locator('main [data-testid="send-receipt"]').count()) throw new Error("something was sent although the window was refused");
        // ASKED AGAIN, and this time opened.
        await askForWindow();
        const barSays = await flat(bar);
        if (!/\bBridge\b/.test(barSays) || !barSays.includes(`bridge.${rootB}`) || !/wants to open/.test(barSays)) throw new Error(`the dock's bar says: ${barSays}`);
        if (a.context.pages().length !== tabs) throw new Error("a window was opened before the person pressed Open in the dock's bar");
        const pageSays = (await said(send, 5000).catch(() => ({ text: "" }))).text;
        if (!pageSays.startsWith(`Press “Open” in the bar at the top to open ${rootB}'s window.`)) throw new Error(`while the dock asks, the bridge's page says: ${pageSays}`);
        const shotBar = await snap(a, "dock-bar");
        const [tab] = await Promise.all([a.context.waitForEvent("page", { timeout: 30000 }), page.click('#bar [data-do="outside-open"]')]).catch(() => {
            throw new Error("Open in the dock's bar opened no window");
        });
        tab.on("console", (m) => {
            a.log.push(`window console.${m.type()} ${m.text().slice(0, 300)}`);
            if (m.type() === "error") noteProblem(a.label, `dock window console.error ${m.text().slice(0, 300)}`);
        });
        tab.on("pageerror", (e) => noteProblem(a.label, `dock window pageerror ${e.message.slice(0, 300)}`));
        await equip(a, tab);
        a.check = tab;
        await tab.waitForURL(`${APP.B}/check.html`, { timeout: 30000 });
        // IN CHAIN B'S WINDOW: who asks is chain A's bridge, heard through chain A's home page; who delivers is the account signed in THERE.
        const what = tab.locator('[data-testid="check-what"]');
        await untilThere(a, "chain B's window does not show what is asked (it heard nothing through the dock)", async () => (await what.isVisible()) && (await flat(what)).startsWith("Can "), 90000);
        const site = await flat(tab.locator('[data-testid="check-site"]'));
        if (site !== `bridge.${rootA} (through home.${rootA})`) throw new Error(`chain B's window says the asker is: ${site}`);
        const as = await flat(tab.locator('[data-testid="check-as"]'));
        if (as !== `You are ${NAME.A} on ${rootB}. This account will deliver the transfer here.`) throw new Error(`chain B's window says who delivers as: ${as}`);
        // (The dock's origin has not been answered before by this account: one press.)
        const answerIt = tab.locator('[data-testid="check-answer-it"]');
        const answered = tab.locator('[data-testid="check-answer"]');
        let pressedAnswer = false;
        await untilThere(a, "chain B's window did not answer", async () => {
            if (await answered.isVisible().catch(() => false)) return true;
            if (!pressedAnswer && (await answerIt.isVisible().catch(() => false))) {
                pressedAnswer = true;
                await answerIt.click().catch(() => {});
            }
            return false;
        }, 90000);
        const answer = await flat(answered);
        if (!answer.startsWith(`Yes: ${NAME.B} can receive it here.`)) throw new Error(`chain B's window answered: ${answer}`);
        const shotWindow = await windowShot(a, "dock-asked");
        // BACK IN THE DOCK: for a network not sent to before its name is shown and "Send to it" pressed; then the wallet asks, ON TOP, inside the dock.
        await page.bringToFront();
        const toIt = f.locator('main [data-testid="send-to-it"]');
        const receipt = f.locator('main [data-testid="send-receipt"]');
        const asked = await approvingInDock(a, "the send did not finish in the dock", async () => {
            if (await toIt.isVisible().catch(() => false)) await toIt.click().catch(() => {});
            return (await receipt.count()) > 0;
        });
        if (asked.length !== 1) throw new Error(`the dock showed ${asked.length} approval page(s): ${JSON.stringify(asked)}`);
        if (asked[0].app !== "tokens" || !/\bWallet\b/.test(asked[0].bar) || !/@bridge\b.* wants to act through @tokens\b/.test(asked[0].bar)) throw new Error(`the dock's bar over the approval page says: ${asked[0].bar} (the page of ${asked[0].app})`);
        await page.waitForSelector("#ask", { state: "hidden", timeout: 30000 });
        dockSent = true;
        // DELIVERED, with no further press: chain B's window, still open, received it as the account signed in there.
        let told = "";
        const seen = new Set();
        await until(a, "the bridge's page in the dock does not say that it was delivered", async () => {
            const notes = (await send.locator('[data-testid="note"] p[role]').allInnerTexts().catch(() => [])).map((t) => t.replace(/\s+/g, " ").trim());
            for (const t of notes) seen.add(t);
            const there = await flat(tab.locator('[data-testid="post-said"]')).catch(() => "");
            if (there) seen.add(`window: ${there}`);
            told = notes.find((t) => t === `Delivered on ${rootB} by ${NAME.A}.`) ?? "";
            return !!told;
        }, WAIT).catch((e) => {
            throw new Error(`${e.message}; seen: ${[...seen].join(" | ")}`);
        });
        const moved = tabA.slice(from);
        if (moved.length || hostOfUrl(page.url()) !== `home.${rootA}`) throw new Error(`the tab left the dock: ${moved.join(", ") || page.url()}`);
        return `“Not now” in the dock's bar first: no window, and the page said “${refusedSays}”; then ${first ? "(first time from this device: “Continue” pressed) " : ""}the dock's bar: “${barSays}”; chain B's window: asker “${site}”, “${as}”, “${answer.slice(0, 60)}”${pressedAnswer ? " (on “Answer it”)" : " (answered by itself)"}; the dock over the wallet's page: “${asked[0].bar}”; the wallet asked “${asked[0].question.slice(0, 160)}”; then “${told}”; ${shotBar}; ${shotWindow}; ${await snap(a, "dock-delivered")}`;
    });

    await step("D4", `the dock of chain B, as ${NAME.B}: the Bridge opened from it shows what arrived; “Take into balance” is answered by the wallet's own page(s) on top inside the dock, and it is in the balance; the tab never left the dock`, b, async (page) => {
        if (!dockSent) throw new Error("nothing was sent from the dock in the step before");
        const went = watchTab(b);
        await enterDock(b);
        const from = went.length;
        await openInDock(b, "bridge", bridgeFront);
        await toSendInDock(b);
        const f = dockFrame(b, "bridge");
        const received = f.locator('main [data-testid="received"]');
        const rows = f.locator('main [data-testid="deposit"]');
        await until(b, `nothing arrived for ${NAME.B} in the dock's bridge`, async () => (await rows.count()) > 0, 120000);
        const row = await flat(rows.first().locator("p").first());
        await f.locator('main [data-testid="take"]').first().click();
        let note = null;
        const asked = await approvingInDock(b, "the press on “Take into balance” was not answered", async () => {
            note = await said(received, 1000).catch(() => null);
            return !!note && !(await page.locator("#ask:not([hidden])").count());
        });
        if (note.bad) throw new Error(`the take in the dock said: ${note.text}`);
        const moved = went.slice(from);
        if (moved.length || hostOfUrl(page.url()) !== `home.${rootB}`) throw new Error(`the tab left the dock: ${moved.join(", ") || page.url()}`);
        return `arrived: ${row}; the dock showed ${asked.length} approval page(s): ${asked.map((q) => `“${q.bar}” / “${q.question.slice(0, 120)}”`).join(" ; ") || "none"}; then: ${note.text}; ${await snap(b, "dock-taken")}`;
    });
    /** A person in the dock of a network, with the Bridge open and its "Let the bridge see your balances" there. */
    const toTheGrant = async (p) => {
        const went = watchTab(p);
        await enterDock(p);
        const from = went.length;
        await openInDock(p, "bridge", bridgeFront);
        await toSendInDock(p);
        const f = dockFrame(p, "bridge");
        const let_ = f.locator('main [data-testid="ask-balances"]');
        await let_.waitFor({ timeout: 60000 }).catch(() => {
            throw new Error("the bridge can see this account's balances already: there is nothing to ask in this step");
        });
        const stayed = () => {
            const moved = went.slice(from);
            if (moved.length || hostOfUrl(p.page.url()) !== `home.${p.root}`) throw new Error(`the tab left the dock: ${moved.join(", ") || p.page.url()}`);
        };
        return { f, let_, send: f.locator('main [data-testid="send"]'), stayed };
    };
    const NOT_LET_SAID = "You did not let the bridge see your balances: name the token by its name or its number.";

    await step("D5", `DECLINED IN THE DOCK: on chain A's dock as ${NAME.B} (who has an account there and never let the bridge see their balances), “Let the bridge see your balances” brings the wallet's own page up on top; Decline there: it comes down and the bridge's page says so in a plain sentence; asked again, the wallet does not put a refused app before the person again and the page says the same; the tab never left the dock`, b, async (page) => {
        const p = over(b, "A");
        const { f, let_, send, stayed } = await toTheGrant(p);
        await let_.click();
        await until(p, "the wallet's page did not come up on top inside the dock", async () => (await page.locator("#ask:not([hidden])").count()) > 0 && (await dockApproval(p)?.getByTestId("approve-no").isVisible().catch(() => false)), 120000);
        const approval = dockApproval(p);
        if (hostOfUrl(approval.url()) !== `tokens.${p.root}`) throw new Error(`the page on top is ${approval.url()}, not the wallet's`);
        const bar = await flat(page.locator("#ask > header"));
        const question = await flat(approval.locator("#decide"));
        await page.waitForTimeout(1500);
        await approval.getByTestId("approve-no").click();
        await page.waitForSelector("#ask", { state: "hidden", timeout: 30000 });
        let declined = null;
        await until(p, "after Decline the bridge's page says nothing", async () => ((declined = await said(send, 1000).catch(() => null)), !!declined), 60000);
        // (A plain sentence, and what the person can do instead: not a failure in red.)
        if (declined.text !== NOT_LET_SAID) throw new Error(`after Decline the bridge's page says: ${declined.text}`);
        if (await f.locator('main [data-testid="needs-you"]').count()) throw new Error("in the dock the bridge's page offers a button to the wallet's page");
        // ASKED AGAIN: the wallet's answer stands (it does not put a refused app before the person again): no page comes up.
        await let_.click();
        await page.waitForTimeout(4000);
        if (await page.locator("#ask:not([hidden])").count()) throw new Error("asked again after a refusal, the wallet's page came up again");
        const again = await said(send, 5000);
        if (again.text !== NOT_LET_SAID) throw new Error(`asked again after a refusal the bridge's page says: ${again.text}`);
        // WHERE TO CHANGE IT is said, by the wallet's own screen, and the link asks the dock for it: the Wallet's Settings come to the front.
        const way = await flat(f.locator('main [data-testid="said-no"]'));
        if (way !== "You said no to this. To allow it, open Wallet, Settings, and under “Apps that can read your balances” press Forget next to bridge. Then ask again here. Open Wallet's Settings") throw new Error(`after a no the page says: ${way}`);
        if ((await flat(let_)) !== "Ask again") throw new Error(`after a no the button reads: ${await flat(let_)}`);
        await f.locator('main [data-testid="wallet-settings"]').click();
        await until(p, "the dock did not bring the Wallet to the front", async () => (await page.evaluate(() => window.__home.active)) === "tokens", 30000);
        stayed();
        let settings = "";
        await until(p, "the Wallet's Settings did not show the card where it is changed", async () => {
            const connect = page.locator('#note:not([hidden]) [data-do="connect"]');
            if (await connect.isVisible().catch(() => false)) await connect.click().catch(() => {});
            settings = await flat(dockFrame(p, "tokens").locator('[data-testid="readers"]')).catch(() => "");
            return /Apps that can read your balances/.test(settings) && /bridge/.test(settings);
        }, 120000);
        if (!/You said no\. It is not asked about again until you forget this\./.test(settings)) throw new Error(`the wallet's card says: ${settings.slice(0, 300)}`);
        return `the dock over the wallet's page: “${bar}”; the wallet asked “${question.slice(0, 140)}”; declined: “${declined.text}”; asked again: no page, the same sentence; the way back: “${way.slice(0, 60)}…”, and its link brought up the Wallet's Settings with bridge listed as refused; ${await snap(b, "dock-declined")}`;
    });

    await step("D6", `GRANTED IN THE DOCK: on chain B's dock as ${NAME.A} (who has an account there and never let the bridge see their balances), “Let the bridge see your balances” brings the wallet's own page up on top; Approve there: it comes down, the button is gone and nothing is said of a refusal; the tab never left the dock`, a, async (page) => {
        const p = over(a, "B");
        const { f, let_, send, stayed } = await toTheGrant(p);
        await let_.click();
        const asked = await approvingInDock(p, "approved, the bridge's page still asks to see the balances", async () => (await let_.count()) === 0 && !(await page.locator("#ask:not([hidden])").count()));
        if (asked.length !== 1 || asked[0].app !== "tokens") throw new Error(`the dock showed ${asked.length} approval page(s): ${JSON.stringify(asked)}`);
        if (await f.locator('main [data-testid="needs-you"]').count()) throw new Error("in the dock the bridge's page offers a button to the wallet's page");
        const after = await said(send, 1500).catch(() => null);
        if (after && after.text === NOT_LET_SAID) throw new Error("approved, the bridge's page says the balances were not let");
        stayed();
        return `the dock over the wallet's page: “${asked[0].bar}”; the wallet asked “${asked[0].question.slice(0, 140)}”; approved: the button is gone; ${await snap(a, "dock-granted")}`;
    });

    // THE CASE A PERSON'S OWN FIRST USE IS: accounts made AT THE HOME PAGE (so no app's host has a session yet), a
    // network this device never sent to, everything from inside the dock. The other network's window opens signed
    // out; signing in there loads a new document in it, which must still hear the dock afterwards.
    const NEW = { A: `brc${rand()}`, B: `brd${rand()}` };
    const c = await person("A");
    const ca = { ...c, root: rootA, name: NEW.A };
    const cb = { ...c, root: rootB, name: NEW.B };
    /**
     * Signs a new account up from the dock's own Sign in, in a tab of its own of the person's browser: the sign-in
     * page's "Create an account", the sign-up service, its provider, the invite's own page, the vault's window, where
     * the passkey is made, and Home (signup-steps.mjs). THE PERSON'S PAGE ON THAT NETWORK IS THE VAULT'S WINDOW
     * (`p.page`), in the dock as the new account.
     */
    const signUpAtDock = async (p) => {
        const tab = await c.context.newPage();
        listen(c, tab);
        const visitor = { context: c.context, page: tab, ...(await equip(c, tab)), log: [], visited: [], hasPrf: true, handle: p.name };
        await tab.goto(`https://home.${p.root}/`);
        await tab.waitForSelector('#welcome:not([hidden]) [data-do="sign-in"]', { timeout: 60000 });
        await tab.click('#welcome:not([hidden]) [data-do="sign-in"]');
        await tab.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
        await tab.waitForSelector("#start-providers button", { timeout: 60000 });
        await tab.click("#start-providers button >> nth=0");
        await carryOn(visitor, p.name, { host: `home.${p.root}` });
        // (A sign-up for Home ends in Home: the invite's page, which says the account is made, is closed here.)
        await visitor.invitePage?.close().catch(() => {});
        p.page = visitor.page;
        p.cdp = visitor.cdp;
        p.authenticatorId = visitor.authenticatorId;
        if (p.page !== tab) listen(c, p.page);
        await until(p, `sign-up did not end in the dock as ${p.name}`, () => inDock(p), 60000);
        await p.page.waitForFunction(() => window.__home?.store?.read === true, null, { timeout: 60000 });
    };
    /** An app opened from the dock for the first time as the account. */
    const firstOpen = async (p, app, up) => {
        if (!(await inDock(p))) await enterDock(p);
        // (`openInDock` adds the app where it is not among the account's apps, and presses the dock's note where it shows.)
        await openInDock(p, app, up);
        return dockFrame(p, app);
    };

    await step("D7", `A PERSON'S OWN FIRST USE, all in the dock: ${NEW.A} signs up at chain A's HOME page and ${NEW.B} at chain B's (one person, one browser, a window on each; no app's host has a session); the Wallet shows the invite's gift; sends 2 to ${NEW.B}@${rootB} from the Bridge, a network this device never sent to; chain B's window opens NOT SIGNED IN, names the token in its question, and after “Sign in” there (a new document in that window) it answers and still DELIVERS: the page says so`, c, async () => {
        await signUpAtDock(ca);
        await signUpAtDock(cb);
        // ONE PERSON, ONE BROWSER, A WINDOW ON EACH NETWORK: the person goes on in the window their account on chain A
        // was made in (the dock of chain A); the window of chain B's sign-up stays, in chain B's dock. Another tab of
        // this browser is given the passkeys of both.
        const page = ca.page;
        c.page = page;
        Object.assign(c, { cdp: ca.cdp, authenticatorId: ca.authenticatorId, there: { cdp: cb.cdp, authenticatorId: cb.authenticatorId } });
        // Something to send: the invite's gift, which the sign-up took (gofractally/psibase#2532): the Wallet inside
        // the dock shows it as the account's own.
        const w = await firstOpen(ca, "tokens", () => !!document.querySelector('[data-testid="token-row"], [data-testid="tabbar"]') && !/Log in to continue/.test(document.body.innerText));
        const row = w.locator('[data-testid="token-row"]').first();
        if (await row.isVisible().catch(() => false)) await row.click().catch(() => {});
        await w.locator('main [data-testid="token-balance"]').getByText("100.0000", { exact: true }).waitFor({ timeout: 90000 });
        // The Bridge: the balances grant, then the send.
        await firstOpen(ca, "bridge", bridgeFront);
        await toSendInDock(ca);
        const f = dockFrame(ca, "bridge");
        const send = f.locator('main [data-testid="send"]');
        const let_ = f.locator('main [data-testid="ask-balances"]');
        await f.locator('main [data-testid="token-choice"], main [data-testid="send-token"], main [data-testid="ask-balances"]').first().waitFor({ timeout: 60000 });
        if (await let_.count()) {
            await let_.click();
            await approvingInDock(ca, "the tokens were not listed after the wallet let the bridge see them", async () => (await let_.count()) === 0 && !(await page.locator("#ask:not([hidden])").count()));
        }
        const choice = send.locator(`[data-testid="token-choice"][data-token="${PSI_A}"] input`);
        await choice.waitFor({ timeout: 60000 });
        await choice.check();
        await send.locator('[data-testid="send-amount"]').fill("2");
        await send.locator('[data-testid="send-to"]').fill(`${NEW.B}@${rootB}`);
        await send.locator('[data-testid="send-button"]').click();
        // NEW TO THIS DEVICE: where it goes is shown first; "Continue" asks the dock for the window.
        const go = f.locator('main [data-testid="check-button"]');
        await go.waitFor({ timeout: 60000 });
        const first = await flat(f.locator('main [data-testid="where-first"]'));
        if (first !== `You have not sent to ${rootB} before. Check the name: anyone can run a network with a name close to one you know.`) throw new Error(`the first-time warning reads: ${first}`);
        await go.click();
        await page.locator("#bar:not([hidden])").waitFor({ timeout: 30000 });
        const [tab] = await Promise.all([c.context.waitForEvent("page", { timeout: 30000 }), page.click('#bar [data-do="outside-open"]')]);
        tab.on("console", (m) => m.type() === "error" && noteProblem("C", `dock window console.error ${m.text().slice(0, 300)}`));
        tab.on("pageerror", (e) => noteProblem("C", `dock window pageerror ${e.message.slice(0, 300)}`));
        await equip(c, tab);
        c.check = tab;
        await tab.waitForURL(`${APP.B}/check.html`, { timeout: 30000 });
        // SIGNED OUT THERE: the question is shown with the token's name, and "Sign in" is offered.
        const what = tab.locator('[data-testid="check-what"]');
        const signIn = tab.locator('[data-testid="check-sign-in"]');
        await untilThere(c, "chain B's window does not show the question and “Sign in”", async () => (await what.isVisible()) && (await flat(what)).startsWith("Can ") && (await signIn.isVisible()), 90000);
        const asks = await flat(what);
        // (By the token's name: what its home network calls it, or, once it has a form on chain B, its name there.)
        if (!new RegExp(`^Can ${NEW.A} send 2\\.0000 (psi|bridge\\.[a-z0-9]+-psi) to ${NEW.B} here\\?$`).test(asks)) throw new Error(`chain B's window asks: ${asks}`);
        const from = await flat(tab.locator('[data-testid="check-from"]'));
        if (!/^From [a-z0-9-]+$/.test(from)) throw new Error(`where it would come from reads: ${from}`);
        // SIGN IN THERE: the window leaves for the network's sign-in page and comes back as the account there.
        await signIn.click();
        const answered = tab.locator('[data-testid="check-answer"]');
        const answerIt = tab.locator('[data-testid="check-answer-it"]');
        let left = false, pressedAnswer = false;
        await untilThere(c, "after the sign-in chain B's window did not answer", async () => {
            if (hostOfUrl(tab.url()) !== `bridge.${rootB}`) left = true;
            if (hostOfUrl(tab.url()) !== `bridge.${rootB}`) return false;
            if ((await answered.isVisible().catch(() => false)) && /^(Yes|No)/.test(await flat(answered).catch(() => ""))) return true;
            if (!pressedAnswer && (await answerIt.isVisible().catch(() => false))) {
                pressedAnswer = true;
                await answerIt.click().catch(() => {});
            }
            return false;
        }, 180000);
        if (!left) throw new Error("the window did not leave for the sign-in page: this step is about the document that comes back");
        const as = await flat(tab.locator('[data-testid="check-as"]'));
        if (as !== `You are ${NEW.B} on ${rootB}. This account will deliver the transfer here.`) throw new Error(`chain B's window says who delivers as: ${as}`);
        const differs = await flat(tab.locator('[data-testid="check-differs"]'));
        if (differs !== `It was sent by ${NEW.A} on ${rootA}. Here you are ${NEW.B}: each network has its own accounts, so that is normal.`) throw new Error(`chain B's window says of the two names: ${differs}`);
        const answer = await flat(answered);
        if (!answer.startsWith(`Yes: ${NEW.B} can receive it here.`)) throw new Error(`chain B's window answered: ${answer}`);
        // BACK IN THE DOCK: "Send to it", the wallet's page on top, and then DELIVERED, with no further press.
        await page.bringToFront();
        const toIt = f.locator('main [data-testid="send-to-it"]');
        const receipt = f.locator('main [data-testid="send-receipt"]');
        await approvingInDock(ca, "the send did not finish in the dock", async () => {
            if (await toIt.isVisible().catch(() => false)) await toIt.click().catch(() => {});
            return (await receipt.count()) > 0;
        });
        const seen = new Set();
        let told = "";
        await until(ca, "the bridge's page in the dock does not say that it was delivered", async () => {
            const notes = (await send.locator('[data-testid="note"] p[role]').allInnerTexts().catch(() => [])).map((t) => t.replace(/\s+/g, " ").trim());
            for (const t of notes) seen.add(t);
            told = notes.find((t) => t === `Delivered on ${rootB} by ${NEW.B}.`) ?? "";
            return !!told;
        }, WAIT).catch(async (e) => {
            throw new Error(`${e.message}; seen: ${[...seen].join(" | ")}; chain B's window now: ${(await flat(tab.locator("body")).catch(() => "closed")).slice(0, 400)}`);
        });
        return `chain B's window, signed out: “${asks}”, “${from}”; after “Sign in” there: “${as}” “${differs.slice(0, 60)}…” “${answer.slice(0, 50)}”${pressedAnswer ? " (on “Answer it”)" : ""}; then “${told}”; ${await windowShot(c, "first-use")}`;
    });

    /** The wallet's page comes up on top in the dock of `p`; Decline is pressed ON IT; it comes down. What the dock's bar and the page said. */
    const declineInDock = async (p) => {
        const page = p.page;
        await until(p, "the wallet's page did not come up on top inside the dock", async () => (await page.locator("#ask:not([hidden])").count()) > 0 && (await dockApproval(p)?.getByTestId("approve-no").isVisible().catch(() => false)), 120000);
        const approval = dockApproval(p);
        const question = await flat(approval.locator("#decide"));
        await page.waitForTimeout(1500);
        await approval.getByTestId("approve-no").click();
        await page.waitForSelector("#ask", { state: "hidden", timeout: 30000 });
        return question;
    };

    await step("D8", `DECLINED ON THE WALLET'S PAGE, IN THE DOCK, AND ASKED AGAIN: (a) a payment: ${NEW.A} sends 1 more to ${NEW.B}@${rootB} and declines the wallet's question: nothing is sent and the page says so; Send again brings the wallet's page up AGAIN (a payment is asked anew each time), approved, delivered; (b) holding a token: on chain B's dock ${NEW.B} presses “Take into balance” for the token never held, declines: nothing is taken and the page says so; pressed again the wallet asks AGAIN, approved, and it is in the balance`, c, async () => {
        // (The person's window on chain A; from (b) on, their window on chain B: `there`.)
        const page = ca.page;
        const there = cb.page;
        // (a) THE PAYMENT, on chain A's dock; chain B's window from the step before is still open and known.
        if (!(await inDock(ca))) await enterDock(ca);
        await openInDock(ca, "bridge", bridgeFront);
        await toSendInDock(ca);
        const f = dockFrame(ca, "bridge");
        const send = f.locator('main [data-testid="send"]');
        const choice = send.locator(`[data-testid="token-choice"][data-token="${PSI_A}"] input`);
        await choice.waitFor({ timeout: 60000 });
        const fill = async () => {
            await choice.check();
            await send.locator('[data-testid="send-amount"]').fill("1");
            await send.locator('[data-testid="send-to"]').fill(`${NEW.B}@${rootB}`);
            await send.locator('[data-testid="send-button"]').click();
            // (Should the window have been closed, the dock asks again and it is opened.)
            const bar = page.locator('#bar:not([hidden]) [data-do="outside-open"]');
            if (await bar.isVisible({ timeout: 4000 }).catch(() => false)) {
                const [tab] = await Promise.all([c.context.waitForEvent("page", { timeout: 30000 }), bar.click()]);
                await equip(c, tab);
                c.check = tab;
            }
        };
        const sentBefore = await f.locator('main [data-testid="sent-row"]').count();
        await fill();
        const askedPayment = await declineInDock(ca);
        let declined = null;
        await until(ca, "after Decline the bridge's page says nothing", async () => ((declined = await said(send, 1000).catch(() => null)), !!declined && !/Waiting for|Press “Open”/.test(declined.text)), 60000);
        if (/needs-user/.test(declined.text) || (await f.locator('main [data-testid="needs-you"]').count())) throw new Error(`after Decline the page says: ${declined.text}`);
        if (await f.locator('main [data-testid="send-receipt"]').count()) throw new Error("declined, and something was sent");
        await page.waitForTimeout(1500);
        if ((await f.locator('main [data-testid="sent-row"]').count()) !== sentBefore) throw new Error("declined, and a transfer is listed under Sent");
        // AGAIN: the wallet's page comes up again, and approved it goes.
        await fill();
        const again = await approvingInDock(ca, "asked again, the send did not finish", async () => (await f.locator('main [data-testid="send-receipt"]').count()) > 0);
        if (again.length !== 1 || again[0].app !== "tokens") throw new Error(`asked again, the dock showed ${again.length} approval page(s)`);
        await until(ca, "the second send was not delivered", async () => (await send.locator('[data-testid="note"] p[role]').allInnerTexts().catch(() => [])).some((t) => t.replace(/\s+/g, " ").trim() === `Delivered on ${rootB} by ${NEW.B}.`), WAIT);

        // (b) HOLDING A TOKEN, on chain B's dock: what arrived for the account that never held it.
        await firstOpen(cb, "bridge", bridgeFront);
        await toSendInDock(cb);
        const fb = dockFrame(cb, "bridge");
        const received = fb.locator('main [data-testid="received"]');
        const take = fb.locator('main [data-testid="take"]').first();
        await until(cb, `nothing arrived for ${NEW.B}`, async () => (await fb.locator('main [data-testid="deposit"]').count()) > 0, 120000);
        const row = await flat(fb.locator('main [data-testid="deposit"]').first().locator("p").first());
        await take.click();
        const askedHold = await declineInDock(cb);
        if (!/hold/i.test(askedHold)) throw new Error(`the wallet's first question for a token never held is: ${askedHold}`);
        let notTaken = null;
        await until(cb, "after Decline the bridge's page says nothing", async () => ((notTaken = await said(received, 1000).catch(() => null)), !!notTaken), 60000);
        if (/needs-user/.test(notTaken.text) || /is in your balance/.test(notTaken.text)) throw new Error(`after Decline the page says: ${notTaken.text}`);
        if (!(await fb.locator('main [data-testid="deposit"]').count())) throw new Error("declined, and what arrived is no longer listed");
        // AGAIN: asked anew (to hold it, then to move it), approved, taken.
        await take.click();
        let note = null;
        const asks = await approvingInDock(cb, "asked again, the take was not answered", async () => {
            note = await said(received, 1000).catch(() => null);
            return !!note && /is in your balance\.$/.test(note.text) && !(await there.locator("#ask:not([hidden])").count());
        });
        if (asks.length < 1) throw new Error("asked again after a declined acceptance, the wallet's page did not come up");
        return `(a) the wallet asked “${askedPayment.slice(0, 110)}”; declined: the page says “${declined.text}”, nothing sent; again: asked again, approved, delivered. (b) arrived “${row}”; the wallet asked “${askedHold.slice(0, 110)}”; declined: “${notTaken.text}”; again: ${asks.length} page(s) on top, then “${note.text}”; ${await snap(c, "dock-declined-then-approved")}`;
    });

}

console.log("\n== Problems seen on the pages (console errors, page errors, HTTP >= 400) ==");
const counted = new Map();
for (const l of problems) counted.set(l, (counted.get(l) ?? 0) + 1);
if (!counted.size) console.log("none");
for (const [l, n] of counted) console.log(`${n > 1 ? n + "x " : ""}${l}`);

const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length} passed, ${failed.length} failed${failed.length ? ": " + failed.map((r) => r.id).join(", ") : ""}`);
console.log(`accounts: ${NAME.A} on chain A (${rootA}), ${NAME.B} on chain B (${rootB}); token ${TOKEN}${wrappedName ? `, on B “${wrappedName}”` : ""}; screenshots in ${shots}`);
await browser.close();
process.exit(failed.length ? 1 : 0);
