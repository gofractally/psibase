// WHAT THE EXCHANGE'S NODE WALK IS MADE OF (ex-walk.mjs): a browser of one engine that asks no name server, people
// with a software passkey each, and the rules of a press.
//
// THE PASSKEY is the software one (Vault e2e/soft-passkey.mjs) in both engines: Playwright's WebKit has no passkey
// device to drive, and one device for both keeps the walk one walk. It is a stand-in: it shows that the PAGES do
// their part, and every request made of it is counted (`prompts`). Chromium's own virtual device is what the
// production walk's people use (production-people.mjs).
//
// THE DEVICE'S TIME ZONE is not UTC (`ZONE`): a time typed is typed as the device has it.
//
// A PRESS is made where the thing is drawn, and only where a person could make it: the rules are press.mjs's (in the
// window, on top, in the app's own frame, not cut off, not off), which this file hands on with the walk's own count
// and waits. One that is not in the window is a RED and is scrolled to; one that something else is drawn over, or
// that is off, IS NOT PRESSED: the step fails, saying what is in the way. Nothing is pressed twice: a press that was
// not taken is a failure.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { isHashed } from "../../../Tokens/ui/e2e/names.mjs";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../Supervisor/ui/e2e/first-contact.mjs";
import { CA, HOST, ONLY_THIS_MACHINE, OUT, PORT, PROXY, PROXY_PORT, ROOT, handOff, originOf } from "./chain-lib.mjs";
import { T, check, counts, keysInto, press, restInHome, type, until, words } from "./press.mjs";
import { engineOf, stopOf, stopsOf } from "./walk-rules.mjs";

export { PATIENCE, T, check, choose, counts, homeDrawn, inView, inWindow, keysInto, note, notes, press, red, reds, scrolled, type, until, words } from "./press.mjs";

// A RUN NAMES ITS ENGINE, and where it is to stop if anywhere, AND BOTH ARE HELD TO THEIR NAMES BEFORE ANYTHING IS
// ASKED OF A CHAIN (walk-rules.mjs): a name that is neither engine is not walked as Chromium, and a name that is no
// place of the walk's is not walked past. EACH WALK HAS ITS OWN PLACES (`stopsOf`, by the file node was started
// with): the exchange's walk and the margin walk are stopped each at its own, and a walk that has none at none.
export const ENGINE = engineOf(process.env.ENGINE);
export const STOP = stopOf(process.env.STOP, stopsOf(process.argv[1]));
export const HOME = originOf("home");
export const WWW = originOf("www");
export const SHOTS = path.join(OUT, "shots");
/**
 * THE DEVICE'S TIME ZONE in the walk: one where neither the hour nor, most of a day, the date is UTC's (+14 h), so
 * that a time a page shows or reads as UTC's is seen.
 */
export const ZONE = "Pacific/Kiritimati";
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
/**
 * A free name: four characters or more, with a digit, and OF THE READABLE KIND (Tokens ui/e2e/names.mjs: an
 * account's number keeps the name's spelling only where the name's code fits it; of this shape about one name in
 * eight does not fit and is stored hashed). Drawn until one is readable, so that a run does not differ from the
 * next by the kind of its people's names. What the pages do for a name that is stored hashed is not walked here.
 */
export const freeName = (prefix) => {
    for (let i = 0; i < 10000; i += 1) {
        const name = `${prefix}${letters(4)}${Math.floor(Math.random() * 90) + 10}`;
        if (!isHashed(name)) return name;
    }
    throw new Error(`no readable name was found under ${prefix} in 10000 tries`);
};

const hand = handOff();
const pw = createRequire(path.join(hand.playwright, "/"))("playwright-core");

let browser;
/** The walk's browser. Chromium knows the chain's names as this machine and no other name; WebKit goes through the keeper's proxy. */
export const launch = async () => {
    if (browser) return browser;
    if (ENGINE === "webkit") {
        if (!PROXY_PORT) throw new Error("WebKit is not walked on a chain with no proxy (EX_WALK_PROXY_PORT=0): it would look the chain's names up");
        browser = await pw.webkit.launch({ headless: true });
    } else {
        const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
        // (The node's own certificate is pinned: the leaf this run's CA signed.)
        const key = execFileSync("openssl", ["x509", "-in", path.join(hand.network.chainDir, "tls.leaf.pem"), "-pubkey", "-noout"]);
        const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
        browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks", ONLY_THIS_MACHINE] });
    }
    return browser;
};
export const closeBrowser = () => browser?.close().catch(() => {});

