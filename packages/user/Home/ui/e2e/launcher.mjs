// launcher.mjs: HOME'S HOME SCREEN ON A CHAIN, AS ONE NEW PERSON MEETS IT. The account's apps are icons on screens that
// are swiped, with folders and a mode in which they are moved (src/launcher.tsx); what is shown is the App Store's own
// word, live, and the order is one of the account's settings.
//
//   1. the person signs up by the host's invitation and is in Home; the home screen is up, by the bar's Home where a
//      welcome put a page in front;
//   2. THE STEPS OF launcher-steps.mjs, the same that are walked on the dummy hooks (launcher-mock.mjs), here on the
//      account's real apps: at 1280 `wide` (tip, click, long-press, drag, folders, pages, the keyboard, search, the
//      App Store's icon and its list, Add, Remove, no network), at 390 `phone` (swipes, the injected finger in
//      Chromium, a folder on the phone's screen); then the look, light and dark;
//   3. WHAT IS KEPT, AND WHEN: nothing while icons are moved (not the settings, not their file); at the end of edit
//      mode the layout is in the account's settings at once and its file is written ONCE, with no prompt of the
//      passkey; what the write cost in fuel is said;
//   4. an app added in a SECOND TAB stands at the end of the last page here by itself, and nothing is kept for it;
//      and what the second tab arranges (another device, as far as this page can tell) is the layout here once the
//      account's file is read again: the whole of it;
//   5. after a reload the layout is as it was left;
//   6. after signing out and in again it is as it was left;
//   7. ANOTHER ACCOUNT in the same browser sees nothing of it: its own apps on one page; back as the first, the
//      layout is there.
//
// One engine and ONE SIZE a run (VIEW); with no VIEW, 1280x900 and then 390x844, one after the other. WebKit is
// Playwright's WebKit with a software passkey (Vault e2e/soft-passkey.mjs): NOT Safari. A finger is Chromium's
// injected one; WebKit takes none.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [WALK_BROWSER=webkit] [VIEW=1280x900] [SHOTS=<dir>]
//   [PLAYWRIGHT_CORE=<dir>] [CHROME=<executable>]
//       node with-proxy.mjs launcher.mjs <https-port>
// ./with-proxy.mjs brings up the walks' proxy (./walk-proxy.mjs) for the run, stops it when the walk has ended, and
// sets what the walk reads of it:
//   WALK_BLOCK=<the file the proxy reads: the hosts it refuses, a line each; "*": all> and, WebKit:
//   WALK_PROXY=http://127.0.0.1:<port>; Chromium: WALK_RELAYS="*=<port>,appstore.<host>=<port>" (the proxy's relays)
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { atRest, menuDrawnForGood, press as pressByTheLibrary, reds } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../Supervisor/ui/e2e/first-contact.mjs";
import { filed } from "./filed.mjs";
import { badgesShown, calm, icon, intoSight, look, order, phone, pressOn, screensOf, seen, toScreenOf, until as untilIn, wide } from "./launcher-steps.mjs";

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
const STORE_APP = "appstore", DOCK_APP = "home";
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
    need(relays["*"] && relays[`${STORE_APP}.${host}`], `WALK_RELAYS does not name a relay for every host ("*") and one for ${STORE_APP}.${host}: "${process.env.WALK_RELAYS ?? ""}"`);
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    const only = `--host-resolver-rules=MAP ${STORE_APP}.${host} 127.0.0.1:${relays[`${STORE_APP}.${host}`]}, MAP ${host} 127.0.0.1:${relays["*"]}, MAP *.${host} 127.0.0.1:${relays["*"]}, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`;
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
/** What a tab's dock asked of the store's plugin from the `from`-th request heard: its calls and the live queries it opened. */
const askedOfStore = (tab, from = 0) => heard.slice(from).filter((m) => m.tab === tab && m.app === STORE_APP && (m.action === "live" || m.action === "call"));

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
            store: window.__home?.store ?? null,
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
    await p.waitForFunction(() => window.__home?.store?.read === true && !document.getElementById("launcher-root").hidden && document.querySelector("#track .slot"), null, { timeout: T });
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
            if (st.active || (decidedAt && Date.now() - decidedAt > 15000) || (st.store?.read && (await p.locator("#desktop:not([hidden])").isVisible().catch(() => false)))) home = p;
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
 * account ("Log in as", the passkey's, after a sign-out; "Continue as" otherwise), the switching page's own button
 * (a press of it may not be taken: the page turns its button off for a second whenever its window is shown or given
 * the focus (Supervisor ui/src/sign-in/switch.ts, `settle`); it is pressed again, at most three times), the vault's.
 * The page that is Home as `name`.
 */
const backAs = async (tab, name) => {
    const did = [];
    let acted = "", rows = 0, switches = 0;
    for (const end = Date.now() + 150000; ; ) {
        for (const p of context.pages()) if (!p.isClosed() && hostOf(p) === `home.${root}` && (await homeState(p)).account === name && (await homeState(p)).store?.read) return { home: p, did };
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

// ------------------------------------------------------------------ what the store's own service says, asked apart from the browser
const storeSays = (query) =>
    new Promise((resolve, reject) => {
        const asking = https.request({ method: "POST", host: "127.0.0.1", port: Number(port), servername: `${STORE_APP}.${host}`, path: "/graphql", ca: fs.readFileSync(path.join(ca, "ca.pem")), headers: { Host: `${STORE_APP}.${root}`, "Content-Type": "application/graphql" } }, (reply) => {
            let text = "";
            reply.on("data", (chunk) => (text += chunk));
            reply.on("end", () => {
                try {
                    const answer = JSON.parse(text);
                    if (!answer.data || answer.errors) throw new Error("no data");
                    resolve(answer.data);
                } catch {
                    reject(new Error(`the store's service answered ${reply.statusCode}: ${text.slice(0, 200)}`));
                }
            });
        });
        asking.on("error", (e) => reject(new Error(`the store's service could not be asked: ${e.message}`)));
        asking.end(query);
    });

// ------------------------------------------------------------------ what the shared steps need of Home on a chain
/** The apps the store lists, as its service says them: account, name, one line. */
let listed = [];
/** And every app the walk has a name for: those, and the account's own that the list does not show (the store's word of each: `app`). */
let named = [];
/** `t`, for a page that is Home as the account (launcher-steps.mjs says what each is). */
const targetOf = (p, extra = {}) => {
    const names = Object.fromEntries(named.map((card) => [card.account, card.name]));
    const lines = Object.fromEntries(named.filter((card) => card.line).map((card) => [card.account, card.line]));
    const t = {
        page: p,
        engine: ENGINE,
        check,
        errors,
        store: STORE_APP,
        names: { [STORE_APP]: "App Store", ...names },
        lines,
        picture: (name) => shot(name, p),
        keeps: () => p.evaluate(() => window.__home.launcher.kept),
        isOpen: (app) => untilIn(p, (app) => window.__home?.active === app && !!document.querySelector("#stage iframe.on"), app),
        anyOpen: () => p.evaluate(() => (window.__home?.active ?? null) !== null || !document.getElementById("store-screen").hidden),
        back: async () => {
            await toFront(p);
            return true;
        },
        storeOpen: async () => (await untilIn(p, () => !document.getElementById("store-screen").hidden)) && Boolean(await seen(t, "#store-list .store-row", "the store's first row")) && (await p.evaluate(() => document.querySelector("#here b")?.textContent)) === t.names[STORE_APP],
        addInStore: async (app) => (await intoSight(t, `[data-store-app="${app}"] .app-add`)) && (await pressOn(t, `[data-store-app="${app}"] .app-add`, `"Add" beside ${t.names[app]}`)) && (await untilIn(p, (app) => document.querySelector(`[data-store-app="${app}"] .app-open`)?.textContent === "Open", app)),
        storeBack: async () => (await pressOn(t, "#store-back", `the way back ("Home")`)) && (await untilIn(p, () => !document.getElementById("launcher-root").hidden)),
        // (The store's own word: the account's apps no longer have it, and the store's list offers "Add" beside it again.)
        removed: (app) => untilIn(p, (app) => !window.__home.store.apps.includes(app) && document.querySelector(`[data-store-app="${app}"] .app-add`)?.textContent === "Add", app),
        // (NO NETWORK: every connection of the browser's is cut and refused at the walk's proxy, as live.mjs does it; the launcher then offers no "Remove".)
        offline: async (on) => {
            fs.writeFileSync(BLOCK, on ? "*\n" : "");
            const fits = await p
                .waitForFunction((on) => document.querySelectorAll("#me .fuel.off").length > 0 === on, on, { timeout: T })
                .then(() => true, () => false);
            check(fits, on ? "with every connection cut the bar's fuel mark loses its green" : "connected again, the bar's fuel mark is green by itself");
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
let mine = [];
await step(`1. ${A} signs up by the host's invitation and is in Home: the home screen shows the account's apps as the store says them, and the App Store`, async () => {
    await page.goto(`${HOME}/`);
    const first = page;
    page = await signUp(first, A, () => press(first, first.getByText("Sign in", { exact: true }).first(), "Home, signed out"));
    await toFront();
    listed = (await storeSays('{ apps(first: 64, category: "", search: "") { edges { node { account name line } } } }')).apps.edges.map((edge) => edge.node);
    need(listed.length > 3, `the store's service lists ${listed.length} app(s): the walk needs more`);
    const st = await homeState();
    mine = st.store.apps;
    const shown = await order(page);
    need(same(shown, mine.includes(STORE_APP) ? mine : [...mine, STORE_APP]), `the icons are ${JSON.stringify(shown)}; the dock holds ${JSON.stringify(mine)} as the store's word, and the App Store comes last where it is not among them`);
    named = [...listed];
    for (const app of mine.filter((app) => !listed.some((card) => card.account === app))) {
        const card = (await storeSays(`{ app(account: "${app}") { card { account name line } } }`)).app?.card;
        if (card) named.push(card);
        else {
            // (One of the account's apps that the store has no page for: called what the dock itself calls it.)
            const name = words(await page.evaluate((app) => window.__home.appNames[app] ?? "", app));
            if (name) named.push({ account: app, name, line: "", byMenu: true });
        }
    }
    const unnamed = mine.filter((app) => !named.some((card) => card.account === app && card.name));
    need(unnamed.length === 0, `the store's service gives no name for ${unnamed.join(", ")}: the walk cannot say what their icons should be called`);
    await shot("first");
    return `${mine.length} apps of the account's (${mine.join(", ")})${mine.includes(STORE_APP) ? ", the App Store among them" : " and the App Store"}; the store lists ${listed.length}${named.some((card) => card.byMenu) ? `; the store has no page for ${named.filter((card) => card.byMenu).map((card) => card.account).join(", ")}: named as the bar's menu names them` : ""}`;
});

// (The steps move, group and page icons: they need a row of apps. A new account that has fewer adds more, as a person
// does: the App Store's icon, then "Add" beside each. Two listed apps are left: one for the steps, one for the second tab.)
const WANTED = NARROW ? 6 : 12;
const spare = () => listed.map((card) => card.account).filter((app) => app !== STORE_APP && !mine.includes(app));
await step(`the account has apps enough to arrange (${WANTED}), and the store lists more to add`, async () => {
    const add = spare().slice(0, Math.max(0, WANTED - mine.length));
    if (add.length) {
        const t0 = targetOf(page);
        need((await toScreenOf(t0, STORE_APP)) && (await pressOn(t0, icon(STORE_APP), "the App Store's icon")), "the App Store's icon could not be pressed");
        need(await t0.storeOpen(), "the App Store's icon did not bring the store's list");
        for (const app of add) need(await t0.addInStore(app), `"Add" beside ${app} did not make it one of the account's apps`);
        need(await t0.storeBack(), `the way back ("Home") from the store's list did not bring the home screen`);
    }
    // (Each is an icon at once, where the store's word of the account's apps puts it; nothing is loaded again.)
    const now = await until("the apps that were added, as icons, in the order of the store's word", async () => {
        const st = await homeState();
        const shown = await order(page);
        return add.every((app) => st.store.apps.includes(app)) && same(shown, st.store.apps.includes(STORE_APP) ? st.store.apps : [...st.store.apps, STORE_APP]) && st.store.apps;
    });
    mine = now;
    need(spare().length >= 2, `the store lists ${spare().length} app(s) the account has not: two are needed (one for the steps, one for the second tab)`);
    need(mine.filter((app) => app !== STORE_APP).length >= (NARROW ? 5 : 8), `the account has ${mine.length} apps: too few to walk`);
    return add.length ? `added ${add.join(", ")} in the store's list: each is an icon; ${mine.length} apps now` : "it had them";
});

// ------------------------------------------------------------------ 2: the shared steps, and the look
const prompts = soft.asked.length;
const writesBefore = heard.length;
const t = targetOf(page, { start: mine.includes(STORE_APP) ? mine : [...mine, STORE_APP], addable: spare()[0] });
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
await step("3. WHAT IS KEPT, AND WHEN: while icons are moved, nothing (the settings and their file are as they were); at the end of edit mode the layout is in the account's settings at once, and the file is written once, with no prompt of the passkey", async () => {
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
    const fuelWas = await page.evaluate(() => window.__home.fuelNow());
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
    const fuelNow = await page.evaluate(() => window.__home.fuelNow());
    const cost = fuelWas && fuelNow ? BigInt(fuelWas.balance) - BigInt(fuelNow.balance) : null;
    await shot("kept");

    // A WRITE THAT CANNOT BE MADE (every connection cut, then an end of edit mode): the layout is in the device's copy,
    // unwritten; with the network back, the next end of edit mode writes the file, once, with what both arranged.
    await t.offline(true);
    const fromOff = heard.length;
    const offOrder = await swapFirstTwo();
    need(same(await badgesShown(page), []), `with no network ${(await badgesShown(page)).length} icon(s) have a badge in edit mode: "Remove" is offered`);
    await pressOn(t, "#done", `"Done"`);
    const off = await homeState();
    // (The account's copy on this device, under the name the dock keeps it by on this network: filed.mjs.)
    const copy = await page.evaluate((key) => JSON.parse(localStorage.getItem(key) ?? "{}").values?.launcher?.pages?.[0] ?? [], await filed(page, `home.settings.v1.${A}`));
    need(same(keptFirst(off), offOrder) && same(copy.slice(0, 2).map(keyOf), offOrder), `with no network the account's settings hold ${JSON.stringify(off.settings.values.launcher?.pages?.[0])} and the device's copy ${JSON.stringify(copy)} after "Done"; the screen's first two are ${offOrder.join(", ")}`);
    await until("the write that cannot be made, tried and over", async () => {
        const s = (await homeState()).settings;
        return s?.unwritten === true && s.synced === false;
    });
    const triedOff = writes(page, fromOff).length;
    need(triedOff <= 1, `with no network the write was asked for ${triedOff} times: ${said(writes(page, fromOff))}`);
    // (THE STORE'S LIST WITH NO NETWORK: what it last showed, or its reason; "Add" is not offered.)
    need((await toScreenOf(t, STORE_APP)) && (await pressOn(t, icon(STORE_APP), "the App Store's icon, with no network")), "the App Store's icon could not be pressed");
    need(await untilIn(page, () => !document.getElementById("store-screen").hidden), "with no network the App Store's icon did not bring the store's list");
    const offered = await page.evaluate(() => ({ rows: document.querySelectorAll("#store-screen .store-row").length, cant: document.querySelectorAll("#store-screen .item.cant").length, add: [...document.querySelectorAll("#store-screen [data-add]")].filter((button) => button.getClientRects().length).length }));
    need(offered.add === 0 && offered.rows + offered.cant > 0, `with no network the store's list offers "Add" ${offered.add} time(s) (${offered.rows} rows, ${offered.cant} reason)`);
    need(await t.storeBack(), `the way back ("Home") from the store's list did not bring the home screen`);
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
    return `nothing kept or written at the drop; at "Done" the settings hold the layout and ONE write of the file followed (${Math.round(fileNow.length / 2)} sealed bytes), no prompt; the write took ${cost === null ? "(fuel not said)" : `${cost} of the fuel's smallest unit, of ${fuelNow.capacity}`}; with no network "Done" left the layout on the device, unwritten (the write was asked for ${triedOff} time(s) and not made), the store's list offered no "Add" (${offered.rows} rows, ${offered.cant} reason), and the next end of edit mode wrote the file once; in the steps before, ${stepsWrote} write(s) of the file were asked for${offline}`;
});

// ------------------------------------------------------------------ 4: an app added in a second tab
await step(`4. ${A} adds an app in a SECOND TAB (the App Store's icon there, then "Add"): in the FIRST tab it stands at the end of the last page by itself, and nothing is kept for it`, async () => {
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
    need((await toScreenOf(t2, STORE_APP)) && (await pressOn(t2, icon(STORE_APP), "the second tab: the App Store's icon")), "the App Store's icon could not be pressed in the second tab");
    need(await t2.storeOpen(), "the second tab: the store's list did not come up");
    need(await t2.addInStore(added), `the second tab: "Add" beside ${added} did not make it one of the account's apps`);
    // (THE FIRST TAB: nothing is pressed in it.)
    const want = [...before.screens.slice(0, -1), [...before.screens.at(-1), added]];
    await until(`${added} at the end of the last page in the first tab, by itself`, async () => same(await screensOf(page), want)).catch(async (e) => {
        throw new Error(`${e.message}; the first tab shows ${JSON.stringify(await screensOf(page))}; wanted ${JSON.stringify(want)}`);
    });
    const now = await homeState();
    need(now.doc === before.doc, "the first tab was loaded again");
    need(now.kept === before.kept && same(now.settings.values.launcher, before.settings.values.launcher) && now.settings.unwritten === false, "an app that came was handed to be kept: the settings changed with no arranging");
    need(askedOfStore(page, from).length === 0 && writes(page, from).length === 0, `the first tab's dock asked: ${said([...askedOfStore(page, from), ...writes(page, from)])}; nothing was expected`);
    const there = askedOfStore(second, from);
    await shot("second-tab");
    mine = [...mine, added];

    // ANOTHER OF THE PERSON'S DEVICES ARRANGES THE APPS (the second tab: its settings are its own page's, and what it
    // writes is the account's file). HERE, when the account's file is read again (as it is when the person comes back
    // to this page: `syncSettings`, asked for by the walk), the WHOLE layout is the other's; nothing is kept or
    // written here for it.
    const mineWas = await homeState();
    const wrote = heard.length;
    need(await t2.storeBack(), `the second tab: the way back ("Home") from the store's list did not bring the home screen`);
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
    return `${added}: last of the last page in the first tab (same document, it asked nothing, nothing kept); the second tab's dock asked the store: ${said(there)}; then the second tab put ${order2.join(" before ")} and ended edit mode (one write): the first tab, its file read again, shows that whole layout, and kept and wrote nothing`;
});

// ------------------------------------------------------------------ 5: a reload
let left;
await step("5. after a reload the layout is as it was left: the pages, the folders and their names", async () => {
    left = { screens: await screensOf(page), folders: await page.evaluate(() => [...document.querySelectorAll('#track .slot[data-key^="f:"] .name')].map((name) => name.textContent)), settings: (await homeState()).settings.values.launcher };
    need(left.settings && left.screens.flat().length > 3 && !same(left.screens.flat(), ((apps) => (apps.includes(STORE_APP) ? apps : [...apps, STORE_APP]))((await homeState()).store.apps)), `nothing was arranged to look for (the icons stand in the store's order): ${JSON.stringify(left)}`);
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
    const own = other.store.apps.includes(STORE_APP) ? other.store.apps : [...other.store.apps, STORE_APP];
    need(same(shown, [own]) && (await page.locator('#track .slot[data-key^="f:"]').count()) === 0 && (other.settings.values.launcher ?? null) === null, `${B} sees ${JSON.stringify(shown)} and its settings hold the layout ${JSON.stringify(other.settings.values.launcher ?? null)}; its own apps are ${JSON.stringify(own)}: one page in the store's order, no folder, nothing kept`);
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
