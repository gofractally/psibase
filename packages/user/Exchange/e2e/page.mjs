// The exchange's page in Chromium against a running node: a view on
// `clientPlugin()` served by the browser host (the supervisor's host-only
// frame), with a virtual passkey.
//
// The chain is the one `rust/clpsi/tests/exchange_test.py --keep` leaves (a
// market of two tokens, the insecure fixture accounts `maker` and `taker`
// with trading balances). The exchange's page and `/client-plugin.wasm` are
// in the Exchange package (the build puts them there); the Supervisor's
// pages with the host-only frame and `supervisor.wasm`, common-lib and the
// wallet's client plugin are in their packages on head. On a chain booted
// from packages older than that, `upload.sh` beside this file puts them
// there.
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   PSIBASE_HOST=<the network's host; default psibase.localhost> PSIBASE_CA=<its developer CA's directory; default ~/.psibase-dev-ca> \
//   node page.mjs <port> <psibase tool> <chain dir> <market> [name]
//
// Every argument but the name is required. Every step asserts what it says
// and prints PASS or FAIL. Another account's trades are made with the
// `psibase` tool, outside the browser.
import { execFileSync } from "node:child_process";
import { appendFileSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");
const [port, psibase, chain, market] = process.argv.slice(2);
if (!/^\d+$/.test(port ?? "") || !psibase || !chain || !/^\d+$/.test(market ?? "")) {
    console.error("usage: node page.mjs <port> <psibase tool> <chain dir> <market> [name]");
    process.exit(2);
}
const rand = () => Array.from({ length: 5 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const A = process.argv[6] ?? `exc${rand()}`;
// The network's host name: each test chain has its own (PSIBASE_HOST, as
// the boot script and the other suites take it).
const host = process.env.PSIBASE_HOST ?? "psibase.localhost";
const root = `${host}:${port}`;
const home = `https://exchange.${root}/`;
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true, args: ["--disable-features=LocalNetworkAccessChecks"] });
const context = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
// Every timer the PAGE (not a frame) sets that repeats is recorded: there must be ONE, the display clock by which the
// footer's liveness line counts an age up (1000 ms; it asks nothing of anybody).
await context.addInitScript(() => {
    if (window.top !== window) return;
    window.repeatingTimers = [];
    const real = window.setInterval;
    window.setInterval = (fn, ms, ...rest) => {
        window.repeatingTimers.push(ms);
        return real(fn, ms, ...rest);
    };
});
const page = await context.newPage();
const log = [];
const requests = [];
const refusals = [];
// CONSOLE=<file>: everything the page and its frames said, with the time, written as it is said (for whoever looks into a failure).
const heard = (line) => {
    log.push(line);
    if (process.env.CONSOLE) appendFileSync(process.env.CONSOLE, `${new Date().toISOString().slice(11, 23)} ${line}\n`);
};
page.on("console", (m) => heard(`[${m.type()}] ${m.text().slice(0, process.env.CONSOLE ? 4000 : 300)}`));
page.on("pageerror", (e) => heard(`[pageerror] ${e.message.slice(0, 300)}`));
page.on("request", (r) => requests.push(r.url()));
page.on("response", (r) => {
    // While the EXCHANGE's page is the one open (the wallet's and the sign-in page are not ours).
    if (r.status() === 401 && page.url().startsWith(`https://exchange.${root}/`)) refusals.push(r.url());
});
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
});

let failed = 0;
let passed = 0;
const step = async (label, fn) => {
    try {
        if (process.env.CONSOLE) appendFileSync(process.env.CONSOLE, `==== ${label}\n`);
        const note = await fn();
        passed += 1;
        console.log(`PASS ${label}${note ? " — " + note : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${label} — ${String(e.message).slice(0, 600)}`);
        if (process.env.CONSOLE) appendFileSync(process.env.CONSOLE, `==== FAIL ${label}\n`);
        for (const l of log.slice(-8)) console.log("     " + l);
        // Without an account that is signed in and funded nothing after can be shown.
        if (/^FUNDING|an account made in the browser/.test(label)) {
            await browser.close();
            console.log(`${passed} passed, ${failed} FAILED, the rest not run`);
            process.exit(1);
        }
    }
};
const expect = (cond, text) => {
    if (!cond) throw new Error(text);
};
const text = (selector) => page.evaluate((s) => document.querySelector(s)?.textContent ?? "", selector);
const until = (selector, wanted, timeout = 30000) =>
    page.waitForFunction(([s, w]) => (document.querySelector(s)?.textContent ?? "").includes(w), [selector, wanted], { timeout });
const untilNot = (selector, unwanted, timeout = 30000) =>
    page.waitForFunction(([s, w]) => !(document.querySelector(s)?.textContent ?? "").includes(w), [selector, unwanted], { timeout });
const push = (actions) => execFileSync(psibase, ["push", "-", "-a", `http://${host}/`, "--proxy", `unix:${chain}/socket`], { input: JSON.stringify(actions), stdio: ["pipe", "pipe", "pipe"] });
/** What an action of a service answers, read from the trace of a transaction that calls it (the answer of a read-only action). */
const chainSays = (sender, service, method, data) => {
    const out = execFileSync(psibase, ["push", "-", "-a", `http://${host}/`, "--proxy", `unix:${chain}/socket`, "--trace", "json"], { input: JSON.stringify([{ sender, service, method, data }]), stdio: ["pipe", "pipe", "pipe"], maxBuffer: 64 << 20 }).toString();
    const find = (trace) => {
        if (trace.action?.service === service && trace.action?.method === method) return trace;
        for (const inner of trace.innerTraces ?? []) {
            const found = inner.inner?.ActionTrace && find(inner.inner.ActionTrace);
            if (found) return found;
        }
    };
    const found = JSON.parse(out.slice(out.indexOf("{"))).actionTraces.map(find).find(Boolean);
    if (!found) throw new Error(`the trace has no ${service}.${method}`);
    return found.retval;
};
const curl = (...args) => execFileSync("curl", ["-sS", "--cacert", path.join(process.env.PSIBASE_CA ?? path.join(os.homedir(), ".psibase-dev-ca"), "ca.pem"), "--resolve", `x-http.${root}:127.0.0.1`, "--resolve", `exchange.${root}:127.0.0.1`, ...args], { stdio: ["pipe", "pipe", "pipe"] }).toString();
/** Whether the NODE refuses every request with no session (its identity gate): a setting of the node, not of any app. */
const gateRequired = () => JSON.parse(curl(`https://x-http.${root}/identity_gate`)).required === true;
const gateAtStart = gateRequired();
const plugin = (method, args) => page.evaluate(async ([m, a]) => (await import("/common/common-lib.js")).clientPlugin().call(m, a), [method, args ?? {}]);
const exchange = (sender, method, data) => ({ sender, service: "exchange", method, data });
/** A ticket's side or kind chosen: the plugin lays the ticket out for it, and the page then marks it. */
const choose = async (selector) => {
    await page.click(selector);
    await page.waitForFunction((s) => document.querySelector(s)?.classList.contains("active"), selector, { timeout: 20000 });
};
/** A command's toast: it must name the block the transaction was applied in. */
const applied = async (label) => {
    const sent = Date.now();
    await page.waitForFunction((l) => { const t = document.querySelector("#toast"); return t && !t.hidden && (t.className === "error" || (t.className !== "pending" && t.textContent.startsWith(l))); }, label, { timeout: 60000 });
    const said = await text("#toast");
    if (await page.evaluate(() => document.querySelector("#toast").className === "error")) throw new Error(`refused: "${said}"`);
    // "applied in block N" is what the page says of a receipt that names its
    // block. A browser host that does not yet say the block (a known gap:
    // see the README) makes the page say exactly that, and never a block.
    if (/applied in block [1-9]\d*/.test(said)) receipts.withBlock += 1;
    else if (said.endsWith("applied (the host did not say in which block)")) receipts.without += 1;
    else throw new Error(`the receipt reads "${said}"`);
    // From the click (this is called right after it) to the receipt on the page, and how long after the receipt before it.
    const now = Date.now();
    times.push({ label, took: now - sent, afterLast: lastReceipt ? sent - lastReceipt : null, block: Number(/block (\d+)/.exec(said)?.[1] ?? 0) });
    lastReceipt = now;
    return said;
};
const receipts = { withBlock: 0, without: 0 };
const times = [];
let lastReceipt = null;
const estimateHas = (selector, label) => page.waitForFunction(([s, l]) => [...document.querySelectorAll(`${s} .estimate-line span`)].some((e) => e.textContent === l), [selector, label], { timeout: 20000 });
const estimateOf = (selector) => page.evaluate((s) => [...document.querySelectorAll(`${s} .estimate-line`)].map((e) => `${e.children[0].textContent}: ${e.children[1].textContent}`).join("; "), selector);

