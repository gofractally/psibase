// launcher.mjs: HOME'S HOME SCREEN ON A CHAIN, AS ONE NEW PERSON MEETS IT. The account's apps are icons on screens that
// are swiped, with folders and a mode in which they are moved (src/launcher.tsx); what is shown is the account's own
// list of apps (the apps the network starts every account with, until the account adds or removes one), and the
// order is one of the account's settings.
//
//   1. the person signs up by the host's invitation and is in Home; the home screen is up, by the bar's Home where a
//      welcome put a page in front;
//   2. THE STEPS OF launcher-steps.mjs, the same that are walked on the dummy hooks (launcher-mock.mjs), here on the
//      account's real apps: at 1280 `wide` (tip, click, long-press, drag, folders, pages, the keyboard, search, an
//      app added by its account's name under "Add an app", Remove, no network), at 390 `phone` (swipes, the injected
//      finger in Chromium, a folder on the phone's screen); then the look, light and dark;
//   3. WHAT IS KEPT, AND WHEN: nothing while icons are moved (not the settings, not their file); at the end of edit
//      mode the layout is in the account's settings at once and its file is written ONCE, with no prompt of the
//      passkey;
//   4. an app added in a SECOND TAB (another device, as far as this page can tell) stands at the end of the last page
//      here once the account's file is read again, and nothing is kept or written here for it; and what the second
//      tab arranges is the layout here once the file is read again: the whole of it;
//   5. after a reload the layout is as it was left;
//   6. after signing out and in again it is as it was left;
//   7. ANOTHER ACCOUNT in the same browser sees nothing of it: its own apps on one page; back as the first, the
//      layout is there.
//
// One engine and ONE SIZE a run (VIEW); with no VIEW, 1280x900 and then 390x844, one after the other. WebKit is
// Playwright's WebKit with a software passkey (Vault e2e/soft-passkey.mjs): NOT Safari. A finger is Chromium's
// injected one; WebKit takes none.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> WALK_ADD=<accounts, with commas> [WALK_BROWSER=webkit]
//   [VIEW=1280x900] [SHOTS=<dir>] [PLAYWRIGHT_CORE=<dir>] [CHROME=<executable>]
//       node with-proxy.mjs launcher.mjs <https-port>
// WALK_ADD: ACCOUNTS OF THE CHAIN THAT ARE NOT AMONG THE APPS A NEW ACCOUNT STARTS WITH, each with a page of its own
// (a step may open one). The walk adds them as a person does, by their names under "Add an app": nothing lists the
// apps of a network, so the walk is told which accounts there are. At 1280 as many as a new account lacks of twelve
// apps, and two more; at 390 two.
// ./with-proxy.mjs brings up the walks' proxy (./walk-proxy.mjs) for the run, stops it when the walk has ended, and
// sets what the walk reads of it:
//   WALK_BLOCK=<the file the proxy reads: the hosts it refuses, a line each; "*": all> and, WebKit:
//   WALK_PROXY=http://127.0.0.1:<port>; Chromium: WALK_RELAYS="*=<port>,..." (the proxy's relays; this walk uses the
//   one for every host)
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { atRest, menuDrawnForGood, press as pressByTheLibrary, reds } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../Supervisor/ui/e2e/first-contact.mjs";
import { badgesShown, calm, icon, look, order, phone, pressOn, screensOf, seen, toScreenOf, until as untilIn, wide } from "./launcher-steps.mjs";

