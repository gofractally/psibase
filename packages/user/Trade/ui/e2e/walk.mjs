// The Trade page against a REAL build of the service, in Chromium with
// virtual passkeys, three people in three browser profiles:
//
// - A, with two tokens in the wallet and nothing at the exchange, OPENS A
//   MARKET IN ONE PRESS (the two deposits and the market, one transaction);
// - B ADDS TO ITS POOL, funded from the wallet in the same step;
// - C deposits and TAKES against it; A's share is worth more by the fee;
// - A TAKES ITS SHARE OUT and WITHDRAWS to the wallet;
// - C in a market with a book: orders, the one balance spent with nothing
//   put in front, a cancel, Cancel all orders, the account's view and the
//   history as a table, a take whose rest is not placed.
// Every step is asserted by what the page shows. Page loads are timed.
//
// The chain: walk-chain.sh. Run from a directory that holds
// node_modules/playwright-core and copies of packages/user/{Trade,Home,Tokens}/ui/e2e/*.mjs:
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=<ca.pem> PSIBASE=<psibase> CHAIN_DIR=<dir> SHOTS=<dir> node walk.mjs <port>
import { T, browser, carryOn, check, done, originOf, person, rand, root, shots, step } from "../../../Home/ui/e2e/lib.mjs";
import { requireCli } from "../../../Tokens/ui/e2e/chain-cli.mjs";
import { heldFor } from "../../../Tokens/ui/e2e/groups.mjs";
import { claimWelcome } from "../../../Tokens/ui/e2e/welcome.mjs";

const port = process.argv[2];
const TRADE = originOf("trade");
const cli = requireCli(port);
// (A refused push says why in what the client wrote: that is the step's failure.)
for (const method of ["push", "pushed"]) {
    const run = cli[method];
    cli[method] = (...args) => {
        try {
            return run(...args);
        } catch (e) {
            throw new Error(`${method} refused: ${String(e.stderr ?? e.message).replace(/\s+/g, " ").slice(-500)}`);
        }
    };
}
const ISS = "iss" + rand();
const own = (a) => ({ trustee: a, beneficiary: a, kind: 0, tag: "" });
const aside = (a) => ({ trustee: a, beneficiary: "trade", kind: 16, tag: "" });
const tokens = (sender, method, data) => ({ sender, service: "tokens", method, data });
const transfer = (sender, token, from, to, units) => tokens(sender, "transfer", { token_id: token, from, to, amount: { value: units }, memo: "", data: "", flags: 0, terms: 0 });
const trade = (sender, method, data) => ({ sender, service: "trade", method, data });

/** One person: a browser profile with its own passkeys, and what its page's console said. */
const someone = async (prefix) => {
    const p = await person({ width: 1280, height: 900 });
    p.name = prefix + rand();
    p.heard = [];
    p.page.on("console", (m) => p.heard.push(m.text().slice(0, 4000)));
    return p;
};
const A = await someone("ann");
const B = await someone("bob");
const C = await someone("cat");

const text = (p, sel) => p.page.locator(sel).first().innerText({ timeout: T });
const visible = (p, sel) => p.page.locator(sel).first().isVisible().catch(() => false);
const frame = (p) => p.page.evaluate(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))));
const shot = (p, label) => p.page.screenshot({ path: `${shots}/${label}.png`, fullPage: true });
const flat = (s) => s.replace(/\s+/g, " ").trim();
const num = (s) => Number(String(s).replace(/,/g, ""));
/** Waits until `scope` says something (ok, a problem, or the wallet's question) that matches. */
const said = async (p, scope, pattern, ms = 60000) => {
    await p.page.waitForFunction(([s, r]) => [...document.querySelectorAll(`${s} .trade-ok, ${s} .trade-problem, ${s} .trade-need`)].some((el) => new RegExp(r).test(el.textContent)), [scope, pattern.source], { timeout: ms }).catch(async () => {
        throw new Error(`"${pattern.source}" was not said in ${scope}; it shows: ${flat(await p.page.locator(scope).innerText().catch(() => "")).slice(-400)}`);
    });
};
const orders = (p) => p.page.locator("#orders .trade-row:visible").allInnerTexts().then((rows) => rows.map((r) => r.replace(/\n/g, " | ")));
/** The market the page has open (its number), as the page holds it. */
const marketOpen = (p) => p.page.evaluate(() => window.__tradeStore?.marketId ?? 0);
const marketShown = (p) => p.page.evaluate(() => ((el) => (!el ? "" : el.tagName === "SELECT" ? el.selectedOptions[0].textContent : el.innerText))(document.querySelector(".trade-market")));

/** How long a page took to show what a person reads first, from the start of its navigation (ms). */
const loads = [];
const load = async (p, what, url, ready) => {
    await p.page.goto(url);
    await p.page.waitForFunction(ready, null, { timeout: T });
    const ms = Math.round(await p.page.evaluate(() => performance.now()));
    const parts = await p.page.evaluate(() => (window.__tradeStore ? window.__tradeStore.timing : null)).catch(() => null);
    loads.push({ what, ms, parts });
    return ms;
};

/**
 * Waits for what an action changed to SHOW, with no reload: then it came by the service's event. If it does not,
 * the step fails saying so (a page that needs a reload is a fault of the walk's subject).
 */
const events = { by: 0 };
const shown = async (p, what, fn, arg, ms = 20000) => {
    const ok = await p.page.waitForFunction(fn, arg, { timeout: ms }).then(() => true, () => false);
    if (!ok) throw new Error(`${what}: not shown by its event within ${ms / 1000} s`);
    events.by += 1;
    await frame(p);
    return `${what}: by its event`;
};

/** Signs a person up at the Trade page and waits for the ticket. */
const signUp = async (p, market) => {
    await p.page.goto(`${TRADE}/?market=${market}`);
    await p.page.waitForFunction((host) => location.host !== host || !!document.querySelector("#pool-price, #sign-in"), `trade.${root}`, { timeout: T });
    if (await visible(p, "#sign-in")) await p.page.click("#sign-in");
    await carryOn(p, p.name, async () => new URL(p.page.url()).host === `trade.${root}` && (await visible(p, "#ticket")));
};

/** The wallet's screen of a token, past "Continue as …" on the wallet's first visit. */
const toToken = async (p, token) => {
    const { page } = p;
    const url = `https://tokens.${root}/token/${token}`;
    const there = () => new URL(page.url()).host === `tokens.${root}` && new URL(page.url()).pathname === `/token/${token}`;
    const balance = page.locator('main [data-testid="token-balance"]');
    if (!there()) await page.goto(url);
    const end = Date.now() + 90000;
    let again = false;
    while (!(there() && (await balance.first().isVisible().catch(() => false)))) {
        if (Date.now() > end) throw new Error(`the wallet's screen of token ${token} was not reached; at ${page.url()}`);
        for (const f of page.frames()) {
            const button = f.getByRole("button", { name: /^Continue as / }).first();
            if (await button.isVisible().catch(() => false)) {
                await button.click().catch(() => {});
                break;
            }
        }
        if (!again && !there() && new URL(page.url()).host === `tokens.${root}` && (await page.locator('[data-testid="tabbar"]').isVisible().catch(() => false))) {
            again = true;
            await page.goto(url);
        }
        await page.waitForTimeout(400);
    }
};

