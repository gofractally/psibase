// Someone signed in on this browser opens the network's own pages
// (gofractally/psibase#2326). In Chromium with a virtual passkey, against a
// running node with the wallet and the home page installed, whose sign-up
// service uses the development provider or a stand-in provider with a page
// (#login, #approve), such as demo/local-node/oauth-stub.py.
//
//   NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node home-signed-in.mjs <port> [name]
//
// The rules it holds the pages to:
//   - signed in at the wallet, the network's home page (the network link,
//     which is the root host, and the `www` home page) opens with no
//     passkey prompt and no question, as the account that is signed in;
//   - an app that sends the visitor straight back does not cost them their
//     sign-in: the page says so and asks for no passkey, and trying again
//     works.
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
const wallet = process.env.WALLET ?? "tokens2";
// The network's host name: each test network has its own (PSIBASE_HOST).
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
const SIGN_IN = `${S}://supervisor.${root}/sign-in.html`;
const shots = process.env.SHOTS ?? "/tmp/home-signed-in-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(
        os.homedir(),
        "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
        "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    );
const browser = await chromium.launch({ executablePath: exe, headless: true });

const context = await browser.newContext({ viewport: { width: 1280, height: 1000 } });
await context.addInitScript(() => {
    if (!navigator.credentials) return;
    for (const m of ["get", "create"]) {
        const orig = navigator.credentials[m].bind(navigator.credentials);
        navigator.credentials[m] = (o) => {
            if (o && o.publicKey && o.uiMode !== "immediate") console.log(`PASSKEY_PROMPT ${m}`);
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

let passed = 0;
const step = async (label, fn) => {
    log.length = 0;
    visited.length = 0;
    try {
        const out = await fn();
        passed++;
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        const shot = `${shots}/fail.png`;
        await page.screenshot({ path: shot, fullPage: true }).catch(() => {});
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        console.log(`     at ${page.url()}  (${shot})`);
        const text = await page.locator("body").innerText().catch(() => "");
        console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 500));
        console.log("     visited: " + visited.join(" -> ").slice(0, 900));
        for (const l of log.slice(-25)) console.log("     " + l);
        console.log(`\n${passed} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};

const T = 30000;
const visible = (sel) => page.locator(sel).first().isVisible().catch(() => false);
const prompts = () => log.filter((l) => l.includes("PASSKEY_PROMPT")).length;
const sessionSub = async (host) => {
    const c = (await context.cookies(`${S}://${host}.${root}/`)).find((c) => c.name === "__Host-SESSION");
    if (!c || !c.value) return undefined;
    return JSON.parse(Buffer.from(c.value.split(".")[1], "base64url").toString()).sub;
};
/**
 * Waits until `host` has a session. A public app (the front page) shows a
 * visitor its landing page first and is entered a moment later, once it
 * has heard that this browser is signed in.
 */
const entered = async (host, what) => {
    const end = Date.now() + T;
    while (!(await sessionSub(host))) {
        if (Date.now() > end) throw new Error(`${what}: ${host} was never entered`);
        await page.waitForTimeout(200);
    }
    await lands(host, what);
};
const hasSession = () => page.evaluate(() => !!localStorage.getItem("psibase.guest-session.v1"));

/** Waits until the browser rests on a page of `host` that is not the sign-in page. */
const lands = async (host, what) => {
    const end = Date.now() + T;
    for (;;) {
        const at = new URL(page.url());
        if (at.host === `${host}.${root}`) {
            await page.waitForTimeout(600);
            if (new URL(page.url()).host === `${host}.${root}`) return;
        }
        // A screen of the sign-in page that waits for the visitor is not
        // what was asked for.
        for (const view of ["welcome", "account", "refused"]) {
            if (await visible(`#view-${view}:not([hidden])`))
                throw new Error(`${what}: the sign-in page stopped at its "${view}" screen`);
        }
        if (Date.now() > end) throw new Error(`${what}: did not reach ${host}.${root}`);
        await page.waitForTimeout(200);
    }
};

/** From the first screen's provider button to the wallet, doing each thing a visitor would once. */
const carryOn = async () => {
    const did = [];
    const once = async (what, run) => {
        if (did.includes(what)) return;
        did.push(what);
        await run();
    };
    const end = Date.now() + 90000;
    for (;;) {
        if (Date.now() > end) throw new Error(`did not reach the wallet; did: ${did.join(", ") || "nothing"}`);
        const at = new URL(page.url());
        if (at.host === `${wallet}.${root}` && !(await visible("#signin"))) {
            await page.waitForTimeout(400);
            if (new URL(page.url()).host === `${wallet}.${root}`) return did;
        }
        if (await visible("#login")) {
            await once("provider-page", async () => {
                await page.fill("#login", A);
                await page.click("#approve");
            });
        } else if (await visible("#acct-name-form:not([hidden]) #acct-create:not([disabled])")) {
            // The username the provider's handle proposes; its passkey is made next.
            await once("create", () => page.click("#acct-create"));
        }
        await page.waitForTimeout(300);
    }
};

await step(`${A} signs up on the way to the wallet`, async () => {
    await page.goto(`${S}://${wallet}.${root}/`);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    // A first account: the provider's button, then the username, then its passkey.
    await page.click("#start-providers button >> nth=0");
    await carryOn();
    check((await sessionSub(wallet)) === A, `the wallet's session is ${await sessionSub(wallet)}`);
});

// Where the home page is served: the host the root host redirects to
// (`www`, unless the network chose another front page).
let home = "www";

await step("the network link (the root host) opens the home page: no passkey, no question", async () => {
    await page.goto(`${S}://${root}/`);
    // It rests on the host the home page is served at, or on a screen of
    // the sign-in page (which `lands` reports).
    await page.waitForFunction(
        (suffix) =>
            (location.host.endsWith(suffix) &&
                location.host.split(".")[0] !== "supervisor") ||
            ["welcome", "account", "refused"].some((v) => {
                const el = document.getElementById(`view-${v}`);
                return el && !el.hidden;
            }),
        `.${root}`,
        { timeout: T },
    );
    const at = new URL(page.url()).host.split(".")[0];
    if (at !== "supervisor") home = at;
    await entered(home, "opening the network's home page");
    check(prompts() === 0, `the passkey was asked for ${prompts()} times`);
    check(!visited.some((u) => u.includes("step=account")), "the visitor was asked which account to use");
    check((await sessionSub(home)) === A, `the home page's session is ${await sessionSub(home)}`);
    return `served at ${home}.${root}, as ${A}`;
});

await step("the same again, now that the home page has a session: straight in", async () => {
    await page.goto(`${S}://${root}/`);
    await lands(home, "opening the home page a second time");
    check(!visited.some((u) => u.includes("sign-in.html")), "it went through the sign-in page");
    check(prompts() === 0, `the passkey was asked for ${prompts()} times`);
});

await step("the `www` home page opens the same way", async () => {
    await page.goto(`${S}://www.${root}/`);
    await entered("www", "opening www");
    check(prompts() === 0, `the passkey was asked for ${prompts()} times`);
    check(!visited.some((u) => u.includes("step=account")), "the visitor was asked which account to use");
    check((await sessionSub("www")) === A, `www's session is ${await sessionSub("www")}`);
});

await step("an app that sends the visitor straight back does not cost them the sign-in", async () => {
    // As the sign-in page finds things when an app refused the session it
    // was just given, twice: the marks it leaves on the way out are set by
    // hand, since no app here refuses.
    await page.goto(`${SIGN_IN}?step=manage&app=${wallet}&path=/`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await page.evaluate((app) => {
        sessionStorage.setItem(`psibase.sign-in.returned.${app}`, String(Date.now()));
        sessionStorage.setItem(`psibase.sign-in.retried.${app}`, String(Date.now()));
    }, wallet);
    log.length = 0;
    await page.goto(`${SIGN_IN}?app=${wallet}&path=/`);
    await page.waitForSelector("#view-refused:not([hidden])", { timeout: T });
    const said = await page.locator("#view-refused").innerText();
    check(said.includes(`signed in as ${A}`), `it said: ${said.replace(/\s+/g, " ")}`);
    check(await hasSession(), "the browser's sign-in was thrown away");
    check(prompts() === 0, `the passkey was asked for ${prompts()} times`);
    await page.click("#btn-refused-retry");
    await lands(wallet, "trying again");
    check(prompts() === 0, `trying again asked for the passkey ${prompts()} times`);
    check((await sessionSub(wallet)) === A, `the wallet's session is ${await sessionSub(wallet)}`);
    return said.replace(/\s+/g, " ").slice(0, 120);
});

await step("signed in on a browser whose vault has no key for the account: the passkey is asked for and the app is entered, not refused", async () => {
    // As on a browser that was signed in before the vault kept the
    // account's key, or whose vault lost it.
    const p = await context.newPage();
    await p.goto(`${S}://vault.${root}/frame.html`);
    const removed = await p.evaluate(
        () =>
            new Promise((resolve, reject) => {
                const open = indexedDB.open("psibase-vault");
                open.onerror = () => reject(open.error);
                open.onsuccess = () => {
                    const store = open.result.transaction("vaults", "readwrite").objectStore("vaults");
                    const keys = store.getAllKeys();
                    keys.onsuccess = () => {
                        let gone = 0;
                        for (const id of keys.result) if (String(id).startsWith("key:")) (store.delete(id), ++gone);
                        store.transaction.oncomplete = () => resolve(gone);
                    };
                };
            }),
    );
    await p.close();
    check(removed >= 1, "the vault kept no key to remove");
    log.length = 0;
    await page.goto(`${SIGN_IN}?app=${wallet}&path=/`);
    await lands(wallet, "signing in with no key in the vault");
    check(prompts() === 1, `the passkey was asked for ${prompts()} times`);
    check((await sessionSub(wallet)) === A, `the wallet's session is ${await sessionSub(wallet)}`);
    return `${removed} key(s) removed; one passkey prompt; in as ${A}`;
});

await step("the front page stays public for a signed-in browser that cannot be entered without a question: no passkey prompt, no sign-in page", async () => {
    // The vault has no key for the account again, and www has no session.
    const p = await context.newPage();
    await p.goto(`${S}://vault.${root}/frame.html`);
    await p.evaluate(
        () =>
            new Promise((resolve, reject) => {
                const open = indexedDB.open("psibase-vault");
                open.onerror = () => reject(open.error);
                open.onsuccess = () => {
                    const store = open.result.transaction("vaults", "readwrite").objectStore("vaults");
                    const keys = store.getAllKeys();
                    keys.onsuccess = () => {
                        for (const id of keys.result) if (String(id).startsWith("key:")) store.delete(id);
                        store.transaction.oncomplete = () => resolve();
                    };
                };
            }),
    );
    await p.close();
    // Signed out of www (its Log out), so entering it again takes a new
    // login, which takes a signature nothing here can give.
    await page.goto(`${SIGN_IN}?intent=guest&app=www&path=/`);
    // (The address only asks: the press logs out. sign-in/main.ts `intent=guest`.)
    await page.click("#leave-go", { timeout: T });
    await page.waitForFunction((h) => location.host === h, `www.${root}`, { timeout: T });
    await page.waitForTimeout(5000);
    check(new URL(page.url()).host === `www.${root}`, `after signing out of www the tab rests at ${page.url()}`);
    log.length = 0;
    // A new tab: the front page tries to be entered once per tab.
    const tab = await context.newPage();
    const went = [];
    tab.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
    tab.on("framenavigated", (f) => f === tab.mainFrame() && went.push(f.url()));
    await tab.goto(`${S}://www.${root}/`);
    await tab.waitForTimeout(6000);
    const at = new URL(tab.url());
    check(at.host === `www.${root}`, `the tab rests at ${tab.url()}; it went ${went.join(" > ")}`);
    check(prompts() === 0, `the passkey was asked for ${prompts()} times`);
    check((await sessionSub("www")) === undefined, `www was entered as ${await sessionSub("www")}`);
    const text = (await tab.locator("body").innerText()).replace(/\s+/g, " ");
    await tab.close();
    check(/sign in|sign up|log in/i.test(text), `the page shown is not the public one: ${text.slice(0, 120)}`);
    return `went ${went.length} step(s) and rests on the public page`;
});

console.log(`\n${passed} passed, 0 failed`);
await browser.close();
