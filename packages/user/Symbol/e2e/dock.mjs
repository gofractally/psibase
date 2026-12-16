// The symbol app and the exchange FRAMED IN THE DOCK (`home.<network>`,
// gofractally/psibase#2444), in Chromium with a virtual passkey against a
// running node: a person signs up, opens Symbols from the dock and buys a
// symbol; the WALLET'S OWN approval page comes up on top, inside the dock;
// approved there, the same call of the symbol page is answered: one
// transaction, no page navigated, nothing to press twice. Then, with
// MARKET given, the Exchange from the dock: a deposit the same way.
//
// It uses the dock's own test library (packages/user/Home/ui/e2e/lib.mjs),
// which finds playwright-core beside itself: run from a directory that holds
// copies of lib.mjs and this file, and node_modules/playwright-core.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> \
//   [MARKET=<an exchange market's number> PSIBASE=<psibase> CHAIN_DIR=<the chain's directory> PAYER=<an account that holds both its tokens and posts without a key>] \
//   node dock.mjs <port>
//
// WHAT THE CHAIN MUST HAVE: the Home, AppStore, Symbol and Tokens packages
// of this tree (and Exchange, for the second part), sign-up open
// (tools/page-load/boot-chain.sh leaves it so).
//
// SYMBOLS IS NOT AMONG A NEW ACCOUNT'S APPS: the person adds it from the
// store's list on Home's front page ("Add"), and then opens it from the
// bar (the network's button, which lists the account's apps).
import { execFileSync } from "node:child_process";
import path from "node:path";

import { HOME, T, carryOn, check, done, frameOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const A = `dk${rand()}`;
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const NAME = letters(5);
const p = await person();
const { page, context } = p;
const shot = (name) => page.screenshot({ path: `${shots}/symex-${name}.png` }).catch(() => {});

/** Every transaction pushed by any page, frame or worker of this browser. */
const pushes = [];
context.on("request", (request) => {
    if (request.method() === "POST" && new URL(request.url()).pathname.endsWith("/push_transaction")) pushes.push(request.url());
});
/** The addresses the TAB was at: a navigation of the top-level page, by anybody. */
const tops = () => p.navigations.filter((n) => n.top).map((n) => n.url);
const atHome = (who) => async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account)) === who;

/**
 * Opens `app` from the bar, as a person does: the network's button (the bar's first), and the app's row in what
 * drops down, among the favourites or under "All apps". Nothing is asked first: an app of the account's dock opens
 * as the account at once, and the dock puts no note over it.
 */
const open = async (app, up) => {
    if (frameOf(page, app) && (await page.evaluate((a) => window.__home?.active === a, app)) && (await frameOf(page, app).evaluate(up).catch(() => false))) return "it was open";
    await page.click("#net");
    await page.waitForSelector("#panel-net.open", { timeout: T });
    const row = page.locator(`#panel-net.open [data-open="${app}"]:visible`).first();
    if (!(await row.isVisible().catch(() => false))) await page.locator('#panel-net.open [data-do="net-all"]:visible').first().click();
    await row.click({ timeout: T });
    const end = Date.now() + T;
    for (;;) {
        const f = frameOf(page, app);
        if (f && new URL(page.url()).host === `home.${root}` && (await f.evaluate(up).catch(() => false))) break;
        if (Date.now() > end) throw new Error(`${app} did not come up in its frame; the dock says: "${(await page.locator("#note:not([hidden])").innerText().catch(() => "")).replace(/\s+/g, " ")}"`);
        await page.waitForTimeout(150);
    }
    check(!(await page.locator("#note:not([hidden])").isVisible().catch(() => false)), `the dock's note is over ${app}: ${(await page.locator("#note").innerText().catch(() => "")).replace(/\s+/g, " ")}`);
    return "nothing was asked";
};
/** The wallet's approval page, as a frame of the dock on top of the asking app. */
const approval = () => page.frames().find((f) => f.parentFrame() === page.mainFrame() && new URL(f.url() || "about:blank").host === `tokens.${root}` && new URL(f.url()).pathname === "/approve.html");
/** The dock has the wallet's approval page on top: what its bar says, and what the wallet's page says it was asked. */
const asked = async (asker) => {
    await page.waitForSelector("#ask:not([hidden])", { timeout: T });
    const bar = (await page.locator("#ask > header").innerText()).replace(/\s+/g, " ");
    const f = approval();
    check(f, "the page on top is not the wallet's approval page");
    const url = new URL(f.url());
    check(/^[0-9a-f]{32}$/.test(url.searchParams.get("request") ?? "") && url.searchParams.get("user") === A && [...url.searchParams.keys()].length === 2, `its address is ${f.url()}`);
    await f.getByTestId("approve-yes").waitFor({ timeout: T });
    const who = (await f.getByTestId("approve-asker").innerText()).trim();
    check(who === `@${asker}`, `the wallet's page says ${who} asks`);
    return { bar, asks: (await f.getByTestId("approve-asks").innerText()).replace(/\s+/g, " ").trim() };
};
const approve = async () => {
    // (The wallet's page holds Approve for a moment after it comes into view or is given the focus.)
    await page.waitForTimeout(1500);
    await approval().getByTestId("approve-yes").click();
    await page.waitForSelector("#ask", { state: "hidden", timeout: T });
    check(!approval(), "the wallet's approval page is still there");
};

