// live.mjs: PSI'S PAGE UNDER HOME, BESIDE ITS TERMINAL VIEW. The page (../src, served at psi.<network>/) and
// `clpsi open psi` (../../cli-view) are two views of the same client plugin's live queries: what is paid in from
// one shows in the other, open and only looked at, with nothing pressed there. One new account, one engine:
//
//   1. a new person signs up by the host's invitation in a headless browser and is in Home;
//   2. the terminal: clpsi with A SCRATCH HOME OF ITS OWN, a new directory under /tmp, NEVER ~/.clpsi (the walk stops
//      before clpsi is run if the directory is under the home of whoever runs it). The account's key is handed to it
//      by the Vault's cli-login page in the browser;
//   3. what the account has to pay with is read off the Wallet's own terminal view: the psi the network gives a new
//      account. (The walk stops here where that is less than it pays in: nothing is sent to the account by anybody,
//      and a transfer from another account would only wait in the Wallet until it is accepted there.)
//   4. psi's page is opened in Home by a link to it: the store's page of psi, "Add app", then the page in Home's frame;
//   5. EVERY SECTION is opened: it draws figures, nothing is wider than the window, no error is said; the reserves on
//      the page are the reserves the terminal view shows; Supply's ring is drawn of three parts that make its whole,
//      and the terminal view says the same three figures (how much psi there is is the Wallet's plugin's to say);
//      under it, what falls due: a column for each closing at which bonds mature, the two sums that make what is
//      owed, and the terminal view's line of the same;
//      History's chart has a point for each closing at which its term sold, and says the table's newest figure;
//      and a calendar that is not the moon's is said to be a test calendar by the page and the terminal view alike;
//   6. THE PAGE TO THE TERMINAL: with the terminal view open (dumped each second, no key sent), psi is paid into the
//      first pool on the page. The Wallet's own page comes up in Home to ask; it is approved there. The page says
//      "Paid in." and shows the payment; the time until a dump of the terminal has it is measured, and that dump's
//      line of what falls due has the pool's bonds where the payment was the pool's first (they are sold by it);
//   7. THE TERMINAL TO THE PAGE: psi is paid into the same pool in the terminal view (the Wallet's terminal view asks
//      there); the open page (nothing pressed in it, not loaded again) is watched for it;
//   8. Yours: the page lists the payment under "In the pools";
//   9. Budget: what a line is due moves by itself (the page asks again with a later time), nothing pressed;
//  10. a phone's width: every section again, nothing wider than the window;
//  11. Home's Appearance set to Dark, then Light: the page, opened again, has the colours of each.
// Held to: 6 and 7 within 5 s of the other side's "Paid in.", the page not loaded again, its note "not followed"
// not shown, no error on the page's console. The last line is "<n> ok, <m> FAIL"; the exit code is 0 only with no
// FAIL. The terminal's broker and vault are stopped by the walk at its end; its home is left for a look.
// WITH WALK_LATER=1, the page's other presses, which need a closing to pass and three maturities (about forty minutes
// where closings are ten minutes apart and a moon is one closing):
//  12. the closing passes: "Take the bonds" appears by itself; pressed, the bonds are a token under Bonds;
//  13. a second payment, into the first pool of the closing then open;
//  14. Budget: "Pay it"; the line is due less and the reserves fell by what it was due;
//  15. the bond matures: "Redeem for ..." appears by itself. A new account's Wallet asks before it lets in what
//      another account sends, so pressed, THE WALLET'S OWN PAGE COMES UP IN HOME AND ASKS before anything is sent.
//      Approved there, the redemption and the account's own transfer of the psi home are one transaction: the psi is
//      in its balance, nothing waits, nothing is left at psi; and the terminal view, open beside with no key sent,
//      shows what is owed, what has matured and the reserves each less by it. (A third payment is then paid in, for
//      step 18.)
//  16. the second pool matures: its bonds, never taken as a token, are redeemed straight from the pool, and THE
//      WALLET'S QUESTION IS DECLINED: the bond is redeemed all the same, its psi is held at psi, nothing reached the
//      balance and nothing waits. "Take out" then moves it to the balance, the Wallet's question approved;
//  17. the account sets its Wallet to accept psi (the Wallet's own setting, by its plugin, called from the terminal);
//  18. the third pool matures: redeemed straight from the pool. The Wallet lets psi in now: no question is asked, the
//      psi is in the account's own balance in the one press, nothing waits and nothing is held at psi.
// A press on the Wallet's question is made only once Home lets one through to the sheet (`#ask` without `hold`).
// One that does not land all the same (it threw, or the sheet still asks after it) is said, with its reason, and
// made again (`press`); the walk names every such press in a NOTE line above its count, and an answer the sheet
// REFUSED in its own words is a FAIL line besides.
// NOT WALKED HERE: Supply while nobody is signed in or the Wallet cannot say; btc paid into the day's pool; the page
// while the node sends no changes; WebKit's own passkey. The unit tests in ../src/page.test.ts draw the first two
// from recorded answers. WebKit is Playwright's WebKit: NOT Safari.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> CLPSI=<the clpsi built from this tree>
//   [WALK_BROWSER=webkit] [VIEW=1280x800] [SHOTS=<dir>] [WALK_LATER=1 [WALK_LATER_WAIT=<seconds, 900>]]
//   [WALK_NAME=<a free account name: the new account's, drawn where it is not given>]
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//       node live.mjs <https-port>
import { execFile, execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../Supervisor/ui/e2e/first-contact.mjs";

const lacking = ["PSIBASE_HOST", "PSIBASE_CA", "CLPSI"].filter((name) => !process.env[name]);
if (!/^\d+$/.test(process.argv[2] ?? "") || lacking.length) {
    console.error(`not started: ${lacking.length ? `not set: ${lacking.join(", ")}` : "the first argument is the chain's https port"} (see the top of this file)`);
    process.exit(2);
}
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const [VW, VH] = (process.env.VIEW ?? "1280x800").split("x").map(Number);
const port = process.argv[2];
const host = process.env.PSIBASE_HOST, ca = process.env.PSIBASE_CA, root = `${host}:${port}`, T = 60000;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const words = (t) => (t ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// (WALK_NAME: a walk as an account of a chosen kind. A name that does not fit an account number is HASHED, and its
// number's text is never the name (gofractally/psibase#2718). Of the names drawn here about 6 in 100 are hashed: the
// walk is to pass as either, and step 7 is where a plugin that takes an event's account by its text fails as one.)
const NAME = process.env.WALK_NAME || `t${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const HOME = `https://home.${root}`;
const say = (...a) => console.log(...a);
const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const key = execFileSync("openssl", ["x509", "-in", path.join(ca, `${host}.pem`), "-pubkey", "-noout"]);
const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
let browser, context;
if (ENGINE === "webkit") {
    browser = await pw.webkit.launch({ headless: true });
    context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: VW, height: VH } });
    await firstContact(context, "webkit");
} else {
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks", `--host-resolver-rules=MAP ${host} 127.0.0.1, MAP *.${host} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`] });
    context = await browser.newContext({ viewport: { width: VW, height: VH } });
}
const soft = await softPasskeys(context, { prf: true });
const prompts = () => soft.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}`);
let page = await context.newPage();
let opened;
context.on("page", (p) => void (opened = p));
const hostOf = (p) => { try { return new URL(p.url()).host; } catch { return ""; } };
const stop = async (code) => { await browser.close().catch(() => {}); process.exit(code); };
const until = async (what, fn, ms = T, every = 150) => { for (const end = Date.now() + ms; ; ) { const got = await fn().catch(() => undefined); if (got) return got; if (Date.now() > end) { say(`WALK STOPPED: ${what}: not in ${ms / 1000} s`); if (shots && home) await home.screenshot({ path: path.join(shots, "stopped.png") }).catch(() => {}); await stop(1); } await new Promise((r) => setTimeout(r, every)); } };
let home;

// 1. a new account, in the browser
await page.goto(`${HOME}/`);
await page.getByText("Sign up / Sign in", { exact: true }).first().click();
await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
await page.click("#view-welcome:not([hidden]) #start-providers button >> nth=0");
await page.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
await page.click("#providers button >> nth=0");
await page.waitForURL((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/"), { timeout: T });
await page.fill("form #handle", NAME);
await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), NAME, { timeout: T });
await page.click('form button[type="submit"]');
home = await until("Home as the new account", async () => {
    for (const p of context.pages()) if (!p.isClosed() && hostOf(p) === `home.${root}` && (await p.evaluate(() => window.__home?.account)) === NAME) return p;
    const v = opened && !opened.isClosed() && hostOf(opened) === `vault.${root}` ? opened : undefined;
    if (v && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) await v.click("#act").catch(() => {});
    else if (v && (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false))) await v.click("#fb-kept").catch(() => {});
}, 150000);
// (What the page's console and the browser say against it, from here on: an error, a refused load, a broken rule of the site's policy.)
const problems = [];
// (WEBKIT, A PICTURE: the tool puts a style element of its own in each frame before it takes one, and the site's policy
// refuses it there, in words on that frame's console (seen on a bare page with the same policy, one for each picture).
// Heard only while a picture is taken, and counted apart: it is the tool's and not the page's.)
let picturing = 0, toolsOwn = 0;
const picture = async (file) => { picturing += 1; try { await home.screenshot({ path: file }); await home.waitForTimeout(ENGINE === "webkit" ? 300 : 0); } finally { picturing -= 1; } };
home.on("console", (m) => { if (ENGINE === "webkit" && picturing && m.type() === "error" && /^Refused to apply a stylesheet/.test(m.text())) toolsOwn += 1; else if (m.type() === "error" && /psi\./.test(m.location()?.url ?? "")) problems.push(`console: ${m.text().slice(0, 300)}`); else if (/Content Security Policy/i.test(m.text()) && /psi\./.test(`${m.location()?.url} ${m.text()}`)) problems.push(`policy: ${m.text().slice(0, 300)}`); });
home.on("pageerror", (e) => problems.push(`pageerror: ${e.message.slice(0, 300)}`));
// (Each time a frame of psi's under Home goes to an address, and what the dock says over the app's place: a page the dock has covered takes no press.)
const moves = [];
home.on("framenavigated", (f) => { if (hostOf(f) === `psi.${root}`) moves.push(`${new Date().toISOString().slice(11, 23)} ${f.url().replace(`https://psi.${root}`, "")}`); });
const dockSays = () => home.evaluate(() => ({ covered: document.getElementById("cover")?.hidden === false, note: document.getElementById("note")?.hidden ? "" : (document.getElementById("note")?.innerText ?? "") }));
const uncovered = async (when) => { const dock = await dockSays(); if (!dock.covered) return; say(`WALK STOPPED: ${when}, Home has its cover over psi's page and says "${words(dock.note)}"; psi's frame went to: ${moves.join(" | ")}`); if (shots) await home.screenshot({ path: path.join(shots, "covered.png") }).catch(() => {}); await stop(1); };
say(`1. ${NAME} signed up in the browser (${ENGINE} ${VW}x${VH}); prompts so far: ${prompts().join(", ")}`);

// 2. the terminal, a home of its own
const clHome = fs.mkdtempSync("/tmp/psw-");
// (Never the home of whoever runs the walk, nor anything in it: not ~/.clpsi.)
if (fs.realpathSync(clHome).startsWith(fs.realpathSync(os.homedir()) + path.sep) || path.basename(clHome) === ".clpsi") { say(`WALK STOPPED: the terminal's home ${clHome} is under ${os.homedir()}`); await stop(1); }
const env = { PATH: process.env.PATH, HOME: clHome, CLPSI_HOME: clHome, CLPSI_NO_BROWSER: "1", CLPSI_PASSPHRASE_STORE: "file", CLPSI_LOG: path.join(clHome, "dev.log"), CLPSI_SIGNIN_LINK_FILE: path.join(clHome, "link.txt") };
const node = ["-a", `https://${root}`, "--ca", ca];
const CLPSI = process.env.CLPSI;
const clpsi = (args, input) => new Promise((resolve) => { const child = execFile(CLPSI, [...node, ...args], { env, timeout: 200000 }, (error, out, err) => resolve({ code: error ? (error.code ?? 1) : 0, out: String(out), err: String(err) })); child.stdin.end(input ?? ""); });
let signIn, watching;
process.on("exit", () => { signIn?.child.kill(); watching?.kill(); for (const which of ["broker", "vault"]) try { execFileSync(CLPSI, [...node, which, "stop"], { env, timeout: 15000, stdio: "ignore" }); } catch {} });
const password = `walk ${Math.random().toString(36).slice(2)} ${Math.random().toString(36).slice(2)}`;
const unlock = () => clpsi(["vault", "unlock", "--password-stdin"], password + "\n");
const set = await unlock();
const locked = await clpsi(["vault", "lock"]);
say(`2. the terminal's home: ${clHome}; vault: password chosen (exit ${set.code}), locked (exit ${locked.code})`);
const keys = `until:Create_an_account Enter until:Sign_in_with_your_browser Enter until:Which_account text:${NAME} Enter until:Type_it_there dump until:taken_in dump`;
const child = spawn(CLPSI, [...node, "open", "--headless", "--size", "120x34", "--keys", keys], { env, stdio: ["ignore", "pipe", "pipe"] });
signIn = { child, out: "", err: "", done: new Promise((resolve) => child.on("exit", (code) => resolve(code))) };
child.stdout.on("data", (d) => (signIn.out += d));
child.stderr.on("data", (d) => (signIn.err += d));
await until("the terminal's sign-in screen", async () => signIn.out.includes("----\n") && fs.existsSync(env.CLPSI_SIGNIN_LINK_FILE) && fs.readFileSync(env.CLPSI_SIGNIN_LINK_FILE, "utf8").split("\n").length >= 2);
const [link, code] = fs.readFileSync(env.CLPSI_SIGNIN_LINK_FILE, "utf8").split("\n");
const cl = await context.newPage();
await cl.goto(link);
await cl.waitForSelector("#view-start:not([hidden]) #cl-name", { timeout: T });
await cl.fill("#cl-name", NAME);
await cl.fill("#cl-code", code);
await cl.waitForSelector("#cl-approve:not([disabled])", { timeout: T });
await cl.click("#cl-approve");
const vaultSaid = await until("the Vault's page to finish", async () => {
    const s = words(await cl.locator("main").innerText().catch(() => ""));
    if (/signed in as|not signed in/i.test(s)) return s;
    if (await cl.locator("#act:not([hidden])").isVisible().catch(() => false)) await cl.click("#act").catch(() => {});
}, 90000);
await Promise.race([signIn.done, new Promise((r) => setTimeout(() => r("still running"), 100000))]);
await unlock();
const chosen = await clpsi(["open", "--headless", "--size", "120x34", "--keys", "until:Create_an_account Enter until:its_key_is_in_this_terminal Down Enter wait:6000 dump"]);
const who = await clpsi(["whoami"]);
say(`   the Vault's page: "${vaultSaid.slice(0, 120)}"; whoami: "${words(who.out + who.err)}"`);
if (!words(who.out).includes(`${NAME} on`)) { say("WALK STOPPED: the terminal is not signed in as the account. The screen: " + words(chosen.out + chosen.err).slice(-700)); await stop(1); }
await cl.close();