// ------------------------------------------------------------------ a person
/**
 * A person: a browser profile of their own, a software passkey device, one window size, light or dark.
 * `prompts()`: every request made of the passkey since `mark()`.
 */
export const person = async (label, { width, height, scheme = "light" }) => {
    const context = await (await launch()).newContext({ viewport: { width, height }, colorScheme: scheme, timezoneId: ZONE, ...(ENGINE === "webkit" ? { ignoreHTTPSErrors: true, proxy: { server: PROXY } } : {}) });
    await firstContact(context, ENGINE);
    const soft = await softPasskeys(context, { prf: true });
    const p = { label, context, soft, view: `${width}x${height}`, tag: `[${ENGINE} ${width}x${height} ${scheme} ${label}]`, log: [], all: [], pushes: [], outside: [], mark: 0 };
    // What the pages said, what failed, every transaction pushed, and any request to a name that is not the chain's.
    const mine = (url) => {
        try {
            const u = new URL(url);
            return u.protocol === "data:" || u.protocol === "blob:" || u.protocol === "about:" || u.hostname === HOST || u.hostname.endsWith(`.${HOST}`);
        } catch {
            return true;
        }
    };
    context.on("request", (r) => {
        if (!mine(r.url())) p.outside.push(r.url().slice(0, 160));
    });
    context.on("response", async (response) => {
        const url = new URL(response.url());
        if (response.status() >= 400) p.log.push(`[http ${response.status()}] ${response.request().method()} ${response.url().slice(0, 140)}`);
        if (response.request().method() !== "POST" || !url.pathname.endsWith("/push_transaction")) return;
        const entry = { status: response.status(), text: "" };
        p.pushes.push(entry);
        entry.text = await response.text().catch(() => "");
    });
    context.on("page", (page) => {
        p.lastOpened = page;
        // (`log`: since the step began, for a failure's report; `all`: the whole walk's.)
        const said = (line) => void (p.log.push(line), p.all.push(line));
        // (Said with the page it was written on: its host and path, and where the line came from when that is another address.)
        const where = (m) => {
            const at = (url) => {
                try {
                    const u = new URL(url);
                    return `${u.host.split(".")[0]}${u.pathname}`;
                } catch {
                    return "";
                }
            };
            const on = at(page.url()), from = at(m.location()?.url ?? "");
            return from && from !== on ? `${on} < ${from}` : on;
        };
        page.on("console", (m) => (m.type() === "error" || m.type() === "warning" || process.env.SAY === "all") && said(`[console.${m.type()} at ${where(m)}] ${m.text().slice(0, 300)}`));
        page.on("pageerror", (e) => said(`[pageerror] ${e.message.slice(0, 300)}`));
    });
    p.page = await context.newPage();
    p.prompts = () => soft.asked.slice(p.mark).map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`);
    p.markPrompts = () => void (p.mark = soft.asked.length);
    return p;
};

export const hostOf = (page) => {
    try {
        return new URL(page.url()).host;
    } catch {
        return "";
    }
};
export const homeState = (page) => page.evaluate(() => ({ account: window.__home?.account ?? null, active: window.__home?.active ?? null, known: window.__home?.welcomeKnown ?? null })).catch(() => ({}));
/** The frame of `app` under the dock, or undefined. */
export const frameOf = (page, app) => page.frames().find((f) => f.parentFrame() === page.mainFrame() && new URL(f.url() || "about:blank").host === `${app}.${ROOT}`);

// ------------------------------------------------------------------ Home's home screen
// HOME'S OWN PAGE IS A HOME SCREEN: the account's apps are icons there and an app is opened by its icon; the store's
// list is behind the App Store's icon; the network's menu lists the apps that are OPEN, and "Home".
/** Whether Home's home screen is what the window shows: the person's icons drawn (not an app, not the store's list). */
const homeScreenUp = (page) =>
    page
        .evaluate(() => {
            const track = document.querySelector("#launcher-root:not([hidden]) #track");
            return !!track && track.getClientRects().length > 0 && !!track.querySelector(".slot");
        })
        .catch(() => false);
/** Where a tab that reached Home comes to rest, on this chain (press.mjs, `restInHome`): `{ at: "Home" | "the network's sign-in page", screen }`. */
export const homeAtRest = (page, ms) => restInHome(page, { home: `home.${ROOT}`, signIn: `supervisor.${ROOT}` }, ms);
/**
 * HOME'S HOME SCREEN IN FRONT, as a person gets there: from the store's list by its "‹ Home"; with an app in front
 * by the network's menu and its row "Home". Where it is in front already nothing is pressed.
 */
export const homeScreen = async (p) => {
    const { page } = p;
    if (await homeScreenUp(page)) return;
    if (await page.locator("#store-screen:not([hidden]) #store-back").isVisible().catch(() => false)) await press(p, page, page, "#store-back", 'the store\'s list: "‹ Home"');
    else {
        if (!(await page.locator("#panel-net.open").count())) await press(p, page, page, "#net", "Home's bar: the network's menu");
        await page.waitForSelector("#panel-net.open", { timeout: T });
        await press(p, page, page, '#panel-net.open [data-do="desktop"]:visible', 'the network\'s menu: "Home"');
    }
    await until("Home's home screen in front", () => homeScreenUp(page));
};
/**
 * AN ICON OF THE HOME SCREEN, pressed where it is drawn (`homeScreen` brings the screen to the front): one that
 * stands on another page of the screen is reached by that page's dot. An app that has no icon there (not among the
 * person's apps, or put in a folder: the walk's people arrange nothing) is pressed no other way: the step fails.
 * So does one that something of Home's is drawn over: it is not pressed through it.
 */
const pressIcon = async (p, app, what) => {
    const { page } = p;
    await homeScreen(p);
    const at = await until(`an icon of ${app} on Home's home screen`, () =>
        page.evaluate((app) => {
            const pager = document.getElementById("pager");
            const slot = [...document.querySelectorAll("#track .slot")].find((one) => one.dataset.key === app);
            if (!slot || !pager?.clientWidth) return undefined;
            const cell = slot.getBoundingClientRect(), box = pager.getBoundingClientRect(); // prettier-ignore
            return { screen: Math.round((cell.left + cell.width / 2 - box.left + pager.scrollLeft - pager.clientWidth / 2) / pager.clientWidth) };
        }, app),
    );
    const inFront = () => page.evaluate((n) => Math.abs(document.getElementById("pager").scrollLeft - n * document.getElementById("pager").clientWidth) < 0.6, at.screen);
    if (!(await inFront())) {
        await press(p, page, page, `#dots .dot[data-n="${at.screen}"]`, `the home screen: the dot of page ${at.screen + 1}`);
        await until(`page ${at.screen + 1} of the home screen in front`, inFront);
    }
    // (The network's menu and the store's list go from over the home screen as they close: a person presses the icon
    // once it is what the window shows there. Waited for no longer than 5 s. AN ICON WITH SOMETHING OF HOME'S STILL
    // OVER IT IS NOT PRESSED: the press would be taken by what is on top (the scrim of an open menu closes the menu
    // and opens nothing). The step fails there, and says what is on top.)
    let over = "not looked at";
    await until(
        `the icon of ${app} is what the window shows`,
        async () => {
            over = await page.evaluate((app) => {
                const icon = document.querySelector(`#track .slot[data-key="${app}"] .launch`);
                if (!icon) return "no icon is drawn";
                const r = icon.getBoundingClientRect();
                const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
                if (at && (icon === at || icon.contains(at) || at.contains(icon))) return "";
                const open = document.body.dataset.panel;
                return `${at ? `${at.tagName.toLowerCase()}${at.id ? `#${at.id}` : ""}` : "nothing of the page"}${open ? ` (Home's menu "${open}" is open)` : ""}`;
            }, app);
            return over === "";
        },
        5000,
    ).catch(() => check(false, `${what} HAS SOMETHING ELSE DRAWN OVER IT AND WAS NOT PRESSED: on top of it after 5 s: ${over}`));
    await press(p, page, page, `#track .slot[data-key="${app}"] .launch`, what);
};
/**
 * AN APP OF THE PERSON'S, BROUGHT TO THE FRONT AS A PERSON DOES: in front already, nothing is pressed; open, by its
 * row in the network's menu; else by its icon on the home screen, with that menu closed first where it was looked
 * in. Its frame, once Home says it is in front.
 */
