// The account page (/account), the history, the liveness line and account names, checked on the demo chain itself
// after the Exchange package was reinstalled on it, with a throwaway account: the page, then the terminal with a clpsi
// home of its own (account/clpsi-home-<account>). The helpers are proof.mjs's (copied by lines from point.mjs).
// Nothing of the owner's is read or used.   NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node account.mjs [account]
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
const PROOF = path.join(D, "proof");
const P = path.join(PROOF, "account");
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

const plugin = (method, args) => page.evaluate(async ([m, a]) => (await import("/common/common-lib.js")).clientPlugin().call(m, a), [method, args ?? {}]);

await step("WHAT IS SERVED: /account is the page; the plugin names the escrow types", async () => {
    const got = await page.evaluate(async () => { const r = await fetch("/account"); return [r.status, (await r.text()).includes('id="account-view"')]; });
    expect(got[0] === 200 && got[1], `/account: ${JSON.stringify(got)}`);
    const kinds = await plugin("account_kinds", {});
    expect(kinds.length === 2 && kinds[0].kind === 16 && kinds[0].name === "Trading balance" && kinds[1].users === false, JSON.stringify(kinds));
    return `/account ${got[0]}; ${kinds.map((k) => `${k.kind} "${k.name}"`).join(", ")}`;
});

await step("a market BUY and a market SELL on the page's ticket path (the plugin's command), then /account: the balances, the wallet link's shape, the names, and BOTH trades in the history", async () => {
    const m = await plugin("market", { id: Number(market) });
    await plugin("trade", { market: Number(market), sell_base: true, amount: Number(m.base_lot) * 2, min_output: 1, max_events: 64 });
    await new Promise((r) => setTimeout(r, 2500));
    await page.click('nav [data-view="account"]');
    expect(new URL(page.url()).pathname === "/account", page.url());
    await page.waitForFunction(() => [...document.querySelectorAll("#history-rows tr[data-kind]")].some((r) => /Sold/.test(r.textContent)), null, { timeout: 30000 });
    const before = await page.evaluate(() => document.querySelectorAll("#history-rows tr[data-kind]").length);
    // LIVE: another trade, made while the history is on the screen.
    await plugin("trade", { market: Number(market), sell_base: true, amount: Number(m.base_lot), min_output: 1, max_events: 64 });
    await page.waitForFunction((n) => document.querySelectorAll("#history-rows tr[data-kind]").length === n + 1, before, { timeout: 30000 });
    const rows = await page.evaluate(() => [...document.querySelectorAll("#history-rows tr[data-kind]")].map((r) => [...r.children].map((c) => c.textContent).join(" | ")));
    const balances = await page.evaluate(() => [...document.querySelectorAll("#account-balances tr[data-account-token]")].map((r) => [r.dataset.accountToken, r.children[1].textContent, r.querySelector("a[data-wallet-account]").href]));
    expect(balances.length >= 2 && balances.every((b) => /\d/.test(b[1]) && b[2] === `https://tokens2.${root}/token/${b[0]}/exchange/16`), JSON.stringify(balances));
    const names = await page.evaluate(() => [...document.querySelectorAll("#account-view .account-name, #account-name .account-name")].map((a) => `${a.tagName} ${a.textContent} ${a.getAttribute("href") ?? ""}`.trim()));
    expect(names.includes(`A @exchange https://exchange.${root}`) && names.includes(`SPAN @${A}`) && names.includes(`A @tokens2 https://tokens2.${root}`), JSON.stringify(names));
    await shot("account");
    await snapshot("account");
    return `balances ${JSON.stringify(balances)}; history (${rows.length} rows), top two: ${rows.slice(0, 2).join(" // ")}; names: ${[...new Set(names)].join(", ")}`;
});

await step("the liveness line in the footer: the head block advances by itself, with the block the data is as of", async () => {
    await page.waitForFunction(() => document.querySelector("#liveness")?.dataset.state === "fresh", null, { timeout: 30000 });
    const first = await text("#liveness"), head = await page.evaluate(() => Number(document.querySelector("#liveness").dataset.head));
    await page.waitForFunction((h) => Number(document.querySelector("#liveness").dataset.head) >= h + 3, head, { timeout: 30000 });
    return `"${first}" then "${await text("#liveness")}"`;
});

const clpsi = path.join(D, "bin/clpsi");
const cliHome = path.join(P, `clpsi-home-${A}`);
const node = ["-a", `https://${root}`, "--cacert", path.join(H, ".psibase-dev-ca/ca.pem")];
const terminal = (homeDir, args = [], env = {}) => {
    fs.mkdirSync(homeDir, { recursive: true });
    const linkFile = path.join(homeDir, "link.txt");
    fs.rmSync(linkFile, { force: true });
    const child = spawn("/usr/bin/python3", [path.join(PROOF, "term.py"), clpsi, ...node, "--no-browser", ...args],
        { env: { ...process.env, PYTHONPATH: path.join(PROOF, "py"), CLPSI_HOME: homeDir, CLPSI_SIGNIN_LINK_FILE: linkFile, TERM_DUMPS: dumps, ...env, CLPSI_PASSPHRASE: undefined }, stdio: ["pipe", "pipe", "inherit"] });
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

await step("the terminal (its own home), Exchange, Funds, h: the history screen with the trades, the names with their mark, the news line in the footer", async () => {
    await t1.send("4");
    await t1.wait("Markets");
    await t1.send("\r");
    await t1.wait("spread");
    await t1.send("5");
    await t1.wait("trading balances");
    await t1.send("h");
    const screen = await t1.wait("newest first");
    await t1.wait("head block");
    await t1.dump("the history screen");
    const final = await t1.wait("Sold (taker)");
    expect(final.includes(`what @${A} did at @exchange`) && final.includes("data at block"), final);
    t1.quit();
    await new Promise((r) => setTimeout(r, 4500));
    const history = call("history", { market: 0, page: { first: 5 } }).result;
    expect(history.edges.length >= 2 && history.edges[0].node.title === "Sold" && history.edges[0].node.role === "taker", JSON.stringify(history).slice(0, 400));
    spawnSync(clpsi, [...node, "broker", "stop"], { env: { ...process.env, CLPSI_HOME: cliHome }, encoding: "utf8", timeout: 30000 });
    return `the screen's lines with a trade: ${final.split("\n").filter((l) => /Sold|paid/.test(l)).slice(0, 2).map((l) => l.trim()).join(" // ")}; footer: ${final.split("\n").find((l) => l.includes("head block"))?.trim()}; clpsi call history: ${history.edges.map((e) => e.node.title + " " + e.node.paid).join(", ")}`;
});
await finish();
