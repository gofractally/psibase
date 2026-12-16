// The symbol app's page in Chromium against a running node, on a host of its
// own: a person signs in, sees what a name costs, buys a symbol (the wallet
// asks them on ITS page; back here the purchase goes through by itself, as
// one transaction), puts it on a token they created, and takes it off.
//
// Every step asserts on what the page SHOWS a person, and prints PASS or FAIL.
//
// The chain is any test chain booted with the default packages (Genesis puts
// symbols of 3 to 7 letters on sale for the network's token) and the Symbol
// package of this tree; the one `rust/clpsi/tests/exchange_test.py --keep`
// leaves will do.
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   PSIBASE_HOST=<the network's host; default psibase.localhost> PSIBASE_CA=<its developer CA's directory; default ~/.psibase-dev-ca> \
//   node page.mjs <port> [name]
// Run in place (it takes the sign-up's steps from ../../Supervisor/ui/e2e/signup-steps.mjs).
//
// THE PERSON'S PAGE CHANGES ONCE: every new account enters by an invite (gofractally/psibase#2532), whose page
// opens the vault's window for the passkey; the person goes on in that window (it ends in Home, signed in, and
// then comes here) and the invite's page is closed. `page` below is the page the person is on NOW.
import { appendFileSync } from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { carryOn } from "../../Supervisor/ui/e2e/signup-steps.mjs";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");
const [port] = process.argv.slice(2);
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: node page.mjs <port> [name]");
    process.exit(2);
}
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const A = process.argv[3] ?? `sym${letters(5)}`;
// Two names nobody has: five letters each (every run its own).
const FIRST = letters(5);
const SECOND = letters(5);
const host = process.env.PSIBASE_HOST ?? "psibase.localhost";
const root = `${host}:${port}`;
const home = `https://symbol.${root}/`;
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true, args: ["--disable-features=LocalNetworkAccessChecks"] });
const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
let page = await context.newPage();
const log = [];
const refusals = [];
const errors = [];
const heard = (line) => {
    log.push(line);
    if (process.env.CONSOLE) appendFileSync(process.env.CONSOLE, `${new Date().toISOString().slice(11, 23)} ${line}\n`);
};
/** This walk's ears on a page of the person (the page they start in, and the vault's window they go on in after the sign-up). */
const listen = (on) => {
    on.on("console", (m) => heard(`[${m.type()}] ${m.text().slice(0, process.env.CONSOLE ? 4000 : 300)}`));
    on.on("pageerror", (e) => {
        heard(`[pageerror] ${e.message.slice(0, 300)}`);
        if (on.url().startsWith(home)) errors.push(e.message.slice(0, 200));
    });
    on.on("response", (r) => {
        if (r.status() === 401 && on.url().startsWith(home)) refusals.push(r.url());
    });
};
listen(page);
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
});
/** The person as signup-steps.mjs knows a visitor: their page, and the device (the passkeys are one page's; the vault's window is given its own). */
const visitor = { context, page, cdp, authenticatorId, log: [], visited: [], hasPrf: true, handle: A };

let failed = 0;
let passed = 0;
let stop = false;
const step = async (label, fn) => {
    if (stop) return;
    try {
        if (process.env.CONSOLE) appendFileSync(process.env.CONSOLE, `==== ${label}\n`);
        const note = await fn();
        passed += 1;
        console.log(`PASS ${label}${note ? " — " + note : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${label} — ${String(e.message).slice(0, 700)}`);
        for (const l of log.slice(-8)) console.log("     " + l);
        // Without an account that is signed in and funded nothing after can be shown.
        if (/^(SIGN IN|FUNDS|A TOKEN)/.test(label)) stop = true;
    }
};
const expect = (cond, text) => {
    if (!cond) throw new Error(text);
};
const text = (selector) => page.evaluate((s) => (document.querySelector(s)?.textContent ?? "").replace(/\s+/g, " ").trim(), selector);
const until = (selector, wanted, timeout = 45000) =>
    page.waitForFunction(([s, w]) => (document.querySelector(s)?.textContent ?? "").includes(w), [selector, wanted], { timeout });
