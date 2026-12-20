// WHAT THE NODE WALKS OF "NEW ACCOUNT" AND "NEW SHARED ACCOUNT" ARE MADE OF: a browser of one engine that asks no
// name server, people with a passkey device each, the rules of a press, and what is counted.
//
// THE PASSKEY. In Chromium it is the browser's own virtual authenticator (a platform device with PRF, driven over
// CDP): every window a person has is given the device, with the passkeys their other windows hold. Playwright's
// WebKit has no device to drive: there it is the software passkey (Vault e2e/soft-passkey.mjs), a stand-in that
// shows the PAGES do their part. Playwright's WebKit is not Safari.
//
// WHAT IS COUNTED, per person: every request a page makes of the passkey (`prompts`: `create@<host>`,
// `get@<host>`), and every transaction their browser pushes (`pushes`). A step says how many of each it expects.
//
// A PRESS is made where the thing is drawn: shown, inside the window without scrolling, on top at its own centre.
// One that is not is a RED (said, counted, and the walk fails at its end), and the walk goes on by scrolling to it,
// so that one run says every such place. Nothing is pressed twice: a press that was not taken is a failure.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { softPasskeys } from "../../../../user/Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../../user/Supervisor/ui/e2e/first-contact.mjs";
import { HOST, ONLY_THIS_MACHINE, PROXY, ROOT, RUN, handOff, keeper, originOf, pushAsProducer } from "./chain-lib.mjs";

export const ENGINE = process.env.ENGINE === "webkit" ? "webkit" : "chromium";
export const T = 60000;
export const HOME = originOf("home");
export const WWW = originOf("www");
export const SHOTS = path.join(RUN, "shots");
export const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
/**
 * A free name for one of the walk's people or accounts (./free-name.mjs: there, so that what is drawn can be checked
 * without a chain). Readable, unless the walk is asked otherwise: HASHED_USER=1, the second person's name is one
 * that is stored hashed; HASHED_ACCOUNT=1, the shared accounts' names are (and are ten characters).
 */
export { freeName } from "./free-name.mjs";

const hand = handOff();
if (hand.admin?.development !== false) throw new Error(`this is not a production chain: admin.development = ${JSON.stringify(hand.admin?.development)}`);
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
/** THE WALK'S OWN TIME LIMIT (LIMIT_MINUTES, 15): a walk that hangs ends by itself, failed, with its browser closed. */
const MINUTES = Number(process.env.LIMIT_MINUTES ?? 15);
setTimeout(() => {
    console.log(`FAIL the walk did not end in ${MINUTES} minutes: it is stopped`);
    void closeBrowser().finally(() => process.exit(1));
}, MINUTES * 60000).unref();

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
    if (notes.includes(`${tag} ${what}`)) return;
    notes.push(`${tag} ${what}`);
    console.log(`     NOTE ${tag} ${what}`);
};
/** Waits ON A CONDITION: `fn` is asked until it answers something, and no longer than `ms`. */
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
/** Chromium's virtual passkey device for one window, holding what the person's other windows hold. */
const giveDevice = async (p, page) => {
    const cdp = await p.context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
    });
    for (const credential of await p.passkeys()) await cdp.send("WebAuthn.addCredential", { authenticatorId, credential }).catch(() => {});
    p.devices.push({ page, cdp, authenticatorId });
};
/**
 * A person: a browser profile of their own, a passkey device, one window size.
 * `prompts()`: every request made of the passkey since `mark()`; `pushes`: every transaction their browser pushed.
 */