const port = process.argv[2];
const lacking = ["PSIBASE_HOST", "PSIBASE_CA", "WALK_BLOCK"].filter((name) => !process.env[name]);
if (!/^\d+$/.test(port ?? "") || lacking.length) {
    console.error(`not started: ${lacking.length ? `not set: ${lacking.join(", ")}` : "the first argument is the chain's https port"} (see the top of this file)`);
    process.exit(2);
}
// (No size named: each size is walked by a run of its own, one after the other.)
if (!process.env.VIEW) {
    let bad = 0;
    for (const VIEW of ["1280x900", "390x844"]) bad += spawnSync(process.execPath, [fileURLToPath(import.meta.url), port], { stdio: "inherit", env: { ...process.env, VIEW } }).status === 0 ? 0 : 1;
    process.exit(bad ? 1 : 0);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const [W, Hh] = process.env.VIEW.split("x").map(Number);
const VIEW = `${W}x${Hh}`;
const NARROW = W <= 700;
const host = process.env.PSIBASE_HOST;
const ca = process.env.PSIBASE_CA;
const root = `${host}:${port}`;
const T = 60000;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const HOME = `https://home.${root}`;
const DOCK_APP = "home";
/** The accounts the walk may add by name (see the top of this file). */
const ADDS = (process.env.WALK_ADD ?? "").split(",").map((name) => name.trim()).filter(Boolean);
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// (Free names: four characters or more, with a digit.)
const A = `lx${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const B = `ly${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const tag = `[${ENGINE} ${VIEW}]`;
const BLOCK = process.env.WALK_BLOCK;
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
// (For the planted-fault runs, launcher-chain-faults.mjs. LAUNCHER_ONLY=own: the steps shared with the dummy page, 2,
// are not walked, and the others stand on a new person's one page. WALK_STOP=1: the walk ends at its first FAIL.)
const OWN = process.env.LAUNCHER_ONLY === "own";
const STOP = process.env.WALK_STOP === "1";

let failed = 0, passed = 0;
const need = (ok, what) => {
    if (!ok) throw new Error(what);
};
let page, context, browser, soft;
const finish = async () => {
    fs.writeFileSync(BLOCK, "");
    console.log(`${tag} ${passed} ok, ${failed} FAIL; prompts of the passkey: ${soft?.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`).join(", ")}`);
    await browser?.close().catch(() => {});
    process.exit(failed ? 1 : 0);
};
/** A check of the shared steps: said, counted, and the walk goes on (what a later check finds is said too). */
const check = (ok, what) => {
    if (ok) passed += 1;
    else failed += 1;
    console.log(`${ok ? "ok  " : "FAIL"} ${tag} ${what}`);
    if (!ok && STOP) void finish();
    return ok;
};
let shotN = 0;
const shot = async (name, p = page) => {
    if (shots) await p.screenshot({ path: `${shots}/launcher-${ENGINE}-${VIEW}-${String(++shotN).padStart(2, "0")}-${name}.png` }).catch(() => {});
};
/** A step of this file's own: a FAIL ends the walk (what follows stands on it). */
const step = async (label, fn) => {
    try {
        const said = await fn();
        passed += 1;
        console.log(`ok   ${tag} ${label}${said ? ` — ${said}` : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${tag} ${label} — ${String(e?.message ?? e).slice(0, 3000)}`);
        let n = 0;
        if (shots) for (const p of context?.pages() ?? []) await p.screenshot({ path: `${shots}/launcher-fail-${ENGINE}-${VIEW}-${failed}-${n++}.png` }).catch(() => {});
        for (const p of context?.pages() ?? []) console.log(`     at ${p.url().slice(0, 200)}: "${words(await p.locator("body").innerText().catch(() => "")).slice(0, 500)}"`);
        await finish();
    }
};

// ------------------------------------------------------------------ the browser
// (THE WALK CAN TAKE THE NETWORK AWAY FROM THE BROWSER: a line in WALK_BLOCK, as live.mjs does. WebKit goes through
// the walks' proxy (./walk-proxy.mjs), which is told each name. Chromium uses no proxy (through one it asks for its
// maker's hosts): it is told the chain's names itself, as ports of this machine where the proxy's relays pass each
// connection to the node as it is, and no other name is any address.)
fs.writeFileSync(BLOCK, "");
if (ENGINE === "webkit") {
    need(process.env.WALK_PROXY, "WALK_PROXY is not set");
    browser = await pw.webkit.launch({ headless: true });
    context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: W, height: Hh }, hasTouch: NARROW, proxy: { server: process.env.WALK_PROXY } });
    await firstContact(context, "webkit");
} else {
    const relays = Object.fromEntries((process.env.WALK_RELAYS ?? "").split(",").filter(Boolean).map((one) => one.split("=")));
    need(relays["*"], `WALK_RELAYS does not name a relay for every host ("*"): "${process.env.WALK_RELAYS ?? ""}"`);
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    const only = `--host-resolver-rules=MAP ${host} 127.0.0.1:${relays["*"]}, MAP *.${host} 127.0.0.1:${relays["*"]}, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`;
    // (The node's own certificate is pinned: the leaf the CA signed.)
    const key = execFileSync("openssl", ["x509", "-in", path.join(ca, `${host}.pem`), "-pubkey", "-noout"]);
    const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks", only] });
    context = await browser.newContext({ viewport: { width: W, height: Hh }, hasTouch: NARROW });
}
soft = await softPasskeys(context, { prf: true });

// ------------------------------------------------------------------ what the dock asks of plugins, heard at the supervisor
// (As live.mjs hears it: every request of a dock's own channel, `dock/<app>`, as the supervisor's frame is handed it
// by the dock's page. Nothing is changed or held.)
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
const said = (list) => list.map((m) => `${m.action} ${m.app}${m.method ? `.${m.method}` : ""}`).join(", ") || "none";
/** The writes of the settings file a tab's dock asked for, from the `from`-th request heard. */
const writes = (tab, from = 0) => heard.slice(from).filter((m) => m.tab === tab && m.app === DOCK_APP && m.method === "settings_write");

/** The window that was opened last (the vault's, in a sign-up). */
let lastOpened;
context.on("page", (p) => void (lastOpened = p));
page = await context.newPage();
const errors = [];
/** What Home's page said of its settings on the console (a write or a read that was not made says why there). */
const notes = [];
const hearErrors = (p) => {
    p.on("pageerror", (error) => errors.push(String(error).slice(0, 300)));
    p.on("console", (message) => /settings/i.test(message.text()) && notes.push(message.text().slice(0, 200)));
};
context.on("page", hearErrors);
hearErrors(page);

// ------------------------------------------------------------------ looking, then pressing where it is drawn
const inWindow = (box, vp) => !!box && box.y >= 0 && box.y + box.height <= vp.height && box.x >= 0 && box.x + box.width <= vp.width;
// (WHERE A THING COMES TO REST, `atRest`, is the walks' library's (MultiAuth ui/e2e/press.mjs): a menu that slides in
// is drawn at its closed place for its first frames, and two looks that agree there are not rest.)
/**
 * A ROW OF ONE OF HOME'S PANELS is pressed by the library's own press: once its panel is at rest, where the row is
 * drawn then, and a row the dock drew anew under the look is found again. What the library says as a RED (the row
 * out of the window, or under something else) is a failure here, as it is for this file's own `press`.
 */
const pressRow = async (p, selector, what) => {
    const before = reds.length;
    const label = await pressByTheLibrary({ tag, presses: 0 }, p, p, selector, what);
    need(reds.length === before, reds.slice(before).join("; "));
    return label;
};
/** A row of the account's menu: looked for once the menu is drawn for good (the library's wait), then pressed the same way. */
const pressMenuRow = async (p, selector, what) => {
    await menuDrawnForGood(p, "#panel-me.open", "the account's menu");
    return pressRow(p, selector, what);
};
/** A press on a thing of a page that is not the launcher's (the bar, a menu, the sign-in pages): where it is drawn, in the window, with nothing over it. */
const press = async (p, selector, what, at) => {
    const loc = typeof selector === "string" ? p.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || "(no words)";
    const box = await atRest(p, loc);
    need(inWindow(box, p.viewportSize()), `${what}: "${label}" is not in the window: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${p.viewportSize().height}`);
    const x = at === "end" ? box.x + box.width - 12 : box.x + box.width / 2, y = box.y + box.height / 2;
    const there = await loc.evaluate((el, [x, y]) => {
        const at = document.elementFromPoint(x, y);
        return !!at && (el === at || el.contains(at) || at.contains(el));
    }, [x, y]).catch(() => false);
    need(there, `${what}: "${label}" has something else drawn over it`);
    await p.mouse.click(x, y);
    return label;
};
const hostOf = (p) => {
    try {
        return new URL(p.url()).host;
    } catch {
        return "";
    }
};
const homeState = (p = page) =>
    p
        .evaluate(() => ({
            account: window.__home?.account ?? null,
            active: window.__home?.active ?? null,
            known: window.__home?.welcomeKnown ?? null,
            grid: window.__home?.grid ?? null,
            kept: window.__home?.launcher?.kept ?? null,
            settings: window.__home?.settings ?? null,
            doc: (window.__walkDoc ??= `${performance.timeOrigin}/${Math.random()}`),
        }))
        .catch(() => ({}));
const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        need(Date.now() < end, `${what}: not in ${ms / 1000} s`);
        await page.waitForTimeout(150);
    }
};
/** Home's own page in front, by the bar where an app is in front: the network's button, then its own first row. And on it the home screen. */
const toFront = async (p = page) => {
    if (!(await p.locator("#desktop:not([hidden])").isVisible().catch(() => false))) {
        await press(p, "#net", "the bar's network button");
        await p.locator("#panel-net.open").waitFor({ state: "visible", timeout: T });
        await pressRow(p, p.locator('#panel-net.open [data-do="desktop"]:visible').first(), "the network's menu, Home's own page");
    }
    await p.locator("#desktop:not([hidden])").waitFor({ state: "visible", timeout: T });
    await p.waitForFunction(() => window.__home?.grid?.read === true && !document.getElementById("launcher-root").hidden && document.querySelector("#track .slot"), null, { timeout: T });
};

/**
 * The vault's window of a round at the sign-in page (a new account, or one that comes back), to its end: Home as
 * `name`. The page that is Home as `name` (`not`: a tab that is not it, whoever it comes to be).
 */
const toHomeAs = async (tab, name, not) => {
    let home, acted = "", decidedAt = 0;
    for (const end = Date.now() + 150000; !home; ) {
        need(Date.now() < end, `did not end in Home as ${name} in 150 s`);
        for (const p of context.pages()) {
            if (p.isClosed() || p === not || hostOf(p) !== `home.${root}`) continue;
            const st = await homeState(p);
            if (st.account !== name) continue;
            if (st.known === "decided") decidedAt ||= Date.now();
            if (st.active || (decidedAt && Date.now() - decidedAt > 15000) || (st.grid?.read && (await p.locator("#desktop:not([hidden])").isVisible().catch(() => false)))) home = p;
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
/** A NEW ACCOUNT BY THE HOST'S INVITATION, from Home in `tab` (live.mjs `signUp`): `toSignIn` presses Home's way to the sign-in page. */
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
    return toHomeAs(tab, name, not);
};
/**
 * AN ACCOUNT THIS BROWSER KNOWS COMES BACK (signed out and in again, or by its row of the account's menu): whatever
 * page asks is pressed once it is in sight, in this tab or in a window of its own: the sign-in page's row of the
 * account ("Log in as", the passkey's, after a sign-out; "Continue as" otherwise), the switching page's own button,
 * the vault's. The page that is Home as `name`.
 * (A PRESS THE SWITCHING PAGE DID NOT TAKE IS MADE AGAIN, at most three in all: the page turns its button off for a
 * second whenever its window is given the focus (Supervisor ui/src/sign-in/switch.ts, `settle`), and under
 * Playwright's WebKit the press itself gives the window the focus, so the first press finds the button off.)
 */
const backAs = async (tab, name) => {
    const did = [];
    let acted = "", rows = 0, switches = 0;
    for (const end = Date.now() + 150000; ; ) {
        for (const p of context.pages()) if (!p.isClosed() && hostOf(p) === `home.${root}` && (await homeState(p)).account === name && (await homeState(p)).grid?.read) return { home: p, did };
        need(Date.now() < end, `did not end in Home as ${name} in 150 s (did: ${did.join(", ") || "nothing"})`);
        for (const w of [lastOpened, tab]) {
            if (!w || w.isClosed()) continue;
            if (hostOf(w) === `supervisor.${root}`) {
                const row = w.locator("button.si-btn", { hasText: new RegExp(`^(Log in|Continue) as ${name}$`) });
                const ask = w.locator("#view-ask:not([hidden]) #ask-switch:not([disabled])");
                if (rows < 2 && (await row.isVisible().catch(() => false))) {
                    did.push(`pressed "${await press(w, row, "the sign-in page's list of accounts")}"`);
                    rows += 1;
                } else if (switches < 3 && (await ask.isVisible().catch(() => false))) {
                    did.push(`pressed "${await press(w, ask, "the switching page")}"`);
                    switches += 1;
                    await until("the switching page takes the press", async () => w.isClosed() || hostOf(w) !== `supervisor.${root}` || !(await w.locator("#view-ask:not([hidden])").isVisible()) || (await ask.isVisible()), 5000).catch(() => {});
                }
            } else if (hostOf(w) === `vault.${root}` && (await w.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                const said = `${words(await w.locator("#title").innerText().catch(() => ""))}/${words(await w.locator("#act").innerText().catch(() => ""))}`;
                if (said !== acted) {
                    acted = said;
                    did.push(`pressed the vault's "${await press(w, "#act", `the vault's page, "${said}"`)}"`);
                }
            }
        }
        await tab.waitForTimeout(100);
    }
};
const openMe = async (p = page) => {
    if (!(await p.locator("#panel-me.open").isVisible().catch(() => false))) await press(p, "#me", "the bar's account button", "end");
    await p.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
};

