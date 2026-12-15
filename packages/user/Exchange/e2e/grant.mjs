// The read grant in a BROWSER, end to end (gofractally/psibase#2404;
// Tokens/APP-READ-GRANT.md, LIVE-CHECKLIST.md steps 7 to 12): the
// exchange's page calls the exchange's client plugin, which calls the
// WALLET's client plugin (tokens), a plugin that no page has opened. A new
// person signs up with a virtual passkey, is shown the wallet's sentence and
// one button on the exchange's page, goes to the wallet's approval page in
// the same tab, says no, has the wallet forget that, says yes, and the exchange
// shows what the grant gives; then revokes it in the wallet's Settings.
//
// THE SAFETY RULE is held here in the browser too: every request the
// exchange's page, the supervisor's frame and the host's shared worker make
// once the grant is given is recorded (HTTP and the event socket's frames),
// and none that goes anywhere but the wallet's own service carries a
// balance, a token known only through the grant, or an acceptance.
//
// The chain is a RUNNING one with Exchange, Tokens and (for the token
// known only through the grant) TestIssuers installed. The script makes what
// it needs with accounts of fresh random names: a maker (by the command
// line), three tokens, and two markets:
//   NOT   <t1> / <t2>    the person holds and accepted neither
//   YOURS <t3> / PSI     the person holds PSI (they accept it and claim the welcome payment: G1.1)
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   PSIBASE_HOST=<host> PSIBASE=<build>/rust/release/psibase CHAIN_DIR=<chain dir> \
//   node grant.mjs <port> [name]
//
// Environment:
//   SHOTS    where screenshots go (default /tmp/exchange-grant-shots)
//   CONSOLE  a file: everything every page, frame and worker said
//   CHROME   the browser to run (default: Chrome for Testing 1255)
//
// Every step asserts what a page SHOWS and prints PASS or FAIL; console
// errors, page errors and HTTP >= 400 are listed at the end.
import { appendFileSync } from "node:fs";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { findCli } from "../../Tokens/ui/e2e/chain-cli.mjs";
import { claimWelcome } from "../../Tokens/ui/e2e/welcome.mjs";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const rand = (n = 6) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: node grant.mjs <port> [name]   (the port of the chain under test: there is no default)");
    process.exit(2);
}
const A = process.argv[3] ?? `gra${rand()}`;
const MAKER = `grm${rand()}`;
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
const site = (app) => `https://${app}.${root}`;
const HOME = `${site("exchange")}/`;
const WALLET = site("tokens");
const cli = findCli(port);
if (!cli) {
    console.error("no command-line client: PSIBASE and CHAIN_DIR name the client and the node's directory");
    process.exit(2);
}
const shots = process.env.SHOTS ?? "/tmp/exchange-grant-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true, args: ["--disable-features=LocalNetworkAccessChecks"] });
const context = await browser.newContext({ viewport: { width: 1440, height: 1000 } });

// ---------------------------------------------------------------------
// What is heard and what is sent

const problems = [];
const log = [];
const heard = (line) => {
    log.push(line);
    if (process.env.CONSOLE) appendFileSync(process.env.CONSOLE, `${new Date().toISOString().slice(11, 23)} ${line}\n`);
};
/** Every request of every page, frame and worker of the browser: `{ who, url, body }`, in order. */
const sent = [];
const record = (who, url, body) => sent.push({ who, url, body: body ?? "" });
const authenticator = {
    protocol: "ctap2",
    ctap2Version: "ctap2_1",
    transport: "internal",
    hasResidentKey: true,
    hasUserVerification: true,
    isUserVerified: true,
    hasPrf: true,
    hasLargeBlob: true,
    automaticPresenceSimulation: true,
};
const watch = (page) => {
    page.on("console", (m) => {
        const text = m.text();
        heard(`console.${m.type()} ${text.slice(0, process.env.CONSOLE ? 4000 : 300)}`);
        if (m.type() === "error") problems.push(`console.error ${text.slice(0, 300)}`);
    });
    page.on("pageerror", (e) => {
        heard(`pageerror ${e.message.slice(0, 300)}`);
        problems.push(`pageerror ${e.message.slice(0, 300)}`);
    });
    page.on("response", (r) => {
        if (r.status() >= 400) problems.push(`http ${r.status()} ${r.request().method()} ${r.url().slice(0, 160)}`);
    });
    // Pages and their frames (the supervisor's frame among them).
    page.on("request", (r) => record("page", r.url(), r.postData() ?? ""));
    page.on("websocket", (ws) => {
        record("page", ws.url(), "");
        ws.on("framesent", (f) => record("page", ws.url(), typeof f.payload === "string" ? f.payload : Buffer.from(f.payload).toString("latin1")));
    });
};
context.on("page", watch);