export const openApp = async (p, app) => {
    const { page } = p;
    const frame = async () => ((await homeState(page)).active === app ? frameOf(page, app) : undefined);
    const there = await frame();
    if (there) return there;
    if ((await homeScreenUp(page)) || (await page.locator("#store-screen:not([hidden])").isVisible().catch(() => false))) await pressIcon(p, app, `the home screen: the icon of ${app}`);
    else {
        if (!(await page.locator("#panel-net.open").count())) await press(p, page, page, "#net", "Home's bar: the network's menu");
        await page.waitForSelector("#panel-net.open", { timeout: T });
        const row = page.locator(`#panel-net.open [data-open="${app}"]:visible`).first();
        if (await row.count()) await press(p, page, page, row, `the network's menu: ${app}`);
        else {
            // THE APP IS NOT OPEN (the menu lists the open apps only): its icon is on the home screen, and THE MENU IS
            // NOT LEFT OPEN OVER IT. It is left as a person leaves it for the home screen: by its own row "Home", which
            // closes it and brings the home screen to the front. (Not the Escape key: a phone has none, and a walk
            // presses what a person sees. Not a press beside the menu: that is a press on whatever is drawn there.)
            await press(p, page, page, '#panel-net.open [data-do="desktop"]:visible', 'the network\'s menu: "Home"');
            await until("the network's menu closed and Home's home screen in front", async () => !(await page.locator("#panel-net.open").count()) && (await homeScreenUp(page)));
            await pressIcon(p, app, `the home screen: the icon of ${app}`);
        }
    }
    return until(`${app} under the dock`, frame);
};
/** THE STORE'S LIST in front: behind the App Store's icon on the home screen. Where it is up already nothing is pressed. */
export const storeList = async (p) => {
    const { page } = p;
    const up = () => page.locator("#store-screen:not([hidden]) #store").isVisible().catch(() => false);
    if (!(await up())) await pressIcon(p, "appstore", "the home screen: the App Store's icon");
    await until("the store's list", up);
};

