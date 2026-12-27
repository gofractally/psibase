// figures.mjs: THE ACCOUNT'S FUEL AND BALANCE IN THE DOCK, AS A PERSON SEES THEM, AND SEES THEM MOVE. The bar's fuel
// mark and the two lines of the account's menu are each the answer of ONE LIVE QUERY of its app's plugin (Resources:
// `fuel`; the wallet: `balancesOf`, `tokens`): the dock asks once, the plugin answers again when the figure changes,
// and nothing is read a second time, on a clock or otherwise.
//
//   1. a person signs up by the host's invitation and is in Home;
//   2. the bar shows their fuel mark; the menu, opened by its button, shows the fuel line and the balance, which is
//      what a new account is given; each came by ONE live query, and none of the calls the dock made before (`fuel`,
//      `token`, `balances`) was made; `window.__home.fuelNow()` gives the four fields other walks read;
//   3. THE PERSON PAYS FOR A TRANSACTION (adds an app, by the store's "Add" on Home's front page): the bar's mark
//      moves by itself;
//   4. the treasury refills the tank while the menu is open: the menu's line and the bar's mark move by themselves;
//   5. ANOTHER ACCOUNT PAYS THE PERSON while the menu is open: the menu's balance moves by itself, by what was sent.
//      (What a stranger sends WAITS until the person accepts it, unless they let the token in: so the person first
//      opens the Wallet by the menu's own balance row and turns on the token's own switch there, as a person does.)
//   6. in ANOTHER TAB the person goes to "Log in to another account" and a second account is made there: this tab
//      becomes the second account's WITHOUT BEING LOADED AGAIN; at no moment does it show the second account a
//      figure of the first; the second account's own figures come, each by ONE query opened anew (the queries of
//      the first account are stopped and their channels closed);
//   7. the second account's tank is refilled: this tab's fuel, now theirs, moves as in 4;
//   8. back to the first account by its row in this tab's own menu ("Switch account"): the first account's own
//      figures again, and nothing of the second's shown to it. (Chromium switches in a window of its own and this
//      page stays; Playwright's WebKit by a visit, and Home is loaded again: said, and then only what Home shows
//      at the end is held.)
//
// "BY ITSELF": the walk waits on the figure as it is drawn, with a limit, and presses nothing meanwhile. THE DOCK'S
// REQUESTS ARE COUNTED WHERE THE SUPERVISOR'S FRAME HEARS THEM (every message of a `dock/<app>` channel from the
// dock's page): from a figure's first answer to its move there is no call `fuel`, `token` or `balances` and no query
// of the two apps opened again; and the page is the same document throughout (2 to 8).
//
// A TANK IS SHOWN IN WHOLE PERCENT, so one small payment moves the figure only from an exact percent: before the
// person pays, the walk fills the tank from the treasury to the next whole percent (itself a refill the dock must
// show: step 4's own, where it is needed before step 3).
//
// One engine and one size a run. Presses are made where the thing is drawn: one that is not in the window, or that
// something is drawn over, is a RED. WebKit is Playwright's WebKit with a software passkey (Vault
// e2e/soft-passkey.mjs): NOT Safari. IT IS RUN ON AN lvh.me-SHAPED NAME, NEVER *.localhost: to WebKit every
// *.localhost host is a site of its own, and the sign-up's last step (from the vault's window into Home) does not
// end there (seen 2026-12-18: step 1 of this walk and of settings.mjs, red on homelive.localhost, held on
// homelive.lvh.me; Chromium holds on both).
//
// FAULTS IT IS KNOWN TO CATCH, each planted in the package installed on the chain (2026-12-18):
//   Home, the fuel's query never opened (main.ts `openFigures`)                                   -> 2
//   Home, the balance of the account before left standing when the account changes (`start`)      -> 6
//   Home, the old call made again after each answer (hooks-live.ts, `fuel` asked of the plugin)    -> 2
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> PSIBASE=<the psibase command line> CHAIN_DIR=<the chain's
//   directory: its socket and psi-token> [WALK_BROWSER=webkit] [VIEW=1280x800] [SHOTS=<dir>]
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//   [WALK_PROXY=http://127.0.0.1:<port>: in WebKit, a proxy that takes the chain's names to the node, where no name
//   server is asked; Chromium is launched knowing the chain's names as this machine and no other name at all]
//       node figures.mjs <https-port>
// With that proxy brought up for the run, and stopped after it (./with-proxy.mjs, which sets WALK_PROXY in WebKit):
//       node with-proxy.mjs figures.mjs <https-port>
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import path from "node:path";
import { createRequire } from "node:module";
import { atRest, menuDrawnForGood, press as pressByTheLibrary, reds } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../Supervisor/ui/e2e/first-contact.mjs";
import { chainTool } from "./chain-tool.mjs";