// ------------------------------------------------------------------ what each app is called, read apart from the browser
/**
 * THE NETWORK'S OWN LIST OF NAMES (rust/psibase_client_plugin/apps.txt: an app's account, the name a person reads, one
 * line), read here by the walk itself. The dock calls an app by its row there, and an account that has no row by its
 * account's name, with no line (src/grid.ts `gridOf`).
 */
const ROWS = fs
    .readFileSync(fileURLToPath(new URL("../../../../../rust/psibase_client_plugin/apps.txt", import.meta.url)), "utf8")
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line && !line.startsWith("#"))
    .map((line) => line.split("|").map((part) => part.trim()))
    .map(([account, name, ...rest]) => ({ account, name, line: rest.join("|").trim() }));
const calledOf = (app) => ROWS.find((row) => row.account === app) ?? { account: app, name: app, line: "" };

// ------------------------------------------------------------------ what the shared steps need of Home on a chain
/** The account's apps, as the dock's own list has them. */
let mine = [];
/** `t`, for a page that is Home as the account (launcher-steps.mjs says what each is). */
const targetOf = (p, extra = {}) => {
    const named = [...new Set([...mine, ...ADDS])].map(calledOf);
    const names = Object.fromEntries(named.map((row) => [row.account, row.name]));
    const lines = Object.fromEntries(named.filter((row) => row.line).map((row) => [row.account, row.line]));
    const t = {
        page: p,
        engine: ENGINE,
        check,
        errors,
        names,
        lines,
        picture: (name) => shot(name, p),
        keeps: () => p.evaluate(() => window.__home.launcher.kept),
        isOpen: (app) => untilIn(p, (app) => window.__home?.active === app && !!document.querySelector("#stage iframe.on"), app),
        anyOpen: () => p.evaluate(() => (window.__home?.active ?? null) !== null),
        back: async () => {
            await toFront(p);
            return true;
        },
        // (AS A PERSON ADDS ONE: the account's name typed under "Add an app", then that row's "Add". It is one of the
        // account's apps, and an icon, with nothing loaded again.)
        add: async (app) =>
            Boolean(await pressOn(t, "#add-app:not([hidden]) #add-app-field", `the field under "Add an app"`)) &&
            (await p.keyboard.type(app, { delay: 10 }), true) &&
            Boolean(await pressOn(t, "#add-app-go", `"Add", with "${app}" typed`)) &&
            (await untilIn(p, (app) => window.__home.grid.apps.includes(app) && !!document.querySelector(`#track .slot[data-key="${app}"]`), app)),
        // (The dock's own list: the account's apps no longer have it.)
        removed: (app) => untilIn(p, (app) => !window.__home.grid.apps.includes(app), app),
        // (NO NETWORK: every connection of the browser's is cut and refused at the walk's proxy, as live.mjs does it; the launcher then offers no "Remove".)
        // (THE DOCK'S OWN SIGN OF IT: the account button's tip says "No network" while the page's own host is not
        // connected, at every width, and says who is signed in while it is. live.mjs, step 3, walks the sign itself.)
        offline: async (on) => {
            fs.writeFileSync(BLOCK, on ? "*\n" : "");
            const fits = await p
                .waitForFunction((on) => (document.getElementById("me")?.title === "No network") === on, on, { timeout: T })
                .then(() => true, () => false);
            check(fits, `${on ? 'with every connection cut the account button\'s tip says "No network"' : 'connected again, the account button\'s tip no longer says "No network", by itself'} (NOT RUN (written by reading))`);
        },
        reload: async () => {
            await p.reload();
            await p.waitForFunction((who) => window.__home?.account === who, A, { timeout: T });
            await toFront(p);
        },
        ...extra,
    };
    return t;
};