/** One request of the page's own plugin, as the page makes it. */
const plugin = (method, args) => page.evaluate(async ([m, a]) => (await import("/common/common-lib.js")).clientPlugin().call(m, a), [method, args ?? {}]);

/**
 * Answers whatever the network's sign-up and sign-in pages ask until the person is on `host`: `carryOn` of
 * Supervisor/ui/e2e/signup-steps.mjs, which follows those pages as they are. One place knows them. The person
 * goes on in the vault's window after a sign-up: `page` follows them there.
 */
const answerSignIn = async (name, host) => {
    visitor.page = page;
    try {
        return await carryOn(visitor, name, { host });
    } finally {
        if (visitor.page !== page) {
            page = visitor.page;
            listen(page);
        }
    }
};
const ready = async () => {
    await page.waitForFunction((h) => location.href.startsWith(h), home, { timeout: 45000 });
    await until("#who", "@" + A);
};

/**
 * The wallet's approval page, where this page sent the person on their
 * press: the wallet shows ITS record of the request and the person decides.
 * The wallet then leads back to the path the symbol plugin named.
 */
const decideInWallet = async (approve = true) => {
    await page.waitForFunction((h) => location.host === h && location.pathname === "/approve.html", `tokens.${root}`, { timeout: 45000 });
    const at = new URL(page.url());
    // The address carries the request's id and the account, and nothing of what is paid.
    expect([...at.searchParams.keys()].sort().join(",") === "request,user" && at.searchParams.get("user") === A, `the wallet's approval page was entered at ${page.url()}`);
    const button = page.getByTestId(approve ? "approve-yes" : "approve-no");
    const end = Date.now() + 120000;
    for (;;) {
        if ((await button.isVisible().catch(() => false)) && !(await button.isDisabled().catch(() => true))) break;
        if (await page.locator("#other-act").isVisible().catch(() => false)) {
            await page.click("#other-act");
            await answerSignIn(A, `tokens.${root}`);
        }
        if (Date.now() > end) throw new Error(`the wallet's approval page never offered to decide: ${(await page.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 300)}`);
        await page.waitForTimeout(300);
    }
    const asker = (await page.getByTestId("approve-asker").innerText()).trim();
    const asks = (await page.getByTestId("approve-asks").innerText()).replace(/\s+/g, " ").trim();
    expect(asker === "@symbol", `the wallet says ${asker} asks`);
    await button.click();
    await page.waitForFunction((h) => location.href.startsWith(h), home, { timeout: 45000 });
    return asks;
};

/** Types a name and has the page say what it costs. */
const check = async (name) => {
    await page.fill("#symbol", name);
    await page.click("#check");
    await page.waitForFunction(() => document.querySelector("#offer [data-offer]"), null, { timeout: 30000 });
    return { state: await page.getAttribute("#offer [data-offer]", "data-offer"), says: await text("#offer [data-offer]") };
};
/**
 * A purchase from the page, on a host of its own: one press; the page shows
 * the wallet's sentence and ONE button; the person decides on the wallet's
 * page; back here the page asks again by itself.
 */
const buyThroughWallet = async (approve) => {
    const label = await text('[data-act="buy"]');
    await page.click('[data-act="buy"]');
    await page.waitForSelector('#purchase .need [data-act="proceed"]', { timeout: 60000 });
    const need = await page.evaluate(() => ({ sentence: document.querySelector("#purchase .need p").textContent.trim(), buttons: [...document.querySelectorAll("#purchase button")].map((b) => b.textContent.trim()), all: document.querySelector("#purchase").textContent }));
    expect(need.sentence.length > 10 && need.buttons.length === 1 && need.buttons[0] === "Continue in your wallet", `the page shows "${need.sentence}" and the buttons ${JSON.stringify(need.buttons)}`);
    expect(!/[0-9a-f]{32}/.test(need.all) && !need.all.includes("needs-user"), `the page shows the request's id or the failure's kind: ${need.all}`);
    await page.click('#purchase .need [data-act="proceed"]');
    const asks = await decideInWallet(approve);
    await ready();
    await page.waitForFunction(() => /\S/.test(document.querySelector("#result")?.textContent ?? ""), null, { timeout: 60000 });
    expect(!new URL(page.url()).search, `the address still says ${page.url()}`);
    return { label, need: need.sentence, asks, result: await text("#result"), kind: await page.getAttribute("#result", "class") };
};