// ------------------------------------------------------------------ steps
export const step = async (p, label, fn, { fatal = true } = {}) => {
    p.log.length = 0;
    const from = Date.now();
    try {
        const said = await fn();
        counts.ok += 1;
        console.log(`ok   ${p.tag} ${label}${said ? ` — ${said}` : ""} (${((Date.now() - from) / 1000).toFixed(1)} s)`);
        return true;
    } catch (e) {
        counts.fail += 1;
        // (where in the walk it stopped: the lines of the walk's own files in the failure's trace)
        const where = String(e?.stack ?? "").split("\n").map((l) => l.match(/([\w-]+\.mjs:\d+)/)?.[1]).filter(Boolean).slice(0, 4).join(" < ");
        console.log(`FAIL ${p.tag} ${label} — ${String(e?.message ?? e).split("\n")[0].slice(0, 1500)}${where ? ` [${where}]` : ""}`);
        fs.mkdirSync(SHOTS, { recursive: true });
        let n = 0;
        for (const page of p.context.pages()) {
            const shot = path.join(SHOTS, `fail-${ENGINE}-${p.view}-${p.label}-${counts.fail}-${n++}.png`);
            await page.screenshot({ path: shot }).catch(() => {});
            console.log(`     at ${page.url().slice(0, 160)} (${shot}): "${words(await page.locator("body").innerText().catch(() => "")).slice(0, 400)}"`);
            for (const frame of page.frames().filter((f) => f !== page.mainFrame() && f.url().startsWith("https://"))) console.log(`       frame ${frame.url().slice(0, 100)}: "${words(await frame.locator("body").innerText().catch(() => "")).slice(0, 400)}"`);
        }
        for (const line of p.log.slice(-20)) console.log(`     ${line}`);
        if (fatal) throw Object.assign(new Error("the walk stopped at a failed step"), { stopped: true });
        return false;
    }
};
export const shot = async (p, page, name) => {
    fs.mkdirSync(SHOTS, { recursive: true });
    await page.screenshot({ path: path.join(SHOTS, `${ENGINE}-${p.view}-${p.label}-${name}.png`) }).catch(() => {});
};

// ------------------------------------------------------------------ signing up, out and in, as a person does
/**
 * A NEW ACCOUNT, from the network's front page: its "Sign in" (the first one drawn in the window), the sign-in
 * page's way to a new account, the sign-up service, the invite's page where the name is chosen, and the vault's
 * window, to its end: Home as the new account. `p.page` is then that window.
 */
