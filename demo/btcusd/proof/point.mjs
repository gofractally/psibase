// The fix "a figure with no zero before its point" (.1 = 0.1), checked on the demo chain itself with a throwaway
// account: the page's Size field, then `clpsi call` with a clpsi home of its own (point/clpsi-home-<account>).
// The helpers are proof.mjs's (copied by lines). Nothing of the owner's is read or used.
//   NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node point.mjs [account]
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
const P = path.join(PROOF, "point");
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
await step("WHAT IS SERVED: the page's script on the chain is the new one, and how the browser may keep it (cache headers)", async () => {
    const got = await page.evaluate(async () => {
        const out = {};
        for (const f of ["/", "/src/app.js", "/src/amounts.js", "/client-plugin.wasm", "/cli.view.wasm"]) {
            const r = await fetch(f, { cache: "no-store" });
            const body = new Uint8Array(await r.arrayBuffer());
            const hash = [...new Uint8Array(await crypto.subtle.digest("SHA-256", body))].map((b) => b.toString(16).padStart(2, "0")).join("");
            out[f] = { status: r.status, cache: r.headers.get("cache-control"), etag: r.headers.get("etag"), type: r.headers.get("content-type"), bytes: body.length, sha256: hash, typed: f.endsWith(".js") ? new TextDecoder().decode(body).includes("typed") : undefined };
        }
        out.scripts = [...document.querySelectorAll("script[src], link[rel=modulepreload]")].map((e) => e.getAttribute("src") ?? e.getAttribute("href"));
        return out;
    });
    fs.writeFileSync(path.join(P, "served.json"), JSON.stringify(got, null, 1));
    expect(got["/src/app.js"].typed && got["/src/amounts.js"].typed, "the page's script on the chain is not the new one");
    return JSON.stringify(got);
});

await step('THE PAGE: ".1" typed key by key in the Size field of a limit order: the estimate of 0.1 appears, the order is placed, its row reads 0.1, cancelled; "1." is 1; what is refused is said', async () => {
    await page.click('[data-ticket="spot"]');
    await page.click('#spot-form [data-side="buy"]');
    await page.click('#spot-form [data-type="limit"]');
    const price = (number(await text("#ticker-price")) * 0.97).toFixed(2);
    await page.fill('#spot-form [name="price"]', price);
    const draft = (amount) => ({ draft: { kind: "limit", market, side: true, price, ticks: 0, amount, second: "", owned: 0, token: 0, other: 0, lot: "" } });
    const size = page.locator('#spot-form [name="amount"]');
    const says = (words) => page.waitForFunction((w) => document.querySelector("#order-estimate")?.textContent === w, words, { timeout: 20000 });
    const off = () => page.evaluate(() => document.querySelector('#spot-form button[type="submit"]').disabled);
    await size.fill("");
    await size.pressSequentially(".");
    await says("Size must be a positive decimal number.");
    expect(await off(), "the button is on with a lone point in the field");
    await size.pressSequentially("1");
    expect((await size.inputValue()) === ".1", `the field holds "${await size.inputValue()}"`);
    await estimateHas("#order-estimate", "Order value");
    const estimate = await estimateOf("#order-estimate");
    await shot("point-1-size-typed");
    const [short, long] = [await plugin("estimate", draft(".1")), await plugin("estimate", draft("0.1"))];
    expect(short.problem === "" && short.amount === "0.1" && JSON.stringify(short) === JSON.stringify(long), `the plugin reads ".1" as ${JSON.stringify(short)} and "0.1" as ${JSON.stringify(long)}`);
    expect(estimate.includes(long.lines.find((l) => l.label === "Order value").text), `the page shows ${estimate}`);
    await page.click('#spot-form button[type="submit"]');
    const said = await applied("Place limit order");
    await until("#orders-content", "Limit");
    const row = (await page.evaluate(() => document.querySelector("#orders-content tbody tr")?.textContent ?? "")).replace(/\s+/g, " ");
    await shot("point-2-order-resting");
    const cells = await page.evaluate(() => [...(document.querySelector("#orders-content tbody tr")?.children ?? [])].map((c) => c.textContent.trim()));
    expect(cells.some((c) => /^0\.1( |$)/.test(c)), `the order's row reads ${JSON.stringify(cells)}`);
    await page.click('#orders-content [data-row-action="cancel"]');
    const cancelled = await applied("Cancel order");
    await untilNot("#orders-content", "Limit");
    await size.fill(" 1. ");
    await estimateHas("#order-estimate", "Order value");
    const whole = await estimateOf("#order-estimate");
    expect(whole.includes((await plugin("estimate", draft("1"))).lines.find((l) => l.label === "Order value").text), `"1." shows ${whole}`);
    const refusedAs = [];
    for (const [typed, words] of [["-1", "Size must be a positive decimal number."], ["1e3", "Size must be a positive decimal number."], ["1,5", "Size has a comma that is not a thousands separator: write 1,000.5 or 1000.5."], [".000000001", "Size supports at most 8 decimal places."]]) {
        await size.fill(typed);
        await says(words);
        expect(await off(), `the button is on with "${typed}" in the field`);
        refusedAs.push(`"${typed}": ${words}`);
    }
    await size.fill("");
    return `at ${price}, ".1": ${estimate}; "${said}"; row "${row.slice(0, 90)}"; "${cancelled}"; " 1. ": ${whole}; refused ${refusedAs.join(" | ")}`;
});