export const person = async (label, { width, height, scheme = "light" }) => {
    const context = await (await launch()).newContext({ viewport: { width, height }, colorScheme: scheme, ...(ENGINE === "webkit" ? { ignoreHTTPSErrors: true, proxy: { server: PROXY } } : {}) });
    await firstContact(context, ENGINE);
    const p = { label, context, view: `${width}x${height}`, tag: `[${ENGINE} ${width}x${height} ${label}]`, log: [], all: [], pushes: [], outside: [], asked: [], devices: [], mark: 0, presses: 0 };
    if (ENGINE === "webkit") {
        const soft = await softPasskeys(context, { prf: true });
        p.soft = soft;
        p.passkeys = async () => soft.passkeys();
        Object.defineProperty(p, "asked", { get: () => soft.asked.map((a) => ({ op: a.op, at: a.rpId.split(".")[0], ok: a.ok })) });
    } else {
        // (Every passkey the person's windows hold, each once.)
        p.passkeys = async () => {
            const held = new Map();
            for (const device of p.devices) {
                if (device.page.isClosed()) continue;
                const { credentials } = await device.cdp.send("WebAuthn.getCredentials", { authenticatorId: device.authenticatorId }).catch(() => ({ credentials: [] }));
                for (const credential of credentials) held.set(credential.credentialId, credential);
            }
            return [...held.values()];
        };
        // (What a page asks of the device is counted where it asks: the two calls, in every page and frame.)
        await context.exposeBinding("__walkPrompt", (source, op) => void p.asked.push({ op, at: new URL(source.frame.url()).host.split(".")[0], ok: true }));
        await context.addInitScript(() => {
            const c = navigator.credentials;
            if (!c || c.__counted) return;
            const create = c.create.bind(c), get = c.get.bind(c); // prettier-ignore
            c.create = (o) => (window.__walkPrompt?.("create"), create(o));
            c.get = (o) => (window.__walkPrompt?.("get"), get(o));
            c.__counted = true;
        });
    }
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
        entry.read = response.text().then((text) => void (entry.text = text), () => undefined);
    });
    let giving = Promise.resolve();
    context.on("page", (page) => {
        p.lastOpened = page;
        if (ENGINE !== "webkit") giving = giving.then(() => giveDevice(p, page)).catch((e) => void p.log.push(`[walk] no passkey device for a window: ${e.message}`));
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
            const on = at(page.url()), from = at(m.location()?.url ?? ""); // prettier-ignore
            return from && from !== on ? `${on} < ${from}` : on;
        };
        page.on("console", (m) => (m.type() === "error" || m.type() === "warning" || process.env.SAY === "all") && said(`[console.${m.type()} at ${where(m)}] ${m.text().slice(0, 300)}`));
        page.on("pageerror", (e) => said(`[pageerror] ${e.message.slice(0, 300)}`));
    });
    p.page = await context.newPage();
    await giving;
    p.prompts = () => p.asked.slice(p.mark).map((a) => `${a.op}@${a.at}${a.ok ? "" : "(refused)"}`);
    p.markPrompts = () => void (p.mark = p.asked.length);
    return p;
};
/**
 * WHAT ONE PRESS COST THE PERSON, counted from `from` (`counted(p)` taken before the press): the transactions
 * their browser pushed and the requests made of their passkey. A step states both numbers; any other is a failure.
 */
export const counted = (p) => ({ pushes: p.pushes.length, prompts: p.asked.length });
export const since = (p, from) => ({ pushes: p.pushes.slice(from.pushes), prompts: p.asked.slice(from.prompts).map((a) => `${a.op}@${a.at}`) });
/** How the node answered a push: "ok" (applied), or its word for a refusal ("trial_failed", ...), or the status that was no 200. */
export const outcomeOf = (push) => {
    if (push.status !== 200) return `status ${push.status}`;
    try {
        return String(JSON.parse(push.text).outcome);
    } catch {
        return "an answer that is not the node's";
    }
};
/**
 * `pushes` transactions, of which `refused` were refused by the chain and the others applied; `prompts` requests of
 * the passkey. Said in words; any other number fails the step.
 */
