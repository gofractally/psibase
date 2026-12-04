// The account menu of a page that uses ONLY THE HOST of client plugins.
//
// A page says so in its own document (<meta name="psibase-plugins"
// content="host-only">, packages/shared-ui/lib/host-only.ts), and the shared
// account menu then asks the host, not the legacy supervisor, who is signed
// in and which accounts the app may be switched to. No page says so yet, so
// this script makes the wallet's page say it: it adds that one line to the
// wallet's document as the browser reads it, before any script of the page
// runs. Everything else is the wallet as it is served.
//
// To show which of the two the menu asked, the script can also hold the
// LEGACY supervisor's frame back (its document never arrives). A legacy page
// then never learns who is signed in; a page that uses only the host must
// not notice.
//
// In Chromium with virtual passkeys, against a running node whose sign-up
// service uses the development provider or a stand-in with a page (#login,
// #approve).
//
//   NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem \
//   node host-only-menu.mjs <port> [nameA] [nameB]
//
// What it holds the menu to, in a page that uses only the host:
//   - it shows who is signed in, and the other accounts connected to the
//     app, with the legacy supervisor held back; and with nothing held back
//     its menu reads word for word as the menu of the page as served;
//   - switching account is a visit to the sign-in page, and the page comes
//     back as the other account;
//   - a second tab follows a switch on the host's word alone: the tab that
//     switched is kept from saying so in the app's own storage, which is how
//     tabs of a legacy page tell each other (a legacy page, in the same
//     position, stays as it was);
//   - logging out is the visit to the sign-in page and nothing before it;
//   - where the host cannot say who is signed in (Safari's engine, which
//     the supervisor's pages know by the browser's name: this script gives
//     a third visitor's browser Safari's), the menu asks the legacy
//     supervisor and names the account all the same.
//
// Every step prints "ok" or "FAIL"; the first failure ends the run.
import { chromium } from "playwright-core";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const S = "https";
const rand = () =>
    Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// The chain under test is named by whoever runs this: there is no default
// port, so that a script run without one never reaches a chain it was not
// meant for.
const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
const A = process.argv[3] ?? `ha${rand()}1`;
const B = process.argv[4] ?? `hb${rand()}1`;
const C = process.argv[5] ?? `hc${rand()}1`;
// The app whose page is made to use only the host: one that has a client
// plugin and the shared account menu in its top bar. The wallet.
const app = process.env.WALLET ?? "tokens2";
// The network's host name: each test network has its own (PSIBASE_HOST).
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
const SIGN_IN = `${S}://supervisor.${root}/sign-in.html`;
const shots = process.env.SHOTS ?? "/tmp/host-only-menu-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(
        os.homedir(),
        "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
        "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    );
const browser = await chromium.launch({ executablePath: exe, headless: true });

const person = async (label, hasPrf, userAgent) => {
    const context = await browser.newContext({ viewport: { width: 1280, height: 1000 }, ...(userAgent ? { userAgent } : {}) });
    await context.addInitScript(() => {
        if (!navigator.credentials) return;
        for (const m of ["get", "create"]) {
            const orig = navigator.credentials[m].bind(navigator.credentials);
            navigator.credentials[m] = (o) => {
                if (o && o.publicKey && o.uiMode !== "immediate")
                    console.log(
                        `PASSKEY_PROMPT ${m} allow=${o.publicKey.allowCredentials?.length ?? 0}`,
                    );
                return orig(o);
            };
        }
    });
    const page = await context.newPage();
    const log = [];
    const visited = [];
    page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
    page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
    page.on("response", (r) => {
        if (r.status() >= 400) log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 150)}`);
    });
    page.on("framenavigated", (f) => f === page.mainFrame() && visited.push(f.url()));
    // What has been asked and not answered: when a page stops responding, this is what it waits for.
    const unanswered = new Map();
    context.on("request", (r) => unanswered.set(r, { at: Date.now(), what: `${r.method()} ${r.resourceType()} ${r.url().slice(0, 140)}` }));
    context.on("requestfinished", (r) => unanswered.delete(r));
    context.on("requestfailed", (r) => unanswered.delete(r));
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: {
            protocol: "ctap2",
            ctap2Version: "ctap2_1",
            transport: "internal",
            hasResidentKey: true,
            hasUserVerification: true,
            isUserVerified: true,
            hasPrf,
            hasLargeBlob: true,
            automaticPresenceSimulation: true,
        },
    });
    return { context, page, log, visited, unanswered, cdp, label, authenticatorId };
};

let n = 0;
const results = [];
const snap = async (p, name) => {
    const file = `${shots}/${String(++n).padStart(2, "0")}-${name}.png`;
    await p.page.screenshot({ path: file, fullPage: true }).catch(() => {});
    return file;
};
const step = async (p, label, fn) => {
    p.log.length = 0;
    p.visited.length = 0;
    try {
        const out = await fn(p.page);
        results.push(true);
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        // First, before anything that waits on the page: what it had asked for and not been answered.
        const now = Date.now();
        const waited = [...(p.unanswered?.values() ?? [])].filter((o) => now - o.at > 3000).sort((x, y) => x.at - y.at);
        for (const o of waited.slice(0, 12)) console.log(`     unanswered for ${now - o.at} ms: ${o.what}`);
        for (const f of p.page.frames()) console.log("     frame " + f.url().slice(0, 110));
        console.log("     at " + p.page.url() + "  (" + (await snap(p, "fail")) + ")");
        const text = await p.page.locator("body").innerText().catch(() => "");
        console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 500));
        for (const l of p.log.slice(-25)) console.log("     " + l);
        console.log(`\n${results.length} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};