// The host of client plugins runs in a SHARED WORKER of the supervisor's
// origin (Supervisor ui/src/host/worker.ts): its requests are no page's.
// They are heard over the browser's own debugging session.
const wire = await browser.newBrowserCDPSession();
const workers = new Map();
let wireId = 0;
const toWorker = (sessionId, method, params = {}) => wire.send("Target.sendMessageToTarget", { sessionId, message: JSON.stringify({ id: ++wireId, method, params }) }).catch(() => {});
wire.on("Target.targetCreated", async ({ targetInfo }) => {
    if (targetInfo.type !== "shared_worker" || workers.has(targetInfo.targetId)) return;
    workers.set(targetInfo.targetId, "");
    try {
        const { sessionId } = await wire.send("Target.attachToTarget", { targetId: targetInfo.targetId, flatten: false });
        workers.set(targetInfo.targetId, sessionId);
        await toWorker(sessionId, "Network.enable");
        await toWorker(sessionId, "Runtime.enable");
    } catch {
        // The worker ended before it could be heard.
    }
});
const sockets = new Map();
wire.on("Target.receivedMessageFromTarget", ({ message }) => {
    let m;
    try {
        m = JSON.parse(message);
    } catch {
        return;
    }
    const p = m.params ?? {};
    if (m.method === "Network.requestWillBeSent") record("worker", p.request.url, p.request.postData ?? "");
    else if (m.method === "Network.webSocketCreated") {
        sockets.set(p.requestId, p.url);
        record("worker", p.url, "");
    } else if (m.method === "Network.webSocketFrameSent") {
        const data = p.response?.payloadData ?? "";
        // A binary frame comes in base64.
        record("worker", sockets.get(p.requestId) ?? "ws:", p.response?.opcode === 2 ? Buffer.from(data, "base64").toString("latin1") : data);
    } else if (m.method === "Network.responseReceived") {
        if (p.response.status >= 400) problems.push(`http ${p.response.status} (worker) ${p.response.url.slice(0, 160)}`);
    } else if (m.method === "Runtime.consoleAPICalled") {
        const text = (p.args ?? []).map((a) => a.value ?? a.description ?? "").join(" ");
        heard(`worker.${p.type} ${text.slice(0, process.env.CONSOLE ? 4000 : 300)}`);
        if (p.type === "error") problems.push(`console.error (worker) ${text.slice(0, 300)}`);
    }
});
await wire.send("Target.setDiscoverTargets", { discover: true });
// A worker that is listened to and is started again (its last page left and
// another came: every navigation here) WAITS for its listener before it
// runs anything. It is told to go on, whenever it may be waiting.
setInterval(() => {
    for (const sessionId of workers.values()) if (sessionId) void toWorker(sessionId, "Runtime.runIfWaitingForDebugger");
}, 50).unref();

const page = await context.newPage();
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", { options: authenticator });
/** Another tab of the same person: it has the same passkeys. */
const equip = async (other) => {
    const session = await context.newCDPSession(other);
    await session.send("WebAuthn.enable");
    const added = await session.send("WebAuthn.addVirtualAuthenticator", { options: authenticator });
    const { credentials } = await cdp.send("WebAuthn.getCredentials", { authenticatorId });
    for (const credential of credentials) await session.send("WebAuthn.addCredential", { authenticatorId: added.authenticatorId, credential }).catch(() => {});
};

// ---------------------------------------------------------------------
// Steps

let shotNo = 0;
const snap = async (name, of = page) => {
    await of.waitForTimeout(400);
    const file = `${shots}/${String(++shotNo).padStart(2, "0")}-${name}.png`;
    await of.screenshot({ path: file, fullPage: true }).catch(() => {});
    return file;
};
const results = [];
const step = async (id, label, fn) => {
    if (process.env.CONSOLE) appendFileSync(process.env.CONSOLE, `==== ${id} ${label}\n`);
    try {
        const out = await fn();
        results.push({ id, ok: true });
        console.log(`PASS ${id} ${label}${out ? " — " + out : ""}`);
        return true;
    } catch (e) {
        const msg = String(e.message).split("\n")[0].slice(0, 900);
        results.push({ id, ok: false });
        console.log(`FAIL ${id} ${label} — ${msg}`);
        for (const open of context.pages()) {
            const file = `${shots}/fail-${id}-${context.pages().indexOf(open)}.png`;
            await open.screenshot({ path: file, fullPage: true }).catch(() => {});
            console.log(`     at ${open.url()}  (${file})`);
        }
        for (const l of [...new Set(log)].slice(-8)) console.log("     " + l);
        // A tab a failed step left open is not the next step's.
        for (const open of context.pages()) if (open !== page) await open.close().catch(() => {});
        return false;
    }
};
const T = 30000;
const must = (ok, why) => {
    if (!ok) throw new Error(why);
};
const finish = async (code) => {
    const failed = results.filter((r) => !r.ok).length;
    console.log(`\n${results.length - failed} passed, ${failed} failed`);
    const distinct = [...new Set(problems)];
    console.log(distinct.length ? `console errors, page errors, HTTP >= 400 (${distinct.length}):` : "no console error, no page error, no HTTP >= 400");
    for (const p of distinct) console.log("  " + p);
    await browser.close();
    process.exit(code ?? (failed ? 1 : 0));
};

const text = (selector, of = page) => of.evaluate((s) => (document.querySelector(s)?.textContent ?? "").replace(/\s+/g, " ").trim(), selector);
const until = (selector, wanted, timeout = T, of = page) =>
    of.waitForFunction(([s, w]) => (document.querySelector(s)?.textContent ?? "").includes(w), [selector, wanted], { timeout });
/** The exchange's page asks its own plugin: `{ ok, value }` or `{ ok: false, error }` with the failure's text as it came. */
const plugin = (method, args = {}) =>
    page.evaluate(
        async ([m, a]) => {
            const got = await (await import("/common/common-lib.js")).clientPlugin().attempt(m, a);
            return got.ok ? { ok: true, value: got.value } : { ok: false, error: String(got.error?.message ?? got.error) };
        },
        [method, args],
    );
/** The exchange's page, open at a market, drawn, and as the person. */
const open = async (market) => {
    await page.goto(market ? `${HOME}?market=${market}` : HOME);
    await until("#account-name", "@" + A, 60000);
    if (market) await page.waitForFunction((m) => document.querySelector("#market-select")?.value === String(m), market, { timeout: 60000 });
    await page.waitForSelector("#ticket-content form", { timeout: 60000 });
};
const accessLine = () => page.evaluate(() => { const el = document.querySelector("#access-line"); return el && !el.hidden ? el.textContent.replace(/\s+/g, " ").trim() : ""; });
const ticket = () => text("#ticket-content");
const toast = () => text("#toast");

// ---------------------------------------------------------------------
// G0: what the chain needs (the command line; no page)

