// The Exchange demo, walked by a machine on the demo chain itself, with a throwaway account:
// Chromium with a virtual passkey signs up on the exchange's page; the book shows the maker's ladder
// around the real price (two snapshots, minutes apart, the real price beside each, from the maker's log);
// fund.sh, the wallet's accept, a deposit of each token through the wallet's /deposit page; a market buy;
// a limit order placed and cancelled; a withdrawal through the wallet's /withdraw page; then the REAL
// interactive clpsi under a pty is signed in through that browser, opens the Exchange, and `clpsi call`
// makes a market order and places and cancels a limit order.
//   node proof.mjs [account] [minutes between the two snapshots, default 3]
// No request of the browser is routed through this script.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import readline from "node:readline";

const H = os.homedir();
const D = path.join(H, "exchange-demo");
const { chromium } = createRequire(path.join(H, "psibase-exchange-clp/tools/page-load/package.json"))("playwright-core");
const state = JSON.parse(fs.readFileSync(path.join(D, "chain-state.json"), "utf8"));
const port = String(state.port);
const market = state.market;
const root = `psibase.localhost:${port}`;
const home = `https://exchange.${root}/`;
const rand = () => Array.from({ length: 5 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const A = process.argv[2] ?? `try${rand()}`;
const gap = Number(process.argv[3] ?? 3);
const P = path.join(D, "proof");
const shots = path.join(P, "shots");
const dumps = path.join(P, "terminal-screens.txt");
fs.mkdirSync(shots, { recursive: true });
fs.writeFileSync(dumps, "");
const exe = path.join(H, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true, args: ["--disable-features=LocalNetworkAccessChecks"] });
const context = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
const page = await context.newPage();
const log = [];
page.on("console", (m) => log.push(`[${m.type()}] ${m.text().slice(0, 300)}`));
page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
});

let failed = 0;
let passed = 0;
const terms = [];
const finish = async () => {
    for (const t of terms) t.kill();
    await browser.close();
    console.log(`account: ${A}`);
    console.log(`${passed} passed, ${failed} failed`);
    process.exit(failed ? 1 : 0);
};
const step = async (label, fn, fatal = false) => {
    try {
        const note = await fn();
        passed += 1;
        console.log(`PASS ${label}${note ? " — " + note : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${label} — ${String(e.message).slice(0, 900)}`);
        console.log("     at " + page.url());
        for (const l of log.slice(-10)) console.log("     " + l);
        await page.screenshot({ path: `${shots}/fail-${failed}.png`, fullPage: true }).catch(() => {});
        if (fatal) await finish();
    }
};
const expect = (cond, text) => {
    if (!cond) throw new Error(text);
};
const shot = (name) => page.screenshot({ path: `${shots}/${name}.png`, fullPage: false }).catch(() => {});
const text = (selector) => page.evaluate((s) => document.querySelector(s)?.textContent ?? "", selector);
const until = (selector, wanted, timeout = 30000) =>
    page.waitForFunction(([s, w]) => (document.querySelector(s)?.textContent ?? "").includes(w), [selector, wanted], { timeout });
const untilNot = (selector, unwanted, timeout = 30000) =>
    page.waitForFunction(([s, w]) => !(document.querySelector(s)?.textContent ?? "").includes(w), [selector, unwanted], { timeout });