// ------------------------------------------------------------ the chain

const chainId = async (p) =>
    (await (await p.context.request.get(`${S}://supervisor.${root}/common/chainid`)).json()).toLowerCase();
const record = async (p, name) => {
    const r = await p.context.request.post(`${S}://auth-sig.${root}/graphql`, {
        headers: { "Content-Type": "application/graphql" },
        data: `{ account(name: "${name}") { state partner owner { seq } active { seq } } }`,
    });
    if (!r.ok()) throw new Error("record query " + r.status() + " " + (await r.text()).slice(0, 120));
    return (await r.json()).data?.account;
};

// ----------------------------------------------------------- the device

/** The passkeys on the visitor's device, with the account each says it is for. */
const passkeys = async (p) =>
    (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials.map(
        (c) => ({ ...c, says: Buffer.from(c.userHandle ?? "", "base64").toString() }),
    );
const prompts = (p) => ({
    create: p.log.filter((l) => l.includes("PASSKEY_PROMPT create")).length,
    get: p.log.filter((l) => l.includes("PASSKEY_PROMPT get")).length,
    // How many of the "get" prompts named the passkey wanted.
    narrowed: p.log.filter((l) => /PASSKEY_PROMPT get allow=[1-9]/.test(l)).length,
});
/** What the browser remembers on the supervisor's origin. */
const remembered = (p) =>
    p.page.evaluate(() => ({
        accounts: JSON.parse(localStorage.getItem("psibase.accounts.v1") ?? "null"),
        session: !!localStorage.getItem("psibase.guest-session.v1"),
        passkey: localStorage.getItem("psibase.has-passkey.v1"),
    }));
const sessionSub = async (p, host = app) => {
    const c = (await p.context.cookies(`${S}://${host}.${root}/`)).find((c) => c.name === "__Host-SESSION");
    if (!c || !c.value) return undefined;
    return JSON.parse(Buffer.from(c.value.split(".")[1], "base64url").toString()).sub;
};

// ------------------------------------------------------------- the page

const T = 30000;
const visible = (page, sel) => page.locator(sel).first().isVisible().catch(() => false);
const welcome = (page) => page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
const buttonSays = (page, text) =>
    page.waitForFunction(
        (want) => document.getElementById("btn-create-label")?.textContent?.trim() === want,
        text,
        { timeout: T },
    );
const notice = async (page) => ((await page.locator("#notice").innerText().catch(() => "")) ?? "").trim();
/** Going to the app without being signed in: wherever the sign-in page puts them. */
const toFirstScreenOrStep = async (page) => {
    await page.goto(`${S}://${app}.${root}/`);
    await page.waitForSelector("#signin", { timeout: T });
};
/** The first screen for someone on their way to the app. */
const toFirstScreen = async (page) => {
    await page.goto(`${S}://${app}.${root}/`);
    await welcome(page);
};
/**
 * Carries a sign-up or sign-in on from the first screen's button to the
 * app, doing what a visitor would at each screen, each thing once. Returns
 * what it did.
 */
const carryOn = async (p, name, { password, host = `${app}.${root}`, creator } = {}) => {
    const { page } = p;
    const did = [];
    const once = async (what, run) => {
        if (did.includes(what)) return;
        did.push(what);
        await run();
    };
    const end = Date.now() + 90000;
    for (;;) {
        if (Date.now() > end) throw new Error(`did not reach ${host}; did: ${did.join(", ") || "nothing"}`);
        const at = new URL(page.url());
        if (at.host === host && !(await visible(page, "#signin"))) {
            await page.waitForTimeout(400);
            if (new URL(page.url()).host === host) return did;
        }
        if (await visible(page, "#fb-keep:not([hidden]) #fb-kept")) {
            // A passkey that gives no secret: its password, shown once.
            await once("keep-password", async () => {
                p.password = await page.inputValue("#fb-key");
                p.keepForm = {
                    name: await page.inputValue("#fb-keep-name"),
                    readOnly: await page.locator("#fb-keep-name").evaluate((el) => el.readOnly),
                    autocomplete: await page.getAttribute("#fb-key", "autocomplete"),
                };
                await page.click("#fb-kept");
            });
        } else if (await visible(page, "#fb-ask:not([hidden]) #fb-input")) {
            await once("enter-password", async () => {
                p.askForm = { name: await page.inputValue("#fb-name") };
                await page.fill("#fb-input", password ?? p.password ?? "");
                await page.click('#fb-form button[type="submit"]');
            });
        } else if (new URL(page.url()).pathname === "/switch.html" && (await visible(page, "#ask-switch:not([disabled])"))) {
            // The supervisor's switching page asks before an app is switched to another of its accounts (gofractally/psibase#2390).
            await once("switch", () => page.click("#ask-switch"));
        } else if (new URL(page.url()).host.startsWith("x-signup.") && (await visible(page, "#providers button"))) {
            // The sign-up service's own first page: the ways it offers (gofractally/psibase#2390).
            await once("how", () => page.click("#providers button >> nth=0"));
        } else if (new URL(page.url()).host.startsWith("x-signup.") && (await visible(page, "#form:not([hidden]) #create"))) {
            // Its second: the username, and the button that goes to the vault for the passkey.
            await once("name", async () => {
                if ((await page.inputValue("#name")) !== name) await page.fill("#name", name);
                await page.waitForSelector("#create:not([disabled])", { timeout: 30000 });
                await page.click("#create");
            });
        } else if (await visible(page, "#acct-providers button")) {
            await once("provider", () => page.click("#acct-providers button >> nth=0"));
        } else if (await visible(page, "#login")) {
            await once("provider-page", async () => {
                await page.fill("#login", p.handle ?? name);
                await page.click("#approve");
            });
        } else if (creator && (await visible(page, `#acct-list button:has-text("with ${creator}")`))) {
            await once("creator", () => page.click(`#acct-list button:has-text("with ${creator}")`));
        }
        await page.waitForTimeout(300);
    }
};

// ------------------------------------------------- the two arrangements

const walletHost = `${app}.${root}`;
const supervisorHost = `supervisor.${root}`;
// THE LEGACY SUPERVISOR'S FRAME IS HELD BACK for a visitor between
// `hold(p, true)` and `hold(p, false)`: its document never arrives.
//
// A visitor's requests pass through this script ONLY while it is held
// back. With them routed all the time, a tab stopped responding about
// once in ten runs, at a page that was opened again just as it had
// loaded: the legacy supervisor's frame asks the node synchronously, on
// the page's own thread; a routed request waits in the browser until this
// script lets it go; and when the page is being left at that moment the
// request was never let go (the node's log shows it arriving only when
// the browser was closed). With nothing routed the same sequence did not
// hang in 60 tries. While the frame is held back it makes no request at
// all, so routing then cannot meet this.
let held = 0;
const LEGACY_FRAME = (url) => url.host === supervisorHost && url.pathname === "/";
const holdBack = (route) => {
    // Only as a frame of the wallet's page: the sign-in page is left what it uses.
    const request = route.request();
    const parent = request.resourceType() === "document" ? request.frame().parentFrame() : null;
    if (!parent || new URL(parent.url()).host !== walletHost) return route.fallback();
    held++;
    return route.abort();
};
const hold = async (p, on) => {
    if (!!p.holding === on) return;
    p.holding = on;
    // (Said, so that a request found unanswered can be told from one this script was holding: it holds only the
    // legacy supervisor's own document, `supervisor.<net>/`, as a frame of the wallet's page, and nothing else.)
    console.log(`     [hold] the legacy supervisor's frame is ${on ? "HELD BACK from now" : "let through from now"} (${p.label ?? ""})`);
    if (on) await p.context.route(LEGACY_FRAME, holdBack);
    else await p.context.unroute(LEGACY_FRAME, holdBack);
};

// HOW THE WALLET'S DOCUMENT IS MADE TO SAY IT. The line is added in the
// browser, as the document is being read and before any script of the page
// runs, when this script has set a mark for the wallet's site (a cookie of
// that site which nothing else reads). The document itself comes from the
// node untouched: a document that this script answered in the node's place
// is, to Chromium, not a page of this machine's network, and it then
// refuses that page the host's frame (ERR_BLOCKED_BY_LOCAL_NETWORK_ACCESS_
// CHECKS), which is not what a served page meets.
const MARK = "psibase-e2e-host-only";
const arrange = async (context) => {
    await context.addInitScript(
        ([wallet, mark]) => {
            if (window.location.host !== wallet || window.top !== window) return;
            if (!document.cookie.split("; ").includes(`${mark}=1`)) return;
            const line = document.createElement("meta");
            line.name = "psibase-plugins";
            line.content = "host-only";
            const put = () => {
                if (!document.head) return false;
                document.head.prepend(line);
                return true;
            };
            if (!put())
                new MutationObserver((_, seen) => {
                    if (put()) seen.disconnect();
                }).observe(document, { childList: true, subtree: true });
        },
        [walletHost, MARK],
    );
};
/** From the next time it is opened, the wallet's document says it uses only the host, or says nothing. */
const declare = (p, says) =>
    says
        ? p.context.addCookies([{ name: MARK, value: "1", url: `${S}://${walletHost}/` }])
        : p.context.clearCookies({ name: MARK });

/** Another tab of the same visitor's browser. */
const tabOf = async (p, label) => {
    const page = await p.context.newPage();
    const log = [];
    const visited = [];
    page.on("console", (m) => log.push(`[${label} console.${m.type()}] ${m.text().slice(0, 300)}`));
    page.on("pageerror", (e) => log.push(`[${label} pageerror] ${e.message.slice(0, 300)}`));
    page.on("framenavigated", (f) => f === page.mainFrame() && visited.push(f.url()));
    return { ...p, page, log, visited, label };
};

const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await fn();
        if (got) return got;
        if (Date.now() > end) throw new Error("timed out: " + what);
        await new Promise((done) => setTimeout(done, 300));
    }
};