const own = (account) => ({ trustee: account, beneficiary: account, kind: 0, tag: "" });
const trading = (account) => ({ trustee: "exchange", beneficiary: account, kind: 16, tag: "" });
const q = (value) => ({ value });
const tokens = (sender, method, data) => ({ sender, service: "tokens", method, data });
const transfer = (sender, token, from, to, units, memo = "test") => tokens(sender, "transfer", { token_id: token, from, to, amount: q(units), memo, data: "", flags: 0, terms: 0 });
const exchange = (sender, method, data) => ({ sender, service: "exchange", method, data });
/** What the person is given beyond a sign-up's own PSI, so that their balance is a figure nothing else is: 23.4567 PSI. */
const EXTRA = 234_567;

let PSI = 0;
let t1 = 0, t2 = 0, t3 = 0;
let NOT = 0, YOURS = 0;
/** The token of the example issuer `fee-issuer` (TestIssuers): no market has it; 0 where the package is not there. */
let FEE = 0;
const set = await step("G0", "the chain has what the walk needs: a maker, three tokens, a market of two the person has nothing of and a market of PSI", async () => {
    PSI = cli.networkToken();
    must(PSI > 0, "the chain has no network token (not booted with Genesis)");
    cli.account(MAKER);
    const make = (precision) => Number(cli.pushed([tokens(MAKER, "create", { precision, max_issued: q(10 ** 15) })], "tokens", "create"));
    t1 = make(8);
    t2 = make(4);
    t3 = make(8);
    must(t1 > 0 && t2 > 0 && t3 > 0, `the tokens were not made: ${t1}, ${t2}, ${t3}`);
    cli.push([t1, t2, t3].map((token) => tokens(MAKER, "mint", { token_id: token, amount: q(10 ** 12), memo: "test" })));
    // Firm tokens (the issuer gives up taking, freezing and cancelling), as the exchange's own test makes them.
    cli.push([t1, t2, t3].flatMap((token) => [0, 1, 2].map((index) => tokens(MAKER, "setTokenConf", { token_id: token, index, enabled: true }))));
    cli.push([t1, t2, t3, PSI].map((token) => exchange(MAKER, "offer", { token })));
    cli.push([
        transfer(MAKER, t1, own(MAKER), trading(MAKER), 5 * 10 ** 9, "deposit"),
        transfer(MAKER, t2, own(MAKER), trading(MAKER), 5 * 10 ** 10, "deposit"),
        transfer(MAKER, t3, own(MAKER), trading(MAKER), 5 * 10 ** 9, "deposit"),
        transfer(MAKER, PSI, own(MAKER), trading(MAKER), 500_000, "deposit"),
    ]);
    const market = (base, quote, baseAmount, quoteAmount) =>
        Number(cli.pushed([exchange(MAKER, "create", { base, quote, base_amount: baseAmount, quote_amount: quoteAmount, base_lot: 10_000, quote_tick: 1 })], "exchange", "create"));
    NOT = market(t1, t2, 200_000_000, 1_300_000_000);
    YOURS = market(t3, PSI, 200_000_000, 400_000);
    must(NOT > 0 && YOURS > NOT, `the markets were not made: ${NOT}, ${YOURS}`);
    try {
        FEE = Number(cli.pushed([{ sender: "prod", service: "fee-issuer", method: "getToken", data: {} }], "fee-issuer", "getToken")) || 0;
    } catch {
        FEE = 0;
    }
    return `maker ${MAKER}; tokens #${t1}, #${t2}, #${t3}, PSI is #${PSI}; markets #${NOT} (#${t1}/#${t2}) and #${YOURS} (#${t3}/PSI); fee-issuer's token: ${FEE || "none (TestIssuers not installed or issuers.mjs not run)"}`;
});
if (!set) await finish(1);

// ---------------------------------------------------------------------
// G1: the person

const visible = (sel, of = page) => of.locator(sel).isVisible().catch(() => false);
/** Signs up through whatever the sign-in framework shows, until the browser is back at the exchange. (As terms.mjs's.) */
const signUp = async (name) => {
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    await page.waitForSelector("#start-providers button", { timeout: 60000 });
    await page.click("#start-providers button >> nth=0");
    const end = Date.now() + 90000;
    const did = new Set();
    const once = async (what, run) => {
        if (did.has(what)) return;
        did.add(what);
        await run();
    };
    while (new URL(page.url()).host !== `exchange.${root}`) {
        if (Date.now() > end) throw new Error(`sign-up did not come back to the exchange; did: ${[...did].join(", ")}; at ${page.url()}`);
        const host = new URL(page.url()).host;
        if (await visible("#login")) await once("login", async () => { await page.fill("#login", name); await page.click("#approve"); });
        else if (await visible("#acct-create:not([disabled])")) await once("create", () => page.click("#acct-create"));
        else if (host.startsWith("x-signup.") && (await visible("#providers button"))) await once("provider", () => page.click("#providers button >> nth=0"));
        else if (host.startsWith("x-signup.") && (await visible("#form:not([hidden]) #create")))
            await once("name", async () => {
                if ((await page.inputValue("#handle")) !== name) await page.fill("#handle", name);
                await page.waitForSelector("#create:not([disabled])", { timeout: T });
                await page.click("#create");
            });
        else if (await visible("#fb-keep:not([hidden]) #fb-kept")) await once("kept", () => page.click("#fb-kept"));
        await page.waitForTimeout(250);
    }
};
/** Answers what the sign-in framework puts in the way on a page of another app (the wallet's), if anything. */
const throughPrompts = async (of, ready, timeout = 60000) => {
    const seen = [];
    const end = Date.now() + timeout;
    while (!(await ready().catch(() => false))) {
        if (Date.now() > end) throw new Error(`not reached; at ${of.url()}; answered: ${seen.join(", ") || "nothing"}; shows: ${(await of.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300)}`);
        answer: for (const frame of of.frames()) {
            for (const name of [/^Continue as /, /^Trust .* app$/]) {
                const button = frame.getByRole("button", { name }).first();
                if (await button.isVisible().catch(() => false)) {
                    seen.push(`"${(await button.innerText()).trim()}"`);
                    await button.click().catch(() => {});
                    break answer;
                }
            }
        }
        await of.waitForTimeout(300);
    }
    return [...new Set(seen)];
};