await step(p, `${A} signs up, and the dock opens as ${A}; Symbols is in the store's list on the front page, and "Add" puts it among the account's apps by its name`, async () => {
    await signUpAtWww(p, A);
    await page.goto(`${HOME}/`);
    await carryOn(p, A, atHome(A), 60000);
    await page.waitForFunction(() => window.__home.store.read === true, null, { timeout: T });
    // (A new account's dock opens on its profile's welcome. The front page is the bar's Home: the network's button, then Home.)
    if (!(await page.locator("#desktop").isVisible())) {
        await page.click("#net");
        await page.waitForSelector("#panel-net.open", { timeout: T });
        await page.locator('#panel-net.open [data-do="desktop"]:visible').first().click({ timeout: T });
    }
    await page.waitForSelector("#desktop:not([hidden])", { timeout: T });
    await page.waitForSelector('#tiles [data-open="tokens"]', { timeout: T });
    const before = await page.evaluate(() => [...document.querySelectorAll("#tiles [data-open]")].map((t) => t.getAttribute("data-open")));
    if (!before.includes("symbol")) {
        const add = page.locator('#desktop [data-add="symbol"]');
        check(await add.count(), `Symbols is neither among the account's apps (${before.join(", ")}) nor in the store's list on the front page (its package is not installed, or has no listing)`);
        const label = await add.getAttribute("aria-label");
        check(label === "Add Symbols to your apps", `the store's button for it is labelled "${label}"`);
        await add.click();
    }
    await page.waitForSelector('#tiles [data-open="symbol"]', { timeout: T });
    const name = (await page.locator('#tiles [data-open="symbol"] b').innerText()).trim();
    check(name === "Symbols", `among the account's apps it is called "${name}"`);
    return `the account's apps: ${before.join(", ")}; then, added: ${name}`;
});

await step(p, "the invite's gift is the account's own from its sign-up: the wallet (its own page, in the dock) says 100.0000 of the network's token, and nothing waits to be claimed", async () => {
    // (Every new account enters by an invite, and its sign-up accepts the network's token and takes the invite's
    // gift: gofractally/psibase#2532. Before, the payment waited in the wallet and was accepted here.)
    await open("tokens", () => !!document.querySelector('[data-testid="token-row"], [data-testid="group"]'));
    const f = frameOf(page, "tokens");
    const page1 = { page: { first: 20, after: null, last: null, before: null } };
    const call = (method, args) => f.evaluate(async ([m, a]) => (await import("/common/common-lib.js")).clientPlugin().call(m, a), [method, args]);
    const end = Date.now() + T;
    let balance;
    for (;;) {
        balance = (await call("balances", page1)).edges.map((e) => e.node).find((n) => n.token?.id === 1)?.amount;
        if (balance === "100.0000" || Date.now() > end) break;
        await page.waitForTimeout(500);
    }
    check(balance === "100.0000", `the balance is ${balance}`);
    const waits = (await call("waiting", page1)).edges.map((e) => e.node).filter((n) => n.incoming && n.token_id === 1);
    check(waits.length === 0, `a payment of the network's token still waits: ${JSON.stringify(waits).slice(0, 200)}`);
    return "100.0000 PSI";
});