// ------------------------------------------------------------------ 1: a new person
await step(`1. ${A} signs up by the host's invitation and is in Home: the home screen shows the apps the network starts an account with, each a row of the network's list of names, in that list's order (NOT RUN (written by reading))`, async () => {
    await page.goto(`${HOME}/`);
    const first = page;
    page = await signUp(first, A, () => press(first, first.getByText("Sign in", { exact: true }).first(), "Home, signed out"));
    await toFront();
    const st = await homeState();
    mine = st.grid.apps;
    const shown = await order(page);
    need(same(shown, mine), `the icons are ${JSON.stringify(shown)}; the dock holds ${JSON.stringify(mine)} as the account's apps`);
    // (A NEW ACCOUNT HAS NO LIST OF ITS OWN: its apps are rows of the names file, in the file's order. Which of the rows
    // a chain starts an account with is the chain's to say; the walk holds that none is from elsewhere.)
    const rows = ROWS.map((row) => row.account);
    need(mine.length > 0 && same(mine, rows.filter((app) => mine.includes(app))), `a new account's apps are ${JSON.stringify(mine)}; the names file has ${JSON.stringify(rows)}, in that order`);
    await shot("first");
    return `${mine.length} apps of the account's (${mine.join(", ")}), of the ${rows.length} rows of the names file`;
});