/**
 * A payment of a token the person has not accepted WAITS in the wallet. The person takes it there, as a person
 * does: the row's button accepts the token's terms and claims the payment, in one go; then "Always accept".
 */
const takeWaiting = async (p, token, from) => {
    const { page } = p;
    await toToken(p, token);
    const main = page.locator("main");
    const waiting = heldFor(main, from, { what: "waiting" });
    await waiting.first().waitFor({ timeout: T });
    const button = waiting.first().getByRole("button", { name: /terms to claim$|^Claim$/ }).first();
    const name = (await button.innerText()).trim();
    await button.click();
    const dialog = page.getByRole("dialog");
    await dialog.locator('[data-testid="row-form"]').waitFor({ timeout: T });
    const submit = dialog.locator('[data-testid="form-submit"]');
    const end = Date.now() + T;
    while (await submit.isDisabled()) {
        if (Date.now() > end) throw new Error(`the wallet's form of "${name}" cannot be sent: ${(await dialog.innerText()).replace(/\s+/g, " ").slice(0, 300)}`);
        await page.waitForTimeout(100);
    }
    await submit.click();
    await waiting.first().waitFor({ state: "detached", timeout: 60000 });
    const offer = main.locator(`[data-testid="always-accept-offer"][data-token="${token}"]`);
    if (await offer.isVisible({ timeout: 8000 }).catch(() => false)) {
        await offer.getByRole("button", { name: /^Always accept/ }).click();
        await offer.waitFor({ state: "detached", timeout: T });
    }
    return `"${name}" in the wallet; balance ${flat(await main.locator('[data-testid="token-balance"]').first().innerText())}`;
};

/**
 * Where the wallet must ask the person first, the page says the wallet's sentence and offers the way there: the
 * person goes, approves on the wallet's own page, and comes back. True: the wallet asked.
 */
const throughWallet = async (p, scope) => {
    const { page } = p;
    if (!(await visible(p, `${scope} .trade-need`))) return "";
    const sentence = flat(await text(p, `${scope} .trade-need p`));
    await page.locator(`${scope} .trade-need button`).first().click();
    await page.waitForURL((u) => u.host === `tokens.${root}`, { timeout: 60000 });
    await carryOn(p, p.name, async () => (await visible(p, "#approve")) || new URL(page.url()).host === `trade.${root}`, 90000);
    if (await visible(p, "#approve")) {
        await page.waitForFunction(() => !document.querySelector("#approve").disabled, null, { timeout: T });
        await page.click("#approve");
    }
    // (After a permission to read, the wallet says what was allowed and offers the way back; after a payment's
    // approval it goes back by itself, to the path the page gave.)
    const end = Date.now() + 60000;
    while (new URL(page.url()).host !== `trade.${root}`) {
        if (Date.now() > end) throw new Error(`the wallet did not lead back to Trade; it shows: ${flat(await page.locator("body").innerText().catch(() => "")).slice(0, 300)}`);
        const back = page.getByRole("link", { name: /^Back to / }).or(page.getByRole("button", { name: /^Back to / })).first();
        if (await back.isVisible().catch(() => false)) await back.click().catch(() => {});
        await page.waitForTimeout(300);
    }
    return sentence;
};

/**
 * Presses `button` in `scope` until the step is done (`pattern` said), going through the wallet's questions on
 * the way (one for each transfer it has not been asked about before), the form kept each time.
 */
const pressThrough = async (p, scope, button, pattern, reopen = async () => {}) => {
    const asked = [];
    for (let round = 0; round < 5; round++) {
        await p.page.waitForSelector(`${button}:not([disabled])`, { timeout: T });
        await p.page.click(button);
        await p.page.waitForFunction(([s, r]) => [...document.querySelectorAll(`${s} .trade-ok, ${s} .trade-problem, ${s} .trade-need, #created`)].some((el) => el.matches(".trade-need") || el.id === "created" || new RegExp(r).test(el.textContent) || el.matches(".trade-problem")), [scope, pattern.source], { timeout: 90000 });
        const sentence = await throughWallet(p, scope);
        if (!sentence) break;
        asked.push(sentence);
        await reopen();
    }
    return asked;
};

/** Lets Trade see the wallet's balances where the person has not yet: the form's own offer, through the wallet's page. */
const grantWallet = async (p, offer, scope, reopen) => {
    // (The form asks the wallet when it opens: the offer is there a moment later, where the person has not allowed it yet.)
    const offered = await p.page.locator(offer).waitFor({ state: "visible", timeout: 10000 }).then(() => true, () => false);
    if (!offered) return "the wallet already shows its tokens to Trade";
    await p.page.click(offer);
    await p.page.waitForFunction(([o, s]) => !document.querySelector(o) || !!document.querySelector(`${s} .trade-need`) || !!document.querySelector(`${s} .trade-problem`), [offer, scope], { timeout: 60000 });
    const sentence = await throughWallet(p, scope);
    if (sentence) {
        await reopen();
        return `the wallet asked on its own page ("${sentence}"); allowed there`;
    }
    const problem = await p.page.locator(`${scope} .trade-problem`).first().innerText().catch(() => "");
    check(!problem, `letting Trade see the wallet's tokens failed: ${problem}`);
    return "allowed at once";
};

let PSI = 0;
let T2 = 0;
let T3 = 0;
let M1 = 0;
let NEW = 0;
// (1.0 is 512 * 2^-9: the grid around the first market's first price.)
const X = -9;
let L3 = "";

await step(A, "the chain: an issuer with two tokens; a first market of one of them against the network's token, with a ladder on each side", async () => {
    PSI = cli.networkToken();
    check(PSI > 0, "the chain has no network token");
    cli.account(ISS);
    T2 = Number(cli.pushed([tokens(ISS, "create", { precision: 4, max_issued: { value: 10 ** 15 } })], "tokens", "create"));
    T3 = Number(cli.pushed([tokens(ISS, "create", { precision: 4, max_issued: { value: 10 ** 15 } })], "tokens", "create"));
    check(T2 > 0 && T3 > T2, "the tokens were not made");
    cli.push([tokens(ISS, "mint", { token_id: T2, amount: { value: 10 ** 11 }, memo: "" }), tokens(ISS, "mint", { token_id: T3, amount: { value: 10 ** 11 }, memo: "" }), transfer("prod", PSI, own("prod"), own(ISS), 400_000_000)]);
    cli.push([transfer(ISS, T2, own(ISS), aside(ISS), 300_000_000), trade(ISS, "deposit", { token: T2, amount: 300_000_000 }), transfer(ISS, PSI, own(ISS), aside(ISS), 300_000_000), trade(ISS, "deposit", { token: PSI, amount: 300_000_000 })]);
    M1 = Number(cli.pushed([trade(ISS, "create", { base: T2, quote: PSI, x0: 20_000_000, y0: 20_000_000 })], "trade", "create"));
    check(M1 > 0, `the market is ${M1}`);
    cli.push([517, 519, 522].map((m) => trade(ISS, "place", { market: M1, side: 1, m, x: X, amount: 500_000 })));
    cli.push([1010, 1006].map((m) => trade(ISS, "place", { market: M1, side: 0, m, x: X - 1, amount: 500_000 })));
    return `market ${M1}: token #${T2} against #${PSI}; token #${T3} for a new market`;
});