// 3. what the account has to pay with (the Wallet's own terminal view: the row of psi, "Yours" first)
const PAGE_PAYS = 25, TERM_PAYS = 5;
const num = (s) => Number(String(s).replaceAll(",", ""));
const wallet = await clpsi(["open", "tokens", "--headless", "--size", "130x30", "--keys", "until:Balances wait:3000 dump"]);
const psiRow = words(wallet.out.split("----\n")[0].split("\n").find((l) => /^\s*psi\s/.test(l)) ?? "");
const has = num(psiRow.split(" ")[1] ?? "0");
say(`3. the Wallet's terminal view for ${NAME}: "${psiRow || "no row of psi"}" (Yours, Held for you, Held by you)`);
if (!(has >= PAGE_PAYS + TERM_PAYS)) { say(`WALK STOPPED: the account has ${has} psi of its own and the walk pays in ${PAGE_PAYS + TERM_PAYS}: this network gives a new account too little`); await stop(1); }

// 4. psi's page in Home: a link to it, the store's page of psi, "Add app"
const psiFrame = () => home.frames().find((f) => { try { const u = new URL(f.url()); return u.host === `psi.${root}` && u.pathname === "/"; } catch { return false; } });
await home.bringToFront();
await home.goto(`${HOME}/@psi/`);
const added = await until("psi's page in Home's frame, or the store's page of psi", async () => {
    if (psiFrame()) return "Home opened the page at once";
    const store = home.frames().find((f) => hostOf(f) === `appstore.${root}`);
    if (store && (await store.locator("button:has-text('Add app')").isVisible().catch(() => false))) {
        const card = words(await store.locator("main, body").first().innerText()).slice(0, 110);
        if (shots) await picture(path.join(shots, "store.png"));
        await store.locator("button:has-text('Add app')").click();
        return `the store's page of psi ("${card}"), "Add app" pressed`;
    }
});
// (After "Add app" Home opens the place the link named by itself; where it has not in a while, the link is followed again.)
for (const end = Date.now() + 15000; !psiFrame() && Date.now() < end; ) await home.waitForTimeout(250);
const byItself = !!psiFrame();
if (!byItself) await home.goto(`${HOME}/@psi/`);
// (Home opens the page anew for step 11: the later steps look at that frame.)
let view = await until("psi's page in Home's frame", async () => psiFrame());
const rows = view.locator(".markets tbody tr:not(.panel-row)");
await until("the page, drawn for the account", async () => (await rows.count()) === 7 && (await view.locator("#who").textContent()) === `@${NAME}`);
const inDock = await view.evaluate(() => ({ dock: document.documentElement.dataset.dock ?? null, chrome: [...document.querySelectorAll("[data-dock-hide]")].map((e) => getComputedStyle(e).display) }));
// (What the page shows of the first pool, and when: it looks only.)
await view.evaluate(() => {
    window.__probeMark = `${Date.now()}`;
    window.__probeLog = [];
    const text = (label) => document.querySelector(`.markets tbody tr td[data-label="${label}"]`)?.firstChild?.textContent ?? "";
    const note = () => { const now = { at: Date.now(), paid: text("In the pool"), yours: text("Yours"), said: document.getElementById("said").hidden ? "" : document.getElementById("said").textContent, pending: !!document.getElementById("pending") }; const last = window.__probeLog.at(-1); if (!last || last.paid !== now.paid || last.yours !== now.yours || last.said !== now.said || last.pending !== now.pending) window.__probeLog.push(now); };
    new MutationObserver(note).observe(document.querySelector("main"), { subtree: true, childList: true, attributes: true, characterData: true });
    note();
});
// (The moon beside the countdown: how wide its dark part's inner edge is drawn, and what the clock's own moon would be.
// The sky's phase, 0 at a full moon: of the clock alone. A full moon was at 2026-12-24 01:28 UTC; a month of the moon's
// is 2,551,443 s.)
const moonOf = () => view.evaluate(() => {
    const d = document.querySelector(".moon .moon-dark")?.getAttribute("d") ?? "";
    const turns = (Date.now() / 1000 - 1798075680) / 2551443, f = turns - Math.floor(turns);
    return { rx: Number(/A([\d.]+),15 0 0,[01] 0,-15Z$/.exec(d)?.[1] ?? NaN), sky: Math.abs(Math.cos(2 * Math.PI * Math.min(f, 1 - f))) * 15, phase: f, waxing: !!document.querySelector(".moon .moon-dark")?.getAttribute("transform"), note: [...document.querySelectorAll("#test-calendar .badge, #test-calendar .words")].map((part) => part.textContent.trim()).join(": ") };
});
const moonFirst = await moonOf();
// (What the page says the first pool has for sale. It is read beside the terminal view's figure, just before and just
// after the terminal's dump: what a pool did not sell is for sale in the next, so the figure moves at a closing.)
const forSaleOnPage = async () => words(await view.evaluate(() => document.querySelector('.markets tbody tr td[data-label="For sale"]')?.firstChild?.textContent ?? ""));
const pageShows = () => view.evaluate(() => ({ mark: window.__probeMark, log: window.__probeLog, now: window.__probeLog.at(-1), standing: document.getElementById("standing").textContent, closes: Number(document.querySelector(".hero [data-left]")?.dataset.left ?? 0), closing: document.querySelector(".hero .eyebrow")?.firstChild?.textContent ?? "" }));
const shot = async (name) => { if (shots) await picture(path.join(shots, `${name}-${VW}.png`)); };
await shot("auctions");
say(`4. THE PAGE in Home (${added}; ${byItself ? "Home then opened psi by itself" : "the link followed again"}): seven pools for @${NAME}; in the dock: ${inDock.dock === "1" ? "yes" : "NO"}, its own top bar ${inDock.chrome.every((d) => d === "none") ? "hidden" : `SHOWN (${inDock.chrome})`}; its standing line: "${(await pageShows()).standing}"`);