/** Answers whatever the sign-in page asks until the browser is on `host`. (As Supervisor/ui/e2e/live-apps.mjs does.) */
const answerSignIn = async (name, host) => {
    const visible = (sel) => page.locator(sel).first().isVisible().catch(() => false);
    const end = Date.now() + 120000;
    const did = new Set();
    const once = async (what, run) => {
        if (did.has(what)) return false;
        did.add(what);
        await run();
        return true;
    };
    for (;;) {
        if (Date.now() > end) throw new Error(`did not reach ${host}; did: ${[...did].join(", ")}; at ${page.url()}`);
        const at = new URL(page.url());
        if (at.host === host && !(await visible("#signin"))) {
            await page.waitForTimeout(500);
            if (new URL(page.url()).host === host) return;
        }
        if (await visible(`#acct-list button:has-text("${name}")`)) {
            await once("choose", () => page.click(`#acct-list button:has-text("${name}")`));
        } else if ((await visible("#view-welcome:not([hidden]) #start-name")) && !did.has("start")) {
            await once("start", async () => {
                await page.fill("#start-name", name);
                await page.click("#btn-create");
            });
        } else if (await visible("#acct-providers button")) {
            await once("provider", () => page.click("#acct-providers button >> nth=0"));
        } else if (await visible("#login")) {
            await once("login", async () => {
                await page.fill("#login", name);
                await page.click("#approve");
            });
        } else if (await visible("#acct-create:not([disabled])")) {
            await once("create", () => page.click("#acct-create"));
        }
        await page.waitForTimeout(300);
    }
};
const ready = async () => {
    await page.waitForFunction(() => /\d/.test(document.querySelector("#ticker-price")?.textContent ?? ""), null, { timeout: 60000 });
    await until("#account-name", "@" + A);
};

// What a visitor with no session gets is two facts, asserted apart:
//  - the APP's own choice, on chain: `http.isPublic(exchange)`. The exchange does not make itself public.
//  - the NODE's identity gate: where it is on, a request with no session is refused with 401 whatever the app chose
//    (and a navigation is sent to the sign-in page). Where it is off, no 401 is expected and none is asserted.
await step("the exchange has not made itself public (http.isPublic(exchange) on chain); where the node's identity gate is on, a request with no session gets 401 and a signed-out visitor is sent to the network's sign-in page, naming the exchange and where to come back to", async () => {
    const isPublic = chainSays("maker", "http", "isPublic", { app: "exchange" });
    expect(isPublic === false, `http.isPublic(exchange) is ${JSON.stringify(isPublic)}`);
    const status = curl(`https://exchange.${root}/graphql`, "-H", "Content-Type: application/graphql", "-d", "query{markets(first:1){edges{node{id}}}}", "-o", "/dev/null", "-w", "%{http_code}");
    await page.goto(home + `?market=${market}`);
    if (!gateAtStart) {
        // No gate on this node: the page loads for a guest and offers to sign in; the visitor goes there by its button.
        await page.waitForSelector("#ticket-content [data-connect], #connection-banner [data-connect]", { timeout: 60000 });
        await page.click("#ticket-content [data-connect], #connection-banner [data-connect]");
    } else expect(status === "401", `with the gate on, a request with no session got ${status}`);
    await page.waitForFunction(() => location.pathname === "/sign-in.html", null, { timeout: 30000 });
    const at = new URL(page.url());
    expect(at.host === `supervisor.${root}` && at.searchParams.get("app") === "exchange", `the visitor is at ${page.url()}`);
    return `isPublic(exchange) = false; the node's identity gate is ${gateAtStart ? "ON" : "OFF"}; a request with no session got ${status}${gateAtStart ? "" : " (not asserted: no gate)"}; ${at.host}${at.pathname}?app=${at.searchParams.get("app")}`;
});

await step(`${A}: an account made in the browser with a passkey, entering the exchange's page`, async () => {
    await answerSignIn(A, `exchange.${root}`);
    await ready();
});

let details;
await step("FAST PATH: exactly one frame, the host-only /host.html; no legacy bundle, no legacy plugin; the page itself asks its service for nothing; its one repeating timer is the liveness line's display clock", async () => {
    requests.length = 0;
    refusals.length = 0; // from here on the visitor is signed in
    await page.goto(home + `?market=${market}`);
    await ready();
    await page.waitForFunction(() => document.querySelectorAll("#bids .book-row, #asks .book-row, .empty-book").length > 0, null, { timeout: 30000 });
    const frames = await page.evaluate(() => [...document.querySelectorAll("iframe")].map((f) => `${f.id} ${new URL(f.src).pathname}`));
    expect(frames.length === 1 && frames[0] === "iframe-client-host /host.html", `the frames are ${JSON.stringify(frames)}`);
    const legacy = requests.filter((u) => /\/assets\/(main|supervisor|legacy-start)-/.test(u) || (/\/plugin\.wasm/.test(u) && !/client-plugin/.test(u)));
    expect(legacy.length === 0, `the legacy supervisor or a legacy plugin was loaded: ${legacy.slice(0, 3).join(" ")}`);
    const own = requests.filter((u) => new URL(u).host === `exchange.${root}`).map((u) => new URL(u).pathname);
    const files = ["/", "/style.css", "/common/common-lib.js", "/src/app.js", "/src/draw.js", "/src/charts.js", "/src/links.js"];
    const asked = own.filter((p) => !files.includes(p));
    expect(asked.length === 0, `the page itself asked its service for ${asked.join(" ")}`);
    expect((await page.evaluate(() => document.querySelector('meta[name="psibase-plugins"]')?.content)) === "host-only", "index.html does not say host-only");
    const timers = await page.evaluate(() => window.repeatingTimers);
    expect(JSON.stringify(timers) === "[1000]", `the page set repeating timers: ${JSON.stringify(timers)} (only the liveness line's display clock, 1000 ms, may repeat)`);
    details = await plugin("market", { id: Number(market) });
    return `${own.length} requests to the exchange's own host, all files: ${[...new Set(own)].join(" ")}`;
});