const signed = await step("G1", "a new person signs up from the exchange's own address with a passkey and is back at the exchange as that account", async () => {
    await page.goto(HOME);
    await signUp(A);
    await until("#account-name", "@" + A, 60000);
    return `${A}; ${await snap("signed-up")}`;
});
if (!signed) await finish(1);
// A SIGN-UP ACCEPTS NOTHING FOR THE ACCOUNT (gofractally/psibase#2404):
// the person's 100.0000 PSI wait, held by genesis, and their own balance
// is 0. A deposit is paid from the balance, so the person accepts PSI and
// claims the welcome payment first, in the wallet, as a person does, and
// chooses to take PSI in automatically (wallet.mjs asserts what the wallet
// shows before). Only then does what the maker sends them land.
const claimed = await step("G1.1", "the person opens the wallet, accepts PSI and claims the welcome payment there: 100.0000 of their own; then the maker's 23.4567 PSI lands", async () => {
    const said = await claimWelcome(page, { root, psi: PSI });
    // A balance nothing else is: the welcome payment and 23.4567 more.
    cli.push([transfer(MAKER, PSI, own(MAKER), own(A), EXTRA, "for the walk")]);
    await page.locator('main [data-testid="token-balance"]').getByText("123.4567", { exact: true }).waitFor({ timeout: T });
    return `${said}; ${await snap("welcome-claimed")}`;
});
if (!claimed) await finish(1);

// ---------------------------------------------------------------------
// D1: a deposit, as a person makes one: the exchange's ticket leads to the
// wallet's /deposit page, the person confirms there, and is brought back.

await step("D1", "a DEPOSIT as a person makes it: the Deposit ticket of PSI with an amount is SENT from the exchange's page; the wallet must ask, so the page shows the wallet's sentence and one button; approved on the wallet's approval page, the wallet leads back and the same deposit goes through by itself; the exchange shows the trading balance", async () => {
    await open(YOURS);
    await page.click('[data-ticket="deposit"]');
    await page.waitForSelector('#ticket-content form[data-kind="deposit"]', { timeout: T });
    const select = page.locator('#ticket-content form select[name="token"]');
    if (await select.count()) await select.selectOption(String(PSI));
    else await page.fill('#ticket-content form input[name="token"]', String(PSI));
    await page.waitForTimeout(800);
    await page.fill('#ticket-content form input[name="amount"]', "5");
    await page.waitForFunction(() => { const b = document.querySelector('#ticket-content form [type="submit"]'); return b && !b.disabled; }, null, { timeout: T });
    const before = await snap("deposit-ticket");
    // No address of the wallet's carries an amount: the ticket is sent like any other.
    must((await page.locator('a[href*="/deposit?"], a[href*="amount="]').count()) === 0, "the page links to the wallet with an amount in the address");
    await page.click('#ticket-content form [type="submit"]');
    await page.waitForSelector("#funds-need .need-user [data-proceed]", { timeout: 60000 });
    const need = await page.evaluate(() => ({ sentence: document.querySelector("#funds-need .need-user p").textContent.trim(), buttons: [...document.querySelectorAll("#funds-need button")].map((b) => b.textContent.trim()) }));
    must(need.sentence.length > 10 && need.buttons.length === 1 && need.buttons[0] === "Continue in your wallet", `the page shows "${need.sentence}" and ${JSON.stringify(need.buttons)}`);
    await page.click("#funds-need [data-proceed]");
    await page.waitForURL((u) => u.host === `tokens.${root}` && u.pathname === "/approve.html", { timeout: 60000 });
    const there = new URL(page.url());
    must([...there.searchParams.keys()].sort().join(",") === "request,user" && there.searchParams.get("user") === A, `the wallet's approval page was entered at ${page.url()}`);
    await throughPrompts(page, async () => (await visible("#decide")) && (await visible("#approve")), 90000);
    const shown = await snap("wallet-approval");
    await page.waitForFunction(() => !document.querySelector("#approve").disabled, null, { timeout: T });
    await page.click("#approve");
    await page.waitForURL((u) => u.host === `exchange.${root}`, { timeout: 60000 });
    // Back: the same ticket is sent again with no press, and its receipt is on the page.
    await page.waitForFunction(() => { const t = document.querySelector("#toast"); return t && !t.hidden && t.className !== "pending" && /^Deposit: applied/.test(t.textContent); }, null, { timeout: 60000 });
    const done = await text("#toast");
    await until("#account-name", "@" + A, 60000);
    const held = await plugin("funds", { tokens: [PSI] });
    must(held.ok && JSON.stringify(held.value).includes("50000"), `the exchange's plugin says of the trading balance: ${JSON.stringify(held).slice(0, 300)}`);
    return `${before}; the page: "${need.sentence}" [Continue in your wallet]; ${shown}; back, by itself: "${done}"`;
});

await step("D2", "a TRANSACTION from the exchange's own page (what a deposit of a token the exchange does not hold yet begins with): the exchange's plugin's `offer` of a new token is signed for the person and applied", async () => {
    const fresh = Number(cli.pushed([tokens(MAKER, "create", { precision: 4, max_issued: q(10 ** 12) })], "tokens", "create"));
    must(fresh > 0, "no token was made");
    await open(YOURS);
    const before = await plugin("offered", { token: fresh });
    must(before.ok && before.value === false, `offered(${fresh}) before: ${JSON.stringify(before)}`);
    const sent = await plugin("offer", { token: fresh });
    must(sent.ok, `offer(${fresh}) was refused: ${sent.error}`);
    const after = await plugin("offered", { token: fresh });
    must(after.ok && after.value === true, `offered(${fresh}) after: ${JSON.stringify(after)}`);
    return `token #${fresh}: ${String(sent.value?.text ?? JSON.stringify(sent.value)).slice(0, 160)}`;
});

