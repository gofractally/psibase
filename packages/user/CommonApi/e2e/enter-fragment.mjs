// AN APP'S ADDRESS WITH A FRAGMENT, OPENED WHERE THAT APP'S HOST HAS NO SESSION, in a real browser against a
// running node: the node sends the tab to its entering page (`/common/enter`), that page sends it to the sign-in
// page and is loaded again on the way back, and the tab ends AT THE ADDRESS IT ASKED FOR, FRAGMENT AND ALL.
// (The fault: a Forum invite link, `forum.<root>/c/<slug>/join#<secret>`, lost its secret on that round.)
//
//   PSIBASE_HOST=<the network's name> PSIBASE_CA=<the DIRECTORY of the chain's CA> node enter-fragment.mjs <port>
//     ENGINE=webkit|chromium   (webkit)
//     APP=<an app of the chain whose host a new account has not entered> (contacts)
//     PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core> (else: where this is run)
//     LIMIT=<ms> (240000)      the walk ends at its limit, saying where it was
//     ENTER_JS=<a file>        served in place of the node's `/common/enter.js`: the walk against another
//                              version of the entering page's script (one without the fix fails step 2)
//
// The set-up (the node's key for Chromium, WebKit's first contact of a shared worker, the software passkey, the
// presses of a sign-up) is as packages/user/Home/ui/e2e/safari-walk.mjs has it, and stands in for Safari as that
// file says: Playwright's WebKit is not Safari. Run it on an lvh.me-shaped name, never *.localhost, in WebKit.
//
// WHAT IT HOLDS, each a line "ok" / "FAIL" (the first failure ends it), and the fault each catches:
//   1. a new person signs up from Home (the set-up: nothing is claimed of it here).
//   2. the app's address with a fragment goes by the entering page and the sign-in page and ends at that address
//      with that fragment. FAULT: the entering page erases the fragment, or puts back a changed one.
//   3. on the way nothing of the fragment was in the address, the query or the body of any request, and no page
//      of another origin had it in its address. FAULT: the fragment carried in a query or a form.
//   4. the entering page's record is gone from the app origin's session storage. FAULT: it is left for a later visit.
//   5. the same address again, signed in by now: no entering page, and the fragment is there (the browser's own
//      doing: held so that a failure of 2 is not blamed on the app's page).
import { createRequire } from "node:module";
import fs from "node:fs";
import path from "node:path";
import tls from "node:tls";
import { createHash, randomBytes } from "node:crypto";
import { softPasskeys } from "../../Vault/e2e/soft-passkey.mjs";

const port = process.argv[2];
const name = process.env.PSIBASE_HOST;
if (!/^\d+$/.test(port ?? "") || !name) {
    console.error("usage: PSIBASE_HOST=<the network's name> node enter-fragment.mjs <port>");
    process.exit(2);
}
const root = `${name}:${port}`;
const originOf = (app) => `https://${app}.${root}`;
const HOME = originOf("home");
const APP = process.env.APP ?? "contacts";
const engineName = process.env.ENGINE ?? "webkit";
const LIMIT = Number(process.env.LIMIT ?? 240000);
const T = 45000;
const require = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"));
const pw = require("playwright-core");
if (!pw[engineName]) {
    console.error(`ENGINE is ${engineName}: webkit or chromium`);
    process.exit(2);
}