export const costs = async (p, from, { pushes, prompts = 0, refused = 0 }, what) => {
    const cost = since(p, from);
    await Promise.all(cost.pushes.map((x) => x.read));
    const said = cost.pushes.map((x) => `${outcomeOf(x)}${outcomeOf(x) === "ok" ? "" : ` ${words(x.text).slice(0, 160)}`}`).join(" | ");
    check(cost.pushes.length === pushes, `${what}: the browser pushed ${cost.pushes.length} transaction(s), not ${pushes} (${said})`);
    check(cost.pushes.filter((x) => outcomeOf(x) !== "ok").length === refused, `${what}: of the ${pushes} pushed, ${refused} should be refused and the others applied (${said})`);
    check(cost.prompts.length === prompts, `${what}: the passkey was asked for ${cost.prompts.length} time(s), not ${prompts} (${cost.prompts.join(", ")})`);
    return `${pushes} transaction${pushes === 1 ? "" : "s"}${refused ? ` (${refused} refused by the chain)` : pushes ? " (applied)" : ""}, ${prompts} passkey prompt${prompts === 1 ? "" : "s"}`;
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
export const press = async (p, page, scope, selector, what) => {
    const loc = typeof selector === "string" ? scope.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    check(await loc.isEnabled(), `${what} cannot be pressed: it is drawn disabled`);
    const label = words(await loc.innerText().catch(() => "")) || (await loc.getAttribute("aria-label").catch(() => "")) || "(no words)";
    let box = await atRest(page, loc);
    if (!inWindow(box, page.viewportSize())) {
        red(p.tag, `NOT IN THE WINDOW without scrolling: ${what}: "${label}" at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${page.viewportSize().height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await atRest(page, loc);
    }
    check(box, `${what}: "${label}" is not drawn`);
    const x = box.x + box.width / 2, y = box.y + box.height / 2; // prettier-ignore
    // (What is on top at its centre, said by its tag, id and class where it is not the thing itself.)
    const over = await loc
        .evaluate((el) => {
            const r = el.getBoundingClientRect();
            const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
            if (at && (el === at || el.contains(at) || at.contains(el))) return "";
            const named = at?.closest("[id]") ?? at;
            return at ? `${at.tagName.toLowerCase()}${at.id ? `#${at.id}` : ""}${typeof at.className === "string" && at.className ? `.${at.className.trim().split(/\s+/).join(".")}` : ""}${named && named !== at ? ` in #${named.id}` : ""}` : "nothing of the page";
        })
        .catch(() => "not known");
    const framed = scope !== page;
    const frameThere = !framed || (await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.tagName === "IFRAME", [x, y]));
    if (over || !frameThere) red(p.tag, `SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}" (on top: ${over || "not the app's frame"})`);
    await page.mouse.click(x, y);
    p.presses += 1;
    return label;
};
/** Typed where the field is drawn: a press on it, then the keys. */
export const type = async (p, page, scope, selector, text, what) => {
    await press(p, page, scope, selector, what);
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
/**
 * THE ONE PRIMARY ACTION OF A SCREEN: among the buttons drawn in `scope`'s `within`, exactly one is the primary one
 * (`button.primary`), and it is the one named. A screen with none, or with two, is a failure of the step.
 */
export const onePrimary = async (scope, within, id) => {
    const primaries = await scope.locator(`${within} button.primary:visible`).evaluateAll((all) => all.map((b) => b.id || b.textContent.trim()));
    check(primaries.length === 1 && primaries[0] === id, `the screen ${within} has ${primaries.length} primary action(s) (${primaries.join(", ") || "none"}), not the one "${id}"`);
};
/**
 * THE WORDS A PERSON READS on a screen, with Details closed: what a thing is made of belongs behind Details, and a
 * label does where a sentence would explain. What is found is LISTED (a note in the walk's report), not failed and
 * not mended here: words of how it is made, and any line that is a sentence.
 */
const PLUMBING = /\bauth-(?:delg|multi|sig)\b|\btransactions?\b|\bplugins?\b|\bauth service\b|\bnewAccount\b|\bsetRecord\b|\binviteMembers\b|\bpssz\b|\bgraphql\b|\bquer(?:y|ies)\b|\blevel\b|\brecord\b/gi;
export const plainWords = async (p, scope, what) => {
    const lines = (await scope.locator("body").innerText()).split("\n").map(words).filter(Boolean);
    const made = [...new Set(lines.flatMap((line) => line.match(PLUMBING) ?? []).map((w) => w.toLowerCase()))];
    const sentences = lines.filter((line) => line.split(" ").length >= 7 && /[.:]$|\. /.test(line));
    if (made.length) note(p.tag, `WORDS OF HOW IT IS MADE, outside Details, on ${what}: ${made.join(", ")}`);
    if (sentences.length) note(p.tag, `A SENTENCE WHERE A LABEL WOULD DO, on ${what}: ${sentences.map((s) => `"${s}"`).join(" ")}`);
    return lines;
};
export const hostOf = (page) => {
    try {
        return new URL(page.url()).host;
    } catch {
        return "";
    }
};
export const homeState = (page) =>
    page
        .evaluate(() => ({ account: window.__home?.account ?? null, active: window.__home?.active ?? null, known: window.__home?.welcomeKnown ?? null, role: window.__home?.role ? { account: window.__home.role.account, path: [...window.__home.role.path], level: window.__home.role.level } : null }))
        .catch(() => ({}));
/** The frame of `app` under the dock, or undefined. */
export const frameOf = (page, app) => page.frames().find((f) => f.parentFrame() === page.mainFrame() && new URL(f.url() || "about:blank").host === `${app}.${ROOT}`);
/** Who the page in `frame` is told is in use, by the network's own library (not by anything Home draws). */
export const toldTo = (frame) => Promise.race([frame.evaluate(async () => (await import("/common/common-lib.js")).account.ready), new Promise((r) => setTimeout(() => r("(no answer in 30 s)"), 30000))]);

/**
 * WHAT A PERSON'S WHOLE WALK COST: the presses made (each where the thing is drawn; a field pressed to type in it is
 * one), the transactions their browser pushed, and every request made of their passkey. Asked before the browser closes.
 */
export const tally = async (p) => {
    await Promise.all(p.pushes.map((x) => x.read));
    const refused = p.pushes.filter((x) => outcomeOf(x) !== "ok").length;
    const asked = p.asked.map((a) => `${a.op}@${a.at}`);
    return `${p.label}: ${p.presses} presses, ${p.pushes.length} transactions pushed${refused ? ` (${refused} refused by the chain)` : ""}, ${asked.length} passkey prompt${asked.length === 1 ? "" : "s"}${asked.length ? ` (${asked.join(", ")})` : ""}`;
};

// ------------------------------------------------------------------ steps
export const step = async (p, label, fn, { fatal = process.env.GO_ON !== "1" } = {}) => {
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
        const where = String(e?.stack ?? "").split("\n").map((l) => l.match(/([\w-]+\.mjs:\d+)/)?.[1]).filter(Boolean).slice(0, 4).join(" < "); // prettier-ignore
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

// ------------------------------------------------------------------ signing up, as a person does
/**
 * A NEW ACCOUNT, from the network's front page: its "Sign in" (the first one drawn in the window), the sign-in
 * page's way to a new account, the sign-up service, the invite's page where the name is chosen, and the vault's
 * window, to its end: Home as the new account. `p.page` is then that window. ONE passkey is made, at the vault's
 * page and nowhere else; nothing else is asked of it.
 */
export const signUp = async (p, name) => {
    const tab = p.page;
    const from = counted(p);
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
    await tab.waitForURL((u) => u.host === `invite.${ROOT}` && u.pathname.startsWith("/i/"), { timeout: T }).catch(async (e) => {
        throw new Error(`the sign-up service handed no invite in ${((Date.now() - asked) / 1000).toFixed(1)} s; the tab is at ${tab.url().slice(0, 140)} and says "${words(await tab.locator("body").innerText().catch(() => "")).slice(0, 300)}"; ${p.log.slice(-5).join(" | ")} (${e.message.split("\n")[0]})`);
    });
    await tab.locator("form #handle:not([disabled])").waitFor({ state: "visible", timeout: T });
    await type(p, tab, tab, "form #handle", name, "the invite's page: the name");
    await tab.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), name, { timeout: T });
    p.lastOpened = undefined;
    await press(p, tab, tab, 'form button[type="submit"]', "the invite's page: its button");
    let home, acted = "", decidedAt = 0; // prettier-ignore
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
            const title = words(await v.locator("#title").innerText({ timeout: 1000 }).catch(() => ""));
            if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                const label = words(await v.locator("#act").innerText({ timeout: 1000 }).catch(() => ""));
                // (The vault's window offers its one button where the passkey was asked for before a press: once per screen.)
                if (`${title}/${label}` !== acted) {
                    acted = `${title}/${label}`;
                    await press(p, v, v, "#act", `the vault's window, "${title}"`);
                }
            } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(p, v, v, "#fb-kept", "the vault's window: the passkey is kept");
        }
        if (!home) await new Promise((next) => setTimeout(next, 100));
    }
    for (const page of p.context.pages()) if (page !== home) await page.close().catch(() => {});
    p.page = home;
    const made = since(p, from).prompts;
    const held = await p.passkeys();
    check(held.length === 1, `the device holds ${held.length} passkeys after the sign-up`);
    check(made.filter((x) => x.startsWith("create@")).length >= 1 && made.every((x) => x.endsWith("@vault")), `the sign-up asked the passkey: ${made.join(", ") || "nothing"} (one is made, at the vault's page and nowhere else)`);
    return `in Home as ${name}; the device holds 1 passkey; asked of it: ${made.join(", ")}`;
};