export const signUp = async (p, name) => {
    let tab = p.page;
    await tab.goto(`${WWW}/`);
    await tab.waitForFunction(() => [...document.querySelectorAll("[data-sign-in]")].some((a) => a.href.includes("/sign-in.html?")), null, { timeout: T });
    await press(p, tab, tab, tab.locator("[data-sign-in]:visible").first(), "the front page: Sign in");
    await tab.waitForURL((u) => u.host === `supervisor.${ROOT}`, { timeout: T });
    const first = tab.locator("#view-welcome:not([hidden]) #start-providers button").first();
    const known = tab.locator('#acct-list button[data-signup="provider"]').first();
    await until("the sign-in page's way to a new account", async () => (await first.isVisible()) || (await known.isVisible()));
    if (await first.isVisible()) await press(p, tab, tab, first, "the sign-in page: a new account");
    else await press(p, tab, tab, known, "the sign-in page's list of accounts: a new account");
    await tab.waitForURL((u) => u.host === `x-signup.${ROOT}`, { timeout: T });
    const asked = Date.now();
    await press(p, tab, tab, "#providers button >> nth=0", "the sign-up service's page");
    // (Issue 2673: an invite that times out right after a chain is set up. What the service answered, and after how long, is said.)
    await tab.waitForURL((u) => u.host === `invite.${ROOT}` && u.pathname.startsWith("/i/"), { timeout: T }).catch(async (e) => {
        throw new Error(`the sign-up service handed no invite in ${((Date.now() - asked) / 1000).toFixed(1)} s; the tab is at ${tab.url().slice(0, 140)} and says "${words(await tab.locator("body").innerText().catch(() => "")).slice(0, 300)}"; ${p.log.slice(-5).join(" | ")} (${e.message.split("\n")[0]})`);
    });
    await tab.locator("form #handle:not([disabled])").waitFor({ state: "visible", timeout: T });
    await keysInto(p, tab, tab, "form #handle", "the invite's page: the name");
    await tab.keyboard.type(name, { delay: 15 });
    await tab.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), name, { timeout: T });
    p.lastOpened = undefined;
    await press(p, tab, tab, 'form button[type="submit"]', "the invite's page: its button");
    let home, acted = "", decidedAt = 0;
    for (const end = Date.now() + 150000; !home; ) {
        check(Date.now() < end, `the sign-up did not end in Home as ${name} in 150 s`);
        for (const page of p.context.pages()) {
            if (page.isClosed() || hostOf(page) !== `home.${ROOT}`) continue;
            const st = await homeState(page);
            if (st.account !== name) continue;
            if (st.known === "decided" || st.known === null) decidedAt ||= Date.now();
            if (st.active || (decidedAt && Date.now() - decidedAt > 3000)) home = page;
        }
        const v = p.lastOpened && !p.lastOpened.isClosed() ? p.lastOpened : undefined;
        if (!home && v && hostOf(v) === `vault.${ROOT}`) {
            const title = words(await v.locator("#title").innerText().catch(() => ""));
            if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                const label = words(await v.locator("#act").innerText().catch(() => ""));
                // (Pressed once it is ON, as a person presses it: while the window works its button is off, and is looked at again.)
                if (`${title}/${label}` !== acted && (await v.locator("#act").isEnabled().catch(() => false))) {
                    acted = `${title}/${label}`;
                    await press(p, v, v, "#act", `the vault's window, "${title}"`);
                }
            } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(p, v, v, "#fb-kept", "the vault's window: the passkey is kept");
        }
        if (!home) await tab.waitForTimeout(100);
    }
    for (const page of p.context.pages()) if (page !== home) await page.close().catch(() => {});
    p.page = home;
    return home;
};

/** Sign out from Home's account menu: Home, as nobody. */
export const signOut = async (p) => {
    const { page } = p;
    await press(p, page, page, "#me", "Home's bar: the account's button");
    await page.waitForSelector("#panel-me.open", { timeout: T });
    await press(p, page, page, '#panel-me.open [data-do="sign-out"]:visible', "the account's menu: Sign out");
    await until("Home as nobody after signing out", async () => {
        if (await page.locator("#leave-go").isVisible().catch(() => false)) await press(p, page, page, "#leave-go", "signing out: its one button");
        return hostOf(page) === `home.${ROOT}` && (await page.evaluate(() => window.__home && window.__home.account === null).catch(() => false));
    });
};
/**
 * Sign in again as `name` from Home, signed out: the name, then the passkey at the vault's page. Over ONCE HOME HAS
 * SETTLED as `name`: its home screen's icons drawn, or an app in front. (Home says who is in some tens of ms before
 * it draws either, seen in WebKit: a person presses nothing before they see the screen, and a walk that looks in
 * between sees neither the home screen nor an app.)
 */
