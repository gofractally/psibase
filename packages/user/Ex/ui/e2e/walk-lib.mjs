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
// A PRESS is made where the thing is drawn: shown, inside the window without scrolling, on top at its own centre.
// One that is not is a RED (said, counted, and the walk fails at its end), and the walk goes on by scrolling to it,
// so that one run says every such place. Nothing is pressed twice: a press that was not taken is a failure.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../Supervisor/ui/e2e/first-contact.mjs";
import { CA, HOST, ONLY_THIS_MACHINE, PORT, PROXY, ROOT, RUN, handOff, originOf } from "./chain-lib.mjs";

export const ENGINE = process.env.ENGINE === "webkit" ? "webkit" : "chromium";
export const T = 60000;
export const HOME = originOf("home");
export const WWW = originOf("www");
export const SHOTS = path.join(RUN, "shots");
/**
 * THE DEVICE'S TIME ZONE in the walk: one where neither the hour nor, most of a day, the date is UTC's (+14 h), so
 * that a time a page shows or reads as UTC's is seen.
 */
export const ZONE = "Pacific/Kiritimati";
export const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
/** A free name: four characters or more, with a digit. */
export const freeName = (prefix) => `${prefix}${letters(4)}${Math.floor(Math.random() * 90) + 10}`;

const hand = handOff();
const pw = createRequire(path.join(hand.playwright, "/"))("playwright-core");

let browser;
/** The walk's browser. Chromium knows the chain's names as this machine and no other name; WebKit goes through the keeper's proxy. */
export const launch = async () => {
    if (browser) return browser;
    if (ENGINE === "webkit") browser = await pw.webkit.launch({ headless: true });
    else {
        const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
        // (The node's own certificate is pinned: the leaf this run's CA signed.)
        const key = execFileSync("openssl", ["x509", "-in", path.join(hand.network.chainDir, "tls.leaf.pem"), "-pubkey", "-noout"]);
        const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
        browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks", ONLY_THIS_MACHINE] });
    }
    return browser;
};
export const closeBrowser = () => browser?.close().catch(() => {});