await step(A, "a visitor sees the market, its ladder and the list of markets, and nothing of an account's; nothing fails", async () => {
    const { page } = A;
    const ms = await load(A, "a visitor, the market", `${TRADE}/?market=${M1}`, () => !!document.querySelector("#asks .trade-row") && !!document.querySelector("#pool-price"));
    check((await page.locator("#asks .trade-row").count()) === 3 && (await page.locator("#bids .trade-row").count()) === 2, "the ladder is not the issuer's five levels");
    check((await page.locator("#ticket").count()) === 0 && (await page.locator("#section-account").count()) === 0, "a visitor has a ticket or an account section");
    await page.click("#section-markets");
    await page.waitForSelector("#markets-table tr[data-market]", { timeout: T });
    const row = flat(await text(A, `#markets-table tr[data-market="${M1}"]`));
    check((await page.locator('#markets-table [data-what="pool"]').count()) === 0 && (await page.locator("#market-new").count()) === 0, "a visitor is offered a pool or a new market");
    await page.click("#section-trade");
    await page.waitForTimeout(3000);
    const problems = await page.locator(".trade-problem").allInnerTexts();
    const failures = A.heard.filter((line) => /sign-in required|signed-out/.test(line));
    check(problems.length === 0 && (await page.locator("#stale").count()) === 0 && failures.length === 0, `the visitor's page says ${JSON.stringify(problems)}; heard ${JSON.stringify(failures)}`);
    check(/Sign in to trade/.test(await text(A, "#signed-out")) && /as of block \d+/.test(await text(A, "#visitor-line")), "the visitor is not told plainly to sign in");
    await shot(A, "real-visitor");
    return `shown ${ms} ms after the navigation began; price ${flat(await text(A, "#pool-price"))}; the Markets row: ${row}; footer: ${flat(await text(A, "#footer"))}`;
});

await step(A, `A (${A.name}) signs up; takes the network's token and the issuer's new token INTO THE WALLET; has nothing at the exchange`, async () => {
    await signUp(A, M1);
    const got = await claimWelcome(A.page, { root, psi: PSI });
    cli.fuel(A.name);
    cli.push([transfer("prod", PSI, own("prod"), own(A.name), 9_000_000), transfer(ISS, T3, own(ISS), own(A.name), 5_000_000)]);
    // The issuer's token is new to A: its payment waits in the wallet until A takes it there (the token service
    // lets nothing land in a balance without its account's act).
    const took = await takeWaiting(A, T3, ISS);
    return `${got}; ${took}`;
});

await step(A, "NEW MARKET: the form lists the wallet's tokens, shows the starting price, the smallest pool, what is held, and what is moved from the wallet", async () => {
    const { page } = A;
    const ms = await load(A, "an account, the market (signed in)", `${TRADE}/?market=${M1}`, () => !!document.querySelector("#ticket") && !!document.querySelector("#asks .trade-row"));
    check(/^Available in your trading balance: 0 /.test(flat(await text(A, "#ticket-available"))), `A has something at the exchange already: ${await text(A, "#ticket-available")}`);
    const open = async () => {
        await page.goto(`${TRADE}/?market=${M1}&view=markets`);
        await page.waitForSelector("#market-new", { timeout: T });
        await page.click("#market-new");
        await page.waitForSelector("#new-market", { timeout: T });
    };
    await open();
    const granted = await grantWallet(A, "#new-grant-button", "#new-market", open);
    await page.waitForFunction((t3) => [...document.querySelectorAll("#new-base option")].some((o) => o.value === String(t3)), T3, { timeout: T });
    const options = await page.locator("#new-base option").allInnerTexts();
    await page.selectOption("#new-base", String(T3));
    await page.selectOption("#new-quote", String(PSI));
    L3 = (await page.locator(`#new-base option[value="${T3}"]`).innerText()).split(" · ")[0];
    check(new RegExp(`^Price is shown in PSI per ${L3.replace(/[.#]/g, "\\$&")}\\.`).test(flat(await text(A, "#new-orientation"))), `the form says: ${await text(A, "#new-orientation")}`);
    check((await page.locator("#new-existing").count()) === 0, "a market of this pair is said to exist");
    // Too little of one: said before anything is sent.
    await page.fill("#new-x0", "50");
    await page.fill("#new-y0", "600");
    await frame(A);
    check(new RegExp(`^A pool needs at least 100 ${L3.replace(/[.#]/g, "\\$&")} and 100 PSI\\. Put in more `).test(await text(A, "#new-line")) && (await page.isDisabled("#new-create")), `under the smallest pool the form says: ${await text(A, "#new-line")}`);
    await page.fill("#new-x0", "300");
    await frame(A);
    const rows = await page.evaluate(() => Object.fromEntries([...document.querySelectorAll("#new-figures [data-row]")].map((r) => [r.dataset.row, r.querySelector("dd").textContent])));
    check(rows.price === `2 PSI per ${L3}` && rows["have-base"] === "0 to trade with · 500 in your wallet" && /^0 to trade with · 1,000 in your wallet$/.test(rows["have-quote"]) && rows.moved === `300 ${L3} and 600 PSI` && rows.share === "100%", `the form's figures: ${JSON.stringify(rows)}`);
    await shot(A, "real-new-market");
    return `the page was shown ${ms} ms after its navigation began; ${granted}; tokens offered: ${options.join(", ")}; ${JSON.stringify(rows)}`;
});