let symbols;
await step(p, "SYMBOLS, opened from the dock: its page runs in a frame, makes no frame of its own, shows the dock's account and hides its own account corner", async () => {
    const said = await open("symbol", () => document.querySelector("h1")?.textContent === "Symbols" && !!document.querySelector("#yours p, #yours ul"));
    symbols = frameOf(page, "symbol");
    check(page.frames().filter((x) => x.parentFrame() === symbols).length === 0, "the symbol page made a frame of its own in the dock");
    await symbols.waitForFunction(() => /You have no symbols waiting|Sign in to see/.test(document.querySelector("#yours")?.textContent ?? ""), null, { timeout: T });
    const yours = (await symbols.locator("#yours").innerText()).replace(/\s+/g, " ");
    check(yours.includes("You have no symbols waiting"), `in the dock the page says of the person's symbols: "${yours}" (it does not know the dock's account)`);
    const corner = await symbols.evaluate(() => { const el = document.querySelector("[data-dock-hide]"); return getComputedStyle(el).display; });
    check(corner === "none", `the page's own account corner is shown in the dock (display: ${corner})`);
    await shot("1-symbols");
    return `${said}; "${yours}"`;
});

await step(p, "THE PICKER in the dock: \"Choose from my tokens\" brings the WALLET'S page up on top, asking whether Symbols may see them; allowed, it comes down and the symbol page's same call is answered: the person's own tokens (none yet, said in words), and nobody navigated", async () => {
    await symbols.fill("#symbol", NAME);
    await symbols.click("#check");
    await symbols.waitForFunction(() => document.querySelector('#offer [data-offer="for-sale"]'), null, { timeout: T });
    await symbols.check('input[name="where"][value="token"]');
    await symbols.waitForSelector('[data-act="see-tokens"]', { timeout: T });
    const before = tops().length;
    await symbols.click('[data-act="see-tokens"]');
    await page.waitForSelector("#ask:not([hidden])", { timeout: T });
    const f = approval();
    check(f, "the page on top is not the wallet's approval page");
    await f.locator("#approve").waitFor({ timeout: T });
    const asks = (await f.locator("#decide").innerText()).replace(/\s+/g, " ").trim();
    check(asks.includes("@symbol"), `the wallet's page asks: ${asks}`);
    check((await symbols.locator("#purchase .need").count()) === 0, "the symbol page shows its own \"Continue in your wallet\" in the dock");
    await page.waitForTimeout(1500);
    await f.locator("#approve").click();
    await page.waitForSelector("#ask", { state: "hidden", timeout: T });
    await symbols.waitForSelector("#pick, [data-no-tokens]", { timeout: T });
    const shown = (await symbols.locator(".token-line").innerText()).replace(/\s+/g, " ").trim();
    check(shown.includes("You have not created a token yet"), `allowed, the symbol page shows: ${shown}`);
    check(tops().length === before && new URL(page.url()).host === `home.${root}`, `the tab navigated: ${tops().slice(before).join(", ")}`);
    return `the wallet's page: "${asks.slice(0, 120)}"; then the symbol page: "${shown.slice(0, 80)}"`;
}, false);