// ---------------------------------------------------------------------
// G2: does the exchange's plugin reach the wallet's plugin at all

let reached = false;
const ASK = "Let the exchange read your balances to show your markets";
/** How a token is called on the exchange's page: the exchange's plugin's word for it, which is the wallet's label. */
const called = async (id) => (await plugin("token", { id })).value.symbol;
await step("G2", "THE CALL ARRIVES: the exchange's plugin asks the wallet's plugin, which no page has opened, for the person's balance of PSI, and the WALLET answers that the exchange has no grant (`not-granted: …`)", async () => {
    await open(NOT);
    const got = await plugin("wallet_balance", { token: PSI });
    const said = got.ok ? `a value: ${JSON.stringify(got.value)}` : got.error;
    console.log(`     the exchange's plugin's first call of the wallet's plugin (balance_of_user) answered: ${said}`);
    must(!got.ok, `a read without the grant was answered: ${said}`);
    must(got.error.startsWith("not-granted: "), `the wallet's plugin did not answer; the call ended: ${got.error}`);
    reached = true;
    return said;
});

await step("G3", "no grant: ONE line under the open market's name asks, with its button; a ticket says what the exchange cannot see and holds nothing back", async () => {
    await open(NOT);
    await page.waitForFunction(() => { const el = document.querySelector("#access-line"); return el && !el.hidden; }, null, { timeout: T });
    const line = await accessLine();
    must(line.includes("Your markets first, and what your wallet holds beside a deposit: on this device only.") && line.includes(ASK), `the line reads: ${line}`);
    must((await page.locator("#access-line [data-grant]").count()) === 1, "the line has not one button");
    const said = await ticket();
    must(said.includes(`The exchange cannot see whether you accepted ${await called(t1)}'s terms.`), `the ticket reads: ${said.slice(0, 300)}`);
    must((await page.locator("#ticket-content form input").count()) > 0, "the ticket has nothing to fill in");
    const access = await plugin("access");
    must(access.ok && access.value.state === "none", `access: ${JSON.stringify(access)}`);
    return `${line}; ${await snap("no-grant")}`;
});

// ---------------------------------------------------------------------
// The wallet's approval page

/**
 * Presses the line's button. The wallet must ask, so the exchange's page shows THE WALLET'S SENTENCE and ONE button
 * in the line (the library's `needsUser`); that press takes THIS tab to the wallet's approval page (the library's
 * `proceed`: the page builds no address and opens no window). The page, now the wallet's, and what the line said.
 */
let lineSaid = "";
const pressForApproval = async () => {
    await page.click("#access-line [data-grant]");
    await page.waitForSelector("#access-line .need-user [data-proceed]", { timeout: T });
    const need = await page.evaluate(() => ({ sentence: document.querySelector("#access-line .need-user p").textContent.trim(), buttons: [...document.querySelectorAll("#access-line button")].map((b) => b.textContent.trim()), all: document.querySelector("#access-line").textContent }));
    must(need.sentence.length > 10 && need.buttons.length === 1 && need.buttons[0] === "Continue in your wallet", `the line shows "${need.sentence}" and the buttons ${JSON.stringify(need.buttons)}`);
    must(!/[0-9a-f]{32}/.test(need.all) && !need.all.includes("needs-user"), `the line shows the request's id or the failure's kind: ${need.all}`);
    lineSaid = need.sentence;
    await page.click("#access-line [data-proceed]");
    await page.waitForFunction((w) => location.origin === w && location.pathname === "/approve.html", WALLET, { timeout: T });
    return page;
};
/** Decided on the wallet's page (a read grant names no way back): the person returns to the exchange themselves. */
const backToExchange = async () => {
    await page.goto(HOME);
    await page.waitForFunction(() => /\d/.test(document.querySelector("#ticker-price")?.textContent ?? ""), null, { timeout: T });
};
/** The approval page drawn with its question: what it says. */
const question = async (tab) => {
    const address = new URL(tab.url());
    must(address.origin === WALLET && address.pathname === "/approve.html", `the tab opened at ${tab.url()}`);
    must(/^[A-Za-z0-9_-]{1,64}$/.test(address.searchParams.get("request") ?? "") && address.searchParams.get("user") === A, `its address is ${tab.url()}`);
    await throughPrompts(tab, async () => (await visible("#decide", tab)) && (await visible("#approve", tab)));
    return (await tab.locator("#decide").innerText()).replace(/\s+/g, " ").trim();
};
const decided = (tab, words) => tab.waitForFunction((w) => !document.querySelector("#other")?.hidden && (document.querySelector("#other")?.textContent ?? "").includes(w), words, { timeout: T });

await step("G4", "the button shows the wallet's sentence and one button in the line; that press goes to the wallet's approval page in this tab; it names @exchange and what it would read, and offers to allow or decline", async () => {
    const tab = await pressForApproval();
    const said = await question(tab);
    must(said.includes("@exchange") && said.includes("your balances") && said.includes("which tokens you have accepted or rejected"), `the question reads: ${said}`);
    must((await tab.locator("#approve").innerText()).replace(/\s+/g, " ").trim() === "Let @exchange read these", `the button reads: ${await tab.locator("#approve").innerText()}`);
    must(await visible("#decline", tab), "there is no Decline");
    must(lineSaid.length > 10, `the exchange's line said: ${lineSaid}`);
    const file = await snap("approval", tab);
    // REFUSED.
    await tab.click("#decline");
    await decided(tab, "You said no");
    await backToExchange();
    return `the line: "${lineSaid}" [Continue in your wallet]; the wallet: ${said.slice(0, 200)}; ${file}`;
});