// (The steps move, group and page icons: they need a row of apps. A new account that has fewer adds more, as a person
// does: each account's name typed under "Add an app", then "Add". Two of WALK_ADD are left: one for the steps, one
// for the second tab.)
const WANTED = NARROW ? 6 : 12;
const spare = () => ADDS.filter((app) => !mine.includes(app));
await step(`the account has apps enough to arrange (${WANTED}), each one added by its name standing at the end of the account's list, and the walk has two more accounts to add (NOT RUN (written by reading))`, async () => {
    const add = spare().slice(0, Math.max(0, WANTED - mine.length));
    const t0 = targetOf(page);
    for (const app of add) need(await t0.add(app), `"${app}" typed under "Add an app", then "Add", did not make it one of the account's apps: the row says "${words(await page.locator("#add-app-said").innerText().catch(() => ""))}"`);
    // (Each is an icon at once, at the end of the account's list; nothing is loaded again.)
    const now = await until("the apps that were added, as icons, in the order of the account's list", async () => {
        const st = await homeState();
        const shown = await order(page);
        return add.every((app) => st.grid.apps.includes(app)) && same(shown, st.grid.apps) && st.grid.apps;
    });
    need(same(now, [...mine, ...add]), `the account's apps are ${JSON.stringify(now)}: each added one was to come at the end, in the order added (${JSON.stringify([...mine, ...add])})`);
    mine = now;
    need(spare().length >= 2, `WALK_ADD names ${spare().length} account(s) the account has not: two are needed (one for the steps, one for the second tab)`);
    need(mine.length >= (NARROW ? 5 : 8), `the account has ${mine.length} apps: too few to walk`);
    return add.length ? `added ${add.join(", ")} by name: each is an icon; ${mine.length} apps now` : "it had them";
});

// ------------------------------------------------------------------ 2: the shared steps, and the look
const prompts = soft.asked.length;
const writesBefore = heard.length;
const t = targetOf(page, { start: mine, addable: spare()[0] });
const here = t;
if (!OWN) {
    if (NARROW) await phone(t);
    else await wide(t);
    await look(t, "light");
    await page.emulateMedia({ colorScheme: "dark" });
    await look(t, "dark");
    await page.emulateMedia({ colorScheme: "light" });
    check(errors.length === 0, `no error in the page ${errors.join(" | ")}`);
    check(soft.asked.length === prompts, `the passkey was asked nothing while the icons were arranged (${soft.asked.slice(prompts).map((a) => a.op).join(", ") || "nothing"})`);
}

const keyOf = (item) => (typeof item === "string" ? item : item.id);
/** The first two things of the layout the account's settings hold, as the screens key them. */
const keptFirst = (state) => (state.settings?.values?.launcher?.pages?.[0] ?? []).slice(0, 2).map(keyOf);
/** TWO ICONS OF THE FIRST SCREEN CHANGE PLACES (the first two; or the two from the `from`-th), as a person does it: a long-press, a drag, a drop. Edit mode is left on. The two, as they stand now. */
const swapFirstTwo = async (t = here, from = 0) => {
    const page = t.page;
    const [one, two] = (await screensOf(page))[0].slice(from, from + 2);
    need(await toScreenOf(t, one), "the first screen did not come to the front");
    const at = await seen(t, icon(one), "the first icon");
    need(at, "the first icon is not in sight");
    const to = await page.evaluate((key) => {
        const box = document.querySelector(`#track .slot[data-key="${key}"]`).getBoundingClientRect();
        return { x: box.left + box.width * 0.86, y: box.top + box.height / 2, left: box.left, width: box.width };
    }, two);
    await page.mouse.move(at.x, at.y);
    await page.mouse.down();
    need(await untilIn(page, () => document.getElementById("launcher").dataset.mode === "edit"), "a long-press did not start edit mode");
    await page.mouse.move(to.x, to.y, { steps: 12 });
    need(await untilIn(page, ([key, left]) => Math.abs(document.querySelector(`#track .slot[data-key="${key}"]`).getBoundingClientRect().left - left) < 1, [two, at.x - to.width / 2]), "the second icon did not make room");
    await page.mouse.up();
    need(await untilIn(page, () => !document.querySelector(".lx-air .ghost")), "the icon that was dropped is still in the air");
    need(same((await order(page)).slice(from, from + 2), [two, one]), `dropped, the two icons are ${(await order(page)).slice(from, from + 2).join(", ")}, not ${two}, ${one}`);
    return [two, one];
};