// ------------------------------------------------------------------ the walk's own count
export const counts = { ok: 0, fail: 0 };
export const reds = [];
export const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
export const red = (tag, what) => {
    reds.push(`${tag} ${what}`);
    console.log(`     RED  ${tag} ${what}`);
};
/** A finding that is said and does not fail the walk (it is in the report). */
export const notes = [];
export const note = (tag, what) => {
    notes.push(`${tag} ${what}`);
    console.log(`     NOTE ${tag} ${what}`);
};
export const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    let last;
    for (;;) {
        const got = await fn().catch((e) => void (last = e?.message));
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s${last ? ` (${String(last).slice(0, 300)})` : ""}`);
        await new Promise((next) => setTimeout(next, 100));
    }
};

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

// ------------------------------------------------------------------ looking, then pressing where it is drawn
const inWindow = (box, vp) => !!box && box.y >= 0 && box.y + box.height <= vp.height + 0.5 && box.x >= 0 && box.x + box.width <= vp.width + 0.5;
const atRest = async (page, loc) => {
    let box = await loc.boundingBox();
    for (const end = Date.now() + 3000; Date.now() < end; ) {
        await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
        const next = await loc.boundingBox();
        const still = !!box && !!next && box.x === next.x && box.y === next.y && box.width === next.width && box.height === next.height;
        box = next;
        if (still) break;
    }
    return box;
};
/**
 * A press. `scope`: the window's page, or an app's frame under the dock (the box is then the window's all the same).
 * `page`: the window. What is pressed must be on top at its centre in its own document, and, in a frame, the frame
 * must be what the window shows there (nothing of the dock over it).
 */
export const scrolled = new Set();
export const press = async (p, page, scope, selector, what, { scroll = false } = {}) => {
    const loc = typeof selector === "string" ? scope.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || (await loc.getAttribute("aria-label").catch(() => "")) || "(no words)";
    let box = await atRest(page, loc);
    // (`scroll`: a long page, which a person scrolls. Where it was needed is kept, and said once at the end.)
    if (scroll && !inWindow(box, page.viewportSize())) {
        scrolled.add(`${p.view}: ${what}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await atRest(page, loc);
    }
    if (!inWindow(box, page.viewportSize())) {
        red(p.tag, `NOT IN THE WINDOW without scrolling: ${what}: "${label}" at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${page.viewportSize().height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await atRest(page, loc);
    }
    check(box, `${what}: "${label}" is not drawn`);
    const x = box.x + box.width / 2, y = box.y + box.height / 2;
    // (What is on top at its centre, said by its tag, id and class where it is not the thing itself.)
    const over = await loc.evaluate((el) => {
        const r = el.getBoundingClientRect();
        const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
        if (at && (el === at || el.contains(at) || at.contains(el))) return "";
        const named = at?.closest("[id]") ?? at;
        return at ? `${at.tagName.toLowerCase()}${at.id ? `#${at.id}` : ""}${typeof at.className === "string" && at.className ? `.${at.className.trim().split(/\s+/).join(".")}` : ""}${named && named !== at ? ` in #${named.id}` : ""}` : "nothing of the page";
    }).catch(() => "not known");
    const framed = scope !== page;
    const frameThere = !framed || (await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.tagName === "IFRAME", [x, y]));
    if (over || !frameThere) red(p.tag, `SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}" (on top: ${over || "not the app's frame"})`);
    await page.mouse.click(x, y);
    return label;
};
/** Typed where the field is drawn: a press on it, then the keys. */
export const type = async (p, page, scope, selector, text, what) => {
    await press(p, page, scope, selector, what);
    const loc = scope.locator(selector).first();
    await loc.fill("");
    await page.keyboard.type(text, { delay: 10 });
};
/** A thing that is only looked at: drawn, with a size, inside the window. */
export const inView = async (page, loc, what) => {
    check(await loc.isVisible().catch(() => false), `${what} is not drawn`);
    const box = await atRest(page, loc);
    check(box && box.width > 0 && box.height > 0, `${what} has no size`);
    check(inWindow(box, page.viewportSize()), `${what} is not in the window: at x ${Math.round(box.x)}, y ${Math.round(box.y)}, ${Math.round(box.width)}x${Math.round(box.height)}`);
    return box;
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
    await press(p, tab, tab, "form #handle", "the invite's page: the name");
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
                if (`${title}/${label}` !== acted) {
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
/** Sign in again as `name` from Home, signed out: the name, then the passkey at the vault's page. */
export const signIn = async (p, name) => {
    const { page } = p;
    await press(p, page, page, '#welcome [data-do="sign-in"]:visible', "Home, signed out: Sign in");
    const did = new Set();
    await until(`Home as ${name} after signing in`, async () => {
        if (hostOf(page) === `home.${ROOT}` && (await homeState(page)).account === name) return true;
        const go = page.locator("button.si-btn", { hasText: `Log in as ${name}` });
        if (!did.has("log in") && (await go.isVisible().catch(() => false))) {
            did.add("log in");
            await press(p, page, page, go, `the sign-in page: Log in as ${name}`);
        } else if (!did.has("name") && (await page.locator("#view-welcome:not([hidden]) #start-name").isVisible().catch(() => false))) {
            did.add("name");
            await type(p, page, page, "#start-name", name, "the sign-in page: the name");
            await press(p, page, page, "#btn-create", "the sign-in page: its button");
        } else if (!did.has(`vault ${page.url()}`) && (await page.locator("#act:not([hidden])").isVisible().catch(() => false))) {
            did.add(`vault ${page.url()}`);
            await press(p, page, page, "#act", "the vault's page: its button");
        }
        return false;
    }, 90000);
    return [...did].map((d) => d.split(" ")[0]).join(", ");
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