// ------------------------------------------------------------ the menu

const MENU = 'button[aria-label="Account menu"]';
const menuIsOpen = (page) => visible(page, '[role="menu"]');
const openMenu = async (page) => {
    await page.waitForSelector(MENU, { timeout: T });
    if (!(await menuIsOpen(page))) await page.click(MENU);
    await page.waitForSelector('[role="menu"]', { timeout: T });
};
const closeMenu = async (page) => {
    for (let i = 0; i < 3 && (await menuIsOpen(page)); i++) {
        await page.keyboard.press("Escape");
        await page.waitForTimeout(200);
    }
};
/** What the menu says, opened and closed again. */
const menuSays = async (page) => {
    await openMenu(page);
    const text = (await page.locator('[role="menu"]').first().innerText()).replace(/\s+/g, " ").trim();
    await closeMenu(page);
    return text;
};
/** A picture of the page with its menu open. */
const snapMenu = async (p, name) => {
    await openMenu(p.page);
    await p.page.waitForTimeout(400);
    const file = await snap(p, name);
    await closeMenu(p.page);
    return file;
};
/** Waits for the menu to name `account` as who is signed in. */
const menuNames = (page, account) =>
    until(`the menu names @${account}`, async () => (await menuSays(page)).includes(`@${account}`));