// ------------------------------------------------------------------ Home's account menu
/** Home's account menu, open: the account's button in the bar, pressed where it is drawn. */
export const accountMenu = async (p) => {
    const { page } = p;
    if (!(await page.locator("#panel-me.open").count())) await press(p, page, page, "#me", "Home's bar: the account's button");
    await page.waitForSelector("#panel-me.open", { timeout: T });
    return page.locator("#panel-me.open");
};
/** A page of an app that Home's account menu opens in the dock: its frame, once Home says that app is in front. */
export const fromAccountMenu = async (p, row, app, what) => {
    const { page } = p;
    await accountMenu(p);
    await press(p, page, page, `#panel-me.open ${row}:visible`, what);
    return until(`${app} under the dock`, async () => ((await homeState(page)).active === app ? frameOf(page, app) : undefined));
};

// ------------------------------------------------------------------ Home's home screen
/** Whether Home's home screen is what the window shows: Home's own page in front, with the person's icons (not an app, not the store's list). */
const homeScreenUp = (page) =>
    page
        .evaluate(() => {
            const track = document.querySelector("#launcher-root:not([hidden]) #track");
            return !!track && track.getClientRects().length > 0 && !!track.querySelector(".slot");
        })
        .catch(() => false);
/**
 * HOME'S HOME SCREEN IN FRONT, as a person gets there: from the store's list by its "‹ Home"; with an app in front
 * by the network's button (the bar's first) and its row "Home". Where it is in front already nothing is pressed.
 */