// ------------------------------------------------------------------ 3: what is kept, and when
await step("3. WHAT IS KEPT, AND WHEN: while icons are moved, nothing (the settings and their file are as they were); at the end of edit mode the layout is in the account's settings at once, and the file is written once, with no prompt of the passkey (the part with no network, a name typed under \"Add an app\": NOT RUN (written by reading))", async () => {
    await toFront();
    // (The page has read the account's file, and the last end of edit mode's write is over: made, or not. `synced` with
    // something unwritten is a write that waits or is under way; neither is a page that has not read the file yet.)
    await until("the settings as the account's file has them, or their last write to be over", async () => {
        const s = (await homeState()).settings;
        return !!s && (s.synced ? !s.unwritten : s.unwritten);
    }).catch(async (e) => {
        const s = (await homeState()).settings;
        throw new Error(`${e.message}; the settings: synced ${s?.synced}, unwritten ${s?.unwritten}, remote ${s?.remote}; the file: ${await page.evaluate(() => window.__home.settingsFile().then((hex) => (hex ? `${hex.length / 2} bytes` : "none"), (e) => `not read: ${e?.message ?? e}`))}; writes asked for: ${said(writes(page, writesBefore))}; the page said: ${notes.slice(-6).join(" | ") || "nothing"}`);
    });
    const stepsWrote = writes(page, writesBefore).length;
    // WHAT AN END OF EDIT MODE WITH NO NETWORK LEFT (the steps at 1280 end one so): the layout is in the device's copy,
    // unwritten; nothing asks again by itself, and the next start of the page writes it (common-lib settings.ts `load`).
    let offline = "";
    const waits = (await homeState()).settings;
    if (waits.unwritten) {
        const shown = await screensOf(page);
        const keptOrder = (waits.values.launcher?.pages ?? []).flat().map((item) => (typeof item === "string" ? item : item.id));
        need(!waits.values.launcher || same(keptOrder, shown.flat()), `the device's copy holds ${JSON.stringify(keptOrder)}; the screens show ${JSON.stringify(shown.flat())}`);
        const from = heard.length;
        await t.reload();
        need(same(await screensOf(page), shown), `after a reload with the layout unwritten the screens are ${JSON.stringify(await screensOf(page))}; they were ${JSON.stringify(shown)}`);
        await until("what was unwritten, written at the next start of the page", async () => {
            const s = (await homeState()).settings;
            return s?.synced === true && s.unwritten === false;
        });
        need(writes(page, from).length <= 1, `what was unwritten was written ${writes(page, from).length} times at the next start: ${said(writes(page, from))}`);
        offline = `; before this step something of the settings was on the device, unwritten${waits.values.launcher ? " (the layout among it, as the screens showed it)" : ""}: a start of the page wrote it (${writes(page, from).length} write)`;
    }
    const before = await homeState();
    const file = await page.evaluate(() => window.__home.settingsFile());
    const from = heard.length;
    const asked = soft.asked.length;
    const [two, one] = await swapFirstTwo();
    const dropped = await homeState();
    // (In edit mode, with the network: each of the account's apps has its badge. With none, below, no icon has.)
    need((await badgesShown(page)).length > 0, "with the network no icon has a badge in edit mode: there is nothing to see go when the network does");
    need(same(dropped.settings.values.launcher, before.settings.values.launcher) && dropped.settings.unwritten === false && dropped.kept === before.kept, `after the drop the settings are ${JSON.stringify(dropped.settings.values.launcher)} (unwritten ${dropped.settings.unwritten}, handed ${dropped.kept - before.kept}): they changed before the person was done`);
    need(writes(page, from).length === 0, `a write of the settings file was asked for while the icon was moved: ${said(writes(page, from))}`);
    await pressOn(t, "#done", `"Done"`);
    const done = await homeState();
    need(done.kept === before.kept + 1, `"Done" handed the layout to be kept ${done.kept - before.kept} time(s)`);
    need(same(keptFirst(done), [two, one]), `after "Done" the account's settings hold ${JSON.stringify(done.settings.values.launcher)}`);
    await until("the one write of the settings file, and the settings as the file has them", async () => {
        const s = (await homeState()).settings;
        return writes(page, from).length > 0 && s?.synced === true && s.unwritten === false;
    });
    need(writes(page, from).length === 1, `the settings file was written ${writes(page, from).length} times: ${said(writes(page, from))}`);
    const fileNow = await page.evaluate(() => window.__home.settingsFile());
    need(fileNow && fileNow !== file, "the account's settings file holds the same bytes as before");
    need(soft.asked.length === asked, `the passkey was asked: ${soft.asked.slice(asked).map((a) => a.op).join(", ")}`);
    await shot("kept");

    // A WRITE THAT CANNOT BE MADE (every connection cut, then an end of edit mode): the layout is in the device's copy,
    // unwritten; with the network back, the next end of edit mode writes the file, once, with what both arranged.
    await t.offline(true);
    const fromOff = heard.length;
    const offOrder = await swapFirstTwo();
    need(same(await badgesShown(page), []), `with no network ${(await badgesShown(page)).length} icon(s) have a badge in edit mode: "Remove" is offered`);
    await pressOn(t, "#done", `"Done"`);
    const off = await homeState();
    const copy = await page.evaluate((who) => Object.entries(localStorage).filter(([key]) => key.startsWith("home.settings.") && key.endsWith(`.${who}`)).map(([, text]) => JSON.parse(text).values?.launcher?.pages?.[0] ?? [])[0] ?? [], A);
    need(same(keptFirst(off), offOrder) && same(copy.slice(0, 2).map(keyOf), offOrder), `with no network the account's settings hold ${JSON.stringify(off.settings.values.launcher?.pages?.[0])} and the device's copy ${JSON.stringify(copy)} after "Done"; the screen's first two are ${offOrder.join(", ")}`);
    await until("the write that cannot be made, tried and over", async () => {
        const s = (await homeState()).settings;
        return s?.unwritten === true && s.synced === false;
    });
    const triedOff = writes(page, fromOff).length;
    need(triedOff <= 1, `with no network the write was asked for ${triedOff} times: ${said(writes(page, fromOff))}`);
    // ("ADD AN APP" WITH NO NETWORK: with a name typed, the row's line gives the reason and "Add" cannot be pressed.
    // What was typed is taken out again, key by key: the field is as it was.)
    const typed = spare()[0];
    need(await pressOn(t, "#add-app:not([hidden]) #add-app-field", `the field under "Add an app", with no network`), `the field under "Add an app" could not be pressed`);
    await page.keyboard.type(typed, { delay: 10 });
    const offered = await page.evaluate(() => ({ add: !document.getElementById("add-app-go").disabled, line: document.getElementById("add-app-said").textContent.trim() }));
    need(!offered.add && offered.line, `with no network and "${typed}" typed, "Add" ${offered.add ? "can" : "cannot"} be pressed and the row says "${offered.line}"`);
    for (let n = 0; n < typed.length; n++) await page.keyboard.press("Backspace");
    // (Counted from BEFORE the network is back: a write made the moment it is back is one nobody's end of edit mode asked for.)
    const fromOn = heard.length;
    await t.offline(false);
    const onOrder = await swapFirstTwo();
    need(writes(page, fromOn).length === 0, `with the network back and nothing ended, a write was asked for: ${said(writes(page, fromOn))}`);
    await pressOn(t, "#done", `"Done"`);
    await until("the write at the next end of edit mode, and the settings as the file has them", async () => {
        const s = (await homeState()).settings;
        return writes(page, fromOn).length > 0 && s?.synced === true && s.unwritten === false;
    });
    need(writes(page, fromOn).length === 1, `at the next end of edit mode the settings file was written ${writes(page, fromOn).length} times: ${said(writes(page, fromOn))}`);
    const fileLast = await page.evaluate(() => window.__home.settingsFile());
    need(fileLast && fileLast !== fileNow && same(keptFirst(await homeState()), onOrder), "the file holds the same bytes as before the two ends of edit mode");
    need(soft.asked.length === asked, `the passkey was asked: ${soft.asked.slice(asked).map((a) => a.op).join(", ")}`);
    return `nothing kept or written at the drop; at "Done" the settings hold the layout and ONE write of the file followed (${Math.round(fileNow.length / 2)} sealed bytes), no prompt; with no network "Done" left the layout on the device, unwritten (the write was asked for ${triedOff} time(s) and not made), "Add an app" said "${offered.line}" and offered no "Add", and the next end of edit mode wrote the file once; in the steps before, ${stepsWrote} write(s) of the file were asked for${offline}`;
});