export const signIn = async (p, name) => {
    const { page } = p;
    await press(p, page, page, '#welcome [data-do="sign-in"]:visible', "Home, signed out: Sign in");
    return signInRound(p, name);
};
/** THE SIGN-IN ROUND, wherever it began, until Home shows `name`: what was pressed on the way. */
const signInRound = async (p, name) => {
    const { page } = p;
    const did = new Set();
    await until(`Home as ${name} after signing in`, async () => {
        const st = hostOf(page) === `home.${ROOT}` ? await homeState(page) : {};
        if (st.account === name) {
            if (st.active || (await homeScreenUp(page))) return true;
            throw new Error(`Home says ${name} is in and has drawn neither its home screen's icons nor an app`);
        }
        const go = page.locator("button.si-btn", { hasText: `Log in as ${name}` });
        // (Each is pressed ONCE. One that could not be pressed, something drawn over it or the button off, is not
        // counted as pressed: it is looked at again, and when this wait runs out its failure says what was in the way.)
        if (!did.has("log in") && (await go.isVisible().catch(() => false))) {
            await press(p, page, page, go, `the sign-in page: Log in as ${name}`);
            did.add("log in");
        } else if (!did.has("name") && (await page.locator("#view-welcome:not([hidden]) #start-name").isVisible().catch(() => false))) {
            await type(p, page, page, "#start-name", name, "the sign-in page: the name");
            // (The button is off while the page asks the network about the name typed: a person presses it once it is on.)
            await until("the sign-in page's button is on", async () => !(await page.locator("#btn-create").isDisabled()), 20000);
            await press(p, page, page, "#btn-create", "the sign-in page: its button");
            did.add("name");
        } else if (!did.has(`vault ${page.url()}`) && (await page.locator("#act:not([hidden])").isVisible().catch(() => false))) {
            const at = page.url();
            await press(p, page, page, "#act", "the vault's page: its button");
            did.add(`vault ${at}`);
        }
        return false;
    }, 90000);
    return [...did].map((d) => d.split(" ")[0]).join(", ");
};
/**
 * A SECOND DEVICE OF A PERSON'S: a browser profile of its own with nothing of the network in it, whose passkey is the
 * first device's (a passkey kept by a password manager is on every device of its owner): what a page of this
 * profile asks of the passkey is answered by the first profile's software device. Nothing else is shared: no
 * session, and nothing a page or a plugin kept. The first device's window stays open while this one is used.
 */
export const secondDevice = async (first, label, size) => {
    const p = await person(label, size);
    const since = first.soft.asked.length;
    await p.context.exposeBinding("__firstDevice", (_source, asked) => first.page.evaluate((text) => window.__softPasskey(text), asked));
    await p.context.addInitScript(() => {
        window.__softPasskey = (asked) => window.__firstDevice(asked);
    });
    p.prompts = () => first.soft.asked.slice(since).map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`);
    return p;
};
/**
 * `name` SIGNS IN ON A DEVICE THAT HAS NEVER SEEN THE NETWORK: Home's address, which shows its Sign in or sends the
 * visitor to the sign-in page; from there the sign-in round.
 */
export const signInOnNewDevice = async (p, name) => {
    const { page } = p;
    await page.goto(`${HOME}/`);
    const welcome = page.locator('#welcome [data-do="sign-in"]:visible');
    await until("Home signed out, or the sign-in page", async () => (await welcome.count()) > 0 || hostOf(page) === `supervisor.${ROOT}`);
    if (hostOf(page) === `home.${ROOT}`) await press(p, page, page, welcome.first(), "Home, signed out: Sign in");
    return signInRound(p, name);
};

/** A request to one of the node's hosts from the walk's own process, at this machine, with the run's CA. */
export const askNode = (app, target) =>
    new Promise((resolve, reject) => {
        https
            .get({ host: "127.0.0.1", port: PORT, servername: `${app}.${HOST}`, path: target, ca: fs.readFileSync(path.join(CA, "ca.pem")), headers: { Host: `${app}.${ROOT}`, Accept: "application/json" } }, (reply) => {
                let text = "";
                reply.on("data", (chunk) => (text += chunk));
                reply.on("end", () => resolve({ status: reply.statusCode, text }));
            })
            .on("error", reject);
    });