export const homeScreen = async (p) => {
    const { page } = p;
    if (await homeScreenUp(page)) return;
    if (await page.locator("#store-screen:not([hidden]) #store-back").isVisible().catch(() => false)) await press(p, page, page, "#store-back", 'the store\'s list: "‹ Home"');
    else {
        if (!(await page.locator("#panel-net.open").count())) await press(p, page, page, "#net", "Home's bar: the network's button");
        await page.waitForSelector("#panel-net.open", { timeout: T });
        await press(p, page, page, '#panel-net.open [data-do="desktop"]:visible', 'the network\'s panel: "Home"');
    }
    await until("Home's home screen in front", () => homeScreenUp(page));
};
/**
 * AN APP OPENED AS A PERSON OPENS ONE: by its icon on Home's home screen (`homeScreen` brings that to the front).
 * An icon that stands on another page is reached by that page's dot; an app in a folder by the folder's icon, then
 * its own in the folder's panel (which folder holds it: Home's own record of the person's layout); a folder that was
 * left open is used where it holds the app, and closed by a press beside it where it does not. Each is a press
 * where the thing is drawn, under the rule of `press`: a thing pressed out of view is a RED. An app that has no icon
 * there is opened no other way: the step fails. Its frame, once Home says it is in front.
 */
export const fromHomeScreen = async (p, app, what) => {
    const { page } = p;
    await homeScreen(p);
    const place = await until(`an icon of ${app} on Home's home screen, on a page or in a folder`, () =>
        page.evaluate((app) => {
            const pager = document.getElementById("pager");
            const screenOf = (key) => {
                const slot = [...document.querySelectorAll("#track .slot")].find((one) => one.dataset.key === key);
                if (!slot || !pager.clientWidth) return undefined;
                const cell = slot.getBoundingClientRect(), box = pager.getBoundingClientRect(); // prettier-ignore
                return Math.round((cell.left + cell.width / 2 - box.left + pager.scrollLeft - pager.clientWidth / 2) / pager.clientWidth);
            };
            const own = screenOf(app);
            if (own !== undefined) return { screen: own };
            const folder = (window.__home?.settings?.values?.launcher?.pages ?? []).flat().find((item) => typeof item === "object" && item !== null && Array.isArray(item.apps) && item.apps.includes(app));
            const at = folder ? screenOf(folder.id) : undefined;
            return at === undefined ? undefined : { screen: at, folder: folder.id, name: folder.name };
        }, app),
    );
    const frame = () => until(`${app} under the dock`, async () => ((await homeState(page)).active === app ? frameOf(page, app) : undefined));
    // (A FOLDER LEFT OPEN is open still when the home screen comes back, as on a phone, and is drawn over every icon
    // of the screen. The app is in it: its icon there is the one press. It is not: the dimmed ground beside the
    // folder is pressed first, which closes it.)
    const open = await page.evaluate(() => {
        const folder = document.getElementById("folder");
        return folder && !folder.hidden && folder.dataset.gone !== "1" ? [...folder.querySelectorAll("#folder-grid .slot")].map((slot) => slot.dataset.key) : undefined;
    });
    if (open?.includes(app)) {
        await press(p, page, page, `#folder-grid .slot[data-key="${app}"] .launch`, what);
        return frame();
    }
    if (open) {
        const panel = await atRest(page, page.locator("#folder-panel"));
        check(panel, "a folder is open on the home screen and its panel is not drawn");
        const beside = await page.evaluate((panel) => {
            const spots = [[panel.x / 2, panel.y + panel.height / 2], [(panel.x + panel.width + innerWidth) / 2, panel.y + panel.height / 2], [panel.x + panel.width / 2, (panel.y + panel.height + innerHeight) / 2]]; // prettier-ignore
            const at = spots.find(([x, y]) => x >= 0 && y >= 0 && x < innerWidth && y < innerHeight && document.elementFromPoint(x, y)?.id === "folder-scrim");
            return at ? { x: at[0], y: at[1] } : undefined;
        }, panel);
        check(beside, "a folder is open on the home screen and no dimmed ground beside it is in the window to press");
        await page.mouse.click(beside.x, beside.y);
        p.presses += 1;
        await until("the open folder closed by the press beside it", () => page.evaluate(() => document.getElementById("folder").hidden || document.getElementById("folder").dataset.gone === "1"));
    }
    const inFront = () => page.evaluate((n) => Math.abs(document.getElementById("pager").scrollLeft - n * document.getElementById("pager").clientWidth) < 0.6, place.screen);
    if (!(await inFront())) {
        await press(p, page, page, `#dots .dot[data-n="${place.screen}"]`, `the home screen: the dot of page ${place.screen + 1}`);
        await until(`page ${place.screen + 1} of the home screen in front`, inFront);
    }
    if (place.folder) {
        await press(p, page, page, `#track .slot[data-key="${place.folder}"] .launch`, `the home screen: the folder "${place.name}"`);
        await page.locator(`#folder-grid .slot[data-key="${app}"] .launch`).waitFor({ state: "visible", timeout: T });
        await press(p, page, page, `#folder-grid .slot[data-key="${app}"] .launch`, what);
    } else await press(p, page, page, `#track .slot[data-key="${app}"] .launch`, what);
    return frame();
};

