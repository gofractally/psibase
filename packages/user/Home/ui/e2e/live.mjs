// live.mjs: WHAT HOME SHOWS OF THE NETWORK, AS A PERSON SEES IT, AND SEES IT CHANGE. THE ACCOUNT'S APPS ARE NO PLUGIN'S
// ANSWER: they are the account's own list, one of its settings (launcher.mjs and arrive.mjs walk how an app comes onto
// it and leaves it). THAT THE PAGE'S OWN HOST IS NOT CONNECTED IS SAID IN WORDS, "No network", and only while it is
// not (src/host-link.ts): under the account's name on the bar where the name is drawn, as the account button's tip
// and label with its dot, and as the first line of the account's menu. The dock shows no figure of the account's
// (no fuel, no balance), and none of the calls a dock made for one, or for a contact, is made (Resources' `fuel`;
// the wallet's `token`, `balances`; Contacts' `contact`).
//
//   1. a person signs up by the host's invitation and is in Home;
//   2. Home's front page: the account's apps are the icons of its home screen, and nothing is marked;
//   3. NO NETWORK: every connection of the browser's is cut and refused at the walk's proxy, the host's connection to
//      the node with them. The dock says "No network" in those places, and NOTHING ELSE CHANGES: the icons of the home
//      screen and the menu's Roles section stay as last seen, and no reason stands in any value's place. Let through
//      again: the words are gone WITH NO PRESS, and the page was not loaded again. (WALK_OFFLINE=switch: by the
//      context's own offline switch instead; see `OFFLINE_BY`.) THIS STEP IS WRITTEN FROM THE DOCK'S SOURCE AND HAS
//      BEEN RUN ON NO CHAIN: its label says "NOT RUN (written by reading)".
//
// "BY ITSELF": the walk waits on what is drawn, with a limit, and presses nothing meanwhile. THE DOCK'S REQUESTS ARE
// HEARD WHERE THE SUPERVISOR'S FRAME HEARS THEM (every message of a `dock/<app>` channel from the dock's page).
//
// One engine and one size a run. Presses are made where the thing is drawn: one that is not in the window, or that
// something is drawn over, is a RED. WebKit is Playwright's WebKit with a software passkey: NOT Safari. IT IS RUN ON
// AN lvh.me-SHAPED NAME, NEVER *.localhost: to WebKit every *.localhost host is a site of its own, and the sign-up's
// last step (from the vault's window into Home) does not end there.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [WALK_BROWSER=webkit] [VIEW=1280x800] [SHOTS=<dir>]
//   [PLAYWRIGHT_CORE=<dir>] [CHROME=<executable>]
//       node with-proxy.mjs live.mjs <https-port>
// ./with-proxy.mjs brings up the walks' proxy (./walk-proxy.mjs) for the run, stops it when the walk has ended, and
// sets what the walk reads of it:
//   WALK_BLOCK=<the file the proxy reads: the hosts it refuses, a line each; "*": all> and, WebKit:
//   WALK_PROXY=http://127.0.0.1:<port>; Chromium: WALK_RELAYS="*=<port>,..." (the proxy's relays; this walk uses the
//   one for every host)

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { atRest, press as pressByTheLibrary, reds } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../Supervisor/ui/e2e/first-contact.mjs";