await step(A, "ONE PRESS: the two deposits and the market in one transaction; the page opens the new market and says A's share", async () => {
    const { page } = A;
    const sent = A.heard.length;
    const reopen = async () => {
        await page.waitForSelector("#new-create", { timeout: T });
        check((await page.inputValue("#new-x0")) === "300" && (await page.inputValue("#new-y0")) === "600", "what was typed was lost by the visit to the wallet");
    };
    const asked = await pressThrough(A, "#new-market", "#new-create", /market is open/, reopen);
    await page.waitForSelector("#created", { timeout: 60000 }).catch(async () => {
        throw new Error(`the market was not opened; the form says: ${flat(await text(A, "#new-market")).slice(-400)}`);
    });
    await frame(A);
    const line = flat(await text(A, "#created"));
    NEW = await page.evaluate(() => Number(new URLSearchParams(location.search).get("market")) || 0);
    const name = await marketShown(A);
    check(new RegExp(`^Your market ${L3.replace(/[.#]/g, "\\$&")} / PSI is open\\. You provided 100% of its pool: 300 ${L3.replace(/[.#]/g, "\\$&")} and 600 PSI\\.`).test(line), `the page says: ${line}`);
    check(name === `${L3} / PSI`, `the market shown is "${name}"`);
    check(flat(await text(A, "#pool-price")) === "2 PSI" && (await page.locator("#strip-share").getAttribute("data-share")) === "100%", `price ${await text(A, "#pool-price")}, share ${await text(A, "#strip-share")}`);
    // What the host said it published last: ONE transaction whose actions end with the two deposits and the create,
    // after the wallet's own two transfers.
    const said1 = A.heard.slice(sent);
    const last = said1.map((l, i) => (/Publishing transaction/.test(l) ? i : -1)).filter((i) => i >= 0).pop() ?? 0;
    const methods = said1.slice(last).map((l) => /"method": "(\w+)"/.exec(l)?.[1]).filter(Boolean);
    const applied = said1.filter((l) => /Transaction applied in a block/.test(l)).length;
    check(methods.slice(-3).join() === "deposit,deposit,create" && methods.length === 5 && applied === 1, `the transaction published had the actions ${methods.join(", ")}; transactions applied in this step: ${applied}`);
    // A market with a pool and no orders looks alive.
    await page.waitForFunction(() => /No trades yet/.test(document.querySelector("#price-note")?.textContent ?? ""), null, { timeout: T });
    check(/The pool sells at every price/.test(await text(A, "#asks-none")) && /The pool buys at every price/.test(await text(A, "#bids-none")) && (await page.locator(".trade-problem").count()) === 0, "the empty book does not say the pool trades at every price");
    await page.fill("#ticket-amount", "10");
    await frame(A);
    const est = await page.evaluate(() => ({ ...document.querySelector("#estimate")?.dataset, from: document.querySelector('#estimate [data-row="from"] dd')?.textContent }));
    check(est.gets === "100000" && est.from === `10 · 0 ${L3}`, `the ticket against the pool alone estimates ${JSON.stringify(est)}`);
    // Nothing is left over at the exchange, and the wallet is short by exactly what went in.
    await page.fill("#ticket-amount", "");
    await page.click("#open-funds");
    await page.waitForSelector("#account-dialog[open] #funds", { timeout: T });
    await page.waitForFunction((t) => document.querySelector(`#funds .trade-row[data-token="${t}"]`)?.children[2]?.textContent !== "—", T3, { timeout: 30000 }).catch(() => {});
    const cells = async (t) => (await page.locator(`#funds .trade-row[data-token="${t}"]`).innerText()).split("\n").map((c) => c.trim());
    const [g, q] = [await cells(T3), await cells(PSI)];
    check(g[1] === "0" && q[1] === "0" && g[2] === "200" && num(q[2]) > 399 && num(q[2]) <= 400, `after it: ${JSON.stringify([g, q])}`);
    await page.click("#dialog-close");
    await shot(A, "real-market-created");
    return `${line} The wallet asked ${asked.length} time(s)${asked.length ? `: ${JSON.stringify(asked)}` : ""}; ONE transaction applied, its actions: ${methods.join(", ")}; left at the exchange: 0 and 0; in the wallet: ${g[2]} ${L3}, ${q[2]} PSI; footer: ${flat(await text(A, "#footer-build"))}`;
});

await step(A, "the new market is in the Markets list, with A's share; a visitor's page of it is alive too", async () => {
    const { page } = A;
    await page.click("#section-markets");
    await page.waitForSelector(`#markets-table tr[data-market="${NEW}"]`, { timeout: T });
    await page.waitForFunction(([m, label]) => document.querySelector(`#markets-table tr[data-market="${m}"]`)?.textContent.includes(label), [NEW, L3], { timeout: T });
    const row = flat(await text(A, `#markets-table tr[data-market="${NEW}"]`));
    check(/ 2 PSI 300 .* · 600 PSI — \/ — — 100% Trade Pool$/.test(row), `the row reads: ${row}`);
    await page.click("#section-trade");
    // (B has not signed up yet: its profile is a visitor's.)
    const ms = await load(B, "a visitor, a market with a pool and no order", `${TRADE}/?market=${NEW}`, () => !!document.querySelector("#asks-none") && !!document.querySelector("#pool-price"));
    check(/^2 /.test(flat(await text(B, "#pool-price"))) && (await B.page.locator(".trade-problem").count()) === 0 && (await B.page.locator("#ticket").count()) === 0, `the visitor sees ${await text(B, "#pool-price")}`);
    await B.page.waitForFunction(() => /No trades yet/.test(document.querySelector("#price-note")?.textContent ?? ""), null, { timeout: T });
    return `${row}; a visitor's page of it: shown in ${ms} ms, price ${flat(await text(B, "#pool-price"))}, "${flat(await text(B, "#asks-none"))}", chart "${flat(await text(B, "#price-note"))}"`;
});

await step(B, `B (${B.name}) signs up, takes both tokens into the wallet, and ADDS TO THE POOL in one step, funded from the wallet`, async () => {
    const { page } = B;
    await signUp(B, NEW);
    await claimWelcome(page, { root, psi: PSI });
    cli.fuel(B.name);
    cli.push([transfer("prod", PSI, own("prod"), own(B.name), 4_000_000), transfer(ISS, T3, own(ISS), own(B.name), 2_000_000)]);
    await takeWaiting(B, T3, ISS);
    const open = async () => {
        await page.goto(`${TRADE}/?market=${NEW}`);
        await page.waitForSelector("#strip-pool", { timeout: T });
        check((await marketOpen(B)) === NEW, `the address named market ${NEW}; the page opened ${await marketOpen(B)}`);
        await page.click("#strip-pool");
        await page.waitForSelector("#pool-dialog[open]", { timeout: T });
    };
    await open();
    check(/^You have no share of this pool yet\./.test(await text(B, "#pool-mine")), `B's share reads: ${await text(B, "#pool-mine")}`);
    const granted = await grantWallet(B, "#pool-grant-button", "#pool-dialog", open);
    await page.waitForFunction(() => /200 in your wallet/.test(document.querySelector("#pool-dialog")?.textContent ?? ""), null, { timeout: T });
    // An amount of ONE token: the other follows.
    await page.fill("#pool-base", "100");
    await frame(B);
    const figures = await page.evaluate(() => ({ ...document.querySelector("#pool-figures").dataset, rows: Object.fromEntries([...document.querySelectorAll("#pool-figures [data-row]")].map((r) => [r.dataset.row, r.querySelector("dd").textContent])) }));
    check(figures.base === "1000000" && figures.quote === "2000000" && figures.depositBase === "1000000" && figures.depositQuote === "2000000" && figures.rows.after === "25% of the pool", `the dialog's figures: ${JSON.stringify(figures)}`);
    await shot(B, "real-pool-dialog");
    const reopen = async () => {
        await page.waitForSelector("#pool-dialog[open]", { timeout: T });
        await page.fill("#pool-base", "100");
    };
    const asked = await pressThrough(B, "#pool-dialog", "#pool-send", /Added to the pool/, reopen);
    await said(B, "#pool-dialog", /Added to the pool/);
    const how = await shown(B, "B's share of the pool", () => document.querySelector("#pool-mine")?.dataset.share === "25%");
    B.asked = asked;
    const mine = flat(await text(B, "#pool-mine"));
    check(new RegExp(`^Your share: 25% of the pool, worth 100 ${L3.replace(/[.#]/g, "\\$&")} and 200 PSI now`).test(mine), `B's share reads: ${mine}`);
    await page.click("#pool-close");
    // A's page, open all the while: its share is 75% now, by the event.
    const seen = await shown(A, "A's share after B's addition", () => document.querySelector("#strip-share")?.dataset.share === "75%");
    return `${granted}; the wallet asked ${asked.length} time(s): ${JSON.stringify(asked)}; ${mine}; ${how}; ${seen}; A's strip: ${flat(await text(A, "#strip-share"))}`;
}, false);