let token = 0;
let tokenBefore = "";
let price = "";

await step("SIGN IN: the symbol app's page, entered with an account made in the browser with a passkey; it says what a symbol is", async () => {
    await page.goto(home);
    // The page loads for a visitor and offers to sign in, or the node's gate sends a visitor with no session to the sign-in page.
    await page.waitForFunction(() => location.pathname === "/sign-in.html" || document.querySelector("#sign-in:not([hidden])"), null, { timeout: 60000 });
    if (new URL(page.url()).pathname !== "/sign-in.html") await page.click("#sign-in");
    // The sign-in page's "Create an account": the sign-up service's first page, its provider, the invite's own page,
    // where the name is chosen, the vault's window, where the passkey is made, Home, and on to this app.
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: 45000 });
    await page.waitForSelector("#start-providers button", { timeout: 60000 });
    await page.click("#start-providers button >> nth=0");
    const did = await answerSignIn(A, `symbol.${root}`);
    expect(did.includes("name") && visitor.invitePage, `the sign-up did not go through an invite's page; it did: ${did.join(", ")}`);
    await ready();
    const lead = await text(".lead");
    expect(lead.startsWith("A symbol is a short name for a token"), `the page begins: ${lead}`);
    expect((await text("#yours")).includes("You have no symbols waiting"), `a new account's symbols: ${await text("#yours")}`);
    return `@${A}; "${lead.replace(/ i$/, "")}"`;
});