await step(p, "BUY A SYMBOL in the dock: one press on the symbol page; the WALLET'S approval page comes up on top, named as the wallet's; the tab went nowhere and the symbol page shows no button of its own for it", async () => {
    await symbols.fill("#symbol", NAME);
    await symbols.click("#check");
    await symbols.waitForFunction(() => document.querySelector('#offer [data-offer="for-sale"]'), null, { timeout: T });
    const offer = (await symbols.locator("#offer [data-offer]").innerText()).trim();
    await symbols.check('input[name="where"][value="later"]');
    const before = tops().length;
    const from = pushes.length;
    await symbols.click('[data-act="buy"]');
    const said = await asked("symbol");
    check(/\bWallet\b/.test(said.bar), `the dock's bar over it says: ${said.bar}`);
    check(tops().length === before && new URL(page.url()).host === `home.${root}`, `the tab navigated: ${tops().slice(before).join(", ")}`);
    check(pushes.length === from, `a transaction was pushed before the person decided (${pushes.length - from})`);
    check((await symbols.locator("#purchase .need").count()) === 0, "the symbol page shows its own \"Continue in your wallet\" in the dock");
    await shot("2-asked");
    return `${offer} -> the dock: "${said.bar}"; the wallet's page: "${said.asks}"`;
});

await step(p, "approved ON THE WALLET'S PAGE: it comes down, the symbol page's SAME call is answered, ONE transaction was signed with no further question, nobody navigated, and the symbol is under Your symbols", async () => {
    const before = tops().length;
    const from = pushes.length;
    await approve();
    await symbols.waitForFunction(() => /\S/.test(document.querySelector("#result")?.textContent ?? ""), null, { timeout: T });
    const result = (await symbols.locator("#result").innerText()).trim();
    check(result === `${NAME.toUpperCase()} is yours. Put it on one of your tokens whenever you like.`, `the symbol page says "${result}"`);
    check(pushes.length === from + 1, `pushed ${pushes.length - from} transaction(s)`);
    check(tops().length === before && new URL(page.url()).host === `home.${root}`, `the tab navigated: ${tops().slice(before).join(", ")}`);
    await symbols.waitForSelector(`#yours li[data-symbol="${NAME}"]`, { timeout: T });
    await shot("3-bought");
    return `"${result}"; one transaction; the tab stayed at ${new URL(page.url()).host}`;
});

await step(p, "declined on the wallet's page: it comes down and the symbol page says so; nothing was bought", async () => {
    const other = letters(5);
    await symbols.fill("#symbol", other);
    await symbols.click("#check");
    await symbols.waitForFunction(() => document.querySelector('#offer [data-offer="for-sale"]'), null, { timeout: T });
    await symbols.check('input[name="where"][value="later"]');
    const from = pushes.length;
    await symbols.click('[data-act="buy"]');
    await asked("symbol");
    await page.waitForTimeout(1500);
    await approval().getByTestId("approve-no").click();
    await page.waitForSelector("#ask", { state: "hidden", timeout: T });
    await symbols.waitForFunction(() => /\S/.test(document.querySelector("#result")?.textContent ?? ""), null, { timeout: T });
    const result = (await symbols.locator("#result").innerText()).trim();
    check(result === "You declined the payment in your wallet. Nothing was bought.", `the symbol page says "${result}"`);
    check(pushes.length === from, `pushed ${pushes.length - from} transaction(s)`);
    return `"${result}"`;
}, false);