/** The frames of the supervisor's origin the page has, by their element's id. */
const frames = (page) =>
    page.evaluate(() => ({
        host: !!document.getElementById("iframe-client-host"),
        legacy: !!document.getElementById("iframe-supervisor"),
        says: document.querySelector('meta[name="psibase-plugins"]')?.getAttribute("content") ?? null,
    }));
const toWallet = async (page) => {
    await page.goto(`${S}://${walletHost}/`);
    await page.waitForSelector(MENU, { timeout: T });
};

// ======================================================= two accounts

const a = await person("A", true);
await arrange(a.context);

await step(a, `${A} signs up on the way to the wallet`, async (page) => {
    await toFirstScreen(page);
    // (The first screen only logs in; an account is made by "Create an account", on the sign-up service's own pages.)
    a.handle = A;
    await page.click("#start-new:not([hidden]) #start-providers button >> nth=0");
    const did = await carryOn(a, A);
    check((await sessionSub(a)) === A, `the wallet's session is ${await sessionSub(a)}`);
    return `did: ${did.join(", ")}`;
});

await step(a, `${B} is a second account of the same visitor (made through the sign-up service, as every account is), and the wallet is then switched back to ${A}: both are connected to it`, async (page) => {
    // (An account is no longer made BY another: the accounts' "Create an account" goes to the sign-up service, which
    // makes an account of its own, with its own passkey.)
    await page.goto(`${SIGN_IN}?step=account&app=${app}&path=/`);
    await page.click('#acct-list button[data-signup="provider"]', { timeout: 30000 });
    a.handle = B;
    await carryOn(a, B);
    check((await sessionSub(a)) === B, `the wallet's session is ${await sessionSub(a)}`);
    await page.goto(`${SIGN_IN}?step=account&app=${app}&path=/`);
    await page.click(`text=Continue as ${A}`);
    await carryOn(a, A);
    check((await sessionSub(a)) === A, `the wallet's session is ${await sessionSub(a)}`);
    // The wallet as it is served: a legacy page, whose menu knows both.
    await menuNames(page, A);
    const now = await frames(page);
    check(now.says === null && !now.host, `the wallet as served is not a legacy page: ${JSON.stringify(now)}`);
    return `entered as ${A}; the page as served: ${JSON.stringify(now)}`;
});