await step("the market strip, the network's name and who is signed in come from the plugin and the host", async () => {
    expect((await text("#ticker-price")) === details.price, `the price reads ${await text("#ticker-price")}, the plugin says ${details.price}`);
    expect((await text("#pair-subtitle")).includes(details.min_size) && (await text("#market-mode")) === details.mode, "the lot or the mode is not the plugin's");
    expect((await text("#market-select")).includes(`${details.base.symbol} / ${details.quote.symbol} · #${market}`), `the selector reads ${await text("#market-select")}`);
    const status = await text("#chain-status");
    return `${details.pair} ${details.price}, ${details.mode}; "${status.trim()}"; network ${await text("#network-name")}`;
});

const base = () => details.base.id;
const quote = () => details.quote.id;
const own = (account) => ({ trustee: account, beneficiary: account, kind: 0, tag: "" });
const trading = (account) => ({ trustee: "exchange", beneficiary: account, kind: 16, tag: "" });
const transfer = (sender, token, from, to, units) => ({ sender, service: "tokens", method: "transfer", data: { token_id: token, from, to, amount: { value: units }, memo: "page test", data: "", flags: 0, terms: 0 } });
const ticks = () => BigInt(details.price_ticks);

/** Decimal text of `units` of a token (a test's own writing of an amount). */
const amountText = (units, precision) => {
    const digits = String(units).padStart(precision + 1, "0");
    return precision ? `${digits.slice(0, -precision)}.${digits.slice(-precision)}`.replace(/\.?0+$/, "") : digits;
};

/**
 * What was sent to this account waits until the account accepts the token:
 * that is done in the WALLET, on the token's own screen, by the person.
 * (Nothing is accepted for an account by anybody else: gofractally/psibase#2404.)
 * Then back to the exchange's page.
 */