const port = process.argv[2];
const lacking = ["PSIBASE_HOST", "PSIBASE_CA"].filter((name) => !process.env[name]);
if (!/^\d+$/.test(port ?? "") || lacking.length) {
    console.error(`not started: ${lacking.length ? `not set: ${lacking.join(", ")}` : "the first argument is the chain's https port"} (see the top of this file)`);
    process.exit(2);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const [W, Hh] = (process.env.VIEW ?? "1280x800").split("x").map(Number);
const VIEW = `${W}x${Hh}`;
const host = process.env.PSIBASE_HOST;
const ca = process.env.PSIBASE_CA;
const root = `${host}:${port}`;
const T = 60000;
/** How long the dock's own words of the network are waited for once the connections are cut. */
const MOVES_IN = 30000;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const HOME = `https://home.${root}`;
const FUEL_APP = "vserver", WALLET_APP = "tokens", CONTACTS_APP = "contacts";
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// (Free names: four characters or more, with a digit.)
const A = `la${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const tag = `[${ENGINE} ${VIEW}]`;
const BLOCK = process.env.WALK_BLOCK;

let failed = 0, passed = 0;
// (The reds are kept in the walks' library's list, `reds`: what its press says of a panel's row is among this walk's.)
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const red = (what) => {
    reds.push(what);
    console.log(`     RED  ${what}`);
};
let page, context, browser, soft;
const finish = async () => {
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED; prompts of the passkey: ${soft?.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`).join(", ")}`);
    await browser?.close().catch(() => {});
    process.exit(failed || reds.length ? 1 : 0);
};
let shotN = 0;
const shot = async (name, p = page) => {
    if (shots) await p.screenshot({ path: `${shots}/live-${ENGINE}-${VIEW}-${String(++shotN).padStart(2, "0")}-${name}.png` }).catch(() => {});
};
/** A step: a FAIL ends the walk (what follows stands on it). */
const step = async (label, fn) => {
    try {
        const said = await fn();
        passed += 1;
        console.log(`ok   ${tag} ${label}${said ? ` — ${said}` : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${tag} ${label} — ${String(e?.message ?? e).slice(0, 3000)}`);
        let n = 0;
        if (shots) for (const p of context?.pages() ?? []) await p.screenshot({ path: `${shots}/live-fail-${ENGINE}-${VIEW}-${failed}-${n++}.png` }).catch(() => {});
        for (const p of context?.pages() ?? []) console.log(`     at ${p.url().slice(0, 200)}: "${words(await p.locator("body").innerText().catch(() => "")).slice(0, 500)}"`);
        await finish();
    }
};


// ------------------------------------------------------------------ the browser
// (THE WALK CAN TAKE THE NETWORK AWAY FROM THE BROWSER: a line in WALK_BLOCK. WebKit goes through the walks' proxy
// (./walk-proxy.mjs), which is told each name. Chromium uses no proxy (through one it asks for its maker's hosts):
// it is told the chain's names itself, as ports of this machine where the proxy's relays pass each connection to
// the node as it is (WALK_RELAYS), and no other name is any address.)
check(BLOCK, "WALK_BLOCK is not set");
fs.writeFileSync(BLOCK, "");
if (ENGINE === "webkit") {
    check(process.env.WALK_PROXY, "WALK_PROXY is not set");
    browser = await pw.webkit.launch({ headless: true });
    context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: W, height: Hh }, proxy: { server: process.env.WALK_PROXY } });
    await firstContact(context, "webkit");
} else {
    const relays = Object.fromEntries((process.env.WALK_RELAYS ?? "").split(",").filter(Boolean).map((one) => one.split("=")));
    check(relays["*"], `WALK_RELAYS does not name a relay for every host ("*"): "${process.env.WALK_RELAYS ?? ""}"`);
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    const only = `--host-resolver-rules=MAP ${host} 127.0.0.1:${relays["*"]}, MAP *.${host} 127.0.0.1:${relays["*"]}, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`;
    // (The node's own certificate is pinned: the leaf the CA signed.)
    const key = execFileSync("openssl", ["x509", "-in", path.join(ca, `${host}.pem`), "-pubkey", "-noout"]);
    const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks", only] });
    context = await browser.newContext({ viewport: { width: W, height: Hh } });
}
soft = await softPasskeys(context, { prf: true });

// ------------------------------------------------------------------ what the dock asks of plugins, heard at the supervisor
// EVERY REQUEST OF A DOCK'S OWN CHANNEL (`dock/<app>`: Home's carry.ts), as the supervisor's frame is handed it by the
// dock's page: which app's plugin, what (`call` with its method, `live`, `live-stop`, …), and from which tab's dock.
// Nothing is changed or held: the frame's own listener hears the same message.
const heard = [];
await context.exposeBinding("__walkHeard", (source, m) => void heard.push({ ...m, tab: source.page }));
await context.addInitScript(() => {
    if (!window.location.hostname.startsWith("supervisor.") || window.parent === window) return;
    window.addEventListener(
        "message",
        (e) => {
            const m = e.data;
            if (e.source !== window.parent || !m || m.type !== "CLIENT_PLUGIN_REQUEST" || typeof m.channel !== "string" || !m.channel.startsWith("dock/")) return;
            window.__walkHeard?.({ app: m.channel.slice(5), action: String(m.action), method: typeof m.method === "string" ? m.method : null });
        },
        true,
    );
});
/** The calls a dock made for an account's figures and for a contact: none is made, by any tab, ever. */
const OLD_CALLS = { [CONTACTS_APP]: new Set(["contact"]), [FUEL_APP]: new Set(["fuel"]), [WALLET_APP]: new Set(["token", "balances"]) };
const oldCalls = (from = 0) => heard.slice(from).filter((m) => m.action === "call" && OLD_CALLS[m.app]?.has(m.method));
const noOldCalls = () => check(oldCalls().length === 0, `the dock made the old calls: ${said(oldCalls())}`);
const said = (list) => list.map((m) => `${m.action} ${m.app}${m.method ? `.${m.method}` : ""}`).join(", ") || "none";

/** The window that was opened last (the vault's, in a sign-up). */
let lastOpened;
context.on("page", (p) => void (lastOpened = p));
page = await context.newPage();

// ------------------------------------------------------------------ looking, then pressing where it is drawn
const inWindow = (box, vp) => !!box && box.y >= 0 && box.y + box.height <= vp.height && box.x >= 0 && box.x + box.width <= vp.width;
// (WHERE A THING COMES TO REST, `atRest`, is the walks' library's (MultiAuth ui/e2e/press.mjs): a menu that slides in
// is drawn at its closed place for its first frames, and two looks that agree there are not rest.)
/**
 * A ROW OF ONE OF HOME'S PANELS is pressed by the library's own press: once its panel is at rest, where the row is
 * drawn then, and a row the dock drew anew under the look is found again. What it says as a RED is among this walk's.
 */
const pressRow = (p, selector, what) => pressByTheLibrary({ tag, presses: 0 }, p, p, selector, what);
/** `at`: "end" presses near the right end (the account's button: its left part, in a role, is the way back out of the role). */
const press = async (p, selector, what, at) => {
    const loc = typeof selector === "string" ? p.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || "(no words)";
    const vp = p.viewportSize();
    let box = await atRest(p, loc);
    if (!inWindow(box, vp)) {
        red(`NOT IN THE WINDOW without scrolling: ${what}: "${label}" — ${VIEW}: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await loc.boundingBox();
    }
    check(box, `${what}: "${label}" is not drawn`);
    const x = at === "end" ? box.x + box.width - 12 : box.x + box.width / 2, y = box.y + box.height / 2;
    // (WHAT IS AT THAT POINT: the thing, or something of it. The dock puts a panel's rows anew when what they say
    // changes (an answer came; never under a press, press-hold.ts): a row put anew in the instant it was looked at is
    // not in the page any more, and the row that is there now is asked about, AT THE SAME POINT: one that moved is
    // still a red.)
    const there = () => loc.evaluate((el, [x, y]) => {
        if (!el.isConnected) return "anew";
        const at = document.elementFromPoint(x, y);
        return !!at && (el === at || el.contains(at) || at.contains(el));
    }, [x, y]).catch(() => false);
    let seen = await there();
    for (let again = 0; seen === "anew" && again < 3; again++) seen = await there();
    if (seen !== true) red(`SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}"`);
    await p.mouse.click(x, y);
    return label;
};
/** A thing that is only looked at: it is drawn, with a size, inside the window. Its box. */
const inView = async (p, selector, what) => {
    const loc = p.locator(selector).first();
    check(await loc.isVisible().catch(() => false), `${what} is not drawn`);
    const box = await atRest(p, loc);
    check(box && box.width > 0 && box.height > 0, `${what} has no size`);
    check(inWindow(box, p.viewportSize()), `${what} is not in the window: at x ${Math.round(box.x)}, y ${Math.round(box.y)}, ${Math.round(box.width)}x${Math.round(box.height)}`);
    return box;
};
/**
 * A press in an app's page, in its frame under the dock: where the thing is drawn in the window, with nothing of the
 * dock drawn over the frame there and nothing of the app's own page drawn over the thing.
 */