await step("G5", "REFUSED: back at the exchange the button is pressed again; the line goes for the visit, no tab opens and every ticket still works; after a reload the line is back and the wallet answers \"refused\" without asking", async () => {
    let opened = 0;
    const count = () => { opened += 1; };
    context.on("page", count);
    await page.click("#access-line [data-grant]");
    await page.waitForFunction(() => document.querySelector("#access-line")?.hidden === true, null, { timeout: T });
    must((await page.locator("#ticket-content form input").count()) > 0, "the ticket has nothing to fill in");
    must((await ticket()).includes(`The exchange cannot see whether you accepted ${await called(t1)}'s terms.`), `the ticket reads: ${(await ticket()).slice(0, 300)}`);
    await open(NOT);
    await page.waitForFunction(() => { const el = document.querySelector("#access-line"); return el && !el.hidden; }, null, { timeout: T });
    await page.click("#access-line [data-grant]");
    await page.waitForFunction(() => document.querySelector("#access-line")?.hidden === true, null, { timeout: T });
    await page.waitForTimeout(500);
    context.off("page", count);
    must(opened === 0, `${opened} tab(s) opened for an app the person refused`);
    const access = await plugin("grant");
    must(access.ok && access.value.state === "refused", `grant: ${JSON.stringify(access)}`);
    return snap("refused");
});

/** The wallet's Settings in a tab of its own, with the card "Apps that can read your balances" read. */
const settings = async () => {
    const tab = await context.newPage();
    await equip(tab).catch(() => {});
    await tab.goto(`${WALLET}/settings`);
    await throughPrompts(tab, async () => (await visible('[data-testid="readers"] [data-testid="reader-row"]', tab)) || (await visible('[data-testid="readers-none"]', tab)), 90000);
    return tab;
};

await step("G6", "the wallet's Settings, \"Apps that can read your balances\", lists exchange as refused; Forget removes it", async () => {
    const tab = await settings();
    const row = tab.locator('[data-testid="reader-row"][data-app="exchange"]');
    await row.waitFor({ timeout: T });
    must((await row.getAttribute("data-allowed")) === "false", "exchange is not listed as refused");
    must((await row.innerText()).includes("You said no"), (await row.innerText()).replace(/\s+/g, " "));
    const file = await snap("settings-refused", tab);
    await row.getByRole("button", { name: "Forget" }).click();
    await tab.locator('[data-testid="readers-none"]').waitFor({ timeout: T });
    await tab.close();
    return file;
});

// ---------------------------------------------------------------------
// GRANTED

/** Where the recording of what is sent with the grant begins. */
let grantedAt = -1;
await step("G7", "asked again (the wallet forgot the refusal): the approval page opens, the person allows, and the wallet says what the exchange can now read", async () => {
    await open(NOT);
    await page.waitForFunction(() => { const el = document.querySelector("#access-line"); return el && !el.hidden; }, null, { timeout: T });
    const tab = await pressForApproval();
    await question(tab);
    grantedAt = sent.length;
    await tab.click("#approve");
    await decided(tab, "You allowed this");
    const said = await text("#other", tab);
    must(said.includes("@exchange can now read, on this device: your balances; which tokens you have accepted or rejected."), said);
    const file = await snap("allowed", tab);
    await backToExchange();
    return `${said.slice(0, 160)}; ${file}`;
});

await step("G8", "back at the exchange the line is gone (its button pressed where it still shows), and the list of markets leads with \"Your market\" (the market of PSI, which the person holds), ahead of an older market they have nothing of", async () => {
    // (The person came back by loading the exchange's page: it asked the plugin, which asked the wallet, and the
    // grant is there. Where the line still shows, its button is pressed, as before.)
    await page.waitForFunction(() => document.querySelector("#market-select")?.options.length > 0, null, { timeout: T });
    await page.waitForTimeout(1500);
    if (await page.locator("#access-line [data-grant]").isVisible().catch(() => false)) await page.click("#access-line [data-grant]");
    await page.waitForFunction(() => document.querySelector("#access-line")?.hidden === true, null, { timeout: T });
    const access = await plugin("access");
    must(access.ok && access.value.state === "granted", `access: ${JSON.stringify(access)}`);
    await page.click('nav [data-view="markets"]');
    await until("#market-list", `· #${YOURS} `);
    const rows = await page.evaluate(() => [...document.querySelectorAll("#market-list tr")].map((tr) => ({ name: tr.querySelector("strong")?.textContent.replace(/\s+/g, " ").trim() ?? "", mark: tr.querySelector(".market-mark")?.textContent ?? "", yours: !!tr.querySelector(".market-mark.yours") })));
    const at = (id) => rows.findIndex((r) => r.name.includes(`· #${id} `));
    must(at(YOURS) >= 0 && at(NOT) >= 0, `the list has not both markets: ${JSON.stringify(rows.map((r) => r.name))}`);
    must(rows[at(YOURS)].mark === "Your market" && rows[at(YOURS)].yours, `market #${YOURS} is marked "${rows[at(YOURS)].mark}"`);
    must(rows[at(NOT)].mark === "", `market #${NOT}, of tokens the person has nothing of, is marked "${rows[at(NOT)].mark}"`);
    must(at(YOURS) < at(NOT), `market #${YOURS} (row ${at(YOURS)}) does not lead market #${NOT} (row ${at(NOT)}), which is older`);
    const firstOther = rows.findIndex((r) => !r.yours);
    must(rows.slice(firstOther).every((r) => !r.yours), "a market of the person's comes after one that is not");
    const file = await snap("your-markets");
    await page.click('nav [data-view="trade"]');
    return `rows: ${rows.map((r) => `${r.name.split(" · ")[1]?.split(" ")[0]}${r.yours ? "*" : ""}`).join(" ")}; ${file}`;
});