const applied = async (label) => {
    await page.waitForFunction((l) => { const t = document.querySelector("#toast"); return t && !t.hidden && (t.className === "error" || (t.className !== "pending" && t.textContent.startsWith(l))); }, label, { timeout: 60000 });
    const said = await text("#toast");
    if (await page.evaluate(() => document.querySelector("#toast").className === "error")) throw new Error(`refused: "${said}"`);
    return said;
};
const estimateHas = (selector, label) => page.waitForFunction(([s, l]) => [...document.querySelectorAll(`${s} .estimate-line span`)].some((e) => e.textContent === l), [selector, label], { timeout: 20000 });
const estimateOf = (selector) => page.evaluate((s) => [...document.querySelectorAll(`${s} .estimate-line`)].map((e) => `${e.children[0].textContent}: ${e.children[1].textContent}`).join("; "), selector);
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
            if (new URL(page.url()).host === host) return [...did].join(", ");
        }
        if (await visible(`#acct-list button:has-text("${name}")`)) {
            await once("choose", () => page.click(`#acct-list button:has-text("${name}")`));
        } else if ((await visible("#view-welcome:not([hidden]) #start-name")) && !did.has("start")) {
            await once("start", async () => {
                await shot("01-welcome");
                await page.fill("#start-name", name);
                await page.click("#btn-create");
            });
        } else if (await visible("#acct-providers button")) {
            await once("provider", async () => {
                await shot("02-provider");
                await page.click("#acct-providers button >> nth=0");
            });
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
const book = () =>
    page.evaluate(() => {
        const rows = (id) => [...document.querySelectorAll(`#${id} .book-row`)].map((r) => r.textContent.replace(/\s+/g, " ").trim());
        return { price: document.querySelector("#ticker-price")?.textContent ?? "", asks: rows("asks"), bids: rows("bids") };
    });
const makerSays = () => {
    const lines = fs.readFileSync(path.join(D, "logs/maker.log"), "utf8").trim().split("\n").filter((l) => l.includes(" real "));
    return lines[lines.length - 1] ?? "";
};
const snapshot = async (name) => {
    const b = await book();
    const m = makerSays();
    const line = `[${new Date().toISOString()}] page price ${b.price}; asks (as shown): ${b.asks.slice(0, 6).join(" | ")}; bids: ${b.bids.slice(0, 6).join(" | ")} ;; maker's log: ${m}`;
    fs.appendFileSync(path.join(P, "snapshots.txt"), `${name}: ${line}\n`);
    await shot(name);
    return { ...b, real: Number(/real ([\d.]+)/.exec(m)?.[1] ?? 0), line };
};
const number = (s) => Number(String(s).replace(/,/g, "").match(/[\d.]+/)?.[0] ?? "NaN");
const tradingBalance = async (symbol, changedFrom) => {
    if (!(await page.evaluate(() => document.querySelector("#account-dialog").open))) await page.click("#account-button");
    await page.waitForFunction(([s, was]) => [...document.querySelectorAll("#balances tr")].some((r) => r.children[0].textContent.includes(s) && /\d/.test(r.children[2].textContent) && r.children[2].textContent.trim() !== was), [symbol, changedFrom ?? ""], { timeout: 30000 });
    const shown = await page.evaluate((s) => [...document.querySelectorAll("#balances tr")].find((r) => r.children[0].textContent.includes(s)).children[2].textContent.trim(), symbol);
    await page.click("[data-account-close]");
    return shown;
};
const throughWallet = async (way, token, amount, { accept = false } = {}) => {
    const wallet = (name) => page.locator(`[data-testid="custody-${name}"]`);
    await page.click(`[data-ticket="${way}"]`);
    await page.selectOption("#funds-token", String(token));
    await page.fill('#funds-form [name="amount"]', amount);
    const back = `${home}?market=${market}`;
    const want = `https://tokens2.${root}/${way}?custodian=exchange&kind=16&token=${token}&amount=${amount}&return=${encodeURIComponent(back)}`;
    await page.waitForFunction((w) => document.querySelector("#funds-link")?.href === w, want, { timeout: 20000 }).catch(() => {});
    const link = await page.evaluate(() => document.querySelector("#funds-link").href);
    expect(link === want, `the ${way} link is ${link}, wanted ${want}`);
    await shot(`${way}-${token}-1-ticket`);
    await page.click("#funds-link");
    await answerSignIn(A, `tokens2.${root}`);
    await wallet("custodian").getByText("exchange", { exact: true }).waitFor({ timeout: 60000 });
    let accepted = "";
    if (accept) {
        const waits = wallet("waiting");
        await waits.waitFor({ timeout: 30000 });
        const said = (await waits.innerText()).replace(/\s+/g, " ");
        await shot(`${way}-${token}-2-wallet-says-it-waits`);
        await waits.getByRole("link").click();
        const button = page.locator('[data-testid="waiting-for-you"]').getByRole("button", { name: /^(Agree and accept|Accept)$/ });
        await button.waitFor({ timeout: 30000 });
        await shot(`${way}-${token}-3-token-screen-accept`);
        const label = (await button.innerText()).trim();
        await button.click();
        await page.locator("[data-sonner-toast]").filter({ hasText: "Accepted" }).first().waitFor({ timeout: 60000 });
        await page.goBack();
        await waits.waitFor({ state: "detached", timeout: 30000 });
        accepted = `the wallet said "${said.slice(0, 140)}", accepted with "${label}" on the token's screen (${way === "deposit" ? "browser back" : ""}); `;
    }
    const field = page.locator("#custody-amount");
    await field.waitFor({ timeout: 30000 });
    const button = page.locator('button[type="submit"]:not([disabled])').filter({ hasText: way === "deposit" ? /^Deposit .* with exchange$/ : /^Withdraw .* from exchange$/ });
    await button.waitFor({ timeout: 30000 });
    await shot(`${way}-${token}-4-wallet-page`);
    const caution = (await page.locator("main, body").first().innerText()).replace(/\s+/g, " ");
    const label = (await button.innerText()).replace(/\s+/g, " ").trim();
    await button.click();
    await wallet("done").waitFor({ timeout: 60000 });
    const done = (await wallet("done").locator("p").first().innerText()).replace(/\s+/g, " ").trim();
    const backLabel = (await wallet("back").innerText()).trim();
    await wallet("back").click();
    await page.waitForFunction((h) => location.host === h, `exchange.${root}`, { timeout: 30000 });
    await ready();
    await until("#toast", "Back from your wallet");
    fs.appendFileSync(path.join(P, "wallet-page-text.txt"), `--- ${way} token ${token}\n${caution}\n\n`);
    return `${accepted}"${label}" -> "${done}" -> "${backLabel}"`;
};

// ---- the browser
await step(`${A}: a signed-out visit to the exchange's page goes to the sign-in page; an account is made there with a passkey and the page loads signed in`, async () => {
    await page.goto(home + `?market=${market}`);
    const did = await answerSignIn(A, `exchange.${root}`);
    await ready();
    await page.waitForFunction(() => document.querySelectorAll("#bids .book-row, #asks .book-row").length > 0, null, { timeout: 30000 });
    await shot("03-exchange-signed-in");
    return `sign-in page steps: ${did}; the page says ${(await text("#account-name")).trim()}, pair ${(await text("#market-select")).replace(/\s+/g, " ").trim().slice(0, 60)}, mode "${await text("#market-mode")}", ${(await text("#pair-subtitle")).replace(/\s+/g, " ").trim()}`;
}, true);

let first;
await step("the book shows the maker's ladder around the real price (snapshot 1)", async () => {
    first = await snapshot("snapshot-1");
    const p = number(first.price);
    expect(first.asks.length >= 5 && first.bids.length >= 5, `the book has ${first.asks.length} asks and ${first.bids.length} bids`);
    expect(first.real > 0 && Math.abs(p - first.real) / first.real < 0.002, `the page's price ${p} is not within 0.2% of the real ${first.real}`);
    return first.line;
});
const firstAt = Date.now();

await step("fund.sh sends the account test BTC and USD, which wait in the wallet", async () => {
    const out = execFileSync(path.join(D, "fund.sh"), [A], { encoding: "utf8" });
    fs.writeFileSync(path.join(P, "fund-output.txt"), out);
    expect(out.includes("WAIT in the wallet"), out.slice(0, 200));
    return out.split("\n")[0];
});

await step("DEPOSIT, as fund.sh tells it: the Deposit ticket's link, the wallet's /deposit page says what waits, accepted on the token's screen, back, the wallet's button, back to the exchange: BTC then USD; the trading balances show", async () => {
    const a = await throughWallet("deposit", state.btc, "1", { accept: true });
    const b = await throughWallet("deposit", state.usd, "100000", { accept: true });
    const btc = await tradingBalance("BTC");
    const usd = await tradingBalance("USD");
    expect(number(btc) === 1 && number(usd) === 100000, `trading balances read ${btc} and ${usd}`);
    return `${a} ;; ${b} ;; trading balance ${btc} BTC, ${usd} USD`;
}, true);

await step("a MARKET BUY for 500 USD through the page: the estimate, a receipt naming its block, the BTC balance rises", async () => {
    const btcBefore = await tradingBalance("BTC");
    await page.click('[data-ticket="spot"]');
    await page.click('#spot-form [data-side="buy"]');
    await page.waitForFunction(() => /\d/.test(document.querySelector("#ticket-available")?.textContent ?? ""), null, { timeout: 20000 });
    const before = await text("#ticket-available");
    await page.fill('#spot-form [name="amount"]', "500");
    await estimateHas("#order-estimate", "Minimum receive");
    const estimate = await estimateOf("#order-estimate");
    await shot("04-market-buy-ticket");
    await page.click('#spot-form button[type="submit"]');
    const said = await applied("Buy");
    await page.waitForFunction((was) => document.querySelector("#ticket-available")?.textContent !== was, before, { timeout: 30000 });
    const btc = await tradingBalance("BTC", btcBefore);
    expect(number(btc) > 1, `the BTC trading balance reads ${btc}`);
    return `${estimate} — "${said}" — available ${before} -> ${await text("#ticket-available")}; BTC trading balance ${btc}`;
});

await step("a LIMIT order through the page: placed 3% below the price, its row appears, cancelled, the row leaves", async () => {
    await page.click('[data-ticket="spot"]');
    await page.click('#spot-form [data-side="buy"]');
    await page.click('#spot-form [data-type="limit"]');
    const price = (number(await text("#ticker-price")) * 0.97).toFixed(2);
    await page.fill('#spot-form [name="price"]', price);
    await page.fill('#spot-form [name="amount"]', "0.01");
    await estimateHas("#order-estimate", "Order value");
    const estimate = await estimateOf("#order-estimate");
    await page.click('#spot-form button[type="submit"]');
    const said = await applied("Place limit order");
    await until("#orders-content", "Limit");
    const row = (await page.evaluate(() => document.querySelector("#orders-content tbody tr")?.textContent ?? "")).replace(/\s+/g, " ");
    await shot("05-limit-order-resting");
    await page.click('#orders-content [data-row-action="cancel"]');
    const cancelled = await applied("Cancel order");
    await untilNot("#orders-content", "Limit");
    return `at ${price}: ${estimate}; "${said}"; row "${row.slice(0, 90)}"; "${cancelled}"`;
});

await step("a market SELL of 0.002 BTC through the page", async () => {
    await page.click('#spot-form [data-type="market"]');
    await page.click('#spot-form [data-side="sell"]');
    await page.fill('#spot-form [name="amount"]', "0.002");
    await estimateHas("#order-estimate", "Minimum receive");
    const estimate = await estimateOf("#order-estimate");
    await page.waitForTimeout(3000);   // the cancelled order's refund arrives by its event
    const usdBefore = await tradingBalance("USD");
    await page.click('#spot-form button[type="submit"]');
    const said = await applied("Sell");
    const usd = await tradingBalance("USD", usdBefore);
    expect(number(usd) > number(usdBefore), `the USD trading balance went from ${usdBefore} to ${usd}`);
    return `${estimate} — "${said}"; USD trading balance ${usdBefore} -> ${usd}`;
});

await step("WITHDRAW 1000 USD through the wallet's /withdraw page and back; the trading balance is lower", async () => {
    await page.waitForTimeout(3000);   // what the sale before paid arrives by its event, a moment after its receipt
    const before = await tradingBalance("USD");
    const visit = await throughWallet("withdraw", state.usd, "1000");
    const after = await tradingBalance("USD", before);
    expect(Math.abs(number(before) - number(after) - 1000) < 0.01, `the USD trading balance went from ${before} to ${after}`);
    return `${visit}; USD trading balance ${before} -> ${after}`;
});

// ---- the terminal
const clpsi = path.join(D, "bin/clpsi");
const cliHome = path.join(P, `clpsi-home-${A}`);
const node = ["-a", `https://${root}`, "--cacert", path.join(H, ".psibase-dev-ca/ca.pem")];
const terminal = (homeDir, args = [], env = {}) => {
    fs.mkdirSync(homeDir, { recursive: true });
    const linkFile = path.join(homeDir, "link.txt");
    fs.rmSync(linkFile, { force: true });
    const child = spawn("/usr/bin/python3", [path.join(P, "term.py"), clpsi, ...node, "--no-browser", ...args],
        { env: { ...process.env, PYTHONPATH: path.join(P, "py"), CLPSI_HOME: homeDir, CLPSI_SIGNIN_LINK_FILE: linkFile, TERM_DUMPS: dumps, ...env, CLPSI_PASSPHRASE: undefined }, stdio: ["pipe", "pipe", "inherit"] });
    terms.push(child);
    const rl = readline.createInterface({ input: child.stdout });
    const answers = [];
    const waiting = [];
    rl.on("line", (l) => { const v = JSON.parse(l); const w = waiting.shift(); if (w) w(v); else answers.push(v); });
    const ask = (line) => new Promise((resolve) => { child.stdin.write(line + "\n"); if (answers.length) resolve(answers.shift()); else waiting.push(resolve); });
    return {
        send: (t) => ask("send " + JSON.stringify(t)),
        wait: async (t, seconds = 40) => { const r = await ask(`wait ${seconds} ${t}`); if (!r.ok) throw new Error(`the terminal never showed "${t}":\n${r.screen}`); return r.screen; },
        dump: (title) => ask("dump " + title),
        quit: () => { child.stdin.write("quit\n"); },
        link: () => fs.readFileSync(linkFile, "utf8").trim().split("\n"),
    };
};
const call = (method, args, yes = false) => {
    const out = spawnSync(clpsi, [...node, "call", "exchange", method, JSON.stringify(args), ...(yes ? ["--yes"] : [])],
        { env: { ...process.env, CLPSI_HOME: cliHome, CLPSI_PASSPHRASE: "demo" }, encoding: "utf8", timeout: 120000 });
    fs.appendFileSync(path.join(P, "clpsi-calls.txt"), `$ clpsi call exchange ${method} '${JSON.stringify(args)}'\nexit ${out.status}\n${out.stdout}${out.stderr}\n`);
    if (out.status !== 0) throw new Error(`clpsi call exchange ${method}: ${out.stderr.trim().slice(0, 400)}`);
    return { result: JSON.parse(out.stdout), said: out.stderr.trim().split("\n").filter((l) => l.startsWith("clpsi:")).join(" / ") };
};

let t1;
let offer;
await step("the terminal (a home of its own): the landing page with nobody signed in; Sign in, Sign in with your browser, a passphrase, the link and the code", async () => {
    t1 = terminal(cliHome);
    await t1.wait("Sign in");
    await t1.wait("block #");
    await t1.dump("1. clpsi on the demo chain, nobody signed in");
    await t1.send("\r");
    await t1.wait("Sign in with your browser");
    await t1.send("\r");
    await t1.wait("assphrase");
    await t1.send("demo\r");
    await t1.wait("Waiting for your browser").catch(async () => { await t1.send("demo\r"); return t1.wait("Waiting for your browser"); });
    await t1.dump("2. the link and the code; the terminal waits");
    offer = t1.link();
    expect(offer[0].startsWith(`https://supervisor.${root}/cli-login.html#v=1&k=`), "the link is " + offer[0]);
    return `the link names supervisor.${root}`;
});
await step(`the browser: the link, "${A}" typed, approved with the passkey; the terminal is signed in`, async () => {
    await page.goto("about:blank");
    await page.goto(offer[0]);
    await page.waitForSelector("#view-start:not([hidden])", { timeout: 40000 });
    await shot("06-sign-a-terminal-in");
    await page.fill("#cl-name", A);
    const [tab] = await Promise.all([context.waitForEvent("page", { timeout: 60000 }), page.click("#cl-approve")]);
    await tab.waitForLoadState("domcontentloaded");
    const said = (await tab.locator("body").innerText()).replace(/\s+/g, " ");
    await tab.close();
    await t1.wait(`${A} @`, 60);
    await t1.dump(`3. signed in as ${A}: the landing page`);
    return `the tab said "${said.slice(0, 90)}"`;
});
await step("the terminal: the landing page lists the apps; the Exchange is opened and shows the market's book around the real price", async () => {
    const landing = await t1.wait("PSI", 60);
    fs.writeFileSync(path.join(P, "landing.txt"), landing);
    t1.quit();
    await new Promise((r) => setTimeout(r, 4500));   // the broker process of that terminal leaves after its grace
    const t2 = terminal(cliHome, ["exchange"], { CLPSI_PASSPHRASE_SET: "1" });
    const screen = await t2.wait("BTC", 60).catch(async (e) => { await t2.dump("exchange did not show BTC"); throw e; });
    await t2.dump("4. `clpsi exchange`: what it opens with");
    await t2.send("\r");
    await new Promise((r) => setTimeout(r, 2500));
    await t2.dump("5. after Enter");
    for (const key of ["2", "3", "4", "5"]) {
        await t2.send(key);
        await new Promise((r) => setTimeout(r, 2000));
        await t2.dump(`6. after key ${key}`);
    }
    await t2.send("q");
    t2.quit();
    return screen.split("\n").filter((l) => /BTC|USD/.test(l)).slice(0, 3).join(" / ").replace(/\s+/g, " ").slice(0, 300);
});
await step("clpsi call: the market opened, a market buy for 200 USD, a limit bid placed and cancelled, the trading balances", async () => {
    const opened = call("open", { market }).result;
    const draft = (kind, side, price, amount, second = "") => ({ draft: { kind, market, side, price, ticks: 0, amount, second, owned: 0, token: 0, other: 0, lot: "" } });
    const estimate = call("estimate", draft("market", true, "", "200", "1.00")).result;
    const bought = call("place", draft("market", true, "", "200", "1.00"), true);
    const price = (number(opened.price) * 0.97).toFixed(2);
    const placed = call("place", draft("limit", true, price, "0.01"), true);
    await new Promise((r) => setTimeout(r, 1500));
    const orders = call("orders", { market, page: { first: 10 } }).result;
    const mine = orders.edges.map((e) => e.node);
    expect(mine.length === 1, `orders: ${JSON.stringify(orders).slice(0, 300)}`);
    const cancelled = call("cancel", { market, bid: true, price: Number(mine[0].price_ticks) }, true);
    await new Promise((r) => setTimeout(r, 1500));
    const after = call("orders", { market, page: { first: 10 } }).result;
    expect(after.edges.length === 0, `after the cancel: ${JSON.stringify(after).slice(0, 300)}`);
    const funds = call("funds", { tokens: [state.btc, state.usd] }).result;
    return `opened ${opened.pair} at ${opened.price} (min size ${opened.min_size}, step ${opened.price_step}, ${opened.mode}); estimate: ${estimate.lines.map((l) => `${l.label} ${l.text}`).join(", ")}; buy: ${bought.said}; limit at ${price}: ${placed.said}; cancel: ${cancelled.said}; funds ${JSON.stringify(funds).slice(0, 300)}`;
});

// ---- the second snapshot: the book has moved with the real price
await step(`the book MOVES with the real price (snapshot 2, at least ${gap} minutes after the first)`, async () => {
    await page.goto(home + `?market=${market}`);
    await ready();
    const wait = firstAt + gap * 60000 - Date.now();
    if (wait > 0) await page.waitForTimeout(wait);
    let second;
    // Until the real price has moved by more than a grid step, at most 10 more minutes.
    for (let i = 0; i < 60; i += 1) {
        second = await snapshot("snapshot-2");
        if (Math.abs(second.real - first.real) > 15 && second.bids[0] !== first.bids[0]) break;
        await page.waitForTimeout(10000);
    }
    const p = number(second.price);
    expect(Math.abs(p - second.real) / second.real < 0.002, `the page's price ${p} is not within 0.2% of the real ${second.real}`);
    expect(second.bids[0] !== first.bids[0] || second.asks[0] !== first.asks[0], `the best bid and ask did not change: ${second.line}`);
    return `real ${first.real} -> ${second.real}; page ${first.price} -> ${second.price}; best bid "${first.bids[0]}" -> "${second.bids[0]}"; ${second.line}`;
});
await finish();