// ============================ which of the two the menu asks, shown by
// ============================ holding the legacy supervisor back

await step(a, "the control: the wallet as it is served asks the legacy supervisor, and with that held back its menu never learns who is signed in", async (page) => {
    await hold(a, true);
    held = 0;
    await toWallet(page);
    await page.waitForTimeout(6000);
    const says = await menuSays(page);
    check(held > 0, "the legacy supervisor's frame was never asked for, so nothing was held back");
    check(!says.includes(`@${A}`), `the menu names ${A} with the legacy supervisor held back: ${says}`);
    return `frames held back ${held}; the menu: ${says.slice(0, 60)}`;
});

await step(a, `a page that says it uses only the host: with the legacy supervisor still held back, its menu names ${A}`, async (page) => {
    await declare(a, true);
    held = 0;
    await toWallet(page);
    await menuNames(page, A);
    const now = await frames(page);
    check(now.says === "host-only", `the document does not say it: ${JSON.stringify(now)}`);
    check(now.host, "the page has no frame of the host");
    // (The wallet's own content still calls the legacy supervisor, which is why its frame is asked for at all.)
    return `the page: ${JSON.stringify(now)}; legacy frames held back meanwhile ${held}`;
});

await step(a, "with nothing held back, the page that uses only the host shows the same menu, word for word, as the wallet as served", async (page) => {
    await hold(a, false);
    await declare(a, false);
    await toWallet(page);
    await menuNames(page, A);
    await page.waitForTimeout(1500);
    const served = await menuSays(page);
    const pictureServed = await snapMenu(a, "menu-as-served");
    await declare(a, true);
    await toWallet(page);
    await menuNames(page, A);
    await page.waitForTimeout(1500);
    const hostOnly = await menuSays(page);
    const pictureHostOnly = await snapMenu(a, "menu-host-only");
    check(served === hostOnly, `as served: "${served}"; using only the host: "${hostOnly}"`);
    // Held back again for what follows.
    await hold(a, true);
    await toWallet(page);
    await menuNames(page, A);
    return `"${hostOnly}" (${pictureServed}, ${pictureHostOnly})`;
});

await step(a, `its Switch account lists ${B}, the other account connected to the wallet`, async (page) => {
    // (The page learns which accounts the app has been entered as from the supervisor's frame, a moment after it
    // loads: until then its "Switch account" is the way to the accounts on the sign-in page, and lists nothing.)
    await until(`the page knows ${B} is connected`, () =>
        page.evaluate(async (b) => (await import("/common/common-lib.js")).account.accounts.includes(b), B).catch(() => false),
    ).catch(async (e) => {
        // What the page knows at that point, for telling a slow answer from none.
        const knows = await page.evaluate(async () => { const { account } = await import("/common/common-lib.js"); return { current: account.current, accounts: account.accounts }; }).catch((x) => String(x));
        throw new Error(`${e.message}; the page's account library says ${JSON.stringify(knows)}; holding: ${!!a.holding}`);
    });
    await openMenu(page);
    await page.click('[role="menuitem"]:has-text("Switch account")');
    const list = page.locator('[data-testid="switch-account"]');
    await list.waitFor({ timeout: T });
    const offered = (await list.innerText()).replace(/\s+/g, " ").trim();
    check(offered.includes(B), `${B} is not offered: ${offered}`);
    check(!offered.includes(A), `the account signed in is offered to switch to: ${offered}`);
    return offered;
});