await step("THE PAGE: one frame (the host's), no request of its own to its service, and nothing technical in what a person reads", async () => {
    const frames = page.frames().filter((f) => f !== page.mainFrame()).map((f) => new URL(f.url()).pathname);
    expect(frames.length === 1 && frames[0] === "/host.html", `the frames are ${JSON.stringify(frames)}`);
    const shown = await page.evaluate(() => document.body.innerText);
    for (const jargon of [/smallest unit/i, /\bNFT\b/, /escrow/i, /transaction/i, /plugin/i, /Token #\d/]) expect(!jargon.test(shown), `the page says ${jargon}: ${shown.replace(/\s+/g, " ").slice(0, 200)}`);
    const tips = await page.evaluate(() => [...document.querySelectorAll("button.info")].map((b) => b.dataset.tip.length));
    expect(tips.length >= 2 && tips.every((n) => n > 20 && n < 260), `the (i) explainers: ${JSON.stringify(tips)}`);
    return `frames ${JSON.stringify(frames)}; ${tips.length} (i) explainers`;
});

await step("THE PRICE: a name that is free is said to be available, for an amount of the network's token as the wallet calls it; what is no name, and a taken one, are said in words and offer nothing to buy", async () => {
    const no = await check("ab");
    expect(no.state === "not-a-name" && no.says === "A symbol is 3 to 7 letters." && !(await page.locator('[data-act="buy"]').count()), `"ab": ${JSON.stringify(no)}`);
    const digits = await check("go1d");
    expect(digits.says === "A symbol has letters only: no digits, spaces or signs.", `"go1d": ${JSON.stringify(digits)}`);
    // (The network's own symbol is in use.)
    const taken = await check("psi");
    expect(taken.state === "taken" && taken.says === "PSI is taken. Try another name." && !(await page.locator('[data-act="buy"]').count()), `"psi": ${JSON.stringify(taken)}`);
    const free = await check(FIRST);
    const found = new RegExp(`^${FIRST.toUpperCase()} is available for ([0-9.]+) PSI\\.$`).exec(free.says);
    expect(free.state === "for-sale" && found, `"${FIRST}": ${JSON.stringify(free)}`);
    price = found[1];
    const tip = await page.getAttribute("#offer button.info", "data-tip");
    expect(tip.startsWith("The price moves with demand"), `the (i) beside the price: ${tip}`);
    return `"ab": ${no.says} "go1d": ${digits.says} "psi": ${taken.says} "${FIRST}": ${free.says}`;
});

await step("FUNDS: the invite's gift is the account's own from its sign-up (the wallet's own screen says so; nothing waits to be claimed); nothing of that is this app's", async () => {
    // (Every new account enters by an invite, and its sign-up accepts the network's token and takes the invite's
    // gift: gofractally/psibase#2532. Before, the payment waited in the wallet and was claimed here.)
    await page.goto(`https://tokens.${root}/token/1`);
    await answerSignIn(A, `tokens.${root}`);
    const first = { page: { first: 20, after: null, last: null, before: null } };
    const end = Date.now() + 60000;
    let balance;
    let waiting;
    for (;;) {
        balance = (await plugin("balances", first).catch(() => null))?.edges.map((e) => e.node).find((n) => n.token?.id === 1)?.amount;
        if (balance !== undefined || Date.now() > end) break;
        await page.waitForTimeout(500);
    }
    expect(balance !== undefined && Number(balance) >= 20, `the wallet says @${A} has ${balance} of the network's token: not enough to buy a symbol with`);
    waiting = (await plugin("waiting", first)).edges.map((e) => e.node).filter((n) => n.incoming && n.token_id === 1);
    expect(waiting.length === 0, `a payment of the network's token still waits to be claimed: ${JSON.stringify(waiting).slice(0, 200)}`);
    return `${balance} PSI`;
});

await step("A TOKEN of the person's own, made in the wallet (the wallet's plugin, from the wallet's page): the token a symbol will go on", async () => {
    const receipt = await plugin("create", { precision: 4, max_issued: "1000000" });
    await page.goto(home);
    await ready();
    // Its number: the newest token this account created (asked of the symbol app's plugin, one token at a time).
    for (let id = 2; id < 400; id += 1) {
        const found = await plugin("token", { token: id }).catch(() => null);
        if (!found) break;
        if (found.yours) token = id;
    }
    expect(token > 1, `no token of @${A} was found (the wallet said: ${JSON.stringify(receipt).slice(0, 200)})`);
    return `token ${token}`;
});

/** A token given by its number: typed, behind "another token" where the person's own tokens are listed. */
const typeToken = async (number) => {
    if (await page.locator("#pick").count()) await page.selectOption("#pick", "another");
    await page.fill("#token", String(number));
};

await step("THE PICKER: the page offers to show the person's own tokens; the wallet asks whether Symbols may see them (its own page, one button here first); allowed, the token is chosen BY WHAT THE WALLET CALLS IT, with no number typed; a token without a name of its own gets one plain line and a link to the wallet's page where it is named", async () => {
    await check(FIRST);
    await page.check('input[name="where"][value="token"]');
    // Nothing was asked of the person by just opening the page: a button offers it, with an (i).
    await page.waitForSelector('[data-act="see-tokens"]', { timeout: 30000 });
    expect(!(await page.locator("#pick").count()), "the person's tokens are listed before they allowed it");
    await page.click('[data-act="see-tokens"]');
    await page.waitForSelector('#purchase .need [data-act="proceed"]', { timeout: 60000 });
    const need = await page.evaluate(() => ({ sentence: document.querySelector("#purchase .need p").textContent.trim(), buttons: [...document.querySelectorAll("#purchase button")].map((b) => b.textContent.trim()) }));
    expect(need.sentence.length > 10 && need.buttons.length === 1 && need.buttons[0] === "Continue in your wallet", `the page shows "${need.sentence}" and ${JSON.stringify(need.buttons)}`);
    await page.click('#purchase .need [data-act="proceed"]');
    await page.waitForFunction((h) => location.host === h && location.pathname === "/approve.html", `tokens.${root}`, { timeout: 45000 });
    const allow = page.locator("#approve");
    const end = Date.now() + 120000;
    for (;;) {
        if ((await allow.isVisible().catch(() => false)) && !(await allow.isDisabled().catch(() => true))) break;
        if (await page.locator("#other-act").isVisible().catch(() => false)) {
            await page.click("#other-act");
            await answerSignIn(A, `tokens.${root}`);
        }
        if (Date.now() > end) throw new Error(`the wallet's page never offered to decide: ${(await page.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 300)}`);
        await page.waitForTimeout(300);
    }
    const asks = (await page.locator("#decide").innerText()).replace(/\s+/g, " ").trim();
    expect(asks.includes("@symbol"), `the wallet's page asks: ${asks}`);
    await allow.click();
    await page.waitForFunction(() => !document.querySelector("#other")?.hidden || location.pathname !== "/approve.html", null, { timeout: 60000 });
    // (A read names no way back: the person returns to the symbol app themselves.)
    if (!page.url().startsWith(home)) await page.goto(home);
    await ready();
    await check(FIRST);
    await page.check('input[name="where"][value="token"]');
    await page.waitForSelector("#pick", { timeout: 60000 });
    tokenBefore = (await plugin("token", { token })).token.label;
    const options = await page.evaluate(() => [...document.querySelectorAll("#pick option")].map((o) => [o.value, o.textContent.trim()]));
    expect(options.some(([value, label]) => value === String(token) && label === tokenBefore), `the picker lists ${JSON.stringify(options)}; the wallet calls token ${token} "${tokenBefore}"`);
    expect(await page.locator("#token").isHidden(), "the number field shows beside the list");
    await page.selectOption("#pick", String(token));
    await page.waitForFunction(() => document.querySelector("#token-said .token-name"), null, { timeout: 30000 });
    expect((await text("#token-said .token-name")) === tokenBefore && !(await page.locator('[data-act="buy"]').isDisabled()), `chosen, the token reads "${await text("#token-said")}"`);
    // Its issuer has not named it: one plain line, and the wallet's page of that token.
    const line = await page.evaluate(() => { const p = document.querySelector("#purchase .unnamed"); return p ? { text: p.textContent.replace(/\s+/g, " ").trim(), href: p.querySelector("a").href } : null; });
    expect(line && line.text.startsWith("This token has no name of its own yet. Name it in your wallet") && line.href === `https://tokens.${root}/token/${token}`, `the line for a token without a name: ${JSON.stringify(line)}`);
    return `the page: "${need.sentence}" [Continue in your wallet]; the wallet: "${asks.slice(0, 120)}"; the picker: ${options.map(([, l]) => l).join(" | ")}; chosen: "${tokenBefore}"; "${line.text.slice(0, 70)}" -> ${line.href}`;
});

await step("BUY, kept for later: one press; the page shows the WALLET'S sentence and one button; approved on the wallet's page, the purchase goes through back here BY ITSELF, and the symbol is under Your symbols", async () => {
    await check(FIRST);
    await page.check('input[name="where"][value="later"]');
    const went = await buyThroughWallet(true);
    expect(went.label === `Buy ${FIRST.toUpperCase()} for ${price} PSI`, `the button said "${went.label}"`);
    expect(went.kind.includes("ok") && went.result === `${FIRST.toUpperCase()} is yours. Put it on one of your tokens whenever you like.`, `back from the wallet the page says "${went.result}"`);
    await page.waitForSelector(`#yours li[data-symbol="${FIRST}"]`, { timeout: 30000 });
    // Bought, it is no longer for sale.
    const again = await check(FIRST);
    expect(again.state === "taken", `after the purchase "${FIRST}" reads ${JSON.stringify(again)}`);
    return `[${went.label}] -> the page: "${went.need}" [Continue in your wallet] -> the wallet: "${went.asks}" -> back, by itself: "${went.result}"`;
});

await step("THE TOKEN, by its number (behind \"another token\"): typed, it is called as the WALLET calls it (its plugin's label); somebody else's token cannot take a symbol, and the page says so before anything is paid", async () => {
    await check(SECOND);
    await page.check('input[name="where"][value="token"]');
    await typeToken(1);
    await until("#token-said", "Only the account that created a token gives it a symbol.");
    expect(await page.locator('[data-act="buy"]').isDisabled(), "the button is live for somebody else's token");
    await typeToken(token);
    await page.waitForFunction(() => document.querySelector("#token-said .token-name"), null, { timeout: 30000 });
    const called = await text("#token-said .token-name");
    // As the WALLET calls it (its plugin's label, whatever its rule is on this chain): the page shows that and nothing of its own.
    tokenBefore = (await plugin("token", { token })).token.label;
    expect(called === tokenBefore && called.length > 0 && !(await page.locator('[data-act="buy"]').isDisabled()), `the token is called "${called}"; the wallet's label is "${tokenBefore}"`);
    return `token ${token} is shown as "${called}"; the network's token: "${await text("#token-said")}" was refused in words`;
});

await step("PUT ON A TOKEN: a symbol kept for later goes on the person's token from Your symbols with one press and no visit anywhere; the page says what the token is called now", async () => {
    await page.click(`#yours li[data-symbol="${FIRST}"] [data-act="put"]`);
    await page.fill(`#yours form[data-put="${FIRST}"] input[name="token"]`, String(token));
    await page.click(`#yours form[data-put="${FIRST}"] button[type="submit"]`);
    await until("#result", "is now called");
    const said = await text("#result");
    expect(said === `${tokenBefore} is now called ${FIRST.toUpperCase()}.`, `the page says "${said}"`);
    await page.waitForFunction((s) => !document.querySelector(`#yours li[data-symbol="${s}"]`), FIRST, { timeout: 30000 });
    expect(new URL(page.url()).href === home, `the page went to ${page.url()}`);
    // The token is now called by its symbol, with an (i) that shows its creator's name of it.
    const seen = await plugin("token", { token });
    expect(seen.token.label === FIRST.toUpperCase() && seen.symbol === FIRST.toUpperCase(), `the token reads ${JSON.stringify(seen)}`);
    await check(SECOND);
    await page.check('input[name="where"][value="token"]');
    // (In the list it is now marked as having a symbol and cannot be chosen; by its number the page says why.)
    expect(await page.evaluate((t) => document.querySelector(`#pick option[value="${t}"]`)?.disabled === true, String(token)), "the token that has a symbol can still be chosen in the list");
    await typeToken(token);
    await until("#token-said", `It is called ${FIRST.toUpperCase()} already`);
    return `"${said}"; then, asked for another symbol: "${await text("#token-said")}"`;
});

await step("DECLINED in the wallet: back here the page says so, nothing was bought, and it does not ask again", async () => {
    await check(SECOND);
    await page.check('input[name="where"][value="later"]');
    const went = await buyThroughWallet(false);
    expect(went.kind.includes("bad") && went.result === "You declined the payment in your wallet. Nothing was bought.", `after a decline the page says "${went.result}"`);
    expect(!(await page.locator("#purchase .need").count()), "the page asks again after a decline");
    const still = await check(SECOND);
    expect(still.state === "for-sale" && !(await page.locator(`#yours li[data-symbol="${SECOND}"]`).count()), `after a decline "${SECOND}" reads ${JSON.stringify(still)}`);
    return `"${went.result}"; ${SECOND.toUpperCase()} is still for sale`;
});

await step("BACK FROM THE WALLET AFTER MORE THAN TEN MINUTES (`?resume=1` with a choice kept that long ago): the page buys nothing by itself; it fills the form with what was chosen and says to check it and press Buy", async () => {
    await check(SECOND);
    await page.check('input[name="where"][value="later"]');
    await page.click('[data-act="buy"]');
    await page.waitForSelector('#purchase .need [data-act="proceed"]', { timeout: 60000 });
    // (The walk does not wait ten minutes: it makes the choice the page kept for this visit eleven minutes old, in
    // the page's own store, and changes nothing else of it.)
    const aged = await page.evaluate(() => {
        const kept = JSON.parse(sessionStorage.getItem("symbol-draft") ?? "null");
        if (!kept || typeof kept.at !== "number") return null;
        kept.at -= 11 * 60 * 1000;
        sessionStorage.setItem("symbol-draft", JSON.stringify(kept));
        return kept.name;
    });
    expect(aged === SECOND, `the page kept ${JSON.stringify(aged)} for the visit to the wallet`);
    await page.click('#purchase .need [data-act="proceed"]');
    await decideInWallet(true);
    await ready();
    await page.waitForFunction(() => /\S/.test(document.querySelector("#result")?.textContent ?? ""), null, { timeout: 60000 });
    const said = await text("#result");
    expect(said === "That was more than ten minutes ago. Check it and press Buy.", `back after more than ten minutes the page says "${said}"`);
    expect(!new URL(page.url()).search, `the address still says ${page.url()}`);
    // The form holds what was chosen, the name is still for sale, and the purchase is the person's press.
    const form = await page.evaluate(() => ({ name: document.querySelector("#symbol").value, where: document.querySelector('input[name="where"]:checked')?.value, offer: document.querySelector("#offer [data-offer]")?.dataset.offer, buy: document.querySelector('[data-act="buy"]')?.textContent.trim() ?? "" }));
    expect(form.name === SECOND.toUpperCase() && form.where === "later" && form.offer === "for-sale" && form.buy.startsWith(`Buy ${SECOND.toUpperCase()} for `), `the form holds ${JSON.stringify(form)}`);
    expect(!(await page.locator(`#yours li[data-symbol="${SECOND}"]`).count()) && (await plugin("offer", { name: SECOND })).state === "for-sale", `${SECOND.toUpperCase()} was bought without a press`);
    expect(await page.evaluate(() => sessionStorage.getItem("symbol-draft") === null), "the kept choice is still in the page's store: it could be used again");
    return `"${said}"; the form: ${form.name}, [${form.buy}]; nothing bought`;
});

await step("TAKEN OFF (the plugin's command, which the terminal and the wallet use): the symbol is back under Your symbols, and goes on again with one press", async () => {
    const off = await plugin("take_off", { token });
    expect(off.text === `${FIRST.toUpperCase()} is off its token. It is still yours, to put on a token again.`, `taking it off says "${off.text}"`);
    await page.reload();
    await ready();
    await page.waitForSelector(`#yours li[data-symbol="${FIRST}"]`, { timeout: 30000 });
    await page.click(`#yours li[data-symbol="${FIRST}"] [data-act="put"]`);
    await page.fill(`#yours form[data-put="${FIRST}"] input[name="token"]`, String(token));
    await page.click(`#yours form[data-put="${FIRST}"] button[type="submit"]`);
    await until("#result", "is now called");
    return `"${off.text}" then "${await text("#result")}"`;
});

await step("the signed-in walk had no page error and no refused request on the symbol app's page", async () => {
    expect(errors.length === 0, `page errors: ${errors.join(" | ")}`);
    expect(refusals.length === 0, `401: ${refusals.join(", ")}`);
});

await browser.close();
console.log(failed ? `${passed} passed, ${failed} FAILED${stop ? ", the rest not run" : ""}` : `all ${passed} passed`);
process.exit(failed ? 1 : 0);