const port = process.argv[2];
const lacking = ["PSIBASE_HOST", "PSIBASE_CA", "PSIBASE", "CHAIN_DIR"].filter((name) => !process.env[name]);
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
/** How long a figure is waited for once what moves it is on the chain. */
const MOVES_IN = 30000;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const HOME = `https://home.${root}`;
const FUEL_APP = "vserver", WALLET_APP = "tokens";
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// (Free names: four characters or more, with a digit.)
const A = `fa${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const B = `fb${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const tag = `[${ENGINE} ${VIEW}]`;
const { fuel: refill, give } = chainTool({ cli: process.env.PSIBASE, chainDir: process.env.CHAIN_DIR, host });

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
    if (shots) await p.screenshot({ path: `${shots}/figures-${ENGINE}-${VIEW}-${String(++shotN).padStart(2, "0")}-${name}.png` }).catch(() => {});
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
        if (shots) for (const p of context?.pages() ?? []) await p.screenshot({ path: `${shots}/figures-fail-${ENGINE}-${VIEW}-${failed}-${n++}.png` }).catch(() => {});
        for (const p of context?.pages() ?? []) console.log(`     at ${p.url().slice(0, 200)}: "${words(await p.locator("body").innerText().catch(() => "")).slice(0, 500)}"`);
        await finish();
    }
};