// ---- the Exchange, where a market is named
const MARKET = process.env.MARKET;
if (!MARKET) console.log("NOTE the Exchange part was not run: MARKET (a market's number), PSIBASE, CHAIN_DIR and PAYER name what it needs");
else {
    const cli = process.env.PSIBASE;
    const socket = path.join(process.env.CHAIN_DIR ?? "", "socket");
    const payer = process.env.PAYER ?? "maker";
    const push = (actions) => execFileSync(cli, ["push", "-", "-a", `http://${process.env.PSIBASE_HOST ?? "psibase.localhost"}/`, "--proxy", `unix:${socket}`], { input: JSON.stringify(actions), stdio: ["pipe", "pipe", "pipe"] });
    const own = (account) => ({ trustee: account, beneficiary: account, kind: 0, tag: "" });
    let exchange;
    let quote;

    await step(p, "THE EXCHANGE, opened from the dock: the market comes up in a frame, with no frame of its own, as the dock's account", async () => {
        await page.goto(`${HOME}/@exchange/?market=${MARKET}`);
        await carryOn(p, A, atHome(A), 60000);
        const said = await open("exchange", () => /\d/.test(document.querySelector("#ticker-price")?.textContent ?? ""));
        exchange = frameOf(page, "exchange");
        check(page.frames().filter((x) => x.parentFrame() === exchange).length === 0, "the exchange's page made a frame of its own in the dock");
        await exchange.waitForFunction((a) => (document.querySelector("#balance-account")?.textContent ?? "").includes("@" + a), A, { timeout: T });
        quote = await exchange.evaluate(async (m) => (await (await import("/common/common-lib.js")).clientPlugin().call("market_typed", { market: String(m) })).quote, MARKET);
        await shot("4-exchange");
        return `${said}; the market's quote token is ${quote.symbol}`;
    }, false);

    await step(p, "A DEPOSIT in the dock: the token is paid to the person and accepted in the wallet; the Deposit ticket is sent from the exchange's page; the WALLET'S approval page comes up on top; approved, the exchange's same call is answered with its receipt: one transaction, nobody navigated", async () => {
        // Paid by another account, outside the browser; accepted and claimed by the person, in the wallet.
        push([{ sender: payer, service: "tokens", method: "transfer", data: { token_id: quote.id, from: own(payer), to: own(A), amount: { value: 50000 }, memo: "dock test", data: "", flags: 0, terms: 0 } }]);
        await open("tokens", () => !!document.querySelector('[data-testid="token-row"], [data-testid="group"]'));
        const wallet = frameOf(page, "tokens");
        const call = (method, args) => wallet.evaluate(async ([m, a]) => (await import("/common/common-lib.js")).clientPlugin().call(m, a), [method, args]);
        const end = Date.now() + T;
        let mine;
        for (;;) {
            mine = (await call("waiting", { page: { first: 20, after: null, last: null, before: null } })).edges.map((e) => e.node).find((n) => n.incoming && n.token_id === quote.id);
            if (mine || Date.now() > end) break;
            await page.waitForTimeout(500);
        }
        check(mine, "what was paid does not wait in the wallet");
        await call("accept", { token: quote.id, creditor: mine.creditor, tag: mine.tag, memo: "" });
        await open("exchange", () => /\d/.test(document.querySelector("#ticker-price")?.textContent ?? ""));
        exchange = frameOf(page, "exchange");
        await exchange.click('[data-ticket="deposit"]');
        await exchange.selectOption("#funds-form-token", String(quote.id));
        await exchange.fill('#funds-form [name="amount"]', "1.5");
        await exchange.waitForFunction(() => { const b = document.querySelector('#funds-form button[type="submit"]'); return b && !b.disabled; }, null, { timeout: T });
        const before = tops().length;
        const from = pushes.length;
        await exchange.click('#funds-form button[type="submit"]');
        const said = await asked("exchange");
        check(pushes.length === from, "a transaction was pushed before the person decided");
        check((await exchange.locator("#funds-need .need-user").count()) === 0, "the exchange's page shows its own \"Continue in your wallet\" in the dock");
        await approve();
        await exchange.waitForFunction(() => { const t = document.querySelector("#toast"); return t && !t.hidden && t.className !== "pending"; }, null, { timeout: T });
        const toast = await exchange.evaluate(() => ({ text: document.querySelector("#toast").textContent, kind: document.querySelector("#toast").className }));
        check(toast.kind !== "error" && /^Deposit: applied/.test(toast.text), `the exchange's page says "${toast.text}"`);
        check(pushes.length === from + 1, `pushed ${pushes.length - from} transaction(s)`);
        check(tops().length === before && new URL(page.url()).host === `home.${root}`, `the tab navigated: ${tops().slice(before).join(", ")}`);
        await shot("5-deposited");
        return `the wallet's page: "${said.asks}" -> the exchange: "${toast.text}"`;
    }, false);
}

await done();