/** The person's wallet balance of PSI as the wallet's plugin says it, read through the grant. */
let balanceText = "";
let balanceUnits = "";
await step("G9", "the Deposit ticket of PSI shows the wallet's balance, offers it as its maximum (100%), and refuses more than it (\"Your wallet has ...\")", async () => {
    const got = await plugin("wallet_balance", { token: PSI });
    must(got.ok, `wallet_balance: ${got.error}`);
    balanceText = String(got.value.text);
    balanceUnits = String(got.value.units);
    must(Number(balanceUnits) > EXTRA && balanceUnits.endsWith("4567"), `the balance is ${balanceText} (${balanceUnits} units): not a sign-up's PSI and 23.4567 more`);
    await open(YOURS);
    await page.click('[data-ticket="deposit"]');
    await page.waitForSelector('#ticket-content form[data-kind="deposit"]', { timeout: T });
    const select = page.locator('#ticket-content form select[name="token"]');
    if (await select.count()) await select.selectOption(String(PSI));
    else await page.fill('#ticket-content form input[name="token"]', String(PSI));
    const figure = balanceText.split(" ")[0];
    // What the wallet has, beside the deposit (without the grant this is the link "in your wallet").
    await until("#wallet-balance", figure, T);
    must(/Wallet balance\s*[\d.,]+/.test(await ticket()), `the ticket reads: ${(await ticket()).slice(0, 400)}`);
    must((await page.locator("#ticket-content [data-percent]").count()) > 0, "the ticket has no percent buttons");
    await page.click('#ticket-content [data-percent="100"]');
    await page.waitForFunction((f) => document.querySelector('#ticket-content form input[name="amount"]')?.value.replace(/,/g, "") === f.replace(/,/g, ""), figure, { timeout: T });
    const file = await snap("deposit-maximum");
    await page.fill('#ticket-content form input[name="amount"]', "99999");
    await page.waitForFunction(() => /Your wallet has [\d.,]+ \S+\./.test(document.querySelector("#ticket-content [data-estimate]")?.textContent ?? ""), null, { timeout: T });
    return `Wallet balance ${figure}, 100% fills ${figure}; more is answered: ${await text("#ticket-content [data-estimate]")}; ${file}`;
});

await step("G10", "THE ACCEPTANCE GATE reads through the grant: a market of a token the person has not accepted shows \"Accept <token>'s terms to trade it.\" with the terms' address and nothing to fill in; Withdraw still works", async () => {
    await open(NOT);
    await until("#ticket-content", "terms to trade it");
    const said = await ticket();
    must(said.includes(`Accept ${await called(t1)}'s terms to trade it.`) || said.includes(`Accept ${await called(t2)}'s terms to trade it.`), `the ticket reads: ${said.slice(0, 300)}`);
    must((await page.locator("#ticket-content form input").count()) === 0, "a held-back ticket has something to fill in");
    const link = await page.locator("#ticket-content .form-link a").getAttribute("href");
    must(new RegExp(`^https://${MAKER}\\.${root.replace(/\./g, "\\.")}/token/(${t1}|${t2})/terms$`).test(link ?? ""), `the terms' link is ${link}`);
    const file = await snap("gate");
    await page.click('[data-ticket="withdraw"]');
    await page.waitForSelector('#ticket-content form[data-kind="withdraw"]', { timeout: T });
    must(!(await ticket()).includes("terms to trade it"), "Withdraw is held back too");
    await page.click('[data-ticket="spot"]');
    // The market of PSI: its other token is not accepted either; PSI itself is.
    return `${said.slice(0, 120)}; ${link}; ${file}`;
});

if (FEE) {
    await step("G11", "a token known ONLY through the grant: the person accepts the example issuer's token, of no market, on the issuer's own page", async () => {
        const tab = await context.newPage();
        await equip(tab).catch(() => {});
        const terms = `${site("fee-issuer")}/token/${FEE}/terms`;
        const part = (name) => tab.locator(`[data-testid="terms-${name}"]`);
        const standing = () => tab.evaluate(() => document.body.dataset.standing ?? "");
        await tab.goto(terms);
        // (Another app: the sign-in page asks which account it is to see.)
        await throughPrompts(tab, () => part("title").isVisible(), 90000);
        // Accept is pressed; a call that needs the person's permission first sends the page to be
        // asked (more than once: each app on the way asks which account it is to see) and comes back
        // to the same address, where it is pressed again.
        const end = Date.now() + 120000;
        let pressed = 0;
        while ((await standing().catch(() => "")) !== "accepted") {
            must(Date.now() < end, `not accepted after ${pressed} press(es); at ${tab.url()}`);
            if (tab.url().startsWith(terms) && (await visible('[data-testid="terms-accept"]', tab)) && !(await part("accept").isDisabled().catch(() => true))) {
                await part("accept").click().catch(() => {});
                pressed += 1;
                await tab.waitForTimeout(3000);
                continue;
            }
            for (const frame of tab.frames()) {
                const button = frame.getByRole("button", { name: /^Continue as |^Trust .* app$/ }).first();
                if (await button.isVisible().catch(() => false)) {
                    await button.click().catch(() => {});
                    break;
                }
            }
            await tab.waitForTimeout(400);
        }
        must((await standing()) === "accepted", `the issuer's page says the person's standing is "${await standing()}"`);
        await tab.close();
        return `accepted #${FEE} at ${terms}`;
    });
} else console.log("SKIP G11 a token known only through the grant — TestIssuers is not installed, or its tokens are not made (Tokens/ui/e2e/issuers.mjs)");

await step("G12", "with the grant: an order ticket is estimated, the account view is read and the markets are listed again (what the safety rule is then held on)", async () => {
    await open(YOURS);
    await page.click('nav [data-view="markets"]');
    await until("#market-list", `· #${YOURS} `);
    await page.click('nav [data-view="account"]');
    await page.waitForSelector("#account-balances tr", { timeout: T });
    await page.click('nav [data-view="trade"]');
    await page.click('[data-ticket="deposit"]');
    await page.waitForSelector('#ticket-content form[data-kind="deposit"]', { timeout: T });
    await page.fill('#ticket-content form input[name="amount"]', "1.5");
    await page.waitForTimeout(1500);
    await page.click('[data-ticket="spot"]');
    await page.waitForTimeout(1500);
    const access = await plugin("access");
    must(access.ok && access.value.state === "granted", `access: ${JSON.stringify(access)}`);
    return "";
});