await step(a, `choosing ${B} asks on the switching page, in a window of its own, and the wallet follows as ${B}`, async (page) => {
    // Choosing an account the menu lists opens the supervisor's switching page in a window of its own, which asks
    // (gofractally/psibase#2390); the visitor presses "Switch to", the window closes, and the wallet's tab follows
    // without loading again.
    const [asked] = await Promise.all([
        page.context().waitForEvent("page", { timeout: T }),
        page.click(`[data-testid="switch-account"] [role="menuitem"]:has-text("${B}")`),
    ]);
    await asked.waitForURL((u) => u.pathname === "/switch.html", { timeout: T });
    check(new URL(asked.url()).searchParams.get("account") === B && new URL(asked.url()).searchParams.get("app") === app, "the switching page was not asked for this switch: " + asked.url());
    await asked.waitForSelector("#ask-switch:not([disabled])", { timeout: T });
    await asked.click("#ask-switch");
    await until("the switching page's window is closed", () => asked.isClosed());
    await until(`the wallet's session is ${B}'s`, async () => (await sessionSub(a)) === B);
    check((await sessionSub(a)) === B, `the wallet's session is ${await sessionSub(a)}`);
    await toWallet(page);
    await menuNames(page, B);
    const now = await frames(page);
    check(now.says === "host-only", `the page that names ${B} is not the one that uses only the host: ${JSON.stringify(now)}`);
    return "by the switching page, in a window of its own";
});

// ============================================== a second tab follows

/**
 * Another tab switches the wallet to `to` and SAYS NOTHING of it in the
 * wallet's own storage: a page of the wallet writes there who it shows,
 * and every other tab of the wallet loads again when that changes. In this
 * tab that one line is not written, so a tab that follows the switch
 * learned of it some other way.
 */
const switchSayingNothing = async (p, to) => {
    const other = await tabOf(p, "the tab that switches");
    await other.page.addInitScript((wallet) => {
        if (window.location.host !== wallet) return;
        const set = Storage.prototype.setItem;
        Storage.prototype.setItem = function (key, value) {
            if (key !== "psibase.account-shown.v1") set.call(this, key, value);
        };
    }, walletHost);
    await other.page.goto(`${SIGN_IN}?step=account&switch=${to}&app=${app}&path=/`).catch(() => {});
    const did = await carryOn(other, to);
    // (One press: the switching page asks before it switches.)
    check(did.join() === "switch", `to switch, the visitor had to: ${did.join(", ")}`);
    check((await sessionSub(p)) === to, `the wallet's session is ${await sessionSub(p)}`);
    const said = await other.page.evaluate(() => window.localStorage.getItem("psibase.account-shown.v1"));
    await other.page.close();
    return said;
};

await step(a, `the control: a second tab of the wallet AS SERVED stays on ${B} when another tab switches to ${A} and says nothing of it in the wallet's storage`, async () => {
    await declare(a, false);
    await hold(a, false);
    // (The first tab leaves the wallet: it uses only the host, would follow the switch, and say so.)
    await a.page.goto("about:blank");
    const second = await tabOf(a, "tab 2");
    await toWallet(second.page);
    await menuNames(second.page, B);
    const loadsBefore = second.visited.length;
    const said = await switchSayingNothing(a, A);
    await second.page.waitForTimeout(5000);
    const stayed = second.visited.length === loadsBefore;
    const says = await menuSays(second.page);
    await second.page.close();
    check(said !== A, `the tab that switched said so in the wallet's storage: ${said}`);
    check(stayed && says.includes(`@${B}`), `the legacy page followed all the same (loads ${second.visited.length - loadsBefore}): ${says.slice(0, 60)}`);
    return `tab 2 still shows ${B} after 5 s; the wallet's session is ${await sessionSub(a)}; the wallet's storage says ${said}`;
});