await step(C, `C (${C.name}) signs up, deposits the network's token (the account dialog), and BUYS against the pool: the ticket says what the take did`, async () => {
    const { page } = C;
    await signUp(C, NEW);
    await claimWelcome(page, { root, psi: PSI });
    cli.fuel(C.name);
    cli.push([transfer("prod", PSI, own("prod"), own(C.name), 9_000_000)]);
    await page.goto(`${TRADE}/?market=${NEW}`);
    await page.waitForSelector("#open-funds", { timeout: T });
    check((await marketOpen(C)) === NEW, `the address named market ${NEW}; the page opened ${await marketOpen(C)}`);
    await page.click("#open-funds");
    await page.waitForSelector("#account-dialog[open] #funds", { timeout: T });
    await page.selectOption("#funds-token", String(PSI));
    await page.fill("#funds-amount", "700");
    await page.click("#funds-deposit");
    await page.waitForSelector("#funds .trade-ok, #funds .trade-problem, #funds .trade-need", { timeout: 60000 });
    const sentence = await throughWallet(C, "#funds");
    if (sentence) {
        // (Back from the wallet: the dialog is open again with what was typed.)
        await page.waitForSelector("#account-dialog[open] #funds-deposit:not([disabled])", { timeout: T });
        check((await page.inputValue("#funds-amount")) === "700", "the amount typed was lost by the visit to the wallet");
        check((await marketOpen(C)) === NEW, `back from the wallet the page opened market ${await marketOpen(C)}, not ${NEW}`);
        await page.click("#funds-deposit");
    }
    await said(C, "#funds", /Deposited/);
    await shown(C, "the deposit in the one balance", (t) => document.querySelector(`#funds .trade-row[data-token="${t}"] [data-here]`)?.innerText === "700", PSI);
    await page.click("#dialog-close");
    const toast = await page.locator("#toasts .trade-toast").allInnerTexts();
    // Buy 20 of the new token against the pool alone.
    const price = await text(C, "#pool-price");
    await page.fill("#ticket-amount", "20");
    await frame(C);
    const est = await page.evaluate(() => ({ ...document.querySelector("#estimate").dataset }));
    await page.click("#ticket-send");
    await page.waitForFunction(() => /^Bought [\d.,]+ .* for /.test(document.querySelector("#ticket .trade-ok")?.textContent ?? "") || !!document.querySelector("#ticket .trade-problem"), null, { timeout: 60000 });
    const did = flat(await text(C, "#ticket .trade-ok, #ticket .trade-problem"));
    const paid = /for ([\d.,]+) PSI \(fee ([\d.,]+) PSI included\)/.exec(did);
    check(!!paid && Math.round(num(paid[1]) * 1e4) === Number(est.pays) && Math.round(num(paid[2]) * 1e4) === Number(est.fee), `the ticket says "${did}"; the estimate was ${JSON.stringify(est)}`);
    const moved = await shown(C, "the pool's new price", (was) => document.querySelector("#pool-price")?.innerText !== was, price);
    await page.waitForFunction(() => document.querySelector("#price-chart")?.chart?.shown?.held >= 1 && !document.querySelector("#price-note"), null, { timeout: 30000 });
    check((await page.locator("#trades .trade-row:visible").count()) === 1, "the trade is not in the trades list");
    // A's page: the pool moved, and A's share is worth more than it put in (the fee stays with the pool).
    await shown(A, "the trade on A's page", (was) => document.querySelector("#pool-price")?.innerText !== was, price);
    await shot(C, "real-take-pool");
    return `deposit: ${sentence ? `the wallet said "${sentence}"` : "the wallet did not ask"}; passing line: ${JSON.stringify(toast)}; ${did} (the estimate, to the atom); ${moved}; price ${flat(price)} -> ${flat(await text(C, "#pool-price"))}; the chart has its first candle`;
}, false);

