// A FIRST-TIME PERSON ON AN EXCHANGE NOBODY HAS USED, in the dock: a fresh
// chain with NO market and no seeding, an account that has only claimed its
// PSI, the Exchange opened from the dock for the first time. What they see
// must be a finished page that says what to do first; the Deposit tab must
// list the tokens they hold, by the wallet's label, or say plainly why not,
// and never speak of "token 0".
//
// Run from a directory that holds the dock's test library (lib.mjs), this
// file and node_modules/playwright-core, against a chain booted by
// tools/page-load/boot-chain.sh and NOTHING else:
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> node first-time.mjs <port>
import { execFileSync } from "node:child_process";
import path from "node:path";

import { HOME, T, carryOn, check, done, frameOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const A = `dk${rand()}`;
const p = await person();
const { page, context } = p;
const shot = (name) => page.screenshot({ path: `${shots}/first-${name}.png` }).catch(() => {});

/** Every transaction pushed by any page, frame or worker of this browser. */
const pushes = [];
context.on("request", (request) => {
    if (request.method() === "POST" && new URL(request.url()).pathname.endsWith("/push_transaction")) pushes.push(request.url());
});
/** The addresses the TAB was at: a navigation of the top-level page, by anybody. */
const tops = () => p.navigations.filter((n) => n.top).map((n) => n.url);
const atHome = (who) => async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account)) === who;