await step(a, `a second tab of a page that uses only the host follows on the host's word: it loads again as ${B}`, async () => {
    await declare(a, true);
    await hold(a, true);
    // Tab 2 is opened as the wallet now is: entered as A (the control left it so).
    const second = await tabOf(a, "tab 2");
    await toWallet(second.page);
    await menuNames(second.page, A);
    const loadsBefore = second.visited.length;
    const t0 = Date.now();
    await switchSayingNothing(a, B);
    await until("tab 2 loads again", () => second.visited.length > loadsBefore);
    const after = Date.now() - t0;
    await menuNames(second.page, B);
    const now = await frames(second.page);
    await second.page.close();
    check(now.says === "host-only", `tab 2 came back as another kind of page: ${JSON.stringify(now)}`);
    // (What the wallet's storage says now proves nothing here: tab 2 wrote it when it loaded again.
    // That the tab that switched could not write it is the arrangement above, which the control shows working.)
    return `tab 2 loaded again within ${after} ms of the switch beginning and names ${B}`;
});

// ========================================================== logging out

await step(a, "Log out, with the legacy supervisor held back, is done by the supervisor's frame under the page, with no visit to the address that logs out: the wallet's session ends and the visitor is asked which account to use", async (page) => {
    await toWallet(page);
    await menuNames(page, B);
    await openMenu(page);
    await page.click('[role="menuitem"]:has-text("Log out")');
    await until("the wallet's session ends", async () => (await sessionSub(a)) === undefined);
    await page.waitForSelector("#signin", { timeout: T });
    const at = new URL(page.url());
    check(at.host === supervisorHost, "the visitor is at " + at.href);
    check(!a.visited.some((u) => u.startsWith(SIGN_IN) && u.includes("intent=guest")), "the sign-in page's log-out address was visited: " + a.visited.join(" "));
    return `at ${at.pathname}${at.search.slice(0, 50)}`;
});

await step(a, `entered again as ${A}, the page that uses only the host names ${A}: logging out left nothing of ${B} behind for it`, async (page) => {
    await page.goto(`${SIGN_IN}?step=account&app=${app}&path=/`);
    await page.click(`text=Continue as ${A}`);
    await carryOn(a, A);
    check((await sessionSub(a)) === A, `the wallet's session is ${await sessionSub(a)}`);
    await toWallet(page);
    await menuNames(page, A);
    return "entered as " + A;
});

// ============================== where the host cannot say who is signed in

// Safari's name for itself. The supervisor's pages take a browser that says
// this for Safari's engine: they keep the device's key in a cookie, and the
// host's frame answers nothing about who is signed in.
const SAFARI =
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Safari/605.1.15";
const w = await person("W", true, SAFARI);
await arrange(w.context);

await step(w, `${C} signs up in a browser that says it is Safari`, async (page) => {
    await declare(w, false);
    await hold(w, false);
    await toFirstScreen(page);
    // (The first screen only logs in; an account is made by "Create an account", on the sign-up service's own pages.)
    w.handle = C;
    await page.click("#start-new:not([hidden]) #start-providers button >> nth=0");
    const did = await carryOn(w, C);
    check((await sessionSub(w)) === C, `the wallet's session is ${await sessionSub(w)}`);
    return `did: ${did.join(", ")}`;
});

await step(w, `there a page that uses only the host asks the legacy supervisor who is signed in, and its menu names ${C}`, async (page) => {
    await declare(w, true);
    await toWallet(page);
    await menuNames(page, C);
    const now = await frames(page);
    check(now.says === "host-only" && now.host, `the page is not one that uses only the host: ${JSON.stringify(now)}`);
    check(now.legacy, "the page has no frame of the legacy supervisor, so it was not that which answered");
    return `the page: ${JSON.stringify(now)}`;
});

await step(w, "the control: it was the legacy supervisor that answered there, for with that held back the menu names nobody", async (page) => {
    await hold(w, true);
    held = 0;
    await toWallet(page);
    await page.waitForTimeout(6000);
    const says = await menuSays(page);
    check(held > 0, "the legacy supervisor's frame was never asked for");
    check(!says.includes(`@${C}`), `the menu names ${C} with the legacy supervisor held back, so the host did say: ${says}`);
    return `frames held back ${held}; the menu: ${says.slice(0, 60)}`;
});

console.log(`\n${results.length} passed, 0 failed`);
await browser.close();