// 5. every section
// (How much wider than the window the page is, or a table than the box it is moved along in: neither is wanted.)
const wide = () => view.evaluate(() => ({ over: Math.max(document.documentElement.scrollWidth - document.documentElement.clientWidth, ...[...document.querySelectorAll(".scroll")].map((box) => box.scrollWidth - box.clientWidth)), width: document.documentElement.clientWidth }));
// (A section, gone to as a person does: its tab, or the foot's link; then waited for until it is drawn and nothing in it is still "…".)
const HAS = { history: "h1:has-text('History')", supply: "h1:has-text('Supply')", budget: "h1:has-text('Budget')", terms: "#terms-psi", how: "#how-auctions", yours: "h1:has-text('Yours')", auctions: ".markets" };
const go = async (id) => {
    if (id === "how") await view.locator('#foot a[href="#how"]').click(); else await view.locator(`#tabs a[href="#${id}"]`).click();
    await until(`the section ${id}`, async () => (await view.locator(`#view ${HAS[id]}`).count()) > 0 && !(await view.locator("#view .empty").filter({ hasText: /^…$/ }).count()), 20000);
};
const sections = async (label) => {
    const out = [];
    for (const id of ["history", "supply", "budget", "terms", "how", "yours", "auctions"]) {
        await go(id);
        const w = await wide();
        const notice = words(await view.locator("#view .notice").allInnerTexts().then((a) => a.join(" / ")));
        await shot(`${label}${id}`);
        // (What falls due is drawn lower in Supply than a window shows: its picture is taken by itself.)
        if (id === "supply" && label && (await view.locator("#due-chart").count())) {
            await view.locator("#due-chart").scrollIntoViewIfNeeded();
            await shot(`${label}supply-due`);
        }
        out.push({ id, over: w.over, width: w.width, notice, head: words(await view.locator("#view h1, #view h2").first().innerText().catch(() => "")) });
    }
    return out;
};
const first = await sections("");
await uncovered("after every section was opened");
await go("history");
// (What a bond of the term picked cost, closing by closing: a point for each closing of the table at which that term
// sold; and the newest place along the line says what the table's newest row says of that term.)
const priced = await view.evaluate(() => {
    const chart = document.querySelector("#prices .chart");
    if (!chart) return { none: document.querySelector("#view .empty")?.textContent.trim() ?? "no chart" };
    const term = document.querySelector(".chips button[aria-pressed=true]")?.textContent.trim() ?? "";
    const table = document.querySelector("#view table.rtable");
    const column = [...table.querySelectorAll("thead th")].findIndex((th) => th.textContent.trim() === term);
    const cells = [...table.querySelectorAll("tbody tr")].map((row) => row.children[column]?.firstChild?.textContent.trim() ?? "?");
    return { term, points: chart.querySelectorAll("circle.dot.main").length, sold: cells.filter((c) => /^<?[\d,.]+$/.test(c)).length, newest: cells[0], closings: cells.length };
});
if (!priced.none) {
    await view.locator("#prices .chart").focus();
    priced.says = words(await view.locator("#prices .tip .tip-row").first().innerText().catch(() => ""));
    priced.at = words(await view.locator("#prices .tip .tip-head").innerText().catch(() => ""));
    await shot("history-chart");
    await view.locator("#prices .chart").blur();
}
await go("supply");
const reservesPage = words(await view.locator(".tile").filter({ hasText: "Reserves" }).first().locator(".tile-value").innerText());
// (Where every psi is: the ring's slices, and its table, a row a part and the last the whole.)
const ring = await view.evaluate(() => ({ slices: [...document.querySelectorAll("#ring svg .slice")].map((s) => s.getAttribute("class").replace("slice ", "")), rows: [...document.querySelectorAll("#ring tbody tr")].map((r) => [...r.children].map((c) => c.textContent.trim())), said: document.getElementById("ring")?.textContent.trim().slice(0, 120) ?? "", issued: document.getElementById("issued")?.textContent ?? "" }));
const ringParts = ring.rows.slice(0, 3).map((r) => r[1]), ringWhole = ring.rows[3]?.[1] ?? "?";
const units = (s) => BigInt(String(s).replace(/[,.]/g, "") || "0");
// (What falls due: the tiles' figures, the closings listed, the columns drawn, and what the first column says.)
const owedPage = words(await view.locator(".tile").filter({ hasText: "Owed on bonds" }).first().locator(".tile-value").innerText());
const due = await view.evaluate(() => {
    const tile = (label) => [...document.querySelectorAll("#due .tile")].find((t) => t.querySelector(".tile-label")?.textContent.trim() === label);
    const value = (label) => tile(label)?.querySelector(".tile-value")?.textContent.trim().replace(/ psi$/, "") ?? "";
    return {
        matured: value("Matured, not redeemed"), coming: value("Still to mature"), next: value("Next"),
        closings: Number(/at (\d+) closing/.exec(tile("Still to mature")?.textContent ?? "")?.[1] ?? 0),
        rows: [...document.querySelectorAll("#due-table tbody tr")].map((r) => [r.children[0]?.firstChild?.textContent.trim() ?? "", ...[...r.children].slice(1).map((c) => c.textContent.trim())]),
        columns: [...document.querySelectorAll("#due-chart path.bar")].filter((b) => b.getAttribute("d")).length,
        said: document.getElementById("due")?.textContent.trim().slice(0, 120) ?? "",
    };
});
if (due.columns) {
    await view.locator("#due-chart").scrollIntoViewIfNeeded();
    await view.locator("#due-chart .chart").focus();
    due.says = words(await view.locator("#due-chart .tip .tip-row").first().innerText().catch(() => ""));
    due.at = words(await view.locator("#due-chart .tip .tip-head").innerText().catch(() => ""));
    await shot("supply-due");
    await view.locator("#due-chart .chart").blur();
}
await go("auctions");
await unlock();
const forSaleBefore = await forSaleOnPage();
const termA = await clpsi(["open", "psi", "--headless", "--size", "130x44", "--keys", "until:Bond_pools until:Reserves wait:2500 dump"]);
const forSaleAfter = await forSaleOnPage();
const reservesTerm = words(termA.out.split("----\n")[0]).match(/Reserves ([\d,.]+)/)?.[1] ?? "?";
const supplyTerm = words(termA.out.split("----\n")[0]).match(/Liquid ([\d,.]+) \S+ in bonds ([\d,.]+) \S+ retired ([\d,.]+) /)?.slice(1) ?? [];
// (Its line of what falls due: what has matured, the next closing's, and all that is to come; a part that is nothing is not said.)
// (The terminal view's line of what falls due, out of one dump of its screen.)
const fallsDueOf = (dump) => words(dump).match(/Falls due: (.*?)(?= Liquid | Where every psi is|$)/)?.[1] ?? "";
const comingOf = (line) => /to come in all ([\d,.]+)/.exec(line)?.[1] ?? "0.0000";
const dueLine = fallsDueOf(termA.out.split("----\n")[0]);
const dueTerm = { matured: /matured ([\d,.]+)/.exec(dueLine)?.[1] ?? "0.0000", next: /next \S+ \S+ UTC ([\d,.]+)/.exec(dueLine)?.[1] ?? "", coming: /to come in all ([\d,.]+)/.exec(dueLine)?.[1] ?? "0.0000" };
// (What the terminal view says the first pool has for sale: the first figure of its row.)
const moonRowA = termA.out.split("----\n")[0].split("\n").find((l) => /\b1 moon\b/.test(l)) ?? "";
const forSaleTerm = words(moonRowA).split("moon ")[1]?.split(" ")[0] ?? "?";
const forSalePage = forSaleAfter === forSaleTerm ? forSaleAfter : forSaleBefore;
// (What the terminal view says of the calendar on the line of the closing: nothing on a network that closes at each
// full moon, "Test calendar: a closing every ..." on a chain started with a calendar of its own.)
const calendarTerm = /Test calendar: a closing every .*$/.exec(words(termA.out.split("----\n")[0].split("\n").find((l) => /Bond pools/.test(l)) ?? ""))?.[0] ?? "";
say(`4b. the first pool has for sale: the page "${forSalePage}", the terminal view "${forSaleTerm}"; the moon: drawn ${moonFirst.rx} (the sky's ${moonFirst.sky.toFixed(2)}, phase ${moonFirst.phase.toFixed(3)}, ${moonFirst.waxing ? "waxing" : "waning"}); the calendar: the page "${moonFirst.note || "the moon's"}", the terminal view "${calendarTerm || "the moon's"}"`);