const pressIn = async (frame, selector, what) => {
    const loc = frame.locator(selector).first();
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || (await loc.getAttribute("aria-label").catch(() => "")) || "(no words)";
    let box = await atRest(page, loc);
    if (!inWindow(box, page.viewportSize())) {
        red(`NOT IN THE WINDOW without scrolling: ${what}: "${label}" — ${VIEW}: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${page.viewportSize().height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await loc.boundingBox();
    }
    check(box, `${what}: "${label}" is not drawn`);
    const x = box.x + box.width / 2, y = box.y + box.height / 2;
    const frameThere = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.tagName === "IFRAME", [x, y]);
    const onTop = await loc.evaluate((el) => {
        const r = el.getBoundingClientRect();
        const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
        return !!at && (el === at || el.contains(at) || at.contains(el));
    }).catch(() => false);
    if (!frameThere || !onTop) red(`SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}"`);
    await page.mouse.click(x, y);
    return label;
};
const hostOf = (p) => {
    try {
        return new URL(p.url()).host;
    } catch {
        return "";
    }
};
const homeState = (p = page) => p.evaluate(() => ({ account: window.__home?.account ?? null, active: window.__home?.active ?? null, known: window.__home?.welcomeKnown ?? null })).catch(() => ({}));
const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    let last;
    for (;;) {
        const got = await fn().catch((e) => void (last = e?.message));
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s${last ? ` (${String(last).slice(0, 200)})` : ""}`);
        await new Promise((next) => setTimeout(next, 100));
    }
};
/**
 * WHAT THE DOCK SAYS OF THE NETWORK NOW, as it is drawn: the words under the account's name (`named`: whether the
 * name is drawn at all; a narrow window draws the picture alone), the account button's dot, its tip and its label,
 * and, where the account's menu is open, the menu's first line (`first`) and its line of the network (`line`).
 */
const saysOfNetwork = (p = page) =>
    p.evaluate(() => {
        const text = (node) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
        const seen = (node) => !!node && node.getClientRects().length > 0;
        const me = document.getElementById("me");
        const menu = document.querySelector("#panel-me.open");
        return {
            named: seen(me?.querySelector(".who")),
            under: seen(document.getElementById("me-off")) ? text(document.getElementById("me-off")) : "",
            dot: [...document.querySelectorAll("#me .dot.notice")].filter(seen).length,
            tip: me?.title ?? "",
            label: me?.getAttribute("aria-label") ?? "",
            first: seen(menu) ? { id: menu.firstElementChild?.id ?? "", says: text(menu.firstElementChild) } : null,
            line: seen(document.getElementById("panel-off")) ? text(document.getElementById("panel-off")) : "",
        };
    });
const openMe = async () => {
    if (!(await page.locator("#panel-me.open").isVisible().catch(() => false))) await press(page, "#me", "the bar's account button", "end");
    await page.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
};

/**
 * A NEW ACCOUNT BY THE HOST'S INVITATION, from Home in `tab`: `toSignIn` presses Home's way to the sign-in page
 * (nobody signed in: Home's own call; somebody: the menu's "Log in to another account"), then the sign-in page's way
 * to a new account (its first page for a browser that knows nobody; the chooser's "New account" for one that does),
 * the sign-up service, the invite's page where the name is chosen, and the vault's window, to its end: Home as the
 * new account. The page that is Home as `name` (`not`: a tab that is not it, whoever it comes to be).
 */
const signUp = async (tab, name, toSignIn, not) => {
    lastOpened = undefined;
    await toSignIn();
    await tab.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    const first = tab.locator("#view-welcome:not([hidden]) #start-providers button").first();
    const known = tab.locator('#acct-list button[data-signup="provider"]').first();
    await until("the sign-in page's way to a new account", async () => (await first.isVisible()) || (await known.isVisible()));
    if (await first.isVisible()) await press(tab, first, "the sign-in page, New here?");
    else await press(tab, known, "the sign-in page's list of accounts, a new account");
    await tab.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
    await press(tab, "#providers button >> nth=0", "the sign-up service's page");
    await tab.waitForURL((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/"), { timeout: T });
    await tab.locator("form #handle:not([disabled])").waitFor({ state: "visible", timeout: T });
    const field = await tab.locator("form #handle").first().boundingBox();
    await tab.mouse.click(field.x + field.width / 2, field.y + field.height / 2);
    await tab.keyboard.type(name, { delay: 15 });
    await tab.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), name, { timeout: T });
    await press(tab, 'form button[type="submit"]', "the invite's page");
    // (The vault's window, to its end: Home as the new account, with the welcome's first page in front or none to come.)
    let home, acted = "", decidedAt = 0;
    for (const end = Date.now() + 150000; !home; ) {
        check(Date.now() < end, `did not end in Home as ${name} in 150 s`);
        for (const p of context.pages()) {
            if (p.isClosed() || p === not || hostOf(p) !== `home.${root}`) continue;
            const st = await homeState(p);
            if (st.account !== name) continue;
            if (st.known === "decided") decidedAt ||= Date.now();
            if (st.active || (decidedAt && Date.now() - decidedAt > 15000)) home = p;
        }
        const v = lastOpened && !lastOpened.isClosed() ? lastOpened : undefined;
        if (!home && v && hostOf(v) === `vault.${root}`) {
            const title = words(await v.locator("#title").innerText().catch(() => ""));
            if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                const label = words(await v.locator("#act").innerText().catch(() => ""));
                if (`${title}/${label}` !== acted) {
                    acted = `${title}/${label}`;
                    await press(v, "#act", `the vault's window, "${title}"`);
                }
            } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(v, "#fb-kept", "the vault's window: the passkey is kept");
        }
        if (!home) await tab.waitForTimeout(100);
    }
    if (tab !== home) await tab.close().catch(() => {});
    lastOpened = undefined;
    return home;
};