/**
 * AN APP THE PERSON HAS NOT ADDED: asked for, Home shows its page in the App Store with the dock's line over it, and
 * goes on to where the person was going once it is added. The store's page has one "Add app": pressed here, once.
 * The app's frame, when Home says it is in front. What the dock's line said is noted (it names the account).
 */
export const addApp = async (p, app, what) => {
    const { page } = p;
    const store = await until(`the App Store's page of ${app}`, async () => ((await homeState(page)).active === "appstore" ? frameOf(page, "appstore") : undefined));
    const add = store.locator("button", { hasText: /^Add app$/ });
    await add.first().waitFor({ state: "visible", timeout: T });
    check((await add.count()) === 1, `the App Store's page of ${app} has ${await add.count()} "Add app"`);
    const line = words(await page.locator('p:has(+ button[data-do="carried-no"]) b').innerText().catch(() => ""));
    if (line) note(p.tag, `BEFORE ${what}, THE DOCK SAYS "${line}" over the App Store's page of it: the person adds the app first (one more press, one transaction)`);
    await press(p, page, store, add, `the App Store's page of ${app}: Add app`);
    return until(`${app} under the dock`, async () => ((await homeState(page)).active === app ? frameOf(page, app) : undefined));
};

// ------------------------------------------------------------------ the app's own client plugin, asked beside the page
/**
 * A CALL OF THE APP'S OWN CLIENT PLUGIN from the page's own document, as the page's hooks make it (common-lib
 * `clientPlugin`): for reading beside what the page draws, and for what no page offers a press for. `as`: the
 * account it is sent as (a command), or none (a read). Its answer, or the words of its refusal.
 */