/** Chromium: the node's own key, checked against the chain's CA, and every name of the network is this machine. */
const pinned = async () => {
    if (engineName !== "chromium") return [];
    const dir = process.env.PSIBASE_CA;
    if (!dir || !fs.existsSync(path.join(dir, "ca.pem"))) throw new Error("PSIBASE_CA names the DIRECTORY of the chain's certificate authority (the one that holds ca.pem)");
    const der = await new Promise((resolve, reject) => {
        const socket = tls.connect({ host: "127.0.0.1", port: Number(port), servername: `home.${name}`, ca: fs.readFileSync(path.join(dir, "ca.pem")) }, () => {
            const key = socket.getPeerX509Certificate().publicKey.export({ type: "spki", format: "der" });
            socket.end();
            resolve(key);
        });
        socket.on("error", (e) => reject(new Error(`the node's certificate is not of that CA for home.${name}: ${e.message}`)));
    });
    return ["--disable-features=LocalNetworkAccessChecks", `--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, `--host-resolver-rules=MAP ${name} 127.0.0.1, MAP *.${name} 127.0.0.1`];
};

/** WebKit under Playwright only: a shared worker's first contact with a host (safari-walk.mjs, THE CERTIFICATE). */
const firstContact = async (context) => {
    if (engineName !== "webkit") return;
    const inWorker = () => {
        const channel = new BroadcastChannel("walk-first-contact");
        const waiting = new Map();
        let n = 0;
        channel.onmessage = (e) => waiting.get(e.data?.done)?.();
        channel.postMessage({ ask: ++n, origin: self.location.origin.replace("//supervisor.", "//x-events.") });
        const real = self.fetch;
        self.fetch = async (...args) => {
            try {
                return await real(...args);
            } catch {
                const url = String(args[0]?.url ?? args[0]);
                const origin = new URL(url, self.location.href).origin;
                const mine = ++n;
                await new Promise((done) => {
                    waiting.set(mine, done);
                    setTimeout(done, 5000);
                    channel.postMessage({ ask: mine, origin });
                });
                waiting.delete(mine);
                return real(...args);
            }
        };
    };
    await context.route(/\/assets\/worker-[^/]*\.js$/, async (route) => {
        const response = await route.fetch();
        await route.fulfill({ response, body: `(${inWorker})();\n${await response.text()}` });
    });
    await context.addInitScript(() => {
        if (!location.host.startsWith("supervisor.")) return;
        const channel = new BroadcastChannel("walk-first-contact");
        channel.onmessage = async (e) => {
            if (!e.data?.ask) return;
            if (new URL(e.data.origin).host.startsWith("x-events."))
                await new Promise((done) => {
                    try {
                        const socket = new WebSocket(`${e.data.origin.replace("https:", "wss:")}/subscribe`);
                        socket.onopen = () => (socket.close(), done());
                        socket.onerror = done;
                        setTimeout(done, 4000);
                    } catch {
                        done();
                    }
                });
            try {
                const ask = new XMLHttpRequest();
                ask.open("GET", `${e.data.origin}/common/chainid`, false);
                ask.send();
            } catch {
                /* the worker's own request says what became of it */
            }
            channel.postMessage({ done: e.data.ask });
        };
    });
};

const browser = await pw[engineName].launch({ headless: true, args: await pinned() });
const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const hostOf = (page) => {
    try {
        return new URL(page.url()).host;
    } catch {
        return "";
    }
};
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};

const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, ignoreHTTPSErrors: engineName === "webkit" });
await softPasskeys(context, { prf: true, needsPress: true });
await firstContact(context);
if (process.env.ENTER_JS) {
    const body = fs.readFileSync(process.env.ENTER_JS, "utf8");
    await context.route(/\/common\/enter\.js$/, (route) => route.fulfill({ status: 200, contentType: "text/javascript", body }));
    console.log(`     (the entering page's script is ${process.env.ENTER_JS}, not the node's)`);
}
// (A name is 8 to 10 characters.)
const A = `fr${rand()}w`;
// The fragment an app's link carries: two fields, one a secret nobody else is to be told. Random, so that a
// search of what the browser sent for it finds nothing by chance.
const SECRET = randomBytes(12).toString("base64url");
const FRAGMENT = `x=1&s=${SECRET}`;
const ASKED = `/enter-fragment-walk?from=${rand()}`;
const TARGET = `${originOf(APP)}${ASKED}#${FRAGMENT}`;

/** Every main-frame address of every window, in order; and every request the browser made. */
const went = [];
const requests = [];
context.on("request", (r) => requests.push({ url: r.url(), body: r.postData() ?? "" }));
context.on("page", (page) => page.on("framenavigated", (f) => f === page.mainFrame() && went.push(f.url())));
let page = await context.newPage();
const press = (locator) => locator.click({ timeout: T });
const visible = (p, selector) => p.locator(selector).first().isVisible().catch(() => false);
const account = (p) => p.evaluate(() => window.__home?.account).catch(() => undefined);
const text = async (p) => (await p.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");
const short = (u) => u.replace(/^https:\/\//, "").replace(`.${root}`, "").replace(SECRET, "<secret>").slice(0, 90);

let passed = 0;
let failed = 0;
let where = "starting";
const step = async (label, fn) => {
    where = label;
    try {
        const out = await fn();
        passed++;
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        failed++;
        console.log(`FAIL ${label} — ${e.message.split("\n")[0].replace(SECRET, "<secret>")}`);
        for (const p of context.pages()) console.log(`     window at ${short(p.url())}: "${(await text(p)).slice(0, 240)}"`);
        console.log(`     the windows went: ${went.slice(-10).map(short).join(" > ")}`);
        throw e;
    }
};
const limit = setTimeout(async () => {
    console.log(`FAIL THE WALK'S TIME LIMIT (${LIMIT} ms) at: ${where}`);
    for (const p of context.pages()) console.log(`     window at ${short(p.url())}`);
    await browser.close().catch(() => {});
    process.exit(2);
}, LIMIT);

/** From the sign-in page of a sign-up to Home as `who`: the presses a new person makes (safari-walk.mjs `through`). */
const through = async (who) => {
    const end = Date.now() + 120000;
    let started, approved, created, how, named, kept, closing;
    const atHome = async () => hostOf(page) === `home.${root}` && !new URL(page.url()).pathname.startsWith("/common/enter") && (await account(page)) === who;
    while (!(named && (await atHome()))) {
        if (Date.now() > end) throw new Error(`the sign-up did not end in Home as ${who}`);
        const h = hostOf(page);
        const signup = h.startsWith("x-signup.");
        if (!started && !signup && (await visible(page, "#view-welcome:not([hidden]) #start-providers button"))) {
            await press(page.locator("#start-providers button").first());
            started = true;
        } else if (!approved && (await visible(page, "#login"))) {
            await page.fill("#login", who);
            await press(page.locator("#approve"));
            approved = true;
        } else if (!created && (await visible(page, "#acct-create:not([disabled])"))) {
            await press(page.locator("#acct-create"));
            created = true;
        } else if (!how && signup && (await visible(page, "#providers button"))) {
            await press(page.locator("#providers button").first());
            how = true;
        } else if (!named && h.startsWith("invite.") && (await visible(page, "form #handle:not([disabled])"))) {
            await page.fill("#handle", who);
            await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), who, { timeout: T });
            const invite = page;
            const [vault] = await Promise.all([context.waitForEvent("page", { timeout: T }), press(page.locator('form button[type="submit"]'))]);
            page = vault;
            named = true;
            closing = invite;
        } else if (named && h.startsWith("vault.") && (await visible(page, "#act:not([hidden])"))) {
            await press(page.locator("#act"));
            await page.waitForTimeout(500);
        } else if (!kept && (await visible(page, "#fb-keep:not([hidden]) #fb-kept"))) {
            await press(page.locator("#fb-kept"));
            kept = true;
        }
        await page.waitForTimeout(250);
    }
    await closing?.close().catch(() => {});
};

try {
    await step(`set-up: a new person (${A}) signs up from Home with a passkey`, async () => {
        await page.goto(`${HOME}/`);
        await page.waitForSelector('#welcome [data-do="sign-in"]', { timeout: T });
        await press(page.locator('#welcome [data-do="sign-in"]:visible').first());
        await through(A);
        await page.waitForTimeout(3000);
    });

    let first;
    await step(`${APP}'s address with a fragment, where ${APP}'s host has no session: by the entering page and the sign-in page, the tab ends at that address with that fragment`, async () => {
        first = went.length;
        requests.length = 0;
        await page.goto(TARGET).catch(() => undefined);
        const did = [];
        const end = Date.now() + 90000;
        const arrived = () => went.slice(first).some((u) => u.startsWith(`${originOf(APP)}${ASKED}`));
        while (!arrived()) {
            check(Date.now() < end, `the tab did not come to ${APP}${ASKED} (did: ${did.join(", ") || "nothing"})`);
            const h = hostOf(page);
            if (h === `supervisor.${root}` && (await visible(page, `button.si-btn:has-text("Continue as ${A}")`))) {
                await press(page.locator(`button.si-btn:has-text("Continue as ${A}")`).first()).catch(() => undefined);
                did.push(`pressed "Continue as ${A}"`);
            } else if (h.startsWith("vault.") && (await visible(page, "#act:not([hidden])"))) {
                await press(page.locator("#act")).catch(() => undefined);
                did.push("pressed the vault's button");
            }
            await page.waitForTimeout(250);
        }
        const round = went.slice(first);
        check(round.some((u) => u.startsWith(`${originOf(APP)}/common/enter`)), `the tab did not go by ${APP}'s entering page: the host had a session already, and nothing was walked (went: ${round.map(short).join(" > ")})`);
        check(round.some((u) => u.startsWith(`https://supervisor.${root}/sign-in.html`)), `the tab did not go by the sign-in page (went: ${round.map(short).join(" > ")})`);
        const landed = round.filter((u) => u.startsWith(`${originOf(APP)}${ASKED}`))[0];
        check(landed === TARGET, `the tab came to ${short(landed)} and not to ${short(TARGET)}`);
        return `${did.join(", ") || "nothing pressed"}; went ${round.map(short).join(" > ")}`;
    });

    await step("on the way the fragment was in no request, and in the address of no page of another origin", async () => {
        const carried = requests.filter((r) => {
            const u = new URL(r.url);
            return (u.pathname + u.search).includes(SECRET) || r.body.includes(SECRET) || (u.origin !== originOf(APP) && u.hash.includes(SECRET));
        });
        check(carried.length === 0, `the fragment's secret was sent: ${carried.map((r) => short(r.url.split("#")[0])).join("; ")}`);
        const told = went.slice(first).filter((u) => u.includes(SECRET) && new URL(u).origin !== originOf(APP));
        check(told.length === 0, `a page of another origin had the secret in its address: ${told.map(short).join("; ")}`);
        check(requests.length > 0, "no request was seen at all: nothing was held");
        return `${requests.length} requests looked at`;
    });

    await step(`the entering page's record is gone from ${APP}'s session storage`, async () => {
        // (Asked on a document of the app's origin that is the node's own, in this tab: the storage is the tab's.)
        let kept;
        if (new URL(page.url()).origin === originOf(APP)) kept = await page.evaluate(() => sessionStorage.getItem("psibase.enter.fragment"));
        else {
            await page.goto(`${originOf(APP)}/common/chainid`);
            kept = await page.evaluate(() => sessionStorage.getItem("psibase.enter.fragment"));
        }
        check(kept === null, "the record is still in the tab's session storage");
    });

    await step("the same address again, signed in by now: no entering page, and the fragment is on the address", async () => {
        const from = went.length;
        await page.goto(TARGET).catch(() => undefined);
        await page.waitForTimeout(1500);
        const round = went.slice(from);
        check(!round.some((u) => new URL(u).pathname === "/common/enter"), `the tab went by the entering page again: ${round.map(short).join(" > ")}`);
        check(round[0] === TARGET, `the tab came to ${short(round[0] ?? "nothing")}`);
    });
} catch {
    /* said by its step */
} finally {
    clearTimeout(limit);
    await browser.close().catch(() => {});
}
console.log(`${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