// ------------------------------------------------------------------ 4: an app added in a second tab
await step(`4. ${A} adds an app in a SECOND TAB (its account's name typed under "Add an app" there, then "Add"): in the FIRST tab it stands at the end of the last page once the account's file is read again, and nothing is kept or written here for it (NOT RUN (written by reading))`, async () => {
    await toFront();
    const before = { ...(await homeState()), screens: await screensOf(page) };
    const added = spare()[1];
    const second = await context.newPage();
    await second.goto(`${HOME}/`);
    await second.waitForFunction((who) => window.__home?.account === who, A, { timeout: T });
    await toFront(second);
    const t2 = targetOf(second);
    need(same(await screensOf(second), before.screens), `the second tab shows ${JSON.stringify(await screensOf(second))}, not the layout as the first has it`);
    const from = heard.length;
    need(await t2.add(added), `the second tab: "${added}" typed under "Add an app", then "Add", did not make it one of the account's apps: the row says "${words(await second.locator("#add-app-said").innerText().catch(() => ""))}"`);
    // (THE ACCOUNT'S LIST IS ONE OF ITS SETTINGS: the second tab writes the account's file for it, once.)
    await until("the second tab's one write of the settings file, for the app it added", async () => {
        const s = (await homeState(second)).settings;
        return writes(second, from).length === 1 && s?.synced === true && s.unwritten === false;
    });
    // (THE FIRST TAB: nothing is pressed in it. What the second tab wrote is another device's change, as far as this
    // page can tell: it is here when the account's file is read again, as it is when the person comes back to this
    // page (`syncSettings`, asked for by the walk).)
    const want = [...before.screens.slice(0, -1), [...before.screens.at(-1), added]];
    await page.evaluate(() => window.__home.syncSettings());
    await until(`${added} at the end of the last page in the first tab, once the account's file is read again`, async () => same(await screensOf(page), want)).catch(async (e) => {
        throw new Error(`${e.message}; the first tab shows ${JSON.stringify(await screensOf(page))}; wanted ${JSON.stringify(want)}`);
    });
    const now = await homeState();
    need(now.doc === before.doc, "the first tab was loaded again");
    need(now.kept === before.kept && same(now.settings.values.launcher, before.settings.values.launcher) && now.settings.unwritten === false, "an app that came was handed to be kept: the layout in the settings changed with no arranging");
    need(writes(page, from).length === 0, `the first tab's dock asked for a write of the settings file: ${said(writes(page, from))}; nothing was expected`);
    const there = writes(second, from);
    await shot("second-tab");
    mine = [...mine, added];

    // ANOTHER OF THE PERSON'S DEVICES ARRANGES THE APPS (the second tab: its settings are its own page's, and what it
    // writes is the account's file). HERE, when the account's file is read again (as it is when the person comes back
    // to this page: `syncSettings`, asked for by the walk), the WHOLE layout is the other's; nothing is kept or
    // written here for it.
    const mineWas = await homeState();
    const wrote = heard.length;
    const order2 = await swapFirstTwo(t2, 2);
    need(await pressOn(t2, "#done", `the second tab: "Done"`), `"Done" could not be pressed in the second tab`);
    await until("the second tab's one write of the settings file", async () => {
        const s = (await homeState(second)).settings;
        return writes(second, wrote).length === 1 && s?.synced === true && s.unwritten === false;
    });
    const theirs = await screensOf(second);
    need(!same(await screensOf(page), theirs), "the first tab shows the other's layout before the account's file was read again here: nothing was arranged there");
    await page.evaluate(() => window.__home.syncSettings());
    await until("the other device's layout here, once the account's file is read again", async () => same(await screensOf(page), theirs)).catch(async (e) => {
        throw new Error(`${e.message}; here: ${JSON.stringify(await screensOf(page))}; there: ${JSON.stringify(theirs)}`);
    });
    const mineNow = await homeState();
    need(mineNow.doc === mineWas.doc && mineNow.kept === mineWas.kept && writes(page, wrote).length === 0 && mineNow.settings.unwritten === false, `the first tab kept ${mineNow.kept - mineWas.kept} layout(s) and asked ${writes(page, wrote).length} write(s) when it took the other device's layout`);
    await second.close();
    return `${added}: last of the last page in the first tab, its file read again (same document, it wrote nothing, nothing kept); the second tab's dock asked: ${said(there)}; then the second tab put ${order2.join(" before ")} and ended edit mode (one write): the first tab, its file read again, shows that whole layout, and kept and wrote nothing`;
});

// ------------------------------------------------------------------ 5: a reload
let left;
await step("5. after a reload the layout is as it was left: the pages, the folders and their names", async () => {
    left = { screens: await screensOf(page), folders: await page.evaluate(() => [...document.querySelectorAll('#track .slot[data-key^="f:"] .name')].map((name) => name.textContent)), settings: (await homeState()).settings.values.launcher };
    need(left.settings && left.screens.flat().length > 3 && !same(left.screens.flat(), (await homeState()).grid.apps), `nothing was arranged to look for (the icons stand in the order of the account's list): ${JSON.stringify(left)}`);
    const doc = (await homeState()).doc;
    await t.reload();
    need((await homeState()).doc !== doc, "the page was not loaded again");
    const now = { screens: await screensOf(page), folders: await page.evaluate(() => [...document.querySelectorAll('#track .slot[data-key^="f:"] .name')].map((name) => name.textContent)) };
    need(same(now.screens, left.screens) && same(now.folders, left.folders), `after the reload: ${JSON.stringify(now)}; before: ${JSON.stringify({ screens: left.screens, folders: left.folders })}`);
    return `${left.screens.length} screen(s), ${left.folders.length} folder(s) (${left.folders.join(", ") || "none"}), as left`;
});