const acceptInWallet = async (token) => {
    await page.goto(`https://tokens.${root}/token/${token}`);
    // The wallet is another app: the first visit passes the sign-in page, which brings the visitor back.
    await answerSignIn(A, `tokens.${root}`);
    const waitingRow = page.locator('main [data-testid="group"][data-group="held-for-you"] [data-testid="address-row"][data-what="waiting"]').first();
    await waitingRow.getByRole("button", { name: /^(Claim|Accept .+'s terms to claim)$/ }).click({ timeout: 60000 });
    const claim = page.getByRole("dialog").locator('[data-testid="form-submit"]');
    await claim.waitFor({ timeout: 30000 });
    await claim.click();
    await page.locator("[data-sonner-toast]").filter({ hasText: "It is in your balance" }).first().waitFor({ timeout: 60000 });
    await page.goto(home + `?market=${market}`);
    await ready();
};
/**
 * The wallet's approval page, where the exchange's page sent the person on
 * their press: it shows its record of the request and the person approves
 * (or declines). The wallet then leads back to the path the exchange's
 * plugin named. What the wallet's page said it was asked.
 */
const decideInWallet = async (approve = true) => {
    await page.waitForFunction((h) => location.host === h && location.pathname === "/approve.html", `tokens.${root}`, { timeout: 45000 });
    const at = new URL(page.url());
    // The address carries the request's id and the account, and nothing of what is moved.
    expect([...at.searchParams.keys()].sort().join(",") === "request,user" && at.searchParams.get("user") === A, `the wallet's approval page was entered at ${page.url()}`);
    const button = page.getByTestId(approve ? "approve-yes" : "approve-no");
    const end = Date.now() + 120000;
    for (;;) {
        if ((await button.isVisible().catch(() => false)) && !(await button.isDisabled().catch(() => true))) break;
        // (The wallet not entered as this account in this browser yet: it offers to, on the person's press.)
        if (await page.locator("#other-act").isVisible().catch(() => false)) {
            await page.click("#other-act");
            await answerSignIn(A, `tokens.${root}`);
        }
        if (Date.now() > end) throw new Error(`the wallet's approval page never offered to decide: ${(await page.locator("main, body").first().innerText()).replace(/\s+/g, " ").slice(0, 300)}`);
        await page.waitForTimeout(300);
    }
    const asker = (await page.getByTestId("approve-asker").innerText()).trim();
    const asks = (await page.getByTestId("approve-asks").innerText()).replace(/\s+/g, " ").trim();
    expect(asker === "@exchange", `the wallet says ${asker} asks`);
    await button.click();
    await page.waitForFunction((h) => location.host === h, `exchange.${root}`, { timeout: 45000 });
    return asks;
};
/**
 * A deposit or a withdrawal from the exchange's own ticket, on a host of
 * its own: the ticket is sent like any other; the wallet must ask, so the
 * page shows THE WALLET'S SENTENCE and ONE button; the press goes to the
 * wallet's approval page; approved there, the wallet leads back and the
 * page asks again BY ITSELF: one transaction, its receipt on the page.
 */
const throughWallet = async (way, token, amount) => {
    await page.click(`[data-ticket="${way}"]`);
    await page.selectOption("#funds-form-token", String(token));
    await page.fill('#funds-form [name="amount"]', amount);
    await estimateHas("#funds-form", "Approved in");
    // Nothing on the page is an address of the wallet's that carries an amount, and nothing goes to /deposit, /withdraw or /send.
    const links = await page.evaluate(() => [...document.querySelectorAll("a[href]")].map((a) => a.href).filter((h) => /\/(deposit|withdraw|send)(\?|$)|[?&]amount=/.test(h)));
    expect(links.length === 0, `the page links to ${links.join(", ")}`);
    await page.waitForFunction(() => { const b = document.querySelector('#funds-form button[type="submit"]'); return b && !b.disabled; }, null, { timeout: 20000 });
    const label = (await text('#funds-form button[type="submit"]')).trim();
    await page.click('#funds-form button[type="submit"]');
    await page.waitForSelector("#funds-need .need-user [data-proceed]", { timeout: 60000 });
    const need = await page.evaluate(() => ({ sentence: document.querySelector("#funds-need .need-user p").textContent.trim(), buttons: [...document.querySelectorAll("#funds-need button")].map((b) => b.textContent.trim()), all: document.querySelector("#funds-need").textContent }));
    expect(need.sentence.length > 10 && need.buttons.length === 1 && need.buttons[0] === "Continue in your wallet", `the page shows "${need.sentence}" and the buttons ${JSON.stringify(need.buttons)}`);
    // The request's id is the wallet's business: the person is not shown it.
    expect(!/[0-9a-f]{32}/.test(need.all) && !need.all.includes("needs-user"), `the page shows the request's id or the failure's kind: ${need.all}`);
    await page.click("#funds-need [data-proceed]");
    const asks = await decideInWallet(true);
    // Back: the address named nothing but that the person is back; it is taken out, and the same ticket is sent again with no press.
    const said = await applied(way === "deposit" ? "Deposit" : "Withdraw");
    await ready();
    expect(!new URL(page.url()).searchParams.has("funds") && !new URL(page.url()).searchParams.has("status"), `the address still says ${page.url()}`);
    return `"${label}" -> the page: "${need.sentence}" [${need.buttons[0]}] -> the wallet: "${asks}" -> back, by itself: "${said}"`;
};
/** A token's trading balance, as the account dialog of the exchange's page shows it (digits only). */
const tradingBalance = async (symbol, changedFrom) => {
    if (!(await page.evaluate(() => document.querySelector("#account-dialog").open))) await page.click("#account-button");
    await page.waitForFunction(([s, was]) => [...document.querySelectorAll("#balances tr")].some((r) => r.children[0].textContent.includes(s) && /[1-9]/.test(r.children[2].textContent.trim().split(" ")[0]) && r.children[2].textContent.trim() !== was), [symbol, changedFrom ?? ""], { timeout: 30000 });
    const shown = await page.evaluate((s) => [...document.querySelectorAll("#balances tr")].find((r) => r.children[0].textContent.includes(s)).children[2].textContent.trim(), symbol);
    await page.click("[data-account-close]");
    return shown;
};

await step("FUNDING, as a user does it: paid by another account, which WAITS in the wallet until the person accepts the token there; then the Deposit ticket is SENT from the exchange's page, the page shows the wallet's sentence and one button, the person approves on the wallet's approval page, and back on the exchange the same deposit goes through by itself as ONE transaction; for both tokens", async () => {
    await page.click("#account-button");
    await until("#balances", details.quote.symbol);
    // (A balance of nothing is said, "0 <token>": the figure is what stands before the token.)
    const before = await page.evaluate(() => [...document.querySelectorAll("#balances tr")].map((r) => r.children[2].textContent.trim().split(" ")[0]).join(" "));
    expect(!/[1-9]/.test(before), `a new account already has a trading balance: ${before}`);
    const link = await page.evaluate(() => document.querySelector("#balances a")?.href ?? "");
    expect(link.startsWith(`https://tokens.${root}/token/`), `the wallet cell links to ${link}`);
    await page.click("[data-account-close]");
    expect((await plugin("offered", { token: base() })) === true && (await plugin("offered", { token: quote() })) === true, "the exchange has not offered the market's tokens");
    // Paid by another account, outside the browser. A new account lets what it is sent wait.
    push([transfer("maker", base(), own("maker"), own(A), 2 * 10 ** 8), transfer("maker", quote(), own("maker"), own(A), 3 * 10 ** 9)]);
    await acceptInWallet(base());
    await acceptInWallet(quote());
    const first = await throughWallet("deposit", base(), amountText(2 * 10 ** 8, details.base.precision));
    const second = await throughWallet("deposit", quote(), amountText(3 * 10 ** 9, details.quote.precision));
    await page.click("#account-button");
    await page.waitForFunction((s) => [...document.querySelectorAll("#balances tr")].some((r) => r.children[0].textContent.includes(s) && /[1-9]/.test(r.children[2].textContent)), details.quote.symbol, { timeout: 30000 });
    const rows = await page.evaluate(() => [...document.querySelectorAll("#balances tr")].map((r) => [...r.children].slice(0, 4).map((c) => c.textContent.trim()).join(" | ")));
    expect(rows.every((r) => /[1-9]/.test(r.split(" | ")[2])), `a trading balance is still empty: ${rows.join(" ;; ")}`);
    // (Nobody else can put funds there: a transfer by another account into what the exchange holds for this one is refused by the token service.)
    let refusedThirdParty = "";
    try {
        push([transfer("maker", quote(), own("maker"), trading(A), 10 ** 9)]);
    } catch (e) {
        refusedThirdParty = /the trustee has not opened this escrow to deposits/.test(String(e.stderr ?? e.message)) ? "refused" : "";
    }
    expect(refusedThirdParty === "refused", "another account's transfer into this account's trading balance was not refused");
    await page.click("[data-account-close]");
    return `${first} ;; ${second} ;; then ${rows.join(" ;; ")}; another account's transfer into it: refused by the token service`;
});

await step("SPOT, market: the estimate is the plugin's (receive and minimum), placed, a receipt names its block, and the trading balance moves by its event", async () => {
    await page.click('[data-ticket="spot"]');
    await choose('#spot-form [data-side="buy"]');
    await page.waitForFunction(() => /\d/.test(document.querySelector("#ticket-available")?.textContent ?? ""), null, { timeout: 20000 });
    const before = await text("#ticket-available");
    await page.fill('#spot-form [name="amount"]', "650");
    await estimateHas("#order-estimate", "Minimum receive");
    const estimate = await estimateOf("#order-estimate");
    const asked = await plugin("estimate", { draft: { kind: "market", market: Number(market), side: true, price: "", ticks: 0, amount: "650", second: "1.00", owned: 0, token: 0, other: 0, lot: "", token_text: "", other_text: "" } });
    expect(estimate.includes(asked.lines.find((l) => l.label === "Estimated receive").text), `the page shows ${estimate}`);
    await page.click('#spot-form button[type="submit"]');
    const said = await applied("Buy");
    await page.waitForFunction((was) => document.querySelector("#ticket-available")?.textContent !== was, before, { timeout: 30000 });
    return `${estimate} — ${said} — available ${before} -> ${await text("#ticket-available")}`;
});

await step("SPOT, a percent button: the plugin resolves 50% of what is available and says the amount", async () => {
    await choose('#spot-form [data-side="sell"]');
    await page.click('#spot-form [data-percent="50"]');
    await page.waitForFunction(() => /\d/.test(document.querySelector('#spot-form [name="amount"]')?.value ?? ""), null, { timeout: 20000 });
    await estimateHas("#order-estimate", "Estimated receive");
    return `amount ${await page.inputValue('#spot-form [name="amount"]')} of ${await text("#ticket-available")}`;
});

await step("SPOT, limit: a default price, the estimate, placed; the order's row appears by its event; cancelled, it leaves by its event", async () => {
    await choose('#spot-form [data-side="buy"]');
    await choose('#spot-form [data-type="limit"]');
    const price = await page.inputValue('#spot-form [name="price"]');
    expect(/^\d/.test(price), `no default price: "${price}"`);
    await page.fill('#spot-form [name="amount"]', "0.001");
    await estimateHas("#order-estimate", "Order value");
    const estimate = await estimateOf("#order-estimate");
    await page.click('#spot-form button[type="submit"]');
    const said = await applied("Buy");
    await until("#orders-content", "Limit");
    expect((await text("#order-count")) === "1", `the count reads ${await text("#order-count")}`);
    const row = await page.evaluate(() => document.querySelector("#orders-content tbody tr")?.textContent ?? "");
    await page.click('#orders-content [data-row-action="cancel"]');
    await applied("Cancel order");
    await untilNot("#orders-content", "Limit");
    return `default ${price}; ${estimate}; ${said}; row "${row.slice(0, 80)}"; then cancelled`;
});

await step("SPOT, a size typed without its zero: \".1\" in the Size field gives the estimate of 0.1, and the order is placed; \"1.\" is 1; a lone point is refused in the plugin's words and the button is off", async () => {
    await choose('#spot-form [data-side="buy"]');
    await choose('#spot-form [data-type="limit"]');
    const price = await page.inputValue('#spot-form [name="price"]');
    const draft = (amount) => ({ draft: { kind: "limit", market: Number(market), side: true, price, ticks: 0, amount, second: "", owned: 0, token: 0, other: 0, lot: "", token_text: "", other_text: "" } });
    const size = page.locator('#spot-form [name="amount"]');
    const says = (words) => page.waitForFunction((w) => document.querySelector("#order-estimate")?.textContent === w, words, { timeout: 20000 });
    // key by key, as a person does: the first key leaves a lone point in the field
    await size.fill("");
    await size.pressSequentially(".");
    await says("Size must be a positive decimal number.");
    expect(await page.evaluate(() => document.querySelector('#spot-form button[type="submit"]').disabled), "the button is on with a lone point in the field");
    await size.pressSequentially("1");
    expect((await size.inputValue()) === ".1", `the field holds "${await size.inputValue()}"`);
    await estimateHas("#order-estimate", "Order value");
    const estimate = await estimateOf("#order-estimate");
    const [short, long] = [await plugin("estimate", draft(".1")), await plugin("estimate", draft("0.1"))];
    expect(short.problem === "" && short.amount === "0.1" && JSON.stringify(short) === JSON.stringify(long), `the plugin reads ".1" as ${JSON.stringify(short)} and "0.1" as ${JSON.stringify(long)}`);
    expect(estimate.includes(long.lines.find((l) => l.label === "Order value").text), `the page shows ${estimate}`);
    await page.click('#spot-form button[type="submit"]');
    const said = await applied("Buy");
    await until("#orders-content", "Limit");
    const row = await page.evaluate(() => document.querySelector("#orders-content tbody tr")?.textContent ?? "");
    const cells = await page.evaluate(() => [...(document.querySelector("#orders-content tbody tr")?.children ?? [])].map((c) => c.textContent.trim()));
    expect(cells.some((c) => /^0\.1( |$)/.test(c)), `the order's row reads ${JSON.stringify(cells)}`);
    await page.click('#orders-content [data-row-action="cancel"]');
    await applied("Cancel order");
    await untilNot("#orders-content", "Limit");
    // a point last, and spaces around
    await size.fill(" 1. ");
    await estimateHas("#order-estimate", "Order value");
    const whole = await estimateOf("#order-estimate");
    expect(whole.includes((await plugin("estimate", draft("1"))).lines.find((l) => l.label === "Order value").text), `"1." shows ${whole}`);
    // refused in words, nothing rounded
    const refusedAs = [];
    for (const [typed, words] of [["-1", "Size must be a positive decimal number."], ["1e3", "Size must be a positive decimal number."], ["1,5", "Size has a comma that is not a thousands separator: write 1,000.5 or 1000.5."], [`.${"0".repeat(details.base.precision)}1`, `Size supports at most ${details.base.precision} decimal places.`]]) {
        await size.fill(typed);
        await says(words);
        expect(await page.evaluate(() => document.querySelector('#spot-form button[type="submit"]').disabled), `the button is on with "${typed}" in the field`);
        refusedAs.push(`"${typed}": ${words}`);
    }
    await size.fill("");
    return `".1": ${estimate}; ${said}; row "${row.slice(0, 80)}"; cancelled; " 1. ": ${whole}; refused ${refusedAs.join(" | ")}`;
});

await step("SPOT, stop: the trigger is validated by the plugin, placed, its row appears by its event, cancelled from its row", async () => {
    await choose('#spot-form [data-side="sell"]');
    await choose('#spot-form [data-type="stop"]');
    const trigger = await page.inputValue('#spot-form [name="price"]');
    // A sell stop above the price is already reached: refused in the plugin's words.
    await page.fill('#spot-form [name="price"]', String(ticks() * 2n));
    await page.fill('#spot-form [name="amount"]', "0.001");
    await page.waitForFunction(() => (document.querySelector("#order-estimate .subtext")?.textContent ?? "").length > 5, null, { timeout: 20000 });
    const refused = await text("#order-estimate");
    expect(await page.evaluate(() => document.querySelector('#spot-form button[type="submit"]').disabled), "a ticket with a problem can be sent");
    await page.fill('#spot-form [name="price"]', trigger);
    await estimateHas("#order-estimate", "Trigger");
    await page.click('#spot-form button[type="submit"]');
    const said = await applied("Place sell stop");
    await until("#orders-content", "Stop market");
    await page.click('#orders-content [data-row-action="cancel_stop"]');
    await applied("Cancel stop order");
    await untilNot("#orders-content", "Stop market");
    return `refused: "${refused}"; at ${trigger}: ${said}`;
});

await step("EARN: lend, and the lending balance appears by its event; add liquidity with the plugin's preview, and the position appears", async () => {
    await page.click('nav [data-view="lend"]');
    // The quote token's vault: the second of the ticket's two sides.
    await choose('#lend-form [data-side="sell"]');
    await page.waitForFunction(() => document.querySelector('#lend-form [data-side="sell"]')?.classList.contains("active"), null, { timeout: 20000 });
    await page.fill('#lend-form [name="amount"]', "20000");
    await page.click('#lend-form button[type="submit"]');
    const lent = await applied("Supply to lending vault");
    await until("#lender-positions", "lending");
    await page.fill('#liquidity-form [name="amount"]', "0.01");
    await estimateHas("#liquidity-preview", "Required quote");
    const preview = await estimateOf("#liquidity-preview");
    await page.click('#liquidity-form button[type="submit"]');
    await applied("Add liquidity");
    await until("#relay-position", "Market making");
    return `${lent}; lending "${(await text("#lender-positions")).slice(0, 60)}"; liquidity preview ${preview}; position "${(await text("#relay-position")).slice(0, 70)}"`;
});

await step("MARGIN: the loan's terms are the plugin's, it is opened, its row appears by its event; repaid from its row through the dialog, it leaves", async () => {
    await page.click('nav [data-view="trade"]');
    await page.click('[data-ticket="margin"]');
    await page.waitForSelector("#margin-form", { timeout: 20000 });
    await choose('#margin-form [data-side="buy"]');
    await page.waitForFunction(() => document.querySelector('#margin-form [data-side="buy"]')?.classList.contains("active"), null, { timeout: 20000 });
    const defaults = [await page.inputValue('#margin-form [name="price"]'), await page.inputValue('#margin-form [name="amount"]')];
    await estimateHas("#order-estimate", "Amount owed");
    const terms = await estimateOf("#order-estimate");
    await page.click('#margin-form button[type="submit"]');
    const said = await applied("Borrow");
    await page.click('[data-order-tab="loans"]');
    await until("#orders-content", "Long");
    expect((await text("#loan-count")) === "1", `the count reads ${await text("#loan-count")}`);
    await page.click('#orders-content [data-row-action="repay"]');
    await estimateHas("#modal-estimate", "Collateral released");
    const repay = `${await page.inputValue('#repay-form [name="amount"]')} (${await estimateOf("#modal-estimate")})`;
    await page.click('#repay-form button[type="submit"]');
    await applied("Repay and release collateral");
    await until("#orders-content", "No margin positions");
    await page.click('[data-order-tab="orders"]');
    return `defaults ${defaults.join(" / ")}; ${terms}; ${said}; repaid ${repay}`;
});

await step("EARN, taking back: the lending balance through its dialog, and the liquidity (100%), each leaving by its event", async () => {
    await page.click('nav [data-view="lend"]');
    await page.click('#lender-positions [data-row-action="unlend"]');
    await estimateHas("#modal-estimate", "You receive");
    const back = await page.inputValue('#shares-form [name="amount"]');
    await page.click('#shares-form button[type="submit"]');
    await applied("Withdraw from lending vault");
    await until("#lender-positions", "You have no lending balance");
    await page.click('#relay-position [data-row-action="remove_liquidity"]');
    await estimateHas("#modal-estimate", "Plus");
    await page.click('#shares-form button[type="submit"]');
    await applied("Remove liquidity");
    await until("#relay-position", "You have no market-making liquidity");
    await page.click('nav [data-view="trade"]');
    return `lending taken back: ${back}`;
});

await step("LIVE with no reload and no timer: another account's trade moves the price, its order appears in the book, and the tape gains its print", async () => {
    await page.click('[data-ticket="spot"]');
    const fresh = await plugin("market", { id: Number(market) });
    const before = await text("#ticker-price");
    const rest = BigInt(fresh.price_ticks) * 90n / 100n;
    push([exchange("maker", "limit", { market: Number(market), bid: true, price: Number(rest), amount: Number(rest) * Number(fresh.quote_tick) * 3 })]);
    await page.waitForSelector(`#bids .book-row[data-ticks="${rest}"]`, { timeout: 30000 }).catch((e) => { throw new Error("wait 1: " + e.message.slice(0, 80)); });
    const level = await page.evaluate((t) => document.querySelector(`#bids .book-row[data-ticks="${t}"]`).textContent, String(rest));
    push([exchange("maker", "trade", { market: Number(market), sell_base: false, amount: 5000000, min_output: 1, max_events: 16 })]);
    await page.waitForFunction((was) => document.querySelector("#ticker-price")?.textContent !== was, before, { timeout: 30000 }).catch((e) => { throw new Error("wait 2: " + e.message.slice(0, 80)); });
    const after = await text("#ticker-price");
    await page.click('[data-book-view="trades"]');
    await page.waitForSelector("#recent-trades .trade-print", { timeout: 30000 }).catch((e) => { throw new Error("wait 3: " + e.message.slice(0, 80)); });
    const prints = await page.evaluate(() => document.querySelectorAll("#recent-trades .trade-print").length);
    const first = await page.evaluate(() => document.querySelector("#recent-trades .trade-print").textContent);
    // The tape is read from the node's history when the plugin says something executed, at
    // least at the event's block where the host can ask so (`read_at`). A host that cannot
    // (the browser's, today) may answer from just before: the tape then trails by one
    // execution until the next event. Which happened is said, not hidden.
    push([exchange("maker", "trade", { market: Number(market), sell_base: true, amount: 30000, min_output: 1, max_events: 16 })]);
    const moved = (timeout) => page.waitForFunction((was) => document.querySelector("#recent-trades .trade-print")?.textContent !== was, first, { timeout }).then(() => true, () => false);
    let tape = "at once";
    if (!(await moved(8000))) {
        tape = "after the next execution (this host has no read_at: the read made on the event was of the block before)";
        push([exchange("maker", "trade", { market: Number(market), sell_base: true, amount: 40000, min_output: 1, max_events: 16 })]);
        expect(await moved(30000), "the tape did not gain a print after two more executions");
    }
    await page.click('[data-book-view="orders"]');
    // Clicking the level opens the ticket the plugin lays out for it: a limit order at its
    // price, on the side that trades against it (a bid is sold to), as in the terminal.
    await page.click(`#bids .book-row[data-ticks="${rest}"]`);
    await page.waitForFunction(() => document.querySelector('#spot-form [data-side="sell"]')?.classList.contains("active") && document.querySelector('#spot-form [data-type="limit"]')?.classList.contains("active"), null, { timeout: 20000 });
    const price = await page.inputValue('#spot-form [name="price"]');
    expect(price.replace(/,/g, "") === timesStep(rest, fresh.price_step), `the level's price in the ticket is ${price}`);
    push([exchange("maker", "cancel", { market: Number(market), bid: true, price: Number(rest) })]);
    await page.waitForFunction((t) => !document.querySelector(`#bids .book-row[data-ticks="${t}"]`), String(rest), { timeout: 30000 }).catch((e) => { throw new Error("wait 5: " + e.message.slice(0, 80)); });
    expect(JSON.stringify(await page.evaluate(() => window.repeatingTimers)) === "[1000]", `the page's repeating timers are ${JSON.stringify(await page.evaluate(() => window.repeatingTimers))}: only the liveness line's display clock may repeat`);
    return `price ${before} -> ${after}; the maker's level "${level}" appeared and left; tape ${prints} prints, then a new first print ${tape}`;
});
function timesStep(n, step) {
    const [whole, fraction = ""] = step.replace(/,/g, "").split(".");
    const digits = String(BigInt(n) * BigInt(whole + fraction)).padStart(fraction.length + 1, "0");
    const text = fraction.length ? `${digits.slice(0, -fraction.length)}.${digits.slice(-fraction.length)}`.replace(/\.?0+$/, "") : digits;
    return text;
}

await step("THE CHART: price candles drawn from the plugin's bars (and again at another interval), and the depth curve", async () => {
    await page.waitForSelector("#depth-chart svg rect", { timeout: 30000 });
    const candles = await page.evaluate(() => document.querySelectorAll("#depth-chart svg g rect").length);
    await page.selectOption("#candle-resolution", "60");
    await page.waitForFunction(() => document.querySelector("#depth-chart svg")?.getAttribute("aria-label")?.startsWith("60-second"), null, { timeout: 30000 });
    await page.click('[data-chart="depth"]');
    await page.waitForFunction(() => document.querySelector("#depth-chart svg")?.getAttribute("aria-label")?.includes("market depth"), null, { timeout: 20000 });
    const paths = await page.evaluate(() => document.querySelectorAll("#depth-chart svg path").length);
    expect(candles > 0 && paths === 4, `candles ${candles}, depth paths ${paths}`);
    await page.click('[data-chart="price"]');
    return `${candles} candles at 5 s; depth drawn with ${paths} paths`;
});

await step("WITHDRAW from the exchange's own ticket: the percent button is the plugin's (of the trading balance); DECLINED on the wallet's page, the exchange says so and nothing moves; then 12.5 is taken back with the wallet's approval, the same way as a deposit, and the trading balance is lower by what the chain says", async () => {
    await page.click('[data-ticket="withdraw"]');
    await page.selectOption("#funds-form-token", String(quote()));
    await page.click('#funds-form [data-percent="50"]');
    await page.waitForFunction(() => /\d/.test(document.querySelector('#funds-form [name="amount"]')?.value ?? ""), null, { timeout: 20000 });
    const half = await page.inputValue('#funds-form [name="amount"]');
    const of = await text("#funds-available");
    const said = await text("#funds-how");
    expect(said.includes("back into your wallet") && said.includes("Your wallet asks you to approve it") && !/transaction|plugin|browser/i.test(said), `the page says: ${said}`);
    // Declined: the wallet leads back, the page asks again by itself and is told no; nothing moved, and it does not ask in a loop.
    const untouched = await tradingBalance(details.quote.symbol);
    await page.click('[data-ticket="withdraw"]');
    await page.selectOption("#funds-form-token", String(quote()));
    await page.fill('#funds-form [name="amount"]', "1");
    await page.waitForFunction(() => { const b = document.querySelector('#funds-form button[type="submit"]'); return b && !b.disabled; }, null, { timeout: 20000 });
    await page.click('#funds-form button[type="submit"]');
    await page.waitForSelector("#funds-need .need-user [data-proceed]", { timeout: 60000 });
    await page.click("#funds-need [data-proceed]");
    await decideInWallet(false);
    await page.waitForFunction(() => { const t = document.querySelector("#toast"); return t && !t.hidden && t.className === "error"; }, null, { timeout: 60000 });
    const no = await text("#toast");
    expect(no === "You declined it in your wallet. Nothing was moved.", `after a decline the page says "${no}"`);
    await ready();
    expect(!(await page.locator("#funds-need .need-user").isVisible().catch(() => false)), "after a decline the page asks again");
    const still = await tradingBalance(details.quote.symbol);
    expect(still === untouched, `a declined withdrawal moved the trading balance from ${untouched} to ${still}`);
    const was = await tradingBalance(details.quote.symbol);
    const visit = await throughWallet("withdraw", quote(), "12.5");
    const now = await tradingBalance(details.quote.symbol, was);
    const number = (shown) => Number(shown.replace(/[^\d.]/g, ""));
    expect(Math.abs(number(was) - number(now) - 12.5) < 1e-9, `the trading balance went from ${was} to ${now}`);
    return `50% of ${of} = ${half}; declined: "${no}", balance unchanged; ${visit}; trading balance ${was} -> ${now}`;
});

await step("MARKETS: the list is the plugin's connection; a new market is made from its ticket and opened; a deep link opens a market by its number", async () => {
    await page.click('nav [data-view="markets"]');
    await until("#market-list", `#${market}`);
    await page.click('#markets-view [data-open="create"]');
    await page.fill('#create-form [name="amount"]', "0.01");
    await page.fill('#create-form [name="second"]', "650");
    await estimateHas("#modal-estimate", "Opening price");
    const estimate = await estimateOf("#modal-estimate");
    await page.click('#create-form button[type="submit"]');
    await applied("Create market");
    await page.waitForFunction((m) => new URLSearchParams(location.search).get("market") !== m && !document.querySelector("#trade-view").hidden, market, { timeout: 60000 });
    const made = new URL(page.url()).searchParams.get("market");
    await page.goto(home + `?market=${market}`);
    await ready();
    expect((await page.inputValue("#market-select")) === market, `the deep link opened ${await page.inputValue("#market-select")}`);
    return `${estimate}; market ${made} made and opened; ?market=${market} opens ${market}`;
});

await step("the account dialog: positions by kind (a connection), the history tab links to the wallet's history and lists this browser's receipts, permissions link to the wallet's settings", async () => {
    await page.click('[data-ticket="spot"]');
    await choose('#spot-form [data-type="limit"]');
    await page.fill('#spot-form [name="amount"]', "0.002");
    await estimateHas("#order-estimate", "Order value");
    await page.click('#spot-form button[type="submit"]');
    await applied("Buy");
    await until("#orders-content", "Limit");
    await page.click("#account-button");
    // Reserved: what the order keeps committed, from the plugin.
    await page.waitForFunction((s) => [...document.querySelectorAll("#balances tr")].some((r) => r.children[0].textContent.includes(s) && /[1-9]/.test(r.children[3].textContent)), details.quote.symbol, { timeout: 30000 });
    const reserved = await page.evaluate((s) => [...document.querySelectorAll("#balances tr")].find((r) => r.children[0].textContent.includes(s)).children[3].textContent, details.quote.symbol);
    await page.click('[data-account-tab="positions"]');
    await until("#own-position-rows", "Buy");
    const note = await text("#position-page-note");
    await page.click('[data-account-tab="history"]');
    const history = await page.evaluate(() => document.querySelector("#wallet-history-link").href);
    // What was sent is the plugin's record, kept by the host: the page's own storage holds nothing.
    await until("#recent-actions", "applied");
    const recent = await text("#recent-actions");
    const stored = await page.evaluate(() => Object.keys(localStorage));
    expect(stored.length === 0, `the page keeps ${JSON.stringify(stored)} in its own localStorage`);
    expect(history === `https://tokens.${root}/history` && /applied/.test(recent) && recent.includes("Buy"), `history ${history}; recent "${recent.slice(0, 80)}"`);
    await page.click('[data-account-tab="security"]');
    const settings = await page.evaluate(() => document.querySelector("#wallet-settings-link").href);
    expect(settings === `https://tokens.${root}/settings`, `settings link ${settings}`);
    const accounts = await page.evaluate(() => [...document.querySelector("#account").options].map((o) => o.value));
    expect(accounts.includes(A), `the connected accounts are ${JSON.stringify(accounts)}`);
    await page.click("[data-account-close]");
    return `reserved ${reserved}; ${note}; ${accounts.length} connected account(s)`;
});

await step("/account: the trading balances, the history with a trade in it and a new row by its event, account names with their mark, the wallet link's exact shape", async () => {
    await page.click('nav [data-view="account"]');
    expect(new URL(page.url()).pathname === "/account", `the address is ${page.url()}`);
    await page.waitForFunction((n) => document.querySelectorAll("#account-balances tr[data-account-token]").length >= n, 2, { timeout: 30000 });
    await page.waitForFunction((id) => /\d/.test(document.querySelector(`#account-balances tr[data-account-token="${id}"] td:nth-child(2)`)?.textContent ?? ""), String(base()), { timeout: 30000 });
    const held = await page.evaluate((id) => document.querySelector(`#account-balances tr[data-account-token="${id}"] td:nth-child(2)`).textContent, String(base()));
    // The wallet's route for this account: https://tokens.<root>/token/<id>/<trustee>/<type>
    const link = await page.getAttribute(`#account-balances tr[data-account-token="${base()}"] a[data-wallet-account]`, "href");
    expect(link === `https://tokens.${root}/token/${base()}/exchange/16`, `the wallet link is ${link}`);
    // Names: @name in the one style; the app's is a link to its site, the user's is not a link.
    const names = await page.evaluate(() => ({
        app: [...document.querySelectorAll("#account-view-app a.account-name")].map((a) => [a.textContent, a.getAttribute("href")]),
        user: [...document.querySelectorAll("#account-view-user .account-name")].map((a) => [a.textContent, a.tagName]),
        top: document.querySelector("#account-name .account-name")?.textContent,
        wallet: [...document.querySelectorAll("#account-balances-note a.account-name")].map((a) => [a.textContent, a.getAttribute("href")]),
    }));
    expect(JSON.stringify(names.app) === JSON.stringify([["@exchange", `https://exchange.${root}`]]), `the app's name: ${JSON.stringify(names.app)}`);
    expect(JSON.stringify(names.user) === JSON.stringify([[`@${A}`, "SPAN"]]) && names.top === `@${A}`, `the user's name: ${JSON.stringify(names.user)} / ${names.top}`);
    expect(names.wallet.some(([t, h]) => t === "@tokens" && h === `https://tokens.${root}`), `the wallet's name: ${JSON.stringify(names.wallet)}`);
    // The history: what the steps before did, the newest first, a trade among it.
    await page.waitForFunction(() => [...document.querySelectorAll("#history-rows tr[data-kind]")].some((r) => /Sold|Bought/.test(r.textContent)), null, { timeout: 30000 });
    const before = await page.evaluate(() => [...document.querySelectorAll("#history-rows tr[data-kind]")].map((r) => r.children[2].textContent));
    // LIVE: a market sale made now (the plugin's command, as the ticket sends it) appears on top by its event.
    // (That nothing is read for it is the plugin's native test: the page's worker's requests are not seen from here.)
    await plugin("trade", { market: Number(market), sell_base: true, amount: Number(details.base_lot), min_output: 1, max_events: 64 });
    await page.waitForFunction((n) => document.querySelectorAll("#history-rows tr[data-kind]").length === n + 1, before.length, { timeout: 30000 });
    const top = await page.evaluate(() => { const r = document.querySelector("#history-rows tr[data-kind]"); return { text: r.children[2].textContent, fresh: r.classList.contains("fresh-row"), cells: [...r.children].map((c) => c.textContent) }; });
    expect(top.fresh && top.text.startsWith("Sold") && top.text.includes("taker"), `the new top row is ${JSON.stringify(top)}`);
    // The address with a token: that account marked.
    await page.goto(home + `account?market=${market}&token=${quote()}`);
    await page.waitForFunction((id) => document.querySelector(`#account-balances tr[data-account-token="${id}"]`)?.classList.contains("asked-for"), String(quote()), { timeout: 60000 });
    await page.waitForFunction(() => document.querySelectorAll("#history-rows tr[data-kind]").length > 0, null, { timeout: 30000 });
    const after = await page.evaluate(() => document.querySelectorAll("#history-rows tr[data-kind]").length);
    expect(after === before.length + 1, `read again from the node the history has ${after} rows, the page had ${before.length + 1}`);
    await page.click('nav [data-view="trade"]');
    expect(new URL(page.url()).pathname === "/", `back at ${page.url()}`);
    await ready();
    return `trading balance ${held}; wallet link ${link}; history ${before.length} rows, then "${top.cells.slice(2, 6).join(" | ")}" on top by its event; /account?token=${quote()} marks that account and reads the same ${after} rows from the node`;
});

await step("the liveness line: the head block it heard of advances by itself, and says the block the data is as of", async () => {
    const read = () => page.evaluate(() => { const el = document.querySelector("#liveness"); return { state: el.dataset.state, head: Number(el.dataset.head || 0), text: el.textContent }; });
    await page.waitForFunction(() => document.querySelector("#liveness")?.dataset.state === "fresh", null, { timeout: 30000 });
    const first = await read();
    await page.waitForFunction((h) => Number(document.querySelector("#liveness").dataset.head) >= h + 3, first.head, { timeout: 30000 });
    const later = await read();
    // The line is the plugin's (it says when); how long ago is the page's display clock.
    expect(/^Head block \d+ · heard \d\d:\d\d:\d\d UTC · data at block \d+ · \d+ s ago$/.test(later.text), `the line reads "${later.text}"`);
    return `"${first.text}" then "${later.text}"`;
});

await step("collect proceeds: an explicit, bounded claim (settle_all), saying what it looked at", async () => {
    await page.click("#collect");
    await page.waitForFunction(() => (document.querySelector("#toast")?.textContent ?? "").startsWith("Looked at"), null, { timeout: 60000 });
    return await text("#toast");
});

await step("a draft is kept across the visit to the sign-in page", async () => {
    await choose('#spot-form [data-side="sell"]');
    await choose('#spot-form [data-type="limit"]');
    await page.fill('#spot-form [name="price"]', "77777");
    await page.fill('#spot-form [name="amount"]', "0.0042");
    await page.click("#account-button");
    await page.click("#connect-account");
    await page.waitForFunction(() => location.pathname === "/sign-in.html", null, { timeout: 30000 });
    await answerSignIn(A, `exchange.${root}`);
    await ready();
    await page.waitForFunction(() => document.querySelector('#spot-form [name="amount"]')?.value === "0.0042", null, { timeout: 30000 });
    const kept = [await page.inputValue('#spot-form [name="price"]'), await page.inputValue('#spot-form [name="amount"]')];
    expect(kept[0] === "77777" && (await page.evaluate(() => document.querySelector('#spot-form [data-side="sell"]').classList.contains("active"))), `kept ${kept.join(" / ")}`);
    return `limit sell ${kept[1]} at ${kept[0]}, as left`;
});

await step("the signed-in flow had no 401, no page error, and the page's one repeating timer is the liveness line's display clock", async () => {
    const errors = log.filter((l) => l.startsWith("[pageerror]"));
    expect(errors.length === 0, errors.slice(0, 3).join(" "));
    expect(refusals.length === 0, `401 from ${[...new Set(refusals)].slice(0, 5).join(" ")}`);
    expect(JSON.stringify(await page.evaluate(() => window.repeatingTimers)) === "[1000]", `the page's repeating timers are ${JSON.stringify(await page.evaluate(() => window.repeatingTimers))}: only the liveness line's display clock may repeat`);
    // Every command, in order: ms from the click to the receipt on the page, and (in brackets) how long after the receipt before it the click came.
    const timed = times.map((t) => `${t.label} ${t.took}${t.afterLast != null && t.afterLast < 3000 ? ` [${t.afterLast} after]` : ""} b${t.block}`).join("; ");
    return `0 responses with status 401 while the exchange's page was open; receipts naming their block: ${receipts.withBlock}, receipts for which the host did not say the block: ${receipts.without}; click to receipt, ms: ${timed}`;
});

// The hung-stream case: the TEST CHAIN's own node (started by this gate) is paused with SIGSTOP, then continued.
await step("STALLED: with the test chain's node paused the line says so within seconds, in the warning style; continued, it is fresh again by itself", async () => {
    const pid = Number(readFileSync(path.join(chain, "psinode.pid"), "utf8").trim());
    await page.waitForFunction(() => document.querySelector("#liveness")?.dataset.state === "fresh", null, { timeout: 30000 });
    process.kill(pid, "SIGSTOP");
    let stalled;
    try {
        await page.waitForFunction(() => document.querySelector("#liveness")?.dataset.state === "stalled", null, { timeout: 20000 });
        stalled = await text("#liveness");
        expect(/^STALLED · no news from the node since \d\d:\d\d:\d\d UTC · last block heard \d+ · .* · \d+ s ago$/.test(stalled), `the line reads "${stalled}"`);
        const colours = await page.evaluate(() => { const p = document.createElement("i"); p.style.color = "var(--red)"; document.body.append(p); const c = getComputedStyle(p).color; p.remove(); return [getComputedStyle(document.querySelector("#liveness")).color, c]; });
        expect(colours[0] === colours[1], `the stalled line's colour is ${colours[0]}, the warning colour ${colours[1]}`);
    } finally {
        process.kill(pid, "SIGCONT");
    }
    await page.waitForFunction(() => document.querySelector("#liveness")?.dataset.state === "fresh", null, { timeout: 60000 });
    return `"${stalled}"; after the node continued: "${await text("#liveness")}"`;
});

// The node's identity gate, off and back to what it was: the test chain's own setting (on since the chain's boot: tools/page-load/boot-chain.sh).
const gate = (required) => curl("-X", "PUT", `https://x-http.${root}/identity_gate`, "-H", "Content-Type: application/json", "-d", JSON.stringify({ required }), "-o", "/dev/null");

await step("WITHOUT the node's gate, a signed-out visitor on a new device: the page loads, says Sign in (top bar and ticket), shows no account's data, and one click goes to the sign-in page", async () => {
    gate(false);
    const fresh = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
    try {
        const guest = await fresh.newPage();
        await guest.goto(home + `?market=${market}`);
        // Either the node answers a guest what is public (the page shows the market), or it refuses and the page goes to sign in by itself, once.
        await guest.waitForFunction(() => location.pathname === "/sign-in.html" || document.querySelector("#ticket-content [data-connect]") || document.querySelector("#connection-banner [data-connect]"), null, { timeout: 60000 });
        if (new URL(guest.url()).pathname === "/sign-in.html") return `the node refused a guest's read: the page went to ${new URL(guest.url()).host}/sign-in.html?app=${new URL(guest.url()).searchParams.get("app")}`;
        const name = await guest.evaluate(() => document.querySelector("#account-name").textContent);
        expect(name === "Sign in", `the top bar says "${name}"`);
        expect((await guest.evaluate(() => document.querySelector("#order-count").textContent)) === "0", "a guest is shown orders");
        const price = await guest.evaluate(() => document.querySelector("#ticker-price").textContent);
        await guest.click("#ticket-content [data-connect], #connection-banner [data-connect]");
        await guest.waitForFunction(() => location.pathname === "/sign-in.html", null, { timeout: 30000 });
        const at = new URL(guest.url());
        expect(at.host === `supervisor.${root}` && at.searchParams.get("app") === "exchange", `the click went to ${guest.url()}`);
        return `shown to a guest: price ${price}, "Sign in"; the click goes to ${at.host}${at.pathname}?app=exchange`;
    } finally {
        await fresh.close();
        gate(gateAtStart);
    }
});

await browser.close();
console.log(failed ? `${passed} passed, ${failed} FAILED` : `all ${passed} passed`);
process.exit(failed ? 1 : 0);