/** HOME'S FRONT PAGE AS IT IS DRAWN NOW: the account's apps, every reason shown in a value's place, and the notice dot of the account's button. */
const front = (p = page) =>
    p.evaluate(() => {
        const text = (node) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
        const seen = (node) => !!node && node.getClientRects().length > 0;
        const all = (selector, attr) => [...document.querySelectorAll(selector)].filter(seen).map((node) => (attr ? node.getAttribute(attr) : text(node)));
        return {
            account: window.__home?.account ?? null,
            shown: seen(document.getElementById("desktop")),
            // (The account's apps: the icons of the home screen, launcher.tsx. Not a folder.)
            mine: seen(document.getElementById("desktop")) && !document.getElementById("launcher-root").hidden ? [...document.querySelectorAll("#track .slot")].map((slot) => slot.dataset.key).filter((key) => !key.includes(":")) : [],
            // (Each reason shown in a value's place, as its two parts: the reason, and what its press says.)
            cant: [...document.querySelectorAll(".item.cant")].filter(seen).map((node) => `${text(node.querySelector(".why"))} | ${text(node.querySelector(".again"))}`),
            dot: all("#me .dot.notice").length,
            title: document.getElementById("me")?.title ?? null,
            doc: (window.__walkDoc ??= `${performance.timeOrigin}/${Math.random()}`),
        };
    });
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
/** What the Roles section of the open account's menu says: each role's row, or that there are none, that it waits, or that it could not be read. */
const rolesSay = (p = page) =>
    p.evaluate(() =>
        [...document.querySelectorAll("#panel-me.open #roles-none, #panel-me.open #roles-waiting, #panel-me.open #roles-failed, #panel-me.open .role-row")]
            .filter((node) => node.getClientRects().length > 0)
            .map((node) => `${node.id ? node.id.replace("roles-", "") : "role"}: ${(node.textContent ?? "").replace(/\s+/g, " ").trim()}`),
    );
