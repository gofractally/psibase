// The network's home page (www.<root>) end to end, in Chromium with virtual
// passkeys, against a running node that has the Www, Tokens2 and XEvents
// packages installed and the identity gate on (tools/page-load/boot-chain.sh).
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   node home.mjs [port] [nameA] [nameB]
//
// Two people. B is the one whose home page is watched: B signs up at the
// home page and uses the token wallet once on the same device. A signs up at
// the wallet, makes a token and sends B some. Every step asserts what it says
// and prints PASS or FAIL. Screenshots go to SHOTS (default /tmp/www-shots).
//
// Environment: SHOTS, CHROME (default: Chrome for Testing 1255), DEBUG.
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { findCli } from "../../../Tokens2/ui/e2e/chain-cli.mjs";

const pwHome =
    process.env.PLAYWRIGHT_CORE ??
    path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium, request } = createRequire(path.join(pwHome, "package.json"))(
    "playwright-core",
);

const rand = () =>
    Array.from({ length: 6 }, () =>
        String.fromCharCode(97 + Math.floor(Math.random() * 26)),
    ).join("");
// The chain under test is named by whoever runs this: there is no default
// port, so that a script run without one never reaches a chain it was not
// meant for.
const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
const A = process.argv[3] ?? `hma${rand()}`;
const B = process.argv[4] ?? `hmb${rand()}`;
// The network's host name: each test network has its own (PSIBASE_HOST).
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
const HOME = `https://www.${root}`;
const WALLET = `https://tokens2.${root}`;
const SUPERVISOR_HOST = `supervisor.${root}`;
const shots = process.env.SHOTS ?? "/tmp/www-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(
        os.homedir(),
        "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
        "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    );
const browser = await chromium.launch({ executablePath: exe, headless: true });
// Requests made from here and not from a page. Node does not know the
// developer CA the browser trusts, so the certificate is not checked.
const api = await request.newContext({ ignoreHTTPSErrors: true });

// ---------------------------------------------------------------------
// People and pages

const person = async (label, colorScheme = "light") => {
    const context = await browser.newContext({
        viewport: { width: 1200, height: 900 },
        colorScheme,
    });
    const p = { context, label, log: [], opened: [] };
    // Every WebSocket any frame constructs: who made it (the page itself or
    // a frame inside it) and to where.
    await context.exposeBinding("__e2eNote", ({ page, frame }, note) => {
        p.opened.push({ page, main: frame === page.mainFrame(), host: new URL(frame.url()).host, url: note.ws });
    });
    await context.addInitScript(() => {
        window.WebSocket = new Proxy(window.WebSocket, {
            construct(target, args) {
                window.__e2eNote?.({ ws: String(args[0]) });
                return new target(...args);
            },
        });
        // On the home page: every state the Tokens card is in, and every
        // thing the status strip says the supervisor is doing.
        if (window !== window.top || !location.hostname.startsWith("www.")) return;
        window.__states = [];
        window.__doing = [];
        let state;
        let doing = "";
        const look = () => {
            const s = document.querySelector('#apps [data-app="tokens2"]')?.getAttribute("data-state") ?? null;
            if (s !== state) window.__states.push((state = s));
            const d = document.getElementById("status-doing")?.textContent ?? "";
            if (d !== doing && d) window.__doing.push(d);
            doing = d;
        };
        new MutationObserver(look).observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
    });
    /** A new tab, watched: its requests, its problems, how often it loaded. */
    p.newPage = async () => {
        const page = await context.newPage();
        page.seen = { requests: [], problems: [], loads: 0 };
        page.on("load", () => page.seen.loads++);
        page.on("console", (m) => {
            p.log.push(`console.${m.type()} ${m.text().slice(0, 300)}`);
            if (process.env.DEBUG) console.log(`  [${label}] ${m.type()} ${m.text().slice(0, 300)}`);
            if (m.type() === "error") page.seen.problems.push(`console.error ${m.text().slice(0, 300)}`);
        });
        page.on("pageerror", (e) => page.seen.problems.push(`pageerror ${e.message.slice(0, 300)}`));
        page.on("request", (r) => {
            let main = false;
            try {
                main = r.frame() === page.mainFrame();
            } catch {
                // A request that belongs to no frame (a worker's).
            }
            page.seen.requests.push({ url: r.url(), method: r.method(), type: r.resourceType(), main, navigation: r.isNavigationRequest() });
        });
        page.on("response", (r) => {
            if (r.status() >= 400) page.seen.problems.push(`http ${r.status()} ${r.request().method()} ${r.url().slice(0, 160)}`);
        });
        const cdp = await context.newCDPSession(page);
        await cdp.send("WebAuthn.enable");
        await cdp.send("WebAuthn.addVirtualAuthenticator", {
            options: {
                protocol: "ctap2",
                ctap2Version: "ctap2_1",
                transport: "internal",
                hasResidentKey: true,
                hasUserVerification: true,
                isUserVerified: true,
                hasPrf: true,
                hasLargeBlob: true,
                automaticPresenceSimulation: true,
            },
        });
        return page;
    };
    p.page = await p.newPage();
    return p;
};

const results = [];
const step = async (id, label, p, fn) => {
    try {
        // A wait that never ends must not hang the run.
        let timer;
        const out = await Promise.race([
            fn(p?.page),
            new Promise((_, reject) => (timer = setTimeout(() => reject(new Error("no end after 150 s")), Number(process.env.STEP_MS ?? 150000)))),
        ]).finally(() => clearTimeout(timer));
        results.push({ id, ok: true });
        console.log(`PASS ${id} ${label}${out ? " — " + out : ""}`);
        return true;
    } catch (e) {
        const msg = String(e.message ?? e).split("\n")[0];
        results.push({ id, ok: false });
        console.log(`FAIL ${id} ${label} — ${msg}`);
        if (p?.page) {
            const file = `${shots}/fail-${id}-${p.label}.png`;
            await p.page.screenshot({ path: file, fullPage: true }).catch(() => {});
            console.log(`     at ${p.page.url()}  (${file})`);
            const text = await p.page.locator("body").innerText().catch(() => "");
            console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 500));
            for (const l of [...new Set(p.log)].slice(-8)) console.log("     " + l);
        }
        return false;
    }
};
/**
 * Opens `url` in `page`. A page that is in the middle of taking itself
 * somewhere (an app having itself entered again goes by way of the
 * sign-in page and back) cuts a navigation short; it is let finish and
 * the navigation is made again.
 */
const visit = async (page, url, options) => {
    for (let attempt = 0; ; ++attempt) {
        try {
            return await page.goto(url, options);
        } catch (e) {
            if (attempt >= 3 || !/interrupted by another navigation/.test(e.message)) throw e;
            await page.waitForLoadState("load").catch(() => {});
            await page.waitForTimeout(500);
        }
    }
};

const check = (condition, message) => {
    if (!condition) throw new Error(message);
};
const shot = async (page, name, options = {}) => {
    const file = `${shots}/${name}.png`;
    await page.screenshot({ path: file, fullPage: true, ...options });
    return file;
};