export const askPlugin = (frame, method, args = {}, as = null) =>
    Promise.race([
        frame.evaluate(
            async ([method, args, as]) => {
                const plugin = (await import("/common/common-lib.js")).clientPlugin();
                try {
                    return { ok: true, value: await (as ? plugin.callAs(as, method, args) : plugin.call(method, args)) };
                } catch (e) {
                    return { ok: false, error: String(e?.message ?? e) };
                }
            },
            [method, args, as],
        ),
        new Promise((r) => setTimeout(() => r({ ok: false, error: "(no answer in 60 s)" }), 60000)),
    ]);

// ------------------------------------------------------------------ the chain, asked beside the pages
/** What an action of a service returns, read from the trace of a transaction the producer's account sends (a read: the action changes nothing). */
export const reads = async (service, method, data) => {
    const r = await pushAsProducer([{ sender: hand.chain.producer, service, method, data }], ["--trace", "json"]);
    if (r.code !== 0) throw new Error(`${service}::${method} could not be read: ${words(r.said).slice(-400)}`);
    const trace = JSON.parse(r.said.slice(r.said.indexOf("{"), r.said.lastIndexOf("}") + 1));
    let found;
    const walk = (n) => {
        if (Array.isArray(n)) return n.forEach(walk);
        if (!n || typeof n !== "object") return;
        if (n.action?.service === service && n.action?.method === method && n.retval !== undefined && n.retval !== null) found = n.retval;
        Object.values(n).forEach(walk);
    };
    walk(trace);
    return found;
};
/** The names the keeper's proxy was asked for and refused: none is expected. */
export const refusedNames = async () => (await keeper({ cmd: "refused" }).catch(() => ({ refused: [] }))).refused ?? [];