await step("G13", "THE SAFETY RULE in the browser: of every request made since the grant (pages, frames, the host's worker; HTTP and the event socket), none that goes anywhere but the wallet's own service carries the balance, an acceptance, or the token known only through the grant; nothing of it is in the exchange's origin's storage", async () => {
    must(grantedAt >= 0, "the grant was not given");
    must(balanceUnits !== "", "the balance was not read (G9)");
    const after = sent.slice(grantedAt);
    const wallet = `${WALLET}/`;
    const host = (url) => { try { return new URL(url).host; } catch { return ""; } };
    const figure = balanceText.split(" ")[0];
    const plain = figure.replace(/,/g, "");
    const carried = [];
    let toExchange = 0, frames = 0, toWallet = 0;
    const tokenNamed = FEE ? new RegExp(`(?:token(?:Offered)?\\(id:\\s*${FEE}\\))|(?:tokenIds:\\s*\\[(?:\\d+,\\s*)*${FEE}(?:,\\s*\\d+)*\\])|(?:[?&]token=${FEE}(?:&|$))`) : null;
    for (const r of after) {
        // The wallet's own plugin reads the wallet's own service: that is where the figures come FROM.
        if (r.url.startsWith(wallet)) { toWallet += 1; continue; }
        const socket = /^wss?:/.test(r.url);
        if (socket) frames += 1;
        if (host(r.url) === `exchange.${root}`) toExchange += 1;
        const all = `${r.url}\n${r.body}`;
        // (A frame of the event socket that asks the wallet's own service is the wallet's plugin's, as its HTTP reads are.)
        const walletFrame = socket && r.body.includes("tokens");
        const why = [];
        if (all.includes(figure) || all.includes(plain) || all.includes(balanceUnits)) why.push("the balance");
        if (!walletFrame && /accepted|rejected|acceptance/i.test(all)) why.push("an acceptance");
        if (!walletFrame && tokenNamed && (host(r.url) === `exchange.${root}` || socket) && tokenNamed.test(all)) why.push(`token #${FEE}, known only through the grant`);
        if (why.length) carried.push(`${r.who} ${r.url.slice(0, 120)} carries ${why.join(" and ")}: ${r.body.slice(0, 200)}`);
    }
    must(toExchange > 0, "no request to the exchange was recorded: the recording does not hear the plugin's requests");
    const byWorker = after.filter((r) => r.who === "worker").length;
    must(carried.length === 0, carried.slice(0, 5).join(" | "));
    // The list's query is the same with and without the grant.
    const lists = (rows) => new Set(rows.filter((r) => host(r.url) === `exchange.${root}` && /markets\(first:/.test(r.body)).map((r) => r.body.replace(/market\(id:\d+\)\{.*$/s, "")));
    const before = lists(sent.slice(0, grantedAt));
    const now = lists(after);
    must([...now].every((body) => before.has(body)), `the list of markets is asked for differently with the grant: ${[...now].filter((b) => !before.has(b))[0]?.slice(0, 200)}`);
    // Nothing of it is kept by the exchange's origin.
    await open(YOURS);
    const kept = await page.evaluate(async () => {
        const out = [];
        for (const [name, store] of [["localStorage", localStorage], ["sessionStorage", sessionStorage]])
            for (let i = 0; i < store.length; i++) out.push(`${name} ${store.key(i)}=${store.getItem(store.key(i))}`);
        const bases = indexedDB.databases ? await indexedDB.databases() : [];
        for (const base of bases) out.push(`indexedDB ${base.name}`);
        return out;
    });
    const held = kept.filter((line) => line.includes(figure) || line.includes(plain) || line.includes(balanceUnits) || /accepted|rejected/i.test(line));
    must(held.length === 0, `the exchange's origin keeps: ${held.join(" | ").slice(0, 400)}`);
    must(kept.every((line) => !line.startsWith("indexedDB ")), `the exchange's origin has a database: ${kept.filter((l) => l.startsWith("indexedDB ")).join(", ")}`);
    return `${after.length} requests and frames since the grant (${byWorker} of them the host's worker's): ${toExchange} to exchange.${root}, ${frames} of the event socket, ${toWallet} to the wallet's own service (not held to the rule); the balance looked for as "${figure}" and ${balanceUnits}; the exchange's origin keeps ${kept.length} item(s), none of it`;
});

// ---------------------------------------------------------------------
// REVOKED

await step("G14", "REVOKE in the wallet's Settings: exchange is listed as reading; Revoke removes it; the exchange, loaded again, reads nothing more: the wallet answers `not-granted`, the line and its button are back and the ticket says what the exchange cannot see", async () => {
    const tab = await settings();
    const row = tab.locator('[data-testid="reader-row"][data-app="exchange"]');
    await row.waitFor({ timeout: T });
    must((await row.getAttribute("data-allowed")) === "true", "exchange is not listed as allowed");
    const file = await snap("settings-allowed", tab);
    await row.getByRole("button", { name: "Revoke" }).click();
    await tab.locator('[data-testid="readers-none"]').waitFor({ timeout: T });
    await tab.close();
    await open(NOT);
    await page.waitForFunction(() => { const el = document.querySelector("#access-line"); return el && !el.hidden; }, null, { timeout: T });
    must((await accessLine()).includes(ASK), await accessLine());
    const got = await plugin("wallet_balance", { token: PSI });
    must(!got.ok && got.error.startsWith("not-granted: "), `after the revoke a read answered: ${got.ok ? JSON.stringify(got.value) : got.error}`);
    must((await ticket()).includes("The exchange cannot see whether you accepted"), `the ticket reads: ${(await ticket()).slice(0, 300)}`);
    return `${file}; ${await snap("revoked")}`;
});

if (!reached) console.log("\nTHE EXCHANGE'S PLUGIN DID NOT REACH THE WALLET'S PLUGIN (G2): see what its first call answered, above.");
await finish();