// ---- the terminal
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

await step('clpsi call (its own home): a limit order of size ".001" is estimated as 0.001 is, placed, listed as 0.001, cancelled; a lone point is refused in the plugin\'s words', async () => {
    t1.quit();
    await new Promise((r) => setTimeout(r, 4500));
    const opened = call("open", { market }).result;
    const draft = (price, amount) => ({ draft: { kind: "limit", market, side: true, price, ticks: 0, amount, second: "", owned: 0, token: 0, other: 0, lot: "" } });
    const whole = String(Math.floor(number(opened.price) * 0.97));
    const short = call("estimate", draft(whole + ".", ".001")).result;
    const long = call("estimate", draft(whole, "0.001")).result;
    expect(short.problem === "" && short.amount === "0.001" && JSON.stringify(short) === JSON.stringify(long), `estimates: ${JSON.stringify(short)} / ${JSON.stringify(long)}`);
    const placed = call("place", draft(whole + ".", ".001"), true);
    await new Promise((r) => setTimeout(r, 1500));
    const mine = call("orders", { market, page: { first: 10 } }).result.edges.map((e) => e.node);
    expect(mine.length === 1 && mine[0].remaining.startsWith("0.001 "), `orders: ${JSON.stringify(mine).slice(0, 300)}`);
    const cancelled = call("cancel", { market, bid: true, price: Number(mine[0].price_ticks) }, true);
    await new Promise((r) => setTimeout(r, 1500));
    expect(call("orders", { market, page: { first: 10 } }).result.edges.length === 0, "the order is still there after its cancel");
    const lone = call("estimate", draft(whole, ".")).result;
    expect(lone.problem === "Size must be a positive decimal number.", `a lone point: ${JSON.stringify(lone)}`);
    const out = spawnSync(clpsi, [...node, "call", "exchange", "place", JSON.stringify(draft(whole, "."))], { env: { ...process.env, CLPSI_HOME: cliHome, CLPSI_PASSPHRASE: "demo" }, encoding: "utf8", timeout: 120000 });
    expect(out.status !== 0 && out.stderr.includes("Size must be a positive decimal number."), `place with a lone point: exit ${out.status} ${out.stderr.slice(0, 200)}`);
    spawnSync(clpsi, [...node, "broker", "stop"], { env: { ...process.env, CLPSI_HOME: cliHome }, encoding: "utf8", timeout: 30000 });
    return `price "${whole}." size ".001": ${short.lines.map((l) => `${l.label} ${l.text}`).join(", ")}; place: ${placed.said}; listed ${mine[0].remaining} at ${mine[0].price}; cancel: ${cancelled.said}; ".": ${lone.problem}`;
});
await finish();