// 5b. Terms: the two documents, and psi accepted at their foot
await go("terms");
const termsShown = await view.evaluate(() => ({ titles: [...document.querySelectorAll("#view article h2")].map((h) => h.textContent.trim()), parts: document.querySelectorAll("#view article h3").length, marks: /\*\*|^#|\{name\}|\{date\}/m.test(document.getElementById("view").innerText), accepted: !!document.getElementById("accepted") }));
await shot("terms");
const acceptButton = view.locator("#terms-accept button.primary");
const accepting = { pressed: false, asked: "", said: "" };
if (await acceptButton.count()) {
    await acceptButton.scrollIntoViewIfNeeded();
    accepting.words = words(await acceptButton.innerText());
    await acceptButton.click();
    accepting.pressed = true;
    // (The Wallet asks once for a token, in its own page; where the account accepted psi before, nobody is asked.)
    const end = await until("the Wallet's question, or the page's word", async () => {
        const f = home.frames().find((x) => x.parentFrame() === home.mainFrame() && hostOf(x) === `tokens.${root}` && x.url().includes("/approve.html"));
        if (f && (await f.locator("#decide:not([hidden]) #approve").isVisible().catch(() => false))) return { f };
        const said = await view.evaluate(() => (document.getElementById("said").hidden ? "" : document.getElementById("said").textContent));
        return said ? { said } : undefined;
    }, 60000);
    if (end.f) {
        accepting.asked = `${words(await end.f.locator("#asker").innerText())} ${words(await end.f.locator("#asks").innerText())}`;
        await shot("accept-asked");
        await end.f.locator("#approve").click();
    }
    accepting.said = await until("the page's word on the acceptance", async () => view.evaluate(() => (document.getElementById("said").hidden ? "" : document.getElementById("said").textContent)), 90000);
    await until('"Accepted" at the foot of the terms', async () => (await view.locator("#accepted").count()) > 0, 30000).catch(() => {});
}
const acceptedShown = words(await view.locator("#accepted").innerText().catch(() => ""));
await shot("terms-accepted");
say(`5b. Terms: ${termsShown.titles.join(" / ")} (${termsShown.parts} numbered parts; marks of the source left: ${termsShown.marks ? "YES" : "none"}); ${accepting.pressed ? `"${accepting.words}" pressed; ${accepting.asked ? `the Wallet asked: "${accepting.asked.slice(0, 160)}"` : "the Wallet asked nothing"}; the page said "${accepting.said}"` : termsShown.accepted ? "already shown as accepted" : "NO press offered"}; at the foot: "${acceptedShown}"`);
await uncovered("after psi was accepted");
await go("auctions");

say(`5. sections: ${first.map((s) => `${s.id} "${s.head}" (${s.over > 0 ? `${s.over}px WIDER than` : "within"} ${s.width}px${s.notice ? `; says: ${s.notice}` : ""})`).join("; ")}`);
say(`   reserves: the page "${reservesPage}", the terminal view "${reservesTerm}"`);
say(`   history: ${priced.none ? `no chart ("${priced.none}")` : `the chart is about ${priced.term}: ${priced.points} points, the table has that term sold at ${priced.sold} of ${priced.closings} closings; its newest place (${priced.at}) says "${priced.says}", the table's newest row "${priced.newest}"`}`);
say(`   falls due: the page ${due.columns ? `${due.matured} matured, ${due.coming} to come at ${due.closings} closings (${due.columns} columns, ${due.rows.length} listed), next ${due.next}; its first column (${due.at}) says "${due.says}"` : `"${due.said}"`}; owed ${owedPage}; the terminal view "${dueLine}"`);
say(`   supply: the page's ring ${ring.slices.join(", ") || `none ("${ring.said}")`}; ${ring.rows.map((r) => r.join(" ")).join("; ")}; ${ring.issued}; the terminal view ${supplyTerm.join(" / ") || "says none"}`);

// (A closing that is about to pass would move the pools under the walk: wait for the next one.)
const closesIn = async () => (await pageShows()).closes - Date.now() / 1000;
if ((await closesIn()) < 150) { say(`   (the closing is ${Math.round(await closesIn())} s away: waiting for the next one)`); const was = (await pageShows()).closing; await until("the next closing", async () => (await pageShows()).closing !== was, 400000, 1000); }

// 6. the page to the terminal
const fix = (n) => n.toLocaleString("en-US", { minimumFractionDigits: 4, maximumFractionDigits: 4 });
const before = (await pageShows()).now;
const afterPage = fix(num(before.paid) + PAGE_PAYS);
const waits = Array.from({ length: 150 }, () => "wait:1000 dump").join(" ");
watching = spawn(CLPSI, [...node, "open", "psi", "--headless", "--size", "130x44", "--keys", `until:Bond_pools dump ${waits}`], { env, stdio: ["ignore", "pipe", "pipe"] });
let outC = "", firstDumpAt = 0, seenAtC = 0;
const moonRow = (dump) => dump.split("\n").find((l) => /\b1 moon\b/.test(l)) ?? "";
watching.stdout.on("data", (d) => { outC += d; if (!firstDumpAt && outC.includes("----\n")) firstDumpAt = Date.now(); if (!seenAtC && moonRow(outC.split("----\n").at(-2) ?? "").includes(afterPage)) seenAtC = Date.now(); });
await until("the terminal view, open", async () => firstDumpAt, 60000);
const comingBeforeC = comingOf(fallsDueOf(outC.split("----\n")[0]));
const promptsBefore = soft.asked.length;
await uncovered("before the press on the first pool");
await rows.nth(0).locator("button").click();
await view.locator("#pay-amount").fill(String(PAGE_PAYS));
// (Under the amount the page says what the plugin answers it would buy: looked at before the press.)
const toldC = await until("what the amount typed would buy, under it", async () => { const t = words(await view.locator(".panel .estimate").innerText()); return /^As the pool stands: ≈ /.test(t) ? t : undefined; }, 20000);
// (A price under the token's smallest unit is said "<0.0001": that is the figure then.)
const quotedC = toldC.match(/≈ ([\d,.]+) bonds at (<?[\d.]+) psi a bond/) ?? [];
await shot("typed");
const payButton = view.locator(".panel button.primary");
const payWords = words(await payButton.innerText());
const pressC = Date.now();
await payButton.click();
// (The Wallet asks, in its own page, which Home puts on top.)
const approval = await until("the Wallet's approval page in Home", async () => {
    const f = home.frames().find((x) => x.parentFrame() === home.mainFrame() && hostOf(x) === `tokens.${root}` && x.url().includes("/approve.html"));
    if (f && (await f.locator("#decide:not([hidden]) #approve").isVisible().catch(() => false))) return f;
    const now = (await pageShows()).now;
    if (now.said) { say(`WALK STOPPED: the page said "${now.said}" before the Wallet asked`); await stop(1); }
});
const asks = `${words(await approval.locator("#asker").innerText())} ${words(await approval.locator("#asks").innerText())}`;
const leftSaid = words(await approval.locator("#left").innerText().catch(() => ""));
await shot("approval");
await approval.locator("#approve").click();
const paidC = await until('"Paid in." on the page', async () => { const s = await pageShows(); if (s.now.said && s.now.said !== "Paid in.") { say(`WALK STOPPED: the page said "${s.now.said}"`); await stop(1); } return s.log.find((d) => d.said === "Paid in."); }, 90000);
const shownC = await until("the payment on the page", async () => (await pageShows()).log.find((d) => d.paid === afterPage && num(d.yours) === PAGE_PAYS), 30000);
await until("the open terminal view to show the page's payment", async () => seenAtC, 150000, 100);
// (A pool's bonds are sold at its first payment: from then on they are among what falls due. The dump that showed the
// payment is the one read, so the sale is there by the same answer or it is not there.)
const comingAfterC = comingOf(fallsDueOf(outC.split("----\n").at(-2) ?? ""));
watching.kill();
await shot("paid");
// (Nobody else paid in meanwhile on this network: what was said before the press is what the pool then shows.)
const cellC = async (label, sub) => words(await rows.nth(0).locator(`td[data-label="${label}"]${sub ? " .sub" : ""}`).innerText());
const thenC = { price: (await cellC("Price")).split(" ")[0], bonds: (await cellC("Yours", true)).match(/≈ ([\d,.]+) bonds/)?.[1] ?? "?" };
say(`6. THE PAGE: "Pay in" on the first pool, ${PAGE_PAYS} typed, under it: "${toldC}"; "${payWords}"; the Wallet's page in Home asked: "${asks.slice(0, 160)}"; and "${leftSaid}"; approved; the page showed ${afterPage} in the pool, yours ${shownC.yours}, ${shownC.at - pressC} ms after the press${shownC.pending ? ', marked "Sent. Not yet confirmed by the chain."' : ""}, and said "Paid in." ${paidC.at - pressC} ms after the press; prompts: ${prompts().slice(promptsBefore).join(", ") || "none"}`);
const felt = (ms) => (ms < 0 ? `${-ms} ms before` : `${ms} ms after`);
say(`   after it the first pool's row says ${thenC.price} psi a bond and ≈ ${thenC.bonds} bonds for the account`);
say(`   THE OPEN TERMINAL VIEW, no key sent, had it in a dump ${felt(seenAtC - paidC.at)} the page said "Paid in." (dumped once a second): ${words(moonRow(outC.split("----\n").at(-2) ?? ""))}`);
const soldC = num(before.paid) === 0 ? num(quotedC[1] ?? "0") : 0;
say(`   and in that dump what is still to fall due was ${comingAfterC} psi, ${comingBeforeC} before the press (${soldC ? `the pool's first payment: its ${fix(soldC)} bonds were sold by it` : "not the pool's first payment: no bond was sold by it"})`);

// 7. the terminal to the page
const afterTerm = fix(num(afterPage) + TERM_PAYS);
const markB = (await pageShows()).mark;
await unlock();
const startB = Date.now();
const bid = await clpsi(["open", "psi", "--headless", "--size", "130x44", "--yes", "--keys", `until:Bond_pools wait:1500 text:${TERM_PAYS} until:As_the_pool_stands dump Enter until:not_taken_back Enter until:Approve a until:Paid_in dump`]);
const endB = Date.now();
const saidB = /Paid in\./.test(bid.out);
// (The first dump: the amount typed, and under it what the plugin says it would buy. The last: after "Paid in.".)
const toldB = words(bid.out.split("----\n")[0].split("\n").find((l) => l.includes("As the pool stands")) ?? "");
const quotedB = toldB.match(/≈ ([\d,.]+) bonds at (<?[\d.]+) psi a bond/) ?? [];
// (The pool's row in the terminal: what it has for sale, what was paid in, the price.)
const thenB = words(moonRow(bid.out.split("----\n").at(-2) ?? "")).split("moon ")[1]?.split(" ")[2] ?? "?";
// (The moon again, minutes and maybe a closing later, the page never loaded again.)
const moonLater = await moonOf();
const seenB = await until("the open page to show the terminal's payment", async () => { const s = await pageShows(); return s.log.some((d) => d.paid === afterTerm && num(d.yours) === PAGE_PAYS + TERM_PAYS) ? s : undefined; }, 150000, 100);
const atB = seenB.log.find((d) => d.paid === afterTerm && num(d.yours) === PAGE_PAYS + TERM_PAYS).at;
await shot("paid-twice");
say(`7. THE TERMINAL VIEW: ${TERM_PAYS} typed on the first pool, under it: "${toldB}"; Enter, Enter, the Wallet's view approved (exit ${bid.code}; it said "Paid in.": ${saidB ? "yes" : `NO: ${words(bid.out.split("----\n").at(-2) ?? bid.out).slice(-300)} ${bid.err.slice(-300)}`})`);
say(`   THE OPEN PAGE shows ${seenB.now.paid} in the pool, yours ${seenB.now.yours}, with nothing pressed (loaded again: ${seenB.mark === markB ? "no" : "YES"}; its standing line: "${seenB.standing}"): ${atB - startB} ms after the terminal's command began (the command, which waits for "Paid in." and then writes its screen, took ${endB - startB} ms)`);

// 8. Yours
await go("yours");
const yours = await until("the payment under Yours", async () => { const t = words(await view.locator("#view").innerText()); return t.includes(fix(PAGE_PAYS + TERM_PAYS)) ? t : undefined; }, 20000);
await shot("yours-paid");
say(`8. Yours: "${yours.slice(0, 260)}"`);

// 9. Budget: what is due moves by itself
await go("budget");
const dueCell = view.locator("[data-due]").first();
let dueMoved = "no line";
if (await dueCell.count()) {
    const was = words(await dueCell.innerText());
    const t0 = Date.now();
    const next = await until("what the line is due, moved", async () => { const now = words(await dueCell.innerText()); return now !== was ? now : undefined; }, 40000, 500);
    dueMoved = `"${was}" then "${next}" after ${Math.round((Date.now() - t0) / 1000)} s, nothing pressed`;
}
say(`9. Budget, due now: ${dueMoved}`);

// 10. a phone's width
await home.setViewportSize({ width: 390, height: 844 });
await home.waitForTimeout(600);
const narrow = await sections("narrow-");
say(`10. at 390 wide: ${narrow.map((s) => `${s.id} ${s.over > 0 ? `${s.over}px WIDER than` : "within"} ${s.width}px`).join("; ")}`);

const last = await pageShows();

// 11. Home's Appearance is the page's: Dark, then Light again (the page is opened anew each time, so this is last)
await home.setViewportSize({ width: VW, height: VH });
const colours = (frame) => frame.evaluate(() => {
    const lum = (rgb) => { const [r, g, b] = (rgb.match(/[\d.]+/g) ?? []).slice(0, 3).map(Number); return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255; };
    const body = getComputedStyle(document.body), card = getComputedStyle(document.querySelector(".markets") ?? document.body);
    return { ground: lum(body.backgroundColor), ink: lum(body.color), card: lum(card.backgroundColor), said: `${body.backgroundColor} / ${body.color} / ${card.backgroundColor}` };
});
const lookIs = async (which) => {
    // (Settings are Home's own: Home is loaded for them, and psi's page opened again after.)
    await home.goto(`${HOME}/`);
    await until(`Home as ${NAME}, loaded again`, async () => (await home.evaluate(() => window.__home?.account)) === NAME);
    if (!(await home.locator("#settings").isVisible().catch(() => false))) {
        if (!(await home.locator("#panel-me.open").isVisible().catch(() => false))) await home.locator("#me").click();
        await home.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
        await home.locator('#panel-me [data-do="me-settings"]').click();
        await home.locator("#settings").waitFor({ state: "visible", timeout: T });
    }
    if (!(await home.locator(`#settings [data-do="look-${which}"]`).isVisible().catch(() => false))) await home.locator('#settings [data-settings-go="general"]').click();
    await home.locator(`#settings [data-do="look-${which}"]`).click();
    await until(`Home's appearance ${which}`, async () => (await home.evaluate(() => window.__home?.appearance)) === which);
    await home.goto(`${HOME}/@psi/`);
    const again = await until("psi's page in Home's frame, opened again", async () => { const f = psiFrame(); return f && (await f.locator(".markets tbody tr:not(.panel-row)").count()) === 7 ? f : undefined; });
    await uncovered(`with Home's appearance ${which}`);
    if (shots) await picture(path.join(shots, `${which}-${VW}.png`));
    return colours(again);
};
const dark = await lookIs("dark");
const light = await lookIs("light");
say(`11. Home's Appearance (ground / words / table): Dark, the page is ${dark.said}; Light, ${light.said}`);

// 12 to 18, ONLY WITH WALK_LATER=1: the page's other presses, beside the terminal view. They wait for a closing and
// three maturities: about forty minutes where closings are ten minutes apart and a moon is one closing, and not to be
// waited for on a network of real moons. They want the Wallet's `heldBy` to be current (PR 2658 at f096df3ee5 or
// later under this package): on an older base what is held at psi is one change behind, and step 12 stops.
const later = [];
/** Presses on the Wallet's question that did not land at first and were made again: each with its reason. */
const missedPresses = [];
/** Answers the Wallet's sheet refused in its own words ("Not declined: ..."): each is a FAIL line of the walk. */
const sheetRefused = [];
if (process.env.WALK_LATER === "1") {
    const LATER_PAYS = 10, LONG = 1000 * Number(process.env.WALK_LATER_WAIT ?? 900);
    view = await until("psi's page in Home's frame, for the later steps", async () => psiFrame());
    await until("the page, drawn for the account again", async () => (await view.locator(".markets tbody tr:not(.panel-row)").count()) === 7 && (await view.locator("#who").textContent()) === `@${NAME}`);
    const markL = await view.evaluate(() => (window.__laterMark = `${Date.now()}`));
    const saidNow = () => view.evaluate(() => { const s = document.getElementById("said"); return s && !s.hidden ? s.textContent : ""; });
    // (A press, the Wallet's question answered where it asks one (approved, or with `answer` "decline" declined), and
    // the sentence the page then says.
    // A PRESS IS MADE IN THE SHEET ONLY ONCE HOME LETS ONE THROUGH. Home takes no press for a sheet in its first
    // moment (`#ask.hold`: the sheet's frame has `pointer-events: none`) and slides the sheet's box in for the first
    // fifth of a second. A press Playwright makes in that fifth of a second is LOST: while anything above a frame is
    // transformed, Playwright does not ask whether the frame can take the pointer; it sends the press, the browser
    // gives it to Home's own page, the click is reported as made, and the sheet never hears of it. The Wallet's
    // Decline is live from the instant the question is drawn (its Approve is held back for a second), so it was the
    // first Decline of the walk, step 16, that lost its press once in a while, and the walk stopped two minutes on
    // with nothing said of why. Shown on 21 Dec 2026 with a page of Home's three styles and one button in a frame
    // (gofractally/psibase#2945). So: no press before `#ask` has lost `hold`.
    // AND AN ANSWER HAS LANDED ONLY WHEN THE SHEET NO LONGER ASKS WITH ITS BUTTON LIVE. `until` drops what a look
    // throws, and this once recorded the answer BEFORE the picture and the press, so a press that threw, or that
    // was made and not taken, was never made again. Every look that finds the question standing with its button
    // live asks what became of the press before it:
    //   - IT THREW: said at once with its reason; a miss, and the press is made again. (A press that threw and whose
    //     question is gone, or whose button is not live, at the next look did land: nothing more is said of it.)
    //   - IT WAS MADE, AND `STANDS_MS` LATER THE SHEET STILL ASKS: a miss, and the press is made again. Where the
    //     sheet says in its own words that it did not take the answer (its `#status`, marked bad), that is THE
    //     WALLET REFUSING AN ANSWER, the page's fault and not the press's: a FAIL line of the walk, with the words.
    // Every miss is kept for the NOTE at the walk's end. `MAX_PRESSES` presses on one question, and the walk stops.)
    // (WHERE THE SHEET'S ANSWER BUTTON STANDS, from the first sight of the question on: kept in the sheet's own
    // window, each change with its time, and read only when a press did not land, so that a miss says whether the
    // button moved. Home makes the sheet's frame taller in steps for about a tenth of a second after the question is
    // drawn; no button was seen to move under a press.)
    const watchButton = (f, id) => f.evaluate((id) => {
        const el = document.getElementById(id);
        if (!el || window.__stood) return;
        const t0 = performance.now();
        window.__stood = [];
        const look = () => {
            const top = Math.round(el.getBoundingClientRect().top), view = window.innerHeight, scrolled = Math.round(window.scrollY);
            const last = window.__stood[window.__stood.length - 1];
            if (!last || last.top !== top || last.view !== view || last.scrolled !== scrolled) window.__stood.push({ ms: Math.round(performance.now() - t0), top, view, scrolled });
            if (performance.now() - t0 < 20000 && window.__stood.length < 40) requestAnimationFrame(look);
        };
        look();
    }, id).catch(() => {});
    const stood = async (f) => {
        const seen = await f.evaluate(() => window.__stood ?? []).catch(() => []);
        if (seen.length < 2) return seen.length ? "; its button did not move after the question was first seen" : "";
        const moved = seen.some((x) => x.top !== seen[0].top);
        return `; ${moved ? "ITS BUTTON MOVED" : "THE SHEET WAS MADE ANOTHER HEIGHT, its button where it was,"} after the question was first seen (ms after: the button's top, the sheet's height, scrolled): ${seen.map((x) => `${x.ms}: ${x.top}, ${x.view}, ${x.scrolled}`).join(" / ")}`;
    };
    const STANDS_MS = 1500, MAX_PRESSES = 4;
    const press = async (button, sentence, what, answer = "approve") => {
        await uncovered(`before ${what}`);
        const t0 = Date.now();
        let asked = "", pressedAt = 0, threw = "", misses = 0;
        await button.click();
        await until(`"${sentence}" after ${what}`, async () => {
            const f = home.frames().find((x) => x.parentFrame() === home.mainFrame() && hostOf(x) === `tokens.${root}` && x.url().includes("/approve.html"));
            if (f && (await f.locator("#decide:not([hidden]) #approve").isVisible().catch(() => false))) {
                if (!asked) { await watchButton(f, answer); asked = `${words(await f.locator("#asker").innerText())} ${words(await f.locator("#asks").innerText())}`; await shot(`later-wallet-asks-${answer}`).catch(() => {}); }
                // (Its button live: not while the sheet holds Approve back for a moment, and not while an answer is on its way.)
                if (await f.locator(`#${answer}`).isEnabled().catch(() => false)) {
                    let why = "";
                    if (threw) why = threw;
                    else if (pressedAt && Date.now() - pressedAt >= STANDS_MS) {
                        const status = await f.locator("#status").evaluate((s) => ({ bad: s.classList.contains("bad"), text: s.textContent ?? "" })).catch(() => ({ bad: false, text: "" }));
                        const said = words(status.text).slice(0, 200);
                        why = said ? `the press was made and the sheet ${status.bad ? "refused it, saying" : "still asks, saying"} "${said}"` : "the press was made and the sheet did nothing";
                        if (said && status.bad) sheetRefused.push(`${what}, "${answer}": "${said}"`);
                    }
                    if (why) {
                        why += await stood(f);
                        misses++;
                        missedPresses.push(`${what}, "${answer}", time ${misses}: ${why}`);
                        if (misses >= MAX_PRESSES) {
                            say(`WALK STOPPED: the Wallet's "${answer}" was pressed ${misses} times ${what} and the question still stands: ${why}`);
                            if (shots) await home.screenshot({ path: path.join(shots, "stopped.png") }).catch(() => {});
                            await stop(1);
                        }
                        say(`    THE PRESS ON THE WALLET'S "${answer}" DID NOT LAND (${what}, time ${misses}): ${why}; the question still stands, pressed again`);
                        threw = "";
                        pressedAt = 0;
                    }
                    // (Not while Home holds the sheet: a press made then can go to Home's own page. See above.)
                    if (!pressedAt && !(await home.locator("#ask.hold").count().catch(() => 1))) {
                        try {
                            await f.locator(`#${answer}`).click({ timeout: 10000 });
                            pressedAt = Date.now();
                        } catch (e) {
                            threw = words(String(e?.message ?? e)).slice(0, 240) || "the press threw with no word";
                            say(`    (the press on the Wallet's "${answer}" threw, ${what}: ${threw}; looked at again)`);
                        }
                    }
                }
            }
            const s = await saidNow();
            if (s && s !== sentence) { say(`WALK STOPPED: after ${what} the page said "${s}"`); await stop(1); }
            return s === sentence;
        }, 120000);
        return { ms: Date.now() - t0, asked, misses };
    };
    // (The terminal view's screen, opened anew and read once; and what it says of psi's totals and of the account.)
    const screen = async () => { await unlock(); return (await clpsi(["open", "psi", "--headless", "--size", "130x60", "--keys", "until:Bond_pools until:Reserves wait:2500 dump"])).out.split("----\n")[0]; };
    const grab = (dump, re) => re.exec(words(dump))?.[1] ?? "";
    const termSays = (dump) => ({ reserves: grab(dump, /Reserves ([\d,.]+)/), owed: grab(dump, /owed on bonds ([\d,.]+)/), matured: /matured ([\d,.]+)/.exec(fallsDueOf(dump))?.[1] ?? "0.0000" });
    // (The Wallet's own terminal view, opened anew and read once: the account's psi ("Yours"), and what it says waits.)
    const walletView = async () => { await unlock(); const lines = (await clpsi(["open", "tokens", "--headless", "--size", "130x30", "--keys", "until:Balances wait:3000 dump"])).out.split("----\n")[0].split("\n"); return { own: num(words(lines.find((l) => /^\s*psi\s/.test(l)) ?? "").split(" ")[1] ?? "0"), waiting: words(lines.find((l) => /waiting for you/.test(l)) ?? "").split(" · ").find((part) => /waiting for you/.test(part)) ?? "", sent: words(lines.find((l) => /sent you/.test(l)) ?? "") }; };
    const tableRows = view.locator("#view table.rtable tbody tr");
    const heldPsi = async () => words(await tableRows.filter({ has: view.locator("th", { hasText: /^\s*psi\s*$/ }) }).first().locator('td[data-label="Held at psi"]').innerText().catch(() => ""));

    // 12. the closing passes: the payment's bonds are taken as a token
    await go("yours");
    const paidWords = `${fix(PAGE_PAYS + TERM_PAYS)} psi`;
    const bidRow = tableRows.filter({ hasText: paidWords }).first();
    const take = bidRow.locator("button", { hasText: "Take the bonds" });
    say(`12. Yours, before the closing: "${words(await bidRow.innerText())}"; waiting for the closing`);
    await until('"Take the bonds" on the payment\'s row, by itself', async () => take.isVisible(), LONG, 1000);
    const closedWords = words(await bidRow.innerText());
    const bought = (closedWords.match(/([\d,.]+) bonds/) ?? [])[1] ?? "?";
    await shot("later-closed");
    const took = await press(take, "The bonds are yours, as tokens held at psi.", '"Take the bonds"');
    const bondRow = tableRows.filter({ hasText: /\bb\d{6,}\b/ }).first();
    const bondWords = await until("the bond's token under Bonds", async () => words(await bondRow.innerText().catch(() => "")) || undefined, 30000);
    const bondName = (bondWords.match(/\bb\d{6,}\b/) ?? [])[0];
    const bondHeld = words(await bondRow.locator('td[data-label="Held at psi"]').innerText());
    await until("the payment's row gone from the pools", async () => (await tableRows.filter({ hasText: paidWords }).count()) === 0, 30000);
    await shot("later-taken");
    const termBond = words((await screen()).split("\n").find((l) => l.includes(bondName)) ?? "");
    say(`    closed, with nothing pressed: "${closedWords}"; "Take the bonds": the page said so ${took.ms} ms after the press${took.asked ? ` (the Wallet asked: "${took.asked.slice(0, 120)}")` : ""}; under Bonds: "${bondWords}"; the terminal view: "${termBond}"`);
    later.push([`12 the bonds taken on the page are those its row said the payment bought, a token held at psi, and the terminal view lists them (${bought} / ${bondHeld} ${bondName}; "${termBond}")`, bought !== "?" && bondHeld === bought && termBond.startsWith(`${bought} ${bondName}`)]);

    // 13. a second payment, into the first pool of the closing now open: its bonds are never taken as a token
    await go("auctions");
    const leftNow = () => view.evaluate(() => Number(document.querySelector(".hero [data-left]")?.dataset.left ?? 0));
    const closingNow = () => view.evaluate(() => document.querySelector(".hero .eyebrow")?.firstChild?.textContent ?? "");
    if ((await leftNow()) < 120) { const was = await closingNow(); await until("the next closing", async () => (await closingNow()) !== was, 400000, 1000); }
    await view.locator(".markets tbody tr:not(.panel-row)").nth(0).locator("button").click();
    await view.locator("#pay-amount").fill(String(LATER_PAYS));
    await until("what the second amount would buy, under it", async () => /^As the pool stands: ≈ /.test(words(await view.locator(".panel .estimate").innerText())), 20000);
    const paid2 = await press(view.locator(".panel button.primary"), "Paid in.", "the second payment");
    say(`13. ${LATER_PAYS} psi paid into the first pool of the closing now open (${words(await closingNow())}): "Paid in." ${paid2.ms} ms after the press${paid2.asked ? "; the Wallet asked" : ""}`);
    // (A payment into the first pool of whatever closing is open, and "Paid in.": the third is made the same way.)
    const payFirstPool = async (amount, what) => {
        await go("auctions");
        if ((await leftNow()) < 120) { const was = await closingNow(); await until("the next closing", async () => (await closingNow()) !== was, 400000, 1000); }
        await view.locator(".markets tbody tr:not(.panel-row)").nth(0).locator("button").click();
        await view.locator("#pay-amount").fill(String(amount));
        await until(`what ${what} would buy, under it`, async () => /^As the pool stands: ≈ /.test(words(await view.locator(".panel .estimate").innerText())), 20000);
        return press(view.locator(".panel button.primary"), "Paid in.", what);
    };

    // 14. a budget line paid by whoever asks
    await go("budget");
    const lineDue = () => view.locator("[data-due]").first().innerText().then(words);
    const beforeLine = termSays(await screen());
    const dueShown = await lineDue();
    const paidLine = await press(view.locator("#view button", { hasText: "Pay it" }).first(), "The line was paid what it was due.", '"Pay it"');
    const dueAfter = await until("what the line is due, less than it was", async () => { const now = await lineDue(); return num(now) < num(dueShown) ? now : undefined; }, 30000, 300);
    const afterLine = termSays(await screen());
    const fell = num(beforeLine.reserves) - num(afterLine.reserves);
    say(`14. Budget, "Pay it": due "${dueShown}" before, "${dueAfter}" after; the page said so ${paidLine.ms} ms after the press; the terminal view's reserves ${beforeLine.reserves} then ${afterLine.reserves} (${fix(fell)} less)`);
    later.push([`14 a line paid on the page is due less after, and the reserves fell by what it was due and no more than a minute's worth over (${dueShown} due; ${fix(fell)} less)`, num(dueAfter) < num(dueShown) && fell >= num(dueShown) - 0.0001 && fell <= num(dueShown) + 60]);

    // (THE WALLET'S PLUGIN, CALLED FROM THE TERMINAL as the account: its psi (its own balance, what is held for it, and
    // what its Wallet does with psi another account sends: "ask", "accept" or "reject"), and the transfers of psi that
    // wait for it. And a look that is given up after a while, where the walk goes on to say what it did not see.)
    const walletCall = async (method, args) => {
        await unlock();
        const r = await clpsi(["call", "tokens", method, JSON.stringify(args), "--yes"]);
        let said;
        try { said = JSON.parse(r.out.split("\n").find((line) => line.startsWith("{")) ?? ""); } catch {}
        return { code: r.code, said, text: words(`${r.out} ${r.err}`) };
    };
    const walletPsi = async () => {
        const row = (await walletCall("balances", { page: { first: 50 } })).said?.edges?.map((edge) => edge.node).find((node) => node.token?.name === "psi");
        if (!row) { say("WALK STOPPED: the Wallet's plugin said no row of psi for the account"); await stop(1); }
        return { token: row.token.id, own: num(row.amount), heldFor: num(row.held_for_me), state: row.state };
    };
    const waitsFromPsi = async () => ((await walletCall("waiting_rows", { page: { first: 50 }, from_now_on: false })).said?.edges ?? []).map((edge) => edge.node.transfer).filter((t) => t.incoming && t.token === "psi" && t.creditor === "psi").map((t) => num(t.amount));
    const within = async (fn, ms, every = 500) => { for (const end = Date.now() + ms; ; ) { const got = await fn().catch(() => undefined); if (got || Date.now() > end) return got; await new Promise((r) => setTimeout(r, every)); } };
    const same = (a, b) => Math.abs(a - b) < 1e-6;
    const sum = (list) => list.reduce((all, x) => all + x, 0);
    const REDEEMED = "Redeemed. The psi is in your balance, or held at psi if you said no.";

    // 15. the bond matures: its tokens are redeemed, the terminal view open beside with no key sent. A new account's
    // Wallet asks before it lets in what another account sends, so psi does not send the psi to the balance by itself:
    // THE WALLET'S OWN PAGE COMES UP IN HOME AND ASKS, before anything is sent. Approved there, the redemption and the
    // account's own transfer of the psi home are ONE transaction: the psi is in its balance, nothing waits, nothing is
    // left at psi.
    await go("yours");
    const redeemBond = bondRow.locator("button", { hasText: /^Redeem for/ });
    say(`15. Yours, before the maturity: "${words(await bondRow.innerText())}"; waiting for it`);
    await until('"Redeem for ..." on the bond, by itself', async () => redeemBond.isVisible(), LONG, 1000);
    const redeemWords = words(await redeemBond.innerText());
    const wallet15 = await walletPsi();
    const waited15 = await waitsFromPsi();
    await unlock();
    watching = spawn(CLPSI, [...node, "open", "psi", "--headless", "--size", "130x60", "--keys", `until:Bond_pools until:Reserves dump ${waits}`], { env, stdio: ["ignore", "pipe", "pipe"] });
    let outR = "";
    watching.stdout.on("data", (d) => { outR += d; });
    await until("the terminal view, open beside the page", async () => outR.split("----\n").length > 4, 60000);
    const beforeR = termSays(outR.split("----\n").at(-2));
    const heldBefore = num((await heldPsi()) || "0");
    const redeemed = await press(redeemBond, REDEEMED, `"${redeemWords}"`);
    await until("the bond gone from Bonds", async () => (await tableRows.filter({ hasText: bondName }).count()) === 0, 30000);
    const wantOwed = fix(num(beforeR.owed) - num(bought));
    const afterR = await until("the open terminal view to show the redemption", async () => { const now = termSays(outR.split("----\n").at(-2) ?? ""); return now.owed === wantOwed ? now : undefined; }, 60000, 200);
    watching.kill();
    // (The Wallet's figures come a moment after psi's own events: looked for a while, then said as they are.)
    const walletYes = (await within(async () => { const now = await walletPsi(); return same(now.own, wallet15.own + num(bought)) ? now : undefined; }, 20000)) ?? (await walletPsi());
    const waits15 = await waitsFromPsi();
    const viewYes = await walletView();
    const heldAfter = num((await heldPsi()) || "0");
    await shot("later-redeemed");
    say(`    "${redeemWords}": THE WALLET'S PAGE IN HOME ASKED: "${redeemed.asked.slice(0, 200) || "NOTHING"}"; approved; the page said "${REDEEMED}" ${redeemed.ms} ms after the press; held at psi: ${fix(heldBefore)} psi then ${fix(heldAfter)}; THE OPEN TERMINAL VIEW, no key sent: owed on bonds ${beforeR.owed} then ${afterR.owed}, matured and not redeemed ${beforeR.matured} then ${afterR.matured}, reserves ${beforeR.reserves} then ${afterR.reserves}`);
    say(`    THE WALLET (its plugin, called from the terminal): psi sent by another "${wallet15.state}"; the account's own ${fix(wallet15.own)} psi then ${fix(walletYes.own)}; waiting, sent by psi: ${waits15.length ? waits15.map(fix).join(" + ") : "nothing"} (before the press: ${waited15.length ? waited15.map(fix).join(" + ") : "nothing"}); held for the account ${fix(wallet15.heldFor)} then ${fix(walletYes.heldFor)}; ITS TERMINAL VIEW: Yours ${fix(viewYes.own)} psi, "${viewYes.waiting}"`);
    later.push([`15 a matured bond's tokens are redeemed on the page for one psi each (${bought} bonds: "${redeemWords}")`, redeemWords === `Redeem for ${bought} psi`]);
    later.push([`15 the open terminal view followed the redemption, no key sent: owed, matured and reserves each less by it (${afterR.owed} / ${afterR.matured} / ${afterR.reserves})`, afterR.matured === fix(num(beforeR.matured) - num(bought)) && afterR.reserves === fix(num(beforeR.reserves) - num(bought))]);
    later.push([`15 where the Wallet asks first ("${wallet15.state}") its own page asked before anything was sent, naming psi and the psi redeemed ("${redeemed.asked.slice(0, 120)}")`, wallet15.state === "ask" && /psi/.test(redeemed.asked) && redeemed.asked.replaceAll(",", "").includes(bought.replaceAll(",", ""))]);
    later.push([`15 approved there, the psi is the account's own in the one press: its balance rose by the bonds redeemed, nothing waits and nothing is left at psi (${fix(wallet15.own)} + ${bought} = ${fix(walletYes.own)}; waiting ${fix(sum(waits15))}; at psi ${fix(heldBefore)} then ${fix(heldAfter)})`, same(walletYes.own, wallet15.own + num(bought)) && waited15.length === 0 && waits15.length === 0 && heldAfter === heldBefore]);

    // (A third payment, into the first pool of the closing now open: redeemed in step 18.)
    const THIRD_PAYS = LATER_PAYS + 1;
    const paid3 = await payFirstPool(THIRD_PAYS, "the third payment");
    say(`    ${THIRD_PAYS} psi paid into the first pool of the closing now open (${words(await closingNow())}), for step 18: "Paid in." ${paid3.ms} ms after the press`);

    // 16. the second payment's pool matures: redeemed straight from the pool, AND THE WALLET'S QUESTION DECLINED. The
    // bond is redeemed all the same: its psi is held at psi, nothing reached the balance, nothing waits.
    await go("yours");
    const rowPaying = (amount) => tableRows.filter({ hasText: `${fix(amount)} psi` }).filter({ hasText: "moon" }).first();
    const bid2 = rowPaying(LATER_PAYS);
    const redeemPool = bid2.locator("button", { hasText: /^Redeem for/ });
    say(`16. Yours, before the second pool's maturity: "${words(await bid2.innerText())}"; waiting for it`);
    await until('"Redeem for ..." on the second payment\'s row, by itself', async () => redeemPool.isVisible(), LONG, 1000);
    const bought2 = (words(await bid2.innerText()).match(/([\d,.]+) bonds/) ?? [])[1] ?? "?";
    const wallet16 = await walletPsi();
    const held16 = num((await heldPsi()) || "0");
    const redeemed2 = await press(redeemPool, REDEEMED, "the pool's \"Redeem for ...\"", "decline");
    await until("the second payment's row gone from the pools", async () => (await rowPaying(LATER_PAYS).count()) === 0, 30000);
    const held16After = (await within(async () => { const now = num((await heldPsi()) || "0"); return same(now, held16 + num(bought2)) ? now : undefined; }, 20000)) ?? num((await heldPsi()) || "0");
    const walletNo = await walletPsi();
    const waits16 = await waitsFromPsi();
    await shot("later-redeemed-declined");
    const noToken = (await tableRows.filter({ hasText: /\bb\d{6,}\b/ }).count()) === 0;
    say(`    redeemed from the pool, its bonds never taken as a token; THE WALLET'S PAGE ASKED: "${redeemed2.asked.slice(0, 200) || "NOTHING"}"; DECLINED; the page said "${REDEEMED}" ${redeemed2.ms} ms after the press; held at psi: ${fix(held16)} psi then ${fix(held16After)}; the account's own ${fix(wallet16.own)} psi then ${fix(walletNo.own)}; waiting, sent by psi: ${waits16.length ? waits16.map(fix).join(" + ") : "nothing"}; a bond's token under Bonds: ${noToken ? "none" : "ONE"}`);
    later.push([`16 a matured pool's bonds never taken as a token are redeemed straight from it, and no token of the bond is made (${bought2} bonds)`, bought2 !== "?" && noToken]);
    later.push([`16 declined in the Wallet, the bond is redeemed all the same and its psi is held at psi: the figure at psi rose by it, the balance did not, nothing waits (at psi ${fix(held16)} + ${bought2} = ${fix(held16After)}; own ${fix(wallet16.own)} then ${fix(walletNo.own)}; waiting ${fix(sum(waits16))})`, bought2 !== "?" && !!redeemed2.asked && same(held16After, held16 + num(bought2)) && same(walletNo.own, wallet16.own) && waits16.length === 0]);
    // What is held at psi is taken out when the account likes: "Take out", the Wallet's question approved.
    const heldRow = tableRows.filter({ has: view.locator("th", { hasText: /^\s*psi\s*$/ }) }).first();
    const tookOut = await press(heldRow.locator("button", { hasText: "Take out" }), "Moved to your balance.", '"Take out" on the psi held at psi');
    const walletOut = (await within(async () => { const now = await walletPsi(); return same(now.own, wallet16.own + held16After) ? now : undefined; }, 20000)) ?? (await walletPsi());
    say(`    "Take out" on what is held at psi${tookOut.asked ? "; the Wallet asked; approved" : ""}: the account's own ${fix(walletNo.own)} psi then ${fix(walletOut.own)}`);
    later.push([`16 what was left at psi is taken out to the balance afterwards (${fix(walletNo.own)} + ${fix(held16After)} = ${fix(walletOut.own)})`, same(walletOut.own, walletNo.own + held16After)]);

    // 17. the account sets its Wallet to accept psi: from then on what another account sends it of psi lands
    const setting = await walletCall("set_token_state", { token: wallet15.token, state: "accept" });
    const wallet17 = await within(async () => { const now = await walletPsi(); return now.state === "accept" ? now : undefined; }, 20000);
    if (!wallet17) { say(`WALK STOPPED: the Wallet did not take the setting: ${setting.text.slice(0, 300)}`); await stop(1); }
    say(`17. the Wallet set to accept psi (its plugin's set_token_state, called from the terminal): "${setting.said?.text ?? ""}"; psi sent by another: "${wallet17.state}"`);

    // 18. the third payment's pool matures: redeemed straight from the pool. The Wallet lets psi in now: NO QUESTION IS
    // ASKED, psi pays the balance itself in the one press, nothing waits and nothing is held at psi.
    const bid3 = rowPaying(THIRD_PAYS);
    const redeemPool3 = bid3.locator("button", { hasText: /^Redeem for/ });
    say(`18. Yours, before the third pool's maturity: "${words(await bid3.innerText())}"; waiting for it`);
    await until('"Redeem for ..." on the third payment\'s row, by itself', async () => redeemPool3.isVisible(), LONG, 1000);
    const bought3 = (words(await bid3.innerText()).match(/([\d,.]+) bonds/) ?? [])[1] ?? "?";
    const wallet18 = await walletPsi();
    const held18 = num((await heldPsi()) || "0");
    const redeemed3 = await press(redeemPool3, REDEEMED, "the third pool's \"Redeem for ...\"");
    await until("the third payment's row gone from the pools", async () => (await rowPaying(THIRD_PAYS).count()) === 0, 30000);
    const walletLanded = (await within(async () => { const now = await walletPsi(); return same(now.own, wallet18.own + num(bought3)) ? now : undefined; }, 20000)) ?? (await walletPsi());
    const waits18 = await waitsFromPsi();
    const view18 = await walletView();
    const held18After = num((await heldPsi()) || "0");
    await shot("later-redeemed-pool");
    say(`    redeemed from the pool: the Wallet asked ${redeemed3.asked ? `"${redeemed3.asked.slice(0, 120)}"` : "nothing"}; the page said so ${redeemed3.ms} ms after the press; the account's own ${fix(wallet18.own)} psi then ${fix(walletLanded.own)}; waiting, sent by psi: ${waits18.length ? waits18.map(fix).join(" + ") : "nothing"}; the Wallet's terminal view: Yours ${fix(view18.own)} psi, "${view18.waiting}"; held at psi: ${fix(held18)} psi then ${fix(held18After)}`);
    later.push([`18 where the Wallet accepts psi it is asked nothing and the redeemed psi is the account's own in the one press: its balance rose by the bonds redeemed, nothing waits, and the figure at psi did not rise (${fix(wallet18.own)} + ${bought3} = ${fix(walletLanded.own)}; waiting ${fix(sum(waits18))}; at psi ${fix(held18)} then ${fix(held18After)})`, bought3 !== "?" && !redeemed3.asked && same(walletLanded.own, wallet18.own + num(bought3)) && waits18.length === 0 && held18After === held18]);
    later.push(["12 to 18 the page was not loaded again", (await view.evaluate(() => window.__laterMark)) === markL]);
    if (sheetRefused.length) later.push([`12 to 18 the Wallet's sheet took every answer it was given (it refused ${sheetRefused.length}, and took the same answer when it was pressed again: ${sheetRefused.join(" | ")})`, false]);
    await uncovered("after the later steps");
}

const checks = [
    ["4 the page is in Home's frame, drawn for the account, its own top bar hidden", inDock.dock === "1" && inDock.chrome.every((d) => d === "none")],
    [`4 the moon drawn is the sky's, and stays it across the walk (drawn ${moonFirst.rx} then ${moonLater.rx}; the sky's ${moonFirst.sky.toFixed(2)} then ${moonLater.sky.toFixed(2)})`, Math.abs(moonFirst.rx - moonFirst.sky) < 0.05 && Math.abs(moonLater.rx - moonLater.sky) < 0.05 && Math.abs(moonLater.rx - moonFirst.rx) < 0.1],
    [`4 a calendar that is not the moon's is said to be a test calendar, by the page and the terminal view alike ("${moonFirst.note || "the moon's"}" / "${calendarTerm || "the moon's"}")`, moonFirst.note === (calendarTerm && `${calendarTerm}, not at the full moon`)],
    [`4 what the first pool has for sale is the terminal view's (${forSalePage} / ${forSaleTerm})`, !!forSalePage && forSalePage === forSaleTerm],
    ["5 every section draws and says no error", first.every((s) => s.head && !s.notice)],
    [`5 Terms shows the issuer's two documents with their parts, none of the source's marks (${termsShown.titles.join(" / ")})`, termsShown.titles.join("|") === "PSI Token Terms|PSI Bond Terms" && termsShown.parts >= 9 && !termsShown.marks],
    [`5 psi is accepted at the foot of the terms, and the page says so by the plugin's word ("${accepting.said || "no press"}"; "${acceptedShown}")`, (accepting.pressed ? accepting.said === "psi is accepted." : termsShown.accepted) && acceptedShown === `✓ Accepted @${NAME} has accepted psi.`],
    ["5 nothing is wider than the window", first.every((s) => s.over <= 0)],
    [`5 the page's reserves are the terminal view's (${reservesPage} / ${reservesTerm})`, reservesPage.startsWith(`${reservesTerm} `)],
    [`5 History's chart has a point for each closing at which its term sold, and its newest place says the table's figure (${priced.none ? `none: ${priced.none}` : `${priced.term}: ${priced.points} / ${priced.sold}; "${priced.says}" / "${priced.newest}"`})`, priced.none ? /^(Nobody paid|No closing)/.test(priced.none) : priced.points > 0 && priced.points === priced.sold && (priced.newest === "–" ? priced.says.startsWith("–") : priced.says === `${priced.newest} psi a bond of ${priced.term}`)],
    [`5 Supply's ring is drawn, a slice for each part that is something, and the parts make the whole (${ringParts.join(" + ")} = ${ringWhole})`, ring.rows.length === 4 && ring.slices.length > 0 && ring.slices.length === ringParts.filter((p) => units(p) > 0n).length && ringParts.reduce((sum, p) => sum + units(p), 0n) === units(ringWhole)],
    [`5 the terminal view says the same three parts (${supplyTerm.join(" / ")})`, supplyTerm.length === 3 && supplyTerm.every((figure, i) => figure === ringParts[i])],
    [`5 what falls due makes what is owed, with a column for each closing at which bonds mature, and the first column says the first row (${due.columns ? `${due.matured} + ${due.coming} = ${owedPage}; ${due.columns} / ${due.closings}; "${due.says}" / "${due.rows[0]?.[2]}"` : `no closing to come: ${due.matured || "nothing"} matured of ${owedPage} owed; "${due.said.slice(0, 40)}"`})`, due.columns ? units(due.matured) + units(due.coming) === units(owedPage.replace(/ psi$/, "")) && due.columns === due.closings && due.rows.length === Math.min(12, due.closings) && due.says === `${due.rows[0][2]} psi falls due` && due.at === due.rows[0][0] && due.next === due.rows[0][2] : /^No bond is owed/.test(due.said) ? units(owedPage.replace(/ psi$/, "")) === 0n : units(due.matured) === units(owedPage.replace(/ psi$/, "")) && units(due.coming) === 0n],
    [`5 the terminal view says the same of what falls due (${dueTerm.matured} matured, next ${dueTerm.next || "none"}, ${dueTerm.coming} to come)`, due.columns ? dueTerm.matured === due.matured && dueTerm.next === due.next && dueTerm.coming === due.coming : dueLine === "" || (dueTerm.matured === due.matured && dueTerm.coming === "0.0000")],
    [`6 what the page said ${PAGE_PAYS} psi would buy is what the pool showed once it was paid (${quotedC[2]} psi a bond, ${quotedC[1]} bonds / ${thenC.price}, ${thenC.bonds})`, !!quotedC[1] && quotedC[2] === thenC.price && quotedC[1] === thenC.bonds],
    ["6 the Wallet's own page asked, naming psi", /psi/.test(asks)],
    [`6 the page's payment is in the open terminal view within 5 s of the page's "Paid in." (${felt(seenAtC - paidC.at)})`, seenAtC - paidC.at <= 5000],
    [`6 the open terminal view's "Falls due" grew by the bonds the payment sold, and by nothing where it sold none, no key sent (${comingBeforeC} then ${comingAfterC}; sold ${fix(soldC)})`, Math.abs(num(comingAfterC) - num(comingBeforeC) - soldC) < 1e-6],
    ['7 the terminal view said "Paid in."', saidB],
    [`7 the price the terminal view said ${TERM_PAYS} psi would come to is the pool's once it was paid (${quotedB[2]} / ${thenB})`, !!quotedB[2] && quotedB[2] === thenB],
    [`7 the terminal's payment is on the open page within 5 s of the terminal's command ending (${atB <= endB ? "before it ended" : `${atB - endB} ms`})`, atB - endB <= 5000],
    ["7 the page was not loaded again", last.mark === markB],
    ['the page never said it is not followed', !/not/i.test(last.standing) || /Not yet confirmed/.test(last.standing)],
    ["9 what a line is due moved by itself", dueMoved !== "no line"],
    ["10 nothing is wider than a phone's window", narrow.every((s) => s.over <= 0)],
    ["11 set to Dark in Home, the page is dark with light words", dark.ground < 0.2 && dark.ink > 0.6 && dark.card < 0.25],
    ["11 set to Light again, the page is light with dark words", light.ground > 0.8 && light.ink < 0.3 && light.card > 0.85],
    ...later,
    [`no error on the page's console (${problems.length}${problems.length ? `: ${problems.slice(0, 4).join(" | ")}` : ""}${toolsOwn ? `; apart from ${toolsOwn} refusals of the picture tool's own style element, heard only while it took a picture` : ""})`, problems.length === 0],
];
for (const [what, ok] of checks) say(`${ok ? "ok  " : "FAIL"} ${what}`);
if (missedPresses.length) say(`NOTE ${missedPresses.length} press(es) on the Wallet's question did not land at first and were made again: ${missedPresses.join(" | ")}`);
const bad = checks.filter(([, ok]) => !ok).length;
say(`FELT page to terminal: ${felt(seenAtC - paidC.at)} the page said "Paid in."; terminal to page: ${atB - startB} ms after the terminal's command began, which took ${endB - startB} ms`);
say(`${checks.length - bad} ok, ${bad} FAIL`);
say(`home kept for a look: ${clHome}`);
await stop(bad ? 1 : 0);