/** Home's own page in front, by the bar where an app is in front: the network's button, then its own first row. */
const toFront = async (p = page) => {
    if (!(await p.locator("#desktop:not([hidden])").isVisible().catch(() => false))) {
        await press(p, "#net", "the bar's network button");
        await p.locator("#panel-net.open").waitFor({ state: "visible", timeout: T });
        await pressRow(p, p.locator('#panel-net.open [data-do="desktop"]:visible').first(), "the network's menu, Home's own page");
    }
    await p.locator("#desktop:not([hidden])").waitFor({ state: "visible", timeout: T });
    await p.waitForFunction(() => window.__home?.grid?.read === true, null, { timeout: T });
};
/** What the dock's page said where somebody looking can read it (its console), kept for the reasons it gives. */
const consoleSaid = [];
context.on("console", (line) => void (/^(dock|home):/.test(line.text()) && consoleSaid.push(line.text().slice(0, 300))));

// ------------------------------------------------------------------ 1: a new person
await step(`1. ${A} signs up by the host's invitation and is in Home`, async () => {
    await page.goto(`${HOME}/`);
    const first = page;
    page = await signUp(first, A, () => press(first, first.getByText("Sign in", { exact: true }).first(), "Home, signed out"));
    return `in Home as ${A}`;
});