// ------------------------------------------------------------------ 6: signed out, and in again
await step(`6. ${A} signs out and in again: the layout is as it was left`, async () => {
    // (A SECOND TAB stays open over the sign-out: its page is not loaded again, and the icons go from it by themselves.
    // The first tab's page IS loaded again on the way, and a new page has drawn nothing yet.)
    const other = await context.newPage();
    await other.goto(`${HOME}/`);
    await other.waitForFunction((who) => window.__home?.account === who, A, { timeout: T });
    await toFront(other);
    await other.locator("#track .slot .launch").first().waitFor({ state: "visible", timeout: T });
    const otherDoc = (await homeState(other)).doc;
    await openMe();
    await pressMenuRow(page, page.locator('#panel-me.open [data-do="sign-out"]:visible').first(), "the account's menu: Sign out");
    let leave = 0;
    await until("Home as nobody", async () => {
        if (hostOf(page) === `home.${root}` && (await homeState()).account === null && (await page.locator("#welcome:not([hidden])").isVisible())) return true;
        // (Where the sign-in page asks before it logs the dock out: its own button, once.)
        if (!leave && hostOf(page) === `supervisor.${root}` && (await page.locator("#leave-go").isVisible().catch(() => false))) leave += (await press(page, "#leave-go", "the sign-in page's question")) ? 1 : 0;
        return false;
    });
    need((await page.locator("#track .slot").count()) === 0, "icons of the account that signed out are still in the page");
    await until("the second tab as nobody, by itself", async () => (await homeState(other)).account === null);
    const otherNow = { doc: (await homeState(other)).doc, icons: await other.locator("#track .slot").count() };
    need(otherNow.doc === otherDoc, "the second tab was loaded again when the account signed out in the first: the walk cannot say what a page that stays does");
    need(otherNow.icons === 0, `${otherNow.icons} icon(s) of the account that signed out are still in the second tab's page, which was not loaded again`);
    await other.close();
    // (SIGN-OUT REMOVES KEYS, NOT DATA: the device's copy of the settings is still here, and nobody is shown it.)
    const copy = await page.evaluate(() => Object.entries(localStorage).filter(([key, text]) => key.startsWith("home.settings.") && Array.isArray(JSON.parse(text).values?.launcher?.pages)).map(([key]) => key));
    need(copy.length === 1, `signed out, the device's copies of settings that hold a layout: ${copy.join(", ") || "none"} (sign-out removes keys, not data)`);
    lastOpened = undefined;
    const asked = soft.asked.length;
    await press(page, page.getByText("Sign in", { exact: true }).first(), "Home, signed out");
    const back = await backAs(page, A);
    page = back.home;
    await toFront();
    const now = { screens: await screensOf(page), folders: await page.evaluate(() => [...document.querySelectorAll('#track .slot[data-key^="f:"] .name')].map((name) => name.textContent)) };
    need(same(now.screens, left.screens) && same(now.folders, left.folders), `signed in again: ${JSON.stringify(now)}; as left: ${JSON.stringify({ screens: left.screens, folders: left.folders })}`);
    await shot("signed-in-again");
    return `as left (${back.did.join(", ")}; the passkey: ${soft.asked.slice(asked).map((a) => a.op).join(", ") || "not asked"}); signed out, the device kept its copy and showed no icon`;
});

// ------------------------------------------------------------------ 7: another account in the same browser
await step(`7. ANOTHER ACCOUNT in the same browser (${B}, a new one) sees nothing of it: its own apps on one page, no folder, nothing kept; back as ${A}, the layout is there`, async () => {
    await openMe();
    const first = page;
    page = await signUp(first, B, () => pressMenuRow(first, first.locator('#panel-me.open [data-do="switch"]').first(), "the account's menu: Log in to another account"));
    await toFront();
    const other = await homeState();
    need(other.account === B, `Home is ${other.account}`);
    const shown = await screensOf(page);
    const own = other.grid.apps;
    need(same(shown, [own]) && (await page.locator('#track .slot[data-key^="f:"]').count()) === 0 && (other.settings.values.launcher ?? null) === null, `${B} sees ${JSON.stringify(shown)} and its settings hold the layout ${JSON.stringify(other.settings.values.launcher ?? null)}; its own apps are ${JSON.stringify(own)}: one page in its list's order, no folder, nothing kept`);
    await shot("another-account");
    // (Back as the first: the menu's row for the account this device knows.)
    await openMe();
    lastOpened = undefined;
    await pressMenuRow(page, page.locator(`#panel-me.open [data-switch="${A}"]`).first(), `the account's menu: ${A}`);
    const back = await backAs(page, A);
    page = back.home;
    await toFront();
    const now = { screens: await screensOf(page), folders: await page.evaluate(() => [...document.querySelectorAll('#track .slot[data-key^="f:"] .name')].map((name) => name.textContent)) };
    need(same(now.screens, left.screens) && same(now.folders, left.folders), `back as ${A}: ${JSON.stringify(now)}; as left: ${JSON.stringify({ screens: left.screens, folders: left.folders })}`);
    return `${B}: ${own.length} icons on one page, nothing kept; ${A}'s copy stays on the device and its layout is back (${back.did.join(", ")})`;
});

// ------------------------------------------------------------------ a device set to reduce motion
if (!NARROW && !OWN) {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await calm(targetOf(page));
    await page.emulateMedia({ reducedMotion: "no-preference" });
}
check(errors.length === 0, `no error in the page to the end ${errors.join(" | ")}`);
await finish();