/**
 * Goes to `url` and answers whatever the sign-in page asks until the
 * browser is on `url`'s host: creating the account `name` if it does not
 * exist on this device, choosing it if it does.
 */
const enter = async (page, url, name, host = new URL(url).host) => {
    await visit(page, url);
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
        if (Date.now() > end) throw new Error(`did not reach ${host}; did: ${[...did].join(", ")}`);
        const at = new URL(page.url());
        if (at.host === host && !(await visible("#signin"))) {
            await page.waitForTimeout(500);
            if (new URL(page.url()).host === host) return did;
        }
        if (await visible(`#acct-list button:has-text("${name}")`)) {
            await once("choose", () => page.click(`#acct-list button:has-text("${name}")`));
        } else if ((await visible("#view-welcome:not([hidden]) #start-name")) && !did.has("start")) {
            await once("start", async () => {
                await page.fill("#start-name", name);
                await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
            });
        } else if (await visible('#view-welcome:not([hidden]) #notice:has-text("There is no account called")')) {
            // Not an account yet. A first account is signed up for with the
            // provider's button under "New here?", then the username the
            // provider's handle proposes, then its passkey.
            await once("provider", () => page.click("#start-providers button >> nth=0"));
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

// The wallet's pages (as Tokens2/ui/e2e/wallet.mjs drives them).
const T = 30000;
const main = (page) => page.locator("main");
const see = (page, text, timeout = T) => main(page).getByText(text, { exact: false }).first().waitFor({ timeout });
// One of the wallet's four places along the bottom, or one of the three
// actions of its home screen.
const TABS = ["Wallet", "Activity", "Issue", "Settings"];
const nav = async (page, label) => {
    const bar = page.locator('[data-testid="tabbar"]');
    if (TABS.includes(label)) return bar.getByRole("link", { name: label, exact: true }).click();
    await bar.getByRole("link", { name: "Wallet", exact: true }).click();
    await main(page).locator('[data-testid="actions"]').getByRole("link", { name: label, exact: true }).click();
};
const toast = (page, text, timeout = T) => page.locator("[data-sonner-toast]").filter({ hasText: text }).first().waitFor({ timeout });
const createToken = async (page, precision, max) => {
    await nav(page, "Issue");
    await see(page, "Create a token");
    const known = new Set(await main(page).locator("[data-token]").evaluateAll((els) => els.map((e) => e.getAttribute("data-token"))));
    await page.fill("#create-precision", precision);
    await page.fill("#create-max", max);
    await page.getByRole("button", { name: "Create token" }).click();
    await toast(page, "Token created");
    let id = 0;
    const end = Date.now() + T;
    while (!id) {
        if (Date.now() > end) throw new Error("the new token is not listed");
        const all = await main(page).locator("[data-token]").evaluateAll((els) => els.map((e) => e.getAttribute("data-token")));
        id = Number(all.find((t) => !known.has(t)) ?? 0);
        if (!id) await page.waitForTimeout(250);
    }
    const waiting = main(page).locator(`[data-testid="pending-ownership"][data-token="${id}"]`);
    if (await waiting.count()) {
        await waiting.getByRole("button", { name: "Accept ownership" }).click();
        await toast(page, "You own the token");
    }
    await main(page).locator(`[data-testid="owned-token"][data-token="${id}"]`).getByRole("button", { name: "Mint" }).waitFor({ timeout: T });
    return id;
};
const mint = async (page, id, amount) => {
    await main(page).locator(`[data-testid="owned-token"][data-token="${id}"]`).getByRole("button", { name: "Mint" }).click();
    const dialog = page.getByRole("dialog");
    await dialog.locator("#amount-dialog-amount").fill(amount);
    await dialog.getByRole("button", { name: "Mint", exact: true }).click();
    await toast(page, "Minted into your balance");
};
const send = async (page, to, amount, memo) => {
    await nav(page, "Send");
    await see(page, "They may need to accept it");
    // The form opens on the first token the sender holds, which on a
    // network with a token of its own is that one: this script's is chosen.
    const chosen = page.locator("#send-token");
    if (!(await chosen.innerText()).includes(`Token #${token}`)) {
        await chosen.click();
        await page.getByRole("option", { name: new RegExp(`Token #${token}\\b`) }).click();
    }
    await page.fill("#send-to", to);
    await page.fill("#send-amount", amount);
    await page.fill("#send-memo", memo);
    await main(page).getByRole("button", { name: "Send", exact: true }).click();
    await toast(page, "Sent");
    // The toast of this send must not be taken for the next one's.
    await page.locator("[data-sonner-toast]").filter({ hasText: "Sent" }).first().waitFor({ state: "detached", timeout: T }).catch(() => {});
};

// The home page's parts.
const tokensCard = (page) => page.locator('#apps [data-app="tokens2"]');
const notices = (page) => page.locator("#activity li.notice:not(.skeleton)");
const featured = (page, app) => page.locator(`#featured [data-app="${app}"]`);
const statesSince = (page, from = 0) => page.evaluate((n) => window.__states.slice(n), from);

// ---------------------------------------------------------------------

const a = await person("A", "dark");
const b = await person("B", "light");
let token = 0;

if (
    !(await step("0a", `A signs up as ${A} at the token wallet`, a, async (page) => {
        await enter(page, `${WALLET}/`, A);
        await see(page, "Your tokens", 60000);
    })) ||
    !(await step("0b", `B, not signed in, visits ${HOME}/ and is served the landing page (www is public, gofractally/psibase#2329); signs up as ${B} from it and lands on the home page`, b, async (page) => {
        const first = await api.get(`${HOME}/`, { maxRedirects: 0, headers: { Accept: "text/html" } });
        check(first.status() === 200 && (await first.text()).includes('id="landing"'), `a signed-out GET answered ${first.status()} ${first.headers()["location"] ?? ""}`);
        await visit(page, `${HOME}/`);
        const signIn = await page.locator("#landing .lp-hero [data-sign-in]").first().getAttribute("href");
        check(signIn?.includes(`${SUPERVISOR_HOST}/sign-in.html`), `the landing page's call to action goes to ${signIn}`);
        await enter(page, signIn, B, new URL(HOME).host);
        await page.locator("#h-apps").waitFor({ timeout: T });
        return `the node answered ${first.status()} with the landing page`;
    }))
) {
    console.log("Nobody can go on: stopping.");
    await browser.close();
    process.exit(1);
}

// On a network that bills from its boot, somebody who signs up starts with
// 100.0000 of the network's token and a buffer of fuel. The two people of
// this script are given more fuel from the treasury, so that it tests the
// page and not what fuel costs (Tokens2/ui/e2e/chain-cli.mjs).
const cli = findCli(port);
if (cli?.networkToken()) {
    cli.fuel(A);
    cli.fuel(B);
}

await step("0c", "B has never opened the wallet on this device: the Tokens card fills in all the same (Tokens may know every user), with no prompt and no visit to the wallet", b, async (page) => {
    const card = tokensCard(page);
    await card.and(page.locator('[data-state="ready"][data-filled]')).waitFor({ timeout: 60000 });
    const text = (await card.innerText()).replace(/\s+/g, " ");
    check(!/not used Tokens|not available/i.test(text), `the card says: ${text}`);
    check((await page.locator("#status").getAttribute("data-connection")) === "live", "the strip is not Live");
    return `"${text.slice(0, 120)}"; ${await shot(page, "00-B-first-visit-tokens-filled")}`;
});

// Different apps may be different accounts, and each keeps its own until
// it is switched there (gofractally/psibase#2328; sign-in/device.ts
// accountFor). The wallet, while it has none, is entered as who the
// browser is signed in as.
await step("i", "B makes a second account at the home page: the wallet, which has no account yet, opens as it with nothing asked; B switches the home page back to the first: the wallet stays the second; B switches the wallet at the wallet, and the home page stays as it is", b, async (page) => {
    const B2 = B.slice(0, -1) + (B.endsWith("z") ? "y" : "z");
    const signIn = `https://${SUPERVISOR_HOST}/sign-in.html`;
    const homeHost = new URL(HOME).host;
    // On B's first page: it is the one with B's passkey (each page of
    // this script has its own authenticator).
    const said = [];
    page.on("console", (m) => said.push(`${m.type()} ${m.text().slice(0, 200)}`));
    page.on("response", (r) => r.status() >= 400 && said.push(`http ${r.status()} ${r.url().slice(0, 120)}`));
    const home = (what) =>
        page.waitForURL((u) => u.host === homeHost, { timeout: 60000 }).catch(async () => {
            throw new Error(`${what}: still at ${page.url()}: ${(await page.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 200)} || ${said.slice(-14).join(" | ")}`);
        });
    const walletAs = async (name) => {
        const w = await b.newPage();
        const did = await enter(w, `${WALLET}/`, name);
        check(did.size === 0, `opening the wallet as ${name}, the sign-in page asked for: ${[...did].join(", ")}`);
        await see(w, "Your tokens", 60000);
        await w.getByText(name, { exact: true }).first().waitFor({ timeout: T });
        await w.close();
    };
    await visit(page, `${signIn}?step=manage&app=www&path=/&account=${B}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    // A new account is always made the same way: a name on the first
    // screen, a passkey of its own, then created by the account signed in.
    await page.click("text=Create another account");
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    await page.fill("#start-name", B2);
    await page.waitForFunction(() => document.getElementById("btn-create-label")?.textContent?.trim() === "Sign up", null, { timeout: T });
    await page.click("#btn-create:not([disabled])", { timeout: 4000 }).catch(() => {});
    await page.locator(`#acct-list button:has-text("with ${B}")`).click({ timeout: 60000 });
    await home("after creating the second account");
    await walletAs(B2);
    await visit(page, `${signIn}?step=account&app=www&path=/`);
    await page.click(`text=Continue as ${B}`);
    await home("after switching back");
    const sub = async (host) => {
        const c = (await page.context().cookies(`https://${host}/`)).find((c) => c.name === "__Host-SESSION");
        return c?.value ? JSON.parse(Buffer.from(c.value.split(".")[1], "base64url").toString()).sub : undefined;
    };
    check((await sub(homeHost)) === B, `the home page's session is ${await sub(homeHost)}`);
    // The wallet is still the second account: the home page's switch was
    // the home page's.
    await walletAs(B2);
    // Switched at the wallet, it is the first; the home page is not touched.
    const w = await b.newPage();
    await visit(w, `${signIn}?step=account&app=tokens2&path=/`);
    await w.click(`text=Continue as ${B}`);
    await w.waitForURL((u) => u.host === new URL(WALLET).host, { timeout: 60000 });
    await see(w, "Your tokens", 60000);
    await w.close();
    await walletAs(B);
    check((await sub(homeHost)) === B, `the home page's session changed to ${await sub(homeHost)}`);
    await page.locator("#h-apps").waitFor({ timeout: T });
    return `wallet ${B2} while the home page went back to ${B}; then the wallet switched to ${B} at the wallet`;
});

// One account per app, in every tab of it (gofractally/psibase#2328): an
// app can see the accounts it may be switched to, and a switch reaches
// all of its tabs.
await step("i2", "the wallet's account menu lists the other account it has been entered as; switching to it there changes every open tab of the wallet, and the home page stays as it is", b, async (page) => {
    const B2 = B.slice(0, -1) + (B.endsWith("z") ? "y" : "z");
    const homeHost = new URL(HOME).host;
    const walletHost = new URL(WALLET).host;
    const sub = async (host) => {
        const c = (await page.context().cookies(`https://${host}/`)).find((c) => c.name === "__Host-SESSION");
        return c?.value ? JSON.parse(Buffer.from(c.value.split(".")[1], "base64url").toString()).sub : undefined;
    };
    const tabs = [await b.newPage(), await b.newPage()];
    for (const w of tabs) {
        const did = await enter(w, `${WALLET}/`, B);
        check(did.size === 0, `opening the wallet, the sign-in page asked for: ${[...did].join(", ")}`);
        await see(w, "Your tokens", 60000);
        await w.getByText(B, { exact: true }).first().waitFor({ timeout: T });
    }
    const [one, two] = tabs;
    await one.getByRole("button", { name: "Account menu" }).click();
    await one.getByRole("menuitem", { name: "Switch account" }).click();
    const list = one.locator('[data-testid="switch-account"]');
    await list.getByRole("menuitem", { name: B2, exact: true }).waitFor({ timeout: T });
    const offered = (await list.getByRole("menuitem").allInnerTexts()).map((t) => t.trim());
    check(!offered.includes(B), `the account the wallet already is, is offered: ${offered.join(", ")}`);
    check(offered.includes("Another account"), `no way to another account: ${offered.join(", ")}`);
    await list.getByRole("menuitem", { name: B2, exact: true }).click();
    // Both tabs, the one that switched and the one that did not.
    const becomes = async (w, which, now, before) => {
        await see(w, "Your tokens", 60000);
        await w.getByText(now, { exact: true }).first().waitFor({ timeout: 60000 });
        const old = w.getByText(before, { exact: true });
        await old.first().waitFor({ state: "detached", timeout: T }).catch(async () => {
            const where = await old.evaluateAll((els) => els.map((e) => e.outerHTML.slice(0, 160)));
            throw new Error(`the ${which} wallet tab still shows ${before}: ${where.join(" | ")}`);
        });
    };
    // Both tabs, the one that switched and the one that did not.
    await becomes(one, "switching", B2, B);
    await becomes(two, "other", B2, B);
    check((await sub(walletHost)) === B2, `the wallet's session is ${await sub(walletHost)}`);
    check((await sub(homeHost)) === B, `the home page's session changed to ${await sub(homeHost)}`);
    // And back, from the other tab, so that what follows finds the wallet
    // as it was.
    await two.getByRole("button", { name: "Account menu" }).click();
    await two.getByRole("menuitem", { name: "Switch account" }).click();
    await two.locator('[data-testid="switch-account"]').getByRole("menuitem", { name: B, exact: true }).click();
    await becomes(two, "switching", B, B2);
    await becomes(one, "other", B, B2);
    check((await sub(walletHost)) === B, `the wallet's session is ${await sub(walletHost)}`);
    for (const w of tabs) await w.close();
    // An address cannot switch an app to an account it has never been
    // entered as: the sign-in app asks, as for any first entry.
    const probe = await b.newPage();
    await visit(probe, `https://${SUPERVISOR_HOST}/sign-in.html?step=account&app=chainmail&path=/&switch=${B2}`);
    await probe.locator('#acct-list button:has-text("Continue as")').first().waitFor({ timeout: T });
    await probe.waitForTimeout(1500);
    check(new URL(probe.url()).host === SUPERVISOR_HOST, `the app was entered without asking: ${probe.url()}`);
    check(!new URL(probe.url()).searchParams.has("switch"), "the request to switch stays in the address, to be tried again on a reload");
    const never = (await probe.context().cookies("https://chainmail." + SUPERVISOR_HOST.split(".").slice(1).join(".") + "/")).find((c) => c.name === "__Host-SESSION");
    check(!never?.value, "an app the account never entered was given a session");
    await probe.close();
    return `offered: ${offered.join(", ")}; both tabs became ${B2}, and ${B} again when switched back from the other tab; the home page stayed ${B}; an app never entered as ${B2} asks before it is`;
});

let bWallet;
await step("0d", "B opens the wallet in another tab and is in it as the account already signed in: no account is asked for, nothing is created", b, async (page) => {
    bWallet = await b.newPage();
    const did = await enter(bWallet, `${WALLET}/`, B);
    check(did.size === 0, `the sign-in page asked for: ${[...did].join(", ")}`);
    await see(bWallet, "Your tokens", 60000);
    await page.close();
});

// (a) A fresh load of the home page with the supervisor's frame held back.
const home = await b.newPage();
b.page = home;
let release;
let released = false;
const gate = new Promise((r) => (release = () => ((released = true), r())));
const held = [];
const holdSupervisor = async (route) => {
    held.push({ url: route.request().url(), at: Date.now() });
    await gate;
    await route.continue();
};
await home.route((url) => url.host === SUPERVISOR_HOST, holdSupervisor);

await step("a", "the shell is painted BEFORE the supervisor's frame has loaded: header, status strip saying Connecting, the three sections, placeholders, Featured", b, async (page) => {
    await visit(page, `${HOME}/`, { waitUntil: "domcontentloaded" });
    // The page asks for the supervisor's frame as soon as its scripts and
    // the node's answer are in (gofractally/psibase#2315); the request is
    // held here and not answered.
    const end = Date.now() + 20000;
    while (!held.length && Date.now() < end) await page.waitForTimeout(50);
    check(held.length, "the page never asked for the supervisor's frame");
    await page.waitForTimeout(1500);
    const seen = await page.evaluate(() => {
        const visible = (el) => !!el && el.getClientRects().length > 0;
        const paint = performance.getEntriesByName("first-contentful-paint")[0];
        return {
            paintedAt: paint ? performance.timeOrigin + paint.startTime : null,
            paintMs: paint ? Math.round(paint.startTime) : null,
            network: document.getElementById("network").textContent,
            status: document.getElementById("status-conn").textContent,
            connection: document.getElementById("status").dataset.connection,
            headings: [...document.querySelectorAll("main h2")].filter(visible).map((h) => h.textContent),
            placeholders: document.querySelectorAll("#apps .skel").length,
            appsBusy: document.getElementById("apps").hasAttribute("aria-busy"),
            activityPlaceholders: document.querySelectorAll("#activity .skeleton").length,
            featured: [...document.querySelectorAll("#featured h3")].filter(visible).map((h) => h.textContent),
            install: document.querySelector('#featured [data-app="tokens2"] button').disabled,
            cards: document.querySelectorAll("#apps [data-app]").length,
            frames: [...document.querySelectorAll("iframe")].map((f) => f.src),
        };
    });
    // Painted with the supervisor still unanswered: the paint waits for
    // nothing of it. (The frame is asked for as early as it can be, so
    // which came first, the asking or the paint, says nothing.)
    check(seen.paintedAt !== null, "the browser reports no first contentful paint");
    check(held.every((h) => new URL(h.url).host === SUPERVISOR_HOST) && !released, "the supervisor was not held while the page painted");
    check(/^Connecting/.test(seen.status) && seen.connection === "connecting", `the status strip says "${seen.status}"`);
    // "Home", not the root domain: the page is not served from it.
    check(seen.network === "Home", `the header says "${seen.network}"`);
    check(JSON.stringify(seen.headings) === '["Your apps","Featured apps","Activity"]', `sections: ${seen.headings}`);
    check(seen.appsBusy && seen.placeholders >= 4 && seen.cards === 0, `Your apps: ${seen.placeholders} placeholders, ${seen.cards} cards`);
    check(seen.activityPlaceholders === 3, `Activity: ${seen.activityPlaceholders} placeholders`);
    check(seen.featured[0] === "Tokens" && seen.featured.length >= 3 && seen.install, `Featured: ${seen.featured}; Install disabled: ${seen.install}`);
    const answered = page.frames().filter((f) => f !== page.mainFrame() && f.url().startsWith("https://"));
    check(answered.length === 0, `a frame had loaded: ${answered.map((f) => f.url())}`);
    return `first contentful paint at ${seen.paintMs} ms, ${held[0].at - Math.round(seen.paintedAt)} ms before the supervisor's frame was asked for (held: ${held.length} request, unanswered for 1.5 s); ${await shot(page, "01-shell-before-supervisor")}`;
});
release();

await step("b1", "Tokens is installed by default: its card goes through a loading state to showing content; the strip says Live with the block and its age, and said what the supervisor was doing", b, async (page) => {
    await tokensCard(page).and(page.locator('[data-state="ready"][data-filled]')).waitFor({ timeout: 60000 });
    await page.locator('#status[data-connection="live"]').waitFor({ timeout: T });
    const states = await statesSince(page);
    const ready = states.indexOf("ready");
    check(states.slice(0, ready).some((s) => ["installing", "loading plugin", "querying"].includes(s)), `states: ${states.join(" -> ")}`);
    const doing = await page.evaluate(() => window.__doing);
    check(doing.some((d) => /^(installing|loading|asking) Tokens…$/.test(d)), `the strip said: ${JSON.stringify(doing)}`);
    await page.locator("#status-block").filter({ hasText: /^block [\d,]+ · \d+ s ago$/ }).waitFor({ timeout: T });
    const block = await page.locator("#status-block").innerText();
    check((await page.locator("#status-conn").innerText()) === "Live", "the strip does not say Live");
    check((await tokensCard(page).locator("h3").innerText()) === "Tokens", "the card's title is not the plugin's");
    check((await page.locator("#account-button").getAttribute("data-user")) === B, `the account menu is for "${await page.locator("#account-button").getAttribute("data-user")}", not ${B}`);
    check((await page.locator("#network").innerText()) === "Home", "the header does not say Home");
    return `card states: ${states.map(String).join(" -> ")}; the strip said ${[...new Set(doing)].map((d) => `"${d}"`).join(", ")}, then "Live … ${block}"; ${await shot(page, "02-live-tokens-card")}`;
});

await step("b2", `A creates a token, mints 1000 and sends ${B} 25.5 at the wallet`, a, async (page) => {
    token = await createToken(page, "4", "1000000");
    await mint(page, token, "1000");
    await send(page, B, "25.5", "lunch on friday");
    return `Token #${token}`;
});

await step("b3", "B's home page, WITHOUT a reload, shows Waiting for you on the card and the notice in Activity, which links into the wallet", b, async (page) => {
    const title = `${A} sent you 25.5000 Token #${token}`;
    const notice = notices(page).filter({ hasText: title });
    await notice.waitFor({ timeout: 60000 });
    await tokensCard(page).locator(".line", { hasText: "Waiting for you" }).waitFor({ timeout: T });
    const waiting = (await tokensCard(page).locator(".line", { hasText: "Waiting for you" }).locator("dd").innerText()).trim();
    check(waiting === "1", `Waiting for you: ${waiting}`);
    const text = (await notice.innerText()).replace(/\s+/g, " ");
    check(text.includes("lunch on friday"), `the notice says: ${text}`);
    check(/Tokens · \d+ (s|min) ago/.test(text), `the notice's time: ${text}`);
    check((await notice.locator("a").getAttribute("href")) === `${WALLET}/`, "the notice does not link into the wallet");
    check((await notices(page).first().innerText()).includes(title), "the newest notice is not first");
    check(page.seen.loads === 1, `the page was loaded ${page.seen.loads} times`);
    return `"${text}"; ${await shot(page, "03-notice-and-waiting")}`;
});

await step("b4", "B accepts it in the wallet tab: the home page's card shows the balance 25.5000, live", b, async (page) => {
    // The wallet's home screen has the banner; it opens the token, where
    // the transfer is accepted.
    await nav(bWallet, "Wallet");
    await main(bWallet).locator('[data-testid="banner"]').click();
    // (What waits is a row under HELD FOR YOU on the token's screen; its
    // button is "Claim", or for a token not accepted yet "Accept <token>'s
    // terms to claim"; either opens the wallet's form, whose button does it.)
    const waitingRow = main(bWallet).locator('[data-testid="group"][data-group="held-for-you"] [data-testid="address-row"][data-what="waiting"]').first();
    await waitingRow.getByRole("button", { name: /^(Claim|Accept .+'s terms to claim)$/ }).click();
    const claim = bWallet.getByRole("dialog").locator('[data-testid="form-submit"]');
    await claim.waitFor({ timeout: T });
    await claim.click();
    await toast(bWallet, "It is in your balance");
    const line = tokensCard(page).locator(".line", { hasText: `Token #${token}` });
    await line.waitFor({ timeout: 60000 });
    check((await line.locator("dd").innerText()).trim() === "25.5000", `the card says ${await line.innerText()}`);
    await tokensCard(page).locator(".line", { hasText: "Waiting for you" }).waitFor({ state: "detached", timeout: T });
    check(page.seen.loads === 1, `the page was loaded ${page.seen.loads} times`);
    return await shot(page, "04-balance-on-card");
});

await step("c", "Remove: the card goes, Featured offers Install again, and no notice arrives when A sends again", b, async (page) => {
    await tokensCard(page).getByRole("button", { name: "Remove Tokens" }).click();
    await tokensCard(page).waitFor({ state: "detached", timeout: T });
    await page.locator("#apps .empty").waitFor({ timeout: T });
    const install = featured(page, "tokens2").getByRole("button", { name: "Install", exact: true });
    await install.waitFor({ timeout: T });
    check(await install.isEnabled(), "Install is not offered");
    const before = await notices(page).count();
    await send(a.page, B, "10", "after remove");
    await page.waitForTimeout(8000);
    const after = await notices(page).count();
    check(after === before, `${after - before} notice(s) arrived after the app was removed`);
    check((await tokensCard(page).count()) === 0, "the card came back");
    return `${before} notice(s) before A's second transfer, ${after} eight seconds after it; ${await shot(page, "05-removed")}`;
});

await step("d", "Install from Featured: the card returns through a loading state and fills in (the balance, and the transfer that came meanwhile); Featured says Installed; notices arrive again", b, async (page) => {
    const from = (await statesSince(page)).length;
    await featured(page, "tokens2").getByRole("button", { name: "Install", exact: true }).click();
    await tokensCard(page).and(page.locator('[data-state="ready"][data-filled]')).waitFor({ timeout: 60000 });
    const states = await statesSince(page, from);
    check(states.slice(0, states.indexOf("ready")).some((s) => ["installing", "loading plugin", "querying"].includes(s)), `states: ${states.join(" -> ")}`);
    const text = (await tokensCard(page).innerText()).replace(/\s+/g, " ");
    check(text.includes("25.5000") && /Waiting for you 1/.test(text), `the card says: ${text}`);
    const button = featured(page, "tokens2").getByRole("button", { name: "Installed" });
    await button.waitFor({ timeout: T });
    check(await button.isDisabled(), "Installed can be pressed");
    await send(a.page, B, "1", "after install");
    await notices(page).filter({ hasText: "after install" }).waitFor({ timeout: 60000 });
    check(page.seen.loads === 1, `the page was loaded ${page.seen.loads} times`);
    return `card states: ${states.map(String).join(" -> ")}; "${text}"; ${await shot(page, "06-installed-again")}`;
});

await step("h", "How this page loaded lists the supervisor's counters; the page at phone width and in the dark scheme", b, async (page) => {
    await page.locator("#stats summary").click();
    const stats = page.locator("#stats-list");
    await stats.getByText("Questions asked of the node").waitFor({ timeout: T });
    const text = (await stats.innerText()).replace(/\s+/g, " ");
    for (const label of ["Page on screen after", "Live after", "Received from the node", "Blocks announced", "Tokens: plugin ready in", "Tokens: calls into its plugin"])
        check(text.includes(label), `no "${label}" in: ${text}`);
    const files = [await shot(page, "07-stats-desktop-light")];
    await page.emulateMedia({ colorScheme: "dark" });
    files.push(await shot(page, "08-desktop-dark"));
    // At phone width, in a tab that is that narrow from the start. It is a
    // new load of the page, so its Activity starts empty.
    const phone = await b.newPage();
    try {
        await phone.setViewportSize({ width: 390, height: 844 });
        await phone.emulateMedia({ colorScheme: "dark" });
        await visit(phone, `${HOME}/`);
        await tokensCard(phone).and(phone.locator('[data-state="ready"][data-filled]')).waitFor({ timeout: 60000 });
        await phone.getByText("Nothing has happened since you opened this page").waitFor({ timeout: T });
        const fits = await phone.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth);
        check(fits, "the page scrolls sideways at 390 px");
        files.push(await shot(phone, "09-phone-dark"));
        await phone.emulateMedia({ colorScheme: "light" });
        files.push(await shot(phone, "10-phone-light"));
        check(phone.seen.problems.length === 0, `problems on the phone tab: ${phone.seen.problems.join(" | ")}`);
    } finally {
        await phone.close();
    }
    await page.emulateMedia({ colorScheme: "light" });
    return `${text}; ${files.join(", ")}`;
});

await step("e", "the page itself opened no WebSocket and asked for nothing but its own static files and whose session this is", b, async (page) => {
    const own = page.seen.requests.filter((r) => r.main);
    check(own.length >= 3, `only ${own.length} requests were seen`);
    const allowed = (r) => {
        const u = new URL(r.url);
        return u.origin === HOME && r.method === "GET" && (u.pathname === "/" || u.pathname === "/common/whoami" || /^\/assets\/[\w.-]+\.js$/.test(u.pathname) || u.pathname === "/common/common-lib.js") && !u.search;
    };
    const other = own.filter((r) => !allowed(r));
    check(other.length === 0, `the page asked for ${other.map((r) => `${r.method} ${r.url}`).join(", ")}`);
    const kinds = new Set(own.map((r) => r.type));
    check([...kinds].every((k) => ["document", "script", "fetch"].includes(k)), `request kinds: ${[...kinds]}`);
    const sockets = b.opened.filter((o) => o.page === page);
    const mine = sockets.filter((o) => o.main);
    check(mine.length === 0, `the page opened ${mine.map((o) => o.url)}`);
    check(sockets.length >= 1 && sockets.every((o) => o.host === SUPERVISOR_HOST), `sockets: ${JSON.stringify(sockets.map((o) => [o.host, o.url]))}`);
    const frames = page.seen.requests.filter((r) => !r.main).length;
    return `the page: ${own.map((r) => `${r.method} ${new URL(r.url).pathname}`).join(", ")}; everything else (${frames} requests, ${sockets.length} socket(s) to ${[...new Set(sockets.map((o) => new URL(o.url).host))]}) was the supervisor's frame`;
});

await step("f", "no console error, page error or failed request on the home page, from the held load to here", b, async (page) => {
    const problems = [...new Set(page.seen.problems)];
    check(problems.length === 0, problems.join(" | "));
});

// An app takes payments within a standing permission. The home page's own
// app (www) stands for it: B is in it, and its account is the one paid.
// The app's calls are made from a second tab of it, through the
// supervisor, as any app's page makes them.
const fromApp = (page, intf, method, params) =>
    page.evaluate(
        async ({ intf, method, params }) => {
            const lib = await import("/common/common-lib.js");
            try {
                return { ok: await lib.getSupervisor().functionCall({ service: "tokens2", plugin: "plugin", intf, method, params }) };
            } catch (e) {
                return { error: String(e?.message ?? e) };
            }
        },
        { intf, method, params },
    );
let appTab;
// What the plugin returns has 64-bit numbers in it (times).
const show = (value) => JSON.stringify(value, (_, x) => (typeof x === "bigint" ? Number(x) : x));
const pay = (amount, memo, as = B) => fromApp(appTab, "standing", "pay", [token, amount, memo, as]);
const balanceOfB = async () => {
    const got = await fromApp(appTab, "helpers", "getUserBalances", []);
    check(!got.error, `B's balances: ${got.error}`);
    return got.ok.find((line) => line.tokenId === token)?.balance ?? "0";
};
const standingRow = () => main(bWallet).locator('[data-testid="standing-row"]', { hasText: "www" });

await step("s1", "an app B gave no permission is refused a payment, is told of none, and can neither allow itself one nor read what B allowed others", b, async () => {
    appTab = await b.newPage();
    await enter(appTab, `${HOME}/`, B);
    const mine = await fromApp(appTab, "standing", "mine", [token]);
    check(!mine.error && (mine.ok === null || mine.ok === undefined), `mine: ${show(mine)}`);
    const refused = await pay("1.5", "coffee");
    check(/has no permission to take payments/.test(refused.error ?? ""), `a payment with no permission: ${show(refused)}`);
    const self = await fromApp(appTab, "standing", "allow", ["www", token, "100", "1000", 30]);
    check(self.error, "an app allowed itself a permission");
    const all = await fromApp(appTab, "standing", "all", []);
    check(all.error, `an app was told what B allowed: ${show(all.ok)}`);
    const still = await pay("1.5", "coffee");
    check(/has no permission to take payments/.test(still.error ?? ""), `after trying to allow itself: ${show(still)}`);
    check(new URL(appTab.url()).host === new URL(HOME).host, `the app's tab was taken to ${appTab.url()}`);
    return `"${refused.error.slice(0, 90)}"; allowing itself: "${self.error.slice(0, 60)}"`;
});

await step("s2", "the app sends B to the wallet to ask: the wallet shows the app, the token and both limits; a request that does not say everything, or asks as another account, cannot be allowed; B allows it and is sent back to the app's site", b, async () => {
    const back = `${HOME}/?shop=1`;
    const ask = (query) => `${WALLET}/permission-request?app=www&token=${token}&${query}`;
    const allow = main(bWallet).getByRole("button", { name: "Allow", exact: true });
    await visit(bWallet, ask("each=2&days=30"));
    await main(bWallet).locator('[data-testid="permission-problem"]').getByText("It does not say how much may be taken in all.").waitFor({ timeout: 60000 });
    check((await allow.count()) === 0, "a request that does not say everything can be allowed");
    // Asked as an account this wallet is not.
    await visit(bWallet, ask(`each=2&total=5&days=30&user=${A}`));
    await main(bWallet).locator('[data-testid="permission-other-account"]').getByText(`asked as ${A}`).waitFor({ timeout: 60000 });
    check(await allow.isDisabled(), "a request made as another account can be allowed");
    // Less in all than one payment.
    await visit(bWallet, ask("each=6&total=5&days=30"));
    await main(bWallet).locator('[data-testid="permission-problem"]').getByText("less in all than for one payment").waitFor({ timeout: 60000 });
    check(await allow.isDisabled(), "limits that make no sense can be allowed");
    // As the app asks it.
    await visit(bWallet, ask(`each=2&total=5&days=30&user=${B}&return=${encodeURIComponent(back)}`));
    const box = main(bWallet).locator('[data-testid="permission-request"]');
    await box.getByText("www", { exact: true }).waitFor({ timeout: 60000 });
    await box.locator('[data-testid="permission-each"]').getByText(`2.0000 Token #${token}`).waitFor({ timeout: T });
    await box.locator('[data-testid="permission-total"]').getByText(`5.0000 Token #${token}`).waitFor({ timeout: T });
    check((await box.locator('[data-testid="permission-total"]').innerText()).includes("in any 30 days"), "the days are not shown");
    await main(bWallet).locator('[data-testid="permission-return"]').getByText(`you go back to www.${root}`).waitFor({ timeout: T });
    const file = await shot(bWallet, "08-permission-request");
    // Nothing is allowed by opening the page.
    const before = await pay("1", "too soon");
    check(/has no permission/.test(before.error ?? ""), `before B allowed anything: ${show(before)}`);
    const left = bWallet.waitForRequest((r) => r.url().startsWith(`${back}&status=allowed`), { timeout: 60000 });
    await allow.click();
    const went = (await left).url();
    // The way back to the app is a navigation of its own, asked for and
    // not yet done: it is let to land before the page is sent on, or it
    // cuts the next navigation off.
    await bWallet.waitForURL((url) => String(url).startsWith(back), { timeout: 60000 });
    await visit(bWallet, `${WALLET}/settings`);
    await standingRow().getByText(`Up to 2.0000 Token #${token} in one payment, 5.0000 in any 30 days`).waitFor({ timeout: 60000 });
    await standingRow().locator('[data-testid="standing-taken"]').getByText("Taken: 0.0000").waitFor({ timeout: T });
    return `sent back to ${went}; ${file}`;
});

await step("s3", "the app takes payments with nobody asked and no visit to the wallet, each within one payment's limit and all within the total; more than either is refused and counts for nothing; a page that shows another account is refused", b, async () => {
    const had = Number(await balanceOfB());
    const navigations = appTab.seen.requests.filter((r) => r.navigation && r.main).length;
    const one = await pay("1.5", "coffee");
    check(!one.error, `the first payment: ${one.error}`);
    const tooMuch = await pay("2.5", "too much at once");
    check(/One payment may be at most 2\.0000/.test(tooMuch.error ?? ""), `more than one payment may be: ${show(tooMuch)}`);
    const two = await pay("2", "tea");
    check(!two.error, `the second payment: ${two.error}`);
    const overAll = await pay("2", "over the total");
    check(/More than is left.*1\.5000/.test(overAll.error ?? ""), `more than is left: ${show(overAll)}`);
    const other = await pay("1", "as somebody else", A);
    check(/from the account its page showed/.test(other.error ?? ""), `as another account: ${show(other)}`);
    const mine = await fromApp(appTab, "standing", "mine", [token]);
    check(mine.ok?.taken === "3.5000" && mine.ok?.left === "1.5000", `the app is told: ${show(mine.ok ?? mine.error)}`);
    check(mine.ok.payments.map((paid) => paid.memo).join(",") === "tea,coffee", `the payments kept: ${show(mine.ok.payments)}`);
    // B's balance is less by the two payments and by nothing else.
    const end = Date.now() + 60000;
    let has;
    for (;;) {
        has = Number(await balanceOfB());
        if (Math.abs(had - has - 3.5) < 1e-9) break;
        check(Date.now() < end, `B had ${had} and has ${has}: not 3.5 less`);
        await appTab.waitForTimeout(500);
    }
    check(new URL(appTab.url()).host === new URL(HOME).host, `the app's tab was taken to ${appTab.url()}`);
    check(appTab.seen.requests.filter((r) => r.navigation && r.main).length === navigations, "the app's tab went somewhere to pay");
    // The wallet shows what was taken, with what each was for.
    await visit(bWallet, `${WALLET}/settings`);
    await standingRow().locator('[data-testid="standing-taken"]').getByText("Taken: 3.5000").waitFor({ timeout: 60000 });
    await standingRow().locator('[data-testid="standing-taken"]').getByText("Left for now: 1.5000").waitFor({ timeout: T });
    await standingRow().locator('[data-testid="standing-payments"] summary').click();
    for (const memo of ["coffee", "tea"]) await standingRow().locator('[data-testid="standing-payments"] li', { hasText: memo }).waitFor({ timeout: T });
    check((await standingRow().locator('[data-testid="standing-payments"] li').count()) === 2, "a refused payment is listed");
    return `B had ${had} and has ${has}; refused: "${tooMuch.error.slice(0, 50)}", "${overAll.error.slice(0, 70)}", "${other.error.slice(0, 70)}"; ${await shot(bWallet, "09-standing-in-settings")}`;
});

await step("s4", "asked again with wider limits, the wallet says what the app already may take and has taken, and what it took stays counted; B takes the permission back in Settings and the app is refused at once", b, async () => {
    await visit(bWallet, `${WALLET}/permission-request?app=www&token=${token}&each=3&total=10&days=7`);
    const existing = main(bWallet).locator('[data-testid="permission-existing"]');
    await existing.getByText("has taken 3.5000 of that").waitFor({ timeout: 60000 });
    await main(bWallet).getByRole("button", { name: "Allow", exact: true }).click();
    await main(bWallet).locator('[data-testid="permission-allowed"]').waitFor({ timeout: 60000 });
    const wider = await fromApp(appTab, "standing", "mine", [token]);
    check(wider.ok?.each === "3.0000" && wider.ok?.taken === "3.5000" && wider.ok?.left === "6.5000" && wider.ok?.days === 7, `after asking again: ${show(wider.ok ?? wider.error)}`);
    await visit(bWallet, `${WALLET}/settings`);
    await standingRow().getByRole("button", { name: "Take back" }).click();
    await standingRow().waitFor({ state: "detached", timeout: 60000 });
    await main(bWallet).locator('[data-testid="standing"]').getByText("No app takes payments without asking you.").waitFor({ timeout: T });
    const after = await pay("1", "after it was taken back");
    check(/has no permission to take payments/.test(after.error ?? ""), `after it was taken back: ${show(after)}`);
    const mine = await fromApp(appTab, "standing", "mine", [token]);
    check(!mine.error && (mine.ok === null || mine.ok === undefined), `the app is still told of one: ${show(mine)}`);
    await appTab.close();
    return `wider: ${wider.ok.each} a payment, ${wider.ok.left} left of ${wider.ok.total}; then "${after.error.slice(0, 60)}"`;
});

// The node knows an app's requests by its host's session cookie, which
// the page cannot see. A page that is open when the cookie goes shows an
// account the node takes for nobody; it finds out by asking the node, and
// asks to be entered again (shared-ui, use-switch-account.ts). A page
// that is loaded without the cookie never gets that far on this chain:
// the node's gate sends it to the sign-in app itself.
await step("w1", "the wallet's session cookie is lost while its page is open: the page, which shows B while the node takes it for nobody, has itself entered as B again; lost again at once, it is not sent round a second time", b, async () => {
    const walletHost = new URL(WALLET).host;
    // A cookie's domain is the host's name, without the port.
    const cookieDomain = new URL(WALLET).hostname;
    const session = async () => (await bWallet.context().cookies(`https://${walletHost}/`)).find((c) => c.name === "__Host-SESSION")?.value;
    const whoami = () => bWallet.evaluate(() => fetch("/common/whoami", { cache: "no-store" }).then((r) => r.json()));
    // The page asks when it is opened and when its tab is looked at again,
    // and not more often than every half minute.
    const ASK_AGAIN_MS = 31000;
    const lookAgain = () => bWallet.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
    const visits = [];
    const seen = (frame) => {
        if (frame === bWallet.mainFrame()) visits.push(new URL(frame.url()).host);
    };
    try {
        await visit(bWallet, `${WALLET}/`);
        await see(bWallet, "Your tokens", 60000);
        check(await session(), "the wallet has no session cookie to lose");
        check((await whoami()).account === B, `the node takes the wallet for ${show(await whoami())}`);
        bWallet.on("framenavigated", seen);
        await bWallet.waitForTimeout(ASK_AGAIN_MS);
        check(visits.length === 0, `with its cookie in place the page went to ${visits.join(" > ")}`);
        await bWallet.context().clearCookies({ name: "__Host-SESSION", domain: cookieDomain });
        check(!(await session()), "the cookie was not removed");
        check((await whoami()).account === null, `without the cookie the node takes the wallet for ${show(await whoami())}`);
        await lookAgain();
        const end = Date.now() + 60000;
        while (!(await session()) || new URL(bWallet.url()).host !== walletHost) {
            check(Date.now() < end, `not entered again; the tab went through ${visits.join(" > ") || "nothing"} and is at ${bWallet.url()}`);
            await bWallet.waitForTimeout(300);
        }
        await see(bWallet, "Your tokens", 60000);
        await bWallet.getByText(B, { exact: true }).first().waitFor({ timeout: T });
        const who = await whoami();
        check(who.account === B, `after entering again the node takes the wallet for ${show(who)}`);
        check(visits.filter((host) => host === SUPERVISOR_HOST).length >= 1, `the tab never went to the sign-in app: ${visits.join(" > ")}`);
        // Lost again at once: the page does not send itself round again.
        visits.length = 0;
        await bWallet.waitForTimeout(ASK_AGAIN_MS);
        await bWallet.context().clearCookies({ name: "__Host-SESSION", domain: cookieDomain });
        await lookAgain();
        await bWallet.waitForTimeout(6000);
        check(visits.length === 0, `sent round a second time: ${visits.join(" > ")}`);
        check(!(await session()), "the cookie came back by itself");
        return `entered again by way of ${SUPERVISOR_HOST}; whoami says ${who.account}; not sent a second time`;
    } finally {
        bWallet.off("framenavigated", seen);
        // Leave the wallet with a session, whatever happened above.
        await visit(bWallet, `https://${SUPERVISOR_HOST}/sign-in.html?step=account&app=tokens2&path=/&switch=${B}`).catch(() => {});
        await bWallet.waitForURL((u) => u.host === walletHost, { timeout: 20000 }).catch(() => {});
    }
});

// The cookie is another account's: every request the page made to its own
// host would be taken for that account while the page shows B, and nothing
// on the page would say so. A's cookie stands for it (a session is good
// in any browser that presents it).
await step("w2", "the wallet's cookie names another account while its page shows B: the page has itself entered as B again, and the node takes it for B", b, async () => {
    const walletHost = new URL(WALLET).host;
    const whoami = () => bWallet.evaluate(() => fetch("/common/whoami", { cache: "no-store" }).then((r) => r.json()));
    const others = (await a.context.cookies(`https://${walletHost}/`)).find((c) => c.name === "__Host-SESSION");
    check(others?.value, "A has no session at the wallet to stand for another account's");
    const visits = [];
    const seen = (frame) => {
        if (frame === bWallet.mainFrame()) visits.push(new URL(frame.url()).host);
    };
    try {
        // The page may be on its way back from having itself entered
        // again (step w1): a navigation of its own that cuts this one off
        // is let finish and this one is made again (`visit`).
        await visit(bWallet, `${WALLET}/`);
        await see(bWallet, "Your tokens", 60000);
        check((await whoami()).account === B, `the node takes the wallet for ${show(await whoami())}`);
        // As if the ten minutes since the page last had itself entered
        // again (step w1) had passed.
        await bWallet.evaluate(() => window.localStorage.removeItem("psibase.account-reentered.v1"));
        bWallet.on("framenavigated", seen);
        await bWallet.waitForTimeout(31000);
        await bWallet.context().addCookies([others]);
        check((await whoami()).account === A, `with A's cookie the node takes the wallet for ${show(await whoami())}`);
        await bWallet.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
        const end = Date.now() + 60000;
        for (;;) {
            const at = new URL(bWallet.url()).host;
            if (at === walletHost && visits.includes(SUPERVISOR_HOST) && (await whoami().catch(() => ({}))).account === B) break;
            check(Date.now() < end, `not entered as ${B} again; the tab went through ${visits.join(" > ") || "nothing"} and is at ${bWallet.url()}`);
            await bWallet.waitForTimeout(300);
        }
        await see(bWallet, "Your tokens", 60000);
        await bWallet.getByText(B, { exact: true }).first().waitFor({ timeout: T });
        return `whoami said ${A}; entered again by way of ${SUPERVISOR_HOST}; whoami says ${B}`;
    } finally {
        bWallet.off("framenavigated", seen);
        await visit(bWallet, `https://${SUPERVISOR_HOST}/sign-in.html?step=account&app=tokens2&path=/&switch=${B}`).catch(() => {});
        await bWallet.waitForURL((u) => u.host === walletHost, { timeout: 20000 }).catch(() => {});
    }
});

// Signed out. With the identity gate on the node itself sends a signed-out
// visitor to sign in (step 0b); with it off the page is served and says so.
const X_HTTP = `https://x-http.${root}/identity_gate`;
const setGate = async (required) => {
    const r = await api.put(X_HTTP, { data: { required } });
    check(r.ok(), `the identity gate answered ${r.status()}`);
};
await step("g", "with the identity gate off too, a signed-out visitor gets the landing page, whose Sign in leads to the standard sign-in for this app; its featured apps link to their hosts", null, async () => {
    const context = await browser.newContext({ viewport: { width: 1200, height: 900 }, colorScheme: "light" });
    try {
        await setGate(false);
        const page = await context.newPage();
        const problems = [];
        page.on("console", (m) => m.type() === "error" && problems.push(m.text().slice(0, 200)));
        page.on("pageerror", (e) => problems.push(e.message.slice(0, 200)));
        await visit(page, `${HOME}/`);
        // The landing page, whether or not the node requires an identity
        // (gofractally/psibase#2329): the home page is for an account.
        await page.locator("#landing h1").waitFor({ state: "visible", timeout: 60000 });
        check(!(await page.locator("#home").isVisible()), "the home page is shown to nobody");
        const file = await shot(page, "11-signed-out");
        // The apps the landing page features lead to their hosts.
        const served = await page.locator("#landing [data-app-link]").evaluateAll((links) => links.map((a) => [a.dataset.appLink, a.href]));
        for (const [app, href] of served) check(href === `https://${app}.${root}/`, `the link for ${app} leads to ${href}`);
        await page.waitForTimeout(500);
        check(problems.length === 0, `problems: ${problems.join(" | ")}`);
        await page.locator("#landing .lp-nav").getByRole("link", { name: "Sign in" }).click();
        await page.waitForURL((u) => u.host === SUPERVISOR_HOST && u.pathname === "/sign-in.html", { timeout: T });
        const at = new URL(page.url());
        check(at.searchParams.get("app") === "www" && at.searchParams.get("path") === "/", `sign-in was opened as ${at.search}`);
        return `Sign in leads to ${at.pathname}${at.search}; features: ${served.map(([app]) => app).join(", ")}; ${file}`;
    } finally {
        await setGate(true).catch((e) => console.log(`     THE IDENTITY GATE WAS NOT TURNED BACK ON: ${e.message}`));
        await context.close();
    }
});

const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length} passed, ${failed.length} failed${failed.length ? ": " + failed.map((r) => r.id).join(", ") : ""}`);
console.log(`accounts: ${A}, ${B}; token #${token}; screenshots in ${shots}`);
await browser.close();
process.exit(failed.length ? 1 : 0);