// ------------------------------------------------------------------ 2: the front page
await step("2. Home's front page (by the bar, where the welcome's page came to the front): the account's apps are the icons of its home screen, and nothing is marked; none of the old calls", async () => {
    await toFront();
    // (Where the welcome's page was in front, Home's own page came to the front this moment: its icons stand once
    // the screen has its size, a frame later. Waited for as a press waits for what it presses, then looked at.)
    await page.locator("#track .slot .launch").first().waitFor({ state: "visible", timeout: T });
    await inView(page, "#track .slot .launch", "the first of the account's apps, an icon of the home screen");
    const f = await front();
    check(f.mine.length > 0, "no app of the account's is an icon of the home screen");
    check(f.cant.length === 0 && f.dot === 0, `a reason is shown with nothing wrong: ${JSON.stringify(f.cant)}, ${f.dot} notice dot(s) on the account's button`);
    noOldCalls();
    await shot("front");
    return `${f.mine.length} of the account's apps, nothing marked, no old call`;
});

// ------------------------------------------------------------------ 3: no network
/**
 * HOW THE BROWSER LOSES THE NETWORK: every connection of the browser's is cut and refused at the walk's proxy, the
 * host's connection to the node with them (the host says "stale"; the browser's own `navigator.onLine` stays true:
 * the bar goes by the host's word and by nothing else). WALK_OFFLINE=switch: the context's own offline switch
 * instead, which takes the host's connection away only where the engine applies it to a connection that is open.
 */