// ------------------------------------------------------------------ the browser
// (WALK_PROXY, in WebKit: where no name server is to be asked for the chain's names, a proxy on this machine that
// takes the browser's connections to them to the node. The browser's own TLS goes through it untouched. Chromium is
// told the names itself, below.)
const proxied = process.env.WALK_PROXY ? { proxy: { server: process.env.WALK_PROXY } } : {};
if (ENGINE === "webkit") {
    browser = await pw.webkit.launch({ headless: true });
    context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: W, height: Hh }, ...proxied });
    await firstContact(context, "webkit");
} else {
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    // (THE CHAIN'S NAMES ARE THIS MACHINE AND NO OTHER NAME IS ANY ADDRESS, as lib.mjs launches it: what the browser
    // asks for by itself, of its maker's hosts, is not looked up and goes nowhere.)
    const only = `--host-resolver-rules=MAP ${host} 127.0.0.1, MAP *.${host} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`;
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
// A DIAGNOSTIC, AND NOTHING THE WALK CHECKS: WHICH EVENT TURNS "Switch to" OFF. On the supervisor's switching page
// (`/switch.html`, the page itself and no frame) every window focus, blur and pageshow, every visibilitychange of the
// document, and every mousedown, mouseup and click (heard first, at the document) is one line of `window.__switchLog`:
// ms since the page's load, the event, document.hasFocus(), document.visibilityState, what has the focus (tag#id),
// the event's target (its id), and whether #ask-switch is `disabled`. Each line is also handed to the walk as it is
// written (a page that took the press is gone before it could be read). Nothing is waited for, and nothing changed.
const switchLines = [];
await context.exposeBinding("__walkSwitch", (source, line) => void switchLines.push({ tab: source.page, line: String(line).slice(0, 300) }));
await context.addInitScript(() => {
    if (!window.location.hostname.startsWith("supervisor.") || window.parent !== window || !window.location.pathname.startsWith("/switch")) return;
    const log = (window.__switchLog = []);
    const note = (name, event) => {
        const at = document.activeElement;
        const line = `${Math.round(performance.now())} ms ${name}: hasFocus ${document.hasFocus()}, ${document.visibilityState}, active ${at ? `${at.tagName.toLowerCase()}#${at.id ?? ""}` : "none"}, target ${event?.target?.id ? `#${event.target.id}` : event?.target === window ? "window" : event?.target === document ? "document" : `(${event?.target?.tagName?.toLowerCase() ?? "?"})`}, #ask-switch disabled ${document.getElementById("ask-switch")?.disabled ?? "not there"}`;
        log.push(line);
        window.__walkSwitch?.(line);
    };
    for (const name of ["focus", "blur", "pageshow"]) window.addEventListener(name, (event) => note(`window ${name}`, event));
    document.addEventListener("visibilitychange", (event) => note("visibilitychange", event));
    for (const name of ["mousedown", "mouseup", "click"]) document.addEventListener(name, (event) => note(name, event), true);
});
/** The switching page's log (above), printed as it is: the page's own where the page is still there, else the lines it handed over. */
const printSwitchLog = async (w, what) => {
    const own = await w.evaluate(() => window.__switchLog ?? null).catch(() => null);
    const lines = own ?? switchLines.filter((one) => one.tab === w).map((one) => one.line);
    console.log(`     SWITCH LOG ${what} (${own ? "read from the page" : "the page is gone: the lines it handed over"}; ${lines.length} line(s))`);
    for (const line of lines) console.log(`       ${line}`);
};

/** The calls the dock made for the figures before they were live queries: none is made now, by any tab, ever. */
const OLD_CALLS = new Set(["fuel", "token", "balances"]);
const oldCalls = (from = 0) => heard.slice(from).filter((m) => m.action === "call" && (m.app === FUEL_APP || m.app === WALLET_APP) && OLD_CALLS.has(m.method));
/** The live queries a tab's dock opened of an app's plugin, from the `from`-th request heard. */
const opened = (app, tab, from = 0) => heard.slice(from).filter((m) => m.tab === tab && m.app === app && m.action === "live").length;
/**
 * How many live queries of an app's plugin a tab's dock has OPEN, of those it opened from the `from`-th request heard:
 * each `live` is one more, each `live-stop` one fewer, and a channel that is closed has none (the account changed).
 */
const openNow = (app, tab, from = 0) =>
    heard
        .slice(from)
        .filter((m) => m.tab === tab && m.app === app)
        .reduce((n, m) => (m.action === "live" ? n + 1 : m.action === "live-stop" ? Math.max(0, n - 1) : m.action === "close" ? 0 : n), 0);
const said = (list) => list.map((m) => `${m.action} ${m.app}${m.method ? `.${m.method}` : ""}`).join(", ") || "none";
/**
 * FROM A FIGURE'S ANSWER TO ITS MOVE, NOTHING IS ASKED AGAIN: none of the old calls, and no query of the two apps
 * opened anew by this tab's dock. `from`: how many requests had been heard when the move was started.
 */
const nothingAskedAgain = (from, what) => {
    const again = heard.slice(from).filter((m) => m.tab === page && (m.app === FUEL_APP || m.app === WALLET_APP) && (m.action === "live" || m.action === "call"));
    check(again.length === 0, `${what}: the dock asked again meanwhile: ${said(again)}`);
    check(oldCalls().length === 0, `the dock made the old calls: ${said(oldCalls())}`);
};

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
/** A row of the account's menu: looked for once the menu is drawn for good (the library's wait), then pressed the same way. */
const pressMenuRow = async (p, selector, what) => {
    await menuDrawnForGood(p, "#panel-me.open", "the account's menu");
    return pressRow(p, selector, what);
};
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
 * THE FIGURES AS THE DOCK DRAWS THEM NOW: the bar's mark (the one that is drawn: its title and how far it is filled),
 * what the account's button says of the fuel to somebody who cannot see it, the menu's two lines where the menu is
 * open, and what the dock holds (`window.__home`). `doc`: this document's own number, the same until it is loaded again.
 */
const figures = (p = page) =>
    p.evaluate(() => {
        const text = (node) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
        const seen = (node) => !!node && node.getClientRects().length > 0;
        const marks = [...document.querySelectorAll("#me .fuel")].filter(seen);
        const menu = seen(document.querySelector("#panel-me.open"));
        return {
            account: window.__home?.account ?? null,
            fuel: window.__home?.fuel ?? null,
            money: window.__home?.money ?? null,
            marks: marks.length,
            mark: marks[0]?.title ?? null,
            filled: marks[0]?.querySelector("i")?.style.width ?? null,
            label: document.getElementById("me")?.getAttribute("aria-label") ?? null,
            menu,
            fuelLine: menu && seen(document.getElementById("me-fuel")) ? text(document.getElementById("fuel-percent")) : null,
            moneyLine: menu && seen(document.getElementById("me-money")) ? text(document.querySelector("#me-money .name")) : null,
            doc: (window.__walkDoc ??= `${performance.timeOrigin}/${Math.random()}`),
        };
    });
/** The dock shows `percent` as the fuel everywhere it shows it (the menu's line where the menu is open). */
const showsFuel = (f, percent) => f.fuel === percent && f.marks === 1 && f.mark === `Fuel: ${percent}%` && f.filled === `${percent}%` && (f.label ?? "").includes(`fuel ${percent}%`) && (!f.menu || f.fuelLine === `${percent}%`);
const openMe = async () => {
    if (!(await page.locator("#panel-me.open").isVisible().catch(() => false))) await press(page, "#me", "the bar's account button", "end");
    await page.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
};
/**
 * A balance as the dock says it, "<amount> <the token's label>", taken apart: the amount in the token's smallest unit
 * (the digits, with the decimal places it is written with) and the label. Undefined: it is not said that way.
 */
const balanceOf = (shown) => {
    const m = /^(\d+)(?:\.(\d+))? (\S.*)$/.exec(shown ?? "");
    return m ? { units: BigInt(`${m[1]}${m[2] ?? ""}`), places: (m[2] ?? "").length, label: m[3] } : undefined;
};
/** The same balance `more` smallest units later, as the dock is to say it. */
const balanceAfter = (shown, more) => {
    const { units, places, label } = balanceOf(shown);
    const digits = String(units + BigInt(more)).padStart(places + 1, "0");
    return `${places ? `${digits.slice(0, -places)}.${digits.slice(-places)}` : digits} ${label}`;
};
/**
 * WHAT A NEW ACCOUNT IS GIVEN, as the sign-up service says it to anybody (`x-signup`'s `/status`: `gift`, in whole
 * tokens, and `unit`, the token's label): a new account's balance before anything else is done with it.
 */
const gift = () =>
    new Promise((resolve, reject) => {
        https
            .get({ host: "127.0.0.1", port: Number(port), servername: `x-signup.${host}`, path: "/status", ca: fs.readFileSync(path.join(ca, "ca.pem")), headers: { Host: `x-signup.${root}`, Accept: "application/json" } }, (reply) => {
                let text = "";
                reply.on("data", (chunk) => (text += chunk));
                reply.on("end", () => {
                    try {
                        const { gift, unit } = JSON.parse(text);
                        resolve({ amount: Number(gift), unit: String(unit) });
                    } catch {
                        reject(new Error(`the sign-up service's /status answered ${reply.statusCode}: ${text.slice(0, 200)}`));
                    }
                });
            })
            .on("error", (e) => reject(new Error(`the sign-up service's /status could not be asked: ${e.message}`)));
    });
/** `shown` is a new account's balance: the gift, in the token the service names. */
const isTheGift = async (shown) => {
    const [said, given] = [balanceOf(shown), await gift()];
    return !!said && Number(said.units) / 10 ** said.places === given.amount && said.label === given.unit;
};
/** The tank as the Resources plugin answers it now: whole numbers of the billing token's smallest unit. (A query of the walk's own: asked outside what is counted.) */
const tank = async () => {
    const before = heard.filter((m) => m.tab === page && m.app === FUEL_APP && m.action === "live-stop").length;
    const now = await page.evaluate(() => window.__home.fuelNow());
    check(now && now.enabled === true && Number.isInteger(now.token) && now.token > 0 && /^\d+$/.test(now.balance ?? "") && /^\d+$/.test(now.capacity ?? ""), `fuelNow() answered ${JSON.stringify(now)}: not { enabled: true, token, balance, capacity } with whole numbers`);
    // (Its own query is over, and heard to be, before anything is counted again.)
    await until("the walk's own query of the fuel is stopped", async () => heard.filter((m) => m.tab === page && m.app === FUEL_APP && m.action === "live-stop").length > before, 10000);
    const [have, full] = [BigInt(now.balance), BigInt(now.capacity)];
    check(full > 0n, `the tank has no top-up level (capacity ${now.capacity})`);
    return { have, full, percent: Number(have >= full ? 100n : (have * 100n) / full), token: now.token };
};
/** What the treasury must add for the tank to stand EXACTLY at the next whole percent above (0: it stands at one, or is full). */
const toNextPercent = ({ have, full }) => {
    if (have >= full) return 0n;
    const percent = (have * 100n) / full;
    // (At a whole percent already: one unit less would show one percent less.)
    if (percent > 0n && ((have - 1n) * 100n) / full < percent) return 0n;
    const level = ((percent + 1n) * full + 99n) / 100n;
    return level - have;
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

// ------------------------------------------------------------------ 1: a new person
await step(`1. ${A} signs up by the host's invitation and is in Home`, async () => {
    await page.goto(`${HOME}/`);
    const first = page;
    page = await signUp(first, A, () => press(first, first.getByText("Sign up / Sign in", { exact: true }).first(), "Home, signed out"));
    return `in Home as ${A}`;
});

// ------------------------------------------------------------------ 2: the figures are there
let own;
await step("2. the bar shows the fuel mark; the menu, by its button, the fuel line and the balance a new account is given; each by ONE live query, and none of the old calls", async () => {
    // (Nothing is pressed for the first answers: the dock watches the figures from its start as the account.)
    const first = await until("the bar's fuel mark and the dock's balance", async () => {
        const f = await figures();
        return typeof f.fuel === "number" && f.marks > 0 && f.money ? f : undefined;
    }, MOVES_IN);
    check(showsFuel(first, first.fuel), `the bar does not say the fuel in one way: ${JSON.stringify(first)}`);
    await inView(page, "#me .fuel:visible", "the bar's fuel mark");
    await openMe();
    const f = await until("the menu's two lines", async () => {
        const now = await figures();
        return now.fuelLine && now.moneyLine ? now : undefined;
    }, 10000);
    await inView(page, "#me-fuel", "the menu's fuel line");
    await inView(page, "#me-money", "the menu's balance");
    await shot("menu");
    check(showsFuel(f, f.fuel), `the menu and the bar do not say the same fuel: ${JSON.stringify(f)}`);
    check(f.moneyLine === f.money, `the menu's balance is "${f.moneyLine}", and the dock holds "${f.money}"`);
    check(await isTheGift(f.money), `the balance shown is "${f.money}"; a new account was given ${JSON.stringify(await gift())}`);
    const [fuels, moneys] = [opened(FUEL_APP, page), opened(WALLET_APP, page)];
    check(fuels === 1 && moneys === 1, `the dock opened ${fuels} live quer${fuels === 1 ? "y" : "ies"} of ${FUEL_APP} and ${moneys} of ${WALLET_APP}: one each was expected (heard: ${said(heard.filter((m) => m.tab === page && (m.app === FUEL_APP || m.app === WALLET_APP)))})`);
    check(oldCalls().length === 0, `the dock made the old calls: ${said(oldCalls())}`);
    own = await tank();
    check(own.percent === f.fuel, `fuelNow() says ${own.have} of ${own.full} (${own.percent}%), the bar says ${f.fuel}%`);
    return `fuel ${f.fuel}% (${own.have} of ${own.full}), "${f.money}"; one live query each, no call`;
});

/** The treasury fills the tank to the next whole percent while the menu is open, and the dock shows it by itself. What was shown. */
const refilledWhileOpen = async (who) => {
    await openMe();
    const was = await tank();
    const add = toNextPercent(was);
    if (add === 0n) return { was, now: was, add };
    const before = await figures();
    check(before.fuelLine === `${was.percent}%`, `the menu's fuel line says "${before.fuelLine}" for a tank at ${was.percent}%`);
    const from = heard.length;
    refill(who, Number(add));
    const want = was.percent + 1;
    await until(`the menu's fuel line and the bar's mark at ${want}%, by themselves, after the treasury added ${add} to the tank (they say ${JSON.stringify(await figures())})`, async () => {
        const f = await figures();
        return f.menu && f.fuelLine === `${want}%` && showsFuel(f, want);
    }, MOVES_IN);
    const after = await figures();
    check(after.doc === before.doc, "the page was loaded again");
    nothingAskedAgain(from, "the tank was refilled");
    return { was, now: await tank(), add };
};

// ------------------------------------------------------------------ 3: the person pays
await step(`3. ${A} pays for a transaction (adds an app by the store's "Add" on Home's front page): the bar's fuel moves by itself`, async () => {
    // (From a whole percent, so that one payment shows: the treasury fills to it first where it must.)
    const { now: start, add } = await refilledWhileOpen(A);
    check(start.have <= start.full, `the tank holds ${start.have}, above its top-up level ${start.full}: one payment would not show`);
    check(toNextPercent(start) === 0n, `the tank is not at a whole percent after the refill: ${start.have} of ${start.full}`);
    const before = await figures();
    check(showsFuel(before, start.percent), `before the payment the dock does not show ${start.percent}%: ${JSON.stringify(before)}`);
    // Home's front page, by the bar: the network's button, then its own first row.
    await press(page, "#net", "the bar's network button");
    await page.locator("#panel-net.open").waitFor({ state: "visible", timeout: T });
    await pressRow(page, page.locator('#panel-net.open [data-do="desktop"]:visible').first(), "the network's menu, Home's own page");
    await page.locator("#desktop:not([hidden])").waitFor({ state: "visible", timeout: T });
    await page.waitForFunction(() => window.__home?.store?.read === true, null, { timeout: T });
    // (The store's list is the screen behind the App Store's icon on the home screen.)
    await press(page, '#track .slot[data-key="appstore"] .launch', "the home screen, the App Store's icon");
    await page.locator("#store-screen:not([hidden])").waitFor({ state: "visible", timeout: T });
    // (The first app the store offers that is drawn in the window; a list longer than the window is scrolled to it, as a person does.)
    const adds = page.locator("#store-screen [data-add]:visible");
    await adds.first().waitFor({ state: "visible", timeout: T });
    let pick;
    for (let i = 0; i < (await adds.count()) && !pick; i++) if (inWindow(await adds.nth(i).boundingBox(), page.viewportSize())) pick = adds.nth(i);
    if (!pick) {
        pick = adds.first();
        await pick.scrollIntoViewIfNeeded();
    }
    const app = await pick.getAttribute("data-add");
    const from = heard.length;
    await press(page, pick, `the store's list behind the App Store's icon, ${app}`);
    await page.locator(`#track .slot[data-key="${app}"]`).first().waitFor({ state: "attached", timeout: T });
    // (Less than before, said the same everywhere: how much less is what the transaction cost, which the tank says below.)
    const after = await until(`the bar's fuel mark under ${start.percent}%, by itself, after ${A} paid for adding ${app}`, async () => {
        const f = await figures();
        return typeof f.fuel === "number" && f.fuel < start.percent && showsFuel(f, f.fuel) ? f : undefined;
    }, MOVES_IN).catch(async (e) => {
        // (What a query opened NOW is answered tells whose the fault is: the same figure, and nothing was paid; another, and the open query was not answered again.)
        const shown = await figures();
        const anew = await tank().catch((why) => ({ failed: String(why?.message ?? why) }));
        throw new Error(`${e.message}; the dock shows ${JSON.stringify(shown)}; a query of the fuel opened now is answered ${anew.failed ?? `${anew.have} of ${anew.full} (${anew.percent}%)`}; before the payment it was ${start.have} of ${start.full}`);
    });
    check(after.doc === before.doc, "the page was loaded again");
    nothingAskedAgain(from, `${A} paid for a transaction`);
    await shot("paid");
    const paid = await tank();
    check(paid.have < start.have && paid.percent === after.fuel, `the bar says ${after.fuel}% after the payment; fuelNow() says ${paid.have} of ${paid.full} (${paid.percent}%), and before it ${start.have}`);
    return `${add ? `filled by ${add} to ${start.percent}% first; ` : ""}added ${app}: ${start.percent}% → ${after.fuel}% (it cost ${start.have - paid.have} of the tank's ${paid.full}), nothing asked again`;
});

// ------------------------------------------------------------------ 4: a refill, the menu open
await step("4. the treasury refills the tank while the menu is open: the menu's fuel line and the bar's mark move by themselves", async () => {
    const { was, now, add } = await refilledWhileOpen(A);
    check(add > 0n, `nothing was added: the tank stood at ${was.have} of ${was.full}`);
    check(now.percent === was.percent + 1, `after the refill fuelNow() says ${now.percent}%`);
    await shot("refilled");
    return `${was.percent}% → ${now.percent}% (${add} added), nothing asked again`;
});

/** The app's page that is in the dock's frame for `app` now (undefined: none). */
const frameOf = (app) => page.frames().find((f) => f.parentFrame() === page.mainFrame() && hostOf(f) === `${app}.${root}`);

/** Another account pays `who` while the menu is open, and the menu's balance is more by what was sent, by itself. */
const paidWhileOpen = async (who, units) => {
    await openMe();
    const before = await until("the menu's balance", async () => {
        const f = await figures();
        return f.moneyLine ? f : undefined;
    }, MOVES_IN);
    check(balanceOf(before.moneyLine), `the menu's balance is "${before.moneyLine}": not an amount and the token's label`);
    const from = heard.length;
    // (The chain took the payment, or this ends the step: a transfer the chain refuses says so.)
    give(who, units, "a payment from another account");
    const want = balanceAfter(before.moneyLine, units);
    await until(`the menu's balance at "${want}", by itself`, async () => {
        const f = await figures();
        return f.menu && f.moneyLine === want && f.money === want;
    }, MOVES_IN).catch(async (e) => {
        // (The step has failed. What the dock shows once it is LOADED AGAIN tells whose the fault is: the new balance,
        // and the open query was not answered again; the old one, and the payment is not in the account's balance.)
        const shown = await figures();
        await page.reload();
        const again = await until("the balance after a reload", async () => (await figures()).money, MOVES_IN).catch(() => null);
        throw new Error(`${e.message}; the dock shows ${JSON.stringify(shown)}; LOADED AGAIN it holds "${again}"`);
    });
    const after = await figures();
    check(after.doc === before.doc, "the page was loaded again");
    check(after.account === who, `the dock is ${after.account}'s`);
    nothingAskedAgain(from, `${who} was paid`);
    return { was: before.moneyLine, now: want };
};

// ------------------------------------------------------------------ 5: another account pays the person
let ofA;
await step(`5. ${A} lets the token in (the Wallet, by the menu's own balance row; the token's own switch); another account pays ${A} while the menu is open: the menu's balance moves by itself, by what was sent`, async () => {
    // WHAT A STRANGER SENDS WAITS, held under its sender, until the person accepts it: unless they let the token in.
    // The Wallet's own page, under the dock, by what a person presses there.
    await openMe();
    await pressMenuRow(page, "#me-money", "the menu's balance row, to the Wallet");
    const wallet = await until("the Wallet's page in the dock, with the account's tokens", async () => {
        const f = frameOf(WALLET_APP);
        return f && (await f.locator(`[data-testid="token-row"][data-token="${own.token}"]`).first().isVisible()) ? f : undefined;
    });
    await pressIn(wallet, `[data-testid="token-row"][data-token="${own.token}"]`, "the Wallet's list, the network's token");
    await pressIn(wallet, 'button[aria-label="Details and settings"]', "the token's screen, its details");
    const lets = wallet.locator("#token-auto-accept");
    await lets.waitFor({ state: "visible", timeout: T });
    if ((await lets.getAttribute("aria-checked")) !== "true") await pressIn(wallet, "#token-auto-accept", "the token's details, payments taken in automatically");
    await until("the Wallet says payments of the token go straight into the balance", async () => (await lets.getAttribute("aria-checked")) === "true", MOVES_IN);
    await shot("lets-in");
    const { was, now } = await paidWhileOpen(A, 35000);
    ofA = now;
    await shot("was-paid");
    return `"${was}" → "${now}", nothing asked again`;
});

// ------------------------------------------------------------------ 6: another account, in this same page
/**
 * EVERY PICTURE OF THIS TAB FROM NOW ON, taken when the page changes anything it draws (no clock): whose the dock is,
 * and the figures it holds and draws for them (the bar's mark; the menu's balance WHILE THE MENU IS OPEN: a closed
 * menu is not drawn again until it is opened, and what it last held is shown to nobody). Kept in the page
 * (`window.__walkSeen`), begun anew at each call.
 */
const watchPictures = () =>
    page.evaluate(() => {
        window.__walkSeen = [];
        const look = () => {
            const now = { account: window.__home?.account ?? null, fuel: window.__home?.fuel ?? null, money: window.__home?.money ?? null, mark: document.querySelector("#me .fuel")?.title ?? null, line: document.querySelector("#panel-me.open #me-money .name")?.textContent ?? null };
            if (JSON.stringify(now) !== JSON.stringify(window.__walkSeen.at(-1))) window.__walkSeen.push(now);
        };
        window.__walkLooks?.disconnect();
        window.__walkLooks = new MutationObserver(look);
        window.__walkLooks.observe(document.documentElement, { subtree: true, childList: true, attributes: true, characterData: true });
        look();
    });
/**
 * THIS TAB BECAME `now`'s AND WAS `was`'s: it is the same document (`byVisit`: or it was loaded again, where the
 * browser's way to change the account is a visit); in the same document no picture of it as anybody but `was` holds
 * or draws `was`'s balance (`theirs`), and its first picture as `now` has no figure at all (the dock let go of them
 * as the account changed); and for `now` its dock has one live query of each app open, of those opened from the
 * `from`-th request heard.
 */
const changedCleanly = async (was, theirs, now, doc, from, byVisit = false) => {
    const f = await until(`this tab as ${now}, with ${now}'s own figures`, async () => {
        const got = await figures();
        return got.account === now && typeof got.fuel === "number" && got.money ? got : undefined;
    });
    const loadedAgain = f.doc !== doc;
    check(!loadedAgain || byVisit, "this tab was loaded again");
    const seen = loadedAgain ? [] : await page.evaluate(() => window.__walkSeen);
    if (!loadedAgain) {
        const stale = seen.filter((s) => s.account !== was && (s.money === theirs || s.line === theirs));
        check(stale.length === 0, `this tab showed ${was}'s balance "${theirs}" when it was no longer ${was}'s: ${JSON.stringify(stale.slice(0, 3))}`);
        const first = seen.find((s) => s.account === now);
        check(first && first.fuel === null && first.money === null && first.mark === null, `the first picture of this tab as ${now} already had figures (those of the account before): ${JSON.stringify(first)}`);
        const nobody = seen.filter((s) => s.account === null && (s.fuel !== null || s.money !== null || s.mark !== null));
        check(nobody.length === 0, `with nobody's account in the bar this tab still showed figures: ${JSON.stringify(nobody.slice(0, 3))}`);
    }
    check(f.money !== theirs, `the walk cannot tell the two balances apart ("${theirs}")`);
    check(showsFuel(f, f.fuel), `as ${now} the bar does not say the fuel in one way: ${JSON.stringify(f)}`);
    const [fuels, moneys] = [openNow(FUEL_APP, page, from), openNow(WALLET_APP, page, from)];
    const asked = said(heard.slice(from).filter((m) => m.tab === page && (m.app === FUEL_APP || m.app === WALLET_APP)));
    check(fuels === 1 && moneys === 1, `for ${now} this tab's dock has ${fuels} live quer${fuels === 1 ? "y" : "ies"} of ${FUEL_APP} open and ${moneys} of ${WALLET_APP}: one each was expected, opened anew (heard: ${asked})`);
    check(oldCalls().length === 0, `the dock made the old calls: ${said(oldCalls())}`);
    return { f, pictures: seen.length, asked, loadedAgain };
};
let ofB;
await step(`6. in another tab ${A} goes to "Log in to another account" and ${B} is made there: this tab becomes ${B}'s without being loaded again, shows ${B} nothing of ${A}'s figures, and ${B}'s own come by queries opened anew`, async () => {
    const before = await figures();
    await watchPictures();
    const from = heard.length;
    const tab = await context.newPage();
    await tab.goto(`${HOME}/`);
    await until(`Home as ${A} in the other tab`, async () => (await homeState(tab)).account === A);
    const theirs = await signUp(
        tab,
        B,
        async () => {
            await press(tab, "#me", "the other tab's account button", "end");
            await pressMenuRow(tab, tab.locator('#panel-me.open [data-do="switch"]:visible').first(), "the other tab's menu, another account");
        },
        page,
    );
    const { f, pictures, asked } = await changedCleanly(A, ofA, B, before.doc, from);
    check(await isTheGift(f.money), `as ${B} the dock holds "${f.money}"; a new account was given ${JSON.stringify(await gift())}`);
    ofB = f.money;
    await theirs.close().catch(() => {});
    await shot("another-account");
    return `${pictures} pictures; as ${B}: fuel ${f.fuel}%, "${f.money}" (${A} had "${ofA}"); the dock's requests meanwhile: ${asked}`;
});

// ------------------------------------------------------------------ 7: the second person's figures are live too
await step(`7. the treasury refills ${B}'s tank while the menu is open: this tab's fuel, now ${B}'s, moves by itself`, async () => {
    const { was, now, add } = await refilledWhileOpen(B);
    check(add > 0n, `nothing was added: the tank stood at ${was.have} of ${was.full} (a new account's is under its top-up level by what its sign-up cost)`);
    check(now.percent === was.percent + 1, `after the refill fuelNow() says ${now.percent}%`);
    await shot("second-refilled");
    return `${was.percent}% → ${now.percent}% (${add} added), nothing asked again`;
});

// ------------------------------------------------------------------ 8: back, by this tab's own menu
await step(`8. back to ${A} by its row in this tab's menu ("Switch account"): ${A}'s own figures again, nothing of ${B}'s shown to ${A}`, async () => {
    const before = await figures();
    await watchPictures();
    const from = heard.length;
    lastOpened = undefined;
    await openMe();
    await pressMenuRow(page, `#panel-me.open [data-switch="${A}"]`, "the menu's row of the other account");
    // (The switch is the supervisor's own page's: in a window of its own, and this page stays; or, where the browser
    // gives the page no such window, by a visit of this tab, which comes back to Home loaded again. Either asks:
    // its own "Switch to" is pressed, once the page lets it be.)
    // A PRESS THE PAGE DID NOT TAKE IS MADE AGAIN, AND COUNTED: the page turns its button off for a second whenever
    // its window is given the focus (Supervisor ui/src/sign-in/switch.ts, `settle`), and under Playwright's WebKit
    // the press itself gives the window the focus, so the first press finds the button off.
    const presses = [];
    await until(`this tab as ${A}`, async () => {
        if (hostOf(page) === `home.${root}` && (await homeState()).account === A) return true;
        for (const w of [lastOpened, page]) {
            if (presses.length >= 3 || !w || w.isClosed() || hostOf(w) !== `supervisor.${root}`) continue;
            const go = w.locator("#view-ask:not([hidden]) #ask-switch:not([disabled])");
            if (!(await go.isVisible().catch(() => false))) continue;
            presses.push(await press(w, go, "the switching page"));
            // (Taken: the question goes, with its page or its window. Not taken: it is still up, its button on again.)
            await until("the switching page takes the press", async () => w.isClosed() || hostOf(w) !== `supervisor.${root}` || !(await w.locator("#view-ask:not([hidden])").isVisible()) || (await go.isVisible()), 5000).catch(() => {});
            // (The diagnostic: the page's log, read now, before anything else is pressed.)
            const taken = w.isClosed() || hostOf(w) !== `supervisor.${root}` || !(await w.locator("#view-ask:not([hidden])").isVisible().catch(() => false));
            await printSwitchLog(w, `after press ${presses.length}, which the page ${taken ? "TOOK" : "DID NOT TAKE"}; the switching page was ${w === page ? "BY A VISIT OF THE TAB" : "IN A WINDOW OF ITS OWN"}`);
        }
        return false;
    }).catch(async (e) => {
        const at = await page.evaluate(() => ({ url: location.href.slice(0, 120), view: document.querySelector("#view-ask")?.hidden === false, off: document.querySelector("#ask-switch")?.disabled ?? null, working: document.querySelector("#view-working")?.hidden === false })).catch(() => null);
        throw new Error(`${e.message}; pressed ${presses.length} time(s): "${presses[0] ?? ""}"; this tab: ${JSON.stringify(at)}`);
    });
    if (presses.length > 1) console.log(`     NOTE the switching page did not take ${presses.length - 1} press(es) of "${presses[0]}": pressed ${presses.length} times`);
    const { f, pictures, asked, loadedAgain } = await changedCleanly(B, ofB, A, before.doc, from, true);
    check(f.money === ofA, `back as ${A} the dock holds "${f.money}"; ${A} had "${ofA}"`);
    await shot("switched-back");
    return `${loadedAgain ? "BY A VISIT (this tab went to the switching page and Home was loaded again: no pictures of the change)" : `in a window of its own, this page stayed: ${pictures} pictures`}; as ${A}: fuel ${f.fuel}%, "${f.money}"; the switching page asked ("${presses[0]}", pressed ${presses.length} time${presses.length === 1 ? "" : "s"}); the dock's requests meanwhile: ${asked}`;
});

await finish();