await step(A, "A TAKES ITS SHARE OUT of the pool, then WITHDRAWS it to the wallet (the account dialog, Max)", async () => {
    const { page } = A;
    await page.click("#strip-pool");
    await page.waitForSelector("#pool-dialog[open]", { timeout: T });
    const mine = flat(await text(A, "#pool-mine"));
    const worth = /worth ([\d.,]+) \S+ and ([\d.,]+) PSI now/.exec(mine);
    // (75% of 380 and of 840.x with the fee: less of the token, more of PSI than it put in.)
    check(/^Your share: 75% of the pool/.test(mine) && !!worth && num(worth[1]) < 300 && num(worth[2]) > 600, `A's share reads: ${mine}`);
    await page.click("#pool-tab-out");
    // More than the share is worth: said.
    await page.fill("#pool-base", "9999");
    await frame(A);
    check((await text(A, "#pool-problem")) === "That is more than your share." && (await page.isDisabled("#pool-send")), `more than the share: ${await text(A, "#pool-problem").catch(() => "(nothing said)")}`);
    // All of it would leave the pool (B's quarter) under its smallest size: said before the press, with the most that can be.
    await page.click('#pool-parts [data-part="100"]');
    await frame(A);
    const most = flat(await text(A, "#pool-problem"));
    check(/^The pool must keep at least 100 .* and 100 PSI: the most you can take out now is [\d.]+% of your share\.$/.test(most) && (await page.isDisabled("#pool-send")), `taking all of it out: ${most}`);
    await page.click('#pool-parts [data-part="75"]');
    await frame(A);
    const figures = await page.evaluate(() => ({ ...document.querySelector("#pool-figures").dataset }));
    await page.click("#pool-send");
    await said(A, "#pool-dialog", /Taken out of the pool|more of both|too small/);
    const out = flat(await text(A, "#pool-dialog .trade-ok, #pool-dialog .trade-problem"));
    check(/^Taken out of the pool: [\d.,]+ .* and [\d.,]+ PSI\. It is in your trade balance; Withdraw moves it to your wallet\.$/.test(out), `the dialog says: ${out}`);
    const how = await shown(A, "the share that is left", () => /^42\.8/.test(document.querySelector("#pool-mine")?.dataset.share ?? ""));
    // Withdraw: the account dialog on that token, with the one balance; Max; then the other token.
    await page.click("#pool-withdraw");
    await page.waitForSelector("#account-dialog[open] #funds", { timeout: T });
    check((await page.inputValue("#funds-token")) === String(T3), "Withdraw did not open the account dialog on the token taken out");
    const left = [];
    for (const token of [T3, PSI]) {
        await page.selectOption("#funds-token", String(token));
        const had = await text(A, `#funds .trade-row[data-token="${token}"] [data-here]`);
        check(Math.round(num(had) * 1e4) === Number(token === T3 ? figures.base : figures.quote), `the balance of token ${token} reads ${had}; taken out: ${JSON.stringify(figures)}`);
        await page.click("#funds-max");
        await page.click("#funds-withdraw");
        await said(A, "#funds", /Withdrawn/);
        await shown(A, `token ${token} at nothing`, (t) => document.querySelector(`#funds .trade-row[data-token="${t}"] [data-here]`)?.innerText === "0", token);
        // The wallet's own figure: what was there and what came back.
        await page.waitForFunction(([t, was]) => document.querySelector(`#funds .trade-row[data-token="${t}"]`)?.children[2]?.textContent !== was, [token, token === T3 ? "200" : "—"], { timeout: 30000 }).catch(() => {});
        left.push(`${had} withdrawn; in the wallet: ${flat(await page.locator(`#funds .trade-row[data-token="${token}"]`).innerText()).split(" ").pop()}`);
    }
    const waits = await page.locator("#funds .trade-need").allInnerTexts();
    await page.click("#dialog-close");
    return `${mine}; all of it: "${most}"; three quarters: ${out} (${how}: ${await page.evaluate(() => document.querySelector("#strip-share").dataset.share)}); ${left.join("; ")}${waits.length ? `; the dialog says: ${flat(waits.join(" "))}` : ""}`;
}, false);

// ---- C in the market with a book -------------------------------------------------------------------------

await step(C, "the market with a book: the ladder, the strip, a press on a price; an order placed there", async () => {
    const { page } = C;
    const ms = await load(C, "an account, the market with a book (signed in)", `${TRADE}/?market=${M1}`, () => !!document.querySelector("#ticket") && !!document.querySelector("#asks .trade-row") && !!document.querySelector("#ticket-available"));
    const ladder = await page.evaluate(() => ({ asks: [...document.querySelectorAll("#asks .trade-row")].map((r) => Number(r.children[1].textContent)), bids: [...document.querySelectorAll("#bids .trade-row")].map((r) => Number(r.children[1].textContent)), mid: Number(document.querySelector("#book-mid-price").textContent), spread: document.querySelector("#book-spread").textContent }));
    check(ladder.asks.length === 3 && ladder.bids.length === 2 && ladder.asks[0] > ladder.asks[2] && ladder.asks[2] > ladder.mid && ladder.mid > ladder.bids[0] && ladder.bids[0] > ladder.bids[1] && /^Spread /.test(ladder.spread), `the ladder reads ${JSON.stringify(ladder)}`);
    await page.locator("#bids .trade-row").nth(1).click();
    await frame(C);
    check(Math.abs(Number(await page.inputValue("#ticket-price")) - ladder.bids[1]) < 1e-5 && (await page.getAttribute("#mode-price", "aria-selected")) === "true", `a press on a price put ${await page.inputValue("#ticket-price")} in the ticket`);
    await page.fill("#ticket-price", "0.9903");
    await page.fill("#ticket-amount", "20");
    await page.click("#ticket-send");
    await said(C, "#ticket", /in the book/);
    const how = await shown(C, "the order in the list and its level in the ladder", () => document.querySelectorAll("#orders .trade-row").length >= 1 && [...document.querySelectorAll("#bids .trade-row")].some((r) => r.children[1].textContent.startsWith("0.99")));
    const rows = await orders(C);
    check(rows.length === 1 && /^Buy \| 0\.99\d* \| Filled 0 \S+, 20 \S+ left \| Open/.test(rows[0]), `the orders read ${JSON.stringify(rows)}`);
    return `shown ${ms} ms after the navigation began; ladder ${JSON.stringify(ladder)}; ${rows[0]}; ${how}; strip: ${flat(await text(C, "#pool"))}`;
}, false);

await step(C, "SOMEBODY ELSE sells into the order: a passing line says so; the proceeds are in the ONE balance; a second order spends them with NOTHING put in front", async () => {
    const { page } = C;
    const was = (await orders(C))[0];
    cli.push([trade(ISS, "take", { market: M1, side: 1, amount: 1_500_000, limit: null, rest: false })]);
    const how = await shown(C, "the order's filled and left", (before) => document.querySelector("#orders .trade-row")?.innerText.replace(/\n/g, " | ") !== before, was);
    const now = (await orders(C))[0];
    check(!/Filled 0 /.test(now) && /\| (Partly filled|Filled|Ended) \|/.test(now), `nothing was filled: ${now}`);
    await page.waitForSelector("#toasts .trade-toast", { timeout: 15000 });
    const lines = await page.locator("#toasts .trade-toast").allInnerTexts();
    check(lines.some((l) => /^Your buy order at 0\.99\d* was (partly )?filled: \+[\d.,]+ \S+ in your balance\.$/.test(l)), `the passing lines read ${JSON.stringify(lines)}`);
    check((await page.locator('[data-what="claim"]').count()) === 0 && !/claim|collect|dust/i.test(await text(C, "#yours")), "the page speaks of claiming");
    // Everything of the received token, as the ticket shows it: all of it is from the order; nothing of it is stored yet.
    await page.click("#side-sell");
    await page.click("#mode-price");
    await frame(C);
    const available = /balance: ([\d.,]+) /.exec(flat(await text(C, "#ticket-available")))[1];
    check(num(available) > 0, `the ticket shows ${available} of the received token`);
    const count = (await orders(C)).length;
    await page.fill("#ticket-price", "1.2");
    await page.click('#ticket-parts [data-part="100"]');
    await frame(C);
    check(num(await page.inputValue("#ticket-amount")) === num(available), `100% put ${await page.inputValue("#ticket-amount")} in the ticket; the balance is ${available}`);
    const sent = C.heard.length;
    await page.click("#ticket-send");
    await said(C, "#ticket", /in the book|Not enough|Nothing to do/);
    check(/in the book/.test(await text(C, "#ticket .trade-ok, #ticket .trade-problem")), `the order that needs the proceeds was refused: ${await text(C, "#ticket .trade-ok, #ticket .trade-problem")}`);
    // (The exchange settled the filled buy order for this very action, which takes a filled order away: the list
    // may be no longer than before. The new order is the row that sells.)
    void count;
    const placed = await shown(C, "the sell order", () => [...document.querySelectorAll("#orders .trade-row")].some((r) => r.style.display !== "none" && r.innerText.startsWith("Sell")));
    const claims = C.heard.slice(sent).filter((line) => /"method": "claim"/.test(line)).length;
    check(claims === 0, `the plugin put ${claims} claim(s) in front of the order`);
    check(/rules through Amendment 16/.test(await text(C, "#footer-build")), `the footer says: ${await text(C, "#footer-build")}`);
    await shot(C, "real-orders");
    return `${was}  ->  ${now} (${how}); ${JSON.stringify(lines)}; sold all ${available} of the received token though none of it was stored (${placed}); claims the plugin put in front: ${claims}; ${flat(await text(C, "#footer-build"))}; orders now: ${JSON.stringify(await orders(C))}`;
}, false);

await step(C, "the one balance does not move by a settling alone; a cancel of an order the exchange settled in that very action is a cancel; Cancel all orders is the service's one action", async () => {
    const { page } = C;
    // Two more buy orders, and the issuer sells through the best of them whole: it is filled, and still listed.
    await page.click("#side-buy");
    await page.click("#mode-price");
    for (const price of ["0.97", "0.95"]) {
        await page.fill("#ticket-price", price);
        await page.fill("#ticket-amount", "3");
        await page.click("#ticket-send");
        await said(C, "#ticket", /in the book/);
        await page.waitForTimeout(1200);
    }
    const before = await orders(C);
    cli.push([trade(ISS, "take", { market: M1, side: 1, amount: 2_000_000, limit: { m: 993, x: -10 }, rest: false })]);
    await shown(C, "the order at 0.97 filled", () => [...document.querySelectorAll("#orders .trade-row")].some((r) => /\n0\.9697\d*\n/.test(r.innerText) && (r.dataset.status === "filled" || r.dataset.status === "ended")));
    const filled = await page.evaluate(() => [...document.querySelectorAll("#orders .trade-row")].find((r) => /\n0\.9697\d*\n/.test(r.innerText))?.dataset.order);
    // The balance of the received token before; the cancel of the FILLED order (the exchange settles it first, in that very action).
    await page.click("#side-sell");
    await frame(C);
    const shownBefore = flat(await text(C, "#ticket-available"));
    await page.locator(`#orders .trade-row[data-order="${filled}"] button[data-what="cancel"]`).click();
    await said(C, "#yours", /cancelled|gone|error|refused/i);
    const answer = flat(await text(C, "#yours .trade-ok, #yours .trade-problem"));
    check(/^Order cancelled\./.test(answer), `the cancel of a filled order was answered: ${answer}`);
    await shown(C, "the filled order's row gone", (id) => !document.querySelector(`#orders .trade-row[data-order="${id}"]`) || document.querySelector(`#orders .trade-row[data-order="${id}"]`).style.display === "none", filled);
    const shownAfter = flat(await text(C, "#ticket-available"));
    check(shownAfter === shownBefore, `the balance shown moved by a settling: "${shownBefore}" -> "${shownAfter}"`);
    // Its history line carries what the action paid for it.
    await page.click("#tab-history");
    await page.waitForSelector("#activity .trade-row", { timeout: T });
    const first = flat(await page.locator("#activity .trade-row").first().innerText());
    check(/^Order cancelled [\d.,]+ /.test(first), `the cancel's history line reads: ${first}`);
    await page.click("#tab-orders");
    // Cancel all orders.
    const sent = C.heard.length;
    const had = (await orders(C)).length;
    await page.click("#cancel-all");
    const asked = await text(C, "#cancel-all-ask");
    await page.click("#cancel-all-yes");
    await said(C, "#yours", /All your orders/);
    const how = await shown(C, "no order left", () => [...document.querySelectorAll("#orders .trade-row")].filter((r) => r.style.display !== "none").length === 0);
    const all = C.heard.slice(sent).filter((l) => /"method": "cancelall"/i.test(l)).length;
    const single = C.heard.slice(sent).filter((l) => /"method": "cancel"/i.test(l)).length;
    check(all >= 1 && single === 0, `Cancel all sent ${all} cancelAll and ${single} cancel actions`);
    return `orders ${JSON.stringify(before)}; the cancel of the filled one: "${answer}"; balance line before and after: "${shownAfter}"; its history line: ${first}; then ${had} orders, asked "${flat(asked).split("?")[0]}?", cancelled by ${all} cancelAll action (${how})`;
}, false);

await step(C, "a take whose rest is not placed: the take is said as done, and that the rest was not placed", async () => {
    const { page } = C;
    await page.click("#side-buy");
    await page.click("#mode-now");
    // The best seller's price as the limit; far more than would fill; then what would fill and 30 atoms more.
    const best = await page.evaluate(() => document.querySelector("#asks .trade-row:last-child").children[1].textContent);
    await page.fill("#ticket-price", best);
    await page.fill("#ticket-amount", "5000");
    await frame(C);
    const big = await page.evaluate(() => ({ ...document.querySelector("#estimate").dataset }));
    const fills = 50_000_000n - BigInt(big.left);
    check(fills > 0n && BigInt(big.left) > 0n, `the estimate of a buy the price stops: ${JSON.stringify(big)}`);
    const amount = (fills + 30n).toString().padStart(5, "0");
    await page.fill("#ticket-amount", `${amount.slice(0, -4)}.${amount.slice(-4)}`);
    await page.check("#ticket-rest");
    await frame(C);
    const rests = flat(await text(C, "#estimate"));
    await page.click("#ticket-send");
    await page.waitForFunction(() => /^Bought [\d.,]+ /.test(document.querySelector("#ticket .trade-ok")?.textContent ?? "") || !!document.querySelector("#ticket .trade-problem"), null, { timeout: 60000 });
    const did = flat(await text(C, "#ticket .trade-ok, #ticket .trade-problem"));
    check(/^Bought [\d.,]+ \S+ for [\d.,]+ PSI \(fee [\d.,]+ PSI included\)\. The rest, 0\.003 \S+, was not placed as an order and was not charged\.$/.test(did), `the ticket says: ${did}`);
    await page.uncheck("#ticket-rest").catch(() => {});
    await page.fill("#ticket-price", "");
    return `limit ${best}; the estimate said: ${rests}; then: ${did}`;
}, false);

await step(C, "YOUR ACCOUNT: one balance for each token, the orders of every market, the history as a table with every market's entries and their blocks", async () => {
    const { page } = C;
    // An order in the OTHER market (the new one), placed there; then back in the first market.
    await page.goto(`${TRADE}/?market=${NEW}`);
    await page.waitForSelector("#ticket", { timeout: T });
    await page.click("#side-sell");
    await page.click("#mode-price");
    await page.fill("#ticket-price", "3");
    await page.fill("#ticket-amount", "5");
    await page.click("#ticket-send");
    await said(C, "#ticket", /in the book/);
    const ms = await load(C, "an account, with an order in another market (signed in)", `${TRADE}/?market=${M1}`, () => !!document.querySelector("#ticket") && !!document.querySelector("#asks .trade-row") && window.__tradeStore?.ownLoaded === true);
    const whole = await page.evaluate(() => ({ whole: window.__tradeStore.wholeOrders, orders: window.__tradeStore.orders.size, here: window.__tradeStore.orderIds.length, timing: window.__tradeStore.timing }));
    check(whole.whole && whole.orders === 1 && whole.here === 0, `after the load the page holds ${JSON.stringify(whole)}`);
    await page.click("#section-account");
    await page.waitForSelector("#account-orders-table tr[data-order]", { timeout: T });
    await page.waitForSelector("#history-table tbody tr", { timeout: T });
    await page.waitForTimeout(1500);
    const account = await page.evaluate(() => ({
        balances: [...document.querySelectorAll("#account-balances tr[data-token]")].map((r) => r.innerText.replace(/\s+/g, " ").trim()),
        orders: [...document.querySelectorAll("#account-orders-table tr[data-order]")].map((r) => r.innerText.replace(/\s+/g, " ").trim()),
        note: document.querySelector("#account-note").innerText.replace(/\s+/g, " ").trim(),
        head: document.querySelector("#history-table thead").innerText.replace(/\s+/g, " ").trim(),
        history: [...document.querySelectorAll("#history-table tbody tr")].map((r) => [...r.children].map((c) => c.innerText.replace(/\s+/g, " ").trim())),
    }));
    check(account.orders.length === 1 && new RegExp(`^${L3.replace(/[.#]/g, "\\$&")} / PSI Sell 3 0 PSI 5 .* Open Cancel$`).test(account.orders[0]), `the orders read ${JSON.stringify(account.orders)}`);
    check(account.balances.length >= 3 && !/only those in/.test(account.note) && !/claim|collect|dust/i.test(JSON.stringify(account)), `the balances read ${JSON.stringify(account.balances)}; ${account.note}`);
    check(account.head === "Time Market What Price Paid Received Block", `the history's columns: ${account.head}`);
    const h = account.history;
    const markets = new Set(h.map((r) => r[1]));
    check(h.length >= 8 && markets.size >= 3 && h.every((r) => /^[\d,]+$/.test(r[6])) && h.every((r) => /^\d\d:\d\d:\d\d$/.test(r[0])), `the history reads ${JSON.stringify(h.slice(0, 4))}; markets ${[...markets].join(", ")}`);
    check(h[0][2] === "Sell order placed" && h[0][3] === "3" && /^5 .* set aside$/.test(h[0][4]), `the newest entry reads ${JSON.stringify(h[0])}`);
    const bought = h.find((r) => /^Bought/.test(r[2]));
    const cancelled = h.find((r) => r[2] === "Order cancelled" && r[5] !== "—");
    check(!!bought && /^[\d.,]+ PSI · fee [\d.,]+ PSI$/.test(bought[4]) && /^[\d.,]+ \S+$/.test(bought[5]) && /^[\d.,]+$/.test(bought[3]), `a buy's line reads ${JSON.stringify(bought)}`);
    check(!!cancelled, "no cancel's line carries what was paid for the order");
    await shot(C, "real-account");
    // Cancel all orders, of every market: the service's one action with market 0.
    const sent = C.heard.length;
    await page.click("#account-cancel-all");
    await page.click("#account-cancel-yes");
    await said(C, "#account-orders", /All your orders are cancelled/);
    await shown(C, "no order in the account's list", () => !document.querySelector("#account-orders-table"));
    const all = C.heard.slice(sent).filter((l) => /"method": "cancelall"/i.test(l)).length;
    // (The host prints a transaction it publishes more than once: at least one, and no single cancel.)
    const singles = C.heard.slice(sent).filter((l) => /"method": "cancel"/i.test(l)).length;
    check(all >= 1 && singles === 0, `Cancel all orders of every market sent ${all} cancelAll and ${singles} cancel actions`);
    return `the page was shown ${ms} ms after its navigation began (its reads: ${JSON.stringify(whole.timing)}); orders of every market in ONE read; balances ${JSON.stringify(account.balances)}; orders ${JSON.stringify(account.orders)}; history: ${h.length} entries of ${markets.size} markets, newest ${JSON.stringify(h[0])}; a buy ${JSON.stringify(bought)}; a cancel ${JSON.stringify(cancelled)}; Cancel all (every market): the service's cancelAll with market 0, no single cancel`;
}, false);

await step(C, "MARKETS: every market by its tokens' names with price, pool and best prices; another market's trade changes its row by events", async () => {
    const { page } = C;
    const t0 = Date.now();
    await page.click("#section-markets");
    await page.waitForFunction(([a, b, label]) => /\d/.test(document.querySelector(`#markets-table tr[data-market="${a}"] [data-cell="best"]`)?.innerText ?? "") && document.querySelector(`#markets-table tr[data-market="${b}"]`)?.textContent.includes(label), [M1, NEW, L3], { timeout: T });
    const ms = Date.now() - t0;
    const rows = async () => Object.fromEntries(await page.evaluate(() => [...document.querySelectorAll("#markets-table tr[data-market]")].map((r) => [r.dataset.market, r.innerText.replace(/\s+/g, " ").trim()])));
    const r0 = await rows();
    // The issuer trades in the market that is NOT open here (the new one): its row changes with no reload.
    cli.push([transfer(ISS, PSI, own(ISS), aside(ISS), 1_000_000), trade(ISS, "deposit", { token: PSI, amount: 1_000_000 }), trade(ISS, "take", { market: NEW, side: 0, amount: 50_000, limit: null, rest: false })]);
    const how = await shown(C, "the other market's row", ([m, was]) => document.querySelector(`#markets-table tr[data-market="${m}"]`)?.innerText.replace(/\s+/g, " ").trim() !== was, [NEW, r0[NEW]]);
    const r1 = await rows();
    await shot(C, "real-markets");
    await page.click("#section-trade");
    return `the view was complete ${ms} ms after the press; ${JSON.stringify(r0)}; then ${r1[NEW]} (${how})`;
}, false);

await step(C, "the charts, the strip and the footer follow a trade by its event; screenshots light, dark, phone", async () => {
    const { page } = C;
    await page.waitForFunction(() => document.querySelector("#price-chart")?.chart?.shown?.state === "ready", null, { timeout: T });
    const before = await page.evaluate(() => ({ last: document.querySelector("#strip-last").textContent, block: Number(document.querySelector("#footer-block").dataset.block), figure: document.querySelector("#chart-figure").textContent, volume: document.querySelector("#strip-volume").textContent }));
    cli.push([trade(ISS, "take", { market: M1, side: 0, amount: 30_000, limit: null, rest: false })]);
    const how = await shown(C, "the strip's volume and the footer's block", (was) => document.querySelector("#strip-volume").textContent !== was.volume && Number(document.querySelector("#footer-block").dataset.block) > was.block, before);
    const after = await page.evaluate(() => ({ last: document.querySelector("#strip-last").textContent, block: Number(document.querySelector("#footer-block").dataset.block), figure: document.querySelector("#chart-figure").textContent, volume: document.querySelector("#strip-volume").textContent, state: document.querySelector("#footer-state").textContent.trim(), foot: document.querySelector("#footer-block").textContent }));
    check(after.state === "Live" && after.figure === after.last, `after the trade: ${JSON.stringify(after)}`);
    await shot(C, "real-light");
    await page.emulateMedia({ colorScheme: "dark" });
    await page.evaluate(() => document.documentElement.classList.add("dark"));
    await shot(C, "real-dark");
    await page.evaluate(() => document.documentElement.classList.remove("dark"));
    await page.emulateMedia({ colorScheme: "light" });
    await page.setViewportSize({ width: 390, height: 844 });
    await page.reload();
    await page.waitForSelector("#asks .trade-row", { timeout: T });
    await frame(C);
    const wide = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth + 1);
    check(!wide, "at phone width something is wider than the screen");
    await shot(C, "real-phone");
    return `${JSON.stringify(before)} -> ${JSON.stringify(after)} (${how})`;
}, false);

console.log(`\nchanges shown by an event (none after a reload): ${events.by}`);
console.log("PAGE LOADS (ms from the start of the navigation to what a person reads first; the page's own reads in ms):");
for (const l of loads) console.log(`  ${String(l.ms).padStart(5)} ms  ${l.what}${l.parts ? `  ${JSON.stringify(Object.fromEntries(Object.entries(l.parts).map(([k, v]) => [k, Math.round(v)])))}` : ""}`);
for (const p of [A, B, C]) {
    const odd = [...new Set(p.heard.filter((l) => l.includes("not the standard's")))];
    if (odd.length) console.log(`what the plugin said of events it could not read (${p.name}):\n` + odd.slice(0, 8).join("\n"));
}
await done();
await browser.close();