const OFFLINE_BY = process.env.WALK_OFFLINE === "switch" ? "switch" : "proxy";
const network = async (on) => {
    if (OFFLINE_BY === "switch") return context.setOffline(!on);
    fs.writeFileSync(BLOCK, on ? "" : "*\n");
};
await step(`3. NO NETWORK (${OFFLINE_BY === "switch" ? "the context's offline switch" : "the walk's proxy cuts and refuses every connection"}): the dock says "No network" in words (under the account's name where the name is drawn; as the account button's tip and label, with its dot; as the first line of the account's menu); the icons and the menu's Roles section stay as last seen and no reason stands anywhere; online again the words are gone with no press, the page not loaded again (NOT RUN (written by reading))`, async () => {
    await page.mouse.wheel(0, -20000);
    const NO = "No network";
    // CONNECTED: nothing is said of the network, anywhere.
    const was = await saysOfNetwork();
    check(was.under === "" && was.dot === 0 && was.tip === `Signed in as ${A}` && was.label === `Your account: ${A}`, `connected, the account's button says ${JSON.stringify(was)}`);
    const frontWas = await front();
    // (The menu is opened and closed by its button once, connected: what its Roles section says is what was last seen.)
    await openMe();
    const rolesWas = await until("the menu's Roles section, read", async () => {
        const now = await rolesSay();
        return now.length > 0 && !now.some((line) => line.startsWith("waiting")) ? now : undefined;
    }, MOVES_IN);
    check(!rolesWas.some((line) => line.startsWith("failed")), `connected, the Roles section says ${JSON.stringify(rolesWas)}`);
    const menuWas = await saysOfNetwork();
    check(menuWas.first?.id === "me-who" && menuWas.line === "", `connected, the account's menu begins with ${JSON.stringify(menuWas.first)} and says "${menuWas.line}" of the network`);
    await press(page, "#me", "the bar's account button", "end");
    await page.locator("#panel-me.open").waitFor({ state: "hidden", timeout: T });
    await network(false);
    // NOT CONNECTED: the words, on the account's button. (Waited for by the button's tip, which every width has.)
    const off = await until(`the account button's tip "${NO}"`, async () => {
        const now = await saysOfNetwork();
        return now.tip === NO ? now : undefined;
    }, MOVES_IN).catch(async (e) => {
        throw new Error(`${e.message}; now ${JSON.stringify(await saysOfNetwork())}; the dock said: ${JSON.stringify(consoleSaid.slice(-4))}`);
    });
    check(off.dot === 1 && off.label === `Your account: ${A}. ${NO}`, `not connected, the account's button has ${off.dot} dot(s) and its label is "${off.label}"`);
    // (UNDER THE NAME where the name is drawn; where the picture alone is drawn, the dot, the tip and the label say it.)
    check(off.under === (off.named ? NO : ""), `not connected, under the account's name (${off.named ? "drawn" : "not drawn at this width"}) the bar says "${off.under}"`);
    if (off.named) await inView(page, "#me-off", `"${NO}" under the account's name`);
    await inView(page, "#me .dot.notice", "the account button's dot");
    await shot("no-network");
    // The menu, by its button: its first line says it, before who is signed in; and no reason in any row.
    await openMe();
    const menu = await until("the account's menu, drawn", async () => {
        const now = await saysOfNetwork();
        return now.first ? now : undefined;
    }, 10000);
    check(menu.first.id === "panel-off" && menu.line === NO, `not connected, the account's menu begins with ${JSON.stringify(menu.first)} and says "${menu.line}" of the network`);
    await inView(page, "#panel-off", `"${NO}", the first line of the account's menu`);
    const dark = await front();
    check(dark.cant.length === 0, `a reason stands in a value's place while there is no network: ${JSON.stringify(dark.cant)}`);
    // (Nor does any other row of the menu say that it could not be read: the Roles section is as last seen.)
    check(same(await rolesSay(), rolesWas), `the menu's Roles section says ${JSON.stringify(await rolesSay())} while there is no network; it said ${JSON.stringify(rolesWas)}`);
    await page.waitForFunction(() => getComputedStyle(document.querySelector("#panel-me.open")).opacity === "1", null, { timeout: T });
    check(same(dark.mine, frontWas.mine), `Home's front page changed: ${JSON.stringify(frontWas.mine)} before, now ${JSON.stringify(dark.mine)}`);
    await shot("no-network-menu");
    // ONLINE AGAIN: nothing is pressed (the menu is still open: its first line goes too).
    await network(true);
    await until(`the words gone again, by themselves (the dock says ${JSON.stringify(await saysOfNetwork())})`, async () => {
        const now = await saysOfNetwork();
        return now.tip === `Signed in as ${A}` && now.label === `Your account: ${A}` && now.under === "" && now.dot === 0 && now.line === "" && now.first?.id === "me-who";
    }, 90000);
    const after = await until("Home's front page as it was, with no reason anywhere", async () => {
        const now = await front();
        return now.cant.length === 0 && same(now.mine, frontWas.mine) ? now : undefined;
    }, MOVES_IN).catch(async (e) => {
        throw new Error(`${e.message}; now ${JSON.stringify(await front())}`);
    });
    check(after.doc === frontWas.doc, "the page was loaded again");
    await until(`the menu's Roles section as it was (it says ${JSON.stringify(await rolesSay())})`, async () => same(await rolesSay(), rolesWas), MOVES_IN);
    noOldCalls();
    await shot("online-again");
    return `"${NO}" ${off.named ? "under the account's name, " : ""}as the account button's tip and in its label, with its dot, and as the first line of the account's menu; ${frontWas.mine.length} icons and the Roles section as last seen, no reason anywhere; gone again with no press, the same document`;
});

noOldCalls();
await finish();