/** Opens `app` from the dock and brings its page up: the dock's own question, once, if the app was never opened as this account. */
const open = async (app, up) => {
    await page.click(`#dock [data-open="${app}"]`);
    const end = Date.now() + T;
    let asked = "nothing was asked";
    for (;;) {
        const f = frameOf(page, app);
        if (f && new URL(page.url()).host === `home.${root}` && (await f.evaluate(up).catch(() => false))) return asked;
        if (Date.now() > end) throw new Error(`${app} did not come up in its frame`);
        const connect = page.locator('#note:not([hidden]) [data-do="connect"]');
        if (new URL(page.url()).host === `home.${root}` && (await connect.isVisible().catch(() => false))) {
            asked = `the dock said "${(await page.locator("#note").innerText()).replace(/\s+/g, " ").slice(0, 80)}"`;
            await connect.click();
            await carryOn(p, A, async () => new URL(page.url()).host === `home.${root}`, 60000);
        }
        await page.waitForTimeout(150);
    }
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

await step(p, `${A} signs up, and the dock opens as ${A}; Exchange is among the apps`, async () => {
    await signUpAtWww(p, A);
    await page.goto(`${HOME}/`);
    const entered = atHome(A);
    const quiet = await carryOn(p, A, entered, 20000).then(() => true, () => false);
    if (!quiet) {
        await page.waitForSelector('#welcome:not([hidden]) [data-do="sign-in"]', { timeout: T });
        await page.click('#welcome:not([hidden]) [data-do="sign-in"]');
        await carryOn(p, A, entered, 90000);
    }
    await page.waitForSelector('#dock [data-open="tokens"]', { timeout: T });
    const names = await page.locator("#dock .item .label").allInnerTexts();
    check(names.includes("Exchange"), `the dock lists ${names.join(", ")}: Exchange is not among them`);
    return `the dock: ${names.join(", ")}`;
});

await step(p, "the welcome payment is accepted and claimed in the wallet (the wallet's own page, in the dock)", async () => {
    await open("tokens", () => !!document.querySelector('[data-testid="token-row"], [data-testid="group"]'));
    const f = frameOf(page, "tokens");
    // The wallet's plugin, from the wallet's own page: what waits is accepted and claimed.
    const page1 = { page: { first: 20, after: null, last: null, before: null } };
    const call = (method, args) => f.evaluate(async ([m, a]) => (await import("/common/common-lib.js")).clientPlugin().call(m, a), [method, args]);
    const end = Date.now() + T;
    let mine;
    for (;;) {
        mine = (await call("waiting", page1)).edges.map((e) => e.node).find((n) => n.incoming && n.creditor === "genesis");
        if (mine || Date.now() > end) break;
        await page.waitForTimeout(500);
    }
    check(mine, "no welcome payment waits for the account");
    await call("accept", { token: mine.token_id, creditor: "genesis", tag: mine.tag, memo: "" });
    let balance;
    for (;;) {
        balance = (await call("balances", page1)).edges.map((e) => e.node).find((n) => n.token?.id === 1)?.amount;
        if (balance === "100.0000" || Date.now() > end) break;
        await page.waitForTimeout(500);
    }
    check(balance === "100.0000", `the balance is ${balance}`);
    return "100.0000 PSI";
});


let exchange;
const everything = () => exchange.evaluate(() => document.body.innerText.replace(/\s+/g, " "));

await step(p, "THE EXCHANGE with no market, opened from the dock for the first time: a finished page that says there is no market yet and what to do first; nothing on it speaks of a token by a number nobody chose", async () => {
    const said = await open("exchange", () => /No market yet/.test(document.querySelector("#orders-content")?.textContent ?? ""));
    exchange = frameOf(page, "exchange");
    const chart = (await exchange.locator("#depth-chart").innerText()).replace(/\s+/g, " ").trim();
    const orders = (await exchange.locator("#orders-content").innerText()).replace(/\s+/g, " ").trim();
    check(chart.startsWith("No market yet"), `where the chart would be: "${chart}"`);
    check(orders.includes("deposit the two tokens you want traded against each other, then choose Markets and create the market"), `where the orders would be: "${orders}"`);
    const all = await everything();
    check(!/token 0\b|there is no token|undefined|NaN/i.test(all), `the page says: ${all.slice(0, 400)}`);
    await exchange.click('nav [data-view="markets"]');
    const list = (await exchange.locator("#market-list").innerText()).replace(/\s+/g, " ").trim();
    check(list.startsWith("No market yet"), `the list of markets says: "${list}"`);
    await exchange.click('nav [data-view="trade"]');
    await shot("1-no-market");
    return `${said}; chart: "${chart}"; orders: "${orders}"; markets: "${list}"`;
});

await step(p, "THE DEPOSIT TAB on that first visit: it says plainly that the exchange cannot see the wallet's tokens yet, with ONE button to show them; no empty list, and no \"token 0\"", async () => {
    await exchange.click('[data-ticket="deposit"]');
    await exchange.waitForSelector('#ticket-content [data-no-tokens="deposit"]', { timeout: T });
    const said = (await exchange.locator("#ticket-content").innerText()).replace(/\s+/g, " ").trim();
    check(said.includes("The exchange lists the tokens your wallet holds once you let it see them"), `the Deposit tab says: "${said}"`);
    const buttons = await exchange.locator("#ticket-content button:visible").allInnerTexts();
    check(buttons.length === 1 && buttons[0].trim() === "Show the tokens in my wallet", `its buttons: ${JSON.stringify(buttons)}`);
    check((await exchange.locator("#ticket-content select").count()) === 0, "an empty list of tokens is shown");
    check(!/token 0\b|there is no token/i.test(await everything()), `the page says: ${(await everything()).slice(0, 400)}`);
    // The Withdraw tab, with nothing here yet, says so.
    await exchange.click('[data-ticket="withdraw"]');
    await exchange.waitForSelector('#ticket-content [data-no-tokens="withdraw"]', { timeout: T });
    const out = (await exchange.locator("#ticket-content").innerText()).replace(/\s+/g, " ").trim();
    check(out.includes("Nothing to withdraw"), `the Withdraw tab says: "${out}"`);
    await exchange.click('[data-ticket="deposit"]');
    await exchange.waitForSelector('#ticket-content [data-no-tokens="deposit"]', { timeout: T });
    await shot("2-deposit-first");
    return `Deposit: "${said}" [${buttons[0].trim()}]; Withdraw: "${out}"`;
});

await step(p, "the button: the WALLET'S page comes up on top, asking whether the exchange may see the balances; allowed, it comes down and the Deposit tab LISTS WHAT THE PERSON HOLDS, by the wallet's label (PSI), with nobody navigating", async () => {
    const before = tops().length;
    await exchange.click("#ticket-content [data-grant]");
    await page.waitForSelector("#ask:not([hidden])", { timeout: T });
    const f = approval();
    check(f, "the page on top is not the wallet's approval page");
    await f.locator("#approve").waitFor({ timeout: T });
    const asks = (await f.locator("#decide").innerText()).replace(/\s+/g, " ").trim();
    check(asks.includes("@exchange"), `the wallet's page asks: ${asks}`);
    await page.waitForTimeout(1500);
    await f.locator("#approve").click();
    await page.waitForSelector("#ask", { state: "hidden", timeout: T });
    await exchange.waitForSelector("#funds-form-token option", { state: "attached", timeout: T });
    const options = await exchange.evaluate(() => [...document.querySelectorAll("#funds-form-token option")].map((o) => o.textContent.trim()));
    // (How the wallet calls the network's token, asked of the exchange's plugin, which asks the wallet.)
    const psi = await exchange.evaluate(async () => (await (await import("/common/common-lib.js")).clientPlugin().call("token", { id: 1 })).symbol);
    check(options.length >= 1 && options.includes(psi), `the Deposit tab lists ${JSON.stringify(options)}; the wallet calls the network's token "${psi}"`);
    // No token is shown by a bare number, and nothing of a market that is not there.
    check(options.every((o) => !/#\d/.test(o) || o === psi), `a token is listed by its number: ${JSON.stringify(options)}`);
    check(!/\bBTC\b|\bUSD\b/.test(await everything()), `the page names a pair that is not there: ${(await everything()).slice(0, 300)}`);
    check(tops().length === before && new URL(page.url()).host === `home.${root}`, `the tab navigated: ${tops().slice(before).join(", ")}`);
    check(!/token 0\b|there is no token/i.test(await everything()), `the page says: ${(await everything()).slice(0, 400)}`);
    await shot("3-deposit-listed");
    return `the wallet's page: "${asks.slice(0, 120)}"; the Deposit tab then lists: ${options.join(" | ")}`;
});

await step(p, "and the first deposit goes through from there: the wallet's page on top, approved, one transaction, the receipt on the exchange's page", async () => {
    await exchange.fill('#funds-form [name="amount"]', "2");
    await exchange.waitForFunction(() => { const b = document.querySelector('#funds-form button[type="submit"]'); return b && !b.disabled; }, null, { timeout: T });
    const from = pushes.length;
    await exchange.click('#funds-form button[type="submit"]');
    const said = await asked("exchange");
    await approve();
    await exchange.waitForFunction(() => { const t = document.querySelector("#toast"); return t && !t.hidden && t.className !== "pending"; }, null, { timeout: T });
    const toast = await exchange.evaluate(() => ({ text: document.querySelector("#toast").textContent, kind: document.querySelector("#toast").className }));
    check(toast.kind !== "error" && /^Deposit: applied/.test(toast.text), `the exchange's page says "${toast.text}"`);
    check(pushes.length === from + 1, `pushed ${pushes.length - from} transaction(s)`);
    return `the wallet's page: "${said.asks}" -> "${toast.text}"`;
}, false);

await done();
